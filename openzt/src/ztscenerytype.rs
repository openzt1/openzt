//! `ZTSceneryType` (vtable `0x6303f4`, `0x168` bytes) and its subclass `ZTBuildingType` (vtable `0x6307e4`, `0x254` bytes):
//! the type/factory classes for `ZTScenery` and `ZTBuilding`. Instances are built by vanilla's `loadTypeMembers`
//! (`operator_new`) and live for the whole session; Rust only reads them in place through the `#[repr(C)]` mirrors in
//! [`crate::bfentitytype`] (`ZTSceneryType`, `ZTBuildingType`).
//!
//! Detoured (thirty-six entries): the destructor chains of both classes and of the embedded `GXImage`, the class-tag slots of both classes (`getClass`, `isClass`, `isCastClass`), the
//! accessors `getHelpID`, `getNumThoughts`, `getRandomThought`, `isWalkableBy`, `isZooGate`, the three bodies the
//! generated table files under `ztbuildingtype` but that belong to `ZTSceneryType` (`getSwims`, `getOnlySwims`,
//! `getSoundRoot`), the six building slot queries (`getSlotLoc`, `getSlotExit`, `getSlotEntrances`, `getSlotOrdering`,
//! `getSlotDrawLoc`, `getSlotIsExitOnWater`), `getUpgrade`, both type constructors, both `createEntity` factories,
//! `SlotType`'s constructor and destructor, both `getAnimRoot` bodies, `getPurchaseCost` and the building's
//! `resolveUserTypes`. `getNameID` (also `ZTAmbientType::getHelpID`) stays vanilla, and so does `vf_return0`
//! (`XOR AL,AL; RET`, too short to patch). The generated table's `ztscenerytype::INIT_STATUS_VARS` is the entity's
//! `ZTScenery::initStatusVars`, detoured in [`crate::ztscenery`].
//!
//! ## Shared addresses
//! One detour changes every vtable that points at its address. `getHelpID` is also `ZTAnimalType`'s slot (a bare `+0x108`
//! read); `getPurchaseCost`, `getSwims`, `getOnlySwims`, `getNumThoughts` and `getRandomThought` serve the eight scenery-family type vtables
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
//! `getSlotIsExitOnWater` returns `0`. `getSlotEntrances` builds its out vector with [`std_vectors::reserve_empty`], so the
//! buffer comes from the pool the caller frees it into.
//!
//! ## Upgrades
//! The type holds the head node of a circular `list<ZTBuildingUpgrade>` at `+0x168`; a node is `{next, prev, payload}`
//! and `getUpgrade(i)` answers the payload address of the `i`th node, or `0` for a negative or past-the-end index.
//! `addUpgrade` and `removeUpgrade` stay vanilla: they take `0x24`-byte nodes from the pool bucket vanilla also frees them
//! into, sort the list with an outlined merge sort and refresh the building info UI, so a port gains nothing and risks the
//! ordering predicate and the freelist refill.
//!
//! ## Construction
//! `ZTSceneryType::ZTSceneryType(this, name, subtype, config_path)` runs the ported `BFEntityType` constructor with the same
//! arguments, then sets the scenery fields: `blocks_los` to `1`, the info-image string (vanilla's `vector<byte>(8)`
//! constructor, a NUL at its end), the `BFCategory` at `+0x154` (a `0x18`-byte head node from the pool that is its own
//! leftmost and rightmost node, size `0`, and at `+0x15c` the low byte of `config_path`, vanilla's copy of the comparator
//! operand), the embedded `GXImage` at `+0x160` (its vtable and a null owned pointer) and the class vtable. `ZTBuildingType`
//! runs that, then takes the upgrade-list head node from vanilla's `0x24`-byte pool bucket (`0x4bbec4`, a self-linked circle)
//! and builds three empty capacity-8 strings (`+0x1d0`, `+0x1dc`, `+0x1f0`). Everything stays on vanilla's allocator,
//! which the destructors return it to.
//! `SlotType()` is an all-zero record with `capacity` `1000`; `~SlotType` returns the four ordering vectors (last first), the
//! draw positions, the user-type ids and the entrances to the pool, sized by capacity. `createEntity` is `operator_new` of the
//! instance size (`0x158` for `ZTScenery`, `0x1d0` for `ZTBuilding`) followed by that instance's constructor.
//!
//! ## Destruction
//! `~ZTSceneryType` stores the class vtable, destroys the `GXImage` (whose owned object goes through its own vtable),
//! frees the esthetic-bonus map, the info-image string and the thought ids, and ends in `~BFEntityType`.
//! `~ZTBuildingType` first frees its byte and word vectors, the colour palettes, the three strings, every slot and every
//! upgrade (name, then node). Both have a scalar deleting form that adds `operator_delete`.
//!
//! ## Animation roots and user types
//! `ZTSceneryType::getAnimRoot` writes the class name from the virtual `getClass`, `/`, and (for a non-empty subtype at
//! `+0xa4`) the subtype and `/`; `ZTBuildingType::getAnimRoot` does the same with the literal `objects` for the class name.
//! Neither adds the type name, unlike `BFEntityType::getAnimRoot`. The scenery body serves six type vtables (scenery, fence,
//! food, path, rubble and tank filter), so the class name must come through the vtable. The result is a vanilla string built
//! by vanilla's range constructor; the temporaries vanilla builds on the way are Rust `Vec`s here.
//! `ZTBuildingType::resolveUserTypes` does nothing unless `isUserType`; otherwise it runs vanilla's `convertListToInts` over
//! every slot (`user_type_names` into `user_type_ids`), re-reading the slot count after each slot. The scenery vtable's slot is
//! `BFEntityType`'s no-op stub, so there is nothing to port there.
//!
//! ## Differences from vanilla
//! - Every byte of a constructed type that vanilla leaves as the allocation held it (`0x100..0x136`, `0x139`, `0x13a`,
//!   `0x15d..0x160`, and in a building `0x16c..0x1ac`, `0x1b8..0x1d0`, `0x1e8..0x1f0`, `0x1fc..0x200`,
//!   `0x23c..0x254`; in a `SlotType` `0x46..0x4c`) is zero. A head node's unwritten bytes are zero too.
//! - `getSlotDrawLoc` for a slot with no draw-location array (null begin pointer) zeroes the out position (vanilla
//!   dereferences null). Its draw-order argument stays unchecked, as in vanilla.
//! - `getNumThoughts` for a user type whose thought-vector pointer is null returns `0` (vanilla dereferences it).
//! - `isWalkableBy` with an entity whose type is null behaves like a null entity (vanilla dereferences the type).
//! - `isZooGate` returns a clean `0`/`1` (vanilla defines only `AL`).
//! - `getUpgrade` for a type whose head-node pointer is null returns `0` (vanilla dereferences it).
//! - `ZTSceneryType::getAnimRoot` for a type whose `getClass` returns null uses an empty class name (vanilla dereferences it).
//! - `ZTBuildingType::resolveUserTypes` returns `0` in `EAX`; vanilla leaves it unspecified and no caller reads it.
//! - The non-deleting destructors return `this`; vanilla leaves whatever the last helper left in `EAX` and no caller
//!   reads it.
//! - `~ZTBuildingType` for a type whose upgrade head pointer is null skips the list (vanilla dereferences it).

