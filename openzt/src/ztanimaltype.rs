//! `ZTAnimalType` (vtable `0x630268`, `0x49c` bytes): the animal entity-type class, extending `ZTUnitType`
//! ([`crate::ztunittype`]). It loads one species' `.cfg`/`.ai` data, hands out `ZTAnimal` instances (`createEntity`) and
//! holds the species' characteristic table. The objects stay vanilla memory: `ztanimal.rs`, `ztguest.rs`, `zthabitat/*`,
//! `ztworld/entity.rs` and `zoostatus` read the type's fields by raw offset, and `loadTypeMembers` builds the types through
//! `operator_new(0x49c)`. [`crate::bfentitytype`] holds the field mirror (`ZTAnimalType`), with a `size_of` and `offset_of`
//! assertion for every named field.
//!
//! Detoured so far: the three class-tag slots (`getClass`, `isClass`, `isCastClass`), the six one-word getters
//! (`getCategoryList`, `getSpeciesID`, `getMinWaterDepth`, `getMaxWaterDepth`, `getSuitabilityAttrib1`,
//! `getSuitabilityAttrib2`), the registry and factory entries (`getTypeFromID`, `getRandomTypeID`, `createEntity`) and the
//! mutators (`loadData`, `resolveUserTypes`, `changeCharacteristic`, `setIdleAnimation`, `setIdleAnimationBox`,
//! `setIdleAnimationEgg`), the six anim symbol getters (idle, slow, medium, fast, box, egg), `getAnimRoot` and the
//! lifecycle (the constructor and both destructor forms). Each is at least 5 bytes in vanilla, so retour can patch it.
//! The idle, slow and fast getters are `jmp`s to `BFUnitType`'s; the other three build strings of their own.
//!
//! ## Constructor and destructor
//! - `ZTAnimalType::ZTAnimalType` (`0x4bece3`) runs `ZTUnitType`'s constructor, then builds eight strings (seven empty with
//!   a capacity of 8, `pref_icon` an empty range copy with a buffer of one byte), the three empty category maps (head nodes
//!   from vanilla's pool), the empty `cPrey` vector, both footprints and the animation and name-list words, and installs
//!   the vtable. Every other field stays as the allocation held it until `loadCharacteristics` runs.
//! - `~ZTAnimalType` (`0x500be5`) hands the strings, the `cPrey` buffer and the three maps back to vanilla's allocator and
//!   runs `ZTUnitType`'s destructor. The two footprints, the `BFCategory` name lists and the animation words own nothing
//!   it frees. `0x500cc5` is the scalar deleting form.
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
//! - `getRandomTypeID` collects the registry's types whose `is_special_animal` byte (`+0x3d1`) is clear, in key order, then
//!   advances the shared game RNG (`0x638060`, `seed = seed * 0x343fd + 0x269ec3`) exactly once and returns the species id at
//!   index `((seed >> 16) & 0x7fff) % count`. Vanilla builds the eligible set as a temporary `map<uint, ZTAnimalType*>`
//!   in pool nodes and gives them back; the port keeps the ids in a Rust `Vec`, which changes nothing a caller can see.
//!   With no eligible type vanilla divides by zero after advancing the seed; the port returns `0` and leaves the seed alone.
//! - `createEntity` is `operator_new(0x3b8)`, a null check, then `ZTAnimal::ZTAnimal(memory, this)`. The memory stays
//!   vanilla-owned (the constructor builds pool strings and lists in it), so the port allocates through `OPERATOR_NEW` at its
//!   address and runs the entity constructor at its address; a null allocation returns null without constructing.
//! - Live Ghidra's `loadTypeMembers` function (`0x4be6ff`) ends at `0x4be7fe`; the rest of its body is attached to
//!   `FUN_004bea00`, so decompiling it shows only a stub.
//!
//! ## Layout notes
//! - The mirror's names are the `.cfg` keys. The three category maps at `+0x2c0`/`+0x2cc`/`+0x2d8` are `cCompatibleAnimals`,
//!   `cSuitableObjects` and `cCompatibleTerrain`; `getCategoryList` returns `this + 0x2c0`. `+0x2e4` is the `cPrey` id list.
//! - The getters `getSpeciesID` (`+0x1ec`), `getMinWaterDepth` (`+0x35c`), `getMaxWaterDepth` (`+0x360`),
//!   `getSuitabilityAttrib1` (`+0x1e8`, the genus) and `getSuitabilityAttrib2` (`+0x1e4`, the family) each read one word.
//!   `isClass`, `isCastClass` and `getClass` compare against `CAST_ZTAnimal` and chain to `ZTUnitType`.
//!
//! ## Mutators
//! - `loadData` (`0x4b6381`, vtable `+0x10`) is `ZTUnitType::loadData`'s body step for step: it empties the three vectors at
//!   `+0x188`/`+0x194`/`+0x1a0` (destroying each element's string, keeping the buffers) and runs `BFEntityType::loadData`.
//!   The only difference is that the string destructor is inlined; it frees the same pool buffer. The port runs the
//!   `ztunittype` port as a Rust call. Vanilla returns `BFEntityType::loadData`'s result in `EAX`; the generated entry has
//!   no return and no caller reads it.
//! - `resolveUserTypes` (`0x4c4482`, vtable `+0x58`) does nothing unless `BFEntityType::isUserType` says the type is a user
//!   type. Then it runs `BFEntityType::convertListToInts` (stdcall, `(list*, out vector*)`) from the `prey_names` list into
//!   `prey`, `BFEntityType::convertStringToID` (cdecl, one string, the `ECX` is unused) over every name of the
//!   `pref_icon_id_names` list, and `BFCategory::setFromStringList` (thiscall on the category map, one list) for
//!   `compatible_animals_names` and `suitable_objects_names` when they hold at least one word. With no `cPrefIconID` names the
//!   id is `0`. Vanilla stores the `n`th id at `+0x474 + 4n`, so a second name would overwrite `anim_root`'s begin pointer;
//!   the port converts every name, as vanilla does, and stores only the first id.
//! - `changeCharacteristic` (`0x59ac90`) reaches its six cases through a jump table at `0x59acd0` (entries
//!   `0x59ad31`, `0x59ad0f`, `0x59af66`, `0x59acad`, `0x59b1b2`, `0x59b2ad`: the asm block order is not the case order). Kind
//!   `0` finds the keeper types with the world manager's `findTypes` (vtable `+0x14`, class tag `CAST_ZTKeeper`, null category
//!   and name), ORs bit `0` into the `u16` at `+0x1f0` of each one that passes `isCastClass(CAST_ZTKeeper)` and has the same
//!   expansion byte (`+0x54`) as this type, refreshes the staff-info panel through `ZTUI::staffinfo::forceUIUpdate` (which
//!   ignores `ECX`) and gives the result vector back to the pool. Kind `4` walks the world manager's entity vector
//!   (`+0x80`/`+0x84`, the bound re-read every step) and runs `ZTAnimal::setDeathCheck` on each entity whose type passes
//!   `isCastClass(CAST_ZTAnimal)` and is this type. A null entity is skipped; vanilla also reads a null type's vtable, the
//!   port skips that entity too.
//! - `setIdleAnimation` (`0x4b6456`) runs `ZTUnitType::setIdleAnimation`, then vtable `+0xdc` (`setIdleAnimationBox`) and `+0xe0`
//!   (`setIdleAnimationEgg`), always all three, and ANDs the low bytes. `setIdleAnimationBox`/`Egg` ask vtable `+0xd4`/`+0xd8`
//!   for the idle symbol (a pointer to a `std::string`; its first word is the C string), look it up with
//!   `BFEntityType::findAnim` and store the animation at `+0x484`/`+0x488`. A miss calls vtable `+0x14` (`getClass`, result
//!   unused) and returns false. The egg step returns true without a lookup when `lays_eggs` (`+0x404`) is clear.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfcategory::SET_FROM_STRING_LIST,
    bfentitytype::{CONVERT_LIST_TO_INTS, CONVERT_STRING_TO_ID, FIND_ANIM, IS_USER_TYPE},
    standalone::OPERATOR_NEW,
    ztanimaltype::{
        CHANGE_CHARACTERISTIC, CREATE_ENTITY, GET_CATEGORY_LIST, GET_CLASS, GET_MAX_WATER_DEPTH, GET_MIN_WATER_DEPTH, GET_RANDOM_TYPE_ID, GET_SPECIES_ID,
        GET_SUITABILITY_ATTRIB1, GET_SUITABILITY_ATTRIB2, GET_TYPE_FROM_ID, IS_CAST_CLASS, IS_CLASS, LOAD_DATA, RESOLVE_USER_TYPES, SET_IDLE_ANIMATION,
        SET_IDLE_ANIMATION_BOX, SET_IDLE_ANIMATION_EGG, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, GET_ANIM_ROOT, GET_FAST_ANIM_SYMBOL,
        GET_IDLE_ANIM_SYMBOL, GET_IDLE_ANIM_SYMBOL_BOX, GET_IDLE_ANIM_SYMBOL_EGG, GET_MEDIUM_ANIM_SYMBOL, GET_SLOW_ANIM_SYMBOL,
    },
    ztui_staffinfo::FORCE_UIUPDATE as STAFFINFO_FORCE_UIUPDATE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{set_characteristic, BFEntityType, ZTAnimalType, ZTStaffType};
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::zthelicopter::{lazy_symbol, LazySymbol};
use crate::vanilla_rbtree::{rb_find, rb_tree_destroy, walk_nodes, MAP_NODE_SIZE};
use crate::vanilla_string::{self, c_string_bytes, objects_equal};
use crate::ztanimal::{construct as construct_animal, ZTAnimal, ANIMAL_SIZE};
use crate::zthabitat::next_game_random;
use crate::ztunittype::{
    construct as construct_unit_type, construct_string, destroy as destroy_unit_type, is_cast_class as unit_is_cast_class, is_class as unit_is_class,
    load_data as unit_load_data, set_idle_animation as unit_set_idle_animation,
};
use crate::ztscenerytype::delete_type;
use crate::{std_trees, std_vectors};
use crate::ztunittypes::{class_tag as unit_type_class_tag, TypeClass};

