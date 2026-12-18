//! Compares `ZTAnimalType`'s seven config and resource loaders (production file `openzt/src/ztanimaltype_config.rs`)
//! against vanilla. The "real" pole runs the pre-detour body (`live_support::real`, a trampoline call valid in every
//! profile), the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTANIMALTYPE_CONFIG_DETOURS_ENABLED`: wiring check (`init()` ran and all 7 detours are enabled).
//! - `ZTANIMALTYPE_LOAD_GLOBAL`: `loadGlobalCharacteristics` (flag-set no-op, then flag cleared: warm-up, real, port;
//!   compares return, flag, all 28 globals, pool freelist delta).
//! - `ZTANIMALTYPE_SMALL_LOADERS_LIVE`: `loadAnimations`, `loadBSFunctions`, `loadIcons_noargs`, and `loadAIPrefs` over
//!   clones of live animal types (including `default_subtype` and empty fallbacks, and both `GLOBAL_ZTAIMgr + 0xf4`
//!   states).
//! - `ZTANIMALTYPE_NOARGS_LIVE`: `loadCharacteristics_noargs` and direct `loadCharacteristics` over clones of every
//!   live animal type (`0x49c` bytes, per-class vtable copy behind fixture overrides, vanilla-constructed owned strings,
//!   trees, vectors and trick list), including no-config and a user-type vtable (`+0x20` answering `20000`).
//! - `ZTANIMALTYPE_CHARACTERISTICS_SECTIONS`: section toggles on `ZTAnimalType::loadCharacteristics` — each section runs
//!   alone and every byte/word it changes must match vanilla's full loader.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::io::Write;

use openzt_detour::generated::{
    ztanimaltype::{
        CONSTRUCTOR as ANIMAL_CONSTRUCTOR, LOAD_AIPREFS, LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS, LOAD_ICONS_NOARGS,
    },
};
use tracing::error;

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_config::{class_fixture_vtable, set_string, take_get_class_calls};
use crate::detour_toggles::{with_sections, SectionSelection};
use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, low_byte_bool, save_to_memory};
use crate::vanilla_rbtree::walk_nodes;
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};
use crate::ztanimaltype_config::{live_support as config_live_support, live_support::real};

const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;
const ANIMAL_SIZE: usize = 0x49c;
const ANIMAL_WORDS: usize = ANIMAL_SIZE / 4;

/// Offsets of owned `std::string` fields inside `ZTAnimalType` (`0x00..0x49c`).
const STRING_OFFSETS: &[u32] = &[
    0x10,  // default_subtype
    0x38,  // anim_section
    0x44,  // sound_section
    0x98,  // zt_type
    0xa4,  // zt_sub_type
    0x15c, // info_image_name
    0x168, // list_image_name
    0x1b4, // family_name
    0x1c0, // genus_name
    0x1cc, // unknown_string_1cc
    0x3bc, // ambients_name
    0x450, // plaque_image_name
    0x45c, // general_info_text_name
    0x468, // pref_icon
    0x478, // anim_root
];

/// Offsets of owned `BFCategory` (`map<int, int>`) trees inside `ZTAnimalType`.
const CATEGORY_OFFSETS: &[u32] = &[0x2c0, 0x2cc, 0x2d8];

/// Offsets of `{begin, end, cap}` `vector<u32>` fields decoded by element content.
const VECTOR_OFFSETS: &[u32] = &[0x1c, 0x2e4]; // icon_names, prey

/// Byte ranges that contain heap pointers / containers decoded separately, skipped in raw word comparison.
const POINTER_RANGES: &[(u32, u32)] = &[
    (0x00, 0x04),   // vtable
    (0x10, 0x50),   // default_subtype, icon_names, replace_color_palettes, anim_section, sound_section
    (0x80, 0xc8),   // config, zt_type, zt_sub_type, etc.
    (0x15c, 0x1b4), // info_image_name, list_image_name, list_image, unknown_vectors, trick_list, water_idle_anim
    (0x1b4, 0x1d8), // family_name, genus_name, unknown_string_1cc
    (0x2c0, 0x2f0), // compatible_animals, suitable_objects, compatible_terrain, prey
    (0x3bc, 0x3c8), // ambients_name
    (0x450, 0x474), // plaque_image_name, general_info_text_name, pref_icon
    (0x478, 0x484), // anim_root
];

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < 40 {
        failures.push(message);
    }
}

