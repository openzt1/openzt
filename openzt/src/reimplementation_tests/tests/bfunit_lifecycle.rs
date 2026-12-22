//! `BFUnit` live comparison of construction, teardown, `init`, persistence and map membership against the real bodies
//! (production file `openzt/src/bfunit/lifecycle.rs`). Needs the live zoo.
//!
//! Twin units are compared over the `BFUnit` part (`0x154..0x214`); words that are each side's own heap pointers are
//! checked through what they point at instead.

use openzt_detour::generated::{
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztunit::DESTRUCTOR_0 as ZTUNIT_DESTRUCTOR,
};

use super::bfentity::{pool_lengths, warm_pool};
use super::real_unit::{build_unit, destroy_unit, live_animal_types, place_at, playback_state, sample_tiles};
use crate::bfscriptmgr::{write_file_string, RawString};
use crate::bfunit::{
    bfunit_offsets, live_support as bfunit_live_support, live_support::real_lifecycle as real, BFUnit, BF_UNIT_SIZE, MOVE_MODE_3D_PATH, MOVE_MODE_FREE, MOVE_MODE_PATH,
};
use crate::globals::globals;
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztaimgr::live_support::{TargetList, VanillaPool};
use crate::ztunit::{live_support::real as real_unit, ZTUnit};

const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const ROTATION: u32 = 0x12c;
const FOOTPRINT_AREA: u32 = 0x150;
const EVENTS: u32 = 0x4;
const TILE_UNIT_LIST: u32 = 0x0;
/// The global `BFMoveFactory` pointer; its slot `+4` is `create(owner, mode)`.
const MOVE_FACTORY: u32 = 0x0063_9384;
/// `BF3DPathMove`'s own state: eight words and, after them, a byte.
const MOVE_3D_WORDS: std::ops::Range<u32> = 0x10..0x30;
const MOVE_3D_FLAG: u32 = 0x30;
/// Where a save holds the `z` of the cog goal's target and sub-target positions.
const TARGET_Z: usize = 36;
const SUB_TARGET_Z: usize = 48;

/// Gives a unit without a move object vanilla's one of `mode`'s class, for a "real" pole. The factory leaves a 3D
/// object's words uninitialised; they start zeroed here, as the port's do.
pub(super) fn attach_vanilla_move_object(unit: u32, mode: u32) {
    let factory: u32 = get_from_memory(MOVE_FACTORY);
    let create = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(factory, 4) };
    save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
    let object = unsafe { create(factory, unit, mode) };
    if object != 0 && mode == MOVE_MODE_3D_PATH {
        MOVE_3D_WORDS.step_by(4).for_each(|offset| save_to_memory(object + offset, 0u32));
    }
    save_to_memory(unit + bfunit_offsets::MOVE_OBJECT, object);
}

/// The object the pole reads: the port's own for `port`, vanilla's otherwise.
pub(super) fn attach_move_object(unit: u32, mode: u32, port: bool) {
    if port {
        bfunit_live_support::attach_own_object(unit, mode);
    } else {
        attach_vanilla_move_object(unit, mode);
    }
}

/// The unit's move object, vanilla's or the port's: its type, for a 3D path its words and flag, and whether it points
/// back at the unit. The words of an object about to start a step are never read, so they are left out.
pub(super) fn move_object_state(unit: u32) -> Option<(u32, Vec<u32>, u8, bool)> {
    let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
    (object != 0).then(|| {
        let class = bfunit_live_support::object_type(object);
        let three_d = class == MOVE_MODE_3D_PATH;
        let flag: u8 = if three_d { get_from_memory(object + MOVE_3D_FLAG) } else { 0 };
        let words = if three_d && flag == 0 { MOVE_3D_WORDS.step_by(4).map(|offset| get_from_memory(object + offset)).collect() } else { Vec::new() };
        (class, words, flag, get_from_memory::<u32>(object + 4) == unit)
    })
}

/// Offsets of the words of the `BFUnit` part that hold each unit's own addresses or heap pointers.
const OWN_POINTERS: [u32; 9] = [
    bfunit_offsets::PATH_LIST,
    bfunit_offsets::COG_GOAL_OWNER,
    bfunit_offsets::MOVE_OWNER,
    bfunit_offsets::BS_CALL,
    bfunit_offsets::BS_CALL + 4,
    bfunit_offsets::BS_CALL + 8,
    bfunit_offsets::MOVE_TARGET_BEGIN,
    bfunit_offsets::MOVE_TARGET_END,
    bfunit_offsets::MOVE_TARGET_CAPACITY,
];