use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfentitytype::{CONSTRUCTOR as BASE_CONSTRUCTOR, IS_USER_TYPE, IS_WALKABLE_BY as BASE_IS_WALKABLE_BY},
    poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE, DEALLOCATE_N_4 as POOL_DEALLOCATE_WORDS},
    standalone::{OPERATOR_DELETE, OPERATOR_NEW, SET_BUILDING_UPGRADE},
    ztbuilding::CONSTRUCTOR as ZTBUILDING_CONSTRUCTOR,
    ztbuildingupgrade::CONSTRUCTOR as ZTBUILDINGUPGRADE_CONSTRUCTOR,
    ztscenery::CONSTRUCTOR as ZTSCENERY_CONSTRUCTOR,
    ztui_ncbuildinginfo::FORCE_UPDATE as NCBUILDINGINFO_FORCE_UPDATE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentity::ENTITY_TYPE;
use crate::bfentitytype::{destroy_entity_type, BFEntityType, ZTBuildingSlotType, ZTBuildingType, ZTSceneryType};
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::std_vectors;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_list::{NodeList, UPGRADE_NODE_SIZE};
use crate::vanilla_rbtree::rb_tree_destroy;
use crate::vanilla_string;
use crate::ztbuilding::BUILDING_SIZE;
use crate::ztscenery::ZTSCENERY_SIZE;
use crate::vanilla_string::{c_string_bytes, object_bytes, objects_equal, VanillaString};
use crate::zthabitat::next_game_random;
use crate::ztanimaltype::class_tag as animal_class_tag;

/// `CAST_ZTSceneryType`, the string object `ZTSceneryType::getClass` returns, as an RVA from the `zoo.exe` base.
pub(crate) const SCENERY_TAG_RVA: u32 = 0x0023_8670;
/// `CAST_ZTBuilding`, the string object `ZTBuildingType::getClass` returns.
pub(crate) const BUILDING_TAG_RVA: u32 = 0x0023_8680;
/// `GLOBAL_ZTWorldMgr` pointer in `.data` (`0x00638040`).
const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
/// `BFWorldMgr::getType` vtable slot offset.
const VTABLE_WORLDMGR_GET_TYPE: u32 = 0x0c;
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

const PURCHASE_COST: u32 = offset_of!(ZTSceneryType, purchase_cost) as u32;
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

/// `ZTSceneryType`'s vtable (`0x6303f4`) and `ZTBuildingType`'s (`0x6307e4`).
const SCENERY_TYPE_VTABLE_RVA: u32 = 0x0023_03f4;
const BUILDING_TYPE_VTABLE_RVA: u32 = 0x0023_07e4;
/// `GXImage`'s vtable (`0x630c24`), the one the embedded image at `+0x160` starts with.
const GX_IMAGE_VTABLE_RVA: u32 = 0x0023_0c24;
/// `GXImageBase`'s vtable (`0x635830`), the one a destroyed image is left with.
const GX_IMAGE_BASE_VTABLE_RVA: u32 = 0x0023_5830;
const SCENERY_TYPE_SIZE: u32 = size_of::<ZTSceneryType>() as u32;
const BUILDING_TYPE_SIZE: u32 = size_of::<ZTBuildingType>() as u32;
const BASE_TYPE_SIZE: u32 = size_of::<BFEntityType>() as u32;
const INFO_IMAGE_NAME: u32 = offset_of!(ZTSceneryType, info_image_name) as u32;
/// The `BFCategory` (a `map<int, int>`: head node pointer, size, comparator byte) of the `EstheticBonus` list.
const ESTHETIC_BONUS: u32 = 0x154;
const GX_IMAGE: u32 = 0x160;
/// A `BFCategory` head node: the `0x18`-byte tree node the pool hands out.
const CATEGORY_NODE_SIZE: u32 = 0x18;
/// Initial capacity of every string the constructors build.
const STRING_CAPACITY: u32 = 8;
/// The three `std::string`s of `ZTBuildingType` (sound and animation names).
const BUILDING_STRINGS: [u32; 3] = [0x1d0, 0x1dc, 0x1f0];
/// `vector<vector<GXRGB>>`: one palette of 3-byte colours per entry.
const BUILDING_PALETTES: u32 = 0x218;
const PALETTE_VECTOR_SIZE: u32 = 12;
const COLOUR_SIZE: u32 = 3;
/// The building's vectors of 4-byte elements, in the order vanilla frees them around the palettes.
const BUILDING_WORDS_BEFORE_PALETTES: u32 = 0x224;
const BUILDING_WORDS_AFTER_PALETTES: [u32; 2] = [0x20c, 0x200];
const BUILDING_BYTE_VECTOR: u32 = 0x230;
/// The name string at `+0x8` of an upgrade list node.
const UPGRADE_NAME: u32 = 8;

