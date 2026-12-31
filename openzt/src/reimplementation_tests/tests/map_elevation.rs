//! Compares elevation editing (`openzt/src/bfmap/elevation.rs`) against vanilla, with the three poles of `map_writers`.
//! The vanilla pole runs with the detours of the elevation functions it calls off, so those calls reach vanilla too.
//! The detours themselves are covered by `BFMAP_DETOURS_ENABLED`.
//!
//! - `MAP_ELEVATION_FIXTURE`: a stand-in world (its map, tiles, entities, habitat manager and terrain manager) installed
//!   over the game's while the test runs.
//! - `MAP_ELEVATION_LIVE`: the live map. Every tile, record, selection and entity a pole changes is put back after it.

use std::sync::Mutex;

use openzt_detour::generated::{
    bfmap::{
        ADJUST_BOTTOM_NEIGHBORS, ADJUST_CELL, ADJUST_CELL_HEIGHT, ADJUST_LEFT_NEIGHBORS, ADJUST_RIGHT_NEIGHBORS, ADJUST_TOP_NEIGHBORS, COPY_FULL_TO_SINGLE_TILE_TERRAIN, GET_CHANGED_ELEVATIONS,
        RESTORE_TERRAIN,
    },
    bftile::{ADJUST_CORNER, CALCULATE_SHAPE, LOWER, RAISE, SET_CORNER_ELEVATION},
};

use super::map_painting::real_painting;
use super::map_writers::{check, freelist_change, list_values, new_list, new_terrain_tree, stock_freelist_with, terrain_tree, Checks, Pole, TerrainTree, TERRAIN_NODE_SIZE, TILE_WORDS};
use crate::bfentity::geometry::{world_map, footprint_of};
use crate::bfmap::{self, elevation};
use crate::bftile;
use crate::detour_toggles;
use crate::globals::get_module_base;
use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};
use crate::vanilla_rbtree::{rb_map_insert_words, rb_tree_destroy};

const APP_DEV_MODE: u32 = crate::bfentity::APP + 0x442;
const TERRAIN_MGR_RVA: u32 = 0x0023_8058;
const NEEDS_ORDER_RECALCULATE_RVA: u32 = 0x0023_ae34;

/// Where a scripted entity keeps its footprint and what it answers about water.
const FOOTPRINT: usize = 0x200;
const ALLOWS_WATER: usize = 0x20c;
const NEEDS_WATER: usize = 0x210;
/// The entity type pointer, whose byte `+0x6d` `canPaint` reads.
const ENTITY_TYPE: usize = 0x128;

/// The elevation detours the vanilla bodies that follow a moved corner into the neighbours call.
const CORNER_CALLEES: [&str; 6] =
    ["ADJUST_CORNER", "SET_CORNER_ELEVATION", "ADJUST_LEFT_NEIGHBORS", "ADJUST_TOP_NEIGHBORS", "ADJUST_BOTTOM_NEIGHBORS", "ADJUST_RIGHT_NEIGHBORS"];
/// What vanilla's `adjustCellHeight` calls.
const HEIGHT_CALLEES: [&str; 2] = ["RAISE", "LOWER"];

/// Runs vanilla's own body with the detours of the elevation functions it reaches off, so those calls reach vanilla too.
/// The other vanilla bodies compared here reach no elevation detour (`restoreTerrain` reaches the painting ones).
fn real<R>(callees: &[&str], body: impl FnOnce() -> R) -> R {
    let select = |module: &str, name: &str| module.contains("bfmap::elevation") && callees.contains(&name);
    assert_eq!(detour_toggles::set_enabled_count(false, select), callees.len(), "elevation detours missing from the toggles");
    let answer = body();
    detour_toggles::set_enabled_count(true, select);
    answer
}

/// The virtual calls made on scripted objects, as `(slot, object, argument)`.
static CALLS: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

fn record(slot: u32, object: u32, argument: u32) {
    CALLS.lock().unwrap().push((slot, object, argument));
}

pub(super) fn take_calls() -> Vec<(u32, u32, u32)> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

unsafe extern "thiscall" fn revalidate(this: u32, snap: u32) {
    record(0x84, this, snap & 0xff);
}

unsafe extern "thiscall" fn footprint(this: u32, _out: *mut i32, _flag: u32) -> u32 {
    this + FOOTPRINT as u32
}

unsafe extern "thiscall" fn allows_water(this: u32) -> u32 {
    record(0xbc, this, 0);
    get_from_memory(this + ALLOWS_WATER as u32)
}

unsafe extern "thiscall" fn needs_water(this: u32) -> u32 {
    record(0xc0, this, 0);
    get_from_memory(this + NEEDS_WATER as u32)
}

unsafe extern "thiscall" fn add_to_world(this: u32, entity: u32) {
    record(0x18, this, entity);
}

unsafe extern "thiscall" fn new_path_entity(this: u32, flag: i32) -> u32 {
    record(0x24, this, flag as u32);
    get_from_memory(this + 4)
}

unsafe extern "thiscall" fn is_tank(this: u32) -> u32 {
    record(0x20, this, 0);
    get_from_memory(this + 4)
}

unsafe extern "thiscall" fn update_tile_image(_this: u32, image: u32, map: u32, tile: u32) {
    record(0x10, image - tile, map);
    let height: i32 = get_from_memory(tile + 0x3c);
    let slope = i32::from(get_from_memory::<u8>(tile + 0x81));
    // The image's rectangle, at `+0x1c` of the image.
    save_to_memory(image + 0x1c, [-32 - slope, -16 - height, 32 + height, 16 + slope]);
}

fn vtable(slots: &[(u32, *const ())]) -> Box<[u32; 0x200 / 4]> {
    let mut table = Box::new([0u32; 0x200 / 4]);
    for &(slot, function) in slots {
        table[slot as usize / 4] = function as u32;
    }
    table
}

pub(super) struct Rng(pub(super) u32);

impl Rng {
    pub(super) fn below(&mut self, bound: u32) -> u32 {
        self.0 = self.0.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
        (self.0 >> 16) % bound
    }

