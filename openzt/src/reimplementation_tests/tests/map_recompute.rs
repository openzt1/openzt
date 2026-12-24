//! Compares the neighbour validation and terrain cost passes (`openzt/src/bfmap.rs` and `BFTile::validatePositions` in
//! `openzt/src/bftile.rs`) against vanilla, with the three poles of `map_writers`. The detours themselves are covered by
//! `BFMAP_DETOURS_ENABLED` and `MAP_WRITERS_DETOURS_ENABLED`.
//!
//! - `MAP_RECOMPUTE_FIXTURE`: standalone tiles and maps, a scripted unit and entities that record the virtual calls made
//!   on them, and a stand-in terrain manager and AI manager.
//! - `MAP_RECOMPUTE_LIVE`: every tile of the live map. Whatever a pole changes is put back after it.

use std::sync::Mutex;

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfmap::{CLEAR_SAVED_PATH, UPDATE_TERRAIN_COST, VALIDATE_NEIGHBORS, VALIDATE_NEIGHBORS_TO_ME},
    bftile::VALIDATE_POSITIONS,
};

use super::map_writers::{check, freelist_change, list_values, new_list, new_terrain_tree, stock_freelist_with, terrain_tree, Checks, Map, Pole, TERRAIN_NODE_SIZE, TILE_WORDS};
use crate::bfentity::geometry::world_map;
use crate::bfmap;
use crate::bftile;
use crate::globals::get_module_base;
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};
use crate::vanilla_rbtree::{rb_find, rb_map_insert_words, rb_tree_destroy, walk_nodes};
use crate::zoostatus::globals::raw_globals::{ANIMAL_TYPE_CHECK_RVA, GUEST_TYPE_CHECK_RVA};

const AIMGR_RVA: u32 = 0x0023_8098;
const AIMGR_CORNER_CUTTING: u32 = 0x120;
const TERRAIN_MGR_RVA: u32 = 0x0023_8058;

/// Where a scripted entity keeps what it does when revalidated, and the address or value that acts on.
const ACTION: usize = 0x200;
const TARGET: usize = 0x204;
/// Where a scripted unit keeps the seed and the percentage of the steps it refuses, and its `diagonalOK` answer.
const SEED: usize = 0x208;
const REFUSED_PERCENT: usize = 0x20c;
const DIAGONAL_OK: usize = 0x214;
const UNIT_USES_EDGE_COST: usize = 0x210;
/// The unit a scripted entity appends to the tile's list.
const APPENDED: usize = 0x218;

/// The virtual calls made on scripted objects, as `(slot, object, arguments)`.
static CALLS: Mutex<Vec<(u32, u32, [u32; 2])>> = Mutex::new(Vec::new());

fn record(slot: u32, object: u32, arguments: [u32; 2]) {
    CALLS.lock().unwrap().push((slot, object, arguments));
}

fn recorded<T>(call: impl FnOnce() -> T) -> (T, Vec<(u32, u32, [u32; 2])>) {
    CALLS.lock().unwrap().clear();
    let answer = call();
    (answer, std::mem::take(&mut *CALLS.lock().unwrap()))
}

const ACTION_CLEAR_WORD: u32 = 1;
const ACTION_UNLIST: u32 = 2;
const ACTION_APPEND: u32 = 3;

unsafe extern "thiscall" fn revalidate(this: u32, snap: u32) {
    record(0x84, this, [snap & 0xff, 0]);
    let target: u32 = get_from_memory(this + TARGET as u32);
    match get_from_memory::<u32>(this + ACTION as u32) {
        ACTION_CLEAR_WORD => save_to_memory(target, 0u32),
        ACTION_UNLIST => vanilla_list::remove_matching(target, this),
        ACTION_APPEND => {
            // Only once, so the walk ends.
            let appended: u32 = get_from_memory(this + APPENDED as u32);
            if !vanilla_list::nodes(target).any(|node| vanilla_list::value(node) == appended) {
                vanilla_list::push_back(target, appended);
            }
        }
        _ => {}
    }
}

fn hash(words: [u32; 4]) -> u32 {
    words.into_iter().fold(0x811c_9dc5u32, |hash, word| (hash ^ word).wrapping_mul(0x0100_0193).rotate_left(11))
}

