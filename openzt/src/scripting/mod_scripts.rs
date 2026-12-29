//! Mods' `scripts/`: collected as each mod loads, and `scripts/main.luau` run once after all resources and the entity
//! and item types made from them have loaded, in load order. Each mod has a Luau state of its own; one whose script
//! fails or exceeds a limit loses it.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mlua::Lua;
use tracing::{error, info, warn};

use super::events::{self, Listener, Queue};
use super::format::{Output, MAX_OUTPUT_BYTES};
use super::limits::{is_memory_full, Budget, MEMORY_LIMIT};
use super::sandbox::{load_script, sandbox, LogRoom, ScriptFiles};
use super::{behaviors, limited_lua, saved, set_memory_limit, type_writes};
use crate::resource_manager::mod_config::get_openzt_config;

const MAIN: &str = "main.luau";

enum Script {
    /// Kept for what the script registered.
    Running(Lua),
    Failed(String),
}

static QUEUE: Mutex<Vec<(String, ScriptFiles)>> = Mutex::new(Vec::new());
static SCRIPTS: Mutex<Vec<(String, Script)>> = Mutex::new(Vec::new());

/// The path under `scripts/` of an archive entry that is a script.
fn script_path(path: &str) -> Option<&str> {
    path.strip_prefix("scripts/").filter(|path| path.ends_with(".luau") || path.ends_with(".lua"))
}

/// Whether an archive entry of a mod is a script, which is not a game resource.
pub(crate) fn is_script_file(path: &str) -> bool {
    script_path(path).is_some()
}

/// Holds a mod's scripts, picked out of its files, until [`run_queued`].
pub(crate) fn queue<'a>(mod_id: &str, files: impl IntoIterator<Item = (&'a str, &'a [u8])>) {
    let scripts: ScriptFiles = files
        .into_iter()
        .filter_map(|(path, data)| Some((script_path(path)?.to_string(), data.strip_prefix("\u{feff}".as_bytes()).unwrap_or(data).into())))
        .collect();
    if scripts.is_empty() {
        return;
    }
    if !scripts.contains_key(MAIN) {
        warn!("mod `{mod_id}` has scripts but no scripts/{MAIN}, so none of them run");
        return;
    }
    QUEUE.lock().unwrap().push((mod_id.to_string(), scripts));
}

/// Runs the queued scripts, each within the console's time budget.
pub(crate) fn run_queued() {
    run_queued_within(Duration::from_millis(get_openzt_config().dev.script_time_budget_ms.into()));
}

pub(crate) fn run_queued_within(time_budget: Duration) {
    let queued = std::mem::take(&mut *QUEUE.lock().unwrap());
    for (mod_id, files) in queued {
        behaviors::forget_owner(&mod_id);
        type_writes::forget_mod(&mod_id);
        let script = match run_main(&mod_id, files, time_budget) {
            Ok(lua) => {
                info!("mod `{mod_id}`: ran scripts/{MAIN}");
                Script::Running(lua)
            }
            Err(e) => {
                error!("mod `{mod_id}`: script disabled: {e}");
                behaviors::forget_owner(&mod_id);
                Script::Failed(e)
            }
        };
        let mut scripts = SCRIPTS.lock().unwrap();
        scripts.retain(|(id, _)| *id != mod_id);
        scripts.push((mod_id, script));
    }
}

/// Whether the mod's script is running, or why it was disabled. `None` for a mod without a script.
pub(crate) fn status(mod_id: &str) -> Option<Result<(), String>> {
    SCRIPTS.lock().unwrap().iter().find(|(id, _)| id == mod_id).map(|(_, script)| match script {
        Script::Running(_) => Ok(()),
        Script::Failed(e) => Err(e.clone()),
    })
}

/// Drops a mod a test loaded, with the handlers it registered.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn unload(mod_id: &str) {
    behaviors::forget_owner(mod_id);
    type_writes::forget_mod(mod_id);
    SCRIPTS.lock().unwrap().retain(|(id, _)| id != mod_id);
}

