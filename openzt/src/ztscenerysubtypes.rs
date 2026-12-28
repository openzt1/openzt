//! `ZTFenceType`, `ZTPathType`, `ZTFoodType`, `ZTTankWallType`, `ZTTankFilterType` and `ZTRubbleType`: the type/factory
//! classes under `ZTSceneryType` (`ztscenerytype.rs`) for fences, paths, food, tank walls, tank filters and rubble.
//! `ZTTankWallType` extends `ZTFenceType`; the other five extend `ZTSceneryType` directly. Instances are built once by
//! each class's vanilla `loadTypeMembers` (`operator_new`) and live for the whole session; Rust only reads them in place
//! through the `#[repr(C)]` mirrors in [`crate::bfentitytype`].
//!
//! Detoured (fifty entries): the class-tag slots of all six classes (`getClass`, `isClass`, `isCastClass`), three behaviour
//! entries (`ZTRubbleType::isWalkableBy`, `ZTFoodType::changeCharacteristic`, `ZTTankFilterType::changeCharacteristic`), the
//! six constructors, both destructor forms of all six classes, the six `createEntity` factories, `ZTFenceType::getAnimRoot`
//! (shared with `ZTTankWallType`), `ZTFenceType::getOpenSound`/`getCloseSound`, and `ZTFoodType`'s category lookup
//! (`getFoodType`) and factory (`create`). Every one is at least 5 bytes in vanilla, so retour can patch it.
//!
//! ## Class tags
//! Each `getClass` answers the string object its class owns: `CAST_ZTFence` (`0x638660`), `CAST_ZTPath` (`0x6386a0`),
//! `CAST_ZTFood` (`0x6386c0`), `TANKWALL_CLASS_NAME` (`0x638720`), `CAST_ZTTankFilter` (`0x6387a0`) and `CAST_ZTRubble`
//! (`0x639100`). They are `{begin, end, capacity}` strings built by static initialisers, so the answers are addresses and the
//! content is read when compared.
//!
//! `isClass` compares string bytes: the class's own tag, then its base class's `isClass`, called directly. The base is
//! `ZTSceneryType::isClass` (`0x4aa3ff`, [`crate::ztscenerytype::scenery_is_class`]: the scenery tag, then the type's own virtual
//! `getClass`) for five classes and `ZTFenceType::isClass` for the tank wall. `isCastClass` compares tag objects by address:
//! the class's own tag, then the scenery tag, then the receiver's virtual `getClass` (vtable `+0x14`). The fence, path, food,
//! tank filter and rubble bodies inline that scenery step; the tank wall body checks its own tag and then calls
//! `ZTFenceType::isCastClass` directly. The virtual branch is a vtable call, so a receiver of any other class answers with
//! its own tag. Every answer is a clean `0`/`1`.
//!
//! ## Behaviour entries
//! - `ZTRubbleType::isWalkableBy` (`0x47c1dd`): `BFEntityType::isWalkableBy` (`0x4147b5`, reached at its address) answers
//!   first and its low byte is returned when it is non-zero or the entity is null. Otherwise an entity whose type passes
//!   `isCastClass(CAST_ZTAnimal)` is walkable when the animal type's rampage start chance (`+0x3f8`) is above zero; anything
//!   else answers the base's `0`. The return value is `AL` only (vanilla's upper three bytes are whatever the base call left),
//!   so the port returns the low byte alone.
//! - `ZTFoodType::changeCharacteristic` (`0x59aef5`): characteristic `0` is the purchase cost (`+0x100`). The cost times
//!   `100.0` (`DAT_00630d64`) is truncated to an integer (`FISTP` qword with truncation, low dword kept), that integer is
//!   changed in place through `BFEntityType::setCharacteristic` (`0x5b0fa3`, [`set_characteristic`] with the integer's
//!   address in the field slot), and the result is converted back with `FILD` and multiplied by `0.01` (`DAT_00635418`). Both
//!   conversions run on the x87 stack because the game keeps the FPU at 24-bit precision; any other characteristic does
//!   nothing.
//! - `ZTTankFilterType::changeCharacteristic` (`0x59b849`): characteristic `0` first calls the receiver's own vtable slot
//!   `+0x4c` (this very function) with the decay time (`+0x170`) in the characteristic position. That call is a no-op for any
//!   non-zero decay time; vanilla recurses without end for a zero one, so the port makes the call only for a non-zero decay
//!   time. It then asks the world manager's `findTypes` (vtable `+0x14`) for every `CAST_ZTMaint` type, ORs `4` into the byte at
//!   `+0x1f0` (`ZTStaffType::dirty_flags`, the maintenance row of the staff-info panel) of each non-null entry that passes its
//!   own `isCastClass(CAST_ZTMaint)`, runs `ZTUI::staffinfo::forceUIUpdate` and returns the result vector's buffer to the pool
//!   (`PoolVec`; the buffer is vanilla-allocated). Unlike the food version it never changes one of the type's own fields.
//!
//! ## Factories
//! Each `createEntity` (`this` is the type) allocates the instance with vanilla's `operator_new`, answers null when that fails
//! and otherwise runs the instance class's constructor over the block with the type as its argument: `ZTFence` (`0x178`
//! bytes), `ZTPath` (`0x15c`), `ZTFood` (`0x158`), `ZTTankWall` (`0x474`), `ZTTankFilter` (`0x1a8`) and `ZTRubble` (`0x164`).
//! The constructors are reached at their addresses (`.hooked()`), where the instance modules' ports run. Vanilla frees an
//! entity with `operator_delete`, so the block must come from `operator_new`.
//!
//! ## Constructors and `getAnimRoot`
//! Each constructor runs its base class's ([`construct_scenery_type`], or [`construct_fence_type`] for the tank wall),
//! initialises its own fields and installs its class vtable:
//! - `ZTFenceType::ZTFenceType` (`0x4bf505`): sets strength `500`, life `10`, decay delta `8`, zeroes decayed life, sound
//!   attenuations/pointers, the ten flag bytes `0x190..0x19a`, `open`/`close` `SNDSound*`, and `ZTSceneryType` byte `+0x128`.
//! - `ZTPathType::ZTPathType` (`0x465c62`): zeroes `cMaterial` (`+0x168`), allocates the `0x18`-byte shape-map head node from
//!   `PoolAlloc`, zeroes the count (`+0x170`), and copies `config_path as u8` into `+0x174`.
//! - `ZTFoodType::ZTFoodType` (`0x465634`): zeroes `cKeeperFoodType` (`+0x168`).
//! - `ZTRubbleType::ZTRubbleType` (`0x51d2cb`): zeroes explosion sound pointer (`+0x168`) and attenuation (`+0x16c`).
//! - `ZTTankFilterType::ZTTankFilterType` (`0x51de26`): sets the seven default dwords `[10, 5, 200, 200, 350, 10, 5]`, builds
//!   the two 8-byte empty sound buffers (`+0x184` via `vanilla_string::construct_buffer`, `+0x190` via `PoolAlloc::allocate(8)`), and zeroes both
//!   attenuations (`+0x19c`, `+0x1a0`).
//! - `ZTFenceType::getAnimRoot` (`0x5b3a44`, inherited by `ZTTankWallType`): forwards directly to `BFEntityType::getAnimRoot`
//!   (`.hooked()`) and returns `out`.
//!
//! ## Destructors
//! Each destructor stores its class vtable, releases its own members and ends in the base destructor
//! ([`destroy_scenery_type`], or [`destroy_fence_type`] for the tank wall). The fence releases its two cached `SNDSound`s
//! through their own vtable slot `0`, the path frees its shape map, the tank filter and the tank wall free two strings each,
//! and food and rubble own nothing of their own. Each class also has a scalar deleting form that adds `operator_delete`.
//!
//! ## Differences from vanilla
//! - The non-deleting destructors return `this`; vanilla leaves `EAX` unspecified and no caller reads it.
//! - Class tags and `ZTFenceType::getAnimRoot`: none observable.
//! - `ZTPathType::ZTPathType` and `ZTFoodType::ZTFoodType` zero `+0x168` (`cMaterial` / `cKeeperFoodType`); vanilla leaves it
//!   uninitialised until `loadCharacteristics_noargs` runs. Struct padding (`ZTFenceType` `+0x19a..0x19c`, `ZTPathType`
//!   `+0x175..0x178`) is left untouched.
//! - `ZTRubbleType::isWalkableBy` with an entity whose type is null returns the base answer instead of reading the null
//!   type's vtable.
//! - `ZTTankFilterType::changeCharacteristic` with a zero decay time does not recurse.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfentitytype::{GET_ANIM_ROOT as BASE_GET_ANIM_ROOT, IS_WALKABLE_BY as BASE_IS_WALKABLE_BY},
    standalone::OPERATOR_NEW,
    ztfence::CONSTRUCTOR as ZTFENCE_CONSTRUCTOR,
    ztfood::CONSTRUCTOR as ZTFOOD_CONSTRUCTOR,
    ztpath::CONSTRUCTOR as ZTPATH_CONSTRUCTOR,
    ztrubble::CONSTRUCTOR as ZTRUBBLE_CONSTRUCTOR,
    zttankfilter::CONSTRUCTOR as ZTTANKFILTER_CONSTRUCTOR,
    zttankwall::CONSTRUCTOR as ZTTANKWALL_CONSTRUCTOR,
    ztui_staffinfo::FORCE_UIUPDATE as STAFFINFO_FORCE_UIUPDATE,
};
use openzt_detour::generated::poolalloc::ALLOCATE as POOL_ALLOCATE;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentity::ENTITY_TYPE;
use crate::bfentitytype::{set_characteristic, ZTAnimalType, ZTSceneryType, ZTStaffType, ZTTankFilterType};
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_rbtree::rb_tree_destroy;
use crate::vanilla_string::{self, c_string_bytes, objects_equal, VanillaString};
use crate::ztanimaltype::{class_tag as animal_class_tag, world_manager};
use crate::ztfence::ZTFENCE_SIZE;
use crate::ztfood::ZTFOOD_SIZE;
use crate::ztpath::ZTPATH_SIZE;
use crate::ztrubble::ZTRUBBLE_SIZE;
use crate::zttankfilter::ZTTANKFILTER_SIZE;
use crate::zttankwall::ZTTANKWALL_SIZE;
use crate::ztscenerytype::{construct_scenery_type, delete_type, destroy_scenery_type, scenery_is_cast_class, scenery_is_class};
use crate::ztunittypes::{class_tag as unit_type_class_tag, TypeClass};

