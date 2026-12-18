//! `BFEntity`'s position-derived queries: the tile it stands on, its grid position, its footprint, placement
//! footprint and blocking rectangle, the tiles it covers and the tile its shadow falls on, plus `checkAvoidEdges`,
//! `isOnTile` and `getInsidePos`.
//!
//! Everything reads the entity's world position (`+0x114..+0x120`), rotation (`+0x12c`) and type (`+0x128`) and the map
//! embedded in `ZTWorldMgr` (at `+0x8`). The world manager is a global pointer; vanilla dereferences it unchecked, so
//! these answer "no tile" / "no position" when it is null instead of faulting.
//!
//! - A tile is `64` world units wide and the map's tile array holds `0x8c`-byte tiles in row-major order. World
//!   coordinates divide toward zero, so a coordinate in `-63..=-1` is tile `0` ([`crate::util::world_to_tile`]).
//! - `getFootprint`, `getBlockingRect` and `calcShadowWorldPosition` are virtual (`+0x94`, `+0x24`, `+0x114`), so
//!   every query that reads a footprint goes through the entity's vtable.
//! - `getTiles` hands the caller a `vector<BFTile*>` of exactly the tiles it holds, allocated from vanilla's pool and
//!   freed by the caller through vanilla, so it is built with `PoolAlloc::allocate`.
//! - `getInsidePos` frees the direction vector `BFMap::getProperDirection` returns through the pool.
//!
//! ## Differences from vanilla
//! - With no entity type, the footprint queries answer zero where vanilla faults.
//! - `isOnTile` with a null tile answers false where vanilla faults.
//! - `getInsidePos` stops following a path that leaves the map where vanilla dereferences a null tile.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfentity::{CHECK_AVOID_EDGES, GET_BLOCKING_RECT, GET_FOOTPRINT, GET_GRID_POS, GET_INSIDE_POS, GET_ORIGIN, GET_PLACEMENT_FOOTPRINT, GET_SHADOW_TILE, GET_TILE, GET_TILES, IS_ON_TILE},
    bfmap::{DISTANCE_CARTESIAN, GET_NEIGHBOR_0, GET_PROPER_DIRECTION, TILE_TO_WORLD},
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    ztpath::GET_BLOCKING_RECT as ZTPATH_GET_BLOCKING_RECT,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{read, write, ENTITY_TYPE, POSITION, ROTATION};
use crate::{
    globals::get_module_base,
    pool_vec::PoolVec,
    util::{get_from_memory, virtual_method, world_to_tile},
};

const WORLD_MGR_RVA: u32 = 0x0023_8040;
/// The map embedded in `ZTWorldMgr`.
const WORLD_MAP: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const TILE_SIZE: u32 = 0x8c;
/// The three words that stand for no position (`DAT_00639370`).
const NO_POSITION: u32 = 0x0063_9370;

const VTABLE_GET_BLOCKING_RECT: u32 = 0x24;
const VTABLE_GET_FOOTPRINT: u32 = 0x94;
const VTABLE_CALC_SHADOW_WORLD_POSITION: u32 = 0x114;

const TYPE_IS_TRANSIENT: u32 = 0x6d;
const TYPE_AVOID_EDGES: u32 = 0x74;
const TYPE_FOOTPRINT: u32 = 0xb4;
const TYPE_PLACEMENT_FOOTPRINT: u32 = 0xc0;

const TILE_QUADRANTS: u32 = 0x4;
const TILE_FENCES: u32 = 0x14;
const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;

/// A tile is this many world units wide, and a footprint unit this many.
const FOOTPRINT_UNIT: i32 = 0x20;

fn read_i32(address: u32) -> i32 {
    unsafe { read(address) as i32 }
}

pub(crate) fn world_manager() -> u32 {
    get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA)
}

