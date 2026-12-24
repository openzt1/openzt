//! Compares `ZTPath` (production file `openzt/src/ztpath.rs`) against vanilla. The "real" pole runs the pre-detour body
//! through `ztpath::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTPATH_DETOURS_ENABLED`: every detour is installed.
//! - `ZTPATH_LIVE`, over live path types and the live map's tiles: `shapeToSet` over a sweep of shapes, `canPutPath` and
//!   `verifyShape` at every view rotation, standalone paths (constructor, `setShape`, destructor, `validatePosition` at
//!   tiles of every kind and rotation), `validateNeighborPaths` against live paths with scrambled shapes, and
//!   `addToMap`/`removeFromMap` on empty tiles in both pole orders.

use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::{
    standalone::{CAN_PUT_PATH, VALIDATE_NEIGHBOR_PATHS},
    ztpath::{ADD_TO_MAP, CONSTRUCTOR, DESTRUCTOR_0, LOAD, REMOVE_FROM_MAP, SAVE, SET_SHAPE, VALIDATE_POSITION, VERIFY_SHAPE},
    ztpathtype::SHAPE_TO_SET,
};
use tracing::error;

use super::ztbuilding_lifecycle::Patches;
use super::ztbuilding_users::scripted_vtable;
use super::ztfood::observe;
use crate::bfentity::geometry::{tile_at, world_map};
use crate::globals::globals;
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory};
use crate::ztpath::{live_support as ztpath_live_support, test_real as real, ZTPATH_SIZE};

const PATH_TYPE_VTABLE: u32 = 0x0063_049c;
const MAX_FAILURES: usize = 40;
const MAX_TYPES: usize = 3;
const SHAPE: u32 = 0x158;
const DRAW_Z: u32 = 0xbc;
const ENTITY_ID: u32 = 0x124;
const TILE_SLOPE: u32 = 0x81;
const TILE_FLAGS: u32 = 0x83;
const TILE_PATH_TYPE: u32 = 0x4c;
const MAP_ROTATION: u32 = 0x10;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const TILE_SIZE: u32 = 0x8c;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(entry: String) {
    LOG.lock().unwrap().push(entry);
}

fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

pub(crate) fn run_ztpath_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTPATH_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztpath_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn types_with_vtable(vtable: u32) -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(word).filter(|&entity_type| entity_type != 0 && word(entity_type) == vtable).collect()
}

