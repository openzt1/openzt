//! The functions that apply one change to every loaded entity type they match: the effects a research program pays
//! for (`setAvail`, the four `set*Characteristic`, `setTrickAvailable` and `setEffectDiscount`), and the world
//! walks they share with the cheats (`crate::ztcheat`).
//!
//! The changes themselves stay virtual calls into the type: `setAvailable` (`+0x3c`) and `changeCharacteristic`
//! (`+0x4c`), which takes `(characteristic, value, mode)`.

use std::ffi::c_void;

use openzt_detour::generated::{
    standalone::{
        SET_AVAIL, SET_EFFECT_DISCOUNT, SET_ENTITY_CHARACTERISTIC, SET_FAMILY_CHARACTERISTIC, SET_FOOD_CHARACTERISTIC,
        SET_GENUS_CHARACTERISTIC, SET_TRICK_AVAILABLE,
    },
    ztresearchmgr::SET_EFFECT_DISCOUNT as MGR_SET_EFFECT_DISCOUNT,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::{get_module_base, globals},
    pool_vec::PoolVec,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    ztresearch::ZTResearchMgr,
    ztunittype,
};

const WORLD_ENTITIES: u32 = 0x80;
const WORLD_TYPES: u32 = 0x98;

/// Byte offsets of the `ZTWorldMgr` vtable slots.
mod world_slots {
    pub const GET_TYPE: u32 = 0xc;
    pub const FIND_TYPES: u32 = 0x14;
}

/// Byte offsets of the entity-type vtable slots.
mod type_slots {
    pub const GET_CLASS: u32 = 0x14;
    pub const IS_CAST_CLASS: u32 = 0x1c;
    pub const GET_ID: u32 = 0x20;
    pub const SET_AVAILABLE: u32 = 0x3c;
    pub const CHANGE_CHARACTERISTIC: u32 = 0x4c;
}

/// The class tag objects `isCastClass` takes.
pub(crate) const ANIMAL_TAG_RVA: u32 = 0x0063_8690 - 0x40_0000;
pub(crate) const FENCE_TAG_RVA: u32 = 0x0063_8660 - 0x40_0000;
pub(crate) const UNIT_TAG_RVA: u32 = 0x0063_86b0 - 0x40_0000;
pub(crate) const FOOD_TAG_RVA: u32 = 0x0063_86c0 - 0x40_0000;
pub(crate) const STAFF_TAG_RVA: u32 = 0x0063_8710 - 0x40_0000;

const TYPE_NAME: u32 = 0x98;
const TYPE_FAMILY_ID: u32 = 0x54;
const ANIMAL_FAMILY: u32 = 0x1e4;
const ANIMAL_GENUS: u32 = 0x1e8;
const STAFF_DISCOUNT_BITS: u32 = 0x1f0;
/// `setFamilyCharacteristic` and `setFoodCharacteristic` read a family below this as a type's `+0x54` byte.
const FIRST_WIDE_FAMILY: i32 = 100;

/// The world manager, or `0` before there is one.
pub(crate) fn world() -> u32 {
    globals().ztworldmgr_ptr() as u32
}

/// Calls `action` on each non-null element of the world's pointer array at `offset`. As vanilla does, the end of the
/// array is read again after each one.
fn for_each_element(offset: u32, mut action: impl FnMut(u32)) {
    let world = world();
    if world == 0 {
        return;
    }
    let mut slot: u32 = get_from_memory(world + offset);
    while slot != get_from_memory::<u32>(world + offset + 4) {
        let element: u32 = get_from_memory(slot);
        if element != 0 {
            action(element);
        }
        slot += 4;
    }
}

pub(crate) fn for_each_type(action: impl FnMut(u32)) {
    for_each_element(WORLD_TYPES, action);
}

pub(crate) fn for_each_entity(action: impl FnMut(u32)) {
    for_each_element(WORLD_ENTITIES, action);
}

pub(crate) fn is_cast_class(entity_type: u32, tag_rva: u32) -> bool {
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, type_slots::IS_CAST_CLASS) };
    low_byte_bool(unsafe { method(entity_type, get_module_base("zoo.exe") as u32 + tag_rva) })
}

pub(crate) fn type_id(entity_type: u32) -> i32 {
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(entity_type, type_slots::GET_ID) };
    unsafe { method(entity_type) }
}

/// The type's class name, a string object.
pub(crate) fn class_name(entity_type: u32) -> u32 {
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, type_slots::GET_CLASS) };
    unsafe { method(entity_type) }
}

/// `BFWorldMgr::getType` through the world's vtable.
pub(crate) fn get_type(world: u32, id: i32) -> u32 {
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32) -> u32>(world, world_slots::GET_TYPE) };
    unsafe { method(world, id) }
}

