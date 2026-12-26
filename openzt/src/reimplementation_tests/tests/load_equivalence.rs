//! `LOAD_EQUIVALENCE_LIVE`: loads the test zoo with the ported `load`/`initAfterLoad` bodies, then twice with those
//! ports switched off (vanilla's own bodies run), and compares every entity's raw memory word by word.
//!
//! The port is loaded twice and vanilla twice, in the order port, vanilla, vanilla, port. A word that differs between
//! the two loads of the same mode holds per-run state (a heap pointer, an id, a tick count, stale heap bytes in padding)
//! and is masked automatically. A word that differs between the port load and vanilla but is stable
//! across the vanilla loads, and is not a pair of live pointers, is a port bug: this is the check that would have caught
//! `ZTScenery::load` resetting every food pile to 0 units.
//!
//! Only the leading bytes of each entity that belong to a known class are compared (see [`span`]); a class with no
//! known size is compared over `BFEntity`'s `0x154` bytes only. Rubble, ambient and overlay entities are recognised by
//! their vtable; their heap-pointer words (the rubble group, the ambient's `Ambients*`) are masked as pointer pairs.

use std::collections::BTreeMap;

use windows::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS};

use crate::{
    bfentity::BFENTITY_SIZE,
    bfoverlay::{BFOVERLAY_SIZE, VTABLE_BFOVERLAY},
    globals::globals,
    reimplementation_tests::{alloc_poison, battery::detour_zoo_main::run_load_live_zoo, harness::finish_test},
    util::get_from_memory,
    ztbuilding::BUILDING_SIZE,
    ztguest::{GUEST_SIZE, GUEST_TYPE_TAG_RVA},
    ztguide::{GUIDE_SIZE, GUIDE_TYPE_TAG_RVA},
    zthelicopter::{HELICOPTER_SIZE, HELICOPTER_TYPE_TAG_RVA},
    ztkeeper::{KEEPER_SIZE, KEEPER_TYPE_TAG_RVA},
    ztmaint::{MAINT_SIZE, MAINT_TYPE_TAG_RVA},
    ztmegatilemgr::entity_type_matches,
    ztambient::{VTABLE_ZTAMBIENT, ZTAMBIENT_SIZE},
    ztpath::ZTPATH_SIZE,
    ztrubble::{VTABLE_ZTRUBBLE, ZTRUBBLE_SIZE},
    ztscenery::ZTSCENERY_SIZE,
    ztstaff::{STAFF_SIZE, STAFF_TYPE_TAG_RVA},
    zttankfilter::{TANK_FILTER_TYPE_TAG_RVA, ZTTANKFILTER_SIZE},
    ztunit::{UNIT_SIZE, UNIT_TYPE_TAG_RVA},
};

const ENTITY_TYPE_OFFSET: u32 = 0x128;
/// The game RNG state every load starts from, so a difference in what the ports and vanilla draw shows up as a difference in the result.
const LOAD_RNG_SEED: u32 = 0x00c0_ffee;
const MAX_REPORTED: usize = 40;

/// The modules whose `LOAD`/`INIT_AFTER_LOAD` ports run during a zoo load of entities.
const ENTITY_MODULES: &[&str] = &[
    "bfentity", "bfoverlay", "bfunit", "ztambient", "ztanimal", "ztbuilding", "ztguest", "ztguide", "zthelicopter", "ztkeeper", "ztmaint", "ztpath", "ztrubble", "zttankfilter",
    "ztscenery", "ztstaff", "ztunit",
];
const LOAD_NAMES: &[&str] = &["LOAD", "INIT_AFTER_LOAD", "BUILDING_INIT_AFTER_LOAD"];

