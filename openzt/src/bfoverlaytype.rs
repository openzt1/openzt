//! `BFOverlayType` (vtable `0x62e58c`, `0x100` bytes) and its subclass `ZTAmbientType` (vtable `0x62e1e8`, `0x120` bytes):
//! the type/factory classes for `BFOverlay` and `ZTAmbient`. Instances are built by vanilla's `loadTypeMembers`
//! (`operator_new`) and live for the whole session; Rust only reads them in place through the `#[repr(C)]` mirrors in
//! [`crate::bfentitytype`] (`BFOverlayType`, `ZTAmbientType`).
//!
//! Detoured so far (seventeen entries): the class-tag slots of both classes (`getClass`, `isClass`, `isCastClass`), the two
//! `ZTAmbientType` accessors `getNameID` and `getHelpID`, both `createEntity` factories, both constructors, all four
//! destructors (non-deleting and scalar-deleting), and `ZTAmbientType::loadCharacteristics_noargs`. Each is at least 6 bytes
//! in vanilla, so retour can patch it.
//!
//! ## Class tags
//! `BFOverlayType::getClass` answers the string object `CAST_BFOverlayType` (`0x638750`), `ZTAmbientType::getClass` answers
//! `CAST_ZTAmbientType` (`0x638740`). `isClass` compares string bytes: the overlay body against its own tag and then against
//! whatever the type's own virtual `getClass` (vtable `+0x14`) returns; the ambient body against its tag and then through the
//! overlay body, called directly. `isCastClass` compares tag objects by address: overlay against its tag then the virtual
//! `getClass`; ambient against its tag, the overlay tag, then the virtual `getClass`. Every answer is a clean `0`/`1`. The
//! virtual branch is a vtable call, so a receiver of any other class answers with its own tag.
//!
//! ## Accessors
//! `ZTAmbientType::getNameID` (`0x401897`) is one read of `cNameID` at `+0x100`, `getHelpID` (`0x401faa`) one read of
//! `cHelpID` at `+0x104`. The `getHelpID` address is also the `getNameID` slot (`+0x20`) of `ZTSceneryType` and the seven
//! scenery-family type vtables below it (`ZTBuildingType`, `ZTFenceType`, `ZTFoodType`, `ZTPathType`, `ZTRubbleType`,
//! `ZTTankFilterType`, `ZTTankWallType`), whose `cNameID` also lives at `+0x104`; the detour answers all nine.
//!
//! ## Factories
//! `createEntity` (vtable `+0x5c`) allocates the instance with vanilla's `operator_new` (`0x154` bytes for `BFOverlay`,
//! `0x160` for `ZTAmbient`), answers null when the allocation fails, and otherwise runs the instance constructor with the
//! type as its argument. The constructors are detoured (`bfoverlay.rs`, `ztambient.rs`), so they are reached through
//! `.hooked()`. Vanilla frees an entity with `operator_delete`, so the memory must come from the same allocator.
//!
//! ## Config loading
//! `ZTAmbientType::loadCharacteristics_noargs` (`0x4c2ec9`) zeroes `0x100..0x110`, runs `BFEntityType::loadCharacteristics_noargs`
//! (the port, `.hooked()`), reads `cNameID`, `cHelpID`, `cSpeed` and `cFrequency` from `Characteristics/Integers` (ANDing their
//! low bytes with the base result), reads `cSoundLoop` into a local and stores `value == 1` at `+0x110` (always written, even
//! with no config; not ANDed into the return value), and looks up `cSoundName` from `Characteristics/Strings` into a scratch
//! pointer and discards it — matching vanilla (and macOS), which never writes `sound_name` at `+0x114` (leaving the constructor's
//! `""`), while still calling `getClass` on a missing key.
//!
//! ## Lifecycle (constructors and destructors)
//! - `BFOverlayType::BFOverlayType` (`0x51cd5e`): runs `BFEntityType::BFEntityType` (`.hooked()`) and installs vtable
//!   `0x62e58c`.
//! - `ZTAmbientType::ZTAmbientType` (`0x51cd83`): runs `BFOverlayType::BFOverlayType`, zeroes `0x100..0x111` (the five
//!   scalar fields; `0x111..0x114` padding is left untouched), allocates a 1-byte `""` buffer from `PoolAlloc` for
//!   `sound_name` (`+0x114`), and installs vtable `0x62e1e8`.
//! - `~BFOverlayType` (`0x57cc7a` non-deleting, `0x62424c` deleting): restores vtable `0x62e58c`, calls `~BFEntityType`
//!   (`.hooked()`), and frees `this` with `operator_delete` when bit 0 of the deleting flag is set.
//! - `~ZTAmbientType` (`0x57cc85` non-deleting, `0x57cccb` deleting): restores vtable `0x62e1e8`, returns `sound_name`'s
//!   buffer to its `PoolAlloc` freelist bucket (or `operator_delete` above `0x80` bytes), calls `~BFOverlayType`, and frees
//!   `this` with `operator_delete` when bit 0 of the deleting flag is set.
//!
//! ## Differences from vanilla
//! - `ZTAmbientType::ZTAmbientType` zeroes the five scalar fields `0x100..0x111` (vanilla leaves them uninitialised until
//!   `loadCharacteristics_noargs` runs). Padding `0x111..0x114` is left untouched.
//! - Non-deleting destructors return `this`; vanilla returns whatever the last helper left in `EAX`, and callers ignore it.
//! - `loadCharacteristics_noargs` returns a clean `0`/`1`, and `cSoundName` uses a scratch pointer rather than a 512-byte
//!   stack buffer.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfentitytype::{
        CONSTRUCTOR as ENTITY_CONSTRUCTOR, DESTRUCTOR_0 as ENTITY_DESTRUCTOR_0, GET_INT as ENTITY_GET_INT,
        LOAD_CHARACTERISTICS_NOARGS as ENTITY_LOAD_CHARACTERISTICS_NOARGS,
    },
    bfoverlay::CONSTRUCTOR as BFOVERLAY_CONSTRUCTOR,
    poolalloc::ALLOCATE as POOL_ALLOCATE,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztambient::CONSTRUCTOR as ZTAMBIENT_CONSTRUCTOR,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{get_string as entity_get_string, ZTAmbientType};
