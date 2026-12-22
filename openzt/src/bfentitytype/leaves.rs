//! `BFEntityType`'s leaf methods: icon-name accessors, the user-type id helpers, `getUserData`, `setAvailable`,
//! `isWalkableBy`, `getBaseAnim` and `setCharacteristic`.
//!
//! The type is read and written in place at its vanilla offsets (style 1): every access is a volatile read or
//! write at an `offset_of!` offset, never a reference.
//!
//! User-type ids: ids in `19000..=21999` are user types, and so are ids that land there after subtracting `G`
//! (the variable `GLOBAL_VAL_30000`, read on every call) or `55000`.
//!
//! ## Differences from vanilla
//! - `getIconName`: an out-of-range index or a null vector returns `0` (vanilla reads past the vector).
//! - `getUserData`: a null `usedThoughts` pointer returns the no-data fallback (vanilla dereferences it).
//! - `isWalkableBy`: a non-null `other` with a null type behaves like a null `other`; the upper three bytes of
//!   the return are zero (vanilla leaves them undefined; every caller tests `AL` only).
//! - `getBaseAnim`: a null animations config or an empty key list returns null (vanilla dereferences both).

use openzt_detour::generated::{
    bfanimcache::FIND_ANIM as CACHE_FIND_ANIM,
    bfentitytype::{
        FIND_ANIM as TYPE_FIND_ANIM, GET_ANIMATIONS_AIFILE, GET_BASE_ANIM, IS_CAST_CLASS, IS_CLASS, GET_BASE_USER_ID, GET_ICON_NAME, GET_USER_DATA, GET_USER_DATA_INDEX, IS_USER_TYPE, IS_USER_TYPE_ID, IS_WALKABLE_BY, NUM_ICONS,
        SET_AVAILABLE, SET_CHARACTERISTIC,
    },
    poolalloc::DEALLOCATE as POOL_DEALLOCATE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::base::BFEntityType;
use super::config::own_config;
use crate::vanilla_string::objects_equal;
use crate::bfentity::ENTITY_TYPE;
use crate::bfunit::bfunit_offsets::MOVE_MODE as UNIT_MOVE_MODE;
use crate::globals::get_module_base;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::ztunit::UNIT_TYPE_TAG_RVA;

const ICON_NAMES: u32 = std::mem::offset_of!(BFEntityType, icon_names) as u32;
const ANIM_TABLE: u32 = std::mem::offset_of!(BFEntityType, anim_table) as u32;
const ANIM_SECTION: u32 = std::mem::offset_of!(BFEntityType, anim_section) as u32;
const AVAILABLE_AT_STARTUP: u32 = std::mem::offset_of!(BFEntityType, available_at_startup) as u32;
const USER_DATA: u32 = std::mem::offset_of!(BFEntityType, user_data) as u32;
const WALKABLE: u32 = std::mem::offset_of!(BFEntityType, walkable) as u32;
const WALKABLE_BY_TALL: u32 = std::mem::offset_of!(BFEntityType, walkable_by_tall) as u32;
const IS_TALL: u32 = std::mem::offset_of!(BFEntityType, is_tall) as u32;

const VTABLE_NUM_ICONS: u32 = 0x00;
const VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const VTABLE_GET_NAME_ID: u32 = 0x20;
const VTABLE_GET_ANIMATIONS_AI_FILE: u32 = 0x30;

/// `GLOBAL_VAL_30000`: the base added to ids of user types from the second range.
const USER_TYPE_ID_BASE_RVA: u32 = 0x0023_8090;
/// `DAT_00638084`: the address `getUserData` returns when there is nothing to return.
const NO_USER_DATA_RVA: u32 = 0x0023_8084;

const USER_TYPE_FIRST: i32 = 19000;
const USER_TYPE_LAST: i32 = 21999;
const USER_TYPE_SECOND_RANGE_OFFSET: i32 = 55000;

const USED_THOUGHTS_KIND: u32 = 4;
const GENERATION_SHIFT: u32 = 24;

unsafe fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

unsafe fn read_u8(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn user_type_id_base() -> i32 {
    get_from_memory::<i32>(module_address(USER_TYPE_ID_BASE_RVA))
}

fn in_user_range(value: i32) -> bool {
    (USER_TYPE_FIRST..=USER_TYPE_LAST).contains(&value)
}

/// `BFEntityType::isUserTypeID` for a given `G`.
pub(crate) fn is_user_type_id_with(id: i32, base: i32) -> bool {
    let shifted = id.wrapping_sub(base) as u32;
    in_user_range(id) || (USER_TYPE_FIRST as u32..=USER_TYPE_LAST as u32).contains(&shifted) || in_user_range(id.wrapping_sub(USER_TYPE_SECOND_RANGE_OFFSET))
}

/// `BFEntityType::getBaseUserID` for a given `G`.
pub(crate) fn base_user_id_with(id: i32, base: i32) -> i32 {
    if id > USER_TYPE_SECOND_RANGE_OFFSET {
        id.wrapping_sub(USER_TYPE_SECOND_RANGE_OFFSET)
    } else if id > base {
        id.wrapping_sub(base)
    } else {
        id
    }
}

/// `BFEntityType::getUserDataIndex` for a given `G`.
pub(crate) fn user_data_index_with(id: u32, base: i32) -> u8 {
    if id & 0xff00_0000 != 0 {
        4
    } else if (id as i32) > USER_TYPE_SECOND_RANGE_OFFSET {
        2
    } else {
        (base < id as i32) as u8
    }
}

/// `BFEntityType::isUserTypeID` (`0x404cb4`).
pub(crate) fn is_user_type_id(id: i32) -> bool {
    is_user_type_id_with(id, user_type_id_base())
}

/// `BFEntityType::getBaseUserID` (`0x5fe25c`).
pub(crate) fn get_base_user_id(id: i32) -> i32 {
    base_user_id_with(id, user_type_id_base())
}

/// `BFEntityType::getUserDataIndex` (`0x5fe27a`).
pub(crate) fn get_user_data_index(id: u32) -> u8 {
    user_data_index_with(id, user_type_id_base())
}

/// `BFEntityType::numIcons` (`0x4e9e68`): the element count of the icon-name vector.
pub(crate) unsafe fn num_icons(this: u32) -> i32 {
    let (begin, end) = unsafe { (read_u32(this + ICON_NAMES), read_u32(this + ICON_NAMES + 4)) };
    (end.wrapping_sub(begin) as i32) >> 2
}

/// `BFEntityType::getIconName` (`0x4e9e74`): vanilla calls the type's own `numIcons` (vtable `+0x0`) and discards it, so
/// that call is kept for a subclass override.
pub(crate) unsafe fn get_icon_name(this: u32, index: i32) -> u32 {
    let virtual_num_icons: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(this, VTABLE_NUM_ICONS) };
    unsafe { virtual_num_icons(this) };
    let (begin, end) = unsafe { (read_u32(this + ICON_NAMES), read_u32(this + ICON_NAMES + 4)) };
    if begin == 0 || (index as u32) >= end.wrapping_sub(begin) >> 2 {
        return 0;
    }
    unsafe { read_u32(begin + index as u32 * 4) }
}

/// `BFEntityType::isUserType` (`0x4055e2`): whether the type's own `getNameID` (vtable `+0x20`) is a user-type id.
pub(crate) unsafe fn is_user_type(this: u32) -> bool {
    let name_id: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(this, VTABLE_GET_NAME_ID) };
    is_user_type_id(unsafe { name_id(this) })
}