/// `(label, tag rva, size)`: every class whose size is known. An entity is compared over the largest size among the
/// classes it belongs to, labelled with that class.
const CLASSES: &[(&str, u32, u32)] = &[
    ("ZTScenery", 0x0023_8670, ZTSCENERY_SIZE as u32),
    ("ZTBuilding", 0x0023_8680, BUILDING_SIZE),
    ("ZTPath", 0x0023_86a0, ZTPATH_SIZE as u32),
    // `ZTFood` adds nothing past `ZTScenery`.
    ("ZTFood", 0x0023_86c0, ZTSCENERY_SIZE as u32),
    ("ZTUnit", UNIT_TYPE_TAG_RVA, UNIT_SIZE),
    ("ZTAnimal", crate::ztanimal::ANIMAL_TYPE_TAG_RVA, crate::ztanimal::ANIMAL_SIZE),
    ("ZTGuest", GUEST_TYPE_TAG_RVA, GUEST_SIZE),
    ("ZTStaff", STAFF_TYPE_TAG_RVA, STAFF_SIZE),
    ("ZTKeeper", KEEPER_TYPE_TAG_RVA, KEEPER_SIZE),
    ("ZTMaint", MAINT_TYPE_TAG_RVA, MAINT_SIZE),
    ("ZTGuide", GUIDE_TYPE_TAG_RVA, GUIDE_SIZE),
    ("ZTHelicopter", HELICOPTER_TYPE_TAG_RVA, HELICOPTER_SIZE),
    ("ZTTankFilter", TANK_FILTER_TYPE_TAG_RVA, ZTTANKFILTER_SIZE as u32),
];

/// Classes with no known type tag, recognised by the entity's own vtable.
const VTABLE_CLASSES: &[(&str, u32, u32)] = &[
    ("ZTRubble", VTABLE_ZTRUBBLE, ZTRUBBLE_SIZE as u32),
    ("ZTAmbient", VTABLE_ZTAMBIENT, ZTAMBIENT_SIZE as u32),
    ("BFOverlay", VTABLE_BFOVERLAY, BFOVERLAY_SIZE as u32),
];

fn span(entity: u32) -> (&'static str, u32) {
    let mut best = ("BFEntity", BFENTITY_SIZE as u32);
    let vtable = get_from_memory::<u32>(entity);
    for &(label, class_vtable, size) in VTABLE_CLASSES {
        if vtable == class_vtable && size > best.1 {
            best = (label, size);
        }
    }
    for &(label, tag_rva, size) in CLASSES {
        if size > best.1 && unsafe { entity_type_matches(entity, tag_rva) } {
            best = (label, size);
        }
    }
    best
}

struct Snapshot {
    entities: Vec<Option<(u32, &'static str, Vec<u8>)>>,
}

fn snapshot() -> Snapshot {
    let world = globals().ztworldmgr();
    let entities = (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .map(|entity| {
            if entity == 0 || get_from_memory::<u32>(entity + ENTITY_TYPE_OFFSET) == 0 {
                return None;
            }
            let (label, size) = span(entity);
            let bytes = unsafe { std::slice::from_raw_parts(entity as *const u8, size as usize) }.to_vec();
            Some((get_from_memory::<u32>(entity + ENTITY_TYPE_OFFSET), label, bytes))
        })
        .collect();
    Snapshot { entities }
}

/// The type name of the entity now in world slot `index` (the zoo as the final port load left it).
fn current_type_name(index: usize) -> String {
    let world = globals().ztworldmgr();
    let entity = get_from_memory::<u32>(world.entity_array_start() + 4 * index as u32);
    if entity == 0 {
        return "?".to_string();
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE_OFFSET);
    let (begin, end): (u32, u32) = (get_from_memory(entity_type + 0xa4), get_from_memory(entity_type + 0xa8));
    if entity_type == 0 || end < begin || end - begin > 64 {
        return "?".to_string();
    }
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }).into_owned()
}