use crate::bfoverlay::BFOVERLAY_SIZE;
use crate::globals::get_module_base;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::object_bytes;
use crate::ztambient::ZTAMBIENT_SIZE;

/// `CAST_BFOverlayType`, the string object `BFOverlayType::getClass` returns, as an RVA from the `zoo.exe` base.
pub(crate) const OVERLAY_TAG_RVA: u32 = 0x0023_8750;
/// `CAST_ZTAmbientType`, the string object `ZTAmbientType::getClass` returns.
pub(crate) const AMBIENT_TAG_RVA: u32 = 0x0023_8740;

/// `BFOverlayType`'s vtable (`0x62e58c`).
const OVERLAY_TYPE_VTABLE_RVA: u32 = 0x0022_e58c;
/// `ZTAmbientType`'s vtable (`0x62e1e8`).
const AMBIENT_TYPE_VTABLE_RVA: u32 = 0x0022_e1e8;
/// Base of the `PoolAlloc` freelist array (`DAT_00638000`).
const POOL_FREELISTS_RVA: u32 = 0x0023_8000;
/// Largest block size managed by `PoolAlloc` freelists; larger blocks go to `operator_delete`.
const POOL_MAX_BYTES: u32 = 0x80;

const VTABLE_GET_CLASS: u32 = 0x14;

const NAME_ID: u32 = offset_of!(ZTAmbientType, name_id) as u32;
const HELP_ID: u32 = offset_of!(ZTAmbientType, help_id) as u32;
const SPEED: u32 = offset_of!(ZTAmbientType, speed) as u32;
const FREQUENCY: u32 = offset_of!(ZTAmbientType, frequency) as u32;
const SOUND_LOOP: u32 = offset_of!(ZTAmbientType, sound_loop) as u32;
const SOUND_NAME: u32 = offset_of!(ZTAmbientType, sound_name) as u32;

const _: () = assert!(NAME_ID == 0x100 && HELP_ID == 0x104 && SPEED == 0x108 && FREQUENCY == 0x10c && SOUND_LOOP == 0x110 && SOUND_NAME == 0x114);

