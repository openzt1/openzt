//! Live tests for the guest and staff entity-type classes (`ztunittypes.rs`).
//!
//! - `ZT<CLASS>TYPE_DETOURS_ENABLED` (six): `ztunittypes::init()` ran from `reimplementation_tests::init()`, and every detour
//!   the class has (`getClass`, `isClass`, `isCastClass`) is enabled.
//! - `ZTUNITTYPES_CLASS_SLOTS`: the three class-tag slots of each class over a standalone fixture with the class's real
//!   vtable, real vanilla against the port, with the expected answer worked out from the class hierarchy.
//! - `ZTUNITTYPES_CLASS_SLOTS_LIVE`: the same probes over every guest and staff type of the live zoo.
//! - `ZTUNITTYPES_FIXTURE_LAYOUT_LIVE`: vanilla's constructor and non-deleting destructor of each of the six classes run
//!   over standalone Rust-owned memory under three fill patterns. Binds the `#[repr(C)]` mirrors to what vanilla writes:
//!   the constructor returns its `this` (so its `RET 0xc` matches the generated three-argument signature), writes nothing
//!   past the mirror's size, sets the fields at the offsets the mirrors report and leaves the rest as it was, and the
//!   destructor hands every pool buffer back.

use crate::bfentitytype::{ZTGuestType, ZTGuideType, ZTHelicopterType, ZTKeeperType, ZTMaintType, ZTStaffType};
use crate::bfunittype::CLASS_TAG_RVA;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, ref_from_memory, ZTString};
use crate::vanilla_string::object_bytes;
use crate::ztunittypes::live_support::{
    build_standalone_type, destroy_standalone_type, detour_status, hooked_get_class, hooked_is_cast_class, hooked_is_class, initialised, real_get_class, real_is_cast_class, real_is_class,
    StandaloneType,
};
use crate::ztunittypes::{class_tag, TypeClass};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{string_state, word, FILL_PATTERNS};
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
