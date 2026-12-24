//! Elevation editing: `BFMap::adjustCell` and everything it reaches (raising and lowering tiles, moving corners and
//! carrying neighbours along, the edge flags between tiles), restoring and committing the terrain records, and
//! `BFTile::calculateShape`, which rebuilds a changed tile's image and screen rectangle.
//!
//! ## Tile fields
//! `+0x00` unit list, `+0x04..+0x14` occupants, `+0x14..+0x24` fences, `+0x24..+0x34` screen rectangle, `+0x34` grid
//! position, `+0x3c` height (the elevation of corner `7`), `+0x40` virtual position, `+0x50` terrain image with its
//! rectangle at `+0x6c`, `+0x80` terrain type, `+0x81` two-bit slope step per corner, `+0x82` two-bit edge flag per
//! cardinal direction, `+0x84` moved corners (bit per corner `1`, `3`, `5`, `7`), `+0x85` flags (`0x1` redraw, `0x2`
//! terrain changed, `0x20` tank), `+0x87` paintable, `+0x88` the tile list of the habitat owning the tile.
//!
//! Corners are numbered `1` (north east), `3` (south east), `5` (south west) and `7` (north west).
//!
//! ## Differences from vanilla
//! Vanilla faults on a tile without a terrain info when restoring its paint, on a saved path whose entity cannot be
//! made, and on a tank tile without a habitat; the port skips that step.

use std::collections::BTreeSet;

