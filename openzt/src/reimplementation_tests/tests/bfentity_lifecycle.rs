//! Compares `BFEntity`'s lifecycle functions (production file `openzt/src/bfentity/lifecycle.rs`) against vanilla. The
//! "real" pole runs the pre-detour body (`lifecycle::test_real`), the "port" pole runs the address through `.hooked()`.
//!
//! - `BFENTITY_INIT_FAKE`: `init` over fake entities with a recording vtable and a fake `ZTAIMgr`.
//! - `BFENTITY_MORPH_FAKE`: `morph` over fake types of equal and different class names (replace only).
//! - `BFENTITY_COLORS_FAKE`: `initStatusVars` (growing, shrinking, same size, RNG pinned) and `getColorRepInfo` over fake
//!   types.
//! - `BFENTITY_CLEAR_BS_AND_QUEUE`: `clearBSAndQueue` over constructed entities.
//! - `BFENTITY_LIFECYCLE_LIVE`: `initStatusVars`, `getColorRepInfo` and `createName` over same-type live entity pairs, and a
//!   `removeFromMap`/`addToMap` round trip on entities that use the base versions.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::bfentity::{ADD_TO_MAP, CLEAR_BSAND_QUEUE, CONSTRUCTOR, CREATE_NAME, GET_COLOR_REP_INFO, INIT, INIT_STATUS_VARS, MORPH, REMOVE_FROM_MAP};

use crate::bfentity::{lifecycle::test_real as real, BFENTITY_SIZE};
use crate::globals::globals;
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};

const MAX_FAILURES: usize = 40;
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
const GAME_RNG: u32 = 0x0063_8060;
const ENTITY_ID_COUNTER: u32 = 0x0063_8738;
const ENTITY_TYPE: u32 = 0x128;
const COLOR_VECTOR: u32 = 0xfc;

static LOG: Mutex<Vec<Vec<u32>>> = Mutex::new(Vec::new());
static CURRENT: Mutex<u32> = Mutex::new(0);

fn log(tag: u32, this: u32, relative: bool, args: &[u32]) {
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
            log($tag, this, true, &[$($arg),*]);
            0
        }
    };
}