const SECTION_INTEGERS_RVA: u32 = 0x0023_f870;
const SECTION_STRINGS_RVA: u32 = 0x0023_f9e8;
const KEY_NAME_ID_RVA: u32 = 0x0023_f9e0;
const KEY_HELP_ID_RVA: u32 = 0x0023_f9d8;
const KEY_SPEED_RVA: u32 = 0x0024_0b34;
const KEY_FREQUENCY_RVA: u32 = 0x0024_0b28;
const KEY_SOUND_LOOP_RVA: u32 = 0x0024_0b1c;
const KEY_SOUND_NAME_RVA: u32 = 0x0024_0b10;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// Address of `CAST_BFOverlayType`.
pub(crate) fn overlay_class_tag() -> u32 {
    module_address(OVERLAY_TAG_RVA)
}

/// Address of `CAST_ZTAmbientType`.
pub(crate) fn ambient_class_tag() -> u32 {
    module_address(AMBIENT_TAG_RVA)
}

/// `BFOverlayType::getClass` (`0x62426a`).
pub(crate) fn overlay_get_class() -> u32 {
    overlay_class_tag()
}

/// `ZTAmbientType::getClass` (`0x401b46`).
pub(crate) fn ambient_get_class() -> u32 {
    ambient_class_tag()
}

unsafe fn virtual_get_class(this: u32) -> u32 {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) }
}

/// `BFOverlayType::isClass` (`0x4aa774`): whether the string object `name` has the bytes of the overlay tag or of the tag the
/// type's own `getClass` returns.
pub(crate) unsafe fn overlay_is_class(this: u32, name: u32) -> bool {
    let wanted = object_bytes(name);
    if wanted == object_bytes(overlay_class_tag()) {
        return true;
    }
    wanted == object_bytes(unsafe { virtual_get_class(this) })
}

/// `ZTAmbientType::isClass` (`0x4aa730`): the ambient tag's bytes, else the overlay body, called directly.
pub(crate) unsafe fn ambient_is_class(this: u32, name: u32) -> bool {
    if object_bytes(name) == object_bytes(ambient_class_tag()) {
        return true;
    }
    unsafe { overlay_is_class(this, name) }
}

/// `BFOverlayType::isCastClass` (`0x40fdd6`): whether `candidate` is the overlay tag object itself or the one the type's own
/// `getClass` returns.
pub(crate) unsafe fn overlay_is_cast_class(this: u32, candidate: u32) -> bool {
    candidate == overlay_class_tag() || candidate == unsafe { virtual_get_class(this) }
}

/// `ZTAmbientType::isCastClass` (`0x40fd7f`): the ambient tag object, the overlay tag object, or the one the type's own
/// `getClass` returns.
pub(crate) unsafe fn ambient_is_cast_class(this: u32, candidate: u32) -> bool {
    candidate == ambient_class_tag() || candidate == overlay_class_tag() || candidate == unsafe { virtual_get_class(this) }
}

/// `ZTAmbientType::getNameID` (`0x401897`).
pub(crate) fn get_name_id(this: u32) -> u32 {
    get_from_memory(this + NAME_ID)
}

/// `ZTAmbientType::getHelpID` (`0x401faa`), the body the scenery-family `getNameID` slots share.
pub(crate) fn get_help_id(this: u32) -> u32 {
    get_from_memory(this + HELP_ID)
}

/// `BFOverlayType::BFOverlayType` (`0x51cd5e`): constructs `BFEntityType` and installs `BFOverlayType`'s vtable.
pub(crate) unsafe fn construct_overlay_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe {
        ENTITY_CONSTRUCTOR.hooked()(this as *const u32, type_name as *const u32, subtype as *const u32, config_path as *const i8);
    }
    save_to_memory::<u32>(this, module_address(OVERLAY_TYPE_VTABLE_RVA));
    this
}

/// `BFOverlayType::~BFOverlayType` (`0x57cc7a`, non-deleting): restores `BFOverlayType`'s vtable and runs `~BFEntityType`.
pub(crate) unsafe fn destroy_overlay_type(this: u32) {
    save_to_memory::<u32>(this, module_address(OVERLAY_TYPE_VTABLE_RVA));
    unsafe { ENTITY_DESTRUCTOR_0.hooked()(this as *const u32) };
}

/// `BFOverlayType::~BFOverlayType` (`0x62424c`, scalar-deleting): destroys, then frees `this` when bit 0 of `flags` is set.
pub(crate) unsafe fn destroy_and_delete_overlay_type(this: u32, flags: u8) -> u32 {
    unsafe {
        destroy_overlay_type(this);
        if flags & 1 != 0 {
            OPERATOR_DELETE.original()(this);
        }
    }
    this
}