    pub(super) fn between(&mut self, low: i32, high: i32) -> i32 {
        low + self.below((high - low + 1) as u32) as i32
    }

    pub(super) fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }
}

pub(super) struct Entities {
    pub(super) entities: Vec<FakeObject<class::AnyEntity>>,
    _vtable: Box<[u32; 0x200 / 4]>,
    _type_: Box<[u8; 0x80]>,
    _rect: Box<[i32; 4]>,
    _frames: Box<[u32; 3]>,
}

impl Entities {
    fn new(count: usize) -> Self {
        let table = vtable(&[
            (0x84, revalidate as *const ()),
            (0x94, footprint as *const ()),
            (0xbc, allows_water as *const ()),
            (0xc0, needs_water as *const ()),
        ]);
        let type_ = Box::new([0u8; 0x80]);
        // One image frame, so holding or listing an entity grows the tile's screen rectangle.
        let rect = Box::new([-20, -90, 25, 10]);
        let frames = Box::new([rect.as_ptr() as u32, 0, 0]);
        let entities = (0..count)
            .map(|_| {
                let mut entity = FakeObject::<class::AnyEntity>::new();
                entity.write(0, table.as_ptr() as u32);
                entity.write(0x74, frames.as_ptr() as u32);
                entity.write(0x78, frames.as_ptr() as u32 + 12);
                entity.write(ENTITY_TYPE, type_.as_ptr() as u32);
                entity
            })
            .collect();
        Entities { entities, _vtable: table, _type_: type_, _rect: rect, _frames: frames }
    }

    pub(super) fn address(&self, index: usize) -> u32 {
        self.entities[index].addr()
    }
}

/// Entities `0..SMALL` cover one unit, the rest up to [`ENTITY_COUNT`] may be large.
const SMALL: u32 = 5;
pub(super) const ENTITY_COUNT: u32 = 12;
pub(super) const WIDTH: i32 = 6;
pub(super) const HEIGHT: i32 = 5;
const TERRAINS: u32 = 5;

/// The tiles after their list pointers, and each tile's listed units.
pub(super) type Tiles = Vec<(Vec<u32>, Vec<u32>)>;

/// A stand-in world manager with its map embedded at `+0x8`, installed as the game's while it lives.
pub(super) struct World {
    _installed: GlobalOverride,
    width: i32,
    height: i32,
    tiles: Vec<u32>,
    owners: Box<[u32; 3]>,
    pub(super) entities: Entities,
    manager: FakeObject<class::ZtWorldMgr>,
    _vtable: Box<[u32; 0x200 / 4]>,
}

impl World {
    pub(super) fn new(width: i32, height: i32) -> Self {
        let tiles = vec![0u32; (width * height) as usize * TILE_WORDS];
        let table = vtable(&[(0x18, add_to_world as *const ())]);
        let mut manager = FakeObject::<class::ZtWorldMgr>::new();
        manager.write(0, table.as_ptr() as u32);
        manager.write(8 + 0x2c, width);
        manager.write(8 + 0x30, height);
        manager.write(8 + 0x38, tiles.as_ptr() as u32);
        let installed = GlobalOverride::install(global::ZT_WORLD_MGR, &manager);
        let world = World { _installed: installed, width, height, tiles, owners: Box::new([0; 3]), entities: Entities::new(ENTITY_COUNT as usize), manager, _vtable: table };
        for index in 0..(width * height) {
            let tile = world.tile(index % width, index / width);
            save_to_memory(tile + 0x34, [index % width, index / width]);
            vanilla_list::construct(tile, WORD_NODE_SIZE);
        }
        for owner in 0..world.owners.len() {
            vanilla_list::construct(world.owner_slot(owner), WORD_NODE_SIZE);
        }
        world
    }

    pub(super) fn map(&self) -> u32 {
        self.manager.addr() + 8
    }

    pub(super) fn tile(&self, x: i32, y: i32) -> u32 {
        self.tiles.as_ptr() as u32 + (y * self.width + x) as u32 * 0x8c
    }

