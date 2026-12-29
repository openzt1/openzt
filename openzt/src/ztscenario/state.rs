//! Goal state: the update tick, the state accessors, and the save/load/size methods of the four scenario goal classes.
//!
//! Every goal holds one state word (0 pending, 1 complete, 2 failed, 3 timed out). `BFScenarioMgr::update` calls each top
//! level goal's `update`, which works out the goal's new state and hands it to the goal's own `setState` through the
//! vtable (a simple goal's `setState` also runs its trigger when the state changes). Save writes the state word, group goals
//! then their children's; load reads it back, clamping a state outside `0..=3` to 0 and replaying it through `loadState`.
//!
//! | Class | Layout used here |
//! |---|---|
//! | `ZTScenarioSimpleGoal` | `compare_type`, `value`, `sticky`, `optional`, `state` (see [`super::goals`]) |
//! | `ZTScenarioComplexGoal`/`ChainGoal` | the child vector, `state`, `optional` |
//! | `ZTScenarioTimer` | `state`, `months` |
//!
//! Every method calls its siblings through the object's vtable, the way vanilla does, so a goal class that overrides a slot
//! still works. `ZTScenarioTimer::getState` (`0x40f121`, four bytes with live code either side) is too short for a detour
//! and stays vanilla; `size` of a simple goal and of the timer is the shared `mov eax, 1; ret` stub at `0x4113d7`, which
//! `bfunit/draw.rs` ports as `BFUnit::getNonPathCost`.
//!
//! A group's `load` returns whatever the last child's `load` leaves in `AL`, and nothing reads it: the manager discards
//! it. The port returns the same for the path that reads children and `false` for the path that resets them.

use openzt_detour::generated::{
    standalone::{DEALLOCATE as READ_BYTES_FROM_FILE, WRITE_BYTES_TO_FILE},
    ztscenariosimplegoal::{EVAL, TRIGGER},
};

use super::{
    eval::{elapsed_months, scenario_mgr},
    goals::{group_offsets, simple_offsets, timer_offsets, CHAIN_GOAL_VTABLE_RVA, COMPLEX_GOAL_VTABLE_RVA, SIMPLE_GOAL_VTABLE_RVA},
};
use std::ffi::c_void;

use openzt_detour::generated::standalone::FTELL;

use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};

/// The vtable slots of `BFScenarioGoal`'s interface, as byte offsets.
mod slot {
    pub const UPDATE: u32 = 0x4;
    pub const GET_STATE: u32 = 0x8;
    pub const SET_STATE: u32 = 0xc;
    pub const LOAD_STATE: u32 = 0x10;
    pub const SAVE: u32 = 0x20;
    pub const LOAD: u32 = 0x24;
    pub const SIZE: u32 = 0x28;
}

/// The goal vector `ZTScenarioMgr` keeps at `+0x34`.
const MANAGER_GOALS_OFFSET: u32 = 0x34;

/// A goal state word outside `0..=3` reads as pending.
fn clamp_state(state: i32) -> i32 {
    if (0..4).contains(&state) {
        state
    } else {
        0
    }
}

pub(super) unsafe fn ftell(file: u32) -> i32 {
    unsafe { FTELL.hooked()(file as *const c_void) }
}

/// Writes the four bytes at `address` to `file`; the raw result of `WriteBytesToFile`.
pub(super) unsafe fn write_word(address: u32, file: u32) -> i32 {
    unsafe { WRITE_BYTES_TO_FILE.hooked()(address as *const u32, 4, 1, file as *const i8) }
}

/// Reads four bytes from `file` into `address`; whether the read delivered its one item.
pub(super) unsafe fn read_word(address: u32, file: u32) -> bool {
    unsafe { READ_BYTES_FROM_FILE.hooked()(address as *const u32, 4, 1, file as *const u8) == 1 }
}

pub(super) unsafe fn call_update(goal: u32, delta: u32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(goal, slot::UPDATE)(goal, delta) }
}

pub(super) unsafe fn call_get_state(goal: u32) -> i32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(goal, slot::GET_STATE)(goal) }
}

unsafe fn call_set_state(goal: u32, state: i32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32)>(goal, slot::SET_STATE)(goal, state) }
}

unsafe fn call_load_state(goal: u32, state: i32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32)>(goal, slot::LOAD_STATE)(goal, state) }
}

pub(super) unsafe fn call_save(goal: u32, file: u32) -> bool {
    low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(goal, slot::SAVE)(goal, file) })
}

