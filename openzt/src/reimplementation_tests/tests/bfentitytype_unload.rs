//! Compares `BFEntityType`'s `unloadAnimations`, `unloadSounds`, `loadAnimations`, `getAnimationsAIFile`, `isClass` and
//! `isCastClass` (production files `openzt/src/bfentitytype/{orchestration,resources,leaves}.rs`) against vanilla. The
//! "real" pole runs the pre-detour body through `bfentitytype::live_support`, the "port" pole runs the address through
//! `.hooked()`.
//!
//! - `BFENTITYTYPE_UNLOAD_TABLES`: types built by vanilla's own constructor, with animation and sound tables of 0, 1, 2
//!   and 5 entries (a null sound in the middle of the larger ones). Each sound is a fake whose unload and deleting
//!   destructor slots log themselves, so the order and the flag are compared; the tables must end empty with their
//!   nodes back on vanilla's freelist and every size class's freelist must grow identically. Animation values are
//!   never dereferenced.
//! - `BFENTITYTYPE_CLASS_SLOTS`: `isClass` (equal, differing in length, differing in content, empty), `isCastClass`
//!   (identity, not content) and `getAnimationsAIFile` (null until the config's tree handle is set) over a fake type
//!   whose `getClass` answers a string object; plus the port's answer for a null class object.
//! - `BFENTITYTYPE_LOAD_ANIMATIONS_LIVE`: the base `loadAnimations` over scratch clones of live types that have an
//!   animations config. Each pole gets its own empty animation table; the return and the table contents are compared.
//!   Clones and their table nodes are never freed.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use openzt_detour::generated::bfentitytype::{GET_ANIMATIONS_AIFILE, IS_CAST_CLASS, IS_CLASS, LOAD_ANIMATIONS, UNLOAD_ANIMATIONS, UNLOAD_SOUNDS};

use super::bfentity::{pool_lengths, warm_pool};
use crate::bfentitytype::live_support::{real, real_lifecycle, real_orchestration, real_resources};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{function_at, get_from_memory, save_to_memory};
use crate::vanilla_string::VanillaString;

const TYPE_WORDS: usize = 0x40;
const VTABLE_WORDS: usize = 0x50;
const MAX_FAILURES: usize = 40;
const BASE_VTABLE: u32 = 0x0062_e28c;
const ANIM_TABLE: u32 = 0xd0;
const SOUND_TABLE: u32 = 0xe8;
const CONFIG_TREE: u32 = 0x84;
const MAX_LIVE_TYPES: usize = 60;
/// Vanilla's `insert(hint, pair)` for a `map<const char*, T>` (`0x40c985`), thiscall, `RET 0xc`.
const C_STRING_MAP_INSERT_ADDRESS: u32 = 0x0040_c985;

/// What the fake sounds and the fake class slot log: `(event, serial)`.
static CALLS: Mutex<Vec<(&'static str, u32)>> = Mutex::new(Vec::new());
static FAKE_CLASS: AtomicU32 = AtomicU32::new(0);

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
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

fn expect<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, actual: T, expected: T) {
    if actual != expected {
        fail(failures, format!("{label}: expected={expected:?} actual={actual:?}"));
    }
}

fn fn_address<F: Copy>(f: F) -> u32 {
    assert_eq!(std::mem::size_of::<F>(), 4);
    unsafe { std::mem::transmute_copy::<F, u32>(&f) }
}

fn log(event: &'static str, serial: u32) {
    CALLS.lock().unwrap().push((event, serial));
}

fn take_calls() -> Vec<(&'static str, u32)> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

fn c_string(text: &str) -> &'static [u8] {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    Box::leak(bytes.into_boxed_slice())
}

extern "thiscall" fn fake_sound_unload(this: u32) {
    log("unload", word(this + 4));
}

extern "thiscall" fn fake_sound_delete(this: u32, flags: u32) -> u32 {
    log("delete", word(this + 4));
    log("delete flags", flags & 0xff);
    this
}

