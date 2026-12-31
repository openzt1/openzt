//! Compares terrain painting (`openzt/src/bfmap/painting.rs` and `BFTile::setTerrainType`) against vanilla, with the three
//! poles of `map_writers`. The vanilla pole runs with the painting detours off, so vanilla's own calls reach vanilla.
//!
//! - `MAP_PAINTING_FIXTURE`: the stand-in world of `map_elevation`, with scripted entities and terrain infos.
//! - `MAP_PAINTING_LIVE`: the live map. Every tile, record, selection and entity a pole changes is put back after it.

use openzt_detour::generated::{
    bfmap::{CAN_PAINT, GET_TERRAIN_PAINT_COST, PAINT_CELL},
    bftile::SET_TERRAIN_TYPE,
};

use super::map_elevation::{take_calls, LiveMap, Rng, TerrainManager, World, ENTITY_COUNT, HEIGHT, WIDTH};
use super::map_writers::{check, stock_freelist_with, Checks, Pole, TERRAIN_NODE_SIZE};
use crate::bfentity::geometry::world_map;
use crate::bfmap::{self, painting};
use crate::bftile;
use crate::detour_toggles;
use crate::globals::get_module_base;
use crate::reimplementation_tests::fake_object::GlobalOverride;
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};

const APP_DEV_MODE: u32 = crate::bfentity::APP + 0x442;
const TERRAIN_MGR_RVA: u32 = 0x0023_8058;
const ENTITY_TYPE: usize = 0x128;
const INFO_SIZE: u32 = 0x30;

/// Runs vanilla code with the painting detours off, so its `canPaint` and `setTerrainType` calls reach vanilla.
pub(super) fn real_painting<R>(body: impl FnOnce() -> R) -> R {
    let select = |module: &str, name: &str| (module.contains("bfmap::painting") && name == "CAN_PAINT") || (module.contains("bftile") && name == "SET_TERRAIN_TYPE");
    assert_eq!(detour_toggles::set_enabled_count(false, select), 2, "painting detours missing from the toggles");
    let answer = body();
    detour_toggles::set_enabled_count(true, select);
    answer
}

fn can_paint(pole: Pole, tile: u32, info: u32) -> u32 {
    let this = tile as *const u32;
    match pole {
        Pole::Port => u32::from(painting::can_paint(tile, info)),
        Pole::Vanilla => u32::from(real_painting(|| unsafe { CAN_PAINT.vanilla()(this, info as *const i32) })),
        Pole::Hooked => u32::from(unsafe { CAN_PAINT.hooked()(this, info as *const i32) }),
    }
}

fn set_terrain_type(pole: Pole, tile: u32, info: u32) {
    let (this, info_pointer) = (tile as *const u32, info as *const i32);
    match pole {
        Pole::Port => bftile::set_terrain_type(tile, info),
        Pole::Vanilla => real_painting(|| unsafe { SET_TERRAIN_TYPE.vanilla()(this, info_pointer) }),
        Pole::Hooked => unsafe { SET_TERRAIN_TYPE.hooked()(this, info_pointer) },
    }
}

fn paint_cell(pole: Pole, map: u32, info: u32) -> u32 {
    let this = map as *const u32;
    match pole {
        Pole::Port => u32::from(painting::paint_cell(map, info)),
        // Only `AL` is set.
        Pole::Vanilla => u32::from(real_painting(|| unsafe { PAINT_CELL.vanilla()(this, info as *const i32, true) })),
        Pole::Hooked => u32::from(unsafe { PAINT_CELL.hooked()(this, info as *const i32, true) }),
    }
}

fn paint_cost(pole: Pole, map: u32, terrain: u32) -> u32 {
    let this = map as *const u32;
    match pole {
        Pole::Port => painting::terrain_paint_cost(map, terrain),
        Pole::Vanilla => real_painting(|| unsafe { GET_TERRAIN_PAINT_COST.vanilla()(this, terrain) }),
        Pole::Hooked => unsafe { GET_TERRAIN_PAINT_COST.hooked()(this, terrain) },
    }
    .to_bits()
}