use openzt_detour::generated::{
    bfmap::{
        ADJUST_BOTTOM_NEIGHBORS, ADJUST_CELL, ADJUST_CELL_HEIGHT, ADJUST_LEFT_NEIGHBORS, ADJUST_RIGHT_NEIGHBORS, ADJUST_TOP_NEIGHBORS, CAN_PAINT, COPY_FULL_TO_SINGLE_TILE_TERRAIN,
        GET_CHANGED_ELEVATIONS, RESTORE_TERRAIN, TILE_TO_WORLD,
    },
    bftile::{ADJUST_CORNER, CALCULATE_SHAPE, LOWER, RAISE, SET_CORNER_ELEVATION, SET_TERRAIN_TYPE},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{
    base, clear_tile_terrain, get_neighbor, save_tile_terrain, tile_in_selection, tile_xy, update_terrain_cost, world_to_virtual, MAP_HEIGHT, MAP_PENDING_TERRAIN, MAP_ROTATION,
    MAP_SAVED_TERRAIN, MAP_SELECTION_BOTTOM, MAP_SELECTION_LEFT, MAP_SELECTION_RIGHT, MAP_SELECTION_TOP, MAP_TERRAIN_COST, MAP_TILES, MAP_WIDTH, MAP_ZOOM, TERRAIN_MGR_RVA,
    TERRAIN_TYPES_BEGIN, TERRAIN_TYPES_END, TERRAIN_TYPE_SIZE, TILE_FLAGS, TILE_HEIGHT, TILE_SIZE, TILE_TERRAIN_CHANGED_BIT, TILE_TERRAIN_NODE_SIZE, TILE_X,
};
use crate::{
    bfentity::{
        geometry::{footprint_of, footprint_tiles, tile_at, world_manager},
        orientation::set_world_pos,
    },
    bfmap::corner_elevation,
    bftile,
    globals::globals,
    leaf_queries::set_needs_order_recalculate,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_list::{self, WORD_NODE_SIZE},
    vanilla_rbtree::{rb_increment, rb_map_copy_tree, rb_tree_clear},
    ztmapview::BFTile,
};

const TILE_OCCUPANTS: u32 = 0x04;
/// The four occupant slots and the four fences that follow them.
const TILE_ENTITY_SLOTS: u32 = 8;
const TILE_LAST_OCCUPANT: u32 = 0x10;
const TILE_SCREEN_RECT: u32 = 0x24;
const TILE_VIRTUAL_POSITION: u32 = 0x40;
const TILE_TERRAIN_IMAGE: u32 = 0x50;
const TILE_IMAGE_RECT: u32 = 0x6c;
const TILE_SLOPE: u32 = 0x81;
const TILE_EDGE_FLAGS: u32 = 0x82;
const TILE_TERRAIN_FLAGS: u32 = 0x83;
const TILE_WATER_BITS: u8 = 0x3;
const TILE_PATH_BIT: u8 = 0x8;
const TILE_CORNER_FLAGS: u32 = 0x84;
const TILE_REDRAW_BIT: u8 = 0x1;
const TILE_TANK_BIT: u8 = 0x20;
const TILE_PAINTABLE: u32 = 0x87;
const TILE_OWNER_LIST: u32 = 0x88;

const ENTITY_IMAGE: u32 = 0x74;
/// `ZTTankExhibit`'s water height.
const HABITAT_TANK_HEIGHT: u32 = 0x184;

/// Vtable slots: the habitat's "is a tank", the terrain manager's tile image update, the saved path type's entity
/// factory and the world manager's `addEntity`.
const SLOT_IS_TANK: u32 = 0x20;
const SLOT_UPDATE_TILE_IMAGE: u32 = 0x10;
const SLOT_NEW_ENTITY: u32 = 0x24;
const SLOT_ADD_ENTITY: u32 = 0x18;

/// Per view rotation: which corner of a tile is drawn from, and the screen offset of the tile's image.
const ROTATION_CORNER_RVA: u32 = 0x0023_4ebc;
const ROTATION_OFFSET_X_RVA: u32 = 0x0023_4ecc;
const ROTATION_OFFSET_Y_RVA: u32 = 0x0023_4edc;

/// The middle of a tile, as `tileToWorld` takes it.
const TILE_CENTRE: [i32; 3] = [0x20, 0x20, 0];

/// `ETerraformMode`: move every tile below (above) the level one step towards it, or take it all the way there, or
/// move each tile one step towards the level whichever side it is on.
const MODE_LOWER_STEP: u32 = 0;
const MODE_RAISE_STEP: u32 = 1;
const MODE_LOWER_TO: u32 = 2;
const MODE_RAISE_TO: u32 = 3;
const MODE_SET_LEVEL: u32 = 4;
/// The lowest and highest level the map can be edited to.
const MAX_LEVEL: i32 = 12;

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

fn set_bits(address: u32, bits: u8) {
    save_to_memory(address, byte(address) | bits);
}

fn height(tile: u32) -> i32 {
    get_from_memory(tile + TILE_HEIGHT)
}

/// The corner elevations in the order of their `+0x84` bits: corners `1`, `3`, `5` and `7`.
fn corners(tile: u32) -> [i32; 4] {
    [1, 3, 5, 7].map(|corner| corner_elevation(tile, corner))
}

/// `makeShapeIdx` (`0x0045e493`): the slope byte of a tile whose corners `1`, `3`, `5` and `7` are at these heights,
/// two bits of rise above the lowest one each. A rise above `3` spills into its neighbours' bits, as in vanilla.
fn shape_of([first, second, third, fourth]: [i32; 4]) -> u8 {
    let lowest = first.min(second).min(third).min(fourth);
    let rise = |corner: i32| corner.wrapping_sub(lowest);
    (((rise(first).wrapping_mul(4) | rise(second)).wrapping_shl(2) | rise(third)).wrapping_shl(2) | rise(fourth)) as u8
}

/// `BFTile::raise` (`0x0045e416`) and `BFTile::lower` (`0x0045e70f`). A tile that may change shape moves the corners
/// one step short of `level` (all corners not at it, when `whole`) there and takes the matching slope. One that may not
/// moves as a whole, one step or (`whole`) to `level`, if its highest (lowest) corner is short of it.
fn change_level(tile: u32, level: i32, whole: bool, up: bool) {
    if tile == 0 || !bftile::can_change_elevation(tile) {
        return;
    }
    let mut shape = byte(tile + TILE_SLOPE);
    let old_height = corner_elevation(tile, 7);
    if !bftile::can_change_shape(tile) {
        let short = if up { bftile::max_elevation(tile) < level } else { bftile::min_elevation(tile) > level };
        if short {
            let height = if whole { level } else { old_height.wrapping_add(if up { 1 } else { -1 }) };
            set_bits(tile + TILE_CORNER_FLAGS, 0xf);
            save_to_memory(tile + TILE_HEIGHT, height);
        }
    } else {
        let mut heights = corners(tile);
        let mut height_moved = false;
        for (index, corner) in heights.iter_mut().enumerate() {
            let step = if up { level.wrapping_sub(*corner) } else { corner.wrapping_sub(level) };
            if if whole { *corner != level } else { step == 1 } {
                *corner = level;
                set_bits(tile + TILE_CORNER_FLAGS, 1 << index);
                height_moved |= index == 3;
            }
        }
        shape = shape_of(heights);
        if height_moved {
            save_to_memory(tile + TILE_HEIGHT, heights[3]);
        }
    }
    save_to_memory(tile + TILE_SLOPE, shape);
    set_bits(tile + TILE_FLAGS, TILE_TERRAIN_CHANGED_BIT);
}

pub(crate) fn raise(tile: u32, level: i32, whole: bool) {
    change_level(tile, level, whole, true);
}

pub(crate) fn lower(tile: u32, level: i32, whole: bool) {
    change_level(tile, level, whole, false);
}

/// `BFTile::setCornerElevation` (`0x00482485`): moves corner `1`, `3`, `5` or `7` to `level`, dragging along each corner
/// that would end up too far from it (more than `1` for the two beside it, `2` for the one opposite; every corner on a
/// tile that may not change shape), then has the neighbours on the sides of the moved corners follow. False for another
/// corner or one already there.
pub(crate) fn set_corner_elevation(tile: u32, corner: i32, level: i32, map: u32, mode: u32) -> bool {
    let index = match corner {
        1 => 0,
        3 => 1,
        5 => 2,
        7 => 3,
        _ => return false,
    };
    if tile == 0 {
        return false;
    }
    let mut heights = corners(tile);
    let difference = level.wrapping_sub(heights[index]);
    if difference == 0 {
        return false;
    }
    let free = bftile::can_change_shape(tile);
    let moved: [bool; 4] = std::array::from_fn(|other| {
        let slack = if (other + 2) % 4 == index { 2 } else { 1 };
        !free || other == index || level.wrapping_sub(heights[other]).wrapping_abs() > slack
    });
    for other in 0..4 {
        if moved[other] {
            heights[other] = heights[other].wrapping_add(difference);
            set_bits(tile + TILE_CORNER_FLAGS, 1 << other);
        }
    }
    let shape = shape_of(heights);
    if moved[3] {
        save_to_memory(tile + TILE_HEIGHT, heights[3]);
    }
    save_to_memory(tile + TILE_SLOPE, shape);
    if moved[0] {
        adjust_side(map, tile, heights[0], mode, &TOP);
    }
    if moved[1] {
        adjust_side(map, tile, heights[1], mode, &RIGHT);
    }
    if moved[2] {
        adjust_side(map, tile, heights[2], mode, &BOTTOM);
    }
    if moved[3] {
        adjust_side(map, tile, heights[3], mode, &LEFT);
    }
    true
}

/// `BFTile::adjustCorner` (`0x0048235a`): [`set_corner_elevation`] for a neighbour of an edited tile, only when `mode`
/// steps the corner one level towards `level`. A water tile follows only for a building larger than `2` by `2` in its
/// last slot. The tile is flagged as changed either way.
pub(crate) fn adjust_corner(tile: u32, corner: i32, level: i32, map: u32, mode: u32) -> bool {
    if tile == 0 {
        return false;
    }
    let building: u32 = get_from_memory(tile + TILE_LAST_OCCUPANT);
    let [width, depth, _] = if building == 0 { [0; 3] } else { unsafe { footprint_of(building) } };
    let mut changed = false;
    if bftile::can_change_elevation(tile) && (byte(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS == 0 || width > 2 || depth > 2) {
        let difference = corner_elevation(tile, corner).wrapping_sub(level);
        let steps = match mode {
            MODE_RAISE_STEP => difference == -1,
            MODE_LOWER_STEP => difference == 1,
            _ => false,
        };
        if steps {
            changed = set_corner_elevation(tile, corner, level, map, mode);
        }
    }
    set_bits(tile + TILE_FLAGS, TILE_TERRAIN_CHANGED_BIT);
    changed
}

/// The three neighbours that share a corner of a tile's, as `(direction, the neighbour's corner)`.
pub(crate) type Side = [(u32, i32); 3];
pub(crate) const TOP: Side = [(0, 3), (1, 5), (2, 7)];
pub(crate) const RIGHT: Side = [(4, 1), (3, 7), (2, 5)];
pub(crate) const BOTTOM: Side = [(6, 3), (5, 1), (4, 7)];
pub(crate) const LEFT: Side = [(7, 3), (0, 5), (6, 1)];

/// `BFMap::adjustLeftNeighbors` (`0x00481fa1`) and its top (`0x00482050`), bottom (`0x004820ff`) and right
/// (`0x004822ab`) counterparts: records each neighbour on that side outside the selection and moves its shared corner
/// towards `level`.
pub(crate) fn adjust_side(map: u32, tile: u32, level: i32, mode: u32, side: &Side) {
    for &(direction, corner) in side {
        let neighbor = get_neighbor(map, tile, direction);
        if neighbor != 0 && !tile_in_selection(map, neighbor) {
            save_tile_terrain(map, neighbor);
            adjust_corner(neighbor, corner, level, map, mode);
        }
    }
}

/// `BFMap::adjustNeighbors` (`0x004821ae`): carries the moved corners of the tile at `(x, y)` over to its neighbours.
fn adjust_neighbors(map: u32, x: i32, y: i32, mode: u32) {
    let tile = tile_at(map, x, y);
    if tile == 0 {
        return;
    }
    set_bits(tile + TILE_FLAGS, TILE_TERRAIN_CHANGED_BIT);
    let moved = |bit: u8| byte(tile + TILE_CORNER_FLAGS) & bit != 0;
    if moved(8) {
        adjust_side(map, tile, height(tile), mode, &LEFT);
    }
    if moved(1) {
        adjust_side(map, tile, corner_elevation(tile, 1), mode, &TOP);
    }
    if moved(4) {
        adjust_side(map, tile, corner_elevation(tile, 5), mode, &BOTTOM);
    }
    if moved(2) {
        adjust_side(map, tile, corner_elevation(tile, 3), mode, &RIGHT);
    }
}

/// `BFTile::setEdgeFlag(direction, value, map)` (`0x004f16a3`): sets the two bits of `+0x82` for `direction`, recording
/// the tile in `map` (unless it is `0`) before a change.
fn set_edge_flag(tile: u32, direction: u32, value: u8, map: u32) {
    let current = byte(tile + TILE_EDGE_FLAGS);
    let shift = direction & 31;
    let flags = (current & !((3u32 << shift) as u8)) | (u32::from(value) << shift) as u8;
    if flags == current {
        return;
    }
    if map != 0 {
        save_tile_terrain(map, tile);
    }
    save_to_memory(tile + TILE_EDGE_FLAGS, flags);
    set_bits(tile + TILE_FLAGS, TILE_TERRAIN_CHANGED_BIT);
}

/// `BFTile::setEdgeFlag(neighbor, direction, _, map)` (`0x0045e1c2`): flags the shared edge of two tiles on both sides.
/// `0` for a flat shared edge, `1` for a sloped one, and otherwise `3` on the higher side and `2` on the lower one.
fn set_shared_edge_flags(tile: u32, neighbor: u32, direction: u32, map: u32) {
    let (mut own, mut other) = (0, 0);
    // The corners at the two ends of the edge, on this tile and on the neighbour.
    let ends = match direction {
        0 => Some(([7, 1], [5, 3])),
        2 => Some(([1, 3], [7, 5])),
        4 => Some(([5, 3], [7, 1])),
        6 => Some(([7, 5], [1, 3])),
        _ => None,
    };
    if let (true, Some(([from, to], [other_from, other_to]))) = (neighbor != 0, ends) {
        let (start, other_start) = (corner_elevation(tile, from), corner_elevation(neighbor, other_from));
        let slope = corner_elevation(tile, to).wrapping_sub(start);
        let other_slope = corner_elevation(neighbor, other_to).wrapping_sub(other_start);
        (own, other) = match other_start.cmp(&start) {
            std::cmp::Ordering::Greater => (2, 3),
            std::cmp::Ordering::Less => (3, 2),
            std::cmp::Ordering::Equal if slope != other_slope => (3, 2),
            std::cmp::Ordering::Equal => (u8::from(slope != 0), u8::from(slope != 0)),
        };
    }
    if neighbor != 0 {
        set_edge_flag(neighbor, direction.wrapping_sub(4) & 7, other, map);
    }
    set_edge_flag(tile, direction, own, map);
}

/// `BFMap::adjustCellHeight` (`0x0045e04e`): records the tile at `(x, y)` and raises or lowers it as `mode` says,
/// unless it is already on the far side of `level`.
pub(crate) fn adjust_cell_height(map: u32, x: i32, y: i32, level: i32, mode: u32) {
    let tile = tile_at(map, x, y);
    if tile == 0 {
        return;
    }
    let (lowest, highest) = (bftile::min_elevation(tile), bftile::max_elevation(tile));
    if matches!(mode, MODE_RAISE_STEP | MODE_RAISE_TO) && level <= lowest {
        return;
    }
    if matches!(mode, MODE_LOWER_STEP | MODE_LOWER_TO) && highest <= level {
        return;
    }
    save_tile_terrain(map, tile);
    match mode {
        MODE_LOWER_STEP => lower(tile, highest.wrapping_sub(1), false),
        MODE_RAISE_STEP => raise(tile, lowest.wrapping_add(1), false),
        MODE_LOWER_TO => lower(tile, level, true),
        MODE_RAISE_TO => raise(tile, level, true),
        _ => {}
    }
    set_needs_order_recalculate(1);
}

/// The selection rectangle as `[left, top, right, bottom]`, the last two exclusive.
fn selection_bounds(map: u32) -> [i32; 4] {
    [MAP_SELECTION_LEFT, MAP_SELECTION_TOP, MAP_SELECTION_RIGHT, MAP_SELECTION_BOTTOM].map(|offset| get_from_memory(map + offset))
}

/// The selection's positions, row by row.
fn selection_positions([left, top, right, bottom]: [i32; 4]) -> impl Iterator<Item = (i32, i32)> {
    (top..bottom).flat_map(move |y| (left..right).map(move |x| (x, y)))
}

/// Adds the tiles that have to move with `tile`: those under each building wider than `2` standing on it, and the whole
/// of the habitat that owns it.
fn collect_tied_tiles(tile: u32, tiles: &mut BTreeSet<u32>) {
    let mut add_footprint = |entity: u32| {
        let [width, depth, _] = unsafe { footprint_of(entity) };
        if width > 2 || depth > 2 {
            tiles.extend(unsafe { footprint_tiles(entity) });
        }
    };
    let occupant: u32 = get_from_memory(tile + TILE_OCCUPANTS);
    if occupant != 0 {
        add_footprint(occupant);
    } else {
        for node in vanilla_list::nodes(get_from_memory(tile)) {
            add_footprint(vanilla_list::value(node));
        }
    }
    let owner: u32 = get_from_memory(tile + TILE_OWNER_LIST);
    if owner != 0 {
        tiles.extend(vanilla_list::nodes(get_from_memory(owner)).map(vanilla_list::value));
    }
}

/// `BFMap::adjustCell` (`0x0045d935`): moves the selected tiles towards `level`. A level beyond the range `-12..=12`
/// means one step up or down from the selection's lowest or highest tile. With `stepwise` the selection moves one level
/// and drags its neighbours along; without it the tiles go all the way to `level`, taking with them every tile tied to
/// them by a large building or a habitat. False when nothing in the selection can move towards an allowed level.
pub(crate) fn adjust_cell(map: u32, level: i32, stepwise: bool) -> bool {
    let mut mode = if level > MAX_LEVEL {
        MODE_RAISE_STEP
    } else if level >= -MAX_LEVEL {
        MODE_SET_LEVEL
    } else {
        MODE_LOWER_STEP
    };
    let (mut lowest, mut highest, mut any) = (10000, -10000, false);
    for (x, y) in selection_positions(selection_bounds(map)) {
        let tile = tile_at(map, x, y);
        if tile != 0 && bftile::can_change_elevation(tile) {
            lowest = lowest.min(bftile::min_elevation(tile));
            highest = highest.max(bftile::max_elevation(tile));
            any = true;
        }
    }
    if !any {
        return false;
    }
    let level = match mode {
        MODE_RAISE_STEP => lowest.wrapping_add(1),
        MODE_LOWER_STEP => highest.wrapping_sub(1),
        _ if level > lowest => {
            if stepwise {
                mode = MODE_RAISE_STEP;
                lowest.wrapping_add(1)
            } else {
                mode = MODE_RAISE_TO;
                level
            }
        }
        _ if level < highest => {
            if stepwise {
                mode = MODE_LOWER_STEP;
                highest.wrapping_sub(1)
            } else {
                mode = MODE_LOWER_TO;
                level
            }
        }
        _ => return false,
    };
    if !(-MAX_LEVEL..=MAX_LEVEL).contains(&level) {
        return false;
    }

    let mut tied = BTreeSet::new();
    for (x, y) in selection_positions(selection_bounds(map)) {
        adjust_cell_height(map, x, y, level, mode);
        let tile = tile_at(map, x, y);
        if !stepwise && tile != 0 {
            collect_tied_tiles(tile, &mut tied);
        }
    }

    let (mut left, mut top, mut right, mut bottom) = (65000, 65000, -1, -1);
    for &tile in &tied {
        let [x, y] = tile_xy(tile);
        if !tile_in_selection(map, tile) {
            adjust_cell_height(map, x, y, level, mode);
        }
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
    }
    // Record the border of the tied tiles, column by column.
    for x in left.wrapping_sub(1)..=right.wrapping_add(1) {
        for y in top.wrapping_sub(1)..=bottom.wrapping_add(1) {
            let tile = tile_at(map, x, y);
            if tile != 0 && !tile_in_selection(map, tile) {
                save_tile_terrain(map, tile);
            }
        }
    }

    let bounds = selection_bounds(map);
    if stepwise {
        for (x, y) in selection_positions(bounds) {
            adjust_neighbors(map, x, y, mode);
        }
    } else {
        let [left, top, right, bottom] = bounds;
        for y in top.wrapping_sub(1)..=bottom {
            for x in left.wrapping_sub(1)..=right {
                let tile = tile_at(map, x, y);
                if tile != 0 {
                    save_tile_terrain(map, tile);
                }
            }
        }
    }

    let tiles: u32 = get_from_memory(map + MAP_TILES);
    let count = get_from_memory::<i32>(map + MAP_HEIGHT).wrapping_mul(get_from_memory(map + MAP_WIDTH));
    for index in 0..count.max(0) as u32 {
        let tile = tiles + index * TILE_SIZE;
        if byte(tile + TILE_FLAGS) & TILE_TERRAIN_CHANGED_BIT != 0 {
            for direction in [0, 2, 4, 6] {
                set_shared_edge_flags(tile, get_neighbor(map, tile, direction), direction, map);
            }
        }
    }
    set_needs_order_recalculate(1);
    true
}

/// The info of terrain type `terrain` in the terrain manager at `manager`, or `0`.
fn terrain_type_info(manager: u32, terrain: u8) -> u32 {
    if manager == 0 {
        return 0;
    }
    let begin: u32 = get_from_memory(manager + TERRAIN_TYPES_BEGIN);
    let end: u32 = get_from_memory(manager + TERRAIN_TYPES_END);
    let count = (end.wrapping_sub(begin) as i32 / TERRAIN_TYPE_SIZE as i32) as u32;
    if u32::from(terrain) >= count {
        return 0;
    }
    begin + u32::from(terrain) * TERRAIN_TYPE_SIZE
}

/// The world position of the middle of `tile`.
fn tile_centre(map: u32, tile: u32) -> [i32; 3] {
    let mut world = [0i32; 3];
    let result = unsafe { TILE_TO_WORLD.hooked()(map as *const u32, world.as_mut_ptr(), (tile + TILE_X) as *const i32, TILE_CENTRE.as_ptr()) };
    get_from_memory(result as u32)
}

/// Makes an entity of the saved path type `path` in the middle of `tile` and adds it to the world.
fn replace_path(map: u32, tile: u32, path: u32) {
    let entity = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32) -> u32>(path, SLOT_NEW_ENTITY)(path, 0) };
    if entity == 0 {
        return;
    }
    let position = tile_centre(map, tile);
    unsafe { set_world_pos(entity, position.as_ptr() as u32) };
    let world = world_manager();
    if world != 0 {
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(world, SLOT_ADD_ENTITY)(world, entity) };
    }
}

