//! `ZTAnimalType` (vtable `0x630268`, `0x49c` bytes): the animal entity-type class, extending `ZTUnitType`
//! ([`crate::ztunittype`]). It loads one species' `.cfg`/`.ai` data, hands out `ZTAnimal` instances (`createEntity`) and
//! holds the species' characteristic table. The objects stay vanilla memory: `ztanimal.rs`, `ztguest.rs`, `zthabitat/*`,
//! `ztworld/entity.rs` and `zoostatus` read the type's fields by raw offset, and `loadTypeMembers` builds the types through
//! `operator_new(0x49c)`. [`crate::bfentitytype`] holds the field mirror (`ZTAnimalType`), with a `size_of` and `offset_of`
//! assertion for every named field.
//!
//! Detoured so far: the three class-tag slots (`getClass`, `isClass`, `isCastClass`) and the six one-word getters
//! (`getCategoryList`, `getSpeciesID`, `getMinWaterDepth`, `getMaxWaterDepth`, `getSuitabilityAttrib1`,
//! `getSuitabilityAttrib2`); nine detours. Each is at least 6 bytes in vanilla, so retour can patch it.
//!
//! ## Class tag
//! `CAST_ZTAnimal` (`0x638690`) is the class's startup-built `{begin, end, cap}` string object. `getClass` is
//! `MOV EAX, tag; RET`. `isClass` compares the argument string's bytes with the tag, then asks `ZTUnitType`'s `isClass`;
//! `isCastClass` compares the argument's address with the tag object's, then asks `ZTUnitType`'s `isCastClass`. The chain
//! runs as Rust calls into the `ztunittype` port, never through the parent's vanilla address. Both vanilla bodies end in
//! `TEST AL, AL` on the parent's answer and return a clean `MOV EAX, 1` / `XOR EAX, EAX`, so the detours return `0`/`1`.
//!
//! ## Registry
//! - The registry is the global `map<uint, ZTAnimalType*>` at [`REGISTRY_RVA`]: `{head*, size}` (see
//!   [`crate::vanilla_rbtree`]), nodes `0x18` bytes from `PoolAlloc`, key at `+0x10`, value at `+0x14`. It is built empty by
//!   a static initialiser (`FUN_00567ca7`, called once at start-up) and torn down by an atexit routine that returns the
//!   nodes to the pool.
//! - The key is the type's `species` field (`+0x1ec`), which the keyed reader copies from `BFUnitType::name_id`
//!   (`+0x130`); the "type id" in `getTypeFromID` and `getRandomTypeID` is that species id. `getTypeFromID(id)` is
//!   `find` (unsigned key compare) returning the value, or `0` on a miss.
//! - The only writer is `loadTypeMembers`: it clears the map (`0x45eccf`), constructs a type for each subtype of each
//!   `animal*.cfg`, registers it with the world (`BFWorldMgr::addType`, then `isCastClass(ZTAnimal)` on what it returns),
//!   and assigns `registry[species] = type` (find or insert, then store at node `+0x14`), so a later type with the same
//!   species replaces an earlier one. The other readers are `getTypeFromID`, `getRandomTypeID` and the atexit teardown.
//! - Live Ghidra's `loadTypeMembers` function (`0x4be6ff`) ends at `0x4be7fe`; the rest of its body is attached to
//!   `FUN_004bea00`, so decompiling it shows only a stub.
//!
//! ## Layout notes
//! - The mirror's names are the `.cfg` keys. The three category maps at `+0x2c0`/`+0x2cc`/`+0x2d8` are `cCompatibleAnimals`,
//!   `cSuitableObjects` and `cCompatibleTerrain`; `getCategoryList` returns `this + 0x2c0`. `+0x2e4` is the `cPrey` id list.
//! - `resolveUserTypes` (user types only) turns the four string lists the keyed reader stored at `+0x48c`..`+0x498` into
//!   ids: `cPrey` into `prey` (`BFEntityType::convertListToInts`), `cPrefIconID`'s names into `pref_icon_id`
//!   (`BFEntityType::convertStringToID`, one entry per name, written consecutively from `+0x474`) and the
//!   compatible-animals and suitable-objects lists into their maps (`BFCategory::setFromStringList`).
//! - `changeCharacteristic(kind, mode, value)` is a six-way switch: kind `0` changes `keeper_arrives_change` (`+0x2fc`) and then
//!   flags every keeper whose `+0x54` byte equals the type's `+0x54` byte and refreshes the staff panel, `1` `food_unit_value`
//!   (`+0x218`), `2` `reproduction_chance` (`+0x278`), `3` `sick_chance` (`+0x260`), `4` `time_death` (`+0x384`, then
//!   `ZTAnimal::setDeathCheck` on every animal of this type) and `5` `number_animals_max` (`+0x2a0`). Each calls
//!   `BFEntityType::setCharacteristic` (`0x5b0fa3`). It ends in `RET 0xc`.
//! - `setIdleAnimationBox` (`+0x484`) and `setIdleAnimationEgg` (`+0x488`, skipped unless `lays_eggs`) store the animation
//!   `BFEntityType::findAnim` returns for the box and egg idle names, and return its low byte only.
//! - The getters `getSpeciesID` (`+0x1ec`), `getMinWaterDepth` (`+0x35c`), `getMaxWaterDepth` (`+0x360`),
//!   `getSuitabilityAttrib1` (`+0x1e8`, the genus) and `getSuitabilityAttrib2` (`+0x1e4`, the family) each read one word.
//!   `isClass`, `isCastClass` and `getClass` compare against `CAST_ZTAnimal` and chain to `ZTUnitType`.

