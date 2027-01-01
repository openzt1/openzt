//! `BFEntity`'s field readers and writers, and the one-call forwards to its type.
//!
//! Every function is a read or write at a fixed offset of the entity or of its `BFEntityType` (`+0x128`), or a
//! single forwarded call. Vanilla dereferences the type unconditionally; the readers here answer `0` for an
//! entity with no type. The `+0x13c..+0x146` flag bytes are written as bytes.
//!
//! `isWalkableBy` (`0x4147fd`) ends `CALL [type_vtable + 0x40]; RET 4`, so it returns the type's `EAX`.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfentity::{
        CALC_SHADOW_WORLD_POSITION, FIND_ANIM, FIND_SOUND, GET_DEPTH, GET_ENTITY_TYPE, GET_HEIGHT, GET_ICON_ANIM, GET_ICON_ZOOM, GET_IDLE_ANIM, IS_REMOVED, IS_REMOVED_UNDO,
        IS_SNAP_TO_GROUND, IS_WALKABLE, IS_WALKABLE_BY, SET_DRAW_DITHERED, SET_IS_REMOVED, SET_SELECTED, SET_STOP_AT_END, SET_VISIBLE,
    },
    bfentitytype::{FIND_ANIM as TYPE_FIND_ANIM, FIND_SOUND as TYPE_FIND_SOUND},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{read, write, ENTITY_TYPE, POSITION, VTABLE_GET_IDLE_ANIM};
use crate::util::virtual_method;

const TYPE_VTABLE_IS_WALKABLE_BY: u32 = 0x40;

const DRAW_DITHERED_COLOR: u32 = 0x134;
const SELECTED: u32 = 0x141;
const REMOVED: u32 = crate::bfentity::REMOVED;
const REMOVED_UNDO: u32 = 0x13d;
const VISIBLE: u32 = crate::bfentity::VISIBLE;
const SNAP_TO_GROUND: u32 = 0x140;
const DRAW_DITHERED: u32 = 0x144;
const STOP_AT_END: u32 = 0x146;

const TYPE_WALKABLE: u32 = 0x56;
const TYPE_ICON_ZOOM: u32 = 0x50;
const TYPE_HEIGHT: u32 = 0x64;
const TYPE_DEPTH: u32 = 0x68;
const TYPE_IDLE_ANIM: u32 = 0xb0;

unsafe fn read_byte(address: u32) -> u8 {
    unsafe { (address as *const u8).read_volatile() }
}

/// The word at `offset` of the entity's type, or `0` when the entity has none.
unsafe fn type_word(this: u32, offset: u32) -> u32 {
    let entity_type = unsafe { read(this + ENTITY_TYPE) };
    if entity_type == 0 { 0 } else { unsafe { read(entity_type + offset) } }
}

/// `BFEntity::isWalkable` (`0x40fbbd`): the type's walkable byte.
pub(crate) unsafe fn is_walkable(this: u32) -> bool {
    let entity_type = unsafe { read(this + ENTITY_TYPE) };
    entity_type != 0 && unsafe { read_byte(entity_type + TYPE_WALKABLE) } != 0
}

/// `BFEntity::isWalkableBy` (`0x4147fd`): the type's own `isWalkableBy` (vtable `+0x40`) for `other`; `0` with no type.
pub(crate) unsafe fn is_walkable_by(this: u32, other: u32) -> u32 {
    let entity_type = unsafe { read(this + ENTITY_TYPE) };
    if entity_type == 0 {
        return 0;
    }
    let walkable_by: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_IS_WALKABLE_BY) };
    unsafe { walkable_by(entity_type, other) }
}

/// `BFEntity::setDrawDithered` (`0x41028c`).
pub(crate) unsafe fn set_draw_dithered(this: u32, dithered: u8, color: u32) {
    unsafe {
        write(this + DRAW_DITHERED, dithered);
        write(this + DRAW_DITHERED_COLOR, color);
    }
}

/// `BFEntity::setIsRemoved` (`0x41e0d9`): the removed byte and its undo byte.
pub(crate) unsafe fn set_is_removed(this: u32, removed: u8, removed_undo: u8) {
    unsafe {
        write(this + REMOVED, removed);
        write(this + REMOVED_UNDO, removed_undo);
    }
}

/// `BFEntity::isRemoved` (`0x4348b0`).
pub(crate) unsafe fn is_removed(this: u32) -> u8 {
    unsafe { read_byte(this + REMOVED) }
}

/// `BFEntity::isRemovedUndo` (`0x41e1b5`).
pub(crate) unsafe fn is_removed_undo(this: u32) -> u8 {
    unsafe { read_byte(this + REMOVED_UNDO) }
}

/// `BFEntity::setVisible` (`0x41e0f0`).
pub(crate) unsafe fn set_visible(this: u32, visible: u8) {
    unsafe { write(this + VISIBLE, visible) };
}

/// `BFEntity::setStopAtEnd` (`0x434aca`).
pub(crate) unsafe fn set_stop_at_end(this: u32, stop: u8) {
    unsafe { write(this + STOP_AT_END, stop) };
}