const SLOT_CAPACITY: u32 = offset_of!(ZTBuildingSlotType, capacity) as u32;
const SLOT_USER_TYPE_IDS: u32 = offset_of!(ZTBuildingSlotType, user_type_ids) as u32;
const SLOT_USER_TYPE_NAMES: u32 = offset_of!(ZTBuildingSlotType, user_type_names) as u32;
const SUBTYPE: u32 = offset_of!(BFEntityType, zt_sub_type) as u32;
/// `"objects"` (`0x638820`): the directory every building's animation root starts with.
const BUILDING_ANIM_DIRECTORY: &[u8] = b"objects";
/// `"/"` (`0x6380a4`).
const PATH_SEPARATOR: &[u8] = b"/";
/// `SlotType::SlotType` gives every slot room for this many draw positions until the loader says otherwise.
const SLOT_DEFAULT_CAPACITY: i32 = 1000;
const SLOT_ORDER_COUNT: u32 = 4;


const _: () = {
    assert!(UPGRADES == 0x168);
    assert!(SLOTS == 0x1ac && SLOT_SIZE == 0x88 && SLOT_POSITION == 0 && SLOT_ENTRANCES == 0x0c && SLOT_EXIT_POSITION == 0x24);
    assert!(SLOT_EXIT_ON_WATER == 0x48 && SLOT_DRAW_POSITIONS == 0x4c && SLOT_DRAW_ORDERS == 0x58);
    assert!(PURCHASE_COST == 0x100 && HELP_ID == 0x108 && SWIMS == 0x12f && ONLY_SWIMS == 0x133);
    assert!(USED_THOUGHTS == 0x13c && USER_DATA == 0x78 && RUBBLEABLE == 0x59);
    assert!(SCENERY_TYPE_SIZE == 0x168 && BUILDING_TYPE_SIZE == 0x254 && BASE_TYPE_SIZE == 0x100 && INFO_IMAGE_NAME == 0x148);
    assert!(SLOT_CAPACITY == 0x30 && SLOT_USER_TYPE_IDS == 0x18 && SLOT_USER_TYPE_NAMES == 0x40 && SUBTYPE == 0xa4);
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
    if objects_equal(name, scenery_class_tag()) {
        return true;
    }
    objects_equal(name, unsafe { virtual_get_class(this) })
}

/// `ZTBuildingType::isClass` (`0x4aa4bc`): the building tag's bytes, else the scenery body, called directly.
pub(crate) unsafe fn building_is_class(this: u32, name: u32) -> bool {
    if objects_equal(name, building_class_tag()) {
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

/// `ZTSceneryType::getPurchaseCost` (`0x40fbb6`).
pub(crate) fn get_purchase_cost(this: u32) -> f32 {
    get_from_memory(this + PURCHASE_COST)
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
        return base() as u32;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if entity_type == 0 {
        return base() as u32;
    }
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_IS_CAST_CLASS) };
    if !low_byte_bool(unsafe { is_cast_class(entity_type, animal_class_tag()) }) {
        return base() as u32;
    }
    if base() {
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
    crate::bfconfigfile::get_keys(config, keys.out_pointer() as u32, module_address(MEMBER_SECTION_RVA));
    (keys.begin()..keys.end()).step_by(4).any(|slot| c_string_bytes(get_from_memory(slot)) == ZOO_GATE_KEY)
}

/// `ZTSceneryType::getSoundRoot` (`0x4a9409`): fills `out` through the type's own `getAnimRoot` (vtable `+0x28`) and returns it.
pub(crate) unsafe fn get_sound_root(this: u32, out: u32) -> u32 {
    let anim_root: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_ANIM_ROOT) };
    unsafe { anim_root(this, out) };
    out
}

/// The animation root `first + "/"`, then `subtype + "/"` when the subtype is not empty.
fn anim_root_bytes(first: &[u8], subtype: &[u8]) -> Vec<u8> {
    let mut root = [first, PATH_SEPARATOR].concat();
    if !subtype.is_empty() {
        root.extend_from_slice(subtype);
        root.extend_from_slice(PATH_SEPARATOR);
    }
    root
}

/// Builds `root` as a vanilla string at `out` (which is not read first) and returns `out`.
unsafe fn write_anim_root(out: u32, root: &[u8]) -> u32 {
    for (index, word) in VanillaString::from_bytes(root).release().into_iter().enumerate() {
        save_to_memory::<u32>(out + index as u32 * 4, word);
    }
    out
}

/// `ZTSceneryType::getAnimRoot` (`0x4f45e2`): the type's class name and `/`, then its subtype and `/` when it has one,
/// written as a vanilla string to `out`; returns `out`. The class name comes from the virtual `getClass` (`+0x14`), so a
/// subclass sharing this body answers with its own. A type whose `getClass` returns null gets an empty class name (vanilla
/// dereferences it).
pub(crate) unsafe fn scenery_get_anim_root(this: u32, out: u32) -> u32 {
    let class = unsafe { virtual_get_class(this) };
    let class_name = if class == 0 { Vec::new() } else { object_bytes(class) };
    unsafe { write_anim_root(out, &anim_root_bytes(&class_name, &object_bytes(this + SUBTYPE))) }
}

/// `ZTBuildingType::getAnimRoot` (`0x4f43ca`): `objects/`, then the subtype and `/` when the type has one, written as a
/// vanilla string to `out`; returns `out`.
pub(crate) unsafe fn building_get_anim_root(this: u32, out: u32) -> u32 {
    unsafe { write_anim_root(out, &anim_root_bytes(BUILDING_ANIM_DIRECTORY, &object_bytes(this + SUBTYPE))) }
}

