//! `ZTPath`, the `ZTScenery` subclass for walkable paths. An instance is `0x15c` bytes: a `ZTScenery` plus the shape at
//! `+0x158` (a dword; `0xff` means no valid shape). It is still read and written by un-ported vanilla code, so it keeps
//! vanilla's layout and is built in place.
//!
//! ## Shapes
//! A path's picture is chosen by its shape, which comes from the tile it stands on. On a slope the tile's slope byte
//! (`+0x81`), turned by the view rotation (a byte rotation of two bits per quarter turn), is the shape; the shape `100`
//! stands for "flat" and becomes `0xff`. On flat ground (slope `0`) the shape is `100` plus a mask of the four
//! neighbouring tiles that have a path (`+0x83 & 8`), the neighbour `i` of the rotated order adding `1 << (3 - i)`.
//! `ZTPathType+0x16c` is a `std::map<int, int>` from shape to animation set (shape `0` is looked up as `100`);
//! [`shape_to_set`] searches it. A path whose shape has no set falls back to the `100` set and shape `0xff`, and a path
//! with shape `0xff` removes itself from the world when validated.
//!
//! ## Placing and removing
//! `addToMap` needs a tile, a path type, a shape the tile allows ([`can_put_path`]) and room for the unit; it marks the
//! tile (`+0x83 |= 8`, `+0x4c` = the type), names a path still carrying the default name, tells the habitat manager and
//! revalidates the neighbouring paths ([`validate_neighbor_paths`]) and itself. `removeFromMap` clears those marks and,
//! unless told to keep the contents, tells the habitat manager and revalidates the neighbours. A neighbour's
//! `validatePosition` can remove it, which runs `validateNeighborPaths` again, so nothing is held across those calls.
//!
//! ## Differences from vanilla
//! Where vanilla faults the port does nothing: a path outside the map in `validatePosition` and `removeFromMap`, no world,
//! no path type in `setShape`, `canPutPath` and `addToMap`. `verifyShape` answers `false` for a position off the map.
//! `BFPathTypeInfo` (vtable `0x00635188`), the copyable record that describes a path type, has one virtual of its own
//! here: `getIconName` ([`path_type_icon_name`]). Its `+0x8` slot (`0x004f0488`) is too short to detour.
//!
//! `ZTPath::getBlockingRect` stays in `bfentity/geometry.rs`, next to the `BFEntity` method it specialises.

use openzt_detour::generated::{
    standalone::{CAN_PUT_PATH, OPERATOR_DELETE, VALIDATE_NEIGHBOR_PATHS},
    zthabitatmgr::{PATH_PLACED, PATH_REMOVED},
    ztpath::{ADD_TO_MAP, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, LOAD, REMOVE_FROM_MAP, SAVE, SET_SHAPE, VALIDATE_POSITION, VERIFY_SHAPE},
    bfpathtypeinfo::GET_ICON_NAME,
    ztpathtype::SHAPE_TO_SET,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        geometry::{tile_at, world_manager, world_map},
        ENTITY_TYPE,
    },
    bfmap::{occupancy, write_neighbors},
    bftile::add_unit,
    globals::globals,
    gxmixer,
    pool_vec::PoolVec,
    util::{get_from_memory, save_to_memory, virtual_method, world_to_tile},
    vanilla_string::{c_string_bytes, object_bytes},
    ztmegatilemgr::entity_type_matches,
    ztscenery,
};

pub(crate) const VTABLE_ZTPATH: u32 = 0x0062_da88;
pub(crate) const ZTPATH_SIZE: usize = 0x15c;
const SHAPE: u32 = 0x158;
const NO_SHAPE: u32 = 0xff;
const FLAT_SHAPE: u32 = 100;
const MIXER: u32 = 0x74;
const POSITION: u32 = crate::bfentity::POSITION;
const DRAW_Z: u32 = 0xbc;
const DRAW_Z_UNDER_GROUND: u32 = 0xffff_fffb;
const NAME: u32 = crate::bfentity::NAME;