pub(super) unsafe fn call_load(goal: u32, file: u32, version: u32, end: i32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, i32)>(goal, slot::LOAD)(goal, file, version, end) }
}

pub(super) unsafe fn call_size(goal: u32) -> i32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(goal, slot::SIZE)(goal) }
}

/// How many entries a vector of `{begin, end, capacity}` words at `vector` holds, counted as vanilla does (an arithmetic
/// shift of the byte difference, read as unsigned).
pub(super) fn vector_len(vector: u32) -> u32 {
    (get_from_memory::<u32>(vector + 4).wrapping_sub(get_from_memory::<u32>(vector)) as i32 >> 2) as u32
}

/// The entry at `index` of the pointer vector at `vector`, reading the vector's current buffer (a child's update can in
/// principle reshape it).
pub(super) fn vector_entry(vector: u32, index: u32) -> u32 {
    get_from_memory::<u32>(get_from_memory::<u32>(vector) + index * 4)
}

/// The place of the simple goal `goal`, counting from 1, among the scenario's simple goals in the order of its goal
/// list, a group's children where the group stands.
pub(crate) fn simple_goal_number(goal: u32) -> Option<u32> {
    fn find(goals: u32, goal: u32, seen: &mut u32) -> bool {
        let module = crate::globals::get_module_base("zoo.exe") as u32;
        for index in 0..vector_len(goals) {
            let entry = vector_entry(goals, index);
            if entry == 0 {
                continue;
            }
            let vtable = get_from_memory::<u32>(entry).wrapping_sub(module);
            if vtable == SIMPLE_GOAL_VTABLE_RVA {
                *seen += 1;
                if entry == goal {
                    return true;
                }
            } else if (vtable == COMPLEX_GOAL_VTABLE_RVA || vtable == CHAIN_GOAL_VTABLE_RVA) && find(entry + group_offsets::CHILDREN, goal, seen) {
                return true;
            }
        }
        false
    }
    let manager = scenario_mgr();
    let mut seen = 0;
    (manager != 0 && find(manager + MANAGER_GOALS_OFFSET, goal, &mut seen)).then_some(seen)
}

/// `ZTScenarioSimpleGoal::getState` (`0x41d754`): an optional goal always reads as complete.
pub(crate) fn simple_get_state(this: u32) -> u32 {
    if get_from_memory::<i32>(this + simple_offsets::OPTIONAL) != 0 {
        1
    } else {
        get_from_memory::<u32>(this + simple_offsets::STATE)
    }
}

/// What `ZTScenarioSimpleGoal::update` hands `setState` for `eval`'s `value` under compare type `compare_type`.
pub(crate) fn compared_state(compare_type: i32, evaluated: i32, target: i32) -> i32 {
    match compare_type as u32 {
        0 => i32::from(target <= evaluated),
        1 => i32::from(evaluated < target),
        2 => i32::from(evaluated == target),
        3 => 2 * i32::from(target <= evaluated),
        4 => 2 * i32::from(evaluated < target),
        5 => 2 * i32::from(evaluated == target),
        6 => i32::from(evaluated < target) + 1,
        7 => i32::from(evaluated >= target) + 1,
        8 => i32::from(evaluated != target) + 1,
        _ => 0,
    }
}

/// `ZTScenarioSimpleGoal::update` (`0x4240f5`): a sticky goal that already has a state stays as it is; every other goal
/// evaluates its rule and sets the state the comparison picks.
pub(crate) unsafe fn simple_update(this: u32) {
    use simple_offsets::*;
    if get_from_memory::<i32>(this + STICKY) != 0 && get_from_memory::<i32>(this + STATE) != 0 {
        return;
    }
    let evaluated = unsafe { EVAL.hooked()(this as *const u32) };
    let state = compared_state(get_from_memory(this + COMPARE_TYPE), evaluated, get_from_memory(this + VALUE));
    unsafe { call_set_state(this, state) };
}

/// `ZTScenarioSimpleGoal::setState` (`0x42418c`): runs the trigger (for a live change, so with `false`) when the state moves
/// to a different non-zero value; 0 and out-of-range values only clear it.
pub(crate) unsafe fn simple_set_state(this: u32, state: i32) {
    let state = clamp_state(state);
    let changed = state != get_from_memory::<i32>(this + simple_offsets::STATE);
    save_to_memory(this + simple_offsets::STATE, state);
    if changed {
        // Ahead of what the trigger does.
        crate::scripting::sources::goal_changed(this, state);
        if state != 0 {
            unsafe { TRIGGER.hooked()(this as *const u32, false) };
        }
    }
}