/// `CAST_ZTAnimal`, the class-tag string object `getClass` returns, as an RVA from the `zoo.exe` base.
pub(crate) const CLASS_TAG_RVA: u32 = 0x0023_8690;

/// The addresses vanilla reads, as the `.asm` shows them: a change to [`ZTAnimalType`] that moves a field fails the build.
const FAMILY: u32 = offset_of!(ZTAnimalType, family) as u32;
const GENUS: u32 = offset_of!(ZTAnimalType, genus) as u32;
const SPECIES: u32 = offset_of!(ZTAnimalType, species) as u32;
const CATEGORY_LIST: u32 = offset_of!(ZTAnimalType, compatible_animals) as u32;
const MIN_WATER_DEPTH: u32 = offset_of!(ZTAnimalType, depth_min) as u32;
const MAX_WATER_DEPTH: u32 = offset_of!(ZTAnimalType, depth_max) as u32;
const IS_SPECIAL_ANIMAL: u32 = offset_of!(ZTAnimalType, is_special_animal) as u32;
const LAYS_EGGS: u32 = offset_of!(ZTAnimalType, lays_eggs) as u32;
const PREY: u32 = offset_of!(ZTAnimalType, prey) as u32;
const COMPATIBLE_ANIMALS: u32 = CATEGORY_LIST;
const SUITABLE_OBJECTS: u32 = offset_of!(ZTAnimalType, suitable_objects) as u32;
const PREF_ICON_ID: u32 = offset_of!(ZTAnimalType, pref_icon_id) as u32;
const BOX_IDLE_ANIM: u32 = offset_of!(ZTAnimalType, box_idle_anim) as u32;
const EGG_IDLE_ANIM: u32 = offset_of!(ZTAnimalType, egg_idle_anim) as u32;
const PREY_NAMES: u32 = offset_of!(ZTAnimalType, prey_names) as u32;
const PREF_ICON_ID_NAMES: u32 = offset_of!(ZTAnimalType, pref_icon_id_names) as u32;
const COMPATIBLE_ANIMALS_NAMES: u32 = offset_of!(ZTAnimalType, compatible_animals_names) as u32;
const SUITABLE_OBJECTS_NAMES: u32 = offset_of!(ZTAnimalType, suitable_objects_names) as u32;
const KEEPER_ARRIVES_CHANGE: u32 = offset_of!(ZTAnimalType, keeper_arrives_change) as u32;
const FOOD_UNIT_VALUE: u32 = offset_of!(ZTAnimalType, food_unit_value) as u32;
const REPRODUCTION_CHANCE: u32 = offset_of!(ZTAnimalType, reproduction_chance) as u32;
const SICK_CHANCE: u32 = offset_of!(ZTAnimalType, sick_chance) as u32;
const TIME_DEATH: u32 = offset_of!(ZTAnimalType, time_death) as u32;
const NUMBER_ANIMALS_MAX: u32 = offset_of!(ZTAnimalType, number_animals_max) as u32;
const EXPANSION_ID: u32 = offset_of!(BFEntityType, expansion_id) as u32;
const STAFF_DIRTY_FLAGS: u32 = offset_of!(ZTStaffType, dirty_flags) as u32;