/// `BFEntity::setSelected` (`0x4ee29a`).
pub(crate) unsafe fn set_selected(this: u32, selected: u8) {
    unsafe { write(this + SELECTED, selected) };
}

/// `BFEntity::getEntityType` (`0x4470e0`).
pub(crate) unsafe fn get_entity_type(this: u32) -> u32 {
    unsafe { read(this + ENTITY_TYPE) }
}

/// `BFEntity::getIconZoom` (`0x4440cc`).
pub(crate) unsafe fn get_icon_zoom(this: u32) -> u32 {
    unsafe { type_word(this, TYPE_ICON_ZOOM) }
}

/// `BFEntity::getHeight` (`0x498d30`).
pub(crate) unsafe fn get_height(this: u32) -> u32 {
    unsafe { type_word(this, TYPE_HEIGHT) }
}

/// `BFEntity::getDepth` (`0x5af392`); the tile argument is unused.
pub(crate) unsafe fn get_depth(this: u32) -> u32 {
    unsafe { type_word(this, TYPE_DEPTH) }
}

/// `BFEntity::getIdleAnim` (`0x5ff91c`); the flag argument is unused.
pub(crate) unsafe fn get_idle_anim(this: u32) -> u32 {
    unsafe { type_word(this, TYPE_IDLE_ANIM) }
}

/// `BFEntity::getIconAnim` (`0x5ff92b`): the entity's own `getIdleAnim` (vtable `+0x8c`) with `false`, so a subclass
/// override answers.
pub(crate) unsafe fn get_icon_anim(this: u32) -> u32 {
    let idle: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_IDLE_ANIM) };
    unsafe { idle(this, 0) }
}

/// `BFEntity::isSnapToGround` (`0x5ff936`).
pub(crate) unsafe fn is_snap_to_ground(this: u32) -> u8 {
    unsafe { read_byte(this + SNAP_TO_GROUND) }
}

/// `BFEntity::calcShadowWorldPosition` (`0x492def`): the entity's own x and y.
pub(crate) unsafe fn calc_shadow_world_position(this: u32, out_x: *mut u32, out_y: *mut u32) {
    unsafe {
        out_y.write(read(this + POSITION + 4));
        out_x.write(read(this + POSITION));
    }
}

/// `BFEntity::findAnim` (`0x410ffe`): the type's animation for the name in the string object `name` points to.
pub(crate) unsafe fn find_anim(this: u32, name: *const c_void) -> *const i8 {
    let characters = unsafe { *(name as *const *const i8) };
    unsafe { TYPE_FIND_ANIM.hooked()(read(this + ENTITY_TYPE) as *const u32, characters) }
}

