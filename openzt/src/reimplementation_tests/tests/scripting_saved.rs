//! Live checks of `zoo.saved`: mods' state through a save and a load, for mods which run, are disabled, have failed or
//! aren't installed.

use std::path::{Path, PathBuf};

use openzt_detour::generated::{bfapp::LOAD_STRING, ztui_gameopts::START_NEW_GAME};

use super::scripting_changes::{check, set_running};
use crate::{
    globals::get_module_base,
    resource_manager::openzt_mods::loading::add_new_mod_id,
    reimplementation_tests::{
        battery::detour_zoo_main::run_load_live_zoo,
        harness::finish_test,
        scenario_dialog_recorder,
        sim_script::{load_zoo_file, save_zoo_file},
    },
    save_trailer::{self, Trailer},
    scripting::{events, mod_scripts, reset_console, saved},
    string_registry::GLOBAL_BFAPP,
    util::get_from_memory,
    vanilla_string::c_string_bytes,
};

const GAME_MGR_RVA: u32 = 0x0023_8048;
const GAME_MGR_ZOO_STATUS: u32 = 0x10;

const RUNNING: &str = "live.saved.running";
const LOOPING: &str = "live.saved.looping";
const BROKEN: &str = "live.saved.broken";
const DISABLED: &str = "live.saved.disabled";
const ABSENT: &str = "live.saved.absent";
/// Counted as a loaded mod, which stays so.
const CAPPER: &str = "live.saved.capper";
const MAX_GUESTS: u32 = 0x68;

/// Fills its table at a new month, and reports what of it a load gave back.
const RUNNING_MAIN: &str = "
local zoo = require('@openzt')
local saved = zoo.saved({ visits = 0, report = 'none' })

zoo.on('month_started', function()
    local exhibits = zoo.exhibits()
    local exhibit = exhibits[#exhibits]
    local animal = zoo.animals()[1]
    saved.visits += 1
    saved.exhibit, saved.exhibit_name, saved.exhibit_tile = exhibit, exhibit:name(), exhibit:tiles()[1]
    saved.animal, saved.animal_id, saved.animal_type = animal, animal:id(), animal:type()
    saved.list = { animal, { exhibit = exhibit } }
end)

zoo.on('zoo_loaded', function()
    if saved.visits == 0 then
        saved.report = 'new'
        return
    end
    local ok, e = pcall(function()
        assert(saved.visits == 1, `{saved.visits} visits`)
        assert(saved.animal:exists() and saved.animal:id() == saved.animal_id, 'the animal')
        assert(saved.animal == zoo.entity(saved.animal_id) and saved.list[1] == saved.animal, 'the animal handle')
        assert(saved.animal_type == saved.animal:type(), 'the type')
        assert(saved.exhibit:exists() and saved.exhibit == saved.list[2].exhibit, 'the exhibit')
        assert(saved.exhibit:name() == saved.exhibit_name, `the exhibit is {saved.exhibit:name()}`)
        local tile = saved.exhibit:tiles()[1]
        assert(tile.x == saved.exhibit_tile.x and tile.y == saved.exhibit_tile.y, 'its tile')
        local found = false
        for _, exhibit in zoo.exhibits() do
            found = found or exhibit == saved.exhibit
        end
        assert(found, 'the exhibit is not listed under its identity')
    end)
    saved.report = ok and 'restored' or tostring(e)
end)
";

/// Changes its table, then exceeds the time budget and is disabled.
const LOOPING_MAIN: &str = "
local zoo = require('@openzt')
local saved = zoo.saved({ report = 'none' })
zoo.on('month_started', function()
    saved.report = 'before looping'
    while true do end
end)
";

const BROKEN_MAIN: &str = "
require('@openzt').saved({ report = 'from a failing script' })
error('broken')
";

fn run_mod(mod_id: &str, main: &str) {
    mod_scripts::queue(mod_id, [("scripts/main.luau", main.as_bytes())]);
    mod_scripts::run_queued_within(std::time::Duration::from_secs(60));
}

fn month_started() {
    let manager: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + GAME_MGR_RVA);
    events::month_started(manager + GAME_MGR_ZOO_STATUS);
    events::deliver_all();
}

