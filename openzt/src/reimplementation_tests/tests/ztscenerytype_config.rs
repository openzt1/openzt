//! Compares the scenery family's small config loaders (production file `openzt/src/ztscenerytype_config.rs`) against
//! vanilla. The "real" pole runs the pre-detour body (`live_support::real`, a trampoline call that is valid in every
//! profile), the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTSCENERYTYPE_CONFIG_DETOURS_ENABLED`: wiring check.
//! - `ZTSCENERYTYPE_PUSH_SATISFIER`: `pushSatisfier` over a scratch global vector, through several growth steps, with
//!   argument buffers on both sides of the pool's size limit.
//! - `ZTSCENERYTYPE_LOAD_GLOBAL`: the five `loadGlobalCharacteristics` bodies, flag already set and flag cleared (real
//!   warm-up, real, port): return, flags, the globals they fill, the global satisfier vector and the pool.
//! - `ZTSCENERYTYPE_NOARGS_LIVE`: `loadCharacteristics_noargs` of the scenery base, food, rubble and path types over scratch
//!   clones of every live type of the eight scenery classes (own config, no config, a foreign config that lacks most keys, the class's own
//!   vtable so its own `+0x30` answers), and the user-type branch of the scenery body against the global name map.
//!
//! A clone is a copy of the live type with a copy of its class's own vtable carrying the fixture overrides of
//! `bfentitytype_config.rs` (a counting `getClass`, `+0x30`
//! answering the clone's own config; the base fixture vtable would leave `isUserType`'s slot pure virtual), fresh owned members (info-image string, thought vector, esthetic-bonus category, the
//! path shape map) and `0x100..0x13c` seeded with distinct words. The config tree at `+0x80` stays the live type's, which
//! loaders only read. Clones are never destroyed.
//! - `ZTFENCETYPE_LOADERS_LIVE`: the fence loaders over the same clones of the fence and tank wall types.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::ffi::c_void;
use std::io::Write;

use tracing::error;

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_config::{class_fixture_vtable, clone_type_words, compare_states, decode_state, set_string, set_vector, take_get_class_calls, Seeds, State};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_rbtree::{rb_validate, walk_nodes};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztscenerytype_config::{live_support as config_live_support, live_support::real};
use openzt_detour::generated::ztbuildingtype::PUSH_SATISFIER;

const MAX_FAILURES: usize = 40;
pub(super) const TAIL_SEED_BASE: u32 = 0x5a5a_0000;

const SCENERY_FLAG_RVA: u32 = 0x0023_f545;
const BUILDING_FLAG_RVA: u32 = 0x0023_f56e;
const FENCE_FLAG_RVA: u32 = 0x0023_ff8e;
const FOOD_FLAG_RVA: u32 = 0x0023_f7cc;
const PATH_FLAG_RVA: u32 = 0x0023_f7cd;
const SATISFIERS_RVA: u32 = crate::ztworld::mgr::statics::SATISFIERS_RVA;
const MIN_DECAY_RVA: u32 = 0x0023_883c;
const MAX_DECAY_RVA: u32 = 0x0023_8840;
const USER_TYPE_MAP_RVA: u32 = 0x0024_35a0;
const USER_TYPE_COUNTER_RVA: u32 = 0x0024_3600;

const NAME_ID: u32 = 0x104;
const USER_TYPE_ID: u32 = 0x7c;
const ZT_SUB_TYPE: u32 = 0xa4;
const THOUGHTS: u32 = 0x13c;
const INFO_IMAGE_NAME: u32 = 0x148;
const CATEGORY: u32 = 0x154;
const PATH_SHAPE_MAP: u32 = 0x16c;
const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;

/// `(label, vtable rva, instance size)` of the eight scenery-family type classes.
const FAMILIES: [(&str, u32, u32); 8] = [
    ("scenery", 0x0023_03f4, 0x168),
    ("building", 0x0023_07e4, 0x254),
    ("fence", 0x0023_034c, 0x1a4),
    ("food", 0x0023_0544, 0x16c),
    ("path", 0x0023_049c, 0x178),
    ("rubble", 0x0023_073c, 0x170),
    ("tank filter", 0x0023_0694, 0x1a4),
    ("tank wall", 0x0023_05ec, 0x1c4),
];

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

pub(super) fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

pub(super) fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        fail(failures, format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

pub(super) fn expect<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, actual: T, expected: T) {
    if actual != expected {
        fail(failures, format!("{label}: got {actual:?}, expected {expected:?}"));
    }
}

/// `ZTSCENERYTYPE_CONFIG_DETOURS_ENABLED` - wiring check. Also checks that `init()` ran from `reimplementation_tests::init()`.
pub(crate) fn run_ztscenerytype_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_CONFIG_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = config_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let mut failures: Vec<String> = Vec::new();
    if !config_live_support::initialised() {
        failures.push("ztscenerytype_config::init() was not called".to_string());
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

/// `(strings, capacity in elements)` of the `vector<string>` at `address`.
fn decode_string_vector(address: u32) -> (Vec<Vec<u8>>, u32) {
    let (begin, end, capacity) = (get_from_memory::<u32>(address), get_from_memory::<u32>(address + 4), get_from_memory::<u32>(address + 8));
    if begin == 0 || end < begin {
        return (Vec::new(), 0);
    }
    ((begin..end).step_by(12).map(object_bytes).collect(), capacity.wrapping_sub(begin) / 12)
}

/// Replaces the global satisfier stores (both Rust `stores::need_names` and vanilla `DAT_00639080`)
/// with empty ones and returns their previous contents so they stay untouched across the test.
fn swap_in_scratch_satisfiers() -> ([u32; 3], Vec<Vec<u8>>) {
    let vector = module_address(SATISFIERS_RVA);
    let original_vanilla = [get_from_memory::<u32>(vector), get_from_memory::<u32>(vector + 4), get_from_memory::<u32>(vector + 8)];
    for word in 0..3 {
        save_to_memory::<u32>(vector + word * 4, 0);
    }
    let original_rust = crate::ztworld::mgr::stores::need_names::rust_snapshot();
    crate::ztworld::mgr::stores::need_names::clear_rust_store();
    (original_vanilla, original_rust)
}

fn restore_satisfiers((original_vanilla, original_rust): ([u32; 3], Vec<Vec<u8>>)) {
    let vector = module_address(SATISFIERS_RVA);
    for (word, value) in original_vanilla.into_iter().enumerate() {
        save_to_memory::<u32>(vector + word as u32 * 4, value);
    }
    crate::ztworld::mgr::stores::need_names::replace_rust_store(original_rust);
}

/// `ZTSCENERYTYPE_PUSH_SATISFIER`
pub(crate) fn run_ztscenerytype_config_push_satisfier_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_PUSH_SATISFIER";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let texts: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"abc".to_vec(),
        b"pool_sized_name_0123456789".to_vec(),
        vec![b'x'; 40],
        vec![b'y'; 200],
        b"tail".to_vec(),
        vec![b'z'; 127],
        vec![b'w'; 128],
        b"last".to_vec(),
    ];
    let vector = module_address(SATISFIERS_RVA);
    let original = swap_in_scratch_satisfiers();
    let mut traces: Vec<Vec<(Vec<Vec<u8>>, u32)>> = Vec::new();
    for pole in 0..2 {
        for word in 0..3 {
            save_to_memory::<u32>(vector + word * 4, 0);
        }
        let mut trace = Vec::new();
        for text in &texts {
            let words = VanillaString::from_bytes(text).release();
            if pole == 0 {
                real::push_satisfier(words[0], words[1], words[2]);
            } else {
                crate::ztworld::mgr::stores::need_names::with_vanilla_backend(|| unsafe {
                    PUSH_SATISFIER.hooked()(words[0] as *const u32, words[1] as i32, words[2] as i32);
                });
            }
            trace.push(decode_string_vector(vector));
        }
        traces.push(trace);
    }

    // Also verify the default Rust-owned `stores::need_names` backend leaves vanilla `DAT_00639080`
    // completely untouched while recording the exact same strings.
    for word in 0..3 {
        save_to_memory::<u32>(vector + word * 4, 0);
    }
    crate::ztworld::mgr::stores::need_names::clear_rust_store();
    for text in &texts {
        let words = VanillaString::from_bytes(text).release();
        unsafe { PUSH_SATISFIER.hooked()(words[0] as *const u32, words[1] as i32, words[2] as i32) };
    }
    let rust_strings = crate::ztworld::mgr::stores::need_names::rust_snapshot();
    let vanilla_after_rust = decode_string_vector(vector).0;
    restore_satisfiers(original);

    for (step, (real_step, port_step)) in traces[0].iter().zip(&traces[1]).enumerate() {
        compare(&mut failures, &format!("after push {step}: strings"), &real_step.0, &port_step.0);
        compare(&mut failures, &format!("after push {step}: capacity in elements"), real_step.1, port_step.1);
    }
    expect(&mut failures, "final length", traces[1].last().map(|(strings, _)| strings.len()), Some(texts.len()));
    expect(&mut failures, "final contents", traces[1].last().map(|(strings, _)| strings.clone()), Some(texts.clone()));
    expect(&mut failures, "rust store contents", rust_strings, texts);
    expect(&mut failures, "vanilla vector untouched on rust backend", vanilla_after_rust, Vec::<Vec<u8>>::new());
    finish_test(test_name, failures, failure_log)
}