/// `ZTScenarioSimpleGoal::loadState` (`0x595083`): like `setState`, but a restored state always runs its trigger (with `true`,
/// so a message trigger stays quiet).
pub(crate) unsafe fn simple_load_state(this: u32, state: i32) {
    let state = clamp_state(state);
    save_to_memory(this + simple_offsets::STATE, state);
    if state != 0 {
        unsafe { TRIGGER.hooked()(this as *const u32, true) };
    }
}

/// `ZTScenarioSimpleGoal::save` (`0x47a7d6`): the state word.
pub(crate) unsafe fn simple_save(this: u32, file: u32) -> bool {
    low_byte_bool(unsafe { write_word(this + simple_offsets::STATE, file) } as u32)
}

/// `ZTScenarioSimpleGoal::load` (`0x595022`): reads the state word while the file is before `end`; anything else, or a failed
/// read, restores state 0.
pub(crate) unsafe fn simple_load(this: u32, file: u32, end: i32) {
    if unsafe { ftell(file) } < end && unsafe { read_word(this + simple_offsets::STATE, file) } {
        let state = get_from_memory::<i32>(this + simple_offsets::STATE);
        if clamp_state(state) != state {
            save_to_memory(this + simple_offsets::STATE, 0i32);
        }
        unsafe { call_load_state(this, get_from_memory(this + simple_offsets::STATE)) };
    } else {
        unsafe { call_load_state(this, 0) };
    }
}

/// `ZTScenarioComplexGoal::getState` (`0x41de3b`).
pub(crate) fn group_get_state(this: u32) -> u32 {
    if get_from_memory::<i32>(this + group_offsets::OPTIONAL) != 0 {
        1
    } else {
        get_from_memory::<u32>(this + group_offsets::STATE)
    }
}

/// `ZTScenarioComplexGoal::setState`/`loadState` (`0x41ddda`, one folded body): just the clamped store.
pub(crate) fn group_set_state(this: u32, state: i32) {
    save_to_memory(this + group_offsets::STATE, clamp_state(state));
}

/// `ZTScenarioComplexGoal::update` (`0x41de4d`): updates every child; any failed child fails the group, otherwise any
/// pending child keeps it pending, otherwise it is complete.
pub(crate) unsafe fn group_update(this: u32, delta: u32) {
    let mut state = 1;
    for index in 0..vector_len(this + group_offsets::CHILDREN) {
        let child = vector_entry(this + group_offsets::CHILDREN, index);
        if child == 0 {
            continue;
        }
        unsafe { call_update(child, delta) };
        match unsafe { call_get_state(child) } {
            2 => state = 2,
            0 if state != 2 => state = 0,
            _ => {}
        }
    }
    unsafe { call_set_state(this, state) };
}

/// `ZTScenarioChainGoal::update` (`0x41ddf1`): updates the children in order until one is not complete, and takes that
/// child's state (an empty chain, or one whose children all complete, is complete).
pub(crate) unsafe fn chain_update(this: u32, delta: u32) {
    let mut state = 1;
    for index in 0..vector_len(this + group_offsets::CHILDREN) {
        let child = vector_entry(this + group_offsets::CHILDREN, index);
        if child == 0 {
            continue;
        }
        unsafe { call_update(child, delta) };
        state = unsafe { call_get_state(child) };
        if state != 1 {
            break;
        }
    }
    unsafe { call_set_state(this, state) };
}

/// `ZTScenarioComplexGoal::save` (`0x61ba62`): the group's state word, then every child. Returns the last child's result,
/// or the state word's write result for an empty group.
pub(crate) unsafe fn group_save(this: u32, file: u32) -> bool {
    let mut result = low_byte_bool(unsafe { write_word(this + group_offsets::STATE, file) } as u32);
    for index in 0..vector_len(this + group_offsets::CHILDREN) {
        let child = vector_entry(this + group_offsets::CHILDREN, index);
        if child != 0 {
            result = unsafe { call_save(child, file) };
        }
    }
    result
}