    pub(super) fn tile_list(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.height).flat_map(move |y| (0..self.width).map(move |x| self.tile(x, y)))
    }

    fn owner_slot(&self, owner: usize) -> u32 {
        self.owners.as_ptr() as u32 + owner as u32 * 4
    }

    pub(super) fn set(&mut self, offset: usize, value: i32) {
        self.manager.write(8 + offset, value);
    }

    pub(super) fn snapshot(&self) -> Tiles {
        self.tile_list().map(|tile| (get_from_memory::<[u32; TILE_WORDS]>(tile)[1..].to_vec(), list_values(tile))).collect()
    }

    pub(super) fn restore(&self, tiles: &Tiles) {
        for (tile, (words, units)) in self.tile_list().zip(tiles) {
            for (index, &word) in words.iter().enumerate() {
                save_to_memory(tile + 4 + index as u32 * 4, word);
            }
            if list_values(tile) != *units {
                let list: u32 = get_from_memory(tile);
                vanilla_list::clear(list);
                units.iter().for_each(|&unit| vanilla_list::push_back(list, unit));
            }
        }
    }

    /// A shape of corner rises up to `rise`.
    fn random_slope(rng: &mut Rng, rise: u32) -> u8 {
        let mut corners = [0; 4].map(|_: i32| rng.below(rise + 1));
        let lowest = corners.into_iter().min().unwrap_or(0);
        corners.iter_mut().for_each(|corner| *corner -= lowest);
        corners.into_iter().fold(0, |shape, corner| shape << 2 | corner as u8)
    }

    /// New contents for every entity, tile and owner list. A `flat` world has level tiles with little on them, so that
    /// elevation edits spread.
    pub(super) fn randomize(&mut self, rng: &mut Rng, flat: bool) {
        let (width, height) = (self.width, self.height);
        for index in 0..ENTITY_COUNT {
            let entity = &mut self.entities.entities[index as usize];
            let size = if index < SMALL { [1, 1] } else { [[1, 1], [2, 2], [4, 4], [6, 2], [2, 6]][rng.below(5) as usize] };
            entity.write(FOOTPRINT, [size[0], size[1], 0]);
            entity.write(0x114, [rng.between(-32, width * 64 + 32), rng.between(-32, height * 64 + 32), 0]);
            entity.write(ALLOWS_WATER, rng.below(2));
            entity.write(NEEDS_WATER, rng.below(2));
        }
        let tiles: Vec<u32> = self.tile_list().collect();
        // Neighbours share their corner heights, as on a real map: a hill or hollow around one corner point. Independent
        // heights would let the following neighbours overflow a slope and recurse without end, in vanilla too.
        let (peak_x, peak_y) = (rng.between(0, width), rng.between(0, height));
        let sign = if rng.chance(50) { 1 } else { -1 };
        let (base, radius) = if flat { (0, 1) } else { (rng.between(-2, 2), 3) };
        let steep = rng.chance(50);
        let point = |x: i32, y: i32| {
            let (across, down) = ((x - peak_x).abs(), (y - peak_y).abs());
            base + sign * if steep { across + down } else { across.max(down) }.min(radius)
        };
        for &tile in &tiles {
            let [x, y]: [i32; 2] = get_from_memory(tile + 0x34);
            let cliff = if rng.chance(6) { rng.between(-2, 2) } else { 0 };
            let corners = [point(x + 1, y), point(x + 1, y + 1), point(x, y + 1), point(x, y)];
            let lowest = corners.into_iter().min().unwrap_or(0);
            save_to_memory(tile + 0x3c, corners[3] + cliff);
            save_to_memory(tile + 0x81, corners.into_iter().fold(0u8, |shape, corner| shape << 2 | (corner - lowest) as u8));
            save_to_memory(tile + 0x80, rng.below(TERRAINS) as u8);
            save_to_memory(tile + 0x82, rng.below(256) as u8);
            let mut terrain_flags = 0u8;
            terrain_flags |= if rng.chance(92) { 0x40 } else { 0 };
            terrain_flags |= if rng.chance(8) { 1 + rng.below(3) as u8 } else { 0 };
            terrain_flags |= if rng.chance(10) { 0x8 } else { 0 };
            save_to_memory(tile + 0x83, terrain_flags);
            save_to_memory(tile + 0x84, if rng.chance(20) { rng.below(16) as u8 } else { 0 });
            save_to_memory(tile + 0x85, if rng.chance(8) { 0x2u8 } else { 0 });
            save_to_memory(tile + 0x86, u8::from(rng.chance(if flat { 95 } else { 75 })));
            save_to_memory(tile + 0x87, rng.below(2) as u8);
            let busy = if flat { 4 } else { 15 };
            for (slot, chance) in [(0, busy), (1, busy / 3), (3, busy)] {
                let entity = if rng.chance(chance) { self.entities.address(rng.below(ENTITY_COUNT) as usize) } else { 0 };
                save_to_memory(tile + 0x04 + slot * 4, entity);
            }
            let list: u32 = get_from_memory(tile);
            vanilla_list::clear(list);
            if rng.chance(busy) {
                for _ in 0..=rng.below(2) {
                    vanilla_list::push_back(list, self.entities.address(rng.below(ENTITY_COUNT) as usize));
                }
            }
            let owner = if rng.chance(if flat { 5 } else { 10 }) { self.owner_slot(rng.below(3) as usize) } else { 0 };
            save_to_memory(tile + 0x88, owner);
        }
        for owner in 0..self.owners.len() {
            let list: u32 = get_from_memory(self.owner_slot(owner));
            vanilla_list::clear(list);
            for _ in 0..rng.below(4) {
                vanilla_list::push_back(list, tiles[rng.below(tiles.len() as u32) as usize]);
            }
        }
    }

    pub(super) fn new_records(&self) {
        new_terrain_tree(self.map() + 0x3c, 0);
        new_terrain_tree(self.map() + 0x4c, 0);
    }

    pub(super) fn records(&self) -> (TerrainTree, TerrainTree) {
        (terrain_tree(self.map() + 0x3c), terrain_tree(self.map() + 0x4c))
    }

    pub(super) fn free_records(&self) {
        rb_tree_destroy(self.map() + 0x3c, TERRAIN_NODE_SIZE);
        rb_tree_destroy(self.map() + 0x4c, TERRAIN_NODE_SIZE);
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let tiles: Vec<u32> = self.tile_list().collect();
        tiles.into_iter().for_each(|tile| vanilla_list::destroy(tile, WORD_NODE_SIZE));
        for owner in 0..self.owners.len() {
            vanilla_list::destroy(self.owner_slot(owner), WORD_NODE_SIZE);
        }
    }
}

fn adjust_cell(pole: Pole, map: u32, level: i32, stepwise: bool) -> u32 {
    let this = map as *const u32;
    match pole {
        Pole::Port => u32::from(elevation::adjust_cell(map, level, stepwise)),
        Pole::Vanilla => {
            let callees = [&CORNER_CALLEES[..], &HEIGHT_CALLEES[..], &["ADJUST_CELL_HEIGHT"]].concat();
            real(&callees, || u32::from(unsafe { ADJUST_CELL.vanilla()(this, level, stepwise) }))
        }
        Pole::Hooked => u32::from(unsafe { ADJUST_CELL.hooked()(this, level, stepwise) }),
    }
}

fn change_level(pole: Pole, tile: u32, level: i32, whole: bool, up: bool) {
    let this = tile as *const u32;
    let function = if up { RAISE } else { LOWER };
    match pole {
        Pole::Port if up => elevation::raise(tile, level, whole),
        Pole::Port => elevation::lower(tile, level, whole),
        Pole::Vanilla => unsafe { function.vanilla()(this, level, whole) },
        Pole::Hooked => unsafe { function.hooked()(this, level, whole) },
    }
}