fn allocate() -> u32 {
    Box::leak(vec![0xcdcd_cdcdu32; ZTPATH_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32
}

/// Every `stride`th tile of the live map.
fn sample_tiles(map: u32, stride: usize) -> Vec<u32> {
    let (width, height) = (word(map + MAP_WIDTH) as i32, word(map + MAP_HEIGHT) as i32);
    (0..width * height).step_by(stride).map(|index| tile_at(map, index % width, index / width)).filter(|&tile| tile != 0).collect()
}

fn tile_xy(map: u32, tile: u32) -> (i32, i32) {
    let index = (tile - word(map + 0x38)) / TILE_SIZE;
    let width = word(map + MAP_WIDTH);
    ((index % width) as i32, (index / width) as i32)
}

fn has_entities(tile: u32) -> bool {
    word(word(tile)) != word(tile)
}

fn entity_count(tile: u32) -> usize {
    let head = word(tile);
    let (mut node, mut count) = (word(head), 0);
    while node != head && count < 1000 {
        node = word(node);
        count += 1;
    }
    count
}

fn state(entity: u32) -> Vec<Vec<u32>> {
    let mut parts = observe(entity);
    parts.push(vec![word(entity + SHAPE), word(entity + DRAW_Z)]);
    parts
}

extern "thiscall" fn fake_remove_entity(_world: u32, entity: u32, _flag: u32) -> u32 {
    log(format!("removeEntity shape {:#x}", word(entity + SHAPE)));
    1
}

/// `ZTPATH_LIVE`.
pub(crate) fn run_ztpath_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTPATH_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types: Vec<u32> = types_with_vtable(PATH_TYPE_VTABLE).into_iter().take(MAX_TYPES).collect();
    let Some(map) = world_map() else {
        return finish_test(test_name, vec!["no world".to_string()], failure_log);
    };
    if types.is_empty() {
        failures.push("no live path type".to_string());
    }
    let tiles = sample_tiles(map, 23);
    let rotation_before = word(map + MAP_ROTATION);
    let (mut sets_found, mut slopes, mut flat_with_path, mut removed, mut placed, mut refused) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);

    for &path_type in &types {
        let label = format!("type {path_type:#x}");

        // shapeToSet.
        for shape in -3..=300 {
            let (real_set, port_set) = (real::shape_to_set(path_type, shape), unsafe { SHAPE_TO_SET.hooked()(path_type as *const u32, shape) });
            compare(&mut failures, &format!("{label} shape {shape} shapeToSet"), real_set, port_set);
            sets_found += u32::from(real_set != -1);
        }

        // canPutPath over the sample at every rotation.
        for &tile in &tiles {
            for rotation in 0..6 {
                let (real_answer, port_answer) = (real::can_put_path(path_type, tile, rotation), unsafe { CAN_PUT_PATH.hooked()(path_type as *const u32, tile as *const u32, rotation) });
                compare(&mut failures, &format!("{label} tile {tile:#x} rotation {rotation} canPutPath"), real_answer, port_answer);
            }
            slopes += u32::from(get_from_memory::<u8>(tile + TILE_SLOPE) != 0);
        }

        // Constructor, setShape and destructor on standalone paths.
        let (r, p) = (allocate(), allocate());
        real::constructor(r, path_type);
        unsafe { CONSTRUCTOR.hooked()(p as *const u32, path_type as *const u32) };
        compare(&mut failures, &format!("{label} constructor"), state(r), state(p));
        for shape in [0, 100, 0xff, 1, 5, 15, 101, 107, 115, 300, -1, 0] {
            real::set_shape(r, shape);
            unsafe { SET_SHAPE.hooked()(p as *const u32, shape) };
            compare(&mut failures, &format!("{label} setShape {shape}"), state(r), state(p));
        }

        // validatePosition and verifyShape at tiles of every kind and rotation, with the world's removeEntity scripted.
        {
            let world = globals().ztworldmgr_ptr() as u32;
            let mut patches = Patches::default();
            patches.set(world, scripted_vtable(world, 40, &[(0x1c, fake_remove_entity as *const () as u32)]));
            for &tile in &tiles {
                let (tile_x, tile_y) = tile_xy(map, tile);
                for rotation in 0..4 {
                    save_to_memory(map + MAP_ROTATION, rotation);
                    for entity in [r, p] {
                        save_to_memory(entity + 0x114, (tile_x * 64 + 32) as u32);
                        save_to_memory(entity + 0x118, (tile_y * 64 + 32) as u32);
                        save_to_memory(entity + 0x11c, 0u32);
                        save_to_memory(entity + SHAPE, 0x77u32);
                        save_to_memory(entity + DRAW_Z, 0u32);
                    }
                    take_log();
                    real::validate_position(r, false);
                    let real_log = take_log();
                    unsafe { VALIDATE_POSITION.hooked()(p as *const u32, false) };
                    let port_log = take_log();
                    let label = format!("{label} tile ({tile_x},{tile_y}) slope {:#x} rotation {rotation}", get_from_memory::<u8>(tile + TILE_SLOPE));
                    compare(&mut failures, &format!("{label} validatePosition"), (state(r), real_log.clone()), (state(p), port_log));
                    removed += real_log.len() as u32;
                    flat_with_path += u32::from(get_from_memory::<u8>(tile + TILE_SLOPE) == 0 && word(r + SHAPE) != 0xff && word(r + SHAPE) > 100);
                    for slope in [0, 1, 100, 0x1ff, 0x55] {
                        compare(&mut failures, &format!("{label} verifyShape {slope}"), real::verify_shape(r, slope), unsafe { VERIFY_SHAPE.hooked()(p as *const u32, slope) });
                    }
                }
            }
            save_to_memory(map + MAP_ROTATION, rotation_before);
        }
        real::destructor(r);
        unsafe { DESTRUCTOR_0.hooked()(p as *const u32, 0) };
        compare(&mut failures, &format!("{label} destructor vtable"), word(r), word(p));

        // save and load forward to ZTScenery.
        let (r, p) = (allocate(), allocate());
        real::constructor(r, path_type);
        real::constructor(p, path_type);
        io_redirect::begin_capture();
        let real_saved = (real::save(r, std::ptr::null()), io_redirect::end_capture());
        io_redirect::begin_capture();
        let port_saved = (unsafe { SAVE.hooked()(p as *const u32, std::ptr::null()) }, io_redirect::end_capture());
        compare(&mut failures, &format!("{label} save"), real_saved.clone(), port_saved);
        let loaded = [true, false].map(|use_real| {
            let entity = allocate();
            real::constructor(entity, path_type);
            io_redirect::begin_replay(real_saved.1.clone());
            let ok = if use_real { real::load(entity, std::ptr::null(), 0x60) } else { unsafe { LOAD.hooked()(entity as *const u32, std::ptr::null(), 0x60) } };
            io_redirect::end_replay();
            (ok, word(entity + 0x154))
        });
        compare(&mut failures, &format!("{label} load"), loaded[0], loaded[1]);
    }

    // validateNeighborPaths against live paths: scramble every live path's shape, revalidate around a tile, see which
    // shapes come back.
    if let Some(&path_type) = types.first() {
        let world = globals().ztworldmgr_ptr() as u32;
        let mut patches = Patches::default();
        patches.set(world, scripted_vtable(world, 40, &[(0x1c, fake_remove_entity as *const () as u32)]));
        let live_paths: Vec<u32> = {
            let world = globals().ztworldmgr();
            (world.entity_array_start()..world.entity_array_end())
                .step_by(4)
                .map(word)
                .filter(|&entity| entity != 0 && word(entity + 0x128) != 0 && word(word(entity + 0x128)) == PATH_TYPE_VTABLE)
                .collect()
        };
        let path_tiles: Vec<u32> = sample_tiles(map, 1).into_iter().filter(|&tile| get_from_memory::<u8>(tile + TILE_FLAGS) & 8 != 0).take(60).collect();
        let shapes = |paths: &[u32]| -> Vec<u32> { paths.iter().map(|&path| word(path + SHAPE)).collect() };
        let originals = shapes(&live_paths);
        let mut changed = 0usize;
        for &tile in &path_tiles {
            let results = [true, false].map(|use_real| {
                for &path in &live_paths {
                    save_to_memory(path + SHAPE, 0x77u32);
                }
                take_log();
                if use_real {
                    real::validate_neighbor_paths(map, tile as i32);
                } else {
                    unsafe { VALIDATE_NEIGHBOR_PATHS.hooked()(map as *const u32, tile as i32) };
                }
                (shapes(&live_paths), take_log())
            });
            changed += results[0].0.iter().filter(|&&shape| shape != 0x77).count();
            compare(&mut failures, &format!("validateNeighborPaths tile {tile:#x}"), results[0].clone(), results[1].clone());
        }
        for (&path, &shape) in live_paths.iter().zip(&originals) {
            save_to_memory(path + SHAPE, shape);
        }
        let _ = path_type;
        if changed == 0 {
            failures.push("validateNeighborPaths never revalidated a path".to_string());
        }
    }

    // addToMap and removeFromMap on empty tiles, in both pole orders.
    if let Some(&path_type) = types.first() {
        let candidates: Vec<u32> = sample_tiles(map, 1).into_iter().filter(|&tile| !has_entities(tile) && get_from_memory::<u8>(tile + TILE_FLAGS) & 8 == 0).step_by(97).take(12).collect();
        for &tile in &candidates {
            let (tile_x, tile_y) = tile_xy(map, tile);
            for (add_real, remove_real, keep) in [(true, true, false), (false, false, false), (true, false, false), (false, true, true), (false, false, true)] {
                let before = (word(tile + TILE_PATH_TYPE), get_from_memory::<u8>(tile + TILE_FLAGS), entity_count(tile));
                let entity = allocate();
                real::constructor(entity, path_type);
                save_to_memory(entity + 0x114, (tile_x * 64 + 32) as u32);
                save_to_memory(entity + 0x118, (tile_y * 64 + 32) as u32);
                save_to_memory(entity + 0x11c, 0u32);
                let added = if add_real { real::add_to_map(entity) } else { unsafe { ADD_TO_MAP.hooked()(entity as *const u32) } };
                let after_add = (added, word(tile + TILE_PATH_TYPE), get_from_memory::<u8>(tile + TILE_FLAGS), entity_count(tile), word(entity + SHAPE));
                if added {
                    placed += 1;
                    if remove_real { real::remove_from_map(entity, keep) } else { unsafe { REMOVE_FROM_MAP.hooked()(entity as *const u32, keep) } }
                } else {
                    refused += 1;
                }
                let after_remove = (word(tile + TILE_PATH_TYPE), get_from_memory::<u8>(tile + TILE_FLAGS), entity_count(tile));
                // Whichever poles ran, the same tile must go through the same states.
                let reference = [true, false].map(|reference_real| {
                    let entity = allocate();
                    real::constructor(entity, path_type);
                    save_to_memory(entity + 0x114, (tile_x * 64 + 32) as u32);
                    save_to_memory(entity + 0x118, (tile_y * 64 + 32) as u32);
                    save_to_memory(entity + 0x11c, 0u32);
                    let added = if reference_real { real::add_to_map(entity) } else { unsafe { ADD_TO_MAP.hooked()(entity as *const u32) } };
                    let after_add = (added, word(tile + TILE_PATH_TYPE), get_from_memory::<u8>(tile + TILE_FLAGS), entity_count(tile), word(entity + SHAPE));
                    if added {
                        real::remove_from_map(entity, keep);
                    }
                    after_add
                });
                let label = format!("tile ({tile_x},{tile_y}) add {} remove {} keep {keep}", if add_real { "real" } else { "port" }, if remove_real { "real" } else { "port" });
                compare(&mut failures, &format!("{label} addToMap"), reference[0], after_add);
                compare(&mut failures, &format!("{label} addToMap (port reference)"), reference[1], after_add);
                compare(&mut failures, &format!("{label} removeFromMap restores the tile"), before, after_remove);
            }
        }
        if placed == 0 || refused == 0 && candidates.is_empty() {
            failures.push(format!("addToMap never placed a path (placed {placed}, refused {refused}, candidates {})", candidates.len()));
        }
    }

    save_to_memory(map + MAP_ROTATION, rotation_before);
    if sets_found == 0 || slopes == 0 || flat_with_path == 0 {
        failures.push(format!("a branch was never exercised (sets {sets_found}, sloped tiles {slopes}, flat tiles with neighbours {flat_with_path})"));
    }
    tracing::info!("{test_name}: types={} tiles={} sets={sets_found} slopes={slopes} flat={flat_with_path} removals={removed} placed={placed} refused={refused}", types.len(), tiles.len());
    finish_test(test_name, failures, failure_log)
}