fn fake_sound_vtable() -> u32 {
    static VTABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *VTABLE.get_or_init(|| {
        let mut slots = vec![0u32; 0x20];
        slots[0] = fn_address(fake_sound_delete as extern "thiscall" fn(u32, u32) -> u32);
        slots[0x10 / 4] = fn_address(fake_sound_unload as extern "thiscall" fn(u32));
        leak_words(slots)
    })
}

fn fake_sound(serial: u32) -> u32 {
    leak_words(vec![fake_sound_vtable(), serial])
}

/// A type built by vanilla's constructor in leaked memory, with empty tables.
fn constructed_type(tag: &str) -> u32 {
    let this = leak_words(vec![0xa5a5_a5a5; TYPE_WORDS]);
    let (type_string, subtype_string) = (VanillaString::new(tag), VanillaString::new("sub"));
    let path = c_string("");
    real_lifecycle::constructor(this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
    this
}

/// Inserts `count` ascending keys into the `map<const char*, T>` at `table` through vanilla's insert, with
/// `value_of(index)` as each value.
fn fill_table(table: u32, count: u32, value_of: impl Fn(u32) -> u32) {
    let insert: unsafe extern "thiscall" fn(u32, *mut u32, u32, *const [u32; 2]) = unsafe { function_at(C_STRING_MAP_INSERT_ADDRESS) };
    for index in 0..count {
        let key = c_string(&format!("key_{index:02}")).as_ptr() as u32;
        let pair = [key, value_of(index)];
        let mut inserted = 0u32;
        unsafe { insert(table, &mut inserted, word(table), &pair) };
    }
}

/// `(size, root, head is its own leftmost, head is its own rightmost)`.
fn tree_shape(table: u32) -> (u32, u32, bool, bool) {
    let head = word(table);
    (word(table + 4), word(head + 4), word(head + 8) == head, word(head + 0xc) == head)
}

fn freelist_growth(before: &[u32], after: &[u32]) -> Vec<u32> {
    after.iter().zip(before).map(|(a, b)| a.wrapping_sub(*b)).collect()
}

fn run_unload(failures: &mut Vec<String>, sounds: bool) {
    let kind = if sounds { "sounds" } else { "animations" };
    let table_offset = if sounds { SOUND_TABLE } else { ANIM_TABLE };
    warm_pool();
    for count in [0u32, 1, 2, 5] {
        for null_in_middle in [false, true] {
            if null_in_middle && count < 3 {
                continue;
            }
            let label = format!("{kind} count={count} null_in_middle={null_in_middle}");
            let (real_this, port_this) = (constructed_type("openzt_unload"), constructed_type("openzt_unload"));
            for this in [real_this, port_this] {
                fill_table(this + table_offset, count, |index| {
                    if sounds {
                        if null_in_middle && index == count / 2 {
                            0
                        } else {
                            fake_sound(index + 1)
                        }
                    } else {
                        0xdead_0000 + index
                    }
                });
                expect(failures, &format!("{label} filled size"), word(this + table_offset + 4), count);
            }

            take_calls();
            let before = pool_lengths();
            if sounds {
                real_orchestration::unload_sounds(real_this);
            } else {
                real_orchestration::unload_animations(real_this);
            }
            let real_calls = take_calls();
            let middle = pool_lengths();
            unsafe {
                if sounds {
                    UNLOAD_SOUNDS.hooked()(port_this as *const u32);
                } else {
                    UNLOAD_ANIMATIONS.hooked()(port_this as *const u32);
                }
            }
            let port_calls = take_calls();
            let after = pool_lengths();

            compare(failures, &format!("{label} calls"), real_calls.clone(), port_calls);
            compare(failures, &format!("{label} freelist growth"), freelist_growth(&before, &middle), freelist_growth(&middle, &after));
            for (pole, this) in [("real", real_this), ("port", port_this)] {
                expect(failures, &format!("{label} {pole} tree"), tree_shape(this + table_offset), (0, 0, true, true));
            }
            if sounds {
                let expected: Vec<(&'static str, u32)> = (0..count)
                    .filter(|index| !(null_in_middle && *index == count / 2))
                    .flat_map(|index| [("unload", index + 1), ("delete", index + 1), ("delete flags", 1)])
                    .collect();
                expect(failures, &format!("{label} call order"), real_calls, expected);
            } else if !real_calls.is_empty() {
                fail(failures, format!("{label}: animation values were called through: {real_calls:?}"));
            }
            let nodes: u32 = freelist_growth(&before, &middle).iter().sum();
            expect(failures, &format!("{label} nodes returned"), nodes, count);

            // A second unload of the now-empty table is a no-op for both poles.
            take_calls();
            let before = pool_lengths();
            unsafe {
                if sounds {
                    UNLOAD_SOUNDS.hooked()(port_this as *const u32);
                } else {
                    UNLOAD_ANIMATIONS.hooked()(port_this as *const u32);
                }
            }
            expect(failures, &format!("{label} repeat unload frees nothing"), freelist_growth(&before, &pool_lengths()).iter().sum::<u32>(), 0);
            expect(failures, &format!("{label} repeat unload calls"), take_calls(), Vec::new());

            for this in [real_this, port_this] {
                real_lifecycle::destructor(this);
            }
        }
    }
}

pub(crate) fn run_bfentitytype_unload_tables_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_UNLOAD_TABLES";
    let mut failures: Vec<String> = Vec::new();
    run_unload(&mut failures, false);
    run_unload(&mut failures, true);
    finish_test(test_name, failures, failure_log)
}

extern "thiscall" fn fake_get_class(_this: u32) -> u32 {
    FAKE_CLASS.load(Ordering::SeqCst)
}

fn string_object(text: &str) -> u32 {
    Box::leak(Box::new(VanillaString::new(text).release())).as_ptr() as u32
}

/// A fake type whose `getClass` answers `FAKE_CLASS`.
fn class_type(config_tree: u32) -> u32 {
    let mut words = vec![0u32; TYPE_WORDS];
    words[CONFIG_TREE as usize / 4] = config_tree;
    let this = leak_words(words);
    let mut slots: Vec<u32> = (0..VTABLE_WORDS as u32).map(|i| word(BASE_VTABLE + i * 4)).collect();
    slots[0x14 / 4] = fn_address(fake_get_class as extern "thiscall" fn(u32) -> u32);
    write_word(this, leak_words(slots));
    this
}

pub(crate) fn run_bfentitytype_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();

    let class_text = "animals";
    let class_object = string_object(class_text);
    FAKE_CLASS.store(class_object, Ordering::SeqCst);
    let this = class_type(0);
    let names = [class_text, "animal", "animalz", "Animals", "", "animals ", "a"];
    for name in names {
        let object = string_object(name);
        let label = format!("isClass({name:?})");
        let real_answer = real::is_class(this, object);
        compare(&mut failures, &label, real_answer, unsafe { IS_CLASS.hooked()(this as *const u32, object as *const i8) } == 1);
        expect(&mut failures, &format!("{label} expected"), real_answer, name == class_text);
        let clean = unsafe { IS_CLASS.hooked()(this as *const u32, object as *const i8) };
        expect(&mut failures, &format!("{label} return is exactly 0 or 1"), clean <= 1, true);
    }
    // An empty class never equals a non-empty name, and equals an empty one.
    let empty_class = string_object("");
    FAKE_CLASS.store(empty_class, Ordering::SeqCst);
    for name in ["", "x"] {
        let object = string_object(name);
        compare(&mut failures, &format!("empty class isClass({name:?})"), real::is_class(this, object), unsafe { IS_CLASS.hooked()(this as *const u32, object as *const i8) } & 0xff != 0);
    }

    // `isCastClass` compares the class object's identity, not its content.
    FAKE_CLASS.store(class_object, Ordering::SeqCst);
    let same_content = string_object(class_text);
    for (label, candidate) in [("same object", class_object), ("same content, other object", same_content), ("null", 0), ("garbage", 0x1234_5678)] {
        let real_answer = real::is_cast_class(this, candidate);
        compare(&mut failures, &format!("isCastClass({label})"), real_answer, unsafe { IS_CAST_CLASS.hooked()(this as *const u32, candidate as *const i8) });
        expect(&mut failures, &format!("isCastClass({label}) expected"), real_answer, candidate == class_object);
    }

    // The port answers `false` for a type whose class object is null, where vanilla dereferences it.
    FAKE_CLASS.store(0, Ordering::SeqCst);
    let object = string_object("");
    expect(&mut failures, "null class isClass", unsafe { IS_CLASS.hooked()(this as *const u32, object as *const i8) } & 0xff, 0);
    expect(&mut failures, "null class isCastClass(null)", unsafe { IS_CAST_CLASS.hooked()(this as *const u32, std::ptr::null()) }, true);

    // `getAnimationsAIFile`: the type's own config until its tree handle is null.
    for tree in [0u32, 0x1000, 0xffff_ffff] {
        let typed = class_type(tree);
        let (real_answer, port_answer) = (real::get_animations_ai_file(typed), unsafe { GET_ANIMATIONS_AIFILE.hooked()(typed as *const u32) } as u32);
        compare(&mut failures, &format!("getAnimationsAIFile(tree={tree:#x})"), real_answer, port_answer);
        expect(&mut failures, &format!("getAnimationsAIFile(tree={tree:#x}) expected"), real_answer, if tree == 0 { 0 } else { typed + 0x80 });
    }
    finish_test(test_name, failures, failure_log)
}

