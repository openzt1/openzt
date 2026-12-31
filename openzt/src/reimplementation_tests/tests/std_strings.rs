//! Compares the `std::string` operations (`openzt/src/vanilla_string.rs`), the vectors of elements that hold strings
//! (`openzt/src/std_vectors.rs`) and `std::sort` (`openzt/src/std_sort.rs`) against vanilla. Each scenario runs three
//! poles from the same restored allocator state: vanilla's own body through `.vanilla()`, the Rust function called
//! directly, and the address through `.hooked()` (the detour glue).
//!
//! A string's dump is its buffer's address (when it came from a freelist, so a different block shows up), its length,
//! its capacity and its bytes up to and including the terminator, so growth policy and allocator use are both
//! compared.
//!
//! - `STD_STRINGS_FIXTURE`: random scripts over three strings of every constructor, `assign`, `append` and `erase`,
//!   with sources inside the strings themselves and lengths either side of the small-block limit; and an assignment to
//!   a string with no buffer, which only the port survives.
//! - `STD_STRING_VECTORS_FIXTURE`: the `vector<string>` and `vector<AmbientAnim>` reallocating inserts, the
//!   ambient entry's placement copy and the second `vector<int>` copy constructor.
//! - `STD_SORT_DETOURS_ENABLED`, `STD_SORT_FIXTURE`: the sort loop (at depths that reach the heap sort) and the final
//!   insertion pass, comparing the resulting order and the exact sequence of predicate calls.

use std::ffi::c_void;
use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::{
    msvc_std::{FINAL_INSERTION_SORT_0X4112DF, SORT_LOOP_0X49D9C2},
    msvc_std_basic_string::{
        APPEND_RANGE, APPEND_RANGE_0X405C1F, APPEND_RANGE_0X405CC0, APPEND_RANGE_0X4055F1, ASSIGN_0X4AB456, ASSIGN_RANGE, ASSIGN_RANGE_0X406C55, BASIC_STRING_0,
        BASIC_STRING_1, BASIC_STRING_2, BASIC_STRING_RANGE, CONSTRUCT_CSTR_0X40505A, COPY_CTOR_0X40495E, DEFAULT_CONSTRUCT_0X404D5E, ERASE_RANGE, RESIZE_0X44F13A,
    },
    msvc_std_vectorambientanim::{CONSTRUCT_ELEMENT, INSERT_N as AMBIENT_INSERT_N},
    msvc_std_vectorbasic_string::INSERT_0X406DE7,
    msvc_std_vectorbyte::VECTORBYTE,
    msvc_std_vectorint::VECTORINT_1,
    standalone::{ATOI, ATOL},
};
use tracing::error;

use super::std_containers::{compare_poles_sizes, prime, Pole, Rng};
use crate::detour_toggles;
use crate::reimplementation_tests::harness::{finish_test, with_ports_off, write_success_line};
use crate::std_containers;
use crate::std_sort;
use crate::std_vectors::{self, AMBIENT_SIZE, STRING_SIZE, WORD_SIZE};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_pool::SMALL_BLOCK_LIMIT;
use crate::vanilla_string;

const BAD_RETURN: u32 = 0xdead_0001;
const LENGTHS: [u32; 16] = [0, 1, 2, 3, 7, 8, 9, 15, 16, 17, 31, 63, 127, 128, 129, 200];

/// Every small-block size class.
fn size_classes() -> Vec<u32> {
    (1..=SMALL_BLOCK_LIMIT / 8).map(|class| class * 8).collect()
}

fn allocator_dump() -> Vec<u32> {
    size_classes().into_iter().flat_map(super::std_containers::Allocator::dump).collect()
}

fn below(rng: &mut Rng, bound: u32) -> u32 {
    rng.next() % bound.max(1)
}

/// Runs `body` with every string, list and vector detour switched off, so a vanilla body's own calls stay vanilla.
fn with_vanilla_containers<R>(pole: Pole, body: impl FnOnce() -> R) -> R {
    if pole != Pole::Vanilla {
        return body();
    }
    let select = |module: &str, _: &str| module.contains("std_containers") || module.contains("std_vectors");
    detour_toggles::set_enabled_count(false, select);
    let result = body();
    detour_toggles::set_enabled_count(true, select);
    result
}

