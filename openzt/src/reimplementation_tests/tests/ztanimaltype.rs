//! Live tests for the animal entity-type class (`ztanimaltype.rs`).
//!
//! - `ZTANIMALTYPE_DETOURS_ENABLED`: `ztanimaltype::init()` ran from `reimplementation_tests::init()`, and every detour the
//!   class has (the three class-tag slots and the six one-word getters) is enabled.
//! - `ZTANIMALTYPE_FIXTURE_LAYOUT_LIVE`: vanilla's constructor and non-deleting destructor run over standalone Rust-owned
//!   memory under three fill patterns. Binds the named fields of the `#[repr(C)]` mirror to what vanilla writes: every
//!   string, category map, vector and pointer the constructor sets sits at the offset the mirror reports, and every other
//!   word of the type keeps its fill.
//! - `ZTANIMALTYPE_READERS`: the six getters over a standalone fixture under three fills and a grid of word values, real
//!   vanilla against the port and against the field each reads; the reads leave the type untouched.
//! - `ZTANIMALTYPE_CLASS_SLOTS`: `getClass`, `isClass` and `isCastClass` over a fixture with the animal vtable, real
//!   vanilla against the port, with the expected answer worked out from the hierarchy (the animal and `ZTUnitType` tags).
//! - `ZTANIMALTYPE_REGISTRY_LAYOUT_LIVE` (live zoo): the registry at `0x6386e0` holds a well-formed `map<uint, ZTAnimalType*>`
//!   keyed by each type's `species` field, in ascending key order, every value is a world type with the animal vtable, and
//!   `getTypeFromID` finds each key and misses an absent one.
//! - `ZTANIMALTYPE_SLOTS_LIVE` (live zoo): all nine detoured entries over every type in the registry, real against the
//!   port and against the field or hierarchy answer.
//!
//! The registry and factory tests are in `ztanimaltype_registry.rs`.

use std::collections::HashSet;
use std::mem::{offset_of, size_of};

use openzt_detour::generated::ztanimaltype::{
    GET_CATEGORY_LIST, GET_CLASS, GET_MAX_WATER_DEPTH, GET_MIN_WATER_DEPTH, GET_SPECIES_ID, GET_SUITABILITY_ATTRIB1, GET_SUITABILITY_ATTRIB2, IS_CAST_CLASS,
    IS_CLASS,
};

use crate::bfentitytype::ZTAnimalType;
use crate::bfunittype::CLASS_TAG_RVA as UNIT_CLASS_TAG_RVA;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, ref_from_memory, save_to_memory, ZTString};
use crate::vanilla_string::object_bytes;
use crate::ztanimaltype::live_support::{detour_status, initialised, real, registry_entries, registry_header};
use crate::ztanimaltype::class_tag;
use crate::ztunittype::live_support::{build_standalone_unit_type, destroy_standalone_unit_type, UnitTypeKind};
use crate::ztunittypes::{class_tag as unit_type_class_tag, TypeClass};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{string_state, tree_shape, word, FILL_PATTERNS};
use super::bfunittype::string_object;

const MAX_FAILURES: usize = 40;
const TYPE_NAME: &str = "openzt_animal_type";
const SUBTYPE_NAME: &str = "x";
const ANIMAL_TYPE_VTABLE_RVA: u32 = 0x0023_0268;

pub(super) fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

pub(super) fn expect<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, actual: T, expected: T) {
    if actual != expected {
        fail(failures, format!("{label}: got {actual:?}, expected {expected:?}"));
    }
}

fn expect_empty_string(failures: &mut Vec<String>, label: &str, slot: u32) {
    let (bytes, capacity, terminated) = string_state(slot);
    if !bytes.is_empty() || capacity == 0 || !terminated {
        fail(failures, format!("{label}: expected an empty terminated string with a buffer, got bytes={bytes:?} capacity={capacity} terminated={terminated}"));
    }
}

/// `ZTANIMALTYPE_DETOURS_ENABLED`
pub(crate) fn run_ztanimaltype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_DETOURS_ENABLED";
    let mut failures: Vec<String> = Vec::new();
    if !initialised() {
        failures.push("ztanimaltype::init() was not called".to_string());
    }
    let disabled: Vec<&'static str> = detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    finish_test(test_name, failures, failure_log)
}

/// Offsets (`start..end`) the constructor writes past `ZTUnitType`'s own `0x1b4` bytes; every other word keeps its fill.
const CONSTRUCTED: [(u32, u32); 10] = [
    (0x1b4, 0x1c0),
    (0x1c0, 0x1cc),
    (0x1cc, 0x1d8),
    (0x1d8, 0x1e4),
    (0x1f8, 0x1fc),
    (0x2c0, 0x2f0),
    (0x3bc, 0x3c8),
    (0x410, 0x41c),
    (0x450, 0x484),
    (0x484, 0x49c),
];

