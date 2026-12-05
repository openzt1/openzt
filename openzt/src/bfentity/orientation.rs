//! `BFEntity`'s facing, world position and animation: `dirToSet`, `setDirection`, `setWorldPos`, `snapToGrid`,
//! `validatePosition`, `forceAnim` and `updateAnimation`.
//!
//! An entity's facing picks one of the animation set's views: `dirToSet` turns the direction by the map's view
//! rotation (`ZTWorldMgr+0x18`) and answers the set index and whether the view is mirrored; `setDirection` and
//! `validatePosition` pass it to the mixer's `setSet`. The mixer (`+0x74`) stays vanilla's apart from what
//! `gxmixer.rs` ports, and the link vector `forceAnim` hands it is built the way `ZTBuilding` builds its own
//! (`ztbuilding::tick::with_link_vector`).
//!
//! - The entity caches its position in virtual (screen) coordinates at `+0xb4..+0xc0` and its height above the
//!   terrain at `+0x120`; `setWorldPos`, `snapToGrid` and `validatePosition` keep both current.
//! - `dirToSet`, `getFootprint` and `isSnapToGround` are virtual (`+0x80`, `+0x94`, `+0x118`); every call on an
//!   entity of unknown class goes through the vtable.
//!
//! ## Differences from vanilla
//! - A null world manager skips the map-dependent steps (and `dirToSet` uses rotation `0`) where vanilla faults.
//! - `dirToSet` for an entity with no type or no animation answers as if the set had no four-view layout.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfanimcache::FIND_ANIM as ANIM_CACHE_FIND_ANIM,
    bfentity::{DIR_TO_SET, FORCE_ANIM, SET_DIRECTION, SET_WORLD_POS, SNAP_TO_GRID, UPDATE_ANIMATION, VALIDATE_POSITION},
    bfmap::{GET_HEIGHT_ABOVE_TERRAIN, TILE_TO_WORLD, WORLD_TO_VIRTUAL},
    bftile::GET_LOCAL_ELEVATION,
    gxmixer::SET_BASE_0 as MIXER_SET_BASE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{
    geometry::{footprint_of, get_tile, world_manager, world_map},
    leaves, read, write, ENTITY_TYPE, MIXER, POSITION, ROTATION,
};
use crate::{
    globals::get_module_base,
    gxmixer,
    util::{get_from_memory, low_byte_bool, virtual_method, world_to_tile},
    ztbuilding::tick::with_link_vector,
};

const HEIGHT_ABOVE_TERRAIN: u32 = 0x120;
const VIRTUAL_POSITION: u32 = 0xb4;
/// The mixer's "links changed" byte (`+0x62`).
const LINKS_CHANGED: u32 = 0xd6;
const STOP_AT_END: u32 = 0x146;
/// Unknown word `validatePosition` clears.
const FIELD_130: u32 = 0x130;

const VTABLE_DIR_TO_SET: u32 = 0x80;
const VTABLE_IS_SNAP_TO_GROUND: u32 = 0x118;

/// The map view's rotation, at `ZTWorldMgr+0x18`.
const VIEW_ROTATION: u32 = 0x18;
const ANIM_CACHE_RVA: u32 = 0x0023_8044;

const TYPE_ANIM_SET_PRESENT: u32 = 0xd4;
const TYPE_ANIM_SET: u32 = 0xd0;
const ANIM_RECORD_BEGIN: u32 = 0x10;
const ANIM_RECORD_END: u32 = 0x14;
const ANIM_RECORD_SIZE: i32 = 0x1c;
/// The view count of a set that has one per cardinal direction.
const CARDINAL_VIEWS: i32 = 4;

const TILE_ELEVATION: u32 = 0x3c;
/// Elevation levels are this many world units.
const LEVEL_HEIGHT: i32 = 0x10;
const TILE_WIDTH: i32 = 0x40;
const HALF_TILE: i32 = 0x20;

fn read_i32(address: u32) -> i32 {
    unsafe { read(address) as i32 }
}