/// `CAST_ZTFence`, the string object `ZTFenceType::getClass` returns, as an RVA from the `zoo.exe` base.
pub(crate) const FENCE_TAG_RVA: u32 = 0x0023_8660;
/// `CAST_ZTPath`, the string object `ZTPathType::getClass` returns.
pub(crate) const PATH_TAG_RVA: u32 = 0x0023_86a0;
/// `CAST_ZTFood`, the string object `ZTFoodType::getClass` returns.
pub(crate) const FOOD_TAG_RVA: u32 = 0x0023_86c0;
/// `TANKWALL_CLASS_NAME`, the string object `ZTTankWallType::getClass` returns.
pub(crate) const TANK_WALL_TAG_RVA: u32 = 0x0023_8720;
/// `CAST_ZTTankFilter`, the string object `ZTTankFilterType::getClass` returns.
pub(crate) const TANK_FILTER_TAG_RVA: u32 = 0x0023_87a0;
/// `CAST_ZTRubble`, the string object `ZTRubbleType::getClass` returns.
pub(crate) const RUBBLE_TAG_RVA: u32 = 0x0023_9100;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// Address of `CAST_ZTFence`.
pub(crate) fn fence_class_tag() -> u32 {
    module_address(FENCE_TAG_RVA)
}

/// Address of `CAST_ZTPath`.
pub(crate) fn path_class_tag() -> u32 {
    module_address(PATH_TAG_RVA)
}

/// Address of `CAST_ZTFood`.
pub(crate) fn food_class_tag() -> u32 {
    module_address(FOOD_TAG_RVA)
}

/// Address of `TANKWALL_CLASS_NAME`.
pub(crate) fn tank_wall_class_tag() -> u32 {
    module_address(TANK_WALL_TAG_RVA)
}

/// Address of `CAST_ZTTankFilter`.
pub(crate) fn tank_filter_class_tag() -> u32 {
    module_address(TANK_FILTER_TAG_RVA)
}

/// Address of `CAST_ZTRubble`.
pub(crate) fn rubble_class_tag() -> u32 {
    module_address(RUBBLE_TAG_RVA)
}

/// The shape shared by the five classes whose base is `ZTSceneryType`: the class's own tag's bytes, else the scenery body.
unsafe fn derived_is_class(this: u32, name: u32, own_tag: u32) -> bool {
    if objects_equal(name, own_tag) {
        return true;
    }
    unsafe { scenery_is_class(this, name) }
}

/// The shape shared by the five classes whose base is `ZTSceneryType`: the class's own tag object, else the scenery body.
unsafe fn derived_is_cast_class(this: u32, candidate: u32, own_tag: u32) -> bool {
    candidate == own_tag || unsafe { scenery_is_cast_class(this, candidate) }
}

/// `ZTFenceType::getClass` (`0x401f9e`).
pub(crate) fn fence_get_class() -> u32 {
    fence_class_tag()
}

/// `ZTFenceType::isClass` (`0x4aa47b`).
pub(crate) unsafe fn fence_is_class(this: u32, name: u32) -> bool {
    unsafe { derived_is_class(this, name, fence_class_tag()) }
}

/// `ZTFenceType::isCastClass` (`0x40f80a`).
pub(crate) unsafe fn fence_is_cast_class(this: u32, candidate: u32) -> bool {
    unsafe { derived_is_cast_class(this, candidate, fence_class_tag()) }
}