/// `BFEntity::findSound` (`0x4408b4`).
pub(crate) unsafe fn find_sound(this: u32, name: *const c_void) -> *const i32 {
    let characters = unsafe { *(name as *const *const i8) };
    unsafe { TYPE_FIND_SOUND.hooked()(read(this + ENTITY_TYPE) as *const u32, characters) }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(IS_WALKABLE)]
    unsafe extern "thiscall" fn is_walkable_detour(this: *const u32) -> bool {
        unsafe { is_walkable(this as u32) }
    }

    #[detour(IS_WALKABLE_BY)]
    unsafe extern "thiscall" fn is_walkable_by_detour(this: *const u32, other: *const u32) -> u32 {
        unsafe { is_walkable_by(this as u32, other as u32) }
    }

    #[detour(SET_DRAW_DITHERED)]
    unsafe extern "thiscall" fn set_draw_dithered_detour(this: *const u32, dithered: bool, color: *const u32) {
        unsafe { set_draw_dithered(this as u32, dithered as u8, color as u32) }
    }

    #[detour(SET_IS_REMOVED)]
    unsafe extern "thiscall" fn set_is_removed_detour(this: *const u32, removed: bool, removed_undo: bool) {
        unsafe { set_is_removed(this as u32, removed as u8, removed_undo as u8) }
    }

    #[detour(IS_REMOVED)]
    unsafe extern "thiscall" fn is_removed_detour(this: *const u32) -> u8 {
        unsafe { is_removed(this as u32) }
    }

    #[detour(IS_REMOVED_UNDO)]
    unsafe extern "thiscall" fn is_removed_undo_detour(this: *const u32) -> u8 {
        unsafe { is_removed_undo(this as u32) }
    }

    #[detour(SET_VISIBLE)]
    unsafe extern "thiscall" fn set_visible_detour(this: *const u32, visible: bool) {
        unsafe { set_visible(this as u32, visible as u8) }
    }

    #[detour(SET_STOP_AT_END)]
    unsafe extern "thiscall" fn set_stop_at_end_detour(this: *const u32, stop: bool) {
        unsafe { set_stop_at_end(this as u32, stop as u8) }
    }

    #[detour(SET_SELECTED)]
    unsafe extern "thiscall" fn set_selected_detour(this: *const u32, selected: bool) {
        unsafe { set_selected(this as u32, selected as u8) }
    }

    #[detour(GET_ENTITY_TYPE)]
    unsafe extern "thiscall" fn get_entity_type_detour(this: *const u32) -> u32 {
        unsafe { get_entity_type(this as u32) }
    }

    #[detour(GET_ICON_ZOOM)]
    unsafe extern "thiscall" fn get_icon_zoom_detour(this: *const u32) -> u32 {
        unsafe { get_icon_zoom(this as u32) }
    }

    #[detour(GET_HEIGHT)]
    unsafe extern "thiscall" fn get_height_detour(this: *const u32) -> u32 {
        unsafe { get_height(this as u32) }
    }

    #[detour(GET_DEPTH)]
    unsafe extern "thiscall" fn get_depth_detour(this: *const u32, _tile: *const u32) -> u32 {
        unsafe { get_depth(this as u32) }
    }

    #[detour(GET_IDLE_ANIM)]
    unsafe extern "thiscall" fn get_idle_anim_detour(this: *const u32, _flag: bool) -> u32 {
        unsafe { get_idle_anim(this as u32) }
    }

    #[detour(GET_ICON_ANIM)]
    unsafe extern "thiscall" fn get_icon_anim_detour(this: *const u32) -> u32 {
        unsafe { get_icon_anim(this as u32) }
    }

    #[detour(IS_SNAP_TO_GROUND)]
    unsafe extern "thiscall" fn is_snap_to_ground_detour(this: *const u32) -> u8 {
        unsafe { is_snap_to_ground(this as u32) }
    }

    #[detour(CALC_SHADOW_WORLD_POSITION)]
    unsafe extern "thiscall" fn calc_shadow_world_position_detour(this: *const u32, out_x: *const i32, out_y: *const i32) {
        unsafe { calc_shadow_world_position(this as u32, out_x as *mut u32, out_y as *mut u32) }
    }

    #[detour(FIND_ANIM)]
    unsafe extern "thiscall" fn find_anim_detour(this: *const u32, name: *const c_void) -> *const i8 {
        unsafe { find_anim(this as u32, name) }
    }

    #[detour(FIND_SOUND)]
    unsafe extern "thiscall" fn find_sound_detour(this: *const u32, name: *const c_void) -> *const i32 {
        unsafe { find_sound(this as u32, name) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn is_walkable(this: u32) -> bool {
            unsafe { super::IS_WALKABLE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_walkable_by(this: u32, other: u32) -> u32 {
            unsafe { super::IS_WALKABLE_BY_DETOUR.call(this as *const u32, other as *const u32) }
        }
        pub(crate) fn set_draw_dithered(this: u32, dithered: bool, color: u32) {
            unsafe { super::SET_DRAW_DITHERED_DETOUR.call(this as *const u32, dithered, color as *const u32) }
        }
        pub(crate) fn set_is_removed(this: u32, removed: bool, removed_undo: bool) {
            unsafe { super::SET_IS_REMOVED_DETOUR.call(this as *const u32, removed, removed_undo) }
        }
        pub(crate) fn is_removed(this: u32) -> u8 {
            unsafe { super::IS_REMOVED_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_removed_undo(this: u32) -> u8 {
            unsafe { super::IS_REMOVED_UNDO_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_visible(this: u32, visible: bool) {
            unsafe { super::SET_VISIBLE_DETOUR.call(this as *const u32, visible) }
        }
        pub(crate) fn set_stop_at_end(this: u32, stop: bool) {
            unsafe { super::SET_STOP_AT_END_DETOUR.call(this as *const u32, stop) }
        }
        pub(crate) fn set_selected(this: u32, selected: bool) {
            unsafe { super::SET_SELECTED_DETOUR.call(this as *const u32, selected) }
        }
        pub(crate) fn get_entity_type(this: u32) -> u32 {
            unsafe { super::GET_ENTITY_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_icon_zoom(this: u32) -> u32 {
            unsafe { super::GET_ICON_ZOOM_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_height(this: u32) -> u32 {
            unsafe { super::GET_HEIGHT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_depth(this: u32, tile: u32) -> u32 {
            unsafe { super::GET_DEPTH_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn get_idle_anim(this: u32, flag: bool) -> u32 {
            unsafe { super::GET_IDLE_ANIM_DETOUR.call(this as *const u32, flag) }
        }
        pub(crate) fn get_icon_anim(this: u32) -> u32 {
            unsafe { super::GET_ICON_ANIM_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_snap_to_ground(this: u32) -> u8 {
            unsafe { super::IS_SNAP_TO_GROUND_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn calc_shadow_world_position(this: u32, out_x: *mut i32, out_y: *mut i32) {
            unsafe { super::CALC_SHADOW_WORLD_POSITION_DETOUR.call(this as *const u32, out_x, out_y) }
        }
        pub(crate) fn find_anim(this: u32, name: u32) -> u32 {
            unsafe { super::FIND_ANIM_DETOUR.call(this as *const u32, name as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn find_sound(this: u32, name: u32) -> u32 {
            unsafe { super::FIND_SOUND_DETOUR.call(this as *const u32, name as *const std::ffi::c_void) as u32 }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentity leaf detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
