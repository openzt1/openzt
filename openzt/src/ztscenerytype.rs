//! `ZTSceneryType` (vtable `0x6303f4`, `0x168` bytes) and its subclass `ZTBuildingType` (vtable `0x6307e4`, `0x254` bytes):
//! the type/factory classes for `ZTScenery` and `ZTBuilding`. Instances are built by vanilla's `loadTypeMembers`
//! (`operator_new`) and live for the whole session; Rust only reads them in place through the `#[repr(C)]` mirrors in
//! [`crate::bfentitytype`] (`ZTSceneryType`, `ZTBuildingType`).
//!
//! Detoured so far (twenty-one entries): the class-tag slots of both classes (`getClass`, `isClass`, `isCastClass`), the
//! accessors `getHelpID`, `getNumThoughts`, `getRandomThought`, `isWalkableBy`, `isZooGate`, the three bodies the
//! generated table files under `ztbuildingtype` but that belong to `ZTSceneryType` (`getSwims`, `getOnlySwims`,
//! `getSoundRoot`), the six building slot queries (`getSlotLoc`, `getSlotExit`, `getSlotEntrances`, `getSlotOrdering`,
//! `getSlotDrawLoc`, `getSlotIsExitOnWater`) and `getUpgrade`. Each is at least 6 bytes in vanilla, so retour can patch it. `getPurchaseCost` (`FLD [ECX+0x100]; RET`),
//! `getNameID` (also `ZTAmbientType::getHelpID`), `vf_return0` and `initStatusVars` stay vanilla: they are forwarding stubs
//! shared with other classes, with nothing to port.
//!
//! ## Shared addresses
//! One detour changes every vtable that points at its address. `getHelpID` is also `ZTAnimalType`'s slot (a bare `+0x108`
//! read); `getSwims`, `getOnlySwims`, `getNumThoughts` and `getRandomThought` serve the eight scenery-family type vtables
//! (`ZTSceneryType`, `ZTBuildingType`, `ZTFenceType`, `ZTFoodType`, `ZTPathType`, `ZTRubbleType`, `ZTTankFilterType`,
//! `ZTTankWallType`); `isWalkableBy` is the same eight minus `ZTRubbleType`; `getSoundRoot` also serves `ZTGuideType`,
//! `ZTKeeperType` and `ZTMaintType`. The ports read only fields common to all of them, and dispatch through the vtable
//! wherever vanilla does (`getAnimRoot`, `getClass`, `getNameID`, `getNumThoughts`, `isCastClass`).
//!
//! ## Class tags
//! `ZTSceneryType::getClass` answers the string object `CAST_ZTSceneryType` (`0x638670`); `ZTBuildingType::getClass`
//! answers `CAST_ZTBuilding` (`0x638680`), the building *instance* tag. `isClass` compares string bytes: the scenery one
//! against its own tag and then against whatever the type's own virtual `getClass` returns; the building one against its tag
//! and then through the scenery body, called directly. `isCastClass` compares tag objects by address: scenery against its tag
//! then the virtual `getClass`; building against its tag, the scenery tag, then the virtual `getClass`. Every answer is a
//! clean `0`/`1`.
//!
//! ## Slot queries
//! Every query computes `count = (slots_end - slots_begin) / 0x88` and tests the index with an *unsigned* compare, so a
//! negative index is out of range. Out of range, `getSlotLoc`/`getSlotExit`/`getSlotDrawLoc` zero the three-word out
//! position, `getSlotEntrances` leaves an empty `{0, 0, 0}` vector, `getSlotOrdering` returns `0` and
//! `getSlotIsExitOnWater` returns `0`. `getSlotEntrances` builds its out vector through vanilla's `vector<12 bytes>(n)`
//! constructor (`0x4162f6`), so the buffer comes from the pool the caller frees it into.
//!
//! ## Upgrades
//! The type holds the head node of a circular `list<ZTBuildingUpgrade>` at `+0x168`; a node is `{next, prev, payload}`
//! and `getUpgrade(i)` answers the payload address of the `i`th node, or `0` for a negative or past-the-end index.
//! `addUpgrade` and `removeUpgrade` stay vanilla: they take `0x24`-byte nodes from the pool bucket vanilla also frees them
//! into, sort the list with an outlined merge sort and refresh the building info UI, so a port gains nothing and risks the
//! ordering predicate and the freelist refill.
//!
//! ## Differences from vanilla
//! - `getSlotDrawLoc` for a slot with no draw-location array (null begin pointer) zeroes the out position (vanilla
//!   dereferences null). Its draw-order argument stays unchecked, as in vanilla.
//! - `getNumThoughts` for a user type whose thought-vector pointer is null returns `0` (vanilla dereferences it).
//! - `isWalkableBy` with an entity whose type is null behaves like a null entity (vanilla dereferences the type).
//! - `isZooGate` returns a clean `0`/`1` (vanilla defines only `AL`).
//! - `getUpgrade` for a type whose head-node pointer is null returns `0` (vanilla dereferences it).