/// `ZTPathType::getClass` (`0x401f92`).
pub(crate) fn path_get_class() -> u32 {
    path_class_tag()
}

/// `ZTPathType::isClass` (`0x4aa43a`).
pub(crate) unsafe fn path_is_class(this: u32, name: u32) -> bool {
    unsafe { derived_is_class(this, name, path_class_tag()) }
}

/// `ZTPathType::isCastClass` (`0x40f9a9`).
pub(crate) unsafe fn path_is_cast_class(this: u32, candidate: u32) -> bool {
    unsafe { derived_is_cast_class(this, candidate, path_class_tag()) }
}

/// `ZTFoodType::getClass` (`0x401fa4`).
pub(crate) fn food_get_class() -> u32 {
    food_class_tag()
}

/// `ZTFoodType::isClass` (`0x4aa361`).
pub(crate) unsafe fn food_is_class(this: u32, name: u32) -> bool {
    unsafe { derived_is_class(this, name, food_class_tag()) }
}

/// `ZTFoodType::isCastClass` (`0x40feca`).
pub(crate) unsafe fn food_is_cast_class(this: u32, candidate: u32) -> bool {
    unsafe { derived_is_cast_class(this, candidate, food_class_tag()) }
}

/// `ZTTankWallType::getClass` (`0x402106`).
pub(crate) fn tank_wall_get_class() -> u32 {
    tank_wall_class_tag()
}

/// `ZTTankWallType::isClass` (`0x4aa7e4`): the tank wall tag's bytes, else the fence body, called directly.
pub(crate) unsafe fn tank_wall_is_class(this: u32, name: u32) -> bool {
    if objects_equal(name, tank_wall_class_tag()) {
        return true;
    }
    unsafe { fence_is_class(this, name) }
}

/// `ZTTankWallType::isCastClass` (`0x4110db`): the tank wall tag object, else the fence body, called directly.
pub(crate) unsafe fn tank_wall_is_cast_class(this: u32, candidate: u32) -> bool {
    candidate == tank_wall_class_tag() || unsafe { fence_is_cast_class(this, candidate) }
}

/// `ZTTankFilterType::getClass` (`0x40210c`).
pub(crate) fn tank_filter_get_class() -> u32 {
    tank_filter_class_tag()
}

/// `ZTTankFilterType::isClass` (`0x4aa825`).
pub(crate) unsafe fn tank_filter_is_class(this: u32, name: u32) -> bool {
    unsafe { derived_is_class(this, name, tank_filter_class_tag()) }
}

/// `ZTTankFilterType::isCastClass` (`0x41113b`).
pub(crate) unsafe fn tank_filter_is_cast_class(this: u32, candidate: u32) -> bool {
    unsafe { derived_is_cast_class(this, candidate, tank_filter_class_tag()) }
}

/// `ZTRubbleType::getClass` (`0x4aa6ae`).
pub(crate) fn rubble_get_class() -> u32 {
    rubble_class_tag()
}

/// `ZTRubbleType::isClass` (`0x4aa8a4`).
pub(crate) unsafe fn rubble_is_class(this: u32, name: u32) -> bool {
    unsafe { derived_is_class(this, name, rubble_class_tag()) }
}

/// `ZTRubbleType::isCastClass` (`0x5b0ebb`).
pub(crate) unsafe fn rubble_is_cast_class(this: u32, candidate: u32) -> bool {
    unsafe { derived_is_cast_class(this, candidate, rubble_class_tag()) }
}

/// `BFWorldMgr::findTypes` (vtable `+0x14`): `(out vector*, class tag*, category*, name*)`, `RET 0x10`.
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;
/// Entity types' vtable slot `isCastClass`.
const TYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
/// `ZTTankFilterType`'s vtable slot `changeCharacteristic`.
const TYPE_VTABLE_CHANGE_CHARACTERISTIC: u32 = 0x4c;

const ANIMAL_TYPE_RAMPAGE_CHANCE: u32 = offset_of!(ZTAnimalType, rampage_chance) as u32;
const SCENERY_PURCHASE_COST: u32 = offset_of!(ZTSceneryType, purchase_cost) as u32;
const STAFF_DIRTY_FLAGS: u32 = offset_of!(ZTStaffType, dirty_flags) as u32;
const FILTER_DECAY_TIME: u32 = offset_of!(ZTTankFilterType, decay_time) as u32;
const _: () = assert!(ANIMAL_TYPE_RAMPAGE_CHANCE == 0x3f8 && SCENERY_PURCHASE_COST == 0x100 && STAFF_DIRTY_FLAGS == 0x1f0 && FILTER_DECAY_TIME == 0x170);

/// The maintenance row bit of the staff-info panel in a staff type's dirty byte.
const MAINT_DIRTY_BIT: u8 = 4;

/// `DAT_00630d64` (`100.0f`): the factor that turns a purchase cost into whole cents.
pub(crate) const COST_TO_CENTS_RVA: u32 = 0x0023_0d64;
/// `DAT_00635418` (`0.01f`): the factor that turns whole cents back into a purchase cost.
pub(crate) const CENTS_TO_COST_RVA: u32 = 0x0023_5418;

/// Whether the entity type at `entity_type` passes `isCastClass(tag)`; only the low byte of the answer is defined.
unsafe fn type_is_cast_class(entity_type: u32, tag: u32) -> bool {
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_IS_CAST_CLASS) };
    low_byte_bool(unsafe { is_cast_class(entity_type, tag) })
}

