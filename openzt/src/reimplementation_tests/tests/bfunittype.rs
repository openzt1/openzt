//! `BFUnitType` live tests.
//!
//! - `BFUNITTYPE_DETOURS_ENABLED`: every detour is installed, and `init()` ran from `reimplementation_tests::init()`.
//! - `BFUNITTYPE_CLASS_SLOTS`: `getClass`, `isClass` and `isCastClass` over fake types whose `getClass` slot is a
//!   counting fake, real vanilla against the port, including how often each calls the type's own `getClass`.
//! - `BFUNITTYPE_SMALL_BODIES_LIVE`: every method over the live world's unit types, plus `setIdleAnimation`'s failed
//!   lookups over a unit type with its vtable swapped for a copy with fake `getClass`/`getIdleAnimSymbol` slots.
//! - `BFUNITTYPE_FORWARDS`: `loadData`, `loadAnimations` and `loadBSFunctions` over fake types, against the vanilla
//!   thunk and `BFEntityType`'s own address.
//! - `BFUNITTYPE_FORWARDS_LIVE`: `getSoundRoot` and `loadBSFunctions` over every live unit type.
//! - `BFUNITTYPE_CONSTRUCTOR`: the constructor over standalone `0x144`-byte fixtures, the real body against the port.
//! - `BFUNITTYPE_CONSTRUCTOR_LIVE`: the constructor with a config path that loads (`shows.cfg`), one pole at a time.
//! - `BFUNITTYPE_CREATE_ENTITY_LIVE`: `createEntity` over live unit types, the real body against the port.

use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use tracing::error;

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_config::{clone_type_words, compare_states, decode_state, set_string, set_vector, take_get_class_calls, Seeds, State};
use super::bfentitytype_lifecycle::{c_string, string_state, tree_shape, word, FILL_PATTERNS, MISSING_CONFIG, NAME_CASES, STRING_OFFSETS};
use super::bfunit_lifecycle::{constructor_written_bytes, destroy_twins, written_tail_differences, written_word};
use crate::bfunittype::{live_support as bfunittype_live_support, live_support::real, CLASS_TAG_RVA};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};

const MAX_FAILURES: usize = 40;
const TYPE_WORDS: usize = 0x50;
const VTABLE_WORDS: usize = 0x40;
const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const VTABLE_GET_IDLE_ANIM_SYMBOL: u32 = 0xa4;
const IDLE_ANIM: u32 = 0xb0;
const SENTINEL: u32 = 0x1111_1111;

pub(super) static FAKE_CLASS: AtomicU32 = AtomicU32::new(0);
static FAKE_IDLE_SYMBOL: AtomicU32 = AtomicU32::new(0);
static GET_CLASS_CALLS: AtomicU32 = AtomicU32::new(0);

extern "thiscall" fn fake_get_class(_this: u32) -> u32 {
    GET_CLASS_CALLS.fetch_add(1, Ordering::SeqCst);
    FAKE_CLASS.load(Ordering::SeqCst)
}

extern "thiscall" fn fake_idle_symbol(_this: u32) -> u32 {
    FAKE_IDLE_SYMBOL.load(Ordering::SeqCst)
}

pub(super) fn take_class_calls() -> u32 {
    GET_CLASS_CALLS.swap(0, Ordering::SeqCst)
}

fn fn_address(function: extern "thiscall" fn(u32) -> u32) -> u32 {
    function as *const () as usize as u32
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

pub(super) fn string_object(text: &[u8]) -> u32 {
    Box::leak(Box::new(VanillaString::from_bytes(text).release())).as_ptr() as u32
}

/// A string object over a NUL-terminated buffer, for a caller that reads the begin pointer as a C string.
fn c_string_object(text: &[u8]) -> u32 {
    let mut bytes = text.to_vec();
    bytes.push(0);
    let begin = Box::leak(bytes.into_boxed_slice()).as_ptr() as u32;
    let end = begin + text.len() as u32;
    leak_words(vec![begin, end, end + 1])
}

pub(super) fn tag_object() -> u32 {
    get_module_base("zoo.exe") as u32 + CLASS_TAG_RVA
}

/// A fake type whose `getClass` slot is [`fake_get_class`]; the rest of its vtable is zero.
pub(super) fn class_type() -> u32 {
    let mut vtable = vec![0u32; VTABLE_WORDS];
    vtable[VTABLE_GET_CLASS as usize / 4] = fn_address(fake_get_class);
    let mut words = vec![0u32; TYPE_WORDS];
    words[0] = leak_words(vtable);
    leak_words(words)
}

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

pub(super) fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        fail(failures, format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn expect<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, actual: T, expected: T) {
    if actual != expected {
        fail(failures, format!("{label}: got {actual:?}, expected {expected:?}"));
    }
}

/// `BFUNITTYPE_DETOURS_ENABLED` - wiring check. Also checks that `init()` ran from `reimplementation_tests::init()`.
pub(crate) fn run_bfunittype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNITTYPE_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = bfunittype_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let mut failures: Vec<String> = Vec::new();
    if !bfunittype_live_support::initialised() {
        failures.push("bfunittype::init() was not called".to_string());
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

/// Both poles of `isClass(this, name)`: the answers and the number of `getClass` calls each made.
fn is_class_both(failures: &mut Vec<String>, label: &str, this: u32, name: u32) -> (u32, u32) {
    use openzt_detour::generated::bfunittype::IS_CLASS;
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
    use openzt_detour::generated::bfunittype::IS_CAST_CLASS;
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

/// `BFUNITTYPE_CLASS_SLOTS`
pub(crate) fn run_bfunittype_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfunittype::GET_CLASS;
    let test_name = "BFUNITTYPE_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();

    let tag = tag_object();
    let tag_text = object_bytes(tag);
    if tag_text.is_empty() {
        fail(&mut failures, "the class tag string is empty".to_string());
    }

    let this = class_type();
    for candidate in [this, 0] {
        let real_answer = real::get_class(candidate);
        let port_answer = unsafe { GET_CLASS.hooked()(candidate as *const u32) } as u32;
        compare(&mut failures, &format!("getClass(this={candidate:#x})"), real_answer, port_answer);
        expect(&mut failures, &format!("getClass(this={candidate:#x}) is the tag"), port_answer, tag);
    }

    // `isClass`: the tag matches without asking the type, anything else is compared with the type's own class.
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
        let name = string_object(text);
        let (answer, calls) = is_class_both(&mut failures, &format!("isClass({label})"), this, name);
        let expected = *text == tag_text || *text == fake_text;
        expect(&mut failures, &format!("isClass({label}) expected"), answer == 1, expected);
        expect(&mut failures, &format!("isClass({label}) getClass calls"), calls, if *text == tag_text { 0 } else { 1 });
    }
    // The tag object itself and a string with the tag's content in other memory both match.
    is_class_both(&mut failures, "isClass(tag object)", this, tag);
    // An empty class matches an empty name and nothing else.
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

    // A type whose `getClass` returns null never matches a class it is not the tag of, where vanilla dereferences it.
    FAKE_CLASS.store(0, Ordering::SeqCst);
    {
        use openzt_detour::generated::bfunittype::{IS_CAST_CLASS, IS_CLASS};
        let object = string_object(b"x");
        expect(&mut failures, "null class isClass(other)", unsafe { IS_CLASS.hooked()(this as *const u32, object as *const i8) }, 0);
        expect(&mut failures, "null class isClass(tag text)", unsafe { IS_CLASS.hooked()(this as *const u32, string_object(&tag_text) as *const i8) }, 1);
        expect(&mut failures, "null class isCastClass(null)", unsafe { IS_CAST_CLASS.hooked()(this as *const u32, std::ptr::null()) }, 1);
        expect(&mut failures, "null class isCastClass(other)", unsafe { IS_CAST_CLASS.hooked()(this as *const u32, 0x10 as *const i8) }, 0);
    }
    take_class_calls();
    finish_test(test_name, failures, failure_log)
}

/// A copy of `ty`'s vtable with `getClass` and `getIdleAnimSymbol` replaced by the fakes, swapped in for the call.
struct FakeSlots {
    ty: u32,
    original_vtable: u32,
}

impl FakeSlots {
    fn install(ty: u32) -> Self {
        let original_vtable = get_from_memory::<u32>(ty);
        let mut slots: Vec<u32> = (0..VTABLE_WORDS as u32).map(|i| get_from_memory::<u32>(original_vtable + i * 4)).collect();
        slots[VTABLE_GET_CLASS as usize / 4] = fn_address(fake_get_class);
        slots[VTABLE_GET_IDLE_ANIM_SYMBOL as usize / 4] = fn_address(fake_idle_symbol);
        save_to_memory::<u32>(ty, leak_words(slots));
        FakeSlots { ty, original_vtable }
    }
}

impl Drop for FakeSlots {
    fn drop(&mut self) {
        save_to_memory::<u32>(self.ty, self.original_vtable);
    }
}

fn live_unit_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let tag = tag_object();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 {
            continue;
        }
        let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_IS_CAST_CLASS) };
        if unsafe { is_cast_class(entity_type, tag) } & 0xff != 0 {
            types.push(entity_type);
        }
    }
    types
}

