//! Live checks of `zoo.behavior`: a mod patches behaviour sets calling script functions into an animal's `.ai` file, and
//! the game's own behaviour sets run them.

use std::ffi::CString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use openzt_detour::generated::bfbehaviorset::{CLEAR, EXECUTE, LOAD_0, SET_NAME};

use super::scripting_changes::{check, set_running};
use crate::{
    bfbehaviorset::live_support as sets,
    globals::globals,
    reimplementation_tests::{
        battery::detour_zoo_main::run_load_live_zoo,
        harness::finish_test,
        sim_script::{load_zoo_file, save_zoo_file},
    },
    resource_manager::{mod_config::get_openzt_config, openzt_mods::load_open_zt_mod, ztd::ZtdArchive},
    scripting::{events, execute_lua, mod_scripts, reset_console, set_time_budget},
    type_setters::{is_cast_class, UNIT_TAG_RVA},
    util::{get_from_memory, virtual_method},
    vanilla_string::VanillaString,
};

/// Names the save the vanilla check loads; `SCRIPTING_BEHAVIOR_LIVE` leaves it there.
const SAVE_VARIABLE: &str = "OPENZT_TEST_BEHAVIOR_SAVE";
const MOD: &str = "live_behavior";
const ENTITY_SET: u32 = 0x14;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ID: u32 = 0x124;
const SLOT_UPDATE: u32 = 0x28;
const TYPE_CONFIG_FILE: u32 = 0x80;
/// An argument of 32 bytes, one more than the game's parser holds.
const LONG_ARGUMENT: &str = "abcdefghijklmnopqrstuvwxyz012345";

const BEHAVIORS: &str = "
zoo = require('@openzt')
seen = {}
local function note(text) table.insert(seen, text) end
zoo.behavior('step', function(unit, call)
    if call.first_tick then
        call.data.ticks = 0
    end
    call.data.ticks += 1
    note(`{call:string(1)}{call.data.ticks}{if call.first_tick then 'f' else ''}`)
    return if call.data.ticks >= call:number(2) then 'next' else 'running'
end)
zoo.behavior('own', function(unit)
    local removed = pcall(unit.remove, unit)
    local walked = pcall(unit.walk_to, unit, unit:tile())
    local moved = pcall(unit.move_to, unit, unit:tile())
    note(`own:{unit:class()}:{removed}:{walked}:{moved}`)
    return 'next'
end)
zoo.behavior('stop', function() note('stop') return 'abort' end)
zoo.behavior('bad', function() note('bad') error('boom') end)
zoo.behavior('forever', function(unit, call)
    note(if call.first_tick then 'begun' else 'held')
    return 'running'
end)
zoo.behavior('spin', function() return 'running' end)";

/// The patched sets and their calls, in order.
const SETS: [(&str, &[&str]); 5] = [
    ("openztLoop", &["live_behavior.loop()", "console.step(never,1)"]),
    ("openztLive", &["live_behavior.mine()", "console.step(a,3)", "console.own()", "console.step(b,1)", "console.stop()", "console.step(never,1)"]),
    ("openztBad", &["console.bad()", "console.step(never,1)"]),
    ("openztLong", &["console.step(abcdefghijklmnopqrstuvwxyz012345,1)", "console.step(never,1)"]),
    ("openztHeld", &["console.forever()", "console.step(after,1)"]),
];

