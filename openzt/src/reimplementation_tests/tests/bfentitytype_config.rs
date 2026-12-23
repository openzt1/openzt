//! Compares `BFEntityType`'s config readers (production files `openzt/src/bfentitytype/config.rs` and
//! `resources.rs`) against vanilla. The "real" pole runs the pre-detour body (`live_support::real_config` /
//! `real_resources`), and the "port" pole runs the address through `.hooked()`.
//!
//! Every loader runs over scratch clones of each live entity type: the first `0x100` bytes are copied, the vtable is
//! replaced by a copy of the base vtable whose `getClass` (`+0x14`) counts calls and whose config slots (`+0x30`,
//! `+0x34`) can be switched to null, and every member a loader allocates into starts empty or freshly seeded (so no
//! vanilla buffer is shared with the live type). The by-value `BFConfigFile` copy at `+0x80` keeps pointing at the live
//! type's config tree, which loaders only read. Clones are never destroyed.
//!
//! - `BFENTITYTYPE_CONFIG_GETTERS_LIVE`: `getInt`/`getString`/`getArray` over each live type's real keys, a missing key
//!   and section, explicit and implicit config, and a type with no config; the `getClass` call count included.
//! - `BFENTITYTYPE_CONFIG_GETTERS_SYNTHETIC`: synthetic-config edge cases for `getInt`/`getString`/`getArray`: missing
//!   key/section, empty list, `0`-leading list, non-zero list with interior `0`, explicit config override, and `null` own
//!   config across both `log_error` values.
//! - `BFENTITYTYPE_LOAD_CHARACTERISTICS_LIVE`: `loadCharacteristics` (several sections) and the no-argument form.
//! - `BFENTITYTYPE_LOAD_ICONS_LIVE`: `loadIcons` over prefixes and default subtypes, `loadIcons_noargs` with and without
//!   an animations config.
//! - `BFENTITYTYPE_LOAD_SOUNDS_LIVE`, `BFENTITYTYPE_LOAD_BS_FUNCTIONS_LIVE`: both with and without their config.
//! - `BFENTITYTYPE_LOAD_COLOR_REP_INFO_LIVE`: types that have a `[colorrep]` section.
//! - `BFENTITYTYPE_LOAD_USER_DATA_LIVE`: a zeroed user-data block, the type's own config and the `ZTApp` flag.
//! - `BFENTITYTYPE_NO_CONFIG`: the loaders over a type with no loaded config (no live zoo needed).
//! - `BFENTITYTYPE_PALETTE_PUSH_GROWTH`: `push_word` against vanilla's `_Insert_n` growth (no live zoo needed).

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;

use crate::{bfconfigfile, leaf_queries};
use openzt_detour::generated::{
    bfconfigfile::GET_INT as CONFIG_GET_INT,
    bfentitytype::{
        GET_ARRAY, GET_INT, GET_STRING, LOAD_ANIMATIONS_PREFIX, LOAD_BSFUNCTIONS, LOAD_BSFUNCTIONS_PREFIX, LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS, LOAD_COLOR_REP_INFO, LOAD_ICONS, LOAD_ICONS_NOARGS, LOAD_SOUNDS,
        LOAD_USER_DATA,
    },
    msvc_std_vector_pod::INSERT_N as WORD_INSERT_N,
    poolalloc::DEALLOCATE_N_4,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};

use crate::bfentitytype::live_support::{real_config, real_resources};
use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::reimplementation_tests::synthetic_config::SyntheticConfig;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};

const TYPE_WORDS: usize = 0x40;
const MAX_FAILURES: usize = 40;
const BASE_VTABLE: u32 = 0x0062_e28c;
const VTABLE_WORDS: usize = 0x50;
const CLASS_VTABLE_WORDS: usize = 0x80;
const SLOT_GET_CLASS: usize = 0x14 / 4;
const SLOT_ANIMATIONS: usize = 0x30 / 4;
const SLOT_SOUNDS: usize = 0x34 / 4;
const SENTINEL: u32 = 0xdead_beef;
const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
const KEY_COLOR_RVA: u32 = 0x0023_f548;
const KEY_NCOLORS_RVA: u32 = 0x0023_fe58;
const KEY_FULL_PALETTE_RVA: u32 = 0x0023_fe78;
const KEY_COLOR_PALETTE_RVA: u32 = 0x0023_fe6c;
const APP_FLAG: u32 = 0x446;

const BOOL_OFFSETS: [u32; 11] = [0x55, 0x5b, 0x5c, 0x5d, 0x5e, 0x60, 0x6c, 0x6d, 0x6e, 0x6f, 0xcc];

static GET_CLASS_CALLS: AtomicU32 = AtomicU32::new(0);
static ANIMATIONS_MODE: AtomicU32 = AtomicU32::new(CONFIG_OWN);
static SOUNDS_MODE: AtomicU32 = AtomicU32::new(CONFIG_OWN);
static LIVE_ANIMATIONS: AtomicU32 = AtomicU32::new(0);
static LIVE_SOUNDS: AtomicU32 = AtomicU32::new(0);

/// What a fixture's `getAnimationsAIFile`/`getSoundsAIFile` slot returns: the clone's own config (the base-class answer),
/// null, or the config the live type's own (possibly overridden) slot answers.
const CONFIG_OWN: u32 = 0;
const CONFIG_NULL: u32 = 1;
const CONFIG_LIVE: u32 = 2;
const CONFIG_MODES: [u32; 3] = [CONFIG_OWN, CONFIG_NULL, CONFIG_LIVE];

extern "thiscall" fn fake_get_class(_this: u32) -> u32 {
    GET_CLASS_CALLS.fetch_add(1, Ordering::SeqCst);
    0
}

fn own_config(this: u32) -> u32 {
    if get_from_memory::<u32>(this + 0x84) != 0 {
        this + 0x80
    } else {
        0
    }
}

fn config_for_mode(mode: u32, this: u32, live: &AtomicU32) -> u32 {
    match mode {
        CONFIG_NULL => 0,
        CONFIG_LIVE => live.load(Ordering::SeqCst),
        _ => own_config(this),
    }
}

extern "thiscall" fn fake_animations_config(this: u32) -> u32 {
    config_for_mode(ANIMATIONS_MODE.load(Ordering::SeqCst), this, &LIVE_ANIMATIONS)
}

extern "thiscall" fn fake_sounds_config(this: u32) -> u32 {
    config_for_mode(SOUNDS_MODE.load(Ordering::SeqCst), this, &LIVE_SOUNDS)
}

fn fn_address<F: Copy>(f: F) -> u32 {
    assert_eq!(std::mem::size_of::<F>(), 4);
    unsafe { std::mem::transmute_copy::<F, u32>(&f) }
}

fn fixture_vtable() -> u32 {
    static VTABLE: OnceLock<u32> = OnceLock::new();
    *VTABLE.get_or_init(|| {
        let mut slots: Vec<u32> = (0..VTABLE_WORDS as u32).map(|i| get_from_memory::<u32>(BASE_VTABLE + i * 4)).collect();
        slots[SLOT_GET_CLASS] = fn_address(fake_get_class as extern "thiscall" fn(u32) -> u32);
        slots[SLOT_ANIMATIONS] = fn_address(fake_animations_config as extern "thiscall" fn(u32) -> u32);
        slots[SLOT_SOUNDS] = fn_address(fake_sounds_config as extern "thiscall" fn(u32) -> u32);
        Box::leak(slots.into_boxed_slice()).as_ptr() as u32
    })
}

/// The fixture vtable over a concrete class: a copy of `live_vtable` (so slots such as `isUserType`'s `+0x20` are real
/// rather than the base class's pure virtuals) with the same `getClass` and config overrides as [`fixture_vtable`].
pub(crate) fn class_fixture_vtable(live_vtable: u32) -> u32 {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static VTABLES: OnceLock<Mutex<HashMap<u32, u32>>> = OnceLock::new();
    let mut vtables = VTABLES.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    *vtables.entry(live_vtable).or_insert_with(|| {
        let mut slots: Vec<u32> = (0..CLASS_VTABLE_WORDS as u32).map(|i| get_from_memory::<u32>(live_vtable + i * 4)).collect();
        slots[SLOT_GET_CLASS] = fn_address(fake_get_class as extern "thiscall" fn(u32) -> u32);
        slots[SLOT_ANIMATIONS] = fn_address(fake_animations_config as extern "thiscall" fn(u32) -> u32);
        slots[SLOT_SOUNDS] = fn_address(fake_sounds_config as extern "thiscall" fn(u32) -> u32);
        Box::leak(slots.into_boxed_slice()).as_ptr() as u32
    })
}

pub(crate) fn take_get_class_calls() -> u32 {
    GET_CLASS_CALLS.swap(0, Ordering::SeqCst)
}

fn set_modes(animations: u32, sounds: u32) {
    ANIMATIONS_MODE.store(animations, Ordering::SeqCst);
    SOUNDS_MODE.store(sounds, Ordering::SeqCst);
}

/// Points the fixtures' `CONFIG_LIVE` answers at what `live`'s own slots return.
fn capture_live_configs(live: u32) {
    let animations: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(live, 0x30) };
    let sounds: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(live, 0x34) };
    LIVE_ANIMATIONS.store(unsafe { animations(live) }, Ordering::SeqCst);
    LIVE_SOUNDS.store(unsafe { sounds(live) }, Ordering::SeqCst);
}

