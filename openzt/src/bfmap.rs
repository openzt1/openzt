//! `BFMap`'s movement rules: whether a unit can step from one grid position onto a neighbour. The A* search asks for
//! every neighbour it expands (through `BFPathFinder::validate`), and `BFUnit`'s path movement and the animals' own
//! stepping call `validate` directly.
//!
//! - [`get_collision`] (`0x00414852`): whether one occupant of a tile blocks the unit.
//! - [`validate_not_blocked`] (`0x00413f43`): the occupants of both tiles against the unit's footprint. A diagonal step
//!   first checks the two orthogonal routes around the corner by calling itself.
//! - [`validate`] (`0x004140c6`): bounds, `validateNotBlocked`, the tank or tile-edge rules, and the path cost.
//!
//! All three only read game state. The decompile of `validateNotBlocked` has lost most of its return values, so the
//! body follows the assembly (and macOS's `BFMap::validateNotBlocked`, whose structure matches it).
//!
//! The pure geometry queries ported callers use directly (none of them reads anything but the tiles, the map's size or
//! the unit's position, and none of them uses the `this` register that `generated.rs` lists for a few):
//! [`get_tile_at`], [`get_neighbor`], [`tile_direction`] and [`direction_of_offset`] (`getDirection`),
//! [`nearest_tile_direction`] and [`nearest_direction_of_offset`] (`getNearestDirection`), [`distance_cartesian`],
//! [`distance_cartesian_squared`], [`are_neighbors`], [`is_close_direction`], [`turning_direction`], and the two `BFTile`
//! slope queries [`is_gently_sloped`] and [`corner_elevation`]. Each address is detoured too, so un-ported callers get
//! the same answers. `getNearestDirection` and `distanceCartesian` run on the x87 stack at the precision the FPU is set
//! to, as vanilla does.
//!
//! The map's own writers and coordinate queries are here too: [`selection`], [`selection_for_drawing`],
//! [`tile_in_selection`], [`world_to_grid`], [`world_to_tile_ptr`], [`world_to_tile_offset`], [`subtile_quadrant`],
//! [`world_to_virtual`], its inverse over the terrain [`virtual_to_world`], [`height_above_terrain`], [`set_height_above_terrain`], the overlay list, the shadow set (a `std::set<BFEntity*>` at
//! `+0x68`), [`add_edge`], [`remove_edge`], [`save_tile_terrain`], [`clear_tile_terrain`], [`clear_saved_path`],
//! [`update_terrain_cost`], the four neighbour vectors
//! ([`write_neighbors`], [`write_all_neighbors`], [`write_position_neighbors`],
//! [`write_all_position_neighbors`]) and the direction vector
//! ([`proper_directions`], [`write_proper_directions`]).
//!
//! ## Tile layout read here
//! `+0x04..+0x14` four occupant slots (two rows of two), `+0x10` is the slot a building footprint tile keeps its
//! building in, `+0x34` the grid position, `+0x85` flags (`0x20` marks a tank tile).
//!
//! ## Unit vtable slots used
//! `+0x94` footprint, `+0x154` tank-step test, `+0x160` edge cost, `+0x18c` can-ignore-blocking, `+0x1ac` diagonal-ok;
//! on an occupant `+0xb8` is-walkable-by and `+0xe4` height.
//!
//! The per-tile unit lists and occupant slots are written by [`occupancy`], elevations are edited by [`elevation`],
//! terrain is painted by [`painting`] and the selection and map size are set by [`sizing`].
//!
//! ## Differences from vanilla
//! Vanilla reads an occupant slot of a null tile (a neighbour of an edge tile that is off the map) and faults; the port
//! treats a null tile as empty. `validateNotBlocked`'s same-tile building branch asks the building two questions
//! (`+0x94`, `+0xb8`) and then returns `1` whatever the answers are; the port skips them. `removeShadow` of an entity
//! that is not in the shadow set erases the set's `end()`, corrupting the tree; the port leaves the set alone.

pub(crate) mod elevation;
pub(crate) mod occupancy;
pub(crate) mod painting;
pub(crate) mod persistence;
pub(crate) mod sizing;

use std::ffi::c_void;

use glam::i32::IVec3;
use openzt_detour::{
    generated::{
        bfentity::{GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE},
        bfmap::{
            ADD_EDGE, ADD_OVERLAY, ADD_SHADOW, ARE_NEIGHBORS, CLEAR_TILE_TERRAIN, CONSTRUCTOR as BFMAP_CONSTRUCTOR, DISTANCE_CARTESIAN, DISTANCE_CARTESIAN_SQUARED, GET_ALL_NEIGHBORS, GET_COLLISION, GET_DIRECTION_0,
            GET_DIRECTION_1, GET_HEIGHT_ABOVE_TERRAIN, GET_NEAREST_DIRECTION_0, GET_NEAREST_DIRECTION_1, GET_NEIGHBORS_0, GET_NEIGHBORS_1, GET_NEIGHBOR_0, GET_PROPER_DIRECTION, GET_SELECTION, GET_TILE_AT,
            GET_TURNING_DIRECTION, IS_CLOSE_DIRECTION, REMOVE_EDGE, REMOVE_OVERLAY, REMOVE_SHADOW, SAVE_TILE_TERRAIN, SET_HEIGHT_ABOVE_TERRAIN, VALIDATE, VALIDATE_NOT_BLOCKED, WORLD_TO_TILE,
            WORLD_TO_VIRTUAL, GET_SELECTION_FOR_DRAWING, GET_SUBTILE_QUADRANT, TILE_IN_SELECTION, WORLD_TO_TILE_OFFSET, WORLD_TO_TILE_PTR, CLEAR_SAVED_PATH, UPDATE_TERRAIN_COST, VALIDATE_NEIGHBORS,
            VALIDATE_NEIGHBORS_TO_ME,
        },
        bftile::{GET_CORNER_ELEVATION, IS_GENTLY_SLOPED},
        bfunit::GET_PATH_COST,
        sorter::ACQUIRE_ANIS as SORTER_ACQUIRE_ANIS,
        standalone::OPERATOR_DELETE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry::tile_at,
    bfinifile, bftile,
    bfunit::truncated_sqrt,
    globals::get_module_base,
    std_trees, std_vectors,
    type_setters::{is_cast_class, UNIT_TAG_RVA},
    util::{get_from_memory, low_byte_bool, position_in_tile, position_in_tile_xy, save_to_memory, virtual_method, world_to_tile},
    vanilla_list, vanilla_pool,
    vanilla_rbtree::{rb_find, rb_map_insert_words, rb_set_erase, rb_set_insert, rb_tree_clear, rb_tree_destroy, SET_NODE_SIZE},
    vanilla_string::VanillaString,
    vanilla_vector::{construct_words, push_word},
    ztmapview::BFTile,
};
use crate::bftile::layout::{
    TILE_BUILDING_SLOT, TILE_FLAGS, TILE_HEIGHT, TILE_OCCUPANTS, TILE_PAINTABLE, TILE_POSITION, TILE_SAVED_PATH, TILE_SIZE, TILE_SLOPE, TILE_TANK_BIT,
    TILE_TERRAIN_CHANGED_BIT, TILE_TERRAIN_FLAGS, TILE_TERRAIN_TYPE, TILE_WATER_BITS,
};

/// `BFMap::getNeighbor(BFPos*, direction, dz)` (`0x0044048b`). It answers its output pointer in `EAX`, which every
/// vanilla caller reads and the `void` `generated.rs` entry does not say.
pub(crate) const GET_NEIGHBOR_WITH_RESULT: FunctionDef<unsafe extern "stdcall" fn(*mut i32, *const i32, u32, i32) -> *mut i32> = FunctionDef::new(0x0044_048b);

/// `BFMap::virtualToWorld` (`0x004441ab`). It answers its output pointer in `EAX`, which its vanilla callers read and
/// the `void` `generated.rs` entry does not say.
pub(crate) const VIRTUAL_TO_WORLD_WITH_RESULT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut i32, *const i32) -> *mut i32> = FunctionDef::new(0x0044_41ab);

/// `BFMap::getAllNeighbors(position, dz)` (`0x00420e06`). Its `generated.rs` entry is missing a parameter.
pub(crate) const GET_ALL_POSITION_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32, *const i32, i32) -> *mut u32> = FunctionDef::new(0x0042_0e06);

/// `BFMap::~BFMap` (`0x0057cf19`), which has no `generated.rs` entry.
pub(crate) const BFMAP_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef::new(0x0057_cf19);

/// `BFMap::getChangedTerrainBounds` (`0x004828a1`, missing from `generated.rs`).
pub(crate) const GET_CHANGED_TERRAIN_BOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut i32, *mut i32, *mut i32, u8)> =
    FunctionDef::new(0x0048_28a1);

/// `BFMap::validateSelection` (`0x004dccf6`, missing from `generated.rs`; subsumes its hot/cold split continuation
/// `BFMap::validateSelection_tail_0x489303` at `0x00489303`).
pub(crate) const VALIDATE_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef::new(0x004d_ccf6);

/// `BFMap::canAddPath` (`0x004dd8e8`, missing from `generated.rs`).
pub(crate) const CAN_ADD_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> bool> = FunctionDef::new(0x004d_d8e8);

/// `BFMap::getBlockingEntities` (`0x004dfc95`, missing from `generated.rs`).
pub(crate) const GET_BLOCKING_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *mut u32) -> bool> =
    FunctionDef::new(0x004d_fc95);

/// `Sorter::releaseAnis` (`0x0057d1e9`), rendering-only helper called by `BFMap::~BFMap`.
const SORTER_RELEASE_ANIS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef::new(0x0057_d1e9);

/// `GLOBAL_Sorter` (`0x00639628`) as an RVA from the `zoo.exe` base.
const GLOBAL_SORTER_RVA: u32 = 0x0023_9628;

/// Node size of the two `BFMap` terrain red-black trees at `+0x3c` and `+0x4c` (the same trees [`construct`] builds
/// via `std_trees::construct_tree48`). Each node struct is 44 bytes (`0x2c`), which `PoolAlloc` rounds up to the
/// 48-byte (`0x30`) size class (`DAT_00638014`), so `0x2c` and `0x30` share the same freelist.
const TREE44_NODE_SIZE: u32 = 0x2c;