/// One `loadGlobalCharacteristics` body under test.
struct GlobalCase {
    label: &'static str,
    /// The guard flag first, then every other flag the body can set.
    flags: &'static [u32],
    /// Globals the body fills.
    globals: &'static [u32],
    real: fn(u32) -> bool,
    port: fn(u32) -> bool,
}

fn port_scenery_global(this: u32) -> bool {
    unsafe { openzt_detour::generated::ztscenerytype::LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const c_void) }
}
fn port_building_global(this: u32) -> bool {
    unsafe { openzt_detour::generated::ztbuildingtype::LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) }
}
fn port_fence_global(this: u32) -> bool {
    unsafe { openzt_detour::generated::ztfencetype::LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const c_void) }
}
fn port_food_global(this: u32) -> bool {
    unsafe { openzt_detour::generated::ztfoodtype::LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const c_void) }
}
fn port_path_global(this: u32) -> bool {
    unsafe { openzt_detour::generated::ztpathtype::LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) }
}

/// What one run of a global loader leaves behind.
#[derive(Debug, PartialEq)]
struct GlobalOutcome {
    result: bool,
    flags: Vec<u8>,
    globals: Vec<u32>,
    satisfiers: Vec<Vec<u8>>,
}

fn run_global(case: &GlobalCase, use_port: bool, this: u32) -> (GlobalOutcome, Vec<i64>) {
    for &flag in case.flags {
        save_to_memory::<u8>(module_address(flag), 0);
    }
    warm_pool();
    let before = pool_lengths();
    let result = if use_port { (case.port)(this) } else { (case.real)(this) };
    let after = pool_lengths();
    let outcome = GlobalOutcome {
        result,
        flags: case.flags.iter().map(|&flag| get_from_memory::<u8>(module_address(flag))).collect(),
        globals: case.globals.iter().map(|&global| get_from_memory::<u32>(module_address(global))).collect(),
        satisfiers: crate::ztworld::mgr::stores::need_names::snapshot(),
    };
    (outcome, before.iter().zip(&after).map(|(b, a)| *a as i64 - *b as i64).collect())
}

/// `ZTSCENERYTYPE_LOAD_GLOBAL`
pub(crate) fn run_ztscenerytype_config_load_global_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_LOAD_GLOBAL";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let cases = [
        GlobalCase { label: "scenery", flags: &[SCENERY_FLAG_RVA], globals: &[], real: real::scenery_load_global, port: port_scenery_global },
        GlobalCase { label: "building", flags: &[BUILDING_FLAG_RVA, SCENERY_FLAG_RVA], globals: &[], real: real::building_load_global, port: port_building_global },
        GlobalCase { label: "fence", flags: &[FENCE_FLAG_RVA, SCENERY_FLAG_RVA], globals: &[MIN_DECAY_RVA, MAX_DECAY_RVA], real: real::fence_load_global, port: port_fence_global },
        GlobalCase { label: "food", flags: &[FOOD_FLAG_RVA, SCENERY_FLAG_RVA], globals: &[], real: real::food_load_global, port: port_food_global },
        GlobalCase { label: "path", flags: &[PATH_FLAG_RVA, SCENERY_FLAG_RVA], globals: &[], real: real::path_load_global, port: port_path_global },
    ];
    let this = FakeObject::<class::AnyEntityType>::new().leak();
    let mut summary = Vec::new();

    for case in &cases {
        let saved_flags: Vec<u8> = case.flags.iter().map(|&flag| get_from_memory::<u8>(module_address(flag))).collect();
        let saved_globals: Vec<u32> = case.globals.iter().map(|&global| get_from_memory::<u32>(module_address(global))).collect();
        let satisfiers = swap_in_scratch_satisfiers();

        // Guard flag set: a no-op that answers true.
        for &flag in case.flags {
            save_to_memory::<u8>(module_address(flag), 1);
        }
        let before = pool_lengths();
        let (real_done, port_done) = ((case.real)(this), (case.port)(this));
        expect(&mut failures, &format!("{}: flag set, real answers", case.label), real_done, true);
        expect(&mut failures, &format!("{}: flag set, port answers", case.label), port_done, true);
        expect(&mut failures, &format!("{}: flag set, pools untouched", case.label), pool_lengths(), before);
        expect(
            &mut failures,
            &format!("{}: flag set, globals untouched", case.label),
            case.globals.iter().map(|&global| get_from_memory::<u32>(module_address(global))).collect::<Vec<_>>(),
            saved_globals.clone(),
        );

        // First call on each pole. The first real run is a warm-up so the config interner's first-use allocations count
        // against neither measured pole.
        let mut outcomes: Vec<(GlobalOutcome, Vec<i64>)> = Vec::new();
        for pole in 0..3 {
            for word in 0..3 {
                save_to_memory::<u32>(module_address(SATISFIERS_RVA) + word * 4, 0);
            }
            crate::ztworld::mgr::stores::need_names::clear_rust_store();
            outcomes.push(run_global(case, pole == 2, this));
        }
        compare(&mut failures, &format!("{}: first call outcome", case.label), &outcomes[1].0, &outcomes[2].0);
        compare(&mut failures, &format!("{}: first call pool freelist change", case.label), &outcomes[1].1, &outcomes[2].1);
        expect(&mut failures, &format!("{}: warm-up and real agree", case.label), &outcomes[0].0, &outcomes[1].0);
        if case.label != "food" && case.label != "path" {
            expect(&mut failures, &format!("{}: guard flag set afterwards", case.label), outcomes[2].0.flags[0], 1);
        }
        summary.push(format!("{}={} satisfiers={}", case.label, outcomes[1].0.result, outcomes[1].0.satisfiers.len()));

        for (&flag, value) in case.flags.iter().zip(saved_flags) {
            save_to_memory::<u8>(module_address(flag), value);
        }
        for (&global, value) in case.globals.iter().zip(saved_globals) {
            save_to_memory::<u32>(module_address(global), value);
        }
        restore_satisfiers(satisfiers);
    }

    write_battery_marker(failure_log, &format!("{test_name} coverage: {}", summary.join(" ")));
    finish_test(test_name, failures, failure_log)
}

