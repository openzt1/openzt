//! Compares selecting and resizing the map (`openzt/src/bfmap/sizing.rs`) against vanilla, with the three poles of
//! `map_writers`. The vanilla pole runs with those detours and the tile writers' off, so vanilla's own calls reach
//! vanilla. The 3D sorter's `setMap` is recorded on every pole instead of run.
//!
//! - `MAP_SIZING_FIXTURE`: the stand-in world of `map_elevation`; resizing that replaces the tile array runs on arrays
//!   allocated as vanilla's are.
//! - `MAP_SIZING_LIVE`: the live map. Its size is never changed, and everything a pole writes is put back.

use openzt_detour::generated::{
    bfmap::{COMPUTE_TILES, SET_MAP_DIMENSIONS, SET_SELECTION, VALIDATE_TILES},
    bfworldmgr::SET_MAP_DIMENSIONS as BFWORLDMGR_SET_MAP_DIMENSIONS,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};

use super::map_elevation::{take_calls, LiveMap, Rng, Tiles, World, HEIGHT, WIDTH};
use super::map_persistence::tile_state;
use super::map_writers::{check, freelist_change, stock_freelist_with, Checks, Pole, TERRAIN_NODE_SIZE, TILE_WORDS};
use crate::bfentity::geometry::world_map;
use crate::bfmap::{self, sizing};
use crate::bftile;
use crate::detour_toggles;
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::{alloc_poison, sorter_recorder};
use crate::std_vectors;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};
use crate::vanilla_rbtree::rb_map_insert_words;

const NEEDS_ORDER_RECALCULATE_RVA: u32 = 0x0023_ae34;
const TILE_SIZE: u32 = 0x8c;
const IMAGE_LAYERS: u32 = 0x50;
/// The words of the map object: the selection `vector`, the size, the tile array, the two record trees and the costs.
const HEADER_WORDS: usize = 0x60 / 4;
/// The header words that hold an address which differs from one pole to the next: the tiles and the record trees' heads.
const HEADER_POINTERS: [usize; 3] = [0x38 / 4, 0x3c / 4, 0x4c / 4];

/// The `bftile` detours that vanilla's bodies compared here reach.
const TILE_CALLEES: [&str; 6] = ["CONSTRUCTOR", "CLEAR", "REMOVE_ALL_EDGES", "REMOVE_EDGE", "SET_TERRAIN_TYPE", "VALIDATE_POSITIONS"];

/// Runs vanilla code with the sizing, `BFWorldMgr::setMapDimensions` and tile writer detours off.
fn real<R>(body: impl FnOnce() -> R) -> R {
    let select = |module: &str, name: &str| {
        module.contains("bfmap::sizing")
            || (module.contains("bftile") && TILE_CALLEES.contains(&name))
            || (module.contains("persistence_and_types") && name == "BFWORLDMGR_SET_MAP_DIMENSIONS")
    };
    assert_eq!(detour_toggles::set_enabled_count(false, select), TILE_CALLEES.len() + 5, "sizing detours missing from the toggles");
    let answer = body();
    detour_toggles::set_enabled_count(true, select);
    answer
}

#[derive(Clone, Copy, Debug)]
enum Pass {
    Validate,
    Compute,
    Resize { width: i32, height: i32, compute: bool },
}

fn run_pass(pole: Pole, map: u32, pass: Pass) {
    let this = map as *const u32;
    match (pole, pass) {
        (Pole::Port, Pass::Validate) => sizing::validate_tiles(map),
        (Pole::Vanilla, Pass::Validate) => real(|| unsafe { VALIDATE_TILES.vanilla()(this) }),
        (Pole::Hooked, Pass::Validate) => unsafe { VALIDATE_TILES.hooked()(this) },
        (Pole::Port, Pass::Compute) => sizing::compute_tiles(map),
        (Pole::Vanilla, Pass::Compute) => real(|| unsafe { COMPUTE_TILES.vanilla()(this) }),
        (Pole::Hooked, Pass::Compute) => unsafe { COMPUTE_TILES.hooked()(this) },
        (Pole::Port, Pass::Resize { width, height, compute }) => sizing::set_map_dimensions(map, width, height, compute),
        (Pole::Vanilla, Pass::Resize { width, height, compute }) => real(|| unsafe { SET_MAP_DIMENSIONS.vanilla()(this, width, height, i8::from(compute)) }),
        (Pole::Hooked, Pass::Resize { width, height, compute }) => unsafe { SET_MAP_DIMENSIONS.hooked()(this, width, height, i8::from(compute)) },
    }
}

/// Runs `pass`, answering the sorter's calls it made.
fn recorded_pass(pole: Pole, map: u32, pass: Pass) -> Vec<(u32, u32)> {
    sorter_recorder::begin_capture();
    run_pass(pole, map, pass);
    sorter_recorder::end_capture()
}