/// The map embedded in the world manager, or `None` before the world exists.
pub(crate) fn world_map() -> Option<u32> {
    let manager = world_manager();
    (manager != 0).then_some(manager + WORLD_MAP)
}

/// The map's tile at tile coordinates `(x, y)`, or `0` outside the map.
pub(crate) fn tile_at(map: u32, x: i32, y: i32) -> u32 {
    let (width, height) = (read_i32(map + MAP_WIDTH), read_i32(map + MAP_HEIGHT));
    if x < 0 || y < 0 || x >= width || y >= height {
        return 0;
    }
    let index = (width.wrapping_mul(y).wrapping_add(x)) as u32;
    unsafe { read(map + MAP_TILES) }.wrapping_add(index.wrapping_mul(TILE_SIZE))
}

fn no_position() -> [i32; 3] {
    get_from_memory(NO_POSITION)
}

/// The tile a world position falls on, or `0`.
fn tile_of_world(map: u32, x: i32, y: i32) -> u32 {
    tile_at(map, world_to_tile(x), world_to_tile(y))
}

/// The entity's footprint through its own `getFootprint` (vtable `+0x94`), as `[x, y, z]`. Vanilla reads the result
/// through the pointer the call returns.
pub(crate) unsafe fn footprint_of(this: u32) -> [i32; 3] {
    let get_footprint: unsafe extern "thiscall" fn(u32, *mut [i32; 3], bool) -> *const [i32; 3] = unsafe { virtual_method(this, VTABLE_GET_FOOTPRINT) };
    let mut scratch = [0i32; 3];
    let result = unsafe { get_footprint(this, &mut scratch, false) };
    get_from_memory::<[i32; 3]>(result as u32)
}

/// The footprint at `type_offset` of the entity's type, turned a quarter when the rotation is not a multiple of four.
unsafe fn rotated_footprint(this: u32, type_offset: u32) -> [i32; 3] {
    let entity_type = unsafe { read(this + ENTITY_TYPE) };
    if entity_type == 0 {
        return [0; 3];
    }
    let [x, y, z] = get_from_memory::<[i32; 3]>(entity_type + type_offset);
    if read_i32(this + ROTATION) % 4 == 0 { [x, y, z] } else { [y, x, z] }
}

unsafe fn write_words<const N: usize>(address: u32, words: [i32; N]) {
    for (index, word) in words.into_iter().enumerate() {
        unsafe { write(address + index as u32 * 4, word) };
    }
}

/// `BFEntity::getTile` (`0x40f8ac`): the tile under the entity's position, or `0` outside the map.
pub(crate) unsafe fn get_tile(this: u32) -> u32 {
    let Some(map) = world_map() else { return 0 };
    tile_of_world(map, read_i32(this + POSITION), read_i32(this + POSITION + 4))
}

/// `BFEntity::getGridPos` (`0x41426f`): the tile coordinates and elevation level (sixteen units each, rounding down) of
/// the entity's position, or the no-position marker without a world.
pub(crate) unsafe fn get_grid_pos(this: u32, out: u32) -> u32 {
    let position = match world_map() {
        Some(_) => [world_to_tile(read_i32(this + POSITION)), world_to_tile(read_i32(this + POSITION + 4)), read_i32(this + POSITION + 8) >> 4],
        None => no_position(),
    };
    unsafe { write_words(out, position) };
    out
}

/// `BFEntity::getOrigin` (`0x40fe0b`): the world position of the footprint's near corner, half a footprint from the
/// entity's position on each axis; all zero for an entity with no footprint.
pub(crate) unsafe fn get_origin(this: u32, out: u32) -> u32 {
    let [width, depth, _] = unsafe { footprint_of(this) };
    let origin = if width == 0 || depth == 0 {
        [0; 3]
    } else {
        let [x, y, z] = get_from_memory::<[i32; 3]>(this + POSITION);
        [x.wrapping_sub(width.wrapping_mul(FOOTPRINT_UNIT) / 2), y.wrapping_sub(depth.wrapping_mul(FOOTPRINT_UNIT) / 2), z]
    };
    unsafe { write_words(out, origin) };
    out
}