fn trailer_of(path: &Path) -> Result<(Vec<u8>, Trailer), String> {
    let file = std::fs::read(path).map_err(|e| e.to_string())?;
    let (length, trailer) = save_trailer::decode(&file).ok_or_else(|| format!("{} has no trailer", path.display()))?;
    Ok((file[..length].to_vec(), trailer))
}

/// The text of each dialog recorded as `confirm <string id> <flag>`.
fn dialog_texts(dialogs: &[String]) -> Vec<String> {
    dialogs
        .iter()
        .filter_map(|dialog| dialog.split(' ').nth(1)?.parse::<u32>().ok())
        .map(|id| {
            let mut buffer = [0u8; 1024];
            unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) };
            String::from_utf8_lossy(&c_string_bytes(buffer.as_ptr() as u32)).into_owned()
        })
        .collect()
}

/// Loads `path` and runs the tick which follows, returning the dialogs that tick showed.
fn load_and_tick(path: &Path) -> Result<Vec<String>, String> {
    load_zoo_file(path)?;
    set_running(1);
    scenario_dialog_recorder::begin_capture();
    events::deliver_all();
    Ok(dialog_texts(&scenario_dialog_recorder::end_capture()))
}

/// Writes a zoo with the running mod's data, and the same under a disabled, a failed and an absent mod.
fn write_zoo(path: &Path, failures: &mut Vec<String>) -> Result<Trailer, String> {
    run_mod(RUNNING, RUNNING_MAIN);
    run_mod(LOOPING, LOOPING_MAIN);
    month_started();
    match mod_scripts::status(LOOPING) {
        Some(Err(e)) if e.contains("time budget") => {}
        status => failures.push(format!("the looping mod: {status:?}")),
    }
    check(
        failures,
        "the console's table",
        "console_saved = zoo.saved({ note = 'none' })
        console_saved.note = 'from the console'
        console_saved.exhibit = zoo.exhibits()[1]
        old_exhibit, old_animal = console_saved.exhibit, zoo.animals()[1]",
    );
    save_zoo_file(path)?;
    let (world, mut trailer) = trailer_of(path)?;
    let ids: Vec<&str> = trailer.state.mods.keys().map(String::as_str).collect();
    if ids != ["", LOOPING, RUNNING] {
        failures.push(format!("the zoo holds the data of {ids:?}"));
    }
    if trailer.state.exhibits.is_empty() {
        failures.push("the zoo holds no exhibit's position".to_string());
    }
    if saved::text_in(LOOPING, "report").as_deref() != Some("before looping") {
        failures.push("the disabled handler's mod did not keep what it had written".to_string());
    }

    let data = trailer.state.mods.get(RUNNING).cloned().ok_or("the running mod saved nothing")?;
    for mod_id in [ABSENT, BROKEN, DISABLED] {
        trailer.state.mods.insert(mod_id.to_string(), data.clone());
    }
    let mut file = world;
    file.extend(trailer.encode().ok_or("an empty trailer")?);
    std::fs::write(path, file).map_err(|e| e.to_string())?;
    Ok(trailer)
}

