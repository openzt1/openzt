//! `ZTVisibilityTesting::testLOS`: whether one point of the zoo can see another past the terrain, the scenery that
//! blocks sight and the fences.
//!
//! A point is `[x, y, z]` with `x` and `y` in half tiles (a tile has four quarter cells) and `z` in half elevation
//! units. The line between two points is walked one half step at a time along its longest axis.

use openzt_detour::generated::ztvisibilitytesting::TEST_LOS;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        geometry::{get_tile, world_map},
        ENTITY_TYPE,
    },
    bfmap::{corner_elevation, get_tile_at},
    type_setters::is_cast_class,
    util::{get_from_memory, ref_from_memory},
    zthabitat::tank_exhibit::ZTTankExhibit,
    ztkeeper::call_slot_0,
    ztscenery::habitat_at,
};

const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const TILE_HEIGHT: u32 = 0x3c;
/// The entities on a tile's quarter cells, then the fences on its edges.
const TILE_QUARTERS: u32 = 0x4;
const TILE_FENCES: u32 = 0x14;

const FENCE_TAG_RVA: u32 = 0x0023_8660;
const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const TANK_WALL_TAG_RVA: u32 = 0x0023_8720;

const TYPE_HEIGHT: u32 = 0x64;
/// `ZTSceneryType`: scenery of this type blocks sight up to its height.
const TYPE_BLOCKS_SIGHT: u32 = 0x13b;
/// `ZTFenceType`'s see-through flag.
const TYPE_SEE_THROUGH: u32 = 0x194;
/// A tank wall's own height, used in place of its type's when not `0`.
const TANK_WALL_HEIGHT: u32 = 0x454;
const HABITAT_SLOT_IS_TANK: u32 = 0x20;

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn int(address: u32) -> i32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

/// The tank exhibit on `tile`, or `0` (`ZTHabitatMgr::getTank`).
fn tank_at(tile: u32) -> u32 {
    let habitat = habitat_at(tile);
    if habitat != 0 && call_slot_0(habitat, HABITAT_SLOT_IS_TANK) & 0xff != 0 {
        habitat
    } else {
        0
    }
}

/// `checkEdgeVisibilityBlocker` (`0x004f2fa0`): whether the fence on `tile`'s edge in `direction` stands more than one
/// height unit above `base`. A see-through fence blocks only as the wall of a tank with extremely murky water.
fn edge_blocks_view(tile: u32, direction: i32, base_height: i32) -> bool {
    if tile == 0 || direction == -1 {
        return false;
    }
    let fence = word(tile.wrapping_add(TILE_FENCES).wrapping_add(((direction / 2) * 4) as u32));
    if fence == 0 {
        return false;
    }
    let fence_type = word(fence + ENTITY_TYPE);
    if fence_type == 0 || !is_cast_class(fence_type, FENCE_TAG_RVA) {
        return false;
    }
    let tank_wall = || is_cast_class(fence_type, TANK_WALL_TAG_RVA);
    if byte(fence_type + TYPE_SEE_THROUGH) != 0 {
        if !tank_wall() {
            return false;
        }
        let tank = tank_at(unsafe { get_tile(fence) });
        if tank == 0 || !unsafe { ref_from_memory::<ZTTankExhibit>(tank as *const u32) }.is_extremely_murky_water() {
            return false;
        }
    }
    let rise = int(tile + TILE_HEIGHT).wrapping_sub(base_height);
    let height = match tank_wall() {
        true if int(fence + TANK_WALL_HEIGHT) != 0 => int(fence + TANK_WALL_HEIGHT),
        _ => int(fence_type + TYPE_HEIGHT),
    };
    height.wrapping_add(rise) > 1
}