/// Offsets within a registry node: the key is the species id, the value the type.
const NODE_KEY: u32 = 0x10;
const NODE_VALUE: u32 = 0x14;

const _: () = {
    assert!(FAMILY == 0x1e4 && GENUS == 0x1e8 && SPECIES == 0x1ec);
    assert!(CATEGORY_LIST == 0x2c0 && MIN_WATER_DEPTH == 0x35c && MAX_WATER_DEPTH == 0x360);
    assert!(IS_SPECIAL_ANIMAL == 0x3d1);
    assert!(ANIMAL_SIZE == 0x3b8);
    assert!(LAYS_EGGS == 0x404 && PREY == 0x2e4 && SUITABLE_OBJECTS == 0x2cc && PREF_ICON_ID == 0x474);
    assert!(BOX_IDLE_ANIM == 0x484 && EGG_IDLE_ANIM == 0x488);
    assert!(PREY_NAMES == 0x48c && PREF_ICON_ID_NAMES == 0x490 && COMPATIBLE_ANIMALS_NAMES == 0x494 && SUITABLE_OBJECTS_NAMES == 0x498);
    assert!(KEEPER_ARRIVES_CHANGE == 0x2fc && FOOD_UNIT_VALUE == 0x218 && REPRODUCTION_CHANCE == 0x278);
    assert!(SICK_CHANCE == 0x260 && TIME_DEATH == 0x384 && NUMBER_ANIMALS_MAX == 0x2a0);
    assert!(EXPANSION_ID == 0x54 && STAFF_DIRTY_FLAGS == 0x1f0);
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
    if objects_equal(name, class_tag()) {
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

/// The registry map (`{head*, size}`), as an RVA from the `zoo.exe` base.
const REGISTRY_RVA: u32 = 0x0023_86e0;

/// Address of the registry's `{head*, size}` header.
pub(crate) fn registry_container() -> u32 {
    get_module_base("zoo.exe") as u32 + REGISTRY_RVA
}

/// `ZTAnimalType::getTypeFromID` (`0x413e89`): the type registered under species id `id`, or `0` when there is none.
pub(crate) fn type_from_id(id: u32) -> u32 {
    rb_find(registry_container(), id).map_or(0, |node| get_from_memory(node + NODE_VALUE))
}

/// The species ids `getRandomTypeID` chooses among: every registered type whose `is_special_animal` byte is clear, in key
/// order.
fn eligible_type_ids() -> Vec<u32> {
    let head: u32 = get_from_memory(registry_container());
    walk_nodes(head)
        .filter(|&node| get_from_memory::<u8>(get_from_memory::<u32>(node + NODE_VALUE) + IS_SPECIAL_ANIMAL) == 0)
        .map(|node| get_from_memory(node + NODE_KEY))
        .collect()
}

/// `ZTAnimalType::getRandomTypeID` (`0x4f60f5`): the species id at a random position among the non-special types, drawn
/// with one advance of the game RNG. `0` (and no RNG advance) when no type is eligible, where vanilla divides by zero.
pub(crate) fn random_type_id() -> u32 {
    let ids = eligible_type_ids();
    if ids.is_empty() {
        return 0;
    }
    ids[next_game_random() as usize % ids.len()]
}

/// `ZTAnimalType::createEntity` (`0x453d41`): a `ZTAnimal` of this type, in vanilla's allocator. Null when the allocation
/// fails.
pub(crate) unsafe fn create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(ANIMAL_SIZE) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { construct_animal(memory, this) }
}


/// `ZTAnimalType::loadData` (`0x4b6381`): `ZTUnitType::loadData`'s body, step for step.
pub(crate) unsafe fn load_data(this: u32) {
    unsafe { unit_load_data(this) };
}

/// `ZTAnimalType::resolveUserTypes` (`0x4c4482`): turns the name lists a user type's config left at `+0x48c`..`+0x498` into
/// ids. The first `cPrefIconID` id is stored at `pref_icon_id`; `0` when the list is null or empty.
pub(crate) unsafe fn resolve_user_types(this: u32) {
    if !unsafe { IS_USER_TYPE.hooked()(this as *const u32) } {
        return;
    }
    unsafe { CONVERT_LIST_TO_INTS.hooked()(get_from_memory::<u32>(this + PREY_NAMES) as *const i32, (this + PREY) as *const i32) };

    let icon_names: u32 = get_from_memory(this + PREF_ICON_ID_NAMES);
    let mut first_icon_id = 0i32;
    if icon_names != 0 {
        let (begin, end): (u32, u32) = (get_from_memory(icon_names), get_from_memory(icon_names + 4));
        for (index, name) in (begin..end).step_by(4).enumerate() {
            let id = unsafe { CONVERT_STRING_TO_ID.hooked()(get_from_memory::<u32>(name) as *const u8) };
            if index == 0 {
                first_icon_id = id;
            }
        }
    }
    save_to_memory(this + PREF_ICON_ID, first_icon_id);

    for (names, category) in [(COMPATIBLE_ANIMALS_NAMES, COMPATIBLE_ANIMALS), (SUITABLE_OBJECTS_NAMES, SUITABLE_OBJECTS)] {
        let list: u32 = get_from_memory(this + names);
        if list != 0 && get_from_memory::<u32>(list + 4).wrapping_sub(get_from_memory::<u32>(list)) & !3 != 0 {
            unsafe { SET_FROM_STRING_LIST.hooked()((this + category) as *const u32, list as *const i32) };
        }
    }
}

/// `BFWorldMgr` vtable slot `findTypes`: `(out vector*, class tag*, category*, name*)`, `RET 0x10`.
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;
/// Entity types' vtable slot `isCastClass`.
const TYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
/// `BFWorldMgr`'s entity vector (`begin`, `end`) and an entity's type pointer.
const WORLD_ENTITY_BEGIN: u32 = 0x80;
const WORLD_ENTITY_END: u32 = 0x84;
const ENTITY_TYPE: u32 = 0x128;
/// `GLOBAL_ZTWorldMgr`, as an RVA from the `zoo.exe` base (the global holds the manager's address).
const WORLD_MGR_RVA: u32 = 0x0023_8040;

pub(crate) fn world_manager() -> u32 {
    get_from_memory(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA)
}

unsafe fn type_is_cast_class(entity_type: u32, tag: u32) -> bool {
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_IS_CAST_CLASS) };
    low_byte_bool(unsafe { is_cast_class(entity_type, tag) })
}

