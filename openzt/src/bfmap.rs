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
//! ## Tile layout read here
//! `+0x04..+0x14` four occupant slots (two rows of two), `+0x10` is the slot a building footprint tile keeps its
//! building in, `+0x34` the grid position, `+0x85` flags (`0x20` marks a tank tile).
//!
//! ## Unit vtable slots used
//! `+0x94` footprint, `+0x154` tank-step test, `+0x160` edge cost, `+0x18c` can-ignore-blocking, `+0x1ac` diagonal-ok;
//! on an occupant `+0xb8` is-walkable-by and `+0xe4` height.
//!
//! ## Differences from vanilla
//! Vanilla reads an occupant slot of a null tile (a neighbour of an edge tile that is off the map) and faults; the port
//! treats a null tile as empty. `validateNotBlocked`'s same-tile building branch asks the building two questions
//! (`+0x94`, `+0xb8`) and then returns `1` whatever the answers are; the port skips them.

use openzt_detour::generated::{
    bfentity::{GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE},
    bfmap::{GET_COLLISION, GET_DIRECTION_0 as MAP_GET_TILE_DIRECTION, VALIDATE, VALIDATE_NOT_BLOCKED},
    bfunit::GET_PATH_COST,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry::tile_at,
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, virtual_method},
};

const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;

const TILE_OCCUPANTS: u32 = 0x04;
const TILE_BUILDING_SLOT: u32 = 0x10;
const TILE_FLAGS: u32 = 0x85;
const TILE_TANK_BIT: u8 = 0x20;

const ENTITY_TYPE: u32 = 0x128;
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

/// `BFMap::getDirection(tile, tile)`: the direction between two tiles, `-1` when either is null or they coincide.
fn tile_direction(from_tile: u32, to_tile: u32) -> i32 {
    unsafe { MAP_GET_TILE_DIRECTION.hooked()(from_tile as i32, to_tile as i32) }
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
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
