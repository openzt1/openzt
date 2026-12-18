//! Compares `BFOverlay` (production file `openzt/src/bfoverlay.rs`) against vanilla. The "real" pole runs the pre-detour
//! body through `bfoverlay::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `BFOVERLAY_DETOURS_ENABLED`: every detour is installed.
//! - `BFOVERLAY_FAKE`: the constructor and destructor over standalone entities.
//! - `BFOVERLAY_MAP_LIVE`: `addToMap` and `removeFromMap` against the live map: the entity joins and leaves the map's
//!   overlay list (`+0x64`) and shadow set (`+0x68`), and the name is set the same way.
//! - `BFOVERLAY_SAVE_LOAD`: `save`'s bytes, and `load` over the same stream and every truncation of it.

use std::io::Write;

use openzt_detour::generated::bfoverlay::{ADD_TO_MAP, CONSTRUCTOR, DESTRUCTOR_0, LOAD, REMOVE_FROM_MAP, SAVE};
use tracing::error;

use crate::bfentity::geometry::world_map;
use crate::bfoverlay::{live_support as bfoverlay_live_support, test_real as real, BFOVERLAY_SIZE};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::reimplementation_tests::tests::bfbehaviorset::build_fake_type;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::object_bytes;

const MAX_FAILURES: usize = 40;
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
const MAP_OVERLAY_LIST: u32 = 0x64;
const MAP_SHADOW_SET: u32 = 0x68;

pub(crate) fn run_bfoverlay_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAY_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = bfoverlay_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn allocate() -> u32 {
    Box::leak(vec![0xcdcd_cdcdu32; BFOVERLAY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32
}

/// The vtable and the scalar block a constructor decides.
pub(crate) fn scalars(entity: u32) -> Vec<u32> {
    std::iter::once(0).chain((0x114..0x154).step_by(4)).chain([0x13c]).map(|offset| get_from_memory::<u32>(entity + offset)).collect()
}

/// `BFOVERLAY_FAKE`.
pub(crate) fn run_bfoverlay_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAY_FAKE";
    let mut failures: Vec<String> = Vec::new();
    for entity_type in [0u32, 0x1234_5678] {
        let (r, p) = (allocate(), allocate());
        real::constructor(r, entity_type);
        let returned = unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type) };
        compare(&mut failures, &format!("type {entity_type:#x} constructor"), scalars(r), scalars(p));
        compare(&mut failures, "constructor return", p, returned as u32);
        compare(&mut failures, "constructor vtable", 0x0062_d5d0, get_from_memory::<u32>(p));

        real::destructor(r);
        let returned = unsafe { DESTRUCTOR_0.hooked()(p as *const u32) };
        compare(&mut failures, &format!("type {entity_type:#x} destructor vtable"), get_from_memory::<u32>(r), get_from_memory::<u32>(p));
        compare(&mut failures, "destructor return", p, returned as u32);
    }
    finish_test(test_name, failures, failure_log)
}

/// How many nodes of the map's overlay list hold `entity`.
fn overlay_count(map: u32, entity: u32) -> u32 {
    let sentinel = get_from_memory::<u32>(map + MAP_OVERLAY_LIST);
    let (mut node, mut count) = (get_from_memory::<u32>(sentinel), 0);
    while node != sentinel && node != 0 {
        count += u32::from(get_from_memory::<u32>(node + 8) == entity);
        node = get_from_memory::<u32>(node);
    }
    count
}

/// Whether the map's shadow set (a tree of `uint` keys at node `+0x10`) holds `entity`.
fn shadow_contains(map: u32, entity: u32) -> bool {
    let header = get_from_memory::<u32>(map + MAP_SHADOW_SET);
    let (mut best, mut node) = (header, get_from_memory::<u32>(header + 4));
    while node != 0 {
        if get_from_memory::<u32>(node + 0x10) < entity {
            node = get_from_memory::<u32>(node + 0xc);
        } else {
            best = node;
            node = get_from_memory::<u32>(node + 8);
        }
    }
    best != header && entity >= get_from_memory::<u32>(best + 0x10)
}

