//! `ZTUnitType` live tests.
//!
//! - `ZTUNITTYPE_FIXTURE_LAYOUT_LIVE`: vanilla's constructors for `ZTUnitType`, `ZTAnimalType`, `ZTGuestType` and
//!   `ZTStaffType` run over standalone Rust-owned memory under three fill patterns. Binds the `#[repr(C)]` mirrors to
//!   what vanilla actually writes: the first untouched byte past each type's extent, the fields the constructor sets
//!   (at the offsets `offset_of!` reports for the mirror), the fields it leaves alone, and the pool freelists after a
//!   whole construct/destroy cycle.

use std::mem::{offset_of, size_of};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{string_state, word, FILL_PATTERNS};
use crate::bfentitytype::{ZTAnimalType, ZTGuestType, ZTStaffType, ZTUnitType};
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::ref_from_memory;
use crate::ztunittype::live_support::{build_standalone_unit_type, destroy_standalone_unit_type, StandaloneUnitType, UnitTypeKind};

const MAX_FAILURES: usize = 40;
const GXIMAGE_VTABLE_RVA: u32 = 0x0023_0c24;
const TYPE_NAME: &str = "openzt_unit_type";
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

fn expect_empty_string(failures: &mut Vec<String>, label: &str, slot: u32) {
    let (bytes, capacity, terminated) = string_state(slot);
    if !bytes.is_empty() || capacity == 0 || !terminated {
        fail(failures, format!("{label}: expected an empty terminated string with a buffer, got bytes={bytes:?} capacity={capacity} terminated={terminated}"));
    }
}

fn expect_words(failures: &mut Vec<String>, label: &str, this: u32, offsets: &[u32], expected: impl Fn(u32) -> u32) {
    for &offset in offsets {
        expect(failures, &format!("{label}: word +{offset:#x}"), word(this + offset), expected(offset));
    }
}

fn word_range(start: u32, end: u32) -> Vec<u32> {
    (start..end).step_by(4).collect()
}

/// What `ZTUnitType`'s constructor sets, and the bytes it leaves as they were.
fn check_unit_part(failures: &mut Vec<String>, label: &str, this: u32, fill: u32) {
    expect_words(failures, &format!("{label}: BFUnitType and ZTUnitType plain data untouched"), this, &word_range(0x100, 0x15c), |_| fill);
    expect_words(failures, &format!("{label}: flags and trick skip untouched"), this, &word_range(0x17c, 0x188), |_| fill);

    expect_empty_string(failures, &format!("{label}: info image name"), this + offset_of!(ZTUnitType, info_image_name) as u32);
    expect_empty_string(failures, &format!("{label}: list image name"), this + offset_of!(ZTUnitType, list_image_name) as u32);
    expect(failures, &format!("{label}: list image vtable"), word(this + offset_of!(ZTUnitType, list_image_vtable) as u32), get_module_base("zoo.exe") as u32 + GXIMAGE_VTABLE_RVA);
    expect(failures, &format!("{label}: list image"), word(this + offset_of!(ZTUnitType, list_image) as u32), 0);
    expect_words(failures, &format!("{label}: three empty vectors"), this, &word_range(offset_of!(ZTUnitType, unknown_vector_188) as u32, offset_of!(ZTUnitType, trick_list) as u32), |_| 0);
    expect(failures, &format!("{label}: water idle anim"), word(this + offset_of!(ZTUnitType, water_idle_anim) as u32), 0);

    let sentinel = word(this + offset_of!(ZTUnitType, trick_list) as u32);
    if sentinel == 0 {
        fail(failures, format!("{label}: trick list sentinel is null"));
    } else {
        expect(failures, &format!("{label}: trick list sentinel next"), word(sentinel), sentinel);
        expect(failures, &format!("{label}: trick list sentinel prev"), word(sentinel + 4), sentinel);
    }
}