/// `ZTBuildingType::resolveUserTypes` (`0x4c4496`): for a user type, converts the name list each slot's config left at
/// `user_type_names` into ids in the slot's `user_type_ids` vector, through vanilla's `convertListToInts`. Anything else is
/// left alone. The slot count is read again after every slot, as vanilla does.
pub(crate) unsafe fn building_resolve_user_types(this: u32) {
    if !unsafe { is_user_type(this) } {
        return;
    }
    let mut index = 0;
    while let Some(slot) = slot_record(this, index) {
        crate::bfentitytype::convert_list_to_ints(get_from_memory::<u32>(slot + SLOT_USER_TYPE_NAMES), slot + SLOT_USER_TYPE_IDS);
        index += 1;
    }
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

/// `ZTBuildingUpgrade::ZTBuildingUpgrade` (`0x00590166`): initializes the 28-byte upgrade record (an 8-byte-capacity
/// `std::string` at `+0x0`, populated from `icon_cstr` if non-null and non-empty, followed by `id`, `upkeep`,
/// `adult_change`, and `child_change`) and returns `this`.
pub(crate) fn construct_upgrade(this: u32, id: u32, icon_cstr: u32, upkeep: u32, adult_change: u32, child_change: i32) -> u32 {
    vanilla_string::construct_default(this);
    save_to_memory(this + 0x0c, id);
    save_to_memory(this + 0x10, upkeep);
    save_to_memory(this + 0x14, adult_change);
    save_to_memory(this + 0x18, child_change);
    if icon_cstr != 0 && get_from_memory::<u8>(icon_cstr) != 0 {
        let len = c_string_bytes(icon_cstr).len() as u32;
        vanilla_string::assign_range(this, icon_cstr, icon_cstr.wrapping_add(len));
    }
    this
}

/// `ZTBuildingType::addUpgrade` (`0x0058ff14`): appends a `ZTBuildingUpgrade` if `upgrade_id` is not already in the
/// building type's upgrade list, stably sorts the list by ascending `upkeep` (`+0x10`), and refreshes the non-commerce
/// building info panel.
pub(crate) unsafe fn add_upgrade(this: u32, upgrade_id: i32, icon_cstr: u32, upkeep: i32, adult_change: i32, child_change: i32) {
    let sentinel: u32 = get_from_memory(this + UPGRADES);
    let mut found = false;
    if sentinel != 0 {
        for node in NodeList::sized(sentinel, UPGRADE_NODE_SIZE).nodes() {
            if get_from_memory::<i32>(node + UPGRADE_NODE_PAYLOAD + 0x0c) == upgrade_id {
                found = true;
                break;
            }
        }
    }
    if !found && sentinel != 0 {
        let mut tmp = [0u32; 7];
        let tmp_ptr = tmp.as_mut_ptr() as u32;
        construct_upgrade(tmp_ptr, upgrade_id as u32, icon_cstr, upkeep as u32, adult_change as u32, child_change);
        let mut inserted_node = 0u32;
        crate::std_containers::upgrade_insert(&mut inserted_node as *mut u32 as u32, sentinel, tmp_ptr);
        vanilla_string::free_buffer(tmp_ptr);

        let mut nodes: Vec<u32> = NodeList::sized(sentinel, UPGRADE_NODE_SIZE).nodes().collect();
        if nodes.len() >= 2 {
            nodes.sort_by_key(|&node| get_from_memory::<i32>(node + UPGRADE_NODE_PAYLOAD + 0x10));
            let mut prev = sentinel;
            for &node in &nodes {
                save_to_memory(prev, node);
                save_to_memory(node + 4, prev);
                prev = node;
            }
            save_to_memory(prev, sentinel);
            save_to_memory(sentinel + 4, prev);
        }
    }
    unsafe { NCBUILDINGINFO_FORCE_UPDATE.original()() };
}

/// `ZTBuildingType::removeUpgrade` (`0x0059012d`): removes the first upgrade whose `id` matches `upgrade_id`.
pub(crate) fn remove_upgrade(this: u32, upgrade_id: u32) {
    let sentinel: u32 = get_from_memory(this + UPGRADES);
    if sentinel == 0 {
        return;
    }
    for node in NodeList::sized(sentinel, UPGRADE_NODE_SIZE).nodes() {
        if get_from_memory::<u32>(node + UPGRADE_NODE_PAYLOAD + 0x0c) == upgrade_id {
            let mut next = 0u32;
            crate::std_containers::upgrade_erase(&mut next as *mut u32 as u32, node);
            return;
        }
    }
}

/// `setBuildingUpgrade` (`0x0058feb7`): looks up `target_id` via `GLOBAL_ZTWorldMgr->getType`, verifies it casts to
/// `CAST_ZTBuilding`, and calls `addUpgrade` (`install != 0`) or `removeUpgrade` (`install == 0`).
pub(crate) unsafe fn set_building_upgrade(
    target_id: i32,
    upgrade_id: i32,
    icon_cstr: u32,
    upkeep: i32,
    adult_change: i32,
    child_change: i32,
    install: bool,
) -> bool {
    let base = get_module_base("zoo.exe") as u32;
    let world_mgr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);
    if world_mgr == 0 {
        return false;
    }
    let get_type: unsafe extern "thiscall" fn(*const u32, i32) -> u32 = unsafe { virtual_method(world_mgr, VTABLE_WORLDMGR_GET_TYPE) };
    let entity_type = unsafe { get_type(world_mgr as *const u32, target_id) };
    if entity_type == 0 {
        return false;
    }
    let is_cast_class: unsafe extern "thiscall" fn(*const u32, *const u32) -> u8 =
        unsafe { virtual_method(entity_type, VTABLE_IS_CAST_CLASS) };
    if unsafe { is_cast_class(entity_type as *const u32, (base + BUILDING_TAG_RVA) as *const u32) } == 0 {
        return false;
    }
    if install {
        unsafe { add_upgrade(entity_type, upgrade_id, icon_cstr, upkeep, adult_change, child_change) };
    } else {
        remove_upgrade(entity_type, upgrade_id as u32);
    }
    true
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
    std_vectors::reserve_empty(out, count, POSITION_SIZE);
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

fn zero_range(start: u32, end: u32) {
    for address in (start..end).step_by(4) {
        save_to_memory(address, 0u32);
    }
}

/// An empty string of capacity `STRING_CAPACITY` at `slot` with its first byte cleared.
fn construct_string(slot: u32) {
    vanilla_string::construct_reserved(slot, STRING_CAPACITY);
    save_to_memory(get_from_memory::<u32>(slot + 4), 0u8);
}

/// `ZTSceneryType::ZTSceneryType` (`0x4bf2d4`): the `BFEntityType` constructor with the same three arguments, then the
/// scenery fields. `type_name` and `subtype` are string objects and `config_path` a C string; the byte stored at `+0x15c` is the
/// low byte of `config_path`, vanilla's copy of the category's comparator operand. Everything between `0x100` and `0x168`
/// that vanilla leaves uninitialised is zero.
pub(crate) unsafe fn construct_scenery_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe {
        BASE_CONSTRUCTOR.hooked()(this as *const u32, type_name as *const u32, subtype as *const u32, config_path as *const i8);
        zero_range(this + BASE_TYPE_SIZE, this + SCENERY_TYPE_SIZE);
        save_to_memory(this + offset_of!(ZTSceneryType, blocks_los) as u32, 1u8);

        vanilla_string::construct_buffer(this + INFO_IMAGE_NAME, STRING_CAPACITY);
        save_to_memory(get_from_memory::<u32>(this + INFO_IMAGE_NAME + 4), 0u8);

        let head = POOL_ALLOCATE.original()(CATEGORY_NODE_SIZE) as u32;
        save_to_memory(this + ESTHETIC_BONUS, head);
        save_to_memory(this + ESTHETIC_BONUS + 8, config_path as u8);
        zero_range(head, head + CATEGORY_NODE_SIZE);
        save_to_memory(head + 8, head);
        save_to_memory(head + 12, head);

        save_to_memory(this + GX_IMAGE, module_address(GX_IMAGE_VTABLE_RVA));
        save_to_memory(this, module_address(SCENERY_TYPE_VTABLE_RVA));
    }
    this
}

