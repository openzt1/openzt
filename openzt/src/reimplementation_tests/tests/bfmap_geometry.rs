//! Compares `BFMap`'s and `BFTile`'s pure geometry queries (production file `openzt/src/bfmap.rs`) against vanilla.
//! Each case runs three poles: vanilla's own body through `.vanilla()`, the Rust function called directly, and the
//! address through `.hooked()` (the detour glue).
//!
//! - `BFMAP_GEOMETRY_FIXTURE`: a small standalone map and tiles at extreme positions, every pair of tiles through
//!   `getDirection`, `getNearestDirection`, `distanceCartesian`, `distanceCartesianSquared` and `areNeighbors`; every
//!   tile and direction through `getTileAt` and `getNeighbor`; offsets through the two offset-based direction queries
//!   (a dense grid, then a pseudo-random sweep out to the `i32` limits); `isCloseDirection`; `getTurningDirection` over a
//!   fixture unit; and every slope byte through `isGentlySloped` and `getCornerElevation`.
//! - `BFMAP_GEOMETRY_LIVE`: the same tile queries over every tile of the live map, and `getTurningDirection` for live
//!   units.

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfmap::{
        ARE_NEIGHBORS, DISTANCE_CARTESIAN, DISTANCE_CARTESIAN_SQUARED, GET_DIRECTION_0, GET_DIRECTION_1, GET_NEAREST_DIRECTION_0, GET_NEAREST_DIRECTION_1, GET_NEIGHBOR_0,
        GET_TILE_AT, GET_TURNING_DIRECTION, IS_CLOSE_DIRECTION,
    },
    bftile::{GET_CORNER_ELEVATION, IS_GENTLY_SLOPED},
};

use super::bfmap::live_units;
use crate::bfentity::geometry::world_map;
use crate::bfmap;
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};
use crate::zoostatus::globals::raw_globals::{ANIMAL_TYPE_CHECK_RVA, GUEST_TYPE_CHECK_RVA};

const MAX_FAILURES: usize = 40;
const TILE_SIZE: usize = 0x8c;
const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const TILE_Z: u32 = 0x3c;
const TILE_SLOPE: u32 = 0x81;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const UNIT_POS_X: u32 = 0x114;
const UNIT_POS_Y: u32 = 0x118;
const UNIT_FOOTPRINT_AREA: u32 = 0x150;

#[repr(C, align(4))]
#[derive(Clone)]
struct Tile([u8; TILE_SIZE]);

impl Tile {
    fn at(x: i32, y: i32, z: i32) -> Self {
        let mut tile = Tile([0; TILE_SIZE]);
        tile.set(TILE_X, x);
        tile.set(TILE_Y, y);
        tile.set(TILE_Z, z);
        tile
    }