fn corner(pole: Pole, tile: u32, corner: u32, level: i32, map: u32, mode: u32, adjust: bool) -> u32 {
    let (this, map_pointer) = (tile as *const u32, map as *const u32);
    let function = if adjust { ADJUST_CORNER } else { SET_CORNER_ELEVATION };
    match pole {
        Pole::Port if adjust => u32::from(elevation::adjust_corner(tile, corner as i32, level, map, mode)),
        Pole::Port => u32::from(elevation::set_corner_elevation(tile, corner as i32, level, map, mode)),
        Pole::Vanilla => real(&CORNER_CALLEES, || u32::from(unsafe { function.vanilla()(this, corner as i32, level, map_pointer, mode as i32) })),
        Pole::Hooked => u32::from(unsafe { function.hooked()(this, corner as i32, level, map_pointer, mode as i32) }),
    }
}

fn neighbors(pole: Pole, side: usize, map: u32, tile: u32, level: i32, mode: u32) {
    let (this, tile_pointer) = (map as *const u32, tile as *const u32);
    let function = [ADJUST_LEFT_NEIGHBORS, ADJUST_TOP_NEIGHBORS, ADJUST_BOTTOM_NEIGHBORS, ADJUST_RIGHT_NEIGHBORS];
    let sides = [&elevation::LEFT, &elevation::TOP, &elevation::BOTTOM, &elevation::RIGHT];
    match pole {
        Pole::Port => elevation::adjust_side(map, tile, level, mode, sides[side]),
        Pole::Vanilla => real(&CORNER_CALLEES, || unsafe { function[side].vanilla()(this, tile_pointer, level, mode) }),
        Pole::Hooked => unsafe { function[side].hooked()(this, tile_pointer, level, mode) },
    }
}

fn adjust_cell_height(pole: Pole, map: u32, x: i32, y: i32, level: i32, mode: u32) {
    let this = map as *const u32;
    match pole {
        Pole::Port => elevation::adjust_cell_height(map, x, y, level, mode),
        Pole::Vanilla => real(&HEIGHT_CALLEES, || unsafe { ADJUST_CELL_HEIGHT.vanilla()(this, x, y, level, mode) }),
        Pole::Hooked => unsafe { ADJUST_CELL_HEIGHT.hooked()(this, x, y, level, mode) },
    }
}

fn restore_terrain(pole: Pole, map: u32, pending: bool) {
    let this = map as *const u32;
    match pole {
        Pole::Port => elevation::restore_terrain(map, pending),
        Pole::Vanilla => real_painting(|| unsafe { RESTORE_TERRAIN.vanilla()(this, pending) }),
        Pole::Hooked => unsafe { RESTORE_TERRAIN.hooked()(this, pending) },
    }
}

fn calculate_shape(pole: Pole, tile: u32, map: u32) {
    let (this, map_pointer) = (tile as *const u32, map as *const std::ffi::c_void);
    match pole {
        Pole::Port => elevation::calculate_shape(tile, map),
        Pole::Vanilla => unsafe { CALCULATE_SHAPE.vanilla()(this, map_pointer) },
        Pole::Hooked => unsafe { CALCULATE_SHAPE.hooked()(this, map_pointer) },
    }
}

fn order_flag() -> u32 {
    get_module_base("zoo.exe") as u32 + NEEDS_ORDER_RECALCULATE_RVA
}

fn single_tiles(checks: &mut Checks) {
    let mut world = World::new(1, 1);
    let tile = world.tile(0, 0);
    let mut rng = Rng(0x71e5);
    let mut changed = 0usize;
    for case in 0..6_000 {
        world.randomize(&mut rng, false);
        // Any byte at all now and then.
        let slope = if rng.chance(8) { rng.below(256) as u8 } else { World::random_slope(&mut rng, 3) };
        save_to_memory(tile + 0x81, slope);
        let level = rng.between(-5, 5);
        let (whole, up) = (rng.chance(50), rng.chance(50));
        let before = world.snapshot();
        check!(checks, format!("{}(case {case}, level {level}, whole {whole})", if up { "raise" } else { "lower" }), |pole| {
            world.restore(&before);
            change_level(pole, tile, level, whole, up);
            world.snapshot()
        });
        changed += usize::from(world.snapshot() != before);
    }
    if changed < 1_000 {
        checks.failures.push(format!("raise and lower changed only {changed} tiles"));
    }
}

fn corners_and_neighbors(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let mut rng = Rng(0xc0e);
    let mut moved = [0usize; 2];
    for case in 0..2_500 {
        world.randomize(&mut rng, case % 2 == 0);
        let (x, y) = (rng.between(0, WIDTH - 1), rng.between(0, HEIGHT - 1));
        let tile = world.tile(x, y);
        let (left, top) = (rng.between(-1, WIDTH - 1), rng.between(-1, HEIGHT - 1));
        for (offset, value) in [(0x1c, left), (0x20, top), (0x24, left + rng.between(0, 3)), (0x28, top + rng.between(0, 3))] {
            world.set(offset, value);
        }
        let number = rng.below(9);
        let mode = rng.below(4);
        let towards = match mode {
            0 => -1,
            1 => 1,
            _ => rng.between(-2, 2),
        };
        let other = bfmap::corner_elevation(tile, number as i32) + if rng.chance(75) { towards } else { rng.between(-3, 3) };
        let before = world.snapshot();
        for adjust in [false, true] {
            let name = if adjust { "adjustCorner" } else { "setCornerElevation" };
            // While the neighbours follow, a corner only ever moves one level: a longer move overflows the slope's two bits
            // per corner, and vanilla then recurses without end.
            let level = if adjust || mode >= 2 { other } else { bfmap::corner_elevation(tile, number as i32) + towards };
            check!(checks, format!("{name}(case {case}, corner {number}, level {level}, mode {mode})"), |pole| {
                world.restore(&before);
                world.new_records();
                let answer = corner(pole, tile, number, level, map, mode, adjust);
                let result = (answer, world.snapshot(), world.records());
                world.free_records();
                result
            });
            moved[usize::from(adjust)] += usize::from(world.snapshot() != before);
        }
        let side = rng.below(4) as usize;
        let level = get_from_memory::<i32>(tile + 0x3c) + towards;
        check!(checks, format!("adjustNeighbors(case {case}, side {side}, level {level}, mode {mode})"), |pole| {
            world.restore(&before);
            world.new_records();
            neighbors(pole, side, map, tile, level, mode);
            let result = (world.snapshot(), world.records());
            world.free_records();
            result
        });
        let (x, y) = (rng.between(-1, WIDTH), rng.between(-1, HEIGHT));
        let (level, mode) = (rng.between(-4, 4), rng.below(6));
        check!(checks, format!("adjustCellHeight(case {case}, ({x}, {y}), level {level}, mode {mode})"), |pole| {
            world.restore(&before);
            world.new_records();
            save_to_memory(order_flag(), 0u8);
            adjust_cell_height(pole, map, x, y, level, mode);
            let result = (get_from_memory::<u8>(order_flag()), world.snapshot(), world.records());
            world.free_records();
            result
        });
    }
    if moved.iter().any(|&count| count < 500) {
        checks.failures.push(format!("setCornerElevation and adjustCorner changed only {moved:?} worlds"));
    }
}

