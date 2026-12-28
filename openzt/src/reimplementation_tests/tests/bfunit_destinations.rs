//! `BFUnit` live comparison of destinations, path requests, facing and `teleport` against the real bodies, on twin
//! animals over live tiles (production file `openzt/src/bfunit/destinations.rs`).

use std::mem::{offset_of, size_of};

use openzt_detour::generated::bfentity::GET_TILE as BFENTITY_GET_TILE;

use super::bfunit_lifecycle::{attach_move_object, move_object_state};
use super::real_unit::{flush_path_failure_cache, owned_ambient_state, build_unit, destroy_unit, live_animal_types, place_at, sample_tiles, with_rand_seed};
use crate::bfbehaviorset::live_support::bind as bind_behavior_set;
use crate::bfgoal::BFCogGoal;
use crate::bfunit::{bfunit_offsets, live_support::real_destinations as real, BFUnit, MOVE_MODE_3D_PATH, MOVE_MODE_FREE, MOVE_MODE_PATH};
use crate::globals::globals;
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztaimgr::live_support::TargetList;

const POSITION: u32 = 0x114;
const ROTATION: u32 = 0x12c;
const NO_POSITION: u32 = 0x0063_9370;

fn destination(unit: u32) -> [i32; 3] {
    get_from_memory(unit + bfunit_offsets::DESTINATION)
}

fn position(unit: u32) -> [i32; 3] {
    get_from_memory(unit + POSITION)
}

