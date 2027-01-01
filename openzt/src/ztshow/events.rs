//! `ZTShow`'s event sends, scores and goal clearing. Events are posted through vtable slot `+0x0` of the owning
//! `ZTShowInfo` (`this+0x10`).

use crate::ztshow::layout::info_offsets;
use crate::ztshow::script_state::script_state_offsets;
use crate::ztshow::layout::show_offsets;
use crate::ztshow::layout::state_offsets;
use openzt_detour::generated::ztshow::{
    ABORT_CURRENT_ITEM, ABORT_SHOW, ABOUT_TO_START, CALCULATE_REST_BONUS, CALCULATE_SATISFACTION_PERCENT, CLEAR_UNIT_GOALS,
    DO_KEEPER_EVENT_0, DO_KEEPER_EVENT_1, REINIT, SEND_EVENT_GENERIC, SEND_EVENT_TO_UNIT, SEND_SHOW_ENDED_EVENT,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::{get_module_base, globals},
    util::{get_from_memory, save_to_memory, virtual_method},
    ztmegatilemgr::entity_type_matches,
};

use super::{
    info::{get_scheduled_show_script, get_show_unit_list},
    show::{
        calculate_percent_adjustment, check_script, clear_show_script_states, do_trick_event, get_show_script_state,
        RVA_SHOW_TRICK_TYPE_CHECK,
    },
};

/// RVA of the most ticks before a show at which `aboutToStart` warns of it.
const SHOW_WARNING_TICKS_RVA: u32 = 0x0023_55bc;

const SHOW_INFO_SLOT_SEND_EVENT: u32 = 0x0;
const SHOW_SLOT_STOP: u32 = 0x14;
const SHOW_STATE_SLOT_INIT: u32 = 0x0;
const WORLD_SLOT_GET_TYPE: u32 = 0xc;
const WORLD_SLOT_GET_UNIT: u32 = 0x2c;
const UNIT_SLOT_CLEAR_GOAL: u32 = 0x174;

const CATEGORY_KEEPER: u32 = 0x4b;
const CATEGORY_UNIT: u32 = 0x55;
const CATEGORY_SHOW: u32 = 0x57;

const EVENT_SHOW_ENDED: u32 = 0x2715;
const EVENT_SHOW_ABORTED: u32 = 0x2717;
const EVENT_ITEM_ABORTED: u32 = 0x2723;

/// The `abortCurrentItem` reason that also scores the trick.
const ABORT_REASON_SCORE_TRICK: u32 = 8;

type SendEvent = unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32);

/// The world's `getUnit` through its vtable, `0` for an id that names no unit.
pub(super) fn get_unit(world: u32, unit_id: u32) -> u32 {
    let get = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(world, WORLD_SLOT_GET_UNIT) };
    unsafe { get(world, unit_id) }
}

/// The world's `getType` through its vtable, `0` for an unknown type id.
pub(super) fn get_type(world: u32, type_id: u32) -> u32 {
    let get = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(world, WORLD_SLOT_GET_TYPE) };
    unsafe { get(world, type_id) }
}

pub(super) fn post_event(this: u32, event: u32, target: u32, category: u32, value: u32, value2: u32) {
    let show_info = get_from_memory::<u32>(this + show_offsets::SHOW_INFO);
    let send = unsafe { virtual_method::<SendEvent>(show_info, SHOW_INFO_SLOT_SEND_EVENT) };
    unsafe { send(show_info, event, target, category, value, value2, 1) };
}

/// `ZTShow::sendEventGeneric` (`0x005a6f37`).
pub fn send_event_generic(this: u32, event: u32) {
    post_event(this, event, 0, CATEGORY_SHOW, 0, 0);
}

/// `ZTShow::sendEventToUnit` (`0x005a6e46`).
pub fn send_event_to_unit(this: u32, event: u32, unit_id: u32) {
    post_event(this, event, unit_id, CATEGORY_UNIT, 0, 0);
}

/// `ZTShow::doKeeperEvent` (`0x005a6730`): tells the keeper about the state's current trick, unless the state is
/// finished.
pub fn do_keeper_event(this: u32, event: u32, state: u32) {
    if state == 0 || get_from_memory::<u8>(state + script_state_offsets::SKIP_SCORING) != 0 {
        return;
    }
    let trick_index = get_from_memory::<u16>(state + script_state_offsets::TRICK_INDEX);
    post_event(this, event, 0, CATEGORY_KEEPER, 0, trick_index.into());
}

/// `ZTShow::doKeeperEvent` (`0x005a6d3b`), the overload that looks the state up by unit.
pub fn do_keeper_event_for_unit(this: u32, event: u32, unit_id: u32) {
    do_keeper_event(this, event, get_show_script_state(this, unit_id));
}