fn cells(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let mut rng = Rng(0xce11);
    let (mut edited, mut refused, mut tied) = (0usize, 0usize, 0usize);
    for case in 0..2_500 {
        world.randomize(&mut rng, case % 3 != 0);
        let (left, top) = (rng.between(-1, WIDTH - 1), rng.between(-1, HEIGHT - 1));
        let (right, bottom) = (left + rng.between(0, 3), top + rng.between(0, 3));
        for (offset, value) in [(0x1c, left), (0x20, top), (0x24, right), (0x28, bottom)] {
            world.set(offset, value);
        }
        let level = if rng.chance(70) { rng.between(-4, 4) } else { rng.between(-15, 15) };
        let stepwise = rng.chance(50);
        let before = world.snapshot();
        check!(checks, format!("adjustCell(case {case}, [{left}, {top}, {right}, {bottom}], level {level}, stepwise {stepwise})"), |pole| {
            world.restore(&before);
            world.new_records();
            save_to_memory(order_flag(), 0u8);
            let answer = adjust_cell(pole, map, level, stepwise);
            let result = (answer, get_from_memory::<u8>(order_flag()), world.snapshot(), world.records());
            world.free_records();
            result
        });
        if get_from_memory::<u8>(order_flag()) == 1 {
            edited += 1;
            let selected = |index: usize| {
                let (x, y) = (index as i32 % WIDTH, index as i32 / WIDTH);
                x >= left - 1 && x <= right && y >= top - 1 && y <= bottom
            };
            tied += usize::from(!stepwise && world.snapshot().iter().zip(&before).enumerate().any(|(index, (after, before))| after != before && !selected(index)));
        } else {
            refused += 1;
        }
    }
    if edited < 500 || refused < 200 || tied < 30 {
        checks.failures.push(format!("adjustCell edited {edited} worlds, refused {refused} and moved tied tiles in {tied}"));
    }
}

/// A terrain manager listing [`TERRAINS`] infos, the last two of them water, with a tile image update in its vtable.
pub(super) struct TerrainManager {
    manager: Vec<u32>,
    _infos: Vec<u32>,
    _vtable: Box<[u32; 0x200 / 4]>,
}

impl TerrainManager {
    pub(super) fn new() -> Self {
        let mut infos = vec![0u32; (TERRAINS * 0x30 / 4) as usize];
        for (index, info) in infos.chunks_mut(0x30 / 4).enumerate() {
            info[0x4 / 4] = index as u32;
            info[0x8 / 4] = (index as f32 * 12.5 + 1.0).to_bits();
            info[0x10 / 4] = (index as u32).saturating_sub(TERRAINS - 3);
        }
        let table = vtable(&[(0x10, update_tile_image as *const ())]);
        // fake-size-ok: the functions under test read the vtable and the vector at +0x10.
        let mut fields = vec![0u32; 0x20 / 4];
        fields[0] = table.as_ptr() as u32;
        fields[0x10 / 4] = infos.as_ptr() as u32;
        fields[0x14 / 4] = infos.as_ptr() as u32 + infos.len() as u32 * 4;
        TerrainManager { manager: fields, _infos: infos, _vtable: table }
    }

    pub(super) fn address(&self) -> u32 {
        self.manager.as_ptr() as u32
    }
}