/// `ZTAmbientType::ZTAmbientType` (`0x51cd83`): constructs `BFOverlayType`, zeroes `0x100..0x111` (leaving `0x111..0x114`
/// padding untouched), builds an empty 1-byte `PoolAlloc` string at `+0x114`, and installs `ZTAmbientType`'s vtable.
pub(crate) unsafe fn construct_ambient_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_overlay_type(this, type_name, subtype, config_path) };
    save_to_memory::<u32>(this + NAME_ID, 0);
    save_to_memory::<u32>(this + HELP_ID, 0);
    save_to_memory::<u32>(this + SPEED, 0);
    save_to_memory::<u32>(this + FREQUENCY, 0);
    save_to_memory::<u8>(this + SOUND_LOOP, 0);

    save_to_memory::<u32>(this + SOUND_NAME, 0);
    save_to_memory::<u32>(this + SOUND_NAME + 4, 0);
    save_to_memory::<u32>(this + SOUND_NAME + 8, 0);
    let buffer = unsafe { POOL_ALLOCATE.original()(1) } as u32;
    save_to_memory::<u32>(this + SOUND_NAME, buffer);
    save_to_memory::<u32>(this + SOUND_NAME + 4, buffer);
    save_to_memory::<u32>(this + SOUND_NAME + 8, buffer.wrapping_add(1));
    save_to_memory::<u8>(buffer, 0);

    save_to_memory::<u32>(this, module_address(AMBIENT_TYPE_VTABLE_RVA));
    this
}

/// `ZTAmbientType::~ZTAmbientType` (`0x57cc85`, non-deleting): restores `ZTAmbientType`'s vtable, returns `sound_name`'s
/// buffer to the pool freelist (or `operator_delete` above `0x80` bytes), and runs `~BFOverlayType`.
pub(crate) unsafe fn destroy_ambient_type(this: u32) {
    save_to_memory::<u32>(this, module_address(AMBIENT_TYPE_VTABLE_RVA));
    let begin: u32 = get_from_memory(this + SOUND_NAME);
    let cap: u32 = get_from_memory(this + SOUND_NAME + 8);
    if begin != 0 {
        let size = cap.wrapping_sub(begin);
        if size > POOL_MAX_BYTES {
            unsafe { OPERATOR_DELETE.original()(begin) };
        } else if size > 0 {
            let bucket = (size - 1) >> 3;
            let freelist = module_address(POOL_FREELISTS_RVA) + bucket * 4;
            save_to_memory::<u32>(begin, get_from_memory::<u32>(freelist));
            save_to_memory::<u32>(freelist, begin);
        }
    }
    unsafe { destroy_overlay_type(this) };
}

/// `ZTAmbientType::~ZTAmbientType` (`0x57cccb`, scalar-deleting): destroys, then frees `this` when bit 0 of `flags` is set.
pub(crate) unsafe fn destroy_and_delete_ambient_type(this: u32, flags: u8) -> u32 {
    unsafe {
        destroy_ambient_type(this);
        if flags & 1 != 0 {
            OPERATOR_DELETE.original()(this);
        }
    }
    this
}

/// `BFOverlayType::createEntity` (`0x624270`): a `BFOverlay` of this type in vanilla's allocator, `0` when the allocation fails.
pub(crate) unsafe fn overlay_create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(BFOVERLAY_SIZE as u32) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { BFOVERLAY_CONSTRUCTOR.hooked()(memory as *const u32, this) as u32 }
}

/// `ZTAmbientType::createEntity` (`0x4fc358`): a `ZTAmbient` of this type in vanilla's allocator, `0` when the allocation fails.
pub(crate) unsafe fn ambient_create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(ZTAMBIENT_SIZE as u32) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { ZTAMBIENT_CONSTRUCTOR.hooked()(memory as *const u32, this) as u32 }
}