/// Whether the scripted unit refuses the step its arguments describe.
fn refuses(unit: u32, first: u32, second: u32) -> bool {
    let tile_key = |tile: u32| if tile == 0 { u32::MAX } else { get_from_memory::<u32>(tile + 0x34) << 16 ^ get_from_memory::<u32>(tile + 0x38) };
    let seed: u32 = get_from_memory(unit + SEED as u32);
    hash([seed, tile_key(first), second, seed.rotate_left(16)]) % 100 < get_from_memory(unit + REFUSED_PERCENT as u32)
}

unsafe extern "thiscall" fn footprint(this: u32, _out: *mut i32, _flag: u32) -> *const i32 {
    static ONE_BY_ONE: [i32; 3] = [1, 1, 0];
    record(0x94, this, [0, 0]);
    ONE_BY_ONE.as_ptr()
}

unsafe extern "thiscall" fn tank_step_ok(this: u32, from: u32, from_z: i32, to: u32, to_z: i32) -> u32 {
    record(0x154, this, [from, to]);
    u32::from(!refuses(this, from, to.wrapping_add((from_z - to_z) as u32)))
}

unsafe extern "thiscall" fn edge_cost(this: u32, from: u32, direction: i32) -> i32 {
    record(0x160, this, [from, direction as u32]);
    if refuses(this, from, direction as u32) {
        bfmap::max_cost()
    } else {
        bfmap::max_cost() - 1
    }
}

unsafe extern "thiscall" fn can_ignore_blocking(this: u32, tile: u32) -> u32 {
    record(0x18c, this, [tile, 0]);
    0x100
}

unsafe extern "thiscall" fn diagonal_ok(this: u32) -> u32 {
    record(0x1ac, this, [0, 0]);
    get_from_memory(this + DIAGONAL_OK as u32)
}

struct Entities {
    entities: Vec<FakeObject<class::AnyEntity>>,
    _vtable: Box<[u32; 0x200 / 4]>,
}

impl Entities {
    fn new(count: usize) -> Self {
        let mut vtable = Box::new([0u32; 0x200 / 4]);
        let slots = [
            (0x84, revalidate as *const () as u32),
            (0x94, footprint as *const () as u32),
            (0x154, tank_step_ok as *const () as u32),
            (0x160, edge_cost as *const () as u32),
            (0x18c, can_ignore_blocking as *const () as u32),
            (0x1ac, diagonal_ok as *const () as u32),
        ];
        for (slot, function) in slots {
            vtable[slot / 4] = function;
        }
        let entities = (0..count)
            .map(|_| {
                let mut entity = FakeObject::<class::AnyEntity>::new();
                entity.write(0, vtable.as_ptr() as u32);
                entity
            })
            .collect();
        Entities { entities, _vtable: vtable }
    }

    fn address(&self, index: usize) -> u32 {
        self.entities[index].addr()
    }
}

struct Rng(u32);

impl Rng {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 = self.0.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
        (self.0 >> 16) % bound
    }
}

fn validate_positions(pole: Pole, tile: u32, map: u32, mark_changed: bool) {
    let (this, map_pointer) = (tile as *const u32, map as *const u32);
    match pole {
        Pole::Port => bftile::validate_positions(tile, mark_changed),
        Pole::Vanilla => unsafe { VALIDATE_POSITIONS.vanilla()(this, map_pointer, mark_changed) },
        Pole::Hooked => unsafe { VALIDATE_POSITIONS.hooked()(this, map_pointer, mark_changed) },
    }
}

fn neighbors_to_me(pole: Pole, map: u32, position: [i32; 3], unit: u32, tank: bool) -> u32 {
    let (this, unit_pointer) = (map as *const u32, unit as *const i32);
    match pole {
        Pole::Port => u32::from(bfmap::validate_neighbors_to_me(map, position, unit, tank)),
        Pole::Vanilla => unsafe { VALIDATE_NEIGHBORS_TO_ME.vanilla()(this, position.as_ptr(), unit_pointer, i8::from(tank)) },
        Pole::Hooked => unsafe { VALIDATE_NEIGHBORS_TO_ME.hooked()(this, position.as_ptr(), unit_pointer, i8::from(tank)) },
    }
}

