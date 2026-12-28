//! Which tiles list a unit or hold an entity: `BFMap`'s placement check and the writers of the per-tile unit lists and
//! occupant slots.
//!
//! An entity's footprint is counted in half tiles and centred on its world position. A unit is listed (`addUnit`) on
//! every tile of half its footprint, rounded up, around the tile it stands on. An entity (`addEntity`) takes one of the
//! four occupant slots of a tile for each cell of its footprint.
//!
//! ## Differences from vanilla
//! Vanilla faults on a null tile under a footprint cell (`addEntity`, `removeEntity`) and on a null entity
//! (`moveEntityDelta`); the port treats the cell as taking and holding nothing, and ignores the null entity.

use glam::IVec3;
use openzt_detour::generated::bfmap::{ADD_ENTITY, ADD_UNIT, CAN_ADD_ENTITY, MOVE_ENTITY, MOVE_ENTITY_DELTA, REMOVE_ENTITY, REMOVE_UNIT};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        geometry::{footprint_of, tile_at},
        orientation::set_world_pos,
        APP, APP_GUARD, APP_GUARD_INIT,
    },
    bftile,
    util::{get_from_memory, low_byte_bool, position_in_tile_xy, save_to_memory, virtual_method, world_to_tile},
    vanilla_list,
};
use crate::bftile::layout::{TILE_EDGE_FLAGS, TILE_FENCES, TILE_HEIGHT, TILE_PATH_BIT, TILE_SLOPE, TILE_TERRAIN_FLAGS, TILE_WATER_BITS};

const SLOT_GET_SCREEN_RECT: u32 = 0x24;
const SLOT_ADD_TO_MAP: u32 = 0x74;
const SLOT_REMOVE_FROM_MAP: u32 = 0x78;
const SLOT_VALIDATE_POSITION: u32 = 0x84;
const SLOT_GET_FOOTPRINT: u32 = 0x94;
const SLOT_GET_PLACEMENT_FOOTPRINT: u32 = 0x98;
const SLOT_IS_WALKABLE: u32 = 0xb4;
const SLOT_IS_WALKABLE_BY: u32 = 0xb8;
/// Whether the entity may stand on water.
const SLOT_ALLOWS_WATER: u32 = 0xbc;
/// Whether the entity may stand only on water.
const SLOT_NEEDS_WATER: u32 = 0xc0;

const ENTITY_POS: u32 = 0x114;
/// Set while `moveEntity` has the entity off the map.
const ENTITY_MOVING_ON_MAP: u32 = 0x142;
/// `ZTApp`'s byte that lets `addEntity` skip `canAddEntity`.
const APP_SKIP_PLACEMENT_CHECK: u32 = 0x441;

/// The tile height `canAddEntity` starts from, before a tile of the footprint has given it one.
const NO_HEIGHT: i32 = -10000;

/// Calls a nullary virtual method of `entity` that answers a `bool`.
fn ask(entity: u32, slot: u32) -> bool {
    low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, slot)(entity) })
}

fn screen_rect(entity: u32) -> [i32; 4] {
    let mut buffer = [0i32; 4];
    let rect = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32) -> *const i32>(entity, SLOT_GET_SCREEN_RECT)(entity, buffer.as_mut_ptr()) };
    get_from_memory(rect as u32)
}

/// The tiles that list `unit`, in the order vanilla visits them, `0` for each one off the map.
fn unit_tiles(map: u32, unit: u32) -> impl Iterator<Item = u32> {
    let [x, y, _]: [i32; 3] = get_from_memory(unit + ENTITY_POS);
    let (x, y) = (world_to_tile(x), world_to_tile(y));
    let mut buffer = [0i32; 3];
    let footprint = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32, u32) -> *const i32>(unit, SLOT_GET_FOOTPRINT)(unit, buffer.as_mut_ptr(), 1) };
    let [width, depth, _]: [i32; 3] = get_from_memory(footprint as u32);
    let (width, depth) = (width.wrapping_add(1) / 2, depth.wrapping_add(1) / 2);
    let (left, top) = (x.wrapping_sub(width / 2), y.wrapping_sub(depth / 2));
    (0..width).flat_map(move |column| (0..depth).map(move |row| tile_at(map, left.wrapping_add(column), top.wrapping_add(row))))
}