/// `(length, capacity)` of the vanilla string at `address`.
fn string_shape(address: u32) -> (u32, u32) {
    let begin: u32 = get_from_memory(address);
    (get_from_memory::<u32>(address + 4).wrapping_sub(begin), get_from_memory::<u32>(address + 8).wrapping_sub(begin))
}

/// The differences between the `BFUnit` parts of two units. Heap pointers inside the embedded cog goal are accepted
/// when both words are non-zero.
pub(super) fn tail_differences(real_unit: u32, port_unit: u32) -> Vec<String> {
    written_tail_differences(real_unit, port_unit, &vec![0xff; BF_UNIT_SIZE as usize])
}

/// [`tail_differences`] over the bytes set in `written` (see [`constructor_written_bytes`]).
pub(super) fn written_tail_differences(real_unit: u32, port_unit: u32, written: &[u8]) -> Vec<String> {
    let mut differences = Vec::new();
    for offset in (bfunit_offsets::PATH_LIST..BF_UNIT_SIZE).step_by(4) {
        if OWN_POINTERS.contains(&offset) || offset == bfunit_offsets::MOVE_OBJECT {
            continue;
        }
        let (a, b): (u32, u32) = (get_from_memory(real_unit + offset), get_from_memory(port_unit + offset));
        let heap_pointers = (bfunit_offsets::COG_GOAL..bfunit_offsets::MOVE_MODE).contains(&offset) && a > 0x10000 && b > 0x10000;
        let mask = written_word(written, offset);
        if a & mask != b & mask && !heap_pointers {
            differences.push(format!("+{offset:#x} real={a:#x} port={b:#x}"));
        }
    }
    for (name, offset) in [("bs call", bfunit_offsets::BS_CALL), ("move target", bfunit_offsets::MOVE_TARGET_BEGIN)] {
        if object_bytes(real_unit + offset) != object_bytes(port_unit + offset) || string_shape(real_unit + offset) != string_shape(port_unit + offset) {
            differences.push(format!("{name} string real={:?} port={:?}", string_shape(real_unit + offset), string_shape(port_unit + offset)));
        }
    }
    if move_object_state(real_unit) != move_object_state(port_unit) {
        differences.push(format!("move object real={:?} port={:?}", move_object_state(real_unit), move_object_state(port_unit)));
    }
    let steps = |unit| TargetList::of_unit(unit).positions();
    if steps(real_unit) != steps(port_unit) {
        differences.push(format!("path steps real={:?} port={:?}", steps(real_unit), steps(port_unit)));
    }
    for (name, unit) in [("real", real_unit), ("port", port_unit)] {
        for offset in [bfunit_offsets::COG_GOAL_OWNER, bfunit_offsets::MOVE_OWNER] {
            if get_from_memory::<u32>(unit + offset) != unit {
                differences.push(format!("{name} +{offset:#x} does not point back at the unit"));
            }
        }
    }
    differences
}

fn blank_unit() -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(BF_UNIT_SIZE) } as u32;
    unsafe { std::ptr::write_bytes(memory as *mut u8, 0, BF_UNIT_SIZE as usize) };
    memory
}

/// The bytes of a unit of `entity_type` that vanilla's constructor writes, as a mask of `0xff` (written) and `0` (left as
/// allocated). A byte is left as allocated when it keeps both of two different fills.
pub(super) fn constructor_written_bytes(entity_type: u32) -> Vec<u8> {
    let (zeros, ones) = (blank_unit(), blank_unit());
    unsafe { std::ptr::write_bytes(ones as *mut u8, 0xff, BF_UNIT_SIZE as usize) };
    real::constructor(zeros, entity_type);
    real::constructor(ones, entity_type);
    let written = (0..BF_UNIT_SIZE)
        .map(|offset| {
            let kept = get_from_memory::<u8>(zeros + offset) == 0 && get_from_memory::<u8>(ones + offset) == 0xff;
            if kept { 0 } else { 0xff }
        })
        .collect();
    real_delete(zeros);
    real_delete(ones);
    written
}