/// `BFMap::BFMap` (`0x004625af`): zeroes the map fields, constructs the two terrain trees (`+0x3c`, `+0x4c`; the same
/// 44-byte-node [`TREE44_NODE_SIZE`] trees [`destruct`] tears down — `std_trees::construct_tree48` allocates from the
/// 48-byte pool freelist because `PoolAlloc` rounds 44 up to 48), the two word lists (`+0x48`, `+0x64`), and the
/// shadow set (`+0x68`), loads `Map/elevationCost`, `Map/terrainCost`, and `advanced/useTankShadows` from `zoo.ini`,
/// and acquires `GLOBAL_Sorter`'s water animations (`Sorter::acquireAnis`, rendering). Returns `map`.
pub(crate) fn construct(map: u32) -> u32 {
    save_to_memory(map, [0u32; 3]);
    save_to_memory(map + 0x38, 0u32);
    std_trees::construct_tree48(map + 0x3c, 0);
    vanilla_list::construct(map + 0x48, vanilla_list::WORD_NODE_SIZE);
    std_trees::construct_tree48(map + 0x4c, 0);
    vanilla_list::construct(map + 0x64, vanilla_list::WORD_NODE_SIZE);
    std_trees::construct_int_float_map(map + 0x68, 0);
    save_to_memory(map + 0x5c, 8.0f32);
    save_to_memory(map + 0x60, 8.0f32);
    save_to_memory(map + 0x74, 1u8);
    for offset in [0x0c, 0x10, 0x14, 0x18, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30] {
        save_to_memory(map + offset, 0u32);
    }
    save_to_memory(map + 0x34, 0u8);
    save_to_memory(map + 0x36, 0xffffu16);

    let map_section = VanillaString::new("Map");
    {
        let key = VanillaString::new("elevationCost");
        let cost = bfinifile::load_value_float(map_section.as_ptr() as u32, key.as_ptr() as u32, get_from_memory(map + 0x5c));
        save_to_memory(map + 0x5c, cost);
    }
    {
        let key = VanillaString::new("terrainCost");
        let cost = bfinifile::load_value_float(map_section.as_ptr() as u32, key.as_ptr() as u32, get_from_memory(map + 0x60));
        save_to_memory(map + 0x60, cost);
    }
    {
        let section = VanillaString::new("advanced");
        let key = VanillaString::new("useTankShadows");
        let use_shadows = bfinifile::read(section.as_ptr() as u32, key.as_ptr() as u32, 1) == 1;
        save_to_memory(map + 0x74, u8::from(use_shadows));
    }

    let sorter = get_module_base("zoo.exe") as u32 + GLOBAL_SORTER_RVA;
    unsafe { SORTER_ACQUIRE_ANIS.original()(sorter as *const u32) };
    map
}

/// `BFMap::~BFMap` (`0x0057cf19`): destroys the tile array (`+0x38`), clears the first tree44 (`+0x3c`), releases
/// `GLOBAL_Sorter`'s water animations (`Sorter::releaseAnis`, rendering), then destroys the shadow set (`+0x68`),
/// overlay list (`+0x64`), second tree44 (`+0x4c`), second list (`+0x48`), first tree44 (`+0x3c`), and header vector
/// buffer (`+0x0`).
pub(crate) fn destruct(map: u32) {
    let tiles: u32 = get_from_memory(map + 0x38);
    if tiles != 0 {
        let count: i32 = get_from_memory(tiles.wrapping_sub(4));
        let mut tile = tiles.wrapping_add((count as u32).wrapping_mul(TILE_SIZE));
        for _ in 0..count {
            tile = tile.wrapping_sub(TILE_SIZE);
            bftile::destroy(tile);
        }
        unsafe { OPERATOR_DELETE.original()(tiles.wrapping_sub(4)) };
        save_to_memory(map + 0x38, 0u32);
    }
    rb_tree_clear(map + 0x3c, TREE44_NODE_SIZE);
    let sorter = get_module_base("zoo.exe") as u32 + GLOBAL_SORTER_RVA;
    unsafe { SORTER_RELEASE_ANIS.original()(sorter as *const u32) };
    rb_tree_destroy(map + 0x68, SET_NODE_SIZE);
    vanilla_list::destroy(map + 0x64, vanilla_list::WORD_NODE_SIZE);
    rb_tree_destroy(map + 0x4c, TREE44_NODE_SIZE);
    vanilla_list::destroy(map + 0x48, vanilla_list::WORD_NODE_SIZE);
    rb_tree_destroy(map + 0x3c, TREE44_NODE_SIZE);
    std_vectors::free_buffer(map, std_vectors::WORD_SIZE);
}

const MAP_ZOOM: u32 = 0xc;
const MAP_ROTATION: u32 = 0x10;
const MAP_SELECTION_LEFT: u32 = 0x1c;
const MAP_SELECTION_TOP: u32 = 0x20;
const MAP_SELECTION_RIGHT: u32 = 0x24;
const MAP_SELECTION_BOTTOM: u32 = 0x28;
/// `map`s of `0x2c`-byte nodes holding changed tile terrain, and the `list` kept beside the first.
const MAP_SAVED_TERRAIN: u32 = 0x3c;
const MAP_SAVED_TERRAIN_LIST: u32 = 0x48;
const MAP_PENDING_TERRAIN: u32 = 0x4c;
const TILE_TERRAIN_NODE_SIZE: u32 = 0x2c;
/// In a terrain-change node: the four saved corner elevations, the saved terrain type and the saved `+0x4c` word.
const TERRAIN_NODE_CORNERS: u32 = 0x14;
const TERRAIN_NODE_TYPE: u32 = 0x26;
const TERRAIN_NODE_PATH: u32 = 0x28;
/// The terraforming cost (an `f32`); the cost of one elevation step is the `f32` after it.
const MAP_TERRAIN_COST: u32 = 0x58;
const MAP_TILES: u32 = 0x38;
/// `GLOBAL_ZTAdvTerrainMgr`, its vector of terrain type infos and the cost inside one.
const TERRAIN_MGR_RVA: u32 = 0x0023_8058;
const TERRAIN_TYPES_BEGIN: u32 = 0x10;
const TERRAIN_TYPES_END: u32 = 0x14;
const TERRAIN_TYPE_SIZE: u32 = 0x30;
const TERRAIN_TYPE_COST: u32 = 0x8;
const MAP_OVERLAYS: u32 = 0x64;
const MAP_SHADOWS: u32 = 0x68;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;

const UNIT_POS_X: u32 = 0x114;
const UNIT_POS_Y: u32 = 0x118;
const UNIT_FOOTPRINT_AREA: u32 = 0x150;

const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = 0x12c;
const TYPE_BOTTOM_HEIGHT: u32 = 0x68;
/// The unit byte that selects the edge-cost rule over the path-cost rule.
const UNIT_USES_EDGE_COST: u32 = 0x210;

const SLOT_GET_FOOTPRINT: u32 = 0x94;
const SLOT_IS_WALKABLE_BY: u32 = 0xb8;
const SLOT_GET_HEIGHT: u32 = 0xe4;
const SLOT_TANK_STEP_OK: u32 = 0x154;
const SLOT_EDGE_COST: u32 = 0x160;
const SLOT_CAN_IGNORE_BLOCKING: u32 = 0x18c;
const SLOT_DIAGONAL_OK: u32 = 0x1ac;

/// `GLOBAL_ZTAIMgr`'s byte that lets units whose `diagonalOK` answers true cut corners.
const AIMGR_RVA: u32 = 0x0023_8098;
const AIMGR_CORNER_CUTTING: u32 = 0x120;
/// The path-cost sentinel (`DAT_00635494`): a step that costs this much or more is not allowed.
const MAX_COST_RVA: u32 = 0x0023_5494;

/// The `(x, y)` step of each direction `0..=7` (the table `getNeighbor` indexes), clockwise from `-y`.
const DIRECTION_OFFSETS: [[i32; 2]; 8] = [[0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1]];

/// A grid position `[x, y, z]`.
pub(crate) type GridPos = [i32; 3];

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

pub(crate) fn max_cost() -> i32 {
    get_from_memory(base() + MAX_COST_RVA)
}

/// Whether `unit` may cut corners on diagonal steps: the AI manager's corner-cutting byte is set and the unit's own
/// `diagonalOK` agrees.
pub(crate) fn corner_cutting(ai_manager: u32, unit: u32) -> bool {
    get_from_memory::<u8>(ai_manager + AIMGR_CORNER_CUTTING) != 0 && low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, SLOT_DIAGONAL_OK)(unit) })
}

fn on_map(map: u32, position: GridPos) -> bool {
    position[0] >= 0 && position[1] >= 0 && position[0] < get_from_memory::<i32>(map + MAP_WIDTH) && position[1] < get_from_memory::<i32>(map + MAP_HEIGHT)
}

/// `BFMap::getNeighbor`: the position one step in `direction` (any value outside `0..=7` stays put) and `dz` higher.
pub(crate) fn neighbor(position: GridPos, direction: usize, dz: i32) -> GridPos {
    let [dx, dy] = DIRECTION_OFFSETS.get(direction).copied().unwrap_or([0, 0]);
    [position[0].wrapping_add(dx), position[1].wrapping_add(dy), position[2].wrapping_add(dz)]
}

/// The four occupant slots of a tile; a null tile is empty.
fn occupants(tile: u32) -> [u32; 4] {
    if tile == 0 {
        return [0; 4];
    }
    std::array::from_fn(|slot| get_from_memory(tile + TILE_OCCUPANTS + slot as u32 * 4))
}

fn is_empty(tile: u32) -> bool {
    occupants(tile) == [0; 4]
}

/// `BFMap::getTileAt` (`0x0040fd02`): the tile at tile coordinates `(x, y)`, or `0` outside the map.
pub(crate) fn get_tile_at(map: u32, x: i32, y: i32) -> u32 {
    tile_at(map, x, y)
}

/// `BFMap::getNeighbor(tile, direction)` (`0x0040fa92`): the tile one step from `tile` in `direction` (a value outside
/// `0..=7` stays put), or `0` for a null `tile` or a step off the map.
pub(crate) fn get_neighbor(map: u32, tile: u32, direction: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    let position = [get_from_memory::<i32>(tile + TILE_POSITION), get_from_memory::<i32>(tile + TILE_POSITION + 4), 0];
    let [x, y, _] = neighbor(position, direction as usize, 0);
    tile_at(map, x, y)
}

/// A tile's grid `(x, y)`.
fn tile_xy(tile: u32) -> [i32; 2] {
    [get_from_memory(tile + TILE_POSITION), get_from_memory(tile + TILE_POSITION + 4)]
}

