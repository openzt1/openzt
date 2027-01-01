//! The running of a show. `ZTShow::update` runs once a tick: it announces and starts a scheduled show, then runs each
//! performing unit's current item until every unit is through its script, and stops the show. Each unit's progress is
//! its `ZTShowScriptState`, which the unit marks as it performs.

use openzt_detour::{
    generated::{
        bfuimgr::DISPLAY_MESSAGE_1,
        zthabitat::{GET_GATE, GET_GATE_TILE_IN},
        ztshow::{PREPARE_CURRENT_ITEM, RUN, STOP_1, UPDATE},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::{get_module_base, globals},
    leaf_queries::app,
    localisation::{self, game::Arg},
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{c_string_bytes, VanillaString},
    ztbuilding::rubble::build_string,
    ztmegatilemgr::entity_type_matches,
    ztshowscriptstate::ZTShowScriptState,
};

use super::{
    events::{
        abort_current_item, abort_show, about_to_start, do_keeper_event, get_type, get_unit, post_event, reinit,
        send_event_generic, send_event_to_unit, send_show_ended_event,
    },
    info::{
        check_pending_scripts, get_num_units, get_scheduled_show_script, get_show_unit_list, has_keeper,
        recalculate_schedule, scheduled_unit_type_id,
    },
    show::{
        check_owning_habitat, check_script, do_current_item, do_trick_event, get_show_script_state, type_check,
        validate_item, RVA_ANIMAL_TYPE_CHECK, RVA_SHOW_TRICK_TYPE_CHECK,
    },
};

/// `ZTShow::runCurrentItem` (`0x005a24be`). `run` reads the status it returns.
pub(crate) use openzt_detour::generated::ztshow::RUN_CURRENT_ITEM;



const HABITAT_NAME: u32 = crate::zthabitat::habitat::habitat_offsets::NAME;
const HABITAT_END_SOUND: u32 = 0x164;
const UNIT_SHOW_ID: u32 = crate::ztunit::unit_offsets::SHOW_INFO_ID;

const SHOW_SLOT_START: u32 = 0x10;
const SHOW_SLOT_STOP: u32 = 0x14;
const WORLD_SLOT_GET_ENTITY: u32 = 0x24;
const UNIT_SLOT_HANDLE_SHOW_EVENTS: u32 = 0x200;
const SOUND_SLOT_IS_LOADED: u32 = 0x14;
const SOUND_SLOT_PLAY_AT: u32 = 0x24;
const GATE_POSITION: u32 = 0xb4;

const CATEGORY_SHOW_UNIT: u32 = 0x53;
const CATEGORY_SHOW: u32 = 0x57;

const EVENT_ANNOUNCED: u32 = 0x2711;
const EVENT_NO_TRICK: u32 = 0x271a;
const EVENT_NEXT_TRICK: u32 = 0x271d;
const EVENT_TRICK_CUE: u32 = 0x2724;
const EVENT_TRICK_CALLED: u32 = 0x2725;

const MESSAGE_SHOW_ANNOUNCED: u32 = 0x2ce2;
const MESSAGE_SHOW_OVER: u32 = 0x2ce4;
const PRIORITY_SHOW_ANNOUNCED: i32 = 1;
const PRIORITY_SHOW_OVER: i32 = 4;
const BFUIMGR_RVA: u32 = 0x0023_8de0;

const NO_SCRIPT_STATE: i32 = 5;
const NO_UNITS: i32 = 1;
const UNIT_MISSING: i32 = 4;
const NO_SCRIPT: i32 = 6;
const NO_KEEPER: i32 = 9;
const EMPTY_TANK: i32 = 10;

/// `ZTShow::prepareCurrentItem` (`0x005a247c`): announces the unit's current trick. Writes to `perform` whether the unit
/// is to perform it now. `5` without a script state; a trick the unit cannot perform is aborted and its reason returned.
pub fn prepare_current_item(this: u32, unit_id: u32, perform: u32) -> i32 {
    let state = get_show_script_state(this, unit_id);
    if state == 0 {
        return NO_SCRIPT_STATE;
    }
    if get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::TRICK_OVER) != 0 {
        save_to_memory(perform, 1u8);
        return 0;
    }
    let ready = get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::UNIT_IN_PLACE);
    save_to_memory(perform, ready);
    if get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::TRICK_ANNOUNCED) != 0 {
        return 0;
    }
    let trick_index = get_from_memory::<u16>(state + crate::ztshow::script_state::script_state_offsets::TRICK_INDEX);
    let reason = validate_item(this, trick_index);
    if reason != 0 {
        abort_current_item(this, unit_id, reason as u32);
        return reason;
    }
    if get_from_memory::<u8>(perform) != 0 {
        return 0;
    }
    if trick_index == 0xffff {
        send_event_to_unit(this, EVENT_NO_TRICK, unit_id);
        save_to_memory(state + crate::ztshow::script_state::script_state_offsets::TRICK_ANNOUNCED, 1u8);
    } else {
        send_event_to_unit(this, EVENT_TRICK_CUE, unit_id);
        save_to_memory(state + crate::ztshow::script_state::script_state_offsets::TRICK_ANNOUNCED, 1u8);
        send_event_generic(this, EVENT_TRICK_CALLED);
        send_event_to_unit(this, EVENT_TRICK_CALLED, unit_id);
        let show_id = get_from_memory::<u16>(this + crate::ztshow::layout::show_offsets::SHOW_INFO_ID);
        post_event(this, EVENT_TRICK_CALLED, show_id.into(), CATEGORY_SHOW_UNIT, 0, 0);
    }
    0
}