/// Gives the tile a terrain record names its corners, slope, edge flags and terrain type back, and the path it had.
fn restore_tile(map: u32, manager: u32, record_node: u32) {
    let key: u32 = get_from_memory(record_node + 0x10);
    let tile = tile_at(map, key as i32 >> 16, (key & 0xffff) as i32);
    if tile == 0 {
        return;
    }
    let [_, _, _, corner, terrain_bytes, path]: [u32; 6] = get_from_memory(record_node + 0x14);
    let [edges, slope, terrain, _] = terrain_bytes.to_le_bytes();
    let info = terrain_type_info(manager, terrain);
    let paintable = byte(tile + TILE_PAINTABLE);
    save_to_memory(tile + TILE_PAINTABLE, 1u8);
    if info != 0 && low_byte_bool(unsafe { CAN_PAINT.original()(tile as *const u32, info as i32) }) {
        unsafe { SET_TERRAIN_TYPE.original()(tile as *const u32, info as *const i32) };
    }
    save_to_memory(tile + TILE_EDGE_FLAGS, edges);
    save_to_memory(tile + TILE_PAINTABLE, paintable);
    save_to_memory(tile + TILE_SLOPE, slope);
    save_to_memory(tile + TILE_HEIGHT, corner);
    if path != 0 && byte(tile + TILE_TERRAIN_FLAGS) & TILE_PATH_BIT == 0 {
        replace_path(map, tile, path);
    }
    bftile::validate_positions(tile, true);
}