/// Entity types, saved and transient, for the units `canPaint` looks for.
struct Types([Box<[u8; 0x80]>; 2]);

impl Types {
    fn new() -> Self {
        let mut types = [Box::new([0u8; 0x80]), Box::new([0u8; 0x80])];
        types[1][0x6d] = 1;
        Types(types)
    }

    /// New tiles and entities: most tiles paintable and in the zoo, many of them water, tank or sloped, with entities that
    /// mostly can be in water and now and then must be.
    fn randomize(&self, world: &mut World, rng: &mut Rng) {
        world.randomize(rng, false);
        for entity in &mut world.entities.entities {
            entity.write(ENTITY_TYPE, self.0[rng.below(2) as usize].as_ptr() as u32);
            entity.write(0x20c, u32::from(rng.chance(80)) | if rng.chance(10) { 0x100 } else { 0 });
            entity.write(0x210, u32::from(rng.chance(15)) | if rng.chance(10) { 0x100 } else { 0 });
        }
        let tiles: Vec<u32> = world.tile_list().collect();
        for tile in tiles {
            let water = if rng.chance(45) { 1 + rng.below(3) as u8 } else { 0 };
            let other = rng.below(256) as u8 & 0xbc;
            save_to_memory(tile + 0x83, other | water | if rng.chance(92) { 0x40 } else { 0 });
            save_to_memory(tile + 0x87, u8::from(rng.chance(90)));
            save_to_memory(tile + 0x85, (rng.below(256) as u8 & !0x22) | if rng.chance(20) { 0x20 } else { 0 });
            if rng.chance(60) {
                save_to_memory(tile + 0x81, 0u8);
            }
            for slot in 0..8 {
                let entity = if rng.chance(12) { world.entities.address(rng.below(ENTITY_COUNT) as usize) } else { 0 };
                save_to_memory(tile + 0x04 + slot * 4, entity);
            }
        }
    }
}

/// A terrain info with any type and water depth.
fn random_info(rng: &mut Rng, info: &mut [u32; 12]) -> u32 {
    info[1] = if rng.chance(10) { 0x100 + rng.below(5) } else { rng.below(6) };
    info[2] = 2.5f32.to_bits();
    info[4] = [0, 0, 1, 1, 2, 7, u32::MAX][rng.below(7) as usize];
    info.as_ptr() as u32
}

fn single_tiles(checks: &mut Checks, types: &Types) {
    let mut world = World::new(1, 1);
    let tile = world.tile(0, 0);
    let mut rng = Rng(0x9a17);
    let mut info = [0u32; 12];
    let (mut allowed, mut refused) = (0usize, 0usize);
    for case in 0..6_000 {
        types.randomize(&mut world, &mut rng);
        let info = random_info(&mut rng, &mut info);
        let dev_mode = u8::from(rng.chance(5));
        save_to_memory(APP_DEV_MODE, dev_mode);
        let before = world.snapshot();
        check!(checks, format!("canPaint(case {case}, dev mode {dev_mode})"), |pole| {
            world.restore(&before);
            take_calls();
            let answer = can_paint(pole, tile, info);
            (answer, take_calls(), world.snapshot())
        });
        if painting::can_paint(tile, info) {
            allowed += 1;
        } else {
            refused += 1;
        }
        let info = if rng.chance(10) { 0 } else { info };
        check!(checks, format!("setTerrainType(case {case}, info {info:#x})"), |pole| {
            world.restore(&before);
            take_calls();
            set_terrain_type(pole, tile, info);
            (take_calls(), world.snapshot())
        });
    }
    save_to_memory(APP_DEV_MODE, 0u8);
    check!(checks, "canPaint(no tile)".to_string(), |pole| can_paint(pole, 0, info.as_ptr() as u32));
    if allowed < 1_000 || refused < 1_000 {
        checks.failures.push(format!("canPaint allowed {allowed} tiles and refused {refused}"));
    }
}