fn write_word(address: u32, value: u32) {
    save_to_memory::<u32>(address, value);
}

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        fail(failures, format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// Gives the string at `address` a freshly allocated vanilla buffer, as every constructed vanilla string has (even an
/// empty one), so vanilla's own string appends work on it.
pub(super) fn set_string(address: u32, bytes: &[u8]) {
    for (word, value) in VanillaString::from_bytes(bytes).release().into_iter().enumerate() {
        write_word(address + word as u32 * 4, value);
    }
}

pub(super) fn set_vector(address: u32, elements: &[u32]) {
    for word in 0..3 {
        write_word(address + word * 4, 0);
    }
    if !elements.is_empty() {
        crate::vanilla_vector::assign_words(address, elements.as_ptr() as u32, elements.as_ptr() as u32 + elements.len() as u32 * 4);
    }
}

/// `(elements, capacity in elements)` of the `{begin, end, cap_end}` vector at `address`.
fn decode_vector(address: u32) -> (Vec<u32>, u32) {
    let (begin, end, cap_end) = (get_from_memory::<u32>(address), get_from_memory::<u32>(address + 4), get_from_memory::<u32>(address + 8));
    if begin == 0 || end < begin || end - begin > 0x10_0000 {
        return (Vec::new(), if begin == 0 { 0 } else { u32::MAX });
    }
    ((0..(end - begin) / 4).map(|i| get_from_memory::<u32>(begin + i * 4)).collect(), cap_end.wrapping_sub(begin) / 4)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seeds {
    #[default]
    Live,
    Flipped,
}

/// A scratch copy of `live`'s base `0x100` bytes with the fixture vtable and empty owned members.
pub(super) fn clone_type(live: u32, seeds: Seeds) -> u32 {
    clone_type_words(live, seeds, TYPE_WORDS)
}

/// [`clone_type`] over `total_words` words: the words past `0x100` are copied from `live` unchanged.
pub(crate) fn clone_type_words(live: u32, seeds: Seeds, total_words: usize) -> u32 {
    let words: Vec<u32> = (0..total_words as u32).map(|i| get_from_memory::<u32>(live + i * 4)).collect();
    let this = Box::leak(words.into_boxed_slice()).as_ptr() as u32;
    write_word(this, fixture_vtable());
    let default_subtype = object_bytes(live + 0x10);
    for offset in (0x10..0x34).step_by(4).chain((0x38..0x50).step_by(4)).chain([0x78]).chain((0xf4..0x100).step_by(4)) {
        write_word(this + offset, 0);
    }
    write_word(this + 0x34, SENTINEL);
    set_string(this + 0x10, &default_subtype);
    if seeds == Seeds::Flipped {
        for offset in BOOL_OFFSETS {
            save_to_memory::<u8>(this + offset, (get_from_memory::<u8>(this + offset) == 0) as u8);
        }
        write_word(this + 0x50, 0x1234_5678);
        save_to_memory::<u8>(this + 0x54, 0x5a);
        write_word(this + 0x70, 0x0bad_f00d);
        for (i, offset) in (0xb4..0xcc).step_by(4).enumerate() {
            write_word(this + offset, 0x7777_0000 + i as u32);
        }
    }
    this
}

/// A clone whose type has no loaded config.
pub(super) fn clone_without_config(live: u32) -> u32 {
    let this = clone_type(live, Seeds::Live);
    write_word(this + 0x84, 0);
    this
}

/// Everything a loader can change, with heap addresses replaced by their contents.
#[derive(Debug, PartialEq)]
pub(super) struct State {
    pub(super) words: Vec<u32>,
    pub(super) default_subtype: Vec<u8>,
    pub(super) icon_names: (Vec<u32>, u32),
    palettes: Vec<(Vec<u32>, u32)>,
    starts: (Vec<u32>, u32),
    aux: (Vec<u32>, u32),
    sound_section: Vec<u8>,
    user_data: Vec<u32>,
}

pub(super) fn decode_state(this: u32) -> State {
    let mut words: Vec<u32> = (0..TYPE_WORDS as u32).map(|i| get_from_memory::<u32>(this + i * 4)).collect();
    for offset in (0x10..0x34).step_by(4).chain((0x38..0x50).step_by(4)).chain([0x78]).chain((0xf4..0x100).step_by(4)) {
        words[offset as usize / 4] = 0;
    }
    let (palette_begin, palette_end) = (get_from_memory::<u32>(this + 0x28), get_from_memory::<u32>(this + 0x2c));
    let palettes = if palette_begin == 0 || palette_end < palette_begin { Vec::new() } else { (palette_begin..palette_end).step_by(12).map(decode_vector).collect() };
    let user_data = get_from_memory::<u32>(this + 0x78);
    State {
        words,
        default_subtype: object_bytes(this + 0x10),
        icon_names: decode_vector(this + 0x1c),
        palettes,
        starts: decode_vector(this + 0x38),
        aux: decode_vector(this + 0x44),
        sound_section: object_bytes(this + 0xf4),
        user_data: if user_data == 0 { Vec::new() } else { (0..5).map(|i| get_from_memory::<u32>(user_data + i * 4)).collect() },
    }
}

pub(super) fn compare_states(failures: &mut Vec<String>, label: &str, real: &State, port: &State) {
    if let Some(index) = (0..TYPE_WORDS).find(|&i| real.words[i] != port.words[i]) {
        fail(failures, format!("{label}: +{:#x} real={:#x} port={:#x}", index * 4, real.words[index], port.words[index]));
    }
    compare(failures, &format!("{label} default_subtype"), &real.default_subtype, &port.default_subtype);
    compare(failures, &format!("{label} icon_names"), &real.icon_names, &port.icon_names);
    compare(failures, &format!("{label} palettes"), &real.palettes, &port.palettes);
    compare(failures, &format!("{label} starts"), &real.starts, &port.starts);
    compare(failures, &format!("{label} aux"), &real.aux, &port.aux);
    compare(failures, &format!("{label} sound_section"), &real.sound_section, &port.sound_section);
    compare(failures, &format!("{label} user_data"), &real.user_data, &port.user_data);
}

fn for_each_live_type(mut visit: impl FnMut(u32)) -> u32 {
    let world = globals().ztworldmgr();
    let mut count = 0;
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 || get_from_memory::<u32>(entity_type + 0x84) == 0 {
            continue;
        }
        count += 1;
        capture_live_configs(entity_type);
        visit(entity_type);
    }
    count
}

fn c_string(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// Up to `limit` key names (NUL-terminated) of `section` in `config`.
fn config_keys(config: u32, section: &[u8], limit: usize) -> Vec<Vec<u8>> {
    let mut keys = PoolVec::four_byte_elements();
    bfconfigfile::get_keys(config, keys.out_pointer() as u32, section.as_ptr() as u32);
    if keys.is_empty() {
        return Vec::new();
    }
    (keys.begin()..keys.end())
        .step_by(4)
        .take(limit)
        .map(|slot| {
            let mut name = c_string_bytes(get_from_memory::<u32>(slot));
            name.push(0);
            name
        })
        .collect()
}

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn free_vector(address: u32) {
    let (begin, cap_end) = (get_from_memory::<u32>(address), get_from_memory::<u32>(address + 8));
    if begin != 0 {
        unsafe { DEALLOCATE_N_4.original()(begin as *const u32, (cap_end.wrapping_sub(begin) as i32) >> 2) };
    }
}

/// One `getInt`/`getString`/`getArray` call on each pole.
struct GetterArgs {
    section: u32,
    key: u32,
    config: u32,
    log_error: bool,
}

fn run_getters(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32, args: &GetterArgs) -> (bool, bool, bool) {
    let (mut real_out, mut port_out) = (SENTINEL, SENTINEL);
    take_get_class_calls();
    let real_ret = real_config::get_int(real_this, args.section, args.key, &mut real_out as *mut u32 as u32, args.config, args.log_error);
    let real_calls = take_get_class_calls();
    let port_ret = unsafe { GET_INT.hooked()(port_this as *const u32, args.section as *const i8, args.key as *const i8, &mut port_out as *mut u32 as *const i32, args.config as *const u32, args.log_error) };
    let port_calls = take_get_class_calls();
    compare(failures, &format!("{label} getInt ret"), real_ret, port_ret);
    compare(failures, &format!("{label} getInt out"), real_out, port_out);
    compare(failures, &format!("{label} getInt getClass calls"), real_calls, port_calls);
    let int_found = real_ret;

    let (mut real_out, mut port_out) = (SENTINEL, SENTINEL);
    take_get_class_calls();
    let real_ret = real_config::get_string(real_this, args.section, args.key, &mut real_out as *mut u32 as u32, args.config, args.log_error);
    let real_calls = take_get_class_calls();
    let port_ret = unsafe {
        GET_STRING.hooked()(port_this as *const u32, args.section as *const i8, args.key as *const i8, &mut port_out as *mut u32 as *const i8, args.config as *const u32, args.log_error)
    };
    let port_calls = take_get_class_calls();
    compare(failures, &format!("{label} getString ret"), real_ret, port_ret);
    compare(failures, &format!("{label} getString out"), real_out, port_out);
    compare(failures, &format!("{label} getString getClass calls"), real_calls, port_calls);
    let string_found = port_ret;

    let mut array_found = false;
    for seed in [&[][..], &[7u32, 8, 9][..], &[1u32][..]] {
        let (real_header, port_header) = (Box::leak(Box::new([0u32; 3])), Box::leak(Box::new([0u32; 3])));
        set_vector(real_header.as_ptr() as u32, seed);
        set_vector(port_header.as_ptr() as u32, seed);
        take_get_class_calls();
        let real_ret = real_config::get_array(real_this, args.section, args.key, real_header.as_ptr() as u32, args.config, args.log_error);
        let real_calls = take_get_class_calls();
        let port_ret = unsafe {
            GET_ARRAY.hooked()(port_this as *const u32, args.section as *const i8, args.key as *const i8, port_header.as_ptr() as *const i32, args.config as *const u32, args.log_error)
        };
        let port_calls = take_get_class_calls();
        compare(failures, &format!("{label} getArray(seed={}) ret", seed.len()), real_ret, port_ret);
        compare(failures, &format!("{label} getArray(seed={}) vector", seed.len()), decode_vector(real_header.as_ptr() as u32), decode_vector(port_header.as_ptr() as u32));
        compare(failures, &format!("{label} getArray(seed={}) getClass calls", seed.len()), real_calls, port_calls);
        array_found |= port_ret;
        free_vector(real_header.as_ptr() as u32);
        free_vector(port_header.as_ptr() as u32);
    }
    (int_found, string_found, array_found)
}

/// `BFENTITYTYPE_CONFIG_GETTERS_LIVE`
pub(crate) fn run_bfentitytype_config_getters_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_CONFIG_GETTERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    set_modes(CONFIG_OWN, CONFIG_OWN);

    let (mut calls, mut ints_found, mut strings_found, mut arrays_found) = (0u32, 0u32, 0u32, 0u32);
    let types = for_each_live_type(|live| {
        let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
        let config = live + 0x80;
        let integers = c_string("Characteristics/Integers");
        let strings = c_string("Characteristics/Strings");
        let missing_section = c_string("NoSuchSection");
        let missing_key = c_string("NoSuchKey");

        let mut probes: Vec<(&[u8], Vec<u8>)> = Vec::new();
        for section in [&integers, &strings] {
            for key in config_keys(config, section, 12) {
                probes.push((section.as_slice(), key));
            }
            probes.push((section.as_slice(), missing_key.clone()));
        }
        probes.push((missing_section.as_slice(), missing_key.clone()));

        for (index, (section, key)) in probes.iter().enumerate() {
            let label = format!("type {live:#x} {}/{}", String::from_utf8_lossy(&section[..section.len() - 1]), String::from_utf8_lossy(&key[..key.len() - 1]));
            for explicit in [false, true] {
                let args = GetterArgs { section: section.as_ptr() as u32, key: key.as_ptr() as u32, config: if explicit { config } else { 0 }, log_error: (index + explicit as usize) % 2 == 0 };
                let (int_found, string_found, array_found) = run_getters(&mut failures, &format!("{label} explicit={explicit}"), real_this, port_this, &args);
                calls += 1;
                ints_found += int_found as u32;
                strings_found += string_found as u32;
                arrays_found += array_found as u32;
            }
        }

        let (real_bare, port_bare) = (clone_without_config(live), clone_without_config(live));
        let (section, key) = (integers.as_slice(), missing_key.as_slice());
        let args = GetterArgs { section: section.as_ptr() as u32, key: key.as_ptr() as u32, config: 0, log_error: true };
        let (int_found, string_found, array_found) = run_getters(&mut failures, &format!("type {live:#x} without config"), real_bare, port_bare, &args);
        if int_found || string_found || array_found {
            fail(&mut failures, format!("type {live:#x} without config: a getter reported a hit"));
        }
        let args = GetterArgs { config, ..args };
        run_getters(&mut failures, &format!("type {live:#x} without config but explicit config"), real_bare, port_bare, &args);
    });

    if types == 0 || ints_found == 0 || strings_found == 0 || arrays_found == 0 {
        fail(&mut failures, format!("vacuous run: types={types} ints_found={ints_found} strings_found={strings_found} arrays_found={arrays_found}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} probes={calls} ints_found={ints_found} strings_found={strings_found} arrays_found={arrays_found}"));
    finish_test(test_name, failures, failure_log)
}

/// A section holder: a word pointing at a C string, the shape `loadCharacteristics` takes.
fn leak_holder(section: &[u8]) -> u32 {
    let text: &'static [u8] = Box::leak(section.to_vec().into_boxed_slice());
    Box::leak(Box::new(text.as_ptr() as u32)) as *mut u32 as u32
}

/// `BFENTITYTYPE_LOAD_CHARACTERISTICS_LIVE`
pub(crate) fn run_bfentitytype_load_characteristics_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_CHARACTERISTICS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    set_modes(CONFIG_OWN, CONFIG_OWN);

    let (mut runs, mut successes, mut subtypes_set, mut flipped_bytes) = (0u32, 0u32, 0u32, 0u32);
    let types = for_each_live_type(|live| {
        for seeds in [Seeds::Live, Seeds::Flipped] {
            let sections: [Option<&str>; 5] = [Some("Global"), Some("Characteristics/Strings"), Some("Characteristics/Integers"), Some("NoSuchSection"), None];
            for section in sections {
                let (real_this, port_this) = (clone_type(live, seeds), clone_type(live, seeds));
                let label = format!("type {live:#x} {seeds:?} section={section:?}");
                let before = decode_state(real_this);
                take_get_class_calls();
                let (real_ret, port_ret) = match section {
                    Some(name) => {
                        let holder = leak_holder(&c_string(name));
                        let real_ret = real_config::load_characteristics(real_this, holder);
                        let real_calls = take_get_class_calls();
                        let port_ret = unsafe { LOAD_CHARACTERISTICS.hooked()(port_this as *const u32, holder as *const i8, 1) } as usize;
                        compare(&mut failures, &format!("{label} getClass calls"), real_calls, take_get_class_calls());
                        if port_ret >> 8 != 0 {
                            fail(&mut failures, format!("{label}: port return has stray upper bytes {port_ret:#x}"));
                        }
                        (real_ret, port_ret & 0xff != 0)
                    }
                    None => {
                        let real_ret = real_config::load_characteristics_noargs(real_this);
                        let real_calls = take_get_class_calls();
                        let port_ret = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) };
                        compare(&mut failures, &format!("{label} getClass calls"), real_calls, take_get_class_calls());
                        if port_ret >> 8 != 0 {
                            fail(&mut failures, format!("{label}: port return has stray upper bytes {port_ret:#x}"));
                        }
                        (real_ret, port_ret & 0xff != 0)
                    }
                };
                compare(&mut failures, &format!("{label} return"), real_ret, port_ret);
                let (real_state, port_state) = (decode_state(real_this), decode_state(port_this));
                compare_states(&mut failures, &label, &real_state, &port_state);
                runs += 1;
                successes += real_ret as u32;
                subtypes_set += (!real_state.default_subtype.is_empty()) as u32;
                flipped_bytes += (real_state.words != before.words) as u32;
                if section.is_none() {
                    for offset in (0xb4..0xcc).step_by(4) {
                        compare(&mut failures, &format!("{label} footprint +{offset:#x}"), get_from_memory::<i32>(real_this + offset), 1);
                    }
                }
            }
        }

        let (real_bare, port_bare) = (clone_without_config(live), clone_without_config(live));
        let holder = leak_holder(&c_string("Global"));
        let real_ret = real_config::load_characteristics(real_bare, holder);
        let port_ret = unsafe { LOAD_CHARACTERISTICS.hooked()(port_bare as *const u32, holder as *const i8, 1) } as usize & 0xff != 0;
        compare(&mut failures, &format!("type {live:#x} without config return"), real_ret, port_ret);
        compare(&mut failures, &format!("type {live:#x} without config return value"), real_ret, false);
        compare_states(&mut failures, &format!("type {live:#x} without config"), &decode_state(real_bare), &decode_state(port_bare));
    });

    if types == 0 || successes == 0 || subtypes_set == 0 || flipped_bytes == 0 {
        fail(&mut failures, format!("vacuous run: types={types} successes={successes} subtypes_set={subtypes_set} changed={flipped_bytes}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={runs} successes={successes} with_default_subtype={subtypes_set} changed_fields={flipped_bytes}"));
    finish_test(test_name, failures, failure_log)
}