fn check_saved_state(first: &Path, second: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    let written = write_zoo(first, failures)?;
    mod_scripts::unload(LOOPING);
    run_mod(LOOPING, "error('broken again')");
    run_mod(BROKEN, BROKEN_MAIN);

    let shown = load_and_tick(first)?;
    match shown.as_slice() {
        [text] if text.contains(ABSENT) && text.contains("discard") && !text.contains(DISABLED) && !text.contains(BROKEN) && !text.contains(RUNNING) => {}
        shown => failures.push(format!("loading showed {shown:?}")),
    }
    scenario_dialog_recorder::begin_capture();
    events::deliver_all();
    let again = scenario_dialog_recorder::end_capture();
    if !again.is_empty() {
        failures.push(format!("the next tick showed {again:?}"));
    }
    check(
        failures,
        "the console's table after a load",
        "assert(console_saved.note == 'from the console', console_saved.note)
        assert(not old_exhibit:exists() and not old_animal:exists(), 'handles from before the load')
        assert(console_saved.exhibit:exists() and console_saved.exhibit ~= old_exhibit, 'the saved exhibit')
        console_saved.stale = old_animal",
    );

    save_zoo_file(second)?;
    let (_, trailer) = trailer_of(second)?;
    let report = saved::text_in(RUNNING, "report");
    if report.as_deref() != Some("restored") {
        failures.push(format!("the running mod's data: {report:?}"));
    }
    if trailer.state.mods.contains_key(ABSENT) {
        failures.push("the absent mod's data was saved again".to_string());
    }
    for mod_id in [BROKEN, DISABLED, LOOPING] {
        if trailer.state.mods.get(mod_id).map(|data| &data.data) != written.state.mods.get(mod_id).map(|data| &data.data) {
            failures.push(format!("the data of {mod_id} was not kept as it was"));
        }
    }

    let shown = load_and_tick(second)?;
    if !shown.is_empty() {
        failures.push(format!("loading a zoo saved without the absent mod showed {shown:?}"));
    }
    check(
        failures,
        "a handle saved stale",
        "assert(console_saved.stale ~= nil and not console_saved.stale:exists(), 'the stale handle')
        table.clear(console_saved)",
    );
    Ok(())
}

fn max_guests() -> i32 {
    let manager: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + GAME_MGR_RVA);
    get_from_memory(manager + GAME_MGR_ZOO_STATUS + MAX_GUESTS)
}

/// A cap on the guests a script set is saved as data of its mod, applied after a load unless the mod is disabled or
/// gone, and dropped with the mod. The trailer lists the enabled mods.
fn check_max_guests(path: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    if !run_load_live_zoo(&mut None) {
        return Err("could not reload the test zoo".to_string());
    }
    set_running(1);
    let default = max_guests();
    let cap = default + 234;
    check(failures, "capping the guests", &format!("zoo.status.set_max_guests({cap})"));
    save_zoo_file(path)?;
    let (world, trailer) = trailer_of(path)?;
    if trailer.state.mods.get("").and_then(|data| data.max_guests) != Some(cap) {
        failures.push(format!("the zoo holds {:?}, not the console's cap {cap}", trailer.state.mods));
    }
    if trailer.mods.get(CAPPER).map(String::as_str) != Some("1.0.0") || [DISABLED, ABSENT].iter().any(|mod_id| trailer.mods.contains_key(*mod_id)) {
        failures.push(format!("the zoo lists the mods {:?}", trailer.mods));
    }

    for (owner, applied, kept) in [("", cap, true), (CAPPER, cap, true), (DISABLED, default, true), (ABSENT, default, false)] {
        let mut owned = trailer.clone();
        owned.state.mods.clear();
        owned.state.mods.insert(owner.to_string(), saved::ModData { version: "1.0.0".into(), data: Vec::new(), max_guests: Some(cap) });
        let mut file = world.clone();
        file.extend(owned.encode().ok_or("an empty trailer")?);
        // With a game running and, as from the main menu, without one.
        for running in [1, 0] {
            std::fs::write(path, &file).map_err(|e| e.to_string())?;
            set_running(running);
            let shown = load_and_tick(path)?;
            if max_guests() != applied {
                failures.push(format!("a cap of `{owner}` loaded with running {running} gives {}, not {applied}", max_guests()));
            }
            if shown.iter().any(|text| text.contains(ABSENT)) == kept {
                failures.push(format!("a cap of `{owner}`: loading showed {shown:?}"));
            }
        }
        save_zoo_file(path)?;
        let (_, again) = trailer_of(path)?;
        let held = again.state.mods.get(owner).and_then(|data| data.max_guests);
        if held != kept.then_some(cap) {
            failures.push(format!("a cap of `{owner}` was saved again as {held:?}"));
        }
    }

    unsafe { START_NEW_GAME.hooked()(c"freeform/beach.scn".as_ptr(), 75_000) };
    if max_guests() != default {
        failures.push(format!("a new game has the cap {}, not {default}", max_guests()));
    }
    Ok(())
}

