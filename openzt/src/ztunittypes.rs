//! The guest and staff entity-type classes: `ZTGuestType` (vtable `0x62e330`) and `ZTStaffType` (`0x62e630`) with its four
//! subclasses `ZTKeeperType` (`0x62e7d8`), `ZTMaintType` (`0x62e704`), `ZTGuideType` (`0x62e8ac`) and `ZTHelicopterType`
//! (`0x62e980`). Both bases extend `ZTUnitType` ([`crate::ztunittype`], `0x1b4` bytes); the four staff subclasses add no
//! vtable slots. The type objects stay vanilla memory: every `ZTGuest`/`ZTStaff` and the AI and habitat code read them by
//! raw offset, and `loadTypeMembers` builds them through `operator_new`. [`crate::bfentitytype`] holds the field mirrors,
//! each with a `size_of` assertion against the `operator_new` size `loadTypeMembers` allocates.
//!
//! Detoured so far: the class tag slots of all six classes (`getClass`, `isClass`, `isCastClass`; 18 detours, one
//! `#[detour_mod]` per class so a single class can be toggled).
//!
//! ## Class tags
//! Each class owns a startup-built `{begin, end, cap}` string object (`CAST_ZTGuest` `0x638700`, `CAST_ZTStaff` `0x638710`,
//! `CAST_ZTKeeper` `0x638760`, `CAST_ZTGuide` `0x638770`, `CAST_ZTMaint` `0x638780`, helicopter `0x638790`). `getClass` is
//! `MOV EAX, tag; RET`. `isClass` compares the argument string's bytes with the class's own tag, then asks the parent class;
//! `isCastClass` compares the argument's address with the tag object's, then asks the parent class. The parent of the four
//! staff subclasses is `ZTStaffType`; `ZTGuestType` and `ZTStaffType` both end the chain in `ZTUnitType`. The chain runs as
//! Rust calls, never through the parents' addresses, so a parent's detour is not re-entered. Every vanilla body returns a
//! clean `0`/`1` in `EAX` (`MOV EAX, 1` or `XOR EAX, EAX`), so the detours return the same.
//!
//! ## Layout notes
//! - `ZTStaffType`'s constructor writes a `u16` at `+0x1f0` (`dirty_flags`), so the class ends at `+0x1f4`; `ZTKeeperType`,
//!   `ZTMaintType`, `ZTGuideType` and `ZTHelicopterType` start their own fields there.
//! - `ZTMaintType::task_availability` (`+0x200`) is a `vector<bool>` in the start-iterator, finish-iterator,
//!   end-of-storage layout ([`crate::bfentitytype::MsvcVecBool`]), not the three-pointer layout of `vector<T>`. The
//!   constructor zeroes it, then `initTaskAvailability` resizes it to four bits and sets bits from the installed expansions.
//! - `ZTKeeperType`'s `cSicklyAnimalPct` is not a field. It is the process global [`SICKLY_ANIMAL_PCT_RVA`], written by
//!   `ZTKeeperType::loadCharacteristics_noargs` (default `10`) and by the keyed reader, and read by `ZTAnimal::isSickly` and
//!   `ZTAnimal::setEgg`.
//! - Every constructor takes three stack arguments (the type name, the subtype name and the config path) and ends in
//!   `RET 0xc`; the keeper, maintenance, guide and helicopter constructors forward all three to `ZTStaffType`'s.
//! - `changeCharacteristic` (keeper, maintenance, guide) calls `BFEntityType::setCharacteristic` (`0x5b0fa3`, thiscall with
//!   an unused `this`, three stack arguments) to change one field, then ORs a bit into `dirty_flags` and calls
//!   `ZTUI::staffinfo::forceUIUpdate` (`0x5b0f93`), which ignores `ECX`. Change type `0` adds, `1` sets, `2` adds a percentage.
//!   Keeper characteristic `0` changes `+0x100` (bit 1 for expansion `2`, bit 4 for expansion `1`, otherwise bit 2);
//!   keeper characteristic `1` changes `+0x200` and runs only for expansion `1`. Maintenance `0`/`1` change `+0x1f4`/`+0x1f8`
//!   (bits 1 and 2); guide `0` changes `+0x1f8` (bit 1).
//! - `ZTStaffType::loadTypeMembers`'s guide branch compares against the string at `0x64326c` (`"tour"`). The decompile's
//!   `s_ZTScriptMgr_00643260` is the nearest label to the begin pointer in the end-pointer arithmetic, not a string the
//!   code uses.

