//! `BFEntity`'s lifecycle: `init`, `initStatusVars`, `createName`, `getColorRepInfo`, `addToMap`, `removeFromMap`,
//! `morph` and `clearBSAndQueue`.
//!
//! - `init` resets the facing, the pending call and the name, runs the virtual `initStatusVars`, clears the selection
//!   and flags, and derives the entity's AI time slot (`+0x148`) from its id and `ZTAIMgr+0x124`. It does not advance
//!   the id counter; it reads it.
//! - `initStatusVars` resizes the colour-choice byte vector (`+0xfc`) to the type's colour-set count (`type+0x28..+0x2c`,
//!   twelve bytes per set) and picks one choice per set from the game RNG (`DAT_00638060`), one draw per set in order.
//! - `getColorRepInfo` copies each set's chosen colour into the type's current-colour array (`type+0x44`) and returns
//!   the array's owner (`type+0x34`).
//! - `addToMap` and `removeFromMap` register the entity with the world map; an entity covering more than four
//!   half-tile cells (`+0x150`) also asks the map to recalculate its draw order.
//!
//! The colour byte vector and the vector `findTypes` returns are vanilla allocations; they are grown, shrunk and freed
//! through vanilla (`vector<uchar>::insert_n`, `PoolVec`).
//!
//! ## Differences from vanilla
//! - An entity with no type, and a missing world manager or AI manager, are skipped where vanilla faults.
//! - A colour set with no choices writes `0` where vanilla divides by zero.

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfentity::{ADD_TO_MAP, CLEAR_BSAND_QUEUE, CREATE_NAME, GET_COLOR_REP_INFO, INIT, INIT_STATUS_VARS, MORPH, REMOVE_FROM_MAP},
    bfmap::{ADD_ENTITY, REMOVE_ENTITY},
    standalone::SET_NEEDS_ORDER_RECALCULATE,
    msvc_std_vectoruchar::INSERT_N as BYTE_VECTOR_INSERT,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{
    clear_bs, clear_queue,
    geometry::{footprint_of, world_manager, world_map},
    read, string_bytes, write, APP, APP_GUARD, APP_GUARD_INIT, BS_CALL, EXTRA_BYTES, GLOBAL_ZTAIMGR, ID, ID_BUCKET, ID_BUCKET_RESERVED, ENTITY_ID_COUNTER, ENTITY_TYPE, FLAG_13C,
    NAME_VECTOR, ROTATION,
};
use crate::{
    bfbehaviorset::clear_string,
    bfscriptmgr::RawString,
    pool_vec::PoolVec,
    util::{get_from_memory, virtual_method},
    vanilla_string::{c_string_bytes, VanillaString},
};

const VTABLE_CREATE_NAME: u32 = 0x20;
const VTABLE_SET_NAME: u32 = 0x1c;
const VTABLE_INIT_STATUS_VARS: u32 = 0x10c;
const VTABLE_NULLSUB: u32 = 0x110;
const VTABLE_SET_DRAW_DITHERED: u32 = 0xd0;

const TYPE_VTABLE_LOAD_DATA: u32 = 0x10;
const TYPE_VTABLE_GET_CLASS: u32 = 0x14;
const TYPE_VTABLE_NAME_ID: u32 = 0x20;
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;

/// The type's colour sets: a vector of twelve-byte entries, each a `vector<uint>` of the colours one set offers.
const TYPE_COLOR_SETS: u32 = 0x28;
const COLOR_SET_SIZE: i32 = 12;
/// The type's current colour array and the object `getColorRepInfo` returns.
const TYPE_CURRENT_COLORS: u32 = 0x44;
const TYPE_COLOR_REP_INFO: u32 = 0x34;
const TYPE_FIND_ARG_NEW: u32 = 0x98;
const TYPE_FIND_ARG_OLD: u32 = 0xa4;

const SELECTED: u32 = 0x141;
const FOOTPRINT_AREA: u32 = 0x150;
/// Footprints larger than this many cells change the draw order when the entity enters or leaves the map.
const ORDER_RECALCULATE_AREA: i32 = 4;

/// `DAT_00638084`'s address: the NUL-terminated default name that `addToMap` replaces.
const DEFAULT_NAME: u32 = 0x0063_8084;
/// The game's `rand` state.
const GAME_RNG: u32 = 0x0063_8060;
/// The scratch buffer size `createName` loads the type's name string into (vanilla uses 512 bytes).
const NAME_BUFFER_SIZE: usize = 2048;