/// How many views the animation record at `record` has.
fn view_count(record: u32) -> i32 {
    let (begin, end) = (read_i32(record + ANIM_RECORD_BEGIN), read_i32(record + ANIM_RECORD_END));
    end.wrapping_sub(begin) / ANIM_RECORD_SIZE
}

/// `BFEntity::dirToSet` (`0x40ff43`): the animation view for facing `direction` after the map's view rotation
/// (`rotation`, or the map's own when null), and whether it is the mirrored one (written to `*mirrored`). A set with
/// four views (`anim_set`, or the type's idle animation when null) uses the direction's quarter turn; otherwise
/// views `0..=4` are used as they are and `5..=7` mirror `3..=1`.
pub(crate) unsafe fn dir_to_set(this: u32, direction: u32, mirrored: *mut u8, anim_set: u32, rotation: u32) -> u32 {
    let rotation = if rotation != 0 {
        unsafe { read(rotation) }
    } else {
        match world_manager() {
            0 => 0,
            manager => unsafe { read(manager + VIEW_ROTATION) },
        }
    };
    let view = direction.wrapping_sub(1).wrapping_add(rotation.wrapping_mul(2)) & 7;

    let views = if anim_set != 0 {
        Some(view_count(anim_set))
    } else {
        let entity_type = unsafe { read(this + ENTITY_TYPE) };
        if entity_type != 0 && unsafe { read(entity_type + TYPE_ANIM_SET_PRESENT) } != 0 {
            let name = unsafe { read(read(read(entity_type + TYPE_ANIM_SET) + 8) + 0x14) };
            let cache = get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + ANIM_CACHE_RVA);
            let anim = unsafe { ANIM_CACHE_FIND_ANIM.hooked()(cache as *const u32, name as *const u32, 0) } as u32;
            (anim != 0).then(|| view_count(anim))
        } else {
            None
        }
    };

    let (answer, flip) = if views == Some(CARDINAL_VIEWS) {
        (view >> 1, 0)
    } else if view < 5 {
        (view, 0)
    } else {
        (8 - view, 1)
    };
    if !mirrored.is_null() {
        unsafe { mirrored.write(flip) };
    }
    answer
}

/// The mixer's current animation set, which `dirToSet` reads the view count from.
fn current_anim_set(this: u32) -> u32 {
    gxmixer::get_anim_set(this + MIXER)
}

/// The view `this`'s own `dirToSet` (vtable `+0x80`) picks for `direction`, and whether it is mirrored.
unsafe fn view_for(this: u32, direction: u32) -> (u32, u8) {
    let dir_to_set: unsafe extern "thiscall" fn(u32, u32, *mut u8, u32, u32) -> u32 = unsafe { virtual_method(this, VTABLE_DIR_TO_SET) };
    let mut mirrored = 0u8;
    let view = unsafe { dir_to_set(this, direction, &mut mirrored, current_anim_set(this), 0) };
    (view, mirrored)
}

/// `BFEntity::setDirection` (`0x4403ea`): stores `direction` (`-1` leaves the entity alone) and selects the matching
/// view in the mixer.
pub(crate) unsafe fn set_direction(this: u32, direction: u32) {
    if direction == u32::MAX {
        return;
    }
    unsafe {
        write(this + ROTATION, direction);
        let (view, mirrored) = view_for(this, direction);
        gxmixer::set_set(this + MIXER, view, mirrored);
    }
}

/// The height above the terrain of the world position at `position`.
fn height_above_terrain(map: u32, position: u32) -> i32 {
    unsafe { GET_HEIGHT_ABOVE_TERRAIN.hooked()(map as *const u32, position as *const glam::IVec3) }
}

/// `BFEntity::setWorldPos` (`0x410141`): moves the entity to `position` and refreshes its height above the terrain.
pub(crate) unsafe fn set_world_pos(this: u32, position: u32) {
    let [x, y, z] = get_from_memory::<[i32; 3]>(position);
    unsafe {
        write(this + POSITION, x);
        write(this + POSITION + 4, y);
        write(this + POSITION + 8, z);
    }
    if let Some(map) = world_map() {
        unsafe { write(this + HEIGHT_ABOVE_TERRAIN, height_above_terrain(map, position)) };
    }
}