/// The cog goal as two twins can be compared on it: the target name's contents and capacity, then the other words
/// without the owner, the goal allocations reduced to whether they are set and the padding after the done flags
/// dropped. Heap addresses have no fixed range, so no word is judged a pointer by its value.
pub(super) fn cog_goal(unit: u32) -> (Vec<u8>, u32, Vec<u32>) {
    let base = unit + bfunit_offsets::COG_GOAL;
    let name = offset_of!(BFCogGoal, target_name) as u32;
    let goals = [offset_of!(BFCogGoal, goal) as u32, offset_of!(BFCogGoal, sub_goal) as u32];
    let [begin, _, capacity_end]: [u32; 3] = get_from_memory(base + name);
    let words = (0..size_of::<BFCogGoal>() as u32)
        .step_by(4)
        .filter(|&offset| !(name..name + 12).contains(&offset) && offset != offset_of!(BFCogGoal, owner) as u32)
        .map(|offset| {
            let word: u32 = get_from_memory(base + offset);
            if goals.contains(&offset) {
                u32::from(word != 0)
            } else if offset == offset_of!(BFCogGoal, done) as u32 {
                word & 0xffff
            } else {
                word
            }
        })
        .collect();
    (object_bytes(base + name), capacity_end - begin, words)
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn tile_pointers(count: usize) -> Vec<((u32, u32), u32)> {
    let world = globals().ztworldmgr();
    sample_tiles(count).into_iter().map(|tile| (tile, world.get_tile_ptr(tile.0, tile.1))).collect()
}

/// `BFUNIT_DESTINATION_SETTERS_LIVE`: the setters, `getDestTile`, facing and `setMoveTarget`.
pub(crate) fn run_bfunit_destination_setters_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_DESTINATION_SETTERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    // `setWorldDest` resets a move object: a `BF3DPathMove` raises its flag byte, the others ignore it.
    for &ty in &types {
        for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH, MOVE_MODE_3D_PATH] {
            for (name, set_real) in [("setWorldDest", real::set_world_dest as fn(u32, u32)), ("setWorldDest copy", real::set_world_dest_copy)] {
                let (a, b) = (build_unit(ty), build_unit(ty));
                for (unit, port) in [(a, false), (b, true)] {
                    attach_move_object(unit, mode, port);
                    if mode == MOVE_MODE_3D_PATH {
                        save_to_memory(get_from_memory::<u32>(unit + bfunit_offsets::MOVE_OBJECT) + 0x30, 0u8);
                    }
                }
                let target = [200i32, 300, 16];
                set_real(a, target.as_ptr() as u32);
                BFUnit(b).set_world_dest(target.as_ptr() as u32);
                compare(&mut failures, &format!("{name} mode {mode} destination"), destination(a), destination(b));
                compare(&mut failures, &format!("{name} mode {mode} move object"), move_object_state(a), move_object_state(b));
                if mode == MOVE_MODE_3D_PATH && move_object_state(a).map(|state| state.2) != Some(1) {
                    failures.push(format!("{name}: the 3D move object was not reset"));
                }
                destroy_unit(a);
                destroy_unit(b);
            }
        }
    }
    let tiles = tile_pointers(10);
    let world = globals().ztworldmgr();
    let (width, height) = (world.map_x_size as i32 * 64, world.map_y_size as i32 * 64);
    for ty in types {
        let (a, b) = (build_unit(ty), build_unit(ty));
        let port = BFUnit(b);
        for speed in [0u32, 7, u32::MAX] {
            real::set_speed(a, speed);
            port.set_speed(speed);
            compare(&mut failures, "setSpeed", get_from_memory::<u32>(a + bfunit_offsets::SPEED), get_from_memory(b + bfunit_offsets::SPEED));
        }
        for world_position in [[0, 0, 0], [-63, -64, 5], [65, 127, -16], [width - 1, height - 1, 0], [width, 0, 0], [0, height, 0]] {
            let source = world_position;
            for (name, set_real, set_port) in [
                ("setWorldDest", real::set_world_dest as fn(u32, u32), BFUnit::set_world_dest as fn(BFUnit, u32)),
                ("setWorldDest copy", real::set_world_dest_copy, BFUnit::set_world_dest),
                ("setGridDest", real::set_grid_dest, BFUnit::set_grid_dest),
            ] {
                set_real(a, source.as_ptr() as u32);
                set_port(port, source.as_ptr() as u32);
                compare(&mut failures, &format!("{name} {source:?}"), destination(a), destination(b));
                compare(&mut failures, &format!("getDestTile after {name} {source:?}"), real::get_dest_tile(a), port.get_dest_tile());
            }
        }
        for &(coords, tile) in &tiles {
            real::set_dest_tile(a, tile);
            port.set_dest_tile(tile);
            compare(&mut failures, &format!("setDestTile {coords:?}"), destination(a), destination(b));
            compare(&mut failures, &format!("getDestTile {coords:?}"), real::get_dest_tile(a), port.get_dest_tile());
        }
        real::set_dest_tile(a, 0);
        port.set_dest_tile(0);
        compare(&mut failures, "setDestTile null", destination(a), destination(b));

        for &(from, _) in &tiles {
            place_at(a, from);
            place_at(b, from);
            for &(to, tile) in &tiles {
                let rotation = |unit: u32| get_from_memory::<u32>(unit + ROTATION);
                real::face_toward_tile(a, tile as i32);
                port.face_toward_tile(tile as i32);
                compare(&mut failures, &format!("faceTowardTile {from:?} -> {to:?}"), rotation(a), rotation(b));
                real::face_away_from_tile(a, tile);
                port.face_away_from_tile(tile as i32);
                compare(&mut failures, &format!("faceAwayFromTile {from:?} -> {to:?}"), rotation(a), rotation(b));
                let other = build_unit(ty);
                place_at(other, to);
                real::face_toward_entity(a, other);
                port.face_toward_entity(other);
                compare(&mut failures, &format!("faceTowardEntity {from:?} -> {to:?}"), rotation(a), rotation(b));
                destroy_unit(other);
            }
        }
        real::face_toward_tile(a, 0);
        port.face_toward_tile(0);
        real::face_toward_entity(a, 0);
        port.face_toward_entity(0);

        let held = |unit: u32| {
            let begin: u32 = get_from_memory(unit + bfunit_offsets::MOVE_TARGET_BEGIN);
            (
                object_bytes(unit + bfunit_offsets::MOVE_TARGET_BEGIN),
                get_from_memory::<u32>(unit + bfunit_offsets::MOVE_TARGET_CAPACITY) - begin,
            )
        };
        for name in ["surface", "surface", "0", "dive", "", "a much longer target name than eight bytes", "rise", "level", "floor"] {
            let text = VanillaString::new(name);
            real::set_move_target(a, text.as_ptr() as u32);
            port.set_move_target(text.as_ptr() as u32);
            compare(&mut failures, &format!("setMoveTarget {name:?}"), held(a), held(b));
            compare(&mut failures, &format!("setMoveTarget {name:?} cog goal"), cog_goal(a), cog_goal(b));
        }
        // The held string handed back to itself.
        real::set_move_target(a, a + bfunit_offsets::MOVE_TARGET_BEGIN);
        port.set_move_target(b + bfunit_offsets::MOVE_TARGET_BEGIN);
        compare(&mut failures, "setMoveTarget self", held(a), held(b));
        destroy_unit(a);
        destroy_unit(b);
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_GO_TO_DEST_LIVE`: the four `goToDest` entries with and without a destination, finished and free-moving.
pub(crate) fn run_bfunit_go_to_dest_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_GO_TO_DEST_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(3);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tile = sample_tiles(1)[0];
    let walk = VanillaString::new("bWalk");
    let none: [i32; 3] = get_from_memory(NO_POSITION);
    let (mut changed, mut started) = (0usize, 0usize);
    for ty in types {
        for has_destination in [false, true] {
            for finished in [0u8, 1] {
                for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH] {
                    for (variant, argument) in [(0, 0u32), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1), (3, 0), (3, 1)] {
                        let label = format!("type {ty:#x} dest={has_destination} finished={finished} mode={mode} variant={variant} arg={argument}");
                        let (a, b) = (build_unit(ty), build_unit(ty));
                        for unit in [a, b] {
                            // Only a bound behavior set can load a script, so `finished == 0` covers a started set.
                            if finished == 0 {
                                bind_behavior_set(unit + 0x14, unit);
                            }
                            place_at(unit, tile);
                            save_to_memory(unit + bfunit_offsets::DESTINATION, if has_destination { [200, 300, 0] } else { none });
                            save_to_memory(unit + bfunit_offsets::FINISHED, finished);
                            save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
                        }
                        let force = argument as i8;
                        let before = owned_ambient_state(a);
                        flush_path_failure_cache();
                        let real_answer = with_rand_seed(11, || match variant {
                            0 => real::go_to_dest(a, walk.as_ptr() as u32, 1, force),
                            1 => real::go_to_dest_moving(a, argument != 0, 1),
                            2 => real::go_to_dest_sub_named(a, walk.as_ptr() as u32, 1, force),
                            _ => real::go_to_dest_sub(a, argument),
                        });
                        let port = BFUnit(b);
                        flush_path_failure_cache();
                        let port_answer = with_rand_seed(11, || match variant {
                            0 => port.go_to_dest(walk.as_ptr() as u32, 1, force as u8),
                            1 => port.go_to_dest_moving(argument != 0, 1),
                            2 => port.go_to_dest_sub_named(walk.as_ptr() as u32, 1, force as u8),
                            _ => port.go_to_dest_sub(argument != 0),
                        });
                        compare(&mut failures, &format!("{label} answer"), real_answer, port_answer);
                        compare(&mut failures, &format!("{label} behavior set"), owned_ambient_state(a), owned_ambient_state(b));
                        compare(&mut failures, &format!("{label} cog goal"), cog_goal(a), cog_goal(b));
                        changed += usize::from(owned_ambient_state(a) != before);
                        started += usize::from(real_answer);
                        destroy_unit(a);
                        destroy_unit(b);
                    }
                }
            }
        }
    }
    if changed == 0 || started == 0 {
        failures.push(format!("behavior sets changed: {changed}, started: {started}"));
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_GET_PATH_LIVE`: `getPath` by position and by tile between live tiles, path-moving and free-moving.
pub(crate) fn run_bfunit_get_path_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_GET_PATH_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tiles = tile_pointers(6);
    let none: [i32; 3] = get_from_memory(NO_POSITION);
    let mut found = 0usize;
    for ty in types {
        for &(from, _) in &tiles {
            for &(to, tile) in &tiles {
                for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH] {
                    for by_tile in [false, true] {
                        let label = format!("type {ty:#x} {from:?} -> {to:?} mode={mode} byTile={by_tile}");
                        let (a, b) = (build_unit(ty), build_unit(ty));
                        for unit in [a, b] {
                            place_at(unit, from);
                            save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
                        }
                        let grid: [i32; 3] = get_from_memory(tile + std::mem::offset_of!(crate::ztmapview::BFTile, pos) as u32);
                        flush_path_failure_cache();
                        let real_answer = with_rand_seed(5, || if by_tile { real::get_path_to_tile(a, tile, false) } else { real::get_path(a, grid.as_ptr() as u32, 0) });
                        let port = BFUnit(b);
                        flush_path_failure_cache();
                        let port_answer = with_rand_seed(5, || if by_tile { port.get_path_to_tile(tile, false) } else { port.get_path(grid.as_ptr() as u32, 0) });
                        compare(&mut failures, &format!("{label} answer"), real_answer, port_answer);
                        compare(&mut failures, &format!("{label} path"), TargetList::of_unit(a).positions(), TargetList::of_unit(b).positions());
                        compare(&mut failures, &format!("{label} destination"), destination(a), destination(b));
                        found += usize::from(real_answer);
                        destroy_unit(a);
                        destroy_unit(b);
                    }
                }
            }
        }
        let (a, b) = (build_unit(ty), build_unit(ty));
        compare(&mut failures, "getPath none", real::get_path(a, none.as_ptr() as u32, 0), BFUnit(b).get_path(none.as_ptr() as u32, 0));
        destroy_unit(a);
        destroy_unit(b);
    }
    if found == 0 {
        failures.push("no path was found".to_string());
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_TELEPORT_LIVE`: `teleport` between live tiles. The unit is taken off the destination tile again before it
/// is destroyed.
pub(crate) fn run_bfunit_teleport_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_TELEPORT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tiles = tile_pointers(6);
    for ty in types {
        for &(from, _) in &tiles {
            for &(to, tile) in &tiles {
                let run = |port: bool| {
                    let unit = build_unit(ty);
                    place_at(unit, from);
                    let units_on = |tile: u32| crate::vanilla_list::nodes(get_from_memory(tile)).count();
                    let before = units_on(tile);
                    let answer = if port { BFUnit(unit).teleport(tile) } else { real::teleport(unit, tile) };
                    let own = unsafe { BFENTITY_GET_TILE.hooked()(unit as *const u32) } as u32;
                    let state = (answer, position(unit), units_on(tile) - before, own == tile, get_from_memory::<u8>(unit + bfunit_offsets::MOVING));
                    crate::vanilla_list::remove_matching(get_from_memory(tile), unit);
                    destroy_unit(unit);
                    state
                };
                compare(&mut failures, &format!("type {ty:#x} teleport {from:?} -> {to:?}"), run(false), run(true));
            }
        }
        let (a, b) = (build_unit(ty), build_unit(ty));
        compare(&mut failures, "teleport null", real::teleport(a, 0), BFUnit(b).teleport(0));
        destroy_unit(a);
        destroy_unit(b);
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}