fn neighbors(pole: Pole, map: u32, position: [i32; 3], unit: u32, tank: bool) -> bool {
    let (this, unit_pointer, vector) = (map as *const u32, unit as *const u32, IVec3::from_array(position));
    match pole {
        Pole::Port => bfmap::validate_neighbors(map, position, unit, tank),
        Pole::Vanilla => unsafe { VALIDATE_NEIGHBORS.vanilla()(this, &vector, unit_pointer, tank) },
        Pole::Hooked => unsafe { VALIDATE_NEIGHBORS.hooked()(this, &vector, unit_pointer, tank) },
    }
}

fn update_terrain_cost(pole: Pole, map: u32) -> u32 {
    let this = map as *const u32;
    match pole {
        Pole::Port => bfmap::update_terrain_cost(map),
        Pole::Vanilla => unsafe { UPDATE_TERRAIN_COST.vanilla()(this) },
        Pole::Hooked => unsafe { UPDATE_TERRAIN_COST.hooked()(this) },
    }
    .to_bits()
}

fn clear_saved_path(pole: Pole, map: u32, tile: u32) {
    let this = map as *const u32;
    match pole {
        Pole::Port => bfmap::clear_saved_path(map, tile),
        Pole::Vanilla => unsafe { CLEAR_SAVED_PATH.vanilla()(this, tile) },
        Pole::Hooked => unsafe { CLEAR_SAVED_PATH.hooked()(this, tile) },
    }
}

fn tile_words(tile: u32) -> [u32; TILE_WORDS] {
    get_from_memory(tile)
}

/// Every word of a tile after its unit list, and the list's values.
type TileState = (Vec<u32>, Vec<u32>);

fn tile_state(tile: u32) -> TileState {
    (tile_words(tile)[1..].to_vec(), list_values(tile))
}

fn set_tile_state(tile: u32, (words, units): &TileState) {
    for (index, &word) in words.iter().enumerate() {
        save_to_memory(tile + 4 + index as u32 * 4, word);
    }
    if list_values(tile) != *units {
        let list: u32 = get_from_memory(tile);
        vanilla_list::clear(list);
        for &unit in units {
            vanilla_list::push_back(list, unit);
        }
    }
}

/// Entities `0..4` are the occupants, `4..8` the fences and `8..12` the listed units, the last of which is only there
/// for an action to append.
fn tile_positions(checks: &mut Checks) {
    let mut fakes = Entities::new(12);
    let mut tile = FakeObject::<class::BfTile>::new();
    let address = tile.addr();
    let mut rng = Rng(0x7117);
    let spare = fakes.address(11);
    stock_freelist_with(WORD_NODE_SIZE, 16);
    for case in 0..4_000 {
        let present = rng.below(256);
        let listed = rng.below(4);
        vanilla_list::construct(address, WORD_NODE_SIZE);
        let sentinel: u32 = get_from_memory(address);
        for index in 0..8 {
            let entity = if present >> index & 1 != 0 { fakes.address(index as usize) } else { 0 };
            tile.write(0x04 + index as usize * 4, entity);
        }
        for unit in 8..8 + listed {
            vanilla_list::push_back(sentinel, fakes.address(unit as usize));
        }
        for index in 0..11 {
            // Occupants and fences empty a slot, their own or another; listed units change the list.
            let (action, target) = if rng.below(100) < 70 {
                (0, 0)
            } else if index < 8 {
                (ACTION_CLEAR_WORD, address + 0x04 + rng.below(8) * 4)
            } else {
                (ACTION_UNLIST + rng.below(2), sentinel)
            };
            fakes.entities[index].write(ACTION, action);
            fakes.entities[index].write(TARGET, target);
            fakes.entities[index].write(APPENDED, spare);
        }
        let flags = rng.below(256) as u8;
        tile.write(0x85, flags);
        let mark_changed = rng.below(2) == 0;
        let before = tile_state(address);
        check!(checks, format!("validatePositions(case {case}, slots {present:#x}, {listed} listed, mark {mark_changed})"), |pole| {
            set_tile_state(address, &before);
            let ((), calls) = recorded(|| validate_positions(pole, address, 0, mark_changed));
            (calls, tile_state(address))
        });
        vanilla_list::destroy(address, WORD_NODE_SIZE);
    }
}

