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
//! - `ZTUNITTYPE_TRICKS`: `getTrick` and `setTrickAvailable` over Rust-owned nodes spliced into each kind's fixture
//!   (unspliced before the vanilla destructor runs), including how `updateAvailableTrickList` is called.
//! - `ZTUNITTYPE_SHOW_ITEM`: `getShowItem` over a script registered in the Rust-owned show-script store.
//! - `ZTUNITTYPE_TRICKS_LIVE`: both trick calls over the live world's own types' trick lists.

use std::io::Write;
use std::mem::{offset_of, size_of};
use std::sync::atomic::Ordering;

use openzt_detour::generated::bfunittype::GET_SOUND_ROOT as BFUNITTYPE_GET_SOUND_ROOT;
use openzt_detour::generated::ztui_showpanel::UPDATE_AVAILABLE_TRICK_LIST;
use openzt_detour::generated::ztunittype::{
    GET_DINO_DIRT_TYPE, GET_DIRT_TYPE, GET_HELP_ID, GET_NAME_ID, GET_ONLY_UNDERWATER, GET_PURCHASE_COST, GET_SOUND_ROOT, GET_SURFACE, GET_SWIMS, GET_TRASH_TYPE,
    GET_SHOW_ITEM, GET_TRICK, GET_UNDERWATER, IS_AMPHIBIOUS, IS_CAST_CLASS, IS_CLASS, SET_TRICK_AVAILABLE,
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

// ---- trick list (`getTrick`, `setTrickAvailable`) and `getShowItem` --------------------------------------------

const TRICK_NODE_WORDS: usize = 0x84 / 4;
const NODE_FILLER: u32 = 0xa5a5_a5a5;
const TRICK_AVAILABLE_OFFSET: u32 = 0xc;
const TRICK_ID_OFFSET: u32 = 0xe;

/// Rust-owned nodes of a trick list, spliced between a fixture's own sentinel and itself. They must be unspliced before
/// the fixture is destroyed: vanilla's destructor frees the list's nodes through the pool.
struct TrickNodes {
    nodes: Vec<Box<[u32; TRICK_NODE_WORDS]>>,
}

impl TrickNodes {
    /// One node per `(id, available)`, in order, every other byte the filler pattern.
    fn new(tricks: &[(u16, u8)]) -> TrickNodes {
        let nodes = tricks
            .iter()
            .map(|&(id, available)| {
                let node = Box::new([NODE_FILLER; TRICK_NODE_WORDS]);
                let address = node.as_ptr() as u32;
                save_to_memory::<u8>(address + TRICK_AVAILABLE_OFFSET, available);
                save_to_memory::<u16>(address + TRICK_ID_OFFSET, id);
                node
            })
            .collect();
        TrickNodes { nodes }
    }

    fn address(&self, index: usize) -> u32 {
        self.nodes[index].as_ptr() as u32
    }

    fn splice(&self, sentinel: u32) {
        let mut previous = sentinel;
        for index in 0..self.nodes.len() {
            let node = self.address(index);
            save_to_memory::<u32>(previous, node);
            save_to_memory::<u32>(node + 4, previous);
            previous = node;
        }
        save_to_memory::<u32>(previous, sentinel);
        save_to_memory::<u32>(sentinel + 4, previous);
    }

    fn unsplice(sentinel: u32) {
        save_to_memory::<u32>(sentinel, sentinel);
        save_to_memory::<u32>(sentinel + 4, sentinel);
    }

    /// The nodes' bytes past the two link words, in list order.
    fn payload(&self) -> Vec<Vec<u32>> {
        self.nodes.iter().map(|node| node[2..].to_vec()).collect()
    }
}

fn trick_scenarios() -> Vec<(&'static str, Vec<(u16, u8)>)> {
    vec![
        ("empty", vec![]),
        ("one", vec![(5, 0)]),
        ("one, available", vec![(5, 1)]),
        ("three", vec![(1, 0), (2, 1), (3, 0)]),
        ("duplicate ids", vec![(7, 0), (7, 1), (9, 0)]),
        ("id zero and max", vec![(0, 0), (0xffff, 1), (0x8000, 0)]),
        ("odd flag bytes", vec![(4, 0x80), (6, 0xff), (8, 2)]),
    ]
}

fn trick_queries(tricks: &[(u16, u8)]) -> Vec<u32> {
    let mut queries: Vec<u32> = vec![0, 4, 0xffff, 0x1_0000, 0xffff_ffff, 0x8000_0000];
    for &(id, _) in tricks {
        queries.extend([u32::from(id), u32::from(id) + 0x1_0000, u32::from(id) | 0x8000_0000, u32::from(id).wrapping_add(1)]);
    }
    queries
}

static TRICK_LIST_UPDATES: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
static TRICK_LIST_RECORDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TRICK_LIST_THREAD: std::sync::Mutex<Option<std::thread::ThreadId>> = std::sync::Mutex::new(None);

fn recording_trick_list_updates() -> bool {
    TRICK_LIST_RECORDING.load(Ordering::SeqCst) && *TRICK_LIST_THREAD.lock().unwrap() == Some(std::thread::current().id())
}

#[openzt_detour_macro::detour_mod]
mod trick_list_recorder {
    use super::*;

    /// While recording, `updateAvailableTrickList` is logged instead of run, so a fixture or live type can be passed to it.
    #[detour(UPDATE_AVAILABLE_TRICK_LIST)]
    unsafe extern "cdecl" fn update_available_trick_list(argument: *const i32) {
        if recording_trick_list_updates() {
            TRICK_LIST_UPDATES.lock().unwrap().push(argument as u32);
        } else {
            unsafe { UPDATE_AVAILABLE_TRICK_LIST_DETOUR.call(argument) }
        }
    }
}

fn start_recording_trick_list_updates() -> Result<(), String> {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    let mut result = Ok(());
    INSTALLED.call_once(|| {
        if let Err(e) = unsafe { trick_list_recorder::init_detours() } {
            result = Err(format!("could not install the trick list recorder: {e:?}"));
        }
    });
    result?;
    TRICK_LIST_UPDATES.lock().unwrap().clear();
    *TRICK_LIST_THREAD.lock().unwrap() = Some(std::thread::current().id());
    TRICK_LIST_RECORDING.store(true, Ordering::SeqCst);
    Ok(())
}

fn stop_recording_trick_list_updates() {
    TRICK_LIST_RECORDING.store(false, Ordering::SeqCst);
    *TRICK_LIST_THREAD.lock().unwrap() = None;
    TRICK_LIST_UPDATES.lock().unwrap().clear();
}

fn take_trick_list_updates() -> Vec<u32> {
    std::mem::take(&mut *TRICK_LIST_UPDATES.lock().unwrap())
}

/// `ZTUNITTYPE_TRICKS`: `getTrick` and `setTrickAvailable` over Rust-owned nodes spliced into each kind's fixture.
pub(crate) fn run_ztunittype_tricks_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_TRICKS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    if let Err(message) = start_recording_trick_list_updates() {
        fail(&mut failures, message);
        return finish_test(test_name, failures, failure_log);
    }

    let (mut lookups, mut found, mut sets, mut changed) = (0u32, 0u32, 0u32, 0u32);
    for kind in UnitTypeKind::ALL {
        for fill in FILL_PATTERNS {
            let fixture = build_standalone_unit_type(kind, fill, TYPE_NAME, SUBTYPE_NAME);
            let this = fixture.address();
            let sentinel = word(this + offset_of!(ZTUnitType, trick_list) as u32);
            let before = snapshot(this, kind.extent());

            for (scenario, tricks) in trick_scenarios() {
                let label = format!("{kind:?} fill={fill:#x} {scenario}");
                let nodes = TrickNodes::new(&tricks);
                nodes.splice(sentinel);
                let payload = nodes.payload();

                for id in trick_queries(&tricks) {
                    let real_found = real::get_trick(this, id);
                    let port_found = unsafe { GET_TRICK.hooked()(this as *const u32, id) } as u32;
                    compare(&mut failures, &format!("{label} getTrick({id:#x})"), real_found, port_found);
                    let expected = tricks.iter().position(|&(trick, _)| u32::from(trick) == id).map_or(0, |index| nodes.address(index) + 8);
                    expect(&mut failures, &format!("{label} getTrick({id:#x}) expected"), port_found, expected);
                    lookups += 1;
                    found += (port_found != 0) as u32;
                }
                expect(&mut failures, &format!("{label} lookups leave the nodes untouched"), nodes.payload(), payload);
                TrickNodes::unsplice(sentinel);

                // Twin node sets: the real pole on one, the port on the other, then the same bytes either way.
                for id in trick_queries(&tricks) {
                    for available in [true, false] {
                        let (real_nodes, port_nodes) = (TrickNodes::new(&tricks), TrickNodes::new(&tricks));
                        take_trick_list_updates();
                        real_nodes.splice(sentinel);
                        real::set_trick_available(this, id, available);
                        TrickNodes::unsplice(sentinel);
                        let real_updates = take_trick_list_updates();
                        port_nodes.splice(sentinel);
                        unsafe { SET_TRICK_AVAILABLE.hooked()(this as *const u32, id, available) };
                        TrickNodes::unsplice(sentinel);
                        let port_updates = take_trick_list_updates();

                        let step = format!("{label} setTrickAvailable({id:#x}, {available})");
                        compare(&mut failures, &format!("{step} nodes"), real_nodes.payload(), port_nodes.payload());
                        compare(&mut failures, &format!("{step} updateAvailableTrickList calls"), real_updates.clone(), port_updates);
                        let target = tricks.iter().position(|&(trick, _)| u32::from(trick) == id);
                        expect(&mut failures, &format!("{step} updateAvailableTrickList calls expected"), real_updates, if target.is_some() { vec![this] } else { vec![] });
                        for (index, &(_, initial)) in tricks.iter().enumerate() {
                            let expected = if Some(index) == target { available as u8 } else { initial };
                            expect(&mut failures, &format!("{step} node {index} flag"), get_from_memory::<u8>(port_nodes.address(index) + TRICK_AVAILABLE_OFFSET), expected);
                        }
                        sets += 1;
                        changed += target.is_some() as u32;
                    }
                }
            }
            expect(&mut failures, &format!("{kind:?} fill={fill:#x} the type is untouched"), snapshot(this, kind.extent()), before);
            let guard_intact = destroy_standalone_unit_type(fixture);
            expect(&mut failures, &format!("{kind:?} fill={fill:#x} guard intact after destruction"), guard_intact, true);
        }
    }
    stop_recording_trick_list_updates();
    if found == 0 || changed == 0 {
        fail(&mut failures, format!("vacuous run: found={found} changed={changed}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: lookups={lookups} found={found} sets={sets} sets that hit a trick={changed}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPE_SHOW_ITEM`: `getShowItem` over a script registered in the Rust-owned show-script store.
pub(crate) fn run_ztunittype_show_item_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::util::ZTBufferString;
    use crate::ztshow::script::{
        live_support::raw_item_matching_type,
        mgr::{add_item, get_script, register_script, unregister_script_by_id},
        ZTShowScriptItemRaw,
    };

    let test_name = "ZTUNITTYPE_SHOW_ITEM";
    let mut failures: Vec<String> = Vec::new();
    let Some(script_id) = register_script(0x1234_5678, 0) else {
        fail(&mut failures, "could not register a show script".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let handle = get_script(script_id);
    let item_ids: [u16; 4] = [3, 9, 0x2c23, 0xffff];
    for (index, &id) in item_ids.iter().enumerate() {
        let mut item = raw_item_matching_type(0, id);
        let name: &'static mut [u8] = Box::leak(format!("trick{index}\0").into_bytes().into_boxed_slice());
        let start = name.as_ptr() as u32;
        item.name = ZTBufferString::from_raw_parts(start, start + name.len() as u32 - 1, start + name.len() as u32);
        item.satisfaction = 100 + index as u32;
        add_item(handle, &item);
    }

    // What an item says about itself: null, or its id, satisfaction and name.
    let describe = |item: u32| -> Option<(u16, u32, Vec<u8>)> {
        if item == 0 {
            return None;
        }
        let raw = unsafe { ref_from_memory::<ZTShowScriptItemRaw>(item) };
        Some((raw.id, raw.satisfaction, object_bytes(item + 0x10)))
    };

    let script_id_u32 = u32::from(script_id);
    let scripts: [(&str, u32); 5] = [
        ("registered script", script_id_u32),
        ("registered script with high bits", script_id_u32 | 0x1_0000),
        ("registered script with top bit", script_id_u32 | 0x8000_0000),
        ("unregistered script", script_id_u32.wrapping_add(0x1000)),
        ("script zero", 0),
    ];
    let mut tricks: Vec<u16> = item_ids.to_vec();
    tricks.extend([0, 1, 4, 0x2c24, 0x7fff]);
    let (mut runs, mut hits) = (0u32, 0u32);
    for (script_label, script) in scripts {
        for &trick in &tricks {
            let label = format!("getShowItem(trick {trick:#x}, {script_label})");
            let real_item = describe(real::get_show_item(trick, script));
            let port_item = describe(unsafe { GET_SHOW_ITEM.hooked()(trick, script) });
            compare(&mut failures, &label, real_item, port_item.clone());
            let expected_hit = (script as u16 == script_id) && item_ids.contains(&trick);
            expect(&mut failures, &format!("{label} found"), port_item.is_some(), expected_hit);
            runs += 1;
            hits += port_item.is_some() as u32;
        }
    }
    unregister_script_by_id(script_id);
    if hits == 0 {
        fail(&mut failures, "vacuous run: no lookup found an item".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs} hits={hits}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPE_TRICKS_LIVE`: every live unit type's own trick list. `getTrick` is read-only; `setTrickAvailable` flips a
/// trick's flag on each pole in turn and restores it, with `updateAvailableTrickList` recorded rather than run.
pub(crate) fn run_ztunittype_tricks_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_TRICKS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    if let Err(message) = start_recording_trick_list_updates() {
        fail(&mut failures, message);
        return finish_test(test_name, failures, failure_log);
    }

    let types = live_unit_types();
    let (mut with_tricks, mut tricks_seen, mut flips) = (0u32, 0u32, 0u32);
    for &(ty, kind) in &types {
        let head: u32 = get_from_memory(ty + offset_of!(ZTUnitType, trick_list) as u32);
        let mut node: u32 = get_from_memory(head);
        let mut ids = Vec::new();
        while node != head {
            ids.push((node, get_from_memory::<u16>(node + TRICK_ID_OFFSET)));
            node = get_from_memory(node);
        }
        with_tricks += !ids.is_empty() as u32;
        let before = snapshot(ty, kind.extent());
        for &(node, id) in &ids {
            let label = format!("{kind:?} type {ty:#x} trick {id:#x}");
            let (real_found, port_found) = (real::get_trick(ty, u32::from(id)), unsafe { GET_TRICK.hooked()(ty as *const u32, u32::from(id)) } as u32);
            compare(&mut failures, &format!("{label} getTrick"), real_found, port_found);
            let first = ids.iter().find(|&&(_, other)| other == id).map(|&(first_node, _)| first_node + 8);
            expect(&mut failures, &format!("{label} getTrick expected"), Some(port_found), first);
            tricks_seen += 1;

            if first == Some(node + 8) {
                let flag = node + TRICK_AVAILABLE_OFFSET;
                let original: u8 = get_from_memory(flag);
                for pole_real in [true, false] {
                    let pole = if pole_real { "real" } else { "port" };
                    let flipped = original == 0;
                    take_trick_list_updates();
                    if pole_real {
                        real::set_trick_available(ty, u32::from(id), flipped);
                    } else {
                        unsafe { SET_TRICK_AVAILABLE.hooked()(ty as *const u32, u32::from(id), flipped) };
                    }
                    let updates = take_trick_list_updates();
                    expect(&mut failures, &format!("{label} flag after set ({pole})"), get_from_memory::<u8>(flag), flipped as u8);
                    expect(&mut failures, &format!("{label} updates ({pole})"), updates, vec![ty]);
                    save_to_memory::<u8>(flag, original);
                    flips += 1;
                }
            }
        }
        expect(&mut failures, &format!("{kind:?} type {ty:#x} the type is untouched"), snapshot(ty, kind.extent()), before);
    }
    stop_recording_trick_list_updates();
    if types.is_empty() {
        fail(&mut failures, "vacuous run: no live unit types".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} with tricks={with_tricks} tricks={tricks_seen} flag flips={flips}", types.len()));
    finish_test(test_name, failures, failure_log)
}