/// Marks the staff-info row of every keeper type of this type's expansion and refreshes the panel.
unsafe fn flag_keeper_types(this: u32) {
    type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], u32, u32, u32) -> *const [u32; 3];
    let world = world_manager();
    let keeper_tag = unit_type_class_tag(TypeClass::Keeper);
    let mut found = PoolVec::four_byte_elements();
    let find_types: FindTypes = unsafe { virtual_method(world, WORLD_VTABLE_FIND_TYPES) };
    unsafe { find_types(world, found.out_pointer(), keeper_tag, 0, 0) };
    let expansion: u8 = get_from_memory(this + EXPANSION_ID);
    for slot in (found.begin()..found.end()).step_by(4) {
        let keeper_type: u32 = get_from_memory(slot);
        if keeper_type == 0 || !unsafe { type_is_cast_class(keeper_type, keeper_tag) } || get_from_memory::<u8>(keeper_type + EXPANSION_ID) != expansion {
            continue;
        }
        save_to_memory::<u16>(keeper_type + STAFF_DIRTY_FLAGS, get_from_memory::<u16>(keeper_type + STAFF_DIRTY_FLAGS) | 1);
    }
    unsafe { STAFFINFO_FORCE_UIUPDATE.hooked()(this as *const c_void) };
    drop(found);
}