/// `ZTShow::abortShow` (`0x00612d20`).
pub fn abort_show(this: u32) -> bool {
    #[cfg(feature = "reimplementation-tests")]
    if abort_show_probe::intercept(this) {
        return true;
    }
    send_event_generic(this, EVENT_SHOW_ABORTED);
    let stop = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(this, SHOW_SLOT_STOP) };
    unsafe { stop(this) };
    true
}

/// While a recorder is set, `abort_show` hands it the show and does nothing else: a bare fixture has no show to abort.
#[cfg(feature = "reimplementation-tests")]
pub(crate) mod abort_show_probe {
    use std::sync::Mutex;

    static RECORDER: Mutex<Option<fn(u32)>> = Mutex::new(None);

    pub(crate) fn set_recorder(recorder: Option<fn(u32)>) {
        *RECORDER.lock().unwrap() = recorder;
    }

    pub(super) fn intercept(this: u32) -> bool {
        let recorder = *RECORDER.lock().unwrap();
        recorder.inspect(|record| record(this)).is_some()
    }
}

/// `ZTShow::abortCurrentItem` (`0x00612d38`): `false` when the unit has no script state.
pub fn abort_current_item(this: u32, unit_id: u32, reason: u32) -> bool {
    let state = get_show_script_state(this, unit_id);
    if state == 0 {
        return false;
    }
    save_to_memory(state + script_state_offsets::TRICK_OVER, 1u8);
    save_to_memory(state + script_state_offsets::SKIP_SCORING, 1u8);
    send_event_generic(this, EVENT_ITEM_ABORTED);
    send_event_to_unit(this, EVENT_ITEM_ABORTED, unit_id);
    if reason == ABORT_REASON_SCORE_TRICK {
        do_trick_event(this, 0);
    }
    true
}

/// `ZTShow::aboutToStart` (`0x0059ec16`): `6` without a runnable script, else `0`. `warn` is set on every fifth tick
/// of the run-up to the scheduled start.
pub fn about_to_start(this: u32, warn: u32) -> u32 {
    save_to_memory(warn, 0u8);
    let script_id = get_scheduled_show_script(get_from_memory(this + show_offsets::SHOW_INFO));
    if !check_script(this, script_id) {
        return 6;
    }
    let show_info = get_from_memory::<u32>(this + show_offsets::SHOW_INFO);
    let frequency = get_from_memory::<u32>(show_info + info_offsets::FREQUENCY);
    if frequency != u32::MAX {
        let warning_ticks = frequency.min(get_from_memory(get_module_base("zoo.exe") as u32 + SHOW_WARNING_TICKS_RVA));
        let start = if globals().ztshowmgr_ptr().is_null() { 0 } else { get_from_memory::<u32>(show_info + info_offsets::NEXT_SHOW_TIME) };
        let now = get_from_memory::<u32>(globals().ztaimgr_ptr() as u32 + 0xec);
        if now < start && start - now <= warning_ticks && (start - now).is_multiple_of(5) {
            save_to_memory(warn, 1u8);
        }
    }
    0
}

/// `numerator / denominator` as a truncated percentage. The quotient and product round to the FPU's precision (24 bits
/// in the game) before the truncation, and the divisor is read as signed.
fn x87_percent(numerator: u32, denominator: u32) -> u32 {
    let numerator = u64::from(numerator);
    let hundred = 100.0f32;
    let mut result: i64 = 0;
    unsafe {
        std::arch::asm!(
            "fild qword ptr [{numerator}]",
            "fidiv dword ptr [{denominator}]",
            "fmul dword ptr [{hundred}]",
            "fisttp qword ptr [{result}]",
            numerator = in(reg) &numerator,
            denominator = in(reg) &denominator,
            hundred = in(reg) &hundred,
            result = in(reg) &mut result,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    result as u32
}

/// `ZTShow::calculateSatisfactionPercent` (`0x005a8a1d`): the share of the performed tricks' satisfaction that was
/// earned, less the penalty for a show of the wrong length.
pub fn calculate_satisfaction_percent(this: u32) -> u32 {
    let possible = get_from_memory::<u32>(this + show_offsets::STATE + state_offsets::SATISFACTION_POSSIBLE);
    let earned = get_from_memory::<u32>(this + show_offsets::STATE + state_offsets::SATISFACTION_EARNED);
    let percent = if possible == 0 || earned == 0 {
        0
    } else if earned < possible {
        x87_percent(earned, possible)
    } else {
        100
    };
    let penalty = calculate_percent_adjustment(this);
    if penalty < 1 {
        percent
    } else {
        (percent.wrapping_sub(penalty as u32) as i32).max(0) as u32
    }
}

/// `ZTShow::calculateRestBonus` (`0x005a89d9`).
pub fn calculate_rest_bonus(this: u32) -> i32 {
    let penalty = calculate_percent_adjustment(this) as u32;
    if penalty < 100 {
        (100 - penalty) as i32
    } else {
        100
    }
}

/// `ZTShow::sendShowEndedEvent` (`0x005a89f4`).
pub fn send_show_ended_event(this: u32) {
    let satisfaction = calculate_satisfaction_percent(this);
    let rest_bonus = calculate_rest_bonus(this);
    post_event(this, EVENT_SHOW_ENDED, 0, CATEGORY_SHOW, satisfaction, rest_bonus as u32);
}

/// `ZTShow::clearUnitGoals` (`0x005a8a93`): releases the show's animals from their goals and forgets the unit type.
pub fn clear_unit_goals(this: u32) {
    let world = globals().ztworldmgr_ptr() as u32;
    let list = get_show_unit_list(get_from_memory(this + show_offsets::SHOW_INFO), get_from_memory(this + show_offsets::SPECIES_TYPE_ID));
    let mut node = get_from_memory::<u32>(get_from_memory::<u32>(list));
    while node != get_from_memory::<u32>(list) {
        let unit = get_unit(world, get_from_memory(node + 0x8));
        if unit != 0
            && unsafe { entity_type_matches(unit, RVA_SHOW_TRICK_TYPE_CHECK) }
            && get_from_memory::<u16>(unit + crate::ztunit::unit_offsets::SHOW_INFO_ID) == get_from_memory::<u16>(this + show_offsets::SHOW_INFO_ID)
        {
            let clear_goal = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, UNIT_SLOT_CLEAR_GOAL) };
            unsafe { clear_goal(unit) };
            save_to_memory(unit + crate::ztunit::unit_offsets::DUE_BACK_FROM_SHOW, 1u8);
            save_to_memory(unit + crate::ztunit::unit_offsets::DUE_AT_SHOW, 0u8);
        }
        node = get_from_memory(node);
    }
    save_to_memory(this + show_offsets::SPECIES_TYPE_ID, 0u32);
}