fn neighbor_validation(checks: &mut Checks) {
    let mut fakes = Entities::new(1);
    let unit = fakes.address(0);
    fakes.entities[0].write(UNIT_USES_EDGE_COST, 1u8);
    let mut map = Map::new(4, 3);
    // A scattering of tank tiles.
    for (index, tile) in map.tiles.chunks_mut(TILE_WORDS).enumerate() {
        tile[0x84 / 4] = if index % 5 == 2 { 0x20 << 8 } else { 0 };
    }
    let address = map.address();
    let manager_global = get_module_base("zoo.exe") as u32 + AIMGR_RVA;
    let real_manager: u32 = get_from_memory(manager_global);
    // fake-size-ok: the functions under test read only the corner-cutting byte at +0x120.
    let mut manager = vec![0u8; 0x140];
    save_to_memory(manager_global, manager.as_mut_ptr() as u32);
    let manager_address = manager.as_ptr() as u32;
    let mut rng = Rng(0xace);
    let (mut open, mut closed) = (0usize, 0usize);
    for case in 0..6_000 {
        let position = [rng.below(6) as i32 - 1, rng.below(5) as i32 - 1, rng.below(3) as i32 - 1];
        let tank = rng.below(2) == 0;
        let corner_cutting = rng.below(2) as u8;
        save_to_memory(manager_address + AIMGR_CORNER_CUTTING, corner_cutting);
        fakes.entities[0].write(DIAGONAL_OK, [0u32, 1, 0x100][rng.below(3) as usize]);
        fakes.entities[0].write(SEED, case as u32 * 0x9e37 + rng.below(0x1_0000));
        fakes.entities[0].write(REFUSED_PERCENT, [0u32, 60, 85, 95, 100][rng.below(5) as usize]);
        let label = || format!("(case {case}, {position:?}, tank {tank}, corner cutting {corner_cutting})");
        check!(checks, format!("validateNeighborsToMe{}", label()), |pole| recorded(|| neighbors_to_me(pole, address, position, unit, tank)));
        check!(checks, format!("validateNeighbors{}", label()), |pole| recorded(|| neighbors(pole, address, position, unit, tank)));
        if bfmap::validate_neighbors(address, position, unit, tank) {
            open += 1;
        } else {
            closed += 1;
        }
    }
    save_to_memory(manager_global, real_manager);
    if open < 500 || closed < 500 {
        checks.failures.push(format!("validateNeighbors found {open} open and {closed} closed positions"));
    }
}

/// A terrain manager listing one info per cost.
struct TerrainTypes {
    manager: Vec<u32>,
    _infos: Vec<u32>,
}

impl TerrainTypes {
    fn new(costs: &[f32]) -> Self {
        let mut infos = vec![0u32; costs.len() * 0x30 / 4];
        for (info, cost) in infos.chunks_mut(0x30 / 4).zip(costs) {
            info[2] = cost.to_bits();
        }
        // fake-size-ok: the function under test reads only the vector at +0x10.
        let mut manager = vec![0u32; 0x20 / 4];
        manager[0x10 / 4] = infos.as_ptr() as u32;
        manager[0x14 / 4] = infos.as_ptr() as u32 + infos.len() as u32 * 4;
        TerrainTypes { manager, _infos: infos }
    }
}

const COSTS: [f32; 7] = [0.0, 0.1, 1.5, 33.333_332, 16_777_215.0, -7.7, 123.456];

