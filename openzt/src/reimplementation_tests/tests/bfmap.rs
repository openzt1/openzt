//! Compares `BFMap`'s movement rules (production file `openzt/src/bfmap.rs`) against vanilla. The "real" pole runs the
//! pre-detour body through `bfmap::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `BFMAP_DETOURS_ENABLED`: every detour is installed.
//! - `BFMAP_LIVE`: `getCollision` for every occupant of sampled live tiles, and `validateNotBlocked` and `validate`
//!   for steps in all eight directions (and the zero step) from sampled interior tiles of the live map, for live
//!   animals and guests, with and without the tank rule. Interior tiles only: vanilla faults on a corner-cut
//!   neighbour that is off the map, and its `validate` does not bounds-check the origin.

use std::io::Write;

use openzt_detour::generated::bfmap::{GET_COLLISION, VALIDATE, VALIDATE_NOT_BLOCKED};
use tracing::error;

use crate::bfentity::geometry::{tile_at, world_map};
use crate::bfmap::{live_support as bfmap_live_support, test_real as real};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::util::{function_at, get_from_memory};
use crate::zoostatus::globals::raw_globals::{ANIMAL_TYPE_CHECK_RVA, GUEST_TYPE_CHECK_RVA};

const MAX_FAILURES: usize = 40;
const UNIT_TYPE: u32 = 0x128;
const UNIT_POS_X: u32 = 0x114;
const UNIT_POS_Y: u32 = 0x118;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const OCCUPANTS: u32 = 4;
const OFFSETS: [(i32, i32); 9] = [(0, 0), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

pub(crate) fn run_bfmap_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMAP_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = bfmap_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

/// Up to `limit` units of the kind `type_check_rva` selects, as `(unit, tile x, tile y)`.
pub(super) fn live_units(limit: usize, type_check_rva: u32) -> Vec<(u32, i32, i32)> {
    let world = globals().ztworldmgr();
    let type_arg = get_module_base("zoo.exe") as u32 + type_check_rva;
    let mut units = Vec::new();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() && units.len() < limit {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity == 0 {
            continue;
        }
        let ty: u32 = get_from_memory(entity + UNIT_TYPE);
        if ty == 0 {
            continue;
        }
        let vtable: u32 = get_from_memory(ty);
        let check = unsafe { function_at::<extern "thiscall" fn(u32, u32) -> bool>(get_from_memory::<u32>(vtable + 0x1c)) };
        if check(ty, type_arg) {
            units.push((entity, get_from_memory::<i32>(entity + UNIT_POS_X) >> 6, get_from_memory::<i32>(entity + UNIT_POS_Y) >> 6));
        }
    }
    units
}

fn port_collision(map: u32, unit: u32, entity: u32, position: &[i32; 3], tile: u32) -> bool {
    unsafe { GET_COLLISION.hooked()(map as *const u32, unit as *const u32, entity as *const u32, position.as_ptr(), tile as *const u32) }
}

fn port_validate_not_blocked(map: u32, from: &[i32; 3], to: &[i32; 3], unit: u32) -> u32 {
    unsafe { VALIDATE_NOT_BLOCKED.hooked()(map as *const u32, from.as_ptr(), to.as_ptr(), unit as *const i32) }
}

fn port_validate(map: u32, from: &[i32; 3], to: &[i32; 3], unit: u32, tank: bool) -> u32 {
    unsafe { VALIDATE.hooked()(map as *const u32, from.as_ptr(), to.as_ptr(), unit as *const i32, i8::from(tank)) }
}

pub(crate) fn run_bfmap_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMAP_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), failures, failure_log);
    };
    let in_tank = |&(_, x, y): &(u32, i32, i32)| {
        let tile = tile_at(map, x, y);
        tile != 0 && get_from_memory::<u8>(tile + 0x85) & 0x20 != 0
    };
    // Up to three units standing in a tank, then ordinary ones.
    let mut candidates = live_units(400, ANIMAL_TYPE_CHECK_RVA);
    candidates.extend(live_units(400, GUEST_TYPE_CHECK_RVA));
    let (tank_units, dry_units): (Vec<_>, Vec<_>) = candidates.into_iter().partition(in_tank);
    let tank_unit_total = tank_units.len();
    let mut units: Vec<_> = tank_units.into_iter().take(3).collect();
    let tank_units_used = units.len();
    units.extend(dry_units.into_iter().take(4));
    if units.is_empty() {
        return finish_test(&format!("{test_name} (skipped: no live units)"), failures, failure_log);
    }
    let (width, height): (i32, i32) = (get_from_memory(map + MAP_WIDTH), get_from_memory(map + MAP_HEIGHT));
    let mut count = 0usize;
    let mut blocked_steps = 0usize;
    let mut occupied_tiles = 0usize;
    let mut tank_tiles = 0usize;
    let mut tank_collisions = 0usize;
    let mut tank_tile_total = 0usize;
    for y in 0..height {
        for x in 0..width {
            let tile = tile_at(map, x, y);
            if tile != 0 && get_from_memory::<u8>(tile + 0x85) & 0x20 != 0 {
                tank_tile_total += 1;
            }
        }
    }
    for &(unit, _, _) in &units {
        for y in (1..height - 1).step_by(2) {
            for x in (1..width - 1).step_by(2) {
                let from_tile = tile_at(map, x, y);
                if from_tile == 0 {
                    continue;
                }
                let occupants: [u32; 4] = std::array::from_fn(|slot| get_from_memory(from_tile + OCCUPANTS + slot as u32 * 4));
                if get_from_memory::<u8>(from_tile + 0x85) & 0x20 != 0 {
                    tank_tiles += 1;
                }
                if occupants != [0; 4] {
                    occupied_tiles += 1;
                }
                for entity in occupants.into_iter().filter(|&entity| entity != 0) {
                    for z in [-2, 0, 3, 9] {
                        let position = [x, y, z];
                        compare(&mut failures, &format!("getCollision unit {unit:#x} entity {entity:#x} tile ({x},{y}) z {z}"), real::get_collision(map, unit, entity, &position, from_tile), port_collision(map, unit, entity, &position, from_tile));
                        tank_collisions += usize::from(get_from_memory::<u8>(from_tile + 0x85) & 0x20 != 0);
                        count += 1;
                    }
                }
                for (dx, dy) in OFFSETS {
                    let (from, to) = ([x, y, 0], [x + dx, y + dy, 0]);
                    let label = format!("unit {unit:#x} ({x},{y}) step ({dx},{dy})");
                    let (a, b) = (real::validate_not_blocked(map, &from, &to, unit), port_validate_not_blocked(map, &from, &to, unit));
                    compare(&mut failures, &format!("validateNotBlocked {label}"), a, b);
                    blocked_steps += usize::from(a == 0);
                    for tank in [false, true] {
                        compare(&mut failures, &format!("validate tank {tank} {label}"), real::validate(map, &from, &to, unit, tank), port_validate(map, &from, &to, unit, tank));
                        count += 1;
                    }
                    count += 1;
                }
            }
        }
    }
    finish_test(&format!("{test_name} ({count} cases over {} units, {occupied_tiles} occupied tiles, {blocked_steps} blocked steps, {tank_units_used} of {tank_unit_total} in-tank units used, {tank_tile_total} tank tiles on the map, {tank_tiles} sampled, {tank_collisions} getCollision cases on them)", units.len()), failures, failure_log)
}
