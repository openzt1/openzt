//! Compares `ZTAmbient` (production file `openzt/src/ztambient.rs`) against vanilla. The "real" pole runs the pre-detour
//! body through `ztambient::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTAMBIENT_DETOURS_ENABLED`: every detour is installed.
//! - `ZTAMBIENT_FAKE`: the constructor, `updatePosition` for a speed of `0`, and the destructor (with and without an
//!   `Ambients`) over standalone entities.
//! - `ZTAMBIENT_LIVE`: over each live ambient type and a sweep of RNG seeds, `initStatusVars` (position, rotation, speed,
//!   the RNG after); `updatePosition` over a sweep of speeds, accumulators, deltas, rotations and positions on a vtable that
//!   records `validatePosition` and `setIsRemoved`; `calcShadowWorldPosition` at each view rotation.
//! - `ZTAMBIENT_SAVE_LOAD`: `save`'s bytes, and `load` over the same stream and every truncation of it.

use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::ztambient::{CALC_SHADOW_WORLD_POSITION, CONSTRUCTOR, DESTRUCTOR_0, INIT_STATUS_VARS, LOAD, SAVE, UPDATE_POSITION};
use tracing::error;

use crate::ambients::live_support as ambients_live_support;
use crate::bfentity::geometry::world_manager;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::reimplementation_tests::tests::bfbehaviorset::build_fake_type;
use crate::util::{get_from_memory, save_to_memory};
use crate::ztambient::{live_support as ztambient_live_support, test_real as real, ZTAMBIENT_SIZE};

const GAME_RNG: u32 = 0x0063_8060;
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
const AMBIENT_TAG_RVA: u32 = 0x0023_8740;
const WORLD_VIEW_ROTATION: u32 = 0x18;
const MAX_FAILURES: usize = 40;
const MAX_TYPES: usize = 6;
const VTABLE_WORDS: usize = 0x120 / 4;

pub(crate) fn run_ztambient_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTAMBIENT_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztambient_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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
    Box::leak(vec![0xcdcd_cdcdu32; ZTAMBIENT_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32
}

/// The vtable, the scalar block and the three `ZTAmbient` fields.
fn observe(entity: u32) -> Vec<u32> {
    std::iter::once(0).chain((0x114..0x15c).step_by(4)).chain([0x13c, 0x15c]).map(|offset| get_from_memory::<u32>(entity + offset)).collect()
}

/// A standalone empty `Ambients` (no config name, so no groups) on the vanilla allocator.
fn empty_ambients() -> u32 {
    let block = ambients_live_support::allocate_uninitialized_ambients();
    ambients_live_support::real_construct(block, std::ptr::null(), [0i32; 3].as_ptr());
    block as u32
}

/// `ZTAMBIENT_FAKE`.
pub(crate) fn run_ztambient_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTAMBIENT_FAKE";
    let mut failures: Vec<String> = Vec::new();
    for entity_type in [0u32, 0x1234_5678] {
        let (r, p) = (allocate(), allocate());
        real::constructor(r, entity_type);
        let returned = unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type) };
        compare(&mut failures, &format!("type {entity_type:#x} constructor"), observe(r), observe(p));
        compare(&mut failures, "constructor return", p, returned as u32);
        compare(&mut failures, "constructor vtable", 0x0062_d6ec, get_from_memory::<u32>(p));
        compare(&mut failures, "constructor clears the ambients", 0, get_from_memory::<u32>(p + 0x15c));

        for accumulator in [0u32, 5, 999, 123_456] {
            save_to_memory(r + 0x154, 0u32);
            save_to_memory(p + 0x154, 0u32);
            save_to_memory(r + 0x158, accumulator);
            save_to_memory(p + 0x158, accumulator);
            real::update_position(r, 17);
            unsafe { UPDATE_POSITION.hooked()(p as *const u32, 17) };
            compare(&mut failures, &format!("idle accumulator {accumulator}"), get_from_memory::<u32>(r + 0x158), get_from_memory::<u32>(p + 0x158));
        }

        real::destructor(r);
        let returned = unsafe { DESTRUCTOR_0.hooked()(p as *const u32) };
        compare(&mut failures, "destructor vtable", get_from_memory::<u32>(r), get_from_memory::<u32>(p));
        compare(&mut failures, "destructor return", p, returned as u32);

        // With an `Ambients`: both poles destroy and free their own block.
        let (r, p) = (allocate(), allocate());
        real::constructor(r, entity_type);
        real::constructor(p, entity_type);
        save_to_memory(r + 0x15c, empty_ambients());
        save_to_memory(p + 0x15c, empty_ambients());
        real::destructor(r);
        unsafe { DESTRUCTOR_0.hooked()(p as *const u32) };
        compare(&mut failures, "destructor with ambients vtable", get_from_memory::<u32>(r), get_from_memory::<u32>(p));
    }
    finish_test(test_name, failures, failure_log)
}