fn load_patch_mod(kind: &str) -> Result<(), String> {
    let meta = format!("name = \"{MOD}\"\ndescription = \"Behaviour test mod\"\nauthors = [\"OpenZT\"]\nmod_id = \"{MOD}\"\nversion = \"1.0.0\"\nztd_type = \"openzt\"\n");
    let mut patches = String::new();
    for (set, calls) in SETS {
        for (index, call) in calls.iter().enumerate() {
            patches.push_str(&format!(
                "[patches.{set}_{index}]\noperation = \"append_value\"\ntarget = \"animals/{kind}.ai\"\nsection = 'BehaviorSet\\{set}'\nkey = \"f\"\nvalue = \"{call}\"\n\n"
            ));
        }
    }
    let main = "local zoo = require('@openzt')
        zoo.behavior('mine', function() return 'next' end)
        zoo.behavior('loop', function() while true do end end)";
    let path = std::env::temp_dir().join(format!("openzt_{MOD}_{}.ztd", std::process::id()));
    let written = (|| -> anyhow::Result<()> {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&path)?);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, text) in [("meta.toml", meta.as_str()), ("defs/behaviors.toml", patches.as_str()), ("scripts/main.luau", main)] {
            writer.start_file(name, options)?;
            writer.write_all(text.as_bytes())?;
        }
        writer.finish()?;
        load_open_zt_mod(&mut ZtdArchive::new(&path)?, &path)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&path);
    written.map_err(|e| format!("could not load the mod: {e:#}"))?;
    mod_scripts::run_queued_within(std::time::Duration::from_secs(60));
    match mod_scripts::status(MOD) {
        Some(Ok(())) => Ok(()),
        status => Err(format!("the mod's script: {status:?}")),
    }
}

/// Reads the `.ai` file of the animal's type again. The game read it at startup, before this test's mod patched it.
fn read_configuration_again(animal: u32, kind: &str) -> Result<(), String> {
    let config = get_from_memory::<u32>(animal + ENTITY_TYPE) + TYPE_CONFIG_FILE;
    let path = CString::new(format!("animals/{kind}.ai")).map_err(|e| e.to_string())?;
    crate::bfconfigfile::release(config);
    if !crate::bfconfigfile::attempt(config, path.as_ptr() as u32) {
        return Err(format!("could not read {path:?} again"));
    }
    Ok(())
}

fn units() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start..world.entity_array_end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && is_cast_class(get_from_memory(entity + ENTITY_TYPE), UNIT_TAG_RVA))
        .collect()
}

fn entity_with_id(id: u32) -> u32 {
    globals().ztworldmgr().get_entity(id as i32, false) as u32
}

/// Empties the behaviour set of `entity` and names it `set`.
fn rename_set(entity: u32, set: &str) -> u32 {
    let address = entity + ENTITY_SET;
    let name = VanillaString::new(set);
    unsafe {
        CLEAR.hooked()(address as *const u32);
        SET_NAME.hooked()(address as *const u32, name.as_ptr() as *const i32);
    }
    address
}

/// [`rename_set`], with the calls the type's configuration lists for it.
fn start_set(entity: u32, set: &str) -> Result<u32, String> {
    let address = rename_set(entity, set);
    unsafe { LOAD_0.hooked()(address as *const u32) };
    let loaded: Vec<String> = sets::snapshot(address).list.iter().map(|call| String::from_utf8_lossy(call).into_owned()).collect();
    let expected = SETS.iter().find(|(name, _)| *name == set).map_or(&[][..], |(_, calls)| calls);
    if loaded != expected {
        return Err(format!("{set} loaded as {loaded:?}"));
    }
    Ok(address)
}

/// A tick of the set, returning whether it has nothing more to run.
fn execute(set: u32) -> bool {
    let mut done = 0u8;
    unsafe { EXECUTE.hooked()(set as *const u32, &mut done as *mut u8 as *const bool) };
    done != 0
}

fn expect_seen(failures: &mut Vec<String>, what: &str, expected: &str) {
    let got = execute_lua("local text = table.concat(seen, ' ') table.clear(seen) return text");
    if got.as_deref() != Ok(expected) {
        failures.push(format!("{what}: saw {got:?}, not {expected:?}"));
    }
}

