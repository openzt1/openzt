//! Compares `BFEntity`'s per-tick driver and event forwards (production file `openzt/src/bfentity/tick.rs`) against
//! vanilla over fake entities with a recording vtable and a fake `ZTAIMgr` whose embedded listener records events. The
//! "real" pole runs the pre-detour body (`tick::test_real`), the "port" pole runs the address through `.hooked()`.
//!
//! - `BFENTITY_UPDATE_FAKE`: `update` over update flags, frozen and paused bytes, slot positions, periods and countdowns.
//! - `BFENTITY_EVENTS_FAKE`: both `sendEvent` overloads (with and without a `ZTAIMgr`) and `getEvents`.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::bfentity::{GET_EVENTS, SEND_EVENT_0, SEND_EVENT_1, UPDATE};

use crate::bfentity::{tick::test_real as real, BFENTITY_SIZE};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};

const MAX_FAILURES: usize = 40;
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;

static LOG: Mutex<Vec<Vec<u32>>> = Mutex::new(Vec::new());
static CURRENT: Mutex<u32> = Mutex::new(0);

fn record(tag: u32, this: u32, relative: bool, args: &[u32]) {
    let this = if relative { this.wrapping_sub(*CURRENT.lock().unwrap()) } else { this };
    let mut entry = vec![tag, this];
    entry.extend_from_slice(args);
    LOG.lock().unwrap().push(entry);
}

fn take_log() -> Vec<Vec<u32>> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

macro_rules! entity_stub {
    ($name:ident, $tag:expr $(, $arg:ident)*) => {
        extern "thiscall" fn $name(this: u32 $(, $arg: u32)*) -> u32 {
            record($tag, this, true, &[$($arg),*]);
            0
        }
    };
}

entity_stub!(stub_get_events, 10, a, b, c);
entity_stub!(stub_listen, 11);
entity_stub!(stub_cleanup, 12);
entity_stub!(stub_do_conditionals, 13);
entity_stub!(stub_update_status, 14);
entity_stub!(stub_run_behavior_set, 15);
entity_stub!(stub_update_goals, 16);
entity_stub!(stub_update_animation, 17, a);
entity_stub!(stub_update_position, 18, a);

extern "thiscall" fn stub_listener_send(this: u32, a: u32, b: u32, c: u32, d: u32, e: u32, f: u32, g: u32, h: u32) -> u32 {
    record(20, this, false, &[a, b, c, d, e, f, g, h]);
    0
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_mut_ptr() as u32
}

fn vtable() -> u32 {
    let mut slots = vec![0u32; 0x120 / 4];
    for (offset, function) in [
        (0xc, stub_get_events as *const () as usize),
        (0x10, stub_listen as *const () as usize),
        (0x14, stub_cleanup as *const () as usize),
        (0x2c, stub_do_conditionals as *const () as usize),
        (0x30, stub_update_status as *const () as usize),
        (0x34, stub_run_behavior_set as *const () as usize),
        (0x38, stub_update_goals as *const () as usize),
        (0x40, stub_update_animation as *const () as usize),
        (0x44, stub_update_position as *const () as usize),
    ] {
        slots[offset / 4] = function as u32;
    }
    leak_words(slots)
}

fn manager(listener_vtable: u32, period: u32) -> u32 {
    let mut words = vec![0u32; vanilla::ZT_AI_MGR / 4];
    words[2] = listener_vtable;
    words[0x124 / 4] = period;
    leak_words(words)
}

fn entity(vtable: u32, entity_type: u32, seed: u32) -> u32 {
    let mut words: Vec<u32> = (0..BFENTITY_SIZE as u32 / 4).map(|i| seed.wrapping_add(i).wrapping_mul(0x85eb_ca6b)).collect();
    words[0] = vtable;
    words[0x128 / 4] = entity_type;
    leak_words(words)
}