fn dump_string(string: u32) -> Vec<u32> {
    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(string);
    if begin == 0 {
        return vec![0, end, capacity_end];
    }
    let capacity = capacity_end.wrapping_sub(begin);
    let mut out = vec![if capacity > SMALL_BLOCK_LIMIT { 1 } else { begin }, end.wrapping_sub(begin), capacity];
    out.extend((begin..=end).map(|address| get_from_memory::<u8>(address) as u32));
    out
}

/// A range constructor: `which` picks one of the three addresses.
fn construct_range(pole: Pole, which: u32, string: u32, first: u32, last: u32) {
    let this = string as *const c_void;
    match (pole, which % 3) {
        (Pole::Port, _) => {
            vanilla_string::construct_range(string, first, last);
        }
        (Pole::Vanilla, 0) => unsafe { BASIC_STRING_RANGE.vanilla()(this, first as *const u32, last as i32) },
        (Pole::Vanilla, 1) => unsafe { BASIC_STRING_0.vanilla()(this, first as *const u32, last as i32, 0) },
        (Pole::Vanilla, _) => unsafe { BASIC_STRING_1.vanilla()(this, first as *const u8, last as i32) },
        (Pole::Hooked, 0) => unsafe { BASIC_STRING_RANGE.hooked()(this, first as *const u32, last as i32) },
        (Pole::Hooked, 1) => unsafe { BASIC_STRING_0.hooked()(this, first as *const u32, last as i32, 0) },
        (Pole::Hooked, _) => unsafe { BASIC_STRING_1.hooked()(this, first as *const u8, last as i32) },
    }
}

fn construct_copy(pole: Pole, string: u32, source: u32) -> u32 {
    let returned = match pole {
        Pole::Port => vanilla_string::construct_copy(string, source),
        Pole::Vanilla => unsafe { COPY_CTOR_0X40495E.vanilla()(string as *const std::ffi::c_void, source as i32) as u32 },
        Pole::Hooked => unsafe { COPY_CTOR_0X40495E.hooked()(string as *const std::ffi::c_void, source as i32) as u32 },
    };
    if returned == string {
        0
    } else {
        BAD_RETURN
    }
}

/// An empty buffer of `size` bytes through one of the two reserving constructors, then the terminator its callers write.
fn construct_reserved(pole: Pole, which: u32, string: u32, size: u32) -> u32 {
    let count = size as *const u32;
    let returned = match (pole, which % 2) {
        (Pole::Port, 0) => {
            vanilla_string::construct_buffer(string, size);
            string
        }
        (Pole::Port, _) => vanilla_string::construct_reserved(string, size),
        (Pole::Vanilla, 0) => {
            unsafe { VECTORBYTE.vanilla()(string as *const u8, count) };
            string
        }
        (Pole::Vanilla, _) => unsafe { BASIC_STRING_2.vanilla()(string as *const c_void, 0, count) as u32 },
        (Pole::Hooked, 0) => {
            unsafe { VECTORBYTE.hooked()(string as *const u8, count) };
            string
        }
        (Pole::Hooked, _) => unsafe { BASIC_STRING_2.hooked()(string as *const c_void, 0, count) as u32 },
    };
    save_to_memory(get_from_memory::<u32>(string + 4), 0u8);
    if returned == string {
        0
    } else {
        BAD_RETURN
    }
}

fn assign_range(pole: Pole, which: u32, string: u32, first: u32, last: u32) -> u32 {
    let this = string as *const c_void;
    let returned = match (pole, which % 2) {
        (Pole::Port, _) => vanilla_string::assign_range(string, first, last),
        (Pole::Vanilla, 0) => unsafe { ASSIGN_RANGE.vanilla()(this, first as *const u32, last as *const u8, std::ptr::null()) as u32 },
        (Pole::Vanilla, _) => unsafe { ASSIGN_RANGE_0X406C55.vanilla()(this, first as *const u32, last as *const u32, 0) as u32 },
        (Pole::Hooked, 0) => unsafe { ASSIGN_RANGE.hooked()(this, first as *const u32, last as *const u8, std::ptr::null()) as u32 },
        (Pole::Hooked, _) => unsafe { ASSIGN_RANGE_0X406C55.hooked()(this, first as *const u32, last as *const u32, 0) as u32 },
    };
    if returned == string {
        0
    } else {
        BAD_RETURN
    }
}

