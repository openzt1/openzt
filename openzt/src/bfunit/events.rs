//! `BFUnit`'s events and selection.
//!
//! A unit's events go to `ZTAIMgr`'s event interface (`+0x8` of the manager): `listen` asks the virtual `getEvents`
//! for the unit's event vector (`+0x4`), which tags the request with the unit's id and passes it to the manager, and
//! `sendEvent` forwards its arguments unchanged. `sendEvent`, the three-argument `getEvents` and `cleanupEvents` are
//! shared with other entity classes, so they read nothing that is specific to a unit.
//!
//! `cleanupEvents` empties the vector in place; the events are plain data and the buffer stays vanilla's.
//!
//! Vanilla faults in `setSelected` with a null `ZTAIMgr`; the port only stores the flag.

use openzt_detour::generated::bfunit::{CLEANUP_EVENTS, GET_AIINFO_ON, GET_EVENTS_0, GET_EVENTS_1, LISTEN, SEND_EVENT, SET_SELECTED};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{bfunit_offsets, BFUnit, GLOBAL_ZTAIMGR, UNIT_TYPE_TAG_RVA};
use crate::{
    util::{get_from_memory, virtual_method},
    ztmegatilemgr::entity_type_matches,
};

/// `BFEntity` fields: the event vector (begin, end), the entity id and the selected byte.
const EVENTS_BEGIN: u32 = 0x4;
const EVENTS_END: u32 = 0x8;
const ENTITY_ID: u32 = 0x124;
const ENTITY_SELECTED: u32 = 0x141;
/// The source tag a unit's event requests carry.
const UNIT_EVENT_SOURCE_TAG: u32 = 0x55;

/// The event interface inside `ZTAIMgr`.
const AIMGR_EVENTS: u32 = 0x8;
/// A manager word that is non-zero while AI information can be toggled on selected units.
const AIMGR_AI_INFO_ENABLED: u32 = 0x104;
const EVENTS_SLOT_SEND_EVENT: u32 = 0x4;
const EVENTS_SLOT_GET_EVENTS: u32 = 0xc;

const SLOT_GET_EVENTS_FOR_VECTOR: u32 = 0x8;
const SLOT_GET_EVENTS: u32 = 0xc;
const SLOT_GET_AI_INFO_ON: u32 = 0x60;

type SendEvent = unsafe extern "thiscall" fn(u32, u16, u32, u8, u32, u8, u32, u16, u16);

/// `ZTAIMgr`'s event interface, or `None` without a manager.
fn ai_events() -> Option<u32> {
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    (manager != 0).then(|| manager + AIMGR_EVENTS)
}

/// The arguments of `sendEvent`.
#[derive(Clone, Copy, Debug)]
pub struct UnitEvent {
    pub kind: u16,
    pub target: u32,
    pub flag: u8,
    pub source_id: u32,
    pub source_tag: u8,
    pub value: u32,
    pub extra: u16,
    pub count: u16,
}

impl BFUnit {
    /// `BFUnit::sendEvent` (`0x0059def9`), which does not read the entity it is called on.
    pub fn send_event(event: UnitEvent) {
        let Some(events) = ai_events() else { return };
        let send = unsafe { virtual_method::<SendEvent>(events, EVENTS_SLOT_SEND_EVENT) };
        let UnitEvent { kind, target, flag, source_id, source_tag, value, extra, count } = event;
        unsafe { send(events, kind, target, flag, source_id, source_tag, value, extra, count) };
    }

