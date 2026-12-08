//! `BFOverlayType` (vtable `0x62e58c`, `0x100` bytes) and its subclass `ZTAmbientType` (vtable `0x62e1e8`, `0x120` bytes):
//! the type/factory classes for `BFOverlay` and `ZTAmbient`. Instances are built by vanilla's `loadTypeMembers`
//! (`operator_new`) and live for the whole session; Rust only reads them in place through the `#[repr(C)]` mirrors in
//! [`crate::bfentitytype`] (`BFOverlayType`, `ZTAmbientType`).
//!
//! Detoured so far (ten entries): the class-tag slots of both classes (`getClass`, `isClass`, `isCastClass`), the two
//! `ZTAmbientType` accessors `getNameID` and `getHelpID`, and both `createEntity` factories. Each is at least 6 bytes in
//! vanilla, so retour can patch it.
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
//! ## Differences from vanilla
//! None observable: every answer is the value vanilla computes.

use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{bfoverlay::CONSTRUCTOR as BFOVERLAY_CONSTRUCTOR, standalone::OPERATOR_NEW, ztambient::CONSTRUCTOR as ZTAMBIENT_CONSTRUCTOR};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::ZTAmbientType;
use crate::bfoverlay::BFOVERLAY_SIZE;
use crate::globals::get_module_base;
use crate::util::{get_from_memory, virtual_method};
use crate::vanilla_string::object_bytes;
use crate::ztambient::ZTAMBIENT_SIZE;

/// `CAST_BFOverlayType`, the string object `BFOverlayType::getClass` returns, as an RVA from the `zoo.exe` base.
pub(crate) const OVERLAY_TAG_RVA: u32 = 0x0023_8750;
/// `CAST_ZTAmbientType`, the string object `ZTAmbientType::getClass` returns.
pub(crate) const AMBIENT_TAG_RVA: u32 = 0x0023_8740;

const VTABLE_GET_CLASS: u32 = 0x14;

const NAME_ID: u32 = offset_of!(ZTAmbientType, name_id) as u32;
const HELP_ID: u32 = offset_of!(ZTAmbientType, help_id) as u32;

const _: () = assert!(NAME_ID == 0x100 && HELP_ID == 0x104);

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

#[detour_mod]
mod overlay_detours {
    use super::*;
    use openzt_detour::generated::bfoverlaytype::{CREATE_ENTITY, GET_CLASS, IS_CAST_CLASS, IS_CLASS};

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
    use openzt_detour::generated::ztambienttype::{CREATE_ENTITY, GET_CLASS, GET_HELP_ID, GET_NAME_ID, IS_CAST_CLASS, IS_CLASS};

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
        pub(crate) fn get_name_id(this: u32) -> u32 {
            unsafe { super::GET_NAME_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_help_id(this: u32) -> u32 {
            unsafe { super::GET_HELP_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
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
