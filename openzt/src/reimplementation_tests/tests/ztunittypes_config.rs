//! Compares the config loaders of the staff and guest type classes (production files `openzt/src/ztstafftype_config.rs`
//! and `openzt/src/ztguesttype_config.rs`) against vanilla. The "real" pole runs the pre-detour body (a trampoline call,
//! valid in every profile) with every other detour of the module switched off, so the loaders a body reaches through
//! addresses are vanilla's own; the "port" pole runs the address through `.hooked()`.
//!
//! Every loader runs over clones of the live zoo's types: a standalone type built by the class's real constructor, its
//! plain words seeded, its config header and identity copied from the live type, and the class's own vtable behind the
//! fixture overrides (`getClass` counted, config slots answering the clone's own config).
//!
//! - `ZTSTAFFTYPE_CONFIG_DETOURS_ENABLED` / `ZTGUESTTYPE_CONFIG_DETOURS_ENABLED`: wiring.
//! - `ZTSTAFFTYPE_NOARGS_LIVE`: `loadCharacteristics_noargs` of the staff root (over keeper clones), keeper, maintenance,
//!   guide and helicopter types: live strings, a missing sub type, an empty default subtype, a failing default subtype,
//!   and no config.
//! - `ZTSTAFFTYPE_LOAD_CHARACTERISTICS_LIVE`: the keyed readers directly, over several prefixes, twice in a row.
//! - `ZTGUIDETYPE_SMALL_LOADERS_LIVE`: `loadIcons_noargs`, `loadAIPrefs` (both manager states) and `getAnimRoot`.
//! - `ZTGUIDETYPE_LOAD_GLOBAL`: `loadGlobalCharacteristics` (flag set, then cleared: warm-up, real, port).
//! - `ZTGUESTTYPE_NOARGS_LIVE` / `ZTGUESTTYPE_LOAD_CHARACTERISTICS_LIVE`: the guest's two characteristic loaders.
//! - `ZTGUESTTYPE_SMALL_LOADERS_LIVE`: `loadAnimations`, `loadBSFunctions` (including the two shortcut names),
//!   `loadIcons_noargs` and `loadAIPrefs`.
//! - `ZTGUESTTYPE_LOAD_GLOBAL`: `loadGlobalCharacteristics`, comparing the eleven globals and both behaviour vectors.
//!
//! The `ZTUnitType` base loaders (`openzt/src/ztunittype_config.rs`) are compared the same way, over unit clones carrying
//! every live unit-family type's config, with `BFUnitType`'s and `BFEntityType`'s ports off on the vanilla side too:
//! `ZTUNITTYPE_CONFIG_DETOURS_ENABLED`, `ZTUNITTYPE_NOARGS_LIVE`, `ZTUNITTYPE_LOAD_CHARACTERISTICS_LIVE` (live prefixes,
//! then synthetic configs with every key, some keys and user type ids) and `ZTUNITTYPE_LOAD_GLOBAL`.

use std::ffi::c_void;
use std::io::Write;

use openzt_detour::generated::{
    zthelicoptertype::LOAD_CHARACTERISTICS_NOARGS as HELICOPTER_LOAD_CHARACTERISTICS_NOARGS,
    ztguesttype::{
        LOAD_AIPREFS as GUEST_LOAD_AIPREFS, LOAD_ANIMATIONS as GUEST_LOAD_ANIMATIONS, LOAD_BSFUNCTIONS as GUEST_LOAD_BSFUNCTIONS,
        LOAD_CHARACTERISTICS as GUEST_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as GUEST_LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS as GUEST_LOAD_GLOBAL_CHARACTERISTICS, LOAD_ICONS_NOARGS as GUEST_LOAD_ICONS_NOARGS,
    },
    ztguidetype::{
        GET_ANIM_ROOT as GUIDE_GET_ANIM_ROOT, LOAD_AIPREFS as GUIDE_LOAD_AIPREFS, LOAD_CHARACTERISTICS as GUIDE_LOAD_CHARACTERISTICS,
        LOAD_CHARACTERISTICS_NOARGS as GUIDE_LOAD_CHARACTERISTICS_NOARGS, LOAD_GLOBAL_CHARACTERISTICS as GUIDE_LOAD_GLOBAL_CHARACTERISTICS,
        LOAD_ICONS_NOARGS as GUIDE_LOAD_ICONS_NOARGS,
    },
    ztkeepertype::{LOAD_CHARACTERISTICS as KEEPER_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as KEEPER_LOAD_CHARACTERISTICS_NOARGS},
    ztmainttype::{LOAD_CHARACTERISTICS as MAINT_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as MAINT_LOAD_CHARACTERISTICS_NOARGS},
    ztstafftype::{LOAD_CHARACTERISTICS as STAFF_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as STAFF_LOAD_CHARACTERISTICS_NOARGS},
    ztunittype::{
        LOAD_CHARACTERISTICS as UNIT_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as UNIT_LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS as UNIT_LOAD_GLOBAL_CHARACTERISTICS,
    },
};
use tracing::error;

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_config::{class_fixture_vtable, set_string, take_get_class_calls};
use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};
use crate::ztguesttype_config::live_support as guest_support;
use crate::ztunittype::live_support::{build_standalone_unit_type, UnitTypeKind};
use crate::ztunittype_config::live_support as unit_support;
use crate::ztstafftype_config::live_support as staff_support;
use crate::ztunittypes::live_support::build_standalone_type;
use crate::ztunittypes::TypeClass;

const MAX_FAILURES: usize = 40;

fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real: T, port: T) {
    if real != port {
        fail(failures, format!("{label}: real={real:?} port={port:?}"));
    }
}

fn report_wiring(failure_log: &mut Option<std::fs::File>, test_name: &str, initialised: bool, status: Vec<(&'static str, bool)>) -> bool {
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let mut failures: Vec<String> = Vec::new();
    if !initialised {
        failures.push("init() was not called".to_string());
    }
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let message = failures.join("; ");
        error!("{}: {}", test_name, message);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, message).as_bytes());
        }
        true
    }
}

/// `ZTSTAFFTYPE_CONFIG_DETOURS_ENABLED`.
pub(crate) fn run_ztstafftype_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    report_wiring(failure_log, "ZTSTAFFTYPE_CONFIG_DETOURS_ENABLED", staff_support::initialised(), staff_support::detour_status())
}

/// `ZTGUESTTYPE_CONFIG_DETOURS_ENABLED`.
pub(crate) fn run_ztguesttype_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    report_wiring(failure_log, "ZTGUESTTYPE_CONFIG_DETOURS_ENABLED", guest_support::initialised(), guest_support::detour_status())
}

// ---------------------------------------------------------------------------
// Clones and snapshots
// ---------------------------------------------------------------------------

/// Words the loaders never read as plain data: the vtable, the base class's strings, vectors and config header, and the
/// `ZTUnitType` containers.
const BASE_RANGES: [(u32, u32); 4] = [(0x00, 0x04), (0x10, 0x50), (0x80, 0xc8), (0x15c, 0x1b4)];
const BASE_STRINGS: [u32; 7] = [0x10, 0x38, 0x44, 0x98, 0xa4, 0x15c, 0x168];
const ICON_NAMES: u32 = 0x1c;

struct Layout {
    size_words: usize,
    ranges: Vec<(u32, u32)>,
    strings: Vec<u32>,
    vectors: Vec<u32>,
}

fn layout(class: TypeClass) -> Layout {
    let mut ranges = BASE_RANGES.to_vec();
    let mut strings = BASE_STRINGS.to_vec();
    let mut vectors = Vec::new();
    match class {
        TypeClass::Guest => {
            ranges.push((0x2d0, 0x2e8));
            vectors.extend([0x2d0, 0x2dc]);
        }
        _ => {
            ranges.extend([(0x1c0, 0x1d8), (0x1dc, 0x1e8)]);
            strings.extend([0x1c0, 0x1cc]);
            vectors.push(0x1dc);
            match class {
                TypeClass::Keeper => {
                    ranges.push((0x20c, 0x218));
                    vectors.push(0x20c);
                }
                TypeClass::Maint => ranges.push((0x200, 0x214)),
                _ => {}
            }
        }
    }
    Layout { size_words: class.size() as usize / 4, ranges, strings, vectors }
}

