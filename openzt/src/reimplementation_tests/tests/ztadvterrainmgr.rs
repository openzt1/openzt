//! Exercises the reimplemented `ZTAdvTerrainMgr` (production file `openzt/src/ztadvterrainmgr.rs`)
//! against the live singleton. See each test's doc comment for why these deliberately do *not*
//! also diff against the real `START`/`UPDATE.original()`.

use openzt_detour::{generated::ztadvterrainmgr::SET_AUX_IMAGE, FunctionDef};
use proptest::prelude::*;
use std::ffi::c_void;
use std::io::Write;
use tracing::{error, info};

use crate::globals::globals;
use crate::reimplementation_tests::NoopFailurePersistence;
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::std_vectors;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_pool;
use crate::ztadvterrainmgr::live_support;

const VECTOR_ERASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef::new(0x004a_ee25);
const VECTOR_PUSH_BACK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef::new(0x004a_f7af);

const PIECE_SIZE: u32 = 0xc;
const IMAGE_WORDS: usize = 12;
const TILE_HEIGHT: u32 = 0x3c;
const TILE_SHAPE: u32 = 0x81;
const TILE_SIDE_KINDS: u32 = 0x82;
const MAP_ROTATION: u32 = 0x10;
const MAX_FAILURES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

const POLES: [Pole; 3] = [Pole::Vanilla, Pole::Port, Pole::Hooked];

/// A standalone `BFTerrainImage`: an empty piece vector followed by poisoned fields.
struct Image(u32);

impl Image {
    fn new() -> Self {
        let address = vanilla_pool::allocate_small(IMAGE_WORDS as u32 * 4);
        let mut words = [0xcdcd_cdcd_u32; IMAGE_WORDS];
        words[..3].fill(0);
        save_to_memory(address, words);
        Image(address)
    }

    fn address(&self) -> u32 {
        self.0
    }

    fn free(self) {
        self.release();
        vanilla_pool::free(self.0, IMAGE_WORDS as u32 * 4);
    }

    /// The pieces, the capacity in pieces and every field behind the vector.
    fn snapshot(&self) -> (Vec<[u32; 3]>, u32, Vec<u32>) {
        let [begin, end, capacity] = get_from_memory::<[u32; 3]>(self.address());
        let pieces = (begin..end).step_by(PIECE_SIZE as usize).map(get_from_memory).collect();
        let fields = (3..IMAGE_WORDS as u32).map(|word| get_from_memory(self.address() + word * 4)).collect();
        (pieces, (capacity - begin) / PIECE_SIZE, fields)
    }

    fn release(&self) {
        std_vectors::free_buffer(self.address(), PIECE_SIZE);
        save_to_memory(self.address(), [0u32; 3]);
    }
}

fn set_aux_image(pole: Pole, image: u32, map: u32, tile: u32) {
    let manager = globals().ztadvterrainmgr_ptr() as *const u32;
    let (image_ptr, map_ptr, tile_ptr) = (image as *const u32, map as *const i8, tile as *const c_void);
    match pole {
        Pole::Vanilla => unsafe { SET_AUX_IMAGE.vanilla()(manager, image_ptr, map_ptr, tile_ptr) },
        Pole::Port => globals().ztadvterrainmgr().set_aux_image(image, map, tile),
        Pole::Hooked => unsafe { SET_AUX_IMAGE.hooked()(manager, image_ptr, map_ptr, tile_ptr) },
    }
}

#[derive(Default)]
struct Coverage {
    cases: usize,
    pieces: [usize; 2],
    irregular: [usize; 2],
    most_pieces: usize,
}

