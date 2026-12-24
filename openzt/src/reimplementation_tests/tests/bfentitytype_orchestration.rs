//! Compares `BFEntityType`'s orchestration methods (production file `openzt/src/bfentitytype/orchestration.rs`)
//! against vanilla over hermetic fixtures: fake types whose vtable slots are leaked fakes that log every call. The
//! "real" pole runs the pre-detour body through `bfentitytype::live_support::real_orchestration`, the "port" pole runs
//! the address through `.hooked()`.
//!
//! - `BFENTITYTYPE_ORCHESTRATION_LOAD_DATA`: every substep is called, in order, whatever the earlier ones return; the
//!   return is their AND; the element vector is cleared and its strings freed exactly as vanilla frees them.
//! - `BFENTITYTYPE_ORCHESTRATION_UNLOAD_DATA`: the three unload substeps, then the user-data block is freed and zeroed.
//! - `BFENTITYTYPE_ORCHESTRATION_CREATE`: counter bump, `createEntity`, `init` order and arguments, plus the port's safe
//!   answer for a null entity.
//! - `BFENTITYTYPE_ORCHESTRATION_CREATE_ENTITY`: the `0x154`-byte entity built by both poles.
//!
//! `loadData`'s user-type branch runs the real `loadUserData` on the type's `BFConfigFile` at `+0x80`, which crashes on a
//! fake type (a zeroed config file has a null tree root), so only the non-user branch is fixture-tested here. The user
//! branch's own work is covered by `BFENTITYTYPE_LOAD_USER_DATA_LIVE` (`tests/bfentitytype_config.rs`), which runs
//! `loadUserData` over every live type's config, and by the live zoo load.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use openzt_detour::generated::{
    bfentity::CONSTRUCTOR as BFENTITY_CONSTRUCTOR,
    bfentitytype::{CREATE, CREATE_ENTITY, LOAD_DATA, UNLOAD_DATA},
    standalone::OPERATOR_NEW,
};

use super::bfentity::{pool_buffer, pool_lengths, warm_pool};
use crate::bfentity::BFENTITY_SIZE;
use crate::bfentitytype::live_support::real_orchestration as real;
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};

const TYPE_WORDS: usize = 0x40;
const VTABLE_WORDS: usize = 0x50;
const MAX_FAILURES: usize = 40;
const ENTITY_SERIAL_RVA: u32 = 0x0023_8738;
const VTABLE_BFENTITY: u32 = 0x0062_d4b4;

const LOAD_STEPS: [u32; 8] = [0x70, 0x64, 0x6c, 0x74, 0x7c, 0x80, 0x88, 0x8c];
const UNLOAD_STEPS: [u32; 3] = [0x94, 0x98, 0x9c];
const GET_NAME_ID: u32 = 0x20;
const CREATE_ENTITY_SLOT: u32 = 0x5c;
const ENTITY_INIT_SLOT: u32 = 0x108;
/// Log id for `init`'s argument (the slot logs the counter it saw under `ENTITY_INIT_SLOT`).
const INIT_ARG_LOG: u32 = 0x10c;

/// Byte ranges `[start, end)` of a `BFEntity` holding heap pointers that legitimately differ between the poles.
const HEAP_RANGES: [(usize, usize); 4] = [(0x20, 0x3c), (0x48, 0x60), (0x74, 0xec), (0x108, 0x114)];

static CALL_LOG: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static SCRIPT: [AtomicU32; 0x40] = [const { AtomicU32::new(1) }; 0x40];
static FAKE_ENTITY: AtomicU32 = AtomicU32::new(0);

fn record(id: u32, extra: u32) {
    CALL_LOG.lock().unwrap().push((id, extra));
}

fn take_log() -> Vec<(u32, u32)> {
    std::mem::take(&mut *CALL_LOG.lock().unwrap())
}

fn counter_address() -> u32 {
    get_module_base("zoo.exe") as u32 + ENTITY_SERIAL_RVA
}