/// `BFMap::getDirection(BFPos*)` (`0x004116a9`): the direction an `(x, y)` offset points in, `-1` for no offset.
pub(crate) fn direction_of_offset(x: i32, y: i32) -> i32 {
    match (x.signum(), y.signum()) {
        (0, -1) => 0,
        (1, -1) => 1,
        (1, 0) => 2,
        (1, 1) => 3,
        (0, 1) => 4,
        (-1, 1) => 5,
        (-1, 0) => 6,
        (-1, -1) => 7,
        _ => -1,
    }
}

/// `BFMap::getDirection(tile, tile)` (`0x00411654`): the direction from one tile to another, `-1` when either is null
/// or they coincide.
pub(crate) fn tile_direction(from_tile: u32, to_tile: u32) -> i32 {
    if from_tile == 0 || to_tile == 0 {
        return -1;
    }
    let (from, to) = (tile_xy(from_tile), tile_xy(to_tile));
    direction_of_offset(to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]))
}

/// `BFMap::distanceCartesianSquared` (`0x004118b1`): the squared tile distance (wrapping, as `imul` is), or `i32::MAX`
/// when either tile is null.
pub(crate) fn distance_cartesian_squared(from_tile: u32, to_tile: u32) -> i32 {
    if from_tile == 0 || to_tile == 0 {
        return i32::MAX;
    }
    let (from, to) = (tile_xy(from_tile), tile_xy(to_tile));
    let (dx, dy) = (to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]));
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

/// `BFMap::distanceCartesian` (`0x0041180a`): [`distance_cartesian_squared`]'s x87 square root, truncated, or `i32::MAX`
/// when either tile is null.
pub(crate) fn distance_cartesian(from_tile: u32, to_tile: u32) -> i32 {
    if from_tile == 0 || to_tile == 0 {
        return i32::MAX;
    }
    truncated_sqrt(distance_cartesian_squared(from_tile, to_tile)) as i32
}

/// `BFMap::areNeighbors` (`0x0048b2c3`): whether two tiles are no more than one step apart on both axes (a tile is its
/// own neighbour). The differences are wrapping `abs` values, so `i32::MIN` counts as close, as in vanilla.
pub(crate) fn are_neighbors(first: u32, second: u32) -> bool {
    if first == 0 || second == 0 {
        return false;
    }
    let (first, second) = (tile_xy(first), tile_xy(second));
    first[0].wrapping_sub(second[0]).wrapping_abs() <= 1 && first[1].wrapping_sub(second[1]).wrapping_abs() <= 1
}

/// `BFMap::isCloseDirection(direction, other)` (`0x0043e511`): whether `other` is `direction` or one of its two
/// neighbours on the compass. A `direction` outside `0..=7` answers `direction & 0xffffff00`, as the register vanilla
/// leaves behind (callers test its low byte only, which is `0`).
pub(crate) fn is_close_direction(direction: u32, other: i32) -> u32 {
    if direction > 7 {
        return direction & 0xffff_ff00;
    }
    u32::from((0..=7).contains(&other) && matches!((other - direction as i32).rem_euclid(8), 0 | 1 | 7))
}

/// `BFMap::getNearestDirection(BFPos*)` (`0x00440b46`): the compass direction (`0..=7`) nearest to the angle of an
/// `(x, y)` offset, `-1` for no offset. The angle is `atan2(y, x)` turned into eighths of a turn on the x87 stack, so it
/// rounds at the precision the FPU is set to, as vanilla's does.
pub(crate) fn nearest_direction_of_offset(x: i32, y: i32) -> i32 {
    if x == 0 && y == 0 {
        return -1;
    }
    // pi, 1 / (2 pi), 8 and 0.5: the doubles at `0x635818`, `0x635810`, `0x635808` and `0x635420`.
    static CONSTANTS: [f64; 4] = [f64::from_bits(0x4009_21fb_5441_1744), f64::from_bits(0x3fc4_5f30_6dcc_48b9), 8.0, 0.5];
    let offset = [x, y];
    let mut eighths: i64 = 0;
    unsafe {
        std::arch::asm!(
            "fild dword ptr [{offset} + 4]",
            "fild dword ptr [{offset}]",
            "fpatan",
            "fadd qword ptr [{constants}]",
            "fmul qword ptr [{constants} + 8]",
            "fmul qword ptr [{constants} + 16]",
            "fadd qword ptr [{constants} + 24]",
            "fisttp qword ptr [{out}]",
            offset = in(reg) offset.as_ptr(),
            constants = in(reg) CONSTANTS.as_ptr(),
            out = in(reg) &mut eighths,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    (eighths as i32).wrapping_add(6) % 8
}

/// `BFMap::getNearestDirection(from, to)` (`0x00426c39`): the compass direction from one tile towards another, `-1`
/// when either is null or they are the same tile.
pub(crate) fn nearest_tile_direction(from_tile: u32, to_tile: u32) -> i32 {
    if from_tile == 0 || to_tile == 0 || from_tile == to_tile {
        return -1;
    }
    let (from, to) = (tile_xy(from_tile), tile_xy(to_tile));
    nearest_direction_of_offset(to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]))
}

/// `BFMap::getTurningDirection(travel, wanted, unit)` (`0x0043a28c`): the direction a unit travelling in `travel` turns
/// to when it wants `wanted`. A diagonal `wanted` is taken as is. A cardinal one that is perpendicular to `travel` is
/// bent a step towards the unit's travel direction when its offset within the tile (the position modulo `64`, along the
/// axis it is crossing) is within `20` of the tile's edge (`5` for a unit whose footprint area exceeds `4`).
pub(crate) fn turning_direction(travel: i32, wanted: i32, unit: u32) -> i32 {
    if matches!(wanted, 1 | 3 | 5 | 7) {
        return wanted;
    }
    let x_in_tile = get_from_memory::<i32>(unit + UNIT_POS_X) % 64;
    let y_in_tile = get_from_memory::<i32>(unit + UNIT_POS_Y) % 64;
    let margin = if get_from_memory::<i32>(unit + UNIT_FOOTPRINT_AREA) > 4 { 5 } else { 0x14 };
    let (low, high) = (margin, 0x40 - margin);
    match (travel, wanted) {
        (0 | 4, 2) => {
            if y_in_tile > high {
                1
            } else if y_in_tile < low {
                3
            } else {
                2
            }
        }
        (0 | 4, 6) => {
            if y_in_tile > high {
                7
            } else if y_in_tile >= low {
                6
            } else {
                5
            }
        }
        (2 | 6, 0) => {
            if x_in_tile > high {
                7
            } else if x_in_tile < low {
                1
            } else {
                0
            }
        }
        (2 | 6, 4) => {
            if x_in_tile > high {
                5
            } else if x_in_tile < low {
                3
            } else {
                4
            }
        }
        _ => wanted,
    }
}

/// `BFTile::isGentlySloped` (`0x00416504`): whether the tile's slope byte (`+0x81`) is one of the four gentle shapes.
pub(crate) fn is_gently_sloped(tile: u32) -> bool {
    matches!(get_from_memory::<u8>(tile + TILE_SLOPE), 0x41 | 0x50 | 0x14 | 0x05)
}

/// `BFTile::getCornerElevation(corner)` (`0x0040f4f9`): the tile's height plus the two-bit slope step of `corner`
/// (`1`, `3` or `5`) less the step of the tile's own corner (`+0x81` bits `0..2`). Any other corner is the bare height.
pub(crate) fn corner_elevation(tile: u32, corner: i32) -> i32 {
    let height: i32 = get_from_memory(tile + TILE_HEIGHT);
    let slope: u8 = get_from_memory(tile + TILE_SLOPE);
    let step = match corner {
        1 => slope >> 6,
        3 => (slope >> 4) & 3,
        5 => (slope >> 2) & 3,
        _ => return height,
    };
    height.wrapping_add(i32::from(step) - i32::from(slope & 3))
}

/// `BFMap::getCollision`: whether `entity` blocks `unit` at height `z` of `tile`. An occupant the unit may walk through
/// never blocks. On a tank tile an occupant blocks only when `z` lies within its own vertical extent.
pub(crate) fn get_collision(unit: u32, entity: u32, z: i32, tile: u32) -> bool {
    if unit == 0 || entity == 0 {
        return false;
    }
    let walkable = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity, SLOT_IS_WALKABLE_BY)(entity, unit) };
    if low_byte_bool(walkable) {
        return false;
    }
    if tile == 0 || get_from_memory::<u8>(tile + TILE_FLAGS) & TILE_TANK_BIT == 0 {
        return true;
    }
    let mut grid = [0i32; 3];
    unsafe { BFENTITY_GET_GRID_POS.hooked()(entity as *const u32, grid.as_mut_ptr()) };
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    let bottom: i32 = if entity_type == 0 { 0 } else { get_from_memory(entity_type + TYPE_BOTTOM_HEIGHT) };
    let height = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(entity, SLOT_GET_HEIGHT)(entity) };
    z >= grid[2].wrapping_sub(bottom) && z <= height.wrapping_add(grid[2])
}

/// The collision flags of a tile's four occupants and how many collide.
fn collisions(unit: u32, tile: u32, z: i32) -> ([bool; 4], i32) {
    let flags = occupants(tile).map(|occupant| get_collision(unit, occupant, z, tile));
    (flags, flags.iter().filter(|&&blocked| blocked).count() as i32)
}

/// The corner neighbours a diagonal step passes between: `(first, second)` directions, or `None` for a cardinal step.
fn diagonal_sides(direction: i32) -> Option<(usize, usize)> {
    match direction {
        1 => Some((0, 2)),
        3 => Some((4, 2)),
        5 => Some((4, 6)),
        7 => Some((0, 6)),
        _ => None,
    }
}

