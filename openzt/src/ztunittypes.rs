//! The guest and staff entity-type classes: `ZTGuestType` (vtable `0x62e330`) and `ZTStaffType` (`0x62e630`) with its four
//! subclasses `ZTKeeperType` (`0x62e7d8`), `ZTMaintType` (`0x62e704`), `ZTGuideType` (`0x62e8ac`) and `ZTHelicopterType`
//! (`0x62e980`). Both bases extend `ZTUnitType` ([`crate::ztunittype`], `0x1b4` bytes); the four staff subclasses add no
//! vtable slots. The type objects stay vanilla memory: every `ZTGuest`/`ZTStaff` and the AI and habitat code read them by
//! raw offset, and `loadTypeMembers` builds them through `operator_new`. [`crate::bfentitytype`] holds the field mirrors,
//! each with a `size_of` assertion against the `operator_new` size `loadTypeMembers` allocates.
//!
//! No method of these classes is detoured yet. [`init`] only records that the module was wired in, so the live battery's
//! per-class `*_DETOURS_ENABLED` tests can tell a missing `init()` call from a class with nothing to install.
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

static INITIALISED: [AtomicBool; 6] = [const { AtomicBool::new(false) }; 6];

/// Wires the module in. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    for class in TypeClass::ALL {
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

    /// `(name, is_enabled)` per detour of `class`. No class has a detour yet.
    pub(crate) fn detour_status(_class: TypeClass) -> Vec<(&'static str, bool)> {
        Vec::new()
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