// ------------------------------------------------------------------------------------------------------------------
// loadCharacteristics_noargs
// ------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Scenery,
    Food,
    Rubble,
    Path,
}

fn run_real(kind: Kind, this: u32) -> bool {
    match kind {
        Kind::Scenery => real::scenery_load_noargs(this),
        Kind::Food => real::food_load_noargs(this),
        Kind::Rubble => real::rubble_load_noargs(this),
        Kind::Path => real::path_load_noargs(this),
    }
}

fn run_port(kind: Kind, this: u32) -> bool {
    unsafe {
        match kind {
            Kind::Scenery => openzt_detour::generated::ztscenerytype::LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const c_void),
            Kind::Food => openzt_detour::generated::ztfoodtype::LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const c_void),
            Kind::Rubble => openzt_detour::generated::ztrubbletype::LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32),
            Kind::Path => openzt_detour::generated::ztpathtype::LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32),
        }
    }
}

pub(crate) struct LiveType {
    pub(crate) address: u32,
    pub(crate) label: &'static str,
    pub(crate) size: u32,
    pub(crate) class_kind: Option<Kind>,
}

fn live_family_types() -> Vec<LiveType> {
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 {
            continue;
        }
        let vtable: u32 = get_from_memory(entity_type);
        if let Some(&(label, _, size)) = FAMILIES.iter().find(|(_, rva, _)| module_address(*rva) == vtable) {
            let class_kind = match label {
                "food" => Some(Kind::Food),
                "rubble" => Some(Kind::Rubble),
                "path" => Some(Kind::Path),
                _ => None,
            };
            types.push(LiveType { address: entity_type, label, size, class_kind });
        }
    }
    types
}

fn first_live_animal_type() -> Option<u32> {
    let world = globals().ztworldmgr();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type != 0 && get_from_memory::<u32>(entity_type) == module_address(ANIMAL_VTABLE_RVA) {
            return Some(entity_type);
        }
    }
    None
}

pub(super) fn decode_u32_vector(address: u32) -> (Vec<u32>, u32) {
    let (begin, end, capacity) = (get_from_memory::<u32>(address), get_from_memory::<u32>(address + 4), get_from_memory::<u32>(address + 8));
    if begin == 0 || end < begin || end - begin > 0x10_0000 {
        return (Vec::new(), if begin == 0 { 0 } else { u32::MAX });
    }
    ((begin..end).step_by(4).map(get_from_memory::<u32>).collect(), capacity.wrapping_sub(begin) / 4)
}

/// `(key, value)` of every node of a `map<int, int>` whose `{head, size}` pair sits at `address`, in order.
pub(super) fn decode_int_map(address: u32) -> Vec<(i32, u32)> {
    walk_nodes(get_from_memory(address)).map(|node| (get_from_memory::<i32>(node + 0x10), get_from_memory::<u32>(node + 0x14))).collect()
}

/// A fresh empty `map` header at `address`: a pool node that is its own leftmost and rightmost, and a size of zero.
fn fresh_map(address: u32) {
    let head = unsafe { openzt_detour::generated::poolalloc::ALLOCATE.original()(0x18) } as u32;
    for word in 0..6 {
        save_to_memory::<u32>(head + word * 4, 0);
    }
    save_to_memory::<u32>(head + 8, head);
    save_to_memory::<u32>(head + 12, head);
    save_to_memory::<u32>(address, head);
    save_to_memory::<u32>(address + 4, 0);
}

/// A scratch clone of `live`: [`clone_type_words`] over the whole class, then the members the scenery loader mutates made
/// fresh, and the scenery fields seeded.
pub(crate) fn clone_family_type(live: &LiveType, seeds: Seeds) -> u32 {
    let this = clone_type_words(live.address, seeds, live.size as usize / 4);
    save_to_memory::<u32>(this, class_fixture_vtable(get_from_memory::<u32>(live.address)));
    for offset in (0x100..THOUGHTS).step_by(4) {
        save_to_memory::<u32>(this + offset, TAIL_SEED_BASE + offset);
    }
    set_vector(this + THOUGHTS, &decode_u32_vector(live.address + THOUGHTS).0);
    set_string(this + INFO_IMAGE_NAME, &object_bytes(live.address + INFO_IMAGE_NAME));
    fresh_map(this + CATEGORY);
    if live.class_kind == Some(Kind::Path) {
        fresh_map(this + PATH_SHAPE_MAP);
    }
    this
}

fn clear_config(this: u32) {
    save_to_memory::<u32>(this + 0x84, 0);
}

fn use_config_of(this: u32, donor: u32) {
    for word in 0..3 {
        save_to_memory::<u32>(this + 0x80 + word * 4, get_from_memory::<u32>(donor + 0x80 + word * 4));
    }
}

fn use_live_vtable(this: u32, live: u32) {
    save_to_memory::<u32>(this, get_from_memory::<u32>(live));
}

/// Everything a scenery-family loader can change, with heap addresses replaced by their contents.
#[derive(Debug, PartialEq)]
pub(super) struct FamilyState {
    pub(super) base: State,
    pub(super) fields: Vec<u32>,
    pub(super) thoughts: (Vec<u32>, u32),
    pub(super) info_image_name: Vec<u8>,
    pub(super) category: Vec<(i32, u32)>,
    pub(super) category_size: u32,
    pub(super) shape_map: Vec<(i32, u32)>,
    pub(super) tail: Vec<u32>,
}

pub(super) fn decode_family(this: u32, size: u32, kind: Option<Kind>) -> FamilyState {
    let is_path = kind == Some(Kind::Path);
    let tail = (0x15c..size).step_by(4).filter(|offset| !is_path || !(PATH_SHAPE_MAP..PATH_SHAPE_MAP + 8).contains(offset)).map(|offset| get_from_memory::<u32>(this + offset)).collect();
    FamilyState {
        base: decode_state(this),
        fields: (0x100..THOUGHTS).step_by(4).map(|offset| get_from_memory::<u32>(this + offset)).collect(),
        thoughts: decode_u32_vector(this + THOUGHTS),
        info_image_name: object_bytes(this + INFO_IMAGE_NAME),
        category: decode_int_map(this + CATEGORY),
        category_size: get_from_memory(this + CATEGORY + 4),
        shape_map: if is_path { decode_int_map(this + PATH_SHAPE_MAP) } else { Vec::new() },
        tail,
    }
}

