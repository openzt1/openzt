//! The scenario engine: `ZTScenarioSimpleGoal`'s goal evaluation.
//!
//! `ZTScenarioSimpleGoal::eval` computes the current value of a goal's rule (`rulea`, `ruleb`, `arga`,
//! `argb`); [`eval`] ports it and its helpers whole, [`goals`] the goal constructors and destructors, and [`state`] the
//! goals' update, state, save, load and size methods, [`triggers`] what a goal does when its state changes, and [`manager`]
//! the manager that ticks them.
//!
//! Vanilla's two show arms walk the registered show tree at `ZTShowMgr+0x28`. Registered shows live in
//! [`crate::ztshowmgr`]'s store and that tree stays empty, so both arms are ported over the store, here.

pub(crate) mod display;
pub(crate) mod eval;
pub(crate) mod goals;
pub(crate) mod keys;
pub(crate) mod manager;
pub(crate) mod state;
pub(crate) mod triggers;
pub(crate) mod ui_triggers;
pub(crate) mod ztscenariomgr;

use crate::globals::globals;
use crate::util::{ftol_low32, get_from_memory, save_to_memory};
use crate::ztshow::{collect_pending_script_nodes, find_or_insert_pending_script_node, find_pending_script_node};
use crate::ztshowmgr::ztshowmgr::lock_show_store;
use crate::ztshowscriptmgr;

const GOAL_RULEB_OFFSET: u32 = 0x10;
const GOAL_ARGA_OFFSET: u32 = 0x1c;
const GOAL_ARGB_OFFSET: u32 = 0x20;

/// `ZTShowInfo`'s map of per-unit-type values, keyed by unit type id.
const SHOW_UNIT_TYPE_MAP_OFFSET: u32 = 0x44;

/// Registered shows in ascending id order, which is the order of vanilla's tree. The store's lock is not
/// held while the caller works on them.
fn registered_shows() -> Vec<u32> {
    lock_show_store().registered_shows.values().copied().filter(|&show| show != 0).collect()
}

/// How many of a show's unit types have a script, and at least 1, as vanilla counts them.
fn scripted_unit_type_count(show: u32) -> i32 {
    let header = get_from_memory::<u32>(show + SHOW_UNIT_TYPE_MAP_OFFSET);
    let mut nodes = Vec::new();
    collect_pending_script_nodes(get_from_memory::<u32>(header + 4), &mut nodes);
    nodes.into_iter().filter(|&node| !matches!(get_from_memory::<u16>(node + 0x1c), 0 | 0xffff)).count().max(1) as i32
}

/// What one show adds to a `rulea` 15 goal that counts every unit type.
fn show_total(show: u32, ruleb: i32) -> Option<f32> {
    let float = |offset| get_from_memory::<f32>(show + offset);
    Some(match ruleb {
        0 => float(0x98),
        1 => float(0x9c),
        2 => float(0x98) - float(0x8c),
        3 => float(0x9c) - float(0x90),
        4 => get_from_memory::<i32>(show + 0x84) as f32,
        _ => return None,
    })
}

/// What one show adds to a `rulea` 15 goal that counts one unit type, from that type's map node. The
/// show's expenses are shared equally between its scripted unit types.
fn show_unit_type_value(show: u32, node: u32, ruleb: i32) -> Option<f32> {
    let float = |offset| get_from_memory::<f32>(node + offset);
    let share = |offset| get_from_memory::<f32>(show + offset) / scripted_unit_type_count(show) as f32;
    Some(match ruleb {
        0 => float(0x2c),
        1 => float(0x30),
        2 => float(0x2c) - share(0x8c),
        3 => float(0x30) - share(0x90),
        4 => get_from_memory::<i32>(node + 0x3c) as f32,
        _ => return None,
    })
}