/// `BFOVERLAY_MAP_LIVE`.
pub(crate) fn run_bfoverlay_map_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAY_MAP_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        failures.push("no world map".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let (r, p) = (allocate(), allocate());
    real::constructor(r, 0);
    real::constructor(p, 0);
    for (label, entity, port) in [("real", r, false), ("port", p, true)] {
        compare(&mut failures, &format!("{label} before: overlay count"), overlay_count(map, entity), 0);
        compare(&mut failures, &format!("{label} before: shadow"), shadow_contains(map, entity), false);
        let added = if port { unsafe { ADD_TO_MAP.hooked()(entity as *const u32) } } else { real::add_to_map(entity) };
        compare(&mut failures, &format!("{label} addToMap result"), added, true);
        compare(&mut failures, &format!("{label} after add: overlay count"), overlay_count(map, entity), 1);
        compare(&mut failures, &format!("{label} after add: shadow"), shadow_contains(map, entity), true);
        if port {
            unsafe { REMOVE_FROM_MAP.hooked()(entity as *const u32, true) };
        } else {
            real::remove_from_map(entity);
        }
        compare(&mut failures, &format!("{label} after remove: overlay count"), overlay_count(map, entity), 0);
        compare(&mut failures, &format!("{label} after remove: shadow"), shadow_contains(map, entity), false);
    }
    compare(&mut failures, "name after addToMap", object_bytes(r + 0x108), object_bytes(p + 0x108));

    real::destructor(r);
    real::destructor(p);
    finish_test(test_name, failures, failure_log)
}

/// An overlay over the fake type with distinct values in every saved scalar.
fn saved_overlay() -> u32 {
    let entity = allocate();
    real::constructor(entity, build_fake_type());
    for (offset, value) in [(0x114u32, 0x201u32), (0x118, 0x302), (0x11c, 0x403), (0x12c, 0x5a5a_0007), (0x124, 0x1234_5678), (0x138, 0xdead_0138u32)] {
        save_to_memory(entity + offset, value);
    }
    entity
}

/// The words a load decides.
fn loaded_state(entity: u32) -> Vec<u32> {
    [0x114, 0x118, 0x11c, 0x12c, 0x124, 0x138].iter().map(|&offset| get_from_memory::<u32>(entity + offset)).collect()
}

/// `BFOVERLAY_SAVE_LOAD`.
pub(crate) fn run_bfoverlay_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAY_SAVE_LOAD";
    let mut failures: Vec<String> = Vec::new();
    if get_from_memory::<u32>(GLOBAL_ZTAIMGR) == 0 {
        failures.push("GLOBAL_ZTAIMgr is null".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let source = saved_overlay();
    io_redirect::begin_capture();
    let real_ok = real::save(source, std::ptr::null());
    let real_bytes = io_redirect::end_capture();
    io_redirect::begin_capture();
    let port_ok = unsafe { SAVE.hooked()(source as *const u32, std::ptr::null()) };
    let port_bytes = io_redirect::end_capture();
    compare(&mut failures, "save result", real_ok, port_ok);
    compare(&mut failures, "save result is true", port_ok, true);
    compare(&mut failures, "save bytes", real_bytes.clone(), port_bytes);

    let version = 0x43;
    for length in (0..=real_bytes.len()).filter(|length| *length == real_bytes.len() || length % 3 == 0) {
        let bytes = real_bytes[..length].to_vec();
        let (r, p) = (saved_overlay(), saved_overlay());
        for entity in [r, p] {
            for offset in [0x114, 0x118, 0x11c, 0x12c, 0x124, 0x138] {
                save_to_memory(entity + offset, 0);
            }
        }
        io_redirect::begin_replay(bytes.clone());
        let real_loaded = real::load(r, std::ptr::null(), version);
        let real_used = io_redirect::replay_position();
        io_redirect::end_replay();
        io_redirect::begin_replay(bytes);
        let port_loaded = unsafe { LOAD.hooked()(p as *const u32, std::ptr::null(), version) };
        let port_used = io_redirect::replay_position();
        io_redirect::end_replay();
        compare(&mut failures, &format!("length {length} load result"), real_loaded, port_loaded);
        compare(&mut failures, &format!("length {length} load is true"), port_loaded, true);
        compare(&mut failures, &format!("length {length} bytes consumed"), real_used, port_used);
        compare(&mut failures, &format!("length {length} loaded state"), loaded_state(r), loaded_state(p));
    }
    finish_test(test_name, failures, failure_log)
}