/// `ZTRubbleType::isWalkableBy` (`0x47c1dd`): the base answer's low byte when it is non-zero or `entity` is null; otherwise an
/// animal whose type has a rampage start chance above zero is let through. Only the low byte of the result is defined.
pub(crate) unsafe fn rubble_is_walkable_by(this: u32, entity: u32) -> u32 {
    let base = unsafe { BASE_IS_WALKABLE_BY.hooked()(this as *const u32, entity as *const u32) } as u32;
    if base != 0 || entity == 0 {
        return base;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if entity_type == 0 || !unsafe { type_is_cast_class(entity_type, animal_class_tag()) } {
        return base;
    }
    (get_from_memory::<i32>(entity_type + ANIMAL_TYPE_RAMPAGE_CHANCE) > 0) as u32
}

/// `FLD dword [value]; FMUL dword [factor]` truncated to an integer, low dword kept (`FISTP` qword with the truncation
/// rounding mode; a value out of the 64-bit range gives `0`). The multiply rounds to the FPU's 24-bit precision.
pub(crate) fn x87_scaled_truncation(value: f32, factor: f32) -> i32 {
    let mut result: i64 = 0;
    unsafe {
        std::arch::asm!(
            "fld dword ptr [{value}]",
            "fmul dword ptr [{factor}]",
            "fisttp qword ptr [{result}]",
            value = in(reg) &value,
            factor = in(reg) &factor,
            result = in(reg) &mut result,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    result as i32
}

/// `FILD dword [value]; FMUL dword [factor]; FSTP dword`: the integer is loaded exactly and the product rounds once, to the
/// FPU's 24-bit precision.
pub(crate) fn x87_scaled_float(value: i32, factor: f32) -> f32 {
    let mut result = 0f32;
    unsafe {
        std::arch::asm!(
            "fild dword ptr [{value}]",
            "fmul dword ptr [{factor}]",
            "fstp dword ptr [{result}]",
            value = in(reg) &value,
            factor = in(reg) &factor,
            result = in(reg) &mut result,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    result
}

/// `ZTFoodType::changeCharacteristic` (`0x59aef5`): characteristic `0` changes the purchase cost through its whole-cent
/// integer; any other characteristic does nothing.
pub(crate) unsafe fn food_change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
    if characteristic != 0 {
        return;
    }
    let base = get_module_base("zoo.exe") as u32;
    let to_cents: f32 = get_from_memory(base + COST_TO_CENTS_RVA);
    let from_cents: f32 = get_from_memory(base + CENTS_TO_COST_RVA);
    let mut cents = x87_scaled_truncation(get_from_memory(this + SCENERY_PURCHASE_COST), to_cents);
    unsafe { set_characteristic(&mut cents as *mut i32 as u32, value, change_type) };
    save_to_memory::<f32>(this + SCENERY_PURCHASE_COST, x87_scaled_float(cents, from_cents));
}

/// `ZTTankFilterType::changeCharacteristic` (`0x59b849`): characteristic `0` marks the maintenance row of every maintenance
/// type's staff-info panel entry and refreshes the panel; any other characteristic does nothing.
pub(crate) unsafe fn tank_filter_change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
    if characteristic != 0 {
        return;
    }
    let decay_time: i32 = get_from_memory(this + FILTER_DECAY_TIME);
    if decay_time != 0 {
        let change: unsafe extern "thiscall" fn(u32, i32, i32, u32) = unsafe { virtual_method(this, TYPE_VTABLE_CHANGE_CHARACTERISTIC) };
        unsafe { change(this, decay_time, value, change_type) };
    }

    type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], u32, u32, u32) -> *const [u32; 3];
    let world = world_manager();
    let maint_tag = unit_type_class_tag(TypeClass::Maint);
    let mut found = PoolVec::four_byte_elements();
    let find_types: FindTypes = unsafe { virtual_method(world, WORLD_VTABLE_FIND_TYPES) };
    unsafe { find_types(world, found.out_pointer(), maint_tag, 0, 0) };
    for slot in (found.begin()..found.end()).step_by(4) {
        let maint_type: u32 = get_from_memory(slot);
        if maint_type != 0 && unsafe { type_is_cast_class(maint_type, maint_tag) } {
            save_to_memory::<u8>(maint_type + STAFF_DIRTY_FLAGS, get_from_memory::<u8>(maint_type + STAFF_DIRTY_FLAGS) | MAINT_DIRTY_BIT);
        }
    }
    unsafe { STAFFINFO_FORCE_UIUPDATE.hooked()(this as *const c_void) };
    drop(found);
}

/// `ZTFenceType`'s vtable (`0x63034c`).
const FENCE_TYPE_VTABLE_RVA: u32 = 0x0023_034c;
/// `ZTTankWallType`'s vtable (`0x6305ec`).
const TANK_WALL_TYPE_VTABLE_RVA: u32 = 0x0023_05ec;
/// `ZTPathType`'s vtable (`0x63049c`).
const PATH_TYPE_VTABLE_RVA: u32 = 0x0023_049c;
/// `ZTFoodType`'s vtable (`0x630544`).
const FOOD_TYPE_VTABLE_RVA: u32 = 0x0023_0544;
/// `ZTTankFilterType`'s vtable (`0x630694`).
const TANK_FILTER_TYPE_VTABLE_RVA: u32 = 0x0023_0694;
/// `ZTRubbleType`'s vtable (`0x63073c`).
const RUBBLE_TYPE_VTABLE_RVA: u32 = 0x0023_073c;

/// The `map<int, int>` of a path type's shapes.
const PATH_SHAPES: u32 = 0x16c;
/// The two sound-name strings of a tank filter type.
const FILTER_SOUNDS: [u32; 2] = [0x184, 0x190];
/// The two portal sound-name strings of a tank wall type.
const TANK_WALL_SOUNDS: [u32; 2] = [0x1a4, 0x1b0];

/// Size in bytes of a `map<int, int>` tree node (`ZTPathType` shape map, bucket `0x638008`).
const PATH_SHAPE_NODE_SIZE: u32 = 0x18;
/// Initial buffer capacity of `ZTTankFilterType`'s two sound-name buffers.
const FILTER_SOUND_CAPACITY: u32 = 8;

/// `ZTFenceType::ZTFenceType` (`0x4bf505`): constructs `ZTSceneryType`, writes fence defaults and zeroes, clears `+0x128`,
/// and installs `ZTFenceType`'s vtable. Padding `0x19a..0x19c` is left untouched.
pub(crate) unsafe fn construct_fence_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_scenery_type(this, type_name, subtype, config_path) };
    save_to_memory::<u32>(this + 0x168, 500);
    save_to_memory::<u32>(this + 0x16c, 10);
    save_to_memory::<u32>(this + 0x170, 0);
    save_to_memory::<u32>(this + 0x174, 8);
    for offset in (0x178u32..0x190).step_by(4) {
        save_to_memory::<u32>(this + offset, 0);
    }
    for offset in 0x190u32..0x19a {
        save_to_memory::<u8>(this + offset, 0);
    }
    save_to_memory::<u32>(this + 0x19c, 0);
    save_to_memory::<u32>(this + 0x1a0, 0);
    save_to_memory::<u8>(this + 0x128, 0);
    save_to_memory::<u32>(this, module_address(FENCE_TYPE_VTABLE_RVA));
    this
}

/// The capacity of each of the tank wall type's two strings.
const TANK_WALL_STRING_CAPACITY: u32 = 8;

/// `ZTTankWallType::ZTTankWallType` (`0x51d7dc`): the fence constructor, then two empty 8-byte strings (`+0x1a4`,
/// `+0x1b0`), and installs `ZTTankWallType`'s vtable.
pub(crate) unsafe fn construct_tank_wall_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_fence_type(this, type_name, subtype, config_path) };
    save_to_memory(this + 0x1a4, [0u32; 3]);
    vanilla_string::construct_buffer(this + 0x1a4, TANK_WALL_STRING_CAPACITY);
    save_to_memory::<u8>(get_from_memory::<u32>(this + 0x1a8), 0);
    save_to_memory(this + 0x1b0, [0u32; 3]);
    let buffer = unsafe { POOL_ALLOCATE.original()(TANK_WALL_STRING_CAPACITY) } as u32;
    save_to_memory(this + 0x1b0, [buffer, buffer, buffer.wrapping_add(TANK_WALL_STRING_CAPACITY)]);
    save_to_memory::<u8>(buffer, 0);
    save_to_memory::<u32>(this, module_address(TANK_WALL_TYPE_VTABLE_RVA));
    this
}