/// `setIdleAnimation` on both poles over a type, with the stored animation reset to a sentinel before each call.
/// Returns the real pole's `(returned, stored animation)`.
fn set_idle_animation_both(failures: &mut Vec<String>, label: &str, ty: u32) -> (bool, u32) {
    use openzt_detour::generated::bfunittype::SET_IDLE_ANIMATION;
    save_to_memory::<u32>(ty + IDLE_ANIM, SENTINEL);
    take_class_calls();
    let real_answer = real::set_idle_animation(ty) & 0xff != 0;
    let real_stored = get_from_memory::<u32>(ty + IDLE_ANIM);
    let real_calls = take_class_calls();

    save_to_memory::<u32>(ty + IDLE_ANIM, SENTINEL);
    let port_raw = unsafe { SET_IDLE_ANIMATION.hooked()(ty as *const u32) };
    let port_stored = get_from_memory::<u32>(ty + IDLE_ANIM);
    let port_calls = take_class_calls();

    compare(failures, &format!("{label} answer"), real_answer, port_raw & 0xff != 0);
    compare(failures, &format!("{label} stored animation"), real_stored, port_stored);
    compare(failures, &format!("{label} getClass calls"), real_calls, port_calls);
    expect(failures, &format!("{label} port answer is 0 or 1"), port_raw <= 1, true);
    (real_answer, real_stored)
}

/// `BFUNITTYPE_SMALL_BODIES_LIVE`
pub(crate) fn run_bfunittype_small_bodies_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfunittype::{GET_CLASS, SET_IDLE_ANIMATION, VALIDATE_AIFILE};
    let test_name = "BFUNITTYPE_SMALL_BODIES_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let tag = tag_object();
    let tag_text = object_bytes(tag);
    let types = live_unit_types();
    let (mut validated_true, mut validated_false, mut idle_found, mut idle_missing) = (0u32, 0u32, 0u32, 0u32);

    for &ty in &types {
        let label = format!("type {ty:#x}");
        let own_get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(ty, VTABLE_GET_CLASS) };
        let own_class = unsafe { own_get_class(ty) };

        compare(&mut failures, &format!("{label} getClass"), real::get_class(ty), unsafe { GET_CLASS.hooked()(ty as *const u32) } as u32);

        let own_text = object_bytes(own_class);
        for (name_label, text) in [("tag text", tag_text.clone()), ("own class text", own_text), ("unrelated", b"zz_unrelated".to_vec())] {
            is_class_both(&mut failures, &format!("{label} isClass({name_label})"), ty, string_object(&text));
        }
        for (class_label, class) in [("tag object", tag), ("own class object", own_class), ("null", 0), ("other", string_object(&tag_text))] {
            is_cast_class_both(&mut failures, &format!("{label} isCastClass({class_label})"), ty, class);
        }

        let real_valid = real::validate_ai_file(ty);
        let port_valid = unsafe { VALIDATE_AIFILE.hooked()(ty as *const u32) };
        compare(&mut failures, &format!("{label} validateAIFile"), real_valid, port_valid);
        if real_valid {
            validated_true += 1;
        } else {
            validated_false += 1;
        }

        let original = get_from_memory::<u32>(ty + IDLE_ANIM);
        let (found, _) = set_idle_animation_both(&mut failures, &format!("{label} setIdleAnimation"), ty);
        if found {
            idle_found += 1;
        } else {
            idle_missing += 1;
        }

        // Failed lookups through a vtable copy: a name the type does not have (both poles), then the symbols vanilla
        // would dereference null for (port only).
        {
            let _slots = FakeSlots::install(ty);
            FAKE_CLASS.store(own_class, Ordering::SeqCst);
            FAKE_IDLE_SYMBOL.store(c_string_object(b"zz_openzt_missing_animation"), Ordering::SeqCst);
            let (found_missing, stored) = set_idle_animation_both(&mut failures, &format!("{label} setIdleAnimation(missing name)"), ty);
            expect(&mut failures, &format!("{label} missing name found"), found_missing, false);
            expect(&mut failures, &format!("{label} missing name leaves the stored animation"), stored, SENTINEL);

            for (symbol_label, symbol) in [("null symbol", 0), ("symbol with a null begin", leak_words(vec![0, 0, 0]))] {
                FAKE_IDLE_SYMBOL.store(symbol, Ordering::SeqCst);
                save_to_memory::<u32>(ty + IDLE_ANIM, SENTINEL);
                take_class_calls();
                let answer = unsafe { SET_IDLE_ANIMATION.hooked()(ty as *const u32) };
                expect(&mut failures, &format!("{label} setIdleAnimation({symbol_label}) answer"), answer, 0);
                expect(&mut failures, &format!("{label} setIdleAnimation({symbol_label}) stored"), get_from_memory::<u32>(ty + IDLE_ANIM), SENTINEL);
                expect(&mut failures, &format!("{label} setIdleAnimation({symbol_label}) getClass calls"), take_class_calls(), 1);
            }
        }
        save_to_memory::<u32>(ty + IDLE_ANIM, original);
    }

    if types.is_empty() || validated_true == 0 || idle_found == 0 {
        fail(&mut failures, format!("vacuous run: types={} validated_true={validated_true} idle_found={idle_found}", types.len()));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: unit types={} validateAIFile true={validated_true} false={validated_false} setIdleAnimation found={idle_found} missing={idle_missing}", types.len()),
    );
    finish_test(test_name, failures, failure_log)
}