/// `ZTScenarioComplexGoal::load` (`0x5950fd`): from save version `0x56`, while the file is before `end`, reads the state word
/// (clamped) and has every child load; otherwise the group and every child load as pending.
pub(crate) unsafe fn group_load(this: u32, file: u32, version: u32, end: i32) {
    use group_offsets::*;
    let count = vector_len(this + CHILDREN);
    if version > 0x55 && unsafe { ftell(file) } < end && unsafe { read_word(this + STATE, file) } {
        let raw = get_from_memory::<i32>(this + STATE);
        if clamp_state(raw) != raw {
            save_to_memory(this + STATE, 0i32);
        }
        for index in 0..count {
            let child = vector_entry(this + CHILDREN, index);
            if child != 0 {
                unsafe { call_load(child, file, version, end) };
            }
        }
        return;
    }
    save_to_memory(this + STATE, 0i32);
    for index in 0..count {
        let child = vector_entry(this + CHILDREN, index);
        if child != 0 {
            unsafe { call_load_state(child, 0) };
        }
    }
}

/// `ZTScenarioComplexGoal::size` (`0x61baa7`): the group's own state word and every child's.
pub(crate) unsafe fn group_size(this: u32) -> i32 {
    let mut size = 1i32;
    for index in 0..vector_len(this + group_offsets::CHILDREN) {
        let child = vector_entry(this + group_offsets::CHILDREN, index);
        if child != 0 {
            size = size.wrapping_add(unsafe { call_size(child) });
        }
    }
    size
}

/// `ZTScenarioTimer::update` (`0x42425d`): a running timer whose limit lies in the past times out (state 3), and any other
/// goal that is neither complete nor timed out then fails it (state 2). Every other goal is updated on the way.
pub(crate) unsafe fn timer_update(this: u32) {
    use timer_offsets::*;
    if get_from_memory::<i32>(this + STATE) != 0 {
        return;
    }
    let months = get_from_memory::<i32>(this + MONTHS);
    if months < 0 || months >= elapsed_months() {
        return;
    }
    save_to_memory(this + STATE, 3i32);
    let goals = scenario_mgr() + MANAGER_GOALS_OFFSET;
    for index in 0..vector_len(goals) {
        let goal = vector_entry(goals, index);
        if goal == this {
            continue;
        }
        unsafe { call_update(goal, 0) };
        let state = unsafe { call_get_state(goal) };
        if state != 3 && state != 1 {
            save_to_memory(this + STATE, 2i32);
        }
    }
}

/// `ZTScenarioTimer::loadState` and `setState` (`0x61c430`, one folded body): stores the state as given.
pub(crate) fn timer_set_state(this: u32, state: i32) {
    save_to_memory(this + timer_offsets::STATE, state);
}

/// `ZTScenarioTimer::save` (`0x47a04c`): the state word.
pub(crate) unsafe fn timer_save(this: u32, file: u32) -> bool {
    low_byte_bool(unsafe { write_word(this + timer_offsets::STATE, file) } as u32)
}

/// `ZTScenarioTimer::load` (`0x5950ab`): reads the state word while the file is before `end`, clamping a state outside
/// `0..=3`; anything else, or a failed read, restores 0.
pub(crate) unsafe fn timer_load(this: u32, file: u32, end: i32) {
    let at = this + timer_offsets::STATE;
    if unsafe { ftell(file) } < end && unsafe { read_word(at, file) } {
        if clamp_state(get_from_memory::<i32>(at)) != get_from_memory::<i32>(at) {
            save_to_memory(at, 0i32);
        }
    } else {
        save_to_memory(at, 0i32);
    }
}

mod goal_state_detours {
    use openzt_detour::generated::{
        ztscenariochaingoal::UPDATE as CHAIN_UPDATE,
        ztscenariocomplexgoal::{
            GET_STATE as COMPLEX_GET_STATE, LOAD as COMPLEX_LOAD, LOAD_STATE as COMPLEX_LOAD_STATE, SAVE as COMPLEX_SAVE, SIZE as COMPLEX_SIZE, UPDATE as COMPLEX_UPDATE,
        },
        ztscenariosimplegoal::{
            GET_STATE as SIMPLE_GET_STATE, LOAD as SIMPLE_LOAD, LOAD_STATE as SIMPLE_LOAD_STATE, SAVE as SIMPLE_SAVE, SET_STATE as SIMPLE_SET_STATE, UPDATE as SIMPLE_UPDATE,
        },
        ztscenariotimer::{LOAD as TIMER_LOAD, LOAD_STATE as TIMER_LOAD_STATE, SAVE as TIMER_SAVE, UPDATE as TIMER_UPDATE},
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(SIMPLE_GET_STATE)]
        unsafe extern "thiscall" fn simple_get_state_detour(this: *const u32) -> u32 {
            simple_get_state(this as u32)
        }

        #[detour(SIMPLE_UPDATE)]
        unsafe extern "thiscall" fn simple_update_detour(this: *const u32, _delta: u32) {
            unsafe { simple_update(this as u32) }
        }

