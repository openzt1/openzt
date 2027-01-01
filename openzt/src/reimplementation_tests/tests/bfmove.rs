//! `BFUnit`'s movement against the vanilla bodies (production file `openzt/src/bfunit/movement.rs`): `BFMoveMod`'s
//! `update`, `save` and `load` on stand-in and standalone units, `BFMove::update` on a stand-in object and unit, the
//! three `doProgress` bodies on twin animals over live tiles, the 3D state's `save` and `load`, whole
//! `updatePosition` ticks in each of the three modes, the move classes' vtables on vanilla objects, and the trap vtable.
//!
//! The "real" pole of each runs on vanilla's own move object and the ported one on ours, except where a detour is
//! compared, which takes a vanilla object on both.

use std::sync::Mutex;

use openzt_detour::generated::{
    bf3dpathmove::{DO_PROGRESS as PATH_3D_DO_PROGRESS, GET_TYPE as PATH_3D_GET_TYPE, LOAD as PATH_3D_LOAD, RESET as PATH_3D_RESET, SAVE as PATH_3D_SAVE},
    bffreemove::{DO_PROGRESS as FREE_DO_PROGRESS, VF_RETURN1 as MOVE_LOAD_NOTHING},
    bfmap::ADD_UNIT as BFMAP_ADD_UNIT,
    bfmove::UPDATE as BFMOVE_UPDATE,
    bfpathmove::DO_PROGRESS as PATH_DO_PROGRESS,
};

use super::bfunit_lifecycle::{attach_move_object, attach_vanilla_move_object, move_object_state};
use super::real_unit::{build_unit, destroy_unit, live_animal_types, place_at, sample_tiles, with_rand_seed};
use crate::bfunit::{
    bfunit_offsets,
    live_support::{self as bfunit_live_support, move_offsets, real_movement as real, real_tick, with_vanilla_movement, BFMove, MoveMod},
    BFUnit, BF_UNIT_SIZE, MOVE_MODE_3D_PATH, MOVE_MODE_FREE, MOVE_MODE_PATH,
};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::ztaimgr::live_support::{TargetList, VanillaPool};
use crate::ztmapview::BFTile;

const POSITION: u32 = 0x114;
const ROTATION: u32 = 0x12c;
const TILE_FLAGS: u32 = 0x85;
const TILE_FLAG_3D: u8 = 0x20;
const TILE_POSITION: u32 = std::mem::offset_of!(BFTile, pos) as u32;
const WORLD_MGR_RVA: u32 = 0x0023_8040;
const WORLD_MAP: u32 = 0x8;
const UNIT_SLOT_CHECK_ELEVATION: u32 = 0x154;
const UNIT_SLOT_DIAGONAL_OK: u32 = 0x1ac;
const FOOTPRINT_AREA: u32 = 0x150;
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
const UNIT_SLOT_VALIDATE_POSITION: u32 = 0x84;
/// How far around a unit's first tile the tiles that can list it are looked at.
const REACH: i32 = 12;

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn map() -> u32 {
    get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA) + WORLD_MAP
}

/// The tiles within [`REACH`] of `centre` that list `unit`, as offsets from it.
fn listed_on(unit: u32, centre: (u32, u32)) -> Vec<(i32, i32)> {
    let world = globals().ztworldmgr();
    let mut tiles = Vec::new();
    for dx in -REACH..=REACH {
        for dy in -REACH..=REACH {
            let (x, y) = (centre.0 as i32 + dx, centre.1 as i32 + dy);
            if x < 0 || y < 0 || x >= world.map_x_size as i32 || y >= world.map_y_size as i32 {
                continue;
            }
            let sentinel: u32 = get_from_memory(world.get_tile_ptr(x as u32, y as u32));
            if crate::vanilla_list::nodes(sentinel).any(|node| crate::vanilla_list::value(node) == unit) {
                tiles.push((dx, dy));
            }
        }
    }
    tiles
}

fn unlist(unit: u32, centre: (u32, u32)) {
    let world = globals().ztworldmgr();
    for (dx, dy) in listed_on(unit, centre) {
        let tile = world.get_tile_ptr((centre.0 as i32 + dx) as u32, (centre.1 as i32 + dy) as u32);
        crate::vanilla_list::remove_matching(get_from_memory(tile), unit);
    }
}

/// Tiles far enough from the map's edges that no case leaves the map.
fn inner_tiles(count: usize) -> Vec<(u32, u32)> {
    let world = globals().ztworldmgr();
    let (width, height) = (world.map_x_size, world.map_y_size);
    let margin = REACH as u32;
    sample_tiles(count)
        .into_iter()
        .map(|(x, y)| (x.clamp(margin, width.saturating_sub(margin + 1)), y.clamp(margin, height.saturating_sub(margin + 1))))
        .collect()
}

fn grid_of(tile: (u32, u32)) -> [i32; 3] {
    get_from_memory(globals().ztworldmgr().get_tile_ptr(tile.0, tile.1) + TILE_POSITION)
}

/// A unit standing in the middle of `tile` at its elevation, listed on the map.
fn unit_on(ty: u32, tile: (u32, u32)) -> u32 {
    let unit = build_unit(ty);
    place_at(unit, tile);
    save_to_memory(unit + POSITION + 8, grid_of(tile)[2].wrapping_mul(16));
    unsafe { BFMAP_ADD_UNIT.hooked()(map() as *const u32, unit as *const u32) };
    unit
}

fn remove_unit(unit: u32, centre: (u32, u32)) {
    unsafe { TargetList::of_unit(unit).clear(&mut VanillaPool) };
    unlist(unit, centre);
    destroy_unit(unit);
}

/// What movement changes on a unit and its move object.
#[derive(Debug, PartialEq, Clone)]
struct Moved {
    position: [i32; 3],
    rotation: u32,
    mode: u32,
    path: Vec<[i32; 3]>,
    remainder: u32,
    ignores_blocking: u8,
    vertical: i32,
    travel_direction: i32,
    /// The object's class and, for a 3D path, its words and `new_step`.
    object: Option<(u32, Vec<u32>, u8)>,
    tiles: Vec<(i32, i32)>,
}

fn object_state(unit: u32) -> Option<(u32, Vec<u32>, u8)> {
    move_object_state(unit).map(|(class, words, flag, _)| (class, words, flag))
}

fn moved(unit: u32, centre: (u32, u32)) -> Moved {
    Moved {
        position: get_from_memory(unit + POSITION),
        rotation: get_from_memory(unit + ROTATION),
        mode: get_from_memory(unit + bfunit_offsets::MOVE_MODE),
        path: TargetList::of_unit(unit).positions(),
        remainder: get_from_memory(unit + bfunit_offsets::STEP_REMAINDER),
        ignores_blocking: get_from_memory(unit + bfunit_offsets::IGNORES_BLOCKING),
        vertical: get_from_memory(unit + bfunit_offsets::VERTICAL_DIRECTION),
        travel_direction: get_from_memory(unit + bfunit_offsets::TRAVEL_DIRECTION),
        object: object_state(unit),
        tiles: listed_on(unit, centre),
    }
}

