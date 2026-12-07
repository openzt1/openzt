//! `ZTUnitType` live tests.
//!
//! - `ZTUNITTYPE_FIXTURE_LAYOUT_LIVE`: vanilla's constructors for `ZTUnitType`, `ZTAnimalType`, `ZTGuestType` and
//!   `ZTStaffType` run over standalone Rust-owned memory under three fill patterns. Binds the `#[repr(C)]` mirrors to
//!   what vanilla actually writes: the first untouched byte past each type's extent, the fields the constructor sets
//!   (at the offsets `offset_of!` reports for the mirror), the fields it leaves alone, and the pool freelists after a
//!   whole construct/destroy cycle.
//! - `ZTUNITTYPE_DETOURS_ENABLED`: every detour is installed, and `init()` ran from `reimplementation_tests::init()`.
//! - `ZTUNITTYPE_READERS`: the seven field readers and `isAmphibious` over standalone fixtures of every kind, every
//!   combination of flag bytes, real vanilla against the port.
//! - `ZTUNITTYPE_CLASS_SLOTS`: `isClass` and `isCastClass` over fake types with a counting `getClass` slot and over the
//!   four kinds' real vtables, real vanilla against the port, including how often each calls `getClass`.
//! - `ZTUNITTYPE_READERS_LIVE`: every reader, both class tests and `getSoundRoot` over the live world's unit types.
//! - `ZTUNITTYPE_TYPE_ID_CACHES_LIVE`: `getDirtType`, `getDinoDirtType` and `getTrashType` against the live world's
//!   `findTypes`, with the cache primed and cleared, and the pool freelists compared across each call.

use std::io::Write;
use std::mem::{offset_of, size_of};
use std::sync::atomic::Ordering;

use openzt_detour::generated::bfunittype::GET_SOUND_ROOT as BFUNITTYPE_GET_SOUND_ROOT;
use openzt_detour::generated::ztunittype::{
    GET_DINO_DIRT_TYPE, GET_DIRT_TYPE, GET_HELP_ID, GET_NAME_ID, GET_ONLY_UNDERWATER, GET_PURCHASE_COST, GET_SOUND_ROOT, GET_SURFACE, GET_SWIMS, GET_TRASH_TYPE,
    GET_UNDERWATER, IS_AMPHIBIOUS, IS_CAST_CLASS, IS_CLASS,
};
use tracing::error;

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{string_state, word, FILL_PATTERNS};
use super::bfunittype::{class_type, compare, string_object, tag_object, take_class_calls, FAKE_CLASS};
use crate::bfentitytype::{ZTAnimalType, ZTGuestType, ZTStaffType, ZTUnitType};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::object_bytes;
use crate::ztunittype::live_support::{build_standalone_unit_type, cache_addresses, destroy_standalone_unit_type, detour_status, initialised, real, StandaloneUnitType, UnitTypeKind};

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