fn assign(pole: Pole, string: u32, source: u32) -> u32 {
    let returned = match pole {
        Pole::Port => vanilla_string::assign(string, source),
        Pole::Vanilla => unsafe { ASSIGN_0X4AB456.vanilla()(string as *const c_void, source as *const i32) as u32 },
        Pole::Hooked => unsafe { ASSIGN_0X4AB456.hooked()(string as *const c_void, source as *const i32) as u32 },
    };
    if returned == string {
        0
    } else {
        BAD_RETURN
    }
}

fn append(pole: Pole, which: u32, string: u32, first: u32, last: u32) -> u32 {
    let this = string as *const c_void;
    let (from, to) = (first as *const u32, last as *const u32);
    let returned = match (pole, which % 4) {
        (Pole::Port, _) => vanilla_string::append_range(string, first, last),
        (Pole::Vanilla, 0) => unsafe { APPEND_RANGE.vanilla()(this, from, to, 0) as u32 },
        (Pole::Vanilla, 1) => unsafe { APPEND_RANGE_0X4055F1.vanilla()(this, from, to, 0) as u32 },
        (Pole::Vanilla, 2) => unsafe { APPEND_RANGE_0X405C1F.vanilla()(this, from, to, 0) as u32 },
        (Pole::Vanilla, _) => unsafe { APPEND_RANGE_0X405CC0.vanilla()(this, first as *const u8, last as *const u8, 0) as u32 },
        (Pole::Hooked, 0) => unsafe { APPEND_RANGE.hooked()(this, from, to, 0) as u32 },
        (Pole::Hooked, 1) => unsafe { APPEND_RANGE_0X4055F1.hooked()(this, from, to, 0) as u32 },
        (Pole::Hooked, 2) => unsafe { APPEND_RANGE_0X405C1F.hooked()(this, from, to, 0) as u32 },
        (Pole::Hooked, _) => unsafe { APPEND_RANGE_0X405CC0.hooked()(this, first as *const u8, last as *const u8, 0) as u32 },
    };
    if returned == string {
        0
    } else {
        BAD_RETURN
    }
}

fn erase(pole: Pole, string: u32, first: u32, last: u32) -> u32 {
    let this = string as *const c_void;
    let returned = match pole {
        Pole::Port => vanilla_string::erase_range(string, first, last),
        Pole::Vanilla => unsafe { ERASE_RANGE.vanilla()(this, first as *const u32, last as *const u32) as u32 },
        Pole::Hooked => unsafe { ERASE_RANGE.hooked()(this, first as *const u32, last as *const u32) as u32 },
    };
    if returned == first {
        0
    } else {
        BAD_RETURN
    }
}

/// An ordered pair of addresses inside the bytes of `string`.
fn inner_range(rng: &mut Rng, string: u32) -> (u32, u32) {
    let [begin, end]: [u32; 2] = get_from_memory(string);
    let size = end - begin;
    let first = below(rng, size + 1);
    let last = first + below(rng, size - first + 1);
    (begin + first, begin + last)
}

/// A source range: a slice of the fixed bytes, or a part of one of the strings.
fn source_range(rng: &mut Rng, bytes: u32, strings: &[u32; 3], target: u32) -> (u32, u32) {
    match below(rng, 5) {
        0 => inner_range(rng, target),
        1 => {
            let string = strings[below(rng, 3) as usize];
            inner_range(rng, string)
        }
        _ => {
            let first = bytes + below(rng, 200);
            (first, first + LENGTHS[below(rng, LENGTHS.len() as u32) as usize])
        }
    }
}