fn check_results(animal: u32, failures: &mut Vec<String>) -> Result<(), String> {
    let set = start_set(animal, "openztLive")?;
    execute(set);
    expect_seen(failures, "the first tick", "a1f");
    execute(set);
    expect_seen(failures, "the second tick", "a2");
    execute(set);
    expect_seen(failures, "the third tick", "a3 own:animal:false:false:false b1f stop");
    let left = sets::snapshot(set);
    if !left.list.is_empty() || !left.name.is_empty() {
        failures.push(format!("abort left {left:?}"));
    }

    for attempt in ["first", "second"] {
        let set = start_set(animal, "openztBad")?;
        execute(set);
        expect_seen(failures, &format!("the {attempt} failure"), "bad");
        if !sets::snapshot(set).list.is_empty() {
            failures.push(format!("the {attempt} failure left calls"));
        }
    }

    let set = start_set(animal, "openztLong")?;
    execute(set);
    expect_seen(failures, LONG_ARGUMENT, "");
    if !sets::snapshot(set).list.is_empty() {
        failures.push("a long argument left calls".to_string());
    }

    let set = start_set(animal, "openztHeld")?;
    execute(set);
    execute(set);
    expect_seen(failures, "a running call", "begun held");
    let set = start_set(animal, "openztHeld")?;
    execute(set);
    expect_seen(failures, "the same call in a set started again", "begun");
    Ok(())
}

/// The unit of the loaded zoo whose current call is `name`.
fn unit_running(name: &str) -> Option<u32> {
    units().into_iter().find(|&unit| sets::snapshot(unit + ENTITY_SET).current_call.starts_with(name.as_bytes()))
}

/// With no mod having the name, the loaded set is dropped, and the unit goes on to other behaviour.
fn check_carries_on(failures: &mut Vec<String>) -> Result<(), String> {
    let unit = unit_running("console.forever").ok_or("no unit of the save is running the call")?;
    let set = unit + ENTITY_SET;
    let loaded = sets::snapshot(set);
    if loaded.list.len() != 2 {
        return Err(format!("the save holds {loaded:?}"));
    }
    execute(set);
    let after = sets::snapshot(set);
    if !after.list.is_empty() {
        failures.push(format!("the unknown call was not discarded: {after:?}"));
    }
    let id: u32 = get_from_memory(unit + ENTITY_ID);
    for tick in 0..2000 {
        let unit = entity_with_id(id);
        if unit == 0 {
            return Err(format!("the unit left the world at tick {tick}"));
        }
        // SAFETY: a live entity of the world, updated as the world updates it.
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, SLOT_UPDATE)(unit, 55) };
        let now = sets::snapshot(unit + ENTITY_SET);
        if !now.list.is_empty() {
            return Ok(());
        }
    }
    failures.push("the unit took up no other behaviour in 2000 ticks".to_string());
    Ok(())
}

/// A function which does not return is stopped, and its mod disabled with everything it registered.
fn check_runaway(animal: u32, failures: &mut Vec<String>) -> Result<(), String> {
    let set = start_set(animal, "openztLoop")?;
    set_time_budget(100);
    execute(set);
    set_time_budget(get_openzt_config().dev.script_time_budget_ms);
    expect_seen(failures, "after the runaway", "");
    match mod_scripts::status(MOD) {
        Some(Err(e)) if e.contains("time budget") => {}
        status => failures.push(format!("the mod after a runaway function: {status:?}")),
    }
    if !sets::snapshot(set).list.is_empty() {
        failures.push("the runaway function left calls".to_string());
    }
    let set = start_set(animal, "openztLive")?;
    execute(set);
    expect_seen(failures, "a set starting with the disabled mod's function", "");
    Ok(())
}

fn check_save(animal: u32, path: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    let set = start_set(animal, "openztHeld")?;
    execute(set);
    expect_seen(failures, "before the save", "begun");
    save_zoo_file(path)?;

    load_zoo_file(path)?;
    set_running(1);
    let unit = unit_running("console.forever").ok_or("the loaded zoo has no unit running the call")?;
    execute(unit + ENTITY_SET);
    expect_seen(failures, "after a load", "begun");

    reset_console();
    load_zoo_file(path)?;
    set_running(1);
    check_carries_on(failures)
}