entity_stub!(stub_init_status_vars, 1);
entity_stub!(stub_nullsub, 2, a, b);
entity_stub!(stub_set_draw_dithered, 3, a, b);
entity_stub!(stub_create_name, 4);
extern "thiscall" fn stub_load_data(this: u32) -> u32 {
    log(5, this, false, &[]);
    0
}
extern "thiscall" fn stub_get_class(this: u32) -> u32 {
    log(6, this, false, &[]);
    get_from_memory::<u32>(this + 0x7c)
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_mut_ptr() as u32
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn snapshot(entity: u32) -> Vec<u32> {
    (0..BFENTITY_SIZE as u32 / 4).map(|index| get_from_memory::<u32>(entity + index * 4)).collect()
}

fn diff_words(label: &str, real_words: &[u32], port_words: &[u32], skip: &[std::ops::Range<usize>], failures: &mut Vec<String>) {
    for (index, (r, p)) in real_words.iter().zip(port_words).enumerate() {
        let offset = index * 4;
        if r != p && !skip.iter().any(|range| range.contains(&offset)) && failures.len() < MAX_FAILURES {
            failures.push(format!("{label}: +{offset:#x} real={r:#x} port={p:#x}"));
        }
    }
}

fn bytes_between(begin: u32, end: u32) -> Vec<u8> {
    (begin..end.max(begin)).map(get_from_memory::<u8>).collect()
}

fn string_contents(entity: u32, offset: u32) -> Vec<u8> {
    bytes_between(get_from_memory(entity + offset), get_from_memory(entity + offset + 4))
}

fn fake_manager(period: u32) -> u32 {
    let mut words = vec![0u32; vanilla::ZT_AI_MGR / 4];
    words[0x124 / 4] = period;
    leak_words(words)
}

fn entity_vtable() -> u32 {
    let mut slots = vec![0u32; 0x120 / 4];
    for (offset, function) in [
        (0x10c, stub_init_status_vars as *const () as usize),
        (0x110, stub_nullsub as *const () as usize),
        (0xd0, stub_set_draw_dithered as *const () as usize),
        (0x20, stub_create_name as *const () as usize),
    ] {
        slots[offset / 4] = function as u32;
    }
    leak_words(slots)
}

fn fake_entity(vtable: u32, entity_type: u32, name: &[u8], call: &[u8], seed: u32) -> u32 {
    let mut words: Vec<u32> = (0..BFENTITY_SIZE as u32 / 4).map(|i| seed.wrapping_add(i).wrapping_mul(0x85eb_ca6b)).collect();
    words[0] = vtable;
    words[ENTITY_TYPE as usize / 4] = entity_type;
    let entity = leak_words(words);
    let string = |bytes: &[u8]| {
        let buffer = Box::leak(vec![0x7fu8; 16].into_boxed_slice()).as_mut_ptr() as u32;
        for (i, byte) in bytes.iter().enumerate() {
            save_to_memory(buffer + i as u32, *byte);
        }
        (buffer, buffer + bytes.len() as u32)
    };
    let (begin, end) = string(call);
    save_to_memory(entity + 0xdc, begin);
    save_to_memory(entity + 0xe0, end);
    save_to_memory(entity + 0xe4, begin + 16);
    let (begin, end) = string(name);
    save_to_memory(entity + 0x108, begin);
    save_to_memory(entity + 0x10c, end);
    save_to_memory(entity + 0x110, begin + 16);
    entity
}

/// Words that legitimately differ between two entities: the two strings' pointers.
fn string_pointer_ranges() -> Vec<std::ops::Range<usize>> {
    vec![0xdc..0xe8, 0x108..0x114]
}

struct SavedGlobals {
    manager: u32,
    counter: u32,
    seed: u32,
}

fn save_globals() -> SavedGlobals {
    SavedGlobals { manager: get_from_memory(GLOBAL_ZTAIMGR), counter: get_from_memory(ENTITY_ID_COUNTER), seed: get_from_memory(GAME_RNG) }
}

fn restore_globals(saved: SavedGlobals) {
    save_to_memory(GLOBAL_ZTAIMGR, saved.manager);
    save_to_memory(ENTITY_ID_COUNTER, saved.counter);
    save_to_memory(GAME_RNG, saved.seed);
}

/// `BFENTITY_INIT_FAKE`.
pub(crate) fn run_bfentity_init_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_INIT_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let saved = save_globals();
    let vtable = entity_vtable();

    for period in [0u32, 7, 100, u32::MAX] {
        save_to_memory(GLOBAL_ZTAIMGR, fake_manager(period));
        for entity_type in [0u32, 0x1000] {
            for (name, call) in [(&b""[..], &b""[..]), (b"abc", b"x"), (b"", b"zz")] {
                for counter in [0u32, 5, 0x7fff_fff0] {
                    save_to_memory(ENTITY_ID_COUNTER, counter);
                    let label = format!("period={period} type={entity_type:#x} name={name:?} call={call:?} counter={counter:#x}");
                    let (real_entity, port_entity) = (fake_entity(vtable, entity_type, name, call, 3), fake_entity(vtable, entity_type, name, call, 3));
                    *CURRENT.lock().unwrap() = real_entity;
                    take_log();
                    real::init(real_entity);
                    let real_log = take_log();
                    *CURRENT.lock().unwrap() = port_entity;
                    unsafe { INIT.hooked()(port_entity as *const u32, false) };
                    let port_log = take_log();
                    compare(&mut failures, &format!("{label} calls"), real_log, port_log);
                    diff_words(&label, &snapshot(real_entity), &snapshot(port_entity), &string_pointer_ranges(), &mut failures);
                    compare(&mut failures, &format!("{label} call string"), string_contents(real_entity, 0xdc), string_contents(port_entity, 0xdc));
                    compare(&mut failures, &format!("{label} name"), string_contents(real_entity, 0x108), string_contents(port_entity, 0x108));
                }
            }
        }
    }

    restore_globals(saved);
    finish_test(test_name, failures, failure_log)
}