/// `BFMap::validateNotBlocked`: whether the occupants of `to` (and, leaving, of `from`) let `unit` make the step. A
/// diagonal step also needs both orthogonal routes around the corner to be clear when the corner-cutting rule is on.
pub(crate) fn validate_not_blocked(map: u32, from: GridPos, to: GridPos, unit: u32) -> bool {
    let from_tile = tile_at(map, from[0], from[1]);
    let to_tile = tile_at(map, to[0], to[1]);
    let ignores_blocking = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, SLOT_CAN_IGNORE_BLOCKING)(unit, to_tile) };
    if low_byte_bool(ignores_blocking) {
        return true;
    }
    let mut footprint_buffer = [0i32; 3];
    let footprint = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32, u32) -> *const i32>(unit, SLOT_GET_FOOTPRINT)(unit, footprint_buffer.as_mut_ptr(), 0) };
    let (footprint_x, footprint_y): (i32, i32) = (get_from_memory(footprint as u32), get_from_memory(footprint as u32 + 4));
    let area = footprint_y.wrapping_mul(footprint_x).min(4);
    let direction = tile_direction(from_tile, to_tile);

    if let Some((first, second)) = corner_cutting(get_from_memory::<u32>(base() + AIMGR_RVA), unit).then(|| diagonal_sides(direction)).flatten() {
        let near = neighbor(from, first, 0);
        let far = neighbor(from, second, 0);
        if !validate_not_blocked(map, from, near, unit) || !validate_not_blocked(map, from, far, unit) || !validate_not_blocked(map, near, to, unit) || !validate_not_blocked(map, far, to, unit) {
            return false;
        }
    }
    if is_empty(from_tile) && is_empty(to_tile) {
        return true;
    }

    let (onto, onto_count) = collisions(unit, to_tile, to[2]);
    if area < 4 && 4 - onto_count < area {
        return false;
    }
    if 5 - onto_count < area {
        return false;
    }
    if area > 1 && ((onto[0] && onto[3]) || (onto[1] && onto[2])) {
        return false;
    }
    let blocked_ahead = match direction {
        0 => onto[1] && onto[3],
        4 => onto[0] && onto[2],
        2 => onto[0] && onto[1],
        6 => onto[2] && onto[3],
        _ => false,
    };
    if blocked_ahead {
        return false;
    }

    let (leaving, leaving_count) = collisions(unit, from_tile, from[2]);
    let unit_tile = unsafe { BFENTITY_GET_TILE.hooked()(unit as *const u32) } as u32;
    if unit_tile != 0 && unit_tile == from_tile && from_tile != 0 && get_from_memory::<u32>(from_tile + TILE_BUILDING_SLOT) != 0 {
        return true;
    }
    if leaving_count < 2 {
        return true;
    }
    !match direction {
        0 => leaving[0] && leaving[2],
        4 => leaving[1] && leaving[3],
        2 => leaving[2] && leaving[3],
        6 => leaving[0] && leaving[1],
        _ => false,
    }
}

/// `BFMap::validate`: whether `unit` may step from `from` onto `to`. `to` must be on the map (vanilla does not check
/// `from`, whose tile may be null). With `tank` set the unit's own tank-step test decides, otherwise a tank tile is
/// closed. A unit that pays by path cost needs `BFUnit::getPathCost` under the sentinel; one that pays by edge cost
/// needs its edge cost for the direction under it.
pub(crate) fn validate(map: u32, from: GridPos, to: GridPos, unit: u32, tank: bool) -> bool {
    if unit == 0 || !on_map(map, to) {
        return false;
    }
    if !validate_not_blocked(map, from, to, unit) {
        return false;
    }
    let from_tile = tile_at(map, from[0], from[1]);
    let to_tile = tile_at(map, to[0], to[1]);
    if !tank {
        if get_from_memory::<u8>(to_tile + TILE_FLAGS) & TILE_TANK_BIT != 0 {
            return false;
        }
    } else {
        let allowed = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, i32, u32, i32) -> u32>(unit, SLOT_TANK_STEP_OK)(unit, from_tile, from[2], to_tile, to[2]) };
        if !low_byte_bool(allowed) {
            return false;
        }
    }
    let uses_edge_cost = || get_from_memory::<u8>(unit + UNIT_USES_EDGE_COST) != 0;
    if !uses_edge_cost() {
        let cost = unsafe { GET_PATH_COST.hooked()(unit as *const u32, from_tile as i32, to_tile as i32) } as i32;
        if max_cost() <= cost {
            return false;
        }
        if !uses_edge_cost() {
            return true;
        }
    }
    let direction = tile_direction(from_tile, to_tile);
    let cost = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, i32) -> i32>(unit, SLOT_EDGE_COST)(unit, from_tile, direction) };
    cost < max_cost()
}

/// The layers `validateNeighbors` and `validateNeighborsToMe` look at: only the unit's own, or one below and above too
/// for a tank search.
fn neighbor_layers(tank: bool) -> std::ops::RangeInclusive<i32> {
    if tank {
        -1..=1
    } else {
        0..=0
    }
}

/// `BFMap::validateNeighborsToMe` (`0x0043d5c7`): whether any orthogonal neighbour of `position` (on each layer a tank
/// search covers) can step onto it.
pub(crate) fn validate_neighbors_to_me(map: u32, position: GridPos, unit: u32, tank: bool) -> bool {
    neighbor_layers(tank).any(|dz| [0, 2, 4, 6].into_iter().any(|direction| validate(map, neighbor(position, direction, dz), position, unit, tank)))
}

/// `BFMap::validateNeighbors` (`0x0043d687`): whether `position` can step onto any of its neighbours (all eight when
/// the unit may cut corners, the four orthogonal ones otherwise).
pub(crate) fn validate_neighbors(map: u32, position: GridPos, unit: u32, tank: bool) -> bool {
    neighbor_layers(tank).any(|dz| {
        let directions: &[usize] = if corner_cutting(get_from_memory::<u32>(base() + AIMGR_RVA), unit) { &[0, 1, 2, 3, 4, 5, 6, 7] } else { &[0, 2, 4, 6] };
        directions.iter().any(|&direction| validate(map, position, neighbor(position, direction, dz), unit, tank))
    })
}

fn read_position(address: *const i32) -> GridPos {
    [get_from_memory(address as u32), get_from_memory(address as u32 + 4), get_from_memory(address as u32 + 8)]
}

/// `BFMap::getSelection` (`0x004447e5`): the selection's middle tile `(x, y)` and its size, from the selection rectangle
/// (`+0x1c..+0x28`). An even size takes the tile before the middle.
pub(crate) fn selection(map: u32) -> (i32, i32, u32) {
    let left: i32 = get_from_memory(map + MAP_SELECTION_LEFT);
    let size = get_from_memory::<i32>(map + MAP_SELECTION_RIGHT).wrapping_sub(left);
    let half = if size % 2 == 0 { (size / 2).wrapping_sub(1) } else { size / 2 };
    (left.wrapping_add(half), get_from_memory::<i32>(map + MAP_SELECTION_TOP).wrapping_add(half), size as u32)
}

/// `BFMap::getSelectionForDrawing` (`0x00432e32`): the selection's first tile `(x, y)` and its width.
pub(crate) fn selection_for_drawing(map: u32) -> (i32, i32, i32) {
    let left: i32 = get_from_memory(map + MAP_SELECTION_LEFT);
    (left, get_from_memory(map + MAP_SELECTION_TOP), get_from_memory::<i32>(map + MAP_SELECTION_RIGHT).wrapping_sub(left))
}

/// `BFMap::tileInSelection` (`0x0045e3c0`): whether `tile` lies in the selection rectangle, whose right and bottom edges
/// are exclusive. False for a null tile.
pub(crate) fn tile_in_selection(map: u32, tile: u32) -> bool {
    if tile == 0 {
        return false;
    }
    let [x, y] = tile_xy(tile);
    let bound = |offset| get_from_memory::<i32>(map + offset);
    x >= bound(MAP_SELECTION_LEFT) && x < bound(MAP_SELECTION_RIGHT) && y >= bound(MAP_SELECTION_TOP) && y < bound(MAP_SELECTION_BOTTOM)
}

/// `BFMap::getSubtileQuadrant` (`0x0042ee07`): the quadrant of its tile a world `(x, y)` falls in, as the diagonal
/// direction `1`, `3`, `5` or `7` of that corner.
pub(crate) fn subtile_quadrant(x: i32, y: i32) -> i32 {
    match (position_in_tile_xy(x) > 32, position_in_tile_xy(y) > 32) {
        (true, false) => 1,
        (true, true) => 3,
        (false, true) => 5,
        (false, false) => 7,
    }
}

/// `BFMap::worldToTilePtr` (`0x00612a0a`): the tile under a world position, or `0` off the map.
pub(crate) fn world_to_tile_ptr(map: u32, position: [i32; 3]) -> u32 {
    tile_at(map, world_to_tile(position[0]), world_to_tile(position[1]))
}

/// `BFMap::worldToTileOffset` (`0x00612a60`): a world position reduced to the position inside its tile.
pub(crate) fn world_to_tile_offset([x, y, z]: [i32; 3]) -> [i32; 3] {
    position_in_tile(x, y, z)
}