/// `BFWorldMgr::findTypes` through the world's vtable: the types of class `class` named `name` (`0` for any).
fn find_types(world: u32, class: u32, name: u32) -> PoolVec {
    let method =
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut [u32; 3], u32, u32, u32) -> u32>(world, world_slots::FIND_TYPES) };
    let mut found = PoolVec::sized(4);
    unsafe { method(world, found.out_pointer(), class, name, 0) };
    found
}

fn change_characteristic(entity_type: u32, characteristic: i32, value: i32, mode: i32) {
    let method =
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32, i32, i32)>(entity_type, type_slots::CHANGE_CHARACTERISTIC) };
    unsafe { method(entity_type, characteristic, value, mode) };
}

/// Changes every type of `types` for which `matches` answers true. Returns whether any did.
fn change_matching(types: impl Iterator<Item = u32>, matches: impl Fn(u32) -> bool, characteristic: i32, value: i32, mode: i32) -> bool {
    let mut changed = false;
    for entity_type in types {
        if entity_type != 0 && matches(entity_type) {
            change_characteristic(entity_type, characteristic, value, mode);
            changed = true;
        }
    }
    changed
}

fn elements(vector: &PoolVec) -> impl Iterator<Item = u32> {
    (vector.begin()..vector.end()).step_by(4).map(get_from_memory::<u32>)
}

/// `setAvail` (`0x0058fd9f`), and `ZTCheat::youGet` (`0x00591325`), which has the same body: `setAvailable(available)`
/// on every type whose id is `id`.
pub(crate) fn set_available(id: i32, available: u32) {
    for_each_type(|entity_type| {
        if type_id(entity_type) == id {
            let method =
                unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity_type, type_slots::SET_AVAILABLE) };
            unsafe { method(entity_type, available) };
        }
    });
}

/// Makes every entity type available, as the force research cheat ends.
pub(crate) fn make_all_types_available() {
    for_each_type(|entity_type| {
        let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity_type, type_slots::SET_AVAILABLE) };
        unsafe { method(entity_type, 1) };
    });
}

/// `setTrickAvailable` (`0x0059b60a`): makes trick `trick` available on every unit type whose id is `id`.
pub(crate) fn set_trick_available(id: i32, trick: u32) -> bool {
    let mut found = false;
    for_each_type(|entity_type| {
        if type_id(entity_type) == id && is_cast_class(entity_type, UNIT_TAG_RVA) {
            unsafe { ztunittype::set_trick_available(entity_type, trick, true) };
            found = true;
        }
    });
    found
}

/// `setGenusCharacteristic` (`0x00618d7c`): every animal type of genus `genus`.
pub(crate) fn set_genus_characteristic(genus: i32, characteristic: i32, value: i32, mode: i32) -> bool {
    let world = world();
    if world == 0 {
        return false;
    }
    let animals = find_types(world, get_module_base("zoo.exe") as u32 + ANIMAL_TAG_RVA, 0);
    let matches = |animal| is_cast_class(animal, ANIMAL_TAG_RVA) && get_from_memory::<i32>(animal + ANIMAL_GENUS) == genus;
    change_matching(elements(&animals), matches, characteristic, value, mode)
}

/// `setFamilyCharacteristic` (`0x0059abd5`): every animal type of family `family`.
pub(crate) fn set_family_characteristic(family: i32, characteristic: i32, value: i32, mode: i32) -> bool {
    let world = world();
    if world == 0 {
        return false;
    }
    let animals = find_types(world, get_module_base("zoo.exe") as u32 + ANIMAL_TAG_RVA, 0);
    let matches = |animal| {
        is_cast_class(animal, ANIMAL_TAG_RVA)
            && family
                == if family < FIRST_WIDE_FAMILY {
                    i32::from(get_from_memory::<u8>(animal + TYPE_FAMILY_ID))
                } else {
                    get_from_memory::<i32>(animal + ANIMAL_FAMILY)
                }
    };
    change_matching(elements(&animals), matches, characteristic, value, mode)
}

/// `setFoodCharacteristic` (`0x0059addb`): every food type of family `family`, or every food type when `family` is
/// 100 or more. Walks a copy of the type array, as vanilla does.
pub(crate) fn set_food_characteristic(family: i32, characteristic: i32, value: i32, mode: i32) -> bool {
    let mut types = Vec::new();
    for_each_type(|entity_type| types.push(entity_type));
    let matches = |food| {
        is_cast_class(food, FOOD_TAG_RVA)
            && (family >= FIRST_WIDE_FAMILY || i32::from(get_from_memory::<u8>(food + TYPE_FAMILY_ID)) == family)
    };
    change_matching(types.into_iter(), matches, characteristic, value, mode)
}