/// `ZTUNITTYPE_DETOURS_ENABLED` - wiring check. Also checks that `init()` ran from `reimplementation_tests::init()`.
pub(crate) fn run_ztunittype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let mut failures: Vec<String> = Vec::new();
    if !initialised() {
        failures.push("ztunittype::init() was not called".to_string());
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

const COST_OFFSET: u32 = 0x12c;
const NAME_ID_OFFSET: u32 = 0x130;
const HELP_ID_OFFSET: u32 = 0x134;
const FLAG_OFFSETS: [u32; 4] = [0x17c, 0x17d, 0x17e, 0x17f];
const FLAG_VALUES: [u8; 3] = [0, 1, 0x80];
const ID_VALUES: [u32; 6] = [0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x1234_5678];
const COST_BITS: [u32; 10] = [
    0.0f32.to_bits(),
    (-0.0f32).to_bits(),
    1.0f32.to_bits(),
    12.5f32.to_bits(),
    (-3.25f32).to_bits(),
    1.0e30f32.to_bits(),
    f32::INFINITY.to_bits(),
    f32::MIN_POSITIVE.to_bits(),
    0x7fc0_0000,
    0x0000_0001,
];

fn snapshot(this: u32, bytes: u32) -> Vec<u32> {
    (0..bytes / 4).map(|index| word(this + index * 4)).collect()
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

/// Every reader on both poles over `this`, compared with each other and with the stored bytes. Returns whether the
/// type goes underwater and whether it is amphibious.
fn compare_readers(failures: &mut Vec<String>, label: &str, this: u32) -> (bool, bool) {
    let ptr = this as *const u32;
    let flags: Vec<u8> = FLAG_OFFSETS.iter().map(|offset| get_from_memory::<u8>(this + offset)).collect();

    let (real_value, port_value) = (real::get_name_id(this), unsafe { GET_NAME_ID.hooked()(ptr) });
    compare(failures, &format!("{label} getNameID"), real_value, port_value);
    expect(failures, &format!("{label} getNameID vs field"), port_value, word(this + NAME_ID_OFFSET));
    let (real_value, port_value) = (real::get_help_id(this), unsafe { GET_HELP_ID.hooked()(ptr) });
    compare(failures, &format!("{label} getHelpID"), real_value, port_value);
    expect(failures, &format!("{label} getHelpID vs field"), port_value, word(this + HELP_ID_OFFSET));

    let (real_value, port_value) = (real::get_purchase_cost(this).to_bits(), unsafe { GET_PURCHASE_COST.hooked()(ptr) }.to_bits());
    compare(failures, &format!("{label} getPurchaseCost"), real_value, port_value);
    expect(failures, &format!("{label} getPurchaseCost vs field"), port_value, word(this + COST_OFFSET));

    let readers: [(&str, u8, u8, usize); 4] = [
        ("getSwims", real::get_swims(this), unsafe { GET_SWIMS.hooked()(ptr) }, 0),
        ("getSurface", real::get_surface(this), unsafe { GET_SURFACE.hooked()(ptr) }, 1),
        ("getUnderwater", real::get_underwater(this), unsafe { GET_UNDERWATER.hooked()(ptr) }, 2),
        ("getOnlyUnderwater", real::get_only_underwater(this), unsafe { GET_ONLY_UNDERWATER.hooked()(ptr) }, 3),
    ];
    for (name, real_value, port_value, index) in readers {
        compare(failures, &format!("{label} {name}"), real_value, port_value);
        expect(failures, &format!("{label} {name} vs field"), port_value, flags[index]);
    }

    let (real_value, port_value) = (real::is_amphibious(this), unsafe { IS_AMPHIBIOUS.hooked()(ptr) });
    compare(failures, &format!("{label} isAmphibious"), real_value, port_value);
    expect(failures, &format!("{label} isAmphibious vs fields"), port_value, (flags[2] != 0 && flags[3] == 0) as u32);
    (flags[2] != 0, port_value == 1)
}

/// `ZTUNITTYPE_READERS`
pub(crate) fn run_ztunittype_readers_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_READERS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (mut runs, mut amphibious, mut underwater_only) = (0u32, 0u32, 0u32);
    for kind in UnitTypeKind::ALL {
        for fill in FILL_PATTERNS {
            let fixture = build_standalone_unit_type(kind, fill, TYPE_NAME, SUBTYPE_NAME);
            let this = fixture.address();
            let extent = kind.extent();

            // The constructor leaves these fields as the fill pattern: both poles read it back unchanged.
            let before = snapshot(this, extent);
            compare_readers(&mut failures, &format!("{kind:?} fill={fill:#x} as constructed"), this);
            expect(&mut failures, &format!("{kind:?} fill={fill:#x} readers leave the type untouched"), snapshot(this, extent), before);

            for flags in 0..FLAG_VALUES.len().pow(4) {
                for (index, offset) in FLAG_OFFSETS.iter().enumerate() {
                    save_to_memory::<u8>(this + offset, FLAG_VALUES[flags / FLAG_VALUES.len().pow(index as u32) % FLAG_VALUES.len()]);
                }
                let (underwater, is_amphibious) = compare_readers(&mut failures, &format!("{kind:?} fill={fill:#x} flags={flags}"), this);
                amphibious += is_amphibious as u32;
                underwater_only += (underwater && !is_amphibious) as u32;
                runs += 1;
            }
            for name_id in ID_VALUES {
                for help_id in ID_VALUES {
                    save_to_memory::<u32>(this + NAME_ID_OFFSET, name_id);
                    save_to_memory::<u32>(this + HELP_ID_OFFSET, help_id);
                    compare_readers(&mut failures, &format!("{kind:?} fill={fill:#x} ids={name_id:#x}/{help_id:#x}"), this);
                    runs += 1;
                }
            }
            for bits in COST_BITS {
                save_to_memory::<u32>(this + COST_OFFSET, bits);
                compare_readers(&mut failures, &format!("{kind:?} fill={fill:#x} cost bits={bits:#x}"), this);
                runs += 1;
            }

            let guard_intact = destroy_standalone_unit_type(fixture);
            expect(&mut failures, &format!("{kind:?} fill={fill:#x} guard intact after destruction"), guard_intact, true);
        }
    }
    if amphibious == 0 || underwater_only == 0 {
        fail(&mut failures, format!("vacuous run: amphibious={amphibious} underwater-only={underwater_only}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs} amphibious={amphibious} underwater-only={underwater_only}"));
    finish_test(test_name, failures, failure_log)
}

const VTABLE_GET_CLASS: u32 = 0x14;

/// Both poles of `isClass(this, name)`: the answer and the number of `getClass` calls the real pole made.
fn is_class_both(failures: &mut Vec<String>, label: &str, this: u32, name: u32) -> (u32, u32) {
    take_class_calls();
    let real_answer = real::is_class(this, name);
    let real_calls = take_class_calls();
    let port_answer = unsafe { IS_CLASS.hooked()(this as *const u32, name as *const i8) };
    let port_calls = take_class_calls();
    compare(failures, &format!("{label} answer"), real_answer, port_answer);
    compare(failures, &format!("{label} getClass calls"), real_calls, port_calls);
    expect(failures, &format!("{label} port answer is 0 or 1"), port_answer <= 1, true);
    (real_answer, real_calls)
}

fn is_cast_class_both(failures: &mut Vec<String>, label: &str, this: u32, class: u32) -> (u32, u32) {
    take_class_calls();
    let real_answer = real::is_cast_class(this, class);
    let real_calls = take_class_calls();
    let port_answer = unsafe { IS_CAST_CLASS.hooked()(this as *const u32, class as *const i8) };
    let port_calls = take_class_calls();
    compare(failures, &format!("{label} answer"), real_answer, port_answer);
    compare(failures, &format!("{label} getClass calls"), real_calls, port_calls);
    expect(failures, &format!("{label} port answer is 0 or 1"), port_answer <= 1, true);
    (real_answer, real_calls)
}

/// `ZTUNITTYPE_CLASS_SLOTS`
pub(crate) fn run_ztunittype_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let tag = tag_object();
    let tag_text = object_bytes(tag);
    if tag_text.is_empty() {
        fail(&mut failures, "the class tag string is empty".to_string());
    }

    // A fake type whose `getClass` is a counting fake: the tag matches without asking the type, anything else is
    // compared with the type's own class.
    let this = class_type();
    let fake_text = b"zz_fake_class".to_vec();
    let fake_object = string_object(&fake_text);
    FAKE_CLASS.store(fake_object, Ordering::SeqCst);
    let mut longer_than_tag = tag_text.clone();
    longer_than_tag.push(b'x');
    let mut shorter_than_tag = tag_text.clone();
    shorter_than_tag.pop();
    let mut altered_tag = tag_text.clone();
    if let Some(last) = altered_tag.last_mut() {
        *last ^= 1;
    }
    let names: Vec<(&str, Vec<u8>)> = vec![
        ("tag text", tag_text.clone()),
        ("fake class text", fake_text.clone()),
        ("empty", Vec::new()),
        ("unrelated", b"x".to_vec()),
        ("tag plus a byte", longer_than_tag),
        ("tag minus a byte", shorter_than_tag),
        ("tag with the last byte changed", altered_tag),
        ("fake class prefix", fake_text[..fake_text.len() - 1].to_vec()),
    ];
    for (label, text) in &names {
        let (answer, calls) = is_class_both(&mut failures, &format!("isClass({label})"), this, string_object(text));
        let expected = *text == tag_text || *text == fake_text;
        expect(&mut failures, &format!("isClass({label}) expected"), answer == 1, expected);
        expect(&mut failures, &format!("isClass({label}) getClass calls"), calls, if *text == tag_text { 0 } else { 1 });
    }
    is_class_both(&mut failures, "isClass(tag object)", this, tag);
    FAKE_CLASS.store(string_object(b""), Ordering::SeqCst);
    for text in [&b""[..], b"x"] {
        is_class_both(&mut failures, &format!("isClass({text:?}) with an empty class"), this, string_object(text));
    }

    // `isCastClass` compares identity: the tag object, or the very object `getClass` returns.
    FAKE_CLASS.store(fake_object, Ordering::SeqCst);
    let same_content = string_object(&fake_text);
    let tag_copy = string_object(&tag_text);
    for (label, candidate, expected, expected_calls) in [
        ("tag object", tag, true, 0),
        ("fake class object", fake_object, true, 1),
        ("fake class content in another object", same_content, false, 1),
        ("tag content in another object", tag_copy, false, 1),
        ("null", 0, false, 1),
        ("garbage", 0x1234_5678, false, 1),
    ] {
        let (answer, calls) = is_cast_class_both(&mut failures, &format!("isCastClass({label})"), this, candidate);
        expect(&mut failures, &format!("isCastClass({label}) expected"), answer == 1, expected);
        expect(&mut failures, &format!("isCastClass({label}) getClass calls"), calls, expected_calls);
    }

    // A type whose `getClass` returns null never matches a class it is not the tag of; vanilla's `isClass` reaches
    // `BFUnitType`'s port for that, so both poles agree.
    FAKE_CLASS.store(0, Ordering::SeqCst);
    is_class_both(&mut failures, "null class isClass(other)", this, string_object(b"x"));
    is_class_both(&mut failures, "null class isClass(tag text)", this, string_object(&tag_text));
    is_cast_class_both(&mut failures, "null class isCastClass(null)", this, 0);
    is_cast_class_both(&mut failures, "null class isCastClass(other)", this, 0x10);
    take_class_calls();

    // The four kinds' real vtables: whatever `getClass` each answers with, the tests agree between poles.
    for kind in UnitTypeKind::ALL {
        let fixture = build_standalone_unit_type(kind, 0, TYPE_NAME, SUBTYPE_NAME);
        let this = fixture.address();
        let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
        let class_object = unsafe { get_class(this) };
        let class_text = object_bytes(class_object);
        let label = format!("{kind:?}");
        let (answer, _) = is_class_both(&mut failures, &format!("{label} isClass(tag text)"), this, string_object(&tag_text));
        expect(&mut failures, &format!("{label} isClass(tag text) expected"), answer, 1);
        let (answer, _) = is_class_both(&mut failures, &format!("{label} isClass(own class text)"), this, string_object(&class_text));
        expect(&mut failures, &format!("{label} isClass(own class text) expected"), answer, 1);
        let (answer, _) = is_class_both(&mut failures, &format!("{label} isClass(unrelated)"), this, string_object(b"zz_unrelated"));
        expect(&mut failures, &format!("{label} isClass(unrelated) expected"), answer, 0);
        let (answer, _) = is_cast_class_both(&mut failures, &format!("{label} isCastClass(tag object)"), this, tag);
        expect(&mut failures, &format!("{label} isCastClass(tag object) expected"), answer, 1);
        let (answer, _) = is_cast_class_both(&mut failures, &format!("{label} isCastClass(own class object)"), this, class_object);
        expect(&mut failures, &format!("{label} isCastClass(own class object) expected"), answer, 1);
        let (answer, _) = is_cast_class_both(&mut failures, &format!("{label} isCastClass(copy of own class)"), this, string_object(&class_text));
        expect(&mut failures, &format!("{label} isCastClass(copy of own class) expected"), answer, 0);
        let (answer, _) = is_cast_class_both(&mut failures, &format!("{label} isCastClass(null)"), this, 0);
        expect(&mut failures, &format!("{label} isCastClass(null) expected"), answer, 0);
        expect(&mut failures, &format!("{label} guard intact after destruction"), destroy_standalone_unit_type(fixture), true);
    }
    finish_test(test_name, failures, failure_log)
}

/// The live world's unit types whose vtable is one of the four kinds' (the kinds these readers are valid for).
fn live_unit_types() -> Vec<(u32, UnitTypeKind)> {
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
        if let Some(kind) = UnitTypeKind::ALL.into_iter().find(|kind| kind.vtable() == vtable) {
            types.push((entity_type, kind));
        }
    }
    types
}