use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::ztanimaltype::{
    GET_CATEGORY_LIST, GET_CLASS, GET_MAX_WATER_DEPTH, GET_MIN_WATER_DEPTH, GET_SPECIES_ID, GET_SUITABILITY_ATTRIB1, GET_SUITABILITY_ATTRIB2, IS_CAST_CLASS,
    IS_CLASS,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::ZTAnimalType;
use crate::globals::get_module_base;
use crate::util::get_from_memory;
use crate::vanilla_string::object_bytes;
use crate::ztunittype::{is_cast_class as unit_is_cast_class, is_class as unit_is_class};

/// `CAST_ZTAnimal`, the class-tag string object `getClass` returns, as an RVA from the `zoo.exe` base.
pub(crate) const CLASS_TAG_RVA: u32 = 0x0023_8690;

/// The addresses vanilla reads, as the `.asm` shows them: a change to [`ZTAnimalType`] that moves a field fails the build.
const FAMILY: u32 = offset_of!(ZTAnimalType, family) as u32;
const GENUS: u32 = offset_of!(ZTAnimalType, genus) as u32;
const SPECIES: u32 = offset_of!(ZTAnimalType, species) as u32;
const CATEGORY_LIST: u32 = offset_of!(ZTAnimalType, compatible_animals) as u32;
const MIN_WATER_DEPTH: u32 = offset_of!(ZTAnimalType, depth_min) as u32;
const MAX_WATER_DEPTH: u32 = offset_of!(ZTAnimalType, depth_max) as u32;

const _: () = {
    assert!(FAMILY == 0x1e4 && GENUS == 0x1e8 && SPECIES == 0x1ec);
    assert!(CATEGORY_LIST == 0x2c0 && MIN_WATER_DEPTH == 0x35c && MAX_WATER_DEPTH == 0x360);
};

/// Address of `CAST_ZTAnimal`, the string object `getClass` returns.
pub(crate) fn class_tag() -> u32 {
    get_module_base("zoo.exe") as u32 + CLASS_TAG_RVA
}

/// `ZTAnimalType::getClass` (`0x401b40`).
pub(crate) fn get_class() -> u32 {
    class_tag()
}

/// `ZTAnimalType::isClass` (`0x402260`): whether the string object `name` has the same bytes as the class tag, or else
/// answers to `ZTUnitType::isClass`.
pub(crate) unsafe fn is_class(this: u32, name: u32) -> bool {
    if object_bytes(name) == object_bytes(class_tag()) {
        return true;
    }
    unsafe { unit_is_class(this, name) }
}

/// `ZTAnimalType::isCastClass` (`0x4020cd`): whether `candidate` is the class-tag object itself, or else answers to
/// `ZTUnitType::isCastClass`.
pub(crate) unsafe fn is_cast_class(this: u32, candidate: u32) -> bool {
    if candidate == class_tag() {
        return true;
    }
    unsafe { unit_is_cast_class(this, candidate) }
}

/// `ZTAnimalType::getCategoryList` (`0x446c46`): the address of the `compatible_animals` category map (`this + 0x2c0`).
pub(crate) fn category_list(this: u32) -> u32 {
    this + CATEGORY_LIST
}

/// `ZTAnimalType::getSpeciesID` (`0x446c8c`): the registry key.
pub(crate) fn species_id(this: u32) -> u32 {
    get_from_memory(this + SPECIES)
}

/// `ZTAnimalType::getMinWaterDepth` (`0x493d79`).
pub(crate) fn min_water_depth(this: u32) -> u32 {
    get_from_memory(this + MIN_WATER_DEPTH)
}

/// `ZTAnimalType::getMaxWaterDepth` (`0x493c5c`).
pub(crate) fn max_water_depth(this: u32) -> u32 {
    get_from_memory(this + MAX_WATER_DEPTH)
}

/// `ZTAnimalType::getSuitabilityAttrib1` (`0x58ca7b`): the genus.
pub(crate) fn suitability_attrib1(this: u32) -> u32 {
    get_from_memory(this + GENUS)
}

/// `ZTAnimalType::getSuitabilityAttrib2` (`0x58cae1`): the family.
pub(crate) fn suitability_attrib2(this: u32) -> u32 {
    get_from_memory(this + FAMILY)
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

    #[detour(GET_CATEGORY_LIST)]
    unsafe extern "thiscall" fn get_category_list_detour(this: *const u32) -> i32 {
        category_list(this as u32) as i32
    }

    #[detour(GET_SPECIES_ID)]
    unsafe extern "thiscall" fn get_species_id_detour(this: *const u32) -> u32 {
        species_id(this as u32)
    }

    #[detour(GET_MIN_WATER_DEPTH)]
    unsafe extern "thiscall" fn get_min_water_depth_detour(this: *const u32) -> u32 {
        min_water_depth(this as u32)
    }

    #[detour(GET_MAX_WATER_DEPTH)]
    unsafe extern "thiscall" fn get_max_water_depth_detour(this: *const u32) -> u32 {
        max_water_depth(this as u32)
    }

    #[detour(GET_SUITABILITY_ATTRIB1)]
    unsafe extern "thiscall" fn get_suitability_attrib1_detour(this: *const u32) -> u32 {
        suitability_attrib1(this as u32)
    }

    #[detour(GET_SUITABILITY_ATTRIB2)]
    unsafe extern "thiscall" fn get_suitability_attrib2_detour(this: *const u32) -> u32 {
        suitability_attrib2(this as u32)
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
        pub(crate) fn get_category_list(this: u32) -> u32 {
            unsafe { super::GET_CATEGORY_LIST_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_species_id(this: u32) -> u32 {
            unsafe { super::GET_SPECIES_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_min_water_depth(this: u32) -> u32 {
            unsafe { super::GET_MIN_WATER_DEPTH_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_max_water_depth(this: u32) -> u32 {
            unsafe { super::GET_MAX_WATER_DEPTH_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_suitability_attrib1(this: u32) -> u32 {
            unsafe { super::GET_SUITABILITY_ATTRIB1_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_suitability_attrib2(this: u32) -> u32 {
            unsafe { super::GET_SUITABILITY_ATTRIB2_DETOUR.call(this as *const u32) }
        }
    }
}

/// The registry map (`{head*, size}`), as an RVA from the `zoo.exe` base.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const REGISTRY_RVA: u32 = 0x0023_86e0;

/// The shared pseudo-random seed `getRandomTypeID` advances (`seed = seed * 0x343fd + 0x269ec3`), as an RVA.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const RANDOM_SEED_RVA: u32 = 0x0023_8060;

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztanimaltype detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::Ordering;

    use super::{INITIALISED, REGISTRY_RVA};
    use crate::globals::get_module_base;
    use crate::util::get_from_memory;
    use crate::vanilla_rbtree::walk_nodes;

    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    pub(crate) use super::detours::test_real as real;

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }

    /// The address of the registry's `{head*, size}` header.
    pub(crate) fn registry_container() -> u32 {
        get_module_base("zoo.exe") as u32 + REGISTRY_RVA
    }

    /// The registry's `(head node, element count)`.
    pub(crate) fn registry_header() -> (u32, u32) {
        let container = registry_container();
        (get_from_memory::<u32>(container), get_from_memory::<u32>(container + 4))
    }

    /// Every `(key, type pointer)` pair, in key order.
    pub(crate) fn registry_entries() -> Vec<(u32, u32)> {
        let (head, _) = registry_header();
        walk_nodes(head).map(|node| (get_from_memory::<u32>(node + 0x10), get_from_memory::<u32>(node + 0x14))).collect()
    }
}