/// The world `(x, y)` that screen position `(x, y)` shows at ground level, for a view whose rotation has the given cosine
/// and sine. Runs on the x87 stack at the precision the FPU is set to, truncating as vanilla does.
fn ground_under(x: i32, y: i32, cos: f32, sin: f32) -> [i32; 2] {
    let twice_y = y.wrapping_add(y);
    let diamond = [x.wrapping_sub(twice_y).wrapping_shl(4), twice_y.wrapping_add(x).wrapping_shl(4)];
    let factors = [0.0625f32, cos, sin];
    let mut world = [0i64; 2];
    unsafe {
        std::arch::asm!(
            "fild dword ptr [{diamond}]",
            "fmul dword ptr [{factors}]",
            "fild dword ptr [{diamond} + 4]",
            "fmul dword ptr [{factors}]",
            "fld dword ptr [{factors} + 4]",
            "fmul st(0), st(2)",
            "fld dword ptr [{factors} + 8]",
            "fmul st(0), st(2)",
            "fsubp st(1), st(0)",
            "fisttp qword ptr [{world}]",
            "fld dword ptr [{factors} + 8]",
            "fmul st(0), st(2)",
            "fld dword ptr [{factors} + 4]",
            "fmul st(0), st(2)",
            "faddp st(1), st(0)",
            "fisttp qword ptr [{world} + 8]",
            "fstp st(0)",
            "fstp st(0)",
            diamond = in(reg) diamond.as_ptr(),
            factors = in(reg) factors.as_ptr(),
            world = in(reg) world.as_mut_ptr(),
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    world.map(|value| value as i32)
}

/// The height of `tile`'s ground at the place inside a tile that the world `(x, y)` has.
fn ground_height_at(tile: u32, [x, y]: [i32; 2]) -> i32 {
    let local = IVec3::new(position_in_tile_xy(x), position_in_tile_xy(y), 0);
    let slope = get_from_memory::<BFTile>(tile as *const BFTile).get_local_elevation(local);
    get_from_memory::<i32>(tile + TILE_HEIGHT).wrapping_shl(4).wrapping_add(slope)
}

/// `BFMap::virtualToWorld` (`0x004441ab`): the world position a screen position shows. It tries ground heights from `192`
/// down to `-192` in steps of `4` and keeps the point whose own ground is closest to the height tried, stopping within
/// `4`. Off the map every time, it answers the ground level point at height `0`.
pub(crate) fn virtual_to_world(map: u32, position: [i32; 3]) -> [i32; 3] {
    let (cos, sin): (f32, f32) = match get_from_memory::<u32>(map + MAP_ROTATION).wrapping_neg() & 3 {
        0 => (1.0, 0.0),
        1 => (0.0, 1.0),
        2 => (-1.0, 0.0),
        _ => (0.0, -1.0),
    };
    let zoom: i32 = get_from_memory(map + MAP_ZOOM);
    let [x, y] = [position[0], position[1]].map(|value| {
        if zoom < -1 {
            zoom.wrapping_mul(value).wrapping_neg()
        } else if zoom > 1 {
            value / zoom
        } else {
            value
        }
    });

    let mut best = ground_under(x, y, cos, sin);
    let mut best_z = 0;
    let mut best_difference = i32::MAX;
    for height in (-0xc0..=0xc0).rev().step_by(4) {
        let point = ground_under(x, y.wrapping_add(height), cos, sin);
        let tile = tile_at(map, world_to_tile(point[0]), world_to_tile(point[1]));
        if tile != 0 {
            let difference = ground_height_at(tile, point).wrapping_sub(height).wrapping_abs();
            if difference < best_difference {
                // Vanilla takes the height at the previous best point's place in this tile.
                best_z = ground_height_at(tile, best);
                best = point;
                best_difference = difference;
            }
        }
        if best_difference <= 4 {
            break;
        }
    }
    [best[0], best[1], best_z]
}

/// `BFMap::worldToTile` (`0x0040fa48`): the grid position of a world position. `x` and `y` truncate towards zero (`64` to
/// a tile), the height rounds down (`16` to a level).
pub(crate) fn world_to_grid(position: [i32; 3]) -> GridPos {
    let [x, y, z] = position;
    let biased = if z < 0 { z.wrapping_sub(15) } else { z };
    [world_to_tile(x), world_to_tile(y), biased.wrapping_add((biased >> 31) & 15) >> 4]
}

/// `BFMap::addOverlay` (`0x004fc42e`): appends `entity` to the map's overlay list. False for a null entity.
pub(crate) fn add_overlay(map: u32, entity: u32) -> bool {
    if entity == 0 {
        return false;
    }
    vanilla_list::push_back(get_from_memory(map + MAP_OVERLAYS), entity);
    true
}

/// `BFMap::removeOverlay` (`0x00420594`): takes every entry for `entity` out of the map's overlay list.
pub(crate) fn remove_overlay(map: u32, entity: u32) {
    if entity != 0 {
        vanilla_list::remove_matching(get_from_memory(map + MAP_OVERLAYS), entity);
    }
}

/// The tile an entity's world position falls on, or `0` off the map.
fn tile_under(map: u32, entity: u32) -> u32 {
    let x = world_to_tile(get_from_memory(entity + UNIT_POS_X));
    let y = world_to_tile(get_from_memory(entity + UNIT_POS_Y));
    tile_at(map, x, y)
}

/// `BFMap::addEdge` (`0x0044d4f8`): puts `entity` (a fence) on the edge `direction` names of the tile it stands on. False
/// for a null entity, a position off the map, an odd direction or an edge already taken.
pub(crate) fn add_edge(map: u32, entity: u32, direction: u32) -> bool {
    entity != 0 && bftile::add_edge(tile_under(map, entity), entity, direction as i32)
}

/// `BFMap::removeEdge` (`0x004ffdd8`): takes `entity` (a fence) off the edge its rotation names, on the tile it stands on.
/// Vanilla faults for an entity off the map; the port does nothing.
pub(crate) fn remove_edge(map: u32, entity: u32) {
    if entity != 0 {
        bftile::remove_edge(tile_under(map, entity), get_from_memory(entity + ENTITY_ROTATION));
    }
}

/// `BFMap::addShadow` (`0x004fc088`): inserts `entity` into the map's shadow set. False for a null entity, true even
/// when it was already there.
pub(crate) fn add_shadow(map: u32, entity: u32) -> bool {
    if entity == 0 {
        return false;
    }
    rb_set_insert(map + MAP_SHADOWS, entity);
    true
}

/// `BFMap::removeShadow` (`0x004204bd`): takes `entity` out of the map's shadow set.
pub(crate) fn remove_shadow(map: u32, entity: u32) {
    if entity != 0 {
        rb_set_erase(map + MAP_SHADOWS, entity);
    }
}

/// `BFMap::getNeighbors(tile)` (`0x004171a1`): writes a new `vector<BFTile*>` to `out` holding the tiles north, east,
/// south and west of `tile`, `0` for each one off the map.
pub(crate) fn write_neighbors(map: u32, out: u32, tile: u32) {
    construct_words(out, &[0, 2, 4, 6].map(|direction| get_neighbor(map, tile, direction)));
}

/// `BFMap::getAllNeighbors(tile)` (`0x005b3835`): [`write_neighbors`] for all eight directions, clockwise from north.
pub(crate) fn write_all_neighbors(map: u32, out: u32, tile: u32) {
    construct_words(out, &std::array::from_fn::<u32, 8, _>(|direction| get_neighbor(map, tile, direction as u32)));
}

/// `BFMap::getNeighbors(position, dz)` (`0x0043d464`): writes a new `vector<BFPos>` to `out` holding the positions
/// north, east, south and west of `position`, each `dz` higher, on the map or not.
pub(crate) fn write_position_neighbors(out: u32, position: GridPos, dz: i32) {
    let positions = [0, 2, 4, 6].map(|direction| neighbor(position, direction, dz).map(|part| part as u32));
    construct_words(out, positions.as_flattened());
}

/// `BFMap::getAllNeighbors(position, dz)` (`0x00420e06`): [`write_position_neighbors`] for all eight directions,
/// clockwise from north.
pub(crate) fn write_all_position_neighbors(out: u32, position: GridPos, dz: i32) {
    let positions: [[u32; 3]; 8] = std::array::from_fn(|direction| neighbor(position, direction, dz).map(|part| part as u32));
    construct_words(out, positions.as_flattened());
}

/// `BFMap::worldToVirtual` (`0x0040f041`): the screen position of a world position, for the view's rotation (`+0x10`) and
/// zoom (`+0xc`). A rotation outside `0..=3` flattens `x` and `y` to nothing.
pub(crate) fn world_to_virtual(map: u32, position: [i32; 3]) -> [i32; 3] {
    let [x, y, z] = position;
    let (a, b): (i32, i32) = match get_from_memory::<u32>(map + MAP_ROTATION) {
        0 => (0, 1),
        1 => (1, 0),
        2 => (0, -1),
        3 => (-1, 0),
        _ => (0, 0),
    };
    let u = x.wrapping_mul(a).wrapping_add(y.wrapping_mul(b));
    let v = x.wrapping_mul(b).wrapping_sub(y.wrapping_mul(a));
    let screen_x = world_to_tile(u.wrapping_add(v).wrapping_shl(5));
    let screen_y = world_to_tile(u.wrapping_sub(v).wrapping_shl(4)).wrapping_sub(z);
    let zoom: i32 = get_from_memory(map + MAP_ZOOM);
    [bftile::zoomed(screen_x, zoom), bftile::zoomed(screen_y, zoom), 0]
}

/// The height of the ground under a world position, or `None` off the map: the tile's level plus its slope at that point.
fn terrain_height(map: u32, position: [i32; 3]) -> Option<i32> {
    let [x, y, z] = position;
    let tile = tile_at(map, world_to_tile(x), world_to_tile(y));
    if tile == 0 {
        return None;
    }
    let z_in_level = if z < 0 { z % 16 + 16 } else { z & 15 };
    let local = IVec3::new(position_in_tile_xy(x), position_in_tile_xy(y), z_in_level);
    let slope = get_from_memory::<BFTile>(tile as *const BFTile).get_local_elevation(local);
    Some(get_from_memory::<i32>(tile + TILE_HEIGHT).wrapping_shl(4).wrapping_add(slope))
}

/// `BFMap::getHeightAboveTerrain` (`0x00410183`): how far a world position is above the ground, `0` off the map.
pub(crate) fn height_above_terrain(map: u32, position: [i32; 3]) -> i32 {
    terrain_height(map, position).map_or(0, |ground| position[2].wrapping_sub(ground))
}

/// `BFMap::setHeightAboveTerrain` (`0x00492a9f`): moves the world position at `position` to `height` above the ground;
/// off the map it is left alone.
pub(crate) fn set_height_above_terrain(map: u32, position: u32, height: i32) {
    if let Some(ground) = terrain_height(map, get_from_memory(position)) {
        save_to_memory(position + 8, ground.wrapping_add(height));
    }
}

/// What `BFMap::saveTileTerrain` records of a tile: the elevations of corners 1, 3, 5 and 7, the bytes at `+0x82`,
/// `+0x81` and `+0x80` (vanilla leaves the fourth byte of that word unset) and the word at `+0x4c`.
fn tile_terrain_record(tile: u32) -> [u32; 6] {
    let corner = |corner| corner_elevation(tile, corner) as u32;
    let [at_80, at_81, at_82]: [u8; 3] = get_from_memory(tile + TILE_TERRAIN_TYPE);
    [corner(1), corner(3), corner(5), corner(7), u32::from_le_bytes([at_82, at_81, at_80, 0]), get_from_memory(tile + TILE_SAVED_PATH)]
}

/// The key of the tile at `(x, y)` in the terrain-change maps.
fn terrain_key(x: u32, y: u32) -> u32 {
    x.wrapping_shl(16).wrapping_add(y)
}

/// `BFMap::saveTileTerrain` (`0x00459245`): flags `tile` as changed and records its terrain in both terrain-change maps
/// (`+0x3c` and `+0x4c`), keyed by its position. A map that already holds the tile keeps its record.
pub(crate) fn save_tile_terrain(map: u32, tile: u32) {
    if tile == 0 {
        return;
    }
    let flags: u8 = get_from_memory(tile + TILE_FLAGS);
    save_to_memory(tile + TILE_FLAGS, flags | TILE_TERRAIN_CHANGED_BIT);
    let key = terrain_key(get_from_memory(tile + TILE_POSITION), get_from_memory(tile + TILE_POSITION + 4));
    let record = tile_terrain_record(tile);
    rb_map_insert_words(map + MAP_SAVED_TERRAIN, key, &record);
    rb_map_insert_words(map + MAP_PENDING_TERRAIN, key, &record);
}

/// `BFMap::clearSavedPath` (`0x00600414`): zeroes the word at `+0x4c` in the records both terrain-change maps hold of
/// `tile`. A map without a record of it, and a tile off the map, are left alone.
pub(crate) fn clear_saved_path(map: u32, tile: u32) {
    if tile == 0 {
        return;
    }
    let [x, y] = tile_xy(tile);
    if !on_map(map, [x, y, 0]) {
        return;
    }
    let key = terrain_key(x as u32, y as u32);
    for records in [MAP_SAVED_TERRAIN, MAP_PENDING_TERRAIN] {
        if let Some(node) = rb_find(map + records, key) {
            save_to_memory(node + TERRAIN_NODE_PATH, 0u32);
        }
    }
}

/// The info of terrain type `terrain` in the terrain manager at `manager`, or `0` for no manager or a type it does not
/// list.
fn terrain_type_info(manager: u32, terrain: u32) -> u32 {
    if manager == 0 {
        return 0;
    }
    let begin: u32 = get_from_memory(manager + TERRAIN_TYPES_BEGIN);
    let end: u32 = get_from_memory(manager + TERRAIN_TYPES_END);
    let count = (end.wrapping_sub(begin) as i32 / TERRAIN_TYPE_SIZE as i32) as u32;
    if terrain >= count {
        return 0;
    }
    begin + terrain * TERRAIN_TYPE_SIZE
}

/// The info of terrain type `terrain` in the game's terrain manager, or `0` for none.
pub(crate) fn loaded_terrain_info(terrain: u32) -> u32 {
    terrain_type_info(get_from_memory(base() + TERRAIN_MGR_RVA), terrain)
}

/// Where the info of terrain type `terrain` keeps its cost (an `f32`), or `0` for a type the terrain manager does not
/// list.
fn terrain_type_cost(terrain: u8) -> u32 {
    match terrain_type_info(get_from_memory(base() + TERRAIN_MGR_RVA), u32::from(terrain)) {
        0 => 0,
        info => info + TERRAIN_TYPE_COST,
    }
}

/// Adds `steps` elevation steps at the map's cost per step to its terraforming cost, then the `f32` at `type_cost` when
/// that is not `0`. Runs on the x87 stack at the precision the FPU is set to, as vanilla does.
fn add_terrain_cost(map: u32, steps: i32, type_cost: u32) {
    unsafe {
        std::arch::asm!(
            "fild dword ptr [{steps}]",
            "fmul dword ptr [{map} + 0x5c]",
            "fadd dword ptr [{map} + 0x58]",
            "fst dword ptr [{map} + 0x58]",
            "test {type_cost}, {type_cost}",
            "jz 2f",
            "fld dword ptr [{type_cost}]",
            "fadd st(0), st(1)",
            "fstp dword ptr [{map} + 0x58]",
            "2:",
            "fstp st(0)",
            steps = in(reg) &steps,
            map = in(reg) map,
            type_cost = in(reg) type_cost,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
}

/// `BFMap::updateTerrainCost` (`0x004d9c0f`): empties the list at `+0x48` and recomputes what the changed terrain costs
/// (`+0x58`). Every tile with a record in the map at `+0x3c` pays the map's cost per step (`+0x5c`) for its most moved
/// corner, and the cost of its terrain type when that has changed. Vanilla faults on a changed type the terrain manager
/// does not list; the port charges nothing for it.
pub(crate) fn update_terrain_cost(map: u32) -> f32 {
    save_to_memory(map + MAP_TERRAIN_COST, 0.0f32);
    vanilla_list::clear(get_from_memory(map + MAP_SAVED_TERRAIN_LIST));
    let count = get_from_memory::<i32>(map + MAP_HEIGHT).wrapping_mul(get_from_memory(map + MAP_WIDTH));
    let tiles: u32 = get_from_memory(map + MAP_TILES);
    for index in 0..count.max(0) as u32 {
        let tile = tiles + index * TILE_SIZE;
        let [x, y] = tile_xy(tile);
        let Some(node) = rb_find(map + MAP_SAVED_TERRAIN, terrain_key(x as u32, y as u32)) else {
            continue;
        };
        let steps = [1, 3, 5, 7].into_iter().zip(0..).fold(0, |steps, (corner, word)| {
            let saved: i32 = get_from_memory(node + TERRAIN_NODE_CORNERS + word * 4);
            saved.wrapping_sub(corner_elevation(tile, corner)).wrapping_abs().max(steps)
        });
        let terrain: u8 = get_from_memory(tile + TILE_TERRAIN_TYPE);
        let changed = get_from_memory::<u8>(node + TERRAIN_NODE_TYPE) != terrain;
        add_terrain_cost(map, steps, if changed { terrain_type_cost(terrain) } else { 0 });
    }
    get_from_memory(map + MAP_TERRAIN_COST)
}

/// The directions from tile `from` towards tile `to`: the straight direction along the longer axis, both straight
/// directions beside an exact diagonal, and `u32::MAX` alone for the same position or a null tile.
pub(crate) fn proper_directions(from: u32, to: u32) -> &'static [u32] {
    if from == 0 || to == 0 {
        return &[u32::MAX];
    }
    let delta = |offset| get_from_memory::<i32>(to + offset).wrapping_sub(get_from_memory(from + offset));
    let (dx, dy) = (delta(TILE_POSITION), delta(TILE_POSITION + 4));
    if dx == 0 && dy == 0 {
        return &[u32::MAX];
    }
    // `i32::MIN` stays negative under `wrapping_abs`, as under vanilla's `CDQ`/`XOR`/`SUB`.
    let (width, height) = (dx.wrapping_abs(), dy.wrapping_abs());
    if width < height {
        if dy < 0 {
            return &[0];
        }
        if dy > 0 {
            return &[4];
        }
    }
    match (dx.signum(), dy.signum()) {
        (1, _) if width > height => &[2],
        (-1, _) if width > height => &[6],
        (1, -1) => &[0, 2],
        (1, 1) => &[2, 4],
        (-1, -1) => &[0, 6],
        (-1, 1) => &[4, 6],
        _ => &[],
    }
}

/// `BFMap::getProperDirection(from, to)` (`0x0042b79a`): writes a new `vector<int>` of [`proper_directions`] to `out`.
pub(crate) fn write_proper_directions(out: u32, from: u32, to: u32) {
    let directions = proper_directions(from, to);
    if directions.is_empty() {
        save_to_memory(out, [0u32; 3]);
    } else {
        construct_words(out, directions);
    }
}

/// `BFMap::clearTileTerrain` (`0x005b342e`): with `pending` set, empties the terrain-change map at `+0x4c`; otherwise
/// empties the one at `+0x3c` and the list at `+0x48`.
pub(crate) fn clear_tile_terrain(map: u32, pending: bool) {
    if pending {
        rb_tree_clear(map + MAP_PENDING_TERRAIN, TILE_TERRAIN_NODE_SIZE);
    } else {
        rb_tree_clear(map + MAP_SAVED_TERRAIN, TILE_TERRAIN_NODE_SIZE);
        vanilla_list::clear(get_from_memory(map + MAP_SAVED_TERRAIN_LIST));
    }
}

/// `BFMap::getChangedTerrainBounds` (`0x004828a1`): walks either the saved terrain map (`+0x3c`, `use_pending == false`)
/// or the pending terrain map (`+0x4c`, `use_pending == true`), returning `(min_x, min_y, max(max_x - min_x, max_y - min_y))`.
pub(crate) fn changed_terrain_bounds(map: u32, use_pending: bool) -> (i32, i32, i32) {
    let mut min_x: i32 = get_from_memory(map + MAP_WIDTH);
    let mut min_y: i32 = get_from_memory(map + MAP_HEIGHT);
    let mut max_x: i32 = 0;
    let mut max_y: i32 = 0;
    let head: u32 = get_from_memory(map + if use_pending { MAP_PENDING_TERRAIN } else { MAP_SAVED_TERRAIN });
    if head != 0 {
        let mut node: u32 = get_from_memory(head + 8);
        while node != head {
            let key: u32 = get_from_memory(node + 0x10);
            let x = (key as i32) >> 16;
            let y = (key & 0xffff) as i32;
            if x < min_x {
                min_x = x;
            }
            if x > max_x {
                max_x = x;
            }
            if y < min_y {
                min_y = y;
            }
            if y > max_y {
                max_y = y;
            }
            let right: u32 = get_from_memory(node + 0xc);
            if right != 0 {
                node = right;
                loop {
                    let left: u32 = get_from_memory(node + 8);
                    if left == 0 {
                        break;
                    }
                    node = left;
                }
            } else {
                let mut parent: u32 = get_from_memory(node + 4);
                while node == get_from_memory::<u32>(parent + 0xc) {
                    node = parent;
                    parent = get_from_memory(node + 4);
                }
                if get_from_memory::<u32>(node + 0xc) != parent {
                    node = parent;
                }
            }
        }
    }
    let dx = max_x.wrapping_sub(min_x);
    let dy = max_y.wrapping_sub(min_y);
    let span = if dx < dy { dy } else { dx };
    (min_x, min_y, span)
}

/// `BFMap::validateSelection` (`0x004dccf6`, subsuming `validateSelection_tail_0x489303` at `0x00489303`): clears the
/// invalid-tile vector at `map + 0x0`, then pushes every tile in the current selection rectangle that cannot be painted
/// with `terrain` (except paintable tiles that already have `terrain`).
pub(crate) fn validate_selection(map: u32, terrain: u32) {
    let begin: u32 = get_from_memory(map);
    save_to_memory(map + 4, begin);
    let info = terrain_type_info(get_from_memory(base() + TERRAIN_MGR_RVA), terrain);
    let mut y: i32 = get_from_memory(map + MAP_SELECTION_TOP);
    while y < get_from_memory::<i32>(map + MAP_SELECTION_BOTTOM) {
        let mut x: i32 = get_from_memory(map + MAP_SELECTION_LEFT);
        while x < get_from_memory::<i32>(map + MAP_SELECTION_RIGHT) {
            let tile = tile_at(map, x, y);
            if tile != 0 {
                let tile_terrain: u8 = get_from_memory(tile + TILE_TERRAIN_TYPE);
                if !painting::can_paint(tile, info) && !(u32::from(tile_terrain) == terrain && get_from_memory::<u8>(tile + TILE_PAINTABLE) != 0) {
                    push_word(map, tile, |old_begin, bytes| {
                        vanilla_pool::free(old_begin, bytes);
                    });
                }
            }
            x = x.wrapping_add(1);
        }
        y = y.wrapping_add(1);
    }
}

/// `BFMap::canAddPath` (`0x004dd8e8`): whether a path may be placed at world `position`: the tile must exist, be in the
/// zoo, be flat or gently sloped on a single cardinal edge, and either be dry or paintable with terrain type `3`.
pub(crate) fn can_add_path(map: u32, position: [i32; 3]) -> bool {
    let tile = tile_at(map, world_to_tile(position[0]), world_to_tile(position[1]));
    if tile == 0 || !bftile::is_in_zoo(tile, true) {
        return false;
    }
    let slope: u8 = get_from_memory(tile + TILE_SLOPE);
    if slope != 0 && !matches!(slope, 0x05 | 0x14 | 0x41 | 0x50) {
        return false;
    }
    if get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS == 0 {
        return true;
    }
    let info = terrain_type_info(get_from_memory(base() + TERRAIN_MGR_RVA), 3);
    painting::can_paint(tile, info)
}

/// `BFMap::getBlockingEntities` (`0x004dfc95`): populates `out_set` (`std::set<BFEntity*>`) with every entity blocking
/// `entity` at world `position`, returning `true` if any blocking entity was found.
pub(crate) fn get_blocking_entities(map: u32, entity: u32, position: [i32; 3], out_set: u32) -> bool {
    if map == 0 || entity == 0 {
        return false;
    }
    let mut fp = [0i32; 3];
    let fp_ptr = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3], u8) -> *const [i32; 3]>(entity, 0x94)(entity, &mut fp, 0) };
    let fp = get_from_memory::<[i32; 3]>(fp_ptr as u32);
    if fp[0] == 0 || fp[1] == 0 {
        return false;
    }
    let mut pfp = [0i32; 3];
    let pfp_ptr = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3]) -> *const [i32; 3]>(entity, 0x98)(entity, &mut pfp) };
    let pfp = get_from_memory::<[i32; 3]>(pfp_ptr as u32);

    let mut wx = (32 - pfp[0].wrapping_mul(32)) / 2 + position[0];
    let start_wy = (32 - pfp[1].wrapping_mul(32)) / 2 + position[1];
    let entity_type: u32 = get_from_memory(entity + 0x128);
    let is_unit = entity_type != 0 && is_cast_class(entity_type, UNIT_TAG_RVA);

    let mut blocked = false;
    for _ in 0..pfp[0] {
        let mut wy = start_wy;
        for _ in 0..pfp[1] {
            let grid = world_to_grid([wx, wy, 0]);
            let tile = tile_at(map, grid[0], grid[1]);
            if tile != 0 && bftile::is_in_zoo(tile, true) {
                let sx = wx % 64;
                let sy = wy % 64;
                if (0..64).contains(&sx) && (0..64).contains(&sy) {
                    let slot = ((sx / 32) * 2 + (sy / 32)) as u32;
                    let occ: u32 = get_from_memory(tile + TILE_OCCUPANTS + slot * 4);
                    if occ != 0 {
                        let walkable = is_unit && low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(occ, 0xb8)(occ, entity) });
                        if !walkable {
                            rb_set_insert(out_set, occ);
                            blocked = true;
                        }
                    }
                }
                let head: u32 = get_from_memory(tile);
                let mut has_non_transient = false;
                if head != 0 {
                    let mut node: u32 = get_from_memory(head);
                    while node != head {
                        let occupant_entity: u32 = get_from_memory(node + 8);
                        let occ_type: u32 = get_from_memory(occupant_entity + 0x128);
                        if get_from_memory::<u8>(occ_type + 0x6d) == 0 {
                            has_non_transient = true;
                            break;
                        }
                        node = get_from_memory(node);
                    }
                }
                if has_non_transient {
                    let mut node: u32 = get_from_memory(head);
                    while node != head {
                        let occupant_entity: u32 = get_from_memory(node + 8);
                        let occ_is_unit = occupant_entity != 0 && {
                            let occ_type: u32 = get_from_memory(occupant_entity + 0x128);
                            occ_type != 0 && is_cast_class(occ_type, UNIT_TAG_RVA)
                        };
                        if occ_is_unit || !low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(occupant_entity, 0xb8)(occupant_entity, entity) }) {
                            rb_set_insert(out_set, occupant_entity);
                            blocked = true;
                        }
                        node = get_from_memory(node);
                    }
                }
            }
            wy = wy.wrapping_add(32);
        }
        wx = wx.wrapping_add(32);
    }
    blocked
}