fn read_i32(address: u32) -> i32 {
    unsafe { read(address) as i32 }
}

fn entity_type_of(this: u32) -> u32 {
    unsafe { read(this + ENTITY_TYPE) }
}

/// `BFEntity::init` (`0x41281b`): `flag` is unused. Resets the facing to `4`, empties the pending call and the name,
/// runs the entity's own `initStatusVars` and `nullsub` slots, clears the selected and `+0x13c` bytes, runs its
/// `setDrawDithered(false, null)`, takes the global entity id when the entity has a type, and derives the time slot.
pub(crate) unsafe fn init(this: u32) {
    unsafe {
        write(this + ROTATION, 4u32);
        clear_string((this + BS_CALL) as *const RawString);
        write(this + BS_CALL + 0xc, 1u8);
        clear_string((this + NAME_VECTOR) as *const RawString);

        let init_status_vars: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(this, VTABLE_INIT_STATUS_VARS);
        init_status_vars(this);
        let nullsub: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(this, VTABLE_NULLSUB);
        nullsub(this, 0, 0);
        write(this + SELECTED, 0u8);
        write(this + FLAG_13C, 0u8);
        let set_draw_dithered: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = virtual_method(this, VTABLE_SET_DRAW_DITHERED);
        set_draw_dithered(this, 0, 0);

        if entity_type_of(this) != 0 {
            write(this + ID, read(ENTITY_ID_COUNTER));
        }
        let manager = read(GLOBAL_ZTAIMGR);
        let modulus = if manager == 0 { 0 } else { read_i32(manager + super::AIMGR_ID_MODULUS) };
        if modulus > 0 {
            write(this + ID_BUCKET_RESERVED, 0u32);
            write(this + ID_BUCKET, (read_i32(this + ID)).wrapping_rem(modulus) as u32);
        } else {
            write(this + ID_BUCKET, 0u32);
            write(this + ID_BUCKET_RESERVED, 0u32);
        }
    }
}

/// One advance of the game's `rand`: the next 15-bit value.
pub(crate) unsafe fn game_rand() -> u32 {
    unsafe {
        let seed = read(GAME_RNG).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        write(GAME_RNG, seed);
        (seed >> 16) & 0x7fff
    }
}

/// `BFEntity::initStatusVars` (`0x4128e0`): resizes the colour-choice vector (`+0xfc`) to the type's set count, zero
/// filling new entries, then sets each entry to a random choice among its set's colours.
pub(crate) unsafe fn init_status_vars(this: u32) {
    let entity_type = entity_type_of(this);
    if entity_type == 0 {
        return;
    }
    unsafe {
        let sets = read(entity_type + TYPE_COLOR_SETS);
        let count = (read_i32(entity_type + TYPE_COLOR_SETS + 4).wrapping_sub(sets as i32) / COLOR_SET_SIZE) as u32;
        let (begin, end) = (read(this + EXTRA_BYTES), read(this + EXTRA_BYTES + 4));
        let size = end.wrapping_sub(begin);
        if count < size {
            write(this + EXTRA_BYTES + 4, begin.wrapping_add(count));
        } else {
            let zero = 0u8;
            BYTE_VECTOR_INSERT.original()((this + EXTRA_BYTES) as *const u8, end as *const u32, count.wrapping_sub(size) as *const u32, std::ptr::from_ref(&zero).cast());
        }

        for index in 0..count {
            let set = read(entity_type + TYPE_COLOR_SETS) + index * COLOR_SET_SIZE as u32;
            let choices = (read_i32(set + 4).wrapping_sub(read_i32(set)) >> 2) as u32;
            let roll = game_rand();
            let choice = if choices == 0 { 0 } else { roll % choices };
            write(read(this + EXTRA_BYTES) + index, choice as u8);
        }
    }
}