    /// `BFUnit::getEvents(out, id, tag)` (`0x00434a04`), which does not read the entity it is called on.
    pub fn get_events(out: u32, id: u32, tag: u32) {
        let Some(events) = ai_events() else { return };
        let get = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32)>(events, EVENTS_SLOT_GET_EVENTS) };
        unsafe { get(events, out, id, tag) };
    }

    /// `BFUnit::getEvents(out)` (`0x00435cdb`): the virtual three-argument `getEvents` for this unit's id.
    pub fn get_events_into(self, out: u32) {
        let get = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32)>(self.0, SLOT_GET_EVENTS) };
        unsafe { get(self.0, out, self.read(ENTITY_ID), UNIT_EVENT_SOURCE_TAG) };
    }

    /// `BFUnit::listen` (`0x00435cf1`): the virtual `getEvents` into the unit's event vector.
    pub fn listen(self) {
        let get = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.0, SLOT_GET_EVENTS_FOR_VECTOR) };
        unsafe { get(self.0, self.0 + EVENTS_BEGIN) };
    }

    /// `BFUnit::cleanupEvents` (`0x0043f4a0`): empties the event vector.
    pub fn cleanup_events(self) {
        let begin: u32 = self.read(EVENTS_BEGIN);
        self.write(EVENTS_END, begin);
    }

    /// `BFUnit::getAIInfoOn` (`0x0043358f`).
    pub fn get_ai_info_on(self) -> u32 {
        self.read(bfunit_offsets::FIELD_200)
    }

    /// `BFUnit::setSelected(selected)` (`0x004ee4a4`): stores the flag and, while the manager allows it, toggles the
    /// AI information of a unit-typed entity on every call.
    pub fn set_selected(self, selected: bool) {
        self.write(ENTITY_SELECTED, u8::from(selected));
        let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
        if manager == 0 || get_from_memory::<u32>(manager + AIMGR_AI_INFO_ENABLED) == 0 || !unsafe { entity_type_matches(self.0, UNIT_TYPE_TAG_RVA) } {
            return;
        }
        let shown = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.0, SLOT_GET_AI_INFO_ON) };
        let on = u32::from(unsafe { shown(self.0) } == 0);
        self.write(bfunit_offsets::FIELD_200, on);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SEND_EVENT)]
    unsafe extern "thiscall" fn send_event(_this: *const u32, kind: u16, target: u32, flag: u8, source_id: u32, source_tag: u8, value: u32, extra: u16, count: u16) {
        BFUnit::send_event(UnitEvent { kind, target, flag, source_id, source_tag, value, extra, count })
    }

    #[detour(GET_EVENTS_0)]
    unsafe extern "thiscall" fn get_events(_this: *const u32, out: u32, id: u32, tag: u32) {
        BFUnit::get_events(out, id, tag)
    }

    #[detour(GET_EVENTS_1)]
    unsafe extern "thiscall" fn get_events_into(this: *const u32, out: u32) {
        BFUnit(this as u32).get_events_into(out)
    }

    #[detour(LISTEN)]
    unsafe extern "thiscall" fn listen(this: *const u32) {
        BFUnit(this as u32).listen()
    }

    #[detour(CLEANUP_EVENTS)]
    unsafe extern "thiscall" fn cleanup_events(this: *const u32) {
        BFUnit(this as u32).cleanup_events()
    }

    #[detour(GET_AIINFO_ON)]
    unsafe extern "thiscall" fn get_ai_info_on(this: *const u32) -> u32 {
        BFUnit(this as u32).get_ai_info_on()
    }

    #[detour(SET_SELECTED)]
    unsafe extern "thiscall" fn set_selected(this: *const u32, selected: bool) {
        BFUnit(this as u32).set_selected(selected)
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::UnitEvent;

        pub(crate) fn send_event(this: u32, event: UnitEvent) {
            let UnitEvent { kind, target, flag, source_id, source_tag, value, extra, count } = event;
            unsafe { super::SEND_EVENT_DETOUR.call(this as *const u32, kind, target, flag, source_id, source_tag, value, extra, count) }
        }
        pub(crate) fn get_events(this: u32, out: u32, id: u32, tag: u32) {
            unsafe { super::GET_EVENTS_0_DETOUR.call(this as *const u32, out, id, tag) }
        }
        pub(crate) fn get_events_into(this: u32, out: u32) {
            unsafe { super::GET_EVENTS_1_DETOUR.call(this as *const u32, out) }
        }
        pub(crate) fn listen(this: u32) {
            unsafe { super::LISTEN_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn cleanup_events(this: u32) {
            unsafe { super::CLEANUP_EVENTS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_ai_info_on(this: u32) -> u32 {
            unsafe { super::GET_AIINFO_ON_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_selected(this: u32, selected: bool) {
            unsafe { super::SET_SELECTED_DETOUR.call(this as *const u32, selected) }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit event detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