use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfconfigfile::GET_KEYS,
    bfentitytype::{IS_USER_TYPE, IS_WALKABLE_BY as BASE_IS_WALKABLE_BY},
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentity::ENTITY_TYPE;
use crate::bfentitytype::{BFEntityType, ZTBuildingSlotType, ZTBuildingType, ZTSceneryType};
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes};
use crate::zthabitat::next_game_random;
use crate::ztanimaltype::class_tag as animal_class_tag;

/// `CAST_ZTSceneryType`, the string object `ZTSceneryType::getClass` returns, as an RVA from the `zoo.exe` base.
pub(crate) const SCENERY_TAG_RVA: u32 = 0x0023_8670;
/// `CAST_ZTBuilding`, the string object `ZTBuildingType::getClass` returns.
pub(crate) const BUILDING_TAG_RVA: u32 = 0x0023_8680;
/// `"Member"`: the section of a type's animations file that `isZooGate` lists the keys of.
const MEMBER_SECTION_RVA: u32 = 0x0023_904c;
/// `"zoogate"`: the key that marks a type as a zoo gate.
const ZOO_GATE_KEY: &[u8] = b"zoogate";

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const VTABLE_GET_NAME_ID: u32 = 0x20;
const VTABLE_GET_ANIM_ROOT: u32 = 0x28;
const VTABLE_GET_ANIMATIONS_AI_FILE: u32 = 0x30;
const VTABLE_GET_NUM_THOUGHTS: u32 = 0x50;

const HELP_ID: u32 = offset_of!(ZTSceneryType, help_id) as u32;
const SWIMS: u32 = offset_of!(ZTSceneryType, swims) as u32;
const ONLY_SWIMS: u32 = offset_of!(ZTSceneryType, only_swims) as u32;
const USED_THOUGHTS: u32 = offset_of!(ZTSceneryType, used_thoughts) as u32;
const USER_DATA: u32 = offset_of!(BFEntityType, user_data) as u32;
const RUBBLEABLE: u32 = offset_of!(BFEntityType, rubbleable) as u32;
/// The rampage byte of a `ZTAnimal`: with the type's `rubbleable` byte set, it makes the animal able to walk where it
/// otherwise could not.
const ANIMAL_BLOCKED_BYTE: u32 = 0x3b0;

const UPGRADES: u32 = offset_of!(ZTBuildingType, upgrades) as u32;
/// A list node is `{next, prev, payload...}`; `getUpgrade` answers the payload address.
const UPGRADE_NODE_PAYLOAD: u32 = 8;

const SLOTS: u32 = offset_of!(ZTBuildingType, slots) as u32;
const SLOT_SIZE: u32 = size_of::<ZTBuildingSlotType>() as u32;
const SLOT_POSITION: u32 = offset_of!(ZTBuildingSlotType, position) as u32;
const SLOT_ENTRANCES: u32 = offset_of!(ZTBuildingSlotType, entrances) as u32;
const SLOT_EXIT_POSITION: u32 = offset_of!(ZTBuildingSlotType, exit_position) as u32;
const SLOT_EXIT_ON_WATER: u32 = offset_of!(ZTBuildingSlotType, exit_on_water) as u32;
const SLOT_DRAW_POSITIONS: u32 = offset_of!(ZTBuildingSlotType, draw_positions) as u32;
const SLOT_DRAW_ORDERS: u32 = offset_of!(ZTBuildingSlotType, draw_orders) as u32;
/// A position or entrance: three `i32`s.
const POSITION_SIZE: u32 = 12;