/// Runs `ZTAnimal::setDeathCheck` on every animal of this type in the world. The entity count is read afresh each step.
unsafe fn update_death_checks(this: u32, value: i32, change_type: u32) {
    let world = world_manager();
    let byte_span = |world: u32| get_from_memory::<u32>(world + WORLD_ENTITY_END).wrapping_sub(get_from_memory::<u32>(world + WORLD_ENTITY_BEGIN));
    if (byte_span(world) & !3) as i32 <= 0 {
        return;
    }
    let animal_tag = class_tag();
    let mut index = 0i32;
    loop {
        let entity: u32 = get_from_memory(get_from_memory::<u32>(world + WORLD_ENTITY_BEGIN).wrapping_add((index as u32) << 2));
        if entity != 0 {
            let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
            if entity_type != 0 && unsafe { type_is_cast_class(entity_type, animal_tag) } && entity_type == this {
                ZTAnimal(entity).set_death_check(value, change_type as i32);
            }
        }
        index += 1;
        if index >= (byte_span(world) as i32) >> 2 {
            break;
        }
    }
}

/// `ZTAnimalType::changeCharacteristic` (`0x59ac90`): changes one of the type's `i32` characteristics through
/// `BFEntityType::setCharacteristic`. `kind` `0` is `keeper_arrives_change` (then flags the keeper types), `1`
/// `food_unit_value`, `2` `reproduction_chance`, `3` `sick_chance`, `4` `time_death` (then every animal of the type) and `5`
/// `number_animals_max`; any other kind does nothing.
pub(crate) unsafe fn change_characteristic(this: u32, kind: i32, value: i32, change_type: u32) {
    let field = match kind {
        0 => KEEPER_ARRIVES_CHANGE,
        1 => FOOD_UNIT_VALUE,
        2 => REPRODUCTION_CHANCE,
        3 => SICK_CHANCE,
        4 => TIME_DEATH,
        5 => NUMBER_ANIMALS_MAX,
        _ => return,
    };
    unsafe { set_characteristic(this + field, value, change_type) };
    match kind {
        0 => unsafe { flag_keeper_types(this) },
        4 => unsafe { update_death_checks(this, value, change_type) },
        _ => {}
    }
}

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_GET_IDLE_ANIM_SYMBOL_BOX: u32 = 0xd4;
const VTABLE_GET_IDLE_ANIM_SYMBOL_EGG: u32 = 0xd8;
const VTABLE_SET_IDLE_ANIMATION_BOX: u32 = 0xdc;
const VTABLE_SET_IDLE_ANIMATION_EGG: u32 = 0xe0;