/// An empty `map` header: a fresh head node (a copy of `source`'s with no root and itself as both ends), count `0`.
fn fresh_table(source: u32) -> [u32; 3] {
    let head = word(source);
    let node = leak_words((0..6).map(|i| word(head + i * 4)).collect());
    write_word(node + 4, 0);
    write_word(node + 8, node);
    write_word(node + 0xc, node);
    [node, 0, word(source + 8)]
}

fn clone_type(live: u32) -> u32 {
    let this = leak_words((0..TYPE_WORDS as u32).map(|i| word(live + i * 4)).collect());
    for (index, value) in fresh_table(live + ANIM_TABLE).into_iter().enumerate() {
        write_word(this + ANIM_TABLE + index as u32 * 4, value);
    }
    this
}

/// The `(key, value)` pairs of a `map<const char*, T>` in order.
fn dump_table(table: u32) -> Vec<(u32, u32)> {
    fn visit(node: u32, out: &mut Vec<(u32, u32)>) {
        if node == 0 {
            return;
        }
        visit(word(node + 8), out);
        out.push((word(node + 0x10), word(node + 0x14)));
        visit(word(node + 0xc), out);
    }
    let mut pairs = Vec::new();
    visit(word(word(table) + 4), &mut pairs);
    pairs
}

fn live_types_with_animations() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = word(slot);
        slot += 4;
        if entity_type != 0 && word(entity_type + CONFIG_TREE) != 0 {
            types.push(entity_type);
        }
    }
    types
}