fn compare_aux_image(failures: &mut Vec<String>, coverage: &mut Coverage, images: &[Image; 3], map: u32, tile: u32, label: &dyn Fn() -> String) {
    for (pole, image) in POLES.into_iter().zip(images) {
        set_aux_image(pole, image.address(), map, tile);
    }
    let [vanilla, port, hooked] = [images[0].snapshot(), images[1].snapshot(), images[2].snapshot()];
    coverage.cases += 1;
    coverage.most_pieces = coverage.most_pieces.max(vanilla.0.len());
    for (side, y) in [0x10u32, 0x30].into_iter().enumerate() {
        coverage.pieces[side] += vanilla.0.iter().filter(|piece| piece[1] == y).count();
        coverage.irregular[side] += usize::from(get_from_memory::<[u8; 2]>(images[0].address() + 0x2c)[side] != 0);
    }
    if (vanilla != port || vanilla != hooked) && failures.len() < MAX_FAILURES {
        failures.push(format!("{}: vanilla={vanilla:x?} port={port:x?} hooked={hooked:x?}", label()));
    }
}

fn xorshift(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

/// Compares `setAuxImage` on every live tile, then on tiles whose heights, shapes, side kinds and view rotation are
/// randomised for the call and put back afterwards.
pub(crate) fn run_ztadvterrainmgr_set_aux_image_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTADVTERRAINMGR_SET_AUX_IMAGE_LIVE";
    let mut failures = Vec::new();
    if globals().ztadvterrainmgr_ptr().is_null() || globals().ztworldmgr_ptr().is_null() {
        return finish_test(test_name, vec!["no terrain or world manager".to_string()], failure_log);
    }
    let world = globals().ztworldmgr();
    let map = globals().ztworldmgr_ptr() as u32 + 8;
    let (width, height) = (world.map_x_size, world.map_y_size);
    let images = [Image::new(), Image::new(), Image::new()];
    let mut coverage = Coverage::default();

    for y in 0..height {
        for x in 0..width {
            compare_aux_image(&mut failures, &mut coverage, &images, map, world.get_tile_ptr(x, y), &|| format!("live tile ({x}, {y})"));
        }
    }
    let live_cases = coverage.cases;

    let rotation: u32 = get_from_memory(map + MAP_ROTATION);
    let mut state = 0x9e37_79b9u32;
    for case in 0..6000u32 {
        // Every eighth case starts from empty vectors, so that growth from nothing is compared too.
        if case % 8 == 0 {
            images.iter().for_each(Image::release);
        }
        // Every fourth tile is on the map edge, where a side can have no neighbour.
        let mut x = xorshift(&mut state) % width;
        let y = xorshift(&mut state) % height;
        if case % 4 == 0 {
            x = if case % 8 == 0 { 0 } else { width - 1 };
        }
        let block: Vec<u32> = (y.saturating_sub(1)..=(y + 1).min(height - 1))
            .flat_map(|ty| (x.saturating_sub(1)..=(x + 1).min(width - 1)).map(move |tx| (tx, ty)))
            .map(|(tx, ty)| world.get_tile_ptr(tx, ty))
            .collect();
        let saved: Vec<(i32, [u8; 2])> = block.iter().map(|&tile| (get_from_memory(tile + TILE_HEIGHT), get_from_memory(tile + TILE_SHAPE))).collect();
        for &tile in &block {
            save_to_memory(tile + TILE_HEIGHT, (xorshift(&mut state) % 9) as i32 - 4);
            save_to_memory(tile + TILE_SHAPE, xorshift(&mut state) as u8);
        }
        let tile = world.get_tile_ptr(x, y);
        let kinds = xorshift(&mut state) as u8 | if case % 2 == 0 { 0xaa } else { 0 };
        save_to_memory(tile + TILE_SIDE_KINDS, kinds);
        let turned = xorshift(&mut state) % 8;
        save_to_memory(map + MAP_ROTATION, turned);

        compare_aux_image(&mut failures, &mut coverage, &images, map, tile, &|| format!("random case {case} at ({x}, {y}), rotation {turned}"));

        save_to_memory(map + MAP_ROTATION, rotation);
        for (&tile, (height, bytes)) in block.iter().zip(saved) {
            save_to_memory(tile + TILE_HEIGHT, height);
            save_to_memory(tile + TILE_SHAPE, bytes);
        }
    }
    images.into_iter().for_each(Image::free);

    info!(
        "{test_name}: {live_cases} live tiles, {} cases, pieces per side {:?}, irregular sides {:?}, most pieces {}",
        coverage.cases, coverage.pieces, coverage.irregular, coverage.most_pieces
    );
    if live_cases == 0 || coverage.pieces.contains(&0) || coverage.irregular.contains(&0) || coverage.most_pieces < 9 {
        failures.push(format!(
            "too little covered: {live_cases} live tiles, pieces {:?}, irregular {:?}, most pieces {}",
            coverage.pieces, coverage.irregular, coverage.most_pieces
        ));
    }
    finish_test(test_name, failures, failure_log)
}