fn run_main(mod_id: &str, files: ScriptFiles, time_budget: Duration) -> Result<Lua, String> {
    let lua = limited_lua();
    let files = Arc::new(files);
    sandbox(&lua, mod_id, files.clone()).map_err(|e| format!("cannot set up its Luau state: {e}"))?;

    lua.set_app_data(LogRoom::default());
    lua.set_app_data(Budget::new(time_budget, Instant::now()));
    type_writes::record(&lua);
    let result = load_script(&lua, &files, MAIN).and_then(|main| main.call::<()>(()));
    let budget = lua.remove_app_data::<Budget>().expect("set above and only borrowed while the script runs");

    set_memory_limit(&lua, 0);
    // An abort that the script caught still fails it.
    let failure = if budget.is_exceeded() { Some(budget.error()) } else { result.err() };
    if let Some(e) = failure {
        type_writes::discard(&lua);
        let mut message = Output::new(MAX_OUTPUT_BYTES);
        message.push(&e.to_string());
        return Err(message.finish());
    }
    match is_memory_full(&lua) {
        Ok(false) => type_writes::keep(&lua, mod_id),
        full => {
            type_writes::discard(&lua);
            return Err(full.map_or_else(|e| format!("garbage collection failed: {e}"), |_| "the script's data filled the memory limit".to_string()));
        }
    }
    set_memory_limit(&lua, MEMORY_LIMIT);
    Ok(lua)
}

/// Disables a running mod's script, keeping its saved table as it is now.
pub(super) fn disable(mod_id: &str, e: String) {
    error!("mod `{mod_id}`: script disabled: {e}");
    // Held only while events are being delivered or the zoo saved, neither of which calls a behaviour function.
    let Ok(mut scripts) = SCRIPTS.try_lock() else {
        return;
    };
    if let Some((_, script)) = scripts.iter_mut().find(|(id, _)| id == mod_id) {
        if let Script::Running(lua) = script {
            saved::capture(lua, mod_id);
        }
        *script = Script::Failed(e);
    }
}

/// Reads the running mods' saved tables for the zoo being saved, unless a mod is running.
pub(super) fn capture_saved() {
    let Ok(scripts) = SCRIPTS.try_lock() else {
        return;
    };
    for (mod_id, script) in scripts.iter() {
        if let Script::Running(lua) = script {
            saved::capture(lua, mod_id);
        }
    }
}