/// `ZTPathType::ZTPathType` (`0x465c62`): constructs `ZTSceneryType`, zeroes `cMaterial` (`+0x168`), allocates the empty
/// shape-map head node from `PoolAlloc`, stores `config_path as u8` at `+0x174`, and installs `ZTPathType`'s vtable.
/// Padding `0x175..0x178` is left untouched.
pub(crate) unsafe fn construct_path_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_scenery_type(this, type_name, subtype, config_path) };
    save_to_memory::<u32>(this + 0x168, 0);
    save_to_memory::<u32>(this + 0x16c, 0);
    let head = unsafe { POOL_ALLOCATE.original()(PATH_SHAPE_NODE_SIZE) } as u32;
    save_to_memory::<u32>(this + 0x16c, head);
    save_to_memory::<u32>(this + 0x170, 0);
    save_to_memory::<u8>(this + 0x174, config_path as u8);
    save_to_memory::<u8>(head, 0);
    save_to_memory::<u32>(head + 4, 0);
    save_to_memory::<u32>(head + 8, head);
    save_to_memory::<u32>(head + 12, head);
    save_to_memory::<u32>(this, module_address(PATH_TYPE_VTABLE_RVA));
    this
}

/// `ZTFoodType::ZTFoodType` (`0x465634`): constructs `ZTSceneryType`, zeroes `cKeeperFoodType` (`+0x168`), and installs
/// `ZTFoodType`'s vtable.
pub(crate) unsafe fn construct_food_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_scenery_type(this, type_name, subtype, config_path) };
    save_to_memory::<u32>(this + 0x168, 0);
    save_to_memory::<u32>(this, module_address(FOOD_TYPE_VTABLE_RVA));
    this
}

/// `ZTRubbleType::ZTRubbleType` (`0x51d2cb`): constructs `ZTSceneryType`, installs `ZTRubbleType`'s vtable, and zeroes
/// `+0x168` and `+0x16c`.
pub(crate) unsafe fn construct_rubble_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_scenery_type(this, type_name, subtype, config_path) };
    save_to_memory::<u32>(this, module_address(RUBBLE_TYPE_VTABLE_RVA));
    save_to_memory::<u32>(this + 0x168, 0);
    save_to_memory::<u32>(this + 0x16c, 0);
    this
}

/// `ZTTankFilterType::ZTTankFilterType` (`0x51de26`): constructs `ZTSceneryType`, writes the seven default dwords, builds
/// both 8-byte empty sound buffers (`+0x184` via `vanilla_string::construct_buffer`, `+0x190` via `PoolAlloc::allocate(8)`), zeroes both
/// attenuations, and installs `ZTTankFilterType`'s vtable.
pub(crate) unsafe fn construct_tank_filter_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_scenery_type(this, type_name, subtype, config_path) };
    const DEFAULTS: [u32; 7] = [10, 5, 200, 200, 350, 10, 5];
    for (index, &value) in DEFAULTS.iter().enumerate() {
        save_to_memory::<u32>(this + 0x168 + index as u32 * 4, value);
    }
    save_to_memory::<u32>(this + 0x184, 0);
    save_to_memory::<u32>(this + 0x188, 0);
    save_to_memory::<u32>(this + 0x18c, 0);
    vanilla_string::construct_buffer(this + 0x184, FILTER_SOUND_CAPACITY);
    save_to_memory::<u8>(get_from_memory::<u32>(this + 0x188), 0);

    save_to_memory::<u32>(this + 0x190, 0);
    save_to_memory::<u32>(this + 0x194, 0);
    save_to_memory::<u32>(this + 0x198, 0);
    let buffer = unsafe { POOL_ALLOCATE.original()(FILTER_SOUND_CAPACITY) } as u32;
    save_to_memory::<u32>(this + 0x190, buffer);
    save_to_memory::<u32>(this + 0x194, buffer);
    save_to_memory::<u32>(this + 0x198, buffer.wrapping_add(FILTER_SOUND_CAPACITY));
    save_to_memory::<u8>(buffer, 0);

    save_to_memory::<u32>(this + 0x19c, 0);
    save_to_memory::<u32>(this + 0x1a0, 0);
    save_to_memory::<u32>(this, module_address(TANK_FILTER_TYPE_VTABLE_RVA));
    this
}

/// `ZTFenceType::~ZTFenceType` (`0x50118e`): releases the cached open and close `SNDSound`s through their deleting
/// destructors, then runs the scenery destructor. The sound pointers are left as they were.
pub(crate) unsafe fn destroy_fence_type(this: u32) {
    save_to_memory(this, module_address(FENCE_TYPE_VTABLE_RVA));
    for slot in [FENCE_OPEN_SOUND_OBJECT, FENCE_CLOSE_SOUND_OBJECT] {
        let sound: u32 = get_from_memory(this + slot);
        if sound != 0 {
            let delete: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(sound, 0) };
            unsafe { delete(sound, 1) };
        }
    }
    unsafe { destroy_scenery_type(this) };
}

/// `ZTTankWallType::~ZTTankWallType` (`0x57cbe2`): the two portal sound names (last first), then the fence destructor.
pub(crate) unsafe fn destroy_tank_wall_type(this: u32) {
    save_to_memory(this, module_address(TANK_WALL_TYPE_VTABLE_RVA));
    for string in TANK_WALL_SOUNDS.iter().rev() {
        vanilla_string::free_buffer(this + string);
    }
    unsafe { destroy_fence_type(this) };
}

/// `ZTPathType::~ZTPathType` (`0x504c2f`): the shape map and its head node, then the scenery destructor.
pub(crate) unsafe fn destroy_path_type(this: u32) {
    save_to_memory(this, module_address(PATH_TYPE_VTABLE_RVA));
    rb_tree_destroy(this + PATH_SHAPES, PATH_SHAPE_NODE_SIZE);
    unsafe { destroy_scenery_type(this) };
}

/// `ZTTankFilterType::~ZTTankFilterType` (`0x57d2bc`): the two sound names (last first), then the scenery destructor.
pub(crate) unsafe fn destroy_tank_filter_type(this: u32) {
    save_to_memory(this, module_address(TANK_FILTER_TYPE_VTABLE_RVA));
    for string in FILTER_SOUNDS.iter().rev() {
        vanilla_string::free_buffer(this + string);
    }
    unsafe { destroy_scenery_type(this) };
}

/// `ZTFoodType::~ZTFoodType` (`0x504c24`).
pub(crate) unsafe fn destroy_food_type(this: u32) {
    save_to_memory(this, module_address(FOOD_TYPE_VTABLE_RVA));
    unsafe { destroy_scenery_type(this) };
}