fn check_subclass_part(failures: &mut Vec<String>, label: &str, fixture: &StandaloneUnitType, fill: u32) {
    let this = fixture.address();
    match fixture.kind() {
        UnitTypeKind::Unit => {}
        UnitTypeKind::Animal => {
            for slot in [0x1b4u32, 0x1c0, 0x1cc] {
                expect_empty_string(failures, &format!("{label}: animal string +{slot:#x}"), this + slot);
            }
            expect(failures, &format!("{label}: box footprint offset"), offset_of!(ZTAnimalType, box_footprint), 0x1d8);
            expect_words(failures, &format!("{label}: box footprint"), this, &word_range(0x1d8, 0x1e4), |_| 0);
            expect(failures, &format!("{label}: egg footprint offset"), offset_of!(ZTAnimalType, egg_footprint), 0x410);
            expect_words(failures, &format!("{label}: egg footprint"), this, &word_range(0x410, 0x41c), |_| 0);
            expect_words(failures, &format!("{label}: zeroed tail words"), this, &[0x1f8, 0x474, 0x484, 0x488, 0x48c, 0x490, 0x494, 0x498], |_| 0);
            expect(failures, &format!("{label}: movable byte"), get_byte(this + 0x55), 1);
            expect(failures, &format!("{label}: family untouched"), word(this + offset_of!(ZTAnimalType, family) as u32), fill);
        }
        UnitTypeKind::Guest => {
            expect(failures, &format!("{label}: first check offset"), offset_of!(ZTGuestType, hunger_check), 0x1b4);
            expect(failures, &format!("{label}: first check untouched"), word(this + 0x1b4), fill);
            expect_words(failures, &format!("{label}: guest vectors"), this, &word_range(0x2d0, 0x2e8), |_| 0);
            expect(failures, &format!("{label}: movable byte"), get_byte(this + 0x55), 1);
        }
        UnitTypeKind::Staff => {
            expect(failures, &format!("{label}: work check offset"), offset_of!(ZTStaffType, work_check), 0x1b4);
            expect(failures, &format!("{label}: work check untouched"), word(this + 0x1b4), fill);
            expect(failures, &format!("{label}: monthly cost offset"), offset_of!(ZTStaffType, monthly_cost), 0x1bc);
            expect(failures, &format!("{label}: monthly cost"), word(this + 0x1bc), 0);
            expect_empty_string(failures, &format!("{label}: staff string +0x1c0"), this + 0x1c0);
            expect_empty_string(failures, &format!("{label}: staff string +0x1cc"), this + 0x1cc);
            expect_words(failures, &format!("{label}: zeroed words"), this, &[0x1d8, 0x1dc, 0x1e0, 0x1e4], |_| 0);
            expect(failures, &format!("{label}: weapon range offset"), offset_of!(ZTStaffType, weapon_range), 0x1ec);
            expect(failures, &format!("{label}: weapon range"), word(this + 0x1ec), 5);
            expect(failures, &format!("{label}: +0x1f0 low half"), word(this + 0x1f0) & 0xffff, 0);
            expect(failures, &format!("{label}: +0x1f0 high half untouched"), word(this + 0x1f0) >> 16, fill >> 16);
            expect(failures, &format!("{label}: movable byte"), get_byte(this + 0x55), 1);
        }
    }
}

fn get_byte(address: u32) -> u8 {
    crate::util::get_from_memory::<u8>(address)
}

/// `ZTUNITTYPE_FIXTURE_LAYOUT_LIVE`
pub(crate) fn run_ztunittype_fixture_layout_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_FIXTURE_LAYOUT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    expect(&mut failures, "ZTUnitType mirror size", size_of::<ZTUnitType>(), UnitTypeKind::Unit.extent() as usize);
    expect(&mut failures, "ZTAnimalType mirror size", size_of::<ZTAnimalType>(), UnitTypeKind::Animal.extent() as usize);
    if size_of::<ZTGuestType>() > UnitTypeKind::Guest.extent() as usize || size_of::<ZTStaffType>() > UnitTypeKind::Staff.extent() as usize {
        fail(&mut failures, "a subclass mirror is larger than the bytes vanilla's constructor writes".to_string());
    }

    let mut runs = 0u32;
    for kind in UnitTypeKind::ALL {
        for fill in FILL_PATTERNS {
            let label = format!("{kind:?} fill={fill:#x}");
            let before = pool_lengths();
            let fixture = build_standalone_unit_type(kind, fill, TYPE_NAME, SUBTYPE_NAME);
            let this = fixture.address();

            expect(&mut failures, &format!("{label}: vtable"), word(this), kind.vtable());
            expect(&mut failures, &format!("{label}: guard intact after construction"), fixture.guard_intact(), true);
            check_unit_part(&mut failures, &label, this, fill);
            check_subclass_part(&mut failures, &label, &fixture, fill);

            if fill == 0 {
                let unit = unsafe { ref_from_memory::<ZTUnitType>(this) };
                expect(&mut failures, &format!("{label}: mirror list name"), unit.get_list_name(), String::new());
                expect(&mut failures, &format!("{label}: mirror trick list"), unit.trick_list, word(this + 0x1ac));
                expect(&mut failures, &format!("{label}: mirror water idle anim"), unit.water_idle_anim, 0);
            }

            let guard_intact = destroy_standalone_unit_type(fixture);
            expect(&mut failures, &format!("{label}: pool freelists balanced"), pool_lengths(), before);
            expect(&mut failures, &format!("{label}: guard intact after destruction"), guard_intact, true);
            runs += 1;
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: constructions={runs}"));
    finish_test(test_name, failures, failure_log)
}