const MAP_ROTATION: u32 = 0x10;
const TILE_SLOPE: u32 = 0x81;
const TILE_FLAGS: u32 = 0x83;
const TILE_PATH_BIT: u8 = 0x8;
const TILE_PATH_TYPE: u32 = 0x4c;

/// `ZTPathType+0x16c`: the head of the shape-to-set map. A node holds `left` (`+8`), `right` (`+0xc`), the key (`+0x10`)
/// and the set (`+0x14`); the head's `+4` is the root.
const TYPE_SHAPE_MAP: u32 = 0x16c;

const VTABLE_VALIDATE_POSITION: u32 = 0x84;
const VTABLE_CREATE_NAME: u32 = 0x20;
const WORLD_VTABLE_REMOVE_ENTITY: u32 = 0x1c;

/// The `CAST_ZTPath` tag `isCastClass` is asked for.
const PATH_TAG_RVA: u32 = 0x0023_86a0;
/// The name an entity carries before `createName` runs.
const DEFAULT_NAME: u32 = 0x0063_8084;

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

/// Whether `entity`'s type is a path type.
fn is_path(entity: u32) -> bool {
    unsafe { entity_type_matches(entity, PATH_TAG_RVA) }
}

/// The entity's type when it is a path type, else `0`.
fn path_type(this: u32) -> u32 {
    if is_path(this) {
        word(this + ENTITY_TYPE)
    } else {
        0
    }
}

/// `slope` turned by the view `rotation` (a byte rotation of two bits per quarter turn).
fn rotate_slope(slope: u32, rotation: u32) -> u32 {
    if rotation == 0 {
        slope
    } else {
        u32::from((slope as u8).rotate_right(2 * (rotation % 4)))
    }
}

/// `ZTPathType::shapeToSet` (`0x44a1a5`): the animation set for `shape` (`0` is looked up as `100`), or `-1`.
pub(crate) unsafe fn shape_to_set(path_type: u32, shape: i32) -> i32 {
    if path_type == 0 {
        return -1;
    }
    let key = if shape == 0 { 100 } else { shape };
    let head = word(path_type + TYPE_SHAPE_MAP);
    if head == 0 {
        return -1;
    }
    let (mut best, mut node) = (head, word(head + 4));
    while node != 0 {
        if (word(node + 0x10) as i32) < key {
            node = word(node + 0xc);
        } else {
            best = node;
            node = word(node + 8);
        }
    }
    if best == head || key < word(best + 0x10) as i32 {
        -1
    } else {
        word(best + 0x14) as i32
    }
}

/// `canPutPath` (`0x451e44`): whether a path of `path_type` has a set for the slope of `tile` under `rotation`.
pub(crate) unsafe fn can_put_path(path_type: u32, tile: u32, rotation: u32) -> bool {
    let slope = rotate_slope(u32::from(get_from_memory::<u8>(tile + TILE_SLOPE)), rotation);
    unsafe { shape_to_set(path_type, slope as i32) != -1 }
}

/// The shape on flat ground: `100` plus the mask of the neighbours of `tile` that have a path, in the order the view
/// `rotation` gives.
unsafe fn flat_shape(map: u32, tile: u32, rotation: u32) -> u32 {
    let mut neighbours = PoolVec::four_byte_elements();
    write_neighbors(map, neighbours.out_pointer() as u32, tile);
    let count = (neighbours.end().wrapping_sub(neighbours.begin()) as i32 >> 2) as u32;
    let mut shape = FLAT_SHAPE;
    for index in 0..count {
        let neighbour = word(neighbours.begin().wrapping_add((index.wrapping_sub(rotation) & 3) * 4));
        if neighbour != 0 {
            let has_path = u32::from(get_from_memory::<u8>(neighbour + TILE_FLAGS) >> 3 & 1);
            shape = shape.wrapping_add(has_path.wrapping_mul(1u32 << (3u8.wrapping_sub(index as u8) & 0x1f)));
        }
    }
    shape
}