fn expect<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, actual: T, expected: T) {
    if actual != expected {
        fail(failures, format!("{label}: expected {expected:?}, got {actual:?}"));
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_val: T, port_val: T) {
    if real_val != port_val {
        fail(failures, format!("{label}: real={real_val:?} port={port_val:?}"));
    }
}

/// `ZTANIMALTYPE_CONFIG_DETOURS_ENABLED` - wiring check.
pub(crate) fn run_ztanimaltype_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_CONFIG_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = config_live_support::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    let mut failures: Vec<String> = Vec::new();
    if !config_live_support::initialised() {
        failures.push("ztanimaltype_config::init() was not called".to_string());
    }
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = failures.join("; ");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

pub(crate) fn live_animals() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let vtable = module_address(ANIMAL_VTABLE_RVA);
    let mut animals = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type = read_u32(slot);
        slot += 4;
        if entity_type != 0 && read_u32(entity_type) == vtable && read_u32(entity_type + 0x84) != 0 {
            animals.push(entity_type);
        }
    }
    animals
}

/// Builds a fresh standalone `ZTAnimalType` via vanilla's constructor, then copies the live type's config tree header,
/// `zt_type`, `zt_sub_type`, `default_subtype`, `name_id`, `icon_zoom`, and `swims`..`only_underwater` bytes into it,
/// and installs a per-class fixture vtable (optionally returning `20000` from vtable `+0x20` to force `isUserType`).
/// Intentionally leaked (never destroyed through Rust), since vanilla owns the constructed strings/trees/trick_list.
pub(crate) struct AnimalClone {
    storage: FakeObject<class::AnyEntityType>,
}

unsafe extern "thiscall" fn user_type_id_slot(_this: u32) -> u32 {
    20000
}

fn user_type_vtable(live_vtable: u32) -> u32 {
    use std::sync::OnceLock;
    static VTABLE: OnceLock<u32> = OnceLock::new();
    *VTABLE.get_or_init(|| {
        let base = class_fixture_vtable(live_vtable);
        let mut slots: Vec<u32> = (0..0x80u32).map(|index| read_u32(base + index * 4)).collect();
        slots[0x20 / 4] = user_type_id_slot as unsafe extern "thiscall" fn(u32) -> u32 as usize as u32;
        Box::leak(slots.into_boxed_slice()).as_ptr() as u32
    })
}

pub(crate) fn clone_animal(live: u32, force_user_type: bool, seed_base: u32) -> AnimalClone {
    let mut storage = FakeObject::<class::AnyEntityType>::new();
    let this = storage.as_mut_ptr() as u32;
    let empty_type = VanillaString::from_bytes(&[]);
    let empty_sub = VanillaString::from_bytes(&[]);
    unsafe {
        ANIMAL_CONSTRUCTOR.original()(this as *const u32, empty_type.as_ptr(), empty_sub.as_ptr() as *const i32, std::ptr::null());
    }

    // Seed plain non-pointer words so unwritten fields are distinguishable and identical across poles.
    for word in 0..ANIMAL_WORDS {
        let offset = (word * 4) as u32;
        if !POINTER_RANGES.iter().any(|&(lo, hi)| offset >= lo && offset < hi) {
            save_to_memory::<u32>(this + offset, seed_base.wrapping_add(offset));
        }
    }

    // Copy the read-only config tree header (+0x80..+0x8c) and identity fields from the live type.
    for offset in [0x50u32, 0x80, 0x84, 0x88, 0x128, 0x130, 0x134, 0x17c] {
        save_to_memory::<u32>(this + offset, read_u32(live + offset));
    }
    set_string(this + 0x10, &object_bytes(live + 0x10));
    set_string(this + 0x98, &object_bytes(live + 0x98));
    set_string(this + 0xa4, &object_bytes(live + 0xa4));

    let vtable = if force_user_type {
        user_type_vtable(read_u32(live))
    } else {
        class_fixture_vtable(read_u32(live))
    };
    save_to_memory::<u32>(this, vtable);
    AnimalClone { storage }
}

impl AnimalClone {
    pub(crate) fn ptr(&self) -> u32 {
        self.storage.as_ptr() as u32
    }
}

