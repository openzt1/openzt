//! `BFApp::loadString` limits (`docs/loadstring-limits.md`): the detour's own strings are cut to the buffer vanilla
//! passes, and it answers as the real function does for the language DLLs' strings.

use openzt_detour::generated::bfapp::LOAD_STRING;

use crate::{
    encoding_utils::{encode_bounded, game_encoding},
    reimplementation_tests::harness::finish_test,
    string_ids::{self, KeyedString},
    string_registry::{get_language_string, get_override_string_from_registry, get_string_from_registry, GLOBAL_BFAPP, LOAD_STRING_CAPACITY},
};

const UNTOUCHED: u8 = 0xaa;

/// The return value and the buffer of one `loadString` call, through the detour.
fn served(id: u32) -> (u32, [u8; 1024]) {
    let mut buffer = [UNTOUCHED; 1024];
    let length = unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) };
    (length, buffer)
}

/// What is wrong with `id`'s answer, when it should be `expected` and nothing beyond it.
fn check(what: &str, id: u32, expected: &[u8]) -> Option<String> {
    let (length, buffer) = served(id);
    let end = expected.len();
    if length as usize != end {
        return Some(format!("{what}: returned {length}, expected {end}"));
    }
    if &buffer[..end] != expected || buffer[end] != 0 {
        return Some(format!("{what}: wrong text in the buffer"));
    }
    buffer[end + 1..].iter().position(|&byte| byte != UNTOUCHED).map(|offset| format!("{what}: wrote past the text, at byte {}", end + 1 + offset))
}

/// Over-long, non-ASCII and boundary-straddling strings are cut to vanilla's buffer and measured as encoded.
pub(crate) fn run_load_string_bounded_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let max = LOAD_STRING_CAPACITY - 1;
    let mut failures = Vec::new();
    // "あ" is one character of several bytes in every code page, straddling the limit.
    let cases = [
        ("over-long", "x".repeat(700), vec![b'x'; max]),
        ("exact fit", "y".repeat(max), vec![b'y'; max]),
        ("one over", "y".repeat(max + 1), vec![b'y'; max]),
        ("straddling character", format!("{}あ", "x".repeat(max - 1)), vec![b'x'; max - 1]),
        ("non-ASCII", "Café".to_string(), encode_bounded("Café", game_encoding(), max)),
        ("over-long non-ASCII", "é".repeat(700), encode_bounded(&"é".repeat(700), game_encoding(), max)),
        ("empty", String::new(), Vec::new()),
    ];
    for (what, text, expected) in cases {
        match string_ids::register(&format!("openzt:test/load_string/{what}"), KeyedString::plain(text)) {
            Some(id) => failures.extend(check(what, id, &expected)),
            None => failures.push(format!("{what}: no free string ID")),
        }
    }
    let long = KeyedString { long: Some("z".repeat(700)), ..KeyedString::plain("short") };
    match string_ids::register("openzt:test/load_string/long help", long) {
        Some(id) => failures.extend(check("long help", id + 30000, &vec![b'z'; max])),
        None => failures.push("long help: no free string ID".to_string()),
    }
    finish_test("LOAD_STRING_BOUNDED_LIVE", failures, failure_log)
}

/// Every string of the language DLLs comes back through the detour as vanilla's own `loadString` gives it, unless
/// OpenZT replaces it.
pub(crate) fn run_load_string_matches_vanilla_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut compared = 0;
    let mut different = Vec::new();
    for id in 1..=u32::from(u16::MAX) {
        if get_language_string(id).is_none() || get_string_from_registry(id).is_some() || get_override_string_from_registry(id).is_some() {
            continue;
        }
        let mut real = [UNTOUCHED; 1024];
        let real_length = unsafe { LOAD_STRING.vanilla()(GLOBAL_BFAPP as *const u32, id as *const u32, real.as_mut_ptr()) };
        let (length, buffer) = served(id);
        let end = real_length as usize + 1;
        compared += 1;
        if length != real_length || buffer[..end.min(buffer.len())] != real[..end.min(real.len())] {
            different.push(format!("{id} (returned {length}, vanilla {real_length})"));
        }
    }
    let mut failures = Vec::new();
    if compared == 0 {
        failures.push("no language strings to compare".to_string());
    }
    if !different.is_empty() {
        failures.push(format!("{} of {compared} strings differ from vanilla, first {:?}", different.len(), &different[..different.len().min(20)]));
    }
    finish_test("LOAD_STRING_MATCHES_VANILLA_LIVE", failures, failure_log)
}