/// `ZTShow::runCurrentItem` (`0x005a24be`): prepares the unit's current trick and has the unit perform it once ready.
pub fn run_current_item(this: u32, unit_id: u32) -> i32 {
    let mut perform = 0u8;
    let perform_address = std::ptr::addr_of_mut!(perform) as u32;
    let status = prepare_current_item(this, unit_id, perform_address);
    if status != 0 || get_from_memory::<u8>(perform_address) == 0 {
        return status;
    }
    do_current_item(this, unit_id)
}

fn state_at<'a>(state: u32) -> &'a ZTShowScriptState {
    unsafe { ref_from_memory::<ZTShowScriptState>(state as *const u32) }
}

fn call_stop(this: u32) -> u32 {
    let stop = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(this, SHOW_SLOT_STOP) };
    unsafe { stop(this) }
}

fn next_trick_events(this: u32, unit_id: u32) {
    send_event_generic(this, EVENT_NEXT_TRICK);
    send_event_to_unit(this, EVENT_NEXT_TRICK, unit_id);
}

/// One unit's share of `ZTShow::run`, returning the status `run` carries to its next unit.
fn tick_unit(this: u32, world: u32, unit_id: u32, state: u32, mut status: i32, none_started: bool) -> i32 {
    if get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::SCRIPT_DONE) != 0 {
        return 0;
    }
    if get_from_memory::<u16>(state + crate::ztshow::script_state::script_state_offsets::TRICK_INDEX) != 0xffff
        && (get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::TRICK_OVER) != 0 || get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::SKIP_SCORING) != 0)
    {
        if get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::SKIP_SCORING) == 0 {
            do_trick_event(this, state);
        }
        let trick_index = get_from_memory::<u16>(state + crate::ztshow::script_state::script_state_offsets::TRICK_INDEX);
        if i32::from(trick_index) + 1 >= state_at(state).get_num_items() {
            save_to_memory(state + crate::ztshow::script_state::script_state_offsets::SCRIPT_DONE, 1u8);
            return 0;
        }
        next_trick_events(this, unit_id);
        status = state_at(state).set_next_item_current() as i32;
        do_keeper_event(this, EVENT_NEXT_TRICK, state);
    }

    let unit = get_unit(world, unit_id);
    if unit == 0 || !unsafe { entity_type_matches(unit, RVA_SHOW_TRICK_TYPE_CHECK) } {
        return status;
    }
    if get_from_memory::<u16>(state + crate::ztshow::script_state::script_state_offsets::TRICK_INDEX) == 0xffff && none_started {
        state_at(state).set_next_item_current();
        next_trick_events(this, unit_id);
        do_keeper_event(this, EVENT_NEXT_TRICK, state);
    }
    let handle = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(unit, UNIT_SLOT_HANDLE_SHOW_EVENTS) };
    unsafe { handle(unit, state, get_from_memory::<u16>(this + crate::ztshow::layout::show_offsets::SHOW_INFO_ID).into()) };
    let result = run_current_item(this, unit_id);
    if result != 0 {
        abort_current_item(this, unit_id, result as u32);
    }
    0
}