fn restores(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let terrain = TerrainManager::new();
    let _terrain = GlobalOverride::install_addr(TERRAIN_MGR_RVA, terrain.address());
    let path_table = vtable(&[(0x24, new_path_entity as *const ())]);
    let mut path_entity = Entities::new(1);
    let path_type = Box::new([path_table.as_ptr() as u32, path_entity.address(0)]);
    let path = path_type.as_ptr() as u32;
    stock_freelist_with(TERRAIN_NODE_SIZE, 256);
    stock_freelist_with(WORD_NODE_SIZE, 64);

    let mut rng = Rng(0x2e5);
    let (mut repainted, mut paths) = (0usize, 0usize);
    for case in 0..500 {
        world.randomize(&mut rng, false);
        let pending = rng.chance(50);
        let tiles: Vec<u32> = world.tile_list().collect();
        for &tile in &tiles {
            save_to_memory(tile + 0x4c, if rng.chance(20) { path } else { 0 });
        }
        let saved = world.snapshot();
        let recorded: Vec<bool> = tiles.iter().map(|_| rng.chance(60)).collect();
        for &tile in &tiles {
            if rng.chance(60) {
                save_to_memory(tile + 0x3c, rng.between(-3, 3));
                save_to_memory(tile + 0x81, World::random_slope(&mut rng, 2));
                save_to_memory(tile + 0x80, rng.below(TERRAINS) as u8);
                save_to_memory(tile + 0x82, rng.below(256) as u8);
                let flags: u8 = get_from_memory(tile + 0x83);
                save_to_memory(tile + 0x83, if rng.chance(50) { flags & !0x8 } else { flags });
                save_to_memory(tile + 0x85, if rng.chance(20) { 0x20u8 } else { 0 });
            }
        }
        let mutated = world.snapshot();
        // A record of a tile off the map is skipped.
        let off_map = [(-1i32) as u32, (WIDTH as u32) << 16, HEIGHT as u32];
        check!(checks, format!("restoreTerrain(case {case}, pending {pending})"), |pole| {
            world.restore(&saved);
            world.new_records();
            for (&tile, _) in tiles.iter().zip(&recorded).filter(|&(_, &recorded)| recorded) {
                bfmap::save_tile_terrain(map, tile);
            }
            for key in off_map {
                rb_map_insert_words(map + 0x3c, key, &[9; 6]);
                rb_map_insert_words(map + 0x4c, key, &[9; 6]);
            }
            world.restore(&mutated);
            new_list(map + 0x48, &[5, 6]);
            world.set(0x58, 99.5f32.to_bits() as i32);
            world.set(0x5c, 3.25f32.to_bits() as i32);
            path_entity.entities[0].write(0x114, [-1i32; 4]);
            take_calls();
            let change = freelist_change(|| restore_terrain(pole, map, pending));
            let result = (
                take_calls(),
                world.snapshot(),
                world.records(),
                list_values(map + 0x48),
                get_from_memory::<u32>(map + 0x58),
                path_entity.entities[0].read::<[i32; 8]>(0x114),
                change,
            );
            world.free_records();
            vanilla_list::destroy(map + 0x48, WORD_NODE_SIZE);
            result
        });
        repainted += world.snapshot().iter().zip(&mutated).filter(|&(after, before)| after.0[0x80 / 4 - 1] & 0xff != before.0[0x80 / 4 - 1] & 0xff).count();
        paths += usize::from(path_entity.entities[0].read::<i32>(0x114) != -1);
    }
    if repainted < 500 || paths < 100 {
        checks.failures.push(format!("restoreTerrain repainted {repainted} tiles and replaced paths in {paths} cases"));
    }
}

/// A stand-in habitat manager with a grid of habitats that answer whether they are tanks.
struct Habitats {
    manager: FakeObject<class::ZtHabitatMgr>,
    habitats: Vec<FakeObject<class::AnyHabitat>>,
    _columns: Vec<[u32; 3]>,
    _rows: Vec<Vec<u32>>,
    _vtable: Box<[u32; 0x200 / 4]>,
}

impl Habitats {
    fn new(width: i32, height: i32) -> Self {
        let table = vtable(&[(0x20, is_tank as *const ())]);
        let habitats: Vec<FakeObject<class::AnyHabitat>> = (0..6)
            .map(|index| {
                let mut habitat = FakeObject::<class::AnyHabitat>::new();
                habitat.write(0, table.as_ptr() as u32);
                habitat.write(4, [0u32, 1, 0x100, 1, 1, 1][index]);
                habitat.write(0x184, index as i32 * 3 - 2);
                habitat
            })
            .collect();
        let rows: Vec<Vec<u32>> = (0..width)
            .map(|x| (0..height).flat_map(|y| std::iter::once(habitats[((x + y * 5) % 6) as usize].addr()).chain([0; 9])).collect())
            .collect();
        let columns: Vec<[u32; 3]> = rows.iter().map(|row| [row.as_ptr() as u32, row.as_ptr() as u32 + row.len() as u32 * 4, 0]).collect();
        let mut manager = FakeObject::<class::ZtHabitatMgr>::new();
        manager.write(0x28, columns.as_ptr() as u32);
        manager.write(0x2c, columns.as_ptr() as u32 + columns.len() as u32 * 12);
        Habitats { manager, habitats, _columns: columns, _rows: rows, _vtable: table }
    }
}

fn shapes(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let terrain = TerrainManager::new();
    let _terrain = GlobalOverride::install_addr(TERRAIN_MGR_RVA, terrain.address());
    let habitats = Habitats::new(WIDTH, HEIGHT);
    let _habitats = GlobalOverride::install(global::ZT_HABITAT_MGR, &habitats.manager);
    let mut rng = Rng(0x54a);
    let (mut updated, mut tanks) = (0usize, 0usize);
    for case in 0..1_500 {
        world.randomize(&mut rng, false);
        world.set(0xc, rng.between(-3, 3));
        world.set(0x10, rng.between(0, 3));
        let (x, y) = (rng.between(0, WIDTH - 1), rng.between(0, HEIGHT - 1));
        let tile = world.tile(x, y);
        for slot in 0..8 {
            let entity = if rng.chance(30) { world.entities.address(rng.below(ENTITY_COUNT) as usize) } else { 0 };
            save_to_memory(tile + 0x04 + slot * 4, entity);
        }
        let flags = [0u8, 0x2, 0x20, 0x22, 0x1, 0x42][rng.below(6) as usize];
        save_to_memory(tile + 0x85, flags);
        save_to_memory(tile + 0x6c, [rng.between(-40, 0), rng.between(-40, 0), rng.between(0, 40), rng.between(0, 40)]);
        let before = world.snapshot();
        check!(checks, format!("calculateShape(case {case}, ({x}, {y}), flags {flags:#x})"), |pole| {
            world.restore(&before);
            take_calls();
            calculate_shape(pole, tile, map);
            (take_calls(), world.snapshot())
        });
        updated += usize::from(flags & 0x2 != 0);
        tanks += usize::from(flags & 0x20 != 0);
    }
    if updated < 300 || tanks < 300 || habitats.habitats.is_empty() {
        checks.failures.push(format!("calculateShape updated {updated} images and covered {tanks} tank tiles"));
    }
}