/// The virtual (screen) position of the world position `position`, written to the entity's cache.
unsafe fn cache_virtual_position(this: u32, map: u32, position: u32) {
    let mut virtual_position = [0i32; 3];
    unsafe { WORLD_TO_VIRTUAL.hooked()(map as *const u32, virtual_position.as_mut_ptr(), position as *const i32) };
    for (axis, value) in virtual_position.into_iter().enumerate() {
        unsafe { write(this + VIRTUAL_POSITION + axis as u32 * 4, value) };
    }
}

/// `BFEntity::snapToGrid` (`0x505763`): moves the entity to the point of its footprint's grid that its position is
/// nearest, keeping its height above the terrain. A footprint of one unit snaps to the centre of the quadrant the
/// position is in; a larger one to the tile corner or tile centre, by the footprint's parity.
pub(crate) unsafe fn snap_to_grid(this: u32) {
    let Some(map) = world_map() else { return };
    let [x, y, z] = get_from_memory::<[i32; 3]>(this + POSITION);
    let tile = [world_to_tile(x), world_to_tile(y), z >> 4];
    let quadrant_centre = |offset: i32| ((offset % TILE_WIDTH) / HALF_TILE) * HALF_TILE + HALF_TILE / 2;
    let [width, depth, _] = unsafe { footprint_of(this) };
    let local = |footprint: i32, offset: i32| match footprint {
        1 => quadrant_centre(offset),
        _ if (footprint / 2) % 2 != 0 => HALF_TILE,
        _ => 0,
    };
    let local_position = [local(width, x), local(depth, y), 0];

    let mut world = [0i32; 3];
    unsafe { TILE_TO_WORLD.hooked()(map as *const u32, world.as_mut_ptr(), tile.as_ptr(), local_position.as_ptr()) };
    world[2] = world[2].wrapping_add(read_i32(this + HEIGHT_ABOVE_TERRAIN));
    unsafe {
        cache_virtual_position(this, map, world.as_ptr() as u32);
        set_world_pos(this, world.as_ptr() as u32);
    }
}

/// `BFEntity::validatePosition` (`0x40ffc2`): when `snap` and the entity has a tile, puts its height on the terrain
/// (plus its height above the terrain unless it snaps to the ground); then reselects the facing's view and refreshes
/// the cached virtual position.
pub(crate) unsafe fn validate_position(this: u32, snap: bool) {
    let Some(map) = world_map() else { return };
    let tile = unsafe { get_tile(this) };
    if tile != 0 && snap {
        let [x, y, z] = get_from_memory::<[i32; 3]>(this + POSITION);
        let in_tile = [x % TILE_WIDTH, y % TILE_WIDTH, if z < 0 { z % LEVEL_HEIGHT + LEVEL_HEIGHT } else { z % LEVEL_HEIGHT }];
        let snaps_to_ground: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_IS_SNAP_TO_GROUND) };
        let elevation = unsafe { GET_LOCAL_ELEVATION.hooked()(tile as *const u32, in_tile.as_ptr() as *const glam::IVec3) };
        let base = elevation.wrapping_add(read_i32(tile + TILE_ELEVATION).wrapping_mul(LEVEL_HEIGHT));
        let height = if low_byte_bool(unsafe { snaps_to_ground(this) }) { base } else { base.wrapping_add(read_i32(this + HEIGHT_ABOVE_TERRAIN)) };
        unsafe { write(this + POSITION + 8, height) };
    }
    unsafe {
        let (view, mirrored) = view_for(this, read(this + ROTATION));
        gxmixer::set_set(this + MIXER, view, mirrored);
        cache_virtual_position(this, map, this + POSITION);
        write(this + FIELD_130, 0u32);
    }
}