pub(crate) fn run_bfentitytype_load_animations_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOAD_ANIMATIONS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut runs, mut loaded, mut entries) = (0u32, 0u32, 0u32);
    for live in live_types_with_animations().into_iter().take(MAX_LIVE_TYPES) {
        let (real_this, port_this) = (clone_type(live), clone_type(live));
        let label = format!("type {live:#x}");
        let real_result = real_resources::load_animations(real_this);
        let port_result = unsafe { LOAD_ANIMATIONS.hooked()(port_this as *const u32) };
        runs += 1;
        compare(&mut failures, &format!("{label} result"), real_result, port_result);
        let (real_table, port_table) = (dump_table(real_this + ANIM_TABLE), dump_table(port_this + ANIM_TABLE));
        compare(&mut failures, &format!("{label} table"), real_table.clone(), port_table);
        compare(&mut failures, &format!("{label} table size"), word(real_this + ANIM_TABLE + 4), word(port_this + ANIM_TABLE + 4));
        loaded += real_result as u32;
        entries += real_table.len() as u32;
        for offset in (0..TYPE_WORDS as u32 * 4).step_by(4) {
            if (ANIM_TABLE..ANIM_TABLE + 12).contains(&offset) {
                continue;
            }
            compare(&mut failures, &format!("{label} +{offset:#x}"), word(real_this + offset), word(port_this + offset));
        }
    }
    if runs == 0 || loaded == 0 {
        fail(&mut failures, format!("vacuous run: runs={runs} loaded={loaded}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs} loaded={loaded} entries={entries}"));
    finish_test(test_name, failures, failure_log)
}