#[derive(Debug, PartialEq, Eq)]
struct TrickItemSnapshot {
    id: u16,
    species: u32,
    strings: Vec<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AnimalSnapshot {
    plain_words: Vec<(u32, u32)>,
    strings: Vec<(u32, Vec<u8>)>,
    categories: Vec<(u32, Vec<(i32, i32)>)>,
    vectors: Vec<(u32, Vec<u32>)>,
    tricks: Vec<TrickItemSnapshot>,
}

fn decode_category(tree: u32) -> Vec<(i32, i32)> {
    let head = read_u32(tree);
    if head == 0 {
        return Vec::new();
    }
    walk_nodes(head)
        .map(|node| (get_from_memory::<i32>(node + 0x10), get_from_memory::<i32>(node + 0x14)))
        .collect()
}

fn decode_word_vector(vec_addr: u32) -> Vec<u32> {
    let begin = read_u32(vec_addr);
    let end = read_u32(vec_addr + 4);
    if begin == 0 || end <= begin {
        return Vec::new();
    }
    let count = (end - begin) / 4;
    (0..count).map(|i| read_u32(begin + i * 4)).collect()
}

fn decode_tricks(this: u32) -> Vec<TrickItemSnapshot> {
    let sentinel = read_u32(this + 0x1ac);
    if sentinel == 0 {
        return Vec::new();
    }
    let mut items = Vec::new();
    let mut node = read_u32(sentinel);
    while node != 0 && node != sentinel {
        let item = node + 8;
        let id = get_from_memory::<u16>(item + 6);
        let species = read_u32(item + 8);
        let strings = [0x10u32, 0x1c, 0x28, 0x34, 0x64, 0x70]
            .into_iter()
            .map(|off| object_bytes(item + off))
            .collect();
        items.push(TrickItemSnapshot { id, species, strings });
        node = read_u32(node);
    }
    items
}

pub(crate) fn snapshot_animal(this: u32) -> AnimalSnapshot {
    let mut plain_words = Vec::new();
    for word in 0..ANIMAL_WORDS {
        let offset = (word * 4) as u32;
        if !POINTER_RANGES.iter().any(|&(lo, hi)| offset >= lo && offset < hi) {
            plain_words.push((offset, read_u32(this + offset)));
        }
    }
    let strings = STRING_OFFSETS.iter().map(|&off| (off, object_bytes(this + off))).collect();
    let categories = CATEGORY_OFFSETS.iter().map(|&off| (off, decode_category(this + off))).collect();
    let vectors = VECTOR_OFFSETS.iter().map(|&off| (off, decode_word_vector(this + off))).collect();
    let tricks = decode_tricks(this);
    AnimalSnapshot { plain_words, strings, categories, vectors, tricks }
}

pub(crate) fn compare_snapshots(failures: &mut Vec<String>, label: &str, real_snap: &AnimalSnapshot, port_snap: &AnimalSnapshot) {
    if real_snap.plain_words != port_snap.plain_words {
        for ((off, rv), (_, pv)) in real_snap.plain_words.iter().zip(&port_snap.plain_words) {
            if rv != pv {
                fail(failures, format!("{label} word +0x{off:03x}: real=0x{rv:08x} port=0x{pv:08x}"));
            }
        }
    }
    for ((off, rs), (_, ps)) in real_snap.strings.iter().zip(&port_snap.strings) {
        if rs != ps {
            fail(
                failures,
                format!(
                    "{label} string +0x{off:03x}: real={:?} port={:?}",
                    String::from_utf8_lossy(rs),
                    String::from_utf8_lossy(ps)
                ),
            );
        }
    }
    for ((off, rc), (_, pc)) in real_snap.categories.iter().zip(&port_snap.categories) {
        if rc != pc {
            fail(failures, format!("{label} category +0x{off:03x}: real={rc:?} port={pc:?}"));
        }
    }
    for ((off, rv), (_, pv)) in real_snap.vectors.iter().zip(&port_snap.vectors) {
        if rv != pv {
            fail(failures, format!("{label} vector +0x{off:03x}: real={rv:?} port={pv:?}"));
        }
    }
    if real_snap.tricks != port_snap.tricks {
        fail(failures, format!("{label} tricks: real={:?} port={:?}", real_snap.tricks, port_snap.tricks));
    }
}

pub(crate) fn compare_snapshots_across_configs(failures: &mut Vec<String>, label: &str, live_snap: &AnimalSnapshot, synth_snap: &AnimalSnapshot) {
    if live_snap.plain_words != synth_snap.plain_words {
        for ((off, rv), (_, pv)) in live_snap.plain_words.iter().zip(&synth_snap.plain_words) {
            if rv != pv {
                fail(failures, format!("{label} word +0x{off:03x}: live=0x{rv:08x} synth=0x{pv:08x}"));
            }
        }
    }
    for ((off, rs), (_, ps)) in live_snap.strings.iter().zip(&synth_snap.strings) {
        if rs != ps {
            fail(
                failures,
                format!(
                    "{label} string +0x{off:03x}: live={:?} synth={:?}",
                    String::from_utf8_lossy(rs),
                    String::from_utf8_lossy(ps)
                ),
            );
        }
    }
    for ((off, rc), (_, pc)) in live_snap.categories.iter().zip(&synth_snap.categories) {
        if rc != pc {
            fail(failures, format!("{label} category +0x{off:03x}: live={rc:?} synth={pc:?}"));
        }
    }
    for ((off, rv), (_, pv)) in live_snap.vectors.iter().zip(&synth_snap.vectors) {
        if *off == 0x1c {
            // `icon_names` holds config-owned C-string pointers, which differ in address across two `BFConfigFile` trees.
            let r_strs: Vec<Vec<u8>> = rv.iter().map(|&p| crate::vanilla_string::c_string_bytes(p)).collect();
            let p_strs: Vec<Vec<u8>> = pv.iter().map(|&p| crate::vanilla_string::c_string_bytes(p)).collect();
            if r_strs != p_strs {
                fail(failures, format!("{label} icon_names +0x{off:03x}: live={r_strs:?} synth={p_strs:?}"));
            }
        } else if rv != pv {
            fail(failures, format!("{label} vector +0x{off:03x}: live={rv:?} synth={pv:?}"));
        }
    }
    if live_snap.tricks != synth_snap.tricks {
        fail(failures, format!("{label} tricks: live={:?} synth={:?}", live_snap.tricks, synth_snap.tricks));
    }
}

/// `ZTANIMALTYPE_LOAD_GLOBAL`: compares `ZTAnimalType::loadGlobalCharacteristics` against vanilla.
pub(crate) fn run_ztanimaltype_load_global_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_LOAD_GLOBAL";
    let mut failures: Vec<String> = Vec::new();
    let flag = config_live_support::global_loaded_flag();
    let globals_addrs = config_live_support::global_addresses();

