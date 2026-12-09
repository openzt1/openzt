//! Compares `BFEntityType`'s constructor and destructors (production file `openzt/src/bfentitytype/lifecycle.rs`)
//! against vanilla over standalone `0x100`-byte fixtures. The "real" pole runs the pre-detour body through
//! `bfentitytype::live_support::real_lifecycle`, the "port" pole runs the address through `.hooked()`. The fixtures are
//! Rust memory that vanilla never frees; every string, vector, tree node and config node inside belongs to vanilla's
//! allocator and is returned by the destructor under test.
//!
//! - `BFENTITYTYPE_CONSTRUCTOR`: every byte of the object over three fill patterns and several name shapes. Heap pointers
//!   are compared by shape (a tree's head node is its own leftmost and rightmost node, with no root; a string is empty or
//!   holds the name with a NUL, with the same capacity); `+0x34`, the one dword vanilla leaves uninitialised, is `0` in
//!   the port.
//! - `BFENTITYTYPE_CONSTRUCTOR_LIVE`: the same through `setType`'s config path, with a missing file and with `shows.cfg`
//!   (which needs the live resource manager); the loaded case compares whole construct/destroy cycles one pole at a time,
//!   since the poles would share interned strings.
//! - `BFENTITYTYPE_DESTRUCTOR`: a type holding user data, icon names, palettes, replace-colour vectors, element records and
//!   two loaded config files is destroyed by each pole. The pool freelist lengths of the whole cycle are compared (every
//!   buffer must go back to the freelist it came from), and the head nodes of the animation table and of the type's own
//!   config must be the heads of their freelists afterwards.
//! - `BFENTITYTYPE_DELETING_DESTRUCTOR`: bit 0 of the flags decides whether the object is freed; the result is `this`.
//! - `BFENTITYTYPE_DERIVED_CHAIN`: the real `BFOverlayType`/`BFUnitType` constructors and destructors (the derived
//!   constructor writes its own vtable after the base one; `~BFUnitType` tail-jumps into the base destructor) run over the
//!   port's base constructor and destructor and leave every pool freelist as they found it.

use std::sync::atomic::{AtomicU32, Ordering};

use openzt_detour::generated::{
    bfconfigfile::ATTEMPT_1 as CONFIG_ATTEMPT_BUFFER,
    bfentitytype::{CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1},
    bfoverlaytype::{CONSTRUCTOR as OVERLAY_CONSTRUCTOR, DESTRUCTOR_0 as OVERLAY_DESTRUCTOR},
    bfunittype::{CONSTRUCTOR as UNIT_CONSTRUCTOR, DESTRUCTOR_0 as UNIT_DESTRUCTOR},
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};

use super::bfentity::{pool_buffer, pool_lengths, warm_pool};
use crate::bfentitytype::live_support::real_lifecycle as real;
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::{object_bytes, VanillaString};

const TYPE_WORDS: usize = 0x40;
const MAX_FAILURES: usize = 40;
const BASE_VTABLE_RVA: u32 = 0x0022_e28c;
const OVERLAY_VTABLE_RVA: u32 = 0x0022_e58c;
const UNIT_VTABLE_RVA: u32 = 0x0022_e4d8;
const MAP_FREELIST_RVA: u32 = 0x0023_8008;
const CONFIG_FREELIST_RVA: u32 = 0x0023_800c;
pub(super) const STRING_OFFSETS: [u32; 5] = [0x10, 0x98, 0xa4, 0xdc, 0xf4];
pub(super) const FILL_PATTERNS: [u32; 3] = [0xa5a5_a5a5, 0x0000_0000, 0xffff_ffff];
pub(super) const MISSING_CONFIG: &str = "openzt_lifecycle_test_missing.cfg";

static TAG: AtomicU32 = AtomicU32::new(0);

pub(super) fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn write_word(address: u32, value: u32) {
    save_to_memory::<u32>(address, value);
}

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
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

