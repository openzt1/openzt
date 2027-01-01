//! `BFUnit` live comparison of events and selection against the real bodies (production file
//! `openzt/src/bfunit/events.rs`). The event interface of the live `ZTAIMgr` and the twins' vtables are swapped for
//! recording copies while a case runs, and put back afterwards.

use std::sync::Mutex;

use super::real_unit::{build_unit, destroy_unit, live_animal_types};
use crate::bfunit::{bfunit_offsets, live_support::real_events as real, BFUnit, UnitEvent};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};

const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
const ENTITY_SELECTED: u32 = 0x141;
const VTABLE_WORDS: usize = 0x80;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(entry: String) {
    LOG.lock().unwrap().push(entry);
}

fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

extern "thiscall" fn send_event(this: u32, kind: u16, target: u32, flag: u8, source_id: u32, source_tag: u8, value: u32, extra: u16, count: u16) {
    record(format!("sendEvent {this:#x} {kind:#x} {target:#x} {flag} {source_id:#x} {source_tag:#x} {value:#x} {extra:#x} {count:#x}"));
}

extern "thiscall" fn interface_get_events(this: u32, out: u32, id: u32, tag: u32) {
    record(format!("interface getEvents {this:#x} {out:#x} {id:#x} {tag:#x}"));
}

extern "thiscall" fn unit_get_events(_this: u32, out: u32, id: u32, tag: u32) {
    record(format!("getEvents {out:#x} {id:#x} {tag:#x}"));
}

extern "thiscall" fn unit_get_events_into(this: u32, out: u32) {
    record(format!("getEvents into +{:#x}", out.wrapping_sub(this)));
}

/// A copy of the vtable of the object at `object` with `slots` replaced, installed until [`Self::restore`].
struct SwappedVtable {
    object: u32,
    original: u32,
    _copy: Box<[u32; VTABLE_WORDS]>,
}

impl SwappedVtable {
    fn install(object: u32, slots: &[(u32, u32)]) -> Self {
        let original: u32 = get_from_memory(object);
        let mut copy = Box::new([0u32; VTABLE_WORDS]);
        for (index, word) in copy.iter_mut().enumerate() {
            *word = get_from_memory(original + index as u32 * 4);
        }
        for &(slot, function) in slots {
            copy[slot as usize / 4] = function;
        }
        save_to_memory(object, copy.as_ptr() as u32);
        Self { object, original, _copy: copy }
    }

    fn restore(self) {
        save_to_memory(self.object, self.original);
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// `BFUNIT_EVENTS_LIVE`: `sendEvent`, both `getEvents`, `listen` and `cleanupEvents`.
pub(crate) fn run_bfunit_events_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_EVENTS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    let types = live_animal_types(1);
    if manager == 0 || types.is_empty() {
        return finish_test(test_name, vec!["no ZTAIMgr or no animal in the live zoo".to_string()], failure_log);
    }
    let (a, b) = (build_unit(types[0]), build_unit(types[0]));
    take_log();

    let interface = SwappedVtable::install(manager + crate::ztaimgr::manager::aimgr_offsets::LISTENER, &[(0x4, send_event as *const () as u32), (0xc, interface_get_events as *const () as u32)]);
    let events = [
        UnitEvent { kind: 1, target: 2, flag: 3, source_id: 4, source_tag: 5, value: 6, extra: 7, count: 8 },
        UnitEvent { kind: u16::MAX, target: u32::MAX, flag: u8::MAX, source_id: 0, source_tag: 0x55, value: 0x8000_0000, extra: 0, count: u16::MAX },
    ];
    for event in events {
        real::send_event(a, event);
        let real_log = take_log();
        BFUnit::send_event(event);
        compare(&mut failures, &format!("sendEvent {event:?}"), real_log, take_log());
    }
    for [out, id, tag] in [[1u32, 2, 3], [u32::MAX, 0, 0x55]] {
        real::get_events(a, out, id, tag);
        let real_log = take_log();
        BFUnit::get_events(out, id, tag);
        compare(&mut failures, &format!("getEvents {out:#x} {id:#x} {tag:#x}"), real_log, take_log());
    }
    interface.restore();

    let vtables: Vec<SwappedVtable> = [a, b].map(|unit| SwappedVtable::install(unit, &[(0xc, unit_get_events as *const () as u32)])).into();
    for id in [0u32, 7, u32::MAX] {
        for unit in [a, b] {
            save_to_memory(unit + 0x124, id);
        }
        real::get_events_into(a, 0x1234);
        let real_log = take_log();
        BFUnit(b).get_events_into(0x1234);
        compare(&mut failures, &format!("getEvents into, id {id:#x}"), real_log, take_log());
    }
    vtables.into_iter().for_each(SwappedVtable::restore);

    let vtables: Vec<SwappedVtable> = [a, b].map(|unit| SwappedVtable::install(unit, &[(0x8, unit_get_events_into as *const () as u32)])).into();
    real::listen(a);
    let real_log = take_log();
    BFUnit(b).listen();
    compare(&mut failures, "listen", real_log, take_log());
    vtables.into_iter().for_each(SwappedVtable::restore);

    // `cleanupEvents` reads only the vector, so a block of words stands in for the entity.
    for events in [0u32, 1, 3] {
        let run = |port: bool| {
            let mut entity = [0x1111_1111u32, 0x2000_0000, 0x2000_0000 + events * 0x1c, 0x2000_0100, 0x2222_2222];
            let address = entity.as_mut_ptr() as u32;
            if port {
                BFUnit(address).cleanup_events();
            } else {
                real::cleanup_events(address);
            }
            get_from_memory::<[u32; 5]>(address)
        };
        compare(&mut failures, &format!("cleanupEvents of {events}"), run(false), run(true));
    }

    destroy_unit(a);
    destroy_unit(b);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_SELECTION_LIVE`: `setSelected` and `getAIInfoOn` with the manager's toggle off and on.
pub(crate) fn run_bfunit_selection_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_SELECTION_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    let types = live_animal_types(2);
    if manager == 0 || types.is_empty() {
        return finish_test(test_name, vec!["no ZTAIMgr or no animal in the live zoo".to_string()], failure_log);
    }
    let saved: u32 = get_from_memory(manager + crate::ztaimgr::manager::aimgr_offsets::SHOW_SELECTED);
    let mut toggled = false;
    for ty in types {
        for enabled in [0u32, 1] {
            save_to_memory(manager + crate::ztaimgr::manager::aimgr_offsets::SHOW_SELECTED, enabled);
            for initial in [0u32, 1, 5] {
                let (a, b) = (build_unit(ty), build_unit(ty));
                for unit in [a, b] {
                    save_to_memory(unit + bfunit_offsets::AI_INFO_SHOWN, initial);
                }
                compare(&mut failures, &format!("getAIInfoOn {initial}"), real::get_ai_info_on(a), BFUnit(b).get_ai_info_on());
                for selected in [true, false, true] {
                    real::set_selected(a, selected);
                    BFUnit(b).set_selected(selected);
                    let read = |unit: u32| (get_from_memory::<u8>(unit + ENTITY_SELECTED), get_from_memory::<u32>(unit + bfunit_offsets::AI_INFO_SHOWN));
                    compare(&mut failures, &format!("type {ty:#x} enabled {enabled} initial {initial} selected {selected}"), read(a), read(b));
                    toggled |= read(a).1 != initial;
                }
                destroy_unit(a);
                destroy_unit(b);
            }
        }
    }
    save_to_memory(manager + crate::ztaimgr::manager::aimgr_offsets::SHOW_SELECTED, saved);
    if !toggled {
        failures.push("no case toggled the AI information".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