/// `paintCell` and `getTerrainPaintCost` over random selections.
fn selections(checks: &mut Checks, types: &Types, terrain: &TerrainManager) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let mut rng = Rng(0x3c57);
    let begin: u32 = get_from_memory(terrain.address() + 0x10);
    let count = (get_from_memory::<u32>(terrain.address() + 0x14) - begin) / INFO_SIZE;
    // Costs whose sums round.
    for (index, cost) in [0.1f32, 1234.567, 3.3, 16_777_215.0, 0.000_37].into_iter().enumerate() {
        save_to_memory(begin + index as u32 * INFO_SIZE + 0x8, cost);
    }
    stock_freelist_with(TERRAIN_NODE_SIZE, 256);
    let (mut painted, mut charged) = (0usize, 0usize);
    for case in 0..2_000 {
        types.randomize(&mut world, &mut rng);
        let (left, top) = (rng.between(-2, WIDTH - 1), rng.between(-2, HEIGHT - 1));
        let (right, bottom) = (left + rng.between(0, 4), top + rng.between(0, 4));
        for (offset, value) in [(0x1c, left), (0x20, top), (0x24, right), (0x28, bottom)] {
            world.set(offset, value);
        }
        let index = rng.below(count);
        let info = begin + index * INFO_SIZE;
        let before = world.snapshot();
        check!(checks, format!("paintCell(case {case}, [{left}, {top}, {right}, {bottom}], terrain {index})"), |pole| {
            world.restore(&before);
            world.new_records();
            take_calls();
            let answer = paint_cell(pole, map, info);
            let result = (answer, take_calls(), world.snapshot(), world.records());
            world.free_records();
            result
        });
        painted += usize::from(world.snapshot() != before);
        // A terrain the manager does not list may only be asked about where nothing is paintable.
        let index = if case % 20 == 0 {
            let tiles: Vec<u32> = world.tile_list().collect();
            tiles.into_iter().for_each(|tile| save_to_memory(tile + 0x87, 0u8));
            count + rng.below(3)
        } else {
            world.restore(&before);
            index
        };
        check!(checks, format!("getTerrainPaintCost(case {case}, [{left}, {top}, {right}, {bottom}], terrain {index})"), |pole| paint_cost(pole, map, index));
        charged += usize::from(painting::terrain_paint_cost(map, index) != 0.0);
    }
    if painted < 500 || charged < 500 {
        checks.failures.push(format!("paintCell painted {painted} worlds and getTerrainPaintCost charged for {charged}"));
    }
}