use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::globals::get_module_base;
use crate::vanilla_string::object_bytes;
use crate::ztunittype::{is_cast_class as unit_is_cast_class, is_class as unit_is_class};

/// `GLOBAL_KEEPER_SICKLY_ANIMAL_PCT` (`0x6386f8`): the percentage of max health below which an animal counts as sickly.
pub(crate) const SICKLY_ANIMAL_PCT_RVA: u32 = 0x0023_86f8;

/// The six classes this module covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeClass {
    Guest,
    Staff,
    Keeper,
    Maint,
    Guide,
    Helicopter,
}

impl TypeClass {
    pub(crate) const ALL: [TypeClass; 6] = [TypeClass::Guest, TypeClass::Staff, TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide, TypeClass::Helicopter];

    fn index(self) -> usize {
        self as usize
    }

    /// Vtable RVA the class's constructor installs.
    pub(crate) fn vtable_rva(self) -> u32 {
        match self {
            TypeClass::Guest => 0x0022_e330,
            TypeClass::Staff => 0x0022_e630,
            TypeClass::Keeper => 0x0022_e7d8,
            TypeClass::Maint => 0x0022_e704,
            TypeClass::Guide => 0x0022_e8ac,
            TypeClass::Helicopter => 0x0022_e980,
        }
    }

    /// Bytes `loadTypeMembers` allocates for the class (`ZTStaffType`'s own size is the extent of its constructor's stores).
    pub(crate) fn size(self) -> u32 {
        use crate::bfentitytype::{ZTGuestType, ZTGuideType, ZTHelicopterType, ZTKeeperType, ZTMaintType, ZTStaffType};
        use std::mem::size_of;
        (match self {
            TypeClass::Guest => size_of::<ZTGuestType>(),
            TypeClass::Staff => size_of::<ZTStaffType>(),
            TypeClass::Keeper => size_of::<ZTKeeperType>(),
            TypeClass::Maint => size_of::<ZTMaintType>(),
            TypeClass::Guide => size_of::<ZTGuideType>(),
            TypeClass::Helicopter => size_of::<ZTHelicopterType>(),
        }) as u32
    }

    /// RVA of the class-tag string object `getClass` returns.
    pub(crate) fn tag_rva(self) -> u32 {
        match self {
            TypeClass::Guest => 0x0023_8700,
            TypeClass::Staff => 0x0023_8710,
            TypeClass::Keeper => 0x0023_8760,
            TypeClass::Maint => 0x0023_8780,
            TypeClass::Guide => 0x0023_8770,
            TypeClass::Helicopter => 0x0023_8790,
        }
    }

    /// The class `isClass`/`isCastClass` ask next; `None` ends the chain in `ZTUnitType`.
    pub(crate) fn base(self) -> Option<TypeClass> {
        match self {
            TypeClass::Guest | TypeClass::Staff => None,
            TypeClass::Keeper | TypeClass::Maint | TypeClass::Guide | TypeClass::Helicopter => Some(TypeClass::Staff),
        }
    }

    pub(crate) fn test_name(self) -> &'static str {
        match self {
            TypeClass::Guest => "ZTGUESTTYPE",
            TypeClass::Staff => "ZTSTAFFTYPE",
            TypeClass::Keeper => "ZTKEEPERTYPE",
            TypeClass::Maint => "ZTMAINTTYPE",
            TypeClass::Guide => "ZTGUIDETYPE",
            TypeClass::Helicopter => "ZTHELICOPTERTYPE",
        }
    }
}

/// Address of `class`'s class-tag string object (what its `getClass` returns).
pub(crate) fn class_tag(class: TypeClass) -> u32 {
    get_module_base("zoo.exe") as u32 + class.tag_rva()
}