fn record_copies(checks: &mut Checks) {
    let world = World::new(1, 1);
    let map = world.map();
    let seed = |container: u32, count: u32, tag: u32| {
        new_terrain_tree(container, 0);
        for index in 0..count {
            let key = index.wrapping_mul(37) % 211;
            rb_map_insert_words(container, key, &[tag, key, index, 3, 4, 5]);
        }
    };
    stock_freelist_with(TERRAIN_NODE_SIZE, 600);
    for (full, pending) in [(0, 0), (0, 30), (1, 0), (2, 1), (30, 7), (90, 200), (200, 3)] {
        for byte in [0u8, 1] {
            check!(checks, format!("copyFullToSingleTileTerrain({full} full, {pending} pending, byte {byte})"), |pole| {
                seed(map + 0x3c, full, 1);
                seed(map + 0x4c, pending, 2);
                save_to_memory(map + 0x44, byte);
                save_to_memory(map + 0x54, 0xaau8);
                let this = map as *const u32;
                let change = freelist_change(|| match pole {
                    Pole::Port => elevation::copy_full_to_single_tile_terrain(map),
                    Pole::Vanilla => unsafe { COPY_FULL_TO_SINGLE_TILE_TERRAIN.vanilla()(this) },
                    Pole::Hooked => unsafe { COPY_FULL_TO_SINGLE_TILE_TERRAIN.hooked()(this) },
                });
                let result = (world.records(), get_from_memory::<u8>(map + 0x54), change);
                world.free_records();
                result
            });
        }
    }

    stock_freelist_with(WORD_NODE_SIZE, 128);
    for length in [0u32, 1, 2, 17, 40] {
        let values: Vec<u32> = (0..length).map(|index| index.wrapping_mul(0x9e37_79b9)).collect();
        new_list(map + 0x48, &values);
        check!(checks, format!("getChangedElevations({length} listed)"), |pole| {
            let mut out = 0xdead_beefu32;
            let pointer = &mut out as *mut u32;
            let change = freelist_change(|| {
                let source = (map + 0x48) as *const i32;
                match pole {
                    Pole::Port => elevation::get_changed_elevations(pointer as u32, map + 0x48),
                    Pole::Vanilla => assert_eq!(unsafe { GET_CHANGED_ELEVATIONS.vanilla()(pointer, source) }, pointer as *const u32),
                    Pole::Hooked => assert_eq!(unsafe { GET_CHANGED_ELEVATIONS.hooked()(pointer, source) }, pointer as *const u32),
                }
            });
            let result = (list_values(pointer as u32), list_values(map + 0x48), change);
            vanilla_list::destroy(pointer as u32, WORD_NODE_SIZE);
            result
        });
        vanilla_list::destroy(map + 0x48, WORD_NODE_SIZE);
    }
}