/// `vector<12-byte element>::vector(count, &allocator)` (`0x4162f6`, thiscall, `RET 8`, returns `this`): zeroes the
/// `{begin, end, capacity}` triple at `this`, then for a non-zero `count` takes `count * 12` bytes from the pool and sets
/// `begin = end = buffer`, `capacity = buffer + count * 12`. The second argument is never read.
const POSITION_VECTOR_WITH_CAPACITY: FunctionDef<unsafe extern "thiscall" fn(u32, u32, u32) -> u32> = FunctionDef::new(0x0041_62f6);

const _: () = {
    assert!(UPGRADES == 0x168);
    assert!(SLOTS == 0x1ac && SLOT_SIZE == 0x88 && SLOT_POSITION == 0 && SLOT_ENTRANCES == 0x0c && SLOT_EXIT_POSITION == 0x24);
    assert!(SLOT_EXIT_ON_WATER == 0x48 && SLOT_DRAW_POSITIONS == 0x4c && SLOT_DRAW_ORDERS == 0x58);
    assert!(HELP_ID == 0x108 && SWIMS == 0x12f && ONLY_SWIMS == 0x133);
    assert!(USED_THOUGHTS == 0x13c && USER_DATA == 0x78 && RUBBLEABLE == 0x59);
};

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// Address of `CAST_ZTSceneryType`.
pub(crate) fn scenery_class_tag() -> u32 {
    module_address(SCENERY_TAG_RVA)
}

/// Address of `CAST_ZTBuilding`.
pub(crate) fn building_class_tag() -> u32 {
    module_address(BUILDING_TAG_RVA)
}

/// `ZTSceneryType::getClass` (`0x401fb1`).
pub(crate) fn scenery_get_class() -> u32 {
    scenery_class_tag()
}

/// `ZTBuildingType::getClass` (`0x401f98`).
pub(crate) fn building_get_class() -> u32 {
    building_class_tag()
}

unsafe fn virtual_get_class(this: u32) -> u32 {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) }
}

/// `ZTSceneryType::isClass` (`0x4aa3ff`): whether the string object `name` has the bytes of the scenery tag or of the tag the
/// type's own `getClass` returns.
pub(crate) unsafe fn scenery_is_class(this: u32, name: u32) -> bool {
    let wanted = object_bytes(name);
    if wanted == object_bytes(scenery_class_tag()) {
        return true;
    }
    wanted == object_bytes(unsafe { virtual_get_class(this) })
}

/// `ZTBuildingType::isClass` (`0x4aa4bc`): the building tag's bytes, else the scenery body, called directly.
pub(crate) unsafe fn building_is_class(this: u32, name: u32) -> bool {
    if object_bytes(name) == object_bytes(building_class_tag()) {
        return true;
    }
    unsafe { scenery_is_class(this, name) }
}

/// `ZTSceneryType::isCastClass` (`0x40f821`): whether `candidate` is the scenery tag object itself or the one the type's own
/// `getClass` returns.
pub(crate) unsafe fn scenery_is_cast_class(this: u32, candidate: u32) -> bool {
    candidate == scenery_class_tag() || candidate == unsafe { virtual_get_class(this) }
}

/// `ZTBuildingType::isCastClass` (`0x40f856`): the building tag object, the scenery tag object, or the one the type's own
/// `getClass` returns.
pub(crate) unsafe fn building_is_cast_class(this: u32, candidate: u32) -> bool {
    candidate == building_class_tag() || candidate == scenery_class_tag() || candidate == unsafe { virtual_get_class(this) }
}

/// `ZTSceneryType::getHelpID` (`0x4e9e89`).
pub(crate) fn get_help_id(this: u32) -> u32 {
    get_from_memory(this + HELP_ID)
}

/// `ZTSceneryType::getSwims` (`0x4f84cd`).
pub(crate) fn get_swims(this: u32) -> u8 {
    get_from_memory(this + SWIMS)
}

/// `ZTSceneryType::getOnlySwims` (`0x4f84bb`).
pub(crate) fn get_only_swims(this: u32) -> u8 {
    get_from_memory(this + ONLY_SWIMS)
}

unsafe fn is_user_type(this: u32) -> bool {
    unsafe { IS_USER_TYPE.hooked()(this as *const u32) }
}