/// `ZTShow::run` (`0x005a21c5`): one tick of a running show. Stops the show once every unit is through its script.
/// `1` no units, `4` a unit is missing or none performs, `6` no script, `9` no keeper, `10` empty tank.
pub fn run_show(this: u32) -> i32 {
    let show_info = get_from_memory::<u32>(this + crate::ztshow::layout::show_offsets::SHOW_INFO);
    if check_owning_habitat(show_info) {
        return EMPTY_TANK;
    }
    if get_num_units(show_info, get_from_memory(this + crate::ztshow::layout::show_offsets::SPECIES_TYPE_ID)) < 1 {
        return NO_UNITS;
    }
    if get_num_units(show_info, get_from_memory(this + crate::ztshow::layout::show_offsets::KEEPER_TYPE_ID)) < 1 {
        return NO_KEEPER;
    }
    if !check_script(this, 0) {
        return NO_SCRIPT;
    }

    let world = globals().ztworldmgr_ptr() as u32;
    let list = get_show_unit_list(show_info, get_from_memory(this + crate::ztshow::layout::show_offsets::SPECIES_TYPE_ID));
    let sentinel = || get_from_memory::<u32>(list);
    let first = || get_from_memory::<u32>(sentinel());
    let get_entity =
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(world, WORLD_SLOT_GET_ENTITY) };

    let mut all_over = true;
    let mut none_started = true;
    let mut node = first();
    while node != sentinel() {
        let unit_id = get_from_memory::<u32>(node + 0x8);
        if unsafe { get_entity(world, unit_id, 1) } == 0 {
            return UNIT_MISSING;
        }
        let state = get_show_script_state(this, unit_id);
        if state != 0 {
            if state_at(state).get_num_items() < 1 {
                return NO_SCRIPT;
            }
            if get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::SCRIPT_DONE) == 0 {
                all_over = false;
                if get_from_memory::<u16>(state + crate::ztshow::script_state::script_state_offsets::TRICK_INDEX) == 0xffff {
                    none_started &= get_from_memory::<u8>(state + crate::ztshow::script_state::script_state_offsets::UNIT_IN_PLACE) != 0;
                }
            }
        }
        node = get_from_memory(node);
    }
    if all_over {
        let _completing = crate::scripting::sources::completing_show(this);
        call_stop(this);
        return 0;
    }

    let mut node = first();
    loop {
        if node == sentinel() {
            return UNIT_MISSING;
        }
        let unit = get_unit(world, get_from_memory(node + 0x8));
        if unit != 0
            && unsafe { entity_type_matches(unit, RVA_SHOW_TRICK_TYPE_CHECK) }
            && get_from_memory::<u16>(unit + UNIT_SHOW_ID) == get_from_memory::<u16>(this + crate::ztshow::layout::show_offsets::SHOW_INFO_ID)
        {
            break;
        }
        node = get_from_memory(node);
    }

    let mut status = 0;
    let mut node = first();
    while node != sentinel() {
        let unit_id = get_from_memory::<u32>(node + 0x8);
        let state = get_show_script_state(this, unit_id);
        if state != 0 {
            if state_at(state).get_num_items() < 1 {
                return NO_SCRIPT;
            }
            status = tick_unit(this, world, unit_id, state, status, none_started);
        }
        node = get_from_memory(node);
    }
    status
}