fn select(pole: Pole, map: u32, x: i32, y: i32, size: i32) {
    let this = map as *const u32;
    match pole {
        Pole::Port => sizing::set_selection(map, x, y, size),
        Pole::Vanilla => unsafe { SET_SELECTION.vanilla()(this, x, y, size as u32) },
        Pole::Hooked => unsafe { SET_SELECTION.hooked()(this, x, y, size as u32) },
    }
}

fn order_flag() -> u32 {
    get_module_base("zoo.exe") as u32 + NEEDS_ORDER_RECALCULATE_RVA
}

fn header(map: u32) -> [u32; HEADER_WORDS] {
    let mut words: [u32; HEADER_WORDS] = get_from_memory(map);
    HEADER_POINTERS.iter().for_each(|&index| words[index] = 0);
    words
}

/// Selects from `map`'s current state on every pole, putting it back after each.
fn check_selection(checks: &mut Checks, map: u32, x: i32, y: i32, size: i32) {
    let before: [u32; HEADER_WORDS] = get_from_memory(map);
    let flag: u8 = get_from_memory(order_flag());
    check!(checks, format!("setSelection({x}, {y}, {size})"), |pole| {
        save_to_memory(order_flag(), 0u8);
        select(pole, map, x, y, size);
        let result = (header(map), get_from_memory::<u8>(order_flag()));
        save_to_memory(map, before);
        result
    });
    save_to_memory(order_flag(), flag);
}

fn selections(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    save_to_memory(map, [0x1111u32, 0x2222]);
    save_to_memory(map + 0x1c, [9u32; 4]);
    for (width, height) in [(WIDTH, HEIGHT), (1, 1), (0, 0), (-1, 3), (75, 125)] {
        world.set(0x2c, width);
        world.set(0x30, height);
        for size in [i32::MIN, -1, 0, 1, 2, 3, 4, 5, 8, 13, 300, i32::MAX - 1, i32::MAX] {
            for x in [i32::MIN, -1, 0, 1, width / 2, width - 2, width - 1, width, i32::MAX] {
                for y in [-1, 0, height / 2, height - 1, height] {
                    check_selection(checks, map, x, y, size);
                }
            }
        }
    }
}

/// Random `+0x84` and `+0x85` bytes on every tile, which [`World::randomize`] leaves mostly clear.
fn scramble(world: &World, rng: &mut Rng) {
    for tile in world.tile_list() {
        save_to_memory(tile + 0x84, rng.below(256) as u8);
        save_to_memory(tile + 0x85, rng.below(256) as u8);
    }
}

fn tile_passes(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let mut rng = Rng(0x7a55);
    let mut revalidated = 0usize;
    for case in 0..200 {
        world.randomize(&mut rng, false);
        scramble(&world, &mut rng);
        // Now and then a size that covers part of the array, or none of it.
        let (width, height) = [(WIDTH, HEIGHT), (WIDTH, HEIGHT), (3, 4), (0, HEIGHT), (-2, -3), (-1, HEIGHT)][case % 6];
        world.set(0x2c, width);
        world.set(0x30, height);
        let before = world.snapshot();
        for pass in [Pass::Validate, Pass::Compute] {
            check!(checks, format!("{pass:?}(case {case}, {width} by {height})"), |pole| {
                world.restore(&before);
                take_calls();
                let sorted = recorded_pass(pole, map, pass);
                let calls = take_calls();
                revalidated += calls.len();
                (sorted, calls, world.snapshot())
            });
        }
    }
    if revalidated < 1_000 {
        checks.failures.push(format!("the tile passes revalidated only {revalidated} entities"));
    }
}

/// A terrain record or two in each of the map's trees.
fn seed_records(world: &World) {
    world.new_records();
    for key in [1u32, 0x2_0003, 7] {
        rb_map_insert_words(world.map() + 0x3c, key, &[key; 6]);
        rb_map_insert_words(world.map() + 0x4c, key, &[key; 6]);
    }
}

