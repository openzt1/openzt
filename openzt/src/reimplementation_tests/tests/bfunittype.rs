//! `BFUnitType` live tests.
//!
//! - `BFUNITTYPE_DETOURS_ENABLED`: every detour is installed, and `init()` ran from `reimplementation_tests::init()`.
//! - `BFUNITTYPE_CLASS_SLOTS`: `getClass`, `isClass` and `isCastClass` over fake types whose `getClass` slot is a
//!   counting fake, real vanilla against the port, including how often each calls the type's own `getClass`.
//! - `BFUNITTYPE_SMALL_BODIES_LIVE`: every method over the live world's unit types, plus `setIdleAnimation`'s failed
//!   lookups over a unit type with its vtable swapped for a copy with fake `getClass`/`getIdleAnimSymbol` slots.

use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};

use tracing::error;

use crate::bfunittype::{live_support as bfunittype_live_support, live_support::real, CLASS_TAG_RVA};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{object_bytes, VanillaString};

const MAX_FAILURES: usize = 40;
const TYPE_WORDS: usize = 0x50;
const VTABLE_WORDS: usize = 0x40;
const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const VTABLE_GET_IDLE_ANIM_SYMBOL: u32 = 0xa4;
const IDLE_ANIM: u32 = 0xb0;
const SENTINEL: u32 = 0x1111_1111;

static FAKE_CLASS: AtomicU32 = AtomicU32::new(0);
static FAKE_IDLE_SYMBOL: AtomicU32 = AtomicU32::new(0);
static GET_CLASS_CALLS: AtomicU32 = AtomicU32::new(0);

extern "thiscall" fn fake_get_class(_this: u32) -> u32 {
    GET_CLASS_CALLS.fetch_add(1, Ordering::SeqCst);
    FAKE_CLASS.load(Ordering::SeqCst)
}

extern "thiscall" fn fake_idle_symbol(_this: u32) -> u32 {
    FAKE_IDLE_SYMBOL.load(Ordering::SeqCst)
}

fn take_class_calls() -> u32 {
    GET_CLASS_CALLS.swap(0, Ordering::SeqCst)
}

fn fn_address(function: extern "thiscall" fn(u32) -> u32) -> u32 {
    function as *const () as usize as u32
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

fn string_object(text: &[u8]) -> u32 {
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

fn tag_object() -> u32 {
    get_module_base("zoo.exe") as u32 + CLASS_TAG_RVA
}

/// A fake type whose `getClass` slot is [`fake_get_class`]; the rest of its vtable is zero.
fn class_type() -> u32 {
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

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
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
