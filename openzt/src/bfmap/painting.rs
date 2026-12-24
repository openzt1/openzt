//! Terrain painting: whether a tile may take a terrain type (`BFMap::canPaint`), what painting the selection would
//! cost (`BFMap::getTerrainPaintCost`) and the painting itself (`BFMap::paintCell`). The tile write is
//! `BFTile::setTerrainType`, in [`crate::bftile`].
//!
//! A `BFTerrainTypeInfo` holds its terrain type at `+0x4`, its paint cost (an `f32`) at `+0x8` and its water depth at
//! `+0x10` (`0` for land).
//!
//! ## Differences from vanilla
//! Vanilla faults on a missing terrain info (`setBaseTerrainType` and `canDoTerrainPaint` can pass `0`) or terrain
//! manager; the port paints nothing and charges nothing.

use openzt_detour::generated::bfmap::{CAN_PAINT, GET_TERRAIN_PAINT_COST, PAINT_CELL};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{
    base, save_tile_terrain, terrain_type_info, MAP_SELECTION_BOTTOM, MAP_SELECTION_LEFT, MAP_SELECTION_RIGHT, MAP_SELECTION_TOP, TERRAIN_MGR_RVA, TILE_FLAGS, TILE_SLOPE,
    TILE_TANK_BIT, TILE_TERRAIN_TYPE,
};
use crate::{bfentity::geometry::tile_at, bftile, util::get_from_memory};

const TILE_TERRAIN_FLAGS: u32 = 0x83;
const TILE_WATER_BITS: u8 = 0x3;
const TILE_PAINTABLE: u32 = 0x87;

const INFO_TERRAIN_TYPE: u32 = 0x4;
const INFO_COST: u32 = 0x8;
const INFO_WATER_DEPTH: u32 = 0x10;

/// `BFMap::canPaint` (`0x004f8f0b`): whether `tile`, paintable and in the zoo (or in developer mode), may take the terrain
/// of `info`, which it does not have yet. Staying land or water it may. Turning to land it may only when nothing on it
/// swims only and no unit that is saved is listed, turning to water only when flat and everything on it swims; a tank
/// tile may either way.
pub(crate) fn can_paint(tile: u32, info: u32) -> bool {
    if tile == 0 || info == 0 || get_from_memory::<u8>(tile + TILE_PAINTABLE) == 0 || !bftile::is_in_zoo(tile, true) {
        return false;
    }
    if get_from_memory::<u32>(info + INFO_TERRAIN_TYPE) == u32::from(get_from_memory::<u8>(tile + TILE_TERRAIN_TYPE)) {
        return false;
    }
    let to_water = get_from_memory::<u32>(info + INFO_WATER_DEPTH) != 0;
    if (get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS != 0) == to_water {
        return true;
    }
    if !to_water && !bftile::has_swim_only_entities(tile) && !bftile::has_units(tile) {
        return true;
    }
    if get_from_memory::<u8>(tile + TILE_FLAGS) & TILE_TANK_BIT != 0 {
        return true;
    }
    to_water && get_from_memory::<u8>(tile + TILE_SLOPE) == 0 && bftile::only_swimming_entities(tile) && !bftile::has_units(tile)
}

fn bound(map: u32, offset: u32) -> i32 {
    get_from_memory(map + offset)
}

/// `BFMap::paintCell` (`0x004f8fd8`): paints every selected tile that [`can_paint`] allows with the terrain of `info`,
/// recording each first. When any was painted, the selection and the ring of tiles around it are recorded too.
pub(crate) fn paint_cell(map: u32, info: u32) -> bool {
    let mut painted = false;
    let mut y = bound(map, MAP_SELECTION_TOP);
    while y < bound(map, MAP_SELECTION_BOTTOM) {
        let mut x = bound(map, MAP_SELECTION_LEFT);
        while x < bound(map, MAP_SELECTION_RIGHT) {
            let tile = tile_at(map, x, y);
            if can_paint(tile, info) {
                save_tile_terrain(map, tile);
                bftile::set_terrain_type(tile, info);
                painted = true;
            }
            x = x.wrapping_add(1);
        }
        y = y.wrapping_add(1);
    }
    if !painted {
        return false;
    }
    let mut y = bound(map, MAP_SELECTION_TOP).wrapping_sub(1);
    while y <= bound(map, MAP_SELECTION_BOTTOM) {
        let mut x = bound(map, MAP_SELECTION_LEFT).wrapping_sub(1);
        while x <= bound(map, MAP_SELECTION_RIGHT) {
            save_tile_terrain(map, tile_at(map, x, y));
            x = x.wrapping_add(1);
        }
        y = y.wrapping_add(1);
    }
    true
}

/// `BFMap::getTerrainPaintCost` (`0x004dc8a4`): the sum of terrain type `terrain`'s cost over the selected tiles that
/// [`can_paint`] allows it on.
pub(crate) fn terrain_paint_cost(map: u32, terrain: u32) -> f32 {
    let info = terrain_type_info(get_from_memory(base() + TERRAIN_MGR_RVA), terrain);
    let mut cost = 0.0f32;
    let mut y = bound(map, MAP_SELECTION_TOP);
    while y < bound(map, MAP_SELECTION_BOTTOM) {
        let mut x = bound(map, MAP_SELECTION_LEFT);
        while x < bound(map, MAP_SELECTION_RIGHT) {
            if can_paint(tile_at(map, x, y), info) {
                cost += get_from_memory::<f32>(info + INFO_COST);
            }
            x = x.wrapping_add(1);
        }
        y = y.wrapping_add(1);
    }
    cost
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CAN_PAINT)]
    unsafe extern "stdcall" fn can_paint_detour(tile: *const u32, info: i32) -> u32 {
        u32::from(can_paint(tile as u32, info as u32))
    }

    #[detour(PAINT_CELL)]
    unsafe extern "thiscall" fn paint_cell_detour(this: *const u32, info: i32, _unused: bool) -> u32 {
        u32::from(paint_cell(this as u32, info as u32))
    }

    #[detour(GET_TERRAIN_PAINT_COST)]
    unsafe extern "thiscall" fn get_terrain_paint_cost_detour(this: *const u32, terrain: u32) -> f32 {
        terrain_paint_cost(this as u32, terrain)
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfmap painting detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