/// Looks up the animation named by the idle symbol in vtable slot `symbol_slot` and stores it at `this + store`. A miss
/// calls `getClass` (vtable `+0x14`, result unused) and stores nothing.
unsafe fn find_idle_anim(this: u32, symbol_slot: u32, store: u32) -> bool {
    let symbol: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, symbol_slot) };
    let name: u32 = get_from_memory(unsafe { symbol(this) });
    let animation = unsafe { FIND_ANIM.hooked()(this as *const u32, name as *const i8) } as u32;
    if animation == 0 {
        let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
        unsafe { get_class(this) };
        return false;
    }
    save_to_memory(this + store, animation);
    true
}

/// `ZTAnimalType::setIdleAnimationBox` (`0x4b64a4`): finds and stores the box idle animation.
pub(crate) unsafe fn set_idle_animation_box(this: u32) -> bool {
    unsafe { find_idle_anim(this, VTABLE_GET_IDLE_ANIM_SYMBOL_BOX, BOX_IDLE_ANIM) }
}

/// `ZTAnimalType::setIdleAnimationEgg` (`0x4b64eb`): true without a lookup for a type that lays no eggs; otherwise finds and
/// stores the egg idle animation.
pub(crate) unsafe fn set_idle_animation_egg(this: u32) -> bool {
    if get_from_memory::<u8>(this + LAYS_EGGS) == 0 {
        return true;
    }
    unsafe { find_idle_anim(this, VTABLE_GET_IDLE_ANIM_SYMBOL_EGG, EGG_IDLE_ANIM) }
}

/// `ZTAnimalType::setIdleAnimation` (`0x4b6456`): `ZTUnitType`'s step, then the box and egg steps through their vtable
/// slots. All three always run; the answer is the AND of their low bytes.
pub(crate) unsafe fn set_idle_animation(this: u32) -> bool {
    let unit = unsafe { unit_set_idle_animation(this) };
    let set_box: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_SET_IDLE_ANIMATION_BOX) };
    let box_idle = low_byte_bool(unsafe { set_box(this) });
    let set_egg: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_SET_IDLE_ANIMATION_EGG) };
    let egg_idle = low_byte_bool(unsafe { set_egg(this) });
    unit & box_idle & egg_idle
}

/// `ZTAnimalType`'s vtable (`0x630268`).
const VTABLE_RVA: u32 = 0x0023_0268;
/// `DAT_00638084`: the shared empty C string the constructor copies `pref_icon` from.
const EMPTY_STRING_RVA: u32 = 0x0023_8084;

const MOVABLE: u32 = offset_of!(BFEntityType, movable) as u32;
const PLAQUE_IMAGE_NAME: u32 = offset_of!(ZTAnimalType, plaque_image_name) as u32;
const PREF_ICON: u32 = offset_of!(ZTAnimalType, pref_icon) as u32;
const ANIM_ROOT: u32 = offset_of!(ZTAnimalType, anim_root) as u32;
const BOX_FOOTPRINT: u32 = offset_of!(ZTAnimalType, box_footprint) as u32;
const EGG_FOOTPRINT: u32 = offset_of!(ZTAnimalType, egg_footprint) as u32;
const AMBIENTS_NAME: u32 = offset_of!(ZTAnimalType, ambients_name) as u32;
/// The three strings after `ZTUnitType`, and the one between the plaque image name and `pref_icon`.
const NAME_STRINGS: [u32; 3] = [0x1b4, 0x1c0, 0x1cc];
const SECOND_PLAQUE_STRING: u32 = 0x45c;
/// The `map<int, int>`s of `cCompatibleAnimals`, `cSuitableObjects` and `cCompatibleTerrain`.
const CATEGORY_MAPS: [u32; 3] = [0x2c0, 0x2cc, 0x2d8];
/// The species id the keyed reader writes, and the animation and name-list words from `box_idle_anim` on.
const SPECIES_ID_WORD: u32 = 0x1f8;
const ANIMATION_AND_LIST_WORDS: u32 = 0x484;