/// Shows message `string_id`, formatted with the habitat's name, at the tile inside its gate.
fn post_habitat_message(habitat: u32, string_id: u32, priority: i32) {
    let name: u32 = get_from_memory(habitat + HABITAT_NAME);
    let text = localisation::game::message_or(
        string_id,
        || vec![Arg::Text("habitat", c_string_bytes(name))],
        || {
            let text = VanillaString::rvo_target();
            unsafe { build_string(app() as *const u32, text.as_ptr(), string_id, name) };
            text
        },
    );
    let ui = get_module_base("zoo.exe") as u32 + BFUIMGR_RVA;
    unsafe {
        let tile = GET_GATE_TILE_IN.hooked()(habitat as *const u32);
        DISPLAY_MESSAGE_1.hooked()(ui as *const u32, text.as_ptr() as *const i32, priority, tile, std::ptr::null(), true, false);
    }
}

/// Plays the habitat's end-of-show sound at its gate.
fn play_show_end_sound(habitat: u32) {
    let sound = get_from_memory::<u32>(habitat + HABITAT_END_SOUND);
    if sound == 0 {
        return;
    }
    let is_loaded = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(sound, SOUND_SLOT_IS_LOADED) };
    if unsafe { is_loaded(sound) } & 0xff == 0 {
        return;
    }
    let gate = unsafe { GET_GATE.hooked()(habitat as *const u32) } as u32;
    if gate == 0 {
        return;
    }
    let sound = get_from_memory::<u32>(habitat + HABITAT_END_SOUND);
    let play = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(sound, SOUND_SLOT_PLAY_AT) };
    unsafe { play(sound, gate + GATE_POSITION) };
}

/// `ZTShow::stop` (`0x005a85e9`): ends the show and schedules the next. A running show is also heard and reported to end.
/// Vanilla dereferences a show's habitat unchecked; without one there is no sound or message.
pub fn stop_show(this: u32) -> u32 {
    if get_from_memory::<u8>(this + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::STARTED)) != 0 {
        let habitat = get_from_memory::<u32>(get_from_memory::<u32>(this + crate::ztshow::layout::show_offsets::SHOW_INFO) + crate::ztshow::layout::info_offsets::HABITAT);
        if habitat != 0 {
            play_show_end_sound(habitat);
            post_habitat_message(habitat, MESSAGE_SHOW_OVER, PRIORITY_SHOW_OVER);
        }
    }
    send_show_ended_event(this);
    reinit(this);
    let show_info = get_from_memory::<u32>(this + crate::ztshow::layout::show_offsets::SHOW_INFO);
    if show_info != 0 {
        recalculate_schedule(show_info, true);
        check_pending_scripts(show_info);
    }
    0
}

/// `ZTShow::started(unsigned short)` (`0x0059e08e`): whether the show is running `script_id`.
fn started(this: u32, script_id: u16) -> bool {
    get_from_memory::<u8>(this + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::STARTED)) != 0 && get_from_memory::<u16>(this + crate::ztshow::layout::show_offsets::SCRIPT_ID) == script_id
}

/// A tick that ends in a non-zero `status` aborts a started show.
fn give_up(this: u32, status: i32) -> i32 {
    if status != 0 && get_from_memory::<u8>(this + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::STARTED)) != 0 {
        abort_show(this);
    }
    status
}

fn is_start_due(show_info: u32) -> bool {
    if get_from_memory::<u32>(show_info + crate::ztshow::layout::info_offsets::FREQUENCY) == u32::MAX {
        return false;
    }
    let now = get_from_memory::<u32>(globals().ztaimgr_ptr() as u32 + crate::ztaimgr::manager::aimgr_offsets::CLOCK);
    let start = if globals().ztshowmgr_ptr().is_null() || show_info == 0 {
        0
    } else {
        get_from_memory::<u32>(show_info + crate::ztshow::layout::info_offsets::NEXT_SHOW_TIME)
    };
    start <= now
}

fn start_scheduled_show(this: u32, show_info: u32, script_id: u16) -> i32 {
    if !has_keeper(show_info) {
        recalculate_schedule(show_info, false);
        return give_up(this, NO_KEEPER);
    }
    if !check_script(this, script_id) {
        recalculate_schedule(show_info, true);
        return give_up(this, NO_SCRIPT);
    }
    let start = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(this, SHOW_SLOT_START) };
    let status = unsafe { start(this) };
    if status != 0 {
        call_stop(this);
    }
    give_up(this, status)
}

