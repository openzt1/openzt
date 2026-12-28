//! Live tests for the guest and staff entity-type classes (`ztunittypes.rs`).
//!
//! - `ZT<CLASS>TYPE_DETOURS_ENABLED` (six): `ztunittypes::init()` ran from `reimplementation_tests::init()`, and every detour
//!   the class has (`getClass`, `isClass`, `isCastClass`) is enabled.
//! - `ZTUNITTYPES_CLASS_SLOTS`: the three class-tag slots of each class over a standalone fixture with the class's real
//!   vtable, real vanilla against the port, with the expected answer worked out from the class hierarchy.
//! - `ZTUNITTYPES_CLASS_SLOTS_LIVE`: the same probes over every guest and staff type of the live zoo.
//! - `ZTUNITTYPES_CREATE_ENTITY_LIVE`: `createEntity` of each class over the live zoo's types, real against the port, the
//!   two entities compared over every word the entity constructor writes, then destroyed through their class's destructor.
//! - `ZTUNITTYPES_STAFF_ROOTS` / `ZTUNITTYPES_STAFF_ROOTS_LIVE`: `ZTStaffType::getAnimRoot`/`getSoundRoot` over fixtures of
//!   every staff class and over the live staff types, real against the port.
//! - `ZTUNITTYPES_CHANGE_CHARACTERISTIC` / `ZTUNITTYPES_CHANGE_CHARACTERISTIC_LIVE`: `changeCharacteristic` of the keeper,
//!   maintenance and guide types over fixtures (a grid of characteristic ids, change types, values, expansion ids and seeds)
//!   and over the live zoo's types (bytes restored after each call), real against the port and against a worked-out image,
//!   including whether the staff-info panel refresh ran.
//! - `ZTUNITTYPES_FIXTURE_LAYOUT_LIVE`: vanilla's constructor and non-deleting destructor of each of the six classes run
//!   over standalone Rust-owned memory under three fill patterns. Binds the `#[repr(C)]` mirrors to what vanilla writes:
//!   the constructor returns its `this` (so its `RET 0xc` matches the generated three-argument signature), writes nothing
//!   past the mirror's size, sets the fields at the offsets the mirrors report and leaves the rest as it was, and the
//!   destructor hands every pool buffer back.

use crate::bfentitytype::{ZTGuestType, ZTGuideType, ZTHelicopterType, ZTKeeperType, ZTMaintType, ZTStaffType};
use crate::bfunittype::CLASS_TAG_RVA;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::alloc_poison;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, ref_from_memory, ZTString};
use crate::vanilla_string::object_bytes;
use crate::ztunittypes::live_support::{
    build_standalone_type, construct_filled_entity, destroy_standalone_type, detour_status, hooked_create_entity, hooked_get_class, hooked_is_cast_class, hooked_is_class, hooked_staff_get_anim_root,
    hooked_staff_get_sound_root, initialised, real_create_entity, real_get_class, real_is_cast_class, real_is_class, real_staff_get_anim_root, real_staff_get_sound_root,
    hooked_change_characteristic, real_change_characteristic, restore_staffinfo_refresh_state, staffinfo_refresh_state, StandaloneType,
};
use crate::ztunittypes::{class_tag, TypeClass};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{string_state, word, FILL_PATTERNS};
use super::bfentitytype_lookup::OutString;
use super::bfunittype::string_object;

const MAX_FAILURES: usize = 40;
const TYPE_NAME: &str = "openzt_staff_type";
const SUBTYPE_NAME: &str = "x";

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

fn expect_words(failures: &mut Vec<String>, label: &str, this: u32, start: u32, end: u32, expected: u32) {
    for offset in (start..end).step_by(4) {
        expect(failures, &format!("{label}: word +{offset:#x}"), word(this + offset), expected);
    }
}

fn expect_empty_string(failures: &mut Vec<String>, label: &str, slot: u32) {
    let (bytes, capacity, terminated) = string_state(slot);
    if !bytes.is_empty() || capacity == 0 || !terminated {
        fail(failures, format!("{label}: expected an empty terminated string with a buffer, got bytes={bytes:?} capacity={capacity} terminated={terminated}"));
    }
}

fn detours_enabled(class: TypeClass, failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = format!("{}_DETOURS_ENABLED", class.test_name());
    let mut failures: Vec<String> = Vec::new();
    if !initialised(class) {
        failures.push("ztunittypes::init() was not called".to_string());
    }
    let disabled: Vec<&'static str> = detour_status(class).into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    finish_test(&test_name, failures, failure_log)
}

macro_rules! detours_enabled_tests {
    ($($name:ident => $class:expr),* $(,)?) => {
        $(pub(crate) fn $name(failure_log: &mut Option<std::fs::File>) -> bool {
            detours_enabled($class, failure_log)
        })*
    };
}

detours_enabled_tests! {
    run_ztguesttype_detours_enabled_test => TypeClass::Guest,
    run_ztstafftype_detours_enabled_test => TypeClass::Staff,
    run_ztkeepertype_detours_enabled_test => TypeClass::Keeper,
    run_ztmainttype_detours_enabled_test => TypeClass::Maint,
    run_ztguidetype_detours_enabled_test => TypeClass::Guide,
    run_zthelicoptertype_detours_enabled_test => TypeClass::Helicopter,
}