fn is_constructed(offset: u32) -> bool {
    CONSTRUCTED.iter().any(|&(start, end)| offset >= start && offset < end)
}

fn check_constructed_part(failures: &mut Vec<String>, label: &str, this: u32, fill: u32) {
    for (what, offset) in [
        ("family name", offset_of!(ZTAnimalType, family_name)),
        ("genus name", offset_of!(ZTAnimalType, genus_name)),
        ("string +0x1cc", offset_of!(ZTAnimalType, unknown_string_1cc)),
        ("ambients name", offset_of!(ZTAnimalType, ambients_name)),
        ("plaque image name", offset_of!(ZTAnimalType, plaque_image_name)),
        ("general info text name", offset_of!(ZTAnimalType, general_info_text_name)),
        ("pref icon", offset_of!(ZTAnimalType, pref_icon)),
        ("anim root", offset_of!(ZTAnimalType, anim_root)),
    ] {
        expect_empty_string(failures, &format!("{label}: {what}"), this + offset as u32);
    }
    for (what, offset) in [
        ("compatible animals", offset_of!(ZTAnimalType, compatible_animals)),
        ("suitable objects", offset_of!(ZTAnimalType, suitable_objects)),
        ("compatible terrain", offset_of!(ZTAnimalType, compatible_terrain)),
    ] {
        expect(failures, &format!("{label}: {what} is an empty tree"), tree_shape(this + offset as u32), (0, true, true));
    }
    for (what, offset) in [
        ("box footprint x", offset_of!(ZTAnimalType, box_footprint)),
        ("box footprint y", offset_of!(ZTAnimalType, box_footprint) + 4),
        ("box footprint z", offset_of!(ZTAnimalType, box_footprint) + 8),
        ("era", offset_of!(ZTAnimalType, era)),
        ("prey begin", offset_of!(ZTAnimalType, prey)),
        ("prey end", offset_of!(ZTAnimalType, prey) + 4),
        ("prey cap", offset_of!(ZTAnimalType, prey) + 8),
        ("egg footprint x", offset_of!(ZTAnimalType, egg_footprint)),
        ("egg footprint y", offset_of!(ZTAnimalType, egg_footprint) + 4),
        ("egg footprint z", offset_of!(ZTAnimalType, egg_footprint) + 8),
        ("pref icon id", offset_of!(ZTAnimalType, pref_icon_id)),
        ("box idle anim", offset_of!(ZTAnimalType, box_idle_anim)),
        ("egg idle anim", offset_of!(ZTAnimalType, egg_idle_anim)),
        ("prey names", offset_of!(ZTAnimalType, prey_names)),
        ("pref icon id names", offset_of!(ZTAnimalType, pref_icon_id_names)),
        ("compatible animals names", offset_of!(ZTAnimalType, compatible_animals_names)),
        ("suitable objects names", offset_of!(ZTAnimalType, suitable_objects_names)),
    ] {
        expect(failures, &format!("{label}: {what}"), word(this + offset as u32), 0);
    }
    expect(failures, &format!("{label}: movable byte"), get_from_memory::<u8>(this + 0x55), 1);

    for offset in (0x1b4..size_of::<ZTAnimalType>() as u32).step_by(4) {
        if !is_constructed(offset) {
            expect(failures, &format!("{label}: word +{offset:#x} untouched"), word(this + offset), fill);
        }
    }

    let animal = unsafe { ref_from_memory::<ZTAnimalType>(this) };
    expect(failures, &format!("{label}: mirror family name"), animal.family_name.copy_to_string(), String::new());
    expect(failures, &format!("{label}: mirror anim root"), animal.anim_root.copy_to_string(), String::new());
    expect(failures, &format!("{label}: mirror prey begin"), animal.prey.begin, 0);
    expect(failures, &format!("{label}: mirror family untouched"), animal.family as u32, fill);
    expect(failures, &format!("{label}: mirror species untouched"), animal.species as u32, fill);
    expect(failures, &format!("{label}: mirror keep moving untouched"), word(this + offset_of!(ZTAnimalType, keep_moving) as u32), fill);
}