/// The microseconds a tick of `call` takes each unit, over every unit of the zoo.
fn cost_of(units: &[u32], call: &str) -> f64 {
    const TICKS: usize = 200;
    for &unit in units {
        let set = rename_set(unit, "openztCost");
        sets::push_list(set, call.as_bytes());
        sets::set_flags(set, [0, 1, 0, 0, 1]);
        execute(set);
    }
    let started = Instant::now();
    for _ in 0..TICKS {
        for &unit in units {
            execute(unit + ENTITY_SET);
        }
    }
    started.elapsed().as_secs_f64() * 1e6 / (TICKS * units.len()) as f64
}

fn measure_cost(failures: &mut Vec<String>, failure_log: &mut Option<std::fs::File>) {
    check(failures, "registering again", BEHAVIORS);
    let units = units();
    if units.is_empty() {
        failures.push("the zoo has no units".to_string());
        return;
    }
    let built_in = cost_of(&units, "fKeepControl()");
    let script = cost_of(&units, "console.spin()");
    let line = format!(
        "Behaviour function cost over {} units: {script:.2} us a unit a tick ({:.2} ms a tick); the built-in fKeepControl {built_in:.2} us\n",
        units.len(),
        script * units.len() as f64 / 1000.0
    );
    tracing::info!("{line}");
    if let Some(log) = failure_log {
        let _ = log.write_all(line.as_bytes());
    }
}

fn run(failures: &mut Vec<String>, failure_log: &mut Option<std::fs::File>, path: &Path) -> Result<(), String> {
    let kind = execute_lua("return require('@openzt').animals()[1]:type():type_name()")?;
    load_patch_mod(&kind)?;
    events::clear();
    check(failures, "registering", BEHAVIORS);
    let id = execute_lua("return require('@openzt').animals()[1]:id()")?;
    let animal = entity_with_id(id.parse().map_err(|_| format!("an animal's ID: {id}"))?);
    read_configuration_again(animal, &kind)?;
    check_results(animal, failures)?;
    check_runaway(animal, failures)?;
    check_save(animal, path, failures)?;
    measure_cost(failures, failure_log);
    Ok(())
}

/// `SCRIPTING_BEHAVIOR_LIVE`: functions named by a patched `.ai` file are called from behaviour sets, their three
/// results move the set as a built-in's do, and a save holding such a call carries on without the function.
pub(crate) fn run_scripting_behavior_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_BEHAVIOR_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let was_running = set_running(1);
    events::clear();
    reset_console();
    let kept = std::env::var_os(SAVE_VARIABLE).map(PathBuf::from);
    let path = kept.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("openzt_behavior_{}.zoo", std::process::id())));

    if let Err(e) = run(&mut failures, failure_log, &path) {
        failures.push(e);
    }
    mod_scripts::unload(MOD);
    reset_console();
    if kept.is_none() {
        let _ = std::fs::remove_file(&path);
    }
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    set_running(was_running);
    events::clear();
    finish_test(test_name, failures, failure_log)
}

/// `SCRIPTING_BEHAVIOR_SAVE_LIVE`: the save `OPENZT_TEST_BEHAVIOR_SAVE` names, which holds a call of a script function,
/// carries on. Run with the detours off, this is vanilla loading it. Does nothing without the variable.
pub(crate) fn run_scripting_behavior_save_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_BEHAVIOR_SAVE_LIVE";
    let mut failures = Vec::new();
    let Some(path) = std::env::var_os(SAVE_VARIABLE).map(PathBuf::from).filter(|path| path.exists()) else {
        return finish_test(test_name, failures, failure_log);
    };
    match load_zoo_file(&path) {
        Ok(()) => {
            // Says which game ran the save: the port's, or with the detours off, vanilla's.
            let detours: Vec<_> = sets::detour_status().into_iter().chain(crate::ztaimgr::live_support::detour_status()).collect();
            let on = detours.iter().filter(|(_, enabled)| *enabled).count();
            if let Some(log) = failure_log {
                let _ = writeln!(log, "{test_name}: running the save with {on} of {} behaviour detours on", detours.len());
            }
            let was_running = set_running(1);
            if let Err(e) = check_carries_on(&mut failures) {
                failures.push(e);
            }
            set_running(was_running);
        }
        Err(e) => failures.push(e),
    }
    finish_test(test_name, failures, failure_log)
}
