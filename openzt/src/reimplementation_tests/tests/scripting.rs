//! Luau running inside the game, on the game thread.

use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use openzt_console::{Response, read_response, write_request};
use openzt_detour::generated::{
    bfworldmgr::{ADD_ENTITY, REMOVE_ENTITY},
    ztapp::UPDATE_SIM,
};

use crate::command_console;
use crate::detour_toggles::set_enabled_count;
use crate::globals::{get_module_base, globals};
use crate::lua_fn;
use crate::provenance::{SUBTYPE_NAME_OFFSET, TYPE_NAME_OFFSET};
use crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo;
use crate::reimplementation_tests::harness::finish_test;
use crate::scripting::{events, execute_lua, execute_within, mod_scripts, reset_console};
use crate::string_registry::load_string_by_id;
use crate::type_setters::is_cast_class;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory};
use crate::vanilla_string::object_bytes;

/// The entity `test_readd_entity` takes out of the world and puts back.
static READDED: AtomicU32 = AtomicU32::new(0);

/// Takes [`READDED`] out of the world and puts it back, returning whether the world took both.
fn readd() -> bool {
    let world = globals().ztworldmgr_ptr() as *const u32;
    let entity = READDED.load(Ordering::Relaxed) as *const u32;
    low_byte_bool(unsafe { REMOVE_ENTITY.hooked()(world, entity, false) }) && low_byte_bool(unsafe { ADD_ENTITY.hooked()(world, entity) })
}