fn string_script(seed: u32, bytes: u32, pole: Pole) -> Vec<Vec<u32>> {
    let mut rng = Rng(seed | 1);
    let slots = Box::new([0u32; 9]);
    let base = slots.as_ptr() as u32;
    let strings = [base, base + STRING_SIZE, base + 2 * STRING_SIZE];
    let dump = |status: u32| {
        let mut out = vec![status];
        for string in strings {
            out.extend(dump_string(string));
        }
        out.extend(allocator_dump());
        out
    };
    let mut log = Vec::new();
    for string in strings {
        let first = bytes + below(&mut rng, 200);
        let length = LENGTHS[below(&mut rng, LENGTHS.len() as u32) as usize];
        construct_range(pole, rng.next(), string, first, first + length);
        log.push(dump(0));
    }
    for _ in 0..14 {
        let target = strings[below(&mut rng, 3) as usize];
        // A different string from `target`, so a copy is not constructed over its own source.
        let other = strings[(((target - base) / STRING_SIZE + 1 + below(&mut rng, 2)) % 3) as usize];
        let status = match below(&mut rng, 10) {
            0 => {
                vanilla_string::free_buffer(target);
                let first = bytes + below(&mut rng, 200);
                let length = LENGTHS[below(&mut rng, LENGTHS.len() as u32) as usize];
                construct_range(pole, rng.next(), target, first, first + length);
                0
            }
            1 => {
                vanilla_string::free_buffer(target);
                construct_copy(pole, target, other)
            }
            2 => {
                vanilla_string::free_buffer(target);
                let size = LENGTHS[1 + below(&mut rng, LENGTHS.len() as u32 - 1) as usize];
                construct_reserved(pole, rng.next(), target, size)
            }
            3 | 4 => {
                let (first, last) = source_range(&mut rng, bytes, &strings, target);
                assign_range(pole, rng.next(), target, first, last)
            }
            5 => assign(pole, target, if below(&mut rng, 4) == 0 { target } else { other }),
            6..=8 => {
                let (first, last) = source_range(&mut rng, bytes, &strings, target);
                append(pole, rng.next(), target, first, last)
            }
            _ => {
                let (first, last) = inner_range(&mut rng, target);
                erase(pole, target, first, last)
            }
        };
        log.push(dump(status));
    }
    for string in strings {
        vanilla_string::free_buffer(string);
    }
    log.push(allocator_dump());
    log
}

pub(crate) fn run_std_strings_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_STRINGS_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let sizes = size_classes();
    sizes.iter().for_each(|&size| prime(size));
    let bytes: Box<[u8]> = (0..512u32).map(|index| (index.wrapping_mul(0x9e37_79b9) >> 24) as u8).collect();
    let bytes_address = bytes.as_ptr() as u32;

    let mut cases = 0;
    for seed in 1..=300u32 {
        compare_poles_sizes(&mut failures, &format!("string script {seed}"), &sizes, |pole| {
            string_script(seed.wrapping_mul(0x9e37_79b9), bytes_address, pole)
        });
        cases += 1;
    }

    for pole in [Pole::Port, Pole::Hooked] {
        let string = Box::new([0u32; 3]);
        let address = string.as_ptr() as u32;
        append(pole, 0, address, bytes_address, bytes_address + 3);
        let dump = dump_string(address);
        let expected: Vec<u32> = bytes[..3].iter().map(|&byte| byte as u32).chain([0]).collect();
        if dump[1..3] != [3, 4] || dump[3..] != expected {
            failures.push(format!("append to a string with no buffer with {pole:?} gave {dump:x?}"));
        }
        vanilla_string::free_buffer(address);
        cases += 1;
    }

    if cases == 0 {
        failures.push("fixture ran no cases".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// `STD_STRINGS_CONSTRUCT_CSTR_LIVE`: compares `msvc_std::basic_string<>::construct_cstr_0x40505a` across
/// `.vanilla()` (with `std_containers` detours off), the Rust port, and `.hooked()`, checking return value, buffer
/// address, length, capacity, bytes including NUL, and allocator freelists across small-block and heap sizes.
pub(crate) fn run_std_strings_construct_cstr_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_STRINGS_CONSTRUCT_CSTR_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let sizes = size_classes();
    sizes.iter().for_each(|&size| prime(size));

    let lengths: &[usize] = &[0, 1, 7, 8, 9, 15, 16, 17, 31, 63, 126, 127, 128, 129, 200];
    for &len in lengths {
        let mut cstr: Vec<u8> = (0..len).map(|i| b'a' + (i % 26) as u8).collect();
        cstr.push(0);
        let cstr_ptr = cstr.as_ptr() as *const i8;
        compare_poles_sizes(&mut failures, &format!("construct_cstr len {len}"), &sizes, |pole| {
            let mut storage = Box::new([0xdead_beefu32, 0xcafe_babe, 0x1234_5678]);
            let string = storage.as_mut_ptr() as u32;
            let returned = match pole {
                Pole::Vanilla => with_ports_off(&["std_containers"], || unsafe {
                    CONSTRUCT_CSTR_0X40505A.vanilla()(string as *const c_void, cstr_ptr, 0) as u32
                }),
                Pole::Port => vanilla_string::construct_cstr(string, cstr_ptr as u32),
                Pole::Hooked => unsafe { CONSTRUCT_CSTR_0X40505A.hooked()(string as *const c_void, cstr_ptr, 0) as u32 },
            };
            let ret_ok = u32::from(returned == string);
            let snapshot = [vec![ret_ok], dump_string(string), allocator_dump()].concat();
            vanilla_string::free_buffer(string);
            vec![snapshot, allocator_dump()]
        });
    }

    finish_test(test_name, failures, failure_log)
}

/// `STD_STRINGS_DEFAULT_CONSTRUCT_LIVE`: compares `msvc_std::basic_string<>::default_construct_0x404d5e` (`0x00404d5e`)
/// across `.vanilla()`, `vanilla_string::construct_default`, and `.hooked()`.
pub(crate) fn run_std_strings_default_construct_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_STRINGS_DEFAULT_CONSTRUCT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let sizes = size_classes();
    sizes.iter().for_each(|&size| prime(size));

    compare_poles_sizes(&mut failures, "default_construct", &sizes, |pole| {
        let mut storage = Box::new([0xdead_beefu32, 0xcafe_babe, 0x1234_5678]);
        let string = storage.as_mut_ptr() as u32;
        let ret = match pole {
            Pole::Vanilla => with_ports_off(&["std_containers"], || unsafe {
                DEFAULT_CONSTRUCT_0X404D5E.vanilla()(string as *const c_void) as u32
            }),
            Pole::Port => vanilla_string::construct_default(string),
            Pole::Hooked => unsafe { DEFAULT_CONSTRUCT_0X404D5E.hooked()(string as *const c_void) as u32 },
        };
        let ret_ok = u32::from(ret == string);
        let snapshot = [vec![ret_ok], dump_string(string), allocator_dump()].concat();
        vanilla_string::free_buffer(string);
        vec![snapshot, allocator_dump()]
    });

    finish_test(test_name, failures, failure_log)
}