pub(crate) fn run_map_elevation_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    let (guard, dev_mode): (u32, u8) = (get_from_memory(crate::bfentity::APP_GUARD), get_from_memory(APP_DEV_MODE));
    save_to_memory(crate::bfentity::APP_GUARD, crate::bfentity::APP_GUARD_INIT);
    save_to_memory(APP_DEV_MODE, 0u8);
    single_tiles(&mut checks);
    corners_and_neighbors(&mut checks);
    cells(&mut checks);
    restores(&mut checks);
    shapes(&mut checks);
    record_copies(&mut checks);
    save_to_memory(crate::bfentity::APP_GUARD, guard);
    save_to_memory(APP_DEV_MODE, dev_mode);
    finish_test(&format!("MAP_ELEVATION_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

/// The fields of a live entity that revalidating its position writes: the position, the height above the terrain and the
/// word at `+0x130`.
type Placement = ([i32; 4], u32);

fn placement(entity: u32) -> Placement {
    (get_from_memory(entity + 0x114), get_from_memory(entity + 0x130))
}

/// The tiles that differ from the saved ones, by index.
type Changes = Vec<(usize, [u32; TILE_WORDS])>;

/// The live map as it was, so that every pole starts from it.
pub(super) struct LiveMap {
    pub(super) map: u32,
    pub(super) tiles: Vec<u32>,
    words: Vec<[u32; TILE_WORDS]>,
    /// The map's words from the selection at `+0x1c` to the terraforming costs.
    header: [u32; 17],
    entities: Vec<(u32, Placement)>,
    order_flag: u8,
}

impl LiveMap {
    pub(super) fn save(map: u32, tiles: Vec<u32>) -> Self {
        let words = tiles.iter().map(|&tile| get_from_memory(tile)).collect();
        let mut entities: Vec<u32> = tiles
            .iter()
            .flat_map(|&tile| (0..8).map(move |slot| get_from_memory::<u32>(tile + 0x04 + slot * 4)).chain(list_values(tile)))
            .filter(|&entity| entity != 0)
            .collect();
        entities.sort_unstable();
        entities.dedup();
        let entities = entities.into_iter().map(|entity| (entity, placement(entity))).collect();
        LiveMap { map, tiles, words, header: get_from_memory(map + 0x1c), entities, order_flag: get_from_memory(order_flag()) }
    }

    pub(super) fn restore_tiles(&self) {
        for (&tile, words) in self.tiles.iter().zip(&self.words) {
            if get_from_memory::<[u32; TILE_WORDS]>(tile) != *words {
                save_to_memory(tile, *words);
            }
        }
        for &(entity, (position, cached)) in &self.entities {
            save_to_memory(entity + 0x114, position);
            save_to_memory(entity + 0x130, cached);
        }
    }

    pub(super) fn changes(&self) -> Changes {
        self.tiles
            .iter()
            .zip(&self.words)
            .enumerate()
            .filter_map(|(index, (&tile, words))| {
                let now: [u32; TILE_WORDS] = get_from_memory(tile);
                (now != *words).then_some((index, now))
            })
            .collect()
    }

    pub(super) fn moved_entities(&self) -> Vec<(u32, Placement)> {
        self.entities.iter().filter(|&&(entity, before)| placement(entity) != before).map(|&(entity, _)| (entity, placement(entity))).collect()
    }

    /// Gives the map empty terrain records of its own.
    pub(super) fn new_records(&self) {
        new_terrain_tree(self.map + 0x3c, 0);
        new_list(self.map + 0x48, &[]);
        new_terrain_tree(self.map + 0x4c, 0);
    }

    pub(super) fn free_records(&self) {
        rb_tree_destroy(self.map + 0x3c, TERRAIN_NODE_SIZE);
        vanilla_list::destroy(self.map + 0x48, WORD_NODE_SIZE);
        rb_tree_destroy(self.map + 0x4c, TERRAIN_NODE_SIZE);
    }

    pub(super) fn records(&self) -> (TerrainTree, TerrainTree) {
        (terrain_tree(self.map + 0x3c), terrain_tree(self.map + 0x4c))
    }

    pub(super) fn put_back(&self) {
        self.restore_tiles();
        save_to_memory(self.map + 0x1c, self.header);
        save_to_memory(order_flag(), self.order_flag);
    }
}

/// The word index of the `vector` of 12-byte layers that starts a tile's terrain image, at `+0x50`.
const IMAGE_LAYERS: usize = 0x50 / 4;

/// Calculates the shape of every live tile, forcing the image of every sixteenth to be rebuilt. A rebuild refills the
/// image's layers, so each pole gets an empty `vector` to fill (which is leaked) and the tile's own is left alone.
fn live_shapes(checks: &mut Checks, map: u32, tiles: &[u32]) {
    let mut rebuilt = 0usize;
    for (index, &tile) in tiles.iter().enumerate() {
        let before: [u32; TILE_WORDS] = get_from_memory(tile);
        let force = index % 16 == 0;
        let rebuilds = force || get_from_memory::<u8>(tile + 0x85) & 0x2 != 0;
        let set_up = || {
            save_to_memory(tile, before);
            if rebuilds {
                save_to_memory(tile + 0x85, get_from_memory::<u8>(tile + 0x85) | 0x2);
                save_to_memory(tile + IMAGE_LAYERS as u32 * 4, [0u32; 3]);
            }
        };
        // The first rebuild of an image may add it to the terrain manager's cache.
        if rebuilds {
            set_up();
            elevation::calculate_shape(tile, map);
            rebuilt += 1;
        }
        check!(checks, format!("calculateShape(live tile {tile:#x}, rebuilds {rebuilds})"), |pole| {
            set_up();
            calculate_shape(pole, tile, map);
            let mut words: [u32; TILE_WORDS] = get_from_memory(tile);
            let mut layers = Vec::new();
            if rebuilds {
                let [begin, end, _] = get_from_memory::<[u32; 3]>(tile + IMAGE_LAYERS as u32 * 4);
                layers.extend((begin..end).step_by(12).map(get_from_memory::<[u32; 3]>));
                words[IMAGE_LAYERS..IMAGE_LAYERS + 3].fill(0);
            }
            (words, layers)
        });
        save_to_memory(tile, before);
    }
    if rebuilt < tiles.len() / 16 {
        checks.failures.push(format!("calculateShape rebuilt only {rebuilt} images"));
    }
}

/// Where to edit the live map: tank tiles, tiles under large buildings and a scattering of others.
fn edit_sites(tiles: &[u32]) -> Vec<u32> {
    let large = |tile: u32| {
        let building: u32 = get_from_memory(tile + 0x10);
        building != 0 && matches!(unsafe { footprint_of(building) }, [width, depth, _] if width > 2 || depth > 2)
    };
    let tanks = tiles.iter().copied().filter(|&tile| get_from_memory::<u8>(tile + 0x85) & 0x20 != 0).step_by(5).take(8);
    let buildings = tiles.iter().copied().filter(|&tile| large(tile)).step_by(7).take(8);
    let others = tiles.iter().copied().filter(|&tile| bftile::can_change_elevation(tile)).step_by(97).take(16);
    tanks.chain(buildings).chain(others).collect()
}

/// `adjustCell` over the live map, then `restoreTerrain` of what it changed.
fn live_edits(checks: &mut Checks, live: &LiveMap) {
    let map = live.map;
    let sites = edit_sites(&live.tiles);
    let (mut edited, mut recorded) = (0usize, 0usize);
    for (case, &site) in sites.iter().enumerate() {
        let [x, y]: [i32; 2] = get_from_memory(site + 0x34);
        let size = 1 + case as i32 % 3;
        let height: i32 = get_from_memory(site + 0x3c);
        let level = height + [1, -1, 2, -2, 20, -20][case % 6];
        let stepwise = case % 2 == 0;
        let set_up = || {
            live.restore_tiles();
            save_to_memory(map + 0x1c, [x, y, x + size, y + size]);
            // A saved path on a tile without one would have `restoreTerrain` add an entity to the world.
            for &tile in &live.tiles {
                if get_from_memory::<u8>(tile + 0x83) & 0x8 == 0 && get_from_memory::<u32>(tile + 0x4c) != 0 {
                    save_to_memory(tile + 0x4c, 0u32);
                }
            }
            live.new_records();
        };
        check!(checks, format!("adjustCell(live ({x}, {y}) size {size}, level {level}, stepwise {stepwise})"), |pole| {
            set_up();
            let answer = adjust_cell(pole, map, level, stepwise);
            let result = (answer, live.changes(), live.records());
            live.free_records();
            result
        });
        for pending in [false, true] {
            check!(checks, format!("restoreTerrain(live ({x}, {y}) size {size}, level {level}, stepwise {stepwise}, pending {pending})"), |pole| {
                set_up();
                elevation::adjust_cell(map, level, stepwise);
                restore_terrain(pole, map, pending);
                let result = (live.changes(), live.moved_entities(), live.records(), get_from_memory::<u32>(map + 0x58));
                live.free_records();
                result
            });
        }
        set_up();
        edited += usize::from(elevation::adjust_cell(map, level, stepwise) && !live.changes().is_empty());
        recorded += live.records().0 .2.len();
        live.free_records();
    }
    if edited < 8 || recorded == 0 {
        checks.failures.push(format!("adjustCell edited the live map in {edited} of {} cases, recording {recorded} tiles", sites.len()));
    }
}

pub(crate) fn run_map_elevation_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_ELEVATION_LIVE";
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
    live_shapes(&mut checks, map, &tiles);
    let live = LiveMap::save(map, tiles);
    live_edits(&mut checks, &live);
    live.put_back();
    finish_test(&format!("{test_name} ({} tiles, {} cases)", live.tiles.len(), checks.cases), checks.failures, failure_log)
}