fn prefix_object(prefix: &[u8]) -> (Option<Box<VanillaString>>, u32) {
    if prefix.is_empty() {
        let words: &'static [u32; 3] = Box::leak(Box::new([0u32; 3]));
        (None, words.as_ptr() as u32)
    } else {
        // Boxed so the object stays at `address` when the owner is returned.
        let string = Box::new(VanillaString::from_bytes(prefix));
        let address = string.as_ptr() as u32;
        (Some(string), address)
    }
}

fn icon_section_has_names(config: u32, section: &[u8]) -> bool {
    let key = c_string("Icon");
    let mut list = PoolVec::four_byte_elements();
    bfconfigfile::get_string_list(config, list.out_pointer() as u32, section.as_ptr() as u32, key.as_ptr() as u32);
    !list.is_empty()
}

/// `BFENTITYTYPE_LOAD_ICONS_LIVE`
pub(crate) fn run_bfentitytype_load_icons_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_ICONS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut runs, mut wins_a, mut wins_b, mut wins_c, mut misses, mut noargs_found) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let types = for_each_live_type(|live| {
        let config = live + 0x80;
        let live_subtype = object_bytes(live + 0x10);
        let type_subtype = object_bytes(live + 0xa4);
        let mut prefixes: Vec<Vec<u8>> = vec![Vec::new(), b"NoSuchPrefix_".to_vec()];
        for text in [&live_subtype, &type_subtype] {
            if !text.is_empty() {
                let mut with_slash = text.clone();
                with_slash.push(b'/');
                prefixes.push(with_slash);
                prefixes.push(text.clone());
            }
        }

        set_modes(CONFIG_OWN, CONFIG_OWN);
        for subtype in [live_subtype.clone(), Vec::new(), type_subtype.clone()] {
            for icon_seed in [&[][..], &[0x1111_1111u32, 0x2222_2222][..]] {
                for prefix in &prefixes {
                    let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
                    for this in [real_this, port_this] {
                        set_string(this + 0x10, &subtype);
                        set_vector(this + 0x1c, icon_seed);
                    }
                    let label = format!("type {live:#x} subtype={:?} icon_seed={} prefix={:?}", String::from_utf8_lossy(&subtype), icon_seed.len(), String::from_utf8_lossy(prefix));
                    let (_real_string, real_prefix) = prefix_object(prefix);
                    let (_port_string, port_prefix) = prefix_object(prefix);
                    take_get_class_calls();
                    let real_ret = real_resources::load_icons(real_this, real_prefix);
                    let real_calls = take_get_class_calls();
                    let port_ret = unsafe { LOAD_ICONS.hooked()(port_this as *const u32, port_prefix as *const u32) };
                    let port_calls = take_get_class_calls();
                    compare(&mut failures, &format!("{label} return"), real_ret, port_ret & 0xff != 0);
                    if port_ret >> 8 != 0 {
                        fail(&mut failures, format!("{label}: port return has stray upper bytes {port_ret:#x}"));
                    }
                    compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                    compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));

                    runs += 1;
                    let current_subtype = subtype.clone();
                    let mut section_a = prefix.clone();
                    section_a.extend_from_slice(b"Icon\0");
                    if icon_section_has_names(config, &section_a) {
                        wins_a += 1;
                    } else if !current_subtype.is_empty() && {
                        let mut section_b = current_subtype.clone();
                        section_b.extend_from_slice(b"/Icon\0");
                        icon_section_has_names(config, &section_b)
                    } {
                        wins_b += 1;
                    } else if icon_section_has_names(config, b"Icon\0") {
                        wins_c += 1;
                    } else {
                        misses += 1;
                    }
                }
            }
        }

        for animations in CONFIG_MODES {
            set_modes(animations, CONFIG_OWN);
            for icon_seed in [&[][..], &[0x1111_1111u32, 0x2222_2222][..]] {
                let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
                for this in [real_this, port_this] {
                    set_vector(this + 0x1c, icon_seed);
                }
                let label = format!("type {live:#x} noargs animations={animations} icon_seed={}", icon_seed.len());
                take_get_class_calls();
                let real_ret = real_resources::load_icons_noargs(real_this);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_ICONS_NOARGS.hooked()(port_this as *const u32) };
                let port_calls = take_get_class_calls();
                compare(&mut failures, &format!("{label} return"), real_ret, port_ret & 0xff != 0);
                compare(&mut failures, &format!("{label} return value"), real_ret, true);
                if port_ret >> 8 != 0 {
                    fail(&mut failures, format!("{label}: port return has stray upper bytes {port_ret:#x}"));
                }
                compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                compare(&mut failures, &format!("{label} getClass calls vs two"), real_calls, 2);
                let (real_state, port_state) = (decode_state(real_this), decode_state(port_this));
                compare_states(&mut failures, &label, &real_state, &port_state);
                noargs_found += (real_state.icon_names.0.as_slice() != icon_seed) as u32;
            }
        }
    });
    set_modes(CONFIG_OWN, CONFIG_OWN);

    if types == 0 || wins_a == 0 || wins_c == 0 || misses == 0 || noargs_found == 0 {
        fail(&mut failures, format!("vacuous run: types={types} a={wins_a} b={wins_b} c={wins_c} misses={misses} noargs_found={noargs_found}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={runs} attempt_a={wins_a} attempt_b={wins_b} attempt_c={wins_c} none={misses} noargs_changed={noargs_found}"));
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_LOAD_SOUNDS_LIVE`
pub(crate) fn run_bfentitytype_load_sounds_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_SOUNDS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut runs, mut kept, mut cleared, mut skipped) = (0u32, 0u32, 0u32, 0u32);
    let types = for_each_live_type(|live| {
        for sounds in CONFIG_MODES {
            set_modes(CONFIG_OWN, sounds);
            for table_size in [0u32, 3] {
                for section_seed in [&b""[..], &b"Existing"[..], &b"Sounds"[..]] {
                    let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
                    for this in [real_this, port_this] {
                        write_word(this + 0xec, table_size);
                        set_string(this + 0xf4, section_seed);
                    }
                    let label = format!("type {live:#x} sounds={sounds} table_size={table_size} section_seed={:?}", String::from_utf8_lossy(section_seed));
                    take_get_class_calls();
                    let real_ret = real_resources::load_sounds(real_this);
                    let real_calls = take_get_class_calls();
                    let port_ret = unsafe { LOAD_SOUNDS.hooked()(port_this as *const u32) };
                    let port_calls = take_get_class_calls();
                    compare(&mut failures, &format!("{label} return"), real_ret, port_ret & 0xff != 0);
                    compare(&mut failures, &format!("{label} return value"), real_ret, true);
                    if port_ret >> 8 != 0 {
                        fail(&mut failures, format!("{label}: port return has stray upper bytes {port_ret:#x}"));
                    }
                    compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                    let (real_state, port_state) = (decode_state(real_this), decode_state(port_this));
                    compare_states(&mut failures, &label, &real_state, &port_state);
                    runs += 1;
                    if table_size != 0 {
                        skipped += 1;
                        compare(&mut failures, &format!("{label} section untouched"), real_state.sound_section.as_slice(), section_seed);
                    } else if real_state.sound_section.is_empty() {
                        cleared += 1;
                    } else {
                        kept += 1;
                        compare(&mut failures, &format!("{label} section name"), real_state.sound_section.as_slice(), &b"Sounds"[..]);
                    }
                }
            }
        }
    });
    set_modes(CONFIG_OWN, CONFIG_OWN);

    if types == 0 || kept == 0 || cleared == 0 || skipped == 0 {
        fail(&mut failures, format!("vacuous run: types={types} kept={kept} cleared={cleared} skipped={skipped}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={runs} kept={kept} cleared={cleared} skipped={skipped}"));
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_LOAD_BS_FUNCTIONS_LIVE`
pub(crate) fn run_bfentitytype_load_bs_functions_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_BS_FUNCTIONS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let names: [&[u8]; 7] = [b"bWalk", b"bZooRoutine", b"bEat", b"bSleep", b"bIdle", b"NoSuchBehaviorSet", b""];

    let (mut runs, mut found, mut empty_overwrites, mut no_config) = (0u32, 0u32, 0u32, 0u32);
    let types = for_each_live_type(|live| {
        for animations in CONFIG_MODES {
            set_modes(animations, CONFIG_OWN);
            for name in names {
                for seed in [&[][..], &[0x1111_1111u32, 0x2222_2222, 0x3333_3333][..], &[0x4444_4444u32; 40][..]] {
                    let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
                    let (real_out, port_out) = (Box::leak(Box::new([0u32; 3])), Box::leak(Box::new([0u32; 3])));
                    set_vector(real_out.as_ptr() as u32, seed);
                    set_vector(port_out.as_ptr() as u32, seed);
                    let (real_name, port_name) = (VanillaString::from_bytes(name), VanillaString::from_bytes(name));
                    let label = format!("type {live:#x} animations={animations} name={:?} seed={}", String::from_utf8_lossy(name), seed.len());
                    take_get_class_calls();
                    let real_ret = real_config::load_bs_functions(real_this, real_out.as_ptr() as u32, real_name.as_ptr() as u32);
                    let real_calls = take_get_class_calls();
                    let port_ret = unsafe { LOAD_BSFUNCTIONS.hooked()(port_this as *const u32, port_out.as_ptr() as *const u32, port_name.as_ptr()) };
                    let port_calls = take_get_class_calls();
                    compare(&mut failures, &format!("{label} return"), real_ret, port_ret);
                    compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                    let (real_vector, port_vector) = (decode_vector(real_out.as_ptr() as u32), decode_vector(port_out.as_ptr() as u32));
                    compare(&mut failures, &format!("{label} vector"), &real_vector, &port_vector);
                    compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                    compare(&mut failures, &format!("{label} return vs non-empty vector"), real_ret, !real_vector.0.is_empty() && animations != CONFIG_NULL);

                    runs += 1;
                    found += real_ret as u32;
                    if animations == CONFIG_NULL {
                        no_config += 1;
                        compare(&mut failures, &format!("{label} vector untouched"), real_vector.0.as_slice(), seed);
                    } else if !real_ret && !seed.is_empty() {
                        empty_overwrites += 1;
                    }
                    free_vector(real_out.as_ptr() as u32);
                    free_vector(port_out.as_ptr() as u32);
                }
            }
        }
    });
    set_modes(CONFIG_OWN, CONFIG_OWN);

    if types == 0 || found == 0 || empty_overwrites == 0 || no_config == 0 {
        fail(&mut failures, format!("vacuous run: types={types} found={found} empty_overwrites={empty_overwrites} no_config={no_config}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={runs} found={found} overwritten_by_empty={empty_overwrites} without_config={no_config}"));
    finish_test(test_name, failures, failure_log)
}

/// The animation section name and the animation table's size.
const ANIM_SECTION: u32 = 0xdc;
const ANIM_TABLE_SIZE: u32 = 0xd4;

/// `BFENTITYTYPE_LOAD_PREFIX_LIVE`: `loadAnimations_prefix` and `loadBSFunctions_prefix` over prefixes that do and do
/// not name a section.
pub(crate) fn run_bfentitytype_load_prefix_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_PREFIX_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut runs, mut kept, mut cleared, mut found) = (0u32, 0u32, 0u32, 0u32);
    let types = for_each_live_type(|live| {
        let mut prefixes: Vec<Vec<u8>> = vec![Vec::new(), b"NoSuchPrefix_".to_vec()];
        for text in [object_bytes(live + 0x10), object_bytes(live + 0x98), object_bytes(live + 0xa4)] {
            if !text.is_empty() {
                for separator in [b'/', b'\\'] {
                    let mut prefix = text.clone();
                    prefix.push(separator);
                    prefixes.push(prefix);
                }
            }
        }

        for animations in CONFIG_MODES {
            set_modes(animations, CONFIG_OWN);
            for prefix in &prefixes {
                for table_size in [0u32, 3] {
                    let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
                    for this in [real_this, port_this] {
                        write_word(this + ANIM_TABLE_SIZE, table_size);
                        set_string(this + ANIM_SECTION, b"Existing");
                    }
                    let label = format!("type {live:#x} animations={animations} prefix={:?} table_size={table_size}", String::from_utf8_lossy(prefix));
                    let (_real_string, real_prefix) = prefix_object(prefix);
                    let (_port_string, port_prefix) = prefix_object(prefix);
                    take_get_class_calls();
                    let real_ret = real_resources::load_animations_prefix(real_this, real_prefix);
                    let real_calls = take_get_class_calls();
                    let port_ret = unsafe { LOAD_ANIMATIONS_PREFIX.hooked()(port_this as *const u32, port_prefix as *const i32) };
                    let port_calls = take_get_class_calls();
                    compare(&mut failures, &format!("{label} return"), real_ret, port_ret & 0xff != 0);
                    compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                    let sections = [real_this, port_this].map(|this| object_bytes(this + ANIM_SECTION));
                    compare(&mut failures, &format!("{label} animation section"), &sections[0], &sections[1]);
                    for this in [real_this, port_this] {
                        for word in 0..3 {
                            write_word(this + ANIM_SECTION + word * 4, 0);
                        }
                    }
                    compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                    runs += 1;
                    if table_size == 0 {
                        kept += u32::from(real_ret);
                        cleared += u32::from(!real_ret);
                    }
                }
            }

            for prefix in &prefixes {
                for name in [&b"bWalk"[..], b"bEat", b"NoSuchBehaviorSet"] {
                    for seed in [&[][..], &[0x1111_1111u32, 0x2222_2222][..]] {
                        let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
                        let (real_out, port_out) = (Box::leak(Box::new([0u32; 3])), Box::leak(Box::new([0u32; 3])));
                        set_vector(real_out.as_ptr() as u32, seed);
                        set_vector(port_out.as_ptr() as u32, seed);
                        let (real_name, port_name) = (VanillaString::from_bytes(name), VanillaString::from_bytes(name));
                        let (_real_string, real_prefix) = prefix_object(prefix);
                        let (_port_string, port_prefix) = prefix_object(prefix);
                        let label = format!("type {live:#x} animations={animations} prefix={:?} name={:?} seed={}", String::from_utf8_lossy(prefix), String::from_utf8_lossy(name), seed.len());
                        take_get_class_calls();
                        let real_ret = real_config::load_bs_functions_prefix(real_this, real_out.as_ptr() as u32, real_name.as_ptr() as u32, real_prefix);
                        let real_calls = take_get_class_calls();
                        let port_ret = unsafe {
                            LOAD_BSFUNCTIONS_PREFIX.hooked()(port_this as *const u32, port_out.as_ptr() as *const i32, port_name.as_ptr() as *const i32, port_prefix as *const i32)
                        };
                        let port_calls = take_get_class_calls();
                        compare(&mut failures, &format!("{label} return"), real_ret, port_ret & 0xff != 0);
                        compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                        compare(&mut failures, &format!("{label} vector"), decode_vector(real_out.as_ptr() as u32), decode_vector(port_out.as_ptr() as u32));
                        compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                        runs += 1;
                        found += u32::from(real_ret);
                        free_vector(real_out.as_ptr() as u32);
                        free_vector(port_out.as_ptr() as u32);
                    }
                }
            }
        }
    });
    set_modes(CONFIG_OWN, CONFIG_OWN);

    if types == 0 || kept == 0 || cleared == 0 || found == 0 {
        fail(&mut failures, format!("vacuous run: types={types} kept={kept} cleared={cleared} found={found}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={runs} kept={kept} cleared={cleared} functions found={found}"));
    finish_test(test_name, failures, failure_log)
}

