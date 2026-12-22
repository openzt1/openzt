//! `BFTile`'s writers and the two screen-rectangle helpers its edge code uses.
//!
//! ## Tile layout written here
//! `+0x00` the unit list's sentinel, `+0x14..+0x24` one fence per even direction (N, E, S, W), `+0x24..+0x34` the
//! screen rectangle `[x0, y0, x1, y1]` the tile's edges cover, `+0x83` bit `0x40` set inside the zoo, `+0x85` bit
//! `0x1` set when the tile needs redrawing.
//!
//! ## Differences from vanilla
//! Vanilla faults on a null tile, a null fence or unit, or before the world exists; the port does nothing for those.

use openzt_detour::{
    generated::{
        bftile::{ADD_EDGE, ADD_UNIT, IS_IN_ZOO, REMOVE_EDGE, REMOVE_UNIT},
        standalone::{EXPAND_RECT, SCALE_RECT},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{geometry::world_manager, APP, APP_GUARD, APP_GUARD_INIT},
    util::{get_from_memory, save_to_memory},
    vanilla_list,
};

const TILE_FENCES: u32 = 0x14;
const TILE_SCREEN_RECT: u32 = 0x24;
const TILE_TERRAIN_FLAGS: u32 = 0x83;
const TILE_IN_ZOO_BIT: u8 = 0x40;
const TILE_DIRTY_FLAGS: u32 = 0x85;
/// `ZTApp`'s developer-mode byte.
const APP_DEV_MODE: u32 = 0x442;
/// The zoom level of the map embedded in the world manager.
const WORLD_MAP_ZOOM: u32 = 0x14;
/// The image an entity draws with, inside the entity.
const ENTITY_IMAGE: u32 = 0x74;
/// An image's frames are a `vector` of 12-byte elements, each starting with a pointer to the frame's rectangle.
const IMAGE_FRAMES_BEGIN: u32 = 0x0;
const IMAGE_FRAMES_END: u32 = 0x4;
const IMAGE_FRAME_SIZE: i32 = 0xc;
const IMAGE_OFFSET_X: u32 = 0x40;
const IMAGE_OFFSET_Y: u32 = 0x44;
const IMAGE_CURRENT_FRAME: u32 = 0x58;

/// `BFTile::snapToEdge` (`0x0049336d`). It answers its output pointer in `EAX`, which every vanilla caller reads and the
/// `void` `generated.rs` entry does not say.
pub(crate) const SNAP_TO_EDGE_WITH_RESULT: FunctionDef<unsafe extern "cdecl" fn(*mut i32, u32) -> *mut i32> = FunctionDef::new(0x0049_336d);

/// `BFTile::isInZoo` (`0x0040fb8d`): the tile's in-zoo bit, or developer mode when `allow_dev_mode` is set.
pub(crate) fn is_in_zoo(tile: u32, allow_dev_mode: bool) -> bool {
    if tile == 0 {
        return false;
    }
    if get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_IN_ZOO_BIT != 0 {
        return true;
    }
    if !allow_dev_mode {
        return false;
    }
    if get_from_memory::<u32>(APP_GUARD) == 0 {
        save_to_memory(APP_GUARD, APP_GUARD_INIT);
    }
    get_from_memory::<u8>(APP + APP_DEV_MODE) != 0
}

/// The fence slot of an even `direction`, computed as vanilla does (no range check), or `None` for an odd one.
fn fence_slot(tile: u32, direction: i32) -> Option<u32> {
    (direction % 2 == 0).then(|| tile.wrapping_add(TILE_FENCES).wrapping_add(((direction / 2) as u32).wrapping_mul(4)))
}

fn mark_dirty(tile: u32) {
    save_to_memory(tile + TILE_DIRTY_FLAGS, get_from_memory::<u8>(tile + TILE_DIRTY_FLAGS) | 1);
}

/// `BFTile::removeEdge` (`0x004f165b`): empties the fence slot of `direction`. False when the direction is odd or the
/// slot already empty.
pub(crate) fn remove_edge(tile: u32, direction: i32) -> bool {
    let Some(slot) = fence_slot(tile, direction).filter(|_| tile != 0) else {
        return false;
    };
    if get_from_memory::<u32>(slot) == 0 {
        return false;
    }
    save_to_memory(slot, 0u32);
    mark_dirty(tile);
    true
}

/// `BFTile::addEdge` (`0x0044cd6d`): puts `fence` in the slot of `direction` and grows the tile's screen rectangle to
/// cover the fence's image. False when the direction is odd or the slot taken.
pub(crate) fn add_edge(tile: u32, fence: u32, direction: i32) -> bool {
    let Some(slot) = fence_slot(tile, direction).filter(|_| tile != 0) else {
        return false;
    };
    if get_from_memory::<u32>(slot) != 0 {
        return false;
    }
    save_to_memory(slot, fence);
    if fence != 0 {
        cover_image(tile, fence);
    }
    mark_dirty(tile);
    true
}

/// Grows the tile's screen rectangle to cover `entity`'s image.
fn cover_image(tile: u32, entity: u32) {
    let world = world_manager();
    if world != 0 {
        expand_rect(tile + TILE_SCREEN_RECT, entity + ENTITY_IMAGE, get_from_memory(world + WORLD_MAP_ZOOM));
    }
}

/// `BFTile::addUnit` (`0x00410b0f`): appends `unit` to the tile's unit list and grows the tile's screen rectangle to
/// cover its image. False, doing nothing, for a null tile or unit.
pub(crate) fn add_unit(tile: u32, unit: u32) -> bool {
    if tile == 0 || unit == 0 {
        return false;
    }
    vanilla_list::push_back(get_from_memory(tile), unit);
    cover_image(tile, unit);
    mark_dirty(tile);
    true
}

/// `BFTile::removeUnit` (`0x004121ed`): takes every entry for `unit` out of the tile's unit list.
pub(crate) fn remove_unit(tile: u32, unit: u32) {
    if tile == 0 || unit == 0 {
        return;
    }
    vanilla_list::remove_matching(get_from_memory(tile), unit);
    mark_dirty(tile);
}

/// `BFTile::snapToEdge`: the in-tile position of the middle of the edge (or the corner) `direction` points at; the middle
/// of the tile for a direction outside `0..=7`.
pub(crate) fn snap_to_edge(direction: u32) -> [i32; 3] {
    let (x, y) = match direction {
        0 => (0x20, 0),
        1 => (0x3f, 0),
        2 => (0x3f, 0x20),
        3 => (0x3f, 0x3f),
        4 => (0x20, 0x3f),
        5 => (0, 0x3f),
        6 => (0, 0x20),
        7 => (0, 0),
        _ => (0x20, 0x20),
    };
    [x, y, 0]
}

/// A screen coordinate at map zoom level `zoom`: multiplied above `1`, divided by `-zoom` below `-1`.
pub(crate) fn zoomed(value: i32, zoom: i32) -> i32 {
    if zoom < -1 {
        value.wrapping_div(zoom).wrapping_neg()
    } else if zoom > 1 {
        value.wrapping_mul(zoom)
    } else {
        value
    }
}

/// `scaleRect` (`0x0040f33d`): `rect` (`[x0, y0, x1, y1]`) zoomed, then moved by `(dx, dy)`.
pub(crate) fn scale_rect(rect: [i32; 4], dx: i32, dy: i32, zoom: i32) -> [i32; 4] {
    let [x0, y0, x1, y1] = rect.map(|value| zoomed(value, zoom));
    [x0.wrapping_add(dx), y0.wrapping_add(dy), x1.wrapping_add(dx), y1.wrapping_add(dy)]
}

/// `expandRect` (`0x0040f38d`): grows the rectangle at `rect` to cover the current frame of the image at `image`, scaled
/// to `zoom`. Nothing changes when the image has no such frame.
pub(crate) fn expand_rect(rect: u32, image: u32, zoom: i32) {
    let begin: u32 = get_from_memory(image + IMAGE_FRAMES_BEGIN);
    let end: u32 = get_from_memory(image + IMAGE_FRAMES_END);
    let count = (end.wrapping_sub(begin) as i32 / IMAGE_FRAME_SIZE) as u32;
    let index: u32 = get_from_memory(image + IMAGE_CURRENT_FRAME);
    if index >= count {
        return;
    }
    let frame: u32 = get_from_memory(begin + index * IMAGE_FRAME_SIZE as u32);
    if frame == 0 {
        return;
    }
    let frame: [i32; 4] = get_from_memory(frame);
    let [x0, y0, x1, y1] = scale_rect(frame, get_from_memory(image + IMAGE_OFFSET_X), get_from_memory(image + IMAGE_OFFSET_Y), zoom);
    let [left, top, right, bottom]: [i32; 4] = get_from_memory(rect);
    save_to_memory(rect + 4, top.min(y0));
    save_to_memory(rect + 0xc, bottom.max(y1));
    save_to_memory(rect, left.min(x0));
    save_to_memory(rect + 8, right.max(x1));
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(IS_IN_ZOO)]
    unsafe extern "thiscall" fn is_in_zoo_detour(this: *const u32, allow_dev_mode: i8) -> u32 {
        u32::from(is_in_zoo(this as u32, allow_dev_mode != 0))
    }

    #[detour(REMOVE_EDGE)]
    unsafe extern "thiscall" fn remove_edge_detour(this: *const u32, direction: *const u32) -> u32 {
        u32::from(remove_edge(this as u32, direction as i32))
    }

    #[detour(ADD_EDGE)]
    unsafe extern "thiscall" fn add_edge_detour(this: *const u32, fence: *const u32, direction: u32) -> u32 {
        u32::from(add_edge(this as u32, fence as u32, direction as i32))
    }

    #[detour(ADD_UNIT)]
    unsafe extern "thiscall" fn add_unit_detour(this: *const u32, unit: *const u32) -> bool {
        add_unit(this as u32, unit as u32)
    }

    #[detour(REMOVE_UNIT)]
    unsafe extern "thiscall" fn remove_unit_detour(this: *const u32, unit: *const i32) {
        remove_unit(this as u32, unit as u32);
    }

    #[detour(SNAP_TO_EDGE_WITH_RESULT)]
    unsafe extern "cdecl" fn snap_to_edge_detour(out: *mut i32, direction: u32) -> *mut i32 {
        save_to_memory(out as u32, snap_to_edge(direction));
        out
    }

    #[detour(SCALE_RECT)]
    unsafe extern "cdecl" fn scale_rect_detour(out: *const i32, x0: i32, y0: i32, x1: i32, y1: i32, dx: i32, dy: i32, zoom: i32) -> *const i32 {
        save_to_memory(out as u32, scale_rect([x0, y0, x1, y1], dx, dy, zoom));
        out
    }

    #[detour(EXPAND_RECT)]
    unsafe extern "cdecl" fn expand_rect_detour(rect: *const u32, image: *const u32, zoom: i32) {
        expand_rect(rect as u32, image as u32, zoom);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bftile detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_scales_outside_minus_one_to_one() {
        assert_eq!([-1, 0, 1].map(|zoom| zoomed(10, zoom)), [10, 10, 10]);
        assert_eq!(zoomed(10, 3), 30);
        assert_eq!(zoomed(10, -3), 3);
        assert_eq!(zoomed(-10, -3), -3);
    }

    #[test]
    fn snap_to_edge_covers_corners_edges_and_centre() {
        assert_eq!(snap_to_edge(0), [0x20, 0, 0]);
        assert_eq!(snap_to_edge(3), [0x3f, 0x3f, 0]);
        assert_eq!(snap_to_edge(7), [0, 0, 0]);
        assert_eq!(snap_to_edge(8), [0x20, 0x20, 0]);
        assert_eq!(snap_to_edge(u32::MAX), [0x20, 0x20, 0]);
    }
}