fn fake_class(name: &[u8]) -> u32 {
    let buffer = Box::leak(name.to_vec().into_boxed_slice()).as_ptr() as u32;
    leak_words(vec![buffer, buffer + name.len() as u32, buffer + name.len() as u32])
}

fn fake_type(class: u32) -> u32 {
    let mut slots = vec![0u32; 0x40];
    slots[0x10 / 4] = stub_load_data as *const () as usize as u32;
    slots[0x14 / 4] = stub_get_class as *const () as usize as u32;
    let mut words = vec![0u32; 0x80];
    words[0] = leak_words(slots);
    words[0x7c / 4] = class;
    leak_words(words)
}

/// `BFENTITY_MORPH_FAKE`.
pub(crate) fn run_bfentity_morph_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_MORPH_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let vtable = entity_vtable();
    let classes: [(&[u8], &[u8]); 4] = [(b"ZTAnimal", b"ZTAnimal"), (b"ZTAnimal", b"ZTAnimat"), (b"ZTAnimal", b"ZT"), (b"", b"")];

    for (old_class, new_class) in classes {
        let (old_type, new_type) = (fake_type(fake_class(old_class)), fake_type(fake_class(new_class)));
        let label = format!("{old_class:?}->{new_class:?}");
        let (real_entity, port_entity) = (fake_entity(vtable, old_type, b"n", b"c", 9), fake_entity(vtable, old_type, b"n", b"c", 9));
        *CURRENT.lock().unwrap() = real_entity;
        take_log();
        real::morph(real_entity, new_type, true);
        let real_log = take_log();
        *CURRENT.lock().unwrap() = port_entity;
        unsafe { MORPH.hooked()(port_entity as *const u32, new_type as *const u32, true) };
        let port_log = take_log();
        compare(&mut failures, &format!("{label} calls"), real_log, port_log);
        compare(&mut failures, &format!("{label} type"), get_from_memory::<u32>(real_entity + ENTITY_TYPE) == new_type, get_from_memory::<u32>(port_entity + ENTITY_TYPE) == new_type);
    }

    finish_test(test_name, failures, failure_log)
}

/// A type with colour sets of the given choice counts and a current-colour array; the first `count` sets are in use.
fn color_type(set_lengths: &[usize], count: usize) -> u32 {
    let mut sets = Vec::new();
    for (index, &length) in set_lengths.iter().enumerate() {
        let values = leak_words((0..length as u32).map(|v| 0x1000 * (index as u32 + 1) + v * 3 + 1).collect());
        sets.extend_from_slice(&[values, values + length as u32 * 4, values + length as u32 * 4]);
    }
    let sets_begin = leak_words(sets);
    let colors = leak_words(vec![0xdead_beef; set_lengths.len().max(1)]);
    let mut words = vec![0u32; 0x80];
    words[0x28 / 4] = sets_begin;
    words[0x2c / 4] = sets_begin + count as u32 * 12;
    words[0x44 / 4] = colors;
    leak_words(words)
}

fn set_count(entity_type: u32, count: usize) {
    save_to_memory(entity_type + 0x2c, get_from_memory::<u32>(entity_type + 0x28) + count as u32 * 12);
}

fn color_choices(entity: u32) -> Vec<u8> {
    bytes_between(get_from_memory(entity + COLOR_VECTOR), get_from_memory(entity + COLOR_VECTOR + 4))
}

fn current_colors(entity_type: u32, count: usize) -> Vec<u32> {
    (0..count as u32).map(|i| get_from_memory::<u32>(get_from_memory::<u32>(entity_type + 0x44) + i * 4)).collect()
}