/// Delivers `queue` to the mods in load order and then to `console`, returning why the console exceeded a limit. A mod
/// that exceeds one is disabled.
pub(super) fn deliver(queue: &Queue, console: &Lua, time_budget: Duration, tick_budget: Duration) -> Option<String> {
    let mut scripts = SCRIPTS.try_lock().ok()?;
    for (mod_id, script) in scripts.iter() {
        if let Script::Running(lua) = script {
            saved::refresh(lua, mod_id);
        }
    }
    let mut listeners: Vec<Listener> = scripts
        .iter()
        .enumerate()
        .filter_map(|(order, (mod_id, script))| match script {
            Script::Running(lua) => Some(Listener::new(lua, mod_id, order)),
            Script::Failed(_) => None,
        })
        .collect();
    listeners.push(Listener::new(console, "console", usize::MAX));
    events::dispatch(queue, &mut listeners, time_budget, tick_budget);
    let console_failure = listeners.pop().and_then(|console| console.failure);
    let failures: Vec<(String, String)> = listeners.into_iter().filter_map(|listener| Some((listener.name.to_string(), listener.failure?))).collect();
    for (failed, e) in failures {
        error!("mod `{failed}`: script disabled: {e}");
        behaviors::forget_owner(&failed);
        if let Some((_, script)) = scripts.iter_mut().find(|(mod_id, _)| *mod_id == failed) {
            if let Script::Running(lua) = script {
                saved::capture(lua, &failed);
            }
            *script = Script::Failed(e);
        }
    }
    console_failure
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::scripting::sandbox::ALLOWED_GLOBALS;

    const SHORT: Duration = Duration::from_millis(100);
    // Long enough that only the memory limit can stop a script that fills it.
    const LONG: Duration = Duration::from_secs(60);

    fn files(scripts: &[(&str, &str)]) -> ScriptFiles {
        scripts.iter().map(|(path, source)| (path.to_string(), source.as_bytes().into())).collect()
    }

    fn run(scripts: &[(&str, &str)], budget: Duration) -> Result<Lua, String> {
        run_main("test.mod", files(scripts), budget)
    }

    fn assert_runs(scripts: &[(&str, &str)]) {
        if let Err(e) = run(scripts, LONG) {
            panic!("{scripts:?}: {e}");
        }
    }

    fn assert_fails(scripts: &[(&str, &str)], budget: Duration, expected: &str) {
        match run(scripts, budget) {
            Ok(_) => panic!("{scripts:?} ran"),
            Err(e) => assert!(e.contains(expected), "{scripts:?} gave {e:?}, not {expected:?}"),
        }
    }

    #[test]
    fn a_mod_has_the_allowed_globals_and_no_others() {
        let listed = ALLOWED_GLOBALS.map(|name| format!("['{name}'] = true")).join(", ");
        let script = format!(
            "local allowed = {{ {listed} }}
            for name in _G do assert(allowed[name], 'extra global ' .. name) end
            for name in allowed do assert(_G[name] ~= nil, 'missing global ' .. name) end"
        );
        assert_runs(&[(MAIN, &script)]);
    }

    #[test]
    fn each_forbidden_global_is_absent() {
        for name in
            ["io", "os", "debug", "package", "ffi", "load", "loadfile", "loadstring", "dofile", "getfenv", "setfenv", "collectgarbage", "gcinfo", "newproxy"]
        {
            assert_runs(&[(MAIN, &format!("assert({name} == nil and _G.{name} == nil, '{name} is present')"))]);
        }
        assert_fails(&[(MAIN, "loadstring('return 1')")], LONG, "attempt to call a nil value");
        assert_fails(&[("main.luau", "require('./other')"), ("other.luau", "return getfenv()")], LONG, "attempt to call a nil value");
    }

    #[test]
    fn libraries_and_the_api_are_read_only() {
        for script in ["string.len = nil", "_G.print = nil", "math.extra = 1", "require('@openzt').version = 2", "getmetatable('').__index = {}"] {
            assert_fails(&[(MAIN, script)], LONG, "readonly");
        }
        // A script's own globals are its to write.
        assert_runs(&[(MAIN, "x = 1 assert(x == 1) function f() return x end assert(f() == 1)")]);
    }

    #[test]
    fn a_mod_requires_the_api_and_its_own_scripts() {
        assert_runs(&[
            (
                MAIN,
                "local zoo = require('@openzt')
                assert(zoo.version == 1) zoo.log('hello')
                local a, util = require('./a'), require('./util')
                assert(a.name == 'a' and util.sibling == 'a' and util.child == 'util/a' and util.deep == 'a')
                assert(require('./a') == a, 'a module runs once')
                assert(require('./util/a').name == 'util/a')",
            ),
            ("a.luau", "return { name = 'a' }"),
            ("util/init.luau", "return { sibling = require('./a').name, child = require('@self/a').name, deep = require('@self/b').name }"),
            ("util/a.lua", "return { name = 'util/a' }"),
            ("util/b.luau", "return require('../a')"),
        ]);
    }

    #[test]
    fn a_path_cannot_leave_the_mods_scripts() {
        for path in ["../defs/secret", "../../secret", "./../../secret", "@self/../../secret", "../scripts/a", "@other/a", "@openzt/a"] {
            let script = format!("require('{path}')");
            assert_fails(&[(MAIN, &script), ("a.luau", "return 1")], LONG, "error requiring module");
        }
        for path in ["/secret", "C:/secret", "a", "scripts/a"] {
            let script = format!("require('{path}')");
            assert_fails(&[(MAIN, &script), ("a.luau", "return 1")], LONG, "require");
        }
        // Backslashes are not separators that reach anywhere else.
        assert_fails(&[(MAIN, "require('./..\\\\..\\\\secret')")], LONG, "require");
    }

    #[test]
    fn a_bad_require_fails_the_mod() {
        assert_fails(&[(MAIN, "require('./none')")], LONG, "none");
        assert_fails(&[(MAIN, "require('./a')"), ("a.luau", "return 1"), ("a.lua", "return 2")], LONG, "ambiguous");
        assert_fails(&[(MAIN, "require('./a')"), ("a.luau", "return require('./b')"), ("b.luau", "return require('./a')")], LONG, "stack overflow");
    }

    #[test]
    fn a_failing_script_reports_where() {
        assert_fails(&[(MAIN, "local x = 1\nerror('boom')")], LONG, "scripts/main.luau:2: boom");
        assert_fails(&[(MAIN, "require('./a')"), ("a.luau", "\n\nerror('deep')")], LONG, "scripts/a.luau:3: deep");
        assert_fails(&[(MAIN, "return (")], LONG, "syntax error");
        // A version byte first is how bytecode is told apart, and the VM must not run a mod's.
        assert_fails(&[(MAIN, "\u{6}\u{3}\u{0}\u{0}")], LONG, "binary");
    }

    #[test]
    fn a_looping_script_is_aborted_however_it_catches_it() {
        for script in [
            "while true do end",
            "while true do pcall(function() while true do end end) end",
            "pcall(function() while true do end end)",
            "while true do coroutine.resume(coroutine.create(function() while true do end end)) end",
            "require('./a')",
            "while true do print() end",
        ] {
            let started = Instant::now();
            assert_fails(&[(MAIN, script), ("a.luau", "while true do end")], SHORT, "time budget of 100 ms");
            assert!(started.elapsed() < Duration::from_secs(10), "{script} took {:?}", started.elapsed());
        }
    }

    #[test]
    fn a_script_that_needs_too_much_memory_fails() {
        for script in [
            "local s = 'x' while true do s = s .. s end",
            "local t = {} while true do t[#t + 1] = { #t } end",
            "kept = {} pcall(function() while true do kept[#kept + 1] = { #kept } end end)",
        ] {
            assert_fails(&[(MAIN, script)], LONG, "memory");
        }
    }

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl Write for Log {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn print_and_log_go_to_the_log_with_the_mod_id() {
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).finish();
        tracing::subscriber::set_global_default(subscriber).expect("no other test sets a subscriber");

        let script = "print('printed', 2, { 3 }) require('@openzt').log('logged')";
        run_main("test.printer", files(&[(MAIN, script)]), LONG).unwrap();
        let flood = "for i = 1, 3000 do print(string.rep('x', 1000)) end";
        run_main("test.flooder", files(&[(MAIN, flood)]), LONG).unwrap();

        let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(text.contains("mod `test.printer`: printed\t2\t{1 = 3}"), "print is missing");
        assert!(text.contains("mod `test.printer`: logged"), "log is missing");
        let flooded: usize = text.lines().filter(|line| line.contains("mod `test.flooder`")).map(str::len).sum();
        assert!(flooded > MAX_OUTPUT_BYTES / 2 && flooded < MAX_OUTPUT_BYTES * 2, "{flooded} bytes");
        assert!(text.contains("(output truncated)"));
    }

    #[test]
    fn a_failing_mod_is_disabled_and_the_others_carry_on() {
        for (mod_id, script) in [
            ("queue.first", "shared = 1"),
            ("queue.failing", "error('broken')"),
            ("queue.looping", "while true do end"),
            ("queue.last", "assert(shared == nil, 'mods have states of their own')"),
        ] {
            queue(mod_id, [("scripts/main.luau", script.as_bytes())]);
        }
        queue("queue.bom", [("scripts/main.luau", "\u{feff}return".as_bytes())]);
        queue("queue.no_main", [("scripts/other.luau", "return".as_bytes())]);
        queue("queue.no_scripts", [("defs/a.toml", "".as_bytes()), ("main.luau", "error()".as_bytes())]);
        run_queued_within(SHORT);

        for mod_id in ["queue.first", "queue.last", "queue.bom"] {
            assert_eq!(status(mod_id), Some(Ok(())), "{mod_id}");
        }
        assert!(status("queue.failing").is_some_and(|status| status.is_err_and(|e| e.contains("broken"))));
        assert!(status("queue.looping").is_some_and(|status| status.is_err_and(|e| e.contains("time budget"))));
        assert_eq!(status("queue.no_main"), None);
        assert_eq!(status("queue.no_scripts"), None);
        let ran: Vec<String> = SCRIPTS.lock().unwrap().iter().map(|(id, _)| id.clone()).filter(|id| id.starts_with("queue.")).collect();
        assert_eq!(ran, ["queue.first", "queue.failing", "queue.looping", "queue.last", "queue.bom"], "mods run in the order they loaded");
    }

    #[test]
    fn a_mod_cannot_show_a_literal_string() {
        assert_fails(&[(MAIN, "require('@openzt').message('literal')")], LONG, "zoo.text");
        assert_fails(&[(MAIN, "require('@openzt').text('no-such-message')")], LONG, "no such message");
    }

    #[test]
    fn what_changes_the_zoo_needs_a_running_game() {
        for call in ["cash.set_balance(1)", "cash.add(1)", "cash.donate(1)", "status.set_max_guests(1)", "grant_award(1)", "complete_research('x')"] {
            assert_fails(&[(MAIN, &format!("require('@openzt').{call}"))], LONG, "no game is running");
        }
    }

    #[test]
    fn the_console_has_the_api_too() {
        assert_eq!(crate::scripting::execute_lua("return require('@openzt').version").as_deref(), Ok("1"));
    }
}