pub(crate) fn run_map_painting_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    let (guard, dev_mode): (u32, u8) = (get_from_memory(crate::bfentity::APP_GUARD), get_from_memory(APP_DEV_MODE));
    save_to_memory(crate::bfentity::APP_GUARD, crate::bfentity::APP_GUARD_INIT);
    save_to_memory(APP_DEV_MODE, 0u8);
    let types = Types::new();
    let terrain = TerrainManager::new();
    let installed = GlobalOverride::install_addr(TERRAIN_MGR_RVA, terrain.address());
    single_tiles(&mut checks, &types);
    selections(&mut checks, &types, &terrain);
    drop(installed);
    save_to_memory(crate::bfentity::APP_GUARD, guard);
    save_to_memory(APP_DEV_MODE, dev_mode);
    finish_test(&format!("MAP_PAINTING_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

/// `canPaint` of every terrain type on every live tile.
fn live_can_paint(checks: &mut Checks, tiles: &[u32], infos: &[u32]) {
    let pairs = || tiles.iter().flat_map(|&tile| infos.iter().map(move |&info| (tile, info)));
    let vanilla: Vec<u32> = real_painting(|| pairs().map(|(tile, info)| u32::from(unsafe { CAN_PAINT.vanilla()(tile as *const u32, info as *const i32) })).collect());
    for ((tile, info), vanilla) in pairs().zip(vanilla) {
        let port = u32::from(painting::can_paint(tile, info));
        let hooked = u32::from(unsafe { CAN_PAINT.hooked()(tile as *const u32, info as *const i32) });
        checks.compare(|| format!("canPaint(live tile {tile:#x}, info {info:#x})"), vanilla, port, hooked);
    }
}

/// `paintCell` and `getTerrainPaintCost` of every terrain type around tank tiles, fences, units and a scattering of others.
fn live_paint(checks: &mut Checks, live: &LiveMap, infos: &[u32]) {
    let map = live.map;
    let every = |step: usize, pick: &dyn Fn(u32) -> bool| live.tiles.iter().copied().filter(|&tile| pick(tile)).step_by(step).take(3).collect::<Vec<_>>();
    let sites = [
        every(7, &|tile| get_from_memory::<u8>(tile + 0x85) & 0x20 != 0),
        every(11, &|tile| (0x14..0x24).step_by(4).any(|offset| get_from_memory::<u32>(tile + offset) != 0)),
        every(5, &|tile| bftile::has_units(tile)),
        every(311, &|tile| bftile::is_in_zoo(tile, false)),
    ]
    .concat();
    let (mut painted, mut rewetted) = (0usize, 0usize);
    for (case, &site) in sites.iter().enumerate() {
        let [x, y]: [i32; 2] = get_from_memory(site + 0x34);
        let size = 1 + case as i32 % 3;
        let set_up = || {
            live.restore_tiles();
            save_to_memory(map + 0x1c, [x, y, x + size, y + size]);
            // The tank code raises this guard on the tiles it repaints.
            save_to_memory(site + 0x87, 1u8);
            live.new_records();
        };
        for (index, &info) in infos.iter().enumerate() {
            check!(checks, format!("paintCell(live ({x}, {y}) size {size}, terrain {index})"), |pole| {
                set_up();
                let answer = paint_cell(pole, map, info);
                let result = (answer, live.changes(), live.moved_entities(), live.records());
                live.free_records();
                result
            });
            set_up();
            check!(checks, format!("getTerrainPaintCost(live ({x}, {y}) size {size}, terrain {index})"), |pole| paint_cost(pole, map, index as u32));
            let water = get_from_memory::<u8>(site + 0x83) & 0x3 != 0;
            painted += usize::from(painting::paint_cell(map, info));
            rewetted += usize::from(water != (get_from_memory::<u8>(site + 0x83) & 0x3 != 0));
            live.free_records();
        }
    }
    if painted < 20 || rewetted == 0 {
        checks.failures.push(format!("paintCell painted the live map {painted} times over {} sites, turning a site to or from water {rewetted} times", sites.len()));
    }
}

pub(crate) fn run_map_painting_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_PAINTING_LIVE";
    let mut checks = Checks::default();
    let base = get_module_base("zoo.exe") as u32;
    let manager: u32 = get_from_memory(base + TERRAIN_MGR_RVA);
    let Some(map) = world_map().filter(|_| manager != 0) else {
        return finish_test(&format!("{test_name} (skipped: no map)"), checks.failures, failure_log);
    };
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
    let tiles: Vec<u32> = (0..height).flat_map(|y| (0..width).map(move |x| bfmap::get_tile_at(map, x, y))).filter(|&tile| tile != 0).collect();
    let infos: Vec<u32> = (get_from_memory::<u32>(manager + 0x10)..get_from_memory(manager + 0x14)).step_by(INFO_SIZE as usize).collect();
    if tiles.is_empty() || infos.is_empty() {
        checks.failures.push(format!("the live map has {} tiles and {} terrain types", tiles.len(), infos.len()));
        return finish_test(test_name, checks.failures, failure_log);
    }
    live_can_paint(&mut checks, &tiles, &infos);
    let live = LiveMap::save(map, tiles);
    live_paint(&mut checks, &live, &infos);
    live.put_back();
    finish_test(&format!("{test_name} ({} tiles, {} terrain types, {} cases)", live.tiles.len(), infos.len(), checks.cases), checks.failures, failure_log)
}