// ------------ Full cycle ------------ //

const ANIM_SECTION: u32 = 0xdc;
const ENTITY_SERIAL_RVA: u32 = 0x0023_8738;
const ENTITY_TYPE_OFFSET: u32 = 0x128;
const VTABLE_GET_NAME_ID: u32 = 0x20;
/// Byte ranges `[start, end)` of a `BFEntity` holding heap pointers that legitimately differ between the poles.
const ENTITY_HEAP_RANGES: [(usize, usize); 5] = [(0x20, 0x3c), (0x48, 0x60), (0x74, 0xec), (0x108, 0x114), (0x128, 0x12c)];

extern "thiscall" fn fake_zero_name_id(_this: u32) -> i32 {
    0
}

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn bytes_of(address: u32) -> Vec<u8> {
    crate::vanilla_string::c_string_bytes(address)
}

/// A type whose `getNameID` answers `0`, so `loadData` never takes its user-type branch on a leftover register.
fn cycle_vtable() -> u32 {
    static VTABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *VTABLE.get_or_init(|| {
        let mut slots: Vec<u32> = (0..VTABLE_WORDS as u32).map(|i| word(BASE_VTABLE + i * 4)).collect();
        slots[VTABLE_GET_NAME_ID as usize / 4] = fn_address(fake_zero_name_id as extern "thiscall" fn(u32) -> i32);
        leak_words(slots)
    })
}

/// Per-word mask of the bytes `BFEntity::BFEntity` writes, for comparing entities built from allocator garbage.
fn entity_written_masks() -> Vec<u32> {
    let build = |fill: u32| {
        let buffer = leak_words(vec![fill; crate::bfentity::BFENTITY_SIZE / 4]);
        unsafe { openzt_detour::generated::bfentity::CONSTRUCTOR.hooked()(buffer as *const u32, 0x1234_5678) };
        buffer
    };
    let (zeros, ones) = (build(0), build(u32::MAX));
    (0..crate::bfentity::BFENTITY_SIZE as u32)
        .step_by(4)
        .map(|offset| {
            let (zero_word, ones_word) = (word(zeros + offset), word(ones + offset));
            (0..4).fold(0u32, |mask, byte| {
                let shift = byte * 8;
                let untouched = (zero_word >> shift) & 0xff == 0x00 && (ones_word >> shift) & 0xff == 0xff;
                if untouched { mask } else { mask | 0xff << shift }
            })
        })
        .collect()
}

fn entity_snapshot(entity: u32, masks: &[u32]) -> Vec<u32> {
    (0..crate::bfentity::BFENTITY_SIZE)
        .step_by(4)
        .map(|offset| {
            let value = word(entity + offset as u32) & masks[offset / 4];
            if ENTITY_HEAP_RANGES.iter().any(|&(start, end)| offset >= start && offset < end) {
                (value >= 0x10000) as u32
            } else {
                value
            }
        })
        .collect()
}

