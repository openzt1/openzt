//! `BFEntity`'s per-tick driver and event forwards: `update`, both `sendEvent` overloads and `getEvents`.
//!
//! `update` runs the entity's virtual tick steps around two timers: the AI time slot (`+0x148`), which advances by
//! the step and wraps at `ZTAIMgr+0x124`, and the countdown (`+0x14c`) that suppresses the behavior-set and goal steps
//! while positive. Every step is a vtable call (`BFUnit` and below override most of them), so a call on an entity of
//! unknown class goes through its vtable. Entities flagged paused (`+0x142`) or frozen (`+0x143`) only animate.
//!
//! `sendEvent` (slot 0) forwards to the event listener embedded at `ZTAIMgr+0x8` (vtable `+4`) tagged `0x45` with the
//! entity's id; the second overload forwards to `BFUnit::sendEvent` tagged `0x55`. `getEvents` calls the entity's own
//! `getEvents` slot (`+0xc`) with its id and tag `0x45`.
//!
//! ## Differences from vanilla
//! - An entity with no type, and a missing `ZTAIMgr`, are skipped where vanilla faults (`update` treats a missing manager
//!   as a slot period of `0`; `sendEvent` sends nothing).

use openzt_detour::generated::bfentity::{GET_EVENTS, SEND_EVENT_0, SEND_EVENT_1, UPDATE};
use openzt_detour::generated::bfunit::SEND_EVENT as BFUNIT_SEND_EVENT;
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{read, write, GLOBAL_ZTAIMGR, ID, ID_BUCKET, ID_BUCKET_RESERVED, ENTITY_TYPE};
use crate::util::{get_from_memory, virtual_method};

const VTABLE_GET_EVENTS: u32 = 0xc;
const VTABLE_LISTEN: u32 = 0x10;
const VTABLE_CLEANUP_EVENTS: u32 = 0x14;
const VTABLE_DO_CONDITIONALS: u32 = 0x2c;
const VTABLE_UPDATE_STATUS_VARIABLES: u32 = 0x30;
const VTABLE_RUN_BEHAVIOR_SET: u32 = 0x34;
const VTABLE_UPDATE_GOALS: u32 = 0x38;
const VTABLE_UPDATE_ANIMATION: u32 = 0x40;
const VTABLE_UPDATE_POSITION: u32 = 0x44;

const TYPE_UPDATES: u32 = 0x84;
const PAUSED: u32 = 0x142;
const FROZEN: u32 = 0x143;
const LISTENER_VTABLE_SEND_EVENT: u32 = 4;
const AIMGR_SLOT_PERIOD: u32 = 0x124;

const ENTITY_EVENT_TAG: u32 = 0x45;
const UNIT_EVENT_TAG: u8 = 0x55;

/// Runs the no-argument vtable slot at `offset`.
unsafe fn call_slot(this: u32, offset: u32) {
    let slot: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(this, offset) };
    unsafe { slot(this) };
}

/// Runs the one-argument vtable slot at `offset`.
unsafe fn call_slot_with(this: u32, offset: u32, argument: u32) {
    let slot: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(this, offset) };
    unsafe { slot(this, argument) };
}

/// `BFEntity::update` (`0x43494e`): one tick of `step` time units. Does nothing for an entity whose type does not update.
pub(crate) unsafe fn update(this: u32, step: u32) {
    let entity_type = unsafe { read(this + ENTITY_TYPE) };
    if entity_type == 0 || unsafe { read(entity_type + TYPE_UPDATES) } == 0 {
        return;
    }
    unsafe {
        call_slot(this, VTABLE_LISTEN);
        let manager = read(GLOBAL_ZTAIMGR);
        let running = || get_from_memory::<u8>(this + FROZEN) == 0 && get_from_memory::<u8>(this + PAUSED) == 0;
        if running() {
            call_slot_with(this, VTABLE_UPDATE_POSITION, step);
        }
        call_slot_with(this, VTABLE_UPDATE_ANIMATION, step);
        if running() {
            let period = if manager == 0 { 0 } else { read(manager + AIMGR_SLOT_PERIOD) as i32 };
            let slot = (read(this + ID_BUCKET) as i32).wrapping_add(step as i32);
            write(this + ID_BUCKET, slot as u32);
            if slot > period {
                write(this + ID_BUCKET, if period > 0 { slot.wrapping_rem(period) as u32 } else { 0 });
                call_slot(this, VTABLE_UPDATE_STATUS_VARIABLES);
                call_slot(this, VTABLE_DO_CONDITIONALS);
            }
            let countdown = read(this + ID_BUCKET_RESERVED) as i32;
            if countdown > 0 {
                write(this + ID_BUCKET_RESERVED, countdown.wrapping_sub(step as i32) as u32);
                call_slot(this, VTABLE_CLEANUP_EVENTS);
                return;
            }
            call_slot(this, VTABLE_RUN_BEHAVIOR_SET);
            call_slot(this, VTABLE_UPDATE_GOALS);
        }
        call_slot(this, VTABLE_CLEANUP_EVENTS);
    }
}