/// `BFMOVEMOD_UPDATE_LIVE`: `BFMoveMod::update` with every pairing of mode and held object, on a stand-in unit that
/// stands still.
pub(crate) fn run_bfmovemod_update_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVEMOD_UPDATE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let mut unit_vtable = vec![0u32; (UNIT_SLOT_VALIDATE_POSITION / 4 + 1) as usize];
    unit_vtable[(UNIT_SLOT_VALIDATE_POSITION / 4) as usize] = record_validate as *const () as u32;
    let mut unit = vec![0u32; (BF_UNIT_SIZE / 4) as usize];
    unit[0] = unit_vtable.as_ptr() as u32;
    let unit = unit.as_mut_ptr() as u32;
    save_to_memory(unit + bfunit_offsets::MOVE_OWNER, unit);

    let mut built = 0usize;
    for mode in [0u32, 1, 2, 3] {
        for held in [None, Some(MOVE_MODE_FREE), Some(MOVE_MODE_PATH), Some(MOVE_MODE_3D_PATH)] {
            let run = |port: bool| {
                if let Some(class) = held {
                    attach_move_object(unit, class, port);
                }
                save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
                let before: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
                UPDATE_LOG.lock().unwrap().clear();
                let at = unit + bfunit_offsets::MOVE_MODE;
                if port {
                    MoveMod(at).update(16);
                } else {
                    real::move_mod_update(at, 16);
                }
                let after: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
                // An object of the mode's type is kept. A replacement can reuse its memory, so nothing else is compared.
                let kept = (held == Some(mode)).then(|| after == before);
                let result = (UPDATE_LOG.lock().unwrap().clone(), move_object_state(unit), kept);
                MoveMod(at).delete_object();
                result
            };
            let (real_run, port_run) = (run(false), run(true));
            built += usize::from(real_run.1.is_some());
            compare(&mut failures, &format!("mode {mode} held {held:?}"), real_run, port_run);
        }
    }
    if built == 0 {
        failures.push("no case held an object".to_string());
    }
    failures.truncate(20);
    finish_test(test_name, failures, failure_log)
}

/// Frees the unit's move object, vanilla's or ours, and forgets it.
fn delete_move_object(unit: u32) {
    MoveMod::of_unit(unit).delete_object();
}

/// `BFMOVEMOD_SAVE_LOAD_LIVE`: the bytes `BFMoveMod::save` writes with each class of object and none, and what `load`
/// reads and builds from them at each layout and from truncated streams. Then what vanilla faults on or leaks: a type
/// without a class, and a unit that already holds an object.
pub(crate) fn run_bfmovemod_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVEMOD_SAVE_LOAD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let units = [bfunit_live_support::build_standalone_unit(0), bfunit_live_support::build_standalone_unit(0)];
    for unit in units {
        save_to_memory(unit.0 + bfunit_offsets::MOVE_OWNER, unit.0);
    }
    let state = |unit: u32| {
        let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
        let owned = object != 0 && get_from_memory::<u32>(object + move_offsets::OWNER) == unit;
        (get_from_memory::<u32>(unit + bfunit_offsets::MOVE_MODE), object_state(unit), owned)
    };
    for held in [None, Some(MOVE_MODE_FREE), Some(MOVE_MODE_PATH), Some(MOVE_MODE_3D_PATH)] {
        let source = units[0].0;
        let save = |port: bool| {
            delete_move_object(source);
            if let Some(class) = held {
                attach_move_object(source, class, port);
                if class == MOVE_MODE_3D_PATH {
                    let object: u32 = get_from_memory(source + bfunit_offsets::MOVE_OBJECT);
                    for (index, offset) in (move_offsets::START..move_offsets::NEW_STEP).step_by(4).enumerate() {
                        save_to_memory(object + offset, 100 + index as u32);
                    }
                    save_to_memory(object + move_offsets::NEW_STEP, 0u8);
                }
            }
            // The mode saved need not be the class of the object held.
            save_to_memory(source + bfunit_offsets::MOVE_MODE, MOVE_MODE_PATH);
            io_redirect::begin_capture();
            let saved = if port { MoveMod::of_unit(source).save(0) } else { real::move_mod_save(source + bfunit_offsets::MOVE_MODE, 0) };
            (saved, io_redirect::end_capture())
        };
        let (real_save, port_save) = (save(false), save(true));
        compare(&mut failures, &format!("held {held:?} save"), real_save.clone(), port_save);
        let bytes = real_save.1;

        // `(version, stream)`: the current layout holds the type; the older one reads the object after the mode.
        let mut streams: Vec<(u32, Vec<u8>)> = Vec::new();
        for version in [0x5du32, 0x65] {
            for cut in [8usize, 9, 11, 13, 40, bytes.len()] {
                streams.push((version, bytes[..cut.min(bytes.len())].to_vec()));
            }
        }
        for version in [0x54u32, 0x5c] {
            let mut old = held.unwrap_or(MOVE_MODE_PATH).to_le_bytes().to_vec();
            old.extend_from_slice(bytes.get(8..).unwrap_or(&[]));
            for cut in [0usize, 4, 5, 9, old.len()] {
                streams.push((version, old[..cut.min(old.len())].to_vec()));
            }
        }
        for (version, stream) in streams {
            let load = |port: bool| {
                let unit = units[1].0;
                delete_move_object(unit);
                save_to_memory(unit + bfunit_offsets::MOVE_MODE, MOVE_MODE_FREE);
                io_redirect::begin_replay(stream.clone());
                let at = unit + bfunit_offsets::MOVE_MODE;
                let loaded = if port { MoveMod(at).load(0, version) } else { real::move_mod_load(at, 0, version) };
                let consumed = io_redirect::replay_position();
                io_redirect::end_replay();
                let mut after = state(unit);
                // Vanilla leaves a 3D object's words uninitialised where the stream does not reach them.
                if stream.len() < bytes.len() || version < 0x60 {
                    after.1 = after.1.map(|object| (object.0, Vec::new(), 0));
                }
                (loaded, consumed, after)
            };
            let length = stream.len();
            compare(&mut failures, &format!("held {held:?} version {version:#x} length {length} load"), load(false), load(true));
        }
    }

    let unit = units[1].0;
    let at = unit + bfunit_offsets::MOVE_MODE;
    for move_type in [0i32, 4, 100] {
        delete_move_object(unit);
        attach_move_object(unit, MOVE_MODE_PATH, true);
        let mut stream = MOVE_MODE_PATH.to_le_bytes().to_vec();
        stream.extend_from_slice(&move_type.to_le_bytes());
        io_redirect::begin_replay(stream);
        let loaded = MoveMod(at).load(0, 0x65);
        io_redirect::end_replay();
        let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
        if loaded || object != 0 {
            failures.push(format!("type {move_type}: loaded {loaded}, object {object:#x}"));
        }
    }
    attach_move_object(unit, MOVE_MODE_FREE, true);
    let mut stream = MOVE_MODE_PATH.to_le_bytes().to_vec();
    stream.extend_from_slice(&MOVE_MODE_PATH.to_le_bytes());
    io_redirect::begin_replay(stream);
    let loaded = MoveMod(at).load(0, 0x65);
    io_redirect::end_replay();
    if !loaded || object_state(unit).map(|object| object.0) != Some(MOVE_MODE_PATH) {
        failures.push(format!("replacing an object: loaded {loaded}, {:?}", object_state(unit)));
    }

    for unit in units {
        delete_move_object(unit.0);
        bfunit_live_support::destroy_standalone_unit(unit);
    }
    failures.truncate(20);
    finish_test(test_name, failures, failure_log)
}

/// `(step)` per `doProgress` and `u32::MAX` per `validatePosition`, in order.
static UPDATE_LOG: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static PROGRESS_ANSWER: Mutex<u32> = Mutex::new(0);

unsafe extern "thiscall" fn record_progress(_this: u32, step: u32) -> u32 {
    UPDATE_LOG.lock().unwrap().push(step);
    *PROGRESS_ANSWER.lock().unwrap()
}