/// `BFMap::restoreTerrain` (`0x00482978`): puts back the tiles recorded in the pending map (`+0x4c`, the last step) or
/// the full one (`+0x3c`, everything since the last commit), then empties it. Restoring the pending map recomputes the
/// terraforming cost; restoring the full one zeroes it.
pub(crate) fn restore_terrain(map: u32, pending: bool) {
    let manager: u32 = get_from_memory(base() + TERRAIN_MGR_RVA);
    let head: u32 = get_from_memory(map + if pending { MAP_PENDING_TERRAIN } else { MAP_SAVED_TERRAIN });
    let mut node: u32 = get_from_memory(head + 0x8);
    while node != head {
        restore_tile(map, manager, node);
        node = rb_increment(node);
    }
    clear_tile_terrain(map, pending);
    if pending {
        update_terrain_cost(map);
    } else {
        save_to_memory(map + MAP_TERRAIN_COST, 0u32);
    }
}

/// `BFMap::copyFullToSingleTileTerrain` (`0x00488fc7`): makes the pending map (`+0x4c`) a copy of the full one (`+0x3c`).
pub(crate) fn copy_full_to_single_tile_terrain(map: u32) {
    let (full, pending) = (map + MAP_SAVED_TERRAIN, map + MAP_PENDING_TERRAIN);
    rb_tree_clear(pending, TILE_TERRAIN_NODE_SIZE);
    save_to_memory(pending + 4, 0u32);
    save_to_memory(pending + 8, byte(full + 8));
    if rb_map_copy_tree(pending, full, TILE_TERRAIN_NODE_SIZE) {
        save_to_memory(pending + 4, get_from_memory::<u32>(full + 4));
    }
}