/// `ZTUNITTYPE_READERS_LIVE`: read-only on the type, so the real types are used directly.
pub(crate) fn run_ztunittype_readers_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_READERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let tag = tag_object();
    let tag_text = object_bytes(tag);

    let types = live_unit_types();
    let (mut per_kind, mut amphibious, mut swimmers, mut non_empty_roots) = ([0u32; 4], 0u32, 0u32, 0u32);
    for &(ty, kind) in &types {
        let label = format!("{kind:?} type {ty:#x}");
        let before = snapshot(ty, kind.extent());
        let (_, is_amphibious) = compare_readers(&mut failures, &label, ty);
        amphibious += is_amphibious as u32;
        swimmers += (get_from_memory::<u8>(ty + FLAG_OFFSETS[0]) != 0) as u32;
        per_kind[UnitTypeKind::ALL.iter().position(|&k| k == kind).unwrap()] += 1;

        let (real_out, port_out, base_out) = (leak_words(vec![0; 3]), leak_words(vec![0; 3]), leak_words(vec![0; 3]));
        let real_returned = real::get_sound_root(ty, real_out);
        let port_returned = unsafe { GET_SOUND_ROOT.hooked()(ty as *const u32, port_out as *const std::ffi::c_void) } as u32;
        unsafe { BFUNITTYPE_GET_SOUND_ROOT.hooked()(ty as *const u32, base_out as *const std::ffi::c_void) };
        expect(&mut failures, &format!("{label} getSoundRoot real returns out"), real_returned, real_out);
        expect(&mut failures, &format!("{label} getSoundRoot port returns out"), port_returned, port_out);
        let (real_root, port_root, base_root) = (object_bytes(real_out), object_bytes(port_out), object_bytes(base_out));
        compare(&mut failures, &format!("{label} getSoundRoot"), real_root, port_root.clone());
        expect(&mut failures, &format!("{label} getSoundRoot vs BFUnitType's"), port_root.clone(), base_root);
        non_empty_roots += !port_root.is_empty() as u32;

        let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(ty, VTABLE_GET_CLASS) };
        let class_object = unsafe { get_class(ty) };
        let class_text = object_bytes(class_object);
        let (answer, _) = is_cast_class_both(&mut failures, &format!("{label} isCastClass(own class object)"), ty, class_object);
        expect(&mut failures, &format!("{label} isCastClass(own class object) expected"), answer, 1);
        for (what, text) in [("tag text", tag_text.clone()), ("own class text", class_text), ("unrelated", b"zz_unrelated".to_vec())] {
            let (answer, _) = is_class_both(&mut failures, &format!("{label} isClass({what})"), ty, string_object(&text));
            expect(&mut failures, &format!("{label} isClass({what}) expected"), answer == 1, what != "unrelated");
        }
        is_cast_class_both(&mut failures, &format!("{label} isCastClass(tag object)"), ty, tag);
        is_cast_class_both(&mut failures, &format!("{label} isCastClass(null)"), ty, 0);

        expect(&mut failures, &format!("{label} readers and class tests leave the type untouched"), snapshot(ty, kind.extent()), before);
    }

    if types.is_empty() || per_kind[0] + per_kind[1] == 0 || non_empty_roots == 0 {
        fail(&mut failures, format!("vacuous run: types={} per kind (unit, animal, guest, staff)={per_kind:?} non_empty_roots={non_empty_roots}", types.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} per kind={per_kind:?} amphibious={amphibious} swimmers={swimmers} non-empty sound roots={non_empty_roots}", types.len()));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPE_TYPE_ID_CACHES_LIVE`: the three getters share one shape, so each runs the same three scenarios: a primed
/// cache is returned untouched, a cleared cache is filled the same way by both poles, and neither pole changes the pool.
pub(crate) fn run_ztunittype_type_id_caches_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_TYPE_ID_CACHES_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    type Getter = fn() -> i32;
    let port_dirt: Getter = || unsafe { GET_DIRT_TYPE.hooked()() };
    let port_dino: Getter = || unsafe { GET_DINO_DIRT_TYPE.hooked()() };
    let port_trash: Getter = || unsafe { GET_TRASH_TYPE.hooked()() };
    let getters: [(&str, Getter, Getter); 3] = [
        ("getDirtType", real::get_dirt_type, port_dirt),
        ("getDinoDirtType", real::get_dino_dirt_type, port_dino),
        ("getTrashType", real::get_trash_type, port_trash),
    ];
    let caches = cache_addresses();
    let world = globals().ztworldmgr();
    let live_types: Vec<u32> = (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(get_from_memory::<u32>).collect();

    let mut found = 0u32;
    for (index, (name, real_getter, port_getter)) in getters.iter().enumerate() {
        let cache = caches[index];
        let original: i32 = get_from_memory(cache);

        save_to_memory::<i32>(cache, 0x5eed);
        let (real_primed, port_primed) = (real_getter(), port_getter());
        expect(&mut failures, &format!("{name} primed cache, real"), real_primed, 0x5eed);
        expect(&mut failures, &format!("{name} primed cache, port"), port_primed, 0x5eed);
        expect(&mut failures, &format!("{name} primed cache untouched"), get_from_memory::<i32>(cache), 0x5eed);

        save_to_memory::<i32>(cache, 0);
        let before = pool_lengths();
        let real_found = real_getter();
        let (real_cache, after_real) = (get_from_memory::<i32>(cache), pool_lengths());
        save_to_memory::<i32>(cache, 0);
        let port_found = port_getter();
        let (port_cache, after_port) = (get_from_memory::<i32>(cache), pool_lengths());
        expect(&mut failures, &format!("{name} lookup result"), port_found, real_found);
        expect(&mut failures, &format!("{name} cache after lookup"), port_cache, real_cache);
        expect(&mut failures, &format!("{name} returns the cache"), port_found, port_cache);
        expect(&mut failures, &format!("{name} real lookup leaves the pool balanced"), after_real.clone(), before.clone());
        expect(&mut failures, &format!("{name} port lookup leaves the pool balanced"), after_port, before);
        if port_found != 0 {
            found += 1;
            if !live_types.contains(&(port_found as u32)) {
                fail(&mut failures, format!("{name}: {port_found:#x} is not one of the world's entity types"));
            }
            expect(&mut failures, &format!("{name} second call returns the cache"), port_getter(), port_found);
        }

        save_to_memory::<i32>(cache, original);
    }
    if found == 0 {
        fail(&mut failures, "vacuous run: no lookup found a type".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: lookups that found a type={found} of 3"));
    finish_test(test_name, failures, failure_log)
}