/// `ZTBuildingType::ZTBuildingType` (`0x45ecdf`): the scenery constructor, then an empty upgrade list (its head node comes from
/// vanilla's pool), three empty strings and zeroed vectors. Every byte vanilla leaves uninitialised in `0x168..0x254` is zero.
pub(crate) unsafe fn construct_building_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe {
        construct_scenery_type(this, type_name, subtype, config_path);
        zero_range(this + SCENERY_TYPE_SIZE, this + BUILDING_TYPE_SIZE);
        crate::vanilla_list::construct(this + UPGRADES, crate::vanilla_list::UPGRADE_NODE_SIZE);
        for slot in BUILDING_STRINGS {
            construct_string(this + slot);
        }
        save_to_memory(this, module_address(BUILDING_TYPE_VTABLE_RVA));
    }
    this
}

/// `ZTSceneryType::createEntity` (`0x412977`): a `ZTScenery` of this type in vanilla's allocator, null when the allocation fails.
pub(crate) unsafe fn scenery_create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(ZTSCENERY_SIZE as u32) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { ZTSCENERY_CONSTRUCTOR.hooked()(memory as *const u32, this as i32) as u32 }
}

/// `ZTBuildingType::createEntity` (`0x45134e`): a `ZTBuilding` of this type in vanilla's allocator, null when the allocation fails.
pub(crate) unsafe fn building_create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(BUILDING_SIZE) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { ZTBUILDING_CONSTRUCTOR.hooked()(memory as *const u32, this as *const u32) as u32 }
}

/// `ZTBuildingType::SlotType::SlotType` (`0x4c033b`): an empty slot record whose `capacity` is `1000`. The bytes vanilla leaves
/// uninitialised (`0x46..0x4c`, among them `exit_on_water`) are zero.
pub(crate) unsafe fn construct_slot_type(this: u32) -> u32 {
    zero_range(this, this + SLOT_SIZE);
    save_to_memory(this + SLOT_CAPACITY, SLOT_DEFAULT_CAPACITY);
    this
}

/// `GXImage::~GXImage` (`0x501098`): releases the owned object at `+0x4` through its own deleting destructor and leaves
/// the `GXImageBase` vtable.
pub(crate) unsafe fn destroy_gx_image(this: u32) {
    save_to_memory(this, module_address(GX_IMAGE_VTABLE_RVA));
    let owned: u32 = get_from_memory(this + 4);
    if owned != 0 {
        let delete: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(owned, 0) };
        unsafe { delete(owned, 1) };
        save_to_memory(this + 4, 0u32);
    }
    save_to_memory(this, module_address(GX_IMAGE_BASE_VTABLE_RVA));
}

/// `ZTSceneryType::~ZTSceneryType` (`0x501080`): the embedded image, the esthetic-bonus map and its head node, the
/// info-image string, the thought ids and then the `BFEntityType` destructor. Every scenery-derived type ends here.
pub(crate) unsafe fn destroy_scenery_type(this: u32) {
    unsafe {
        save_to_memory(this, module_address(SCENERY_TYPE_VTABLE_RVA));
        destroy_gx_image(this + GX_IMAGE);
        rb_tree_destroy(this + ESTHETIC_BONUS, CATEGORY_NODE_SIZE);
        vanilla_string::free_buffer(this + INFO_IMAGE_NAME);
        std_vectors::free_buffer(this + USED_THOUGHTS, std_vectors::WORD_SIZE);
        destroy_entity_type(this);
    }
}