/// `BFMap::addUnit` (`0x004137df`): lists `unit` on the tiles around the one it stands on. False for a null unit, or when
/// one of those tiles is off the map.
pub(crate) fn add_unit(map: u32, unit: u32) -> bool {
    if unit == 0 {
        return false;
    }
    unit_tiles(map, unit).fold(true, |added, tile| bftile::add_unit(tile, unit) & added)
}

/// `BFMap::removeUnit` (`0x004402ed`): takes `unit` off the lists of the tiles around the one it stands on.
pub(crate) fn remove_unit(map: u32, unit: u32) {
    if unit != 0 {
        unit_tiles(map, unit).for_each(|tile| bftile::remove_unit(tile, unit));
    }
}

/// The world position of the first cell of a footprint of `size` cells centred on the position at `position`.
fn first_cell(position: u32, size: [i32; 2]) -> [i32; 2] {
    let [x, y]: [i32; 2] = get_from_memory(position);
    let offset = |cells: i32| cells.wrapping_mul(-32).wrapping_add(32) / 2;
    [offset(size[0]).wrapping_add(x), offset(size[1]).wrapping_add(y)]
}

/// A footprint cell as the tile it lies in (`0` off the map) and its position inside that tile.
fn cell(map: u32, origin: [i32; 2], column: i32, row: i32) -> (u32, [i32; 2]) {
    let x = origin[0].wrapping_add(column.wrapping_mul(32));
    let y = origin[1].wrapping_add(row.wrapping_mul(32));
    (tile_at(map, world_to_tile(x), world_to_tile(y)), [position_in_tile_xy(x), position_in_tile_xy(y)])
}

/// Takes `entity` out of the occupant slots under a footprint.
fn clear_cells(map: u32, entity: u32, origin: [i32; 2], [columns, rows]: [i32; 2]) {
    for column in 0..columns {
        for row in 0..rows {
            let (tile, position) = cell(map, origin, column, row);
            bftile::remove_entity(tile, entity, position);
        }
    }
}

/// `BFMap::removeEntity` (`0x004fe639`): takes `entity` out of the occupant slots under its footprint.
pub(crate) fn remove_entity(map: u32, entity: u32) {
    if entity == 0 {
        return;
    }
    let [columns, rows, _] = unsafe { footprint_of(entity) };
    clear_cells(map, entity, first_cell(entity + ENTITY_POS, [columns, rows]), [columns, rows]);
}

/// `BFMap::addEntity` (`0x004f3e7d`): puts `entity` in the occupant slot of every cell of its footprint, after
/// [`can_add_entity`] (which `ZTApp` can switch off). A taken slot takes the entity back out of its whole footprint.
/// Vanilla then carries on with the remaining columns, so the first tile of each still grows its screen rectangle.
pub(crate) fn add_entity(map: u32, entity: u32) -> bool {
    if entity == 0 {
        return false;
    }
    if get_from_memory::<u32>(APP_GUARD) == 0 {
        save_to_memory(APP_GUARD, APP_GUARD_INIT);
    }
    if get_from_memory::<u8>(APP + APP_SKIP_PLACEMENT_CHECK) == 0 && !can_add_entity(map, entity, entity + ENTITY_POS, false, 0) {
        return false;
    }
    let [columns, rows, _] = unsafe { footprint_of(entity) };
    let origin = first_cell(entity + ENTITY_POS, [columns, rows]);
    let mut added = true;
    for column in 0..columns {
        for row in 0..rows {
            let (tile, position) = cell(map, origin, column, row);
            added &= bftile::add_entity(tile, entity, position);
            if !added {
                clear_cells(map, entity, origin, [columns, rows]);
                break;
            }
        }
    }
    added
}

/// Runs `body` with [`add_entity`] taking entities without [`can_add_entity`], as a load does, for putting back what
/// stood where it may not be placed anew.
pub(crate) fn without_placement_check<R>(body: impl FnOnce() -> R) -> R {
    let was: u8 = get_from_memory(APP + APP_SKIP_PLACEMENT_CHECK);
    save_to_memory(APP + APP_SKIP_PLACEMENT_CHECK, 1u8);
    let result = body();
    save_to_memory(APP + APP_SKIP_PLACEMENT_CHECK, was);
    result
}