#[detour_mod]
mod map_detours {
    use super::*;

    #[detour(GET_NEIGHBOR_WITH_RESULT)]
    unsafe extern "stdcall" fn get_neighbor_position_detour(out: *mut i32, position: *const i32, direction: u32, dz: i32) -> *mut i32 {
        save_to_memory(out as u32, neighbor(read_position(position), direction as usize, dz));
        out
    }

    #[detour(GET_SELECTION)]
    unsafe extern "thiscall" fn get_selection_detour(this: *const u32, x: *const i32, y: *const i32, size: *const u32) {
        let (selected_x, selected_y, selected_size) = selection(this as u32);
        save_to_memory(size as u32, selected_size);
        save_to_memory(x as u32, selected_x);
        save_to_memory(y as u32, selected_y);
    }

    #[detour(GET_SELECTION_FOR_DRAWING)]
    unsafe extern "thiscall" fn get_selection_for_drawing_detour(this: *const u32, x: *const i32, y: *const i32, size: *const i32) {
        let (left, top, width) = selection_for_drawing(this as u32);
        save_to_memory(size as u32, width);
        save_to_memory(x as u32, left);
        save_to_memory(y as u32, top);
    }

    #[detour(TILE_IN_SELECTION)]
    unsafe extern "thiscall" fn tile_in_selection_detour(this: *const u32, tile: *const u32) -> i32 {
        i32::from(tile_in_selection(this as u32, tile as u32))
    }