pub(super) fn points_into_memory(value: u32) -> bool {
    if value < 0x10000 {
        return false;
    }
    let mut info = MEMORY_BASIC_INFORMATION::default();
    let got = unsafe { VirtualQuery(Some(value as *const _), &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
    got != 0 && info.State.0 == 0x1000 && (info.Protect & (PAGE_NOACCESS | PAGE_GUARD)).0 == 0
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// `LOAD_EQUIVALENCE_LIVE`.
pub(crate) fn run_load_equivalence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LOAD_EQUIVALENCE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let select = |path: &str, name: &str| {
        LOAD_NAMES.contains(&name) && ENTITY_MODULES.iter().any(|module| path.contains(&format!("::{module}::")) || path.ends_with(&format!("::{module}")))
    };
    let switched = crate::detour_toggles::set_enabled(true, select);
    if switched.is_empty() {
        failures.push("no load detours registered".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    for &name in LOAD_NAMES {
        if !switched.iter().any(|entry| entry.ends_with(&format!("::{name}"))) {
            failures.push(format!("no load detour matched name {name:?}"));
        }
    }
    for &module in ENTITY_MODULES {
        if !switched.iter().any(|entry| entry.contains(&format!("::{module}::"))) {
            failures.push(format!("no load detour matched module {module:?}"));
        }
    }

    let reload = |ports_on: bool, failures: &mut Vec<String>| -> Option<Snapshot> {
        crate::detour_toggles::set_enabled(ports_on, select);
        alloc_poison::set_poison(true);
        super::ztguide::pin_rng(LOAD_RNG_SEED);
        let loaded = run_load_live_zoo(&mut None);
        alloc_poison::set_poison(false);
        crate::detour_toggles::set_enabled(true, select);
        if !loaded {
            failures.push(format!("reload failed (ports {})", if ports_on { "on" } else { "off" }));
            return None;
        }
        Some(snapshot())
    };

    // The last load is a port load, which leaves the zoo as every other test expects it.
    let port_first = reload(true, &mut failures);
    let vanilla_first = reload(false, &mut failures);
    let vanilla_second = reload(false, &mut failures);
    let port_second = reload(true, &mut failures);

    if let (Some(port_first), Some(vanilla_first), Some(vanilla_second), Some(port_second)) = (port_first, vanilla_first, vanilla_second, port_second) {
        compare(&[&port_first, &port_second], &[&vanilla_first, &vanilla_second], &mut failures);
    }
    finish_test(test_name, failures, failure_log)
}

fn compare(port: &[&Snapshot; 2], vanilla: &[&Snapshot; 2], failures: &mut Vec<String>) {
    let lengths = [port[0].entities.len(), port[1].entities.len(), vanilla[0].entities.len(), vanilla[1].entities.len()];
    if lengths.iter().any(|&length| length != lengths[0]) {
        failures.push(format!("entity array lengths differ across loads: port {} {}, vanilla {} {}", lengths[0], lengths[1], lengths[2], lengths[3]));
        return;
    }
    // (label, offset) -> (count, first entity index, port word, vanilla word)
    let mut mismatches: BTreeMap<(&'static str, usize), (usize, usize, u32, u32)> = BTreeMap::new();
    let (mut compared, mut masked_unstable, mut masked_pointers) = (0usize, 0usize, 0usize);
    for index in 0..lengths[0] {
        let slots = [&port[0].entities[index], &port[1].entities[index], &vanilla[0].entities[index], &vanilla[1].entities[index]];
        let [Some((port_type, label, p1)), Some((_, _, p2)), Some((vanilla_type, _, v1)), Some((_, _, v2))] = slots else {
            if slots.iter().any(|slot| slot.is_some() != slots[0].is_some()) {
                failures.push(format!("entity slot {index}: present in {:?} of the port, port, vanilla, vanilla loads", slots.map(|slot| slot.is_some())));
            }
            continue;
        };
        if port_type != vanilla_type {
            failures.push(format!("entity slot {index}: type {port_type:#x} in the port load, {vanilla_type:#x} in the vanilla load"));
            continue;
        }
        compared += 1;
        for offset in (0..p1.len() & !3).step_by(4) {
            let (port_word, vanilla_word) = (word(p1, offset), word(v1, offset));
            if port_word != word(p2, offset) || vanilla_word != word(v2, offset) {
                masked_unstable += 1;
            } else if port_word != vanilla_word {
                if points_into_memory(port_word) && points_into_memory(vanilla_word) {
                    masked_pointers += 1;
                } else {
                    mismatches.entry((label, offset)).or_insert((0, index, port_word, vanilla_word)).0 += 1;
                }
            }
        }
    }
    tracing::info!("LOAD_EQUIVALENCE_LIVE: compared {compared} entities, masked {masked_unstable} per-run words and {masked_pointers} pointer pairs");
    for ((label, offset), (count, index, port_word, vanilla_word)) in mismatches.into_iter().take(MAX_REPORTED) {
        failures.push(format!("{label} +{offset:#x}: port {port_word:#010x} vanilla {vanilla_word:#010x} ({count} entities, first slot {index} {:?})", current_type_name(index)));
    }
    if compared == 0 {
        failures.push("no entities compared".to_string());
    }
}

/// Whether a word can be a pointer: it, or the byte before it (a one-past-the-end pointer), is readable memory. Two
/// differing words that both pass are the two sides' own allocations; a differing number fails the comparison.
pub(crate) fn strict_pointer(value: u32) -> bool {
    points_into_memory(value) || points_into_memory(value.wrapping_sub(1))
}