struct ColorRepProbe {
    ncolors: i32,
}

/// Whether the four reads that `loadColorRepInfo` needs all succeed for `section`.
fn probe_color_rep(config: u32, section: &[u8]) -> Option<ColorRepProbe> {
    let (mut color_name, mut ncolors, mut full, mut palette) = (0u32, 0i32, 0u32, 0u32);
    if !bfconfigfile::get_string(config, section.as_ptr() as u32, module_address(KEY_COLOR_RVA), &raw mut color_name as u32) {
        return None;
    }
    if !unsafe { CONFIG_GET_INT.original()(config as *const u32, color_name, module_address(KEY_NCOLORS_RVA), &mut ncolors as *mut i32 as *const u32) } {
        return None;
    }
    if !bfconfigfile::get_string(config, color_name, module_address(KEY_FULL_PALETTE_RVA), &raw mut full as u32) {
        return None;
    }
    if !bfconfigfile::get_string(config, color_name, module_address(KEY_COLOR_PALETTE_RVA), &raw mut palette as u32) {
        return None;
    }
    Some(ColorRepProbe { ncolors })
}

fn palette_map_count() -> u32 {
    let graphics = get_from_memory::<u32>(module_address(GRAPHICS_MGR_RVA));
    (get_from_memory::<u32>(graphics + 0x154 + 4) - get_from_memory::<u32>(graphics + 0x154)) / 4
}