/// `getClass` of every class in the family: the address of the class's own tag object.
pub(crate) fn get_class(class: TypeClass) -> u32 {
    class_tag(class)
}

/// `isClass` (guest `0x40175b`, staff `0x4aa5ae`, keeper `0x4aa6b4`, maintenance `0x4aa570`, guide `0x4aa6f2`,
/// helicopter `0x4aa866`): whether the string object `name` has the same bytes as the class's own tag, or else as a parent
/// class's tag (staff classes ask `ZTStaffType`, then `ZTUnitType`; the guest asks `ZTUnitType`).
pub(crate) unsafe fn is_class(class: TypeClass, this: u32, name: u32) -> bool {
    if object_bytes(name) == object_bytes(class_tag(class)) {
        return true;
    }
    match class.base() {
        Some(base) => unsafe { is_class(base, this, name) },
        None => unsafe { unit_is_class(this, name) },
    }
}

/// `isCastClass` (guest `0x40fb0d`, staff `0x40fe86`, keeper `0x40fea8`, maintenance `0x40ff21`, guide `0x412647`,
/// helicopter `0x40d401`): whether `candidate` is the class's own tag object (by address), or else answers to a parent class.
pub(crate) unsafe fn is_cast_class(class: TypeClass, this: u32, candidate: u32) -> bool {
    if candidate == class_tag(class) {
        return true;
    }
    match class.base() {
        Some(base) => unsafe { is_cast_class(base, this, candidate) },
        None => unsafe { unit_is_cast_class(this, candidate) },
    }
}

#[detour_mod]
mod guest_detours {
    use super::*;
    use openzt_detour::generated::ztguesttype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Guest) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Guest, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Guest, this as u32, class as u32) as u32 }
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
mod staff_detours {
    use super::*;
    use openzt_detour::generated::ztstafftype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Staff) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Staff, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Staff, this as u32, class as u32) as u32 }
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
mod keeper_detours {
    use super::*;
    use openzt_detour::generated::ztkeepertype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Keeper) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Keeper, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Keeper, this as u32, class as u32) as u32 }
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
mod maint_detours {
    use super::*;
    use openzt_detour::generated::ztmainttype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const i32) -> *const u32 {
        get_class(TypeClass::Maint) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const i32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Maint, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const i32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Maint, this as u32, class as u32) as u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const i32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const i32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const i32, class as *const i8) }
        }
    }
}

#[detour_mod]
mod guide_detours {
    use super::*;
    use openzt_detour::generated::ztguidetype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Guide) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Guide, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Guide, this as u32, class as u32) as u32 }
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
mod helicopter_detours {
    use super::*;
    use openzt_detour::generated::zthelicoptertype::{GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Helicopter) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Helicopter, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Helicopter, this as u32, class as u32) as u32 }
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