/// Frees each upgrade's name and then its node, and last the head node. A list that was never built is left alone
/// (vanilla dereferences the null head).
fn destroy_upgrades(slot: u32) {
    let head: u32 = get_from_memory(slot);
    if head == 0 {
        return;
    }
    let list = NodeList::sized(head, UPGRADE_NODE_SIZE);
    for node in list.nodes() {
        vanilla_string::free_buffer(node + UPGRADE_NAME);
        list.free_node(node);
    }
    save_to_memory(head, head);
    save_to_memory(head + 4, head);
    list.free_node(head);
}

/// The body of `ZTBuildingType::~ZTBuildingType` (`0x504860`): the building's vectors, strings, slots and upgrades, then
/// the `ZTSceneryType` destructor.
pub(crate) unsafe fn destroy_building_type(this: u32) {
    unsafe {
        save_to_memory(this, module_address(BUILDING_TYPE_VTABLE_RVA));
        std_vectors::free_buffer(this + BUILDING_BYTE_VECTOR, 1);
        std_vectors::free_buffer(this + BUILDING_WORDS_BEFORE_PALETTES, std_vectors::WORD_SIZE);

        let mut palette: u32 = get_from_memory(this + BUILDING_PALETTES);
        let palettes_end: u32 = get_from_memory(this + BUILDING_PALETTES + 4);
        while palette != palettes_end {
            std_vectors::free_buffer(palette, COLOUR_SIZE);
            palette = palette.wrapping_add(PALETTE_VECTOR_SIZE);
        }
        std_vectors::free_buffer(this + BUILDING_PALETTES, PALETTE_VECTOR_SIZE);

        for vector in BUILDING_WORDS_AFTER_PALETTES {
            std_vectors::free_buffer(this + vector, std_vectors::WORD_SIZE);
        }
        for string in BUILDING_STRINGS.iter().rev() {
            vanilla_string::free_buffer(this + string);
        }

        let mut slot: u32 = get_from_memory(this + SLOTS);
        let slots_end: u32 = get_from_memory(this + SLOTS + 4);
        while slot != slots_end {
            destroy_slot_type(slot);
            slot = slot.wrapping_add(SLOT_SIZE);
        }
        std_vectors::free_buffer(this + SLOTS, SLOT_SIZE);

        destroy_upgrades(this + UPGRADES);
        destroy_scenery_type(this);
    }
}

/// The scalar deleting form of a type destructor: `destroy`, then `operator_delete` when bit 0 of `flags` is set.
pub(crate) unsafe fn delete_type(this: u32, flags: u8, destroy: unsafe fn(u32)) -> u32 {
    unsafe {
        destroy(this);
        if flags & 1 != 0 {
            OPERATOR_DELETE.original()(this);
        }
    }
    this
}

/// Returns the buffer of the `{begin, end, capacity}` vector at `vector` to the pool, sized as vanilla sizes it: the whole
/// capacity, in whole elements of `element_size` bytes. A vector without a buffer frees nothing.
unsafe fn free_pool_vector(vector: u32, element_size: i32) {
    let begin: u32 = get_from_memory(vector);
    if begin == 0 {
        return;
    }
    let capacity: u32 = get_from_memory(vector + 8);
    let bytes = (capacity.wrapping_sub(begin) as i32 / element_size) * element_size;
    unsafe { POOL_DEALLOCATE.original()(begin as *const u32, bytes as u32) };
}

/// `ZTBuildingType::SlotType::~SlotType` (`0x4c03cb`): returns the four ordering vectors (last first), the draw positions, the
/// user-type ids and the entrances to the pool.
pub(crate) unsafe fn destroy_slot_type(this: u32) {
    unsafe {
        for order in (0..SLOT_ORDER_COUNT).rev() {
            let vector = this + SLOT_DRAW_ORDERS + order * POSITION_SIZE;
            let begin: u32 = get_from_memory(vector);
            let capacity: u32 = get_from_memory(vector + 8);
            POOL_DEALLOCATE_WORDS.original()(begin as *const u32, (capacity.wrapping_sub(begin) as i32) >> 2);
        }
        free_pool_vector(this + SLOT_DRAW_POSITIONS, POSITION_SIZE as i32);
        free_pool_vector(this + SLOT_USER_TYPE_IDS, 4);
        free_pool_vector(this + SLOT_ENTRANCES, POSITION_SIZE as i32);
    }
}

#[detour_mod]
mod scenery_detours {
    use super::*;
    use openzt_detour::generated::ztscenerytype::{
        CONSTRUCTOR, CREATE_ENTITY, GET_ANIM_ROOT, GET_CLASS, GET_HELP_ID, GET_NUM_THOUGHTS, GET_PURCHASE_COST, GET_RANDOM_THOUGHT, IS_CAST_CLASS, IS_CLASS,
        IS_WALKABLE_BY, IS_ZOO_GATE,
    };

    #[detour(GET_PURCHASE_COST)]
    unsafe extern "thiscall" fn get_purchase_cost_detour(this: *const u32) -> f32 {
        get_purchase_cost(this as u32)
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_scenery_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { scenery_create_entity(this as u32) as *const u32 }
    }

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

    #[detour(GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { scenery_get_anim_root(this as u32, out as u32) as *const u32 }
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
        pub(crate) fn get_anim_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_ANIM_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn get_help_id(this: u32) -> u32 {
            unsafe { super::GET_HELP_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_purchase_cost(this: u32) -> f32 {
            unsafe { super::GET_PURCHASE_COST_DETOUR.call(this as *const u32) }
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
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const i32, config_path as *const u8) as u32 }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
        /// Runs `body` with the constructor detour and the `BFEntityType` constructor's switched off, so that a derived
        /// class's vanilla constructor chains into vanilla's.
        pub(crate) fn with_vanilla_constructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::CONSTRUCTOR_DETOUR.disable().expect("disable scenery type constructor detour") };
            let result = crate::bfentitytype::live_support::real_lifecycle::with_vanilla_constructor(body);
            unsafe { super::CONSTRUCTOR_DETOUR.enable().expect("enable scenery type constructor detour") };
            result
        }
    }
}