/// `STD_STRINGS_RESIZE_LIVE`: compares `msvc_std::basic_string<>::resize_0x44f13a` across `.vanilla()`, the Rust port
/// and `.hooked()`, checking buffer address, length, capacity, bytes including NUL, and allocator freelists.
pub(crate) fn run_std_strings_resize_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_STRINGS_RESIZE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let sizes = size_classes();
    sizes.iter().for_each(|&size| prime(size));

    let scripts: &[(&[u8], &[(u32, u8)])] = &[
        (b"", &[(0, b'a'), (1, b'x'), (5, b'y'), (5, b'z'), (2, b'q'), (0, b'w')]),
        (b"hello", &[(3, b'!'), (5, b'?'), (8, b'.'), (20, b'#'), (128, b'+'), (200, b'-'), (10, b'0')]),
        (b"0123456789abcdef", &[(16, b'a'), (17, b'b'), (15, b'c'), (64, 0), (140, 0x7f), (1, b'z')]),
    ];

    for (idx, &(initial, ops)) in scripts.iter().enumerate() {
        compare_poles_sizes(&mut failures, &format!("resize script {idx}"), &sizes, |pole| {
            let mut storage = Box::new([0u32; 3]);
            let string = storage.as_mut_ptr() as u32;
            let first = initial.as_ptr() as u32;
            vanilla_string::construct_range(string, first, first + initial.len() as u32);
            let mut log = vec![[dump_string(string), allocator_dump()].concat()];
            for &(new_size, fill) in ops {
                match pole {
                    Pole::Vanilla => with_ports_off(&["std_containers"], || unsafe {
                        RESIZE_0X44F13A.vanilla()(string as *const c_void, new_size, fill as i8);
                    }),
                    Pole::Port => vanilla_string::resize(string, new_size, fill),
                    Pole::Hooked => unsafe {
                        RESIZE_0X44F13A.hooked()(string as *const c_void, new_size, fill as i8);
                    },
                }
                log.push([dump_string(string), allocator_dump()].concat());
            }
            vanilla_string::free_buffer(string);
            log
        });
    }

    finish_test(test_name, failures, failure_log)
}