fn compare_family(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32, live: &LiveType) -> FamilyState {
    let real_state = decode_family(real_this, live.size, live.class_kind);
    let port_state = decode_family(port_this, live.size, live.class_kind);
    compare_states(failures, label, &real_state.base, &port_state.base);
    if let Some(index) = (0..real_state.fields.len()).find(|&i| real_state.fields[i] != port_state.fields[i]) {
        fail(failures, format!("{label}: +{:#x} real={:#x} port={:#x}", 0x100 + index * 4, real_state.fields[index], port_state.fields[index]));
    }
    compare(failures, &format!("{label} thoughts (elements, capacity)"), &real_state.thoughts, &port_state.thoughts);
    compare(failures, &format!("{label} info image name"), &real_state.info_image_name, &port_state.info_image_name);
    compare(failures, &format!("{label} category"), &real_state.category, &port_state.category);
    compare(failures, &format!("{label} category size word"), real_state.category_size, port_state.category_size);
    compare(failures, &format!("{label} shape map"), &real_state.shape_map, &port_state.shape_map);
    if let Some(index) = (0..real_state.tail.len()).find(|&i| real_state.tail[i] != port_state.tail[i]) {
        fail(failures, format!("{label}: +{:#x} real={:#x} port={:#x}", 0x15c + index * 4, real_state.tail[index], port_state.tail[index]));
    }
    real_state
}

struct Tally {
    runs: u32,
    successes: u32,
    failures_returned: u32,
    user_branches: u32,
    found: u32,
    inserted: u32,
    limit: u32,
    thoughts_loaded: u32,
    category_loaded: u32,
    info_loaded: u32,
    shapes_loaded: u32,
}

/// Runs both poles over two clones that start identical and compares returns, `getClass` call counts and state.
fn compare_pair(failures: &mut Vec<String>, tally: &mut Tally, label: &str, kind: Kind, live: &LiveType, real_this: u32, port_this: u32) -> FamilyState {
    take_get_class_calls();
    let real_result = run_real(kind, real_this);
    let real_calls = take_get_class_calls();
    let port_result = run_port(kind, port_this);
    let port_calls = take_get_class_calls();
    compare(failures, &format!("{label} return"), real_result, port_result);
    compare(failures, &format!("{label} getClass calls"), real_calls, port_calls);
    let state = compare_family(failures, label, real_this, port_this, live);
    tally.runs += 1;
    tally.successes += real_result as u32;
    tally.failures_returned += !real_result as u32;
    tally.thoughts_loaded += (!state.thoughts.0.is_empty()) as u32;
    tally.category_loaded += (!state.category.is_empty()) as u32;
    tally.info_loaded += (!state.info_image_name.is_empty()) as u32;
    tally.shapes_loaded += (!state.shape_map.is_empty()) as u32;
    state
}

fn is_user_type_id(id: u32) -> bool {
    unsafe { openzt_detour::generated::bfentitytype::IS_USER_TYPE_ID.hooked()(id as i32) }
}

/// A leaked vanilla string object holding `text`, as the `{begin, end, capacity}` words.
fn leaked_string_words(text: &[u8]) -> [u32; 3] {
    VanillaString::from_bytes(text).release()
}

fn set_subtype(this: u32, words: [u32; 3]) {
    for (index, word) in words.into_iter().enumerate() {
        save_to_memory::<u32>(this + ZT_SUB_TYPE + index as u32 * 4, word);
    }
}