/// What `ZTStaffType`'s constructor sets, and the words it leaves as they were.
fn check_staff_part(failures: &mut Vec<String>, label: &str, this: u32, fill: u32) {
    expect(failures, &format!("{label}: work check untouched"), word(this + 0x1b4), fill);
    expect(failures, &format!("{label}: chase check untouched"), word(this + 0x1b8), fill);
    expect(failures, &format!("{label}: monthly cost"), word(this + 0x1bc), 0);
    expect_empty_string(failures, &format!("{label}: plaque image name"), this + 0x1c0);
    expect_empty_string(failures, &format!("{label}: general info text name"), this + 0x1cc);
    expect_words(failures, &format!("{label}: training icon list and tooltip vector"), this, 0x1d8, 0x1e8, 0);
    expect(failures, &format!("{label}: duties text id untouched"), word(this + 0x1e8), fill);
    expect(failures, &format!("{label}: weapon range"), word(this + 0x1ec), 5);
    expect(failures, &format!("{label}: dirty flags"), word(this + 0x1f0) & 0xffff, 0);
    expect(failures, &format!("{label}: dirty flags padding untouched"), word(this + 0x1f0) >> 16, fill >> 16);
    expect(failures, &format!("{label}: movable byte"), get_from_memory::<u8>(this + 0x55), 1);

    let staff = unsafe { ref_from_memory::<ZTStaffType>(this) };
    expect(failures, &format!("{label}: mirror weapon range"), staff.weapon_range, 5);
    expect(failures, &format!("{label}: mirror dirty flags"), staff.dirty_flags, 0);
    expect(failures, &format!("{label}: mirror plaque image name"), staff.plaque_image_name.copy_to_string(), String::new());
    expect(failures, &format!("{label}: mirror general info text name"), staff.general_info_text_name.copy_to_string(), String::new());
    expect(failures, &format!("{label}: mirror training tooltip begin"), staff.training_tooltip_ids.begin, 0);
}

fn check_maint_part(failures: &mut Vec<String>, label: &str, this: u32, fill: u32) {
    expect_words(failures, &format!("{label}: maintenance integers untouched"), this, 0x1f4, 0x200, fill);
    let maint = unsafe { ref_from_memory::<ZTMaintType>(this) };
    let bits = &maint.task_availability;
    if bits.start_word == 0 {
        fail(failures, format!("{label}: task availability has no buffer"));
        return;
    }
    expect(failures, &format!("{label}: task bits start offset"), bits.start_bit, 0);
    expect(failures, &format!("{label}: task bits finish word"), bits.finish_word, bits.start_word);
    expect(failures, &format!("{label}: task bits finish offset"), bits.finish_bit, 4);
    if bits.end_of_storage < bits.start_word + 4 {
        fail(failures, format!("{label}: task bits end of storage {:#x} is below one word past {:#x}", bits.end_of_storage, bits.start_word));
    }
    let value = word(bits.start_word) & 0xf;
    if ![0x0, 0x7, 0xf].contains(&value) {
        fail(failures, format!("{label}: task bits {value:#x} is none of 0 (no expansion), 7, 0xf"));
    }
}

fn check_class_part(failures: &mut Vec<String>, label: &str, fixture: &StandaloneType, fill: u32) {
    let this = fixture.address();
    match fixture.class() {
        TypeClass::Guest => {
            expect(failures, &format!("{label}: first check untouched"), word(this + 0x1b4), fill);
            expect(failures, &format!("{label}: tap wall chance untouched"), word(this + 0x2c8), fill);
            expect(failures, &format!("{label}: sick palette map untouched"), word(this + 0x2cc), fill);
            expect_words(failures, &format!("{label}: gawk vectors"), this, 0x2d0, 0x2e8, 0);
            expect(failures, &format!("{label}: movable byte"), get_from_memory::<u8>(this + 0x55), 1);
            let guest = unsafe { ref_from_memory::<ZTGuestType>(this) };
            expect(failures, &format!("{label}: mirror gawk time begin"), guest.gawk_time.begin, 0);
            expect(failures, &format!("{label}: mirror gawk attr time cap"), guest.gawk_attr_time.cap_end, 0);
        }
        TypeClass::Staff => check_staff_part(failures, label, this, fill),
        TypeClass::Keeper => {
            check_staff_part(failures, label, this, fill);
            expect_words(failures, &format!("{label}: keeper integers untouched"), this, 0x1f4, 0x20c, fill);
            expect_words(failures, &format!("{label}: keeper dirt vector"), this, 0x20c, 0x218, 0);
            let keeper = unsafe { ref_from_memory::<ZTKeeperType>(this) };
            expect(failures, &format!("{label}: mirror dirt begin"), keeper.dirt.begin, 0);
        }
        TypeClass::Maint => {
            check_staff_part(failures, label, this, fill);
            check_maint_part(failures, label, this, fill);
        }
        TypeClass::Guide => {
            check_staff_part(failures, label, this, fill);
            expect_words(failures, &format!("{label}: guide integers untouched"), this, 0x1f4, 0x20c, fill);
            let guide = unsafe { ref_from_memory::<ZTGuideType>(this) };
            expect(failures, &format!("{label}: mirror max group size untouched"), guide.max_group_size as u32, fill);
        }
        TypeClass::Helicopter => {
            check_staff_part(failures, label, this, fill);
            expect_words(failures, &format!("{label}: helicopter loop sound"), this, 0x1f4, 0x1fc, 0);
            let helicopter = unsafe { ref_from_memory::<ZTHelicopterType>(this) };
            expect(failures, &format!("{label}: mirror loop sound name"), helicopter.loop_sound_name, 0);
        }
    }
}