/// `ZTRubbleType::~ZTRubbleType` (`0x57cbd7`).
pub(crate) unsafe fn destroy_rubble_type(this: u32) {
    save_to_memory(this, module_address(RUBBLE_TYPE_VTABLE_RVA));
    unsafe { destroy_scenery_type(this) };
}

/// `DAT_0064e6ec`: the `char*` name of each food category.
const FOOD_CATEGORY_NAMES_RVA: u32 = 0x0024_e6ec;
/// The entity type's `create(arg)`: builds and initialises an entity of the type.
const TYPE_VTABLE_CREATE: u32 = 0x24;

/// `ZTFoodType::getFoodType` (`0x5080ee`): the last type the world lists under `ZTFood` and food category `category`'s
/// name, or `0` when there is none or it fails `isCastClass`.
pub(crate) unsafe fn get_food_type(category: i32) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(answer) = live_support::food_override::get(category) {
        return answer;
    }
    type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], u32, u32, u32) -> *const [u32; 3];
    let name_pointer: u32 = get_from_memory(module_address(FOOD_CATEGORY_NAMES_RVA).wrapping_add((category as u32).wrapping_mul(4)));
    let name = VanillaString::from_bytes(&c_string_bytes(name_pointer));
    let world = world_manager();
    let tag = food_class_tag();
    let mut found = PoolVec::four_byte_elements();
    let find_types: FindTypes = unsafe { virtual_method(world, WORLD_VTABLE_FIND_TYPES) };
    unsafe { find_types(world, found.out_pointer(), tag, tag, name.as_ptr() as u32) };
    if found.is_empty() {
        return 0;
    }
    let food_type: u32 = get_from_memory(found.end() - 4);
    if food_type != 0 && unsafe { type_is_cast_class(food_type, tag) } {
        food_type
    } else {
        0
    }
}

/// `ZTFoodType::create` (`0x48f7ca`): a new entity of the category's food type, or `0` without one.
pub(crate) unsafe fn create_food(category: i32) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(answer) = live_support::food_override::create(category) {
        return answer;
    }
    let food_type = unsafe { get_food_type(category) };
    if food_type == 0 {
        return 0;
    }
    let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(food_type, TYPE_VTABLE_CREATE) };
    unsafe { create(food_type, 0) }
}

/// `ZTFenceType::getAnimRoot` (`0x5b3a44`, inherited by `ZTTankWallType`): delegates directly to `BFEntityType::getAnimRoot`.
pub(crate) unsafe fn fence_get_anim_root(this: u32, out: u32) -> u32 {
    unsafe { BASE_GET_ANIM_ROOT.hooked()(this as *const u32, out as *const c_void) as u32 }
}

/// `SNDSound`'s vtable (`0x00630bc0`) and `GLOBAL_DX8SndMgr` (`0x006380a8`), as RVAs from `zoo.exe`.
const SNDSOUND_VTABLE_RVA: u32 = 0x0023_0bc0;
const DX8_SND_MGR_RVA: u32 = 0x0023_80a8;
const SNDSOUND_SIZE: u32 = 8;
const SNDSOUND_SLOT_ATTEMPT: u32 = 0x08;
const SNDSOUND_SLOT_VALID: u32 = 0x14;
const SNDSOUND_SLOT_SET_ATTENUATION: u32 = 0x48;

const FENCE_OPEN_SOUND_ATTEN: u32 = 0x17c;
const FENCE_CLOSE_SOUND_ATTEN: u32 = 0x180;
const FENCE_OPEN_SOUND_NAME: u32 = 0x188;
const FENCE_CLOSE_SOUND_NAME: u32 = 0x18c;
const FENCE_OPEN_SOUND_OBJECT: u32 = 0x19c;
const FENCE_CLOSE_SOUND_OBJECT: u32 = 0x1a0;

/// Lazy-cached `SNDSound` builder shared by `ZTFenceType::getOpenSound` (`0x4269b5`) and `getCloseSound` (`0x4268b7`).
/// Returns the cached `SNDSound*` if already built, `0` when the type names no sound (or `operator_new` fails; vanilla
/// dereferences null on OOM), or else allocates an 8-byte `SNDSound`, attempts to load the named sound through
/// `GLOBAL_DX8SndMgr`, applies the attenuation when valid, and caches the pointer.
unsafe fn fence_get_sound(this: u32, cached_off: u32, name_off: u32, atten_off: u32) -> i32 {
    let cached = get_from_memory::<u32>(this + cached_off);
    if cached != 0 {
        return cached as i32;
    }
    let name = get_from_memory::<u32>(this + name_off);
    if name == 0 {
        return 0;
    }
    let sound = unsafe { OPERATOR_NEW.hooked()(SNDSOUND_SIZE) } as u32;
    if sound == 0 {
        return 0;
    }
    save_to_memory::<u32>(sound + 4, 0);
    save_to_memory::<u32>(sound, module_address(SNDSOUND_VTABLE_RVA));
    save_to_memory::<u32>(this + cached_off, sound);

    let snd_mgr = get_from_memory::<u32>(module_address(DX8_SND_MGR_RVA));
    let attempt: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(sound, SNDSOUND_SLOT_ATTEMPT) };
    unsafe { attempt(sound, snd_mgr, name) };

    let sound = get_from_memory::<u32>(this + cached_off);
    let valid: unsafe extern "thiscall" fn(u32) -> u8 = unsafe { virtual_method(sound, SNDSOUND_SLOT_VALID) };
    if unsafe { valid(sound) } != 0 {
        let sound = get_from_memory::<u32>(this + cached_off);
        let set_atten: unsafe extern "thiscall" fn(u32, i32) = unsafe { virtual_method(sound, SNDSOUND_SLOT_SET_ATTENUATION) };
        unsafe { set_atten(sound, get_from_memory::<i32>(this + atten_off)) };
    }
    get_from_memory::<i32>(this + cached_off)
}

/// `ZTFenceType::getOpenSound` (`0x4269b5`): lazy-cached open `SNDSound*`, or `0`.
pub(crate) unsafe fn fence_get_open_sound(this: u32) -> i32 {
    unsafe { fence_get_sound(this, FENCE_OPEN_SOUND_OBJECT, FENCE_OPEN_SOUND_NAME, FENCE_OPEN_SOUND_ATTEN) }
}

/// `ZTFenceType::getCloseSound` (`0x4268b7`): lazy-cached close `SNDSound*`, or `0`.
pub(crate) unsafe fn fence_get_close_sound(this: u32) -> i32 {
    unsafe { fence_get_sound(this, FENCE_CLOSE_SOUND_OBJECT, FENCE_CLOSE_SOUND_NAME, FENCE_CLOSE_SOUND_ATTEN) }
}

/// Allocates `size` bytes with vanilla's `operator_new` and runs `construct` over the block; null when the allocation fails.
unsafe fn create_with(size: usize, construct: impl FnOnce(u32) -> u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(size as u32) } as u32;
    if memory == 0 {
        return 0;
    }
    construct(memory)
}