    #[detour(GET_SUBTILE_QUADRANT)]
    unsafe extern "stdcall" fn get_subtile_quadrant_detour(position: *const u32) -> i32 {
        subtile_quadrant(get_from_memory(position as u32), get_from_memory(position as u32 + 4))
    }

    #[detour(WORLD_TO_TILE_PTR)]
    unsafe extern "thiscall" fn world_to_tile_ptr_detour(this: *const u32, position: *const IVec3) -> *const u32 {
        world_to_tile_ptr(this as u32, read_position(position.cast())) as *const u32
    }

    #[detour(WORLD_TO_TILE_OFFSET)]
    unsafe extern "thiscall" fn world_to_tile_offset_detour(_this: *const u32, out: *const IVec3, position: *const IVec3) -> *const IVec3 {
        save_to_memory(out as u32, world_to_tile_offset(read_position(position.cast())));
        out
    }

    #[detour(VIRTUAL_TO_WORLD_WITH_RESULT)]
    unsafe extern "thiscall" fn virtual_to_world_detour(this: *const u32, out: *mut i32, position: *const i32) -> *mut i32 {
        save_to_memory(out as u32, virtual_to_world(this as u32, read_position(position)));
        out
    }

    #[detour(GET_ALL_POSITION_NEIGHBORS)]
    unsafe extern "thiscall" fn get_all_position_neighbors_detour(_this: *const u32, out: *mut u32, position: *const i32, dz: i32) -> *mut u32 {
        write_all_position_neighbors(out as u32, read_position(position), dz);
        out
    }

    #[detour(WORLD_TO_TILE)]
    unsafe extern "stdcall" fn world_to_tile_detour(out: *const i32, position: *const i32) -> *const i32 {
        save_to_memory(out as u32, world_to_grid(read_position(position)));
        out
    }

    #[detour(ADD_OVERLAY)]
    unsafe extern "thiscall" fn add_overlay_detour(this: *const u32, entity: i32) -> u32 {
        u32::from(add_overlay(this as u32, entity as u32))
    }

    #[detour(REMOVE_OVERLAY)]
    unsafe extern "thiscall" fn remove_overlay_detour(this: *const u32, entity: *const i32) {
        remove_overlay(this as u32, entity as u32);
    }

    #[detour(REMOVE_EDGE)]
    unsafe extern "thiscall" fn remove_edge_detour(this: *const u32, entity: i32) {
        remove_edge(this as u32, entity as u32);
    }

    #[detour(WORLD_TO_VIRTUAL)]
    unsafe extern "thiscall" fn world_to_virtual_detour(this: *const u32, out: *const i32, position: *const i32) -> *const i32 {
        save_to_memory(out as u32, world_to_virtual(this as u32, read_position(position)));
        out
    }

    #[detour(GET_HEIGHT_ABOVE_TERRAIN)]
    unsafe extern "thiscall" fn get_height_above_terrain_detour(this: *const u32, position: *const IVec3) -> i32 {
        height_above_terrain(this as u32, read_position(position.cast()))
    }

    #[detour(SET_HEIGHT_ABOVE_TERRAIN)]
    unsafe extern "thiscall" fn set_height_above_terrain_detour(this: *const u32, position: *const u32, height: i32) {
        set_height_above_terrain(this as u32, position as u32, height);
    }

    #[detour(SAVE_TILE_TERRAIN)]
    unsafe extern "thiscall" fn save_tile_terrain_detour(this: *const u32, tile: *const u32) {
        save_tile_terrain(this as u32, tile as u32);
    }

    #[detour(GET_PROPER_DIRECTION)]
    unsafe extern "stdcall" fn get_proper_direction_detour(out: *const c_void, from: i32, to: i32) -> *const c_void {
        write_proper_directions(out as u32, from as u32, to as u32);
        out
    }

    #[detour(CLEAR_SAVED_PATH)]
    unsafe extern "thiscall" fn clear_saved_path_detour(this: *const u32, tile: u32) {
        clear_saved_path(this as u32, tile);
    }