/// An animation the live zoo has already loaded: `(section, key, path)` from the first live type with a populated table.
fn live_animation() -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    live_types_with_animations().into_iter().find_map(|live| {
        let (key, value) = dump_table(live + ANIM_TABLE).into_iter().find(|&(key, value)| key != 0 && value != 0 && bytes_of(value).ends_with(b".ani"))?;
        let section = crate::vanilla_string::object_bytes(live + ANIM_SECTION);
        (!section.is_empty()).then(|| (section, bytes_of(key), bytes_of(value)))
    })
}

struct CycleReport {
    facts: Vec<(String, String)>,
    pool_change: Vec<i64>,
}

fn fact(report: &mut CycleReport, name: &str, value: impl std::fmt::Debug) {
    report.facts.push((name.to_string(), format!("{value:?}")));
}

fn run_cycle(pole: usize, config_text: &str, animation_key: &[u8], masks: &[u32]) -> CycleReport {
    use openzt_detour::generated::bfentitytype::{CONSTRUCTOR, CREATE, DESTRUCTOR_0, FIND_ANIM, LOAD_DATA, UNLOAD_DATA};
    let mut report = CycleReport { facts: Vec::new(), pool_change: Vec::new() };
    let before = pool_lengths();
    let this = leak_words(vec![0xa5a5_a5a5; TYPE_WORDS]);
    let (type_string, subtype_string) = (VanillaString::new("openzt_cycle"), VanillaString::new("sub"));
    let empty_path = c_string("");
    if pole == 0 {
        real_lifecycle::constructor(this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, empty_path.as_ptr() as u32);
    } else {
        unsafe { CONSTRUCTOR.hooked()(this as *const u32, type_string.as_ptr(), subtype_string.as_ptr(), empty_path.as_ptr() as *const i8) };
    }
    write_word(this, cycle_vtable());
    let loaded = unsafe { openzt_detour::generated::bfconfigfile::ATTEMPT_1.original()((this + 0x80) as *const u32, config_text.as_ptr() as *const i8, config_text.len() as u32) };
    fact(&mut report, "config attempt", loaded);

    let load = if pole == 0 { real_orchestration::load_data(this) } else { unsafe { LOAD_DATA.hooked()(this as *const u32) } };
    fact(&mut report, "loadData result", load & 0xff);
    fact(&mut report, "icon zoom", word(this + 0x50));
    fact(&mut report, "hit threshold", word(this + 0x70));
    fact(&mut report, "default subtype", crate::vanilla_string::object_bytes(this + 0x10));
    fact(&mut report, "anim section after load", crate::vanilla_string::object_bytes(this + ANIM_SECTION));
    fact(&mut report, "sound section after load", crate::vanilla_string::object_bytes(this + 0xf4));
    fact(&mut report, "user data after load", word(this + 0x78) != 0);

    // The loaded section name is whatever `loadData` left; `findAnim` needs the live one.
    let section = String::from_utf8_lossy(&crate::vanilla_string::object_bytes(this + ANIM_SECTION)).into_owned();
    fact(&mut report, "section matches config", section.is_empty() || config_text.contains(&format!("[{section}]")));

    let name = {
        let mut bytes = animation_key.to_vec();
        bytes.push(0);
        bytes
    };
    for attempt in ["miss", "hit"] {
        let found = if pole == 0 { real_lookup_find_anim(this, &name) } else { (unsafe { FIND_ANIM.hooked()(this as *const u32, name.as_ptr() as *const i8) }) as u32 };
        fact(&mut report, &format!("findAnim {attempt} found"), found != 0);
    }
    let entries: Vec<(Vec<u8>, Vec<u8>)> = dump_table(this + ANIM_TABLE).into_iter().map(|(key, value)| (bytes_of(key), bytes_of(value))).collect();
    fact(&mut report, "animation table", entries);

    // Fake sounds so the unload below has something to free.
    fill_table(this + SOUND_TABLE, 3, |index| fake_sound(index + 1));
    take_calls();

    let counter = module_address(ENTITY_SERIAL_RVA);
    let (serial_before, flag) = (word(counter), true);
    let entity = if pole == 0 { real_orchestration::create(this, flag) } else { (unsafe { CREATE.hooked()(this as *const u32, flag) }) as u32 };
    fact(&mut report, "entity made", entity != 0);
    fact(&mut report, "serial delta", word(counter).wrapping_sub(serial_before));
    if entity != 0 {
        fact(&mut report, "entity type", word(entity + ENTITY_TYPE_OFFSET) == this);
        fact(&mut report, "entity words", entity_snapshot(entity, masks));
        unsafe { openzt_detour::generated::bfentity::DESTRUCTOR_1.hooked()(entity as *const u32, 1) };
    }

    if pole == 0 {
        real_orchestration::unload_data(this);
    } else {
        unsafe { UNLOAD_DATA.hooked()(this as *const u32) };
    }
    fact(&mut report, "sound calls", take_calls());
    fact(&mut report, "tables after unload", (tree_shape(this + ANIM_TABLE), tree_shape(this + SOUND_TABLE)));
    fact(&mut report, "user data after unload", word(this + 0x78));

    if pole == 0 {
        real_lifecycle::destructor(this);
    } else {
        unsafe { DESTRUCTOR_0.hooked()(this as *const u32) };
    }
    report.pool_change = before.iter().zip(pool_lengths()).map(|(b, a)| a as i64 - *b as i64).collect();
    report
}