pub(crate) fn live_types_of(class: TypeClass) -> Vec<u32> {
    let vtable = get_module_base("zoo.exe") as u32 + class.vtable_rva();
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type = read_u32(slot);
        slot += 4;
        if entity_type != 0 && read_u32(entity_type) == vtable && read_u32(entity_type + 0x84) != 0 {
            types.push(entity_type);
        }
    }
    types
}

/// A standalone type of `class` built by vanilla's constructor, then seeded and given `live`'s config and identity. The
/// memory is leaked on purpose: vanilla's loaders allocate through the pool and nothing here may free through Rust.
pub(crate) fn clone_type(class: TypeClass, live: u32, seed: u32) -> u32 {
    let (fixture, _) = build_standalone_type(class, 0, "", "");
    let this = fixture.address();
    std::mem::forget(fixture);
    let layout = layout(class);
    for word in 0..layout.size_words {
        let offset = (word * 4) as u32;
        if !layout.ranges.iter().any(|&(low, high)| offset >= low && offset < high) {
            save_to_memory::<u32>(this + offset, seed.wrapping_add(offset));
        }
    }
    for offset in [0x50u32, 0x80, 0x84, 0x88, 0x128, 0x12c, 0x130, 0x134, 0x17c] {
        save_to_memory::<u32>(this + offset, read_u32(live + offset));
    }
    set_string(this + 0x10, &object_bytes(live + 0x10));
    set_string(this + 0x98, &object_bytes(live + 0x98));
    set_string(this + 0xa4, &object_bytes(live + 0xa4));
    save_to_memory::<u32>(this, class_fixture_vtable(read_u32(live)));
    this
}

#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    plain_words: Vec<(u32, u32)>,
    strings: Vec<(u32, Vec<u8>, u32)>,
    vectors: Vec<(u32, Vec<u32>, u32)>,
    icons: Vec<Vec<u8>>,
}

fn decode_vector(address: u32) -> (Vec<u32>, u32) {
    let (begin, end, cap_end) = (read_u32(address), read_u32(address + 4), read_u32(address + 8));
    if begin == 0 || end < begin || end - begin > 0x10_0000 {
        return (Vec::new(), if begin == 0 { 0 } else { u32::MAX });
    }
    ((0..(end - begin) / 4).map(|index| read_u32(begin + index * 4)).collect(), cap_end.wrapping_sub(begin) / 4)
}

fn string_capacity(address: u32) -> u32 {
    let (begin, cap_end) = (read_u32(address), read_u32(address + 8));
    if begin == 0 {
        0
    } else {
        cap_end.wrapping_sub(begin)
    }
}

fn snapshot(class: TypeClass, this: u32) -> Snapshot {
    snapshot_layout(layout(class), this)
}

fn snapshot_layout(layout: Layout, this: u32) -> Snapshot {
    let mut plain_words = Vec::new();
    for word in 0..layout.size_words {
        let offset = (word * 4) as u32;
        if !layout.ranges.iter().any(|&(low, high)| offset >= low && offset < high) {
            plain_words.push((offset, read_u32(this + offset)));
        }
    }
    let strings = layout.strings.iter().map(|&offset| (offset, object_bytes(this + offset), string_capacity(this + offset))).collect();
    let vectors = layout
        .vectors
        .iter()
        .map(|&offset| {
            let (elements, capacity) = decode_vector(this + offset);
            (offset, elements, capacity)
        })
        .collect();
    let icons = decode_vector(this + ICON_NAMES).0.into_iter().map(c_string_bytes).collect();
    Snapshot { plain_words, strings, vectors, icons }
}

fn compare_snapshots(failures: &mut Vec<String>, label: &str, real: &Snapshot, port: &Snapshot) {
    for ((offset, real_word), (_, port_word)) in real.plain_words.iter().zip(&port.plain_words) {
        if real_word != port_word {
            fail(failures, format!("{label} word +{offset:#x}: real={real_word:#010x} port={port_word:#010x}"));
        }
    }
    for ((offset, real_bytes, real_capacity), (_, port_bytes, port_capacity)) in real.strings.iter().zip(&port.strings) {
        if real_bytes != port_bytes || real_capacity != port_capacity {
            fail(
                failures,
                format!(
                    "{label} string +{offset:#x}: real={:?}/{real_capacity} port={:?}/{port_capacity}",
                    String::from_utf8_lossy(real_bytes),
                    String::from_utf8_lossy(port_bytes)
                ),
            );
        }
    }
    compare(failures, &format!("{label} vectors"), &real.vectors, &port.vectors);
    compare(failures, &format!("{label} icons"), &real.icons, &port.icons);
}

/// A variant of a clone's naming: which strings the zt names and default subtype hold.
#[derive(Clone, Copy, Debug)]
enum Names {
    Live,
    ForeignSubType,
    EmptyDefault,
    ForeignDefault,
}

const ALL_NAMES: [Names; 4] = [Names::Live, Names::ForeignSubType, Names::EmptyDefault, Names::ForeignDefault];

fn apply_names(this: u32, names: Names) {
    match names {
        Names::Live => {}
        Names::ForeignSubType => {
            set_string(this + 0xa4, b"NoSuchSub");
            set_string(this + 0x98, b"NoSuchType");
        }
        Names::EmptyDefault => {
            set_string(this + 0xa4, b"NoSuchSub");
            set_string(this + 0x98, b"NoSuchType");
            set_string(this + 0x10, b"");
        }
        Names::ForeignDefault => set_string(this + 0x10, b"NoSuchDefault"),
    }
}

// ---------------------------------------------------------------------------
// Poles
// ---------------------------------------------------------------------------

fn real_noargs(class: TypeClass, this: u32) -> bool {
    match class {
        TypeClass::Staff => staff_support::with_vanilla(|| staff_support::staff_real::load_noargs(this)),
        TypeClass::Keeper => staff_support::with_vanilla(|| staff_support::keeper_real::load_noargs(this)),
        TypeClass::Maint => staff_support::with_vanilla(|| staff_support::maint_real::load_noargs(this)),
        TypeClass::Guide => staff_support::with_vanilla(|| staff_support::guide_real::load_noargs(this)),
        TypeClass::Helicopter => staff_support::with_vanilla(|| staff_support::helicopter_real::load_noargs(this)),
        TypeClass::Guest => guest_support::with_vanilla(|| guest_support::real::load_noargs(this)),
    }
}

fn port_noargs(class: TypeClass, this: u32) -> bool {
    unsafe {
        match class {
            TypeClass::Staff => STAFF_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32),
            TypeClass::Keeper => KEEPER_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32),
            TypeClass::Maint => MAINT_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const c_void),
            TypeClass::Guide => GUIDE_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const c_void),
            TypeClass::Helicopter => HELICOPTER_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const c_void),
            TypeClass::Guest => GUEST_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32),
        }
    }
}

fn real_load(class: TypeClass, this: u32, prefix: u32, log_error: bool) -> bool {
    match class {
        TypeClass::Staff => staff_support::with_vanilla(|| staff_support::staff_real::load_characteristics(this, prefix, log_error)),
        TypeClass::Keeper => staff_support::with_vanilla(|| staff_support::keeper_real::load_characteristics(this, prefix, log_error)),
        TypeClass::Maint => staff_support::with_vanilla(|| staff_support::maint_real::load_characteristics(this, prefix, log_error)),
        TypeClass::Guide => staff_support::with_vanilla(|| staff_support::guide_real::load_characteristics(this, prefix, log_error)),
        TypeClass::Guest => guest_support::with_vanilla(|| guest_support::real::load_characteristics(this, prefix, log_error)),
        TypeClass::Helicopter => unreachable!("the helicopter type has no keyed reader"),
    }
}