/// The warning ahead of a show: its units are called for, and a manned show is reported.
fn announce_show(this: u32) -> i32 {
    let info = || get_from_memory::<u32>(this + crate::ztshow::layout::show_offsets::SHOW_INFO);
    if get_num_units(info(), scheduled_unit_type_id(info())) < 1 {
        recalculate_schedule(info(), true);
        return give_up(this, NO_UNITS);
    }
    save_to_memory(this + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::READY), 1u8);
    post_event(this, EVENT_ANNOUNCED, 0, CATEGORY_SHOW, 0, 1);

    let unit_type_id = scheduled_unit_type_id(info());
    save_to_memory(this + crate::ztshow::layout::show_offsets::SPECIES_TYPE_ID, unit_type_id);
    let unit_type = get_type(globals().ztworldmgr_ptr() as u32, unit_type_id);
    if unit_type != 0 && unsafe { type_check(unit_type, RVA_ANIMAL_TYPE_CHECK) } {
        save_to_memory(this + crate::ztshow::layout::show_offsets::KEEPER_TYPE_ID, 0x2550u32);
    }

    if get_num_units(info(), scheduled_unit_type_id(info())) >= 1 && has_keeper(info()) {
        let habitat = get_from_memory::<u32>(info() + crate::ztshow::layout::info_offsets::HABITAT);
        if habitat != 0 {
            post_habitat_message(habitat, MESSAGE_SHOW_ANNOUNCED, PRIORITY_SHOW_ANNOUNCED);
        }
    }
    0
}

/// `ZTShow::update` (`0x0059e773`): one tick of the show. Returns `0`, or the status that stopped it going ahead.
pub fn update_show(this: u32) -> i32 {
    let show_info = get_from_memory::<u32>(this + crate::ztshow::layout::show_offsets::SHOW_INFO);
    let script_id = get_scheduled_show_script(show_info);
    if script_id == 0 {
        return give_up(this, NO_SCRIPT);
    }
    if started(this, script_id) {
        let status = if get_from_memory::<u8>(this + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::STOPPED)) != 0 { call_stop(this) as i32 } else { run_show(this) };
        return give_up(this, status);
    }

    if check_owning_habitat(show_info) {
        return give_up(this, EMPTY_TANK);
    }
    if get_from_memory::<u8>(this + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::READY)) == 1
        && get_num_units(show_info, scheduled_unit_type_id(show_info)) < 1
    {
        abort_show(this);
        save_to_memory(this + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::READY), 0u8);
        return give_up(this, NO_UNITS);
    }
    if is_start_due(show_info) {
        return start_scheduled_show(this, show_info, script_id);
    }

    let mut warn = 0u8;
    let warn_address = std::ptr::addr_of_mut!(warn) as u32;
    let status = about_to_start(this, warn_address);
    if status != 0 {
        return give_up(this, status as i32);
    }
    if get_from_memory::<u8>(warn_address) != 0 {
        return announce_show(this);
    }
    0
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(PREPARE_CURRENT_ITEM)]
    unsafe extern "thiscall" fn prepare_current_item_detour(this: *const u32, unit_id: u32, perform: *const bool) -> i32 {
        prepare_current_item(this as u32, unit_id, perform as u32)
    }

    #[detour(RUN_CURRENT_ITEM)]
    unsafe extern "thiscall" fn run_current_item_detour(this: *const u32, unit_id: u32) -> i32 {
        run_current_item(this as u32, unit_id)
    }

    #[detour(RUN)]
    unsafe extern "thiscall" fn run_detour(this: *const u32) -> i32 {
        run_show(this as u32)
    }

    #[detour(STOP_1)]
    unsafe extern "thiscall" fn stop_detour(this: *const u32) -> u32 {
        stop_show(this as u32)
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update_detour(this: *const u32) -> i32 {
        update_show(this as u32) as i32
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztshow tick detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