fn real_lookup_find_anim(this: u32, name: &[u8]) -> u32 {
    crate::bfentitytype::live_support::real_lookup::find_anim(this, name.as_ptr() as u32)
}

/// `BFENTITYTYPE_FULL_CYCLE`: construct, config, `loadData`, `findAnim`, `create`, `unloadData` and destroy, one whole
/// cycle per pole, so every container the type owns goes back to the freelist it came from.
pub(crate) fn run_bfentitytype_full_cycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_FULL_CYCLE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let Some((section, key, path)) = live_animation() else {
        fail(&mut failures, "no live type with a loaded animation".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let config_text = format!(
        "[Global]\nDefaultSubtype=f\n[Characteristics/Integers]\ncIconZoom=3\ncHitThreshold=7\n[{}]\n{}={}\n",
        text(&section),
        text(&key),
        text(&path)
    );
    let masks = entity_written_masks();

    let mut reports = Vec::new();
    for pole in 0..2 {
        // Poles share the config interner, so each runs a whole cycle alone, after the other has been destroyed.
        reports.push(run_cycle(pole, &config_text, &key, &masks));
    }
    for (real_fact, port_fact) in reports[0].facts.iter().zip(&reports[1].facts) {
        if real_fact.0 == "entity words" && real_fact.1 != port_fact.1 {
            let parse = |text: &str| -> Vec<String> { text.trim_matches(|c| c == '[' || c == ']').split(", ").map(str::to_string).collect() };
            let (real_words, port_words) = (parse(&real_fact.1), parse(&port_fact.1));
            for (index, (r, p)) in real_words.iter().zip(&port_words).enumerate().filter(|(_, (r, p))| r != p) {
                fail(&mut failures, format!("entity word +{:#x}: real={r} port={p}", index * 4));
            }
            continue;
        }
        compare(&mut failures, &real_fact.0, &real_fact.1, &port_fact.1);
    }
    compare(&mut failures, "fact count", reports[0].facts.len(), reports[1].facts.len());
    compare(&mut failures, "pool freelist change of a whole cycle", reports[0].pool_change.clone(), reports[1].pool_change.clone());

    let port = &reports[1];
    let lookup = |name: &str| port.facts.iter().find(|(fact_name, _)| fact_name == name).map(|(_, value)| value.as_str()).unwrap_or("");
    expect(&mut failures, "config loaded", lookup("config attempt"), "true");
    expect(&mut failures, "icon zoom read from the config", lookup("icon zoom"), "3");
    expect(&mut failures, "hit threshold read from the config", lookup("hit threshold"), "7");
    expect(&mut failures, "entity made", lookup("entity made"), "true");
    expect(&mut failures, "serial delta", lookup("serial delta"), "1");
    expect(&mut failures, "user data freed", lookup("user data after unload"), "0");
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: section={:?} key={:?} loadData={} animSection={} hit={} table={} pool_change_sum={}",
            text(&section),
            text(&key),
            lookup("loadData result"),
            lookup("anim section after load"),
            lookup("findAnim hit found"),
            lookup("animation table"),
            port.pool_change.iter().sum::<i64>()
        ),
    );
    finish_test(test_name, failures, failure_log)
}