/// `BFEntity::sendEvent` (slot 0, `0x4f2bd5`): forwards its six words to the `ZTAIMgr` listener with the entity's id
/// and tag `0x45` between them. Sends nothing without a `ZTAIMgr`.
pub(crate) unsafe fn send_event(this: u32, words: [u32; 6]) {
    let manager = unsafe { read(GLOBAL_ZTAIMGR) };
    if manager == 0 {
        return;
    }
    let listener = manager + crate::ztaimgr::manager::aimgr_offsets::LISTENER;
    type Send = unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32, u32, u32);
    let send: Send = unsafe { virtual_method(listener, LISTENER_VTABLE_SEND_EVENT) };
    let [kind, target, flag, value, extra, count] = words;
    unsafe { send(listener, kind, target, flag, read(this + ID), ENTITY_EVENT_TAG, value, extra, count) };
}

/// `BFEntity::sendEvent` (second overload, `0x59df63`): `BFUnit::sendEvent` with the entity's id and tag `0x55`.
pub(crate) unsafe fn send_unit_event(this: u32, words: [u32; 6]) {
    let [kind, target, flag, value, extra, count] = words;
    unsafe { BFUNIT_SEND_EVENT.hooked()(this as *const u32, kind as u16, target, flag as u8, read(this + ID), UNIT_EVENT_TAG, value, extra as u16, count as u16) };
}

/// `BFEntity::getEvents` (`0x5ffa19`): the entity's own `getEvents` slot (`+0xc`) for `argument`, its id and tag `0x45`.
pub(crate) unsafe fn get_events(this: u32, argument: u32) {
    let slot: unsafe extern "thiscall" fn(u32, u32, u32, u32) = unsafe { virtual_method(this, VTABLE_GET_EVENTS) };
    unsafe { slot(this, argument, read(this + ID), ENTITY_EVENT_TAG) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update_detour(this: *const u32, step: u32) {
        unsafe { update(this as u32, step) }
    }

    #[detour(SEND_EVENT_0)]
    unsafe extern "thiscall" fn send_event_detour(this: *const u32, a: u32, b: u32, c: u32, d: u32, e: u32, f: u32) {
        unsafe { send_event(this as u32, [a, b, c, d, e, f]) }
    }

    #[detour(SEND_EVENT_1)]
    unsafe extern "thiscall" fn send_unit_event_detour(this: *const u32, a: u32, b: u32, c: u32, d: u32, e: u32, f: u32) {
        unsafe { send_unit_event(this as u32, [a, b, c, d, e, f]) }
    }

    #[detour(GET_EVENTS)]
    unsafe extern "thiscall" fn get_events_detour(this: *const u32, argument: u32) {
        unsafe { get_events(this as u32, argument) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn update(this: u32, step: u32) {
            unsafe { super::UPDATE_DETOUR.call(this as *const u32, step) }
        }
        pub(crate) fn send_event(this: u32, words: [u32; 6]) {
            unsafe { super::SEND_EVENT_0_DETOUR.call(this as *const u32, words[0], words[1], words[2], words[3], words[4], words[5]) }
        }
        pub(crate) fn send_unit_event(this: u32, words: [u32; 6]) {
            unsafe { super::SEND_EVENT_1_DETOUR.call(this as *const u32, words[0], words[1], words[2], words[3], words[4], words[5]) }
        }
        pub(crate) fn get_events(this: u32, argument: u32) {
            unsafe { super::GET_EVENTS_DETOUR.call(this as *const u32, argument) }
        }
    }
}

pub(super) fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentity tick detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