fn port_load(class: TypeClass, this: u32, prefix: u32, log_error: bool) -> bool {
    unsafe {
        match class {
            TypeClass::Staff => STAFF_LOAD_CHARACTERISTICS.hooked()(this as *const u32, prefix as *const i32, log_error as u32),
            TypeClass::Keeper => KEEPER_LOAD_CHARACTERISTICS.hooked()(this as *const u32, prefix as *const i32, log_error as u32),
            TypeClass::Maint => MAINT_LOAD_CHARACTERISTICS.hooked()(this as *const i32, prefix as *const i32, log_error as u32),
            TypeClass::Guide => GUIDE_LOAD_CHARACTERISTICS.hooked()(this as *const u32, prefix as *const i32, log_error as u32),
            TypeClass::Guest => GUEST_LOAD_CHARACTERISTICS.hooked()(this as *const u32, prefix as *const u32, log_error as u32),
            TypeClass::Helicopter => unreachable!("the helicopter type has no keyed reader"),
        }
    }
}

/// The live types a class's loader is tried over. The staff root has no live type of its own, so it runs over keeper types
/// (the loader only touches the staff fields).
fn subjects(class: TypeClass) -> Vec<u32> {
    live_types_of(if class == TypeClass::Staff { TypeClass::Keeper } else { class })
}

fn clone_class(class: TypeClass) -> TypeClass {
    if class == TypeClass::Staff {
        TypeClass::Keeper
    } else {
        class
    }
}

// ---------------------------------------------------------------------------
// `loadCharacteristics_noargs`
// ---------------------------------------------------------------------------

fn run_noargs_for(failures: &mut Vec<String>, class: TypeClass, runs: &mut usize, trues: &mut usize, falses: &mut usize) {
    let shape = clone_class(class);
    let live = subjects(class);
    if live.is_empty() {
        fail(failures, format!("{class:?}: no live type to clone"));
        return;
    }
    for (index, &live_type) in live.iter().enumerate() {
        for names in ALL_NAMES {
            for no_config in [false, true] {
                if no_config && !matches!(names, Names::Live) {
                    continue;
                }
                let real_clone = clone_type(shape, live_type, 0x2a2a_0000);
                let port_clone = clone_type(shape, live_type, 0x2a2a_0000);
                for clone in [real_clone, port_clone] {
                    apply_names(clone, names);
                    if no_config {
                        save_to_memory::<u32>(clone + 0x84, 0);
                    }
                }
                let _ = take_get_class_calls();
                let real_ok = real_noargs(class, real_clone);
                let real_get_class = take_get_class_calls();
                let port_ok = port_noargs(class, port_clone);
                let port_get_class = take_get_class_calls();
                let label = format!("{class:?}[{index}] {names:?} no_config={no_config}");
                compare(failures, &format!("{label} ok"), real_ok, port_ok);
                compare(failures, &format!("{label} getClass"), real_get_class, port_get_class);
                compare_snapshots(failures, &label, &snapshot(shape, real_clone), &snapshot(shape, port_clone));
                *runs += 1;
                if real_ok {
                    *trues += 1;
                } else {
                    *falses += 1;
                }
            }
        }
    }
}