/// `BFEntity::forceAnim` (`0x485580`): makes the entity's animation `name` (the string object it points to) the
/// whole base of its mixer. False when the name is empty or the entity has no such animation.
pub(crate) unsafe fn force_anim(this: u32, name: u32) -> bool {
    if read_i32(name + 4) == read_i32(name) {
        return false;
    }
    let anim = unsafe { leaves::find_anim(this, name as *const c_void) } as u32;
    if anim == 0 {
        return false;
    }
    with_link_vector(anim, 0, |links| unsafe {
        write(this + LINKS_CHANGED, 1u8);
        MIXER_SET_BASE.original()((this + MIXER) as *const u32, links as *const i32, 1);
    });
    true
}

/// `BFEntity::updateAnimation` (`0x434899`): advances the mixer by `step`, stopping on the last frame when the entity
/// stops at the end.
pub(crate) unsafe fn update_animation(this: u32, step: u32) {
    let stop_at_end = get_from_memory::<u8>(this + STOP_AT_END);
    unsafe { gxmixer::update(this + MIXER, step as i32, stop_at_end as i8) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(DIR_TO_SET)]
    unsafe extern "thiscall" fn dir_to_set_detour(this: *const u32, direction: u32, mirrored: *const bool, anim_set: *const u32, rotation: *const u32) -> u32 {
        unsafe { dir_to_set(this as u32, direction, mirrored as *mut u8, anim_set as u32, rotation as u32) }
    }

    #[detour(SET_DIRECTION)]
    unsafe extern "thiscall" fn set_direction_detour(this: *const u32, direction: u32) {
        unsafe { set_direction(this as u32, direction) }
    }

    #[detour(SET_WORLD_POS)]
    unsafe extern "thiscall" fn set_world_pos_detour(this: *const u32, position: *const glam::IVec3) {
        unsafe { set_world_pos(this as u32, position as u32) }
    }

    #[detour(SNAP_TO_GRID)]
    unsafe extern "thiscall" fn snap_to_grid_detour(this: *const u32) {
        unsafe { snap_to_grid(this as u32) }
    }

    #[detour(VALIDATE_POSITION)]
    unsafe extern "thiscall" fn validate_position_detour(this: *const u32, snap: bool) {
        unsafe { validate_position(this as u32, snap) }
    }

    #[detour(FORCE_ANIM)]
    unsafe extern "thiscall" fn force_anim_detour(this: *const u32, name: *const u32) -> bool {
        unsafe { force_anim(this as u32, name as u32) }
    }

    #[detour(UPDATE_ANIMATION)]
    unsafe extern "thiscall" fn update_animation_detour(this: *const u32, step: u32) {
        unsafe { update_animation(this as u32, step) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn dir_to_set(this: u32, direction: u32, mirrored: *mut u8, anim_set: u32, rotation: u32) -> u32 {
            unsafe { super::DIR_TO_SET_DETOUR.call(this as *const u32, direction, mirrored as *const bool, anim_set as *const u32, rotation as *const u32) }
        }
        pub(crate) fn set_direction(this: u32, direction: u32) {
            unsafe { super::SET_DIRECTION_DETOUR.call(this as *const u32, direction) }
        }
        pub(crate) fn set_world_pos(this: u32, position: u32) {
            unsafe { super::SET_WORLD_POS_DETOUR.call(this as *const u32, position as *const glam::IVec3) }
        }
        pub(crate) fn snap_to_grid(this: u32) {
            unsafe { super::SNAP_TO_GRID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn validate_position(this: u32, snap: bool) {
            unsafe { super::VALIDATE_POSITION_DETOUR.call(this as *const u32, snap) }
        }
        pub(crate) fn force_anim(this: u32, name: u32) -> bool {
            unsafe { super::FORCE_ANIM_DETOUR.call(this as *const u32, name as *const u32) }
        }
        pub(crate) fn update_animation(this: u32, step: u32) {
            unsafe { super::UPDATE_ANIMATION_DETOUR.call(this as *const u32, step) }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentity orientation detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