fn terrain_costs(checks: &mut Checks) {
    const WIDTH: i32 = 7;
    const HEIGHT: i32 = 5;
    let mut map = Map::new(WIDTH, HEIGHT);
    let address = map.address();
    let types = TerrainTypes::new(&COSTS);
    let manager_global = get_module_base("zoo.exe") as u32 + TERRAIN_MGR_RVA;
    let real_manager: u32 = get_from_memory(manager_global);
    save_to_memory(manager_global, types.manager.as_ptr() as u32);
    stock_freelist_with(TERRAIN_NODE_SIZE, 128);
    stock_freelist_with(WORD_NODE_SIZE, 16);

    let mut rng = Rng(0xc057);
    let (mut charged, mut retyped) = (0usize, 0usize);
    for case in 0..600 {
        new_terrain_tree(address + 0x3c, 0);
        new_terrain_tree(address + 0x4c, 0);
        let listed = rng.below(4);
        let step_cost = [0.0f32, 0.3, 1.0, 7.77, 1000.001, -2.5][rng.below(6) as usize];
        map.set(0x5c, step_cost.to_bits());
        let tiles: Vec<u32> = (0..WIDTH * HEIGHT).map(|index| bfmap::get_tile_at(address, index % WIDTH, index / WIDTH)).collect();
        let shape = |rng: &mut Rng, tile: u32| {
            save_to_memory(tile + 0x3c, rng.below(9) as i32 - 4);
            save_to_memory(tile + 0x81, rng.below(256) as u8);
        };
        let saved_percent = rng.below(101);
        for &tile in &tiles {
            shape(&mut rng, tile);
            save_to_memory(tile + 0x80, rng.below(COSTS.len() as u32) as u8);
            if rng.below(100) < saved_percent {
                bfmap::save_tile_terrain(address, tile);
            }
        }
        for &tile in &tiles {
            if rng.below(100) < 60 {
                shape(&mut rng, tile);
            }
            if rng.below(100) < 40 {
                save_to_memory(tile + 0x80, rng.below(COSTS.len() as u32) as u8);
            }
            if let Some(node) = rb_find(address + 0x3c, get_from_memory::<u32>(tile + 0x34) << 16 | get_from_memory::<u32>(tile + 0x38)) {
                retyped += usize::from(get_from_memory::<u8>(node + 0x26) != get_from_memory::<u8>(tile + 0x80));
            }
        }
        let tiles_before: Vec<u32> = map.tiles.clone();
        check!(checks, format!("updateTerrainCost(case {case}, step cost {step_cost}, {listed} listed)"), |pole| {
            new_list(address + 0x48, &(1..=listed).collect::<Vec<u32>>());
            save_to_memory(address + 0x58, 99.5f32);
            let mut answer = 0;
            let change = freelist_change(|| answer = update_terrain_cost(pole, address));
            let header: [u32; 2] = get_from_memory(address + 0x58);
            let result = (answer, header, list_values(address + 0x48), change, terrain_tree(address + 0x3c), map.tiles == tiles_before);
            vanilla_list::destroy(address + 0x48, WORD_NODE_SIZE);
            result
        });
        charged += usize::from(get_from_memory::<f32>(address + 0x58) != 0.0);
        rb_tree_destroy(address + 0x3c, TERRAIN_NODE_SIZE);
        rb_tree_destroy(address + 0x4c, TERRAIN_NODE_SIZE);
    }
    save_to_memory(manager_global, real_manager);
    if charged < 300 || retyped < 1000 {
        checks.failures.push(format!("updateTerrainCost charged {charged} cases over {retyped} retyped tiles"));
    }
}

fn saved_paths(checks: &mut Checks) {
    const WIDTH: i32 = 5;
    const HEIGHT: i32 = 4;
    let map = Map::new(WIDTH, HEIGHT);
    let address = map.address();
    // Tiles on the map and around it, the latter with records too.
    let positions: Vec<[i32; 2]> = (-1..=WIDTH).flat_map(|x| (-1..=HEIGHT).map(move |y| [x, y])).collect();
    let tiles = Map::new(positions.len() as i32, 1);
    let tile = |index: usize| bfmap::get_tile_at(tiles.address(), index as i32, 0);
    for (index, &position) in positions.iter().enumerate() {
        save_to_memory(tile(index) + 0x34, position);
    }
    stock_freelist_with(TERRAIN_NODE_SIZE, 128);
    let mut rng = Rng(0x9a7);
    for case in 0..40 {
        let held: Vec<(bool, bool)> = positions.iter().map(|_| (rng.below(3) != 0, rng.below(3) != 0)).collect();
        check!(checks, format!("clearSavedPath(case {case})"), |pole| {
            new_terrain_tree(address + 0x3c, 0);
            new_terrain_tree(address + 0x4c, 0);
            for (&[x, y], &(saved, pending)) in positions.iter().zip(&held) {
                let key = (x as u32).wrapping_shl(16).wrapping_add(y as u32);
                for (container, present) in [(address + 0x3c, saved), (address + 0x4c, pending)] {
                    if present {
                        rb_map_insert_words(container, key, &[1, 2, 3, 4, 5, 6]);
                    }
                }
            }
            let mut seen = Vec::new();
            let change = freelist_change(|| {
                for index in (0..positions.len()).step_by(2) {
                    clear_saved_path(pole, address, tile(index));
                    seen.push((terrain_tree(address + 0x3c), terrain_tree(address + 0x4c)));
                }
            });
            rb_tree_destroy(address + 0x3c, TERRAIN_NODE_SIZE);
            rb_tree_destroy(address + 0x4c, TERRAIN_NODE_SIZE);
            (seen, change)
        });
    }
}