fn ambient_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let tag = get_module_base("zoo.exe") as u32 + AMBIENT_TAG_RVA;
    (world.entity_type_array_start..world.entity_type_array_end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity_type| {
            entity_type != 0 && {
                let is_cast_class: extern "thiscall" fn(u32, u32) -> bool = unsafe { crate::util::virtual_method(entity_type, 0x1c) };
                is_cast_class(entity_type, tag)
            }
        })
        .take(MAX_TYPES)
        .collect()
}

/// `(kind, argument)` of each call the fake vtable saw: `1` validatePosition(snap), `2` setIsRemoved(removed, flag).
static EVENTS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_validate_position(_this: u32, snap: u32) {
    EVENTS.lock().unwrap().push((1, snap & 0xff));
}

extern "thiscall" fn fake_set_is_removed(_this: u32, removed: u32, flag: u32) {
    EVENTS.lock().unwrap().push((2, (removed & 0xff) << 8 | (flag & 0xff)));
}

/// A copy of the `ZTAmbient` vtable whose `validatePosition` and `setIsRemoved` record instead of running.
fn fake_vtable() -> u32 {
    let source = 0x0062_d6ec;
    let mut words: Vec<u32> = (0..VTABLE_WORDS).map(|index| get_from_memory::<u32>(source + index as u32 * 4)).collect();
    words[0x84 / 4] = fake_validate_position as *const () as usize as u32;
    words[0xa8 / 4] = fake_set_is_removed as *const () as usize as u32;
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

fn take_events() -> Vec<(u32, u32)> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

fn init_status_vars_part(failures: &mut Vec<String>) -> (usize, usize) {
    let types = ambient_types();
    if types.is_empty() {
        failures.push("no live ambient type".to_string());
    }
    let saved_seed = get_from_memory::<u32>(GAME_RNG);
    let mut rotations = [0u32; 8];
    let mut cases = 0;
    for &entity_type in &types {
        for seed in 0..48u32 {
            let seed_value = seed.wrapping_mul(0x9e37_79b1).wrapping_add(1);
            let label = format!("type {entity_type:#x} seed {seed}");
            let (r, p) = (allocate(), allocate());
            real::constructor(r, entity_type);
            real::constructor(p, entity_type);

            save_to_memory(GAME_RNG, seed_value);
            real::init_status_vars(r);
            let real_seed = get_from_memory::<u32>(GAME_RNG);
            save_to_memory(GAME_RNG, seed_value);
            unsafe { INIT_STATUS_VARS.hooked()(p as *const u32) };
            let port_seed = get_from_memory::<u32>(GAME_RNG);

            compare(failures, &format!("{label} rng after"), real_seed, port_seed);
            for (name, offset) in [("x", 0x114), ("y", 0x118), ("z", 0x11c), ("height", 0x120), ("rotation", 0x12c), ("speed", 0x154)] {
                compare(failures, &format!("{label} {name}"), get_from_memory::<u32>(r + offset), get_from_memory::<u32>(p + offset));
            }
            compare(failures, &format!("{label} ambients present"), get_from_memory::<u32>(r + 0x15c) != 0, get_from_memory::<u32>(p + 0x15c) != 0);
            rotations[(get_from_memory::<u32>(p + 0x12c) & 7) as usize] += 1;
            cases += 1;

            real::destructor(r);
            unsafe { DESTRUCTOR_0.hooked()(p as *const u32) };
        }
    }
    save_to_memory(GAME_RNG, saved_seed);
    if rotations.iter().filter(|&&count| count > 0).count() < 6 {
        failures.push(format!("initStatusVars reached too few headings: {rotations:?}"));
    }
    (types.len(), cases)
}

fn update_position_part(failures: &mut Vec<String>) -> (usize, usize) {
    let vtable = fake_vtable();
    let positions: [[i32; 3]; 5] = [[4000, 4000, 0], [0, 0, 0], [10, 6, 0], [7990, 7995, 0], [-10, 3000, 0]];
    let rotations = (0..10u32).chain([u32::MAX]);
    let (mut cases, mut removed) = (0, 0);
    for speed in [0u32, 1, 7, 333, 1000, 2500] {
        for accumulator in [0u32, 999, 1234] {
            for delta in [0u32, 1, 3, 50, 1000] {
                for rotation in rotations.clone() {
                    for position in positions {
                        let (r, p) = (allocate(), allocate());
                        real::constructor(r, 0);
                        real::constructor(p, 0);
                        let (r_ambients, p_ambients) = (empty_ambients(), empty_ambients());
                        for (entity, ambients) in [(r, r_ambients), (p, p_ambients)] {
                            save_to_memory(entity, vtable);
                            save_to_memory(entity + 0x154, speed);
                            save_to_memory(entity + 0x158, accumulator);
                            save_to_memory(entity + 0x15c, ambients);
                            save_to_memory(entity + 0x12c, rotation);
                            for (axis, value) in position.into_iter().enumerate() {
                                save_to_memory(entity + 0x114 + axis as u32 * 4, value);
                            }
                        }
                        take_events();
                        real::update_position(r, delta);
                        let real_events = take_events();
                        unsafe { UPDATE_POSITION.hooked()(p as *const u32, delta) };
                        let port_events = take_events();

                        let label = format!("speed {speed} acc {accumulator} delta {delta} rot {rotation:#x} at {position:?}");
                        for (name, offset) in [("x", 0x114), ("y", 0x118), ("z", 0x11c), ("rotation", 0x12c), ("accumulator", 0x158), ("speed", 0x154)] {
                            compare(failures, &format!("{label} {name}"), get_from_memory::<u32>(r + offset), get_from_memory::<u32>(p + offset));
                        }
                        for offset in [0xc, 0x10, 0x14] {
                            compare(failures, &format!("{label} ambients +{offset:#x}"), get_from_memory::<u32>(r_ambients + offset), get_from_memory::<u32>(p_ambients + offset));
                        }
                        compare(failures, &format!("{label} events"), real_events.clone(), port_events);
                        removed += usize::from(real_events.iter().any(|event| event.0 == 2));
                        cases += 1;
                    }
                }
            }
        }
    }

    // Without an `Ambients` (a type that failed the cast check) the port still moves the entity.
    let entity = allocate();
    real::constructor(entity, 0);
    save_to_memory(entity, vtable);
    save_to_memory(entity + 0x154, 500u32);
    save_to_memory(entity + 0x158, 0u32);
    save_to_memory(entity + 0x15c, 0u32);
    save_to_memory(entity + 0x12c, 2u32);
    for (axis, value) in [4000i32, 4000, 0].into_iter().enumerate() {
        save_to_memory(entity + 0x114 + axis as u32 * 4, value);
    }
    take_events();
    unsafe { UPDATE_POSITION.hooked()(entity as *const u32, 4) };
    compare(failures, "null ambients x", 4000 + 2, get_from_memory::<u32>(entity + 0x114) as i32);
    compare(failures, "null ambients accumulator", 0, get_from_memory::<u32>(entity + 0x158));
    compare(failures, "null ambients events", vec![(1, 0)], take_events());
    (cases, removed)
}

fn shadow_part(failures: &mut Vec<String>) {
    let world = world_manager();
    if world == 0 {
        failures.push("no world manager".to_string());
        return;
    }
    let saved = get_from_memory::<u32>(world + WORLD_VIEW_ROTATION);
    let entity = allocate();
    real::constructor(entity, 0);
    for position in [[1000i32, 2000], [0, 0], [-500, 7999], [i32::MAX, i32::MIN]] {
        save_to_memory(entity + 0x114, position[0]);
        save_to_memory(entity + 0x118, position[1]);
        for view in [0u32, 1, 2, 3, 4, 7] {
            save_to_memory(world + WORLD_VIEW_ROTATION, view);
            let (mut real_out, mut port_out) = ([0x7777i32; 2], [0x7777i32; 2]);
            real::calc_shadow_world_position(entity, real_out.as_mut_ptr() as u32, unsafe { real_out.as_mut_ptr().add(1) } as u32);
            unsafe { CALC_SHADOW_WORLD_POSITION.hooked()(entity as *const u32, port_out.as_mut_ptr(), port_out.as_mut_ptr().add(1)) };
            compare(failures, &format!("shadow at {position:?} view {view}"), real_out, port_out);
        }
    }
    save_to_memory(world + WORLD_VIEW_ROTATION, saved);
}

/// `ZTAMBIENT_LIVE`.
pub(crate) fn run_ztambient_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTAMBIENT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (types, init_cases) = init_status_vars_part(&mut failures);
    let (update_cases, removed) = update_position_part(&mut failures);
    if removed == 0 {
        failures.push("no updatePosition case left the map".to_string());
    }
    shadow_part(&mut failures);
    tracing::info!("{test_name}: types={types} initStatusVars cases={init_cases} updatePosition cases={update_cases} removed={removed}");
    finish_test(test_name, failures, failure_log)
}