/// `BFEntityType::setAvailable` (`0x5a111d`): user types are always available at startup.
pub(crate) unsafe fn set_available(this: u32, available: bool) {
    let value = unsafe { is_user_type(this) } || available;
    save_to_memory::<u8>(this + AVAILABLE_AT_STARTUP, value as u8);
}

/// `BFEntityType::getUserData` (`0x5fe1ea`): the `kind`th word of the user-data block, or for kind 4 the used-thoughts
/// string picked by the generation byte of `param2`. Returns an address, `DAT_00638084`, when there is nothing.
pub(crate) unsafe fn get_user_data(this: u32, kind: u32, param2: i32) -> u32 {
    let fallback = module_address(NO_USER_DATA_RVA);
    let block = unsafe { read_u32(this + USER_DATA) };
    if block == 0 || kind > USED_THOUGHTS_KIND {
        return fallback;
    }
    if kind < USED_THOUGHTS_KIND {
        return unsafe { read_u32(block + (kind + 1) * 4) };
    }
    let vector = unsafe { read_u32(block) };
    if vector == 0 {
        return fallback;
    }
    let (begin, end) = unsafe { (read_u32(vector), read_u32(vector + 4)) };
    let count = (end.wrapping_sub(begin) as i32) >> 2;
    if count == 0 {
        return fallback;
    }
    let mut index = (param2 as u32 >> GENERATION_SHIFT).wrapping_sub(1);
    if index >= count as u32 {
        index = (count - 1) as u32;
    }
    unsafe { read_u32(begin + index * 4) }
}