/// `BFEntity::getTiles` (`0x44a3f6`): the tiles under the footprint, one for each of the footprint's units that is on
/// an even row and an even column, in column-major order, skipping any outside the map. `out` receives a
/// `vector<BFTile*>` of exactly that many pool-allocated words, or all zeros for none.
pub(crate) unsafe fn get_tiles(this: u32, out: u32) -> u32 {
    let mut tiles: Vec<u32> = Vec::new();
    if let Some(map) = world_map() {
        let [width, depth, _] = unsafe { footprint_of(this) };
        if width != 0 && depth != 0 {
            let mut origin = [0i32; 3];
            unsafe { get_origin(this, origin.as_mut_ptr() as u32) };
            for column in (0..width).step_by(2) {
                let x = origin[0].wrapping_add(column.wrapping_mul(FOOTPRINT_UNIT));
                for row in (0..depth).step_by(2) {
                    let y = origin[1].wrapping_add(row.wrapping_mul(FOOTPRINT_UNIT));
                    let tile = tile_of_world(map, x, y);
                    if tile != 0 {
                        tiles.push(tile);
                    }
                }
            }
        }
    }

    let (begin, end) = if tiles.is_empty() {
        (0, 0)
    } else {
        let bytes = tiles.len() as u32 * 4;
        let buffer = unsafe { POOLALLOC_ALLOCATE.original()(bytes) } as u32;
        for (index, tile) in tiles.iter().enumerate() {
            unsafe { write(buffer + index as u32 * 4, *tile) };
        }
        (buffer, buffer + bytes)
    };
    unsafe {
        write(out, begin);
        write(out + 4, end);
        write(out + 8, end);
    }
    out
}

/// `BFEntity::getShadowTile` (`0x433d31`): the tile under the point the entity's own `calcShadowWorldPosition` (vtable
/// `+0x114`) gives, or `0`.
pub(crate) unsafe fn get_shadow_tile(this: u32) -> u32 {
    let calc_shadow_world_position: unsafe extern "thiscall" fn(u32, *mut i32, *mut i32) = unsafe { virtual_method(this, VTABLE_CALC_SHADOW_WORLD_POSITION) };
    let (mut x, mut y) = (0i32, 0i32);
    unsafe { calc_shadow_world_position(this, &mut x, &mut y) };
    match world_map() {
        Some(map) => tile_of_world(map, x, y),
        None => 0,
    }
}

/// `BFEntity::getFootprint` (`0x40f916`): the type's footprint, turned when the rotation is not a multiple of four.
pub(crate) unsafe fn get_footprint(this: u32, out: u32) -> u32 {
    unsafe { write_words(out, rotated_footprint(this, TYPE_FOOTPRINT)) };
    out
}

/// `BFEntity::getPlacementFootprint` (`0x4272d4`): the type's placement footprint, turned like [`get_footprint`].
pub(crate) unsafe fn get_placement_footprint(this: u32, out: u32) -> u32 {
    unsafe { write_words(out, rotated_footprint(this, TYPE_PLACEMENT_FOOTPRINT)) };
    out
}

/// `BFEntity::getBlockingRect` (`0x42721a`): `{min_x, min_y, max_x, max_y}` of the footprint centred on the entity's
/// position; all zero for a transient type. An odd rotation squares the footprint to its larger side.
pub(crate) unsafe fn get_blocking_rect(this: u32, out: u32) -> u32 {
    let entity_type = unsafe { read(this + ENTITY_TYPE) };
    if entity_type != 0 && get_from_memory::<u8>(entity_type + TYPE_IS_TRANSIENT) != 0 {
        unsafe { write_words(out, [0; 4]) };
        return out;
    }
    let [x, y, _] = get_from_memory::<[i32; 3]>(this + POSITION);
    let [mut width, mut depth, _] = unsafe { footprint_of(this) };
    if read_i32(this + ROTATION) % 2 != 0 {
        width = width.max(depth);
        depth = width;
    }
    let half_width = width.wrapping_mul(FOOTPRINT_UNIT) / 2;
    let half_depth = depth.wrapping_mul(FOOTPRINT_UNIT) / 2;
    unsafe { write_words(out, [x.wrapping_sub(half_width), y.wrapping_sub(half_depth), x.wrapping_add(half_width), y.wrapping_add(half_depth)]) };
    out
}