/// `BFMap::getChangedElevations` (`0x004891d3`): constructs at `out` a copy of the `list` at `source`.
pub(crate) fn get_changed_elevations(out: u32, source: u32) {
    vanilla_list::construct(out, WORD_NODE_SIZE);
    let sentinel: u32 = get_from_memory(out);
    for node in vanilla_list::nodes(get_from_memory(source)) {
        vanilla_list::push_back(sentinel, vanilla_list::value(node));
    }
}

/// `BFTile::expandVirtualScreenRegion` (`0x004af0c3`): grows the tile's screen rectangle to cover `rect`.
fn expand_virtual_screen_region(tile: u32, [left, top, right, bottom]: [i32; 4]) {
    let rect = tile + TILE_SCREEN_RECT;
    let [old_left, old_top, old_right, old_bottom]: [i32; 4] = get_from_memory(rect);
    save_to_memory(rect, [old_left.min(left), old_top.min(top), old_right.max(right), old_bottom.max(bottom)]);
}

/// `BFMap::getExtraVirtualScreenRegionInfo` (`0x004aebc6`): a tank tile also covers the water surface above its middle.
fn expand_to_water_surface(map: u32, tile: u32) {
    if byte(tile + TILE_FLAGS) & TILE_TANK_BIT == 0 {
        return;
    }
    let [x, y] = tile_xy(tile);
    let habitat: u32 = globals().zthabitatmgr().get_habitat_cell_addr(x, y).map_or(0, get_from_memory);
    if habitat == 0 || !low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, SLOT_IS_TANK)(habitat) }) {
        return;
    }
    let tank_height: i32 = get_from_memory(habitat + HABITAT_TANK_HEIGHT);
    let [world_x, world_y, world_z] = tile_centre(map, tile);
    let [screen_x, screen_y, _] = world_to_virtual(map, [world_x, world_y, world_z.wrapping_add(tank_height.wrapping_shl(4))]);
    expand_virtual_screen_region(tile, [screen_x, screen_y, screen_x, screen_y]);
}