/// Resizes that keep the number of tiles, and so the array.
fn relayouts(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let mut rng = Rng(0x1a70);
    let start: [u32; HEADER_WORDS] = get_from_memory(map);
    let shapes = [(WIDTH, HEIGHT), (HEIGHT, WIDTH), (10, 3), (30, 1), (1, 30), (-6, -5), (15, 2)];
    let mut revalidated = 0usize;
    for case in 0..140 {
        world.randomize(&mut rng, false);
        scramble(&world, &mut rng);
        let (width, height) = shapes[case % shapes.len()];
        let pass = Pass::Resize { width, height, compute: case % 2 == 0 };
        let before = world.snapshot();
        check!(checks, format!("{pass:?}(case {case})"), |pole| {
            save_to_memory(map, start);
            save_to_memory(map + 0x1c, [2u32, 1, 4, 3]);
            save_to_memory(map + 0x58, 99.5f32);
            world.restore(&before);
            seed_records(&world);
            save_to_memory(order_flag(), 0u8);
            take_calls();
            let mut sorted = Vec::new();
            let change = freelist_change(|| sorted = recorded_pass(pole, map, pass));
            let calls = take_calls();
            revalidated += calls.len();
            let result = (sorted, calls, header(map), get_from_memory::<u8>(order_flag()), world.snapshot(), world.records(), change);
            world.free_records();
            result
        });
    }
    save_to_memory(map, start);
    if revalidated < 100 {
        checks.failures.push(format!("relaying the tiles out revalidated only {revalidated} entities"));
    }
}

/// An array of `count` tiles allocated as vanilla's is, filled from `contents`, every third tile with image layers.
fn heap_tiles(contents: &Tiles, count: i32) -> u32 {
    let block = unsafe { OPERATOR_NEW.hooked()(count as u32 * TILE_SIZE + 4) } as u32;
    save_to_memory(block, count);
    let array = block + 4;
    for index in 0..count as u32 {
        let tile = array + index * TILE_SIZE;
        bftile::construct(tile);
        let (words, units) = &contents[index as usize % contents.len()];
        for (word, &value) in (1..TILE_WORDS as u32).zip(words) {
            if !(IMAGE_LAYERS / 4..IMAGE_LAYERS / 4 + 3).contains(&word) {
                save_to_memory(tile + word * 4, value);
            }
        }
        units.iter().for_each(|&unit| vanilla_list::push_back(get_from_memory(tile), unit));
        if index % 3 == 0 {
            // Small buffers come from the pool, the largest from `operator new`.
            let bytes = [1, 2, 4, 12][index as usize / 3 % 4] * 0xc;
            let layers = std_vectors::allocate(bytes);
            save_to_memory(tile + IMAGE_LAYERS, [layers, layers + bytes, layers + bytes]);
        }
    }
    array
}

/// [`tile_state`], with the image layers' addresses, which differ from one array to the next, as offsets from their start.
fn array_tile_state(tile: u32) -> (Vec<u32>, Vec<u32>, [bool; 2]) {
    let mut state = tile_state(tile);
    let layers = &mut state.0[IMAGE_LAYERS as usize / 4 - 1..][..3];
    let begin = layers[0];
    layers.iter_mut().for_each(|word| *word = word.wrapping_sub(begin));
    state
}

/// The count and every tile of the map's array, or `None` for no array.
fn array_state(map: u32) -> Option<(i32, Vec<(Vec<u32>, Vec<u32>, [bool; 2])>)> {
    let array: u32 = get_from_memory(map + 0x38);
    (array != 0).then(|| {
        let count: i32 = get_from_memory(array - 4);
        (count, (0..count.max(0) as u32).map(|index| array_tile_state(array + index * TILE_SIZE)).collect())
    })
}

fn free_array(map: u32) {
    let array: u32 = get_from_memory(map + 0x38);
    if array == 0 {
        return;
    }
    let count: i32 = get_from_memory(array - 4);
    (0..count.max(0) as u32).for_each(|index| bftile::destroy(array + index * TILE_SIZE));
    unsafe { OPERATOR_DELETE.original()(array - 4) };
    save_to_memory(map + 0x38, 0u32);
}

/// Resizes that change the number of tiles, and so replace the array. `operator_new` is poisoned, so the words the tile
/// constructor leaves alone match between the poles.
fn replacements(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let mut rng = Rng(0xa110);
    let start: [u32; HEADER_WORDS] = get_from_memory(map);
    stock_freelist_with(WORD_NODE_SIZE, 512);
    stock_freelist_with(TERRAIN_NODE_SIZE, 64);
    // The old size and whether it has an array.
    let olds = [(WIDTH, HEIGHT, true), (4, 3, true), (1, 1, true), (0, 0, true), (0, 0, false), (7, 7, true)];
    let news = [(5, 5), (3, 4), (0, 0), (7, 7), (1, 1), (0, 5), (12, 12), (WIDTH, HEIGHT)];
    alloc_poison::set_poison(true);
    let mut replaced = 0usize;
    for (case, (old, new)) in olds.iter().flat_map(|&old| news.iter().map(move |&new| (old, new))).enumerate() {
        let (old_width, old_height, has_array) = old;
        world.randomize(&mut rng, false);
        scramble(&world, &mut rng);
        let contents = world.snapshot();
        let (width, height) = new;
        let pass = Pass::Resize { width, height, compute: case % 2 == 0 };
        replaced += usize::from(width * height != old_width * old_height);
        check!(checks, format!("{pass:?}(case {case}, from {old_width} by {old_height}, array {has_array})"), |pole| {
            save_to_memory(map, start);
            save_to_memory(map + 0x2c, [old_width, old_height]);
            let array = if has_array { heap_tiles(&contents, old_width * old_height) } else { 0 };
            save_to_memory(map + 0x38, array);
            seed_records(&world);
            save_to_memory(order_flag(), 0u8);
            take_calls();
            let mut sorted = Vec::new();
            let change = freelist_change(|| sorted = recorded_pass(pole, map, pass));
            let result = (sorted, take_calls(), header(map), get_from_memory::<u8>(order_flag()), array_state(map), world.records(), change);
            free_array(map);
            world.free_records();
            result
        });
    }
    alloc_poison::set_poison(false);
    save_to_memory(map, start);
    if replaced < 30 {
        checks.failures.push(format!("only {replaced} resizes replaced the tile array"));
    }
}