/// The names (NUL-terminated) in `section`'s `replace` list of `config`.
fn replace_entry_names(config: u32, section: &[u8]) -> Vec<Vec<u8>> {
    let key = c_string("replace");
    let mut list = PoolVec::four_byte_elements();
    bfconfigfile::get_string_list(config, list.out_pointer() as u32, section.as_ptr() as u32, key.as_ptr() as u32);
    if list.is_empty() {
        return Vec::new();
    }
    (list.begin()..list.end())
        .step_by(4)
        .map(|slot| {
            let mut name = c_string_bytes(get_from_memory::<u32>(slot));
            name.push(0);
            name
        })
        .collect()
}

fn entry_has_palette_list(config: u32, name: &[u8]) -> bool {
    let key = c_string("pal");
    let mut list = PoolVec::four_byte_elements();
    bfconfigfile::get_string_list(config, list.out_pointer() as u32, name.as_ptr() as u32, key.as_ptr() as u32);
    !list.is_empty()
}

fn entry_ncolors_found(config: u32, name: &[u8]) -> bool {
    let mut value = 0i32;
    unsafe { CONFIG_GET_INT.original()(config as *const u32, name.as_ptr() as u32, module_address(KEY_NCOLORS_RVA), &mut value as *mut i32 as *const u32) }
}

/// The entry table of the palette map at `index` in the graphics manager's list.
fn palette_table(index: u32) -> (u32, Vec<u32>) {
    let graphics = get_from_memory::<u32>(module_address(GRAPHICS_MGR_RVA));
    let object = get_from_memory::<u32>(get_from_memory::<u32>(graphics + 0x154) + index * 4);
    let count = get_from_memory::<u32>(object + 0x24);
    let table = get_from_memory::<u32>(object + 0x28);
    (count, (0..count.min(4096)).map(|i| get_from_memory::<u32>(table + i * 4)).collect())
}

/// `BFENTITYTYPE_LOAD_COLOR_REP_INFO_LIVE`
pub(crate) fn run_bfentitytype_load_color_rep_info_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_COLOR_REP_INFO_LIVE";
    let mut failures: Vec<String> = Vec::new();
    set_modes(CONFIG_OWN, CONFIG_OWN);
    const MAX_RUNS_WITH_PALETTES: u32 = 12;
    const MAX_RUNS_WITHOUT_PALETTES: u32 = 6;
    let section = c_string("colorrep");
    let missing = c_string("NoSuchColorRep");

    let (mut types_run, mut entries, mut palette_ids, mut bad_entries, mut missing_checks) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut runs_with_palettes, mut runs_without_palettes) = (0u32, 0u32);
    let types = for_each_live_type(|live| {
        let config = live + 0x80;
        let Some(probe) = probe_color_rep(config, &section) else {
            if missing_checks >= 20 {
                return;
            }
            missing_checks += 1;
            let port_this = clone_type(live, Seeds::Live);
            let before = decode_state(port_this);
            let maps_before = palette_map_count();
            let port_ret = unsafe { LOAD_COLOR_REP_INFO.hooked()(port_this as *const u32, missing.as_ptr() as *const i8, std::ptr::null()) };
            compare(&mut failures, &format!("type {live:#x} missing section return"), port_ret & 0xff, 0);
            compare_states(&mut failures, &format!("type {live:#x} missing section"), &before, &decode_state(port_this));
            compare(&mut failures, &format!("type {live:#x} missing section palette maps"), maps_before, palette_map_count());
            return;
        };
        let live_animations = LIVE_ANIMATIONS.load(Ordering::SeqCst);
        let mut config_args = vec![("own", 0u32), ("explicit own", config)];
        if live_animations != 0 && live_animations != config {
            config_args.push(("animations", live_animations));
        }
        for (config_label, config_arg) in config_args {
            let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
            let label = format!("type {live:#x} config={config_label} ncolors={}", probe.ncolors);
            let entry_config = if config_arg != 0 { config_arg } else { config };
            let has_palettes = replace_entry_names(config, &section).iter().any(|name| entry_has_palette_list(entry_config, name));
            let (runs, cap) = if has_palettes { (&mut runs_with_palettes, MAX_RUNS_WITH_PALETTES) } else { (&mut runs_without_palettes, MAX_RUNS_WITHOUT_PALETTES) };
            if *runs >= cap {
                continue;
            }
            *runs += 1;
            types_run += 1;
            let first_bad_entry = replace_entry_names(config, &section).iter().position(|name| !entry_ncolors_found(entry_config, name));

            let maps_before = palette_map_count();
            let real_ret = real_resources::load_color_rep_info(real_this, section.as_ptr() as u32, config_arg);
            let real_copy_index = maps_before;
            let maps_between = palette_map_count();
            let port_ret = unsafe { LOAD_COLOR_REP_INFO.hooked()(port_this as *const u32, section.as_ptr() as *const i8, config_arg as *const u32) };
            let port_copy_index = maps_between;
            let maps_after = palette_map_count();

            compare(&mut failures, &format!("{label} return"), real_ret, port_ret & 0xff != 0);
            compare(&mut failures, &format!("{label} return vs entry reads"), real_ret, first_bad_entry.is_none());
            if port_ret >> 8 != 0 {
                fail(&mut failures, format!("{label}: port return has stray upper bytes {port_ret:#x}"));
            }
            if maps_between <= maps_before || maps_after <= maps_between {
                fail(&mut failures, format!("{label}: palette map counts {maps_before} -> {maps_between} -> {maps_after}, expected each pole to add one"));
                continue;
            }
            let (mut real_state, mut port_state) = (decode_state(real_this), decode_state(port_this));
            // Vanilla adds an uninitialised stack value for an entry whose own `ncolors` read fails, so the start of every
            // entry after the first failing one is not comparable.
            if let Some(bad) = first_bad_entry {
                real_state.starts.0.truncate(bad + 1);
                port_state.starts.0.truncate(bad + 1);
                bad_entries += 1;
            }
            compare_states(&mut failures, &label, &real_state, &port_state);
            compare(&mut failures, &format!("{label} palette copy"), palette_table(real_copy_index), palette_table(port_copy_index));
            compare(&mut failures, &format!("{label} entry count"), get_from_memory::<u32>(real_this + 0x34), get_from_memory::<u32>(port_this + 0x34));
            let (real_starts, port_starts) = (decode_vector(real_this + 0x38).0.len() as u32, decode_vector(port_this + 0x38).0.len() as u32);
            compare(&mut failures, &format!("{label} starts length vs count"), real_starts, get_from_memory::<u32>(real_this + 0x34));
            compare(&mut failures, &format!("{label} starts length"), real_starts, port_starts);
            if decode_vector(real_this + 0x38).0.first().is_some_and(|&first| first as i32 != probe.ncolors) {
                fail(&mut failures, format!("{label}: first start is not the [color] ncolors {}", probe.ncolors));
            }
            entries += real_starts;
            palette_ids += real_state.palettes.iter().map(|(ids, _)| ids.len() as u32).sum::<u32>();
        }
    });

    if types == 0 || types_run == 0 || entries == 0 {
        fail(&mut failures, format!("vacuous run: types={types} runs={types_run} entries={entries} palette_ids={palette_ids}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={types_run} (with_palette_lists={runs_with_palettes}) replace_entries={entries} palette_ids={palette_ids} runs_with_unreadable_entry={bad_entries}"));
    finish_test(test_name, failures, failure_log)
}