/// `CRT_ATOL_ATOI_LIVE`: compares `standalone::ATOL` (`0x00405199`) and `standalone::ATOI` (`0x00405218`) across
/// `.vanilla()` (with `std_containers` detours off so `atoi`'s call to `atol` runs vanilla), `c_atol`, and `.hooked()`.
pub(crate) fn run_crt_atol_atoi_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "CRT_ATOL_ATOI_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let inputs: &[&[u8]] = &[
        b"\0",
        b"0\0",
        b"42\0",
        b"-42\0",
        b"+42\0",
        b"   \t\r\n\x0b\x0c-123abc\0",
        b"2147483647\0",
        b"-2147483648\0",
        b"999999999999\0",
        b"-999999999999\0",
        b"--1\0",
        b"+-5\0",
        b"abc123\0",
        b"0x10\0",
        b"\x80123\0",
        b"\xff-5\0",
        b" 00007 \0",
        b"123 456\0",
    ];

    for &bytes in inputs {
        let ptr = bytes.as_ptr() as *const i8;
        let atol_van = with_ports_off(&["std_containers"], || unsafe { ATOL.vanilla()(ptr) });
        let atoi_van = with_ports_off(&["std_containers"], || unsafe { ATOI.vanilla()(ptr) });
        let port = std_containers::c_atol(ptr);
        let atol_hooked = unsafe { ATOL.hooked()(ptr) };
        let atoi_hooked = unsafe { ATOI.hooked()(ptr) };
        if atol_van != port || atol_van != atol_hooked || atoi_van != port || atoi_van != atoi_hooked {
            failures.push(format!(
                "{bytes:?}: atol van={atol_van} hooked={atol_hooked}, atoi van={atoi_van} hooked={atoi_hooked}, port={port}"
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// The buffer of the vector at `vector`: its size and capacity in elements, its address when it came from a freelist,
/// and `element`'s dump of each element.
fn dump_vector(vector: u32, element_size: u32, element: impl Fn(u32) -> Vec<u32>) -> Vec<u32> {
    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(vector);
    let capacity = capacity_end.wrapping_sub(begin);
    let mut out = vec![if capacity > SMALL_BLOCK_LIMIT { 1 } else { begin }, (end - begin) / element_size, capacity / element_size];
    let mut at = begin;
    while at != end {
        out.extend(element(at));
        at += element_size;
    }
    out
}

fn dump_ambient(entry: u32) -> Vec<u32> {
    let mut out = vec![get_from_memory(entry), get_from_memory(entry + 4)];
    out.extend(dump_string(entry + 8));
    out
}

fn fill_string(rng: &mut Rng, string: u32, bytes: u32) {
    let first = bytes + below(rng, 200);
    let length = LENGTHS[below(rng, 10) as usize];
    vanilla_string::construct_range(string, first, first + length);
}

fn fill_ambient(rng: &mut Rng, entry: u32, bytes: u32) {
    save_to_memory(entry, rng.next());
    save_to_memory(entry + 4, rng.next());
    fill_string(rng, entry + 8, bytes);
}

/// Inserts into a vector built with a full buffer, which is the only state vanilla calls these inserts in.
fn vector_script(seed: u32, bytes: u32, ambient: bool, pole: Pole) -> Vec<Vec<u32>> {
    let mut rng = Rng(seed | 1);
    let element_size = if ambient { AMBIENT_SIZE } else { STRING_SIZE };
    let dump_element = move |at: u32| if ambient { dump_ambient(at) } else { dump_string(at) };
    let fill_element = |rng: &mut Rng, at: u32| {
        if ambient {
            fill_ambient(rng, at, bytes)
        } else {
            fill_string(rng, at, bytes)
        }
    };

    let size = below(&mut rng, 8);
    let buffer = std_vectors::allocate(size * element_size);
    let header = Box::new([buffer, buffer + size * element_size, buffer + size * element_size]);
    let vector = header.as_ptr() as u32;
    for index in 0..size {
        fill_element(&mut rng, buffer + index * element_size);
    }
    let value_words = Box::new([0u32; 5]);
    let external = value_words.as_ptr() as u32;
    fill_element(&mut rng, external);
    let dump = || [dump_vector(vector, element_size, dump_element), allocator_dump()].concat();
    let mut log = vec![dump()];

    for _ in 0..1 + below(&mut rng, 3) {
        let [begin, end]: [u32; 2] = get_from_memory(vector);
        let held = (end - begin) / element_size;
        let position = begin + below(&mut rng, held + 1) * element_size;
        let value = if held != 0 && below(&mut rng, 3) == 0 { begin + below(&mut rng, held) * element_size } else { external };
        let count = [0, 1, 1, 1, 2, 5, 12][below(&mut rng, 7) as usize];
        with_vanilla_containers(pole, || match (pole, ambient) {
            (Pole::Port, false) => std_vectors::strings_insert_n(vector, position, value, count),
            (Pole::Port, true) => std_vectors::ambient_insert_n(vector, position, value, count),
            (Pole::Vanilla, false) => unsafe { INSERT_0X406DE7.vanilla()(vector as *const u32, position as *const u32, value as *const u32, count) },
            (Pole::Vanilla, true) => unsafe {
                AMBIENT_INSERT_N.vanilla()(vector as *const u32, position as *const u32, value as *const u32, count as *const u32);
            },
            (Pole::Hooked, false) => unsafe { INSERT_0X406DE7.hooked()(vector as *const u32, position as *const u32, value as *const u32, count) },
            (Pole::Hooked, true) => unsafe {
                AMBIENT_INSERT_N.hooked()(vector as *const u32, position as *const u32, value as *const u32, count as *const u32);
            },
        });
        log.push(dump());
    }

    if ambient {
        let slot = Box::new([0u32; 5]);
        let destination = slot.as_ptr() as u32;
        for destination in [0, destination] {
            with_vanilla_containers(pole, || match pole {
                Pole::Port => std_vectors::ambient_construct(destination, external),
                Pole::Vanilla => unsafe { CONSTRUCT_ELEMENT.vanilla()(destination as *const u32, external as *const u32) },
                Pole::Hooked => unsafe { CONSTRUCT_ELEMENT.hooked()(destination as *const u32, external as *const u32) },
            });
        }
        log.push([dump_ambient(destination), allocator_dump()].concat());
        vanilla_string::free_buffer(destination + 8);
    }

    let string_offset = if ambient { 8 } else { 0 };
    let [begin, end]: [u32; 2] = get_from_memory(vector);
    let mut at = begin;
    while at != end {
        vanilla_string::free_buffer(at + string_offset);
        at += element_size;
    }
    std_vectors::free_buffer(vector, element_size);
    vanilla_string::free_buffer(external + string_offset);
    log.push(allocator_dump());
    log
}

fn word_vector_script(length: u32, pole: Pole) -> Vec<Vec<u32>> {
    let words: Vec<u32> = (0..length).map(|index| index.wrapping_mul(0x85eb_ca6b)).collect();
    let source = Box::new([words.as_ptr() as u32, words.as_ptr() as u32 + length * WORD_SIZE, words.as_ptr() as u32 + length * WORD_SIZE]);
    let destination = Box::new([u32::MAX; 3]);
    let (from, to) = (source.as_ptr() as u32, destination.as_ptr() as u32);
    let returned = match pole {
        Pole::Port => {
            std_vectors::word_copy_construct(to, from);
            to
        }
        Pole::Vanilla => unsafe { VECTORINT_1.vanilla()(to as *const i32, from as *const i32) as u32 },
        Pole::Hooked => unsafe { VECTORINT_1.hooked()(to as *const i32, from as *const i32) as u32 },
    };
    let mut log = vec![[vec![u32::from(returned == to)], dump_vector(to, WORD_SIZE, |at| vec![get_from_memory(at)]), allocator_dump()].concat()];
    std_vectors::free_buffer(to, WORD_SIZE);
    log.push(allocator_dump());
    log
}

pub(crate) fn run_std_string_vectors_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_STRING_VECTORS_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let sizes = size_classes();
    sizes.iter().for_each(|&size| prime(size));
    let bytes: Box<[u8]> = (0..512u32).map(|index| (index.wrapping_mul(0x9e37_79b9) >> 24) as u8).collect();
    let bytes_address = bytes.as_ptr() as u32;

    let mut cases = 0;
    for ambient in [false, true] {
        for seed in 1..=120u32 {
            compare_poles_sizes(&mut failures, &format!("vector script {seed} ambient {ambient}"), &sizes, |pole| {
                vector_script(seed.wrapping_mul(0x85eb_ca6b), bytes_address, ambient, pole)
            });
            cases += 1;
        }
    }
    for length in [0u32, 1, 2, 7, 31, 32, 33, 100] {
        compare_poles_sizes(&mut failures, &format!("vector<int> copy of {length}"), &sizes, |pole| word_vector_script(length, pole));
        cases += 1;
    }

    if cases == 0 {
        failures.push("fixture ran no cases".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// The predicate's calls, in order.
static CALLS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

/// Orders by the low byte only, so most arrays hold ties, and leaves the upper bytes of the result set.
unsafe extern "cdecl" fn record_less(left: u32, right: u32) -> u32 {
    CALLS.lock().unwrap().push((left, right));
    0x5a5a_5a00 | ((left & 0xff) < (right & 0xff)) as u32
}

#[derive(Clone, Copy, Debug)]
enum SortStep {
    Loop(i32),
    Insertion,
}

/// Runs `steps` over a copy of `values`. Returns the resulting array and every predicate call.
fn sort_run(pole: Pole, values: &[u32], steps: &[SortStep]) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut values = values.to_vec();
    let range = values.as_mut_ptr_range();
    let (first, last) = (range.start as *const c_void, range.end as *const c_void);
    let predicate = record_less as *const c_void;
    CALLS.lock().unwrap().clear();
    let select = |module: &str, _: &str| module.contains("std_sort");
    // The vanilla loop calls itself, so its detour has to be off for the whole pole.
    if pole == Pole::Vanilla {
        detour_toggles::set_enabled_count(false, select);
    }
    for &step in steps {
        match (pole, step) {
            (Pole::Port, SortStep::Loop(depth)) => std_sort::sort_loop(first as u32, last as u32, depth, predicate as u32),
            (Pole::Port, SortStep::Insertion) => std_sort::final_insertion_sort(first as u32, last as u32, predicate as u32),
            (Pole::Vanilla, SortStep::Loop(depth)) => unsafe { SORT_LOOP_0X49D9C2.vanilla()(first, last, std::ptr::null(), depth, predicate) },
            (Pole::Vanilla, SortStep::Insertion) => unsafe { FINAL_INSERTION_SORT_0X4112DF.vanilla()(first, last, predicate) },
            (Pole::Hooked, SortStep::Loop(depth)) => unsafe { SORT_LOOP_0X49D9C2.hooked()(first, last, std::ptr::null(), depth, predicate) },
            (Pole::Hooked, SortStep::Insertion) => unsafe { FINAL_INSERTION_SORT_0X4112DF.hooked()(first, last, predicate) },
        }
    }
    if pole == Pole::Vanilla {
        detour_toggles::set_enabled_count(true, select);
    }
    let calls = std::mem::take(&mut *CALLS.lock().unwrap());
    (values, calls)
}

pub(crate) fn run_std_sort_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_SORT_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = std_sort::live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

pub(crate) fn run_std_sort_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_SORT_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let mut rng = Rng(0x1234_5679);
    let mut cases = 0;
    for length in [0u32, 1, 2, 3, 5, 15, 16, 17, 18, 19, 31, 32, 33, 64, 100, 257, 600] {
        let random: Vec<u32> = (0..length).map(|_| rng.next()).collect();
        let distinct: Vec<u32> = (0..length).map(|index| (index * 7) % 251).collect();
        let ascending: Vec<u32> = (0..length).map(|index| index * 255 / length.max(1)).collect();
        let descending: Vec<u32> = ascending.iter().rev().copied().collect();
        let equal = vec![42u32; length as usize];
        let log2 = (u32::BITS - length.leading_zeros()) as i32;
        for (shape, values) in [("random", random), ("distinct", distinct), ("ascending", ascending), ("descending", descending), ("equal", equal)] {
            let mut scripts: Vec<Vec<SortStep>> = [0, 1, 2, 3, 2 * log2].into_iter().map(|depth| vec![SortStep::Loop(depth), SortStep::Insertion]).collect();
            if length <= 16 {
                scripts.push(vec![SortStep::Insertion]);
            }
            for steps in scripts {
                let vanilla = sort_run(Pole::Vanilla, &values, &steps);
                for pole in [Pole::Port, Pole::Hooked] {
                    let other = sort_run(pole, &values, &steps);
                    if vanilla != other && failures.len() < 40 {
                        let first_difference = vanilla.1.iter().zip(&other.1).position(|(a, b)| a != b);
                        failures.push(format!(
                            "{shape} length {length} {steps:?} {pole:?}: values equal {}, {} calls against vanilla's {}, first differing call {first_difference:?}",
                            vanilla.0 == other.0,
                            other.1.len(),
                            vanilla.1.len(),
                        ));
                    }
                }
                if vanilla.0.windows(2).any(|pair| (pair[0] & 0xff) > (pair[1] & 0xff)) {
                    failures.push(format!("{shape} length {length} {steps:?}: vanilla did not sort"));
                }
                cases += 1;
            }
        }
    }
    if cases == 0 {
        failures.push("fixture ran no cases".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