/// The mask of the word at `offset`.
pub(super) fn written_word(written: &[u8], offset: u32) -> u32 {
    let start = offset as usize;
    u32::from_le_bytes([written[start], written[start + 1], written[start + 2], written[start + 3]])
}

fn twins(entity_type: u32) -> (u32, u32) {
    let (a, b) = (blank_unit(), blank_unit());
    real::constructor(a, entity_type);
    unsafe { BFUnit(b).construct(entity_type) };
    (a, b)
}

/// Tears a unit down through the real `~BFUnit` body (the deleting destructor would reach it only through the hooked
/// address, which runs the port) and frees it.
fn real_delete(unit: u32) {
    real::destructor(unit);
    unsafe { OPERATOR_DELETE.hooked()(unit) };
}

pub(super) fn destroy_twins(a: u32, b: u32) {
    real_delete(a);
    unsafe { BFUnit(b).delete(1) };
}

/// Gives a unit path steps and a move-target name of `name`.
fn fill_containers(unit: u32, steps: i32, name: &str) {
    let list = TargetList::of_unit(unit);
    for step in 0..steps {
        unsafe { list.push_back(&mut VanillaPool, [step, step * 2, step * 3]) };
    }
    let name = VanillaString::new(name);
    unsafe { openzt_detour::generated::msvc_std_basic_string::ASSIGN_0X4AB456.hooked()((unit + bfunit_offsets::MOVE_TARGET_BEGIN) as *const std::ffi::c_void, name.as_ptr() as *const i32) };
}

fn pool_growth(run: impl FnOnce()) -> Vec<i64> {
    let before = pool_lengths();
    run();
    pool_lengths().iter().zip(&before).map(|(after, before)| i64::from(*after) - i64::from(*before)).collect()
}