/// `ZTPath::getBlockingRect` (`0x4fbbee`): paths block nothing.
pub(crate) unsafe fn get_blocking_rect_none(out: u32) -> u32 {
    unsafe { write_words(out, [0; 4]) };
    out
}

/// Whether any of the four fence slots (`+0x14..+0x24`) of `tile` is set.
fn has_fence(tile: u32) -> bool {
    (0..4).any(|slot| unsafe { read(tile + TILE_FENCES + slot * 4) } != 0)
}

/// `BFEntity::checkAvoidEdges` (`0x4149e6`): whether `tile`, or a tile within the type's avoid-edges radius less one,
/// has a fence on any edge.
pub(crate) unsafe fn check_avoid_edges(this: u32, tile: u32) -> bool {
    let entity_type = unsafe { read(this + ENTITY_TYPE) };
    if tile == 0 || entity_type == 0 {
        return false;
    }
    let radius = read_i32(entity_type + TYPE_AVOID_EDGES).wrapping_sub(1);
    if radius < 0 {
        return false;
    }
    if radius == 0 {
        return has_fence(tile);
    }
    let Some(map) = world_map() else { return false };
    let (tile_x, tile_y) = (read_i32(tile + TILE_X), read_i32(tile + TILE_Y));
    for x in tile_x.wrapping_sub(radius)..=tile_x.wrapping_add(radius) {
        for y in tile_y.wrapping_sub(radius)..=tile_y.wrapping_add(radius) {
            let neighbour = tile_at(map, x, y);
            if neighbour != 0 && has_fence(neighbour) {
                return true;
            }
        }
    }
    false
}

/// `BFEntity::isOnTile` (`0x4e16f1`): whether `tile` is the entity's own tile, or its centre lies within the entity's
/// blocking rectangle (bounds included).
pub(crate) unsafe fn is_on_tile(this: u32, tile: u32) -> bool {
    if tile == unsafe { get_tile(this) } {
        return true;
    }
    let Some(map) = world_map() else { return false };
    if tile == 0 {
        return false;
    }
    let get_blocking_rect: unsafe extern "thiscall" fn(u32, *mut [i32; 4]) -> *const [i32; 4] = unsafe { virtual_method(this, VTABLE_GET_BLOCKING_RECT) };
    let mut scratch = [0i32; 4];
    let result = unsafe { get_blocking_rect(this, &mut scratch) };
    let [min_x, min_y, max_x, max_y] = get_from_memory::<[i32; 4]>(result as u32);

    let centre = [FOOTPRINT_UNIT, FOOTPRINT_UNIT, 0];
    let mut world = [0i32; 3];
    unsafe { TILE_TO_WORLD.hooked()(map as *const u32, world.as_mut_ptr(), (tile + TILE_X) as *const i32, centre.as_ptr()) };
    !(world[0] < min_x || max_x < world[0] || world[1] < min_y || max_y < world[1])
}

/// The entity listed on the quadrant of `tile` that holds the in-tile offset `(x, y)`, or `0` for an offset outside the
/// tile.
fn quadrant_occupant(tile: u32, x: i32, y: i32) -> u32 {
    if tile == 0 || !(0..0x40).contains(&x) || !(0..0x40).contains(&y) {
        return 0;
    }
    let quadrant = (y >> 5) + (x >> 5) * 2;
    unsafe { read(tile + TILE_QUADRANTS + quadrant as u32 * 4) }
}

