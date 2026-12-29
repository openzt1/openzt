//! Live checks of `zoo.behavior`: a mod patches behaviour sets calling script functions into an animal's `.ai` file, and
//! the game's own behaviour sets run them.

use std::ffi::CString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use openzt_detour::generated::{
    bfaimgr::UPDATE as BFAIMGR_UPDATE,
    bfbehaviorset::{CLEAR, EXECUTE, LOAD_0, SET_NAME},
};

use super::scripting_changes::{check, set_running};
use crate::{
    bfbehaviorset::live_support as sets,
    globals::{get_module_base, globals},
    reimplementation_tests::{
        battery::detour_zoo_main::run_load_live_zoo,
        harness::finish_test,
        sim_script::{load_zoo_file, save_zoo_file},
    },
    resource_manager::{mod_config::get_openzt_config, openzt_mods::load_open_zt_mod, ztd::ZtdArchive},
    scripting::{events, execute_lua, mod_scripts, reset_console, set_time_budget},
    type_setters::{is_cast_class, UNIT_TAG_RVA},
    util::{get_from_memory, save_to_memory, virtual_method},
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
/// The entity's AI time slot and its behaviour countdown.
const ENTITY_TIMERS: [u32; 2] = [0x148, 0x14c];
const AI_MGR_RVA: u32 = 0x0023_8098;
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

const REMOVERS: &str = "
zoo = require('@openzt')
ticks, notes = {}, {}
zoo.behavior('count', function(unit)
    ticks[unit:id()] = (ticks[unit:id()] or 0) + 1
    return 'running'
end)
zoo.behavior('remove', function(unit, call)
    local victim = zoo.entity(call:number(1))
    victim:remove()
    victim:remove()
    table.insert(notes, `{victim:exists()}`)
    return 'next'
end)
zoo.behavior('fire', function(unit, call)
    local victim = zoo.entity(call:number(1))
    victim:fire()
    table.insert(notes, `{victim:exists()}`)
    return 'next'
end)
zoo.behavior('spawn', function()
    spawned = place('keeper')
    table.insert(notes, `{zoo.entity(spawned) ~= nil}`)
    return 'next'
end)
zoo.behavior('permanent', function()
    for _, scenery in zoo.entities('scenery') do
        if not scenery:type():get('deletable') then
            local ok, e = pcall(scenery.remove, scenery)
            table.insert(notes, `{not ok and string.find(tostring(e), 'permanent', 1, true) ~= nil}`)
            break
        end
    end
    return 'next'
end)
zoo.behavior('rename', function(unit)
    scenery_count = #zoo.entities('scenery')
    unit:set_name('George W')
    table.insert(notes, `{#zoo.entities('scenery') == scenery_count}`)
    return 'next'
end)
function male(class)
    for _, kind in zoo.types(class) do
        if kind:subtype_name() == 'm' then
            return kind
        end
    end
    error(`there is no male {class}`)
end
function place(class, kind)
    local origin = zoo.guests()[1]:tile()
    kind = kind or zoo.types(class)[1]
    for reach = 1, 20 do
        for x = -reach, reach do
            for y = -reach, reach do
                local made = zoo.spawn(kind, { x = origin.x + x, y = origin.y + y })
                if made then
                    return made:id()
                end
            end
        end
    end
    error(`nowhere to place a {class}`)
end";

fn evaluate(code: &str) -> Result<String, String> {
    execute_lua(code).map_err(|e| format!("`{code}`: {e}"))
}

fn place(class: &str) -> Result<u32, String> {
    let id = evaluate(&format!("return place('{class}')"))?;
    id.parse().map_err(|_| format!("the ID of a {class}: {id}"))
}

/// Gives the unit with `id` a set whose one call is `call`, due at the next tick of the world.
fn give_call(id: u32, call: &str) -> Result<u32, String> {
    let unit = entity_with_id(id);
    if unit == 0 {
        return Err(format!("there is no unit {id}"));
    }
    let set = rename_set(unit, "openztRemoval");
    sets::push_list(set, call.as_bytes());
    sets::set_flags(set, [0, 1, 0, 0, 1]);
    for offset in ENTITY_TIMERS {
        save_to_memory(unit + offset, 0u32);
    }
    Ok(set)
}

/// One `BFAIMgr::update`, which updates every entity of the world.
fn tick_world() {
    let manager: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + AI_MGR_RVA);
    // SAFETY: the game's AI manager is live, and this runs on the game thread.
    unsafe { BFAIMGR_UPDATE.hooked()(manager as *const u32, 55) };
}