/// `ZTSTAFFTYPE_NOARGS_LIVE`.
pub(crate) fn run_ztstafftype_noargs_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSTAFFTYPE_NOARGS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (mut runs, mut trues, mut falses) = (0usize, 0usize, 0usize);
    for class in [TypeClass::Staff, TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide, TypeClass::Helicopter] {
        run_noargs_for(&mut failures, class, &mut runs, &mut trues, &mut falses);
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: {runs} runs, {trues} true, {falses} false"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTGUESTTYPE_NOARGS_LIVE`.
pub(crate) fn run_ztguesttype_noargs_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGUESTTYPE_NOARGS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (mut runs, mut trues, mut falses) = (0usize, 0usize, 0usize);
    run_noargs_for(&mut failures, TypeClass::Guest, &mut runs, &mut trues, &mut falses);
    write_battery_marker(failure_log, &format!("{test_name} coverage: {runs} runs, {trues} true, {falses} false"));
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------
// Keyed readers
// ---------------------------------------------------------------------------

fn run_load_for(failures: &mut Vec<String>, class: TypeClass, runs: &mut usize, trues: &mut usize, falses: &mut usize, with_lists: &mut usize) {
    let shape = clone_class(class);
    let live = subjects(class);
    if live.is_empty() {
        fail(failures, format!("{class:?}: no live type to clone"));
        return;
    }
    for (index, &live_type) in live.iter().enumerate() {
        let default_prefix = [object_bytes(live_type + 0x10), b"/".to_vec()].concat();
        let sub_prefix = [object_bytes(live_type + if class == TypeClass::Guest { 0x98 } else { 0xa4 }), b"/".to_vec()].concat();
        let prefixes: Vec<Vec<u8>> = vec![Vec::new(), default_prefix, sub_prefix, b"NoSuchPrefix/".to_vec()];
        for (prefix_index, prefix) in prefixes.iter().enumerate() {
            for no_config in [false, true] {
                if no_config && prefix_index != 0 {
                    continue;
                }
                let real_clone = clone_type(shape, live_type, 0x3b3b_0000);
                let port_clone = clone_type(shape, live_type, 0x3b3b_0000);
                for clone in [real_clone, port_clone] {
                    if no_config {
                        save_to_memory::<u32>(clone + 0x84, 0);
                    }
                }
                let real_prefix = VanillaString::from_bytes(prefix);
                let port_prefix = VanillaString::from_bytes(prefix);
                let _ = take_get_class_calls();
                // Twice in a row: the second call appends to lists the first one built and reuses owned strings.
                let real_results: Vec<bool> = (0..2).map(|round| real_load(class, real_clone, real_prefix.as_ptr() as u32, round == 0)).collect();
                let real_get_class = take_get_class_calls();
                let port_results: Vec<bool> = (0..2).map(|round| port_load(class, port_clone, port_prefix.as_ptr() as u32, round == 0)).collect();
                let port_get_class = take_get_class_calls();
                let label = format!("{class:?}[{index}] prefix={:?} no_config={no_config}", String::from_utf8_lossy(prefix));
                compare(failures, &format!("{label} results"), &real_results, &port_results);
                compare(failures, &format!("{label} getClass"), real_get_class, port_get_class);
                let (real_snapshot, port_snapshot) = (snapshot(shape, real_clone), snapshot(shape, port_clone));
                if real_snapshot.vectors.iter().any(|(_, elements, _)| !elements.is_empty()) {
                    *with_lists += 1;
                }
                compare_snapshots(failures, &label, &real_snapshot, &port_snapshot);
                *runs += 1;
                if real_results[0] {
                    *trues += 1;
                } else {
                    *falses += 1;
                }
            }
        }
    }
}

/// `ZTSTAFFTYPE_LOAD_CHARACTERISTICS_LIVE`.
pub(crate) fn run_ztstafftype_load_characteristics_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSTAFFTYPE_LOAD_CHARACTERISTICS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (mut runs, mut trues, mut falses, mut with_lists) = (0usize, 0usize, 0usize, 0usize);
    for class in [TypeClass::Staff, TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide] {
        run_load_for(&mut failures, class, &mut runs, &mut trues, &mut falses, &mut with_lists);
    }
    if trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: {trues} true, {falses} false"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: {runs} runs, {trues} true, {falses} false, {with_lists} with a non-empty vector"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTGUESTTYPE_LOAD_CHARACTERISTICS_LIVE`.
pub(crate) fn run_ztguesttype_load_characteristics_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGUESTTYPE_LOAD_CHARACTERISTICS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (mut runs, mut trues, mut falses, mut with_lists) = (0usize, 0usize, 0usize, 0usize);
    run_load_for(&mut failures, TypeClass::Guest, &mut runs, &mut trues, &mut falses, &mut with_lists);
    if trues == 0 || falses == 0 || with_lists == 0 {
        fail(&mut failures, format!("vacuous run: {trues} true, {falses} false, {with_lists} with a gawk list"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: {runs} runs, {trues} true, {falses} false, {with_lists} with a gawk list"));
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------
// Guide: small loaders and `loadGlobalCharacteristics`
// ---------------------------------------------------------------------------

/// A string built into storage the callee fills, as `getAnimRoot` does.
fn out_string() -> Box<[u32; 3]> {
    Box::new([0; 3])
}

fn decode_out(out: &[u32; 3]) -> (Vec<u8>, u32) {
    let address = out.as_ptr() as u32;
    (object_bytes(address), string_capacity(address))
}

/// `ZTGUIDETYPE_SMALL_LOADERS_LIVE`.
pub(crate) fn run_ztguidetype_small_loaders_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGUIDETYPE_SMALL_LOADERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let guides = live_types_of(TypeClass::Guide);
    if guides.is_empty() {
        fail(&mut failures, "no live ZTGuideType found".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let flag_address = staff_support::ai_mgr_flag_address();
    let saved_flag = if flag_address != 0 { Some(read_u32(flag_address)) } else { None };
    let (mut icon_runs, mut ai_runs, mut root_runs) = (0usize, 0usize, 0usize);

    for (index, &live) in guides.iter().enumerate() {
        for names in ALL_NAMES {
            let real_clone = clone_type(TypeClass::Guide, live, 0x4c4c_0000);
            let port_clone = clone_type(TypeClass::Guide, live, 0x4c4c_0000);
            for clone in [real_clone, port_clone] {
                apply_names(clone, names);
            }
            let label = format!("guide[{index}] {names:?}");

            let real_ok = staff_support::guide_real::load_icons_noargs(real_clone);
            let port_ok = unsafe { GUIDE_LOAD_ICONS_NOARGS.hooked()(port_clone as *const c_void) };
            compare(&mut failures, &format!("{label} icons ok"), real_ok, port_ok);
            compare_snapshots(&mut failures, &format!("{label} icons"), &snapshot(TypeClass::Guide, real_clone), &snapshot(TypeClass::Guide, port_clone));
            icon_runs += 1;

            let mut real_out = out_string();
            let mut port_out = out_string();
            let real_return = staff_support::guide_real::get_anim_root(real_clone, real_out.as_mut_ptr() as u32);
            let port_return = unsafe { GUIDE_GET_ANIM_ROOT.hooked()(port_clone as *const u32, port_out.as_mut_ptr() as *const c_void) } as u32;
            compare(&mut failures, &format!("{label} getAnimRoot returns its out pointer"), (real_return == real_out.as_ptr() as u32, port_return == port_out.as_ptr() as u32), (true, true));
            compare(&mut failures, &format!("{label} getAnimRoot"), decode_out(&real_out), decode_out(&port_out));
            root_runs += 1;
        }
        let empty_type_real = clone_type(TypeClass::Guide, live, 0x4c4c_0000);
        let empty_type_port = clone_type(TypeClass::Guide, live, 0x4c4c_0000);
        for clone in [empty_type_real, empty_type_port] {
            set_string(clone + 0x98, b"");
        }
        let mut real_out = out_string();
        let mut port_out = out_string();
        staff_support::guide_real::get_anim_root(empty_type_real, real_out.as_mut_ptr() as u32);
        unsafe { GUIDE_GET_ANIM_ROOT.hooked()(empty_type_port as *const u32, port_out.as_mut_ptr() as *const c_void) };
        compare(&mut failures, &format!("guide[{index}] empty type getAnimRoot"), decode_out(&real_out), decode_out(&port_out));
        root_runs += 1;

        if flag_address != 0 {
            for flag_value in [0u32, 1u32] {
                save_to_memory::<u32>(flag_address, flag_value);
                let real_clone = clone_type(TypeClass::Guide, live, 0x5d5d_0000);
                let port_clone = clone_type(TypeClass::Guide, live, 0x5d5d_0000);
                let real_ok = staff_support::guide_real::load_ai_prefs(real_clone);
                let port_ok = unsafe { GUIDE_LOAD_AIPREFS.hooked()(port_clone as *const u32) };
                let label = format!("guide[{index}] aiprefs flag={flag_value}");
                compare(&mut failures, &format!("{label} ok"), real_ok, port_ok);
                compare(&mut failures, &format!("{label} +0x128"), read_u32(real_clone + 0x128), read_u32(port_clone + 0x128));
                ai_runs += 1;
            }
        }
    }
    if let Some(flag) = saved_flag {
        save_to_memory::<u32>(flag_address, flag);
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: icons={icon_runs} aiprefs={ai_runs} getAnimRoot={root_runs}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTGUIDETYPE_LOAD_GLOBAL`.
pub(crate) fn run_ztguidetype_load_global_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGUIDETYPE_LOAD_GLOBAL";
    let mut failures: Vec<String> = Vec::new();
    let flag = staff_support::guide_global_flag();
    let guides = live_types_of(TypeClass::Guide);
    let Some(&live) = guides.first() else {
        fail(&mut failures, "no live ZTGuideType found".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let this = clone_type(TypeClass::Guide, live, 0x6e6e_0000);
    let original_flag = staff_support::read_byte(flag);
    if original_flag == 0 {
        fail(&mut failures, "boot has not run ZTGuideType::loadGlobalCharacteristics: flag is clear".to_string());
    }

    warm_pool();
    let before = pool_lengths();
    let real_done = staff_support::guide_real::load_global(this);
    let port_done = unsafe { GUIDE_LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const c_void) };
    compare(&mut failures, "flag set: both return true", (real_done, port_done), (true, true));
    compare(&mut failures, "flag set: pools untouched", pool_lengths(), before);

    let mut results: Vec<(bool, Vec<i64>)> = Vec::new();
    for pole in 0..3 {
        warm_pool();
        save_to_memory::<u8>(flag, 0);
        let before = pool_lengths();
        let ok = if pole < 2 {
            staff_support::guide_real::load_global(this)
        } else {
            unsafe { GUIDE_LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const c_void) }
        };
        let after = pool_lengths();
        compare(&mut failures, &format!("pole {pole}: flag set afterwards"), staff_support::read_byte(flag), 1);
        if pole > 0 {
            results.push((ok, before.iter().zip(&after).map(|(before, after)| *after as i64 - *before as i64).collect()));
        }
    }
    compare(&mut failures, "first call: return", results[0].0, results[1].0);
    compare(&mut failures, "first call: pool delta", results[0].1.clone(), results[1].1.clone());
    save_to_memory::<u8>(flag, original_flag);

    write_battery_marker(failure_log, &format!("{test_name} coverage: result real={} port={}", results[0].0, results[1].0));
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------
// Guest: small loaders and `loadGlobalCharacteristics`
// ---------------------------------------------------------------------------

fn decode_functions(vector: u32) -> Vec<Vec<u8>> {
    decode_vector(vector).0.into_iter().map(c_string_bytes).collect()
}

/// `ZTGUESTTYPE_SMALL_LOADERS_LIVE`.
pub(crate) fn run_ztguesttype_small_loaders_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGUESTTYPE_SMALL_LOADERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let guests = live_types_of(TypeClass::Guest);
    if guests.is_empty() {
        fail(&mut failures, "no live ZTGuestType found".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let flag_address = staff_support_ai_flag();
    let saved_flag = if flag_address != 0 { Some(read_u32(flag_address)) } else { None };
    let bs_names = ["bIdle", "bWalk", "bZooRoutine", "bNoSuchBehavior"].map(VanillaString::new);
    let (mut anim_runs, mut bs_runs, mut icon_runs, mut ai_runs, mut shortcut_runs) = (0usize, 0usize, 0usize, 0usize, 0usize);

    for (index, &live) in guests.iter().enumerate() {
        for names in ALL_NAMES {
            let label = format!("guest[{index}] {names:?}");

            let real_clone = clone_type(TypeClass::Guest, live, 0x1111_0000);
            let port_clone = clone_type(TypeClass::Guest, live, 0x1111_0000);
            for clone in [real_clone, port_clone] {
                apply_names(clone, names);
            }
            let _ = take_get_class_calls();
            let real_ok = guest_support::real::load_animations(real_clone);
            let real_get_class = take_get_class_calls();
            let port_ok = unsafe { GUEST_LOAD_ANIMATIONS.hooked()(port_clone as *const u32) };
            let port_get_class = take_get_class_calls();
            compare(&mut failures, &format!("{label} animations ok"), real_ok, port_ok);
            compare(&mut failures, &format!("{label} animations getClass"), real_get_class, port_get_class);
            compare(&mut failures, &format!("{label} animations anim section"), object_bytes(real_clone + 0x38), object_bytes(port_clone + 0x38));
            anim_runs += 1;

            for name in &bs_names {
                let real_clone = clone_type(TypeClass::Guest, live, 0x2222_0000);
                let port_clone = clone_type(TypeClass::Guest, live, 0x2222_0000);
                for clone in [real_clone, port_clone] {
                    apply_names(clone, names);
                }
                let mut real_out = PoolVec::four_byte_elements();
                let mut port_out = PoolVec::four_byte_elements();
                let real_ok = guest_support::real::load_bsfunctions(real_clone, real_out.out_pointer() as u32, name.as_ptr() as u32);
                let port_ok = unsafe { GUEST_LOAD_BSFUNCTIONS.hooked()(port_clone as *const u32, port_out.out_pointer() as *const u32, name.as_ptr()) };
                let bs_label = format!("{label} bs {}", String::from_utf8_lossy(&name.bytes()));
                compare(&mut failures, &format!("{bs_label} ok"), real_ok, port_ok);
                compare(&mut failures, &format!("{bs_label} functions"), decode_functions(real_out.out_pointer() as u32), decode_functions(port_out.out_pointer() as u32));
                compare(&mut failures, &format!("{bs_label} capacity"), decode_vector(real_out.out_pointer() as u32).1, decode_vector(port_out.out_pointer() as u32).1);
                bs_runs += 1;
                if matches!(name.bytes().as_slice(), b"bWalk" | b"bZooRoutine") && !decode_functions(real_out.out_pointer() as u32).is_empty() {
                    shortcut_runs += 1;
                }
            }

            let real_clone = clone_type(TypeClass::Guest, live, 0x3333_0000);
            let port_clone = clone_type(TypeClass::Guest, live, 0x3333_0000);
            for clone in [real_clone, port_clone] {
                apply_names(clone, names);
            }
            let real_ok = guest_support::real::load_icons_noargs(real_clone);
            let port_ok = unsafe { GUEST_LOAD_ICONS_NOARGS.hooked()(port_clone as *const u32) };
            compare(&mut failures, &format!("{label} icons ok"), real_ok, port_ok);
            compare_snapshots(&mut failures, &format!("{label} icons"), &snapshot(TypeClass::Guest, real_clone), &snapshot(TypeClass::Guest, port_clone));
            icon_runs += 1;
        }

        if flag_address != 0 {
            for flag_value in [0u32, 1u32] {
                save_to_memory::<u32>(flag_address, flag_value);
                let real_clone = clone_type(TypeClass::Guest, live, 0x4444_0000);
                let port_clone = clone_type(TypeClass::Guest, live, 0x4444_0000);
                let real_ok = guest_support::real::load_ai_prefs(real_clone);
                let port_ok = unsafe { GUEST_LOAD_AIPREFS.hooked()(port_clone as *const u32) };
                let label = format!("guest[{index}] aiprefs flag={flag_value}");
                compare(&mut failures, &format!("{label} ok"), real_ok, port_ok);
                compare(&mut failures, &format!("{label} +0x128"), read_u32(real_clone + 0x128), read_u32(port_clone + 0x128));
                ai_runs += 1;
            }
        }
    }
    if let Some(flag) = saved_flag {
        save_to_memory::<u32>(flag_address, flag);
    }
    if shortcut_runs == 0 {
        fail(&mut failures, "the bWalk/bZooRoutine shortcuts copied nothing (the global vectors are empty)".to_string());
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: animations={anim_runs} bs={bs_runs} (shortcut copies {shortcut_runs}) icons={icon_runs} aiprefs={ai_runs}"),
    );
    finish_test(test_name, failures, failure_log)
}

fn staff_support_ai_flag() -> u32 {
    staff_support::ai_mgr_flag_address()
}

/// `ZTGUESTTYPE_LOAD_GLOBAL`.
pub(crate) fn run_ztguesttype_load_global_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGUESTTYPE_LOAD_GLOBAL";
    let mut failures: Vec<String> = Vec::new();
    let flag = guest_support::global_loaded_flag();
    let guests = live_types_of(TypeClass::Guest);
    let Some(&live) = guests.first() else {
        fail(&mut failures, "no live ZTGuestType found".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let original_flag = guest_support::read_byte(flag);
    if original_flag == 0 {
        fail(&mut failures, "boot has not run ZTGuestType::loadGlobalCharacteristics: flag is clear".to_string());
    }
    let addresses = guest_support::global_addresses();
    let original_words: Vec<u32> = addresses.iter().map(|&address| read_u32(address)).collect();
    let vector_headers: Vec<u32> = addresses[addresses.len() - 6..].iter().step_by(3).copied().collect();
    let global_words = addresses.len() - 6;

    let this = clone_type(TypeClass::Guest, live, 0x6f6f_0000);

    warm_pool();
    let before = pool_lengths();
    let real_done = guest_support::real::load_global(this);
    let port_done = unsafe { GUEST_LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) };
    compare(&mut failures, "flag set: both return true", (real_done, port_done), (true, true));
    compare(&mut failures, "flag set: pools untouched", pool_lengths(), before);

    #[derive(Debug, PartialEq)]
    struct Outcome {
        ok: bool,
        globals: Vec<u32>,
        vectors: Vec<(Vec<u32>, u32)>,
        pool_delta: Vec<i64>,
    }
    let mut outcomes: Vec<Outcome> = Vec::new();
    for pole in 0..3 {
        warm_pool();
        save_to_memory::<u8>(flag, 0);
        for (index, &address) in addresses.iter().enumerate() {
            save_to_memory::<u32>(address, if index < global_words { 0x55aa_0000 + index as u32 } else { 0 });
        }
        let before = pool_lengths();
        let ok = if pole < 2 { guest_support::real::load_global(this) } else { unsafe { GUEST_LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) } };
        let after = pool_lengths();
        compare(&mut failures, &format!("pole {pole}: flag set afterwards"), guest_support::read_byte(flag), 1);
        if pole > 0 {
            outcomes.push(Outcome {
                ok,
                globals: addresses[..global_words].iter().map(|&address| read_u32(address)).collect(),
                vectors: vector_headers.iter().map(|&header| decode_vector(header)).collect(),
                pool_delta: before.iter().zip(&after).map(|(before, after)| *after as i64 - *before as i64).collect(),
            });
        }
    }
    compare(&mut failures, "first call", &outcomes[0], &outcomes[1]);
    if outcomes[0].vectors.iter().all(|(elements, _)| elements.is_empty()) {
        fail(&mut failures, "both behaviour vectors came out empty: the config has no BehaviorSet entries".to_string());
    }

    // No config: only the flag is set and the base result is the answer.
    let no_config = clone_type(TypeClass::Guest, live, 0x7070_0000);
    save_to_memory::<u32>(no_config + 0x84, 0);
    let mut no_config_results = Vec::new();
    for pole in 0..2 {
        warm_pool();
        save_to_memory::<u8>(flag, 0);
        for (index, &address) in addresses.iter().enumerate() {
            save_to_memory::<u32>(address, if index < global_words { 0x66bb_0000 + index as u32 } else { 0 });
        }
        let ok = if pole == 0 { guest_support::real::load_global(no_config) } else { unsafe { GUEST_LOAD_GLOBAL_CHARACTERISTICS.hooked()(no_config as *const u32) } };
        no_config_results.push((ok, addresses[..global_words].iter().map(|&address| read_u32(address)).collect::<Vec<u32>>(), guest_support::read_byte(flag)));
    }
    compare(&mut failures, "no config", &no_config_results[0], &no_config_results[1]);

    save_to_memory::<u8>(flag, original_flag);
    for (&address, &word) in addresses.iter().zip(&original_words) {
        save_to_memory::<u32>(address, word);
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: result real={} port={}", outcomes[0].ok, outcomes[1].ok));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPES_SYNTHETIC`: one partial synthetic config per staff/guest/guide class (`ZTStaffType`,
/// `ZTKeeperType`, `ZTMaintType`, `ZTGuideType`, `ZTHelicopterType`, `ZTGuestType`), running real against port
/// over cloned types and comparing return, `getClass` call count, owned containers and full word range.
pub(crate) fn run_ztunittypes_synthetic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "ZTUNITTYPES_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let empty_prefix = VanillaString::from_bytes(b"");
    let install_cfg = |this: u32, words: [u32; 3]| {
        for (i, w) in words.into_iter().enumerate() {
            save_to_memory::<u32>(this + 0x80 + i as u32 * 4, w);
        }
    };
    let mut runs = 0u32;

    // Helper for the 4 staff-family classes that have both `loadCharacteristics` and `loadCharacteristics_noargs`.
    let sickly_global = get_module_base("zoo.exe") as u32 + 0x0023_86f8;
    let original_sickly = read_u32(sickly_global);

    let staff_cases: &[(TypeClass, &str, &str)] = &[
        (
            TypeClass::Staff,
            "ZTStaffType partial",
            "[Characteristics/Strings]\r\n\
             cPlaqueImageName = synth_staff_plaque\r\n\
             [Characteristics/Integers]\r\n\
             cMonthlyCost = 125.0\r\n\
             cIsColorReplaced = 0\r\n",
        ),
        (
            TypeClass::Keeper,
            "ZTKeeperType partial",
            "[Characteristics/Integers]\r\n\
             cSicklyAnimalPct = 25\r\n\
             cDirt = 10\r\n\
             cDirt = 20\r\n",
        ),
        (
            TypeClass::Maint,
            "ZTMaintType partial",
            "[Characteristics/Integers]\r\n\
             cRepairSpeed = 15\r\n",
        ),
        (
            TypeClass::Guide,
            "ZTGuideType partial",
            "[Characteristics/Integers]\r\n\
             cMaxTourSize = 8\r\n\
             cTourDuration = 45\r\n",
        ),
        (
            TypeClass::Helicopter,
            "ZTHelicopterType partial",
            "[Characteristics/Strings]\r\n\
             cLoopSoundName = synth_heli_snd\r\n",
        ),
    ];

    for &(class, label, text) in staff_cases {
        let donor_class = if class == TypeClass::Staff { TypeClass::Keeper } else { class };
        let types = live_types_of(donor_class);
        let Some(&donor) = types.first() else {
            fail(&mut failures, format!("{label}: no live {donor_class:?} donor"));
            continue;
        };
        let synth = SyntheticConfig::new(text);
        let Some(cfg_words) = synth.parse_into_fresh_config() else {
            fail(&mut failures, format!("{label}: attempt failed"));
            continue;
        };

        // 1. noargs
        {
            let (real_this, port_this) = (clone_type(donor_class, donor, 0x5c5c_0000), clone_type(donor_class, donor, 0x5c5c_0000));
            install_cfg(real_this, cfg_words);
            install_cfg(port_this, cfg_words);
            save_to_memory::<u32>(sickly_global, 0x1111_2222);
            take_get_class_calls();
            let real_ret = real_noargs(class, real_this);
            let real_calls = take_get_class_calls();
            let real_sickly = read_u32(sickly_global);

            save_to_memory::<u32>(sickly_global, 0x1111_2222);
            let port_ret = port_noargs(class, port_this);
            let port_calls = take_get_class_calls();
            let port_sickly = read_u32(sickly_global);

            compare(&mut failures, &format!("{label} noargs ret"), real_ret, port_ret);
            compare(&mut failures, &format!("{label} noargs getClass"), real_calls, port_calls);
            compare(&mut failures, &format!("{label} noargs sickly global"), real_sickly, port_sickly);
            compare_snapshots(&mut failures, &format!("{label} noargs"), &snapshot(donor_class, real_this), &snapshot(donor_class, port_this));
            runs += 1;
        }

        // 2. keyed loadCharacteristics (all except Helicopter which has none)
        if class != TypeClass::Helicopter {
            let (real_this, port_this) = (clone_type(donor_class, donor, 0x5d5d_0000), clone_type(donor_class, donor, 0x5d5d_0000));
            install_cfg(real_this, cfg_words);
            install_cfg(port_this, cfg_words);
            save_to_memory::<u32>(sickly_global, 0x3333_4444);
            take_get_class_calls();
            let real_ret = real_load(class, real_this, empty_prefix.as_ptr() as u32, false);
            let real_calls = take_get_class_calls();
            let real_sickly = read_u32(sickly_global);

            save_to_memory::<u32>(sickly_global, 0x3333_4444);
            let port_ret = port_load(class, port_this, empty_prefix.as_ptr() as u32, false);
            let port_calls = take_get_class_calls();
            let port_sickly = read_u32(sickly_global);

            compare(&mut failures, &format!("{label} keyed ret"), real_ret, port_ret);
            compare(&mut failures, &format!("{label} keyed getClass"), real_calls, port_calls);
            compare(&mut failures, &format!("{label} keyed sickly global"), real_sickly, port_sickly);
            compare_snapshots(&mut failures, &format!("{label} keyed"), &snapshot(donor_class, real_this), &snapshot(donor_class, port_this));
            runs += 1;
        }
    }
    save_to_memory::<u32>(sickly_global, original_sickly);

    // 6. ZTGuestType partial config (both noargs and keyed loadCharacteristics).
    let guest_text = "\
        [Characteristics/Integers]\r\n\
        cInitialHappiness = 80\r\n\
        cInitialHunger = 10\r\n\
        cTestFenceChance = 15\r\n\
        cGawkTime = 10\r\n\
        cGawkTime = 20\r\n\
        cIsColorReplaced = 0\r\n\
        [Characteristics/Strings]\r\n";
    let guests = live_types_of(TypeClass::Guest);
    if let Some(&guest_donor) = guests.first() {
        let synth = SyntheticConfig::new(guest_text);
        if let Some(cfg_words) = synth.parse_into_fresh_config() {
            // noargs
            {
                let (real_this, port_this) = (clone_type(TypeClass::Guest, guest_donor, 0x5e5e_0000), clone_type(TypeClass::Guest, guest_donor, 0x5e5e_0000));
                install_cfg(real_this, cfg_words);
                install_cfg(port_this, cfg_words);
                take_get_class_calls();
                let real_ret = real_noargs(TypeClass::Guest, real_this);
                let real_calls = take_get_class_calls();
                let port_ret = port_noargs(TypeClass::Guest, port_this);
                let port_calls = take_get_class_calls();
                compare(&mut failures, "ZTGuestType partial noargs ret", real_ret, port_ret);
                compare(&mut failures, "ZTGuestType partial noargs getClass", real_calls, port_calls);
                compare_snapshots(&mut failures, "ZTGuestType partial noargs", &snapshot(TypeClass::Guest, real_this), &snapshot(TypeClass::Guest, port_this));
                runs += 1;
            }
            // keyed loadCharacteristics
            {
                let (real_this, port_this) = (clone_type(TypeClass::Guest, guest_donor, 0x5f5f_0000), clone_type(TypeClass::Guest, guest_donor, 0x5f5f_0000));
                install_cfg(real_this, cfg_words);
                install_cfg(port_this, cfg_words);
                take_get_class_calls();
                let real_ret = real_load(TypeClass::Guest, real_this, empty_prefix.as_ptr() as u32, false);
                let real_calls = take_get_class_calls();
                let port_ret = port_load(TypeClass::Guest, port_this, empty_prefix.as_ptr() as u32, false);
                let port_calls = take_get_class_calls();
                compare(&mut failures, "ZTGuestType partial keyed ret", real_ret, port_ret);
                compare(&mut failures, "ZTGuestType partial keyed getClass", real_calls, port_calls);
                compare_snapshots(&mut failures, "ZTGuestType partial keyed", &snapshot(TypeClass::Guest, real_this), &snapshot(TypeClass::Guest, port_this));
                runs += 1;
            }
        } else {
            fail(&mut failures, "ZTGuestType partial synthetic config attempt failed".to_string());
        }
    } else {
        fail(&mut failures, "no live ZTGuestType donor".to_string());
    }

    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------
// `ZTUnitType`'s base loaders
// ---------------------------------------------------------------------------

const UNIT_VTABLE_RVA: u32 = 0x0022_e404;
const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;

/// Words in the unit loaders' output that lie inside [`BASE_RANGES`]: the footprints and the trick settings.
const UNIT_EXTRA_WORDS: [u32; 9] = [0xb4, 0xb8, 0xbc, 0xc0, 0xc4, 0xc8, 0x17c, 0x180, 0x184];

/// Every live type of the unit family with a loaded config.
pub(super) fn live_unit_family_types() -> Vec<u32> {
    let animal_vtable = get_module_base("zoo.exe") as u32 + ANIMAL_VTABLE_RVA;
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type = read_u32(slot);
        slot += 4;
        if entity_type != 0 && read_u32(entity_type) == animal_vtable && read_u32(entity_type + 0x84) != 0 {
            types.push(entity_type);
        }
    }
    for class in [TypeClass::Guest, TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide, TypeClass::Helicopter] {
        types.extend(live_types_of(class));
    }
    types
}

/// A standalone `ZTUnitType` built by vanilla's constructor, then seeded and given `live`'s config and identity, behind
/// the fixture vtable. Leaked, as [`clone_type`]'s are.
pub(super) fn clone_unit_type(live: u32, seed: u32) -> u32 {
    let fixture = build_standalone_unit_type(UnitTypeKind::Unit, 0, "", "");
    let this = fixture.address();
    std::mem::forget(fixture);
    for offset in (0..UnitTypeKind::Unit.extent()).step_by(4) {
        if !BASE_RANGES.iter().any(|&(low, high)| offset >= low && offset < high) {
            save_to_memory::<u32>(this + offset, seed.wrapping_add(offset));
        }
    }
    for offset in [0x50u32, 0x80, 0x84, 0x88, 0xb4, 0xb8, 0xbc, 0xc0, 0xc4, 0xc8, 0x128, 0x12c, 0x130, 0x134, 0x17c] {
        save_to_memory::<u32>(this + offset, read_u32(live + offset));
    }
    set_string(this + 0x10, &object_bytes(live + 0x10));
    set_string(this + 0x98, &object_bytes(live + 0x98));
    set_string(this + 0xa4, &object_bytes(live + 0xa4));
    save_to_memory::<u32>(this, class_fixture_vtable(get_module_base("zoo.exe") as u32 + UNIT_VTABLE_RVA));
    this
}

fn unit_snapshot(this: u32) -> (Snapshot, Vec<u32>) {
    let layout = Layout { size_words: UnitTypeKind::Unit.extent() as usize / 4, ranges: BASE_RANGES.to_vec(), strings: BASE_STRINGS.to_vec(), vectors: Vec::new() };
    (snapshot_layout(layout, this), UNIT_EXTRA_WORDS.iter().map(|&offset| read_u32(this + offset)).collect())
}

fn compare_units(failures: &mut Vec<String>, label: &str, real: u32, port: u32) {
    let ((real_snapshot, real_extra), (port_snapshot, port_extra)) = (unit_snapshot(real), unit_snapshot(port));
    compare_snapshots(failures, label, &real_snapshot, &port_snapshot);
    compare(failures, &format!("{label} footprints and trick words"), real_extra, port_extra);
}

/// `ZTUNITTYPE_CONFIG_DETOURS_ENABLED`.
pub(crate) fn run_ztunittype_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    report_wiring(failure_log, "ZTUNITTYPE_CONFIG_DETOURS_ENABLED", unit_support::initialised(), unit_support::detour_status())
}

/// `ZTUNITTYPE_NOARGS_LIVE`.
pub(crate) fn run_ztunittype_noargs_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_NOARGS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (mut runs, mut trues, mut falses) = (0usize, 0usize, 0usize);
    let live = live_unit_family_types();
    for (index, &live_type) in live.iter().enumerate() {
        for names in ALL_NAMES {
            for no_config in [false, true] {
                if no_config && !matches!(names, Names::Live) {
                    continue;
                }
                let real_clone = clone_unit_type(live_type, 0x2c2c_0000);
                let port_clone = clone_unit_type(live_type, 0x2c2c_0000);
                for clone in [real_clone, port_clone] {
                    apply_names(clone, names);
                    if no_config {
                        save_to_memory::<u32>(clone + 0x84, 0);
                    }
                }
                let _ = take_get_class_calls();
                let real_ok = unit_support::with_vanilla(|| unit_support::real::load_noargs(real_clone));
                let real_get_class = take_get_class_calls();
                let port_ok = unsafe { UNIT_LOAD_CHARACTERISTICS_NOARGS.hooked()(port_clone as *const u32) };
                let port_get_class = take_get_class_calls();
                let label = format!("unit[{index}] {names:?} no_config={no_config}");
                compare(&mut failures, &format!("{label} ok"), real_ok, port_ok);
                compare(&mut failures, &format!("{label} getClass"), real_get_class, port_get_class);
                compare_units(&mut failures, &label, real_clone, port_clone);
                runs += 1;
                if real_ok {
                    trues += 1;
                } else {
                    falses += 1;
                }
            }
        }
    }
    if trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: {trues} true, {falses} false"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: {} types, {runs} runs, {trues} true, {falses} false", live.len()));
    finish_test(test_name, failures, failure_log)
}