/// `BFENTITY_COLORS_FAKE`.
pub(crate) fn run_bfentity_colors_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_COLORS_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let saved = save_globals();
    let lengths = [3usize, 1, 5, 2, 7, 4];

    let real_type = color_type(&lengths, 0);
    let port_type = color_type(&lengths, 0);
    let (real_entity, port_entity) = (fake_entity(0, real_type, b"", b"", 1), fake_entity(0, port_type, b"", b"", 1));
    for entity in [real_entity, port_entity] {
        for offset in [COLOR_VECTOR, COLOR_VECTOR + 4, COLOR_VECTOR + 8] {
            save_to_memory(entity + offset, 0u32);
        }
    }
    for (step, count) in [4usize, 2, 2, 6, 6, 0, 3].into_iter().enumerate() {
        set_count(real_type, count);
        set_count(port_type, count);
        for seed in [0x1234_abcdu32, 7] {
            save_to_memory(GAME_RNG, seed);
            real::init_status_vars(real_entity);
            let real_seed: u32 = get_from_memory(GAME_RNG);
            save_to_memory(GAME_RNG, seed);
            unsafe { INIT_STATUS_VARS.hooked()(port_entity as *const u32) };
            let label = format!("step {step} count {count} seed {seed:#x}");
            compare(&mut failures, &format!("{label} choices"), color_choices(real_entity), color_choices(port_entity));
            compare(&mut failures, &format!("{label} rng"), real_seed, get_from_memory::<u32>(GAME_RNG));
        }
        let real_info = real::get_color_rep_info(real_entity);
        let port_info = unsafe { GET_COLOR_REP_INFO.hooked()(port_entity as *const u32) } as u32;
        let label = format!("step {step} count {count} getColorRepInfo");
        compare(&mut failures, &format!("{label} return"), real_info.wrapping_sub(real_type), port_info.wrapping_sub(port_type));
        compare(&mut failures, &format!("{label} colours"), current_colors(real_type, count), current_colors(port_type, count));
    }

    restore_globals(saved);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITY_CLEAR_BS_AND_QUEUE`.
pub(crate) fn run_bfentity_clear_bs_and_queue_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_CLEAR_BS_AND_QUEUE";
    let mut failures: Vec<String> = Vec::new();

    let build = || {
        let entity = Box::leak(vec![0u32; BFENTITY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
        unsafe { CONSTRUCTOR.hooked()(entity as *const u32, 0) };
        entity
    };
    let (real_entity, port_entity) = (build(), build());
    let real_result = real::clear_bs_and_queue(real_entity);
    let port_result = unsafe { CLEAR_BSAND_QUEUE.hooked()(port_entity as *const u32) };
    compare(&mut failures, "result", real_result & 0xff, port_result & 0xff);
    compare(&mut failures, "call flag", get_from_memory::<u8>(real_entity + 0xe8), get_from_memory::<u8>(port_entity + 0xe8));
    compare(&mut failures, "call string", string_contents(real_entity, 0xdc), string_contents(port_entity, 0xdc));
    let set_flags = |entity: u32| [0x6c, 0x6d, 0x6e, 0x6f, 0x70].map(|offset| get_from_memory::<u8>(entity + offset));
    compare(&mut failures, "set flags", set_flags(real_entity), set_flags(port_entity));

    finish_test(test_name, failures, failure_log)
}

fn live_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && get_from_memory::<u32>(entity + ENTITY_TYPE) != 0)
        .take(600)
        .collect()
}

fn same_type_pairs(entities: &[u32]) -> Vec<(u32, u32)> {
    let mut used = Vec::new();
    let mut pairs = Vec::new();
    for (index, &first) in entities.iter().enumerate() {
        if used.contains(&first) {
            continue;
        }
        let first_type = get_from_memory::<u32>(first + ENTITY_TYPE);
        if let Some(&second) = entities[index + 1..].iter().find(|&&second| !used.contains(&second) && get_from_memory::<u32>(second + ENTITY_TYPE) == first_type) {
            used.extend([first, second]);
            pairs.push((first, second));
        }
    }
    pairs
}

/// `BFENTITY_LIFECYCLE_LIVE`.
pub(crate) fn run_bfentity_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_LIFECYCLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = live_entities();
    if entities.is_empty() {
        failures.push("no live entities".to_string());
    }
    let pairs = same_type_pairs(&entities);
    let saved_seed: u32 = get_from_memory(GAME_RNG);
    let mut rolled = 0;

    let mut named = 0;
    for &(first, second) in &pairs {
        let entity_type = get_from_memory::<u32>(first + ENTITY_TYPE);
        let count = (get_from_memory::<u32>(entity_type + 0x2c).wrapping_sub(get_from_memory::<u32>(entity_type + 0x28)) / 12) as usize;
        let label = format!("{first:#x}/{second:#x}");

        // On vectors already the right size nothing is reallocated, so the bytes can be put back.
        if color_choices(first).len() == count && color_choices(second).len() == count && count > 0 {
            let (saved_first, saved_second) = (color_choices(first), color_choices(second));
            save_to_memory(GAME_RNG, 0x5151_2222u32);
            real::init_status_vars(first);
            let real_seed: u32 = get_from_memory(GAME_RNG);
            save_to_memory(GAME_RNG, 0x5151_2222u32);
            unsafe { INIT_STATUS_VARS.hooked()(second as *const u32) };
            compare(&mut failures, &format!("{label} initStatusVars choices"), color_choices(first), color_choices(second));
            compare(&mut failures, &format!("{label} initStatusVars rng"), real_seed, get_from_memory::<u32>(GAME_RNG));
            rolled += 1;

            // Both entities rolled the same choices, so the same colours land in the type's array.
            let colours_ptr = get_from_memory::<u32>(entity_type + 0x44);
            let saved_colours = current_colors(entity_type, count);
            let real_info = real::get_color_rep_info(first);
            let real_colours = current_colors(entity_type, count);
            let port_info = unsafe { GET_COLOR_REP_INFO.hooked()(second as *const u32) } as u32;
            let port_colours = current_colors(entity_type, count);
            compare(&mut failures, &format!("{label} getColorRepInfo return"), real_info, port_info);
            compare(&mut failures, &format!("{label} getColorRepInfo colours"), real_colours, port_colours);
            for (index, colour) in saved_colours.into_iter().enumerate() {
                save_to_memory(colours_ptr + index as u32 * 4, colour);
            }
            for (entity, bytes) in [(first, saved_first), (second, saved_second)] {
                for (index, byte) in bytes.into_iter().enumerate() {
                    save_to_memory(get_from_memory::<u32>(entity + COLOR_VECTOR) + index as u32, byte);
                }
            }
        }

        // Both entities end up with the type's name.
        if named < 60 {
            real::create_name(first);
            unsafe { CREATE_NAME.hooked()(second as *const u32) };
            compare(&mut failures, &format!("{label} createName"), string_contents(first, 0x108), string_contents(second, 0x108));
            named += 1;
        }
    }
    save_to_memory(GAME_RNG, saved_seed);

    // `removeFromMap`/`addToMap` round trips on entities that use the base versions.
    let uses_base = |entity: u32| {
        let vtable = get_from_memory::<u32>(entity);
        get_from_memory::<u32>(vtable + 0x74) == 0x004f_421f && get_from_memory::<u32>(vtable + 0x78) == 0x005f_f9eb
    };
    for &entity in entities.iter().filter(|&&entity| uses_base(entity)).take(20) {
        real::remove_from_map(entity);
        let real_added = real::add_to_map(entity);
        let real_state = snapshot(entity);
        unsafe { REMOVE_FROM_MAP.hooked()(entity as *const u32, false) };
        let port_added = unsafe { ADD_TO_MAP.hooked()(entity as *const u32) };
        let port_state = snapshot(entity);
        compare(&mut failures, &format!("{entity:#x} addToMap"), real_added, port_added);
        diff_words(&format!("{entity:#x} round trip"), &real_state, &port_state, &[], &mut failures);
    }

    // The test save's entity types have no colour sets, so `rolled` stays 0 there; `BFENTITY_COLORS_FAKE` covers those paths.
    let _ = rolled;
    finish_test(test_name, failures, failure_log)
}