// ------------ Dead-member sweep ------------ //

/// `BFENTITYTYPE_DEAD_MEMBERS_LIVE`: over every live type, the members the port only constructs and destroys hold what
/// the "never used" reading says they do: the `+0x04` record vector is empty, the second config file (`+0x8c`) was never
/// loaded, and the `+0x44` vector holds only zeros (it is sized by `loadColorRepInfo` and never written).
pub(crate) fn run_bfentitytype_dead_members_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_DEAD_MEMBERS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let world = globals().ztworldmgr();
    let (mut types, mut aux_sized, mut aux_total, mut elements_capacity) = (0u32, 0u32, 0u32, 0u32);
    let mut nonempty: Vec<String> = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = word(slot);
        slot += 4;
        if entity_type == 0 {
            continue;
        }
        types += 1;
        let label = format!("type {entity_type:#x}");
        let (begin, end, cap) = (word(entity_type + 4), word(entity_type + 8), word(entity_type + 0xc));
        elements_capacity += (cap != begin) as u32;
        if begin != end {
            let class = {
                let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { crate::util::virtual_method(entity_type, 0x14) };
                let object = unsafe { get_class(entity_type) };
                String::from_utf8_lossy(&crate::vanilla_string::object_bytes(object)).into_owned()
            };
            let count = (end - begin) / 0x14;
            let first: Vec<String> = (0..5).map(|i| format!("{:#x}", word(begin + i * 4))).collect();
            let text = String::from_utf8_lossy(&crate::vanilla_string::object_bytes(begin + 8)).into_owned();
            nonempty.push(format!("{class} {:?}/{:?}: {count} record(s), first {first:?}, string {text:?}", String::from_utf8_lossy(&crate::vanilla_string::object_bytes(entity_type + 0x98)), String::from_utf8_lossy(&crate::vanilla_string::object_bytes(entity_type + 0xa4))));
        }

        let head = word(entity_type + 0x8c);
        let shape = (word(entity_type + 0x90), if head == 0 { 0 } else { word(head + 4) }, head != 0 && word(head + 8) == head && word(head + 0xc) == head);
        expect(&mut failures, &format!("{label} second config empty"), shape, (0, 0, true));

        let (aux_begin, aux_end) = (word(entity_type + 0x44), word(entity_type + 0x48));
        if aux_begin != aux_end {
            aux_sized += 1;
            for address in (aux_begin..aux_end).step_by(4) {
                aux_total += 1;
                if word(address) != 0 {
                    fail(&mut failures, format!("{label}: +0x44 element at {address:#x} is {:#x}, expected 0", word(address)));
                }
            }
        }
    }
    if types == 0 {
        fail(&mut failures, "no live entity types".to_string());
    }
    for line in nonempty.iter().take(30) {
        write_battery_marker(failure_log, &format!("{test_name} non-empty +0x04: {line}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} non-empty +0x04 vectors: {}", nonempty.len()));
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} aux_sized={aux_sized} aux_elements={aux_total} elements_with_capacity={elements_capacity}"));
    finish_test(test_name, failures, failure_log)
}