/// `BFEntityType::isWalkableBy` (`0x4147b5`): `other`'s own type decides which of this type's two walkable bytes
/// answers, unless `other` is a unit whose move mode is `1`.
pub(crate) unsafe fn is_walkable_by(this: u32, other: u32) -> u32 {
    if other != 0 {
        let other_type = unsafe { read_u32(other + ENTITY_TYPE) };
        if other_type != 0 {
            let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(other_type, VTABLE_IS_CAST_CLASS) };
            let is_unit = low_byte_bool(unsafe { is_cast_class(other_type, module_address(UNIT_TYPE_TAG_RVA)) });
            if is_unit && unsafe { read_u32(other + UNIT_MOVE_MODE) } == 1 {
                return 1;
            }
            if unsafe { read_u8(other_type + IS_TALL) } != 0 {
                return unsafe { read_u8(this + WALKABLE_BY_TALL) } as u32;
            }
        }
    }
    unsafe { read_u8(this + WALKABLE) as u32 }
}

/// `BFEntityType::getBaseAnim` (`0x412ac4`): the animation for the first entry of the type's animation table, or, with
/// an empty table, for the first key of the animation section of the type's animations config (`getAnimationsAIFile`,
/// vtable `+0x30`). The key vector is vanilla-allocated and freed with vanilla's own `PoolAlloc::deallocate`.
pub(crate) unsafe fn get_base_anim(this: u32) -> u32 {
    if unsafe { read_u32(this + ANIM_TABLE + 4) } != 0 {
        let head = unsafe { read_u32(this + ANIM_TABLE) };
        let name = unsafe { read_u32(read_u32(head + 8) + 0x14) };
        let cache = get_from_memory::<u32>(module_address(ANIM_CACHE_RVA));
        return unsafe { CACHE_FIND_ANIM.hooked()(cache as *const u32, name as *const u32, 0) } as u32;
    }
    let animations_config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_ANIMATIONS_AI_FILE) };
    let config = unsafe { animations_config(this) };
    if config == 0 {
        return 0;
    }
    let mut keys = [0u32; 3];
    let section = unsafe { read_u32(this + ANIM_SECTION) };
    crate::bfconfigfile::get_keys(config, keys.as_mut_ptr() as u32, section);
    let (begin, end, capacity_end) = unsafe { (keys.as_ptr().read_volatile(), keys.as_ptr().add(1).read_volatile(), keys.as_ptr().add(2).read_volatile()) };
    let anim = if begin == 0 || begin == end { 0 } else { unsafe { TYPE_FIND_ANIM.hooked()(this as *const u32, read_u32(begin) as *const i8) as u32 } };
    if begin != 0 {
        let bytes = ((capacity_end.wrapping_sub(begin) as i32) >> 2) << 2;
        unsafe { POOL_DEALLOCATE.original()(begin as *const u32, bytes as u32) };
    }
    anim
}

const ANIM_CACHE_RVA: u32 = 0x0023_8044;