/// The events of a loaded zoo, raised by the world's and the finances' own ports and delivered by the console's hook.
pub(crate) fn run_scripting_events_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_EVENTS_LIVE";
    let mut failures = Vec::new();

    const SCENERY_TAG_RVA: u32 = 0x0023_8670;
    let world = globals().ztworldmgr();
    let scenery = (world.entity_array_start..world.entity_array_end).step_by(4).map(get_from_memory::<u32>).find(|&entity| {
        let entity_type: u32 = if entity == 0 { 0 } else { get_from_memory(entity + 0x128) };
        entity_type != 0 && is_cast_class(entity_type, SCENERY_TAG_RVA) && get_from_memory::<u8>(entity_type + 0x6d) == 0
    });
    let Some(scenery) = scenery else {
        return finish_test(test_name, vec!["the test zoo has no scenery".to_string()], failure_log);
    };
    let id: u32 = get_from_memory(scenery + 0x124);
    READDED.store(scenery, Ordering::Relaxed);
    lua_fn!("test_readd_entity", "Test: takes an entity out of the world and puts it back", "test_readd_entity()", || { Ok(readd()) });

    command_console::start_server(|| "127.0.0.1:0".to_string());
    command_console::zoo_console::init();
    let status = command_console::zoo_console::status();
    if status.is_empty() || !status.iter().all(|&(_, enabled)| enabled) {
        return finish_test(test_name, vec![format!("the hook is not installed: {status:?}")], failure_log);
    }
    // `updateSim` returns at once for an app that holds the simulation, so a tick only delivers and runs commands.
    let mut app = vec![0u32; 0x500 / 4];
    app[0x440 / 4] = 1;
    let tick = || unsafe { UPDATE_SIM.hooked()(app.as_ptr(), 0) };

    let game_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_8048);
    let running = |running: bool| save_to_memory(game_mgr + 4, u8::from(running));
    let was_running: u8 = get_from_memory(game_mgr + 4);
    let expect = |failures: &mut Vec<String>, list: &str, expected: &str, when: &str| {
        let got = execute_lua(&format!("return table.concat({list}, '; ')"));
        if got.as_deref() != Ok(expected) {
            failures.push(format!("{when}: {list} is {got:?}, expected {expected:?}"));
        }
    };

    running(true);
    events::clear();
    let subscribed = execute_lua(
        "local zoo = require('@openzt')
        seen, months, again = {}, {}, false
        zoo.on('entity_removed', function(e) table.insert(seen, `removed {e.id} {e.type:kind()} {e.type:variant()}`) end)
        zoo.on('entity_added', function(e)
            table.insert(seen, `added {e.entity:id()} {e.entity:exists()} {e.entity:type():kind()}`)
            if again then
                again = false
                assert(test_readd_entity())
            end
        end)
        zoo.on('month_started', function(e) table.insert(months, `{e.date.year}-{e.date.month}-{e.date.day}`) end)",
    );
    // A mod of its own state, which a handler that exhausts its memory takes down.
    mod_scripts::queue(
        "live.events.hoarding",
        [(
            "scripts/main.luau",
            "require('@openzt').on('entity_added', function() kept = {} while true do kept[#kept + 1] = string.rep('x', 65536) .. #kept end end)".as_bytes(),
        )],
    );
    mod_scripts::run_queued_within(Duration::from_secs(60));

    let raised = execute_lua("assert(test_readd_entity())");
    if subscribed.is_err() || raised.is_err() {
        failures.push(format!("subscribing gave {subscribed:?} and the first removal {raised:?}"));
    }
    expect(&mut failures, "seen", "", "before a tick");
    tick();
    let entity_type: u32 = get_from_memory(scenery + 0x128);
    let name = |offset| String::from_utf8_lossy(&object_bytes(entity_type + offset)).into_owned();
    let (kind, variant) = (name(TYPE_NAME_OFFSET), name(SUBTYPE_NAME_OFFSET));
    let pair = format!("removed {id} {kind} {variant}; added {id} true {kind}");
    expect(&mut failures, "seen", &pair, "after a tick");
    let hoarder = mod_scripts::status("live.events.hoarding");
    if !hoarder.as_ref().is_some_and(|status| status.as_ref().is_err_and(|e| e.contains("memory"))) {
        failures.push(format!("the hoarding mod's status is {hoarder:?}"));
    }

    // An event a handler causes waits for the tick after.
    let caused = execute_lua("seen, again = {}, true assert(test_readd_entity())");
    if caused.is_err() {
        failures.push(format!("the second removal gave {caused:?}"));
    }
    tick();
    expect(&mut failures, "seen", &pair, "after the tick that caused events");
    tick();
    expect(&mut failures, "seen", &format!("{pair}; {pair}"), "after the next tick");

    // Nothing that happens while no game is running is an event.
    let _ = execute_lua("seen = {}");
    running(false);
    let readded = readd();
    running(true);
    tick();
    expect(&mut failures, "seen", "", "after changes with the game stopped");

    // Decoration is not reported.
    const AMBIENT_TYPE_RVA: u32 = 0x0023_8740;
    let world = globals().ztworldmgr();
    let ambient = (world.entity_array_start..world.entity_array_end).step_by(4).map(get_from_memory::<u32>).find(|&entity| {
        entity != 0 && is_cast_class(get_from_memory(entity + 0x128), AMBIENT_TYPE_RVA)
    });
    match ambient {
        Some(ambient) => {
            READDED.store(ambient, Ordering::Relaxed);
            if !readd() {
                failures.push("the ambient entity was not put back".to_string());
            }
            tick();
            expect(&mut failures, "seen", "", "after an ambient entity left and joined");
            READDED.store(scenery, Ordering::Relaxed);
        }
        None => failures.push("the test zoo has no ambient entity".to_string()),
    }

    // A month rolls over on the tick after the date passes into it.
    let game = globals().ztgamemgr();
    let date = game.date_bytes();
    let mut month_end = [0u8; 0x10];
    for (field, value) in [2001u16, 1, 3, 31, 23, 59, 59, 999].into_iter().enumerate() {
        month_end[field * 2..][..2].copy_from_slice(&value.to_le_bytes());
    }
    game.set_date_bytes(month_end);
    game.update_sim(1);
    game.update_sim(1);
    tick();
    expect(&mut failures, "months", "2001-2-1", "after the month rolled over");
    game.set_date_bytes(date);

    // Loading drops what was queued and raises nothing of its own.
    let _ = execute_lua("seen = {}");
    let queued = readd();
    running(true);
    let loaded = run_load_live_zoo(&mut None);
    running(true);
    tick();
    expect(&mut failures, "seen", "", "after loading a zoo");
    if !(readded && queued && loaded) {
        failures.push(format!("re-adding gave {readded} and {queued}, and reloading {loaded}"));
    }

    running(was_running != 0);
    events::clear();
    reset_console();
    // Not counted: a hook an earlier test also installed is listed twice.
    set_enabled_count(false, |module, _| module.ends_with("command_console::zoo_console"));
    let left_on = command_console::zoo_console::status();
    if left_on.iter().any(|&(_, enabled)| enabled) {
        failures.push(format!("the hook is still installed: {left_on:?}"));
    }

    finish_test(test_name, failures, failure_log)
}

