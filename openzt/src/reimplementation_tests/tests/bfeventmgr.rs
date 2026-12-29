//! Compares real vanilla `BFEventMgr` against the Rust port (`openzt/src/bfeventmgr.rs`) on standalone `0x2c`-byte
//! blocks. Both poles allocate through vanilla's `PoolAlloc`, so there is no cross-allocator hazard; buffers are leaked.
//! The "real" pole runs the pre-detour bodies through `bfeventmgr::live_support`, the "port" pole goes through the
//! generated addresses, which land in the Rust detours once `bfeventmgr::init_detours()` has run.

use std::io::Write;

use tracing::error;

use openzt_detour::generated::bfeventmgr::{CONSTRUCTOR, GET_EVENTS, INIT, LOAD, POST_EVENT, SAVE, UPDATE};

use crate::bfeventmgr::live_support;
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_rbtree;

const RECORD: u32 = 0x1c;

/// A leaked, zeroed `BFEventMgr` block (`0x2c` bytes, rounded up to 12 words).
fn new_block() -> u32 {
    let block: &'static mut [u32] = Box::leak(vec![0u32; 12].into_boxed_slice());
    block.as_mut_ptr() as u32
}

fn constructed(real: bool) -> u32 {
    let block = new_block();
    if real {
        live_support::constructor(block as *const u32);
    } else {
        unsafe { CONSTRUCTOR.hooked()(block as *const u32) };
    }
    block
}

fn rel(value: u32, base: u32) -> u32 {
    if value >= base && value < base + 0x2c {
        value - base
    } else {
        0xffff_ffff
    }
}

fn vector_bytes(vector: u32) -> Vec<u8> {
    let (begin, end) = (get_from_memory::<u32>(vector), get_from_memory::<u32>(vector + 4));
    (begin..end).map(get_from_memory::<u8>).collect()
}

/// Everything observable about a block: which vector is current, both vectors' records, their capacities, and the
/// listener tree's shape. The stale flag byte at `+0x28` is excluded.
fn state(block: u32) -> Vec<u32> {
    let mut out = vec![rel(get_from_memory(block + 0x18), block), rel(get_from_memory(block + 0x1c), block)];
    for vector in [block, block + 0x0c] {
        let begin = get_from_memory::<u32>(vector);
        out.push((get_from_memory::<u32>(vector + 4) - begin) / RECORD);
        out.push((get_from_memory::<u32>(vector + 8) - begin) / RECORD);
        out.extend(vector_bytes(vector).chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])));
    }
    let head = get_from_memory::<u32>(block + 0x20);
    out.push((get_from_memory::<u32>(head + 8) == head) as u32);
    out.push((get_from_memory::<u32>(head + 0xc) == head) as u32);
    out.push(get_from_memory(block + 0x24));
    out
}

fn compare(label: &str, real: &[u32], port: &[u32], failures: &mut Vec<String>) {
    if real.len() != port.len() {
        failures.push(format!("{label}: state length real {} != port {}", real.len(), port.len()));
        return;
    }
    let diffs: Vec<String> = real.iter().zip(port).enumerate().filter(|(_, (r, p))| r != p).take(4).map(|(at, (r, p))| format!("[{at}] real {r:#x} port {p:#x}")).collect();
    if !diffs.is_empty() {
        failures.push(format!("{label}: differing state words (first 4) {}; head real {:x?} port {:x?}", diffs.join(", "), &real[..4], &port[..4]));
    }
}

/// A `BFEventInfo` block: vtable word then the payload.
fn info(index: u32) -> u32 {
    let block: &'static mut [u32] = Box::leak(vec![0u32; 6].into_boxed_slice());
    let at = block.as_mut_ptr() as u32;
    save_to_memory(at, 0x0063_5568u32);
    save_to_memory(at + 4, index * 3 + 1);
    save_to_memory(at + 8, [0u32, 5, 7, 5, 9][(index % 5) as usize]);
    save_to_memory(at + 0xc, index * 7);
    save_to_memory(at + 0x10, (index * 11) as u16);
    save_to_memory(at + 0x12, 0x2714u16 + (index % 3) as u16);
    save_to_memory(at + 0x14, (index % 4) as u16);
    save_to_memory(at + 0x16, (index % 2) as u8);
    save_to_memory(at + 0x17, (index % 3) as u8);
    at
}