// ------------ Forwards to `BFEntityType` (`getSoundRoot`, `loadBSFunctions`, `loadData`, `loadAnimations`) ------------ //

pub(super) const LOAD_STEPS: [u32; 8] = [0x70, 0x64, 0x6c, 0x74, 0x7c, 0x80, 0x88, 0x8c];
pub(super) const VTABLE_GET_NAME_ID: u32 = 0x20;
const VTABLE_GET_ANIMATIONS_AI_FILE: u32 = 0x30;
const ANIM_TABLE_SIZE: u32 = 0xd4;
const FORWARD_TYPE_WORDS: usize = 0x50;

static STEP_LOG: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static STEP_SCRIPT: [AtomicU32; 0x40] = [const { AtomicU32::new(1) }; 0x40];

pub(super) fn take_steps() -> Vec<u32> {
    std::mem::take(&mut *STEP_LOG.lock().unwrap())
}

/// A load substep: logs its slot and answers the scripted value with garbage in the upper three bytes.
extern "thiscall" fn fake_step<const ID: u32>(_this: u32) -> u32 {
    STEP_LOG.lock().unwrap().push(ID);
    STEP_SCRIPT[(ID / 4) as usize].load(Ordering::SeqCst)
}

extern "thiscall" fn fake_name_id(_this: u32) -> u32 {
    STEP_LOG.lock().unwrap().push(VTABLE_GET_NAME_ID);
    0
}

extern "thiscall" fn fake_no_animations_file(_this: u32) -> u32 {
    STEP_LOG.lock().unwrap().push(VTABLE_GET_ANIMATIONS_AI_FILE);
    0
}

macro_rules! step_slots {
    ($vtable:ident: $($id:literal),*) => {
        $($vtable[$id / 4] = fn_address(fake_step::<$id> as extern "thiscall" fn(u32) -> u32);)*
    };
}

/// A zeroed fake type whose vtable holds the load substeps, a `getNameID` of `0` and a `getAnimationsAIFile` of null.
pub(super) fn forward_type() -> u32 {
    let mut vtable = vec![0u32; VTABLE_WORDS];
    step_slots!(vtable: 0x70, 0x64, 0x6c, 0x74, 0x7c, 0x80, 0x88, 0x8c);
    vtable[VTABLE_GET_NAME_ID as usize / 4] = fn_address(fake_name_id);
    vtable[VTABLE_GET_ANIMATIONS_AI_FILE as usize / 4] = fn_address(fake_no_animations_file);
    let mut words = vec![0u32; FORWARD_TYPE_WORDS];
    words[0] = leak_words(vtable);
    leak_words(words)
}

fn decode_pointer_vector(vector: u32) -> Vec<Vec<u8>> {
    let (begin, end) = (get_from_memory::<u32>(vector), get_from_memory::<u32>(vector + 4));
    if begin == 0 || end < begin {
        return Vec::new();
    }
    (begin..end).step_by(4).map(|slot| c_string_bytes(get_from_memory::<u32>(slot))).collect()
}

/// `BFUNITTYPE_FORWARDS`: `loadData`, `loadAnimations` and `loadBSFunctions` over fake types. Both poles reach the
/// same `BFEntityType` port, so each is also compared against `BFEntityType`'s own address.
pub(crate) fn run_bfunittype_forwards_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfentitytype::{LOAD_ANIMATIONS as ENTITY_LOAD_ANIMATIONS, LOAD_BSFUNCTIONS as ENTITY_LOAD_BSFUNCTIONS, LOAD_DATA as ENTITY_LOAD_DATA};
    use openzt_detour::generated::bfunittype::{LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_DATA};
    let test_name = "BFUNITTYPE_FORWARDS";
    let mut failures: Vec<String> = Vec::new();

    // `loadData`: every substep in order whatever an earlier one returns, then `getNameID` for the user-type test; the
    // result is the AND of the substeps' low bytes.
    let expected_steps: Vec<u32> = LOAD_STEPS.iter().copied().chain([VTABLE_GET_NAME_ID]).collect();
    let mut patterns: Vec<(String, [u32; 8])> = vec![("all ok".into(), [1; 8]), ("all fail".into(), [0; 8])];
    for failing in 0..8 {
        let mut bits = [1u32; 8];
        bits[failing] = 0;
        patterns.push((format!("step {:#x} fails", LOAD_STEPS[failing]), bits));
    }
    for (label, bits) in &patterns {
        for (offset, bit) in LOAD_STEPS.iter().zip(bits) {
            STEP_SCRIPT[(*offset / 4) as usize].store(0x5a5a_5a00 | bit, Ordering::SeqCst);
        }
        let expected = bits.iter().fold(1, |acc, bit| acc & bit);
        take_steps();
        let real_result = real::load_data(forward_type());
        let real_steps = take_steps();
        let port_result = unsafe { LOAD_DATA.hooked()(forward_type() as *const u32) };
        let port_steps = take_steps();
        let base_result = unsafe { ENTITY_LOAD_DATA.hooked()(forward_type() as *const u32) };
        let base_steps = take_steps();
        compare(&mut failures, &format!("loadData {label} result"), real_result & 0xff, port_result & 0xff);
        expect(&mut failures, &format!("loadData {label} result vs scripted AND"), port_result & 0xff, expected);
        expect(&mut failures, &format!("loadData {label} port is BFEntityType's"), port_result, base_result);
        expect(&mut failures, &format!("loadData {label} port return has no stray upper bytes"), port_result >> 8, 0);
        compare(&mut failures, &format!("loadData {label} steps"), real_steps, port_steps.clone());
        expect(&mut failures, &format!("loadData {label} steps vs expected order"), port_steps.clone(), expected_steps.clone());
        expect(&mut failures, &format!("loadData {label} base steps"), base_steps, port_steps);
    }
    STEP_SCRIPT.iter().for_each(|slot| slot.store(1, Ordering::SeqCst));

    // `loadAnimations`: a type with animations already loaded answers true without touching anything. The reload path
    // needs a real animations config (a fake type crashes vanilla's shared body), so it is covered by
    // `BFENTITYTYPE_LOAD_ANIMATIONS_LIVE` on the base address.
    for (label, size, expected, expected_steps) in [("loaded table", 3u32, true, Vec::<u32>::new())] {
        let (real_this, port_this, base_this) = (forward_type(), forward_type(), forward_type());
        for this in [real_this, port_this, base_this] {
            save_to_memory::<u32>(this + ANIM_TABLE_SIZE, size);
        }
        take_steps();
        let real_result = real::load_animations(real_this);
        let real_steps = take_steps();
        let port_result = unsafe { LOAD_ANIMATIONS.hooked()(port_this as *const u32) };
        let port_steps = take_steps();
        let base_result = unsafe { ENTITY_LOAD_ANIMATIONS.hooked()(base_this as *const u32) };
        compare(&mut failures, &format!("loadAnimations {label} result"), real_result, port_result);
        expect(&mut failures, &format!("loadAnimations {label} result vs expected"), port_result, expected);
        expect(&mut failures, &format!("loadAnimations {label} port is BFEntityType's"), port_result, base_result);
        compare(&mut failures, &format!("loadAnimations {label} steps"), real_steps, port_steps.clone());
        expect(&mut failures, &format!("loadAnimations {label} steps vs expected"), port_steps, expected_steps);
        expect(&mut failures, &format!("loadAnimations {label} table size kept"), get_from_memory::<u32>(port_this + ANIM_TABLE_SIZE), size);
    }
    take_steps();

    // `loadBSFunctions` without an animations config: false, and the caller's vector is left alone.
    let name = VanillaString::from_bytes(b"bWalk");
    for seed in [[0u32; 3], [0x1111_1111, 0x1111_1111, 0x1111_1111]] {
        let (real_out, port_out) = (leak_words(seed.to_vec()), leak_words(seed.to_vec()));
        let real_result = real::load_bs_functions(forward_type(), real_out, name.as_ptr() as u32);
        let port_result = unsafe { LOAD_BSFUNCTIONS.hooked()(forward_type() as *const u32, port_out as *const u32, name.as_ptr()) };
        let base_result = unsafe { ENTITY_LOAD_BSFUNCTIONS.hooked()(forward_type() as *const u32, leak_words(seed.to_vec()) as *const u32, name.as_ptr()) };
        compare(&mut failures, "loadBSFunctions no config result", real_result, port_result);
        expect(&mut failures, "loadBSFunctions no config result is false", port_result, false);
        expect(&mut failures, "loadBSFunctions no config port is BFEntityType's", port_result, base_result);
        for out in [real_out, port_out] {
            expect(&mut failures, "loadBSFunctions no config vector untouched", (0..3).map(|i| get_from_memory::<u32>(out + i * 4)).collect::<Vec<_>>(), seed.to_vec());
        }
    }
    take_steps();
    finish_test(test_name, failures, failure_log)
}