/// Both type destructor chains and the embedded `GXImage`'s. The fence, food, path, rubble and tank type destructors
/// reach the `ZTSceneryType` body through its address.
#[detour_mod]
mod destructor_detours {
    use super::*;
    use openzt_detour::generated::gximage::GXIMAGE_0X501098;
    use openzt_detour::generated::ztbuildingtype::{DESTRUCTOR, DESTRUCTOR_BODY_0X504860};
    use openzt_detour::generated::ztscenerytype::{DESTRUCTOR_0, DESTRUCTOR_1};

    #[detour(GXIMAGE_0X501098)]
    unsafe extern "thiscall" fn gx_image_destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_gx_image(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn scenery_destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_scenery_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn scenery_deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_scenery_type) as *const u32 }
    }

    #[detour(DESTRUCTOR_BODY_0X504860)]
    unsafe extern "thiscall" fn building_destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_building_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR)]
    unsafe extern "thiscall" fn building_deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_building_type) as *const u32 }
    }

    /// Runs `body` with these detours and the `BFEntityType` destructor's switched off, so that `.vanilla()` of a
    /// destructor runs vanilla's whole chain.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn with_vanilla_destructors<R>(body: impl FnOnce() -> R) -> R {
        unsafe {
            GXIMAGE_0X501098_DETOUR.disable().expect("disable GXImage destructor detour");
            DESTRUCTOR_1_DETOUR.disable().expect("disable scenery type destructor detour");
            DESTRUCTOR_BODY_0X504860_DETOUR.disable().expect("disable building type destructor detour");
        }
        let result = crate::bfentitytype::live_support::real_lifecycle::with_vanilla_destructor(body);
        unsafe {
            GXIMAGE_0X501098_DETOUR.enable().expect("enable GXImage destructor detour");
            DESTRUCTOR_1_DETOUR.enable().expect("enable scenery type destructor detour");
            DESTRUCTOR_BODY_0X504860_DETOUR.enable().expect("enable building type destructor detour");
        }
        result
    }
}

#[detour_mod]
mod building_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::{CONSTRUCTOR, CREATE_ENTITY, GET_ANIM_ROOT, GET_CLASS, IS_CAST_CLASS, IS_CLASS, RESOLVE_USER_TYPES};

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_building_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { building_create_entity(this as u32) as *const u32 }
    }

    #[detour(GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: u32) -> *const u32 {
        unsafe { building_get_anim_root(this as u32, out) as *const u32 }
    }

    /// `generated.rs` files this as returning `i32`; vanilla leaves `EAX` unspecified and no caller reads it.
    #[detour(RESOLVE_USER_TYPES)]
    unsafe extern "thiscall" fn resolve_user_types_detour(this: *const u32) -> i32 {
        unsafe { building_resolve_user_types(this as u32) };
        0
    }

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
        pub(crate) fn get_anim_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_ANIM_ROOT_DETOUR.call(this as *const u32, out) as u32 }
        }
        pub(crate) fn resolve_user_types(this: u32) {
            unsafe { super::RESOLVE_USER_TYPES_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const i32, config_path as *const u8) as u32 }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

/// The three `ZTSceneryType` bodies `getSwims`, `getOnlySwims` and `getSoundRoot`, in their own module so that a regeneration
/// which moves them only changes the import below.
#[detour_mod]
mod shared_detours {
    use super::*;
    use openzt_detour::generated::ztscenerytype::{GET_ONLY_SWIMS, GET_SOUND_ROOT, GET_SWIMS};

    #[detour(GET_SWIMS)]
    unsafe extern "thiscall" fn get_swims_detour(this: *const c_void) -> u8 {
        get_swims(this as u32)
    }