/// `ZTSceneryType::getNumThoughts` (`0x4a84d0`): the length of the thought vector, which for a user type is the one the
/// type's user data block points at (and `0` without a block).
pub(crate) unsafe fn get_num_thoughts(this: u32) -> i32 {
    let (begin, end) = if unsafe { is_user_type(this) } {
        let data: u32 = get_from_memory(this + USER_DATA);
        if data == 0 {
            return 0;
        }
        let vector: u32 = get_from_memory(data);
        if vector == 0 {
            return 0;
        }
        (get_from_memory::<u32>(vector), get_from_memory::<u32>(vector + 4))
    } else {
        (get_from_memory::<u32>(this + USED_THOUGHTS), get_from_memory::<u32>(this + USED_THOUGHTS + 4))
    };
    (end.wrapping_sub(begin) as i32) >> 2
}

/// `ZTSceneryType::getRandomThought` (`0x4a8481`): a thought string id picked with one advance of the game RNG, or `0`
/// (leaving the RNG alone) when the type has none. A user type answers its `getNameID` masked with the 1-based pick in the
/// top byte instead.
pub(crate) unsafe fn get_random_thought(this: u32) -> u32 {
    let num_thoughts: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(this, VTABLE_GET_NUM_THOUGHTS) };
    let count = unsafe { num_thoughts(this) } as u32;
    if count == 0 {
        return 0;
    }
    let pick = next_game_random() % count;
    if unsafe { is_user_type(this) } {
        let name_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_NAME_ID) };
        return unsafe { name_id(this) } & (pick.wrapping_add(1) << 24);
    }
    let thoughts: u32 = get_from_memory(this + USED_THOUGHTS);
    get_from_memory(thoughts + pick * 4)
}

/// `ZTSceneryType::isWalkableBy` (`0x414810`): `BFEntityType::isWalkableBy` for anything but an animal. For an animal that
/// base answer refuses, the type's `rubbleable` byte and the animal's `+0x3b0` byte together let it through.
pub(crate) unsafe fn is_walkable_by(this: u32, entity: u32) -> u32 {
    let base = || unsafe { BASE_IS_WALKABLE_BY.hooked()(this as *const u32, entity as *const u32) };
    if entity == 0 {
        return base();
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if entity_type == 0 {
        return base();
    }
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_IS_CAST_CLASS) };
    if !low_byte_bool(unsafe { is_cast_class(entity_type, animal_class_tag()) }) {
        return base();
    }
    if low_byte_bool(base()) {
        return 1;
    }
    (get_from_memory::<u8>(this + RUBBLEABLE) != 0 && get_from_memory::<u8>(entity + ANIMAL_BLOCKED_BYTE) != 0) as u32
}

/// `ZTSceneryType::isZooGate` (`0x4a4389`): whether the type's animations file lists a key `zoogate` in its `Member` section.
/// The key vector is vanilla-allocated and goes back to the pool.
pub(crate) unsafe fn is_zoo_gate(this: u32) -> bool {
    let animations_file: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_ANIMATIONS_AI_FILE) };
    let config = unsafe { animations_file(this) };
    if config == 0 {
        return false;
    }
    let mut keys = PoolVec::four_byte_elements();
    unsafe { GET_KEYS.original()(config as *const u32, keys.out_pointer() as *const u32, module_address(MEMBER_SECTION_RVA) as *const u8) };
    (keys.begin()..keys.end()).step_by(4).any(|slot| c_string_bytes(get_from_memory(slot)) == ZOO_GATE_KEY)
}

/// `ZTSceneryType::getSoundRoot` (`0x4a9409`): fills `out` through the type's own `getAnimRoot` (vtable `+0x28`) and returns it.
pub(crate) unsafe fn get_sound_root(this: u32, out: u32) -> u32 {
    let anim_root: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_ANIM_ROOT) };
    unsafe { anim_root(this, out) };
    out
}

/// The record of slot `index`, or `None` when `index` is not below the slot count. The count is the signed quotient of the
/// vector's byte length by the record size and the compare is unsigned, as vanilla's is.
fn slot_record(this: u32, index: u32) -> Option<u32> {
    let begin: u32 = get_from_memory(this + SLOTS);
    let end: u32 = get_from_memory(this + SLOTS + 4);
    let count = (end.wrapping_sub(begin) as i32) / SLOT_SIZE as i32;
    if index >= count as u32 {
        return None;
    }
    Some(begin.wrapping_add(index.wrapping_mul(SLOT_SIZE)))
}

fn copy_position(out: u32, source: u32) {
    for word in 0..3 {
        save_to_memory(out + word * 4, get_from_memory::<u32>(source + word * 4));
    }
}

fn zero_position(out: u32) {
    for word in 0..3 {
        save_to_memory(out + word * 4, 0u32);
    }
}

