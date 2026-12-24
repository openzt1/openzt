//! The map's selection rectangle (`BFMap::setSelection`) and size: revalidating every tile (`BFMap::validateTiles` and
//! `BFMap::computeTiles`) and replacing the tile array (`BFMap::setMapDimensions`). The 3D sorter's `setMap`, which the
//! tile passes end with to rebuild the draw order, is rendering setup and stays in vanilla.
//!
//! ## Differences from vanilla
//! Vanilla faults on a map with a size but no tiles (a failed allocation leaves one); the port skips the tiles.

use openzt_detour::generated::{
    bfmap::{COMPUTE_TILES, SET_MAP_DIMENSIONS, SET_SELECTION, VALIDATE_TILES},
    sorter::SET_MAP as SORTER_SET_MAP,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{
    base, persistence::tiles, MAP_HEIGHT, MAP_SAVED_TERRAIN, MAP_SELECTION_LEFT, MAP_TERRAIN_COST, MAP_TILES, MAP_WIDTH, TILE_TERRAIN_NODE_SIZE,
};
use crate::{
    bftile,
    leaf_queries::set_needs_order_recalculate,
    util::{get_from_memory, save_to_memory},
    vanilla_rbtree::rb_tree_clear,
};
use crate::bftile::layout::{TILE_CORNER_FLAGS, TILE_POSITION, TILE_SIZE};

/// The `begin` and `end` of the `vector` at the start of the map, which selecting empties.
const MAP_VECTOR_BEGIN: u32 = 0x0;
const MAP_VECTOR_END: u32 = 0x4;
/// The global `BF3DSorter`.
const SORTER_RVA: u32 = 0x0023_9628;

/// Shifts the span `start..end` back inside `0..limit`. A span hanging off the start is only moved onto it, whether or
/// not it then fits.
fn slide_into(start: i32, end: i32, limit: i32) -> [i32; 2] {
    let shift = if start < 0 {
        start.wrapping_neg()
    } else if limit < end {
        limit.wrapping_sub(end)
    } else {
        0
    };
    [start.wrapping_add(shift), end.wrapping_add(shift)]
}

/// The `[left, top, right, bottom]` of a `size` by `size` selection around `(x, y)` on a `width` by `height` map, or
/// `None` for a position off the map or a negative size.
fn selection_around(x: i32, y: i32, size: i32, width: i32, height: i32) -> Option<[i32; 4]> {
    if x < 0 || x >= width || y < 0 || y >= height || size < 0 {
        return None;
    }
    let after = size / 2 + 1;
    let before = size / 2 - i32::from(size % 2 == 0);
    let [left, right] = slide_into(x.wrapping_sub(before), x.wrapping_add(after), width);
    let [top, bottom] = slide_into(y.wrapping_sub(before), y.wrapping_add(after), height);
    Some([left, top, right, bottom])
}

/// `BFMap::setSelection` (`0x004446f9`): empties the vector at `+0x0` and selects the `size` by `size` tiles around
/// `(x, y)`, moved back onto the map where they overhang it. A position off the map or a negative size only empties the
/// vector.
pub(crate) fn set_selection(map: u32, x: i32, y: i32, size: i32) {
    save_to_memory(map + MAP_VECTOR_END, get_from_memory::<u32>(map + MAP_VECTOR_BEGIN));
    if let Some(selection) = selection_around(x, y, size, get_from_memory(map + MAP_WIDTH), get_from_memory(map + MAP_HEIGHT)) {
        save_to_memory(map + MAP_SELECTION_LEFT, selection);
        set_needs_order_recalculate(1);
    }
}

fn rebuild_draw_order(map: u32) {
    // `hooked`, so that the tests' recorder on this address sees the call.
    unsafe { SORTER_SET_MAP.hooked()((base() + SORTER_RVA) as *const u32, map as *const i32) };
}

/// `BFMap::validateTiles` (`0x005b302a`): zeroes each tile's `+0x84` byte, has everything on it revalidate its position
/// and rebuilds the draw order.
pub(crate) fn validate_tiles(map: u32) {
    for tile in tiles(map) {
        save_to_memory(tile + TILE_CORNER_FLAGS, 0u8);
        bftile::validate_positions(tile, false);
    }
    rebuild_draw_order(map);
}

/// `BFMap::computeTiles` (`0x004af165`): [`validate_tiles`] keeping the `+0x84` bytes and flagging every tile's terrain
/// as changed.
pub(crate) fn compute_tiles(map: u32) {
    tiles(map).for_each(|tile| bftile::validate_positions(tile, true));
    rebuild_draw_order(map);
}

/// Destroys the tile array, builds one of `count` tiles (preceded by the count, as `new[]` lays it out) and drops the
/// records of changed terrain.
fn replace_tiles(map: u32, count: i32) {
    let old: u32 = get_from_memory(map + MAP_TILES);
    if old != 0 {
        let built: i32 = get_from_memory(old - 4);
        (0..built).rev().for_each(|index| bftile::destroy(old + index as u32 * TILE_SIZE));
        unsafe { OPERATOR_DELETE.original()(old - 4) };
        save_to_memory(map + MAP_TILES, 0u32);
    }
    let block = unsafe { OPERATOR_NEW.hooked()((count as u32).wrapping_mul(TILE_SIZE).wrapping_add(4)) } as u32;
    let mut array = 0;
    if block != 0 {
        save_to_memory(block, count);
        array = block + 4;
        (0..count.max(0) as u32).for_each(|index| bftile::construct(array + index * TILE_SIZE));
    }
    save_to_memory(map + MAP_TILES, array);
    rb_tree_clear(map + MAP_SAVED_TERRAIN, TILE_TERRAIN_NODE_SIZE);
}

/// Gives every tile its position and bare land, row by row.
fn lay_out_tiles(map: u32) {
    let mut tile: u32 = get_from_memory(map + MAP_TILES);
    if tile == 0 {
        return;
    }
    let mut y = 0;
    while y < get_from_memory::<i32>(map + MAP_HEIGHT) {
        let mut x = 0;
        while x < get_from_memory::<i32>(map + MAP_WIDTH) {
            save_to_memory(tile + TILE_POSITION, [x, y]);
            bftile::set_terrain_type(tile, 0);
            tile += TILE_SIZE;
            x += 1;
        }
        y += 1;
    }
}

/// `BFMap::setMapDimensions` (`0x004c84d3`): resizes the map to `width` by `height` tiles of bare land, keeping the tile
/// array when the number of tiles stays the same, and selects the corner tile. With `compute` set it then runs
/// [`compute_tiles`], whether or not the size changed.
pub(crate) fn set_map_dimensions(map: u32, width: i32, height: i32, compute: bool) {
    let old: [i32; 2] = get_from_memory(map + MAP_WIDTH);
    if old != [width, height] {
        let count = width.wrapping_mul(height);
        if count != old[0].wrapping_mul(old[1]) {
            replace_tiles(map, count);
        }
        save_to_memory(map + MAP_WIDTH, [width, height]);
        save_to_memory(map + MAP_TERRAIN_COST, 0u32);
        lay_out_tiles(map);
        set_selection(map, 0, 0, 1);
    }
    if compute {
        compute_tiles(map);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_SELECTION)]
    unsafe extern "thiscall" fn set_selection_detour(this: *const u32, x: i32, y: i32, size: u32) {
        set_selection(this as u32, x, y, size as i32);
    }

    #[detour(VALIDATE_TILES)]
    unsafe extern "thiscall" fn validate_tiles_detour(this: *const u32) {
        validate_tiles(this as u32);
    }

    #[detour(COMPUTE_TILES)]
    unsafe extern "thiscall" fn compute_tiles_detour(this: *const u32) {
        compute_tiles(this as u32);
    }

    #[detour(SET_MAP_DIMENSIONS)]
    unsafe extern "thiscall" fn set_map_dimensions_detour(this: *const u32, width: i32, height: i32, compute: i8) {
        set_map_dimensions(this as u32, width, height, compute != 0);
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfmap sizing detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_centres_on_its_tile_and_stays_on_the_map() {
        assert_eq!(selection_around(5, 5, 1, 20, 20), Some([5, 5, 6, 6]));
        assert_eq!(selection_around(5, 5, 2, 20, 20), Some([5, 5, 7, 7]));
        assert_eq!(selection_around(5, 5, 3, 20, 20), Some([4, 4, 7, 7]));
        assert_eq!(selection_around(5, 5, 0, 20, 20), Some([6, 6, 6, 6]));
        assert_eq!(selection_around(0, 19, 5, 20, 20), Some([0, 15, 5, 20]));
        assert_eq!(selection_around(1, 1, 9, 4, 4), Some([0, 0, 9, 9]));
    }

    #[test]
    fn a_selection_off_the_map_is_refused() {
        for (x, y, size) in [(-1, 0, 1), (20, 0, 1), (0, -1, 1), (0, 20, 1), (0, 0, -1)] {
            assert_eq!(selection_around(x, y, size, 20, 20), None);
        }
    }
}