fn expect_value(failures: &mut Vec<String>, what: &str, code: &str, expected: &str) {
    let got = evaluate(code);
    if got.as_deref() != Ok(expected) {
        failures.push(format!("{what}: `{code}` is {got:?}, not {expected:?}"));
    }
}

/// A behaviour function removes a unit the world's update has yet to reach, or has passed. Every other unit is still
/// updated once, and the removed one goes when they all have been.
fn check_removal(failures: &mut Vec<String>, what: &str, remove_newest: bool) -> Result<(), String> {
    check(failures, "registering", REMOVERS);
    let older = place("keeper")?;
    let remover = place("keeper")?;
    let skipped = place("keeper")?;
    let newest = place("keeper")?;
    let victim = if remove_newest { newest } else { older };
    for id in [older, skipped, newest] {
        give_call(id, "console.count()")?;
    }
    give_call(remover, &format!("console.remove({victim})"))?;
    tick_world();

    expect_value(failures, what, "return table.concat(notes, ' ')", "true");
    for (name, id) in [("older", older), ("skipped", skipped), ("newest", newest)] {
        expect_value(failures, &format!("{what}: ticks of the {name} unit"), &format!("return ticks[{id}]"), "1");
    }
    expect_value(failures, what, &format!("return require('@openzt').entity({victim}) == nil"), "true");
    reset_console();
    Ok(())
}

/// The other writers a behaviour function has which add to the world's entities or remove from them.
fn check_other_writers(failures: &mut Vec<String>) -> Result<(), String> {
    check(failures, "registering", REMOVERS);
    let [firer, fired, spawner, refused] = [place("keeper")?, place("keeper")?, place("keeper")?, place("keeper")?];
    let cheat = evaluate("return place('maintenance_worker', male('maintenance_worker'))")?;
    let cheat: u32 = cheat.parse().map_err(|_| format!("the ID of a maintenance worker: {cheat}"))?;
    give_call(firer, &format!("console.fire({fired})"))?;
    give_call(spawner, "console.spawn()")?;
    give_call(refused, "console.permanent()")?;
    give_call(cheat, "console.rename()")?;
    tick_world();

    // Fired, spawned, refused and renamed, in the order their units were made.
    expect_value(failures, "the other writers", "return table.concat(notes, ' ')", "true true true true");
    expect_value(failures, "fire", &format!("return require('@openzt').entity({fired}) == nil"), "true");
    expect_value(failures, "spawn", "return require('@openzt').entity(spawned) ~= nil", "true");
    expect_value(failures, "the George W cheat", "return #require('@openzt').entities('scenery') < scenery_count", "true");
    reset_console();
    Ok(())
}

/// Removals a function asked for outside the world's update, which leaves them queued.
fn check_queue(failures: &mut Vec<String>) -> Result<(), String> {
    check(failures, "registering", REMOVERS);
    let remover = place("keeper")?;
    let gone = place("keeper")?;
    execute(give_call(remover, &format!("console.remove({gone})"))?);
    expect_value(failures, "a queued removal", &format!("return require('@openzt').entity({gone}) ~= nil"), "true");
    check(failures, "removing it first", &format!("zoo.entity({gone}):remove() assert(zoo.entity({gone}) == nil)"));
    tick_world();

    let guest = evaluate("return require('@openzt').guests()[1]:id()")?;
    let remover = place("keeper")?;
    execute(give_call(remover, &format!("console.remove({guest})"))?);
    if !run_load_live_zoo(&mut None) {
        return Err("could not load the test zoo again".to_string());
    }
    set_running(1);
    tick_world();
    expect_value(failures, "a removal queued before a load", &format!("return require('@openzt').entity({guest}) ~= nil"), "true");
    reset_console();
    Ok(())
}

fn run_removal(failures: &mut Vec<String>) -> Result<(), String> {
    check_removal(failures, "removing an earlier entity", false)?;
    check_removal(failures, "removing the newest entity", true)?;
    check_other_writers(failures)?;
    check_queue(failures)
}

/// `SCRIPTING_BEHAVIOR_REMOVAL_LIVE`: entities a behaviour function removes leave the world once its units have all been
/// updated.
pub(crate) fn run_scripting_behavior_removal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_BEHAVIOR_REMOVAL_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let was_running = set_running(1);
    events::clear();
    reset_console();
    if let Err(e) = run_removal(&mut failures) {
        failures.push(e);
    }
    reset_console();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    set_running(was_running);
    events::clear();
    finish_test(test_name, failures, failure_log)
}