    #[detour(GET_CHANGED_TERRAIN_BOUNDS)]
    unsafe extern "thiscall" fn get_changed_terrain_bounds_detour(this: *const u32, min_x: *mut i32, min_y: *mut i32, max_span: *mut i32, use_pending: u8) {
        let (x, y, span) = changed_terrain_bounds(this as u32, use_pending != 0);
        save_to_memory(min_x as u32, x);
        save_to_memory(min_y as u32, y);
        save_to_memory(max_span as u32, span);
    }

    #[detour(VALIDATE_SELECTION)]
    unsafe extern "thiscall" fn validate_selection_detour(this: *const u32, terrain: u32) {
        validate_selection(this as u32, terrain);
    }

    #[detour(CAN_ADD_PATH)]
    unsafe extern "thiscall" fn can_add_path_detour(this: *const u32, position: *const i32) -> bool {
        can_add_path(this as u32, read_position(position))
    }

    #[detour(GET_BLOCKING_ENTITIES)]
    unsafe extern "thiscall" fn get_blocking_entities_detour(this: *const u32, entity: *const u32, position: *const i32, out_set: *mut u32) -> bool {
        get_blocking_entities(this as u32, entity as u32, read_position(position), out_set as u32)
    }

    #[detour(UPDATE_TERRAIN_COST)]
    unsafe extern "thiscall" fn update_terrain_cost_detour(this: *const u32) -> f32 {
        update_terrain_cost(this as u32)
    }

    #[detour(VALIDATE_NEIGHBORS_TO_ME)]
    unsafe extern "thiscall" fn validate_neighbors_to_me_detour(this: *const u32, position: *const i32, unit: *const i32, tank: i8) -> u32 {
        u32::from(validate_neighbors_to_me(this as u32, read_position(position), unit as u32, tank != 0))
    }

    #[detour(VALIDATE_NEIGHBORS)]
    unsafe extern "thiscall" fn validate_neighbors_detour(this: *const u32, position: *const IVec3, unit: *const u32, tank: bool) -> bool {
        validate_neighbors(this as u32, read_position(position.cast()), unit as u32, tank)
    }

    #[detour(CLEAR_TILE_TERRAIN)]
    unsafe extern "thiscall" fn clear_tile_terrain_detour(this: *const u32, pending: i8) {
        clear_tile_terrain(this as u32, pending != 0);
    }

    #[detour(ADD_EDGE)]
    unsafe extern "thiscall" fn add_edge_detour(this: *const u32, entity: i32, direction: u32) -> u32 {
        u32::from(add_edge(this as u32, entity as u32, direction))
    }

    #[detour(ADD_SHADOW)]
    unsafe extern "thiscall" fn add_shadow_detour(this: *const u32, entity: *const u32) -> u32 {
        u32::from(add_shadow(this as u32, entity as u32))
    }

    #[detour(REMOVE_SHADOW)]
    unsafe extern "thiscall" fn remove_shadow_detour(this: *const u32, entity: u32) {
        remove_shadow(this as u32, entity);
    }

    #[detour(GET_NEIGHBORS_0)]
    unsafe extern "thiscall" fn get_neighbors_detour(this: *const u32, out: *const u32, tile: i32) -> *const u32 {
        write_neighbors(this as u32, out as u32, tile as u32);
        out
    }

    #[detour(GET_ALL_NEIGHBORS)]
    unsafe extern "thiscall" fn get_all_neighbors_detour(this: *const u32, out: *const u32, tile: i32) -> *const u32 {
        write_all_neighbors(this as u32, out as u32, tile as u32);
        out
    }

    #[detour(GET_NEIGHBORS_1)]
    unsafe extern "thiscall" fn get_position_neighbors_detour(_this: *const u32, out: *const i32, position: *const i32, dz: i32) -> *const u32 {
        write_position_neighbors(out as u32, read_position(position), dz);
        out.cast()
    }

    #[detour(BFMAP_CONSTRUCTOR)]
    unsafe extern "thiscall" fn bfmap_constructor_detour(this: *const u32) -> *const u32 {
        construct(this as u32) as *const u32
    }

    #[detour(BFMAP_DESTRUCTOR)]
    unsafe extern "thiscall" fn bfmap_destructor_detour(this: *const u32) {
        destruct(this as u32);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_COLLISION)]
    unsafe extern "thiscall" fn get_collision_detour(_this: *const u32, unit: *const u32, entity: *const u32, position: *const i32, tile: *const u32) -> bool {
        get_collision(unit as u32, entity as u32, get_from_memory(position as u32 + 8), tile as u32)
    }

    #[detour(VALIDATE_NOT_BLOCKED)]
    unsafe extern "thiscall" fn validate_not_blocked_detour(this: *const u32, from: *const i32, to: *const i32, unit: *const i32) -> u32 {
        u32::from(validate_not_blocked(this as u32, read_position(from), read_position(to), unit as u32))
    }

    #[detour(VALIDATE)]
    unsafe extern "thiscall" fn validate_detour(this: *const u32, from: *const i32, to: *const i32, unit: *const i32, tank: i8) -> u32 {
        u32::from(validate(this as u32, read_position(from), read_position(to), unit as u32, tank != 0))
    }

    #[detour(GET_TILE_AT)]
    unsafe extern "thiscall" fn get_tile_at_detour(this: *const u32, x: i32, y: i32) -> i32 {
        get_tile_at(this as u32, x, y) as i32
    }

    #[detour(GET_NEIGHBOR_0)]
    unsafe extern "thiscall" fn get_neighbor_detour(this: *const u32, tile: *const u32, direction: u32) -> u32 {
        get_neighbor(this as u32, tile as u32, direction)
    }

    #[detour(GET_DIRECTION_0)]
    unsafe extern "stdcall" fn get_direction_tiles_detour(from_tile: i32, to_tile: i32) -> i32 {
        tile_direction(from_tile as u32, to_tile as u32)
    }

    #[detour(GET_DIRECTION_1)]
    unsafe extern "stdcall" fn get_direction_offset_detour(offset: *const IVec3) -> i32 {
        let offset = unsafe { &*offset };
        direction_of_offset(offset.x, offset.y)
    }

    #[detour(DISTANCE_CARTESIAN)]
    unsafe extern "fastcall" fn distance_cartesian_detour(_ecx: u32, _edx: u32, from_tile: *const i32, to_tile: *const i32) -> i32 {
        distance_cartesian(from_tile as u32, to_tile as u32)
    }

    #[detour(DISTANCE_CARTESIAN_SQUARED)]
    unsafe extern "thiscall" fn distance_cartesian_squared_detour(_this: *const u32, from_tile: *const u32, to_tile: *const u32) -> i32 {
        distance_cartesian_squared(from_tile as u32, to_tile as u32)
    }

    #[detour(ARE_NEIGHBORS)]
    unsafe extern "thiscall" fn are_neighbors_detour(_this: *const u32, first: *const u32, second: *const u32) -> bool {
        are_neighbors(first as u32, second as u32)
    }

    #[detour(IS_CLOSE_DIRECTION)]
    unsafe extern "stdcall" fn is_close_direction_detour(direction: u32, other: i32) -> u32 {
        is_close_direction(direction, other)
    }

    #[detour(GET_NEAREST_DIRECTION_0)]
    unsafe extern "fastcall" fn get_nearest_direction_tiles_detour(_ecx: u32, _edx: u32, from_tile: i32, to_tile: i32) -> i32 {
        nearest_tile_direction(from_tile as u32, to_tile as u32)
    }

    #[detour(GET_NEAREST_DIRECTION_1)]
    unsafe extern "fastcall" fn get_nearest_direction_offset_detour(_ecx: u32, _edx: u32, offset: *const i32) -> i32 {
        nearest_direction_of_offset(get_from_memory(offset as u32), get_from_memory(offset as u32 + 4))
    }

    #[detour(GET_TURNING_DIRECTION)]
    unsafe extern "stdcall" fn get_turning_direction_detour(travel: i32, wanted: i32, unit: *const u32) -> i32 {
        turning_direction(travel, wanted, unit as u32)
    }

    #[detour(IS_GENTLY_SLOPED)]
    unsafe extern "thiscall" fn is_gently_sloped_detour(this: *const u32) -> u32 {
        u32::from(is_gently_sloped(this as u32))
    }

    #[detour(GET_CORNER_ELEVATION)]
    unsafe extern "thiscall" fn get_corner_elevation_detour(this: *const u32, corner: i32) -> i32 {
        corner_elevation(this as u32, corner)
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_collision(map: u32, unit: u32, entity: u32, position: &[i32; 3], tile: u32) -> bool {
            unsafe { super::GET_COLLISION_DETOUR.call(map as *const u32, unit as *const u32, entity as *const u32, position.as_ptr(), tile as *const u32) }
        }
        pub(crate) fn validate_not_blocked(map: u32, from: &[i32; 3], to: &[i32; 3], unit: u32) -> u32 {
            unsafe { super::VALIDATE_NOT_BLOCKED_DETOUR.call(map as *const u32, from.as_ptr(), to.as_ptr(), unit as *const i32) }
        }
        pub(crate) fn validate(map: u32, from: &[i32; 3], to: &[i32; 3], unit: u32, tank: bool) -> u32 {
            unsafe { super::VALIDATE_DETOUR.call(map as *const u32, from.as_ptr(), to.as_ptr(), unit as *const i32, i8::from(tank)) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfmap detours: {e:?}");
    }
    if let Err(e) = unsafe { map_detours::init_detours() } {
        error!("Failed to initialise bfmap map detours: {e:?}");
    }
    occupancy::init();
    elevation::init();
    painting::init();
    persistence::init();
    sizing::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = super::detours::status();
        status.extend(super::map_detours::status());
        status.extend(super::occupancy::detour_status());
        status.extend(super::elevation::detour_status());
        status.extend(super::painting::detour_status());
        status.extend(super::persistence::detour_status());
        status.extend(super::sizing::detour_status());
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtile_quadrants_split_after_the_middle_of_the_tile() {
        assert_eq!(subtile_quadrant(0, 0), 7);
        assert_eq!(subtile_quadrant(32, 32), 7);
        assert_eq!(subtile_quadrant(32, 33), 5);
        assert_eq!(subtile_quadrant(33, 32), 1);
        assert_eq!(subtile_quadrant(33, 33), 3);
        assert_eq!(subtile_quadrant(64 + 40, 64 + 10), 1);
    }

    #[test]
    fn ground_under_inverts_the_isometric_projection() {
        assert_eq!(ground_under(64, 0, 1.0, 0.0), [64, 64]);
        assert_eq!(ground_under(64, 0, 0.0, 1.0), [-64, 64]);
    }
}
