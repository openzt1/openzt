//! `BFUnitType`: the type/factory class for `BFUnit`, between `BFEntityType` and `ZTUnitType`
//! (vtable `0x0062e4d8`, `0x144` bytes).
//!
//! Vanilla-layout-compatible (style 1): `ZTUnitType`, `ZTAnimalType`, `ZTGuestType` and the `bfentitytype` console
//! printers read these objects by raw offset, so the type objects stay vanilla memory. [`BFUnitTypeHandle`] is a
//! handle on one, [`crate::bfentitytype::BFUnitType`] the field mirror and [`bfunittype_offsets`] the offsets of the
//! fields this class owns. Nothing here owns an allocation.
//!
//! Detoured so far: the class tag (`getClass`, `isClass`, `isCastClass`), the two small bodies `validateAIFile` and
//! `setIdleAnimation`, the four forwards to `BFEntityType` (`getSoundRoot`, `loadBSFunctions`, `loadData`,
//! `loadAnimations`), and the lifecycle pair `CONSTRUCTOR` and `createEntity`. Every other slot still runs vanilla.
//!
//! The constructor runs `BFEntityType`'s (the port, through `.hooked()`) and then installs `BFUnitType`'s vtable.
//! `createEntity` allocates the unit through vanilla's `operator_new` and builds it with `BFUnit`'s constructor (the
//! port, through `.hooked()`); the entity belongs to vanilla's allocator and is freed by vanilla's deleting
//! destructor. The destructors (`0x500bda` and the deleting form `0x5ffd1f`) stay vanilla until `ZTUnitType` is ported,
//! since only its destructor calls them.
//!
//! The forwards call the base address through `.hooked()`, so they reach `BFEntityType`'s port. `loadData` and
//! `loadAnimations` are 5-byte `jmp` thunks in vanilla. `loadAIPrefs` (`+0x74`) is the shared 3-byte `vf_returnTrue`
//! at `0x404a7e`, too short for a detour and not a `bfunittype` entry, so it stays vanilla.
//!
//! The virtual calls vanilla makes through the type's own vtable (`getClass` at `+0x14`, `getIdleAnimSymbol` at `+0xa4`)
//! stay virtual here, so a subclass override is honoured exactly as it is in vanilla.
//!
//! ## Differences from vanilla
//! - `isClass`: a null class object from the type's own `getClass` never matches (vanilla dereferences it).
//! - `setIdleAnimation`: a null idle-animation symbol, or one with a null begin pointer, is a failed lookup (vanilla
//!   dereferences it). The return is a clean `0`/`1`; vanilla leaves the upper three bytes of `EAX` undefined and every
//!   caller tests `AL` only.
//! - `validateAIFile`: the return is a clean `0`/`1` for the same reason.
//! - `createEntity`: none; a failed allocation still returns null.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfconfigfile::GET_KEYS,
    bfentitytype::{
        CONSTRUCTOR as ENTITY_CONSTRUCTOR, FIND_ANIM, GET_SOUND_ROOT as ENTITY_GET_SOUND_ROOT, LOAD_ANIMATIONS as ENTITY_LOAD_ANIMATIONS, LOAD_BSFUNCTIONS as ENTITY_LOAD_BSFUNCTIONS,
        LOAD_DATA as ENTITY_LOAD_DATA,
    },
    bfunit::CONSTRUCTOR as BFUNIT_CONSTRUCTOR,
    bfunittype::{
        CONSTRUCTOR, CREATE_ENTITY, GET_CLASS, GET_SOUND_ROOT, IS_CAST_CLASS, IS_CLASS, LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_DATA, SET_IDLE_ANIMATION,
        VALIDATE_AIFILE,
    },
    standalone::OPERATOR_NEW,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{BFEntityType, BFUnitType};
use crate::bfunit::BF_UNIT_SIZE;
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::object_bytes;

/// A unit type in vanilla memory, addressed by its raw pointer. All reads and writes are volatile through the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BFUnitTypeHandle(pub u32);