/// `setEntityCharacteristic` (`0x0059af88`): the type with id `id`. An animal, fence or staff type stands for every
/// type of its class and name.
pub(crate) fn set_entity_characteristic(id: i32, characteristic: i32, value: i32, mode: i32) -> bool {
    let world = world();
    if world == 0 {
        return false;
    }
    let entity_type = get_type(world, id);
    if entity_type == 0 {
        return false;
    }
    // Vanilla asks all three before looking at any answer.
    let casts = [ANIMAL_TAG_RVA, FENCE_TAG_RVA, STAFF_TAG_RVA].map(|tag| is_cast_class(entity_type, tag));
    if casts == [false; 3] {
        change_characteristic(entity_type, characteristic, value, mode);
        return true;
    }
    let named = find_types(world, class_name(entity_type), entity_type + TYPE_NAME);
    for other in elements(&named) {
        change_characteristic(other, characteristic, value, mode);
    }
    true
}

/// `setEffectDiscount` (`0x0059b6b5`): takes `discount_percent` off the price of the research programs of effect kind
/// `effect_kind`, and gives the staff types with id `staff_id` the ability bit `ability` (counted from 1; none when not
/// positive).
pub(crate) fn set_effect_discount(effect_kind: i32, discount_percent: i32, staff_id: i32, ability: i32) -> bool {
    let result = set_program_discount(globals().ztresearchmgr_ptr(), effect_kind, discount_percent);
    for_each_type(|entity_type| {
        if type_id(entity_type) == staff_id && is_cast_class(entity_type, STAFF_TAG_RVA) && ability > 0 {
            let bit = 1u32.wrapping_shl(u32::from((ability as u8).wrapping_sub(1))) as u16;
            let bits: u16 = get_from_memory(entity_type + STAFF_DISCOUNT_BITS);
            save_to_memory(entity_type + STAFF_DISCOUNT_BITS, bits | bit);
        }
    });
    result
}

/// `ZTResearchMgr::setEffectDiscount` (`0x0059b71d`), which always answers true. Vanilla faults without a manager.
fn set_program_discount(manager: *const ZTResearchMgr, effect_kind: i32, discount_percent: i32) -> bool {
    if let Some(manager) = unsafe { manager.as_ref() } {
        manager.set_effect_discount(effect_kind, discount_percent);
    }
    true
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_AVAIL)]
    unsafe extern "cdecl" fn set_avail_detour(id: i32, available: u32) {
        set_available(id, available);
    }

    #[detour(SET_TRICK_AVAILABLE)]
    unsafe extern "cdecl" fn set_trick_available_detour(id: i32, trick: u32) -> bool {
        set_trick_available(id, trick)
    }

    #[detour(SET_GENUS_CHARACTERISTIC)]
    unsafe extern "cdecl" fn set_genus_characteristic_detour(genus: i32, characteristic: i32, value: i32, mode: i8) -> bool {
        set_genus_characteristic(genus, characteristic, value, i32::from(mode))
    }

    #[detour(SET_FAMILY_CHARACTERISTIC)]
    unsafe extern "cdecl" fn set_family_characteristic_detour(family: i32, characteristic: i32, value: i32, mode: i8) -> bool {
        set_family_characteristic(family, characteristic, value, i32::from(mode))
    }

    #[detour(SET_FOOD_CHARACTERISTIC)]
    unsafe extern "cdecl" fn set_food_characteristic_detour(family: i32, characteristic: i32, value: i32, mode: u32) -> bool {
        set_food_characteristic(family, characteristic, value, mode as i32)
    }

    #[detour(SET_ENTITY_CHARACTERISTIC)]
    unsafe extern "cdecl" fn set_entity_characteristic_detour(id: i32, characteristic: i32, value: i32, mode: u8) -> bool {
        set_entity_characteristic(id, characteristic, value, i32::from(mode))
    }

    #[detour(SET_EFFECT_DISCOUNT)]
    unsafe extern "cdecl" fn set_effect_discount_detour(effect_kind: i32, discount_percent: i32, staff_id: i32, ability: i32) -> bool {
        set_effect_discount(effect_kind, discount_percent, staff_id, ability)
    }

    // Only `AL` of the return value is meaningful; the entry types it as a pointer.
    #[detour(MGR_SET_EFFECT_DISCOUNT)]
    unsafe extern "thiscall" fn mgr_set_effect_discount_detour(this: *const u32, effect_kind: i32, discount_percent: i32) -> *const i16 {
        set_program_discount(this as *const ZTResearchMgr, effect_kind, discount_percent) as usize as *const c_void as *const i16
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise type setter detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