/// `ZTPath::ZTPath` (`0x451b68`): the `ZTScenery` constructor, the `ZTPath` vtable, then `setShape(0)`.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { ztscenery::construct(this, entity_type) };
    save_to_memory(this, VTABLE_ZTPATH);
    unsafe { set_shape(this, 0) };
}

/// `ZTPath::~ZTPath` (`0x443f93`): restores the `ZTPath` vtable and runs the `ZTScenery` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, VTABLE_ZTPATH);
    unsafe { ztscenery::destroy(this) };
}

/// `ZTPath::setShape` (`0x44a20a`): stores the shape and puts the matching set on the mixer. A shape without a set falls
/// back to the set of shape `100` and the shape `0xff`.
pub(crate) unsafe fn set_shape(this: u32, shape: i32) {
    save_to_memory(this + SHAPE, shape as u32);
    let path_type = path_type(this);
    if path_type == 0 {
        return;
    }
    unsafe {
        let mut set = shape_to_set(path_type, word(this + SHAPE) as i32);
        if set == -1 {
            set = shape_to_set(path_type, 0);
            save_to_memory(this + SHAPE, NO_SHAPE);
        }
        gxmixer::set_set(this + MIXER, set as u32, 0);
    }
}

/// The tile the entity's position falls on, or `0`.
fn tile_under(map: u32, this: u32) -> u32 {
    tile_at(map, world_to_tile(word(this + POSITION) as i32), world_to_tile(word(this + POSITION + 4) as i32))
}

/// `ZTPath::validatePosition` (`0x44a261`): the `ZTScenery` validation, then the shape from the tile; a path left with no
/// shape removes itself, any other is drawn at the fixed depth `-5`.
pub(crate) unsafe fn validate_position(this: u32, snap: bool) {
    unsafe {
        ztscenery::validate_position(this, snap);
        let Some(map) = world_map() else { return };
        let tile = tile_under(map, this);
        if tile == 0 {
            return;
        }
        let rotation = word(map + MAP_ROTATION);
        let slope = rotate_slope(u32::from(get_from_memory::<u8>(tile + TILE_SLOPE)), rotation);
        let shape = match slope {
            0 => flat_shape(map, tile, rotation),
            100 => NO_SHAPE,
            slope => slope,
        };
        set_shape(this, shape as i32);
        if word(this + SHAPE) == NO_SHAPE {
            let world = world_manager();
            let remove: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = virtual_method(world, WORLD_VTABLE_REMOVE_ENTITY);
            if remove(world, this, 1) & 0xff != 0 {
                return;
            }
        }
        save_to_memory(this + DRAW_Z, DRAW_Z_UNDER_GROUND);
    }
}

/// `ZTPath::verifyShape` (`0x619f4a`): whether the path's type has a set for `slope` at the path's position (a slope of
/// `0` takes the shape from the neighbours).
pub(crate) unsafe fn verify_shape(this: u32, slope: i32) -> bool {
    let Some(map) = world_map() else { return false };
    let tile = tile_under(map, this);
    let rotation = word(map + MAP_ROTATION);
    let slope = rotate_slope(slope as u32, rotation);
    let shape = if slope == 0 {
        if tile == 0 {
            return false;
        }
        unsafe { flat_shape(map, tile, rotation) }
    } else {
        slope
    };
    let path_type = path_type(this);
    path_type != 0 && unsafe { shape_to_set(path_type, shape as i32) != -1 }
}