    fn set(&mut self, offset: u32, value: i32) {
        self.0[offset as usize..offset as usize + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn address(&self) -> u32 {
        self.0.as_ptr() as u32
    }
}

/// A map header and tile array holding only what `getTileAt`/`getNeighbor` read: the width and height (`+0x2c`,
/// `+0x30`) and the tile array pointer (`+0x38`).
struct Grid {
    // fake-size-ok: the queries under test read only +0x2c, +0x30 and +0x38 of the map.
    header: Vec<u32>,
    tiles: Vec<Tile>,
    width: i32,
    height: i32,
}

impl Grid {
    fn new(width: i32, height: i32) -> Self {
        let tiles: Vec<Tile> = (0..height).flat_map(|y| (0..width).map(move |x| Tile::at(x, y, 0))).collect();
        let mut header = vec![0u32; 0x20];
        header[(MAP_WIDTH / 4) as usize] = width as u32;
        header[(MAP_HEIGHT / 4) as usize] = height as u32;
        header[0x38 / 4] = tiles.as_ptr() as u32;
        Grid { header, tiles, width, height }
    }

    fn map(&self) -> u32 {
        self.header.as_ptr() as u32
    }

    fn tile(&self, x: i32, y: i32) -> u32 {
        self.tiles[(y * self.width + x) as usize].address()
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, vanilla: T, port: T, hooked: T) {
    if failures.len() >= MAX_FAILURES {
        return;
    }
    if vanilla != port {
        failures.push(format!("{label}: vanilla={vanilla:?} port={port:?}"));
    } else if vanilla != hooked {
        failures.push(format!("{label}: vanilla={vanilla:?} hooked={hooked:?}"));
    }
}

struct Xorshift(u32);

impl Xorshift {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// A signed value with a random magnitude of up to `bits` bits.
    fn signed(&mut self, bits: u32) -> i32 {
        let magnitude = self.next() >> (32 - bits.max(1));
        if self.next() & 1 == 0 { magnitude as i32 } else { (magnitude as i32).wrapping_neg() }
    }
}

fn check_tile_pair(failures: &mut Vec<String>, map: u32, a: u32, b: u32) {
    let label = |name: &str| format!("{name}({a:#x}, {b:#x})");
    compare(
        failures,
        &label("getDirection"),
        unsafe { GET_DIRECTION_0.vanilla()(a as i32, b as i32) },
        bfmap::tile_direction(a, b),
        unsafe { GET_DIRECTION_0.hooked()(a as i32, b as i32) },
    );
    compare(
        failures,
        &label("getNearestDirection"),
        unsafe { GET_NEAREST_DIRECTION_0.vanilla()(map, 0, a as i32, b as i32) },
        bfmap::nearest_tile_direction(a, b),
        unsafe { GET_NEAREST_DIRECTION_0.hooked()(map, 0, a as i32, b as i32) },
    );
    compare(
        failures,
        &label("distanceCartesian"),
        unsafe { DISTANCE_CARTESIAN.vanilla()(map, 0, a as *const i32, b as *const i32) },
        bfmap::distance_cartesian(a, b),
        unsafe { DISTANCE_CARTESIAN.hooked()(map, 0, a as *const i32, b as *const i32) },
    );
    compare(
        failures,
        &label("distanceCartesianSquared"),
        unsafe { DISTANCE_CARTESIAN_SQUARED.vanilla()(map as *const u32, a as *const u32, b as *const u32) },
        bfmap::distance_cartesian_squared(a, b),
        unsafe { DISTANCE_CARTESIAN_SQUARED.hooked()(map as *const u32, a as *const u32, b as *const u32) },
    );
    compare(
        failures,
        &label("areNeighbors"),
        unsafe { ARE_NEIGHBORS.vanilla()(map as *const u32, a as *const u32, b as *const u32) },
        bfmap::are_neighbors(a, b),
        unsafe { ARE_NEIGHBORS.hooked()(map as *const u32, a as *const u32, b as *const u32) },
    );
}

fn check_tile_queries(failures: &mut Vec<String>, map: u32, tile: u32, directions: &[u32]) {
    for &direction in directions {
        compare(
            failures,
            &format!("getNeighbor({tile:#x}, {direction})"),
            unsafe { GET_NEIGHBOR_0.vanilla()(map as *const u32, tile as *const u32, direction) },
            bfmap::get_neighbor(map, tile, direction),
            unsafe { GET_NEIGHBOR_0.hooked()(map as *const u32, tile as *const u32, direction) },
        );
    }
}

fn check_tile_at(failures: &mut Vec<String>, map: u32, x: i32, y: i32) {
    compare(
        failures,
        &format!("getTileAt({x}, {y})"),
        unsafe { GET_TILE_AT.vanilla()(map as *const u32, x, y) } as u32,
        bfmap::get_tile_at(map, x, y),
        unsafe { GET_TILE_AT.hooked()(map as *const u32, x, y) } as u32,
    );
}

fn check_offset(failures: &mut Vec<String>, x: i32, y: i32, z: i32) {
    let offset = IVec3::new(x, y, z);
    compare(
        failures,
        &format!("getDirection(offset {x}, {y})"),
        unsafe { GET_DIRECTION_1.vanilla()(&offset) },
        bfmap::direction_of_offset(x, y),
        unsafe { GET_DIRECTION_1.hooked()(&offset) },
    );
    let words = [x, y, z];
    compare(
        failures,
        &format!("getNearestDirection(offset {x}, {y})"),
        unsafe { GET_NEAREST_DIRECTION_1.vanilla()(0, 0, words.as_ptr()) },
        bfmap::nearest_direction_of_offset(x, y),
        unsafe { GET_NEAREST_DIRECTION_1.hooked()(0, 0, words.as_ptr()) },
    );
}

fn check_turning(failures: &mut Vec<String>, unit: u32, travel: i32, wanted: i32) {
    compare(
        failures,
        &format!("getTurningDirection({travel}, {wanted}, unit at {}, {} area {})", get_from_memory::<i32>(unit + UNIT_POS_X), get_from_memory::<i32>(unit + UNIT_POS_Y), get_from_memory::<i32>(unit + UNIT_FOOTPRINT_AREA)),
        unsafe { GET_TURNING_DIRECTION.vanilla()(travel, wanted, unit as *const u32) },
        bfmap::turning_direction(travel, wanted, unit),
        unsafe { GET_TURNING_DIRECTION.hooked()(travel, wanted, unit as *const u32) },
    );
}

const DIRECTIONS: [u32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 255, 0x8000_0000, 0xffff_fffe, 0xffff_ffff];
const TURN_POSITIONS: [i32; 24] = [-200, -65, -64, -63, -1, 0, 1, 4, 5, 6, 19, 20, 21, 43, 44, 45, 58, 59, 60, 63, 64, 65, 200, i32::MIN];

pub(crate) fn run_bfmap_geometry_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMAP_GEOMETRY_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let grid = Grid::new(6, 5);
    let map = grid.map();

    let extremes = [
        Tile::at(i32::MAX, 0, 0),
        Tile::at(0, i32::MAX, 0),
        Tile::at(i32::MIN, i32::MIN, 0),
        Tile::at(46_341, 46_341, 0),
        Tile::at(-46_341, 46_341, 0),
        Tile::at(100_000, -100_000, 0),
        Tile::at(i32::MIN, 0, 0),
        Tile::at(-1, -1, 0),
        Tile::at(5, 4, 0),
    ];
    let mut tiles: Vec<u32> = vec![0];
    for y in 0..grid.height {
        for x in 0..grid.width {
            tiles.push(grid.tile(x, y));
        }
    }
    let grid_tiles = tiles.len();
    tiles.extend(extremes.iter().map(Tile::address));

    for &a in &tiles {
        for &b in &tiles {
            check_tile_pair(&mut failures, map, a, b);
        }
        check_tile_queries(&mut failures, map, a, &DIRECTIONS);
    }
    for y in -3..grid.height + 3 {
        for x in -3..grid.width + 3 {
            check_tile_at(&mut failures, map, x, y);
        }
    }
    for (x, y) in [(i32::MAX, 0), (0, i32::MAX), (i32::MIN, i32::MIN), (grid.width, 0), (0, grid.height), (grid.width - 1, grid.height - 1)] {
        check_tile_at(&mut failures, map, x, y);
    }

    for y in -6..=6 {
        for x in -6..=6 {
            check_offset(&mut failures, x, y, 7);
        }
    }
    let mut random = Xorshift(0x1234_5678);
    for sample in 0..40_000 {
        let bits = 1 + (sample % 31);
        let (x, y) = (random.signed(bits), random.signed(bits));
        check_offset(&mut failures, x, y, 0);
    }
    for extreme in [i32::MAX, i32::MIN, i32::MIN + 1, 1 << 30, -(1 << 30)] {
        for other in [0, 1, -1, i32::MAX, i32::MIN, 12345] {
            check_offset(&mut failures, extreme, other, 0);
            check_offset(&mut failures, other, extreme, 0);
        }
    }

    for direction in DIRECTIONS.into_iter().chain([0x1_00, 0x8000_0007]) {
        for other in -3..=12 {
            compare(
                &mut failures,
                &format!("isCloseDirection({direction}, {other})"),
                unsafe { IS_CLOSE_DIRECTION.vanilla()(direction, other) },
                bfmap::is_close_direction(direction, other),
                unsafe { IS_CLOSE_DIRECTION.hooked()(direction, other) },
            );
        }
    }

    // fake-size-ok: getTurningDirection reads only +0x114, +0x118 and +0x150 of the unit.
    let mut unit = vec![0u32; 0x60];
    let unit_address = unit.as_mut_ptr() as u32;
    let mut turning_cases = 0usize;
    for &x in &TURN_POSITIONS {
        for &y in &TURN_POSITIONS {
            for area in [0, 4, 5, 100, -1] {
                save_to_memory(unit_address + UNIT_POS_X, x);
                save_to_memory(unit_address + UNIT_POS_Y, y);
                save_to_memory(unit_address + UNIT_FOOTPRINT_AREA, area);
                for travel in -1..=8 {
                    for wanted in -1..=8 {
                        check_turning(&mut failures, unit_address, travel, wanted);
                        turning_cases += 1;
                    }
                }
            }
        }
    }

    let mut slopes = 0usize;
    let mut tile = Tile::at(0, 0, 0);
    for height in [0, 7, -3, i32::MAX, i32::MIN] {
        tile.set(TILE_Z, height);
        for slope in 0..=255u8 {
            tile.0[TILE_SLOPE as usize] = slope;
            let address = tile.address();
            compare(
                &mut failures,
                &format!("isGentlySloped(slope {slope:#x})"),
                unsafe { IS_GENTLY_SLOPED.vanilla()(address as *const u32) } & 0xff != 0,
                bfmap::is_gently_sloped(address),
                unsafe { IS_GENTLY_SLOPED.hooked()(address as *const u32) } & 0xff != 0,
            );
            for corner in -2..=9 {
                compare(
                    &mut failures,
                    &format!("getCornerElevation(slope {slope:#x}, height {height}, corner {corner})"),
                    unsafe { GET_CORNER_ELEVATION.vanilla()(address as *const u32, corner) },
                    bfmap::corner_elevation(address, corner),
                    unsafe { GET_CORNER_ELEVATION.hooked()(address as *const u32, corner) },
                );
                slopes += 1;
            }
        }
    }

    finish_test(&format!("{test_name} ({} tiles, {turning_cases} turning cases, {slopes} corner cases)", grid_tiles + extremes.len()), failures, failure_log)
}

pub(crate) fn run_bfmap_geometry_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFMAP_GEOMETRY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), failures, failure_log);
    };
    let (width, height): (i32, i32) = (get_from_memory(map + MAP_WIDTH), get_from_memory(map + MAP_HEIGHT));
    let mut tile_cases = 0usize;
    for y in -1..=height {
        for x in -1..=width {
            check_tile_at(&mut failures, map, x, y);
            let tile = bfmap::get_tile_at(map, x, y);
            if tile != 0 {
                check_tile_queries(&mut failures, map, tile, &DIRECTIONS);
                for (other_x, other_y) in [(x + 1, y), (x, y + 1), (x - 1, y - 1), (width / 2, height / 2), (width - 1 - x, height - 1 - y)] {
                    let other = bfmap::get_tile_at(map, other_x, other_y);
                    check_tile_pair(&mut failures, map, tile, other);
                }
                tile_cases += 1;
            }
        }
    }

    let mut units = live_units(400, ANIMAL_TYPE_CHECK_RVA);
    units.extend(live_units(400, GUEST_TYPE_CHECK_RVA));
    let mut turning_cases = 0usize;
    for &(unit, _, _) in &units {
        for travel in -1..=8 {
            for wanted in -1..=8 {
                check_turning(&mut failures, unit, travel, wanted);
                turning_cases += 1;
            }
        }
    }
    finish_test(&format!("{test_name} ({tile_cases} tiles, {} units, {turning_cases} turning cases)", units.len()), failures, failure_log)
}