/// `ZTSCENERYTYPE_NOARGS_LIVE`
pub(crate) fn run_ztscenerytype_config_noargs_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_NOARGS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_family_types();
    let donor = first_live_animal_type();
    let counter = module_address(USER_TYPE_COUNTER_RVA);
    let map = module_address(USER_TYPE_MAP_RVA);
    let original_counter = get_from_memory::<u32>(counter);
    let mut tally = Tally { runs: 0, successes: 0, failures_returned: 0, user_branches: 0, found: 0, inserted: 0, limit: 0, thoughts_loaded: 0, category_loaded: 0, info_loaded: 0, shapes_loaded: 0 };
    let mut per_class = std::collections::BTreeMap::<&str, u32>::new();
    let mut unique = 0u32;

    for live in &types {
        *per_class.entry(live.label).or_default() += 1;
        let mut kinds = vec![Kind::Scenery];
        kinds.extend(live.class_kind);
        for &kind in &kinds {
            for seeds in [Seeds::Live, Seeds::Flipped] {
                let label = format!("{} {:#x} {kind:?} {seeds:?}", live.label, live.address);
                let (real_this, port_this) = (clone_family_type(live, seeds), clone_family_type(live, seeds));
                let state = compare_pair(&mut failures, &mut tally, &label, kind, live, real_this, port_this);
                if kind == Kind::Scenery && seeds == Seeds::Live {
                    tally.user_branches += is_user_type_id(state.fields[((NAME_ID - 0x100) / 4) as usize]) as u32;
                }
            }

            let label = format!("{} {:#x} {kind:?} no config", live.label, live.address);
            let (real_this, port_this) = (clone_family_type(live, Seeds::Live), clone_family_type(live, Seeds::Live));
            clear_config(real_this);
            clear_config(port_this);
            let state = compare_pair(&mut failures, &mut tally, &label, kind, live, real_this, port_this);
            // Rubble returns before it writes anything; every other body writes the defaults first.
            let expected = if kind == Kind::Rubble { (TAIL_SEED_BASE + 0x108, TAIL_SEED_BASE + 0x10c) } else { (0, 0x24c2) };
            expect(&mut failures, &format!("{label}: defaults written"), (state.fields[(0x108 - 0x100) / 4], state.fields[(0x10c - 0x100) / 4]), expected);

            if let Some(donor) = donor {
                let label = format!("{} {:#x} {kind:?} foreign config", live.label, live.address);
                let (real_this, port_this) = (clone_family_type(live, Seeds::Live), clone_family_type(live, Seeds::Live));
                use_config_of(real_this, donor);
                use_config_of(port_this, donor);
                compare_pair(&mut failures, &mut tally, &label, kind, live, real_this, port_this);
            }

            let label = format!("{} {:#x} {kind:?} live vtable", live.label, live.address);
            let (real_this, port_this) = (clone_family_type(live, Seeds::Live), clone_family_type(live, Seeds::Live));
            use_live_vtable(real_this, live.address);
            use_live_vtable(port_this, live.address);
            compare_pair(&mut failures, &mut tally, &label, kind, live, real_this, port_this);
        }

        // The user-type branch, forced by clearing the type's own id (`+0x7c`) so the name map decides.
        let probe = clone_family_type(live, Seeds::Live);
        take_get_class_calls();
        run_real(Kind::Scenery, probe);
        take_get_class_calls();
        if !is_user_type_id(get_from_memory::<u32>(probe + NAME_ID)) {
            continue;
        }
        // A name the boot already registered: both poles find it.
        let label = format!("{} {:#x} user type, registered name", live.label, live.address);
        let (real_this, port_this) = (clone_family_type(live, Seeds::Live), clone_family_type(live, Seeds::Live));
        for this in [real_this, port_this] {
            save_to_memory::<u32>(this + USER_TYPE_ID, 0);
        }
        let state = compare_pair(&mut failures, &mut tally, &label, Kind::Scenery, live, real_this, port_this);
        tally.found += 1;
        expect(&mut failures, &format!("{label}: own id set from the map"), get_from_memory::<u32>(port_this + USER_TYPE_ID), state.fields[((NAME_ID - 0x100) / 4) as usize]);
        expect(&mut failures, &format!("{label}: help id follows the name id"), get_from_memory::<u32>(port_this + 0x108), get_from_memory::<u32>(port_this + NAME_ID));

        // New names: each pole inserts its own, from the same counter value, and gets the same id.
        for start in [original_counter, 0x55f0] {
            let label = format!("{} {:#x} user type, new names, counter {start:#x}", live.label, live.address);
            unique += 1;
            let (name_real, name_port) = (format!("__openzt_test_real_{unique}").into_bytes(), format!("__openzt_test_port_{unique}").into_bytes());
            let (real_this, port_this) = (clone_family_type(live, Seeds::Live), clone_family_type(live, Seeds::Live));
            for this in [real_this, port_this] {
                save_to_memory::<u32>(this + USER_TYPE_ID, 0);
            }
            set_subtype(real_this, leaked_string_words(&name_real));
            set_subtype(port_this, leaked_string_words(&name_port));
            save_to_memory::<u32>(counter, start);
            take_get_class_calls();
            let real_result = run_real(Kind::Scenery, real_this);
            let counter_after_real = get_from_memory::<u32>(counter);
            save_to_memory::<u32>(counter, start);
            let port_result = run_port(Kind::Scenery, port_this);
            let counter_after_port = get_from_memory::<u32>(counter);
            take_get_class_calls();
            // The subtype strings differ by design; make them the same object before comparing the rest.
            let real_words: [u32; 3] = std::array::from_fn(|index| get_from_memory::<u32>(real_this + ZT_SUB_TYPE + index as u32 * 4));
            set_subtype(port_this, real_words);
            compare(&mut failures, &format!("{label} return"), real_result, port_result);
            compare(&mut failures, &format!("{label} counter afterwards"), counter_after_real, counter_after_port);
            compare_family(&mut failures, &label, real_this, port_this, live);
            let id = get_from_memory::<u32>(port_this + NAME_ID);
            expect(&mut failures, &format!("{label}: id"), id, if start > 0x55ef { u32::MAX } else { start });
            expect(&mut failures, &format!("{label}: own id"), get_from_memory::<u32>(port_this + USER_TYPE_ID), id);
            tally.inserted += (start <= 0x55ef) as u32;
            tally.limit += (start > 0x55ef) as u32;

            // Each pole finds the name the other inserted: vanilla walks the port's node and the port walks vanilla's.
            for (finder_name, finder_is_port, expected_name) in [(&name_port, false, "port's name found by vanilla"), (&name_real, true, "vanilla's name found by the port")] {
                let (finder_real, finder_port) = (clone_family_type(live, Seeds::Live), clone_family_type(live, Seeds::Live));
                let finder = if finder_is_port { finder_port } else { finder_real };
                save_to_memory::<u32>(finder + USER_TYPE_ID, 0);
                set_subtype(finder, leaked_string_words(finder_name));
                take_get_class_calls();
                if finder_is_port {
                    run_port(Kind::Scenery, finder);
                } else {
                    run_real(Kind::Scenery, finder);
                }
                take_get_class_calls();
                expect(&mut failures, &format!("{label}: {expected_name}"), get_from_memory::<u32>(finder + NAME_ID), id);
            }
        }
        save_to_memory::<u32>(counter, original_counter);
    }
    save_to_memory::<u32>(counter, original_counter);

    match rb_validate(map) {
        Ok(nodes) => write_battery_marker(failure_log, &format!("{test_name}: user-type map valid, {nodes} names")),
        Err(message) => fail(&mut failures, format!("user-type map: {message}")),
    }

    if types.is_empty()
        || tally.successes == 0
        || tally.failures_returned == 0
        || tally.user_branches == 0
        || tally.inserted == 0
        || tally.limit == 0
        || tally.thoughts_loaded == 0
        || tally.category_loaded == 0
        || tally.info_loaded == 0
        || tally.shapes_loaded == 0
        || per_class.len() < 7
    {
        fail(
            &mut failures,
            format!(
                "vacuous run: types={} classes={:?} ok={} failed={} user_branches={} inserted={} limit={} thoughts={} categories={} info={} shapes={}",
                types.len(),
                per_class,
                tally.successes,
                tally.failures_returned,
                tally.user_branches,
                tally.inserted,
                tally.limit,
                tally.thoughts_loaded,
                tally.category_loaded,
                tally.info_loaded,
                tally.shapes_loaded
            ),
        );
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: types={} classes={:?} runs={} returned_true={} returned_false={} user_branches={} found={} inserted={} limit={} thoughts={} categories={} info_names={} shapes={}",
            types.len(),
            per_class,
            tally.runs,
            tally.successes,
            tally.failures_returned,
            tally.user_branches,
            tally.found,
            tally.inserted,
            tally.limit,
            tally.thoughts_loaded,
            tally.category_loaded,
            tally.info_loaded,
            tally.shapes_loaded
        ),
    );
    finish_test(test_name, failures, failure_log)
}

/// Every key the fence loader reads set, both fence section names and a `zoowall` member. `cSeeThrough` does not
/// convert, so it takes the value the flag before it left.
const FENCE_ALL_KEYS: &str = "\
    [synthfence/Characteristics/Integers]\r\n\
    cPurchaseCost = 125\r\n\
    cNameID = 5000\r\n\
    cHelpID = 5001\r\n\
    cStrength = 700\r\n\
    cLife = 12\r\n\
    cDecayedLife = 3\r\n\
    cDecayDelta = 9\r\n\
    cHeight = 44\r\n\
    cSelectable = 1\r\n\
    cSeeThrough = 0x\r\n\
    cNoDrawWater = 1\r\n\
    cIsJumpable = 1\r\n\
    cIsClimbable = 1\r\n\
    cIsElectrified = 1\r\n\
    cIndestructible = 1\r\n\
    cIsShowFence = 1\r\n\
    cBreakSound = synth/break.wav\r\n\
    cBreakSoundAtten = -100\r\n\
    cOpenSound = synth/open.wav\r\n\
    cOpenSoundAtten = -200\r\n\
    cCloseSound = synth/close.wav\r\n\
    cCloseSoundAtten = -300\r\n\
    [HabitatFence]\r\n\
    present = 1\r\n\
    [Member]\r\n\
    zoowall = 1\r\n";

/// No purchase cost, every flag off, no sounds, a lower-case tank fence section and no `zoowall` member.
const FENCE_FEW_KEYS: &str = "\
    [synthfence/Characteristics/Integers]\r\n\
    cNameID = 5000\r\n\
    cSelectable = 0\r\n\
    cNoDrawWater = 0\r\n\
    cIsJumpable = 0\r\n\
    [tankfence]\r\n\
    present = 1\r\n\
    [Member]\r\n\
    zoowalls = 1\r\n";

#[derive(Clone, Copy, Debug, PartialEq)]
enum FenceMethod {
    Noargs,
    Characteristics,
    Icons,
}

/// Which config a fence clone holds.
#[derive(Clone, Copy, Debug)]
enum FenceConfig {
    Own,
    Missing,
    Synthetic([u32; 3]),
}

