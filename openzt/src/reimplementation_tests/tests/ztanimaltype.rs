//! Live tests for the animal entity-type class (`ztanimaltype.rs`).
//!
//! - `ZTANIMALTYPE_DETOURS_ENABLED`: `ztanimaltype::init()` ran from `reimplementation_tests::init()`, and every detour the
//!   class has is enabled. The class has no detour yet, so only the wiring is checked.
//! - `ZTANIMALTYPE_FIXTURE_LAYOUT_LIVE`: vanilla's constructor and non-deleting destructor run over standalone Rust-owned
//!   memory under three fill patterns. Binds the named fields of the `#[repr(C)]` mirror to what vanilla writes: every
//!   string, category map, vector and pointer the constructor sets sits at the offset the mirror reports, and every other
//!   word of the type keeps its fill.
//! - `ZTANIMALTYPE_REGISTRY_LAYOUT_LIVE` (live zoo): the registry at `0x6386e0` holds a well-formed `map<uint, ZTAnimalType*>`
//!   keyed by each type's `species` field, in ascending key order, every value is a world type with the animal vtable, and
//!   `getTypeFromID` finds each key and misses an absent one.

use std::collections::HashSet;
use std::mem::{offset_of, size_of};

use openzt_detour::generated::ztanimaltype::GET_TYPE_FROM_ID;

use crate::bfentitytype::ZTAnimalType;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, ref_from_memory, ZTString};
use crate::ztanimaltype::live_support::{detour_status, initialised, registry_entries, registry_header};
use crate::ztunittype::live_support::{build_standalone_unit_type, destroy_standalone_unit_type, UnitTypeKind};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{string_state, tree_shape, word, FILL_PATTERNS};

const MAX_FAILURES: usize = 40;
const TYPE_NAME: &str = "openzt_animal_type";
const SUBTYPE_NAME: &str = "x";
const ANIMAL_TYPE_VTABLE_RVA: u32 = 0x0023_0268;

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

fn expect<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, actual: T, expected: T) {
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
        expect(&mut failures, &format!("{label}: getTypeFromID"), unsafe { GET_TYPE_FROM_ID.original()(key as i32) }, ty);
    }
    expect(&mut failures, "getTypeFromID of an absent key", unsafe { GET_TYPE_FROM_ID.original()(missing_probe as i32) }, 0);

    write_battery_marker(failure_log, &format!("{test_name} coverage: types={}", entries.len()));
    finish_test(test_name, failures, failure_log)
}