fn out_header() -> u32 {
    Box::leak(vec![0u32; 3].into_boxed_slice()).as_mut_ptr() as u32
}

fn out_bytes(header: u32) -> Vec<u32> {
    vector_bytes(header).chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn fail(test_name: &str, failures: Vec<String>, failure_log: &mut Option<std::fs::File>) -> bool {
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_bfeventmgr_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFEVENTMGR_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

/// `BFEVENTMGR_CONSTRUCT_INIT` - a fresh construction, and `init` over vectors holding records in a small buffer.
pub(crate) fn run_bfeventmgr_construct_init_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFEVENTMGR_CONSTRUCT_INIT";
    let mut failures = Vec::new();

    let (real, port) = (constructed(true), constructed(false));
    compare("construct", &state(real), &state(port), &mut failures);
    for (label, block) in [("real", real), ("port", port)] {
        let cap = (get_from_memory::<u32>(block + 8) - get_from_memory::<u32>(block)) / RECORD;
        if cap != 100 {
            failures.push(format!("{label} construct: vector A capacity {cap}, expected 100"));
        }
    }

    // `init` over a vector whose buffer is smaller than 100 records: records survive, capacity becomes 100.
    for held in [0u32, 1, 3, 5] {
        let (real, port) = (constructed(true), constructed(false));
        for block in [real, port] {
            for vector in [block, block + 0x0c] {
                let small = unsafe { openzt_detour::generated::poolalloc::ALLOCATE.original()(5 * RECORD) } as u32;
                for word in 0..held * 7 {
                    // Each record starts with the two vtables vanilla's copy constructor writes.
                    let value = match word % 7 {
                        0 => 0x0063_556c,
                        1 => 0x0063_5568,
                        _ => 0x100 + word + (vector - block),
                    };
                    save_to_memory(small + word * 4, value);
                }
                save_to_memory(vector, small);
                save_to_memory(vector + 4, small + held * RECORD);
                save_to_memory(vector + 8, small + 5 * RECORD);
            }
        }
        live_support::init(real as *const u32);
        unsafe { INIT.hooked()(port as *const u32) };
        compare(&format!("init holding {held}"), &state(real), &state(port), &mut failures);
        let caps = |block: u32| [get_from_memory::<u32>(block + 8) - get_from_memory::<u32>(block), get_from_memory::<u32>(block + 0x14) - get_from_memory::<u32>(block + 0xc)];
        if caps(real) != [0xaf0, 0xaf0] || caps(port) != [0xaf0, 0xaf0] {
            failures.push(format!("held {held}: capacities real {:x?} port {:x?}, expected 0xaf0", caps(real), caps(port)));
        }
        let counts = |block: u32| [record_count(block), record_count(block + 0xc)];
        if counts(real) != counts(port) || counts(port) != [held, held] {
            failures.push(format!("held {held}: counts real {:?} port {:?}", counts(real), counts(port)));
        }
    }

    fail(test_name, failures, failure_log)
}

fn record_count(vector: u32) -> u32 {
    (get_from_memory::<u32>(vector + 4) - get_from_memory::<u32>(vector)) / RECORD
}

/// Runs the same scripted sequence of posts, `getEvents` reads and `update` ticks on a real and a port block, comparing
/// the whole state after every step. Returns both blocks.
fn run_script(failures: &mut Vec<String>) -> (u32, u32) {
    let (real, port) = (constructed(true), constructed(false));
    let mut next_index = 0u32;
    let mut post = |count: u32, failures: &mut Vec<String>| {
        for _ in 0..count {
            let block = info(next_index);
            next_index += 1;
            live_support::post_event(real as *const u32, block as *const u32);
            unsafe { POST_EVENT.hooked()(port as *const u32, block as *const u32) };
        }
        compare(&format!("after posting up to {next_index}"), &state(real), &state(port), failures);
    };
    let reads = |label: &str, failures: &mut Vec<String>| {
        for (target, kind) in [(5i32, 0i8), (5, 1), (7, 2), (0, 0), (9, 1), (3, 0)] {
            let (real_out, port_out) = (out_header(), out_header());
            live_support::get_events(real as *const u32, real_out as *const std::ffi::c_void, target, kind);
            unsafe { GET_EVENTS.hooked()(port as *const u32, port_out as *const std::ffi::c_void, target, kind) };
            if out_bytes(real_out) != out_bytes(port_out) {
                failures.push(format!("{label}: getEvents(target {target}, kind {kind}) real {} words != port {} words or contents differ", out_bytes(real_out).len(), out_bytes(port_out).len()));
            }
            compare(&format!("{label}: state after getEvents({target},{kind})"), &state(real), &state(port), failures);
        }
    };

    post(10, failures);
    reads("before first update", failures);
    for tick in 0..5 {
        live_support::update(real as *const u32);
        unsafe { UPDATE.hooked()(port as *const u32) };
        compare(&format!("after update {tick}"), &state(real), &state(port), failures);
        reads(&format!("tick {tick}"), failures);
        if tick == 1 {
            // Past 100 records, so the current vector grows.
            post(130, failures);
        }
    }
    (real, port)
}

/// `BFEVENTMGR_POST_UPDATE_GET_EVENTS` - the scripted posts, reads and ticks.
pub(crate) fn run_bfeventmgr_event_flow_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFEVENTMGR_POST_UPDATE_GET_EVENTS";
    let mut failures = Vec::new();
    run_script(&mut failures);
    fail(test_name, failures, failure_log)
}