/// Whether `node` is on the freelist whose head is stored at `freelist_rva`.
fn freelist_contains(freelist_rva: u32, node: u32) -> bool {
    let mut current = word(module_address(freelist_rva));
    for _ in 0..1_000_000 {
        if current == 0 {
            return false;
        }
        if current == node {
            return true;
        }
        current = word(current);
    }
    false
}

fn next_tag() -> u32 {
    TAG.fetch_add(1, Ordering::SeqCst) + (std::process::id() << 8)
}

/// `0x100` bytes of Rust memory filled with `fill`, never freed by vanilla.
struct Fixture {
    words: Box<[u32; TYPE_WORDS]>,
}

impl Fixture {
    fn new(fill: u32) -> Self {
        Self { words: Box::new([fill; TYPE_WORDS]) }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }
}

/// A C string for `setType`'s config path argument.
pub(super) fn c_string(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// A string slot's `(bytes, capacity, terminated)`.
pub(super) fn string_state(slot: u32) -> (Vec<u8>, u32, bool) {
    let begin = word(slot);
    let end = word(slot + 4);
    let capacity = word(slot + 8).wrapping_sub(begin);
    let terminated = begin != 0 && end >= begin && get_from_memory::<u8>(end) == 0;
    (object_bytes(slot), capacity, terminated)
}

/// A tree header's `(size, root is null, head is both ends)`, through the head node the header points at.
pub(super) fn tree_shape(header: u32) -> (u32, bool, bool) {
    let head = word(header);
    (word(header + 4), word(head + 4) == 0, word(head + 8) == head && word(head + 0xc) == head)
}

/// Compares two constructed types and checks the port's own values. `empty_config` demands that `setType` loaded nothing.
fn compare_types(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32, fill: u32, empty_config: bool) {
    compare(failures, &format!("{label}: vtable"), word(real_this), word(port_this));
    expect(failures, &format!("{label}: base vtable"), word(port_this), module_address(BASE_VTABLE_RVA));

    // Plain data: the vector headers, the scalar block and the footprint block (the strings and trees are heap pointers).
    for range in [(0x04u32, 0x10u32), (0x1c, 0x34), (0x38, 0x80), (0xb0, 0xd0)] {
        for offset in (range.0..range.1).step_by(4) {
            compare(failures, &format!("{label}: word +{offset:#x}"), word(real_this + offset), word(port_this + offset));
        }
    }
    expect(failures, &format!("{label}: replace colour count"), word(port_this + 0x34), 0);
    expect(failures, &format!("{label}: vanilla leaves +0x34 as it found it"), word(real_this + 0x34), fill);

    for slot in STRING_OFFSETS {
        compare(failures, &format!("{label}: string +{slot:#x}"), string_state(real_this + slot), string_state(port_this + slot));
    }
    for config in [0x80u32, 0x8c] {
        compare(failures, &format!("{label}: config +{config:#x}"), tree_shape(real_this + config), tree_shape(port_this + config));
        if empty_config || config == 0x8c {
            expect(failures, &format!("{label}: config +{config:#x} empty"), tree_shape(port_this + config), (0, true, true));
        }
    }
    for table in [0xd0u32, 0xe8] {
        compare(failures, &format!("{label}: table +{table:#x}"), tree_shape(real_this + table), tree_shape(port_this + table));
        expect(failures, &format!("{label}: table +{table:#x} empty"), tree_shape(port_this + table), (0, true, true));
    }
}

fn construct_pair(failures: &mut Vec<String>, label: &str, fill: u32, type_name: &str, subtype: &str, config_path: &str, empty_config: bool) -> (Fixture, Fixture) {
    let (real_fixture, port_fixture) = (Fixture::new(fill), Fixture::new(fill));
    let (real_this, port_this) = (real_fixture.address(), port_fixture.address());
    let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
    let path = c_string(config_path);

    let real_ret = real::constructor(real_this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
    let port_ret = unsafe { CONSTRUCTOR.hooked()(port_this as *const u32, type_string.as_ptr(), subtype_string.as_ptr(), path.as_ptr() as *const i8) } as u32;
    expect(failures, &format!("{label}: real returns this"), real_ret, real_this);
    expect(failures, &format!("{label}: port returns this"), port_ret, port_this);

    compare_types(failures, label, real_this, port_this, fill, empty_config);
    expect(failures, &format!("{label}: type name"), object_bytes(port_this + 0x98), type_name.as_bytes().to_vec());
    expect(failures, &format!("{label}: subtype name"), object_bytes(port_this + 0xa4), subtype.as_bytes().to_vec());
    (real_fixture, port_fixture)
}

fn destroy_pair(failures: &mut Vec<String>, label: &str, real_fixture: &Fixture, port_fixture: &Fixture) {
    let before = pool_lengths();
    real::destructor(real_fixture.address());
    let after_real = pool_lengths();
    unsafe { DESTRUCTOR_0.hooked()(port_fixture.address() as *const u32) };
    let after_port = pool_lengths();
    let real_delta: Vec<i64> = before.iter().zip(&after_real).map(|(b, a)| *a as i64 - *b as i64).collect();
    let port_delta: Vec<i64> = after_real.iter().zip(&after_port).map(|(b, a)| *a as i64 - *b as i64).collect();
    compare(failures, &format!("{label}: pool freelist change of the destructor"), real_delta, port_delta);
}

pub(super) const NAME_CASES: [(&str, &str); 4] = [("", ""), ("elephant", "f"), ("a_type_name_longer_than_eight", "a_subtype_name_longer_than_eight"), ("", "only_subtype")];

pub(crate) fn run_bfentitytype_constructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_CONSTRUCTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let mut runs = 0u32;
    for fill in FILL_PATTERNS {
        for (type_name, subtype) in NAME_CASES {
            let label = format!("fill={fill:#x} type={type_name:?} subtype={subtype:?}");
            let (real_fixture, port_fixture) = construct_pair(&mut failures, &label, fill, type_name, subtype, "", true);
            destroy_pair(&mut failures, &label, &real_fixture, &port_fixture);
            runs += 1;
        }
    }
    if runs == 0 {
        fail(&mut failures, "vacuous run".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_bfentitytype_constructor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_CONSTRUCTOR_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    // A missing file loads nothing, so the two poles can coexist and be compared field by field.
    {
        let label = format!("config path {MISSING_CONFIG:?}");
        let (real_fixture, port_fixture) = construct_pair(&mut failures, &label, 0xa5a5_a5a5, "openzt_lifecycle", "x", MISSING_CONFIG, true);
        expect(&mut failures, &format!("{label}: missing file loads nothing"), word(port_fixture.address() + 0x84), 0);
        destroy_pair(&mut failures, &label, &real_fixture, &port_fixture);
    }

    // A loaded config shares its interned strings with any other copy, so whichever type is destroyed last also frees the
    // interner's nodes. Each pole therefore runs a whole cycle alone.
    let mut loaded_nodes = [0u32; 2];
    let mut deltas: Vec<Vec<i64>> = Vec::new();
    let (type_string, subtype_string) = (VanillaString::new("openzt_lifecycle"), VanillaString::new("x"));
    let path = c_string("shows.cfg");
    for pole in 0..2 {
        let fixture = Fixture::new(0xa5a5_a5a5);
        let this = fixture.address();
        let before = pool_lengths();
        if pole == 0 {
            real::constructor(this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
        } else {
            unsafe { CONSTRUCTOR.hooked()(this as *const u32, type_string.as_ptr(), subtype_string.as_ptr(), path.as_ptr() as *const i8) };
        }
        loaded_nodes[pole] = word(this + 0x84);
        expect(&mut failures, &format!("pole {pole}: type name"), object_bytes(this + 0x98), b"openzt_lifecycle".to_vec());
        expect(&mut failures, &format!("pole {pole}: second config untouched"), tree_shape(this + 0x8c), (0, true, true));
        if pole == 0 {
            real::destructor(this);
        } else {
            unsafe { DESTRUCTOR_0.hooked()(this as *const u32) };
        }
        let after = pool_lengths();
        deltas.push(before.iter().zip(&after).map(|(b, a)| *a as i64 - *b as i64).collect());
    }
    compare(&mut failures, "shows.cfg: config node count", loaded_nodes[0], loaded_nodes[1]);
    compare(&mut failures, "shows.cfg: pool freelist change of a whole cycle", deltas[0].clone(), deltas[1].clone());
    let loaded = loaded_nodes[1] != 0;
    write_battery_marker(failure_log, &format!("{test_name} coverage: shows_cfg_loaded={loaded} nodes={}", loaded_nodes[1]));
    finish_test(test_name, failures, failure_log)
}

/// A pool block with `words` zeroed words, as vanilla's vectors allocate them.
fn pool_block(bytes: u32) -> u32 {
    let block = pool_buffer(bytes);
    for offset in (0..bytes).step_by(4) {
        write_word(block + offset, 0x1111_1111);
    }
    block
}

fn set_vector(slot: u32, begin: u32, used: u32, capacity: u32) {
    write_word(slot, begin);
    write_word(slot + 4, begin + used);
    write_word(slot + 8, begin + capacity);
}

/// Fills the members a loaded type owns, so the destructor has something to free in every container.
unsafe fn populate(this: u32, tag: u32) -> bool {
    let user_data = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
    for index in 0..5 {
        write_word(user_data + index * 4, 0);
    }
    write_word(this + 0x78, user_data);

    set_vector(this + 0x1c, pool_block(12), 8, 12);
    set_vector(this + 0x38, pool_block(8), 8, 8);
    set_vector(this + 0x44, pool_block(8), 8, 8);

    let palettes = pool_block(24);
    for index in 0..2 {
        set_vector(palettes + index * 12, pool_block(8), 8, 8);
    }
    set_vector(this + 0x28, palettes, 24, 24);

    let elements = pool_block(40);
    for index in 0..2 {
        let element = elements + index * 0x14;
        write_word(element, index);
        write_word(element + 4, index);
        set_vector(element + 8, pool_block(8), 0, 8);
    }
    set_vector(this + 0x04, elements, 40, 40);

    let text = format!("[openzt_lc_{tag}_a]\nkey_{tag}=value_{tag}\nother=1\n[openzt_lc_{tag}_b]\nk=v\n");
    let mut all_loaded = true;
    for config in [0x80u32, 0x8c] {
        all_loaded &= unsafe { CONFIG_ATTEMPT_BUFFER.original()((this + config) as *const u32, text.as_ptr() as *const i8, text.len() as u32) };
    }
    all_loaded
}

pub(crate) fn run_bfentitytype_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_DESTRUCTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let mut cycles = 0u32;
    for (type_name, subtype) in [("elephant", "f"), ("", "")] {
        for populated in [false, true] {
            let label = format!("type={type_name:?} populated={populated}");
            let mut deltas: Vec<Vec<i64>> = Vec::new();
            let mut heads = Vec::new();
            for pole in 0..2 {
                let fixture = Fixture::new(0xa5a5_a5a5);
                let this = fixture.address();
                let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
                let path = c_string("");
                let before = pool_lengths();
                if pole == 0 {
                    real::constructor(this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
                } else {
                    unsafe { CONSTRUCTOR.hooked()(this as *const u32, type_string.as_ptr(), subtype_string.as_ptr(), path.as_ptr() as *const i8) };
                }
                if populated && !unsafe { populate(this, next_tag()) } {
                    fail(&mut failures, format!("{label}: config text did not parse"));
                }
                let anim_head = word(this + 0xd0);
                let config_head = word(this + 0x80);
                if pole == 0 {
                    real::destructor(this);
                } else {
                    unsafe { DESTRUCTOR_0.hooked()(this as *const u32) };
                }
                let after = pool_lengths();
                deltas.push(before.iter().zip(&after).map(|(b, a)| *a as i64 - *b as i64).collect());
                heads.push((freelist_contains(MAP_FREELIST_RVA, anim_head), freelist_contains(CONFIG_FREELIST_RVA, config_head)));
                expect(&mut failures, &format!("{label}: pole {pole} resets the vtable first"), word(this), module_address(BASE_VTABLE_RVA));
                expect(&mut failures, &format!("{label}: pole {pole} frees the user data block"), word(this + 0x78), 0);
            }
            compare(&mut failures, &format!("{label}: pool freelist change of a whole cycle"), deltas[0].clone(), deltas[1].clone());
            compare(&mut failures, &format!("{label}: head nodes are back on their freelists"), heads[0], heads[1]);
            expect(&mut failures, &format!("{label}: port returns its head nodes"), heads[1], (true, true));
            cycles += 1;
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: cycles={cycles}"));
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_bfentitytype_deleting_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_DELETING_DESTRUCTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (type_string, subtype_string) = (VanillaString::new("elephant"), VanillaString::new("f"));
    let path = c_string("");

    let fixture = Fixture::new(0xa5a5_a5a5);
    let baseline_before = pool_lengths();
    real::constructor(fixture.address(), type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
    real::destructor(fixture.address());
    let baseline_after = pool_lengths();
    let cycle_delta: Vec<i64> = baseline_before.iter().zip(&baseline_after).map(|(b, a)| *a as i64 - *b as i64).collect();

    for flags in [0u8, 2, 0xfe, 1, 0xff, 3] {
        let memory = unsafe { OPERATOR_NEW.original()(0x100) } as u32;
        for offset in (0..0x100).step_by(4) {
            write_word(memory + offset, 0xa5a5_a5a5);
        }
        let before = pool_lengths();
        unsafe { CONSTRUCTOR.hooked()(memory as *const u32, type_string.as_ptr(), subtype_string.as_ptr(), path.as_ptr() as *const i8) };
        let returned = unsafe { DESTRUCTOR_1.hooked()(memory as *const u32, flags) } as u32;
        expect(&mut failures, &format!("flags={flags:#x}: returns this"), returned, memory);
        let delta: Vec<i64> = before.iter().zip(&pool_lengths()).map(|(b, a)| *a as i64 - *b as i64).collect();
        expect(&mut failures, &format!("flags={flags:#x}: pool freelist change matches a real cycle"), delta, cycle_delta.clone());
        if flags & 1 == 0 {
            // Not freed: the object is still readable and torn down, so free it ourselves.
            expect(&mut failures, &format!("flags={flags:#x}: object kept"), word(memory), module_address(BASE_VTABLE_RVA));
            unsafe { OPERATOR_DELETE.original()(memory) };
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_bfentitytype_derived_chain_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_DERIVED_CHAIN";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    type DerivedConstructor = unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32;
    type DerivedDestructor = unsafe extern "thiscall" fn(*const u32) -> *const u32;
    let cases: [(&str, DerivedConstructor, DerivedDestructor, u32); 2] = unsafe {
        [
            ("BFOverlayType", OVERLAY_CONSTRUCTOR.original(), OVERLAY_DESTRUCTOR.original(), OVERLAY_VTABLE_RVA),
            ("BFUnitType", UNIT_CONSTRUCTOR.original(), UNIT_DESTRUCTOR.original(), UNIT_VTABLE_RVA),
        ]
    };
    let (type_string, subtype_string) = (VanillaString::new("openzt_derived"), VanillaString::new("sub"));
    let path = c_string("");
    for (name, constructor, destructor, vtable_rva) in cases {
        let words = Box::new([0xa5a5_a5a5u32; 0x80]);
        let this = words.as_ptr() as u32;
        let before = pool_lengths();
        let returned = unsafe { constructor(this as *const u32, type_string.as_ptr(), subtype_string.as_ptr() as *const i32, path.as_ptr()) } as u32;
        expect(&mut failures, &format!("{name}: constructor returns this"), returned, this);
        expect(&mut failures, &format!("{name}: derived vtable"), word(this), module_address(vtable_rva));
        expect(&mut failures, &format!("{name}: type name"), object_bytes(this + 0x98), b"openzt_derived".to_vec());
        expect(&mut failures, &format!("{name}: subtype name"), object_bytes(this + 0xa4), b"sub".to_vec());
        unsafe { destructor(this as *const u32) };
        expect(&mut failures, &format!("{name}: pool freelists balanced"), pool_lengths(), before);
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_SET_TYPE`: `setType` and `setSubtype` over types built by vanilla's constructor, from every combination of
/// an initial name (empty, short, longer than the string's capacity) and a new one (empty, shorter, equal length, same
/// text, much longer, the string itself). The string's bytes, capacity and terminator, the config, and the pool
/// freelists must match the real body.
pub(crate) fn run_bfentitytype_set_type_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfentitytype::{SET_SUBTYPE, SET_TYPE};

    let test_name = "BFENTITYTYPE_SET_TYPE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    // The first attempt at a missing file allocates once (a lookup cache), whichever pole runs it; do it before measuring.
    {
        let (fixture, type_string, empty_path) = (Fixture::new(0), VanillaString::new("openzt_set_type_warmup"), c_string(""));
        real::constructor(fixture.address(), type_string.as_ptr() as u32, type_string.as_ptr() as u32, empty_path.as_ptr() as u32);
        let missing = c_string(MISSING_CONFIG);
        real::set_type(fixture.address(), type_string.as_ptr() as u32, missing.as_ptr() as u32);
        real::destructor(fixture.address());
    }

    let initial_names = ["", "ab", "elephant", "a_name_much_longer_than_the_initial_capacity_of_eight"];
    let new_names: [Option<&str>; 8] = [Some(""), Some("x"), Some("ab"), Some("elephant"), Some("eleph"), Some("a_name_much_longer_than_the_initial_capacity_of_eight"), Some("a_name_much_longer_than_the_initial_capacity_of_eight_and_then_some"), None];
    let paths = ["", MISSING_CONFIG];
    let mut runs = 0u32;
    for initial in initial_names {
        for new_name in new_names {
            for path in paths {
                for subtype in [false, true] {
                    let label = format!("initial={initial:?} new={new_name:?} path={path:?} subtype={subtype}");
                    let slot = if subtype { 0xa4u32 } else { 0x98 };
                    let (real_fixture, port_fixture) = (Fixture::new(0xa5a5_a5a5), Fixture::new(0xa5a5_a5a5));
                    let (type_string, subtype_string, empty_path) = (VanillaString::new("openzt_set_type"), VanillaString::new(initial), c_string(""));
                    for (pole, fixture) in [real_fixture.address(), port_fixture.address()].into_iter().enumerate() {
                        let (type_arg, subtype_arg) = if subtype { (type_string.as_ptr(), subtype_string.as_ptr()) } else { (subtype_string.as_ptr(), type_string.as_ptr()) };
                        if pole == 0 {
                            real::constructor(fixture, type_arg as u32, subtype_arg as u32, empty_path.as_ptr() as u32);
                        } else {
                            unsafe { CONSTRUCTOR.hooked()(fixture as *const u32, type_arg, subtype_arg, empty_path.as_ptr() as *const i8) };
                        }
                    }
                    let config_path = c_string(path);
                    let replacement = new_name.map(VanillaString::new);
                    let before = pool_lengths();
                    let mut deltas: Vec<Vec<i64>> = Vec::new();
                    for (pole, fixture) in [real_fixture.address(), port_fixture.address()].into_iter().enumerate() {
                        let argument = replacement.as_ref().map_or(fixture + slot, |string| string.as_ptr() as u32);
                        let start = pool_lengths();
                        if subtype {
                            if pole == 0 {
                                real::set_subtype(fixture, argument);
                            } else {
                                unsafe { SET_SUBTYPE.hooked()(fixture as *const u32, argument as *const u32) };
                            }
                        } else if pole == 0 {
                            real::set_type(fixture, argument, config_path.as_ptr() as u32);
                        } else {
                            unsafe { SET_TYPE.hooked()(fixture as *const u32, argument as *const u32, config_path.as_ptr() as *const i8) };
                        }
                        let end = pool_lengths();
                        deltas.push(start.iter().zip(&end).map(|(a, b)| *b as i64 - *a as i64).collect());
                    }
                    let _ = before;
                    compare(&mut failures, &format!("{label}: string"), string_state(real_fixture.address() + slot), string_state(port_fixture.address() + slot));
                    compare(&mut failures, &format!("{label}: other string"), string_state(real_fixture.address() + (0x98 + 0xa4 - slot)), string_state(port_fixture.address() + (0x98 + 0xa4 - slot)));
                    compare(&mut failures, &format!("{label}: config"), tree_shape(real_fixture.address() + 0x80), tree_shape(port_fixture.address() + 0x80));
                    compare(&mut failures, &format!("{label}: pool freelist change"), deltas[0].clone(), deltas[1].clone());
                    if let Some(name) = new_name {
                        if !name.is_empty() {
                            expect(&mut failures, &format!("{label}: new name"), object_bytes(port_fixture.address() + slot), name.as_bytes().to_vec());
                        }
                    }
                    destroy_pair(&mut failures, &label, &real_fixture, &port_fixture);
                    runs += 1;
                }
            }
        }
    }

    // Synthetic-config cases using Stage 0's SyntheticConfig harness:
    // 1. Non-empty type name + synthetic config path loads the config into both poles identically.
    // 2. Empty type name + synthetic config path returns early without loading the config.
    {
        use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

        let synth = SyntheticConfig::new("[Characteristics/Integers]\ncSetTypeTestKey = 42\n");
        let synth_path = c_string(synth.path());
        let empty_path = c_string("");
        // Run one pole at a time (as in `BFENTITYTYPE_CONSTRUCTOR_LIVE`) so the two poles do not share a live
        // `BFConfigFile` resource reference across teardown.
        for (case_name, new_name, expect_loaded) in [("synth_loaded", "openzt_synth_loaded", true), ("synth_empty_name", "", false)] {
            let (init_type, init_sub) = (VanillaString::new("openzt_init"), VanillaString::new("sub"));
            let replacement = VanillaString::new(new_name);
            let mut results = Vec::new();
            for pole in 0..2 {
                let fixture = Fixture::new(0xa5a5_a5a5);
                if pole == 0 {
                    real::constructor(fixture.address(), init_type.as_ptr() as u32, init_sub.as_ptr() as u32, empty_path.as_ptr() as u32);
                    real::set_type(fixture.address(), replacement.as_ptr() as u32, synth_path.as_ptr() as u32);
                } else {
                    unsafe {
                        CONSTRUCTOR.hooked()(
                            fixture.address() as *const u32,
                            init_type.as_ptr(),
                            init_sub.as_ptr(),
                            empty_path.as_ptr() as *const i8,
                        );
                        SET_TYPE.hooked()(
                            fixture.address() as *const u32,
                            replacement.as_ptr() as *const u32,
                            synth_path.as_ptr() as *const i8,
                        );
                    }
                }
                let str_state = string_state(fixture.address() + 0x98);
                let cfg_tree = tree_shape(fixture.address() + 0x80);
                let before_destroy = pool_lengths();
                if pole == 0 {
                    real::destructor(fixture.address());
                } else {
                    unsafe { DESTRUCTOR_0.hooked()(fixture.address() as *const u32) };
                }
                let after_destroy = pool_lengths();
                let destroy_delta: Vec<i64> = before_destroy.iter().zip(&after_destroy).map(|(a, b)| *b as i64 - *a as i64).collect();
                results.push((str_state, cfg_tree, destroy_delta));
            }
            compare(&mut failures, &format!("{case_name}: string"), results[0].0.clone(), results[1].0.clone());
            compare(&mut failures, &format!("{case_name}: config tree"), results[0].1, results[1].1);
            compare(&mut failures, &format!("{case_name}: destroy pool delta"), results[0].2.clone(), results[1].2.clone());
            expect(&mut failures, &format!("{case_name}: config loaded"), results[1].1.0 > 0, expect_loaded);
            runs += 1;
        }
    }

    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}