const _: () = {
    assert!(MOVABLE == 0x55 && BOX_FOOTPRINT == 0x1d8 && EGG_FOOTPRINT == 0x410);
    assert!(PLAQUE_IMAGE_NAME == 0x450 && PREF_ICON == 0x468 && ANIM_ROOT == 0x478 && AMBIENTS_NAME == 0x3bc);
    assert!(CATEGORY_LIST == CATEGORY_MAPS[0]);
};

fn zero_words(address: u32, words: u32) {
    for index in 0..words {
        save_to_memory::<u32>(address + index * 4, 0);
    }
}

/// `ZTAnimalType::ZTAnimalType` (`0x4bece3`): constructs the type in place at `this` (`0x49c` bytes). Returns `this`.
pub(crate) unsafe fn construct_animal_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_unit_type(this, type_name, subtype, config_path) };
    for string in NAME_STRINGS {
        construct_string(this + string);
    }
    zero_words(this + BOX_FOOTPRINT, 3);
    for map in CATEGORY_MAPS {
        // Vanilla's comparator byte is the top byte of the map's own address.
        std_trees::construct_int_float_map(this + map, ((this + map) >> 24) as u8);
    }
    zero_words(this + PREY, 3);

    let empty = get_module_base("zoo.exe") as u32 + EMPTY_STRING_RVA;
    let empty_end = empty + c_string_bytes(empty).len() as u32;
    vanilla_string::construct_range(this + AMBIENTS_NAME, empty, empty_end);
    zero_words(this + EGG_FOOTPRINT, 3);
    for string in [PLAQUE_IMAGE_NAME, SECOND_PLAQUE_STRING, PREF_ICON, ANIM_ROOT] {
        construct_string(this + string);
    }
    save_to_memory::<u32>(this, get_module_base("zoo.exe") as u32 + VTABLE_RVA);
    save_to_memory::<u32>(this + SPECIES_ID_WORD, 0);
    zero_words(this + ANIMATION_AND_LIST_WORDS, 6);
    vanilla_string::assign_range(this + PREF_ICON, empty, empty_end);
    save_to_memory::<u32>(this + PREF_ICON_ID, 0);
    save_to_memory::<u8>(this + MOVABLE, 1);
    this
}

/// `ZTAnimalType::~ZTAnimalType` (`0x500be5`): the type's own buffers and maps, then `ZTUnitType`'s destructor.
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy_animal_type(this: u32) {
    save_to_memory::<u32>(this, get_module_base("zoo.exe") as u32 + VTABLE_RVA);
    for string in [ANIM_ROOT, PREF_ICON, SECOND_PLAQUE_STRING, PLAQUE_IMAGE_NAME, AMBIENTS_NAME] {
        vanilla_string::free_buffer(this + string);
    }
    std_vectors::free_buffer(this + PREY, std_vectors::WORD_SIZE);
    for map in CATEGORY_MAPS.into_iter().rev() {
        rb_tree_destroy(this + map, MAP_NODE_SIZE);
    }
    for string in NAME_STRINGS.into_iter().rev() {
        vanilla_string::free_buffer(this + string);
    }
    unsafe { destroy_unit_type(this) };
}

/// The type's own `"trot"` (medium), `"box_idle"` and `"egg_idle"` strings.
const MEDIUM_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0024_e4c6, string_rva: 0x0024_e4b8, text_rva: 0x0023_b11c, destructor: 0x0047_df9a };
const BOX_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_ffb4, string_rva: 0x0023_fab0, text_rva: 0x0024_156c, destructor: 0x0057_e8ea };
const EGG_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_fae0, string_rva: 0x0023_fad0, text_rva: 0x0024_1578, destructor: 0x0057_e983 };

/// `ZTAnimalType::getMediumAnimSymbol` (`0x4a35aa`): the address of the symbol's string.
pub(crate) fn get_medium_anim_symbol() -> u32 {
    lazy_symbol(MEDIUM_SYMBOL)
}

/// `ZTAnimalType::getIdleAnimSymbolBox` (`0x4b64cf`).
pub(crate) fn get_idle_anim_symbol_box() -> u32 {
    lazy_symbol(BOX_SYMBOL)
}

/// `ZTAnimalType::getIdleAnimSymbolEgg` (`0x4b8fd4`).
pub(crate) fn get_idle_anim_symbol_egg() -> u32 {
    lazy_symbol(EGG_SYMBOL)
}