/// `BFUNITTYPE_FORWARDS_LIVE`: `getSoundRoot` and `loadBSFunctions` over every live unit type. Both are read-only on
/// the type, so the real types are used directly.
pub(crate) fn run_bfunittype_forwards_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfentitytype::{GET_SOUND_ROOT as ENTITY_GET_SOUND_ROOT, LOAD_BSFUNCTIONS as ENTITY_LOAD_BSFUNCTIONS};
    use openzt_detour::generated::bfunittype::{GET_SOUND_ROOT, LOAD_BSFUNCTIONS};
    let test_name = "BFUNITTYPE_FORWARDS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let names: [&[u8]; 7] = [b"bWalk", b"bZooRoutine", b"bEat", b"bSleep", b"bIdle", b"NoSuchBehaviorSet", b""];

    let types = live_unit_types();
    let (mut roots, mut non_empty_roots, mut bs_runs, mut bs_found) = (0u32, 0u32, 0u32, 0u32);
    for &ty in &types {
        let label = format!("type {ty:#x}");
        let (real_out, port_out, base_out) = (leak_words(vec![0; 3]), leak_words(vec![0; 3]), leak_words(vec![0; 3]));
        let real_returned = real::get_sound_root(ty, real_out);
        let port_returned = unsafe { GET_SOUND_ROOT.hooked()(ty as *const u32, port_out as *const std::ffi::c_void) } as u32;
        unsafe { ENTITY_GET_SOUND_ROOT.hooked()(ty as *const u32, base_out as *const std::ffi::c_void) };
        expect(&mut failures, &format!("{label} getSoundRoot real returns out"), real_returned, real_out);
        expect(&mut failures, &format!("{label} getSoundRoot port returns out"), port_returned, port_out);
        let (real_root, port_root, base_root) = (object_bytes(real_out), object_bytes(port_out), object_bytes(base_out));
        compare(&mut failures, &format!("{label} getSoundRoot"), real_root, port_root.clone());
        expect(&mut failures, &format!("{label} getSoundRoot vs BFEntityType's"), port_root.clone(), base_root);
        roots += 1;
        non_empty_roots += !port_root.is_empty() as u32;

        for name in names {
            let (real_name, port_name, base_name) = (VanillaString::from_bytes(name), VanillaString::from_bytes(name), VanillaString::from_bytes(name));
            let (real_out, port_out, base_out) = (leak_words(vec![0; 3]), leak_words(vec![0; 3]), leak_words(vec![0; 3]));
            let label = format!("{label} loadBSFunctions({:?})", String::from_utf8_lossy(name));
            let real_result = real::load_bs_functions(ty, real_out, real_name.as_ptr() as u32);
            let port_result = unsafe { LOAD_BSFUNCTIONS.hooked()(ty as *const u32, port_out as *const u32, port_name.as_ptr()) };
            let base_result = unsafe { ENTITY_LOAD_BSFUNCTIONS.hooked()(ty as *const u32, base_out as *const u32, base_name.as_ptr()) };
            compare(&mut failures, &format!("{label} result"), real_result, port_result);
            expect(&mut failures, &format!("{label} port is BFEntityType's"), port_result, base_result);
            let (real_list, port_list, base_list) = (decode_pointer_vector(real_out), decode_pointer_vector(port_out), decode_pointer_vector(base_out));
            compare(&mut failures, &format!("{label} vector"), real_list, port_list.clone());
            expect(&mut failures, &format!("{label} vector vs BFEntityType's"), port_list, base_list);
            bs_runs += 1;
            bs_found += port_result as u32;
        }
    }

    if types.is_empty() || non_empty_roots == 0 || bs_found == 0 {
        fail(&mut failures, format!("vacuous run: types={} non_empty_roots={non_empty_roots} bs_found={bs_found}", types.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: unit types={} sound roots={roots} (non-empty {non_empty_roots}) loadBSFunctions runs={bs_runs} found={bs_found}", types.len()));
    finish_test(test_name, failures, failure_log)
}

const UNIT_TYPE_BYTES: usize = 0x144;
const UNIT_VTABLE_RVA: u32 = 0x0022_e4d8;
const BASE_PLAIN_RANGES: [(u32, u32); 4] = [(0x04, 0x10), (0x1c, 0x80), (0xb0, 0xd0), (0x100, UNIT_TYPE_BYTES as u32)];
const BASE_TREES: [u32; 4] = [0x80, 0x8c, 0xd0, 0xe8];

/// `0x144` bytes of Rust memory holding a unit type, never freed by vanilla.
struct UnitTypeFixture {
    words: Box<[u32; UNIT_TYPE_BYTES / 4]>,
}

impl UnitTypeFixture {
    fn new(fill: u32) -> Self {
        Self { words: Box::new([fill; UNIT_TYPE_BYTES / 4]) }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }
}

fn unit_vtable() -> u32 {
    get_module_base("zoo.exe") as u32 + UNIT_VTABLE_RVA
}

/// Compares a real-built and a port-built unit type: the vtable, every word the constructor leaves as plain data, the
/// strings and trees by shape, and the `BFUnitType` part (`0x100..`), which neither constructor touches.
fn compare_unit_types(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32, fill: u32) {
    expect(failures, &format!("{label}: real vtable"), word(real_this), unit_vtable());
    expect(failures, &format!("{label}: port vtable"), word(port_this), unit_vtable());
    for (start, end) in BASE_PLAIN_RANGES {
        for offset in (start..end).step_by(4) {
            compare(failures, &format!("{label}: word +{offset:#x}"), word(real_this + offset), word(port_this + offset));
            if offset >= 0x100 {
                expect(failures, &format!("{label}: BFUnitType word +{offset:#x} untouched"), word(port_this + offset), fill);
            }
        }
    }
    for slot in STRING_OFFSETS {
        compare(failures, &format!("{label}: string +{slot:#x}"), string_state(real_this + slot), string_state(port_this + slot));
    }
    for tree in BASE_TREES {
        compare(failures, &format!("{label}: tree +{tree:#x}"), tree_shape(real_this + tree), tree_shape(port_this + tree));
    }
}

/// `BFUNITTYPE_CONSTRUCTOR`
pub(crate) fn run_bfunittype_constructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfunittype::{CONSTRUCTOR, DESTRUCTOR_0};
    let test_name = "BFUNITTYPE_CONSTRUCTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    // The first construction with a missing config file takes a pool node it never returns, whichever pole runs first.
    // Paying it here keeps that one-time allocation out of the first measured run.
    {
        let fixture = UnitTypeFixture::new(0xa5a5_a5a5);
        let this = fixture.address();
        let (type_string, subtype_string) = (VanillaString::new("warm"), VanillaString::new("w"));
        let path = c_string(MISSING_CONFIG);
        real::constructor(this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
        unsafe { DESTRUCTOR_0.vanilla()(this as *const u32) };
    }

    let mut runs = 0u32;
    for fill in FILL_PATTERNS {
        for (type_name, subtype) in NAME_CASES {
            for config_path in ["", MISSING_CONFIG] {
                let label = format!("fill={fill:#x} type={type_name:?} subtype={subtype:?} path={config_path:?}");
                let (real_fixture, port_fixture) = (UnitTypeFixture::new(fill), UnitTypeFixture::new(fill));
                let (real_this, port_this) = (real_fixture.address(), port_fixture.address());
                let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
                let path = c_string(config_path);

                let before = pool_lengths();
                let real_ret = real::constructor(real_this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
                let port_ret = unsafe { CONSTRUCTOR.hooked()(port_this as *const u32, type_string.as_ptr(), subtype_string.as_ptr() as *const i32, path.as_ptr()) } as u32;
                expect(&mut failures, &format!("{label}: real returns this"), real_ret, real_this);
                expect(&mut failures, &format!("{label}: port returns this"), port_ret, port_this);
                compare_unit_types(&mut failures, &label, real_this, port_this, fill);
                expect(&mut failures, &format!("{label}: type name"), object_bytes(port_this + 0x98), type_name.as_bytes().to_vec());
                expect(&mut failures, &format!("{label}: subtype name"), object_bytes(port_this + 0xa4), subtype.as_bytes().to_vec());

                unsafe { DESTRUCTOR_0.vanilla()(real_this as *const u32) };
                unsafe { DESTRUCTOR_0.hooked()(port_this as *const u32) };
                expect(&mut failures, &format!("{label}: pool freelists balanced"), pool_lengths(), before);
                runs += 1;
            }
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

/// `BFUNITTYPE_CONSTRUCTOR_LIVE`
pub(crate) fn run_bfunittype_constructor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfunittype::{CONSTRUCTOR, DESTRUCTOR_0};
    let test_name = "BFUNITTYPE_CONSTRUCTOR_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    // A loaded config shares its interned strings with any other copy, so each pole runs a whole cycle alone.
    let mut loaded_nodes = [0u32; 2];
    let mut deltas: Vec<Vec<i64>> = Vec::new();
    let (type_string, subtype_string) = (VanillaString::new("openzt_unit_type"), VanillaString::new("x"));
    let path = c_string("shows.cfg");
    for pole in 0..2 {
        let fixture = UnitTypeFixture::new(0xa5a5_a5a5);
        let this = fixture.address();
        let before = pool_lengths();
        if pole == 0 {
            real::constructor(this, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
        } else {
            unsafe { CONSTRUCTOR.hooked()(this as *const u32, type_string.as_ptr(), subtype_string.as_ptr() as *const i32, path.as_ptr()) };
        }
        loaded_nodes[pole] = word(this + 0x84);
        expect(&mut failures, &format!("pole {pole}: vtable"), word(this), unit_vtable());
        expect(&mut failures, &format!("pole {pole}: type name"), object_bytes(this + 0x98), b"openzt_unit_type".to_vec());
        expect(&mut failures, &format!("pole {pole}: second config untouched"), tree_shape(this + 0x8c), (0, true, true));
        if pole == 0 {
            unsafe { DESTRUCTOR_0.vanilla()(this as *const u32) };
        } else {
            unsafe { DESTRUCTOR_0.hooked()(this as *const u32) };
        }
        let after = pool_lengths();
        deltas.push(before.iter().zip(&after).map(|(b, a)| *a as i64 - *b as i64).collect());
    }
    compare(&mut failures, "shows.cfg: config node count", loaded_nodes[0], loaded_nodes[1]);
    compare(&mut failures, "shows.cfg: pool freelist change of a whole cycle", deltas[0].clone(), deltas[1].clone());
    if loaded_nodes[1] == 0 {
        fail(&mut failures, "vacuous run: shows.cfg did not load".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: shows_cfg_nodes={}", loaded_nodes[1]));
    finish_test(test_name, failures, failure_log)
}

/// `BFUNITTYPE_CREATE_ENTITY_LIVE`
pub(crate) fn run_bfunittype_create_entity_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfunittype::CREATE_ENTITY;
    const ENTITY_TYPE: u32 = 0x128;
    const BF_ENTITY_BYTES: u32 = 0x154;
    let test_name = "BFUNITTYPE_CREATE_ENTITY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_unit_types();
    let step = (types.len() / 24).max(1);
    let mut runs = 0u32;
    let mut unwritten_bytes = 0;
    for &ty in types.iter().step_by(step) {
        let label = format!("type {ty:#x}");
        let written = constructor_written_bytes(ty);
        unwritten_bytes = written.iter().filter(|&&byte| byte == 0).count();
        let real_unit = real::create_entity(ty);
        let port_unit = unsafe { CREATE_ENTITY.hooked()(ty as *const u32) } as u32;
        if real_unit == 0 || port_unit == 0 || real_unit == port_unit {
            fail(&mut failures, format!("{label}: real={real_unit:#x} port={port_unit:#x}"));
            continue;
        }
        compare(&mut failures, &format!("{label}: vtable"), word(real_unit), word(port_unit));
        expect(&mut failures, &format!("{label}: entity type"), word(port_unit + ENTITY_TYPE), ty);
        expect(&mut failures, &format!("{label}: real entity type"), word(real_unit + ENTITY_TYPE), ty);
        for offset in (4..BF_ENTITY_BYTES).step_by(4) {
            let (a, b) = (word(real_unit + offset), word(port_unit + offset));
            let heap_pointers = crate::reimplementation_tests::tests::load_equivalence::strict_pointer(a) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(b);
            let mask = written_word(&written, offset);
            if a & mask != b & mask && !heap_pointers {
                fail(&mut failures, format!("{label}: BFEntity word +{offset:#x} real={a:#x} port={b:#x}"));
            }
        }
        failures.extend(written_tail_differences(real_unit, port_unit, &written).into_iter().map(|d| format!("{label}: {d}")));
        destroy_twins(real_unit, port_unit);
        runs += 1;
    }
    if runs == 0 {
        fail(&mut failures, "vacuous run".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: unit types={} created={runs} unwritten bytes={unwritten_bytes}", types.len()));
    finish_test(test_name, failures, failure_log)
}

const TAIL_SEED_BASE: u32 = 0x5a5a_0000;
const UNIT_FIELD_WORDS: std::ops::Range<u32> = 0x100..UNIT_TYPE_BYTES as u32;

/// A scratch copy of a live unit type: the whole `0x144` bytes, the fixture vtable, empty owned members, and the
/// `BFUnitType` fields (`0x100..`) seeded with distinct values so every loader write shows up.
fn clone_unit_type(live: u32, seeds: Seeds) -> u32 {
    let this = clone_type_words(live, seeds, UNIT_TYPE_BYTES / 4);
    for offset in UNIT_FIELD_WORDS.step_by(4) {
        save_to_memory::<u32>(this + offset, TAIL_SEED_BASE + offset);
    }
    this
}

fn unit_fields(this: u32) -> Vec<u32> {
    UNIT_FIELD_WORDS.step_by(4).map(|offset| word(this + offset)).collect()
}

fn compare_unit_state(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32) -> State {
    let (real_state, port_state) = (decode_state(real_this), decode_state(port_this));
    compare_states(failures, label, &real_state, &port_state);
    for (index, (real_word, port_word)) in unit_fields(real_this).into_iter().zip(unit_fields(port_this)).enumerate() {
        compare(failures, &format!("{label}: BFUnitType +{:#x}", 0x100 + index * 4), real_word, port_word);
    }
    real_state
}

/// `BFUNITTYPE_LOADERS_LIVE`
pub(crate) fn run_bfunittype_loaders_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfunittype::{LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS, LOAD_ICONS_NOARGS};
    let test_name = "BFUNITTYPE_LOADERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_unit_types();
    let (mut runs, mut rates_found, mut rates_missed, mut sub_loads, mut subtypes, mut icons_changed, mut speeds_stored) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for &live in &types {
        let default_subtype = object_bytes(live + 0x10);
        let zt_sub_type = object_bytes(live + 0xa4);
        let mut prefixes: Vec<Vec<u8>> = vec![Vec::new(), b"NoSuchPrefix/".to_vec()];
        for text in [&default_subtype, &zt_sub_type] {
            if !text.is_empty() {
                let mut with_slash = text.clone();
                with_slash.push(b'/');
                prefixes.push(with_slash);
            }
        }
        prefixes.dedup();

        for prefix in &prefixes {
            for log_error in [true, false] {
                let label = format!("type {live:#x} loadCharacteristics prefix={:?} log={log_error}", String::from_utf8_lossy(prefix));
                let (real_this, port_this) = (clone_unit_type(live, Seeds::Live), clone_unit_type(live, Seeds::Live));
                let prefix_string = VanillaString::from_bytes(prefix);
                let name = prefix_string.as_ptr() as u32;
                take_get_class_calls();
                let real_ret = real::load_characteristics(real_this, name, log_error);
                let real_calls = take_get_class_calls();
                let port_raw = unsafe { LOAD_CHARACTERISTICS.hooked()(port_this as *const u32, name as *const u32, log_error) };
                let port_calls = take_get_class_calls();
                compare(&mut failures, &format!("{label} return"), real_ret, port_raw & 0xff != 0);
                expect(&mut failures, &format!("{label} port return is 0 or 1"), port_raw <= 1, true);
                compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                compare_unit_state(&mut failures, &label, real_this, port_this);
                runs += 1;
                rates_found += real_ret as u32;
                rates_missed += !real_ret as u32;
                speeds_stored += (unit_fields(real_this)[3] != TAIL_SEED_BASE + 0x10c) as u32;
            }
        }

        let zt_variants: [Option<&[u8]>; 2] = [None, Some(&b"NoSuchSubtype"[..])];
        for seeds in [Seeds::Live, Seeds::Flipped] {
            for zt_variant in zt_variants {
                let label = format!("type {live:#x} noargs {seeds:?} zt_sub_type={:?}", zt_variant.map(String::from_utf8_lossy));
                let (real_this, port_this) = (clone_unit_type(live, seeds), clone_unit_type(live, seeds));
                if let Some(text) = zt_variant {
                    let shared = string_object(text);
                    for this in [real_this, port_this] {
                        for index in 0..3 {
                            save_to_memory::<u32>(this + 0xa4 + index * 4, word(shared + index * 4));
                        }
                    }
                }
                take_get_class_calls();
                let real_ret = real::with_vanilla_load_characteristics(|| real::load_characteristics_noargs(real_this));
                let real_calls = take_get_class_calls();
                let port_raw = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) };
                let port_calls = take_get_class_calls();
                compare(&mut failures, &format!("{label} return"), real_ret, port_raw & 0xff != 0);
                expect(&mut failures, &format!("{label} port return is 0 or 1"), port_raw <= 1, true);
                compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                let state = compare_unit_state(&mut failures, &label, real_this, port_this);
                runs += 1;
                subtypes += (!state.default_subtype.is_empty()) as u32;
                sub_loads += (zt_variant.is_some() && !state.default_subtype.is_empty()) as u32;
                let fields = unit_fields(real_this);
                expect(&mut failures, &format!("{label} float defaults"), (fields[7], fields[8], fields[9]), (0x3dcc_cccd, 0x3f00_0000, 0x3f66_6666));
            }
        }

        for subtype in [default_subtype.clone(), Vec::new(), b"NoSuchSubtype".to_vec()] {
            for icon_seed in [&[][..], &[0x1111_1111u32, 0x2222_2222][..]] {
                let label = format!("type {live:#x} loadIcons_noargs subtype={:?} icons_seeded={}", String::from_utf8_lossy(&subtype), icon_seed.len());
                let (real_this, port_this) = (clone_unit_type(live, Seeds::Live), clone_unit_type(live, Seeds::Live));
                for this in [real_this, port_this] {
                    set_string(this + 0x10, &subtype);
                    set_vector(this + 0x1c, icon_seed);
                }
                take_get_class_calls();
                let real_ret = real::load_icons_noargs(real_this);
                let real_calls = take_get_class_calls();
                let port_ret = unsafe { LOAD_ICONS_NOARGS.hooked()(port_this as *const u32) };
                let port_calls = take_get_class_calls();
                compare(&mut failures, &format!("{label} return"), real_ret, port_ret);
                compare(&mut failures, &format!("{label} getClass calls"), real_calls, port_calls);
                let state = compare_unit_state(&mut failures, &label, real_this, port_this);
                runs += 1;
                icons_changed += (state.icon_names.0.as_slice() != icon_seed) as u32;
            }
        }

        let (real_bare, port_bare) = (clone_unit_type(live, Seeds::Live), clone_unit_type(live, Seeds::Live));
        for this in [real_bare, port_bare] {
            save_to_memory::<u32>(this + 0x84, 0);
        }
        let empty = VanillaString::from_bytes(b"");
        let label = format!("type {live:#x} without config");
        expect(&mut failures, &format!("{label} loadCharacteristics"), real::load_characteristics(real_bare, empty.as_ptr() as u32, true), false);
        expect(&mut failures, &format!("{label} port loadCharacteristics"), unsafe { LOAD_CHARACTERISTICS.hooked()(port_bare as *const u32, empty.as_ptr(), true) }, 0);
        compare_unit_state(&mut failures, &format!("{label} loadCharacteristics"), real_bare, port_bare);
        let real_ret = real::with_vanilla_load_characteristics(|| real::load_characteristics_noargs(real_bare));
        let port_ret = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_bare as *const u32) };
        expect(&mut failures, &format!("{label} noargs"), (real_ret, port_ret), (false, 0));
        compare_unit_state(&mut failures, &format!("{label} noargs"), real_bare, port_bare);
        expect(&mut failures, &format!("{label} noargs defaults"), unit_fields(port_bare)[0], 0x12);
        let real_ret = real::load_icons_noargs(real_bare);
        let port_ret = unsafe { LOAD_ICONS_NOARGS.hooked()(port_bare as *const u32) };
        expect(&mut failures, &format!("{label} loadIcons_noargs"), (real_ret, port_ret), (false, false));
        compare_unit_state(&mut failures, &format!("{label} loadIcons_noargs"), real_bare, port_bare);
        runs += 3;
    }

    if types.is_empty() || rates_found == 0 || rates_missed == 0 || sub_loads == 0 || subtypes == 0 || icons_changed == 0 || speeds_stored == 0 {
        fail(
            &mut failures,
            format!("vacuous run: types={} rates_found={rates_found} rates_missed={rates_missed} sub_loads={sub_loads} subtypes={subtypes} icons_changed={icons_changed} speeds={speeds_stored}", types.len()),
        );
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: unit types={} runs={runs} rate_loads_ok={rates_found} rate_loads_missing={rates_missed} noargs_with_subtype={subtypes} zt_sub_type_loads={sub_loads} icon_changes={icons_changed} speed_stores={speeds_stored}", types.len()),
    );
    finish_test(test_name, failures, failure_log)
}

/// `BFUNITTYPE_LOAD_GLOBAL`
pub(crate) fn run_bfunittype_load_global_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const FLAG_RVA: u32 = 0x0024_1568;
    let test_name = "BFUNITTYPE_LOAD_GLOBAL";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let flag = get_module_base("zoo.exe") as u32 + FLAG_RVA;
    let this = class_type();
    let original_flag = get_from_memory::<u8>(flag);
    if original_flag == 0 {
        fail(&mut failures, "boot has not run the global loader: flag is clear".to_string());
    }

    let before = pool_lengths();
    let real_done = real::load_global_characteristics(this);
    let port_done = unsafe { openzt_detour::generated::bfunittype::LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) };
    expect(&mut failures, "flag set: real returns true", real_done, true);
    expect(&mut failures, "flag set: port returns true", port_done, 1);
    expect(&mut failures, "flag set: pools untouched", pool_lengths(), before);

    // First call on each pole: `<tag>.ai` is loaded and discarded and the flag is set. The first real run is a warm-up so
    // the config interner's first-use allocations count against neither measured pole.
    let mut results: Vec<(bool, Vec<i64>)> = Vec::new();
    for pole in 0..3 {
        save_to_memory::<u8>(flag, 0);
        let before = pool_lengths();
        let result = if pole < 2 {
            real::load_global_characteristics(this)
        } else {
            let raw = unsafe { openzt_detour::generated::bfunittype::LOAD_GLOBAL_CHARACTERISTICS.hooked()(this as *const u32) };
            raw != 0
        };
        let after = pool_lengths();
        expect(&mut failures, &format!("pole {pole}: flag set afterwards"), get_from_memory::<u8>(flag), 1);
        if pole > 0 {
            results.push((result, before.iter().zip(&after).map(|(b, a)| *a as i64 - *b as i64).collect()));
        }
    }
    compare(&mut failures, "first call: return", results[0].0, results[1].0);
    compare(&mut failures, "first call: pool freelist change", results[0].1.clone(), results[1].1.clone());

    save_to_memory::<u8>(flag, original_flag);
    write_battery_marker(failure_log, &format!("{test_name} coverage: first-call result real={} port={}", results[0].0, results[1].0));
    finish_test(test_name, failures, failure_log)
}

/// `BFUNITTYPE_LOADERS_SYNTHETIC`:
/// - `BFUnitType::loadCharacteristics` with partial `Characteristics/Integers` sections (subsets of the 3 rates,
///   3 anim speeds, and 2 heights).
/// - `BFUnitType::loadCharacteristics_noargs` empty-prefix fallback (failing `default_subtype` section and empty
///   `default_subtype`) plus partial `zt_sub_type` override.
/// - Reload paths for `BFUnitType::loadAnimations` and `BFUnitType::loadData` on clones of live unit types with
///   copied configs and fresh tables (`BFUNITTYPE` test gap).
pub(crate) fn run_bfunittype_loaders_synthetic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfunittype::{LOAD_ANIMATIONS, LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS, LOAD_DATA};
    use super::bfentitytype_unload::{dump_table, fresh_table};
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "BFUNITTYPE_LOADERS_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_unit_types();
    let Some(&donor) = types.first() else {
        fail(&mut failures, "no live BFUnitType loaded".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    // 1. Partial `Characteristics/Integers` sections for `loadCharacteristics`.
    let partial_cases: &[(&str, &str, bool)] = &[
        (
            "only slow rate and speed",
            "[Characteristics/Integers]\r\n\
             cSlowRate = 11\r\n\
             cSlowAnimSpeed = 77\r\n",
            false,
        ),
        (
            "slow+medium rates, medium speed, minHeight",
            "[Characteristics/Integers]\r\n\
             cSlowRate = 14\r\n\
             cMediumRate = 25\r\n\
             cMediumAnimSpeed = 88\r\n\
             cMinHeight = 3\r\n",
            false,
        ),
        (
            "all 3 rates, only fast speed, maxHeight",
            "[Characteristics/Integers]\r\n\
             cSlowRate = 15\r\n\
             cMediumRate = 28\r\n\
             cFastRate = 41\r\n\
             cFastAnimSpeed = 123\r\n\
             cMaxHeight = 9\r\n",
            true,
        ),
        (
            "empty section",
            "[Characteristics/Integers]\r\n",
            false,
        ),
    ];

    let mut runs = 0u32;
    let empty_prefix = VanillaString::from_bytes(b"");
    for &(case_name, text, expected_ret) in partial_cases {
        let synth = SyntheticConfig::new(text);
        let Some(cfg_words) = synth.parse_into_fresh_config() else {
            fail(&mut failures, format!("{case_name}: attempt failed"));
            continue;
        };
        for log_error in [false, true] {
            let (real_this, port_this) = (clone_unit_type(donor, Seeds::Flipped), clone_unit_type(donor, Seeds::Flipped));
            for this in [real_this, port_this] {
                for (i, w) in cfg_words.into_iter().enumerate() {
                    save_to_memory::<u32>(this + 0x80 + i as u32 * 4, w);
                }
            }
            let label = format!("partial '{case_name}' log={log_error}");
            take_get_class_calls();
            let real_ret = real::load_characteristics(real_this, empty_prefix.as_ptr() as u32, log_error);
            let real_calls = take_get_class_calls();
            let port_raw = unsafe { LOAD_CHARACTERISTICS.hooked()(port_this as *const u32, empty_prefix.as_ptr(), log_error) };
            let port_calls = take_get_class_calls();
            compare(&mut failures, &format!("{label} ret"), real_ret, port_raw & 0xff != 0);
            expect(&mut failures, &format!("{label} expected ret"), real_ret, expected_ret);
            expect(&mut failures, &format!("{label} clean bool"), port_raw <= 1, true);
            compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
            compare_unit_state(&mut failures, &label, real_this, port_this);
            runs += 1;
        }
    }

    // 2. `loadCharacteristics_noargs`: empty-prefix fallback (failing default_subtype & empty default_subtype) + partial zt_sub_type override.
    let fallback_text = "\
        [Characteristics/Integers]\r\n\
        cSlowRate = 20\r\n\
        cMediumRate = 30\r\n\
        cFastRate = 40\r\n\
        cSlowAnimSpeed = 90\r\n\
        [m/Characteristics/Integers]\r\n\
        cSlowRate = 21\r\n\
        cMediumRate = 31\r\n\
        [f/Characteristics/Integers]\r\n\
        cFastRate = 55\r\n\
        cFastAnimSpeed = 135\r\n";
    let fallback_synth = SyntheticConfig::new(fallback_text);
    if let Some(cfg_words) = fallback_synth.parse_into_fresh_config() {
        let variants: &[(&str, &[u8], &[u8])] = &[
            ("failing default_subtype fallback", b"m", b"m"),
            ("empty default_subtype fallback", b"", b""),
            ("failing default_subtype + differing zt_sub_type", b"m", b"f"),
        ];
        for &(var_name, def_sub, zt_sub) in variants {
            let (real_this, port_this) = (clone_unit_type(donor, Seeds::Flipped), clone_unit_type(donor, Seeds::Flipped));
            let shared_zt_sub = string_object(zt_sub);
            for this in [real_this, port_this] {
                for (i, w) in cfg_words.into_iter().enumerate() {
                    save_to_memory::<u32>(this + 0x80 + i as u32 * 4, w);
                }
                set_string(this + 0x10, def_sub);
                for i in 0..3 {
                    save_to_memory::<u32>(this + 0xa4 + i * 4, word(shared_zt_sub + i * 4));
                }
            }
            let label = format!("noargs '{var_name}'");
            take_get_class_calls();
            let real_ret = real::with_vanilla_load_characteristics(|| real::load_characteristics_noargs(real_this));
            let real_calls = take_get_class_calls();
            let port_raw = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) };
            let port_calls = take_get_class_calls();
            compare(&mut failures, &format!("{label} ret"), real_ret, port_raw & 0xff != 0);
            expect(&mut failures, &format!("{label} clean bool"), port_raw <= 1, true);
            compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
            compare_unit_state(&mut failures, &label, real_this, port_this);
            runs += 1;
        }
    } else {
        fail(&mut failures, "fallback synthetic config attempt failed".to_string());
    }

    // 3. Reload paths for `BFUnitType::loadAnimations` and `BFUnitType::loadData` on clones with copied configs.
    const ANIM_TABLE: u32 = 0xd0;
    const SOUND_TABLE: u32 = 0xe8;
    const BFUNITTYPE_VTABLE_RVA: u32 = 0x0022_e4d8;
    extern "thiscall" fn zero_name_id(_this: u32) -> u32 {
        0
    }
    let unit_reload_vtable = {
        let base = get_module_base("zoo.exe") as u32 + BFUNITTYPE_VTABLE_RVA;
        let mut slots: Vec<u32> = (0..0x50u32).map(|i| word(base + i * 4)).collect();
        slots[0x20 / 4] = fn_address(zero_name_id);
        leak_words(slots)
    };

    let mut anim_reloads = 0u32;
    let mut anim_entries = 0u32;
    let mut data_reloads = 0u32;
    for &live in types.iter().filter(|&&t| word(t + 0x84) != 0).take(12) {
        // loadAnimations reload path (empty ANIM_TABLE so reload executes instead of early-returning true).
        let make_anim_clone = || {
            let this = leak_words((0..UNIT_TYPE_BYTES as u32 / 4).map(|i| word(live + i * 4)).collect());
            for (i, v) in fresh_table(live + ANIM_TABLE).into_iter().enumerate() {
                save_to_memory::<u32>(this + ANIM_TABLE + i as u32 * 4, v);
            }
            this
        };
        let (real_this, port_this) = (make_anim_clone(), make_anim_clone());
        let real_ret = real::load_animations(real_this);
        let port_ret = unsafe { LOAD_ANIMATIONS.hooked()(port_this as *const u32) };
        let label = format!("type {live:#x} loadAnimations reload");
        compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
        let (real_table, port_table) = (dump_table(real_this + ANIM_TABLE), dump_table(port_this + ANIM_TABLE));
        compare(&mut failures, &format!("{label} table"), real_table.clone(), port_table);
        compare(&mut failures, &format!("{label} table size"), word(real_this + ANIM_TABLE + 4), word(port_this + ANIM_TABLE + 4));
        anim_reloads += 1;
        anim_entries += real_table.len() as u32;

        // loadData reload path on a BFUnitType-vtable clone with fresh tables & owned members.
        let make_data_clone = || {
            let this = clone_unit_type(live, Seeds::Live);
            save_to_memory::<u32>(this, unit_reload_vtable);
            set_string(this + 0x38, b"");
            set_string(this + 0x44, b"");
            set_string(this + 0xf4, b"");
            for (i, v) in fresh_table(live + ANIM_TABLE).into_iter().enumerate() {
                save_to_memory::<u32>(this + ANIM_TABLE + i as u32 * 4, v);
            }
            for (i, v) in fresh_table(live + SOUND_TABLE).into_iter().enumerate() {
                save_to_memory::<u32>(this + SOUND_TABLE + i as u32 * 4, v);
            }
            this
        };
        let (real_data, port_data) = (make_data_clone(), make_data_clone());
        let real_ret = real::load_data(real_data);
        let port_ret = unsafe { LOAD_DATA.hooked()(port_data as *const u32) };
        let label = format!("type {live:#x} loadData reload");
        compare(&mut failures, &format!("{label} ret"), real_ret & 0xff, port_ret & 0xff);
        expect(&mut failures, &format!("{label} clean bool"), port_ret >> 8, 0);
        compare(&mut failures, &format!("{label} anim table"), dump_table(real_data + ANIM_TABLE), dump_table(port_data + ANIM_TABLE));
        compare(&mut failures, &format!("{label} anim table size"), word(real_data + ANIM_TABLE + 4), word(port_data + ANIM_TABLE + 4));
        compare(&mut failures, &format!("{label} sound table"), dump_table(real_data + SOUND_TABLE), dump_table(port_data + SOUND_TABLE));
        compare(&mut failures, &format!("{label} sound table size"), word(real_data + SOUND_TABLE + 4), word(port_data + SOUND_TABLE + 4));
        // Head pointers of the separately-allocated tables legitimately differ; unify them after comparing contents.
        save_to_memory::<u32>(port_data + ANIM_TABLE, word(real_data + ANIM_TABLE));
        save_to_memory::<u32>(port_data + SOUND_TABLE, word(real_data + SOUND_TABLE));
        compare_unit_state(&mut failures, &label, real_data, port_data);
        data_reloads += 1;
    }

    if anim_reloads == 0 || data_reloads == 0 {
        fail(&mut failures, format!("vacuous reload coverage: anim={anim_reloads} data={data_reloads}"));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: runs={runs} anim_reloads={anim_reloads} anim_entries={anim_entries} data_reloads={data_reloads}"),
    );
    finish_test(test_name, failures, failure_log)
}