/// `ZTFenceType::createEntity` (`0x5b3a55`): a `ZTFence` of this type.
pub(crate) unsafe fn fence_create_entity(this: u32) -> u32 {
    unsafe { create_with(ZTFENCE_SIZE, |memory| ZTFENCE_CONSTRUCTOR.hooked()(memory as *const u32, this as i32) as u32) }
}

/// `ZTPathType::createEntity` (`0x451b8a`): a `ZTPath` of this type.
pub(crate) unsafe fn path_create_entity(this: u32) -> u32 {
    unsafe { create_with(ZTPATH_SIZE, |memory| ZTPATH_CONSTRUCTOR.hooked()(memory as *const u32, this as *const u32) as u32) }
}

/// `ZTFoodType::createEntity` (`0x4fd1de`): a `ZTFood` of this type.
pub(crate) unsafe fn food_create_entity(this: u32) -> u32 {
    unsafe { create_with(ZTFOOD_SIZE, |memory| ZTFOOD_CONSTRUCTOR.hooked()(memory as *const u32, this as i32) as u32) }
}

/// `ZTTankWallType::createEntity` (`0x45cd6b`): a `ZTTankWall` of this type.
pub(crate) unsafe fn tank_wall_create_entity(this: u32) -> u32 {
    unsafe { create_with(ZTTANKWALL_SIZE, |memory| ZTTANKWALL_CONSTRUCTOR.hooked()(memory as *const u32, this as i32) as u32) }
}

/// `ZTTankFilterType::createEntity` (`0x45d893`): a `ZTTankFilter` of this type.
pub(crate) unsafe fn tank_filter_create_entity(this: u32) -> u32 {
    unsafe { create_with(ZTTANKFILTER_SIZE, |memory| ZTTANKFILTER_CONSTRUCTOR.hooked()(memory as *const u32, this as *const u32) as u32) }
}

/// `ZTRubbleType::createEntity` (`0x48e370`): a `ZTRubble` of this type.
pub(crate) unsafe fn rubble_create_entity(this: u32) -> u32 {
    unsafe { create_with(ZTRUBBLE_SIZE, |memory| ZTRUBBLE_CONSTRUCTOR.hooked()(memory as *const u32, this as *const u32) as u32) }
}

#[detour_mod]
mod fence_detours {
    use super::*;
    use openzt_detour::generated::ztfencetype::{CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_ANIM_ROOT, GET_CLASS, GET_CLOSE_SOUND, GET_OPEN_SOUND, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { fence_get_anim_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_OPEN_SOUND)]
    unsafe extern "thiscall" fn get_open_sound_detour(this: *const c_void) -> i32 {
        unsafe { fence_get_open_sound(this as u32) }
    }