        #[detour(SIMPLE_SET_STATE)]
        unsafe extern "thiscall" fn simple_set_state_detour(this: *const u32, state: u32) {
            unsafe { simple_set_state(this as u32, state as i32) }
        }

        #[detour(SIMPLE_LOAD_STATE)]
        unsafe extern "thiscall" fn simple_load_state_detour(this: *const u32, state: u32) {
            unsafe { simple_load_state(this as u32, state as i32) }
        }

        #[detour(SIMPLE_SAVE)]
        unsafe extern "thiscall" fn simple_save_detour(this: *const u32, file: *const u32) -> bool {
            unsafe { simple_save(this as u32, file as u32) }
        }

        #[detour(SIMPLE_LOAD)]
        unsafe extern "thiscall" fn simple_load_detour(this: *const u32, file: *const u32, _version: u32, end: i32) {
            unsafe { simple_load(this as u32, file as u32, end) }
        }

        #[detour(COMPLEX_GET_STATE)]
        unsafe extern "thiscall" fn complex_get_state_detour(this: *const u32) -> u32 {
            group_get_state(this as u32)
        }

        #[detour(COMPLEX_LOAD_STATE)]
        unsafe extern "thiscall" fn complex_load_state_detour(this: *const u32, state: u32) {
            group_set_state(this as u32, state as i32)
        }

        #[detour(COMPLEX_UPDATE)]
        unsafe extern "thiscall" fn complex_update_detour(this: *const u32, delta: u32) {
            unsafe { group_update(this as u32, delta) }
        }

        #[detour(COMPLEX_SAVE)]
        unsafe extern "thiscall" fn complex_save_detour(this: *const u32, file: *const u32) -> bool {
            unsafe { group_save(this as u32, file as u32) }
        }

        #[detour(COMPLEX_LOAD)]
        unsafe extern "thiscall" fn complex_load_detour(this: *const u32, file: *const u32, version: u32, end: i32) {
            unsafe { group_load(this as u32, file as u32, version, end) }
        }

        #[detour(COMPLEX_SIZE)]
        unsafe extern "thiscall" fn complex_size_detour(this: *const u32) -> i32 {
            unsafe { group_size(this as u32) }
        }

        #[detour(CHAIN_UPDATE)]
        unsafe extern "thiscall" fn chain_update_detour(this: *const u32, delta: u32) {
            unsafe { chain_update(this as u32, delta) }
        }

        #[detour(TIMER_UPDATE)]
        unsafe extern "thiscall" fn timer_update_detour(this: *const u32, _delta: u32) {
            unsafe { timer_update(this as u32) }
        }

        #[detour(TIMER_LOAD_STATE)]
        unsafe extern "thiscall" fn timer_load_state_detour(this: *const u32, state: u32) {
            timer_set_state(this as u32, state as i32)
        }

        #[detour(TIMER_SAVE)]
        unsafe extern "thiscall" fn timer_save_detour(this: *const u32, file: *const u32) -> bool {
            unsafe { timer_save(this as u32, file as u32) }
        }

        #[detour(TIMER_LOAD)]
        unsafe extern "thiscall" fn timer_load_detour(this: *const u32, file: *const u32, _version: u32, end: i32) {
            unsafe { timer_load(this as u32, file as u32, end) }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise scenario goal state detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    goal_state_detours::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::goal_state_detours::detour_status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_types_pick_the_state_vanilla_does() {
        // type: (evaluated, target) -> state for evaluated below, equal to and above target.
        for (compare_type, expected) in [
            (0, [0, 1, 1]),
            (1, [1, 0, 0]),
            (2, [0, 1, 0]),
            (3, [0, 2, 2]),
            (4, [2, 0, 0]),
            (5, [0, 2, 0]),
            (6, [2, 1, 1]),
            (7, [1, 2, 2]),
            (8, [2, 1, 2]),
        ] {
            let got = [compared_state(compare_type, 4, 5), compared_state(compare_type, 5, 5), compared_state(compare_type, 6, 5)];
            assert_eq!(got, expected, "compare type {compare_type}");
        }
        for compare_type in [-1, 9, 100] {
            assert_eq!(compared_state(compare_type, 1, 1), 0);
        }
    }

    #[test]
    fn states_outside_the_range_read_as_pending() {
        assert_eq!([-1, 0, 1, 3, 4, 100].map(clamp_state), [0, 0, 1, 3, 0, 0]);
    }
}