/// `ZTUNITTYPES_FIXTURE_LAYOUT_LIVE`
pub(crate) fn run_ztunittypes_fixture_layout_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPES_FIXTURE_LAYOUT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let mut runs = 0u32;
    for class in TypeClass::ALL {
        for fill in FILL_PATTERNS {
            let label = format!("{class:?} fill={fill:#x}");
            let before = pool_lengths();
            let (fixture, returned) = build_standalone_type(class, fill, TYPE_NAME, SUBTYPE_NAME);
            let this = fixture.address();

            expect(&mut failures, &format!("{label}: constructor returns this"), returned, this);
            expect(&mut failures, &format!("{label}: vtable"), word(this), get_module_base("zoo.exe") as u32 + class.vtable_rva());
            expect(&mut failures, &format!("{label}: guard intact after construction"), fixture.guard_intact(), true);
            check_class_part(&mut failures, &label, &fixture, fill);

            let guard_intact = destroy_standalone_type(fixture);
            expect(&mut failures, &format!("{label}: pool freelists balanced"), pool_lengths(), before);
            expect(&mut failures, &format!("{label}: guard intact after destruction"), guard_intact, true);
            runs += 1;
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: constructions={runs}"));
    finish_test(test_name, failures, failure_log)
}

/// `class` and the class `isClass`/`isCastClass` ask after it (`ZTUnitType`'s tag is separate).
fn chain(class: TypeClass) -> Vec<TypeClass> {
    let mut classes = vec![class];
    if let Some(base) = class.base() {
        classes.push(base);
    }
    classes
}

fn unit_tag() -> u32 {
    get_module_base("zoo.exe") as u32 + CLASS_TAG_RVA
}

/// Name probes for `isClass`: every tag's text, plus near misses of the class's own tag.
fn name_probes(class: TypeClass) -> Vec<(String, Vec<u8>, u32)> {
    let own = object_bytes(class_tag(class));
    let mut probes: Vec<(String, Vec<u8>)> = TypeClass::ALL.iter().map(|&other| (format!("{other:?} tag text"), object_bytes(class_tag(other)))).collect();
    probes.push(("ZTUnit tag text".to_string(), object_bytes(unit_tag())));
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
    probes.push(("own tag plus a byte".to_string(), longer));
    probes.push(("own tag minus a byte".to_string(), shorter));
    probes.push(("own tag with the last byte changed".to_string(), altered));
    probes
        .into_iter()
        .map(|(label, text)| {
            let object = string_object(&text);
            (label, text, object)
        })
        .collect()
}

/// Every tag object, the `ZTUnitType` one, a copy of the class's own tag, null and garbage.
fn cast_probes(class: TypeClass) -> Vec<(String, u32)> {
    let mut probes: Vec<(String, u32)> = TypeClass::ALL.iter().map(|&other| (format!("{other:?} tag object"), class_tag(other))).collect();
    probes.push(("ZTUnit tag object".to_string(), unit_tag()));
    probes.push(("copy of own tag".to_string(), string_object(&object_bytes(class_tag(class)))));
    probes.push(("null".to_string(), 0));
    probes.push(("garbage".to_string(), 0x1234_5678));
    probes
}

/// Compares the three slots of `class` on `this` between real vanilla and the port, and against the hierarchy.
/// Returns how many `isClass`/`isCastClass` answers were true and false.
fn probe_class_slots(failures: &mut Vec<String>, label: &str, class: TypeClass, this: u32, names: &[(String, Vec<u8>, u32)], casts: &[(String, u32)]) -> (u32, u32) {
    let (mut trues, mut falses) = (0u32, 0u32);
    let (real, port) = (real_get_class(class, this), hooked_get_class(class, this));
    expect(failures, &format!("{label} getClass real"), real, class_tag(class));
    expect(failures, &format!("{label} getClass port"), port, class_tag(class));

    let tag_texts: Vec<Vec<u8>> = chain(class).into_iter().map(|c| object_bytes(class_tag(c))).chain(std::iter::once(object_bytes(unit_tag()))).collect();
    for (name_label, text, object) in names {
        let (real, port) = (real_is_class(class, this, *object), hooked_is_class(class, this, *object));
        let expected = tag_texts.contains(text) as u32;
        expect(failures, &format!("{label} isClass({name_label}) real"), real, expected);
        expect(failures, &format!("{label} isClass({name_label}) port"), port, expected);
        if port == 1 {
            trues += 1;
        } else {
            falses += 1;
        }
    }
    let tag_objects: Vec<u32> = chain(class).into_iter().map(class_tag).chain(std::iter::once(unit_tag())).collect();
    for (cast_label, candidate) in casts {
        let (real, port) = (real_is_cast_class(class, this, *candidate), hooked_is_cast_class(class, this, *candidate));
        let expected = tag_objects.contains(candidate) as u32;
        expect(failures, &format!("{label} isCastClass({cast_label}) real"), real, expected);
        expect(failures, &format!("{label} isCastClass({cast_label}) port"), port, expected);
        if port == 1 {
            trues += 1;
        } else {
            falses += 1;
        }
    }
    (trues, falses)
}

/// `ZTUNITTYPES_CLASS_SLOTS`
pub(crate) fn run_ztunittypes_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPES_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (mut trues, mut falses) = (0u32, 0u32);
    for class in TypeClass::ALL {
        let (names, casts) = (name_probes(class), cast_probes(class));
        let (fixture, _) = build_standalone_type(class, 0, TYPE_NAME, SUBTYPE_NAME);
        let this = fixture.address();
        let (class_trues, class_falses) = probe_class_slots(&mut failures, &format!("{class:?}"), class, this, &names, &casts);
        trues += class_trues;
        falses += class_falses;
        expect(&mut failures, &format!("{class:?} guard intact after destruction"), destroy_standalone_type(fixture), true);
    }
    if trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: true answers={trues} false answers={falses}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: true={trues} false={falses}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPES_CLASS_SLOTS_LIVE`: read-only on the types, so the real ones are used directly.
pub(crate) fn run_ztunittypes_class_slots_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPES_CLASS_SLOTS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let probes: Vec<_> = TypeClass::ALL.iter().map(|&class| (class, name_probes(class), cast_probes(class))).collect();

    let world = globals().ztworldmgr();
    let (mut per_class, mut trues, mut falses) = ([0u32; 6], 0u32, 0u32);
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 {
            continue;
        }
        let vtable: u32 = get_from_memory(entity_type);
        let Some((class, names, casts)) = probes.iter().find(|(class, _, _)| base + class.vtable_rva() == vtable) else {
            continue;
        };
        let (class_trues, class_falses) = probe_class_slots(&mut failures, &format!("{class:?} type {entity_type:#x}"), *class, entity_type, names, casts);
        trues += class_trues;
        falses += class_falses;
        per_class[*class as usize] += 1;
    }
    if per_class[TypeClass::Guest as usize] == 0 || per_class[TypeClass::Staff as usize] + per_class[TypeClass::Keeper as usize] == 0 {
        fail(&mut failures, format!("vacuous run: types per class (guest, staff, keeper, maint, guide, helicopter) = {per_class:?}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: per class={per_class:?} true={trues} false={falses}"));
    finish_test(test_name, failures, failure_log)
}

/// Every live-zoo entity type whose vtable is `class`'s.
fn live_types_of(class: TypeClass) -> Vec<u32> {
    let vtable = get_module_base("zoo.exe") as u32 + class.vtable_rva();
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type != 0 && get_from_memory::<u32>(entity_type) == vtable {
            types.push(entity_type);
        }
    }
    types
}

/// Tears down an entity `createEntity` built, through its class's real deleting destructor.
fn destroy_entity(class: TypeClass, entity: u32) {
    match class {
        TypeClass::Guest => crate::ztguest::live_support::destroy_standalone_guest(crate::ztguest::ZTGuest(entity)),
        TypeClass::Staff => crate::ztstaff::live_support::destroy_standalone_staff(crate::ztstaff::ZTStaff(entity)),
        TypeClass::Keeper => crate::ztkeeper::live_support::destroy_standalone_keeper(crate::ztkeeper::ZTKeeper(entity)),
        TypeClass::Maint => crate::ztmaint::live_support::destroy_standalone_maint(crate::ztmaint::ZTMaint(entity)),
        TypeClass::Guide => crate::ztguide::live_support::destroy_standalone_guide(crate::ztguide::ZTGuide(entity)),
        TypeClass::Helicopter => crate::zthelicopter::live_support::destroy_standalone_helicopter(crate::zthelicopter::ZTHelicopter(entity)),
    }
}

/// The types `class`'s `createEntity` runs over, from the live zoo. `ZTStaffType` is never instantiated by the game, so
/// its entity is built over keeper types (the entity constructor only stores the pointer).
fn create_entity_subjects(class: TypeClass) -> Vec<u32> {
    let types = live_types_of(if class == TypeClass::Staff { TypeClass::Keeper } else { class });
    types.into_iter().take(if class == TypeClass::Helicopter { 1 } else { 3 }).collect()
}

/// How one word of an entity behaves under its constructor.
struct WrittenWord {
    offset: u32,
    /// Bytes the constructor writes with the same value whatever the block held: compared exactly.
    stable_bytes: [bool; 4],
    /// All four bytes are written but differ between two entities (a pool pointer): each pole's own heap address.
    pointer: bool,
}

/// The words of `class`'s entity its constructor writes for `ty`, found by building the entity over blocks filled with
/// three different patterns (the rest is whatever the allocation held, which differs between two `createEntity` calls).
fn written_entity_words(class: TypeClass, ty: u32) -> Vec<WrittenWord> {
    const FILLS: [u8; 3] = [0x00, 0xff, 0xa5];
    let blocks = FILLS.map(|fill| construct_filled_entity(class, ty, u32::from_ne_bytes([fill; 4])));
    let byte = |block: usize, at: u32| get_from_memory::<u8>(blocks[block] + at);
    let mut written = Vec::new();
    for offset in (0..class.entity_size()).step_by(4) {
        let touched: [bool; 4] = std::array::from_fn(|i| (0..3).any(|block| byte(block, offset + i as u32) != FILLS[block]));
        let stable_bytes: [bool; 4] = std::array::from_fn(|i| touched[i] && (1..3).all(|block| byte(block, offset + i as u32) == byte(0, offset + i as u32)));
        let pointer = touched.iter().all(|&t| t) && !stable_bytes.iter().all(|&s| s);
        if stable_bytes.iter().any(|&s| s) || pointer {
            written.push(WrittenWord { offset, stable_bytes, pointer });
        }
    }
    for block in blocks {
        destroy_entity(class, block);
    }
    written
}

/// `ZTUNITTYPES_CREATE_ENTITY_LIVE`: `createEntity` of each class, real against the port, over the live zoo's types. Both
/// allocations must have the class's entity size, every byte the entity constructor writes is compared (a word that holds a pool pointer must be a heap pointer in both), then
/// both entities are destroyed through the class's destructor. The helicopter's constructor registers a shadow, so the
/// world's shadow count must move identically and return to where it started.
pub(crate) fn run_ztunittypes_create_entity_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const ENTITY_TYPE: u32 = 0x128;
    let test_name = "ZTUNITTYPES_CREATE_ENTITY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (mut per_class, mut compared) = ([0u32; 6], 0usize);
    for class in TypeClass::ALL {
        for ty in create_entity_subjects(class) {
            let label = format!("{class:?} type {ty:#x}");
            let shadows_before = (class == TypeClass::Helicopter).then(crate::zthelicopter::live_support::shadow_count);
            let size = class.entity_size();
            alloc_poison::set_poison(true);
            let (real, real_size) = alloc_poison::make_with_first_size(size, || real_create_entity(class, ty), |entity| destroy_entity(class, entity));
            let (port, port_size) = alloc_poison::make_with_first_size(size, || hooked_create_entity(class, ty), |entity| destroy_entity(class, entity));
            alloc_poison::set_poison(false);
            expect(&mut failures, &format!("{label}: real allocation size"), real_size, size);
            expect(&mut failures, &format!("{label}: port allocation size"), port_size, size);
            if real == 0 || port == 0 || real == port {
                fail(&mut failures, format!("{label}: real={real:#x} port={port:#x}"));
                continue;
            }
            if let Some(before) = shadows_before {
                expect(&mut failures, &format!("{label}: shadow count after both entities"), crate::zthelicopter::live_support::shadow_count(), before + 2);
            }
            expect(&mut failures, &format!("{label}: real entity type"), word(real + ENTITY_TYPE), ty);
            expect(&mut failures, &format!("{label}: port entity type"), word(port + ENTITY_TYPE), ty);
            if word(real) == 0 {
                fail(&mut failures, format!("{label}: real entity has no vtable"));
            }
            let written = written_entity_words(class, ty);
            if written.len() < 0x20 {
                fail(&mut failures, format!("{label}: only {} words written by the constructor", written.len()));
            }
            for entry in &written {
                let (a, b) = (word(real + entry.offset), word(port + entry.offset));
                let same_stable_bytes = entry.pointer || (0..4).all(|i| !entry.stable_bytes[i] || (a >> (8 * i)) as u8 == (b >> (8 * i)) as u8);
                let pointers_ok = !entry.pointer || (crate::reimplementation_tests::tests::load_equivalence::strict_pointer(a) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(b));
                if !same_stable_bytes || !pointers_ok {
                    fail(&mut failures, format!("{label}: word +{:#x} real={a:#x} port={b:#x} (stable bytes {:?}, pointer {})", entry.offset, entry.stable_bytes, entry.pointer));
                }
            }
            compared += written.len();
            destroy_entity(class, real);
            destroy_entity(class, port);
            if let Some(before) = shadows_before {
                expect(&mut failures, &format!("{label}: shadow count after destruction"), crate::zthelicopter::live_support::shadow_count(), before);
            }
            per_class[class as usize] += 1;
        }
    }
    if per_class.contains(&0) {
        fail(&mut failures, format!("vacuous run: entities per class (guest, staff, keeper, maint, guide, helicopter) = {per_class:?}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: per class={per_class:?} words compared={compared}"));
    finish_test(test_name, failures, failure_log)
}

/// The two roots of `ZTStaffType` over `this`, real against the port. Returns whether either root was non-empty.
fn probe_staff_roots(failures: &mut Vec<String>, label: &str, this: u32) -> bool {
    let (mut real, mut port) = (OutString::new(), OutString::new());
    let (real_out, port_out) = (real.address(), port.address());
    expect(failures, &format!("{label}: real anim root returns out"), real_staff_get_anim_root(this, real_out), real_out);
    expect(failures, &format!("{label}: port anim root returns out"), hooked_staff_get_anim_root(this, port_out), port_out);
    expect(failures, &format!("{label}: anim root"), port.bytes(), real.bytes());
    let anim_non_empty = !real.bytes().is_empty();

    let (mut real, mut port) = (OutString::new(), OutString::new());
    let (real_out, port_out) = (real.address(), port.address());
    expect(failures, &format!("{label}: real sound root returns out"), real_staff_get_sound_root(this, real_out), real_out);
    expect(failures, &format!("{label}: port sound root returns out"), hooked_staff_get_sound_root(this, port_out), port_out);
    expect(failures, &format!("{label}: sound root"), port.bytes(), real.bytes());
    anim_non_empty || !real.bytes().is_empty()
}

/// `ZTUNITTYPES_STAFF_ROOTS`: `ZTStaffType::getAnimRoot`/`getSoundRoot` over a standalone fixture of every staff class
/// (a fixture's vtable gives `getClass`; the names are set by its constructor), real against the port.
pub(crate) fn run_ztunittypes_staff_roots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPES_STAFF_ROOTS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (mut runs, mut non_empty) = (0u32, 0u32);
    for class in [TypeClass::Staff, TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide, TypeClass::Helicopter] {
        for (type_name, subtype) in [(TYPE_NAME, SUBTYPE_NAME), ("", ""), ("openzt_other", "")] {
            let (fixture, _) = build_standalone_type(class, 0, type_name, subtype);
            let label = format!("{class:?} type={type_name:?} subtype={subtype:?}");
            non_empty += probe_staff_roots(&mut failures, &label, fixture.address()) as u32;
            expect(&mut failures, &format!("{label}: guard intact after destruction"), destroy_standalone_type(fixture), true);
            runs += 1;
        }
    }
    if non_empty == 0 {
        fail(&mut failures, "vacuous run: every root was empty".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: fixtures={runs} non-empty={non_empty}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPES_STAFF_ROOTS_LIVE`: the same comparison over every staff-family type of the live zoo.
pub(crate) fn run_ztunittypes_staff_roots_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPES_STAFF_ROOTS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut runs, mut non_empty) = (0u32, 0u32);
    for class in [TypeClass::Staff, TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide, TypeClass::Helicopter] {
        for ty in live_types_of(class) {
            non_empty += probe_staff_roots(&mut failures, &format!("{class:?} type {ty:#x}"), ty) as u32;
            runs += 1;
        }
    }
    if runs == 0 || non_empty == 0 {
        fail(&mut failures, format!("vacuous run: types={runs} non-empty={non_empty}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={runs} non-empty={non_empty}"));
    finish_test(test_name, failures, failure_log)
}