fn app_flag_address() -> u32 {
    leaf_queries::app() + APP_FLAG
}

/// `BFENTITYTYPE_LOAD_USER_DATA_LIVE`
pub(crate) fn run_bfentitytype_load_user_data_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_USER_DATA_LIVE";
    let mut failures: Vec<String> = Vec::new();
    set_modes(CONFIG_OWN, CONFIG_OWN);
    let flag = app_flag_address();
    let saved_flag = get_from_memory::<u8>(flag);

    let (mut runs, mut names_found, mut flags_set, mut thoughts) = (0u32, 0u32, 0u32, 0u32);
    let types = for_each_live_type(|live| {
        let config = live + 0x80;
        // With an existing block neither pole allocates, so every word is comparable; without one, vanilla leaves the
        // fresh block uninitialised, so only the words the port found are compared.
        for preallocated in [true, false] {
            let (real_this, port_this) = (clone_type(live, Seeds::Live), clone_type(live, Seeds::Live));
            if preallocated {
                for this in [real_this, port_this] {
                    let block = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
                    for word in 0..5 {
                        write_word(block + word * 4, 0x5e5e_5e00 + word);
                    }
                    write_word(this + 0x78, block);
                }
            }
            let label = format!("type {live:#x} preallocated={preallocated}");

            save_to_memory::<u8>(flag, 0);
            let real_ret = real_resources::load_user_data(real_this, config);
            let real_flag = get_from_memory::<u8>(flag);
            save_to_memory::<u8>(flag, 0);
            let port_ret = unsafe { LOAD_USER_DATA.hooked()(port_this as *const u32, config as *const i32) };
            let port_flag = get_from_memory::<u8>(flag);

            compare(&mut failures, &format!("{label} return"), real_ret, port_ret & 0xff != 0);
            if port_ret >> 8 != 0 {
                fail(&mut failures, format!("{label}: port return has stray upper bytes {port_ret:#x}"));
            }
            compare(&mut failures, &format!("{label} ZTApp flag"), real_flag, port_flag);
            let (mut real_state, mut port_state) = (decode_state(real_this), decode_state(port_this));
            if real_state.user_data.len() != 5 || port_state.user_data.len() != 5 {
                fail(&mut failures, format!("{label}: user-data block missing (real {}, port {} words)", real_state.user_data.len(), port_state.user_data.len()));
            } else if !preallocated {
                for word in 0..5 {
                    if port_state.user_data[word] != 0 {
                        compare(&mut failures, &format!("{label} user_data[{word}]"), real_state.user_data[word], port_state.user_data[word]);
                    }
                }
                real_state.user_data.clear();
                port_state.user_data.clear();
            }
            compare_states(&mut failures, &label, &real_state, &port_state);

            if preallocated {
                runs += 1;
                names_found += real_ret as u32;
                flags_set += real_flag as u32;
                thoughts += (real_state.user_data.first().is_some_and(|&word| word != 0 && word != 0x5e5e_5e00)) as u32;
            }
            for this in [real_this, port_this] {
                let block = get_from_memory::<u32>(this + 0x78);
                if block != 0 {
                    unsafe { OPERATOR_DELETE.original()(block) };
                    write_word(this + 0x78, 0);
                }
            }
        }
    });
    save_to_memory::<u8>(flag, saved_flag);

    if types == 0 {
        fail(&mut failures, "no live entity types".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={runs} names_found={names_found} app_flag_set={flags_set} with_used_thoughts={thoughts}"));
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_NO_CONFIG`: a type with no loaded config. The real `loadColorRepInfo` and `loadUserData` dereference
/// the missing config, so only the port runs for `loadColorRepInfo`, and neither runs for `loadUserData`.
pub(crate) fn run_bfentitytype_no_config_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_NO_CONFIG";
    let mut failures: Vec<String> = Vec::new();
    let mut template_object = FakeObject::<class::AnyEntityType>::new();
    template_object.fill(0x0101_0101);
    let template = template_object.leak();
    write_word(template + 0x84, 0);
    let section = c_string("Characteristics/Integers");
    let key = c_string("cShow");

    for mode in [CONFIG_OWN, CONFIG_NULL] {
        set_modes(mode, mode);
        let (real_this, port_this) = (clone_type(template, Seeds::Live), clone_type(template, Seeds::Live));
        for this in [real_this, port_this] {
            set_string(this + 0x10, b"subtype");
            set_vector(this + 0x1c, &[1, 2, 3]);
            set_string(this + 0xf4, b"Existing");
            write_word(this + 0xec, 0);
        }
        let label = format!("mode={mode}");

        let args = GetterArgs { section: section.as_ptr() as u32, key: key.as_ptr() as u32, config: 0, log_error: true };
        let (int_found, string_found, array_found) = run_getters(&mut failures, &format!("{label} getters"), real_this, port_this, &args);
        if int_found || string_found || array_found {
            fail(&mut failures, format!("{label}: a getter reported a hit without a config"));
        }

        let holder = leak_holder(&c_string("Global"));
        compare(&mut failures, &format!("{label} loadCharacteristics"), real_config::load_characteristics(real_this, holder), unsafe { LOAD_CHARACTERISTICS.hooked()(port_this as *const u32, holder as *const i8, 1) } as usize & 0xff != 0);
        compare(&mut failures, &format!("{label} loadCharacteristics_noargs"), real_config::load_characteristics_noargs(real_this), unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) } & 0xff != 0);
        let (_real_prefix, real_prefix_address) = prefix_object(b"p_");
        let (_port_prefix, port_prefix_address) = prefix_object(b"p_");
        compare(&mut failures, &format!("{label} loadIcons"), real_resources::load_icons(real_this, real_prefix_address), unsafe { LOAD_ICONS.hooked()(port_this as *const u32, port_prefix_address as *const u32) } & 0xff != 0);
        compare(&mut failures, &format!("{label} loadIcons_noargs"), real_resources::load_icons_noargs(real_this), unsafe { LOAD_ICONS_NOARGS.hooked()(port_this as *const u32) } & 0xff != 0);
        compare(&mut failures, &format!("{label} loadSounds"), real_resources::load_sounds(real_this), unsafe { LOAD_SOUNDS.hooked()(port_this as *const u32) } & 0xff != 0);
        let (real_out, port_out) = (Box::leak(Box::new([0u32; 3])), Box::leak(Box::new([0u32; 3])));
        set_vector(real_out.as_ptr() as u32, &[5, 6]);
        set_vector(port_out.as_ptr() as u32, &[5, 6]);
        let (real_name, port_name) = (VanillaString::from_bytes(b"Walk"), VanillaString::from_bytes(b"Walk"));
        let real_bs = real_config::load_bs_functions(real_this, real_out.as_ptr() as u32, real_name.as_ptr() as u32);
        let port_bs = unsafe { LOAD_BSFUNCTIONS.hooked()(port_this as *const u32, port_out.as_ptr() as *const u32, port_name.as_ptr()) };
        compare(&mut failures, &format!("{label} loadBSFunctions"), real_bs, port_bs);
        compare(&mut failures, &format!("{label} loadBSFunctions vector"), decode_vector(real_out.as_ptr() as u32), decode_vector(port_out.as_ptr() as u32));
        compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));

        let (section_word, before) = (c_string("colorrep"), decode_state(port_this));
        let port_color_rep = unsafe { LOAD_COLOR_REP_INFO.hooked()(port_this as *const u32, section_word.as_ptr() as *const i8, std::ptr::null()) };
        compare(&mut failures, &format!("{label} port loadColorRepInfo"), port_color_rep & 0xff, 0);
        compare_states(&mut failures, &format!("{label} port loadColorRepInfo state"), &before, &decode_state(port_this));
    }
    set_modes(CONFIG_OWN, CONFIG_OWN);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_PALETTE_PUSH_GROWTH`: `loadColorRepInfo` appends each palette id with an inline store while the vector has
/// room and vanilla's `_Insert_n` (which always reallocates) once it is full; the port appends with `push_word`. No live type has a `pal` list, so the live battery never pushes an id, and the two growth
/// policies are compared here directly, element by element and capacity by capacity.
pub(crate) fn run_bfentitytype_palette_push_growth_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_PALETTE_PUSH_GROWTH";
    let mut failures: Vec<String> = Vec::new();
    let insert_n = unsafe { WORD_INSERT_N.vanilla() };

    let (real_header, port_header) = (Box::leak(Box::new([0u32; 3])).as_ptr() as u32, Box::leak(Box::new([0u32; 3])).as_ptr() as u32);
    for index in 0..40u32 {
        let value = 0x0100 + index;
        let (end, cap_end) = (get_from_memory::<u32>(real_header + 4), get_from_memory::<u32>(real_header + 8));
        if end == cap_end {
            unsafe { insert_n(real_header as *const std::ffi::c_void, end as *const u32, &value, 1) };
        } else {
            write_word(end, value);
            write_word(real_header + 4, end + 4);
        }
        crate::vanilla_vector::push_word(port_header, value, |begin, capacity_bytes| unsafe { DEALLOCATE_N_4.original()(begin as *const u32, (capacity_bytes >> 2) as i32) });
        compare(&mut failures, &format!("after push {index}"), decode_vector(real_header), decode_vector(port_header));
    }
    free_vector(real_header);
    free_vector(port_header);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_CONFIG_GETTERS_SYNTHETIC`: pins `getInt`/`getString`/`getArray` against real vanilla over synthetic
/// configs for missing keys/sections, empty lists, `0`-leading lists (single `0` and multi-element `0, 5, 9`), non-zero
/// lists with interior `0`, explicit config overrides, and `null` own configs across both `log_error` values.
pub(crate) fn run_bfentitytype_config_getters_synthetic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_CONFIG_GETTERS_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();
    set_modes(CONFIG_OWN, CONFIG_OWN);

    let own_synth = SyntheticConfig::new(
        "[Test]\r\n\
         strKey = own_value\r\n\
         intKey = 42\r\n\
         nonZeroArr = 10\r\n\
         nonZeroArr = 0\r\n\
         nonZeroArr = 20\r\n\
         zeroOnlyArr = 0\r\n\
         zeroLeadingArr = 0\r\n\
         zeroLeadingArr = 5\r\n\
         zeroLeadingArr = 9\r\n",
    );
    let explicit_synth = SyntheticConfig::new(
        "[Test]\r\n\
         strKey = explicit_value\r\n\
         intKey = 99\r\n\
         nonZeroArr = 77\r\n\
         nonZeroArr = 88\r\n\
         zeroLeadingArr = 0\r\n\
         zeroLeadingArr = 1\r\n",
    );

    let (Some(own_words), Some(explicit_words)) = (own_synth.parse_into_fresh_config(), explicit_synth.parse_into_fresh_config()) else {
        fail(&mut failures, "failed to parse synthetic configs".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let template = FakeObject::<class::AnyEntityType>::new().leak();
    let (real_own, port_own) = (clone_type(template, Seeds::Live), clone_type(template, Seeds::Live));
    for this in [real_own, port_own] {
        for (i, word) in own_words.into_iter().enumerate() {
            write_word(this + 0x80 + i as u32 * 4, word);
        }
    }
    let (real_null, port_null) = (clone_type(template, Seeds::Live), clone_type(template, Seeds::Live));
    let explicit_ptr = Box::leak(Box::new(explicit_words)).as_ptr() as u32;

    let sec_test = c_string("Test");
    let sec_missing = c_string("NoSuchSection");
    let key_str = c_string("strKey");
    let key_int = c_string("intKey");
    let key_missing = c_string("missingKey");
    let key_nonzero = c_string("nonZeroArr");
    let key_zero_only = c_string("zeroOnlyArr");
    let key_zero_leading = c_string("zeroLeadingArr");

    // 1. Broad real-vs-port comparison across all keys, both log_error values, own/explicit/null configs.
    let probes: &[(&str, &[u8], &[u8])] = &[
        ("present str", &sec_test, &key_str),
        ("present int", &sec_test, &key_int),
        ("missing key", &sec_test, &key_missing),
        ("missing section", &sec_missing, &key_str),
        ("nonzero arr", &sec_test, &key_nonzero),
        ("zero-only arr", &sec_test, &key_zero_only),
        ("zero-leading arr", &sec_test, &key_zero_leading),
    ];
    for &(name, section, key) in probes {
        for log_error in [false, true] {
            let own_args = GetterArgs { section: section.as_ptr() as u32, key: key.as_ptr() as u32, config: 0, log_error };
            run_getters(&mut failures, &format!("own {name} log={log_error}"), real_own, port_own, &own_args);
            let exp_args = GetterArgs { config: explicit_ptr, ..own_args };
            run_getters(&mut failures, &format!("own+explicit {name} log={log_error}"), real_own, port_own, &exp_args);
            run_getters(&mut failures, &format!("null+explicit {name} log={log_error}"), real_null, port_null, &exp_args);
        }
    }

    // 2. Pin specific contracts directly on the port (real parity already verified above).
    let assert_array_case = |failures: &mut Vec<String>, label: &str, this: u32, section: &[u8], key: &[u8], config: u32, log_error: bool, expected_ret: bool, expected_elems: &[u32], expected_calls: u32| {
        let header = Box::leak(Box::new([0u32; 3]));
        set_vector(header.as_ptr() as u32, &[7, 8, 9]);
        take_get_class_calls();
        let ret = unsafe {
            GET_ARRAY.hooked()(this as *const u32, section.as_ptr() as *const i8, key.as_ptr() as *const i8, header.as_ptr() as *const i32, config as *const u32, log_error)
        };
        let calls = take_get_class_calls();
        compare(failures, &format!("{label} ret"), ret, expected_ret);
        compare(failures, &format!("{label} elements"), decode_vector(header.as_ptr() as u32).0.as_slice(), expected_elems);
        compare(failures, &format!("{label} getClass calls"), calls, expected_calls);
        free_vector(header.as_ptr() as u32);
    };

    for log_error in [false, true] {
        // Empty list (missing key) with a config: returns true, leaves out untouched, calls getClass once.
        assert_array_case(&mut failures, &format!("pin empty list log={log_error}"), port_own, &sec_test, &key_missing, 0, log_error, true, &[7, 8, 9], 1);
        // Single-zero list: returns true, leaves out untouched, calls getClass once.
        assert_array_case(&mut failures, &format!("pin zero-only list log={log_error}"), port_own, &sec_test, &key_zero_only, 0, log_error, true, &[7, 8, 9], 1);
        // 0-leading multi-element list: first element 0 treated as empty -> returns true, leaves out untouched, calls getClass once.
        assert_array_case(&mut failures, &format!("pin zero-leading list log={log_error}"), port_own, &sec_test, &key_zero_leading, 0, log_error, true, &[7, 8, 9], 1);
        // Non-zero first element with interior 0: copies full list, returns true, 0 getClass calls.
        assert_array_case(&mut failures, &format!("pin nonzero+interior-zero list log={log_error}"), port_own, &sec_test, &key_nonzero, 0, log_error, true, &[10, 0, 20], 0);
        // Explicit config overrides own config.
        assert_array_case(&mut failures, &format!("pin explicit override arr log={log_error}"), port_own, &sec_test, &key_nonzero, explicit_ptr, log_error, true, &[77, 88], 0);
        // Null own config with no explicit config: returns false, leaves out untouched, 0 getClass calls.
        assert_array_case(&mut failures, &format!("pin null own config arr log={log_error}"), port_null, &sec_test, &key_nonzero, 0, log_error, false, &[7, 8, 9], 0);
        // Null own config with explicit config: reads from explicit config.
        assert_array_case(&mut failures, &format!("pin null+explicit arr log={log_error}"), port_null, &sec_test, &key_nonzero, explicit_ptr, log_error, true, &[77, 88], 0);
    }

    // Pin getString for own, explicit override, missing key, and null own config.
    let mut out_ptr = SENTINEL;
    take_get_class_calls();
    let ret_own = unsafe { GET_STRING.hooked()(port_own as *const u32, sec_test.as_ptr() as *const i8, key_str.as_ptr() as *const i8, &mut out_ptr as *mut u32 as *const i8, std::ptr::null(), false) };
    compare(&mut failures, "pin own getString ret", ret_own, true);
    compare(&mut failures, "pin own getString value", c_string_bytes(out_ptr).as_slice(), b"own_value");
    compare(&mut failures, "pin own getString getClass calls", take_get_class_calls(), 0);

    let mut out_ptr = SENTINEL;
    let ret_exp = unsafe {
        GET_STRING.hooked()(port_own as *const u32, sec_test.as_ptr() as *const i8, key_str.as_ptr() as *const i8, &mut out_ptr as *mut u32 as *const i8, explicit_ptr as *const u32, false)
    };
    compare(&mut failures, "pin explicit getString ret", ret_exp, true);
    compare(&mut failures, "pin explicit getString value", c_string_bytes(out_ptr).as_slice(), b"explicit_value");

    for log_error in [false, true] {
        let mut out_ptr = SENTINEL;
        take_get_class_calls();
        let ret_miss = unsafe {
            GET_STRING.hooked()(port_own as *const u32, sec_test.as_ptr() as *const i8, key_missing.as_ptr() as *const i8, &mut out_ptr as *mut u32 as *const i8, std::ptr::null(), log_error)
        };
        compare(&mut failures, &format!("pin missing getString log={log_error} ret"), ret_miss, false);
        compare(&mut failures, &format!("pin missing getString log={log_error} out untouched"), out_ptr, SENTINEL);
        compare(&mut failures, &format!("pin missing getString log={log_error} getClass calls"), take_get_class_calls(), 1);
    }

    let mut out_ptr = SENTINEL;
    take_get_class_calls();
    let ret_null = unsafe { GET_STRING.hooked()(port_null as *const u32, sec_test.as_ptr() as *const i8, key_str.as_ptr() as *const i8, &mut out_ptr as *mut u32 as *const i8, std::ptr::null(), true) };
    compare(&mut failures, "pin null own getString ret", ret_null, false);
    compare(&mut failures, "pin null own getString out untouched", out_ptr, SENTINEL);
    compare(&mut failures, "pin null own getString getClass calls", take_get_class_calls(), 0);

    let mut out_ptr = SENTINEL;
    let ret_null_exp = unsafe {
        GET_STRING.hooked()(port_null as *const u32, sec_test.as_ptr() as *const i8, key_str.as_ptr() as *const i8, &mut out_ptr as *mut u32 as *const i8, explicit_ptr as *const u32, false)
    };
    compare(&mut failures, "pin null+explicit getString ret", ret_null_exp, true);
    compare(&mut failures, "pin null+explicit getString value", c_string_bytes(out_ptr).as_slice(), b"explicit_value");

    drop(explicit_synth);
    drop(own_synth);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_LOADERS_SYNTHETIC`: runs every `BFEntityType` config/resource loader (`loadCharacteristics`,
/// `loadCharacteristics_noargs`, `loadIcons`, `loadIcons_noargs`, `loadSounds`, `loadBSFunctions`,
/// `loadColorRepInfo`, `loadUserData`) real against port over cloned types backed by synthetic configs covering:
/// - keys absent (empty/unrelated sections),
/// - keys present with wrong types (non-numeric strings where ints are expected, ints where strings/paths are expected),
/// - empty lists (present sections with empty/missing list entries),
/// - partial mixes of valid and missing keys.
pub(crate) fn run_bfentitytype_loaders_synthetic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOADERS_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();

    let world = globals().ztworldmgr();
    let mut donor = 0u32;
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let ty = get_from_memory::<u32>(slot);
        slot += 4;
        if ty != 0 && get_from_memory::<u32>(ty + 0x84) != 0 {
            donor = ty;
            break;
        }
    }
    if donor == 0 {
        fail(&mut failures, "no live BFEntityType loaded".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let cases: &[(&str, &str)] = &[
        (
            "keys absent",
            "[Unrelated]\r\n\
             dummy = 1\r\n",
        ),
        (
            "wrong types",
            "[Characteristics/Integers]\r\n\
             cDefaultSubtype = 12345\r\n\
             cAvailableAtStartup = notanint\r\n\
             cMoveable = abc\r\n\
             cUseNumbersInName = xyz\r\n\
             cHasShadowImages = nope\r\n\
             cUsesRealShadows = bad\r\n\
             cForceShadowBlack = err\r\n\
             cDrawsLate = text\r\n\
             cIconZoom = notanint\r\n\
             cExpansionID = nope\r\n\
             cHasUnderwaterSection = bad\r\n\
             cIsTransient = bad\r\n\
             cUsesPlacementCube = bad\r\n\
             cShow = bad\r\n\
             cHitThreshold = notanint\r\n\
             [1033]\r\n\
             cName = 999\r\n\
             cLongHelp = 888\r\n",
        ),
        (
            "empty lists",
            "[Characteristics/Integers]\r\n\
             [Icon]\r\n\
             [Sounds]\r\n\
             [BehaviorSet\\bIdle]\r\n\
             f =\r\n\
             [colorrep]\r\n\
             replace =\r\n\
             [1033]\r\n\
             cUsedThought =\r\n",
        ),
        (
            "partial valid mix",
            "[Characteristics/Integers]\r\n\
             cDefaultSubtype = sub\r\n\
             cAvailableAtStartup = 1\r\n\
             cMoveable = 0\r\n\
             cIconZoom = 42\r\n\
             cExpansionID = 2\r\n\
             cHitThreshold = 7\r\n\
             [sub/Icon]\r\n\
             Icon = fake_icon_a\r\n\
             Icon = fake_icon_b\r\n\
             [BehaviorSet\\bIdle]\r\n\
             f = fnAlpha\r\n\
             f = fnBeta\r\n\
             [default]\r\n\
             LCID = 1033\r\n\
             [1033]\r\n\
             cName = SynthEntity\r\n\
             cTheString = SynthDesc\r\n\
             cUsedThought = 1001\r\n",
        ),
    ];

    ANIMATIONS_MODE.store(CONFIG_OWN, Ordering::SeqCst);
    SOUNDS_MODE.store(CONFIG_OWN, Ordering::SeqCst);
    let sec_chars = c_string("Characteristics/Integers");
    let sec_missing = c_string("NoSuchSection/Integers");
    let sec_colorrep = c_string("colorrep");

    let mut runs = 0u32;
    for &(case_name, text) in cases {
        let synth = SyntheticConfig::new(text);
        let Some(config_words) = synth.parse_into_fresh_config() else {
            fail(&mut failures, format!("{case_name}: BFConfigFile::attempt failed"));
            continue;
        };
        let explicit_cfg = Box::leak(Box::new(config_words)).as_ptr() as u32;

        let make_pair = |seeds: Seeds| -> (u32, u32) {
            let (real_this, port_this) = (clone_type(donor, seeds), clone_type(donor, seeds));
            for this in [real_this, port_this] {
                for (i, w) in config_words.into_iter().enumerate() {
                    write_word(this + 0x80 + i as u32 * 4, w);
                }
            }
            (real_this, port_this)
        };

        for seeds in [Seeds::Live, Seeds::Flipped] {
            // 1. loadCharacteristics (present/missing sections)
            for (sec_label, sec) in [("chars", &sec_chars), ("missing", &sec_missing)] {
                let (real_this, port_this) = make_pair(seeds);
                let holder = sec.as_ptr() as u32;
                let holder_ptr = &holder as *const u32 as u32;
                take_get_class_calls();
                let real_ret = real_config::load_characteristics(real_this, holder_ptr);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_CHARACTERISTICS.hooked()(port_this as *const u32, holder_ptr as *const i8, 1) } as usize & 0xff != 0;
                let port_calls = take_get_class_calls();
                let label = format!("{case_name} {seeds:?} loadCharacteristics({sec_label})");
                compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
                compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                runs += 1;
            }

            // 2. loadCharacteristics_noargs
            {
                let (real_this, port_this) = make_pair(seeds);
                take_get_class_calls();
                let real_ret = real_config::load_characteristics_noargs(real_this);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) } & 0xff != 0;
                let port_calls = take_get_class_calls();
                let label = format!("{case_name} {seeds:?} loadCharacteristics_noargs");
                compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
                compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                runs += 1;
            }

            // 3. loadIcons (empty + "sub/") & loadIcons_noargs
            for (p_label, prefix_bytes) in [("empty", &b""[..]), ("sub/", &b"sub/"[..])] {
                let (real_this, port_this) = make_pair(seeds);
                let (_real_s, real_prefix) = prefix_object(prefix_bytes);
                let (_port_s, port_prefix) = prefix_object(prefix_bytes);
                take_get_class_calls();
                let real_ret = real_resources::load_icons(real_this, real_prefix);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_ICONS.hooked()(port_this as *const u32, port_prefix as *const u32) } & 0xff != 0;
                let port_calls = take_get_class_calls();
                let label = format!("{case_name} {seeds:?} loadIcons({p_label})");
                compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
                compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                runs += 1;
            }
            {
                let (real_this, port_this) = make_pair(seeds);
                take_get_class_calls();
                let real_ret = real_resources::load_icons_noargs(real_this);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_ICONS_NOARGS.hooked()(port_this as *const u32) } & 0xff != 0;
                let port_calls = take_get_class_calls();
                let label = format!("{case_name} {seeds:?} loadIcons_noargs");
                compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
                compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                runs += 1;
            }

            // 4. loadSounds
            {
                let (real_this, port_this) = make_pair(seeds);
                for this in [real_this, port_this] {
                    write_word(this + 0xec, 0);
                    set_string(this + 0xf4, b"");
                }
                take_get_class_calls();
                let real_ret = real_resources::load_sounds(real_this);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_SOUNDS.hooked()(port_this as *const u32) } & 0xff != 0;
                let port_calls = take_get_class_calls();
                let label = format!("{case_name} {seeds:?} loadSounds");
                compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
                compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                runs += 1;
            }

            // 5. loadBSFunctions (bIdle + bNoSuch)
            for (bs_label, bs_bytes) in [("bIdle", &b"bIdle"[..]), ("bNoSuch", &b"bNoSuch"[..])] {
                let (real_this, port_this) = make_pair(seeds);
                let real_out = Box::leak(Box::new([0u32; 3])).as_ptr() as u32;
                let port_out = Box::leak(Box::new([0u32; 3])).as_ptr() as u32;
                let real_bs = VanillaString::from_bytes(bs_bytes);
                let port_bs = VanillaString::from_bytes(bs_bytes);
                take_get_class_calls();
                let real_ret = real_config::load_bs_functions(real_this, real_out, real_bs.as_ptr() as u32);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_BSFUNCTIONS.hooked()(port_this as *const u32, port_out as *const u32, port_bs.as_ptr()) };
                let port_calls = take_get_class_calls();
                let label = format!("{case_name} {seeds:?} loadBSFunctions({bs_label})");
                compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
                let (real_vec, real_cap) = decode_vector(real_out);
                let (port_vec, port_cap) = decode_vector(port_out);
                let real_strs: Vec<Vec<u8>> = real_vec.into_iter().map(c_string_bytes).collect();
                let port_strs: Vec<Vec<u8>> = port_vec.into_iter().map(c_string_bytes).collect();
                compare(&mut failures, &format!("{label} entries"), real_strs, port_strs);
                compare(&mut failures, &format!("{label} cap"), real_cap, port_cap);
                compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                runs += 1;
            }

            // 6. loadColorRepInfo: vanilla crashes when `color` is missing (passes uninitialized stack `color_name`
            //    to `getInt("ncolors")`), so verify the port safely returns false and leaves state untouched.
            {
                let port_this = clone_type(donor, seeds);
                for (i, w) in config_words.into_iter().enumerate() {
                    write_word(port_this + 0x80 + i as u32 * 4, w);
                }
                let before = decode_state(port_this);
                let port_ret = unsafe {
                    LOAD_COLOR_REP_INFO.hooked()(port_this as *const u32, sec_colorrep.as_ptr() as *const i8, explicit_cfg as *const u32)
                } & 0xff != 0;
                let label = format!("{case_name} {seeds:?} loadColorRepInfo");
                compare(&mut failures, &format!("{label} ret"), false, port_ret);
                compare_states(&mut failures, &label, &before, &decode_state(port_this));
                runs += 1;
            }

            // 7. loadUserData (preallocate 0x14-byte block so vanilla and port compare all 5 words cleanly)
            {
                let flag = app_flag_address();
                let saved_flag = get_from_memory::<u8>(flag);
                let (real_this, port_this) = make_pair(seeds);
                for this in [real_this, port_this] {
                    let block = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
                    for word in 0..5 {
                        write_word(block + word * 4, 0x5e5e_5e00 + word);
                    }
                    write_word(this + 0x78, block);
                }
                save_to_memory::<u8>(flag, 0);
                take_get_class_calls();
                let real_ret = real_resources::load_user_data(real_this, explicit_cfg);
                let real_calls = take_get_class_calls();
                let real_flag = get_from_memory::<u8>(flag);
                save_to_memory::<u8>(flag, 0);
                let port_ret = unsafe { LOAD_USER_DATA.hooked()(port_this as *const u32, explicit_cfg as *const i32) } & 0xff != 0;
                let port_calls = take_get_class_calls();
                let port_flag = get_from_memory::<u8>(flag);
                save_to_memory::<u8>(flag, saved_flag);
                let label = format!("{case_name} {seeds:?} loadUserData");
                compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
                compare(&mut failures, &format!("{label} ZTApp flag"), real_flag, port_flag);
                compare_states(&mut failures, &label, &decode_state(real_this), &decode_state(port_this));
                runs += 1;
            }
        }
    }

    write_battery_marker(failure_log, &format!("{test_name} coverage: cases={} runs={runs}", cases.len()));
    finish_test(test_name, failures, failure_log)
}
