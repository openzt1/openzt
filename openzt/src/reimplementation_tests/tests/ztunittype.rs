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
//! - `ZTUNITTYPE_CONSTRUCTOR`, `ZTUNITTYPE_DESTRUCTOR`, `ZTUNITTYPE_DELETING_DESTRUCTOR`: the lifecycle over standalone
//!   fixtures, real vanilla against the port, with vectors, trick nodes and a list image to free.
//! - `ZTUNITTYPE_LOAD_DATA`: `loadData` over a type with a fake vtable whose load substeps record their calls.
//! - `ZTUNITTYPE_CREATE_ENTITY_LIVE`: `createEntity` over a sample of the live world's unit types.

use std::io::Write;
use std::mem::{offset_of, size_of};
use std::sync::atomic::Ordering;

use openzt_detour::generated::bfunittype::GET_SOUND_ROOT as BFUNITTYPE_GET_SOUND_ROOT;
use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};
use openzt_detour::generated::ztunit::{CONSTRUCTOR as ZTUNIT_CONSTRUCTOR, DESTRUCTOR_1 as ZTUNIT_DESTRUCTOR_1};
use openzt_detour::generated::ztunittype::{
    CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, LOAD_DATA, GET_DINO_DIRT_TYPE, GET_DIRT_TYPE, GET_HELP_ID, GET_NAME_ID, GET_ONLY_UNDERWATER, GET_PURCHASE_COST, GET_SOUND_ROOT, GET_SURFACE, GET_SWIMS, GET_TRASH_TYPE,
    GET_DIVE_ANIM_SYMBOL, GET_RISE_ANIM_SYMBOL, GET_SUB_IDLE_ANIM_SYMBOL, GET_SUB_SWIM_ANIM_SYMBOL, GET_SURF_IDLE_ANIM_SYMBOL, GET_SURF_SWIM_ANIM_SYMBOL,
    GET_SHOW_ITEM, GET_TRICK, GET_UNDERWATER, IS_AMPHIBIOUS, IS_CAST_CLASS, IS_CLASS, SET_TRICK_AVAILABLE,
};
use tracing::error;