fn snapshot(entity: u32) -> Vec<u32> {
    (0..BFENTITY_SIZE as u32 / 4).map(|index| get_from_memory::<u32>(entity + index * 4)).collect()
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// `BFENTITY_UPDATE_FAKE`.
pub(crate) fn run_bfentity_update_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_UPDATE_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let saved_manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    let vtable = vtable();
    let listener_vtable = leak_words(vec![0, stub_listener_send as *const () as usize as u32, 0, 0]);

    for period in [0u32, 5, 100] {
        save_to_memory(GLOBAL_ZTAIMGR, manager(listener_vtable, period));
        for updates in [0u32, 1] {
            let entity_type = leak_words(vec![0u32; 0x40]);
            save_to_memory(entity_type + 0x84, updates);
            for (paused, frozen) in [(0u8, 0u8), (1, 0), (0, 1), (1, 1)] {
                for slot in [0i32, 4, 6, 200, -1] {
                    for countdown in [0i32, 3, -2] {
                        for step in [0u32, 1, 7] {
                            let (real_entity, port_entity) = (entity(vtable, entity_type, 5), entity(vtable, entity_type, 5));
                            for e in [real_entity, port_entity] {
                                save_to_memory(e + 0x142, paused);
                                save_to_memory(e + 0x143, frozen);
                                save_to_memory(e + 0x148, slot);
                                save_to_memory(e + 0x14c, countdown);
                            }
                            let label = format!("period={period} updates={updates} paused={paused} frozen={frozen} slot={slot} countdown={countdown} step={step}");
                            *CURRENT.lock().unwrap() = real_entity;
                            take_log();
                            real::update(real_entity, step);
                            let real_log = take_log();
                            *CURRENT.lock().unwrap() = port_entity;
                            unsafe { UPDATE.hooked()(port_entity as *const u32, step) };
                            let port_log = take_log();
                            compare(&mut failures, &format!("{label} calls"), real_log, port_log);
                            compare(&mut failures, &format!("{label} words"), snapshot(real_entity), snapshot(port_entity));
                        }
                    }
                }
            }
        }
    }

    save_to_memory(GLOBAL_ZTAIMGR, saved_manager);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITY_EVENTS_FAKE`.
pub(crate) fn run_bfentity_events_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_EVENTS_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let saved_manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    let vtable = vtable();
    let listener_vtable = leak_words(vec![0, stub_listener_send as *const () as usize as u32, 0, 0]);
    let fake_manager = manager(listener_vtable, 10);
    let words = [1u32, 0x2222, 3, 0x44444, 5, 6];

    for with_manager in [true, false] {
        save_to_memory(GLOBAL_ZTAIMGR, if with_manager { fake_manager } else { 0 });
        let (real_entity, port_entity) = (entity(vtable, 0x1000, 11), entity(vtable, 0x1000, 11));
        let run = |label: &str, real_call: &dyn Fn(), port_call: &dyn Fn(), failures: &mut Vec<String>| {
            *CURRENT.lock().unwrap() = real_entity;
            take_log();
            real_call();
            let real_log = take_log();
            *CURRENT.lock().unwrap() = port_entity;
            port_call();
            let port_log = take_log();
            compare(failures, &format!("manager={with_manager} {label}"), real_log, port_log);
        };
        run(
            "sendEvent",
            &|| real::send_event(real_entity, words),
            &|| unsafe { SEND_EVENT_0.hooked()(port_entity as *const u32, words[0], words[1], words[2], words[3], words[4], words[5]) },
            &mut failures,
        );
        run(
            "sendEvent(unit)",
            &|| real::send_unit_event(real_entity, words),
            &|| unsafe { SEND_EVENT_1.hooked()(port_entity as *const u32, words[0], words[1], words[2], words[3], words[4], words[5]) },
            &mut failures,
        );
        run("getEvents", &|| real::get_events(real_entity, 0x99), &|| unsafe { GET_EVENTS.hooked()(port_entity as *const u32, 0x99) }, &mut failures);
    }

    save_to_memory(GLOBAL_ZTAIMGR, saved_manager);
    finish_test(test_name, failures, failure_log)
}