    #[detour(GET_ONLY_SWIMS)]
    unsafe extern "thiscall" fn get_only_swims_detour(this: *const c_void) -> u8 {
        get_only_swims(this as u32)
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const c_void, out: *const c_void) -> u32 {
        unsafe { get_sound_root(this as u32, out as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_swims(this: u32) -> u8 {
            unsafe { super::GET_SWIMS_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_only_swims(this: u32) -> u8 {
            unsafe { super::GET_ONLY_SWIMS_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_sound_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_SOUND_ROOT_DETOUR.call(this as *const std::ffi::c_void, out as *const std::ffi::c_void) }
        }
    }
}

/// The six `ZTBuildingType` slot queries.
#[detour_mod]
mod slot_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::{GET_SLOT_DRAW_LOC, GET_SLOT_ENTRANCES, GET_SLOT_EXIT, GET_SLOT_IS_EXIT_ON_WATER, GET_SLOT_LOC, GET_SLOT_ORDERING};


    #[detour(GET_SLOT_LOC)]
    unsafe extern "thiscall" fn get_slot_loc_detour(this: *const u32, out: *const u32, index: u32) -> *const u32 {
        unsafe { get_slot_loc(this as u32, out as u32, index) as *const u32 }
    }

    #[detour(GET_SLOT_EXIT)]
    unsafe extern "thiscall" fn get_slot_exit_detour(this: *const u32, out: *const u32, index: u32) -> *const u32 {
        unsafe { get_slot_exit(this as u32, out as u32, index) as *const u32 }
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
    unsafe extern "thiscall" fn get_slot_draw_loc_detour(this: *const u32, out: *const u32, index: u32, order: i32) -> *const u32 {
        unsafe { get_slot_draw_loc(this as u32, out as u32, index, order) as *const u32 }
    }

    #[detour(GET_SLOT_IS_EXIT_ON_WATER)]
    unsafe extern "thiscall" fn get_slot_is_exit_on_water_detour(this: *const u32, index: u32) -> u32 {
        unsafe { get_slot_is_exit_on_water(this as u32, index) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_slot_loc(this: u32, out: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_LOC_DETOUR.call(this as *const u32, out as *const u32, index) as u32 }
        }
        pub(crate) fn get_slot_exit(this: u32, out: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_EXIT_DETOUR.call(this as *const u32, out as *const u32, index) as u32 }
        }
        pub(crate) fn get_slot_entrances(this: u32, out: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_ENTRANCES_DETOUR.call(this as *const u32, out as *const u32, index) as u32 }
        }
        pub(crate) fn get_slot_ordering(this: u32, index: u32, order: i32) -> u32 {
            unsafe { super::GET_SLOT_ORDERING_DETOUR.call(this as *const u32, index, order) as u32 }
        }
        pub(crate) fn get_slot_draw_loc(this: u32, out: u32, index: u32, order: i32) -> u32 {
            unsafe { super::GET_SLOT_DRAW_LOC_DETOUR.call(this as *const u32, out as *const u32, index, order) as u32 }
        }
        pub(crate) fn get_slot_is_exit_on_water(this: u32, index: u32) -> u32 {
            unsafe { super::GET_SLOT_IS_EXIT_ON_WATER_DETOUR.call(this as *const u32, index) }
        }
    }
}

/// `ZTBuildingType`'s upgrade methods (`getUpgrade`, `addUpgrade`, `removeUpgrade`), `ZTBuildingUpgrade`'s constructor,
/// and `setBuildingUpgrade`.
#[detour_mod]
mod upgrade_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::{ADD_UPGRADE, GET_UPGRADE, REMOVE_UPGRADE};

    #[detour(GET_UPGRADE)]
    unsafe extern "thiscall" fn get_upgrade_detour(this: *const u32, index: i32) -> *const u32 {
        unsafe { get_upgrade(this as u32, index) as *const u32 }
    }

    #[detour(ZTBUILDINGUPGRADE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct_upgrade_detour(
        this: *const u32,
        id: *const u32,
        icon_cstr: *const u32,
        upkeep: *const u32,
        adult_change: u32,
        child_change: i32,
    ) -> *const u32 {
        construct_upgrade(this as u32, id as u32, icon_cstr as u32, upkeep as u32, adult_change, child_change) as *const u32
    }

    #[detour(ADD_UPGRADE)]
    unsafe extern "thiscall" fn add_upgrade_detour(
        this: *const u32,
        upgrade_id: i32,
        icon_cstr: *const i8,
        upkeep: i32,
        adult_change: i32,
        child_change: i32,
    ) {
        unsafe { add_upgrade(this as u32, upgrade_id, icon_cstr as u32, upkeep, adult_change, child_change) }
    }

    #[detour(REMOVE_UPGRADE)]
    unsafe extern "thiscall" fn remove_upgrade_detour(this: *const u32, upgrade_id: *const i32) {
        remove_upgrade(this as u32, upgrade_id as u32)
    }

    #[detour(SET_BUILDING_UPGRADE)]
    unsafe extern "cdecl" fn set_building_upgrade_detour(
        target_id: i32,
        upgrade_id: i32,
        icon_cstr: *const i8,
        upkeep: i32,
        adult_change: i32,
        child_change: i32,
        install: i8,
    ) -> bool {
        unsafe { set_building_upgrade(target_id, upgrade_id, icon_cstr as u32, upkeep, adult_change, child_change, install != 0) }
    }

    /// Real vanilla body for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_upgrade(this: u32, index: i32) -> u32 {
            unsafe { super::GET_UPGRADE_DETOUR.call(this as *const u32, index) as u32 }
        }
    }
}

/// `ZTBuildingType::SlotType`'s constructor and destructor. Every `ZTBuildingType::loadCharacteristics_noargs` and the vector
/// helpers behind it reach them through these addresses.
#[detour_mod]
mod slot_type_detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype_slottype::{SLOT_TYPE_0, SLOT_TYPE_1};

    #[detour(SLOT_TYPE_0)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32) -> *const u32 {
        unsafe { construct_slot_type(this as u32) as *const u32 }
    }

    #[detour(SLOT_TYPE_1)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) {
        unsafe { destroy_slot_type(this as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32) -> u32 {
            unsafe { super::SLOT_TYPE_0_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::SLOT_TYPE_1_DETOUR.call(this as *const u32) }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { scenery_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype scenery detours: {e:?}");
    }
    if let Err(e) = unsafe { destructor_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype destructor detours: {e:?}");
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
    if let Err(e) = unsafe { slot_type_detours::init_detours() } {
        error!("Failed to initialise ztscenerytype slot type detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::Ordering;

    use super::INITIALISED;

    pub(crate) use super::building_detours::test_real as building_real;
    pub(crate) use super::destructor_detours::with_vanilla_destructors;
    pub(crate) use super::scenery_detours::test_real as scenery_real;
    pub(crate) use super::shared_detours::test_real as shared_real;
    pub(crate) use super::slot_detours::test_real as slot_real;
    pub(crate) use super::slot_type_detours::test_real as slot_type_real;
    pub(crate) use super::upgrade_detours::test_real as upgrade_real;

    /// Whether [`super::init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour, over the seven detour modules.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = super::scenery_detours::status();
        status.extend(super::destructor_detours::status());
        status.extend(super::building_detours::status());
        status.extend(super::shared_detours::status());
        status.extend(super::slot_detours::status());
        status.extend(super::upgrade_detours::status());
        status.extend(super::slot_type_detours::status());
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anim_root_is_directory_then_subtype() {
        assert_eq!(anim_root_bytes(b"objects", b""), b"objects/");
        assert_eq!(anim_root_bytes(b"objects", b"f"), b"objects/f/");
        assert_eq!(anim_root_bytes(b"ZTScenery", b"male"), b"ZTScenery/male/");
        assert_eq!(anim_root_bytes(b"", b""), b"/");
    }
}