/// A table a script holds is still the one saved after a new game and after a load.
fn check_held_tables(path: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    if !run_load_live_zoo(&mut None) {
        return Err("could not reload the test zoo".to_string());
    }
    set_running(1);
    check(
        failures,
        "holding tables",
        "held = zoo.saved({ seen = {} })
        seen = held.seen
        seen.first, held.extra = true, { n = 1 }
        extra = held.extra",
    );
    save_zoo_file(path)?;

    unsafe { START_NEW_GAME.hooked()(c"freeform/beach.scn".as_ptr(), 75_000) };
    set_running(1);
    events::deliver_all();
    check(failures, "a held table in a new game", "assert(held.seen == seen and seen.first == nil and held.extra == nil) seen.new = true");

    load_and_tick(path)?;
    check(
        failures,
        "a held table after a load",
        "assert(held.seen == seen and seen.first and seen.new == nil)
        assert(held.extra ~= extra and held.extra.n == 1)
        seen.later = true",
    );
    save_zoo_file(path)?;
    load_and_tick(path)?;
    check(failures, "a held table which was saved", "assert(held.seen == seen and seen.first and seen.later) table.clear(held)");
    Ok(())
}

/// With no mod holding data, a zoo which had none is saved without any.
fn check_nothing_to_record(path: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    if !run_load_live_zoo(&mut None) {
        return Err("could not reload the test zoo".to_string());
    }
    save_zoo_file(path)?;
    let file = std::fs::read(path).map_err(|e| e.to_string())?;
    let state = save_trailer::decode(&file).map(|(_, trailer)| trailer.state).unwrap_or_default();
    if state != Default::default() {
        failures.push(format!("a zoo with no mod data was saved with {:?}", state.mods.keys()));
    }
    Ok(())
}

/// `SCRIPTING_SAVED_LIVE`: saved tables, with their handles, come back from a save; a disabled or failed mod keeps its
/// data; an absent mod's is named to the player and dropped; and a zoo with none gets none.
pub(crate) fn run_scripting_saved_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_SAVED_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let was_running = set_running(1);
    events::clear();
    reset_console();
    let installed = [RUNNING, LOOPING, BROKEN, DISABLED];
    installed.iter().for_each(|mod_id| saved::add_installed(mod_id, "1.0.0"));
    let paths: [PathBuf; 2] = ["first", "second"].map(|name| std::env::temp_dir().join(format!("openzt_saved_{name}_{}.zoo", std::process::id())));

    let result = check_saved_state(&paths[0], &paths[1], &mut failures);
    installed.iter().for_each(|mod_id| {
        mod_scripts::unload(mod_id);
        saved::forget_installed(mod_id);
    });
    reset_console();
    add_new_mod_id(CAPPER);
    saved::add_installed(CAPPER, "1.0.0");
    saved::add_installed(DISABLED, "1.0.0");
    let result = result.and_then(|()| check_max_guests(&paths[0], &mut failures));
    saved::forget_installed(DISABLED);
    reset_console();
    let result = result.and_then(|()| check_held_tables(&paths[0], &mut failures));
    reset_console();
    if let Err(e) = result.and_then(|()| check_nothing_to_record(&paths[0], &mut failures)) {
        failures.push(e);
    }
    paths.iter().for_each(|path| {
        let _ = std::fs::remove_file(path);
    });
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    set_running(was_running);
    events::clear();
    finish_test(test_name, failures, failure_log)
}