/// `ZTBuildingType::getUpgrade` (`0x42341c`): the `ZTBuildingUpgrade` payload of the list node at `index` (the address eight
/// bytes into the node), or `0` for a negative or past-the-end index. The list is the circular one whose head node the type
/// holds at `+0x168`; a type without a head node has no upgrades.
pub(crate) unsafe fn get_upgrade(this: u32, index: i32) -> u32 {
    let head: u32 = get_from_memory(this + UPGRADES);
    if head == 0 || index < 0 {
        return 0;
    }
    let mut node: u32 = get_from_memory(head);
    for _ in 0..index {
        if node == head {
            return 0;
        }
        node = get_from_memory(node);
    }
    if node == head {
        0
    } else {
        node + UPGRADE_NODE_PAYLOAD
    }
}

/// `ZTBuildingType::getSlotLoc` (`0x5ad2f1`): the slot's position written to `out`, which is returned.
pub(crate) unsafe fn get_slot_loc(this: u32, out: u32, index: u32) -> u32 {
    match slot_record(this, index) {
        Some(record) => copy_position(out, record + SLOT_POSITION),
        None => zero_position(out),
    }
    out
}

/// `ZTBuildingType::getSlotExit` (`0x4a7007`): the slot's exit position written to `out`, which is returned.
pub(crate) unsafe fn get_slot_exit(this: u32, out: u32, index: u32) -> u32 {
    match slot_record(this, index) {
        Some(record) => copy_position(out, record + SLOT_EXIT_POSITION),
        None => zero_position(out),
    }
    out
}

/// `ZTBuildingType::getSlotEntrances` (`0x42b29f`): fills the vector at `out` with a copy of the slot's entrance positions
/// (an empty vector when `index` is out of range) and returns `out`. The buffer is a vanilla pool allocation the caller frees.
pub(crate) unsafe fn get_slot_entrances(this: u32, out: u32, index: u32) -> u32 {
    let Some(record) = slot_record(this, index) else {
        for word in 0..3 {
            save_to_memory(out + word * 4, 0u32);
        }
        return out;
    };
    let begin: u32 = get_from_memory(record + SLOT_ENTRANCES);
    let end: u32 = get_from_memory(record + SLOT_ENTRANCES + 4);
    let count = ((end.wrapping_sub(begin) as i32) / POSITION_SIZE as i32).max(0) as u32;
    let allocator_argument = 0u32;
    unsafe { POSITION_VECTOR_WITH_CAPACITY.hooked()(out, count, &allocator_argument as *const u32 as u32) };
    let buffer: u32 = get_from_memory(out);
    if buffer != 0 {
        for element in 0..count {
            copy_position(buffer + element * POSITION_SIZE, begin + element * POSITION_SIZE);
        }
        save_to_memory(out + 4, buffer + count * POSITION_SIZE);
    }
    out
}

/// `ZTBuildingType::getSlotOrdering` (`0x59fae3`): the address of the slot's ordering vector number `order` (an unchecked
/// `12`-byte stride), or `0` for an out-of-range slot.
pub(crate) unsafe fn get_slot_ordering(this: u32, index: u32, order: i32) -> u32 {
    match slot_record(this, index) {
        Some(record) => record.wrapping_add((order as u32).wrapping_mul(12)).wrapping_add(SLOT_DRAW_ORDERS),
        None => 0,
    }
}

/// `ZTBuildingType::getSlotDrawLoc` (`0x5a94ec`): draw position number `order` of the slot written to `out`, which is
/// returned. A slot with no draw positions, like an out-of-range one, gives zeros.
pub(crate) unsafe fn get_slot_draw_loc(this: u32, out: u32, index: u32, order: i32) -> u32 {
    let draw_positions = slot_record(this, index).map(|record| get_from_memory::<u32>(record + SLOT_DRAW_POSITIONS)).filter(|&begin| begin != 0);
    match draw_positions {
        Some(begin) => copy_position(out, begin.wrapping_add((order as u32).wrapping_mul(POSITION_SIZE))),
        None => zero_position(out),
    }
    out
}

/// `ZTBuildingType::getSlotIsExitOnWater` (`0x4a4a0f`): the slot's exit-on-water byte, `0` for an out-of-range slot.
pub(crate) unsafe fn get_slot_is_exit_on_water(this: u32, index: u32) -> u32 {
    match slot_record(this, index) {
        Some(record) => get_from_memory::<u8>(record + SLOT_EXIT_ON_WATER) as u32,
        None => 0,
    }
}