/// `BFEVENTMGR_SAVE_LOAD` - save bytes identical, load identical (return, state, bytes consumed), version gate, and
/// truncated streams at every record boundary and inside a record.
pub(crate) fn run_bfeventmgr_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFEVENTMGR_SAVE_LOAD";
    let mut failures = Vec::new();
    let dummy_file: u32 = 0;
    let file = &dummy_file as *const u32;
    const VERSION: u32 = 0x100;

    let (source_real, source_port) = run_script(&mut failures);
    io_redirect::begin_capture();
    let real_ok = live_support::save(source_real as *const u32, file as *const i8);
    let real_bytes = io_redirect::end_capture();
    io_redirect::begin_capture();
    let port_ok = unsafe { SAVE.hooked()(source_port as *const u32, file as *const i8) };
    let port_bytes = io_redirect::end_capture();
    if !real_ok || !port_ok {
        failures.push(format!("save returned real={real_ok} port={port_ok}"));
    }
    if real_bytes != port_bytes {
        failures.push(format!("save bytes differ: real {} bytes, port {} bytes", real_bytes.len(), port_bytes.len()));
    }
    if real_bytes.is_empty() {
        failures.push("save wrote nothing".to_string());
    }

    let mut cut_points = vec![real_bytes.len(), 0, 3, 4, 4 + 10, 4 + 0x14 * 3 + 2];
    cut_points.extend([real_bytes.len() - 1, real_bytes.len() - 5, real_bytes.len() / 2]);
    for cut in cut_points {
        let stream = real_bytes[..cut.min(real_bytes.len())].to_vec();
        let (real, port) = (constructed(true), constructed(false));
        // A pre-existing record in each block must be dropped by `load`.
        for block in [real, port] {
            live_support::post_event(block as *const u32, info(99) as *const u32);
        }
        io_redirect::begin_replay(stream.clone());
        let real_ret = live_support::load(real as *const u32, file, VERSION);
        let real_pos = io_redirect::replay_position();
        io_redirect::end_replay();
        io_redirect::begin_replay(stream);
        let port_ret = unsafe { LOAD.hooked()(port as *const u32, file, VERSION) };
        let port_pos = io_redirect::replay_position();
        io_redirect::end_replay();
        if real_ret != port_ret || real_pos != port_pos {
            failures.push(format!("cut {cut}: load real=({real_ret}, pos {real_pos}) port=({port_ret}, pos {port_pos})"));
        }
        if cut == real_bytes.len() && !(real_ret && port_ret) {
            failures.push("full stream did not load".to_string());
        }
        compare(&format!("load cut {cut}"), &state(real), &state(port), &mut failures);
    }

    // Round trip: the loaded port block matches the saved one.
    let (loaded_real, loaded_port) = (constructed(true), constructed(false));
    io_redirect::begin_replay(real_bytes.clone());
    live_support::load(loaded_real as *const u32, file, VERSION);
    io_redirect::end_replay();
    io_redirect::begin_replay(real_bytes.clone());
    unsafe { LOAD.hooked()(loaded_port as *const u32, file, VERSION) };
    io_redirect::end_replay();
    compare("round trip real vs port", &state(loaded_real), &state(loaded_port), &mut failures);
    let relative = |block: u32| [rel(get_from_memory(block + 0x18), block), rel(get_from_memory(block + 0x1c), block)];
    if relative(loaded_port) != relative(source_port) {
        failures.push(format!("round trip: current/next {:x?} != saved {:x?}", relative(loaded_port), relative(source_port)));
    }

    // `load` reads the records whose code the set at `+0x20` holds, and drops them.
    let (real, port) = (constructed(true), constructed(false));
    for block in [real, port] {
        for code in [0x2714u16, 0x2716] {
            vanilla_rbtree::rb_u16_map_find_or_insert_with(block + 0x20, code, 0x14, |_| {});
        }
    }
    io_redirect::begin_replay(real_bytes.clone());
    let real_ret = live_support::load(real as *const u32, file, VERSION);
    let real_pos = io_redirect::replay_position();
    io_redirect::end_replay();
    io_redirect::begin_replay(real_bytes.clone());
    let port_ret = unsafe { LOAD.hooked()(port as *const u32, file, VERSION) };
    let port_pos = io_redirect::replay_position();
    io_redirect::end_replay();
    if real_ret != port_ret || real_pos != port_pos {
        failures.push(format!("filtered load: real=({real_ret}, pos {real_pos}) port=({port_ret}, pos {port_pos})"));
    }
    compare("filtered load", &state(real), &state(port), &mut failures);
    let kept = record_count(real) + record_count(real + 0x0c);
    let saved = record_count(source_real) + record_count(source_real + 0x0c);
    if kept == 0 || kept >= saved {
        failures.push(format!("filtered load: vanilla kept {kept} of {saved} records, so the filter was not exercised"));
    }

    // Version gate: nothing is read and nothing changes.
    let (real, port) = (constructed(true), constructed(false));
    let before = state(real);
    io_redirect::begin_replay(real_bytes.clone());
    let real_old = live_support::load(real as *const u32, file, 0x60);
    let real_pos = io_redirect::replay_position();
    io_redirect::end_replay();
    io_redirect::begin_replay(real_bytes);
    let port_old = unsafe { LOAD.hooked()(port as *const u32, file, 0x60) };
    let port_pos = io_redirect::replay_position();
    io_redirect::end_replay();
    if !real_old || !port_old || real_pos != 0 || port_pos != 0 {
        failures.push(format!("version 0x60: real=({real_old}, {real_pos}) port=({port_old}, {port_pos}), expected (true, 0)"));
    }
    compare("version gate", &before, &state(port), &mut failures);

    fail(test_name, failures, failure_log)
}
