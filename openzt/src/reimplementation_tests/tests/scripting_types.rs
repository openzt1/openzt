//! Live checks of what scripts write to entity types: `main.luau`'s writes hold in every zoo, later ones only in theirs.

use std::time::Duration;

use openzt_detour::generated::ztui_gameopts::START_NEW_GAME;

use super::scripting_changes::{check, set_running};
use crate::reimplementation_tests::{battery::detour_zoo_main::run_load_live_zoo, harness::finish_test};
use crate::scripting::{events, mod_scripts, reset_console, types_of_class};
use crate::util::{get_from_memory, virtual_method};

const MOD: &str = "live.types";

const AVAILABLE: u32 = 0xcc;
const SET_AVAILABLE_SLOT: u32 = 0x3c;

/// Adds to a building's upkeep and an item's effect, and locks the scenery type at `locked` of `zoo.types`.
fn main_script(locked: usize) -> String {
    format!(
        "local zoo = require('@openzt')
        local kind = zoo.types('building')[1]
        kind:set('upkeep', kind:get('upkeep') + 11)
        local item = zoo.types('item')[1]
        item:set('hunger_delta', item:get('hunger_delta') + 3)
        zoo.types('scenery')[{locked}]:set_available(false)"
    )
}

const BROKEN_MAIN: &str = "
local zoo = require('@openzt')
local kind = zoo.types('building')[1]
kind:set('upkeep', kind:get('upkeep') + 500)
error('broken')
";

fn run_mod(main: &str) {
    mod_scripts::queue(MOD, [("scripts/main.luau", main.as_bytes())]);
    mod_scripts::run_queued_within(Duration::from_secs(60));
}

/// That the types hold what the mod's `main.luau` wrote and nothing written since.
fn check_main_writes(failures: &mut Vec<String>, when: &str) {
    check(
        failures,
        when,
        "assert(kind:get('upkeep') == upkeep + 11, `the upkeep is {kind:get('upkeep')}, not {upkeep + 11}`)
        assert(item:get('hunger_delta') == delta + 3, `the item gives {item:get('hunger_delta')}, not {delta + 3}`)
        assert(not locked:is_available(), `{locked} is available`)",
    );
}

/// Writes as a handler would, which the next zoo is not to see.
fn write_later(failures: &mut Vec<String>) {
    check(failures, "a later write", "kind:set('upkeep', upkeep + 100) item:set('hunger_delta', delta + 50) locked:set_available(true)");
}

fn load(failures: &mut Vec<String>, running: u8) {
    set_running(running);
    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    set_running(1);
}

fn new_game() {
    set_running(1);
    unsafe { START_NEW_GAME.hooked()(c"freeform/beach.scn".as_ptr(), 75_000) };
}

fn set_available(entity_type: u32, available: bool) {
    // SAFETY: the address is a loaded entity type's.
    let set = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity_type, SET_AVAILABLE_SLOT) };
    unsafe { set(entity_type, u32::from(available)) };
}

fn is_available(entity_type: u32) -> bool {
    get_from_memory::<u8>(entity_type + AVAILABLE) != 0
}

/// The place in `zoo.types('scenery')` of a type which a load leaves locked, unlike those which the zoo's research or the
/// player's rewards unlock. The type is left available, for a script to lock. Earlier loads in the process have already
/// locked every such type, so it cannot be picked from those available now.
fn type_a_load_leaves_locked(failures: &mut Vec<String>) -> Option<usize> {
    let types = types_of_class("scenery");
    let available: Vec<bool> = types.iter().map(|&entity_type| is_available(entity_type)).collect();
    types.iter().for_each(|&entity_type| set_available(entity_type, false));
    let locked: Vec<bool> = types.iter().map(|&entity_type| !is_available(entity_type)).collect();
    load(failures, 1);
    let found = (0..types.len()).find(|&index| locked[index] && !is_available(types[index]));
    types.iter().zip(available).for_each(|(&entity_type, was)| set_available(entity_type, was));
    if let Some(index) = found {
        set_available(types[index], true);
    }
    found.map(|index| index + 1)
}

fn run(failures: &mut Vec<String>) {
    let Some(index) = type_a_load_leaves_locked(failures) else {
        failures.push("a load unlocks every scenery type".to_string());
        return;
    };
    check(
        failures,
        "the types as they are",
        &format!(
            "kind = zoo.types('building')[1]
            item = zoo.types('item')[1]
            locked = zoo.types('scenery')[{index}]
            upkeep, delta = kind:get('upkeep'), item:get('hunger_delta')
            assert(locked:is_available(), `{{locked}} is locked already`)"
        ),
    );
    run_mod(&main_script(index));
    if mod_scripts::status(MOD) != Some(Ok(())) {
        failures.push(format!("the mod's script: {:?}", mod_scripts::status(MOD)));
        return;
    }
    check_main_writes(failures, "after main.luau");

    write_later(failures);
    new_game();
    check_main_writes(failures, "after a new game");
    write_later(failures);
    load(failures, 1);
    check_main_writes(failures, "after a load during a game");
    write_later(failures);
    load(failures, 0);
    check_main_writes(failures, "after a load with no game running");

    run_mod(BROKEN_MAIN);
    check(failures, "a failed main.luau", "assert(kind:get('upkeep') == upkeep + 11, `the upkeep is {kind:get('upkeep')}`)");

    mod_scripts::unload(MOD);
    // Setting a game up reads the types again, with nothing left to apply to them. What a type's configuration does not
    // name, as this type's availability, is left as it is, so it and the item are put back here.
    new_game();
    check(
        failures,
        "without the mod",
        "assert(kind:get('upkeep') == upkeep, `the upkeep is {kind:get('upkeep')}, not {upkeep}`)
        locked:set_available(true)
        item:set('hunger_delta', delta)",
    );
}

/// `SCRIPTING_TYPES_LIVE`: a type write of `main.luau` survives a new game and loads, one made later does not, and a
/// failed script's writes are undone.
pub(crate) fn run_scripting_types_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_TYPES_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let was_running = set_running(1);
    events::clear();
    reset_console();
    run(&mut failures);
    mod_scripts::unload(MOD);
    reset_console();
    load(&mut failures, 1);
    set_running(was_running);
    events::clear();
    finish_test(test_name, failures, failure_log)
}