/// Compares the piece vector's `push_back` and `erase` over growing vectors and every kind of range, including ones
/// `setAuxImage` never asks for.
pub(crate) fn run_ztadvterrainmgr_piece_vector_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTADVTERRAINMGR_PIECE_VECTOR";
    let mut failures = Vec::new();
    let [vanilla, port] = [Image::new(), Image::new()];
    let mut state = 0x85eb_ca6bu32;
    let mut cases = 0;
    for case in 0..2000 {
        let [begin, end, _] = get_from_memory::<[u32; 3]>(port.address());
        let size = (end - begin) / PIECE_SIZE;
        let step = if size > 0 && (size >= 40 || xorshift(&mut state) % 4 == 0) {
            let first = xorshift(&mut state) % (size + 1);
            let last = first + xorshift(&mut state) % (size - first + 1);
            let vanilla_begin: u32 = get_from_memory(vanilla.address());
            let (vanilla_first, vanilla_last) = (vanilla_begin + first * PIECE_SIZE, vanilla_begin + last * PIECE_SIZE);
            let returned = unsafe { VECTOR_ERASE.vanilla()(vanilla.address() as *const u32, vanilla_first, vanilla_last) };
            let ported = std_vectors::int3_erase(port.address(), begin + first * PIECE_SIZE, begin + last * PIECE_SIZE);
            if returned != vanilla_first || ported != begin + first * PIECE_SIZE {
                failures.push(format!("case {case}: erase returned {returned:#x} and {ported:#x}"));
            }
            format!("erase {first}..{last} of {size}")
        } else {
            let piece = [xorshift(&mut state), xorshift(&mut state), xorshift(&mut state)];
            unsafe { VECTOR_PUSH_BACK.vanilla()(vanilla.address() as *const u32, piece.as_ptr()) };
            std_vectors::int3_push_back(port.address(), piece.as_ptr() as u32);
            format!("push_back onto {size}")
        };
        cases += 1;
        if vanilla.snapshot() != port.snapshot() {
            failures.push(format!("case {case} ({step}): vanilla={:x?} port={:x?}", vanilla.snapshot(), port.snapshot()));
            break;
        }
        if case % 250 == 249 {
            vanilla.release();
            port.release();
        }
    }
    vanilla.free();
    port.free();
    if cases == 0 {
        failures.push("ran no cases".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztadvterrainmgr_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTADVTERRAINMGR_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let disabled: Vec<&'static str> = status.iter().filter(|(_, enabled)| !enabled).map(|&(name, _)| name).collect();
    let failures = if status.is_empty() || !disabled.is_empty() { vec![format!("detours not enabled: {disabled:?}")] } else { Vec::new() };
    finish_test(test_name, failures, failure_log)
}

/// ZTADVTERRAINMGR_START: sanity-checks the reimplemented `ZTAdvTerrainMgr::start()` against a real,
/// live singleton. Deliberately does **not** also invoke the real `START.original()` for comparison,
/// unlike the usual real-vs-reimplemented pattern: both bodies call through to the real
/// `start2D`/`startD3D`/`loadTextures`/`setupRender` D3D bring-up functions, which aren't re-entrant -
/// running them twice in one test would risk live device/texture corruption for no comparison value
/// (the short-circuit call sequence is simple enough to verify by review). Instead this runs the
/// reimplementation once and checks the result is plausible (succeeds, and leaves `state == 2` per
/// `ZTAdvTerrainMgr_start.c`).
pub(crate) fn run_ztadvterrainmgr_start_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTADVTERRAINMGR_START";
    let mgr_ptr = globals().ztadvterrainmgr_ptr();
    if mgr_ptr.is_null() {
        write_success_line(failure_log, &format!("{} (skipped: ZTAdvTerrainMgr not initialized)", test_name));
        return false;
    }
    let mgr = unsafe { &mut *mgr_ptr };
    let before_state = mgr.state();

    let result = mgr.start();
    let after_state = mgr.state();

    // Restore the pre-test state regardless of outcome - `start()` is meant to run once at bring-up,
    // not repeatedly under test.
    mgr.set_state(before_state);

    if result && after_state == 2 {
        write_success_line(failure_log, test_name);
        false
    } else {
        error!("{}: expected success with state==2, got success={} state={}", test_name, result, after_state);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: success={} state={}\n", test_name, result, after_state).as_bytes());
        }
        true
    }
}