/// Whether no listed unit other than `other` that `entity` cannot walk through stands where `entity` would be drawn. A
/// path tile listing exactly one unit is not checked.
fn units_allow(tile: u32, entity: u32, entity_rect: [i32; 4], other: u32) -> bool {
    let units: u32 = get_from_memory(tile);
    if vanilla_list::nodes(units).count() == 1 && get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_PATH_BIT != 0 {
        return true;
    }
    let mut allowed = true;
    for unit in vanilla_list::nodes(units).map(vanilla_list::value) {
        if unit != other && bftile::rects_intersect(screen_rect(unit), entity_rect) {
            let walkable = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity, SLOT_IS_WALKABLE_BY)(entity, unit) };
            allowed &= low_byte_bool(walkable);
        }
    }
    allowed
}

/// For a footprint of more than two cells, whether the edges of a cell's tile that lead further into the footprint carry
/// no fence and drop by less than two levels.
fn inner_edges_open(tile: u32, [column, row]: [i32; 2], [columns, rows]: [i32; 2]) -> bool {
    let inner = [(row > 1, 0u32), (column < columns.wrapping_sub(2), 2), (row < rows.wrapping_sub(2), 4), (column > 1, 6)];
    inner.into_iter().filter(|&(is_inner, _)| is_inner).all(|(_, direction)| {
        get_from_memory::<u32>(tile + TILE_FENCES + direction * 2) == 0 && (get_from_memory::<u8>(tile + TILE_EDGE_FLAGS) >> direction) & 3 < 2
    })
}

/// `BFMap::canAddEntity` (`0x004f7fbd`): whether `entity` may be placed at the world position at `position`. Every cell
/// of its placement footprint needs a tile inside the zoo (or developer mode) and, for more than two cells a side, open
/// inner edges. Unless `ignore_occupants`, the tile's water must suit the entity, its slot must be free, no blocking unit
/// other than `other` may overlap it and, for a footprint over one cell, the tiles must be flat and level.
pub(crate) fn can_add_entity(map: u32, entity: u32, position: u32, ignore_occupants: bool, other: u32) -> bool {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(answer) = intercept::can_add_entity(map, entity, position, ignore_occupants, other) {
        return answer;
    }
    let entity_rect = screen_rect(entity);
    let [width, depth, _] = unsafe { footprint_of(entity) };
    let mut buffer = [0i32; 3];
    let placement = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32) -> *const i32>(entity, SLOT_GET_PLACEMENT_FOOTPRINT)(entity, buffer.as_mut_ptr()) };
    let [columns, rows, _]: [i32; 3] = get_from_memory(placement as u32);
    if width == 0 || depth == 0 {
        return false;
    }
    let origin = first_cell(position, [columns, rows]);
    let mut level = NO_HEIGHT;
    for column in 0..columns {
        for row in 0..rows {
            let (tile, in_tile) = cell(map, origin, column, row);
            let wet = || get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS != 0;
            if !ignore_occupants {
                if ask(entity, SLOT_NEEDS_WATER) && tile != 0 && !wet() {
                    return false;
                }
                if !ask(entity, SLOT_ALLOWS_WATER) && tile != 0 && wet() {
                    return false;
                }
            }
            if tile == 0 || !bftile::is_in_zoo(tile, true) {
                return false;
            }
            let mut clear = true;
            if !ignore_occupants {
                clear = bftile::occupant_at(tile, in_tile) == 0;
                if !ask(entity, SLOT_IS_WALKABLE) {
                    clear &= units_allow(tile, entity, entity_rect, other);
                }
                if width > 1 || depth > 1 {
                    let height: i32 = get_from_memory(tile + TILE_HEIGHT);
                    if level == NO_HEIGHT {
                        level = height;
                    }
                    clear &= get_from_memory::<u8>(tile + TILE_SLOPE) == 0 && height == level;
                }
            }
            if columns > 2 || rows > 2 {
                clear &= inner_edges_open(tile, [column, row], [columns, rows]);
            }
            if !clear {
                return false;
            }
        }
    }
    true
}