/// `BFEntity::getColorRepInfo` (`0x433fbd`): writes each colour set's chosen colour into the type's current-colour
/// array and returns the type's `+0x34` address; `0` for an entity with no type.
pub(crate) unsafe fn get_color_rep_info(this: u32) -> u32 {
    let entity_type = entity_type_of(this);
    if entity_type == 0 {
        return 0;
    }
    unsafe {
        let count = read_i32(this + EXTRA_BYTES + 4).wrapping_sub(read_i32(this + EXTRA_BYTES));
        for index in 0..count.max(0) as u32 {
            let choice = get_from_memory::<u8>(read(this + EXTRA_BYTES) + index) as u32;
            let set = read(entity_type + TYPE_COLOR_SETS) + index * COLOR_SET_SIZE as u32;
            let colour = read(read(set) + choice * 4);
            write(read(entity_type + TYPE_CURRENT_COLORS) + index * 4, colour);
        }
    }
    entity_type + TYPE_COLOR_REP_INFO
}

/// `BFEntity::createName` (`0x41e84f`): loads the type's name string (`type` vtable `+0x20` answers its id) and
/// hands it to the entity's own `setName`.
pub(crate) unsafe fn create_name(this: u32) {
    let entity_type = entity_type_of(this);
    if entity_type == 0 {
        return;
    }
    unsafe {
        let name_id: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(entity_type, TYPE_VTABLE_NAME_ID);
        let id = name_id(entity_type);
        if read(APP_GUARD) == 0 {
            write(APP_GUARD, APP_GUARD_INIT);
        }
        let mut buffer = [0u8; NAME_BUFFER_SIZE];
        LOAD_STRING.hooked()(APP as *const u32, id as *const u32, buffer.as_mut_ptr());
        let length = buffer.iter().position(|&byte| byte == 0).unwrap_or(NAME_BUFFER_SIZE - 1);
        let name = VanillaString::from_bytes(&buffer[..length]);
        let set_name: unsafe extern "thiscall" fn(u32, *const u32) = virtual_method(this, VTABLE_SET_NAME);
        set_name(this, name.as_ptr());
    }
}

/// `BFEntity::addToMap` (`0x4f421f`): gives an entity still carrying the default name a real one (`createName`),
/// records its footprint area (`+0x150`), asks for a draw-order recalculation when the area is over four, and adds it
/// to the world map. False when the map refuses it, or there is no world.
pub(crate) unsafe fn add_to_map(this: u32) -> bool {
    unsafe {
        if string_bytes(read(this + NAME_VECTOR), read(this + NAME_VECTOR + 4)) == c_string_bytes(DEFAULT_NAME) {
            let create_name: unsafe extern "thiscall" fn(u32) = virtual_method(this, VTABLE_CREATE_NAME);
            create_name(this);
        }
        let [width, depth, _] = footprint_of(this);
        write(this + FOOTPRINT_AREA, depth.wrapping_mul(width) as u32);
        if read_i32(this + FOOTPRINT_AREA) > ORDER_RECALCULATE_AREA {
            SET_NEEDS_ORDER_RECALCULATE.original()(1);
        }
        match world_map() {
            Some(map) => ADD_ENTITY.hooked()(map as *const u32, this as *const i32),
            None => false,
        }
    }
}

/// `BFEntity::removeFromMap` (`0x5ff9eb`): asks for a draw-order recalculation when the entity's footprint area is over
/// four, then removes it from the world map.
pub(crate) unsafe fn remove_from_map(this: u32) {
    let Some(map) = world_map() else { return };
    unsafe {
        if read_i32(this + FOOTPRINT_AREA) > ORDER_RECALCULATE_AREA {
            SET_NEEDS_ORDER_RECALCULATE.original()(1);
        }
        REMOVE_ENTITY.hooked()(map as *const u32, this);
    }
}

/// The class name of `entity_type` (its vtable `+0x14` answers a `{begin, end}` string).
unsafe fn class_name(entity_type: u32) -> (u32, Vec<u8>) {
    unsafe {
        let get_class: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(entity_type, TYPE_VTABLE_GET_CLASS);
        let class = get_class(entity_type);
        (class, string_bytes(read(class), read(class + 4)))
    }
}