fn read_image(this: u32, size: u32) -> Vec<u8> {
    (0..size).map(|offset| get_from_memory::<u8>(this + offset)).collect()
}

fn write_image(this: u32, image: &[u8]) {
    for (chunk, offset) in image.chunks_exact(4).zip((0u32..).step_by(4)) {
        crate::util::save_to_memory::<u32>(this + offset, u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
}

/// The type `class` over `image` after `changeCharacteristic(characteristic, value, change_type)`, worked out from the
/// vanilla `.asm` (field offsets, dirty bits and the expansion rules are written out here, not taken from the mirrors), and
/// whether the call is one that changes a field and refreshes the staff-info panel.
fn expected_after_change(class: TypeClass, image: &[u8], characteristic: i32, value: i32, change_type: u32) -> (bool, Vec<u8>) {
    let expansion = image[0x54];
    let (field, bit) = match (class, characteristic) {
        (TypeClass::Keeper, 0) => (0x100, match expansion { 2 => 1, 1 => 4, _ => 2 }),
        (TypeClass::Keeper, 1) if expansion == 1 => (0x200, 2),
        (TypeClass::Maint, 0) => (0x1f4, 1),
        (TypeClass::Maint, 1) => (0x1f8, 2),
        (TypeClass::Guide, 0) => (0x1f8, 1),
        _ => return (false, image.to_vec()),
    };
    let mut expected = image.to_vec();
    let current = i32::from_le_bytes([expected[field], expected[field + 1], expected[field + 2], expected[field + 3]]);
    let updated = match change_type {
        0 => current.wrapping_add(value),
        1 => value,
        2 => current.wrapping_add(current.wrapping_mul(value) / 100),
        _ => current,
    };
    expected[field..field + 4].copy_from_slice(&updated.to_le_bytes());
    expected[0x1f0] |= bit;
    (true, expected)
}

/// One `changeCharacteristic` call on `this` (currently holding `image`) through the real vanilla body and through the port.
/// Each pole starts from `image` and a cleared staff-info refresh state; each must produce the worked-out image and refresh
/// the panel exactly when the call is one that changes a field. Leaves `this` holding `image`. Returns whether it was handled.
fn probe_change_characteristic(failures: &mut Vec<String>, label: &str, class: TypeClass, this: u32, image: &[u8], characteristic: i32, value: i32, change_type: u32) -> bool {
    let (handled, expected) = expected_after_change(class, image, characteristic, value, change_type);
    for (pole, real) in [("real", true), ("port", false)] {
        write_image(this, image);
        restore_staffinfo_refresh_state((0, 0));
        if real {
            real_change_characteristic(class, this, characteristic, value, change_type);
        } else {
            hooked_change_characteristic(class, this, characteristic, value, change_type);
        }
        let (after, refresh) = (read_image(this, image.len() as u32), staffinfo_refresh_state());
        if after != expected {
            let at = after.iter().zip(&expected).position(|(a, b)| a != b).unwrap_or(0);
            fail(failures, format!("{label} {pole}: image differs first at +{at:#x}: got {:#04x}, expected {:#04x}", after[at], expected[at]));
        }
        let refreshed = refresh.0 == 1 || refresh.1 == 1000;
        if refreshed != handled || (!handled && refresh != (0, 0)) {
            fail(failures, format!("{label} {pole}: staff-info refresh state {refresh:?} (refreshed={refreshed}), expected refreshed={handled}"));
        }
    }
    write_image(this, image);
    handled
}

const CHANGE_CHARACTERISTICS: [i32; 5] = [-1, 0, 1, 2, 3];
const CHANGE_VALUES: [i32; 5] = [0, 7, -50, 150, 100_000_000];
const CHANGE_TYPES: [u32; 5] = [0, 1, 2, 3, 0xffff_ffff];
const CHANGE_CLASSES: [TypeClass; 3] = [TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide];

/// The `i32` fields `changeCharacteristic` of `class` can change, seeded with distinct values so a write to the wrong one shows.
fn change_fields(class: TypeClass) -> &'static [u32] {
    match class {
        TypeClass::Keeper => &[0x100, 0x200],
        TypeClass::Maint => &[0x1f4, 0x1f8],
        _ => &[0x1f8],
    }
}

/// `ZTUNITTYPES_CHANGE_CHARACTERISTIC`: `changeCharacteristic` of the keeper, maintenance and guide types over standalone
/// fixtures, real against the port and against the worked-out result. The grid is every characteristic id around the
/// handled ones, every change type around add/set/percent, values that overflow the percent product, four expansion ids
/// (the keeper's dirty bit and gate depend on it), field seeds including the `i32` extreme and two dirty-flag words
/// (the bit is ORed into the low byte only).
pub(crate) fn run_ztunittypes_change_characteristic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPES_CHANGE_CHARACTERISTIC";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let saved_refresh = staffinfo_refresh_state();
    let (mut calls, mut handled_calls) = ([0u32; 3], [0u32; 3]);
    for (index, class) in CHANGE_CLASSES.into_iter().enumerate() {
        let (fixture, _) = build_standalone_type(class, 0, TYPE_NAME, SUBTYPE_NAME);
        let this = fixture.address();
        let constructed = read_image(this, class.size());
        for expansion in [0u8, 1, 2, 3] {
            for flags in [0x0000_0000u32, 0x1234_a5f0] {
                for seed in [0i32, 10, -20, i32::MAX] {
                    let mut image = constructed.clone();
                    image[0x54] = expansion;
                    image[0x1f0..0x1f4].copy_from_slice(&flags.to_le_bytes());
                    for (n, &field) in change_fields(class).iter().enumerate() {
                        let field_value = seed.wrapping_add(3 * n as i32).wrapping_mul(1 + n as i32);
                        image[field as usize..field as usize + 4].copy_from_slice(&field_value.to_le_bytes());
                    }
                    for characteristic in CHANGE_CHARACTERISTICS {
                        for value in CHANGE_VALUES {
                            for change_type in CHANGE_TYPES {
                                let label = format!("{class:?} exp={expansion} flags={flags:#x} seed={seed} characteristic={characteristic} value={value} type={change_type}");
                                calls[index] += 1;
                                handled_calls[index] += probe_change_characteristic(&mut failures, &label, class, this, &image, characteristic, value, change_type) as u32;
                            }
                        }
                    }
                }
            }
        }
        write_image(this, &constructed);
        expect(&mut failures, &format!("{class:?} guard intact after destruction"), destroy_standalone_type(fixture), true);
    }
    restore_staffinfo_refresh_state(saved_refresh);
    if handled_calls.contains(&0) {
        fail(&mut failures, format!("vacuous run: handled calls per class (keeper, maint, guide) = {handled_calls:?}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: calls={calls:?} handled={handled_calls:?}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPES_CHANGE_CHARACTERISTIC_LIVE`: the same comparison over every keeper, maintenance and guide type of the live
/// zoo, each type's bytes saved first and put back after every call.
pub(crate) fn run_ztunittypes_change_characteristic_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPES_CHANGE_CHARACTERISTIC_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let saved_refresh = staffinfo_refresh_state();
    let (mut types, mut handled_calls) = ([0u32; 3], [0u32; 3]);
    for (index, class) in CHANGE_CLASSES.into_iter().enumerate() {
        for ty in live_types_of(class) {
            let image = read_image(ty, class.size());
            for characteristic in CHANGE_CHARACTERISTICS {
                for value in [7, -50, 200] {
                    for change_type in [0u32, 1, 2, 3] {
                        let label = format!("{class:?} type {ty:#x} characteristic={characteristic} value={value} type={change_type}");
                        handled_calls[index] += probe_change_characteristic(&mut failures, &label, class, ty, &image, characteristic, value, change_type) as u32;
                    }
                }
            }
            expect(&mut failures, &format!("{class:?} type {ty:#x}: restored"), read_image(ty, class.size()) == image, true);
            types[index] += 1;
        }
    }
    restore_staffinfo_refresh_state(saved_refresh);
    if types.contains(&0) || handled_calls.contains(&0) {
        fail(&mut failures, format!("vacuous run: types per class (keeper, maint, guide) = {types:?}, handled calls = {handled_calls:?}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types:?} handled={handled_calls:?}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPES_MAINT_INIT_TASK_AVAILABILITY`: compares real vanilla vs port for `ZTMaintType::initTaskAvailability`
/// (`0x51bfea`) across all four expansion-flag combinations (`0..=3`) and four initial `vector<bool>` states
/// (unallocated empty, `len=2` grow, `len=4` exact, `len=7` shrink/erase).
pub(crate) fn run_ztunittypes_maint_init_task_availability_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{poolalloc::DEALLOCATE_N_4, ztmainttype::INIT_TASK_AVAILABILITY};
    use crate::util::save_to_memory;
    use crate::ztunittypes::live_support::real_maint_init_task_availability;

    let test_name = "ZTUNITTYPES_MAINT_INIT_TASK_AVAILABILITY";
    let mut failures: Vec<String> = Vec::new();
    let exp_addr = get_module_base("zoo.exe") as u32 + 0x0023_858c;
    let saved_exp = get_from_memory::<u16>(exp_addr);

    let read_vec_state = |this: u32| -> (u32, u32, u32, [bool; 4]) {
        let vec = this + 0x200;
        let sw = get_from_memory::<u32>(vec);
        let sb = get_from_memory::<u32>(vec + 4);
        let fw = get_from_memory::<u32>(vec + 8);
        let fb = get_from_memory::<u32>(vec + 12);
        let bit_len = ((fw.wrapping_sub(sw) as i32 >> 2).wrapping_mul(32) - sb as i32 + fb as i32) as u32;
        let mut bits = [false; 4];
        if sw != 0 {
            for (i, slot) in bits.iter_mut().enumerate() {
                let bp = sb + i as u32;
                let w = get_from_memory::<u32>(sw + (bp / 32) * 4);
                *slot = (w & (1u32 << (bp % 32))) != 0;
            }
        }
        (bit_len, sb, fb, bits)
    };

    let mut runs = 0u32;
    for flags in [0u16, 1, 2, 3] {
        save_to_memory::<u16>(exp_addr, flags);
        let expected_bits = match flags {
            0 => [false, false, false, false],
            1 => [true, true, true, false],
            2 | 3 => [true, true, true, true],
            _ => unreachable!(),
        };

        // Case 0: unallocated empty vector<bool> ({0, 0, 0, 0, 0}).
        {
            let mut real_buf = vec![0u32; TypeClass::Maint.size() as usize / 4];
            let mut port_buf = vec![0u32; TypeClass::Maint.size() as usize / 4];
            let real_this = real_buf.as_mut_ptr() as u32;
            let port_this = port_buf.as_mut_ptr() as u32;

            real_maint_init_task_availability(real_this);
            unsafe { INIT_TASK_AVAILABILITY.hooked()(port_this as *const std::ffi::c_void) };

            let real_state = read_vec_state(real_this);
            let port_state = read_vec_state(port_this);
            let label = format!("flags={flags} empty");
            expect(&mut failures, &format!("{label}: state match"), port_state, real_state);
            expect(&mut failures, &format!("{label}: expected bits"), port_state.3, expected_bits);

            for this in [real_this, port_this] {
                let sw = get_from_memory::<u32>(this + 0x200);
                let eos = get_from_memory::<u32>(this + 0x210);
                if sw != 0 && eos > sw {
                    unsafe { DEALLOCATE_N_4.original()(sw as *const u32, ((eos - sw) / 4) as i32) };
                }
            }
            runs += 1;
        }

        // Cases 1..=3: pre-allocated vector<bool> with initial lengths 2 (grow), 4 (exact), and 7 (shrink/erase).
        for init_len in [2u32, 4, 7] {
            let (real_fix, _) = build_standalone_type(TypeClass::Maint, 0, TYPE_NAME, SUBTYPE_NAME);
            let (port_fix, _) = build_standalone_type(TypeClass::Maint, 0, TYPE_NAME, SUBTYPE_NAME);
            for this in [real_fix.address(), port_fix.address()] {
                let sw = get_from_memory::<u32>(this + 0x200);
                save_to_memory::<u32>(this + 0x204, 0);
                save_to_memory::<u32>(this + 0x208, sw);
                save_to_memory::<u32>(this + 0x20c, init_len);
                save_to_memory::<u32>(sw, 0xffff_ffff);
            }

            real_maint_init_task_availability(real_fix.address());
            unsafe { INIT_TASK_AVAILABILITY.hooked()(port_fix.address() as *const std::ffi::c_void) };

            let real_state = read_vec_state(real_fix.address());
            let port_state = read_vec_state(port_fix.address());
            let label = format!("flags={flags} init_len={init_len}");
            expect(&mut failures, &format!("{label}: state match"), port_state, real_state);
            expect(&mut failures, &format!("{label}: expected bits"), port_state.3, expected_bits);

            expect(&mut failures, &format!("{label}: real guard"), destroy_standalone_type(real_fix), true);
            expect(&mut failures, &format!("{label}: port guard"), destroy_standalone_type(port_fix), true);
            runs += 1;
        }
    }

    save_to_memory::<u16>(exp_addr, saved_exp);
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}