fn rotation_entry(table_rva: u32, rotation: u32) -> i32 {
    get_from_memory((base() + table_rva).wrapping_add(rotation.wrapping_mul(4)))
}

/// `BFTile::calculateShape` (`0x004aea12`): rebuilds a changed tile's terrain image, then places the tile on screen and
/// sizes its screen rectangle to cover the terrain, everything standing or listed on it and a tank's water.
pub(crate) fn calculate_shape(tile: u32, map: u32) {
    if tile == 0 {
        return;
    }
    if byte(tile + TILE_FLAGS) & TILE_TERRAIN_CHANGED_BIT != 0 {
        let manager: u32 = get_from_memory(base() + TERRAIN_MGR_RVA);
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32)>(manager, SLOT_UPDATE_TILE_IMAGE)(manager, tile + TILE_TERRAIN_IMAGE, map, tile) };
        save_to_memory(tile + TILE_FLAGS, (byte(tile + TILE_FLAGS) & !TILE_TERRAIN_CHANGED_BIT) | TILE_REDRAW_BIT);
    }
    let zoom: i32 = get_from_memory(map + MAP_ZOOM);
    let rotation: u32 = get_from_memory(map + MAP_ROTATION);
    let corner = rotation_entry(ROTATION_CORNER_RVA, rotation);
    let local = glam::IVec3::new(if matches!(corner, 2 | 3) { 64 } else { 0 }, if matches!(corner, 3 | 4) { 64 } else { 0 }, 0);
    let ground = get_from_memory::<BFTile>(tile as *const BFTile).get_local_elevation(local).wrapping_add(height(tile).wrapping_shl(4));
    let [x, y] = tile_xy(tile);
    let virtual_position = world_to_virtual(map, [x.wrapping_shl(6), y.wrapping_shl(6), ground]);
    save_to_memory(tile + TILE_VIRTUAL_POSITION, virtual_position);

    let zoomed_offset = |table_rva: u32| {
        let offset = rotation_entry(table_rva, rotation);
        if zoom < -1 {
            0x10i32.wrapping_sub(offset.wrapping_div(zoom))
        } else if zoom > 1 {
            offset.wrapping_mul(zoom)
        } else {
            offset
        }
    };
    let screen_x = virtual_position[0].wrapping_add(zoomed_offset(ROTATION_OFFSET_X_RVA));
    let screen_y = virtual_position[1].wrapping_add(zoomed_offset(ROTATION_OFFSET_Y_RVA));
    save_to_memory(tile + TILE_VIRTUAL_POSITION, [screen_x, screen_y]);

    let rect = tile + TILE_SCREEN_RECT;
    save_to_memory(rect, bftile::scale_rect(get_from_memory(tile + TILE_IMAGE_RECT), screen_x, screen_y, zoom));
    for slot in 0..TILE_ENTITY_SLOTS {
        let entity: u32 = get_from_memory(tile + TILE_OCCUPANTS + slot * 4);
        if entity != 0 {
            bftile::expand_rect(rect, entity + ENTITY_IMAGE, zoom);
        }
    }
    for node in vanilla_list::nodes(get_from_memory(tile)) {
        bftile::expand_rect(rect, vanilla_list::value(node) + ENTITY_IMAGE, zoom);
    }
    expand_to_water_surface(map, tile);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ADJUST_CELL)]
    unsafe extern "thiscall" fn adjust_cell_detour(this: *const u32, level: i32, stepwise: bool) -> u32 {
        u32::from(adjust_cell(this as u32, level, stepwise))
    }

    #[detour(ADJUST_CELL_HEIGHT)]
    unsafe extern "thiscall" fn adjust_cell_height_detour(this: *const u32, x: i32, y: i32, level: i32, mode: u32) {
        adjust_cell_height(this as u32, x, y, level, mode);
    }

    #[detour(ADJUST_LEFT_NEIGHBORS)]
    unsafe extern "thiscall" fn adjust_left_neighbors_detour(this: *const u32, tile: *const u32, level: i32, mode: u32) {
        adjust_side(this as u32, tile as u32, level, mode, &LEFT);
    }

    #[detour(ADJUST_TOP_NEIGHBORS)]
    unsafe extern "thiscall" fn adjust_top_neighbors_detour(this: *const u32, tile: *const u32, level: i32, mode: u32) {
        adjust_side(this as u32, tile as u32, level, mode, &TOP);
    }

    #[detour(ADJUST_BOTTOM_NEIGHBORS)]
    unsafe extern "thiscall" fn adjust_bottom_neighbors_detour(this: *const u32, tile: *const u32, level: i32, mode: u32) {
        adjust_side(this as u32, tile as u32, level, mode, &BOTTOM);
    }

    #[detour(ADJUST_RIGHT_NEIGHBORS)]
    unsafe extern "thiscall" fn adjust_right_neighbors_detour(this: *const u32, tile: *const u32, level: i32, mode: u32) {
        adjust_side(this as u32, tile as u32, level, mode, &RIGHT);
    }

    #[detour(ADJUST_CORNER)]
    unsafe extern "thiscall" fn adjust_corner_detour(this: *const u32, corner: u32, level: i32, map: *const u32, mode: u32) -> u32 {
        u32::from(adjust_corner(this as u32, corner as i32, level, map as u32, mode))
    }

    #[detour(SET_CORNER_ELEVATION)]
    unsafe extern "thiscall" fn set_corner_elevation_detour(this: *const u32, corner: u32, level: i32, map: *const u32, mode: u32) -> u32 {
        u32::from(set_corner_elevation(this as u32, corner as i32, level, map as u32, mode))
    }

    #[detour(RAISE)]
    unsafe extern "thiscall" fn raise_detour(this: *const u32, level: i32, whole: bool) {
        raise(this as u32, level, whole);
    }

    #[detour(LOWER)]
    unsafe extern "thiscall" fn lower_detour(this: *const u32, level: i32, whole: bool) {
        lower(this as u32, level, whole);
    }

    #[detour(RESTORE_TERRAIN)]
    unsafe extern "thiscall" fn restore_terrain_detour(this: *const u32, pending: bool) {
        restore_terrain(this as u32, pending);
    }

    #[detour(COPY_FULL_TO_SINGLE_TILE_TERRAIN)]
    unsafe extern "thiscall" fn copy_full_to_single_tile_terrain_detour(this: *const u32) {
        copy_full_to_single_tile_terrain(this as u32);
    }

    #[detour(GET_CHANGED_ELEVATIONS)]
    unsafe extern "thiscall" fn get_changed_elevations_detour(this: *const u32, source: *const i32) -> *const u32 {
        get_changed_elevations(this as u32, source as u32);
        this
    }

    #[detour(CALCULATE_SHAPE)]
    unsafe extern "thiscall" fn calculate_shape_detour(this: *const u32, map: *const std::ffi::c_void) {
        calculate_shape(this as u32, map as u32);
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfmap elevation detours: {e:?}");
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
    fn shapes_hold_two_bits_of_rise_per_corner() {
        assert_eq!(shape_of([0, 0, 0, 0]), 0);
        assert_eq!(shape_of([-2, -3, -3, -3]), 0x40);
        assert_eq!(shape_of([5, 6, 6, 5]), 0x14);
        assert_eq!(shape_of([2, 1, 0, 1]), 0x91);
    }
}