/// `eval`'s `rulea` 15 arm: show income or attendance, over every unit type (`arga <= 0`) or over unit type
/// `arga`. Vanilla keeps the sum in single precision.
pub(super) fn eval_show_income(goal: u32) -> i32 {
    let ruleb = get_from_memory::<i32>(goal + GOAL_RULEB_OFFSET);
    let unit_type = get_from_memory::<i32>(goal + GOAL_ARGA_OFFSET);
    let mut sum = 0.0f32;
    for show in registered_shows() {
        let value = if unit_type <= 0 {
            show_total(show, ruleb)
        } else {
            let header = get_from_memory::<u32>(show + SHOW_UNIT_TYPE_MAP_OFFSET);
            find_pending_script_node(header, unit_type as u32).and_then(|node| show_unit_type_value(show, node, ruleb))
        };
        if let Some(value) = value {
            sum += value;
        }
    }
    ftol_low32(sum)
}

/// The values vanilla gives a map node it creates. The allocator has already zeroed the rest.
fn initialise_unit_type_node(node: u32) {
    save_to_memory(node + 0x1c, 0xffffu16);
    save_to_memory(node + 0x1e, 0xffffu16);
    save_to_memory(node + 0x20, 1u8);
    save_to_memory(node + 0x40, globals().ztgamemgr().get_date() as i64);
}

/// `eval14` (`rulea` 14): how many shows have at least `argb` tricks in unit type `arga`'s script. Like
/// vanilla, a show with no map entry for that unit type gains a default one.
pub(super) fn eval_show_tricks(goal: u32) -> i32 {
    let unit_type = get_from_memory::<u32>(goal + GOAL_ARGA_OFFSET);
    let min_tricks = get_from_memory::<i32>(goal + GOAL_ARGB_OFFSET);
    let mut count = 0;
    for show in registered_shows() {
        let (node, was_inserted) = find_or_insert_pending_script_node(show, unit_type);
        if was_inserted {
            initialise_unit_type_node(node);
        }
        let script = ztshowscriptmgr::get_script(get_from_memory::<u16>(node + 0x1c));
        if script != 0 && ztshowscriptmgr::size(script) >= min_tricks {
            count += 1;
        }
    }
    count
}

mod scenario_goal_detours {
    use openzt_detour::generated::ztscenariosimplegoal::{EVAL, EVAL03, EVAL04, EVAL08, EVAL11, EVAL12, EVAL13, EVAL14};
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;
        use crate::ztscenario::eval;

        #[detour(EVAL)]
        unsafe extern "thiscall" fn eval_detour(this: *const u32) -> i32 {
            eval::eval_goal(this as u32)
        }

        #[detour(EVAL03)]
        unsafe extern "thiscall" fn eval03(this: *const u32) -> i32 {
            eval::eval03(this as u32)
        }

        #[detour(EVAL04)]
        unsafe extern "fastcall" fn eval04(goal: i32) -> i32 {
            eval::eval04(goal as u32)
        }

        #[detour(EVAL08)]
        unsafe extern "thiscall" fn eval08(this: *const u32) -> u32 {
            eval::eval08(this as u32)
        }

        #[detour(EVAL11)]
        unsafe extern "fastcall" fn eval11(goal: i32) -> u32 {
            eval::eval11(goal as u32)
        }

        #[detour(EVAL12)]
        unsafe extern "fastcall" fn eval12(goal: i32) -> i32 {
            eval::eval12(goal as u32) as i32
        }

        #[detour(EVAL13)]
        unsafe extern "fastcall" fn eval13(goal: i32) -> i32 {
            eval::eval13(goal as u32)
        }

        #[detour(EVAL14)]
        unsafe extern "thiscall" fn eval14(this: *const u32) -> i32 {
            eval_show_tricks(this as u32)
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztscenariosimplegoal detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    scenario_goal_detours::init();
    goals::init();
    state::init();
    triggers::init();
    keys::init();
    manager::init();
    ztscenariomgr::init();
    display::init();
    ui_triggers::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = super::scenario_goal_detours::detour_status();
        status.extend(super::keys::live_support::detour_status());
        status
    }
}