/// A client on its own thread talks to a server inside the game, while this (the game) thread runs what arrives.
pub(crate) fn run_scripting_console_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_CONSOLE_LIVE";
    let timeout = Duration::from_secs(10);
    let mut failures = Vec::new();

    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(err) => return finish_test(test_name, vec![format!("cannot bind a port: {err}")], failure_log),
    };
    let address = listener.local_addr().expect("a bound listener has an address");
    let requests = command_console::request_sender();
    thread::spawn(move || command_console::server::serve(listener, requests));

    let long = "0123456789".repeat(500);
    let cases = [
        ("return ping()".to_string(), true, "pong".to_string()),
        ("error('over the wire', 0)".to_string(), false, "over the wire".to_string()),
        (format!("return '{long}'"), true, long),
    ];
    let sent = cases.clone();
    let client = thread::spawn(move || -> std::io::Result<Vec<Response>> {
        let mut stream = TcpStream::connect(address)?;
        stream.set_read_timeout(Some(timeout))?;
        sent.iter()
            .map(|(code, ..)| {
                write_request(&mut stream, code)?;
                read_response(&mut stream)
            })
            .collect()
    });

    let started = Instant::now();
    while !client.is_finished() && started.elapsed() < 2 * timeout {
        command_console::call_next_command();
        thread::sleep(Duration::from_millis(1));
    }

    match client.is_finished().then(|| client.join()) {
        Some(Ok(Ok(responses))) => {
            for ((code, ok, text), response) in cases.iter().zip(responses) {
                let matches = if *ok { response.text == *text } else { response.text.contains(text) };
                if response.ok != *ok || !matches {
                    failures.push(format!("{code:?} gave {response:?}, expected ok={ok} with {text:?}"));
                }
            }
        }
        Some(Ok(Err(err))) => failures.push(format!("the client failed: {err}")),
        Some(Err(_)) => failures.push("the client panicked".to_string()),
        None => failures.push("the client did not finish".to_string()),
    }

    finish_test(test_name, failures, failure_log)
}

/// The console's `updateSim` hook, installed here as `lib.rs` installs it, runs what is queued.
pub(crate) fn run_scripting_console_hook_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_CONSOLE_HOOK_LIVE";
    let mut failures = Vec::new();

    // Otherwise the hook's first run listens on the configured port, which another program may hold.
    command_console::start_server(|| "127.0.0.1:0".to_string());
    command_console::zoo_console::init();
    let status = command_console::zoo_console::status();
    // Without the hook the call below reaches the battery's own `updateSim` detour, which would re-enter the battery.
    if status.is_empty() || !status.iter().all(|&(_, enabled)| enabled) {
        return finish_test(test_name, vec![format!("the hook is not installed: {status:?}")], failure_log);
    }

    // `updateSim` returns at once for an app that holds the simulation, so only the queue is run.
    let mut app = vec![0u32; 0x500 / 4];
    app[0x440 / 4] = 1;
    let reply = command_console::submit("return ping()".to_string());
    unsafe { UPDATE_SIM.hooked()(app.as_ptr(), 0) };

    let switched = set_enabled_count(false, |module, _| module.ends_with("command_console::zoo_console"));
    if switched != status.len() {
        failures.push(format!("switched off {switched} of the hook's {} detours", status.len()));
    }
    match reply.try_recv() {
        Ok(Response { ok: true, text }) if text == "pong" => {}
        got => failures.push(format!("the queued request gave {got:?}")),
    }

    finish_test(test_name, failures, failure_log)
}