/// A load or unload substep: logs its slot, answers the scripted value with garbage in the upper three bytes.
extern "thiscall" fn fake_slot<const ID: u32>(_this: u32) -> u32 {
    record(ID, 0);
    SCRIPT[(ID / 4) as usize].load(Ordering::SeqCst)
}

extern "thiscall" fn fake_get_name_id(_this: u32) -> i32 {
    record(GET_NAME_ID, 0);
    0
}

extern "thiscall" fn fake_create_entity(_this: u32) -> u32 {
    record(CREATE_ENTITY_SLOT, get_from_memory::<u32>(counter_address()));
    FAKE_ENTITY.load(Ordering::SeqCst)
}

extern "thiscall" fn fake_init(_this: u32, arg: u32) {
    record(ENTITY_INIT_SLOT, get_from_memory::<u32>(counter_address()));
    record(INIT_ARG_LOG, arg & 0xff);
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

fn write_word(address: u32, value: u32) {
    save_to_memory::<u32>(address, value);
}

fn fn_address<F>(f: F) -> u32
where
    F: Copy,
{
    assert_eq!(std::mem::size_of::<F>(), 4);
    unsafe { std::mem::transmute_copy::<F, u32>(&f) }
}

fn script_load_steps(bits: [u32; 8]) {
    for (offset, bit) in LOAD_STEPS.iter().zip(bits) {
        SCRIPT[(*offset / 4) as usize].store(0x5a5a_5a00 | bit, Ordering::SeqCst);
    }
}

macro_rules! slot_fakes {
    ($vtable:ident: $($id:literal),*) => {
        $($vtable[$id / 4] = fn_address(fake_slot::<$id> as extern "thiscall" fn(u32) -> u32);)*
    };
}

/// A fake type: every word distinct and non-zero except the element vector, with a vtable of leaked fakes.
fn build_type(seed: u32) -> u32 {
    let mut words: Vec<u32> = (0..TYPE_WORDS as u32).map(|i| seed.wrapping_mul(0x9e37_79b9).wrapping_add(i * 0x0101_0101) | 0x0100_0001).collect();
    words[1] = 0;
    words[2] = 0;
    words[3] = 0;
    words[0x78 / 4] = 0;
    let this = leak_words(words);
    let mut vtable = vec![0u32; VTABLE_WORDS];
    slot_fakes!(vtable: 0x70, 0x64, 0x6c, 0x74, 0x7c, 0x80, 0x88, 0x8c, 0x94, 0x98, 0x9c);
    vtable[GET_NAME_ID as usize / 4] = fn_address(fake_get_name_id as extern "thiscall" fn(u32) -> i32);
    vtable[CREATE_ENTITY_SLOT as usize / 4] = fn_address(fake_create_entity as extern "thiscall" fn(u32) -> u32);
    write_word(this, leak_words(vtable));
    this
}

fn snapshot(address: u32, words: usize) -> Vec<u32> {
    (0..words as u32).map(|i| get_from_memory::<u32>(address + i * 4)).collect()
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

/// Gives the type `count` elements. Each string is a vanilla pool block (`begin`, `begin + 1`, `begin + 8`), except the
/// last one when `big_last`, which is a 0x100-byte `operator_new` block that vanilla frees through `operator_delete`.
/// Returns how many pool blocks the vector owns.
fn build_elements(this: u32, count: usize, big_last: bool) -> u32 {
    if count == 0 {
        return 0;
    }
    let mut words = Vec::new();
    let mut pool_blocks = 0;
    for i in 0..count as u32 {
        let (begin, cap) = if big_last && i as usize == count - 1 {
            let block = unsafe { OPERATOR_NEW.original()(0x100) } as u32;
            (block, block + 0x100)
        } else {
            pool_blocks += 1;
            let block = pool_buffer(8);
            (block, block + 8)
        };
        words.extend([0xaaaa_0000 + i, 0xbbbb_0000 + i, begin, begin + 1, cap]);
    }
    let base = leak_words(words);
    write_word(this + 4, base);
    write_word(this + 8, base + count as u32 * 0x14);
    write_word(this + 0xc, base + count as u32 * 0x14);
    pool_blocks
}

fn run_load_data(failures: &mut Vec<String>) {
    let mut patterns: Vec<(String, [u32; 8])> = vec![("all ok".into(), [1; 8])];
    for failing in 0..8 {
        let mut bits = [1u32; 8];
        bits[failing] = 0;
        patterns.push((format!("step {:#x} fails", LOAD_STEPS[failing]), bits));
    }
    patterns.push(("all fail".into(), [0; 8]));

    // `isUserType` runs after the eight substeps, so `getNameID` is last.
    let expected_log: Vec<(u32, u32)> = LOAD_STEPS.iter().map(|id| (*id, 0)).chain([(GET_NAME_ID, 0)]).collect();

    for (count, big_last) in [(0usize, false), (1, false), (3, false), (3, true)] {
        for (pattern_label, bits) in &patterns {
            let label = format!("elements={count} big_last={big_last} {pattern_label}");
            let (real_type, port_type) = (build_type(11), build_type(11));
            let real_pool_blocks = build_elements(real_type, count, big_last);
            let port_pool_blocks = build_elements(port_type, count, big_last);
            let (begin_before, cap_before) = (get_from_memory::<u32>(real_type + 4), get_from_memory::<u32>(real_type + 0xc));
            let (port_begin_before, port_cap_before) = (get_from_memory::<u32>(port_type + 4), get_from_memory::<u32>(port_type + 0xc));
            script_load_steps(*bits);

            warm_pool();
            let before = pool_lengths();
            take_log();
            let real_result = real::load_data(real_type) & 0xff;
            let real_log = take_log();
            let middle = pool_lengths();
            let port_result = unsafe { LOAD_DATA.hooked()(port_type as *const u32) };
            let port_log = take_log();
            let after = pool_lengths();

            compare(failures, &format!("{label} result"), real_result, port_result & 0xff);
            if port_result >> 8 != 0 {
                fail(failures, format!("{label}: port return has stray upper bytes {port_result:#x}"));
            }
            let expected_result = bits.iter().fold(1, |acc, bit| acc & bit);
            compare(failures, &format!("{label} result vs scripted AND"), real_result, expected_result);
            compare(failures, &format!("{label} call log"), real_log.clone(), port_log);
            compare(failures, &format!("{label} call log vs expected order"), real_log, expected_log.clone());

            for (pole, base, begin, cap) in [("real", real_type, begin_before, cap_before), ("port", port_type, port_begin_before, port_cap_before)] {
                let (now_begin, now_end, now_cap) = (get_from_memory::<u32>(base + 4), get_from_memory::<u32>(base + 8), get_from_memory::<u32>(base + 0xc));
                if now_end != now_begin || now_begin != begin || now_cap != cap {
                    fail(failures, format!("{label}: {pole} vector after = ({now_begin:#x}, {now_end:#x}, {now_cap:#x}), expected begin and cap unchanged ({begin:#x}, {cap:#x}) and end == begin"));
                }
            }

            let real_delta: Vec<u32> = middle.iter().zip(&before).map(|(a, b)| a.wrapping_sub(*b)).collect();
            let port_delta: Vec<u32> = after.iter().zip(&middle).map(|(a, b)| a.wrapping_sub(*b)).collect();
            compare(failures, &format!("{label} freelist growth"), real_delta.clone(), port_delta);
            if real_pool_blocks != port_pool_blocks || real_delta[0] != real_pool_blocks {
                fail(failures, format!("{label}: vanilla freed {} pool blocks, fixture holds {real_pool_blocks}", real_delta[0]));
            }
        }
    }
    SCRIPT.iter().for_each(|slot| slot.store(1, Ordering::SeqCst));
}

fn run_unload_data(failures: &mut Vec<String>) {
    for with_block in [false, true] {
        let label = format!("block={with_block}");
        let (real_type, port_type) = (build_type(21), build_type(21));
        for this in [real_type, port_type] {
            let block = if with_block {
                let block = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
                for i in 0..5 {
                    write_word(block + i * 4, 0xc000_0000 + i);
                }
                block
            } else {
                0
            };
            write_word(this + 0x78, block);
        }
        take_log();
        real::unload_data(real_type);
        let real_log = take_log();
        unsafe { UNLOAD_DATA.hooked()(port_type as *const u32) };
        let port_log = take_log();

        let expected: Vec<(u32, u32)> = UNLOAD_STEPS.iter().map(|id| (*id, 0)).collect();
        compare(failures, &format!("{label} call log"), real_log.clone(), port_log);
        compare(failures, &format!("{label} call log vs expected"), real_log, expected);
        for (pole, this) in [("real", real_type), ("port", port_type)] {
            let user_data = get_from_memory::<u32>(this + 0x78);
            if user_data != 0 {
                fail(failures, format!("{label}: {pole} +0x78 = {user_data:#x} after unloadData, expected 0"));
            }
        }
        let (real_words, port_words) = (snapshot(real_type, TYPE_WORDS), snapshot(port_type, TYPE_WORDS));
        for (i, (r, p)) in real_words.iter().zip(&port_words).enumerate() {
            if i != 0 && r != p {
                fail(failures, format!("{label}: +{:#x} real={r:#x} port={p:#x}", i * 4));
            }
        }
    }
}

fn run_create(failures: &mut Vec<String>) {
    let entity_vtable = {
        let mut vtable = vec![0u32; VTABLE_WORDS];
        vtable[ENTITY_INIT_SLOT as usize / 4] = fn_address(fake_init as extern "thiscall" fn(u32, u32));
        leak_words(vtable)
    };
    let entity = leak_words(vec![entity_vtable; 0x10]);
    FAKE_ENTITY.store(entity, Ordering::SeqCst);

    let counter = counter_address();
    let saved_counter = get_from_memory::<u32>(counter);
    let this = build_type(31);

    for flag in [false, true] {
        for seed in [0u32, 7, u32::MAX] {
            let label = format!("flag={flag} seed={seed:#x}");
            write_word(counter, seed);
            take_log();
            let real_entity = real::create(this, flag);
            let real_log = take_log();
            let real_counter = get_from_memory::<u32>(counter);

            write_word(counter, seed);
            let port_entity = unsafe { CREATE.hooked()(this as *const u32, flag) } as u32;
            let port_log = take_log();
            let port_counter = get_from_memory::<u32>(counter);

            compare(failures, &format!("{label} return"), real_entity, port_entity);
            compare(failures, &format!("{label} return vs fake entity"), real_entity, entity);
            compare(failures, &format!("{label} call log"), real_log.clone(), port_log);
            compare(failures, &format!("{label} counter after"), real_counter, port_counter);
            let seen = seed.wrapping_add(1);
            compare(failures, &format!("{label} counter after vs seed + 1"), real_counter, seen);
            let expected = vec![(CREATE_ENTITY_SLOT, seen), (ENTITY_INIT_SLOT, seen), (INIT_ARG_LOG, flag as u32)];
            compare(failures, &format!("{label} call log vs expected"), real_log, expected);
        }
    }

    FAKE_ENTITY.store(0, Ordering::SeqCst);
    write_word(counter, 5);
    take_log();
    let port_entity = unsafe { CREATE.hooked()(this as *const u32, true) } as u32;
    let port_log = take_log();
    if port_entity != 0 {
        fail(failures, format!("null entity: port returned {port_entity:#x}, expected 0"));
    }
    if port_log != vec![(CREATE_ENTITY_SLOT, 6)] {
        fail(failures, format!("null entity: call log {port_log:?}, expected only createEntity with counter 6"));
    }
    if get_from_memory::<u32>(counter) != 6 {
        fail(failures, format!("null entity: counter {} after, expected 6", get_from_memory::<u32>(counter)));
    }

    write_word(counter, saved_counter);
}

fn is_heap_pointer(word: u32) -> bool {
    crate::reimplementation_tests::tests::load_equivalence::strict_pointer(word)
}

/// Per-word mask of the bytes the constructor writes. A byte it leaves alone keeps the fill, so it is 0x00 after a zero
/// fill and 0xff after an all-ones fill; the live entity holds allocator garbage there instead.
/// A heap pointer's bytes can be 0x00 and 0xff in the two builds too, so a word holding a pointer in both is kept whole.
pub(super) fn written_byte_masks() -> Vec<u32> {
    let build = |fill: u32| {
        let buffer = Box::leak(vec![fill; BFENTITY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
        unsafe { BFENTITY_CONSTRUCTOR.hooked()(buffer as *const u32, 0x1234_5678) };
        buffer
    };
    let (zeros, ones) = (build(0), build(u32::MAX));
    (0..BFENTITY_SIZE as u32)
        .step_by(4)
        .map(|offset| {
            let (zero_word, ones_word) = (get_from_memory::<u32>(zeros + offset), get_from_memory::<u32>(ones + offset));
            if is_heap_pointer(zero_word) && is_heap_pointer(ones_word) {
                return u32::MAX;
            }
            (0..4).fold(0u32, |mask, byte| {
                let shift = byte * 8;
                let untouched = (zero_word >> shift) & 0xff == 0x00 && (ones_word >> shift) & 0xff == 0xff;
                if untouched { mask } else { mask | 0xff << shift }
            })
        })
        .collect()
}

fn run_create_entity(failures: &mut Vec<String>) {
    let mask_bytes = written_byte_masks();
    for seed in [1u32, 2, 3] {
        let this = build_type(40 + seed);
        let real_entity = real::create_entity(this);
        let port_entity = unsafe { CREATE_ENTITY.hooked()(this as *const u32) } as u32;
        let label = format!("seed={seed}");
        if real_entity == 0 || port_entity == 0 {
            fail(failures, format!("{label}: null entity (real {real_entity:#x}, port {port_entity:#x})"));
            continue;
        }
        for offset in (0..BFENTITY_SIZE).step_by(4) {
            let mask = mask_bytes[offset / 4];
            let (r, p) = (get_from_memory::<u32>(real_entity + offset as u32) & mask, get_from_memory::<u32>(port_entity + offset as u32) & mask);
            if r == p {
                continue;
            }
            let in_heap_range = HEAP_RANGES.iter().any(|&(start, end)| offset >= start && offset < end);
            if !(in_heap_range && is_heap_pointer(r) && is_heap_pointer(p)) {
                fail(failures, format!("{label}: +{offset:#x} real={r:#x} port={p:#x}"));
            }
        }
        for (pole, entity) in [("real", real_entity), ("port", port_entity)] {
            if get_from_memory::<u32>(entity) != VTABLE_BFENTITY {
                fail(failures, format!("{label}: {pole} vtable {:#x}, expected {VTABLE_BFENTITY:#x}", get_from_memory::<u32>(entity)));
            }
            if get_from_memory::<u32>(entity + 0x128) != this {
                fail(failures, format!("{label}: {pole} +0x128 = {:#x}, expected the type {this:#x}", get_from_memory::<u32>(entity + 0x128)));
            }
        }
    }
}

/// `BFENTITYTYPE_ORCHESTRATION_LOAD_DATA`
pub(crate) fn run_bfentitytype_orchestration_load_data_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_ORCHESTRATION_LOAD_DATA";
    let mut failures: Vec<String> = Vec::new();
    run_load_data(&mut failures);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_ORCHESTRATION_UNLOAD_DATA`
pub(crate) fn run_bfentitytype_orchestration_unload_data_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_ORCHESTRATION_UNLOAD_DATA";
    let mut failures: Vec<String> = Vec::new();
    run_unload_data(&mut failures);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_ORCHESTRATION_CREATE`
pub(crate) fn run_bfentitytype_orchestration_create_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_ORCHESTRATION_CREATE";
    let mut failures: Vec<String> = Vec::new();
    run_create(&mut failures);
    finish_test(test_name, failures, failure_log)
}

/// `BFENTITYTYPE_ORCHESTRATION_CREATE_ENTITY`
pub(crate) fn run_bfentitytype_orchestration_create_entity_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_ORCHESTRATION_CREATE_ENTITY";
    let mut failures: Vec<String> = Vec::new();
    run_create_entity(&mut failures);
    finish_test(test_name, failures, failure_log)
}