fn run_fence(method: FenceMethod, this: u32, path: &VanillaString, port: bool) -> bool {
    use openzt_detour::generated::ztfencetype::{LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS, LOAD_ICONS_NOARGS};
    unsafe {
        match method {
            FenceMethod::Noargs => {
                let target = if port { LOAD_CHARACTERISTICS_NOARGS.hooked() } else { LOAD_CHARACTERISTICS_NOARGS.vanilla() };
                target(this as *const c_void)
            }
            FenceMethod::Characteristics => {
                let target = if port { LOAD_CHARACTERISTICS.hooked() } else { LOAD_CHARACTERISTICS.vanilla() };
                target(this as *const u32, path.as_ptr() as *const i32, 0)
            }
            FenceMethod::Icons => {
                let target = if port { LOAD_ICONS_NOARGS.hooked() } else { LOAD_ICONS_NOARGS.vanilla() };
                target(this as *const c_void)
            }
        }
    }
}

/// `ZTFENCETYPE_LOADERS_LIVE`: `ZTFenceType`'s `loadCharacteristics_noargs`, `loadCharacteristics` and
/// `loadIcons_noargs` over clones of every live fence and tank wall type, with the type's own config, none, and two
/// synthetic ones.
pub(crate) fn run_ztfencetype_loaders_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "ZTFENCETYPE_LOADERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types: Vec<LiveType> = live_family_types().into_iter().filter(|live| live.label == "fence" || live.label == "tank wall").collect();
    let synthetic: Vec<[u32; 3]> = [FENCE_ALL_KEYS, FENCE_FEW_KEYS].into_iter().filter_map(|text| SyntheticConfig::new(text).parse_into_fresh_config()).collect();
    if types.is_empty() || synthetic.len() != 2 {
        fail(&mut failures, format!("needs live fence types and both synthetic configs: {} types, {} configs", types.len(), synthetic.len()));
        return finish_test(test_name, failures, failure_log);
    }

    let mut cases = Vec::new();
    for live in &types {
        for (config, seeds) in [
            (FenceConfig::Own, Seeds::Live),
            (FenceConfig::Own, Seeds::Flipped),
            (FenceConfig::Missing, Seeds::Live),
            (FenceConfig::Synthetic(synthetic[0]), Seeds::Live),
            (FenceConfig::Synthetic(synthetic[1]), Seeds::Flipped),
        ] {
            for method in [FenceMethod::Noargs, FenceMethod::Characteristics, FenceMethod::Icons] {
                let clones = [clone_family_type(live, seeds), clone_family_type(live, seeds)];
                for this in clones {
                    match config {
                        FenceConfig::Own => {}
                        FenceConfig::Missing => clear_config(this),
                        FenceConfig::Synthetic(words) => {
                            for (index, word) in words.into_iter().enumerate() {
                                save_to_memory::<u32>(this + 0x80 + index as u32 * 4, word);
                            }
                            set_subtype(this, leaked_string_words(b"synthfence"));
                        }
                    }
                }
                // Both clones name the same subtype string, so the states compare by content.
                set_subtype(clones[1], std::array::from_fn(|index| get_from_memory::<u32>(clones[0] + ZT_SUB_TYPE + index as u32 * 4)));
                let mut path = object_bytes(clones[0] + ZT_SUB_TYPE);
                path.push(b'/');
                cases.push((live, config, method, clones, VanillaString::from_bytes(&path)));
            }
        }
    }

    let real: Vec<(bool, u32)> = with_ports_off(&["ztscenerytype_config", "bfentitytype", "bfconfigfile"], || {
        cases
            .iter()
            .map(|(_, _, method, clones, path)| {
                take_get_class_calls();
                let result = run_fence(*method, clones[0], path, false);
                (result, take_get_class_calls())
            })
            .collect()
    });

    let (mut succeeded, mut refused, mut zoo_walls, mut habitat_fences, mut tank_fences, mut sounds, mut icons) = (0, 0, 0, 0, 0, 0, 0);
    for ((live, config, method, clones, path), real) in cases.iter().zip(real) {
        let label = format!("{} {:#x} {method:?} {config:?}", live.label, live.address);
        take_get_class_calls();
        let result = run_fence(*method, clones[1], path, true);
        compare(&mut failures, &format!("{label} return and getClass calls"), real, (result, take_get_class_calls()));
        let state = compare_family(&mut failures, &label, clones[0], clones[1], live);
        succeeded += usize::from(real.0);
        refused += usize::from(!real.0);
        zoo_walls += usize::from(get_from_memory::<u8>(clones[0] + 0x190) == 1);
        habitat_fences += usize::from(get_from_memory::<u8>(clones[0] + 0x192) == 1);
        tank_fences += usize::from(get_from_memory::<u8>(clones[0] + 0x193) == 1);
        sounds += usize::from(get_from_memory::<u32>(clones[0] + 0x188) != 0);
        icons += usize::from(*method == FenceMethod::Icons && !state.base.icon_names.0.is_empty());
    }

    if succeeded == 0 || refused == 0 || zoo_walls == 0 || habitat_fences == 0 || tank_fences == 0 || sounds == 0 || icons == 0 {
        fail(
            &mut failures,
            format!("vacuous run: true={succeeded} false={refused} zoo_walls={zoo_walls} habitat={habitat_fences} tank={tank_fences} sounds={sounds} icons={icons}"),
        );
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: types={} runs={} true={succeeded} false={refused} zoo_walls={zoo_walls} habitat={habitat_fences} tank={tank_fences} sounds={sounds} icons={icons}",
            types.len(),
            cases.len()
        ),
    );
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENERYTYPE_SYNTHETIC`: exercises `ZTSceneryType` (including the user-type branch: found, inserted, and past
/// the counter limit with a real `.ucs`-style name and synthetic `.ucs` config) plus partial synthetic configs for
/// `ZTFoodType`, `ZTRubbleType`, and `ZTPathType`, comparing real against port on return, `getClass` call count,
/// owned containers and full word range.
pub(crate) fn run_ztscenerytype_synthetic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "ZTSCENERYTYPE_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_family_types();
    let find_live = |kind: Kind| -> Option<&LiveType> {
        match kind {
            Kind::Scenery => types.iter().find(|t| t.label == "scenery"),
            Kind::Food => types.iter().find(|t| t.label == "food"),
            Kind::Rubble => types.iter().find(|t| t.label == "rubble"),
            Kind::Path => types.iter().find(|t| t.label == "path"),
        }
    };
    let Some(scenery_donor) = find_live(Kind::Scenery) else {
        fail(&mut failures, "no live ZTSceneryType loaded".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let ucs_text = "\
        [Characteristics/Integers]\r\n\
        cPurchaseCost = 275\r\n\
        cNameID = 19000\r\n\
        cHelpID = 19000\r\n\
        cHabitat = 9400\r\n\
        cLocation = 9600\r\n\
        cFootprintX = 2\r\n\
        cFootprintY = 2\r\n\
        cSwims = 1\r\n\
        cUnderwater = 0\r\n\
        cLand = 0\r\n\
        cBlocksLOS = 2\r\n\
        cUsedThought = 1001\r\n\
        cUsedThought = 1002\r\n\
        [Characteristics/Strings]\r\n\
        cInfoImageName = synth_ucs_info\r\n\
        [EstheticBonus]\r\n\
        v = 9400\r\n\
        v = 5\r\n";

    let ucs_synth = SyntheticConfig::with_extension("ucs", ucs_text);
    let Some(ucs_words) = ucs_synth.parse_into_fresh_config() else {
        fail(&mut failures, "failed to parse synthetic .ucs config".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let install_cfg = |this: u32, words: [u32; 3]| {
        for (i, w) in words.into_iter().enumerate() {
            save_to_memory::<u32>(this + 0x80 + i as u32 * 4, w);
        }
    };

    let map = module_address(USER_TYPE_MAP_RVA);
    let counter = module_address(USER_TYPE_COUNTER_RVA);
    let original_counter = get_from_memory::<u32>(counter);
    let mut runs = 0u32;

    // 1. User-type branch with `.ucs`-style names: inserted (normal counter) and past the counter limit (`0x55f0`),
    //    then found (each pole finding the name the other pole inserted, and both finding a shared registered name).
    let mut inserted_real_name = Vec::new();
    for (case_label, start, ucs_stem_real, ucs_stem_port) in [
        ("ucs inserted", original_counter, "synth_ucs_statue_r.ucs", "synth_ucs_statue_p.ucs"),
        ("ucs past counter limit", 0x55f0u32, "synth_ucs_limit_r.ucs", "synth_ucs_limit_p.ucs"),
    ] {
        let (real_this, port_this) = (clone_family_type(scenery_donor, Seeds::Flipped), clone_family_type(scenery_donor, Seeds::Flipped));
        for this in [real_this, port_this] {
            install_cfg(this, ucs_words);
            save_to_memory::<u32>(this + USER_TYPE_ID, 0);
        }
        set_subtype(real_this, leaked_string_words(ucs_stem_real.as_bytes()));
        set_subtype(port_this, leaked_string_words(ucs_stem_port.as_bytes()));

        save_to_memory::<u32>(counter, start);
        take_get_class_calls();
        let real_ret = run_real(Kind::Scenery, real_this);
        let real_calls = take_get_class_calls();
        let counter_after_real = get_from_memory::<u32>(counter);

        save_to_memory::<u32>(counter, start);
        let port_ret = run_port(Kind::Scenery, port_this);
        let port_calls = take_get_class_calls();
        let counter_after_port = get_from_memory::<u32>(counter);

        let real_sub_words: [u32; 3] = std::array::from_fn(|i| get_from_memory::<u32>(real_this + ZT_SUB_TYPE + i as u32 * 4));
        set_subtype(port_this, real_sub_words);

        compare(&mut failures, &format!("{case_label} return"), real_ret, port_ret);
        compare(&mut failures, &format!("{case_label} getClass"), real_calls, port_calls);
        compare(&mut failures, &format!("{case_label} counter"), counter_after_real, counter_after_port);
        compare_family(&mut failures, case_label, real_this, port_this, scenery_donor);
        let expected_id = if start > 0x55ef { u32::MAX } else { start };
        expect(&mut failures, &format!("{case_label} name_id"), get_from_memory::<u32>(port_this + NAME_ID), expected_id);
        expect(&mut failures, &format!("{case_label} user_type_id"), get_from_memory::<u32>(port_this + USER_TYPE_ID), expected_id);
        expect(&mut failures, &format!("{case_label} help_id"), get_from_memory::<u32>(port_this + 0x108), expected_id);
        runs += 1;

        if start <= 0x55ef {
            inserted_real_name = ucs_stem_real.as_bytes().to_vec();
            // Cross-pole lookup: vanilla finds port's inserted node, port finds vanilla's inserted node.
            for (finder_label, name_bytes, use_port) in [
                ("ucs found (vanilla reads port node)", ucs_stem_port.as_bytes(), false),
                ("ucs found (port reads vanilla node)", ucs_stem_real.as_bytes(), true),
            ] {
                let finder = clone_family_type(scenery_donor, Seeds::Flipped);
                install_cfg(finder, ucs_words);
                save_to_memory::<u32>(finder + USER_TYPE_ID, 0);
                set_subtype(finder, leaked_string_words(name_bytes));
                take_get_class_calls();
                let _ = if use_port { run_port(Kind::Scenery, finder) } else { run_real(Kind::Scenery, finder) };
                take_get_class_calls();
                expect(&mut failures, &format!("{finder_label} id"), get_from_memory::<u32>(finder + NAME_ID), expected_id);
                runs += 1;
            }
        }
    }
    save_to_memory::<u32>(counter, original_counter);

    // Both poles look up the same already-registered `.ucs`-style name (found branch, real vs port).
    if !inserted_real_name.is_empty() {
        let shared_sub = leaked_string_words(&inserted_real_name);
        let (real_this, port_this) = (clone_family_type(scenery_donor, Seeds::Flipped), clone_family_type(scenery_donor, Seeds::Flipped));
        for this in [real_this, port_this] {
            install_cfg(this, ucs_words);
            save_to_memory::<u32>(this + USER_TYPE_ID, 0);
            set_subtype(this, shared_sub);
        }
        take_get_class_calls();
        let real_ret = run_real(Kind::Scenery, real_this);
        let real_calls = take_get_class_calls();
        let port_ret = run_port(Kind::Scenery, port_this);
        let port_calls = take_get_class_calls();
        compare(&mut failures, "ucs found shared return", real_ret, port_ret);
        compare(&mut failures, "ucs found shared getClass", real_calls, port_calls);
        compare_family(&mut failures, "ucs found shared", real_this, port_this, scenery_donor);
        runs += 1;
    }

    // 2. Partial synthetic configs for food, rubble, and path subtypes.
    let subtype_cases: &[(Kind, &str, &str)] = &[
        (
            Kind::Food,
            "food partial",
            "[Characteristics/Integers]\r\n\
             cPurchaseCost = 50\r\n\
             cKeeperFoodType = 3\r\n",
        ),
        (
            Kind::Rubble,
            "rubble partial",
            "[Characteristics/Integers]\r\n\
             cExplosionSoundAttenuation = -250\r\n",
        ),
        (
            Kind::Path,
            "path partial",
            "[Characteristics/Integers]\r\n\
             cMaterial = 2\r\n\
             [Shapes]\r\n\
             shape = 1\r\n\
             shape = 4\r\n\
             shape = 7\r\n",
        ),
    ];
    for &(kind, label, text) in subtype_cases {
        let Some(donor) = find_live(kind) else {
            fail(&mut failures, format!("{label}: no live {kind:?} donor"));
            continue;
        };
        let synth = SyntheticConfig::new(text);
        let Some(words) = synth.parse_into_fresh_config() else {
            fail(&mut failures, format!("{label}: attempt failed"));
            continue;
        };
        let (real_this, port_this) = (clone_family_type(donor, Seeds::Flipped), clone_family_type(donor, Seeds::Flipped));
        install_cfg(real_this, words);
        install_cfg(port_this, words);
        take_get_class_calls();
        let real_ret = run_real(kind, real_this);
        let real_calls = take_get_class_calls();
        let port_ret = run_port(kind, port_this);
        let port_calls = take_get_class_calls();
        compare(&mut failures, &format!("{label} return"), real_ret, port_ret);
        compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
        compare_family(&mut failures, label, real_this, port_this, donor);
        runs += 1;
    }

    if let Err(msg) = rb_validate(map) {
        fail(&mut failures, format!("user-type map invalid after synthetic test: {msg}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

/// Every key the tank types' loaders read set, the sound names longer than any seeded one.
const TANK_ALL_KEYS: &str = "\
    [Characteristics/Integers]\r\n\
    cStartingHealth = 77\r\n\
    cDecayedHealth = 33\r\n\
    cDecayTime = 44\r\n\
    cFilterDelay = 55\r\n\
    cFilterUpkeep = 66\r\n\
    cFilterCleanAmount = 88\r\n\
    cFilterDecayedCleanAmount = 99\r\n\
    [FilterSounds]\r\n\
    cHealthyAtten = -11\r\n\
    cDecayedAtten = -22\r\n\
    cHealthySound = synth/a_healthy_filter_sound_name_longer_than_any_seeded_one.wav\r\n\
    cDecayedSound = d.wav\r\n\
    [PortalSounds]\r\n\
    cPortalOpenSoundAtten = -33\r\n\
    cPortalCloseSoundAtten = -44\r\n\
    cPortalOpenSound = synth/a_portal_open_sound_name_longer_than_any_seeded_one.wav\r\n\
    cPortalCloseSound = c.wav\r\n";

/// Most keys absent and one that does not convert.
const TANK_FEW_KEYS: &str = "\
    [Characteristics/Integers]\r\n\
    cDecayTime = 9\r\n\
    cFilterUpkeep = x\r\n\
    [FilterSounds]\r\n\
    cDecayedAtten = -5\r\n\
    cDecayedSound = only.wav\r\n\
    [PortalSounds]\r\n\
    cPortalOpenSoundAtten = -6\r\n\
    cPortalCloseSound = only.wav\r\n\
    [TankFence]\r\n\
    present = 1\r\n";

/// Which config a tank type clone holds.
#[derive(Clone, Copy, Debug)]
enum TankConfig {
    Own,
    LiveVtable,
    Missing,
    Synthetic([u32; 3]),
}

fn run_tank(label: &str, this: u32, port: bool) -> u8 {
    use openzt_detour::generated::{zttankfiltertype, zttankwalltype};
    unsafe {
        if label == "tank filter" {
            let definition = zttankfiltertype::LOAD_CHARACTERISTICS_NOARGS;
            let target = if port { definition.hooked() } else { definition.vanilla() };
            target(this as *const u32) as u8
        } else {
            let definition = zttankwalltype::LOAD_CHARACTERISTICS_NOARGS;
            let target = if port { definition.hooked() } else { definition.vanilla() };
            target(this as *const u32)
        }
    }
}

/// The offsets of a tank type's two sound name strings.
fn tank_sound_fields(label: &str) -> [u32; 2] {
    if label == "tank filter" {
        [0x184, 0x190]
    } else {
        [0x1a4, 0x1b0]
    }
}

/// The string at `address` as `(bytes, capacity)`. Its words are then zeroed, so the states compare by content.
fn take_string(address: u32) -> (Vec<u8>, u32) {
    let bytes = object_bytes(address);
    let capacity = get_from_memory::<u32>(address + 8).wrapping_sub(get_from_memory::<u32>(address));
    for word in 0..3 {
        save_to_memory::<u32>(address + word * 4, 0);
    }
    (bytes, capacity)
}

/// `ZTTANKTYPE_LOADERS_LIVE`: `loadCharacteristics_noargs` of the tank filter and tank wall types over clones of every
/// live type of the two classes, with the type's own config (fixture and live vtable), none, and two synthetic ones.
pub(crate) fn run_zttanktype_loaders_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "ZTTANKTYPE_LOADERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types: Vec<LiveType> = live_family_types().into_iter().filter(|live| live.label == "tank filter" || live.label == "tank wall").collect();
    let synthetic: Vec<[u32; 3]> = [TANK_ALL_KEYS, TANK_FEW_KEYS].into_iter().filter_map(|text| SyntheticConfig::new(text).parse_into_fresh_config()).collect();
    let has = |label: &str| types.iter().any(|live| live.label == label);
    if !has("tank filter") || !has("tank wall") || synthetic.len() != 2 {
        fail(&mut failures, format!("needs live tank filter and tank wall types and both synthetic configs: {} types, {} configs", types.len(), synthetic.len()));
        return finish_test(test_name, failures, failure_log);
    }

    let mut cases = Vec::new();
    for live in &types {
        for (config, seeds) in [
            (TankConfig::Own, Seeds::Live),
            (TankConfig::Own, Seeds::Flipped),
            (TankConfig::LiveVtable, Seeds::Live),
            (TankConfig::Missing, Seeds::Live),
            (TankConfig::Synthetic(synthetic[0]), Seeds::Live),
            (TankConfig::Synthetic(synthetic[1]), Seeds::Flipped),
        ] {
            let clones = [clone_family_type(live, seeds), clone_family_type(live, seeds)];
            for this in clones {
                for field in tank_sound_fields(live.label) {
                    set_string(this + field, b"seeded/sound_name.wav");
                }
                match config {
                    TankConfig::Own => {}
                    TankConfig::LiveVtable => use_live_vtable(this, live.address),
                    TankConfig::Missing => clear_config(this),
                    TankConfig::Synthetic(words) => {
                        for (index, word) in words.into_iter().enumerate() {
                            save_to_memory::<u32>(this + 0x80 + index as u32 * 4, word);
                        }
                    }
                }
            }
            cases.push((live, config, clones));
        }
    }

    let real: Vec<(u8, u32)> = with_ports_off(&["ztscenerytype_config", "bfentitytype", "bfconfigfile"], || {
        cases
            .iter()
            .map(|(live, _, clones)| {
                take_get_class_calls();
                let result = run_tank(live.label, clones[0], false);
                (result, take_get_class_calls())
            })
            .collect()
    });

    let (mut succeeded, mut refused, mut named, mut emptied) = (0, 0, 0, 0);
    for ((live, config, clones), real) in cases.iter().zip(real) {
        let label = format!("{} {:#x} {config:?}", live.label, live.address);
        take_get_class_calls();
        let result = run_tank(live.label, clones[1], true);
        compare(&mut failures, &format!("{label} return and getClass calls"), real, (result, take_get_class_calls()));
        for field in tank_sound_fields(live.label) {
            let (real_text, port_text) = (take_string(clones[0] + field), take_string(clones[1] + field));
            compare(&mut failures, &format!("{label} sound name +{field:#x}"), &real_text, &port_text);
            if !matches!(config, TankConfig::Missing) {
                named += usize::from(!real_text.0.is_empty());
                emptied += usize::from(real_text.0.is_empty());
            }
        }
        compare_family(&mut failures, &label, clones[0], clones[1], live);
        succeeded += usize::from(real.0 != 0);
        refused += usize::from(real.0 == 0);
    }

    if succeeded == 0 || refused == 0 || named == 0 || emptied == 0 {
        fail(&mut failures, format!("vacuous run: true={succeeded} false={refused} named={named} emptied={emptied}"));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: types={} runs={} true={succeeded} false={refused} sound_names={named} empty_names={emptied}", types.len(), cases.len()),
    );
    finish_test(test_name, failures, failure_log)
}