impl BFUnitTypeHandle {
    pub(crate) fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    pub(crate) fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }
}

/// Offsets of the [`BFUnitType`] fields from the start of the type.
pub mod bfunittype_offsets {
    use super::*;

    pub const SLOW_RATE: u32 = offset_of!(BFUnitType, slow_rate) as u32;
    pub const MEDIUM_RATE: u32 = offset_of!(BFUnitType, medium_rate) as u32;
    pub const FAST_RATE: u32 = offset_of!(BFUnitType, fast_rate) as u32;
    pub const SLOW_ANIM_SPEED: u32 = offset_of!(BFUnitType, slow_anim_speed) as u32;
    pub const MEDIUM_ANIM_SPEED: u32 = offset_of!(BFUnitType, medium_anim_speed) as u32;
    pub const FAST_ANIM_SPEED: u32 = offset_of!(BFUnitType, fast_anim_speed) as u32;
    pub const MIN_HEIGHT: u32 = offset_of!(BFUnitType, min_height) as u32;
    pub const MAX_HEIGHT: u32 = offset_of!(BFUnitType, max_height) as u32;
    pub const UNKNOWN_11C: u32 = offset_of!(BFUnitType, unknown_11c) as u32;
    pub const UNKNOWN_120: u32 = offset_of!(BFUnitType, unknown_120) as u32;
    pub const UNKNOWN_124: u32 = offset_of!(BFUnitType, unknown_124) as u32;
    pub const PURCHASE_COST: u32 = offset_of!(BFUnitType, purchase_cost) as u32;
    pub const NAME_ID: u32 = offset_of!(BFUnitType, name_id) as u32;
    pub const HELP_ID: u32 = offset_of!(BFUnitType, help_id) as u32;
}

/// The addresses vanilla reads and writes, as the decompiles show them: a change to [`BFUnitType`] that moves a field
/// fails the build here.
const _: () = {
    use bfunittype_offsets::*;
    assert!(SLOW_RATE == 0x100 && MEDIUM_RATE == 0x104 && FAST_RATE == 0x108);
    assert!(SLOW_ANIM_SPEED == 0x10c && MEDIUM_ANIM_SPEED == 0x10e && FAST_ANIM_SPEED == 0x110);
    assert!(MIN_HEIGHT == 0x114 && MAX_HEIGHT == 0x118);
    assert!(UNKNOWN_11C == 0x11c && UNKNOWN_120 == 0x120 && UNKNOWN_124 == 0x124);
    assert!(PURCHASE_COST == 0x12c && NAME_ID == 0x130 && HELP_ID == 0x134);
    assert!(CONFIG_FILE == 0x80 && CONFIG_LOADED == 0x84 && IDLE_ANIM == 0xb0);
};

/// The embedded `BFConfigFile` of the `BFEntityType` base, and its "has data" word.
const CONFIG_FILE: u32 = offset_of!(BFEntityType, type_config_file) as u32;
const CONFIG_LOADED: u32 = CONFIG_FILE + 4;
const IDLE_ANIM: u32 = offset_of!(BFEntityType, idle_anim) as u32;

/// `BFUnitType`'s vtable (`0x62e4d8`).
const VTABLE_BFUNITTYPE_RVA: u32 = 0x0022_e4d8;

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_GET_IDLE_ANIM_SYMBOL: u32 = 0xa4;

/// `DAT_006386b0`: the class-tag string object `getClass` returns (a vanilla `{begin, end, cap}` string built at startup).
pub(crate) const CLASS_TAG_RVA: u32 = 0x0023_86b0;
/// `PTR_s_Animations_0063fa90`: a pointer to the string `Animations`, the section `validateAIFile` lists the keys of.
const ANIMATIONS_SECTION_RVA: u32 = 0x0023_fa90;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// `BFUnitType::getClass` (`0x5ffd3d`): the address of the class-tag string object.
pub(crate) fn get_class() -> u32 {
    module_address(CLASS_TAG_RVA)
}