/// `ZTPath::addToMap` (`0x451c0b`): puts the path on its tile if the tile allows its shape and has room, marks the tile,
/// names the path if it still has the default name, tells the habitat manager and validates the neighbouring paths and
/// itself.
pub(crate) unsafe fn add_to_map(this: u32) -> bool {
    unsafe {
        let Some(map) = world_map() else { return false };
        let tile = tile_under(map, this);
        let path_type = path_type(this);
        if path_type == 0 || tile == 0 || !can_put_path(path_type, tile, word(map + MAP_ROTATION)) || !add_unit(tile, this) {
            return false;
        }
        let flags = get_from_memory::<u8>(tile + TILE_FLAGS);
        save_to_memory(tile + TILE_FLAGS, flags | TILE_PATH_BIT);
        save_to_memory(tile + TILE_PATH_TYPE, word(this + ENTITY_TYPE));
        if object_bytes(this + NAME) == c_string_bytes(DEFAULT_NAME) {
            let create_name: unsafe extern "thiscall" fn(u32) = virtual_method(this, VTABLE_CREATE_NAME);
            create_name(this);
        }
        let manager = globals().zthabitatmgr_ptr() as u32;
        if manager != 0 {
            PATH_PLACED.hooked()(manager as *const u32, tile as *const u32);
        }
        validate_neighbor_paths(map, tile);
        let validate: unsafe extern "thiscall" fn(u32, u32) = virtual_method(this, VTABLE_VALIDATE_POSITION);
        validate(this, 1);
        true
    }
}

/// `ZTPath::removeFromMap` (`0x500184`): takes the unit off the map and clears the tile's path marks; unless
/// `keep_contents`, the habitat manager and the neighbouring paths hear of it.
pub(crate) unsafe fn remove_from_map(this: u32, keep_contents: bool) {
    unsafe {
        let Some(map) = world_map() else { return };
        occupancy::remove_unit(map, this);
        let tile = tile_under(map, this);
        if tile == 0 {
            return;
        }
        save_to_memory(tile + TILE_PATH_TYPE, 0u32);
        let flags = get_from_memory::<u8>(tile + TILE_FLAGS);
        save_to_memory(tile + TILE_FLAGS, flags & !TILE_PATH_BIT);
        if !keep_contents {
            let manager = globals().zthabitatmgr_ptr() as u32;
            if manager != 0 {
                PATH_REMOVED.hooked()(manager as *const u32, tile as i32);
            }
            validate_neighbor_paths(map, tile);
        }
    }
}

/// `validateNeighborPaths` (`0x451aa6`): revalidates the first path on each neighbour of `tile` that has one.
pub(crate) unsafe fn validate_neighbor_paths(map: u32, tile: u32) {
    let mut neighbours = PoolVec::four_byte_elements();
    write_neighbors(map, neighbours.out_pointer() as u32, tile);
    let count = (neighbours.end().wrapping_sub(neighbours.begin()) as i32 >> 2) as u32;
    for index in 0..count {
        let neighbour = word(neighbours.begin().wrapping_add(index * 4));
        if neighbour == 0 || get_from_memory::<u8>(neighbour + TILE_FLAGS) & TILE_PATH_BIT == 0 {
            continue;
        }
        let mut node = word(word(neighbour));
        while node != word(neighbour) {
            let entity = word(node + 8);
            if entity != 0 && is_path(entity) {
                unsafe {
                    let validate: unsafe extern "thiscall" fn(u32, u32) = virtual_method(entity, VTABLE_VALIDATE_POSITION);
                    validate(entity, 1);
                }
                break;
            }
            node = word(node);
        }
    }
}