/// ZTADVTERRAINMGR_UPDATE: exercises the reimplemented `ZTAdvTerrainMgr::update()` against the live
/// singleton's real world/queue state, for `delta_ticks` in `0..0x1000` crossed with every branch of
/// `compute_update_state`'s `state` switch. Deliberately does **not** also call the real
/// `UPDATE.original()`: the only shared, meaningfully mutable state is the live pending-tile queue
/// (`+0x1d8`), and running both back-to-back could pop/free the same vanilla-owned node twice - see
/// `ztadvterrainmgr.rs`'s module doc comment on the cross-allocator hazard. The live queue is
/// populated only by other, un-reimplemented vanilla code and may well be empty during this test -
/// that's an expected, non-failing case; when non-empty, this still safely exercises the real
/// pop-front/recycle path against genuine vanilla-allocated nodes. The assertion is narrow but real:
/// `update()` never mutates `state` (it's read-only in `ZTAdvTerrainMgr_update.c`), so forcing each
/// branch and checking it comes back unchanged catches any accidental write.
pub(crate) fn run_ztadvterrainmgr_update_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTADVTERRAINMGR_UPDATE";
    let mgr_ptr = globals().ztadvterrainmgr_ptr();
    if mgr_ptr.is_null() {
        write_success_line(failure_log, &format!("{} (skipped: ZTAdvTerrainMgr not initialized)", test_name));
        return false;
    }
    let original_state = unsafe { &*mgr_ptr }.state();

    let runner_config = ProptestConfig { failure_persistence: Some(Box::new(NoopFailurePersistence)), ..ProptestConfig::default() };
    let mut runner = proptest::test_runner::TestRunner::new(runner_config);
    let mut fail_flag = false;
    let state_strategy = prop_oneof![Just(0i32), Just(1i32), Just(2i32), Just(3i32), Just(4i32), Just(-1i32), Just(5i32)];
    match runner.run(&(state_strategy, 0u32..0x1000u32), |(state, delta_ticks)| {
        let mgr = unsafe { &mut *mgr_ptr };
        mgr.set_state(state);
        mgr.update(delta_ticks);
        let after_state = mgr.state();
        mgr.set_state(original_state);
        prop_assert_eq!(after_state, state, "update() must not mutate state (forced state={}, delta_ticks={})", state, delta_ticks);
        Ok(())
    }) {
        Ok(_) => {
            info!("Proptest passed for {}", test_name);
            write_success_line(failure_log, test_name);
        }
        Err(e) => {
            error!("Proptest failed: {:?}", e);
            if let Some(log_file) = failure_log {
                let _ = log_file.write_all(format!("Test Failed {}: {:?}\n", test_name, e).as_bytes());
            }
            fail_flag = true;
        }
    }

    // Restore regardless of outcome.
    unsafe { &mut *mgr_ptr }.set_state(original_state);
    fail_flag
}