/// The string object the type's own `getClass` (vtable `+0x14`) returns, which a subclass overrides.
unsafe fn class_object(this: u32) -> u32 {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) }
}

/// `BFUnitType::isClass` (`0x4022e2`): whether the string object `name` equals the class tag, or else the type's own
/// class (virtual `getClass`).
pub(crate) unsafe fn is_class(this: u32, name: u32) -> bool {
    let wanted = object_bytes(name);
    if wanted == object_bytes(get_class()) {
        return true;
    }
    let class = unsafe { class_object(this) };
    class != 0 && object_bytes(class) == wanted
}

/// `BFUnitType::isCastClass` (`0x40fbd6`): whether `class` is the class-tag object itself, or else the very object the
/// type's own `getClass` returns (identity, not content).
pub(crate) unsafe fn is_cast_class(this: u32, class: u32) -> bool {
    class == get_class() || unsafe { class_object(this) } == class
}

/// `BFUnitType::validateAIFile` (`0x5fff9c`): whether the type's own config has a non-empty `Animations` section. The
/// key vector is vanilla-allocated and handed back to vanilla's pool.
pub(crate) unsafe fn validate_ai_file(this: u32) -> bool {
    if get_from_memory::<u32>(this + CONFIG_LOADED) == 0 {
        return false;
    }
    let section = get_from_memory::<u32>(module_address(ANIMATIONS_SECTION_RVA));
    let mut keys = PoolVec::sized(4);
    unsafe { GET_KEYS.original()((this + CONFIG_FILE) as *const u32, keys.out_pointer() as *const u32, section as *const u8) };
    !keys.is_empty()
}

/// `BFUnitType::setIdleAnimation` (`0x4b551d`): stores the animation named by the type's own idle-animation symbol
/// (virtual `getIdleAnimSymbol`, `+0xa4`) as the idle animation. A failed lookup leaves the stored animation alone and
/// calls the type's `getClass`, as vanilla does.
pub(crate) unsafe fn set_idle_animation(this: u32) -> bool {
    let idle_symbol: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_IDLE_ANIM_SYMBOL) };
    let symbol = unsafe { idle_symbol(this) };
    let name = if symbol == 0 { 0 } else { get_from_memory::<u32>(symbol) };
    let anim = if name == 0 { 0 } else { unsafe { FIND_ANIM.hooked()(this as *const u32, name as *const i8) as u32 } };
    if anim == 0 {
        unsafe { class_object(this) };
        return false;
    }
    save_to_memory::<u32>(this + IDLE_ANIM, anim);
    true
}

/// `BFUnitType::getSoundRoot` (`0x4309f7`): `BFEntityType`'s sound root written to `out`; returns `out`.
pub(crate) unsafe fn get_sound_root(this: u32, out: u32) -> u32 {
    unsafe { ENTITY_GET_SOUND_ROOT.hooked()(this as *const u32, out as *const c_void) };
    out
}

/// `BFUnitType::loadBSFunctions` (`0x5fff8a`): `BFEntityType`'s, unchanged.
pub(crate) unsafe fn load_bs_functions(this: u32, out: u32, name: u32) -> bool {
    unsafe { ENTITY_LOAD_BSFUNCTIONS.hooked()(this as *const u32, out as *const u32, name as *const u32) }
}

/// `BFUnitType::loadData` (`0x5ffd1a`, a `jmp` thunk): `BFEntityType`'s, unchanged. Returns its result untouched.
pub(crate) unsafe fn load_data(this: u32) -> u32 {
    unsafe { ENTITY_LOAD_DATA.hooked()(this as *const u32) }
}

/// `BFUnitType::loadAnimations` (`0x5fff85`, a `jmp` thunk): `BFEntityType`'s, unchanged.
pub(crate) unsafe fn load_animations(this: u32) -> bool {
    unsafe { ENTITY_LOAD_ANIMATIONS.hooked()(this as *const u32) }
}