/// `checkFenceVisibility` (`0x004f2fcf`): whether fences stand in the way between the adjacent tiles `tile` and
/// `previous`. Across a corner a fence has to block on both sides of it.
fn fences_block_view(map: u32, tile: u32, previous: u32, base_height: i32) -> bool {
    let (x, y) = (int(tile + TILE_X), int(tile + TILE_Y));
    let (previous_x, previous_y) = (int(previous + TILE_X), int(previous + TILE_Y));
    let blocks = |tile: u32, direction: i32| edge_blocks_view(tile, direction, base_height);

    if x == previous_x || y == previous_y {
        let direction = match (previous_x.cmp(&x), y <= previous_y) {
            (std::cmp::Ordering::Equal, true) => 0,
            (std::cmp::Ordering::Equal, false) => 4,
            (std::cmp::Ordering::Less, _) => 2,
            (std::cmp::Ordering::Greater, _) => 6,
        };
        return blocks(tile, (direction + 4) & 7) || blocks(previous, direction);
    }

    // The two tiles beside the corner, then the edges to test on each side of it.
    let (side_x, row_y, own, side, previous_edges, row) = match (previous_x < x, y <= previous_y) {
        (true, true) => (x - 1, y + 1, [6, 4], [2, 4], [0, 2], [6, 0]),
        (false, true) => (x + 1, y + 1, [2, 4], [6, 4], [0, 6], [2, 0]),
        (true, false) => (x - 1, y - 1, [6, 0], [2, 0], [4, 2], [6, 4]),
        (false, false) => (x + 1, y - 1, [2, 0], [6, 0], [4, 6], [2, 4]),
    };
    let side_tile = get_tile_at(map, side_x, y);
    let row_tile = get_tile_at(map, x, row_y);
    (blocks(tile, own[0]) || blocks(side_tile, side[0]) || blocks(side_tile, side[1]) || blocks(previous, previous_edges[0]))
        && (blocks(previous, previous_edges[1]) || blocks(row_tile, row[0]) || blocks(row_tile, row[1]) || blocks(tile, own[1]))
}

/// Whether the scenery on the quarter cell `(x, y)` of `tile` reaches above `z`.
fn scenery_blocks_view(tile: u32, x: i32, y: i32, z: i32) -> bool {
    let (odd_x, odd_y) = (x & 1, y & 1);
    let entity = word(tile + TILE_QUARTERS + (odd_y + odd_x * 2) as u32 * 4);
    if entity == 0 {
        return false;
    }
    let entity_type = word(entity + ENTITY_TYPE);
    if entity_type == 0 || !is_cast_class(entity_type, SCENERY_TAG_RVA) || byte(entity_type + TYPE_BLOCKS_SIGHT) == 0 {
        return false;
    }
    let corner = match (odd_x, odd_y) {
        (0, 0) => 7,
        (0, _) => 1,
        (_, 0) => 5,
        _ => 3,
    };
    z < corner_elevation(tile, corner).wrapping_add(int(entity_type + TYPE_HEIGHT))
}

/// `ZTVisibilityTesting::testLOS` (`0x004f2d44`): whether `to` is visible from `from`.
///
/// `false` without a world or for a line that leaves the map, where vanilla faults.
pub fn test_los(from: [i32; 3], to: [i32; 3]) -> bool {
    let Some(map) = world_map() else { return false };
    let start = get_tile_at(map, from[0] >> 1, from[1] >> 1);
    if start == 0 {
        return false;
    }
    let base_height = int(start + TILE_HEIGHT);

    let delta: [i32; 3] = std::array::from_fn(|axis| to[axis].wrapping_sub(from[axis]));
    let step = delta.map(i32::signum);
    let span = delta.map(|distance| distance.wrapping_abs().wrapping_mul(2));
    let major = if span[0] >= span[1].max(span[2]) {
        0
    } else if span[1] >= span[0].max(span[2]) {
        1
    } else {
        2
    };
    let minors = match major {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    };
    // A steep line reads the tile half a step ahead towards the target.
    let bias: [i32; 2] = std::array::from_fn(|axis| i32::from(major == 2 && from[axis] < to[axis]));

    let mut position = from;
    let mut error = span.map(|minor| minor.wrapping_sub(span[major] >> 1));
    let mut previous = 0;
    loop {
        let [x, y, z] = position;
        let tile = get_tile_at(map, x.wrapping_add(bias[0]) >> 1, y.wrapping_add(bias[1]) >> 1);
        if tile == 0 || z < int(tile + TILE_HEIGHT).wrapping_mul(2) || scenery_blocks_view(tile, x, y, z) {
            return false;
        }
        if previous != 0 && previous != tile && fences_block_view(map, tile, previous, base_height) {
            return false;
        }
        if position[major] == to[major] {
            return true;
        }
        previous = tile;
        for axis in minors {
            if error[axis] >= 0 {
                position[axis] = position[axis].wrapping_add(step[axis]);
                error[axis] = error[axis].wrapping_sub(span[major]);
            }
        }
        position[major] = position[major].wrapping_add(step[major]);
        for axis in minors {
            error[axis] = error[axis].wrapping_add(span[axis]);
        }
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(TEST_LOS)]
    unsafe extern "cdecl" fn test_los_detour(x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) -> u32 {
        u32::from(test_los([x0, y0, z0], [x1, y1, z1]))
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztvisibility detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