    let mut fake = [0u32; 4];
    fake[0] = class_fixture_vtable(module_address(ANIMAL_VTABLE_RVA));
    let this = fake.as_mut_ptr() as u32;

    let original_flag = get_from_memory::<u8>(flag);
    let original_globals: Vec<u32> = globals_addrs.iter().map(|&a| read_u32(a)).collect();
    if original_flag == 0 {
        fail(&mut failures, "boot has not run ZTAnimalType::loadGlobalCharacteristics: flag is clear".to_string());
    }

    // 1. Flag set: both poles must be no-ops returning true.
    warm_pool();
    let before = pool_lengths();
    let real_done = real::load_global(this);
    let port_done = unsafe { LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) != 0 };
    expect(&mut failures, "flag set: real returns true", real_done, true);
    expect(&mut failures, "flag set: port returns true", port_done, true);
    expect(&mut failures, "flag set: pools untouched", pool_lengths(), before);

    // 2. Flag cleared: warm-up real, then measured real vs measured port.
    let mut results: Vec<(bool, Vec<u32>, Vec<i64>)> = Vec::new();
    for pole in 0..3 {
        warm_pool();
        save_to_memory::<u8>(flag, 0);
        for (i, &addr) in globals_addrs.iter().enumerate() {
            save_to_memory::<u32>(addr, 0x55aa_0000 + i as u32);
        }
        let before = pool_lengths();
        let ok = if pole < 2 {
            real::load_global(this)
        } else {
            unsafe { LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) != 0 }
        };
        let after = pool_lengths();
        expect(&mut failures, &format!("pole {pole}: flag set afterwards"), get_from_memory::<u8>(flag), 1);
        let values: Vec<u32> = globals_addrs.iter().map(|&a| read_u32(a)).collect();
        if pole > 0 {
            let delta = before.iter().zip(&after).map(|(b, a)| *a as i64 - *b as i64).collect();
            results.push((ok, values, delta));
        }
    }

    compare(&mut failures, "first call: return", results[0].0, results[1].0);
    compare(&mut failures, "first call: globals", results[0].1.clone(), results[1].1.clone());
    compare(&mut failures, "first call: pool delta", results[0].2.clone(), results[1].2.clone());

    // Restore original globals and flag.
    save_to_memory::<u8>(flag, original_flag);
    for (&addr, val) in globals_addrs.iter().zip(original_globals) {
        save_to_memory::<u32>(addr, val);
    }

    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: {} globals, result real={} port={}", globals_addrs.len(), results[0].0, results[1].0),
    );
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_SMALL_LOADERS_LIVE`: compares `loadAnimations`, `loadBSFunctions`, `loadIcons_noargs`, and `loadAIPrefs`.
pub(crate) fn run_ztanimaltype_small_loaders_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_SMALL_LOADERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let animals = live_animals();
    if animals.is_empty() {
        fail(&mut failures, "no live ZTAnimalType instances found".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let sample: Vec<u32> = animals.iter().copied().take(24).collect();
    let mut anim_runs = 0usize;
    let mut bs_runs = 0usize;
    let mut icon_runs = 0usize;
    let mut ai_runs = 0usize;

    let bs_name = VanillaString::new("bIdle");
    let ai_flag_addr = config_live_support::ai_mgr_flag_address();
    let saved_ai_flag = if ai_flag_addr != 0 { Some(read_u32(ai_flag_addr)) } else { None };

    for (idx, &live) in sample.iter().enumerate() {
        // Test 3 subtype variants: live subtype, forced-miss subtype (hits default_subtype fallback), and both missing (hits empty fallback).
        for variant in 0..3u32 {
            // loadAnimations
            let real_c = clone_animal(live, false, 0x1111_0000);
            let port_c = clone_animal(live, false, 0x1111_0000);
            for clone in [&real_c, &port_c] {
                if variant == 1 {
                    set_string(clone.ptr() + 0xa4, b"NoSuchSub");
                } else if variant == 2 {
                    set_string(clone.ptr() + 0xa4, b"NoSuchSub");
                    set_string(clone.ptr() + 0x10, b"");
                }
            }
            let _ = take_get_class_calls();
            let real_ok = real::load_animations(real_c.ptr());
            let real_gc = take_get_class_calls();
            let port_ok = low_byte_bool(unsafe { LOAD_ANIMATIONS.hooked()(port_c.ptr() as *const u32) });
            let port_gc = take_get_class_calls();
            let lbl = format!("anim[{idx}] v{variant}");
            compare(&mut failures, &format!("{lbl} ok"), real_ok, port_ok);
            compare(&mut failures, &format!("{lbl} getClass"), real_gc, port_gc);
            compare(&mut failures, &format!("{lbl} animSection"), object_bytes(real_c.ptr() + 0x38), object_bytes(port_c.ptr() + 0x38));
            anim_runs += 1;

            // loadBSFunctions
            let real_c = clone_animal(live, false, 0x2222_0000);
            let port_c = clone_animal(live, false, 0x2222_0000);
            for clone in [&real_c, &port_c] {
                if variant == 1 {
                    set_string(clone.ptr() + 0xa4, b"NoSuchSub");
                } else if variant == 2 {
                    set_string(clone.ptr() + 0xa4, b"NoSuchSub");
                    set_string(clone.ptr() + 0x10, b"");
                }
            }
            let mut real_out = PoolVec::four_byte_elements();
            let mut port_out = PoolVec::four_byte_elements();
            let real_ok = real::load_bsfunctions(real_c.ptr(), real_out.out_pointer() as u32, bs_name.as_ptr() as u32);
            let port_ok = unsafe { LOAD_BSFUNCTIONS.hooked()(port_c.ptr() as *const u32, port_out.out_pointer() as *const u32, bs_name.as_ptr()) };
            let lbl = format!("bs[{idx}] v{variant}");
            compare(&mut failures, &format!("{lbl} ok"), real_ok, port_ok);
            let real_strs: Vec<Vec<u8>> = decode_word_vector(real_out.out_pointer() as u32).into_iter().map(c_string_bytes).collect();
            let port_strs: Vec<Vec<u8>> = decode_word_vector(port_out.out_pointer() as u32).into_iter().map(c_string_bytes).collect();
            compare(&mut failures, &format!("{lbl} funcs"), real_strs, port_strs);
            bs_runs += 1;

            // loadIcons_noargs
            let real_c = clone_animal(live, false, 0x3333_0000);
            let port_c = clone_animal(live, false, 0x3333_0000);
            for clone in [&real_c, &port_c] {
                if variant == 1 {
                    set_string(clone.ptr() + 0xa4, b"NoSuchSub");
                } else if variant == 2 {
                    set_string(clone.ptr() + 0xa4, b"NoSuchSub");
                    set_string(clone.ptr() + 0x10, b"");
                }
            }
            let real_ok = real::load_icons_noargs(real_c.ptr());
            let port_ok = low_byte_bool(unsafe { LOAD_ICONS_NOARGS.hooked()(port_c.ptr() as *const u32) });
            let lbl = format!("icons[{idx}] v{variant}");
            compare(&mut failures, &format!("{lbl} ok"), real_ok, port_ok);
            let real_icons: Vec<Vec<u8>> = decode_word_vector(real_c.ptr() + 0x1c).into_iter().map(c_string_bytes).collect();
            let port_icons: Vec<Vec<u8>> = decode_word_vector(port_c.ptr() + 0x1c).into_iter().map(c_string_bytes).collect();
            compare(&mut failures, &format!("{lbl} icons"), real_icons, port_icons);
            icon_runs += 1;
        }

        // loadAIPrefs (both flag=0 and flag=1 when GLOBAL_ZTAIMgr is present)
        if ai_flag_addr != 0 {
            for flag_val in [0u32, 1u32] {
                save_to_memory::<u32>(ai_flag_addr, flag_val);
                let real_c = clone_animal(live, false, 0x4444_0000);
                let port_c = clone_animal(live, false, 0x4444_0000);
                let real_ok = real::load_ai_prefs(real_c.ptr());
                let port_ok = low_byte_bool(unsafe { LOAD_AIPREFS.hooked()(port_c.ptr() as *const u32) });
                let lbl = format!("aiprefs[{idx}] flag={flag_val}");
                compare(&mut failures, &format!("{lbl} ok"), real_ok, port_ok);
                compare(&mut failures, &format!("{lbl} +0x128"), read_u32(real_c.ptr() + 0x128), read_u32(port_c.ptr() + 0x128));
                ai_runs += 1;
            }
        }
    }

    if let Some(orig) = saved_ai_flag {
        save_to_memory::<u32>(ai_flag_addr, orig);
    }

    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: anim={anim_runs} bs={bs_runs} icons={icon_runs} aiprefs={ai_runs}"),
    );
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_NOARGS_LIVE`: compares `loadCharacteristics_noargs` and `loadCharacteristics` across every live animal.
pub(crate) fn run_ztanimaltype_noargs_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_NOARGS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let animals = live_animals();
    if animals.is_empty() {
        fail(&mut failures, "no live ZTAnimalType instances found".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let mut runs = 0usize;
    let mut with_tricks = 0usize;
    let mut user_type_runs = 0usize;

    for (idx, &live) in animals.iter().enumerate() {
        // 1. Standard loadCharacteristics_noargs on every live animal.
        let real_c = clone_animal(live, false, 0x2a2a_0000);
        let port_c = clone_animal(live, false, 0x2a2a_0000);
        let _ = take_get_class_calls();
        let real_ok = real::with_vanilla_load_characteristics(|| real::load_noargs(real_c.ptr()));
        let real_gc = take_get_class_calls();
        let port_ok = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_c.ptr() as *const u32) != 0 };
        let port_gc = take_get_class_calls();

        let lbl = format!("animal[{idx}]");
        compare(&mut failures, &format!("{lbl} ok"), real_ok, port_ok);
        compare(&mut failures, &format!("{lbl} getClass"), real_gc, port_gc);
        let real_snap = snapshot_animal(real_c.ptr());
        let port_snap = snapshot_animal(port_c.ptr());
        if !real_snap.tricks.is_empty() {
            with_tricks += 1;
        }
        compare_snapshots(&mut failures, &lbl, &real_snap, &port_snap);
        runs += 1;

        // 2. On a subset: also test no-config and forced user-type branch.
        if idx < 12 {
            // No config (+0x84 = 0)
            let real_nc = clone_animal(live, false, 0x5b5b_0000);
            let port_nc = clone_animal(live, false, 0x5b5b_0000);
            save_to_memory::<u32>(real_nc.ptr() + 0x84, 0);
            save_to_memory::<u32>(port_nc.ptr() + 0x84, 0);
            let real_ok = real::with_vanilla_load_characteristics(|| real::load_noargs(real_nc.ptr()));
            let port_ok = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_nc.ptr() as *const u32) != 0 };
            compare(&mut failures, &format!("{lbl} noconfig ok"), real_ok, port_ok);
            compare_snapshots(&mut failures, &format!("{lbl} noconfig"), &snapshot_animal(real_nc.ptr()), &snapshot_animal(port_nc.ptr()));
            runs += 1;

            // User-type branch (vtable +0x20 returns 20000)
            let real_ut = clone_animal(live, true, 0x6c6c_0000);
            let port_ut = clone_animal(live, true, 0x6c6c_0000);
            let empty = VanillaString::from_bytes(&[]);
            let real_ok = real::load_characteristics(real_ut.ptr(), empty.as_ptr() as u32, false);
            let port_ok = low_byte_bool(unsafe { LOAD_CHARACTERISTICS.hooked()(port_ut.ptr() as *const u32, empty.as_ptr(), false) });
            compare(&mut failures, &format!("{lbl} usertype ok"), real_ok, port_ok);
            compare_snapshots(&mut failures, &format!("{lbl} usertype"), &snapshot_animal(real_ut.ptr()), &snapshot_animal(port_ut.ptr()));
            user_type_runs += 1;
            runs += 1;
        }
    }

    if with_tricks == 0 {
        fail(&mut failures, "expected at least one animal with tricks in live zoo".to_string());
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: {} animals, {runs} runs, {with_tricks} with tricks, {user_type_runs} user-type", animals.len()),
    );
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_CHARACTERISTICS_SECTIONS`: verifies each section toggle in `ZTAnimalType::loadCharacteristics`.
pub(crate) fn run_ztanimaltype_characteristics_sections_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const LOADER: &str = "ZTAnimalType::loadCharacteristics";
    const SECTIONS: &[&str] = &["strings", "integers_head", "integers_mid", "flags_and_eggs", "categories", "anim_path", "tricks"];

    let test_name = "ZTANIMALTYPE_CHARACTERISTICS_SECTIONS";
    let mut failures: Vec<String> = Vec::new();
    let animals = live_animals();
    if animals.is_empty() {
        fail(&mut failures, "no live ZTAnimalType instances found".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let sample: Vec<u32> = animals.iter().copied().take(16).collect();
    let mut section_writes = [0usize; 7];

    for (idx, &live) in sample.iter().enumerate() {
        let default_sub = object_bytes(live + 0x10);
        let prefix = if default_sub.is_empty() {
            VanillaString::from_bytes(&[])
        } else {
            let mut b = default_sub;
            b.push(b'/');
            VanillaString::from_bytes(&b)
        };

        let baseline_clone = clone_animal(live, false, 0x7d7d_0000);
        let baseline = snapshot_animal(baseline_clone.ptr());

        let full_clone = clone_animal(live, false, 0x7d7d_0000);
        let _ = real::load_characteristics(full_clone.ptr(), prefix.as_ptr() as u32, false);
        let full = snapshot_animal(full_clone.ptr());

        for (s_idx, &section) in SECTIONS.iter().enumerate() {
            let sec_clone = clone_animal(live, false, 0x7d7d_0000);
            with_sections(LOADER, SectionSelection::only(&[section]), || unsafe {
                let _ = LOAD_CHARACTERISTICS.hooked()(sec_clone.ptr() as *const u32, prefix.as_ptr(), false);
            });
            let after = snapshot_animal(sec_clone.ptr());

            let mut changed = false;
            for (((off, base_v), (_, after_v)), (_, full_v)) in baseline.plain_words.iter().zip(&after.plain_words).zip(&full.plain_words) {
                if after_v != base_v {
                    changed = true;
                    if after_v != full_v {
                        fail(
                            &mut failures,
                            format!("animal[{idx}] section={section} word +0x{off:03x}: section=0x{after_v:08x} full=0x{full_v:08x}"),
                        );
                    }
                }
            }
            for (((off, base_s), (_, after_s)), (_, full_s)) in baseline.strings.iter().zip(&after.strings).zip(&full.strings) {
                if after_s != base_s {
                    changed = true;
                    if after_s != full_s {
                        fail(&mut failures, format!("animal[{idx}] section={section} string +0x{off:03x} disagrees with full"));
                    }
                }
            }
            for (((off, base_c), (_, after_c)), (_, full_c)) in baseline.categories.iter().zip(&after.categories).zip(&full.categories) {
                if after_c != base_c {
                    changed = true;
                    if after_c != full_c {
                        fail(&mut failures, format!("animal[{idx}] section={section} category +0x{off:03x} disagrees with full"));
                    }
                }
            }
            if after.tricks != baseline.tricks {
                changed = true;
                if after.tricks != full.tricks {
                    fail(&mut failures, format!("animal[{idx}] section={section} tricks disagrees with full"));
                }
            }
            if changed {
                section_writes[s_idx] += 1;
            }
        }
    }

    write_battery_marker(failure_log, &format!("{test_name} coverage: section_writes={section_writes:?}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_SYNTHETIC`: runs `ZTAnimalType::loadCharacteristics` real against port over cloned animals with
