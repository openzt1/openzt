//! `ZTFenceType`, `ZTPathType`, `ZTFoodType`, `ZTTankWallType`, `ZTTankFilterType` and `ZTRubbleType`: the type/factory
//! classes under `ZTSceneryType` (`ztscenerytype.rs`) for fences, paths, food, tank walls, tank filters and rubble.
//! `ZTTankWallType` extends `ZTFenceType`; the other five extend `ZTSceneryType` directly. Instances are built once by
//! each class's vanilla `loadTypeMembers` (`operator_new`) and live for the whole session; Rust only reads them in place
//! through the `#[repr(C)]` mirrors in [`crate::bfentitytype`].
//!
//! Detoured so far (eighteen entries): the class-tag slots of all six classes (`getClass`, `isClass`, `isCastClass`). Every
//! one is at least 6 bytes in vanilla, so retour can patch it.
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
//! ## Differences from vanilla
//! None observable: every answer is the value vanilla computes.

use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::globals::get_module_base;
use crate::vanilla_string::object_bytes;
use crate::ztscenerytype::{scenery_is_cast_class, scenery_is_class};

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
    if object_bytes(name) == object_bytes(own_tag) {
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
    if object_bytes(name) == object_bytes(tank_wall_class_tag()) {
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

#[detour_mod]
mod fence_detours {
    use super::*;
    use openzt_detour::generated::ztfencetype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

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

#[detour_mod]
mod path_detours {
    use super::*;
    use openzt_detour::generated::ztpathtype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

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

#[detour_mod]
mod food_detours {
    use super::*;
    use openzt_detour::generated::ztfoodtype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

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

#[detour_mod]
mod tank_wall_detours {
    use super::*;
    use openzt_detour::generated::zttankwalltype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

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

#[detour_mod]
mod tank_filter_detours {
    use super::*;
    use openzt_detour::generated::zttankfiltertype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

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

#[detour_mod]
mod rubble_detours {
    use super::*;
    use openzt_detour::generated::ztrubbletype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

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

    pub(crate) use super::fence_detours::test_real as fence_real;
    pub(crate) use super::food_detours::test_real as food_real;
    pub(crate) use super::path_detours::test_real as path_real;
    pub(crate) use super::rubble_detours::test_real as rubble_real;
    pub(crate) use super::tank_filter_detours::test_real as tank_filter_real;
    pub(crate) use super::tank_wall_detours::test_real as tank_wall_real;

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