unsafe extern "thiscall" fn record_validate(_this: u32, flag: u32) {
    UPDATE_LOG.lock().unwrap().push(u32::MAX - (flag & 0xff));
}

/// `BFMOVE_UPDATE_LIVE`: `BFMove::update` over moving and still units, speeds and elapsed times (including products that
/// wrap) and `doProgress` answers whose upper bytes are set, on a stand-in object and unit.
pub(crate) fn run_bfmove_update_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_UPDATE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let mut unit_vtable = vec![0u32; (UNIT_SLOT_VALIDATE_POSITION / 4 + 1) as usize];
    unit_vtable[(UNIT_SLOT_VALIDATE_POSITION / 4) as usize] = record_validate as *const () as u32;
    let mut object_vtable = [0u32; 8];
    object_vtable[7] = record_progress as *const () as u32;
    // Without the trap vtable the object counts as vanilla's, so the port also calls `doProgress` through it.
    let mut unit = vec![0u32; (BF_UNIT_SIZE / 4) as usize];
    unit[0] = unit_vtable.as_ptr() as u32;
    let unit = unit.as_mut_ptr() as u32;
    let mut object = [object_vtable.as_ptr() as u32, unit, 0, 0];
    let object = object.as_mut_ptr() as u32;

    let mut progressed = 0usize;
    for moving in [0u8, 1] {
        for speed in [0u32, 1, 7, 40, 999, 1000, 0x1_0000, u32::MAX] {
            for elapsed in [0u32, 1, 16, 64, 999, 1000, u32::MAX] {
                for answer in [0u32, 1, 0x100] {
                    *PROGRESS_ANSWER.lock().unwrap() = answer;
                    let run = |port: bool| {
                        UPDATE_LOG.lock().unwrap().clear();
                        save_to_memory(unit + bfunit_offsets::MOVING, moving);
                        save_to_memory(unit + bfunit_offsets::SPEED, speed);
                        save_to_memory(unit + bfunit_offsets::STEP_REMAINDER, 777u32);
                        save_to_memory(unit + bfunit_offsets::IGNORES_BLOCKING, 1u8);
                        if port {
                            unsafe { BFMOVE_UPDATE.hooked()(object as *const u32, elapsed) };
                        } else {
                            real::update(object, elapsed);
                        }
                        (
                            UPDATE_LOG.lock().unwrap().clone(),
                            get_from_memory::<u32>(unit + bfunit_offsets::STEP_REMAINDER),
                            get_from_memory::<u8>(unit + bfunit_offsets::IGNORES_BLOCKING),
                        )
                    };
                    let (real_run, port_run) = (run(false), run(true));
                    progressed += usize::from(real_run.0.len() == 2);
                    compare(&mut failures, &format!("moving {moving} speed {speed} elapsed {elapsed} answer {answer:#x}"), real_run, port_run);
                }
            }
        }
    }
    if progressed == 0 {
        failures.push("no case reached doProgress".to_string());
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFMOVE_FREE_PROGRESS_LIVE`: `BFFreeMove::doProgress` over repeated steps towards near and far destinations, and the
/// arrival answer, which needs the facing `getNextPos` answers for no offset.
pub(crate) fn run_bfmove_free_progress_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_FREE_PROGRESS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let offsets = [[0, 0, 0], [3, 4, 0], [70, 0, 0], [-70, -70, 0], [0, 130, 16], [500, -64, -16]];
    let (mut moves, mut tile_changes, mut arrivals) = (0usize, 0usize, 0usize);
    for &ty in &types {
        for tile in inner_tiles(3) {
            for offset in offsets {
                for step in [0u32, 1, 16, 64, 200] {
                    for facing_none in [false, true] {
                        let run = |port: bool| {
                            let unit = unit_on(ty, tile);
                            let here: [i32; 3] = get_from_memory(unit + POSITION);
                            let destination: [i32; 3] = std::array::from_fn(|axis| here[axis] + offset[axis]);
                            save_to_memory(unit + bfunit_offsets::DESTINATION, destination);
                            if facing_none {
                                save_to_memory(unit + ROTATION, u32::MAX);
                            }
                            attach_move_object(unit, MOVE_MODE_FREE, port);
                            let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
                            let snapshots: Vec<(bool, Moved)> = (0..4)
                                .map(|_| {
                                    let answer = if port { BFMove(object).free_do_progress(step) } else { real::free_do_progress(object, step) };
                                    (answer, moved(unit, tile))
                                })
                                .collect();
                            remove_unit(unit, tile);
                            snapshots
                        };
                        let (real_run, port_run) = (run(false), run(true));
                        moves += usize::from(real_run.first().map(|s| s.1.position) != real_run.last().map(|s| s.1.position));
                        tile_changes += usize::from(real_run.first().map(|s| &s.1.tiles) != real_run.last().map(|s| &s.1.tiles));
                        arrivals += usize::from(real_run.iter().any(|s| s.0));
                        compare(&mut failures, &format!("type {ty:#x} {tile:?} offset {offset:?} step {step} facing none {facing_none}"), real_run, port_run);
                    }
                }
            }
        }
    }
    if moves == 0 || tile_changes == 0 || arrivals == 0 {
        failures.push(format!("moved {moves}, changed tiles {tile_changes}, arrived {arrivals}"));
    }
    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}

unsafe extern "thiscall" fn always_climbable(_this: u32, _from: u32, _from_level: i32, _to: u32, _to_level: i32) -> bool {
    true
}

/// A copy of the unit's vtable whose `checkElevation` accepts every move.
fn climbing_vtable(unit: u32) -> u32 {
    let mut vtable: Box<[u32; 0x100]> = Box::new(get_from_memory(get_from_memory::<u32>(unit)));
    vtable[(UNIT_SLOT_CHECK_ELEVATION / 4) as usize] = always_climbable as *const () as u32;
    Box::leak(vtable).as_ptr() as u32
}

/// Sets or clears the 3D bit of the tiles at `offsets` from `tile`, returning what to restore.
fn flag_tiles(tile: (u32, u32), offsets: &[[i32; 3]], flag: bool) -> Vec<(u32, u8)> {
    let world = globals().ztworldmgr();
    offsets
        .iter()
        .map(|offset| {
            let address = world.get_tile_ptr((tile.0 as i32 + offset[0]) as u32, (tile.1 as i32 + offset[1]) as u32) + TILE_FLAGS;
            let original: u8 = get_from_memory(address);
            save_to_memory(address, if flag { original | TILE_FLAG_3D } else { original & !TILE_FLAG_3D });
            (address, original)
        })
        .collect()
}

fn restore(saved: Vec<(u32, u8)>) {
    for (address, value) in saved.into_iter().rev() {
        save_to_memory(address, value);
    }
}

/// Paths as grid offsets from the unit's first position.
const PATHS: [&[[i32; 3]]; 9] = [
    &[],
    &[[0, 0, 0]],
    &[[0, 0, 0], [1, 0, 0]],
    &[[1, 0, 0], [2, 0, 0], [2, 1, 0]],
    &[[1, 1, 0], [0, 1, 0]],
    &[[0, 0, 1], [0, 0, 2]],
    &[[1, 0, 1], [2, 0, 0]],
    &[[0, -1, -1], [-1, -1, -1]],
    &[[5, 0, 0]],
];

fn push_path(unit: u32, tile: (u32, u32), path: &[[i32; 3]]) {
    let [x, y, z] = grid_of(tile);
    for &[dx, dy, dz] in path {
        unsafe { TargetList::of_unit(unit).push_back(&mut VanillaPool, [x + dx, y + dy, z + dz]) };
    }
}

/// `BFMOVE_3D_PROGRESS_LIVE`: `BF3DPathMove::doProgress` over level, climbing, diagonal, unreachable and used-up paths,
/// with steps short of and past a node, on tiles with and without the 3D bit, with and without `checkElevation`
/// forced to accept.
pub(crate) fn run_bfmove_path_3d_progress_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_3D_PROGRESS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let (mut moves, mut pops, mut finishes, mut refusals, mut climbs, mut resets, mut tile_changes) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    for &ty in &types {
        for tile in inner_tiles(3) {
            for (index, path) in PATHS.iter().enumerate() {
                for step in [0u32, 1, 16, 48, 64, 300] {
                    for (flag, climbing) in [(false, false), (true, false), (true, true)] {
                        let run = |port: bool| {
                            let saved = flag_tiles(tile, path, flag);
                            let unit = unit_on(ty, tile);
                            let own_vtable: u32 = get_from_memory(unit);
                            if climbing {
                                save_to_memory(unit, climbing_vtable(unit));
                            }
                            push_path(unit, tile, path);
                            attach_move_object(unit, MOVE_MODE_3D_PATH, port);
                            let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
                            let snapshots: Vec<(bool, Moved)> = with_rand_seed(9, || {
                                (0..10)
                                    .map(|_| {
                                        let answer = if port { BFMove(object).path_3d_do_progress(step) } else { real::path_3d_do_progress(object, step) };
                                        (answer, moved(unit, tile))
                                    })
                                    .collect()
                            });
                            save_to_memory(unit, own_vtable);
                            remove_unit(unit, tile);
                            restore(saved);
                            snapshots
                        };
                        let (real_run, port_run) = (run(false), run(true));
                        if let (Some(first), Some(last)) = (real_run.first(), real_run.last()) {
                            moves += usize::from(first.1.position != last.1.position);
                            tile_changes += usize::from(first.1.tiles != last.1.tiles);
                        }
                        let new_step = |state: &Moved| state.object.as_ref().map(|object| object.2);
                        for pair in real_run.windows(2) {
                            pops += usize::from(pair[1].1.path.len() < pair[0].1.path.len() && !pair[1].1.path.is_empty());
                        }
                        // A reset is the only thing that leaves `new_step` set after a progress that moved.
                        resets += usize::from(real_run.iter().any(|(answer, state)| !answer && step != 0 && new_step(state) == Some(1)));
                        finishes += usize::from(real_run.iter().any(|s| s.0) && real_run.iter().any(|s| s.1.position != real_run[0].1.position));
                        refusals += usize::from(real_run.first().is_some_and(|s| s.0 && !path.is_empty()));
                        climbs += usize::from(real_run.iter().any(|s| s.1.vertical != 0));
                        compare(&mut failures, &format!("type {ty:#x} {tile:?} path {index} step {step} flag {flag} climbing {climbing}"), real_run, port_run);
                    }
                }
            }
        }
    }
    let exercised = format!("moved {moves}, popped {pops}, finished {finishes}, refused {refusals}, climbed {climbs}, reset {resets}, changed tiles {tile_changes}");
    tracing::info!("{test_name}: {exercised}");
    if [moves, pops, finishes, refusals, climbs, resets, tile_changes].contains(&0) {
        failures.push(format!("a branch was not exercised: {exercised}"));
    }
    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}

unsafe extern "thiscall" fn cuts_diagonals(_this: u32) -> u32 {
    // The upper bytes of the answer are not read.
    0x5501
}

unsafe extern "thiscall" fn keeps_to_edges(_this: u32) -> u32 {
    0x5500
}

/// A copy of the unit's vtable whose `diagonalOK` answers `diagonal`, optionally accepting every climb.
fn path_vtable(unit: u32, diagonal: bool) -> &'static [u32] {
    static VTABLES: Mutex<Vec<(u32, bool, &'static [u32])>> = Mutex::new(Vec::new());
    let own: u32 = get_from_memory(unit);
    let mut vtables = VTABLES.lock().unwrap();
    if let Some(entry) = vtables.iter().find(|entry| entry.0 == own && entry.1 == diagonal) {
        return entry.2;
    }
    let mut vtable: Box<[u32; 0x100]> = Box::new(get_from_memory(own));
    vtable[(UNIT_SLOT_CHECK_ELEVATION / 4) as usize] = always_climbable as *const () as u32;
    vtable[(UNIT_SLOT_DIAGONAL_OK / 4) as usize] = if diagonal { cuts_diagonals as *const () as u32 } else { keeps_to_edges as *const () as u32 };
    let leaked: &'static [u32] = Box::leak(vtable);
    vtables.push((own, diagonal, leaked));
    leaked
}

/// Paths as grid offsets from the unit's first tile, whose head is the tile the unit is leaving.
const FLAT_PATHS: [&[[i32; 3]]; 12] = [
    &[],
    &[[0, 0, 0]],
    &[[1, 0, 0]],
    &[[0, 0, 0], [1, 0, 0]],
    &[[0, 0, 0], [1, 0, 0], [2, 0, 0], [2, 1, 0]],
    &[[0, 0, 0], [1, 1, 0], [2, 2, 0]],
    &[[0, 0, 0], [-1, 1, 0], [-2, 2, 0]],
    &[[0, 0, 0], [-1, -1, 0], [-1, -2, 0]],
    &[[1, 1, 0], [2, 1, 0]],
    &[[0, 0, 0], [0, -1, 0], [1, -2, 0]],
    &[[0, 0, 0], [5, 0, 0]],
    &[[0, 0, 0], [0, 1, 0], [0, 0, 0]],
];

/// Where in its tile the unit starts.
const STARTS: [[i32; 2]; 5] = [[32, 32], [4, 32], [60, 8], [8, 60], [62, 62]];

/// `BFMOVE_PATH_PROGRESS_LIVE`: `BFPathMove::doProgress` over straight, diagonal, turning, single-node, unreachable
/// and used-up paths, with steps short of, at and past the diagonal limit, destinations at the path's end, on the
/// unit's tile and off the map, both footprint sizes, and `ZTAIMgr`'s corner-cutting byte against both answers of
/// `diagonalOK`. Then the paths vanilla faults on, which only need to be refused.
pub(crate) fn run_bfmove_path_progress_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_PATH_PROGRESS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    if types.is_empty() || manager == 0 {
        return finish_test(test_name, vec!["no animal in the live zoo, or no GLOBAL_ZTAIMgr".to_string()], failure_log);
    }
    let original_flag: u8 = get_from_memory(manager + crate::ztaimgr::manager::aimgr_offsets::ALLOW_DIAGONAL_MOVES);
    let (mut moves, mut pops, mut finishes, mut cleared_at_once, mut tile_changes, mut turns, mut stalls, mut cuts_differ) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut case = 0usize;
    for &ty in &types {
        for tile in inner_tiles(2) {
            for (index, path) in FLAT_PATHS.iter().enumerate() {
                for step in [0u32, 1, 16, 23, 24, 54, 64, 300] {
                    // The destination: the path's end, the unit's own tile, off the map.
                    for destination in 0..3 {
                        case += 1;
                        let start = STARTS[case % STARTS.len()];
                        let travel = (case / STARTS.len() % 8) as i32;
                        let footprint = if case % 3 == 0 { 9u32 } else { 1 };
                        let mut without_cutting = None;
                        for (cutting, diagonal) in [(0u8, true), (1, false), (1, true)] {
                            let run = |port: bool| {
                                save_to_memory(manager + crate::ztaimgr::manager::aimgr_offsets::ALLOW_DIAGONAL_MOVES, cutting);
                                let unit = unit_on(ty, tile);
                                let own_vtable: u32 = get_from_memory(unit);
                                save_to_memory(unit, path_vtable(unit, diagonal).as_ptr() as u32);
                                let [x, y, z] = grid_of(tile);
                                save_to_memory(unit + POSITION, [x * 64 + start[0], y * 64 + start[1], z * 16]);
                                save_to_memory(unit + bfunit_offsets::TRAVEL_DIRECTION, travel);
                                save_to_memory(unit + FOOTPRINT_AREA, footprint);
                                let &[dx, dy, dz] = path.last().unwrap_or(&[0, 0, 0]);
                                let end = match destination {
                                    0 => [x + dx, y + dy, z + dz],
                                    1 => [x, y, z],
                                    _ => [-5, -5, 0],
                                };
                                save_to_memory(unit + bfunit_offsets::DESTINATION, [end[0] * 64 + 32, end[1] * 64 + 32, end[2] * 16]);
                                push_path(unit, tile, path);
                                attach_move_object(unit, MOVE_MODE_PATH, port);
                                let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
                                let snapshots: Vec<(bool, Moved)> = with_rand_seed(9, || {
                                    (0..8)
                                        .map(|_| {
                                            let answer = if port { BFMove(object).path_do_progress(step) } else { real::path_do_progress(object, step) };
                                            (answer, moved(unit, tile))
                                        })
                                        .collect()
                                });
                                save_to_memory(unit, own_vtable);
                                remove_unit(unit, tile);
                                save_to_memory(manager + crate::ztaimgr::manager::aimgr_offsets::ALLOW_DIAGONAL_MOVES, original_flag);
                                snapshots
                            };
                            let (real_run, port_run) = (run(false), run(true));
                            if let (Some(first), Some(last)) = (real_run.first(), real_run.last()) {
                                moves += usize::from(first.1.position != last.1.position);
                                tile_changes += usize::from(first.1.tiles != last.1.tiles);
                                turns += usize::from(first.1.travel_direction != last.1.travel_direction);
                                stalls += usize::from(step >= 24 && !first.0 && !last.0 && first.1.position == last.1.position);
                                cleared_at_once += usize::from(first.0 && first.1.path.is_empty() && !path.is_empty());
                            }
                            for pair in real_run.windows(2) {
                                pops += usize::from(pair[1].1.path.len() < pair[0].1.path.len() && !pair[1].1.path.is_empty());
                            }
                            finishes += usize::from(real_run.iter().any(|s| s.0) && real_run.iter().any(|s| s.1.position != real_run[0].1.position));
                            match &without_cutting {
                                None => without_cutting = Some(real_run.clone()),
                                Some(other) => cuts_differ += usize::from(cutting == 1 && diagonal && *other != real_run),
                            }
                            compare(
                                &mut failures,
                                &format!("type {ty:#x} {tile:?} path {index} step {step} destination {destination} start {start:?} travel {travel} footprint {footprint} cutting {cutting} diagonal {diagonal}"),
                                real_run,
                                port_run,
                            );
                        }
                    }
                }
            }
        }
    }

    // A head node on the map followed by one off it: vanilla reads through the null tile.
    let tile = inner_tiles(1)[0];
    let unit = unit_on(types[0], tile);
    let [x, y, z] = grid_of(tile);
    save_to_memory(unit + bfunit_offsets::DESTINATION, [(x + 2) * 64 + 32, y * 64 + 32, z * 16]);
    push_path(unit, tile, &[[0, 0, 0], [-1000, 0, 0]]);
    attach_move_object(unit, MOVE_MODE_PATH, true);
    let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
    let position: [i32; 3] = get_from_memory(unit + POSITION);
    if !BFMove(object).path_do_progress(16) || get_from_memory::<[i32; 3]>(unit + POSITION) != position {
        failures.push("a node off the map was not refused".to_string());
    }
    remove_unit(unit, tile);

    let exercised = format!(
        "moved {moves}, popped {pops}, finished {finishes}, cleared at once {cleared_at_once}, changed tiles {tile_changes}, turned {turns}, stalled {stalls}, cutting differed {cuts_differ}"
    );
    tracing::info!("{test_name}: {exercised}");
    if [moves, pops, finishes, cleared_at_once, tile_changes, turns, stalls, cuts_differ].contains(&0) {
        failures.push(format!("a branch was not exercised: {exercised}"));
    }
    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}

/// `BFMOVE_3D_SAVE_LOAD_LIVE`: `BF3DPathMove`'s `reset`, the bytes `save` writes, and what `load` reads and leaves
/// behind for the current and old layouts and truncated streams.
pub(crate) fn run_bfmove_path_3d_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_3D_SAVE_LOAD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let units = [bfunit_live_support::build_standalone_unit(0), bfunit_live_support::build_standalone_unit(0)];
    attach_vanilla_move_object(units[0].0, MOVE_MODE_3D_PATH);
    attach_move_object(units[1].0, MOVE_MODE_3D_PATH, true);
    let objects = units.map(|unit| get_from_memory::<u32>(unit.0 + bfunit_offsets::MOVE_OBJECT));
    let fill = |object: u32, seed: u32| {
        for (index, offset) in (move_offsets::START..move_offsets::NEW_STEP).step_by(4).enumerate() {
            save_to_memory(object + offset, seed.wrapping_mul(0x0101_0101).wrapping_add(index as u32));
        }
        save_to_memory(object + move_offsets::NEW_STEP, seed as u8);
    };
    let state = |object: u32| {
        let words: [u32; 8] = get_from_memory(object + move_offsets::START);
        (words, get_from_memory::<u8>(object + move_offsets::NEW_STEP))
    };

    compare(&mut failures, "as constructed", state(objects[0]), state(objects[1]));

    for seed in [0u32, 3, 0xff] {
        fill(objects[0], seed);
        fill(objects[1], seed);
        real::path_3d_reset(objects[0]);
        BFMove(objects[1]).path_3d_reset();
        compare(&mut failures, &format!("seed {seed} reset"), state(objects[0]), state(objects[1]));

        fill(objects[0], seed);
        io_redirect::begin_capture();
        let real_saved = real::path_3d_save(objects[0], 0);
        let real_bytes = io_redirect::end_capture();
        io_redirect::begin_capture();
        let port_saved = BFMove(objects[0]).path_3d_save(0);
        let port_bytes = io_redirect::end_capture();
        compare(&mut failures, &format!("seed {seed} save"), (real_saved, real_bytes.clone()), (port_saved, port_bytes));
        if real_bytes.len() != 33 {
            failures.push(format!("seed {seed}: saved {} bytes", real_bytes.len()));
        }

        for version in [0x54u32, 0x5f, 0x60, 0x65] {
            for cut in [0usize, 1, 3, 5, 9, 13, 32, 33] {
                let bytes = real_bytes[..cut.min(real_bytes.len())].to_vec();
                let load = |port: bool| {
                    let object = objects[usize::from(port)];
                    fill(object, seed ^ 0x5a);
                    save_to_memory(object + move_offsets::NEW_STEP, 0u8);
                    io_redirect::begin_replay(bytes.clone());
                    let result = if port { BFMove(object).path_3d_load(0, version) } else { real::path_3d_load(object, 0, version) };
                    let consumed = io_redirect::replay_position();
                    io_redirect::end_replay();
                    // The discarded words of an old layout must leave the state's words alone.
                    (result, consumed, state(object))
                };
                compare(&mut failures, &format!("seed {seed} version {version:#x} cut {cut} load"), load(false), load(true));
            }
        }
    }
    for unit in units {
        delete_move_object(unit.0);
        bfunit_live_support::destroy_standalone_unit(unit);
    }
    failures.truncate(20);
    finish_test(test_name, failures, failure_log)
}

/// `BFMOVE_UPDATE_POSITION_LIVE`: whole `updatePosition` ticks in each mode, vanilla movement against the ported, on
/// tiles with and without the 3D bit (which switches a path unit between the path and 3D modes).
pub(crate) fn run_bfmove_update_position_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_UPDATE_POSITION_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let paths: [&[[i32; 3]]; 3] = [&[[1, 0, 0], [2, 0, 0], [3, 0, 0]], &[[1, 1, 0], [1, 2, 0]], &[[0, 1, 0]]];
    let mut moved_in_mode = [0usize; 3];
    let mut switches = 0usize;
    for &ty in &types {
        for tile in inner_tiles(3) {
            for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH, MOVE_MODE_3D_PATH] {
                for path in paths {
                    for flag in [false, true] {
                        for (speed, elapsed) in [(40u32, 16u32), (40, 100), (400, 64), (1000, 64)] {
                            let run = |port: bool| {
                                let saved = flag_tiles(tile, path, flag);
                                let unit = unit_on(ty, tile);
                                save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
                                save_to_memory(unit + bfunit_offsets::SPEED, speed);
                                save_to_memory(unit + bfunit_offsets::MOVING, 1u8);
                                let [x, y, z] = grid_of(tile);
                                let &[dx, dy, dz] = path.last().unwrap_or(&[0, 0, 0]);
                                let end = [x + dx, y + dy, z + dz];
                                BFUnit(unit).set_grid_dest(end.as_ptr() as u32);
                                if mode != MOVE_MODE_FREE {
                                    push_path(unit, tile, path);
                                }
                                let start: [i32; 3] = get_from_memory(unit + POSITION);
                                let snapshots: Vec<Moved> = with_rand_seed(9, || {
                                    (0..16)
                                        .map(|_| {
                                            if port {
                                                BFUnit(unit).update_position(elapsed);
                                            } else {
                                                real_tick::update_position(unit, elapsed);
                                            }
                                            moved(unit, tile)
                                        })
                                        .collect()
                                });
                                remove_unit(unit, tile);
                                restore(saved);
                                (start, snapshots)
                            };
                            let ((start, real_run), (_, port_run)) = (run(false), run(true));
                            // Across the ground: `validatePosition` alone changes a unit's height. Only the first tick
                            // is sure to run in the mode the case set.
                            moved_in_mode[(mode - 1) as usize] += usize::from(real_run.first().is_some_and(|s| s.position[..2] != start[..2]));
                            switches += usize::from(real_run.iter().any(|s| s.mode != mode));
                            compare(&mut failures, &format!("type {ty:#x} {tile:?} mode {mode} path {path:?} flag {flag} speed {speed} elapsed {elapsed}"), real_run, port_run);
                        }
                    }
                }
            }
        }
    }
    if moved_in_mode.contains(&0) || switches == 0 {
        failures.push(format!("units that moved per mode: {moved_in_mode:?}, mode switches: {switches}"));
    }
    failures.truncate(8);
    finish_test(test_name, failures, failure_log)
}

const OBJECT_SLOT_SAVE: u32 = 0x4;
const OBJECT_SLOT_LOAD: u32 = 0x8;
const OBJECT_SLOT_GET_TYPE: u32 = 0xc;
const OBJECT_SLOT_UPDATE: u32 = 0x10;
const OBJECT_SLOT_RESET: u32 = 0x18;
const OBJECT_SLOT_DO_PROGRESS: u32 = 0x1c;

/// `BFMOVE_3D_VTABLE_LIVE`: `getType`, `reset`, `save` and `load` through the vtable of a factory-made `BF3DPathMove`
/// (plus `getType` on the folded `cls_0x6325e4` vtable), vanilla's bodies against the detours, over the current and old
/// layouts and truncated streams.
pub(crate) fn run_bfmove_path_3d_vtable_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_3D_VTABLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let unit = bfunit_live_support::build_standalone_unit(0);
    attach_vanilla_move_object(unit.0, MOVE_MODE_3D_PATH);
    let object: u32 = get_from_memory(unit.0 + bfunit_offsets::MOVE_OBJECT);
    let slot = |offset: u32| get_from_memory::<u32>(get_from_memory::<u32>(object) + offset);
    for (offset, expected) in [
        (OBJECT_SLOT_GET_TYPE, PATH_3D_GET_TYPE.address),
        (OBJECT_SLOT_RESET, PATH_3D_RESET.address),
        (OBJECT_SLOT_SAVE, PATH_3D_SAVE.address),
        (OBJECT_SLOT_LOAD, PATH_3D_LOAD.address),
        (OBJECT_SLOT_DO_PROGRESS, PATH_3D_DO_PROGRESS.address),
    ] {
        compare(&mut failures, &format!("slot {offset:#x}"), expected as u32, slot(offset));
    }
    let get_type = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(object, OBJECT_SLOT_GET_TYPE) };
    let real_type = unsafe { PATH_3D_GET_TYPE.vanilla()(object as *const u32) };
    compare(&mut failures, "getType port", real_type, BFMove(object).path_3d_get_type());
    compare(&mut failures, "getType hooked", real_type, unsafe { PATH_3D_GET_TYPE.hooked()(object as *const u32) });
    compare(&mut failures, "getType vtable", real_type, unsafe { get_type(object) });
    // Folded vtable `cls_0x6325e4` (slot +0x4 also points to `0x00492d7a`).
    let folded_obj = [get_module_base("zoo.exe") as u32 + 0x0023_25e4];
    let folded_ptr = folded_obj.as_ptr() as u32;
    let folded_slot: u32 = get_from_memory(get_from_memory::<u32>(folded_ptr) + 0x4);
    compare(&mut failures, "cls_0x6325e4 slot +0x4", PATH_3D_GET_TYPE.address as u32, folded_slot);
    let folded_call = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(folded_ptr, 0x4) };
    compare(&mut failures, "cls_0x6325e4 getType", real_type, unsafe { folded_call(folded_ptr) });

    let fill = |seed: u32| {
        for (index, offset) in (move_offsets::START..move_offsets::NEW_STEP).step_by(4).enumerate() {
            save_to_memory(object + offset, seed.wrapping_mul(0x0101_0101).wrapping_add(index as u32));
        }
        save_to_memory(object + move_offsets::NEW_STEP, seed as u8 & 0xfe);
    };
    let state = || (get_from_memory::<[u32; 8]>(object + move_offsets::START), get_from_memory::<u8>(object + move_offsets::NEW_STEP));
    let reset = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(object, OBJECT_SLOT_RESET) };
    let save = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(object, OBJECT_SLOT_SAVE) };
    let load = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(object, OBJECT_SLOT_LOAD) };

    for seed in [0u32, 3, 0xff] {
        let run_reset = |detoured: bool| {
            fill(seed);
            let call = || unsafe { reset(object) };
            if detoured { call() } else { with_vanilla_movement(call) }
            state()
        };
        compare(&mut failures, &format!("seed {seed} reset"), run_reset(false), run_reset(true));

        let run_save = |detoured: bool| {
            fill(seed);
            io_redirect::begin_capture();
            let call = || unsafe { save(object, 0) as u8 != 0 };
            let saved = if detoured { call() } else { with_vanilla_movement(call) };
            (saved, io_redirect::end_capture())
        };
        let real_save = run_save(false);
        compare(&mut failures, &format!("seed {seed} save"), real_save.clone(), run_save(true));
        if real_save.1.len() != 33 {
            failures.push(format!("seed {seed}: saved {} bytes", real_save.1.len()));
        }

        for version in [0x54u32, 0x5f, 0x60, 0x65] {
            for cut in [0usize, 1, 5, 13, 32, 33] {
                let bytes = real_save.1[..cut.min(real_save.1.len())].to_vec();
                let run_load = |detoured: bool| {
                    fill(seed ^ 0x5a);
                    io_redirect::begin_replay(bytes.clone());
                    let call = || unsafe { load(object, 0, version) as u8 != 0 };
                    let loaded = if detoured { call() } else { with_vanilla_movement(call) };
                    let consumed = io_redirect::replay_position();
                    io_redirect::end_replay();
                    (loaded, consumed, state())
                };
                compare(&mut failures, &format!("seed {seed} version {version:#x} cut {cut} load"), run_load(false), run_load(true));
            }
        }
    }
    delete_move_object(unit.0);
    bfunit_live_support::destroy_standalone_unit(unit);
    failures.truncate(20);
    finish_test(test_name, failures, failure_log)
}

/// `BFMOVE_VTABLE_LIVE`: the move classes' vtables on vanilla-made objects, vanilla's bodies against the detours:
/// `update` and `doProgress` over repeated steps in each mode, and the folded `load` that reads nothing.
pub(crate) fn run_bfmove_vtable_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_VTABLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let slot = |object: u32, offset: u32| get_from_memory::<u32>(get_from_memory::<u32>(object) + offset);

    for this in [0u32, 1, u32::MAX] {
        for (file, version) in [(0u32, 0u32), (u32::MAX, 0x65), (0x100, u32::MAX)] {
            let real = unsafe { MOVE_LOAD_NOTHING.vanilla()(this as *const u32, file, version) };
            let port = unsafe { MOVE_LOAD_NOTHING.hooked()(this as *const u32, file, version) };
            compare(&mut failures, &format!("load({this:#x}, {file:#x}, {version:#x})"), real, port);
        }
    }

    let paths: [&[[i32; 3]]; 4] = [&[], &[[0, 0, 0], [1, 0, 0], [2, 0, 0]], &[[0, 0, 0], [1, 1, 0], [1, 2, 0]], &[[0, 0, 0], [0, 1, 0]]];
    let mut moved_in_mode = [0usize; 3];
    let mut arrivals = 0usize;
    for &ty in &types {
        for tile in inner_tiles(3) {
            for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH, MOVE_MODE_3D_PATH] {
                for path in paths {
                    for (offset, step) in [(OBJECT_SLOT_UPDATE, 16u32), (OBJECT_SLOT_UPDATE, 400), (OBJECT_SLOT_DO_PROGRESS, 1), (OBJECT_SLOT_DO_PROGRESS, 48)] {
                        let run = |detoured: bool| {
                            let unit = unit_on(ty, tile);
                            save_to_memory(unit + bfunit_offsets::SPEED, 100u32);
                            save_to_memory(unit + bfunit_offsets::MOVING, 1u8);
                            save_to_memory(unit + bfunit_offsets::IGNORES_BLOCKING, 1u8);
                            let [x, y, z] = grid_of(tile);
                            let &[dx, dy, dz] = path.last().unwrap_or(&[0, 0, 0]);
                            let end = [x + dx, y + dy, z + dz];
                            BFUnit(unit).set_grid_dest(end.as_ptr() as u32);
                            if mode != MOVE_MODE_FREE {
                                push_path(unit, tile, path);
                            }
                            attach_vanilla_move_object(unit, mode);
                            let object: u32 = get_from_memory(unit + bfunit_offsets::MOVE_OBJECT);
                            let address = slot(object, offset);
                            let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(object, offset) };
                            let snapshots: Vec<(bool, Moved)> = with_rand_seed(9, || {
                                (0..8)
                                    .map(|_| {
                                        let call = || unsafe { method(object, step) };
                                        let answer = if detoured { call() } else { with_vanilla_movement(call) };
                                        // `update` answers nothing, and only the low byte of `doProgress`'s answer is defined.
                                        (offset == OBJECT_SLOT_DO_PROGRESS && answer as u8 != 0, moved(unit, tile))
                                    })
                                    .collect()
                            });
                            let slots = (address, slot(object, OBJECT_SLOT_LOAD));
                            remove_unit(unit, tile);
                            (slots, snapshots)
                        };
                        let ((slots, real_run), (_, port_run)) = (run(false), run(true));
                        let expected = match (offset, mode) {
                            (OBJECT_SLOT_UPDATE, _) => BFMOVE_UPDATE.address,
                            (_, MOVE_MODE_FREE) => FREE_DO_PROGRESS.address,
                            (_, MOVE_MODE_PATH) => PATH_DO_PROGRESS.address,
                            _ => PATH_3D_DO_PROGRESS.address,
                        } as u32;
                        if slots.0 != expected {
                            failures.push(format!("mode {mode} slot {offset:#x} holds {:#x}", slots.0));
                        }
                        let expected_load = if mode == MOVE_MODE_3D_PATH { PATH_3D_LOAD.address } else { MOVE_LOAD_NOTHING.address };
                        if slots.1 != expected_load as u32 {
                            failures.push(format!("mode {mode} load slot holds {:#x}", slots.1));
                        }
                        moved_in_mode[(mode - 1) as usize] += usize::from(real_run.first().map(|s| s.1.position) != real_run.last().map(|s| s.1.position));
                        arrivals += usize::from(real_run.iter().any(|s| s.0));
                        compare(&mut failures, &format!("type {ty:#x} {tile:?} mode {mode} path {path:?} slot {offset:#x} step {step}"), real_run, port_run);
                    }
                }
            }
        }
    }
    if moved_in_mode.contains(&0) || arrivals == 0 {
        failures.push(format!("units that moved per mode: {moved_in_mode:?}, true answers: {arrivals}"));
    }
    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}

/// The trap hits `BFMOVE_TRAP_LIVE` makes on purpose.
static DELIBERATE_TRAP_HITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Vanilla's calls on the port's move objects in this process. The battery checks this when it ends, so every shard
/// covers the tests it ran.
pub(crate) fn stray_trap_hits() -> u32 {
    bfunit_live_support::trap_hits().wrapping_sub(DELIBERATE_TRAP_HITS.load(std::sync::atomic::Ordering::Relaxed))
}

/// `BFMOVE_TRAP_LIVE`: no vanilla code has made a virtual call on one of the port's move objects, and each trap slot
/// takes the arguments of the method it stands for and only counts.
pub(crate) fn run_bfmove_trap_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMOVE_TRAP_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let before = bfunit_live_support::trap_hits();
    compare(&mut failures, "vanilla calls before this test", 0, before);

    let unit = bfunit_live_support::build_standalone_unit(0);
    attach_move_object(unit.0, MOVE_MODE_3D_PATH, true);
    let object: u32 = get_from_memory(unit.0 + bfunit_offsets::MOVE_OBJECT);
    unsafe {
        let nullary = |slot: u32| virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(object, slot)(object);
        let unary = |slot: u32| virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(object, slot)(object, 1);
        let answers = [
            unary(0x0),
            unary(0x4),
            virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(object, 0x8)(object, 0, 0x65),
            nullary(0xc),
            unary(0x10),
            nullary(0x14),
            nullary(0x18),
            unary(0x1c),
        ];
        compare(&mut failures, "trap answers", [0u32; 8], answers);
    }
    compare(&mut failures, "counted calls", before + 8, bfunit_live_support::trap_hits());
    DELIBERATE_TRAP_HITS.fetch_add(8, std::sync::atomic::Ordering::Relaxed);
    compare(&mut failures, "the object after the calls", Some((MOVE_MODE_3D_PATH, Vec::new(), 1)), object_state(unit.0));
    delete_move_object(unit.0);
    bfunit_live_support::destroy_standalone_unit(unit);
    finish_test(test_name, failures, failure_log)
}

/// `BFMOVE_FACTORY_AND_DTORS_LIVE`: compares `BFMoveFactory::create` (`0x00412eec`), `BFMove::~BFMove` (`0x004277aa`,
/// across all four move vtables), and `BFMoveFactory::~BFMoveFactory` (`0x0050293f`) between `.vanilla()`, the Rust
/// port, and `.hooked()`.
pub(crate) fn run_bfmove_factory_and_dtors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        bfmove::DESTRUCTOR_1 as BFMOVE_DESTRUCTOR_1,
        bfmovefactory::{CREATE as BFMOVEFACTORY_CREATE, DESTRUCTOR_1 as BFMOVEFACTORY_DESTRUCTOR_1},
        standalone::OPERATOR_NEW,
    };
    let test_name = "BFMOVE_FACTORY_AND_DTORS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let fake_unit: u32 = 0x1234_5670;
    let mut factory_buf = [base + 0x0023_22a4];
    let factory_ptr = factory_buf.as_mut_ptr() as *const u32;

    // 1. BFMoveFactory::create for kinds -1, 0, 1 (free), 2 (path), 3 (3D), 4
    for kind in [-1i32, 0, 1, 2, 3, 4] {
        let word_count = if kind == 3 { 13usize } else { 3usize };
        let snapshot = |ptr: u32| -> Option<Vec<u32>> {
            if ptr == 0 {
                return None;
            }
            let mut words: Vec<u32> = (0..word_count).map(|i| get_from_memory::<u32>(ptr + i as u32 * 4)).collect();
            if kind == 3 {
                // +0xc (BFMove padding) and +0x31..+0x33 (padding after new_step) are uninitialised in vanilla.
                words[3] = 0;
                words[12] &= 0xff;
            }
            Some(words)
        };
        let real_ptr = with_vanilla_movement(|| unsafe { BFMOVEFACTORY_CREATE.vanilla()(factory_ptr, fake_unit as *const u32, kind) as u32 });
        let port_ptr = unsafe { crate::bfunit::movement::bf_move_factory_create(factory_ptr as u32, fake_unit, kind) };
        let hooked_ptr = unsafe { BFMOVEFACTORY_CREATE.hooked()(factory_ptr, fake_unit as *const u32, kind) as u32 };
        let (real_snap, port_snap, hooked_snap) = (snapshot(real_ptr), snapshot(port_ptr), snapshot(hooked_ptr));
        compare(&mut failures, &format!("create({kind}) real vs port"), real_snap.clone(), port_snap);
        compare(&mut failures, &format!("create({kind}) real vs hooked"), real_snap, hooked_snap);

        // Delete created objects with flags=1 through vtable slot 0 (real via .vanilla(), others via .hooked()).
        if real_ptr != 0 {
            with_vanilla_movement(|| unsafe {
                let dtor: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(real_ptr, 0);
                let ret = dtor(real_ptr, 1);
                compare(&mut failures, &format!("create({kind}) real delete ret"), real_ptr, ret);
            });
        }
        if port_ptr != 0 {
            let ret = unsafe { BFMOVE_DESTRUCTOR_1.hooked()(port_ptr as *const u32, 1) as u32 };
            compare(&mut failures, &format!("create({kind}) port delete ret"), port_ptr, ret);
        }
        if hooked_ptr != 0 {
            let ret = unsafe {
                let dtor: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(hooked_ptr, 0);
                dtor(hooked_ptr, 1)
            };
            compare(&mut failures, &format!("create({kind}) hooked delete ret"), hooked_ptr, ret);
        }
    }

    // 2. BFMove::~BFMove (flags=0) across all 4 vtables that share 0x004277aa
    for (name, vt_rva) in [
        ("BFMove", 0x0023_2184u32),
        ("BFFreeMove", 0x0023_2144),
        ("BFPathMove", 0x0023_2164),
        ("BF3DPathMove", 0x0023_0d08),
    ] {
        let a = [base + vt_rva, fake_unit, 0, 0];
        let mut b = a;
        let c = a;
        let ret_a = with_vanilla_movement(|| unsafe { BFMOVE_DESTRUCTOR_1.vanilla()(a.as_ptr(), 0) as u32 });
        let ret_b = unsafe { crate::bfunit::movement::destroy_bf_move(b.as_mut_ptr() as u32, 0) };
        let ret_c = unsafe {
            let dtor: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(c.as_ptr() as u32, 0);
            dtor(c.as_ptr() as u32, 0)
        };
        compare(&mut failures, &format!("~{name}(0) ret real"), a.as_ptr() as u32, ret_a);
        compare(&mut failures, &format!("~{name}(0) ret port"), b.as_ptr() as u32, ret_b);
        compare(&mut failures, &format!("~{name}(0) ret hooked"), c.as_ptr() as u32, ret_c);
        compare(&mut failures, &format!("~{name}(0) words real vs port"), a, b);
        compare(&mut failures, &format!("~{name}(0) words real vs hooked"), a, c);
    }

    // 3. BFMoveFactory::~BFMoveFactory (flags=0 and flags=1)
    let fa = [0xDEAD_BEEFu32];
    let mut fb = fa;
    let fc = fa;
    let ra = with_vanilla_movement(|| unsafe { BFMOVEFACTORY_DESTRUCTOR_1.vanilla()(fa.as_ptr(), 0) as u32 });
    let rb = unsafe { crate::bfunit::movement::destroy_bf_move_factory(fb.as_mut_ptr() as u32, 0) };
    let rc = unsafe { BFMOVEFACTORY_DESTRUCTOR_1.hooked()(fc.as_ptr(), 0) as u32 };
    compare(&mut failures, "~BFMoveFactory(0) ret real", fa.as_ptr() as u32, ra);
    compare(&mut failures, "~BFMoveFactory(0) ret port", fb.as_ptr() as u32, rb);
    compare(&mut failures, "~BFMoveFactory(0) ret hooked", fc.as_ptr() as u32, rc);
    compare(&mut failures, "~BFMoveFactory(0) words real vs port", fa, fb);
    compare(&mut failures, "~BFMoveFactory(0) words real vs hooked", fa, fc);

    let heap_a = unsafe { OPERATOR_NEW.original()(4) } as u32;
    let heap_b = unsafe { OPERATOR_NEW.original()(4) } as u32;
    save_to_memory(heap_a, base + 0x0023_22a4);
    save_to_memory(heap_b, base + 0x0023_22a4);
    let hra = with_vanilla_movement(|| unsafe { BFMOVEFACTORY_DESTRUCTOR_1.vanilla()(heap_a as *const u32, 1) as u32 });
    let hrb = unsafe {
        let dtor: unsafe extern "thiscall" fn(u32, u8) -> u32 = virtual_method(heap_b, 0);
        dtor(heap_b, 1)
    };
    compare(&mut failures, "~BFMoveFactory(1) ret real", heap_a, hra);
    compare(&mut failures, "~BFMoveFactory(1) ret hooked", heap_b, hrb);

    finish_test(test_name, failures, failure_log)
}