pub(crate) fn run_map_recompute_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    tile_positions(&mut checks);
    neighbor_validation(&mut checks);
    terrain_costs(&mut checks);
    saved_paths(&mut checks);
    finish_test(&format!("MAP_RECOMPUTE_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

/// The fields of a live entity that revalidating its position writes: the position, the height above the terrain and the
/// word at `+0x130`.
type Placement = ([i32; 4], u32);

fn placement(entity: u32) -> Placement {
    (get_from_memory(entity + 0x114), get_from_memory(entity + 0x130))
}

fn set_placement(entity: u32, (position, cached): Placement) {
    save_to_memory(entity + 0x114, position);
    save_to_memory(entity + 0x130, cached);
}

fn entities_on(tile: u32) -> Vec<u32> {
    let mut entities: Vec<u32> = (0..8).map(|slot| get_from_memory(tile + 0x04 + slot * 4)).filter(|&entity| entity != 0).collect();
    entities.extend(list_values(tile));
    entities.sort_unstable();
    entities.dedup();
    entities
}

fn live_tile_positions(checks: &mut Checks, map: u32, tiles: &[u32]) {
    let (mut validated, mut settled) = (0usize, 0usize);
    for (index, &tile) in tiles.iter().enumerate() {
        let entities = entities_on(tile);
        let original_tile = tile_state(tile);
        validate_positions(Pole::Vanilla, tile, map, false);
        let original: Vec<Placement> = entities.iter().map(|&entity| placement(entity)).collect();
        let restore = || {
            set_tile_state(tile, &original_tile);
            entities.iter().zip(&original).for_each(|(&entity, &placement)| set_placement(entity, placement));
        };
        let mark_changed = index % 2 == 0;
        check!(checks, format!("validatePositions(live tile {tile:#x}, {} entities, mark {mark_changed})", entities.len()), |pole| {
            restore();
            // Lifted off the ground, so a pass that skips an entity shows.
            for (&entity, &(mut position, _)) in entities.iter().zip(&original) {
                position[2] += 5;
                set_placement(entity, (position, 1));
            }
            validate_positions(pole, tile, map, mark_changed);
            let placements: Vec<Placement> = entities.iter().map(|&entity| placement(entity)).collect();
            (tile_state(tile), placements)
        });
        validated += entities.len();
        settled += entities.iter().zip(&original).filter(|&(&entity, &(position, _))| placement(entity).0[2] == position[2]).count();
        restore();
        validate_positions(Pole::Vanilla, tile, map, false);
        restore();
    }
    if settled == 0 {
        checks.failures.push(format!("validatePositions put none of {validated} lifted entities back"));
    }
}

fn live_neighbor_validation(checks: &mut Checks, map: u32, width: i32, height: i32) {
    let mut walkers = super::bfmap::live_units(3, ANIMAL_TYPE_CHECK_RVA);
    walkers.extend(super::bfmap::live_units(3, GUEST_TYPE_CHECK_RVA));
    if walkers.is_empty() {
        checks.failures.push("no live units to validate neighbours for".to_string());
    }
    // Interior tiles only: `validate` does not bounds-check the position stepped from.
    for &(unit, _, _) in &walkers {
        for y in (1..height - 1).step_by(3) {
            for x in (1..width - 1).step_by(3) {
                for tank in [false, true] {
                    let position = [x, y, 0];
                    check!(checks, format!("validateNeighborsToMe(unit {unit:#x}, {position:?}, tank {tank})"), |pole| neighbors_to_me(pole, map, position, unit, tank));
                    check!(checks, format!("validateNeighbors(unit {unit:#x}, {position:?}, tank {tank})"), |pole| neighbors(pole, map, position, unit, tank));
                }
            }
        }
    }
}

/// Runs over the live map's own terrain records, or over records made here when it has none. The records, the tiles, the
/// cost and the list at `+0x48` are put back.
fn live_terrain_records(checks: &mut Checks, map: u32, tiles: &[u32]) {
    let records: (u32, u32) = (get_from_memory(map + 0x40), get_from_memory(map + 0x50));
    let listed = list_values(map + 0x48);
    let real_cost: u32 = get_from_memory(map + 0x58);
    let originals: Vec<[u32; TILE_WORDS]> = tiles.iter().map(|&tile| tile_words(tile)).collect();
    let made = records == (0, 0);
    if made {
        tiles.iter().step_by(7).for_each(|&tile| bfmap::save_tile_terrain(map, tile));
    }
    let key = |tile: u32| get_from_memory::<u32>(tile + 0x34) << 16 | get_from_memory::<u32>(tile + 0x38);
    let changed: Vec<u32> = tiles.iter().copied().filter(|&tile| rb_find(map + 0x3c, key(tile)).is_some()).collect();
    for (index, &tile) in changed.iter().enumerate() {
        save_to_memory(tile + 0x3c, get_from_memory::<i32>(tile + 0x3c) + (index % 5) as i32 - 2);
        if index % 3 == 0 {
            let terrain: u8 = get_from_memory(tile + 0x80);
            save_to_memory(tile + 0x80, u8::from(terrain == 0));
        }
    }
    check!(checks, format!("updateTerrainCost(live map, {} recorded tiles)", changed.len()), |pole| update_terrain_cost(pole, map));
    if get_from_memory::<f32>(map + 0x58) == 0.0 {
        checks.failures.push(format!("updateTerrainCost charged nothing for {} recorded tiles", changed.len()));
    }

    let node_words = |container: u32| walk_nodes(get_from_memory(container)).map(|node| (node, get_from_memory::<u32>(node + 0x28))).collect::<Vec<_>>();
    let saved_words: Vec<(u32, u32)> = [map + 0x3c, map + 0x4c].into_iter().flat_map(node_words).collect();
    let set_words = |mark: Option<u32>| saved_words.iter().for_each(|&(node, word)| save_to_memory(node + 0x28, mark.unwrap_or(word)));
    check!(checks, "clearSavedPath(live map)".to_string(), |pole| {
        set_words(Some(0x1234));
        tiles.iter().step_by(2).for_each(|&tile| clear_saved_path(pole, map, tile));
        (node_words(map + 0x3c), node_words(map + 0x4c))
    });
    set_words(None);

    if made {
        bfmap::clear_tile_terrain(map, false);
        bfmap::clear_tile_terrain(map, true);
    }
    for (&tile, words) in tiles.iter().zip(&originals) {
        save_to_memory(tile, *words);
    }
    let list: u32 = get_from_memory(map + 0x48);
    vanilla_list::clear(list);
    listed.into_iter().for_each(|value| vanilla_list::push_back(list, value));
    save_to_memory(map + 0x58, real_cost);
}

pub(crate) fn run_map_recompute_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_RECOMPUTE_LIVE";
    let mut checks = Checks::default();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), checks.failures, failure_log);
    };
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
    let tiles: Vec<u32> = (0..height).flat_map(|y| (0..width).map(move |x| bfmap::get_tile_at(map, x, y))).filter(|&tile| tile != 0).collect();

    live_neighbor_validation(&mut checks, map, width, height);
    live_terrain_records(&mut checks, map, &tiles);
    live_tile_positions(&mut checks, map, &tiles);
    if tiles.is_empty() {
        checks.failures.push("the live map has no tiles".to_string());
    }

    finish_test(&format!("{test_name} ({} tiles, {} cases)", tiles.len(), checks.cases), checks.failures, failure_log)
}