/// Mods' scripts in their own states, run on the game thread.
pub(crate) fn run_scripting_mod_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_MOD_LIVE";
    let mut failures = Vec::new();

    let cases: [(&str, &str, Option<&str>); 6] = [
        ("live.good", "shared = 1 assert(require('@openzt').version == 1) assert(require('./helper') == 'help') print(shared)", None),
        ("live.failing", "error('broken')", Some("broken")),
        ("live.looping", "while true do pcall(function() while true do end end) end", Some("time budget")),
        ("live.hoarding", "kept = {} while true do kept[#kept + 1] = string.rep('x', 65536) .. #kept end", Some("memory")),
        ("live.escaping", "require('../../secret')", Some("error requiring module")),
        ("live.after", "assert(shared == nil and io == nil and os == nil and loadstring == nil and getfenv == nil)", None),
    ];
    for (mod_id, main, _) in cases {
        // The memory limit must be what stops a script which fills it, so only the looping one gets a short budget.
        mod_scripts::queue(mod_id, [("scripts/main.luau", main.as_bytes()), ("scripts/helper.luau", "return 'help'".as_bytes())]);
        let budget = if mod_id == "live.looping" { Duration::from_millis(100) } else { Duration::from_secs(60) };
        mod_scripts::run_queued_within(budget);
    }
    for (mod_id, _, disabled_for) in cases {
        match (mod_scripts::status(mod_id), disabled_for) {
            (Some(Ok(())), None) => {}
            (Some(Err(e)), Some(reason)) if e.contains(reason) => {}
            (status, _) => failures.push(format!("{mod_id}: expected {disabled_for:?}, got {status:?}")),
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_scripting_luau_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_LUAU_LIVE";
    let mut failures = Vec::new();

    let version = execute_lua("return _VERSION");
    if !version.as_ref().is_ok_and(|version| version.starts_with("Luau")) {
        failures.push(format!("_VERSION is {version:?}"));
    }

    // STRING_ID is in the game's own language DLLs.
    const STRING_ID: u32 = 9211;
    let game_string = load_string_by_id(STRING_ID);
    match &game_string {
        Some(expected) => {
            // Parenthesised to take the string alone.
            let got = execute_lua(&format!("return (get_string({STRING_ID}))"));
            if got.as_ref() != Ok(expected) {
                failures.push(format!("get_string({STRING_ID}) gave {got:?}, expected {expected:?}"));
            }
        }
        None => failures.push(format!("the game has no string {STRING_ID}")),
    }

    let globals = execute_lua("return _G");
    if !globals.as_ref().is_ok_and(|g| g.contains("_G = <cycle>") && g.contains("ping = <function>") && !g.contains("truncated")) {
        failures.push(format!("_G gave {globals:?}"));
    }

    let cases = [
        ("return ping()", "pong"),
        ("print('printed', ping()) return 1, nil", "printed\tpong\n1\tnil"),
        ("local x = 1", ""),
        // The game runs the x87 unit at 24-bit precision; the VM's doubles must not be rounded to it.
        ("local a, b = tonumber('16777216'), tonumber('1') return a + b", "16777217"),
        ("local a, b = tonumber('0.1'), tonumber('0.2') return a + b", "0.30000000000000004"),
        ("local ok, err = pcall(error, 'boom', 0) return `{ok} {err}`", "false boom"),
        ("return (pcall(get_string))", "false"),
        // A failed lookup raises, and the command's message reaches the script.
        ("local ok, err = pcall(get_string, 4294967295) return ok, string.find(tostring(err), 'not found', 1, true) ~= nil", "false\ttrue"),
        ("local kept = {} for i = 1, 50000 do kept[i] = { tostring(i) } end kept = nil collectgarbage() return 'collected'", "collected"),
    ];
    for (code, expected) in cases {
        let got = execute_lua(code);
        if got.as_deref() != Ok(expected) {
            failures.push(format!("{code:?} gave {got:?}, expected {expected:?}"));
        }
    }

    for (code, expected) in [("error('uncaught')", "uncaught"), ("get_string()", "bad argument"), ("return (", "syntax error"), ("get_extension('no.such')", "No extension 'no.such'")] {
        let got = execute_lua(code);
        if !got.as_ref().is_err_and(|err| err.contains(expected)) {
            failures.push(format!("{code:?} gave {got:?}, expected an error containing {expected:?}"));
        }
    }

    let after = execute_lua("return ping()");
    if after.as_deref() != Ok("pong") {
        failures.push(format!("the state is unusable after errors: {after:?}"));
    }

    // The interrupt and the memory limit, with the errors they raise unwinding through Luau on the game thread.
    let (short, long) = (Duration::from_millis(100), Duration::from_secs(60));
    for (code, budget, expected) in [
        ("while true do end", short, "time budget"),
        ("while true do pcall(function() while true do end end) end", short, "time budget"),
        ("local t = {} while true do t[#t + 1] = string.rep('x', 65536) .. #t end", long, "memory"),
        ("kept = {} while true do kept[#kept + 1] = { #kept } end", long, "state was reset"),
    ] {
        let got = execute_within(code, budget);
        if !got.as_ref().is_err_and(|err| err.contains(expected)) {
            failures.push(format!("{code:?} gave {got:?}, expected an error containing {expected:?}"));
        }
        let after = execute_lua("return ping(), kept");
        if after.as_deref() != Ok("pong\tnil") {
            failures.push(format!("the state is unusable after {code:?}: {after:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