const VTABLE_GET_CLASS: u32 = 0x14;

/// `BFEntityType::getAnimationsAIFile` (`0x401fc8`): the type's own config file, or null until one is loaded.
pub(crate) unsafe fn get_animations_ai_file(this: u32) -> u32 {
    own_config(this)
}

/// The string object `getClass` (vtable `+0x14`) returns, through the type's own slot.
unsafe fn class_object(this: u32) -> u32 {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) }
}

/// `BFEntityType::isClass` (`0x402232`): whether the type's class name (a string object) equals the string object
/// `name`. A null class object never matches (vanilla dereferences it).
pub(crate) unsafe fn is_class(this: u32, name: u32) -> bool {
    let class = unsafe { class_object(this) };
    class != 0 && objects_equal(class, name)
}

/// `BFEntityType::isCastClass` (`0x40fb6a`): whether the type's class object is the very object `class` (identity, not
/// content).
pub(crate) unsafe fn is_cast_class(this: u32, class: u32) -> bool {
    unsafe { class_object(this) == class }
}

/// `BFEntityType::setCharacteristic` (`0x5b0fa3`): changes the `i32` at `field`. `change_type` `0` adds `value`, `1`
/// assigns it and `2` adds `value` percent of the current value; anything else does nothing. Arithmetic wraps and the
/// percentage truncates toward zero.
///
/// # Safety
/// `field` points at a writable `i32` when `change_type` is `0`, `1` or `2`.
pub(crate) unsafe fn set_characteristic(field: u32, value: i32, change_type: u32) {
    let changed = match change_type {
        0 => get_from_memory::<i32>(field).wrapping_add(value),
        1 => value,
        2 => {
            let current = get_from_memory::<i32>(field);
            current.wrapping_add(current.wrapping_mul(value) / 100)
        }
        _ => return,
    };
    save_to_memory(field, changed);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_CHARACTERISTIC)]
    unsafe extern "stdcall" fn set_characteristic_detour(field: *const i32, value: i32, change_type: i32) {
        unsafe { set_characteristic(field as u32, value, change_type as u32) }
    }

    #[detour(NUM_ICONS)]
    unsafe extern "thiscall" fn num_icons_detour(this: *const u32) -> i32 {
        unsafe { num_icons(this as u32) }
    }

    #[detour(GET_ICON_NAME)]
    unsafe extern "thiscall" fn get_icon_name_detour(this: *const u32, index: i32) -> u32 {
        unsafe { get_icon_name(this as u32, index) }
    }

    #[detour(IS_USER_TYPE_ID)]
    unsafe extern "cdecl" fn is_user_type_id_detour(id: i32) -> bool {
        is_user_type_id(id)
    }

    #[detour(IS_USER_TYPE)]
    unsafe extern "thiscall" fn is_user_type_detour(this: *const u32) -> bool {
        unsafe { is_user_type(this as u32) }
    }

    #[detour(GET_BASE_USER_ID)]
    unsafe extern "cdecl" fn get_base_user_id_detour(id: i32) -> i32 {
        get_base_user_id(id)
    }

    #[detour(GET_USER_DATA_INDEX)]
    unsafe extern "cdecl" fn get_user_data_index_detour(id: u32) -> u8 {
        get_user_data_index(id)
    }

    #[detour(GET_USER_DATA)]
    unsafe extern "thiscall" fn get_user_data_detour(this: *const u32, kind: u32, param2: i32) -> *const i32 {
        unsafe { get_user_data(this as u32, kind, param2) as *const i32 }
    }

    #[detour(SET_AVAILABLE)]
    unsafe extern "thiscall" fn set_available_detour(this: *const u32, available: bool) {
        unsafe { set_available(this as u32, available) }
    }

    #[detour(IS_WALKABLE_BY)]
    unsafe extern "thiscall" fn is_walkable_by_detour(this: *const u32, other: *const u32) -> bool {
        low_byte_bool(unsafe { is_walkable_by(this as u32, other as u32) })
    }

    #[detour(GET_ANIMATIONS_AIFILE)]
    unsafe extern "thiscall" fn get_animations_ai_file_detour(this: *const u32) -> *const u32 {
        unsafe { get_animations_ai_file(this as u32) as *const u32 }
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> bool {
        unsafe { is_cast_class(this as u32, class as u32) }
    }

    #[detour(GET_BASE_ANIM)]
    unsafe extern "fastcall" fn get_base_anim_detour(this: *const u32) -> *const i8 {
        unsafe { get_base_anim(this as u32) as *const i8 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn set_characteristic(field: *mut i32, value: i32, change_type: u32) {
            unsafe { super::SET_CHARACTERISTIC_DETOUR.call(field, value, change_type as i32) }
        }
        pub(crate) fn num_icons(this: u32) -> i32 {
            unsafe { super::NUM_ICONS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_icon_name(this: u32, index: i32) -> u32 {
            unsafe { super::GET_ICON_NAME_DETOUR.call(this as *const u32, index) }
        }
        pub(crate) fn is_user_type_id(id: i32) -> bool {
            unsafe { super::IS_USER_TYPE_ID_DETOUR.call(id) }
        }
        pub(crate) fn is_user_type(this: u32) -> bool {
            unsafe { super::IS_USER_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_base_user_id(id: i32) -> i32 {
            unsafe { super::GET_BASE_USER_ID_DETOUR.call(id) }
        }
        pub(crate) fn get_user_data_index(id: u32) -> u8 {
            unsafe { super::GET_USER_DATA_INDEX_DETOUR.call(id) }
        }
        pub(crate) fn get_user_data(this: u32, kind: u32, param2: i32) -> u32 {
            unsafe { super::GET_USER_DATA_DETOUR.call(this as *const u32, kind, param2) as u32 }
        }
        pub(crate) fn set_available(this: u32, available: bool) {
            unsafe { super::SET_AVAILABLE_DETOUR.call(this as *const u32, available) }
        }
        pub(crate) fn is_walkable_by(this: u32, other: u32) -> bool {
            unsafe { super::IS_WALKABLE_BY_DETOUR.call(this as *const u32, other as *const u32) }
        }
        pub(crate) fn get_animations_ai_file(this: u32) -> u32 {
            unsafe { super::GET_ANIMATIONS_AIFILE_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> bool {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) & 0xff != 0 }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> bool {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn get_base_anim(this: u32) -> u32 {
            unsafe { super::GET_BASE_ANIM_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentitytype leaf detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: i32 = 30000;

    #[test]
    fn user_type_id_ranges() {
        for id in [19000, 19001, 21998, 21999] {
            assert!(is_user_type_id_with(id, G), "{id}");
        }
        for id in [0, 18999, 22000, 29999, 30000, 30000 + 18999, 30000 + 22000, 54999, 55000, 55000 + 18999, 55000 + 22000, -1, i32::MIN, i32::MAX] {
            assert!(!is_user_type_id_with(id, G), "{id}");
        }
        for id in [30000 + 19000, 30000 + 21999, 55000 + 19000, 55000 + 21999] {
            assert!(is_user_type_id_with(id, G), "{id}");
        }
    }

    #[test]
    fn base_user_id_pivots() {
        assert_eq!(base_user_id_with(55001, G), 1);
        assert_eq!(base_user_id_with(55000, G), 25000);
        assert_eq!(base_user_id_with(30001, G), 1);
        assert_eq!(base_user_id_with(30000, G), 30000);
        assert_eq!(base_user_id_with(-5, G), -5);
    }

    #[test]
    fn user_data_index_cases() {
        assert_eq!(user_data_index_with(0x0100_0000, G), 4);
        assert_eq!(user_data_index_with(0xffff_ffff, G), 4);
        assert_eq!(user_data_index_with(55001, G), 2);
        assert_eq!(user_data_index_with(55000, G), 1);
        assert_eq!(user_data_index_with(30001, G), 1);
        assert_eq!(user_data_index_with(30000, G), 0);
        assert_eq!(user_data_index_with(0, G), 0);
    }
}