/// per-section synthetic configs — one case per section (`strings`, `integers_head`, `integers_mid`,
/// `flags_and_eggs`, `categories`, `anim_path`, `tricks`), each with at least one present key and one missing key,
/// plus a combined partial config — comparing return, `getClass` call count, owned containers and full word range.
pub(crate) fn run_ztanimaltype_synthetic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "ZTANIMALTYPE_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();
    let animals = live_animals();
    let Some(&donor) = animals.first() else {
        fail(&mut failures, "no live ZTAnimalType loaded".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let sub_bytes = object_bytes(donor + 0xa4);
    let sub_name = String::from_utf8_lossy(&sub_bytes).into_owned();
    let anim_path_present = format!("[AnimPath]\r\n{sub_name} = animals/synth_anim\r\n");

    let section_cases: Vec<(&str, String)> = vec![
        (
            "strings (present + missing)",
            "[Characteristics/Strings]\r\n\
             cPlaqueImageName = synth_plaque\r\n\
             cListImageName = synth_list\r\n"
                .to_string(),
        ),
        (
            "integers_head (present + missing + keeper_freq clamp)",
            "[Characteristics/Integers]\r\n\
             cFamily = 5201\r\n\
             cPurchaseCost = 750\r\n\
             cKeeperFrequency = 5\r\n"
                .to_string(),
        ),
        (
            "integers_mid (present + missing)",
            "[Characteristics/Integers]\r\n\
             cNotEnoughKeepersChange = -3\r\n\
             cDeathChance = 4\r\n"
                .to_string(),
        ),
        (
            "flags_and_eggs (present + missing)",
            "[Characteristics/Integers]\r\n\
             cSmallZoodoo = 1\r\n\
             cIsJumper = 1\r\n\
             cAvoidEdges = 1\r\n"
                .to_string(),
        ),
        (
            "categories (2 present, 1 missing)",
            "[cCompatibleAnimals]\r\n\
             v = 5000\r\n\
             v = 10\r\n\
             [cSuitableObjects]\r\n\
             v = 7000\r\n\
             v = 5\r\n"
                .to_string(),
        ),
        ("anim_path (present key)", anim_path_present.clone()),
        (
            "anim_path (missing key)",
            "[AnimPath]\r\n\
             other_sub = animals/other\r\n"
                .to_string(),
        ),
        (
            "tricks (present trick with partial keys)",
            "[tricks]\r\n\
             trick = synth_trick\r\n\
             [tricks/synth_trick]\r\n\
             cTrickName = jump\r\n"
                .to_string(),
        ),
        (
            "combined all 7 sections partial",
            format!(
                "[Characteristics/Strings]\r\n\
                 cPlaqueImageName = synth_all\r\n\
                 [Characteristics/Integers]\r\n\
                 cFamily = 5201\r\n\
                 cNotEnoughKeepersChange = -2\r\n\
                 cSmallZoodoo = 1\r\n\
                 [cCompatibleAnimals]\r\n\
                 v = 5000\r\n\
                 v = 12\r\n\
                 {anim_path_present}\
                 [tricks]\r\n\
                 trick = t1\r\n\
                 [tricks/t1]\r\n\
                 cTrickName = spin\r\n"
            ),
        ),
    ];

    let empty_prefix = VanillaString::from_bytes(b"");
    let mut runs = 0u32;

    for (case_name, text) in &section_cases {
        let synth = SyntheticConfig::new(text);
        let Some(cfg_words) = synth.parse_into_fresh_config() else {
            fail(&mut failures, format!("{case_name}: attempt failed"));
            continue;
        };
        for log_error in [false, true] {
            let real_clone = clone_animal(donor, false, 0x6a6a_0000);
            let port_clone = clone_animal(donor, false, 0x6a6a_0000);
            for ptr in [real_clone.ptr(), port_clone.ptr()] {
                for (i, w) in cfg_words.into_iter().enumerate() {
                    save_to_memory::<u32>(ptr + 0x80 + i as u32 * 4, w);
                }
            }
            let label = format!("{case_name} log={log_error}");
            take_get_class_calls();
            let real_ret = real::load_characteristics(real_clone.ptr(), empty_prefix.as_ptr() as u32, log_error);
            let real_calls = take_get_class_calls();
            let port_ret = unsafe { LOAD_CHARACTERISTICS.hooked()(port_clone.ptr() as *const u32, empty_prefix.as_ptr(), log_error) } & 0xff != 0;
            let port_calls = take_get_class_calls();
            compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
            compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
            compare_snapshots(&mut failures, &label, &snapshot_animal(real_clone.ptr()), &snapshot_animal(port_clone.ptr()));
            runs += 1;
        }
    }

    write_battery_marker(failure_log, &format!("{test_name} coverage: cases={} runs={runs}", section_cases.len()));
    finish_test(test_name, failures, failure_log)
}