/// `ZTShow::reinit` (`0x005a8b25`).
pub fn reinit(this: u32) {
    crate::scripting::sources::show_resetting(this);
    clear_unit_goals(this);
    clear_show_script_states(this);
    let state = this + show_offsets::STATE;
    let init = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(state, SHOW_STATE_SLOT_INIT) };
    unsafe { init(state) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SEND_EVENT_GENERIC)]
    unsafe extern "thiscall" fn send_event_generic_detour(this: *const u32, event: u32) {
        send_event_generic(this as u32, event);
    }

    #[detour(SEND_EVENT_TO_UNIT)]
    unsafe extern "thiscall" fn send_event_to_unit_detour(this: *const u32, event: u16, unit_id: u32) {
        send_event_to_unit(this as u32, event.into(), unit_id);
    }

    #[detour(DO_KEEPER_EVENT_0)]
    unsafe extern "thiscall" fn do_keeper_event_detour(this: *const u32, event: u16, state: *const u32) {
        do_keeper_event(this as u32, event.into(), state as u32);
    }

    #[detour(DO_KEEPER_EVENT_1)]
    unsafe extern "thiscall" fn do_keeper_event_for_unit_detour(this: *const u32, event: u32, unit_id: u32) {
        do_keeper_event_for_unit(this as u32, event, unit_id);
    }

    #[detour(ABORT_SHOW)]
    unsafe extern "thiscall" fn abort_show_detour(this: *const u32) -> bool {
        abort_show(this as u32)
    }

    #[detour(ABORT_CURRENT_ITEM)]
    unsafe extern "thiscall" fn abort_current_item_detour(this: *const u32, unit_id: u32, reason: u32) -> bool {
        abort_current_item(this as u32, unit_id, reason)
    }

    #[detour(ABOUT_TO_START)]
    unsafe extern "thiscall" fn about_to_start_detour(this: *const u32, warn: *const bool) -> u32 {
        about_to_start(this as u32, warn as u32)
    }

    #[detour(CALCULATE_SATISFACTION_PERCENT)]
    unsafe extern "thiscall" fn calculate_satisfaction_percent_detour(this: *const u32) -> u32 {
        calculate_satisfaction_percent(this as u32)
    }

    #[detour(CALCULATE_REST_BONUS)]
    unsafe extern "fastcall" fn calculate_rest_bonus_detour(this: *const u32) -> i32 {
        calculate_rest_bonus(this as u32)
    }

    #[detour(SEND_SHOW_ENDED_EVENT)]
    unsafe extern "thiscall" fn send_show_ended_event_detour(this: *const u32) {
        send_show_ended_event(this as u32);
    }

    #[detour(CLEAR_UNIT_GOALS)]
    unsafe extern "thiscall" fn clear_unit_goals_detour(this: *const u32) {
        clear_unit_goals(this as u32);
    }

    #[detour(REINIT)]
    unsafe extern "thiscall" fn reinit_detour(this: *const u32) {
        reinit(this as u32);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztshow event detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