static INITIALISED: [AtomicBool; 6] = [const { AtomicBool::new(false) }; 6];

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    let results = unsafe {
        [
            (TypeClass::Guest, guest_detours::init_detours()),
            (TypeClass::Staff, staff_detours::init_detours()),
            (TypeClass::Keeper, keeper_detours::init_detours()),
            (TypeClass::Maint, maint_detours::init_detours()),
            (TypeClass::Guide, guide_detours::init_detours()),
            (TypeClass::Helicopter, helicopter_detours::init_detours()),
        ]
    };
    for (class, result) in results {
        if let Err(e) = result {
            error!("Failed to initialise {class:?} type detours: {e:?}");
        }
        INITIALISED[class.index()].store(true, Ordering::SeqCst);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::{
        ztguesttype::{CONSTRUCTOR as GUEST_CONSTRUCTOR, DESTRUCTOR_0 as GUEST_DESTRUCTOR},
        ztguidetype::{CONSTRUCTOR as GUIDE_CONSTRUCTOR, DESTRUCTOR_1 as GUIDE_DESTRUCTOR},
        zthelicoptertype::{CONSTRUCTOR as HELICOPTER_CONSTRUCTOR, DESTRUCTOR_1 as HELICOPTER_DESTRUCTOR},
        ztkeepertype::{CONSTRUCTOR as KEEPER_CONSTRUCTOR, DESTRUCTOR_0 as KEEPER_DESTRUCTOR},
        ztmainttype::{CONSTRUCTOR as MAINT_CONSTRUCTOR, DESTRUCTOR_0 as MAINT_DESTRUCTOR},
        ztstafftype::{CONSTRUCTOR as STAFF_CONSTRUCTOR, DESTRUCTOR_0 as STAFF_DESTRUCTOR},
    };

    use super::{TypeClass, INITIALISED};
    use crate::vanilla_string::VanillaString;

    pub(crate) fn initialised(class: TypeClass) -> bool {
        INITIALISED[class.index()].load(std::sync::atomic::Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour of `class`.
    pub(crate) fn detour_status(class: TypeClass) -> Vec<(&'static str, bool)> {
        match class {
            TypeClass::Guest => super::guest_detours::status(),
            TypeClass::Staff => super::staff_detours::status(),
            TypeClass::Keeper => super::keeper_detours::status(),
            TypeClass::Maint => super::maint_detours::status(),
            TypeClass::Guide => super::guide_detours::status(),
            TypeClass::Helicopter => super::helicopter_detours::status(),
        }
    }

    /// The real vanilla `getClass` of `class`, bypassing the port.
    pub(crate) fn real_get_class(class: TypeClass, this: u32) -> u32 {
        use super::*;
        match class {
            TypeClass::Guest => guest_detours::test_real::get_class(this),
            TypeClass::Staff => staff_detours::test_real::get_class(this),
            TypeClass::Keeper => keeper_detours::test_real::get_class(this),
            TypeClass::Maint => maint_detours::test_real::get_class(this),
            TypeClass::Guide => guide_detours::test_real::get_class(this),
            TypeClass::Helicopter => helicopter_detours::test_real::get_class(this),
        }
    }

    /// The real vanilla `isClass` of `class`, bypassing the port.
    pub(crate) fn real_is_class(class: TypeClass, this: u32, name: u32) -> u32 {
        use super::*;
        match class {
            TypeClass::Guest => guest_detours::test_real::is_class(this, name),
            TypeClass::Staff => staff_detours::test_real::is_class(this, name),
            TypeClass::Keeper => keeper_detours::test_real::is_class(this, name),
            TypeClass::Maint => maint_detours::test_real::is_class(this, name),
            TypeClass::Guide => guide_detours::test_real::is_class(this, name),
            TypeClass::Helicopter => helicopter_detours::test_real::is_class(this, name),
        }
    }

    /// The real vanilla `isCastClass` of `class`, bypassing the port.
    pub(crate) fn real_is_cast_class(class: TypeClass, this: u32, candidate: u32) -> u32 {
        use super::*;
        match class {
            TypeClass::Guest => guest_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Staff => staff_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Keeper => keeper_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Maint => maint_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Guide => guide_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Helicopter => helicopter_detours::test_real::is_cast_class(this, candidate),
        }
    }

    /// `class`'s `getClass` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_get_class(class: TypeClass, this: u32) -> u32 {
        use openzt_detour::generated::{ztguesttype, zthelicoptertype, ztguidetype, ztkeepertype, ztmainttype, ztstafftype};
        let (this_u32, this_i32) = (this as *const u32, this as *const i32);
        unsafe {
            (match class {
                TypeClass::Guest => ztguesttype::GET_CLASS.hooked()(this_u32),
                TypeClass::Staff => ztstafftype::GET_CLASS.hooked()(this_u32),
                TypeClass::Keeper => ztkeepertype::GET_CLASS.hooked()(this_u32),
                TypeClass::Maint => ztmainttype::GET_CLASS.hooked()(this_i32),
                TypeClass::Guide => ztguidetype::GET_CLASS.hooked()(this_u32),
                TypeClass::Helicopter => zthelicoptertype::GET_CLASS.hooked()(this_u32),
            }) as u32
        }
    }

    /// `class`'s `isClass` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_is_class(class: TypeClass, this: u32, name: u32) -> u32 {
        use openzt_detour::generated::{ztguesttype, zthelicoptertype, ztguidetype, ztkeepertype, ztmainttype, ztstafftype};
        let (this_u32, this_i32, name) = (this as *const u32, this as *const i32, name as *const i8);
        unsafe {
            match class {
                TypeClass::Guest => ztguesttype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Staff => ztstafftype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Keeper => ztkeepertype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Maint => ztmainttype::IS_CLASS.hooked()(this_i32, name),
                TypeClass::Guide => ztguidetype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Helicopter => zthelicoptertype::IS_CLASS.hooked()(this_u32, name),
            }
        }
    }

    /// `class`'s `isCastClass` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_is_cast_class(class: TypeClass, this: u32, candidate: u32) -> u32 {
        use openzt_detour::generated::{ztguesttype, zthelicoptertype, ztguidetype, ztkeepertype, ztmainttype, ztstafftype};
        let (this_u32, this_i32, candidate) = (this as *const u32, this as *const i32, candidate as *const i8);
        unsafe {
            match class {
                TypeClass::Guest => ztguesttype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Staff => ztstafftype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Keeper => ztkeepertype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Maint => ztmainttype::IS_CAST_CLASS.hooked()(this_i32, candidate),
                TypeClass::Guide => ztguidetype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Helicopter => zthelicoptertype::IS_CAST_CLASS.hooked()(this_u32, candidate),
            }
        }
    }

    /// Words filled with this value follow the type's extent; a constructor or destructor that writes past it clobbers them.
    pub(crate) const GUARD_WORD: u32 = 0xc0de_c0de;
    const GUARD_WORDS: usize = 16;

    /// A type built by its real constructor over Rust-owned memory of [`TypeClass::size`] bytes followed by guard words.
    pub(crate) struct StandaloneType {
        class: TypeClass,
        words: Box<[u32]>,
    }

    impl StandaloneType {
        pub(crate) fn class(&self) -> TypeClass {
            self.class
        }

        pub(crate) fn address(&self) -> u32 {
            self.words.as_ptr() as u32
        }

        /// Whether every guard word past the class's size still holds [`GUARD_WORD`].
        pub(crate) fn guard_intact(&self) -> bool {
            self.words[self.class.size() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
        }
    }

    /// Builds a `class` type with vanilla's constructor, every word of its extent first set to `fill`. The `u32` returned is
    /// the constructor's own return value, which must be the fixture's address.
    pub(crate) fn build_standalone_type(class: TypeClass, fill: u32, type_name: &str, subtype: &str) -> (StandaloneType, u32) {
        let extent_words = class.size() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        let fixture = StandaloneType { class, words: words.into_boxed_slice() };

        let this = fixture.address();
        let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
        let path = [0u8];
        let (type_ptr, subtype_ptr, path_ptr) = (type_string.as_ptr(), subtype_string.as_ptr() as *const i32, path.as_ptr());
        let returned = unsafe {
            match class {
                TypeClass::Guest => GUEST_CONSTRUCTOR.original()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Staff => STAFF_CONSTRUCTOR.original()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Keeper => KEEPER_CONSTRUCTOR.original()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Maint => MAINT_CONSTRUCTOR.original()(this as *const i32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Guide => GUIDE_CONSTRUCTOR.original()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Helicopter => HELICOPTER_CONSTRUCTOR.original()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
            }
        };
        (fixture, returned)
    }

    /// Runs the class's own non-deleting vanilla destructor, which hands back every pool buffer the constructor took, then
    /// frees the Rust-owned memory. Returns whether the guard words survived.
    pub(crate) fn destroy_standalone_type(fixture: StandaloneType) -> bool {
        let this = fixture.address();
        unsafe {
            match fixture.class {
                TypeClass::Guest => GUEST_DESTRUCTOR.original()(this as *const u32),
                TypeClass::Staff => STAFF_DESTRUCTOR.original()(this as *const u32),
                TypeClass::Keeper => KEEPER_DESTRUCTOR.original()(this as *const u32),
                TypeClass::Maint => MAINT_DESTRUCTOR.original()(this as *const i32) as *const u32,
                TypeClass::Guide => GUIDE_DESTRUCTOR.original()(this as *const u32),
                TypeClass::Helicopter => HELICOPTER_DESTRUCTOR.original()(this as *const u32),
            };
        }
        fixture.guard_intact()
    }
}