/// An ambient over the fake type with distinct values in every saved field.
fn saved_ambient() -> u32 {
    let entity = allocate();
    real::constructor(entity, build_fake_type());
    for (offset, value) in [(0x114u32, 0x201u32), (0x118, 0x302), (0x11c, 0x403), (0x12c, 0x5a5a_0007), (0x124, 0x1234_5678), (0x138, 0xdead_0138), (0x154, 0xabc), (0x158, 0x321)] {
        save_to_memory(entity + offset, value);
    }
    entity
}

fn loaded_state(entity: u32) -> Vec<u32> {
    [0x114, 0x118, 0x11c, 0x12c, 0x124, 0x138, 0x154, 0x158].iter().map(|&offset| get_from_memory::<u32>(entity + offset)).collect()
}

/// `ZTAMBIENT_SAVE_LOAD`.
pub(crate) fn run_ztambient_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTAMBIENT_SAVE_LOAD";
    let mut failures: Vec<String> = Vec::new();
    if get_from_memory::<u32>(GLOBAL_ZTAIMGR) == 0 {
        failures.push("GLOBAL_ZTAIMgr is null".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let source = saved_ambient();
    io_redirect::begin_capture();
    let real_ok = real::save(source, std::ptr::null());
    let real_bytes = io_redirect::end_capture();
    io_redirect::begin_capture();
    let port_ok = unsafe { SAVE.hooked()(source as *const u32, std::ptr::null()) };
    let port_bytes = io_redirect::end_capture();
    compare(&mut failures, "save result", real_ok, port_ok);
    compare(&mut failures, "save bytes", real_bytes.clone(), port_bytes);
    // The two ambient dwords come first, speed then accumulator.
    compare(&mut failures, "save starts with the speed and the accumulator", real_bytes.get(..8).map(<[u8]>::to_vec), Some([0xbc, 0x0a, 0, 0, 0x21, 0x03, 0, 0].to_vec()));

    // The save version selects which `BFEntity` blocks follow the two ambient words.
    for version in [0x43u32, 0x20, 0x60] {
    for length in (0..=real_bytes.len()).filter(|length| *length == real_bytes.len() || length % 3 == 0) {
        let bytes = real_bytes[..length].to_vec();
        let (r, p) = (saved_ambient(), saved_ambient());
        for entity in [r, p] {
            for offset in [0x114, 0x118, 0x11c, 0x12c, 0x124, 0x138, 0x154, 0x158] {
                save_to_memory(entity + offset, 0u32);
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
        compare(&mut failures, &format!("version {version:#x} length {length} load result"), real_loaded, port_loaded);
        compare(&mut failures, &format!("version {version:#x} length {length} bytes consumed"), real_used, port_used);
        compare(&mut failures, &format!("version {version:#x} length {length} loaded state"), loaded_state(r), loaded_state(p));
    }
    }
    finish_test(test_name, failures, failure_log)
}