/// `BFUnitType::BFUnitType` (`0x4be68c`): `BFEntityType`'s constructor over `this` (named `type_name`, with `subtype`
/// and the config file at `config_path`), then `BFUnitType`'s vtable. Returns `this`.
pub(crate) unsafe fn construct(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { ENTITY_CONSTRUCTOR.hooked()(this as *const u32, type_name as *const u32, subtype as *const u32, config_path as *const i8) };
    save_to_memory::<u32>(this, module_address(VTABLE_BFUNITTYPE_RVA));
    this
}

/// `BFUnitType::createEntity` (`0x5ffe36`): a `BFUnit` of this type, in vanilla's allocator. Null when the allocation
/// fails.
pub(crate) unsafe fn create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(BF_UNIT_SIZE) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { BFUNIT_CONSTRUCTOR.hooked()(memory as *const u32, this) as u32 }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(VALIDATE_AIFILE)]
    unsafe extern "thiscall" fn validate_ai_file_detour(this: *const u32) -> bool {
        unsafe { validate_ai_file(this as u32) }
    }

    #[detour(SET_IDLE_ANIMATION)]
    unsafe extern "thiscall" fn set_idle_animation_detour(this: *const u32) -> u32 {
        unsafe { set_idle_animation(this as u32) as u32 }
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_sound_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(LOAD_BSFUNCTIONS)]
    unsafe extern "thiscall" fn load_bs_functions_detour(this: *const u32, out: *const u32, name: *const u32) -> bool {
        unsafe { load_bs_functions(this as u32, out as u32, name as u32) }
    }

    #[detour(LOAD_DATA)]
    unsafe extern "thiscall" fn load_data_detour(this: *const u32) -> u32 {
        unsafe { load_data(this as u32) }
    }

    #[detour(LOAD_ANIMATIONS)]
    unsafe extern "thiscall" fn load_animations_detour(this: *const u32) -> bool {
        unsafe { load_animations(this as u32) }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(this as u32) as *const u32 }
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
        pub(crate) fn validate_ai_file(this: u32) -> bool {
            unsafe { super::VALIDATE_AIFILE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_idle_animation(this: u32) -> u32 {
            unsafe { super::SET_IDLE_ANIMATION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_sound_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_SOUND_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn load_bs_functions(this: u32, out: u32, name: u32) -> bool {
            unsafe { super::LOAD_BSFUNCTIONS_DETOUR.call(this as *const u32, out as *const u32, name as *const u32) }
        }
        pub(crate) fn load_data(this: u32) -> u32 {
            unsafe { super::LOAD_DATA_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_animations(this: u32) -> bool {
            unsafe { super::LOAD_ANIMATIONS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const i32, config_path as *const u8) as u32 }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunittype detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) use super::detours::test_real as real;

    /// Whether [`init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_reads_and_writes_the_mirror_fields() {
        let mut ty: BFUnitType = unsafe { std::mem::zeroed() };
        ty.slow_rate = 0x12;
        ty.fast_anim_speed = 100;
        ty.purchase_cost = 12.5;
        ty.unknown_124 = 0.9;
        let handle = BFUnitTypeHandle(&ty as *const BFUnitType as u32);

        assert_eq!(handle.read::<u32>(bfunittype_offsets::SLOW_RATE), 0x12);
        assert_eq!(handle.read::<u16>(bfunittype_offsets::FAST_ANIM_SPEED), 100);
        assert_eq!(handle.read::<f32>(bfunittype_offsets::PURCHASE_COST), 12.5);
        assert_eq!(handle.read::<f32>(bfunittype_offsets::UNKNOWN_124), 0.9);

        handle.write::<u32>(bfunittype_offsets::MAX_HEIGHT, 7);
        handle.write::<f32>(bfunittype_offsets::UNKNOWN_11C, 0.1);
        assert_eq!(ty.max_height, 7);
        assert_eq!(ty.unknown_11c, 0.1);
    }
}