/// `BFWorldMgr::setMapDimensions` (`0x004c85c0`): forwards to the embedded `BFMap` at `+0x8`.
fn world_set_map_dimensions(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let world_ptr = map - 8;
    let mut rng = Rng(0x4c85);
    let start: [u32; HEADER_WORDS] = get_from_memory(map);
    for (case, &(width, height, compute)) in [(WIDTH, HEIGHT, false), (WIDTH, HEIGHT, true), (HEIGHT, WIDTH, false), (10, 3, true)].iter().enumerate() {
        world.randomize(&mut rng, false);
        scramble(&world, &mut rng);
        let before = world.snapshot();
        check!(checks, format!("BFWorldMgr::setMapDimensions(case {case}, {width}x{height}, compute={compute})"), |pole| {
            save_to_memory(map, start);
            world.restore(&before);
            seed_records(&world);
            save_to_memory(order_flag(), 0u8);
            take_calls();
            let mut sorted = Vec::new();
            let change = freelist_change(|| {
                sorter_recorder::begin_capture();
                match pole {
                    Pole::Port => crate::ztworld::mgr::persistence_and_types::bfworldmgr_set_map_dimensions(world_ptr, width, height, compute),
                    Pole::Vanilla => real(|| unsafe { BFWORLDMGR_SET_MAP_DIMENSIONS.vanilla()(world_ptr as *const u32, width, height, i8::from(compute)) }),
                    Pole::Hooked => unsafe { BFWORLDMGR_SET_MAP_DIMENSIONS.hooked()(world_ptr as *const u32, width, height, i8::from(compute)) },
                }
                sorted = sorter_recorder::end_capture();
            });
            let result = (sorted, take_calls(), header(map), get_from_memory::<u8>(order_flag()), world.snapshot(), world.records(), change);
            world.free_records();
            result
        });
    }
    save_to_memory(map, start);
}

pub(crate) fn run_map_sizing_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    let flag: u8 = get_from_memory(order_flag());
    selections(&mut checks);
    tile_passes(&mut checks);
    relayouts(&mut checks);
    replacements(&mut checks);
    world_set_map_dimensions(&mut checks);
    save_to_memory(order_flag(), flag);
    finish_test(&format!("MAP_SIZING_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

pub(crate) fn run_map_sizing_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_SIZING_LIVE";
    let mut checks = Checks::default();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), checks.failures, failure_log);
    };
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
    let tiles: Vec<u32> = (0..height).flat_map(|y| (0..width).map(move |x| bfmap::get_tile_at(map, x, y))).filter(|&tile| tile != 0).collect();
    if tiles.is_empty() {
        checks.failures.push("the live map has no tiles".to_string());
        return finish_test(test_name, checks.failures, failure_log);
    }

    for size in [0, 1, 2, 3, 4, 9] {
        for x in [-1, 0, 1, width / 2, width - 1, width] {
            for y in [0, height / 2, height - 1] {
                check_selection(&mut checks, map, x, y, size);
            }
        }
    }

    let count = tiles.len();
    let live = LiveMap::save(map, tiles);
    let same = |compute| Pass::Resize { width, height, compute };
    for pass in [Pass::Validate, Pass::Compute, same(false), same(true)] {
        check!(checks, format!("{pass:?}(live map)"), |pole| {
            live.put_back();
            live.tiles.iter().step_by(3).for_each(|&tile| save_to_memory(tile + 0x84, 1u8));
            let sorted = recorded_pass(pole, map, pass);
            (sorted, header(map), get_from_memory::<u8>(order_flag()), live.changes(), live.moved_entities())
        });
    }
    live.put_back();
    // Once with the real sorter behind it.
    sizing::validate_tiles(map);
    live.put_back();
    finish_test(&format!("{test_name} ({count} tiles, {} cases)", checks.cases), checks.failures, failure_log)
}
