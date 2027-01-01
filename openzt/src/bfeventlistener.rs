//! `BFEventListenerInterface`'s base virtuals (vtable `0x006321a4`): the two `sendEvent` overloads and the three-argument
//! `getEvents`. None of them holds state of its own.
//!
//! - `sendEvent` (slot `+0x0`, `0x0059da9f`) calls the object's own slot `+0x0` with its six words. An entity calls this
//!   address directly to reach its virtual `sendEvent`; an object whose slot `+0x0` is this function would recurse, as
//!   in vanilla.
//! - `sendEvent` (slot `+0x4`, `0x0059d90e`) and `getEvents` (slot `+0xc`, `0x0043f3aa`) forward to the same slot of the
//!   listener embedded at `ZTAIMgr+0x8`, and do nothing without a `ZTAIMgr`.

use openzt_detour::generated::bfeventlistenerinterface::{GET_EVENTS, SEND_EVENT_0, SEND_EVENT_1};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{globals::globals, util::virtual_method};

const SLOT_SEND_EVENT: u32 = 0x0;
const SLOT_SEND_EVENT_TO: u32 = 0x4;
const SLOT_GET_EVENTS: u32 = 0xc;

type SendEvent = unsafe extern "thiscall" fn(u32, u16, u32, u8, u32, u16, u16);
type SendEventTo = unsafe extern "thiscall" fn(u32, u16, u32, u8, u32, u8, u32, u16, u16);
type GetEvents = unsafe extern "thiscall" fn(u32, u32, u32, u8);

/// The event listener embedded in the `ZTAIMgr`, or `None` without a manager.
fn manager_listener() -> Option<u32> {
    let manager = globals().ztaimgr_ptr() as u32;
    (manager != 0).then(|| manager + crate::ztaimgr::manager::aimgr_offsets::LISTENER)
}

/// `sendEvent` (`0x0059da9f`): the object's own slot `+0x0`.
pub(crate) unsafe fn send_event(this: u32, kind: u16, target: u32, flag: u8, value: u32, extra: u16, count: u16) {
    unsafe { virtual_method::<SendEvent>(this, SLOT_SEND_EVENT)(this, kind, target, flag, value, extra, count) }
}

/// `sendEvent` (`0x0059d90e`): the `ZTAIMgr` listener's slot `+0x4`.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn send_event_to(kind: u16, target: u32, flag_b: u8, value_a: u32, flag_a: u8, value_b: u32, extra: u16, count: u16) {
    let Some(listener) = manager_listener() else { return };
    unsafe { virtual_method::<SendEventTo>(listener, SLOT_SEND_EVENT_TO)(listener, kind, target, flag_b, value_a, flag_a, value_b, extra, count) }
}

/// `getEvents` (`0x0043f3aa`): the `ZTAIMgr` listener's slot `+0xc`.
pub(crate) unsafe fn get_events(events: u32, target: u32, kind: u8) {
    let Some(listener) = manager_listener() else { return };
    unsafe { virtual_method::<GetEvents>(listener, SLOT_GET_EVENTS)(listener, events, target, kind) }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SEND_EVENT_1)]
    unsafe extern "thiscall" fn send_event_detour(this: *const i32, kind: u16, target: u32, flag: u8, value: u32, extra: u16, count: u16) {
        unsafe { send_event(this as u32, kind, target, flag, value, extra, count) }
    }

    #[detour(SEND_EVENT_0)]
    unsafe extern "thiscall" fn send_event_to_detour(_this: *const i32, kind: u16, target: u32, flag_b: u8, value_a: u32, flag_a: u8, value_b: u32, extra: u16, count: u16) {
        unsafe { send_event_to(kind, target, flag_b, value_a, flag_a, value_b, extra, count) }
    }

    #[detour(GET_EVENTS)]
    unsafe extern "thiscall" fn get_events_detour(_this: *const i32, events: u32, target: u32, kind: u8) {
        unsafe { get_events(events, target, kind) }
    }
}

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfeventlistener detours: {e:?}");
    }
}
