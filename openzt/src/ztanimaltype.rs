//! `ZTAnimalType` (vtable `0x630268`, `0x49c` bytes): the animal entity-type class, extending `ZTUnitType`
//! ([`crate::ztunittype`]). It loads one species' `.cfg`/`.ai` data, hands out `ZTAnimal` instances (`createEntity`) and
//! holds the species' characteristic table. The objects stay vanilla memory: `ztanimal.rs`, `ztguest.rs`, `zthabitat/*`,
//! `ztworld/entity.rs` and `zoostatus` read the type's fields by raw offset, and `loadTypeMembers` builds the types through
//! `operator_new(0x49c)`. [`crate::bfentitytype`] holds the field mirror (`ZTAnimalType`), with a `size_of` and `offset_of`
//! assertion for every named field.
//!
//! No method of the class is detoured yet. [`init`] only records that the module was wired in, so the live battery's
//! `ZTANIMALTYPE_DETOURS_ENABLED` test can tell a missing `init()` call from a class with nothing to install.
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

use std::sync::atomic::{AtomicBool, Ordering};

/// The registry map (`{head*, size}`), as an RVA from the `zoo.exe` base.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const REGISTRY_RVA: u32 = 0x0023_86e0;

/// The shared pseudo-random seed `getRandomTypeID` advances (`seed = seed * 0x343fd + 0x269ec3`), as an RVA.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const RANDOM_SEED_RVA: u32 = 0x0023_8060;

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Wires the module in. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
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

    /// `(name, is_enabled)` per detour. The class has none yet.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        Vec::new()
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