/// `ZTANIMALTYPE_FIXTURE_LAYOUT_LIVE`
pub(crate) fn run_ztanimaltype_fixture_layout_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_FIXTURE_LAYOUT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    expect(&mut failures, "mirror size", size_of::<ZTAnimalType>(), UnitTypeKind::Animal.extent() as usize);

    let mut runs = 0u32;
    for fill in FILL_PATTERNS {
        let label = format!("fill={fill:#x}");
        let before = pool_lengths();
        let fixture = build_standalone_unit_type(UnitTypeKind::Animal, fill, TYPE_NAME, SUBTYPE_NAME);
        let this = fixture.address();

        expect(&mut failures, &format!("{label}: vtable"), word(this), get_module_base("zoo.exe") as u32 + ANIMAL_TYPE_VTABLE_RVA);
        expect(&mut failures, &format!("{label}: guard intact after construction"), fixture.guard_intact(), true);
        check_constructed_part(&mut failures, &label, this, fill);

        let guard_intact = destroy_standalone_unit_type(fixture);
        expect(&mut failures, &format!("{label}: pool freelists balanced"), pool_lengths(), before);
        expect(&mut failures, &format!("{label}: guard intact after destruction"), guard_intact, true);
        runs += 1;
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: constructions={runs}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_REGISTRY_LAYOUT_LIVE`
pub(crate) fn run_ztanimaltype_registry_layout_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_REGISTRY_LAYOUT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let animal_vtable = get_module_base("zoo.exe") as u32 + ANIMAL_TYPE_VTABLE_RVA;

    let (head, size) = registry_header();
    if head == 0 {
        fail(&mut failures, "registry head node is null".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    expect(&mut failures, "head node colour (red)", get_from_memory::<u8>(head), 0);

    let entries = registry_entries();
    expect(&mut failures, "element count matches the walk", size as usize, entries.len());
    if entries.is_empty() {
        fail(&mut failures, "vacuous run: the registry is empty".to_string());
    }

    let world = globals().ztworldmgr();
    let mut world_types: HashSet<u32> = HashSet::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        world_types.insert(get_from_memory::<u32>(slot));
        slot += 4;
    }

    let mut missing_probe = 0x7fff_ffffu32;
    while entries.iter().any(|&(key, _)| key == missing_probe) {
        missing_probe += 1;
    }

    let mut previous_key: Option<u32> = None;
    for &(key, ty) in &entries {
        let label = format!("key {key:#x} type {ty:#x}");
        if let Some(previous) = previous_key {
            if key <= previous {
                fail(&mut failures, format!("{label}: key does not ascend past {previous:#x}"));
            }
        }
        previous_key = Some(key);
        expect(&mut failures, &format!("{label}: vtable"), get_from_memory::<u32>(ty), animal_vtable);
        expect(&mut failures, &format!("{label}: species field is the key"), unsafe { ref_from_memory::<ZTAnimalType>(ty) }.species as u32, key);
        if !world_types.contains(&ty) {
            fail(&mut failures, format!("{label}: not one of the world's entity types"));
        }
        expect(&mut failures, &format!("{label}: getTypeFromID"), real::get_type_from_id(key), ty);
    }
    expect(&mut failures, "getTypeFromID of an absent key", real::get_type_from_id(missing_probe), 0);

    write_battery_marker(failure_log, &format!("{test_name} coverage: types={}", entries.len()));
    finish_test(test_name, failures, failure_log)
}

const CATEGORY_LIST_OFFSET: u32 = offset_of!(ZTAnimalType, compatible_animals) as u32;
const FAMILY_OFFSET: u32 = offset_of!(ZTAnimalType, family) as u32;
const GENUS_OFFSET: u32 = offset_of!(ZTAnimalType, genus) as u32;
const SPECIES_OFFSET: u32 = offset_of!(ZTAnimalType, species) as u32;
const MIN_DEPTH_OFFSET: u32 = offset_of!(ZTAnimalType, depth_min) as u32;
const MAX_DEPTH_OFFSET: u32 = offset_of!(ZTAnimalType, depth_max) as u32;

/// Real vanilla, the port at the vanilla address, and the expected answer, for each of the six getters on `this`.
fn getter_answers(this: u32) -> [(&'static str, u32, u32, u32); 6] {
    let pointer = this as *const u32;
    unsafe {
        [
            ("getCategoryList", real::get_category_list(this), GET_CATEGORY_LIST.hooked()(pointer) as u32, this + CATEGORY_LIST_OFFSET),
            ("getSpeciesID", real::get_species_id(this), GET_SPECIES_ID.hooked()(pointer), get_from_memory(this + SPECIES_OFFSET)),
            ("getMinWaterDepth", real::get_min_water_depth(this), GET_MIN_WATER_DEPTH.hooked()(pointer), get_from_memory(this + MIN_DEPTH_OFFSET)),
            ("getMaxWaterDepth", real::get_max_water_depth(this), GET_MAX_WATER_DEPTH.hooked()(pointer), get_from_memory(this + MAX_DEPTH_OFFSET)),
            ("getSuitabilityAttrib1", real::get_suitability_attrib1(this), GET_SUITABILITY_ATTRIB1.hooked()(pointer), get_from_memory(this + GENUS_OFFSET)),
            ("getSuitabilityAttrib2", real::get_suitability_attrib2(this), GET_SUITABILITY_ATTRIB2.hooked()(pointer), get_from_memory(this + FAMILY_OFFSET)),
        ]
    }
}

fn check_getters(failures: &mut Vec<String>, label: &str, this: u32) {
    for (name, real_answer, port_answer, expected) in getter_answers(this) {
        expect(failures, &format!("{label} {name} real"), real_answer, expected);
        expect(failures, &format!("{label} {name} port"), port_answer, expected);
    }
}

/// Values for the five words the getters read: zero, small, a depth-like value, negative and the extremes.
const WORD_VALUES: [u32; 7] = [0, 1, 7, 100, 0xffff_ffff, 0x8000_0000, 0x7fff_ffff];

fn snapshot(this: u32, bytes: u32) -> Vec<u32> {
    (0..bytes / 4).map(|index| word(this + index * 4)).collect()
}

/// `ZTANIMALTYPE_READERS`
pub(crate) fn run_ztanimaltype_readers_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_READERS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let extent = UnitTypeKind::Animal.extent();
    let mut runs = 0u32;
    for fill in FILL_PATTERNS {
        let fixture = build_standalone_unit_type(UnitTypeKind::Animal, fill, TYPE_NAME, SUBTYPE_NAME);
        let this = fixture.address();

        let before = snapshot(this, extent);
        check_getters(&mut failures, &format!("fill={fill:#x} as constructed"), this);
        expect(&mut failures, &format!("fill={fill:#x} readers leave the type untouched"), snapshot(this, extent), before);
        runs += 1;

        // A different value in each of the five words, rotated through the grid, so a getter that read a neighbour's word fails.
        for rotation in 0..WORD_VALUES.len() {
            for (index, offset) in [FAMILY_OFFSET, GENUS_OFFSET, SPECIES_OFFSET, MIN_DEPTH_OFFSET, MAX_DEPTH_OFFSET].into_iter().enumerate() {
                save_to_memory::<u32>(this + offset, WORD_VALUES[(rotation + index) % WORD_VALUES.len()]);
            }
            check_getters(&mut failures, &format!("fill={fill:#x} rotation={rotation}"), this);
            runs += 1;
        }

        let guard_intact = destroy_standalone_unit_type(fixture);
        expect(&mut failures, &format!("fill={fill:#x} guard intact after destruction"), guard_intact, true);
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

fn unit_tag() -> u32 {
    get_module_base("zoo.exe") as u32 + UNIT_CLASS_TAG_RVA
}

/// Name probes for `isClass`: every tag's text, plus near misses of the animal tag.
fn name_probes() -> Vec<(String, Vec<u8>, u32)> {
    let own = object_bytes(class_tag());
    let mut probes: Vec<(String, Vec<u8>)> = vec![("animal tag text".to_string(), own.clone()), ("ZTUnit tag text".to_string(), object_bytes(unit_tag()))];
    probes.extend(TypeClass::ALL.iter().map(|&class| (format!("{class:?} type tag text"), object_bytes(unit_type_class_tag(class)))));
    probes.push(("empty".to_string(), Vec::new()));
    probes.push(("unrelated".to_string(), b"x".to_vec()));
    let mut longer = own.clone();
    longer.push(b'x');
    let mut shorter = own.clone();
    shorter.pop();
    let mut altered = own.clone();
    if let Some(last) = altered.last_mut() {
        *last ^= 1;
    }
    probes.push(("animal tag plus a byte".to_string(), longer));
    probes.push(("animal tag minus a byte".to_string(), shorter));
    probes.push(("animal tag with the last byte changed".to_string(), altered));
    probes
        .into_iter()
        .map(|(label, text)| {
            let object = string_object(&text);
            (label, text, object)
        })
        .collect()
}

/// Tag objects, a copy of the animal tag's content, null and garbage, for `isCastClass`.
fn cast_probes() -> Vec<(String, u32)> {
    let mut probes: Vec<(String, u32)> = vec![("animal tag object".to_string(), class_tag()), ("ZTUnit tag object".to_string(), unit_tag())];
    probes.extend(TypeClass::ALL.iter().map(|&class| (format!("{class:?} type tag object"), unit_type_class_tag(class))));
    probes.push(("copy of animal tag".to_string(), string_object(&object_bytes(class_tag()))));
    probes.push(("null".to_string(), 0));
    probes.push(("garbage".to_string(), 0x1234_5678));
    probes
}

/// Compares the three class-tag slots on `this` between real vanilla and the port, and against the hierarchy (the animal
/// tag and the `ZTUnitType` tag answer true). Returns how many `isClass`/`isCastClass` answers were true and false.
fn probe_class_slots(failures: &mut Vec<String>, label: &str, this: u32, names: &[(String, Vec<u8>, u32)], casts: &[(String, u32)]) -> (u32, u32) {
    let (mut trues, mut falses) = (0u32, 0u32);
    let pointer = this as *const u32;
    let (real_class, port_class) = (real::get_class(this), unsafe { GET_CLASS.hooked()(pointer) } as u32);
    expect(failures, &format!("{label} getClass real"), real_class, class_tag());
    expect(failures, &format!("{label} getClass port"), port_class, class_tag());

    let tag_texts = [object_bytes(class_tag()), object_bytes(unit_tag())];
    for (name_label, text, object) in names {
        let real_answer = real::is_class(this, *object);
        let port_answer = unsafe { IS_CLASS.hooked()(pointer, *object as *const i8) };
        let expected = tag_texts.contains(text) as u32;
        expect(failures, &format!("{label} isClass({name_label}) real"), real_answer, expected);
        expect(failures, &format!("{label} isClass({name_label}) port"), port_answer, expected);
        if port_answer == 1 {
            trues += 1;
        } else {
            falses += 1;
        }
    }
    let tag_objects = [class_tag(), unit_tag()];
    for (cast_label, candidate) in casts {
        let real_answer = real::is_cast_class(this, *candidate);
        let port_answer = unsafe { IS_CAST_CLASS.hooked()(pointer, *candidate as *const i8) };
        let expected = tag_objects.contains(candidate) as u32;
        expect(failures, &format!("{label} isCastClass({cast_label}) real"), real_answer, expected);
        expect(failures, &format!("{label} isCastClass({cast_label}) port"), port_answer, expected);
        if port_answer == 1 {
            trues += 1;
        } else {
            falses += 1;
        }
    }
    (trues, falses)
}

/// `ZTANIMALTYPE_CLASS_SLOTS`
pub(crate) fn run_ztanimaltype_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (names, casts) = (name_probes(), cast_probes());
    let (mut trues, mut falses) = (0u32, 0u32);
    for fill in FILL_PATTERNS {
        let fixture = build_standalone_unit_type(UnitTypeKind::Animal, fill, TYPE_NAME, SUBTYPE_NAME);
        let (class_trues, class_falses) = probe_class_slots(&mut failures, &format!("fill={fill:#x}"), fixture.address(), &names, &casts);
        trues += class_trues;
        falses += class_falses;
        expect(&mut failures, &format!("fill={fill:#x} guard intact after destruction"), destroy_standalone_unit_type(fixture), true);
    }
    if trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: true answers={trues} false answers={falses}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: true={trues} false={falses}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_SLOTS_LIVE`: read-only on the types, so the real ones are used directly.
pub(crate) fn run_ztanimaltype_slots_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_SLOTS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let (names, casts) = (name_probes(), cast_probes());

    let entries = registry_entries();
    if entries.is_empty() {
        fail(&mut failures, "vacuous run: the registry is empty".to_string());
    }
    let (mut trues, mut falses) = (0u32, 0u32);
    let (mut species, mut depths): (HashSet<u32>, HashSet<(u32, u32)>) = (HashSet::new(), HashSet::new());
    for &(key, ty) in &entries {
        let label = format!("key {key:#x} type {ty:#x}");
        check_getters(&mut failures, &label, ty);
        expect(&mut failures, &format!("{label} getSpeciesID is the key"), real::get_species_id(ty), key);
        let (class_trues, class_falses) = probe_class_slots(&mut failures, &label, ty, &names, &casts);
        trues += class_trues;
        falses += class_falses;
        species.insert(key);
        depths.insert((get_from_memory(ty + MIN_DEPTH_OFFSET), get_from_memory(ty + MAX_DEPTH_OFFSET)));
    }
    if depths.len() < 2 {
        fail(&mut failures, format!("vacuous run: every type has the same water depths {depths:?}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} depth pairs={} true={trues} false={falses}", species.len(), depths.len()));
    finish_test(test_name, failures, failure_log)
}