/// Both poles of `loadCharacteristics` over a pair of clones, twice in a row (the second call reuses the image names).
fn run_unit_load_pair(failures: &mut Vec<String>, label: &str, real_clone: u32, port_clone: u32, prefix: &[u8]) -> bool {
    let real_prefix = VanillaString::from_bytes(prefix);
    let port_prefix = VanillaString::from_bytes(prefix);
    let _ = take_get_class_calls();
    let real: Vec<bool> = (0..2).map(|_| unit_support::with_vanilla(|| unit_support::real::load_characteristics(real_clone, real_prefix.as_ptr() as u32))).collect();
    let real_get_class = take_get_class_calls();
    let port: Vec<bool> = (0..2).map(|_| unsafe { UNIT_LOAD_CHARACTERISTICS.hooked()(port_clone as *const u32, port_prefix.as_ptr() as *const i32, 0) }).collect();
    let port_get_class = take_get_class_calls();
    compare(failures, &format!("{label} results"), &real, &port);
    compare(failures, &format!("{label} getClass"), real_get_class, port_get_class);
    compare_units(failures, label, real_clone, port_clone);
    real[0]
}

/// `ZTUNITTYPE_LOAD_CHARACTERISTICS_LIVE`.
pub(crate) fn run_ztunittype_load_characteristics_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "ZTUNITTYPE_LOAD_CHARACTERISTICS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (mut runs, mut trues, mut falses) = (0usize, 0usize, 0usize);
    let live = live_unit_family_types();
    let Some(&donor) = live.first() else {
        fail(&mut failures, "no live unit-family types".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    for (index, &live_type) in live.iter().enumerate() {
        let default_prefix = [object_bytes(live_type + 0x10), b"/".to_vec()].concat();
        for (prefix_index, prefix) in [Vec::new(), default_prefix, b"NoSuchPrefix/".to_vec()].iter().enumerate() {
            for no_config in [false, true] {
                if no_config && prefix_index != 0 {
                    continue;
                }
                let real_clone = clone_unit_type(live_type, 0x3c3c_0000);
                let port_clone = clone_unit_type(live_type, 0x3c3c_0000);
                if no_config {
                    for clone in [real_clone, port_clone] {
                        save_to_memory::<u32>(clone + 0x84, 0);
                    }
                }
                let label = format!("unit[{index}] prefix={:?} no_config={no_config}", String::from_utf8_lossy(prefix));
                if run_unit_load_pair(&mut failures, &label, real_clone, port_clone, prefix) {
                    trues += 1;
                } else {
                    falses += 1;
                }
                runs += 1;
            }
        }
    }

    let every_key = "[Characteristics/Integers]\r\ncPurchaseCost = 12.5\r\ncNameID = 1234\r\ncHelpID = 1235\r\ncTall = 1\r\ncIconZoom = 3\r\n\
        cFootprintX = 4\r\ncFootprintY = 6\r\ncFootprintZ = 8\r\ncMapFootprint = 3\r\nwalkable = 1\r\nwalkableByTall = 1\r\ncSwims = 1\r\n\
        cSurface = 1\r\ncUnderwater = 1\r\ncOnlyUnderwater = 1\r\ncSkipTrickHappiness = 40\r\ncSkipTrickChance = 50\r\ncDepth = 2\r\n\
        cHeight = 3\r\ncSlowAnimSpeedWater = 80\r\ncMediumAnimSpeedWater = 90\r\ncFastAnimSpeedWater = 110\r\n\
        [Characteristics/Strings]\r\ncInfoImageName = objects/synth/infoimagewithalongname\r\ncListImageName = a\r\n";
    let some_keys = "[Characteristics/Integers]\r\ncPurchaseCost = 7\r\ncTall = 0\r\nwalkable = 2\r\ncFootprintY = 9\r\n\
        cSlowAnimSpeedWater = 0\r\ncDepth = -4\r\n[Characteristics/Strings]\r\ncListImageName = objects/synth/list\r\n";
    let no_strings = "[Characteristics/Integers]\r\ncNameID = 99\r\n";
    let user_type = "[Characteristics/Integers]\r\ncPurchaseCost = 1\r\ncNameID = 19500\r\ncHelpID = 5\r\n";
    let cases = [("every key", every_key), ("some keys", some_keys), ("no strings", no_strings), ("user type", user_type)];

    let counter = get_module_base("zoo.exe") as u32 + 0x0024_3600;
    let original_counter = read_u32(counter);
    let empty_prefix = VanillaString::from_bytes(b"");
    let mut user_runs = 0usize;
    for (case, text) in cases {
        let synth = SyntheticConfig::new(text);
        let Some(config) = synth.parse_into_fresh_config() else {
            fail(&mut failures, format!("{case}: attempt failed"));
            continue;
        };
        let synthetic_clone = |seed: u32| {
            let clone = clone_unit_type(donor, seed);
            for (index, word) in config.into_iter().enumerate() {
                save_to_memory::<u32>(clone + 0x80 + index as u32 * 4, word);
            }
            clone
        };
        run_unit_load_pair(&mut failures, case, synthetic_clone(0x3d3d_0000), synthetic_clone(0x3d3d_0000), b"");
        runs += 1;

        if case != "user type" {
            continue;
        }
        // The type's own id cleared: each pole registers a new zt type name from the same counter value.
        for start in [original_counter, 0x55f0] {
            let (real_clone, port_clone) = (synthetic_clone(0x3d3d_0000), synthetic_clone(0x3d3d_0000));
            for (clone, pole) in [(real_clone, "real"), (port_clone, "port")] {
                save_to_memory::<u32>(clone + 0x7c, 0);
                set_string(clone + 0x98, format!("__openzt_unit_{pole}_{start}").as_bytes());
            }
            let label = format!("user type, new name, counter {start:#x}");
            save_to_memory::<u32>(counter, start);
            let real_ok = unit_support::with_vanilla(|| unit_support::real::load_characteristics(real_clone, empty_prefix.as_ptr() as u32));
            let counter_after_real = read_u32(counter);
            save_to_memory::<u32>(counter, start);
            let port_ok = unsafe { UNIT_LOAD_CHARACTERISTICS.hooked()(port_clone as *const u32, empty_prefix.as_ptr() as *const i32, 0) };
            compare(&mut failures, &format!("{label} ok"), real_ok, port_ok);
            compare(&mut failures, &format!("{label} counter"), counter_after_real, read_u32(counter));
            for offset in [0x7cu32, 0x130, 0x134] {
                compare(&mut failures, &format!("{label} +{offset:#x}"), read_u32(real_clone + offset), read_u32(port_clone + offset));
            }
            // A load under the name the vanilla side registered finds it in the map.
            let found = synthetic_clone(0x3e3e_0000);
            save_to_memory::<u32>(found + 0x7c, 0);
            set_string(found + 0x98, format!("__openzt_unit_real_{start}").as_bytes());
            unsafe { UNIT_LOAD_CHARACTERISTICS.hooked()(found as *const u32, empty_prefix.as_ptr() as *const i32, 0) };
            compare(&mut failures, &format!("{label} found id"), read_u32(real_clone + 0x130), read_u32(found + 0x130));
            user_runs += 1;
        }
    }
    save_to_memory::<u32>(counter, original_counter);

    if trues == 0 || falses == 0 || user_runs == 0 {
        fail(&mut failures, format!("vacuous run: {trues} true, {falses} false, {user_runs} new user types"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: {runs} runs, {trues} true, {falses} false, {user_runs} new user types"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPE_LOAD_GLOBAL`.
pub(crate) fn run_ztunittype_load_global_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_LOAD_GLOBAL";
    let mut failures: Vec<String> = Vec::new();
    let flag = unit_support::global_loaded_flag();
    let Some(&live) = live_unit_family_types().first() else {
        fail(&mut failures, "no live unit-family types".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let this = clone_unit_type(live, 0x6a6a_0000);
    let original_flag = guest_support::read_byte(flag);
    if original_flag == 0 {
        fail(&mut failures, "boot has not run ZTUnitType::loadGlobalCharacteristics: flag is clear".to_string());
    }
    let addresses = unit_support::global_addresses();
    let original_words: Vec<u32> = addresses.iter().map(|&address| read_u32(address)).collect();

    warm_pool();
    let before = pool_lengths();
    let real_done = unit_support::real::load_global(this);
    let port_done = unsafe { UNIT_LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) };
    compare(&mut failures, "flag set: both return true", (real_done, port_done), (true, true));
    compare(&mut failures, "flag set: pools untouched", pool_lengths(), before);

    let mut outcomes: Vec<(bool, Vec<u32>, Vec<i64>)> = Vec::new();
    for pole in 0..3 {
        warm_pool();
        save_to_memory::<u8>(flag, 0);
        for (index, &address) in addresses.iter().enumerate() {
            save_to_memory::<u32>(address, 0x77cc_0000 + index as u32);
        }
        let before = pool_lengths();
        let ok = if pole < 2 {
            unit_support::with_vanilla(|| unit_support::real::load_global(this))
        } else {
            unsafe { UNIT_LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) }
        };
        let after = pool_lengths();
        compare(&mut failures, &format!("pole {pole}: flag set afterwards"), guest_support::read_byte(flag), 1);
        if pole > 0 {
            outcomes.push((
                ok,
                addresses.iter().map(|&address| read_u32(address)).collect(),
                before.iter().zip(&after).map(|(before, after)| *after as i64 - *before as i64).collect(),
            ));
        }
    }
    compare(&mut failures, "first call", &outcomes[0], &outcomes[1]);

    save_to_memory::<u8>(flag, original_flag);
    for (&address, &word) in addresses.iter().zip(&original_words) {
        save_to_memory::<u32>(address, word);
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: result={} globals={:x?}", outcomes[1].0, outcomes[1].1));
    finish_test(test_name, failures, failure_log)
}