/// `BFMap::moveEntity` (`0x004a746a`): takes `entity` off the map, moves it to the world position at `position` and puts
/// it back, or back where it was when the map refuses it. `position` may be the entity's own.
pub(crate) fn move_entity(entity: u32, position: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if intercept::move_entity(entity, position) {
        return;
    }
    if entity == 0 {
        return;
    }
    save_to_memory(entity + ENTITY_MOVING_ON_MAP, 1u8);
    let old: [i32; 3] = get_from_memory(entity + ENTITY_POS);
    unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, SLOT_REMOVE_FROM_MAP)(entity, 0);
        set_world_pos(entity, position);
        let added = ask(entity, SLOT_ADD_TO_MAP);
        virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, SLOT_VALIDATE_POSITION)(entity, 1);
        if !added {
            set_world_pos(entity, old.as_ptr() as u32);
            ask(entity, SLOT_ADD_TO_MAP);
        }
    }
    save_to_memory(entity + ENTITY_MOVING_ON_MAP, 0u8);
}

/// `BFMap::moveEntityDelta` (`0x006005c3`): [`move_entity`] by the offset at `delta`. The entity's position is changed
/// first, so it is the new position that the entity leaves the map from and returns to on refusal.
pub(crate) fn move_entity_delta(entity: u32, delta: u32) {
    if entity == 0 {
        return;
    }
    for axis in [0, 4, 8] {
        let moved = get_from_memory::<i32>(entity + ENTITY_POS + axis).wrapping_add(get_from_memory(delta + axis));
        save_to_memory(entity + ENTITY_POS + axis, moved);
    }
    move_entity(entity, entity + ENTITY_POS);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ADD_UNIT)]
    unsafe extern "thiscall" fn add_unit_detour(this: *const u32, unit: *const u32) -> u32 {
        u32::from(add_unit(this as u32, unit as u32))
    }

    #[detour(REMOVE_UNIT)]
    unsafe extern "thiscall" fn remove_unit_detour(this: *const u32, unit: *const u32) {
        remove_unit(this as u32, unit as u32);
    }

    #[detour(ADD_ENTITY)]
    unsafe extern "thiscall" fn add_entity_detour(this: *const u32, entity: *const i32) -> bool {
        add_entity(this as u32, entity as u32)
    }

    #[detour(REMOVE_ENTITY)]
    unsafe extern "thiscall" fn remove_entity_detour(this: *const u32, entity: u32) {
        remove_entity(this as u32, entity);
    }

    #[detour(CAN_ADD_ENTITY)]
    unsafe extern "thiscall" fn can_add_entity_detour(this: *const u32, entity: *const u32, position: *const i32, ignore_occupants: bool, other: *const u32) -> bool {
        can_add_entity(this as u32, entity as u32, position as u32, ignore_occupants, other as u32)
    }

    #[detour(MOVE_ENTITY)]
    unsafe extern "stdcall" fn move_entity_detour(entity: *const u32, position: *const IVec3) {
        move_entity(entity as u32, position as u32);
    }

    #[detour(MOVE_ENTITY_DELTA)]
    unsafe extern "thiscall" fn move_entity_delta_detour(_this: *const u32, entity: *const u32, delta: *const i32) {
        move_entity_delta(entity as u32, delta as u32);
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfmap occupancy detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

/// Lets a test stand in for the placement check and the move, for Rust callers and the detoured addresses alike.
#[cfg(feature = "reimplementation-tests")]
pub(crate) mod intercept {
    use std::sync::Mutex;

    /// `(entity, position) -> handled`.
    pub(crate) static MOVE_ENTITY: Mutex<Option<fn(u32, u32) -> bool>> = Mutex::new(None);
    /// `(map, entity, position, ignore_occupants, other) -> answer`.
    pub(crate) static CAN_ADD_ENTITY: Mutex<Option<fn(u32, u32, u32, bool, u32) -> Option<bool>>> = Mutex::new(None);

    pub(super) fn move_entity(entity: u32, position: u32) -> bool {
        let hook = *MOVE_ENTITY.lock().unwrap();
        hook.is_some_and(|hook| hook(entity, position))
    }

    pub(super) fn can_add_entity(map: u32, entity: u32, position: u32, ignore_occupants: bool, other: u32) -> Option<bool> {
        let hook = *CAN_ADD_ENTITY.lock().unwrap();
        hook.and_then(|hook| hook(map, entity, position, ignore_occupants, other))
    }
}