/// `BFEntity::morph` (`0x4865c4`): when `new_type` is of the same class as the entity's type, makes it the entity's
/// type (`replace`) or, when not replacing, the first type the world manager's `findTypes` offers for that class
/// with the two types' find arguments (`+0x98` of the new, `+0xa4` of the old); then renames the entity, loads the new
/// type's data and runs the entity's `nullsub` slot. A different class changes nothing.
pub(crate) unsafe fn morph(this: u32, new_type: u32, replace: bool) {
    let old_type = entity_type_of(this);
    if old_type == 0 || new_type == 0 {
        return;
    }
    unsafe {
        let (old_class, old_name) = class_name(old_type);
        let (_, new_name) = class_name(new_type);
        if old_name != new_name {
            return;
        }
        if replace {
            write(this + ENTITY_TYPE, new_type);
        } else {
            let world = world_manager();
            if world != 0 {
                type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], u32, u32, u32) -> *const [u32; 3];
                let find_types: FindTypes = virtual_method(world, WORLD_VTABLE_FIND_TYPES);
                let mut found = PoolVec::four_byte_elements();
                find_types(world, found.out_pointer(), old_class, new_type + TYPE_FIND_ARG_NEW, entity_type_of(this) + TYPE_FIND_ARG_OLD);
                if found.end().wrapping_sub(found.begin()) >> 2 != 0 {
                    write(this + ENTITY_TYPE, read(found.begin()));
                }
            }
        }
        let create_name: unsafe extern "thiscall" fn(u32) = virtual_method(this, VTABLE_CREATE_NAME);
        create_name(this);
        let load_data: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(new_type, TYPE_VTABLE_LOAD_DATA);
        load_data(new_type);
        let nullsub: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(this, VTABLE_NULLSUB);
        nullsub(this, 0, 0);
    }
}

/// `BFEntity::clearBSAndQueue` (`0x427627`): `clearBS`, then `clearQueue`'s work; answers `1`.
pub(crate) unsafe fn clear_bs_and_queue(this: u32) -> u32 {
    unsafe {
        clear_bs(this);
        clear_queue(this);
    }
    1
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_detour(this: *const u32, _flag: bool) {
        unsafe { init(this as u32) }
    }

    #[detour(INIT_STATUS_VARS)]
    unsafe extern "thiscall" fn init_status_vars_detour(this: *const u32) {
        unsafe { init_status_vars(this as u32) }
    }

    #[detour(CREATE_NAME)]
    unsafe extern "thiscall" fn create_name_detour(this: *const u32) {
        unsafe { create_name(this as u32) }
    }

    #[detour(GET_COLOR_REP_INFO)]
    unsafe extern "thiscall" fn get_color_rep_info_detour(this: *const u32) -> i32 {
        unsafe { get_color_rep_info(this as u32) as i32 }
    }

    #[detour(ADD_TO_MAP)]
    unsafe extern "thiscall" fn add_to_map_detour(this: *const u32) -> bool {
        unsafe { add_to_map(this as u32) }
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map_detour(this: *const u32, _flag: bool) {
        unsafe { remove_from_map(this as u32) }
    }

    #[detour(MORPH)]
    unsafe extern "thiscall" fn morph_detour(this: *const u32, new_type: *const u32, replace: bool) {
        unsafe { morph(this as u32, new_type as u32, replace) }
    }

    #[detour(CLEAR_BSAND_QUEUE)]
    unsafe extern "thiscall" fn clear_bs_and_queue_detour(this: *const u32) -> u32 {
        unsafe { clear_bs_and_queue(this as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn init(this: u32) {
            unsafe { super::INIT_DETOUR.call(this as *const u32, false) };
        }
        pub(crate) fn init_status_vars(this: u32) {
            unsafe { super::INIT_STATUS_VARS_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn create_name(this: u32) {
            unsafe { super::CREATE_NAME_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_color_rep_info(this: u32) -> u32 {
            unsafe { super::GET_COLOR_REP_INFO_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn add_to_map(this: u32) -> bool {
            unsafe { super::ADD_TO_MAP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_from_map(this: u32) {
            unsafe { super::REMOVE_FROM_MAP_DETOUR.call(this as *const u32, false) }
        }
        pub(crate) fn morph(this: u32, new_type: u32, replace: bool) {
            unsafe { super::MORPH_DETOUR.call(this as *const u32, new_type as *const u32, replace) }
        }
        pub(crate) fn clear_bs_and_queue(this: u32) -> u32 {
            unsafe { super::CLEAR_BSAND_QUEUE_DETOUR.call(this as *const u32) }
        }
    }
}

pub(super) fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentity lifecycle detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