#[detour_mod]
mod scenery_detours {
    use super::*;
    use openzt_detour::generated::ztscenerytype::{GET_CLASS, GET_HELP_ID, GET_NUM_THOUGHTS, GET_RANDOM_THOUGHT, IS_CAST_CLASS, IS_CLASS, IS_WALKABLE_BY, IS_ZOO_GATE};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        scenery_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { scenery_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { scenery_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(GET_HELP_ID)]
    unsafe extern "thiscall" fn get_help_id_detour(this: *const u32) -> u32 {
        get_help_id(this as u32)
    }

    #[detour(GET_NUM_THOUGHTS)]
    unsafe extern "thiscall" fn get_num_thoughts_detour(this: *const u32) -> i32 {
        unsafe { get_num_thoughts(this as u32) }
    }

    #[detour(GET_RANDOM_THOUGHT)]
    unsafe extern "thiscall" fn get_random_thought_detour(this: *const u32) -> u32 {
        unsafe { get_random_thought(this as u32) }
    }

    #[detour(IS_WALKABLE_BY)]
    unsafe extern "thiscall" fn is_walkable_by_detour(this: *const u32, entity: *const u32) -> u32 {
        unsafe { is_walkable_by(this as u32, entity as u32) }
    }

    #[detour(IS_ZOO_GATE)]
    unsafe extern "fastcall" fn is_zoo_gate_detour(this: *const u32) -> u32 {
        unsafe { is_zoo_gate(this as u32) as u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn get_help_id(this: u32) -> u32 {
            unsafe { super::GET_HELP_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_num_thoughts(this: u32) -> i32 {
            unsafe { super::GET_NUM_THOUGHTS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_random_thought(this: u32) -> u32 {
            unsafe { super::GET_RANDOM_THOUGHT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_walkable_by(this: u32, entity: u32) -> u32 {
            unsafe { super::IS_WALKABLE_BY_DETOUR.call(this as *const u32, entity as *const u32) }
        }
        pub(crate) fn is_zoo_gate(this: u32) -> u32 {
            unsafe { super::IS_ZOO_GATE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod building_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        building_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { building_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { building_is_cast_class(this as u32, class as u32) as u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
    }
}

/// The three `ZTSceneryType` bodies the generated table files under `ztbuildingtype`; their own module so that a regeneration
/// which moves them only changes the import below.
#[detour_mod]
mod shared_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::{GET_ONLY_SWIMS, GET_SOUND_ROOT, GET_SWIMS};

    #[detour(GET_SWIMS)]
    unsafe extern "thiscall" fn get_swims_detour(this: *const u32) -> u8 {
        get_swims(this as u32)
    }

    #[detour(GET_ONLY_SWIMS)]
    unsafe extern "thiscall" fn get_only_swims_detour(this: *const u32) -> u8 {
        get_only_swims(this as u32)
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const u32, out: *const c_void) -> u32 {
        unsafe { get_sound_root(this as u32, out as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_swims(this: u32) -> u8 {
            unsafe { super::GET_SWIMS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_only_swims(this: u32) -> u8 {
            unsafe { super::GET_ONLY_SWIMS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_sound_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_SOUND_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) }
        }
    }
}

/// The six `ZTBuildingType` slot queries. `getSlotLoc`, `getSlotExit` and `getSlotDrawLoc` are filed in `generated.rs` as
/// returning nothing, but vanilla's `ZTBuilding::getSlotLoc`/`getSlotExit`/`getSlotDrawLoc` read the out pointer back from
/// `EAX`, so their entries are redefined here with the real `-> out` return until a regeneration corrects them.
#[detour_mod]
mod slot_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::{GET_SLOT_ENTRANCES, GET_SLOT_IS_EXIT_ON_WATER, GET_SLOT_ORDERING};

    const GET_SLOT_LOC: FunctionDef<unsafe extern "thiscall" fn(u32, u32, u32) -> u32> = FunctionDef::new(0x005a_d2f1);
    const GET_SLOT_EXIT: FunctionDef<unsafe extern "thiscall" fn(u32, u32, u32) -> u32> = FunctionDef::new(0x004a_7007);
    const GET_SLOT_DRAW_LOC: FunctionDef<unsafe extern "thiscall" fn(u32, u32, u32, i32) -> u32> = FunctionDef::new(0x005a_94ec);

    #[detour(GET_SLOT_LOC)]
    unsafe extern "thiscall" fn get_slot_loc_detour(this: u32, out: u32, index: u32) -> u32 {
        unsafe { get_slot_loc(this, out, index) }
    }

    #[detour(GET_SLOT_EXIT)]
    unsafe extern "thiscall" fn get_slot_exit_detour(this: u32, out: u32, index: u32) -> u32 {
        unsafe { get_slot_exit(this, out, index) }
    }

    #[detour(GET_SLOT_ENTRANCES)]
    unsafe extern "thiscall" fn get_slot_entrances_detour(this: *const u32, out: *const u32, index: u32) -> *const u32 {
        unsafe { get_slot_entrances(this as u32, out as u32, index) as *const u32 }
    }

    #[detour(GET_SLOT_ORDERING)]
    unsafe extern "thiscall" fn get_slot_ordering_detour(this: *const u32, index: u32, order: i32) -> i32 {
        unsafe { get_slot_ordering(this as u32, index, order) as i32 }
    }

    #[detour(GET_SLOT_DRAW_LOC)]
    unsafe extern "thiscall" fn get_slot_draw_loc_detour(this: u32, out: u32, index: u32, order: i32) -> u32 {
        unsafe { get_slot_draw_loc(this, out, index, order) }
    }

    #[detour(GET_SLOT_IS_EXIT_ON_WATER)]
    unsafe extern "thiscall" fn get_slot_is_exit_on_water_detour(this: *const u32, index: u32) -> u32 {
        unsafe { get_slot_is_exit_on_water(this as u32, index) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_slot_loc(this: u32, out: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_LOC_DETOUR.call(this, out, index) }
        }
        pub(crate) fn get_slot_exit(this: u32, out: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_EXIT_DETOUR.call(this, out, index) }
        }
        pub(crate) fn get_slot_entrances(this: u32, out: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_ENTRANCES_DETOUR.call(this as *const u32, out as *const u32, index) as u32 }
        }
        pub(crate) fn get_slot_ordering(this: u32, index: u32, order: i32) -> u32 {
            unsafe { super::GET_SLOT_ORDERING_DETOUR.call(this as *const u32, index, order) as u32 }
        }
        pub(crate) fn get_slot_draw_loc(this: u32, out: u32, index: u32, order: i32) -> u32 {
            unsafe { super::GET_SLOT_DRAW_LOC_DETOUR.call(this, out, index, order) }
        }
        pub(crate) fn get_slot_is_exit_on_water(this: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_IS_EXIT_ON_WATER_DETOUR.call(this as *const u32, index) }
        }
    }
}

/// `ZTBuildingType::getUpgrade`. `addUpgrade`/`removeUpgrade` stay vanilla: they allocate list nodes from the `0x24`-byte pool
/// bucket, sort the list and refresh the building info UI.
#[detour_mod]
mod upgrade_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::GET_UPGRADE;

    #[detour(GET_UPGRADE)]
    unsafe extern "thiscall" fn get_upgrade_detour(this: *const u32, index: i32) -> *const u32 {
        unsafe { get_upgrade(this as u32, index) as *const u32 }
    }

    /// Real vanilla body for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_upgrade(this: u32, index: i32) -> u32 {
            unsafe { super::GET_UPGRADE_DETOUR.call(this as *const u32, index) as u32 }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { scenery_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype scenery detours: {e:?}");
    }
    if let Err(e) = unsafe { building_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype building detours: {e:?}");
    }
    if let Err(e) = unsafe { shared_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype shared detours: {e:?}");
    }
    if let Err(e) = unsafe { slot_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype slot detours: {e:?}");
    }
    if let Err(e) = unsafe { upgrade_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype upgrade detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::Ordering;

    use super::INITIALISED;

    pub(crate) use super::building_detours::test_real as building_real;
    pub(crate) use super::scenery_detours::test_real as scenery_real;
    pub(crate) use super::shared_detours::test_real as shared_real;
    pub(crate) use super::slot_detours::test_real as slot_real;
    pub(crate) use super::upgrade_detours::test_real as upgrade_real;

    /// Whether [`super::init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour, over the five detour modules.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = super::scenery_detours::status();
        status.extend(super::building_detours::status());
        status.extend(super::shared_detours::status());
        status.extend(super::slot_detours::status());
        status.extend(super::upgrade_detours::status());
        status
    }
}