fn neighbour(map: u32, tile: u32, direction: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    unsafe { GET_NEIGHBOR_0.hooked()(map as *const u32, tile as *const u32, direction) }
}

/// `BFEntity::getInsidePos` (`0x42b875`): the tile position nearest `target` (a tile position) along the proper
/// directions from `target` to the entity's own tile at which the entity is listed on the quadrant its in-tile
/// offset falls in, or the no-position marker. The walk keeps its starting tile from one direction to the next, as
/// vanilla does.
pub(crate) unsafe fn get_inside_pos(this: u32, out: u32, target: u32) -> u32 {
    unsafe { inside_pos(this, out, target) };
    out
}

/// [`get_inside_pos`], also answering whether the walk met a tile outside the map, where vanilla dereferences null.
pub(crate) unsafe fn inside_pos(this: u32, out: u32, target: u32) -> bool {
    let mut left_map = false;
    let no_position = no_position();
    let Some(map) = world_map() else {
        unsafe { write_words(out, no_position) };
        return left_map;
    };
    let wanted = tile_at(map, read_i32(target), read_i32(target + 4));
    if wanted == 0 {
        unsafe { write_words(out, no_position) };
        return left_map;
    }

    let own_tile = unsafe { get_tile(this) };
    let in_tile_x = read_i32(this + POSITION) % 0x40;
    let in_tile_y = read_i32(this + POSITION + 4) % 0x40;
    let is_here = |tile: u32| quadrant_occupant(tile, in_tile_x, in_tile_y) == this;

    let distance = unsafe { DISTANCE_CARTESIAN.hooked()(map, 0, wanted as *const i32, own_tile as *const i32) };
    let mut directions = PoolVec::four_byte_elements();
    unsafe { GET_PROPER_DIRECTION.hooked()(directions.out_pointer() as *const c_void, wanted as i32, own_tile as i32) };
    let count = (directions.end().wrapping_sub(directions.begin()) as i32) >> 2;

    let mut found = 0u32;
    if count > 0 {
        let mut from = wanted;
        for index in 0..count as u32 {
            let direction = unsafe { read(directions.begin() + index * 4) };
            if direction == u32::MAX {
                found = from;
            } else {
                found = neighbour(map, from, direction);
                left_map |= found == 0;
                let mut step = 1;
                if distance > 0 {
                    loop {
                        let current = found;
                        if is_here(current) {
                            break;
                        }
                        found = neighbour(map, current, direction);
                        left_map |= found == 0;
                        step += 1;
                        from = current;
                        if step > distance {
                            break;
                        }
                    }
                }
            }
            if is_here(found) {
                break;
            }
        }
    }
    drop(directions);

    let position = if found != 0 { [read_i32(found + TILE_X), read_i32(found + TILE_Y), read_i32(target + 8)] } else { no_position };
    unsafe { write_words(out, position) };
    left_map
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_TILE)]
    unsafe extern "thiscall" fn get_tile_detour(this: *const u32) -> i32 {
        unsafe { get_tile(this as u32) as i32 }
    }

    #[detour(GET_GRID_POS)]
    unsafe extern "thiscall" fn get_grid_pos_detour(this: *const u32, out: *const i32) -> *const i32 {
        unsafe { get_grid_pos(this as u32, out as u32) as *const i32 }
    }

    #[detour(GET_ORIGIN)]
    unsafe extern "thiscall" fn get_origin_detour(this: *const u32, out: *const glam::IVec3) -> *const glam::IVec3 {
        unsafe { get_origin(this as u32, out as u32) as *const glam::IVec3 }
    }

    #[detour(GET_TILES)]
    unsafe extern "thiscall" fn get_tiles_detour(this: *const u32, out: *const u32) -> *const u32 {
        unsafe { get_tiles(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_SHADOW_TILE)]
    unsafe extern "thiscall" fn get_shadow_tile_detour(this: *const u32) -> i32 {
        unsafe { get_shadow_tile(this as u32) as i32 }
    }

    #[detour(GET_FOOTPRINT)]
    unsafe extern "thiscall" fn get_footprint_detour(this: *const u32, out: *const u32, _use_map_footprint: bool) -> *const u32 {
        unsafe { get_footprint(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_PLACEMENT_FOOTPRINT)]
    unsafe extern "thiscall" fn get_placement_footprint_detour(this: *const u32, out: *const u32) -> *const u32 {
        unsafe { get_placement_footprint(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_BLOCKING_RECT)]
    unsafe extern "thiscall" fn get_blocking_rect_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_blocking_rect(this as u32, out as u32) as *const u32 }
    }

    #[detour(ZTPATH_GET_BLOCKING_RECT)]
    unsafe extern "thiscall" fn ztpath_get_blocking_rect_detour(_this: *const u32, out: *const i32) -> *const u32 {
        unsafe { get_blocking_rect_none(out as u32) as *const u32 }
    }

    #[detour(CHECK_AVOID_EDGES)]
    unsafe extern "thiscall" fn check_avoid_edges_detour(this: *const u32, tile: *const u32) -> bool {
        unsafe { check_avoid_edges(this as u32, tile as u32) }
    }

    #[detour(IS_ON_TILE)]
    unsafe extern "thiscall" fn is_on_tile_detour(this: *const u32, tile: *const u32) -> bool {
        unsafe { is_on_tile(this as u32, tile as u32) }
    }

    #[detour(GET_INSIDE_POS)]
    unsafe extern "thiscall" fn get_inside_pos_detour(this: *const u32, out: *const u32, target: *const i32) -> *const u32 {
        unsafe { get_inside_pos(this as u32, out as u32, target as u32) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_tile(this: u32) -> u32 {
            unsafe { super::GET_TILE_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_grid_pos(this: u32, out: u32) {
            unsafe { super::GET_GRID_POS_DETOUR.call(this as *const u32, out as *const i32) };
        }
        pub(crate) fn get_origin(this: u32, out: u32) {
            unsafe { super::GET_ORIGIN_DETOUR.call(this as *const u32, out as *const glam::IVec3) };
        }
        pub(crate) fn get_tiles(this: u32, out: u32) {
            unsafe { super::GET_TILES_DETOUR.call(this as *const u32, out as *const u32) };
        }
        pub(crate) fn get_shadow_tile(this: u32) -> u32 {
            unsafe { super::GET_SHADOW_TILE_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_footprint(this: u32, out: u32) {
            unsafe { super::GET_FOOTPRINT_DETOUR.call(this as *const u32, out as *const u32, false) };
        }
        pub(crate) fn get_placement_footprint(this: u32, out: u32) {
            unsafe { super::GET_PLACEMENT_FOOTPRINT_DETOUR.call(this as *const u32, out as *const u32) };
        }
        pub(crate) fn get_blocking_rect(this: u32, out: u32) {
            unsafe { super::GET_BLOCKING_RECT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) };
        }
        pub(crate) fn ztpath_get_blocking_rect(this: u32, out: u32) {
            unsafe { super::ZTPATH_GET_BLOCKING_RECT_DETOUR.call(this as *const u32, out as *const i32) };
        }
        pub(crate) fn check_avoid_edges(this: u32, tile: u32) -> bool {
            unsafe { super::CHECK_AVOID_EDGES_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn is_on_tile(this: u32, tile: u32) -> bool {
            unsafe { super::IS_ON_TILE_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn get_inside_pos(this: u32, out: u32, target: u32) {
            unsafe { super::GET_INSIDE_POS_DETOUR.call(this as *const u32, out as *const u32, target as *const i32) };
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentity geometry detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