/// `ZTAmbientType::loadCharacteristics_noargs` (`0x4c2ec9`): zeroes `0x100..0x110`, runs `BFEntityType`'s no-argument loader,
/// reads `cNameID`/`cHelpID`/`cSpeed`/`cFrequency` (ANDed with the base result), reads `cSoundLoop` into `+0x110` (`== 1`,
/// always written), and looks up `cSoundName` into a discarded scratch pointer (leaving `+0x114` untouched, as vanilla does).
pub(crate) unsafe fn ambient_load_characteristics_noargs(this: u32) -> bool {
    save_to_memory::<u32>(this + SPEED, 0);
    save_to_memory::<u32>(this + FREQUENCY, 0);
    save_to_memory::<u32>(this + NAME_ID, 0);
    save_to_memory::<u32>(this + HELP_ID, 0);

    let integers = module_address(SECTION_INTEGERS_RVA) as *const i8;
    let get_int = |key_rva: u32, out: u32| -> bool {
        low_byte_bool(unsafe {
            ENTITY_GET_INT.hooked()(
                this as *const u32,
                integers,
                module_address(key_rva) as *const i8,
                out as *const i32,
                std::ptr::null(),
                false,
            )
        })
    };

    let mut ok = low_byte_bool(unsafe { ENTITY_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32) });
    ok &= get_int(KEY_NAME_ID_RVA, this + NAME_ID);
    ok &= get_int(KEY_HELP_ID_RVA, this + HELP_ID);
    ok &= get_int(KEY_SPEED_RVA, this + SPEED);
    ok &= get_int(KEY_FREQUENCY_RVA, this + FREQUENCY);

    let mut sound_loop: i32 = 0;
    get_int(KEY_SOUND_LOOP_RVA, &mut sound_loop as *mut i32 as u32);
    save_to_memory::<u8>(this + SOUND_LOOP, (sound_loop == 1) as u8);

    // Vanilla reads `cSoundName` into a 512-byte stack buffer and drops it; keep the call so `getClass` runs on a miss.
    let mut sound_name_ptr: u32 = 0;
    unsafe {
        entity_get_string(
            this,
            module_address(SECTION_STRINGS_RVA),
            module_address(KEY_SOUND_NAME_RVA),
            &mut sound_name_ptr as *mut u32 as u32,
            0,
            false,
        );
    }

    ok
}

#[detour_mod]
mod overlay_detours {
    use super::*;
    use openzt_detour::generated::bfoverlaytype::{CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_overlay_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_overlay_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const i32 {
        unsafe { destroy_and_delete_overlay_type(this as u32, flags) as *const i32 }
    }

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        overlay_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { overlay_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { overlay_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { overlay_create_entity(this as u32) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const i32, config_path as *const u8) as u32 }
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn deleting_destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::DESTRUCTOR_1_DETOUR.call(this as *const u32, flags) as u32 }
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
mod ambient_detours {
    use super::*;
    use openzt_detour::generated::ztambienttype::{
        CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, GET_HELP_ID, GET_NAME_ID, IS_CAST_CLASS, IS_CLASS, LOAD_CHARACTERISTICS_NOARGS,
    };

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_ambient_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_ambient_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const i32 {
        unsafe { destroy_and_delete_ambient_type(this as u32, flags) as *const i32 }
    }

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        ambient_get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { ambient_is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { ambient_is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(GET_NAME_ID)]
    unsafe extern "thiscall" fn get_name_id_detour(this: *const u32) -> u32 {
        get_name_id(this as u32)
    }

    #[detour(GET_HELP_ID)]
    unsafe extern "thiscall" fn get_help_id_detour(this: *const u32) -> u32 {
        get_help_id(this as u32)
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { ambient_create_entity(this as u32) as *const u32 }
    }

    #[detour(LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_characteristics_noargs_detour(this: *const c_void) -> u8 {
        unsafe { ambient_load_characteristics_noargs(this as u32) as u8 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const i32, config_path as *const u8) as u32 }
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn deleting_destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::DESTRUCTOR_1_DETOUR.call(this as *const u32, flags) as u32 }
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
        pub(crate) fn get_name_id(this: u32) -> u32 {
            unsafe { super::GET_NAME_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_help_id(this: u32) -> u32 {
            unsafe { super::GET_HELP_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn load_characteristics_noargs(this: u32) -> u8 {
            unsafe { super::LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const std::ffi::c_void) }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { overlay_detours::init_detours() } {
        error!("Failed to initialise bfoverlaytype overlay detours: {e:?}");
    }
    if let Err(e) = unsafe { ambient_detours::init_detours() } {
        error!("Failed to initialise bfoverlaytype ambient detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::Ordering;

    use super::INITIALISED;

    pub(crate) use super::ambient_detours::test_real as ambient_real;
    pub(crate) use super::overlay_detours::test_real as overlay_real;

    /// Whether [`super::init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour, over both detour modules.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = super::overlay_detours::status();
        status.extend(super::ambient_detours::status());
        status
    }
}