/// `ZTAnimalType::getAnimRoot` (`0x40cbce`): a copy of `anim_root`, built as a vanilla string in `out`. Returns `out`.
pub(crate) fn get_anim_root(this: u32, out: u32) -> u32 {
    let root = this + offset_of!(ZTAnimalType, anim_root) as u32;
    save_to_memory(out, [0u32; 3]);
    crate::vanilla_string::construct_range(out, get_from_memory(root), get_from_memory(root + 4));
    out
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(LOAD_DATA)]
    unsafe extern "thiscall" fn load_data_detour(this: *const u32) {
        unsafe { load_data(this as u32) }
    }

    #[detour(RESOLVE_USER_TYPES)]
    unsafe extern "thiscall" fn resolve_user_types_detour(this: *const u32) {
        unsafe { resolve_user_types(this as u32) }
    }

    #[detour(CHANGE_CHARACTERISTIC)]
    unsafe extern "thiscall" fn change_characteristic_detour(this: *const u32, kind: i32, value: i32, change_type: u32) {
        unsafe { change_characteristic(this as u32, kind, value, change_type) }
    }

    #[detour(SET_IDLE_ANIMATION)]
    unsafe extern "thiscall" fn set_idle_animation_detour(this: *const u32) -> u32 {
        unsafe { set_idle_animation(this as u32) as u32 }
    }

    #[detour(SET_IDLE_ANIMATION_BOX)]
    unsafe extern "thiscall" fn set_idle_animation_box_detour(this: *const u32) -> u32 {
        unsafe { set_idle_animation_box(this as u32) as u32 }
    }

    #[detour(SET_IDLE_ANIMATION_EGG)]
    unsafe extern "thiscall" fn set_idle_animation_egg_detour(this: *const u32) -> u32 {
        unsafe { set_idle_animation_egg(this as u32) as u32 }
    }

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

    #[detour(GET_TYPE_FROM_ID)]
    unsafe extern "cdecl" fn get_type_from_id_detour(id: i32) -> u32 {
        type_from_id(id as u32)
    }

    #[detour(GET_RANDOM_TYPE_ID)]
    unsafe extern "stdcall" fn get_random_type_id_detour() -> i32 {
        random_type_id() as i32
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(this as u32) as *const u32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_animal_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_animal_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_animal_type) as *const u32 }
    }

    #[detour(GET_IDLE_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_idle_anim_symbol_detour(_this: *const u32) -> *const u32 {
        crate::bfunittype::get_idle_anim_symbol() as *const u32
    }

    #[detour(GET_SLOW_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_slow_anim_symbol_detour(_this: *const u32) -> *const u32 {
        crate::bfunittype::get_slow_anim_symbol() as *const u32
    }

    #[detour(GET_MEDIUM_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_medium_anim_symbol_detour(_this: *const u32) -> *const u32 {
        get_medium_anim_symbol() as *const u32
    }

    #[detour(GET_FAST_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_fast_anim_symbol_detour(_this: *const u32) -> *const u32 {
        crate::bfunittype::get_fast_anim_symbol() as *const u32
    }

    #[detour(GET_IDLE_ANIM_SYMBOL_BOX)]
    unsafe extern "thiscall" fn get_idle_anim_symbol_box_detour(_this: *const u32) -> *const u32 {
        get_idle_anim_symbol_box() as *const u32
    }

    #[detour(GET_IDLE_ANIM_SYMBOL_EGG)]
    unsafe extern "thiscall" fn get_idle_anim_symbol_egg_detour(_this: *const u32) -> *const u32 {
        get_idle_anim_symbol_egg() as *const u32
    }

    #[detour(GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        get_anim_root(this as u32, out as u32) as *const u32
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with the constructor and non-deleting destructor detours switched off, so that vanilla's deleting
        /// form reaches vanilla's body.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour");
            }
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
        pub(crate) fn get_type_from_id(id: u32) -> u32 {
            unsafe { super::GET_TYPE_FROM_ID_DETOUR.call(id as i32) }
        }
        pub(crate) fn get_random_type_id() -> u32 {
            unsafe { super::GET_RANDOM_TYPE_ID_DETOUR.call() as u32 }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn load_data(this: u32) {
            unsafe { super::LOAD_DATA_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn resolve_user_types(this: u32) {
            unsafe { super::RESOLVE_USER_TYPES_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn change_characteristic(this: u32, kind: i32, value: i32, change_type: u32) {
            unsafe { super::CHANGE_CHARACTERISTIC_DETOUR.call(this as *const u32, kind, value, change_type) }
        }
        pub(crate) fn set_idle_animation(this: u32) -> u32 {
            unsafe { super::SET_IDLE_ANIMATION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_idle_animation_box(this: u32) -> u32 {
            unsafe { super::SET_IDLE_ANIMATION_BOX_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_idle_animation_egg(this: u32) -> u32 {
            unsafe { super::SET_IDLE_ANIMATION_EGG_DETOUR.call(this as *const u32) }
        }
    }
}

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

    use super::{registry_container, INITIALISED};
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