/// `BFPathTypeInfo::getIconName` (`0x0060e901`): the text of the icon name string at `+0x20`, whatever index is asked for.
pub(crate) fn path_type_icon_name(this: u32) -> u32 {
    get_from_memory(this + 0x20)
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, entity_type: *const u32) -> *const u32 {
        unsafe { construct(this as u32, entity_type as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn deleting_destructor(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy(this as u32) };
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(GET_ICON_NAME)]
    unsafe extern "thiscall" fn path_type_icon_name_detour(this: *const u32, _index: i32) -> u32 {
        path_type_icon_name(this as u32)
    }

    #[detour(SHAPE_TO_SET)]
    unsafe extern "thiscall" fn shape_to_set_detour(this: *const u32, shape: i32) -> i32 {
        unsafe { shape_to_set(this as u32, shape) }
    }

    #[detour(SET_SHAPE)]
    unsafe extern "thiscall" fn set_shape_detour(this: *const u32, shape: i32) {
        unsafe { set_shape(this as u32, shape) }
    }

    #[detour(VALIDATE_POSITION)]
    unsafe extern "thiscall" fn validate_position_detour(this: *const u32, snap: bool) {
        unsafe { validate_position(this as u32, snap) }
    }

    #[detour(VERIFY_SHAPE)]
    unsafe extern "thiscall" fn verify_shape_detour(this: *const u32, slope: i32) -> bool {
        unsafe { verify_shape(this as u32, slope) }
    }

    #[detour(ADD_TO_MAP)]
    unsafe extern "thiscall" fn add_to_map_detour(this: *const u32) -> bool {
        unsafe { add_to_map(this as u32) }
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map_detour(this: *const u32, keep_contents: bool) {
        unsafe { remove_from_map(this as u32, keep_contents) }
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        unsafe { ztscenery::save(this as u32, file as *const i8) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { ztscenery::load(this as u32, file as *const u8, version) }
    }

    #[detour(CAN_PUT_PATH)]
    unsafe extern "cdecl" fn can_put_path_detour(path_type: *const u32, tile: *const u32, rotation: i32) -> bool {
        unsafe { can_put_path(path_type as u32, tile as u32, rotation as u32) }
    }

    #[detour(VALIDATE_NEIGHBOR_PATHS)]
    unsafe extern "cdecl" fn validate_neighbor_paths_detour(map: *const u32, tile: i32) {
        unsafe { validate_neighbor_paths(map as u32, tile as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type as *const u32) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { DESTRUCTOR_1_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn shape_to_set(path_type: u32, shape: i32) -> i32 {
            unsafe { SHAPE_TO_SET_DETOUR.call(path_type as *const u32, shape) }
        }
        pub(crate) fn set_shape(this: u32, shape: i32) {
            unsafe { SET_SHAPE_DETOUR.call(this as *const u32, shape) }
        }
        pub(crate) fn validate_position(this: u32, snap: bool) {
            unsafe { VALIDATE_POSITION_DETOUR.call(this as *const u32, snap) }
        }
        pub(crate) fn verify_shape(this: u32, slope: i32) -> bool {
            unsafe { VERIFY_SHAPE_DETOUR.call(this as *const u32, slope) }
        }
        pub(crate) fn add_to_map(this: u32) -> bool {
            unsafe { ADD_TO_MAP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_from_map(this: u32, keep_contents: bool) {
            unsafe { REMOVE_FROM_MAP_DETOUR.call(this as *const u32, keep_contents) }
        }
        pub(crate) fn save(this: u32, file: *const i8) -> bool {
            unsafe { SAVE_DETOUR.call(this as *const u32, file as *const u32) }
        }
        pub(crate) fn load(this: u32, file: *const u8, version: u32) -> bool {
            unsafe { LOAD_DETOUR.call(this as *const u32, file as *const u32, version) }
        }
        pub(crate) fn can_put_path(path_type: u32, tile: u32, rotation: i32) -> bool {
            unsafe { CAN_PUT_PATH_DETOUR.call(path_type as *const u32, tile as *const u32, rotation) }
        }
        pub(crate) fn validate_neighbor_paths(map: u32, tile: i32) {
            unsafe { VALIDATE_NEIGHBOR_PATHS_DETOUR.call(map as *const u32, tile) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztpath detours: {e:?}");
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

#[cfg(test)]
mod tests {
    use super::rotate_slope;

    #[test]
    fn slope_rotates_two_bits_per_quarter_turn() {
        assert_eq!(rotate_slope(0b0000_0001, 0), 0b0000_0001);
        assert_eq!(rotate_slope(0b0000_0001, 1), 0b0100_0000);
        assert_eq!(rotate_slope(0b0000_0001, 4), 0b0000_0001);
        assert_eq!(rotate_slope(0x1ff, 0), 0x1ff);
        assert_eq!(rotate_slope(0x1ff, 5), 0b0111_1111 | 0b1000_0000);
    }
}