use super::bfentity::{pool_buffer, pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{c_string, string_state, tree_shape, word, FILL_PATTERNS, MISSING_CONFIG, NAME_CASES};
use super::bfunittype::{class_type, compare, forward_type, string_object, tag_object, take_class_calls, take_steps, FAKE_CLASS, LOAD_STEPS, VTABLE_GET_NAME_ID};
use crate::bfentitytype::{ZTAnimalType, ZTGuestType, ZTStaffType, ZTUnitType};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztunittype::live_support::{
    build_standalone_unit_type, cache_addresses, destroy_standalone_unit_type, detour_status, initialised, real, unbuilt_standalone_unit_type, StandaloneUnitType, UnitTypeKind,
};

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

/// `ZTUNITTYPE_SET_IDLE_ANIMATION_LIVE`: `ZTUnitType::setIdleAnimation` over every live unit type, the stored idle and
/// water idle animations reset to a sentinel before each pole.
pub(crate) fn run_ztunittype_set_idle_animation_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztunittype::SET_IDLE_ANIMATION;
    const SENTINEL: u32 = 0xdead_beef;
    let test_name = "ZTUNITTYPE_SET_IDLE_ANIMATION_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let slots = [offset_of!(ZTUnitType, bfunit_type) as u32 + offset_of!(crate::bfentitytype::BFEntityType, idle_anim) as u32, offset_of!(ZTUnitType, water_idle_anim) as u32];

    let types = live_unit_types();
    let (mut found, mut missed) = (0u32, 0u32);
    for &(ty, kind) in &types {
        let label = format!("{kind:?} type {ty:#x}");
        let saved = slots.map(|slot| word(ty + slot));
        let observe = |port: bool| {
            for slot in slots {
                save_to_memory(ty + slot, SENTINEL);
            }
            take_class_calls();
            let answer = if port { unsafe { SET_IDLE_ANIMATION.hooked()(ty as *const u32) } } else { real::set_idle_animation(ty) };
            (answer & 0xff, slots.map(|slot| word(ty + slot)), take_class_calls())
        };
        let (vanilla, port) = (observe(false), observe(true));
        compare(&mut failures, &label, vanilla, port);
        found += vanilla.0;
        missed += u32::from(vanilla.0 == 0);
        for (slot, value) in slots.into_iter().zip(saved) {
            save_to_memory(ty + slot, value);
        }
    }
    if types.is_empty() || found == 0 {
        fail(&mut failures, format!("vacuous run: types={} found={found}", types.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} found={found} missed={missed}", types.len()));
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

pub(super) fn start_recording_trick_list_updates() -> Result<(), String> {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        crate::ztui_panels::live_support::UPDATE_AVAILABLE_TRICK_LIST.lock().unwrap().push(intercept_trick_list);
    });
    TRICK_LIST_UPDATES.lock().unwrap().clear();
    *TRICK_LIST_THREAD.lock().unwrap() = Some(std::thread::current().id());
    TRICK_LIST_RECORDING.store(true, Ordering::SeqCst);
    Ok(())
}

pub(super) fn stop_recording_trick_list_updates() {
    TRICK_LIST_RECORDING.store(false, Ordering::SeqCst);
    *TRICK_LIST_THREAD.lock().unwrap() = None;
    TRICK_LIST_UPDATES.lock().unwrap().clear();
}

pub(super) fn take_trick_list_updates() -> Vec<u32> {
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

const BASE_PLAIN_RANGES: [(u32, u32); 3] = [(0x04, 0x10), (0x1c, 0x80), (0xb0, 0xd0)];
const BASE_TREES: [u32; 4] = [0x80, 0x8c, 0xd0, 0xe8];
pub(super) const VECTOR_OFFSETS: [u32; 3] = [0x188, 0x194, 0x1a0];
const VECTOR_ELEMENT_BYTES: u32 = 0x14;
const TRICK_NODE_BYTES: u32 = 0x84;
const TRICK_NODE_STRINGS: [u32; 6] = [0x78, 0x6c, 0x3c, 0x30, 0x24, 0x18];
const BFENTITYTYPE_VTABLE_RVA: u32 = 0x0022_e28c;
const LIST_IMAGE_BASE_VTABLE_RVA: u32 = 0x0023_5830;
pub(super) const LIFECYCLE_FILL: u32 = 0xa5a5_a5a5;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

pub(super) fn pool_delta(before: &[u32], after: &[u32]) -> Vec<i64> {
    before.iter().zip(after).map(|(b, a)| i64::from(*a) - i64::from(*b)).collect()
}

fn construct_pole(port: bool, this: u32, type_string: &VanillaString, subtype_string: &VanillaString, path: &[u8]) -> u32 {
    if port {
        unsafe { CONSTRUCTOR.hooked()(this as *const u32, type_string.as_ptr(), subtype_string.as_ptr() as *const i32, path.as_ptr()) as u32 }
    } else {
        real::constructor(this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32)
    }
}

fn destroy_pole(port: bool, this: u32) {
    if port {
        unsafe { DESTRUCTOR_0.hooked()(this as *const u32) };
    } else {
        real::destructor(this);
    }
}

/// Compares the `BFEntityType` part of two constructed types: its plain words, strings and trees.
fn compare_base_part(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32) {
    for (start, end) in BASE_PLAIN_RANGES {
        for offset in (start..end).step_by(4) {
            compare(failures, &format!("{label}: base word +{offset:#x}"), word(real_this + offset), word(port_this + offset));
        }
    }
    for slot in [0x10u32, 0x98, 0xa4, 0xdc, 0xf4] {
        compare(failures, &format!("{label}: base string +{slot:#x}"), string_state(real_this + slot), string_state(port_this + slot));
    }
    for tree in BASE_TREES {
        compare(failures, &format!("{label}: base tree +{tree:#x}"), tree_shape(real_this + tree), tree_shape(port_this + tree));
    }
}

/// `ZTUNITTYPE_CONSTRUCTOR`: the constructor over standalone fixtures under every fill pattern, name and config path,
/// the real body against the port, including the pool freelists it draws from and what a destroy gives back.
pub(crate) fn run_ztunittype_constructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_CONSTRUCTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    // The first construction with a missing config file takes a pool node it never returns, whichever pole runs first.
    // Paying it here keeps that one-time allocation out of the first measured run.
    {
        let fixture = unbuilt_standalone_unit_type(UnitTypeKind::Unit, 0xa5a5_a5a5);
        let (type_string, subtype_string) = (VanillaString::new("warm"), VanillaString::new("w"));
        let path = c_string(MISSING_CONFIG);
        construct_pole(false, fixture.address(), &type_string, &subtype_string, &path);
        real::destructor(fixture.address());
    }

    let mut runs = 0u32;
    for fill in FILL_PATTERNS {
        for (type_name, subtype) in NAME_CASES {
            for config_path in ["", MISSING_CONFIG] {
                let label = format!("fill={fill:#x} type={type_name:?} subtype={subtype:?} path={config_path:?}");
                let real_fixture = unbuilt_standalone_unit_type(UnitTypeKind::Unit, fill);
                let port_fixture = unbuilt_standalone_unit_type(UnitTypeKind::Unit, fill);
                let (real_this, port_this) = (real_fixture.address(), port_fixture.address());
                let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
                let path = c_string(config_path);

                let before = pool_lengths();
                let real_ret = construct_pole(false, real_this, &type_string, &subtype_string, &path);
                let after_real = pool_lengths();
                let port_ret = construct_pole(true, port_this, &type_string, &subtype_string, &path);
                let after_port = pool_lengths();
                expect(&mut failures, &format!("{label}: real returns this"), real_ret, real_this);
                expect(&mut failures, &format!("{label}: port returns this"), port_ret, port_this);
                compare(&mut failures, &format!("{label}: pool freelist change of the constructor"), pool_delta(&before, &after_real), pool_delta(&after_real, &after_port));

                for (pole, this, fixture) in [("real", real_this, &real_fixture), ("port", port_this, &port_fixture)] {
                    let label = format!("{label} {pole}");
                    expect(&mut failures, &format!("{label}: vtable"), word(this), UnitTypeKind::Unit.vtable());
                    check_unit_part(&mut failures, &label, this, fill);
                    expect(&mut failures, &format!("{label}: guard intact"), fixture.guard_intact(), true);
                    expect(&mut failures, &format!("{label}: type name"), object_bytes(this + 0x98), type_name.as_bytes().to_vec());
                    expect(&mut failures, &format!("{label}: subtype name"), object_bytes(this + 0xa4), subtype.as_bytes().to_vec());
                }
                compare_base_part(&mut failures, &label, real_this, port_this);
                for slot in [0x15cu32, 0x168] {
                    compare(&mut failures, &format!("{label}: string +{slot:#x}"), string_state(real_this + slot), string_state(port_this + slot));
                }

                real::destructor(real_this);
                real::destructor(port_this);
                expect(&mut failures, &format!("{label}: pool freelists balanced"), pool_lengths(), before);
                runs += 1;
            }
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

/// An empty string of capacity 8 built in place, as the type's vectors and nodes hold them.
unsafe fn construct_empty_string(slot: u32) {
    crate::vanilla_string::construct_reserved(slot, 8);
    save_to_memory::<u8>(word(slot + 4), 0);
}

/// Gives the vector at `this + vector` a pool buffer of `count + spare` elements, `count` of them holding a string.
pub(super) fn fill_vector(this: u32, vector: u32, count: u32, spare: u32) {
    let capacity = count + spare;
    if capacity == 0 {
        return;
    }
    let buffer = pool_buffer(capacity * VECTOR_ELEMENT_BYTES);
    for index in 0..capacity {
        let element = buffer + index * VECTOR_ELEMENT_BYTES;
        for offset in (0..VECTOR_ELEMENT_BYTES).step_by(4) {
            save_to_memory::<u32>(element + offset, 0x1111_1111);
        }
        if index < count {
            unsafe { construct_empty_string(element + 8) };
        }
    }
    save_to_memory::<u32>(this + vector, buffer);
    save_to_memory::<u32>(this + vector + 4, buffer + count * VECTOR_ELEMENT_BYTES);
    save_to_memory::<u32>(this + vector + 8, buffer + capacity * VECTOR_ELEMENT_BYTES);
}

/// Links `nodes` vanilla-allocated trick-list nodes (six strings each) after the type's own head node.
pub(super) fn add_trick_nodes(this: u32, nodes: u32) {
    let head = word(this + 0x1ac);
    for _ in 0..nodes {
        let node = unsafe { OPERATOR_NEW.original()(TRICK_NODE_BYTES) } as u32;
        for offset in (0..TRICK_NODE_BYTES).step_by(4) {
            save_to_memory::<u32>(node + offset, NODE_FILLER);
        }
        for string in TRICK_NODE_STRINGS {
            unsafe { construct_empty_string(node + string) };
        }
        let previous = word(head + 4);
        save_to_memory::<u32>(node, head);
        save_to_memory::<u32>(node + 4, previous);
        save_to_memory::<u32>(previous, node);
        save_to_memory::<u32>(head + 4, node);
    }
}

static IMAGE_DELETES: std::sync::Mutex<Vec<(u32, u32)>> = std::sync::Mutex::new(Vec::new());

/// Slot 0 of a fake list image's vtable: records `(this, flags)`.
extern "thiscall" fn fake_image_delete(this: u32, flags: u32) {
    IMAGE_DELETES.lock().unwrap().push((this, flags));
}

/// The `(image, flags)` calls fake list images have recorded since the last call.
pub(super) fn take_image_deletes() -> Vec<(u32, u32)> {
    std::mem::take(&mut *IMAGE_DELETES.lock().unwrap())
}

pub(super) fn fake_image() -> u32 {
    let vtable = leak_words(vec![fake_image_delete as extern "thiscall" fn(u32, u32) as usize as u32]);
    leak_words(vec![vtable, 0])
}

/// `ZTUNITTYPE_DESTRUCTOR`: the destructor over types holding strings in each vector, trick nodes and a list image,
/// the real body against the port. Pool freelists must return to where they started, and both poles must leave the same
/// vtable words and call the image's destructor the same way.
pub(crate) fn run_ztunittype_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_DESTRUCTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (type_string, subtype_string) = (VanillaString::new(TYPE_NAME), VanillaString::new(SUBTYPE_NAME));
    let path = c_string("");
    let mut cycles = 0u32;
    for counts in [[0u32, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 1], [1, 2, 3]] {
        for spare in [0u32, 2] {
            for nodes in [0u32, 1, 4] {
                for image in [false, true] {
                    let label = format!("counts={counts:?} spare={spare} nodes={nodes} image={image}");
                    let mut deltas: Vec<Vec<i64>> = Vec::new();
                    let mut states = Vec::new();
                    for port in [false, true] {
                        let fixture = unbuilt_standalone_unit_type(UnitTypeKind::Unit, LIFECYCLE_FILL);
                        let this = fixture.address();
                        let cycle_before = pool_lengths();
                        construct_pole(false, this, &type_string, &subtype_string, &path);
                        for (vector, count) in VECTOR_OFFSETS.into_iter().zip(counts) {
                            fill_vector(this, vector, count, spare);
                        }
                        add_trick_nodes(this, nodes);
                        let fake = if image { fake_image() } else { 0 };
                        save_to_memory::<u32>(this + 0x178, fake);

                        IMAGE_DELETES.lock().unwrap().clear();
                        let before = pool_lengths();
                        destroy_pole(port, this);
                        let after = pool_lengths();
                        deltas.push(pool_delta(&before, &after));
                        let deletes: Vec<(bool, u32)> =
                            std::mem::take(&mut *IMAGE_DELETES.lock().unwrap()).into_iter().map(|(object, flags)| (object == fake, flags)).collect();
                        states.push((word(this), word(this + 0x174), word(this + 0x178), deletes));
                        expect(&mut failures, &format!("{label}: port={port} guard intact"), fixture.guard_intact(), true);
                        expect(&mut failures, &format!("{label}: port={port} pool freelists balanced"), pool_lengths(), cycle_before);
                    }
                    compare(&mut failures, &format!("{label}: pool freelist change of the destructor"), deltas[0].clone(), deltas[1].clone());
                    compare(&mut failures, &format!("{label}: state after"), states[0].clone(), states[1].clone());
                    expect(&mut failures, &format!("{label}: base vtable after"), states[1].0, module_address(BFENTITYTYPE_VTABLE_RVA));
                    expect(&mut failures, &format!("{label}: list image vtable after"), states[1].1, module_address(LIST_IMAGE_BASE_VTABLE_RVA));
                    expect(&mut failures, &format!("{label}: list image after"), states[1].2, 0);
                    expect(&mut failures, &format!("{label}: image deletes"), states[1].3.clone(), if image { vec![(true, 1)] } else { Vec::new() });
                    cycles += 1;
                }
            }
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: cycles={cycles}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPE_DELETING_DESTRUCTOR`: every flag byte over `operator_new` blocks, the real body against the port: the
/// result, whether the block is kept, and the pool freelists.
pub(crate) fn run_ztunittype_deleting_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_DELETING_DESTRUCTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (type_string, subtype_string) = (VanillaString::new(TYPE_NAME), VanillaString::new(SUBTYPE_NAME));
    let path = c_string("");
    let extent = UnitTypeKind::Unit.extent();
    for flags in [0u8, 2, 0xfe, 1, 0xff, 3] {
        for port in [false, true] {
            let label = format!("flags={flags:#x} port={port}");
            let memory = unsafe { OPERATOR_NEW.original()(extent) } as u32;
            for offset in (0..extent).step_by(4) {
                save_to_memory::<u32>(memory + offset, LIFECYCLE_FILL);
            }
            let cycle_before = pool_lengths();
            construct_pole(false, memory, &type_string, &subtype_string, &path);
            let returned = if port { unsafe { DESTRUCTOR_1.hooked()(memory as *const u32, flags) as u32 } } else { real::deleting_destructor(memory, flags) };
            expect(&mut failures, &format!("{label}: returns this"), returned, memory);
            expect(&mut failures, &format!("{label}: pool freelists balanced"), pool_lengths(), cycle_before);
            if flags & 1 == 0 {
                expect(&mut failures, &format!("{label}: object kept and torn down"), word(memory), module_address(BFENTITYTYPE_VTABLE_RVA));
                unsafe { OPERATOR_DELETE.original()(memory) };
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPE_LOAD_DATA`: `loadData` over types holding strings in each vector, with the vtable swapped for a fake one
/// whose load substeps are recording stubs (a real substep needs a loaded config). The three vectors must end empty
/// with their buffers kept, the substeps must run in order, and the pool freelists must match the real body.
pub(crate) fn run_ztunittype_load_data_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_LOAD_DATA";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (type_string, subtype_string) = (VanillaString::new(TYPE_NAME), VanillaString::new(SUBTYPE_NAME));
    let path = c_string("");
    let expected_steps: Vec<u32> = LOAD_STEPS.iter().copied().chain([VTABLE_GET_NAME_ID]).collect();
    let mut cycles = 0u32;
    for counts in [[0u32, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 1], [1, 2, 3]] {
        for spare in [0u32, 2] {
            let label = format!("counts={counts:?} spare={spare}");
            let mut deltas: Vec<Vec<i64>> = Vec::new();
            let mut observed = Vec::new();
            for port in [false, true] {
                let fixture = unbuilt_standalone_unit_type(UnitTypeKind::Unit, LIFECYCLE_FILL);
                let this = fixture.address();
                let cycle_before = pool_lengths();
                construct_pole(false, this, &type_string, &subtype_string, &path);
                for (vector, count) in VECTOR_OFFSETS.into_iter().zip(counts) {
                    fill_vector(this, vector, count, spare);
                }
                let headers = |this: u32| -> Vec<[u32; 3]> { VECTOR_OFFSETS.iter().map(|&vector| [word(this + vector), word(this + vector + 4), word(this + vector + 8)]).collect() };
                let headers_before = headers(this);

                let real_vtable = word(this);
                save_to_memory::<u32>(this, word(forward_type()));
                take_steps();
                let before = pool_lengths();
                if port {
                    unsafe { LOAD_DATA.hooked()(this as *const u32) };
                } else {
                    real::load_data(this);
                }
                let after = pool_lengths();
                let steps = take_steps();
                save_to_memory::<u32>(this, real_vtable);

                deltas.push(pool_delta(&before, &after));
                for (index, (b, a)) in headers_before.iter().zip(headers(this)).enumerate() {
                    expect(&mut failures, &format!("{label}: port={port} vector {index} emptied, buffer kept"), a, [b[0], b[0], b[2]]);
                }
                expect(&mut failures, &format!("{label}: port={port} substeps"), steps.clone(), expected_steps.clone());
                observed.push(steps);

                real::destructor(this);
                expect(&mut failures, &format!("{label}: port={port} guard intact"), fixture.guard_intact(), true);
                expect(&mut failures, &format!("{label}: port={port} pool freelists balanced"), pool_lengths(), cycle_before);
            }
            compare(&mut failures, &format!("{label}: pool freelist change of loadData"), deltas[0].clone(), deltas[1].clone());
            compare(&mut failures, &format!("{label}: substeps"), observed[0].clone(), observed[1].clone());
            cycles += 1;
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: cycles={cycles}"));
    finish_test(test_name, failures, failure_log)
}

/// The offsets of the `ZTUnit` words its constructor writes for `ty`: those that come out equal over blocks filled with
/// `0` and with `0xffffffff` (the rest is whatever the allocation held, which differs between two `createEntity` calls).
fn written_unit_words(ty: u32) -> Vec<u32> {
    let blocks: Vec<u32> = [0u32, 0xffff_ffff]
        .into_iter()
        .map(|fill| {
            let block = unsafe { OPERATOR_NEW.original()(crate::ztunit::UNIT_SIZE) } as u32;
            for offset in (0..crate::ztunit::UNIT_SIZE).step_by(4) {
                save_to_memory::<u32>(block + offset, fill);
            }
            unsafe { ZTUNIT_CONSTRUCTOR.hooked()(block as *const u32, ty) };
            block
        })
        .collect();
    let written = (0..crate::ztunit::UNIT_SIZE).step_by(4).filter(|offset| word(blocks[0] + offset) == word(blocks[1] + offset)).collect();
    for block in blocks {
        unsafe { ZTUNIT_DESTRUCTOR_1.vanilla()(block as *const u32, 1) };
    }
    written
}

/// `ZTUNITTYPE_CREATE_ENTITY_LIVE`: `createEntity` over a sample of the live world's unit types, the real body against
/// the port: the unit's vtable, entity type and every word the `ZTUnit` constructor writes, with each side's own heap
/// pointers compared by shape only.
pub(crate) fn run_ztunittype_create_entity_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const ENTITY_TYPE: u32 = 0x128;
    let test_name = "ZTUNITTYPE_CREATE_ENTITY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_unit_types();
    let step = (types.len() / 24).max(1);
    let (mut runs, mut compared) = (0u32, 0usize);
    for &(ty, kind) in types.iter().step_by(step) {
        let label = format!("{kind:?} type {ty:#x}");
        let written = written_unit_words(ty);
        if written.len() < 0x40 {
            fail(&mut failures, format!("{label}: only {} words written by the constructor", written.len()));
        }
        let real_unit = real::create_entity(ty);
        let port_unit = unsafe { CREATE_ENTITY.hooked()(ty as *const u32) } as u32;
        if real_unit == 0 || port_unit == 0 || real_unit == port_unit {
            fail(&mut failures, format!("{label}: real={real_unit:#x} port={port_unit:#x}"));
            continue;
        }
        compare(&mut failures, &format!("{label}: vtable"), word(real_unit), word(port_unit));
        expect(&mut failures, &format!("{label}: entity type"), word(port_unit + ENTITY_TYPE), ty);
        expect(&mut failures, &format!("{label}: real entity type"), word(real_unit + ENTITY_TYPE), ty);
        for &offset in &written {
            let (a, b) = (word(real_unit + offset), word(port_unit + offset));
            let heap_pointers = crate::reimplementation_tests::tests::load_equivalence::strict_pointer(a) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(b);
            if a != b && !heap_pointers {
                fail(&mut failures, format!("{label}: word +{offset:#x} real={a:#x} port={b:#x}"));
            }
        }
        compared += written.len();
        for unit in [real_unit, port_unit] {
            unsafe { ZTUNIT_DESTRUCTOR_1.vanilla()(unit as *const u32, 1) };
        }
        runs += 1;
    }
    if runs == 0 {
        fail(&mut failures, "vacuous run".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: unit types={} created={runs} words compared={compared}", types.len()));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUNITTYPE_TANK_ANIM_SYMBOLS_LIVE`: the six lazy tank animation symbol getters (`getSurfSwimAnimSymbol`,
/// `getSubIdleAnimSymbol`, `getSurfIdleAnimSymbol`, `getSubSwimAnimSymbol`, `getDiveAnimSymbol`, `getRiseAnimSymbol`),
/// clearing the guard bit before each pole so `.vanilla()`, the port and `.hooked()` each build their own string,
/// comparing address, text, guard bit, and the `atexit` destructor (intercepted so the test does not register duplicate
/// destructors) and restoring the guard and string words afterwards.
pub(crate) fn run_ztunittype_tank_anim_symbols_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::sync::{Mutex, OnceLock};

    use retour::GenericDetour;

    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::zthelicopter::ATEXIT;
    use crate::ztunittype::{
        get_dive_anim_symbol, get_rise_anim_symbol, get_sub_idle_anim_symbol, get_sub_swim_anim_symbol, get_surf_idle_anim_symbol, get_surf_swim_anim_symbol, DIVE_SYMBOL,
        RISE_SYMBOL, SUB_IDLE_SYMBOL, SUB_SWIM_SYMBOL, SURF_IDLE_SYMBOL, SURF_SWIM_SYMBOL,
    };

    type AtexitFn = unsafe extern "cdecl" fn(i32) -> i32;
    static ATEXIT_CALLS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static ATEXIT_DETOUR: OnceLock<GenericDetour<AtexitFn>> = OnceLock::new();
    unsafe extern "cdecl" fn record_atexit(destructor: i32) -> i32 {
        ATEXIT_CALLS.lock().unwrap().push(destructor as u32);
        0
    }

    let test_name = "ZTUNITTYPE_TANK_ANIM_SYMBOLS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let atexit_detour = ATEXIT_DETOUR.get_or_init(|| unsafe {
        GenericDetour::new(ATEXIT.vanilla(), record_atexit as AtexitFn).expect("detour atexit")
    });
    let base = get_module_base("zoo.exe") as u32;
    let cases: [(&str, crate::zthelicopter::LazySymbol, fn() -> u32, openzt_detour::FunctionDef<unsafe extern "stdcall" fn() -> *const u32>); 6] = [
        ("surf_swim", SURF_SWIM_SYMBOL, get_surf_swim_anim_symbol, GET_SURF_SWIM_ANIM_SYMBOL),
        ("sub_idle", SUB_IDLE_SYMBOL, get_sub_idle_anim_symbol, GET_SUB_IDLE_ANIM_SYMBOL),
        ("surf_idle", SURF_IDLE_SYMBOL, get_surf_idle_anim_symbol, GET_SURF_IDLE_ANIM_SYMBOL),
        ("sub_swim", SUB_SWIM_SYMBOL, get_sub_swim_anim_symbol, GET_SUB_SWIM_ANIM_SYMBOL),
        ("dive", DIVE_SYMBOL, get_dive_anim_symbol, GET_DIVE_ANIM_SYMBOL),
        ("rise", RISE_SYMBOL, get_rise_anim_symbol, GET_RISE_ANIM_SYMBOL),
    ];
    for (name, symbol, port_fn, def) in cases {
        let guard_addr = base + symbol.guard_rva;
        let string_addr = base + symbol.string_rva;
        let orig_guard: u8 = get_from_memory(guard_addr);
        let orig_words: [u32; 3] = get_from_memory(string_addr);

        let run_pole = |pole: u8| -> (u32, bool, Vec<u8>, bool, Vec<u32>) {
            save_to_memory(guard_addr, orig_guard & !1u8);
            save_to_memory(string_addr, [0u32; 3]);
            ATEXIT_CALLS.lock().unwrap().clear();
            let addr = match pole {
                0 => with_ports_off(&["std_containers"], || unsafe { def.vanilla()() } as u32),
                1 => port_fn(),
                _ => unsafe { def.hooked()() as u32 },
            };
            let (begin, end): (u32, u32) = (get_from_memory(addr), get_from_memory(addr + 4));
            let held: Vec<u8> = if begin != 0 && end >= begin { (begin..end).map(get_from_memory::<u8>).collect() } else { Vec::new() };
            let nul = end != 0 && get_from_memory::<u8>(end) == 0;
            let guard_set = get_from_memory::<u8>(guard_addr) & 1 != 0;
            let dtors = std::mem::take(&mut *ATEXIT_CALLS.lock().unwrap());
            crate::vanilla_string::free_buffer(string_addr);
            (addr, guard_set, held, nul, dtors)
        };

        unsafe { atexit_detour.enable().expect("enable atexit recorder") };
        let real = run_pole(0);
        let port = run_pole(1);
        let hooked = run_pole(2);
        unsafe { atexit_detour.disable().expect("disable atexit recorder") };

        save_to_memory(guard_addr, orig_guard);
        save_to_memory(string_addr, orig_words);

        if real.0 != string_addr || !real.1 || real.2.is_empty() || !real.3 || real.4.len() != 1 {
            fail(&mut failures, format!("{name}: unexpected vanilla build: {real:x?} (expected addr {string_addr:#x})"));
        }
        if port != real {
            fail(&mut failures, format!("{name}: port {port:x?} != vanilla {real:x?}"));
        }
        if hooked != real {
            fail(&mut failures, format!("{name}: hooked {hooked:x?} != vanilla {real:x?}"));
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: symbols=6"));
    finish_test(test_name, failures, failure_log)
}

/// While recording, `updateAvailableTrickList` is logged instead of run, so a fixture or live type can be passed to it.
fn intercept_trick_list(argument: u32) -> bool {
    let intercept = recording_trick_list_updates();
    if intercept {
        TRICK_LIST_UPDATES.lock().unwrap().push(argument);
    }
    intercept
}