/// `BFUNIT_CONSTRUCT_DESTRUCT_LIVE`: the constructor's fields, and what the destructor and the deleting destructor
/// return to the pool for units holding path steps and move-target names.
pub(crate) fn run_bfunit_construct_destruct_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_CONSTRUCT_DESTRUCT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let mut types = live_animal_types(2);
    types.push(0);
    for ty in types {
        let (a, b) = twins(ty);
        failures.extend(tail_differences(a, b).into_iter().map(|d| format!("type {ty:#x} construct: {d}")));
        destroy_twins(a, b);
        for (steps, name) in [(0, ""), (3, "surface"), (7, "a name that outgrows the first capacity")] {
            let (a, b) = twins(ty);
            fill_containers(a, steps, name);
            fill_containers(b, steps, name);
            warm_pool();
            let mut vtables = [0u32; 2];
            let real_growth = pool_growth(|| {
                real_unit::destructor(a);
                vtables[0] = get_from_memory(a);
                unsafe { OPERATOR_DELETE.hooked()(a) };
            });
            let port_growth = pool_growth(|| {
                unsafe { ZTUNIT_DESTRUCTOR.hooked()(b as *const u32) };
                vtables[1] = get_from_memory(b);
                unsafe { OPERATOR_DELETE.hooked()(b) };
            });
            if real_growth != port_growth || vtables[0] != vtables[1] {
                failures.push(format!("type {ty:#x} ~ZTUnit with {steps} steps and {name:?}: pool real={real_growth:?} port={port_growth:?}, vtables {vtables:x?}"));
            }
            for deleting in [false, true] {
                let (a, b) = twins(ty);
                fill_containers(a, steps, name);
                fill_containers(b, steps, name);
                warm_pool();
                let real_growth = pool_growth(|| real_delete(a));
                let port_growth = pool_growth(|| unsafe {
                    if deleting {
                        BFUnit(b).delete(1);
                    } else {
                        BFUnit(b).destruct();
                        OPERATOR_DELETE.hooked()(b);
                    }
                });
                if real_growth != port_growth {
                    failures.push(format!("type {ty:#x} destroy with {steps} steps and {name:?} deleting={deleting}: pool real={real_growth:?} port={port_growth:?}"));
                }
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_INIT_LIVE`: `init`, `clearStateVariables` and `initAfterLoad` over live unit types, both flag values and a
/// spread of entity ids and rotations.
pub(crate) fn run_bfunit_init_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_INIT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(4);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let events = |unit: u32| {
        let [begin, end, capacity]: [u32; 3] = get_from_memory(unit + EVENTS);
        (end.wrapping_sub(begin), capacity.wrapping_sub(begin))
    };
    for ty in types {
        for (id, rotation) in [(0u32, 0u32), (1, 3), (7, 5), (100, 7)] {
            for flag in [false, true] {
                let label = format!("type {ty:#x} id {id} flag {flag}");
                let (a, b) = twins(ty);
                for unit in [a, b] {
                    save_to_memory(unit + ENTITY_ID, id);
                    save_to_memory(unit + ROTATION, rotation);
                }
                real::init(a, flag);
                BFUnit(b).init(flag);
                failures.extend(tail_differences(a, b).into_iter().map(|d| format!("{label}: {d}")));
                if events(a) != events(b) {
                    failures.push(format!("{label}: events real={:?} port={:?}", events(a), events(b)));
                }
                if playback_state(a) != playback_state(b) {
                    failures.push(format!("{label}: playback real={:?} port={:?}", playback_state(a), playback_state(b)));
                }
                for unit in [a, b] {
                    save_to_memory(unit + bfunit_offsets::FINISHED, 1u8);
                }
                real::clear_state_variables(a);
                BFUnit(b).clear_state_variables_base();
                for moving in [0u8, 1] {
                    for unit in [a, b] {
                        save_to_memory(unit + bfunit_offsets::MOVING, moving);
                    }
                    // Only the low byte of the answer is defined.
                    let answer = real::init_after_load(a, 0x65) as u8;
                    BFUnit(b).init_after_load();
                    if answer != 1 || playback_state(a) != playback_state(b) {
                        failures.push(format!("{label} initAfterLoad moving={moving}: answer {answer}, playback real={:?} port={:?}", playback_state(a), playback_state(b)));
                    }
                }
                failures.extend(tail_differences(a, b).into_iter().map(|d| format!("{label} after load: {d}")));
                destroy_twins(a, b);

                let (a, b) = twins(ty);
                for unit in [a, b] {
                    save_to_memory(unit + ENTITY_ID, id);
                    save_to_memory(unit + ROTATION, rotation);
                }
                real_unit::init(a, flag);
                ZTUnit(b).init(flag);
                failures.extend(tail_differences(a, b).into_iter().map(|d| format!("{label} ZTUnit::init: {d}")));
                if events(a) != events(b) || playback_state(a) != playback_state(b) {
                    failures.push(format!("{label} ZTUnit::init: events or playback differ"));
                }
                destroy_twins(a, b);
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_MORPH_LIVE`: `morph` between live animal types on twin animals.
pub(crate) fn run_bfunit_morph_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_MORPH_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(3);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    for &from in &types {
        for &to in &types {
            for flag in [false, true] {
                let (a, b) = (build_unit(from), build_unit(from));
                real::morph(a, to, flag);
                BFUnit(b).morph(to, flag);
                let observed = |unit: u32| (get_from_memory::<u32>(unit + ENTITY_TYPE), playback_state(unit));
                if observed(a) != observed(b) {
                    failures.push(format!("{from:#x} -> {to:#x} flag {flag}: real={:?} port={:?}", observed(a), observed(b)));
                }
                destroy_unit(a);
                destroy_unit(b);
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}

fn capture_save(unit: u32, port: bool) -> (bool, Vec<u8>) {
    io_redirect::begin_capture();
    let result = if port { BFUnit(unit).save(0) } else { real::save(unit, 0) };
    (result, io_redirect::end_capture())
}

fn replay_load(unit: u32, bytes: &[u8], version: u32, port: bool) -> (bool, usize) {
    io_redirect::begin_replay(bytes.to_vec());
    let result = if port { BFUnit(unit).load(0, version) } else { real::load(unit, 0, version) };
    let consumed = io_redirect::replay_position();
    io_redirect::end_replay();
    (result, consumed)
}

/// The number of bytes `BFEntity`'s part adds to a unit's save.
fn entity_part_length(unit: u32) -> usize {
    io_redirect::begin_capture();
    unsafe { crate::bfentity::save_entity(unit, std::ptr::null()) };
    io_redirect::end_capture().len()
}

/// `BFUNIT_SAVE_LOAD_LIVE`: the bytes `save` writes for fixtures and live units, and what `load` reads and leaves
/// behind for the current layout, truncated streams and old versions.
pub(crate) fn run_bfunit_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_SAVE_LOAD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }

    // Saving only reads, so live units of every type can be compared directly.
    let world = globals().ztworldmgr();
    let live: Vec<u32> = (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && unsafe { crate::ztmegatilemgr::entity_type_matches(entity, 0x0023_86b0) })
        .take(200)
        .collect();
    let mut with_steps = 0usize;
    for &unit in &live {
        with_steps += usize::from(!TargetList::of_unit(unit).is_empty());
        let (real_ok, real_bytes) = capture_save(unit, false);
        let (port_ok, port_bytes) = capture_save(unit, true);
        if real_ok != port_ok || real_bytes != port_bytes {
            let first = real_bytes.iter().zip(&port_bytes).position(|(a, b)| a != b);
            failures.push(format!("live unit {unit:#x} save: real {real_ok}/{} port {port_ok}/{} first difference {first:?}", real_bytes.len(), port_bytes.len()));
        }
    }
    if live.is_empty() {
        failures.push("no live unit to save".to_string());
    }
    tracing::info!("{test_name}: {} live units saved, {with_steps} with path steps", live.len());

    for &ty in &types {
        for (case, (steps, name)) in [(0, ""), (2, "dive"), (5, "a longer move target name")].into_iter().enumerate() {
            let source = bfunit_live_support::build_standalone_unit(ty);
            fill_containers(source.0, steps, name);
            let seed = case as u32 + 1;
            save_to_memory(source.0 + bfunit_offsets::SPEED, seed * 11);
            save_to_memory(source.0 + bfunit_offsets::FIELD_200, seed % 2);
            save_to_memory(source.0 + bfunit_offsets::DESTINATION, [64 * seed as i32 + 3, 130, 16]);
            save_to_memory(source.0 + bfunit_offsets::TRAVEL_DIRECTION, seed % 8);
            save_to_memory(source.0 + bfunit_offsets::FIELD_204, seed as u8 * 4);
            save_to_memory(source.0 + bfunit_offsets::PLACED_AS_ENTITY, seed as u8 % 2);
            save_to_memory(source.0 + bfunit_offsets::VERTICAL_DIRECTION, seed as i32 - 2);
            save_to_memory(source.0 + bfunit_offsets::ANIM_SPEED_PERCENT, 80u16 + seed as u16);
            for offset in [bfunit_offsets::MOVING, bfunit_offsets::FINISHED, bfunit_offsets::COG_INVALID, bfunit_offsets::FIELD_20F] {
                save_to_memory(source.0 + offset, (seed % 2) as u8);
            }
            let label = format!("type {ty:#x} case {case}");
            let (real_ok, real_bytes) = capture_save(source.0, false);
            let (port_ok, port_bytes) = capture_save(source.0, true);
            if real_ok != port_ok || real_bytes != port_bytes {
                failures.push(format!("{label} save: real {real_ok}/{} port {port_ok}/{}", real_bytes.len(), port_bytes.len()));
            }
            let unit_part = real_bytes.len() - entity_part_length(source.0);

            let mut runs: Vec<(String, u32, &[u8])> = vec![("whole".to_string(), 0x65, &real_bytes[..])];
            for cut in [0, 1, 6, 9, unit_part / 3, unit_part / 2, unit_part - 1, unit_part] {
                runs.push((format!("cut at {cut}"), 0x65, &real_bytes[..cut]));
            }
            // Older layouts leave `BFEntity`'s part unread: the stream ends with the unit's.
            for version in [0x0fu32, 0x10, 0x22, 0x23, 0x4a, 0x4b, 0x53, 0x5d, 0x61, 0x62] {
                runs.push((format!("version {version:#x}"), version, &real_bytes[..unit_part]));
            }
            for (what, version, bytes) in runs {
                let (a, b) = twins(ty);
                let real_load = replay_load(a, bytes, version, false);
                let port_load = replay_load(b, bytes, version, true);
                let load_label = format!("{label} load {what}");
                if real_load != port_load {
                    failures.push(format!("{load_label}: (result, consumed) real={real_load:?} port={port_load:?}"));
                }
                failures.extend(tail_differences(a, b).into_iter().map(|d| format!("{load_label}: {d}")));
                destroy_twins(a, b);
            }
            bfunit_live_support::destroy_standalone_unit(source);
        }
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// The number of bytes `save` writes for the unit's move-target name.
fn move_target_length(unit: u32) -> usize {
    io_redirect::begin_capture();
    unsafe { write_file_string(std::ptr::null(), (unit + bfunit_offsets::MOVE_TARGET_BEGIN) as *const RawString) };
    io_redirect::end_capture().len()
}

/// `BF3DPathMove`'s saved state: before version `0x60` a flag and three discarded words, then a flag and all eight.
fn move_3d_bytes(version: u32) -> Vec<u8> {
    let words = if version < 0x60 { 3u32 } else { 8 };
    // An old layout resets the object. The current one leaves the flag clear, so that the words loaded are compared.
    std::iter::once(u8::from(version < 0x60)).chain((0..words).flat_map(|word| (0x100 + word).to_le_bytes())).collect()
}

/// `BFUNIT_LOAD_MOVE_LAYOUTS_LIVE`: `load` of the layouts that carry a move object, rewritten from a current save.
/// Before `0x56` the cog goal's positions have no `z`, before `0x5d` the saved mode doubles as the object's type, the
/// move-target name arrives at `0x55` and the animation speed at `0x62`.
pub(crate) fn run_bfunit_load_move_layouts_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_LOAD_MOVE_LAYOUTS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    for ty in types {
        for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH, MOVE_MODE_3D_PATH] {
            let source = bfunit_live_support::build_standalone_unit(ty);
            fill_containers(source.0, 2, "dive");
            save_to_memory(source.0 + bfunit_offsets::MOVE_MODE, mode);
            save_to_memory(source.0 + bfunit_offsets::SPEED, 33u32);
            save_to_memory(source.0 + bfunit_offsets::VERTICAL_DIRECTION, -1i32);
            let (_, saved) = capture_save(source.0, false);
            let unit_part = saved.len() - entity_part_length(source.0);
            let name_length = move_target_length(source.0);
            bfunit_live_support::destroy_standalone_unit(source);

            // The current layout ends: mode, type (`-1` with no object), name, animation speed.
            let type_at = unit_part - 2 - name_length - 4;
            if saved[type_at - 4..type_at] != mode.to_le_bytes() || saved[type_at..type_at + 4] != (-1i32).to_le_bytes() {
                failures.push(format!("type {ty:#x} mode {mode}: the move block is not where the layout puts it"));
                continue;
            }
            let (name, speed) = (&saved[type_at + 4..type_at + 4 + name_length], &saved[unit_part - 2..unit_part]);
            for version in [0x54u32, 0x55, 0x56, 0x5c, 0x5d, 0x5f, 0x60, 0x61, 0x62, 0x65] {
                let mut bytes = saved[..type_at].to_vec();
                if version < 0x56 {
                    // The cog goal's two target positions were saved without their `z`.
                    bytes.drain(SUB_TARGET_Z..SUB_TARGET_Z + 4);
                    bytes.drain(TARGET_Z..TARGET_Z + 4);
                }
                if version >= 0x5d {
                    bytes.extend(mode.to_le_bytes());
                }
                if mode == MOVE_MODE_3D_PATH {
                    bytes.extend(move_3d_bytes(version));
                }
                let move_block_end = bytes.len();
                if version > 0x54 {
                    bytes.extend_from_slice(name);
                }
                if version > 0x61 {
                    bytes.extend_from_slice(speed);
                }
                let (a, b) = twins(ty);
                let real_load = replay_load(a, &bytes, version, false);
                let port_load = replay_load(b, &bytes, version, true);
                let label = format!("type {ty:#x} mode {mode} version {version:#x}");
                if real_load != port_load {
                    failures.push(format!("{label}: (result, consumed) real={real_load:?} port={port_load:?}"));
                }
                // `BFEntity`'s part is absent, so only the bytes consumed show that the layout was the expected one.
                if real_load.1 != bytes.len() {
                    failures.push(format!("{label}: consumed {} of {} (move block ends at {move_block_end})", real_load.1, bytes.len()));
                }
                if move_object_state(a).is_none() {
                    failures.push(format!("{label}: no move object was built"));
                }
                failures.extend(tail_differences(a, b).into_iter().map(|d| format!("{label}: {d}")));
                destroy_twins(a, b);
            }
        }
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// The number of units on a tile.
fn units_on(tile: u32) -> usize {
    let sentinel: u32 = get_from_memory(tile + TILE_UNIT_LIST);
    crate::vanilla_list::nodes(sentinel).count()
}

/// `BFUNIT_MAP_MEMBERSHIP_LIVE`: `addToMap` then `removeFromMap` over a spread of live tiles, for units that were
/// placed as units and as entities.
pub(crate) fn run_bfunit_map_membership_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_MAP_MEMBERSHIP_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let world = globals().ztworldmgr();
    let mut added = 0usize;
    for ty in types {
        for tile in sample_tiles(8) {
            let tile_ptr = world.get_tile_ptr(tile.0, tile.1);
            for as_entity in [0u8, 1] {
                let label = format!("type {ty:#x} tile {tile:?} asEntity={as_entity}");
                let run = |port: bool| {
                    let unit = bfunit_live_support::build_standalone_unit(ty);
                    place_at(unit.0, tile);
                    save_to_memory(unit.0 + bfunit_offsets::PLACED_AS_ENTITY, as_entity);
                    let before = units_on(tile_ptr);
                    let result = if port { unit.add_to_map() } else { real::add_to_map(unit.0) };
                    let during = (
                        result,
                        units_on(tile_ptr) - before,
                        get_from_memory::<u32>(unit.0 + FOOTPRINT_AREA),
                        get_from_memory::<u8>(unit.0 + bfunit_offsets::PLACED_AS_ENTITY),
                        object_bytes(unit.0 + 0x108).is_empty(),
                    );
                    if result {
                        if port {
                            unit.remove_from_map(false);
                        } else {
                            real::remove_from_map(unit.0, false);
                        }
                    }
                    let after = units_on(tile_ptr) as i64 - before as i64;
                    bfunit_live_support::destroy_standalone_unit(unit);
                    (during, after)
                };
                let (real_state, port_state) = (run(false), run(true));
                if real_state != port_state {
                    failures.push(format!("{label}: real={real_state:?} port={port_state:?}"));
                }
                added += usize::from(real_state.0 .0);
            }
        }
    }
    if added == 0 {
        failures.push("no case was added to the map".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_INIT_AMBIENT_ANIMS_LIVE`: `initAmbientAnims` filling empty lists from each live animal type's config.
pub(crate) fn run_bfunit_init_ambient_anims_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_INIT_AMBIENT_ANIMS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(6);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let entries = |list: u32| {
        let [begin, end, _]: [u32; 3] = get_from_memory(list);
        (begin..end)
            .step_by(0x14)
            .map(|entry| (get_from_memory::<i32>(entry), get_from_memory::<i32>(entry + 4), object_bytes(entry + 8)))
            .collect::<Vec<_>>()
    };
    let mut parsed = 0usize;
    for ty in types {
        for section in [None, Some(c"AmbientAnims"), Some(c"LandAmbientAnims"), Some(c"NoSuchSection")] {
            let (a, b) = (build_unit(ty), build_unit(ty));
            let (real_list, port_list) = (Box::leak(Box::new([0u32; 3])).as_ptr() as u32, Box::leak(Box::new([0u32; 3])).as_ptr() as u32);
            let section_ptr = section.map_or(std::ptr::null(), |s| s.as_ptr());
            real::init_ambient_anims(a, real_list, section_ptr);
            BFUnit(b).init_ambient_anims(port_list, section_ptr);
            if entries(real_list) != entries(port_list) {
                failures.push(format!("type {ty:#x} section {section:?}: real={:?} port={:?}", entries(real_list), entries(port_list)));
            }
            parsed += entries(real_list).len();
            // A list that already holds entries is left alone by both.
            let before = entries(real_list).len();
            real::init_ambient_anims(a, real_list, section_ptr);
            BFUnit(b).init_ambient_anims(port_list, section_ptr);
            if entries(real_list) != entries(port_list) || (before != 0 && entries(real_list).len() != before) {
                failures.push(format!("type {ty:#x} section {section:?} second pass: real={:?} port={:?}", entries(real_list), entries(port_list)));
            }
            destroy_unit(a);
            destroy_unit(b);
        }
    }
    if parsed == 0 {
        failures.push("no type's config yielded an ambient entry".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