    #[detour(GET_CLOSE_SOUND)]
    unsafe extern "thiscall" fn get_close_sound_detour(this: *const c_void) -> i32 {
        unsafe { fence_get_close_sound(this as u32) }
    }

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        fence_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { fence_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { fence_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const i32 {
        unsafe { fence_create_entity(this as u32) as *const i32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_fence_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_fence_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_fence_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with the constructor detour switched off, so that the tank wall's vanilla constructor chains
        /// into vanilla's.
        pub(crate) fn with_vanilla_constructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour") };
            let result = body();
            unsafe { super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour") };
            result
        }
        /// Runs `body` with the non-deleting destructor's detour switched off, so that vanilla's deleting form and any
        /// derived class's vanilla destructor chain into vanilla's.
        pub(crate) fn with_vanilla_destructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour") };
            let result = body();
            unsafe { super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour") };
            result
        }
        pub(crate) fn get_anim_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_ANIM_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn get_open_sound(this: u32) -> i32 {
            unsafe { super::GET_OPEN_SOUND_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_close_sound(this: u32) -> i32 {
            unsafe { super::GET_CLOSE_SOUND_DETOUR.call(this as *const std::ffi::c_void) }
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
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

#[detour_mod]
mod path_detours {
    use super::*;
    use openzt_detour::generated::ztpathtype::{CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        path_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { path_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { path_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { path_create_entity(this as u32) as *const u32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_path_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_path_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_path_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with the non-deleting destructor's detour switched off, so that vanilla's deleting form and any
        /// derived class's vanilla destructor chain into vanilla's.
        pub(crate) fn with_vanilla_destructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour") };
            let result = body();
            unsafe { super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour") };
            result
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
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

#[detour_mod]
mod food_detours {
    use super::*;
    use openzt_detour::generated::ztfoodtype::{CHANGE_CHARACTERISTIC, CONSTRUCTOR, CREATE, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, GET_FOOD_TYPE, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_FOOD_TYPE)]
    unsafe extern "cdecl" fn get_food_type_detour(category: i32) -> *const u32 {
        unsafe { get_food_type(category) as *const u32 }
    }

    #[detour(CREATE)]
    unsafe extern "cdecl" fn create_detour(category: i32) -> *const u32 {
        unsafe { create_food(category) as *const u32 }
    }

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        food_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { food_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { food_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(CHANGE_CHARACTERISTIC)]
    unsafe extern "thiscall" fn change_characteristic_detour(this: *const u32, characteristic: i32, value: i32, change_type: u32) {
        unsafe { food_change_characteristic(this as u32, characteristic, value, change_type) }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const i32 {
        unsafe { food_create_entity(this as u32) as *const i32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_food_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_food_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_food_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with the non-deleting destructor's detour switched off, so that vanilla's deleting form and any
        /// derived class's vanilla destructor chain into vanilla's.
        pub(crate) fn with_vanilla_destructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::DESTRUCTOR_1_DETOUR.disable().expect("disable destructor detour") };
            let result = body();
            unsafe { super::DESTRUCTOR_1_DETOUR.enable().expect("enable destructor detour") };
            result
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
        pub(crate) fn change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
            unsafe { super::CHANGE_CHARACTERISTIC_DETOUR.call(this as *const u32, characteristic, value, change_type) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

#[detour_mod]
mod tank_wall_detours {
    use super::*;
    use openzt_detour::generated::zttankwalltype::{CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_tank_wall_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        tank_wall_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { tank_wall_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { tank_wall_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { tank_wall_create_entity(this as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_tank_wall_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_tank_wall_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with the non-deleting destructor's detour switched off, so that vanilla's deleting form and any
        /// derived class's vanilla destructor chain into vanilla's.
        pub(crate) fn with_vanilla_destructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour") };
            let result = body();
            unsafe { super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour") };
            result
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
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

#[detour_mod]
mod tank_filter_detours {
    use super::*;
    use openzt_detour::generated::zttankfiltertype::{CHANGE_CHARACTERISTIC, CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        tank_filter_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { tank_filter_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { tank_filter_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(CHANGE_CHARACTERISTIC)]
    unsafe extern "thiscall" fn change_characteristic_detour(this: *const u32, characteristic: i32, value: i32, change_type: u32) {
        unsafe { tank_filter_change_characteristic(this as u32, characteristic, value, change_type) }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { tank_filter_create_entity(this as u32) as *const u32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_tank_filter_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_tank_filter_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_tank_filter_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with the non-deleting destructor's detour switched off, so that vanilla's deleting form and any
        /// derived class's vanilla destructor chain into vanilla's.
        pub(crate) fn with_vanilla_destructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::DESTRUCTOR_1_DETOUR.disable().expect("disable destructor detour") };
            let result = body();
            unsafe { super::DESTRUCTOR_1_DETOUR.enable().expect("enable destructor detour") };
            result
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
        pub(crate) fn change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
            unsafe { super::CHANGE_CHARACTERISTIC_DETOUR.call(this as *const u32, characteristic, value, change_type) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

#[detour_mod]
mod rubble_detours {
    use super::*;
    use openzt_detour::generated::ztrubbletype::{CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS, IS_WALKABLE_BY};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        rubble_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { rubble_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { rubble_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(IS_WALKABLE_BY)]
    unsafe extern "thiscall" fn is_walkable_by_detour(this: *const u32, entity: *const u32) -> u32 {
        unsafe { rubble_is_walkable_by(this as u32, entity as u32) }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { rubble_create_entity(this as u32) as *const u32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_rubble_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_rubble_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_rubble_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with the non-deleting destructor's detour switched off, so that vanilla's deleting form and any
        /// derived class's vanilla destructor chain into vanilla's.
        pub(crate) fn with_vanilla_destructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { super::DESTRUCTOR_1_DETOUR.disable().expect("disable destructor detour") };
            let result = body();
            unsafe { super::DESTRUCTOR_1_DETOUR.enable().expect("enable destructor detour") };
            result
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
        pub(crate) fn is_walkable_by(this: u32, entity: u32) -> u32 {
            unsafe { super::IS_WALKABLE_BY_DETOUR.call(this as *const u32, entity as *const u32) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    unsafe {
        if let Err(e) = fence_detours::init_detours() {
            error!("Failed to initialise ztscenerysubtypes fence detours: {e:?}");
        }
        if let Err(e) = path_detours::init_detours() {
            error!("Failed to initialise ztscenerysubtypes path detours: {e:?}");
        }
        if let Err(e) = food_detours::init_detours() {
            error!("Failed to initialise ztscenerysubtypes food detours: {e:?}");
        }
        if let Err(e) = tank_wall_detours::init_detours() {
            error!("Failed to initialise ztscenerysubtypes tank wall detours: {e:?}");
        }
        if let Err(e) = tank_filter_detours::init_detours() {
            error!("Failed to initialise ztscenerysubtypes tank filter detours: {e:?}");
        }
        if let Err(e) = rubble_detours::init_detours() {
            error!("Failed to initialise ztscenerysubtypes rubble detours: {e:?}");
        }
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::Ordering;

    use super::INITIALISED;

    /// Stands in for `getFoodType` and `create` while a live test sets an answer.
    pub(crate) mod food_override {
        use std::sync::Mutex;

        pub(crate) type Hook = fn(category: i32) -> u32;
        pub(crate) static GET: Mutex<Option<Hook>> = Mutex::new(None);
        pub(crate) static CREATE: Mutex<Option<Hook>> = Mutex::new(None);

        pub(in super::super) fn get(category: i32) -> Option<u32> {
            let hook = *GET.lock().unwrap();
            hook.map(|hook| hook(category))
        }

        pub(in super::super) fn create(category: i32) -> Option<u32> {
            let hook = *CREATE.lock().unwrap();
            hook.map(|hook| hook(category))
        }
    }

    pub(crate) use super::fence_detours::test_real as fence_real;
    pub(crate) use super::food_detours::test_real as food_real;
    pub(crate) use super::path_detours::test_real as path_real;
    pub(crate) use super::rubble_detours::test_real as rubble_real;
    pub(crate) use super::tank_filter_detours::test_real as tank_filter_real;
    pub(crate) use super::tank_wall_detours::test_real as tank_wall_real;

    /// Runs `body` with every constructor detour a vanilla constructor of these classes would reach switched off: the
    /// fence's and the base classes'.
    pub(crate) fn with_vanilla_constructors<R>(body: impl FnOnce() -> R) -> R {
        fence_real::with_vanilla_constructor(|| crate::ztscenerytype::live_support::scenery_real::with_vanilla_constructor(body))
    }

    /// Runs `body` with every destructor detour of these classes and their bases switched off, so that `.vanilla()` of a
    /// destructor runs vanilla's whole chain.
    pub(crate) fn with_vanilla_destructors<R>(body: impl FnOnce() -> R) -> R {
        fence_real::with_vanilla_destructor(|| {
            tank_wall_real::with_vanilla_destructor(|| {
                path_real::with_vanilla_destructor(|| {
                    food_real::with_vanilla_destructor(|| {
                        tank_filter_real::with_vanilla_destructor(|| {
                            rubble_real::with_vanilla_destructor(|| crate::ztscenerytype::live_support::with_vanilla_destructors(body))
                        })
                    })
                })
            })
        })
    }

    /// Whether [`super::init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour, over all six detour modules.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = super::fence_detours::status();
        status.extend(super::path_detours::status());
        status.extend(super::food_detours::status());
        status.extend(super::tank_wall_detours::status());
        status.extend(super::tank_filter_detours::status());
        status.extend(super::rubble_detours::status());
        status
    }
}

#[cfg(test)]
mod tests {
    use super::{x87_scaled_float, x87_scaled_truncation};

    #[test]
    fn truncation_goes_toward_zero_and_keeps_the_low_dword() {
        assert_eq!(x87_scaled_truncation(1.5, 2.0), 3);
        assert_eq!(x87_scaled_truncation(2.75, 1.0), 2);
        assert_eq!(x87_scaled_truncation(-2.75, 1.0), -2);
        assert_eq!(x87_scaled_truncation(-0.5, 1.0), 0);
        assert_eq!(x87_scaled_truncation(4_294_967_296.0, 1.0), 0);
        assert_eq!(x87_scaled_truncation(2_147_483_648.0, 1.0), i32::MIN);
    }

    #[test]
    fn truncation_out_of_the_64_bit_range_yields_zero() {
        assert_eq!(x87_scaled_truncation(1.0e20, 1.0), 0);
        assert_eq!(x87_scaled_truncation(-1.0e20, 1.0), 0);
        assert_eq!(x87_scaled_truncation(f32::NAN, 1.0), 0);
        assert_eq!(x87_scaled_truncation(f32::INFINITY, 1.0), 0);
    }

    #[test]
    fn integer_scaling_is_exact_for_representable_products() {
        assert_eq!(x87_scaled_float(7, 0.5), 3.5);
        assert_eq!(x87_scaled_float(-8, 0.25), -2.0);
        assert_eq!(x87_scaled_float(0, 0.01), 0.0);
        assert_eq!(x87_scaled_float(i32::MIN, 1.0), -2_147_483_648.0);
    }
}
