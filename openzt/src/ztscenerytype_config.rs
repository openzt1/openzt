//! The scenery family's small config loaders: `ZTSceneryType`/`ZTBuildingType`/`ZTFenceType`/`ZTFoodType`/`ZTPathType`
//! `loadGlobalCharacteristics`, `ZTBuildingType::pushSatisfier`, and `loadCharacteristics_noargs` for the scenery base, food,
//! rubble and path types. `ZTBuildingType::loadCharacteristics_noargs`/`loadColorRepInfo` and every `loadTypeMembers`
//! are not here.
//!
//! Every read goes through vanilla's `BFConfigFile` getters on the config vanilla's `setType` already loaded, the type is
//! written in place at its vanilla offsets, and everything a loader allocates (container buffers, map nodes, key strings)
//! comes from vanilla's allocator and stays vanilla-owned. The once-only flags and the global tables they fill stay in
//! the executable's data.
//!
//! ## Global loaders
//! Each guard is the executable's own flag byte, so a second call is a no-op that returns `true`:
//! - `ZTSceneryType` (`0x4bb022`, flag `0x63f545`): `BFEntityType::loadGlobalCharacteristics`, then `scenery.ai` into a
//!   scratch `BFConfigFile`; the flag is set whether or not the load worked, and the result is `base & attempt`.
//! - `ZTBuildingType` (`0x4bbe6a`, flag `0x63f56e`): the scenery loader (result ignored), then `<building class tag>.ai`;
//!   when it loads and holds entries, the `Satisfiers` list goes through `pushSatisfier` one string at a time. The result is
//!   the building file's `attempt` alone. Vanilla also builds a scratch string and assigns every satisfier to it; the
//!   string is destroyed unused, so the port omits it.
//! - `ZTFenceType` (`0x4bbda5`, flag `0x63ff8e`): `fences/fence.ai` is read for `Decay/minDecayTime` and
//!   `Decay/maxDecayTime` into the two globals at `0x63883c`/`0x638840`, the scenery loader runs, the flag is set, and the
//!   result is the AND of all three.
//! - `ZTFoodType` (`0x4c2461`, flag `0x63f7cc`) answers `true` when its flag is set and otherwise is the scenery loader.
//!   Nothing ever sets that flag.
//! - `ZTPathType` (`0x4c2625`, flag `0x63f7cd`) runs the scenery loader when its flag is clear and stores the result in the
//!   flag, so a failed load is retried; it answers the flag.
//!
//! `pushSatisfier` (`0x460f66`, `RET 0xc`) takes a `std::string` by value as three stack words, appends a copy to the
//! global `vector<string>` at `0x639080` and returns the argument's buffer to the pool. The vector grows to twice its
//! length (one element when empty); the strings already in it are moved to the new buffer, not copied.
//!
//! ## `loadCharacteristics_noargs`
//! `ZTSceneryType` (`0x4ba5b0`) writes its defaults before it asks the vtable (`+0x30`) for the config, and fails without
//! one. With a config: `BFEntityType::loadCharacteristics_noargs`, then `cPurchaseCost`, `cNameID` and `cHelpID`. When
//! `cNameID` is a user type id the type's own id (`+0x7c`) wins when it is already set; otherwise the type's subtype
//! (`+0xa4`) is looked up in the global `map<string, int>` at `0x6435a0` and a new name takes the next id from the counter
//! at `0x643600` (`-1` from `22000` up), and `cHelpID` follows the id. Then the habitat, location and era, about thirty
//! `0`/`1` flags read as ints and converted at the end (`== 1`, except `cBlocksLOS` which is `!= 0`; `+0x133` is also set
//! when swims and neither underwater nor land), the footprints, the `EstheticBonus` category, `cInfoImageName`, and the
//! remaining counts. A type that is not a user type then refills its thought vector (`+0x13c`) from `cUsedThought`. Always
//! `true` once there is a config.
//!
//! - `ZTFoodType` runs the scenery loader first, fails without a config, and writes `cKeeperFoodType` (`+0x168`) whether or
//!   not the key was present.
//! - `ZTRubbleType` fails without a config before touching anything, runs the scenery loader (result ignored), and reads
//!   `cExplosionSound` (`+0x168`) with its attenuation (`+0x16c`); a missing sound zeroes `+0x168`. Always `true` with a
//!   config.
//! - `ZTPathType` runs the scenery loader, zeroes `cMaterial` (`+0x168`), then fails without a config. It reads
//!   `cMaterial` and the `Shapes/shape` list into the `map<int, int>` at `+0x16c`, shape -> position in the list (a repeated
//!   shape keeps its last position).
//!
//! ## Differences from vanilla
//! - Returns are a clean `0`/`1`.
//! - `cInfoImageName` is assigned through vanilla's `assign`, so its content matches but its capacity can differ from the
//!   inlined append/grow.
//! - A shape or a user-type name is inserted by walking the vanilla red-black tree directly (`vanilla_rbtree`), not through
//!   vanilla's insert helpers; the nodes come from the same pool and the tree shape is the same.
//! - A user type with a null subtype pointer resolves like an empty name (vanilla dereferences it).

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfconfigfile::{GET_FLOAT as CONFIG_GET_FLOAT, GET_INT as CONFIG_GET_INT, GET_INT_LIST, GET_STRING as CONFIG_GET_STRING, GET_STRING_LIST},
    bfentitytype::{
        GET_INT as ENTITY_GET_INT, IS_USER_TYPE, IS_USER_TYPE_ID, LOAD_CHARACTERISTICS_NOARGS as ENTITY_LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS as ENTITY_LOAD_GLOBAL_CHARACTERISTICS,
    },
    bfcategory::SET_FROM_INT_LIST,
    msvc_std_basic_string::ASSIGN_RANGE,
    poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{BFEntityType, ZTPathType, ZTSceneryType};
use crate::bfunittype::ScratchConfig;
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_rbtree::{rb_int_map_find_or_insert, rb_string_map_find, rb_string_map_find_or_insert, STRING_MAP_VALUE};
use crate::vanilla_string::{c_string_bytes, object_bytes, range_bytes, VanillaString};
use crate::vanilla_vector::push_word;
use crate::ztscenerytype::building_class_tag;

const VTABLE_GET_CONFIG: u32 = 0x30;

const CONFIG_LOADED: u32 = offset_of!(BFEntityType, type_config_file) as u32 + 4;
const ZT_SUB_TYPE: u32 = offset_of!(BFEntityType, zt_sub_type) as u32;
const USER_TYPE_ID: u32 = offset_of!(BFEntityType, user_type_id) as u32;
const AVOID_EDGES: u32 = offset_of!(BFEntityType, avoid_edges) as u32;
const HEIGHT: u32 = offset_of!(BFEntityType, height) as u32;
const DEPTH: u32 = offset_of!(BFEntityType, depth) as u32;
const FOOTPRINT: u32 = offset_of!(BFEntityType, footprintx) as u32;
const PLACEMENT_FOOTPRINT: u32 = offset_of!(BFEntityType, placement_footprintx) as u32;
const WALKABLE: u32 = offset_of!(BFEntityType, walkable) as u32;
const WALKABLE_BY_TALL: u32 = offset_of!(BFEntityType, walkable_by_tall) as u32;
const RUBBLEABLE: u32 = offset_of!(BFEntityType, rubbleable) as u32;

const PURCHASE_COST: u32 = offset_of!(ZTSceneryType, purchase_cost) as u32;
const NAME_ID: u32 = offset_of!(ZTSceneryType, name_id) as u32;
const HELP_ID: u32 = offset_of!(ZTSceneryType, help_id) as u32;
const HABITAT: u32 = offset_of!(ZTSceneryType, habitat) as u32;
const LOCATION: u32 = offset_of!(ZTSceneryType, location) as u32;
const ERA: u32 = offset_of!(ZTSceneryType, era) as u32;
const MAX_FOOD_UNITS: u32 = offset_of!(ZTSceneryType, max_food_units) as u32;
const STINK: u32 = offset_of!(ZTSceneryType, stink) as u32;
const ESTHETIC_WEIGHT: u32 = offset_of!(ZTSceneryType, esthetic_weight) as u32;
const DEAD_STATE_HEIGHT: u32 = 0x124;
const SELECTABLE: u32 = offset_of!(ZTSceneryType, selectable) as u32;
const DELETABLE: u32 = offset_of!(ZTSceneryType, deletable) as u32;
const FOLIAGE: u32 = offset_of!(ZTSceneryType, foliage) as u32;
const ROCK: u32 = 0x12b;
const FOOD: u32 = 0x12c;
const AUTO_ROTATE: u32 = offset_of!(ZTSceneryType, auto_rotate) as u32;
const LAND: u32 = offset_of!(ZTSceneryType, land) as u32;
const SWIMS: u32 = offset_of!(ZTSceneryType, swims) as u32;
const UNDERWATER: u32 = offset_of!(ZTSceneryType, underwater) as u32;
const SURFACE: u32 = offset_of!(ZTSceneryType, surface) as u32;
const SUBMERGE: u32 = offset_of!(ZTSceneryType, submerge) as u32;
const ONLY_SWIMS: u32 = offset_of!(ZTSceneryType, only_swims) as u32;
const NEEDS_CONFIRM: u32 = offset_of!(ZTSceneryType, needs_confirm) as u32;
const GAWK_ONLY_FROM_FRONT: u32 = offset_of!(ZTSceneryType, gawk_only_from_front) as u32;
const DEAD_ON_LAND: u32 = offset_of!(ZTSceneryType, dead_on_land) as u32;
const DEAD_ON_FLAT_WATER: u32 = offset_of!(ZTSceneryType, dead_on_flat_water) as u32;
const DEAD_UNDERWATER: u32 = offset_of!(ZTSceneryType, dead_underwater) as u32;
const USES_TREE_RUBBLE: u32 = offset_of!(ZTSceneryType, uses_tree_rubble) as u32;
const FORCES_SCENERY_RUBBLE: u32 = offset_of!(ZTSceneryType, forces_scenery_rubble) as u32;
const BLOCKS_LOS: u32 = offset_of!(ZTSceneryType, blocks_los) as u32;
const USED_THOUGHTS: u32 = offset_of!(ZTSceneryType, used_thoughts) as u32;
const INFO_IMAGE_NAME: u32 = offset_of!(ZTSceneryType, info_image_name) as u32;
/// The `BFCategory` of the `EstheticBonus` list.
const ESTHETIC_BONUS: u32 = 0x154;
const FOOD_KEEPER_FOOD_TYPE: u32 = 0x168;
const RUBBLE_EXPLOSION_SOUND: u32 = 0x168;
const RUBBLE_EXPLOSION_SOUND_ATTEN: u32 = 0x16c;
const PATH_MATERIAL: u32 = offset_of!(ZTPathType, material) as u32;
const PATH_SHAPE_MAP: u32 = offset_of!(ZTPathType, shape_map_head) as u32;

const _: () = {
    assert!(CONFIG_LOADED == 0x84 && ZT_SUB_TYPE == 0xa4 && USER_TYPE_ID == 0x7c && AVOID_EDGES == 0x74 && HEIGHT == 0x64 && DEPTH == 0x68);
    assert!(FOOTPRINT == 0xb4 && PLACEMENT_FOOTPRINT == 0xc0 && WALKABLE == 0x56 && WALKABLE_BY_TALL == 0x57 && RUBBLEABLE == 0x59);
    assert!(PURCHASE_COST == 0x100 && NAME_ID == 0x104 && HELP_ID == 0x108 && HABITAT == 0x10c && LOCATION == 0x110 && ERA == 0x114);
    assert!(MAX_FOOD_UNITS == 0x118 && STINK == 0x11c && ESTHETIC_WEIGHT == 0x120);
    assert!(SELECTABLE == 0x128 && DELETABLE == 0x129 && FOLIAGE == 0x12a && AUTO_ROTATE == 0x12d && LAND == 0x12e && SWIMS == 0x12f);
    assert!(UNDERWATER == 0x130 && SURFACE == 0x131 && SUBMERGE == 0x132 && ONLY_SWIMS == 0x133 && NEEDS_CONFIRM == 0x134);
    assert!(GAWK_ONLY_FROM_FRONT == 0x135 && DEAD_ON_LAND == 0x136 && DEAD_ON_FLAT_WATER == 0x137 && DEAD_UNDERWATER == 0x138);
    assert!(USES_TREE_RUBBLE == 0x139 && FORCES_SCENERY_RUBBLE == 0x13a && BLOCKS_LOS == 0x13b && USED_THOUGHTS == 0x13c);
    assert!(INFO_IMAGE_NAME == 0x148 && PATH_MATERIAL == 0x168 && PATH_SHAPE_MAP == 0x16c);
};

/// Data addresses as RVAs from the `zoo.exe` base (the executable loads at its preferred base, but a data address is
/// always resolved through the module base).
mod data {
    pub(super) const SCENERY_GLOBAL_LOADED_FLAG: u32 = 0x0023_f545;
    pub(super) const BUILDING_GLOBAL_LOADED_FLAG: u32 = 0x0023_f56e;
    pub(super) const FENCE_GLOBAL_LOADED_FLAG: u32 = 0x0023_ff8e;
    pub(super) const FOOD_GLOBAL_LOADED_FLAG: u32 = 0x0023_f7cc;
    pub(super) const PATH_GLOBAL_LOADED_FLAG: u32 = 0x0023_f7cd;
    /// `"scenery"`, the class name the scenery global file is named after.
    pub(super) const SCENERY_FILE_NAME: u32 = 0x0023_f3bc;
    /// `".ai"`.
    pub(super) const AI_SUFFIX: u32 = 0x0023_f550;
    /// The global `vector<string>` `pushSatisfier` appends to: `{begin, end, capacity}`.
    pub(super) const SATISFIERS: u32 = 0x0023_9080;
    /// `"Satisfiers"`, and the key `0x63938c` under it.
    pub(super) const SATISFIERS_SECTION: u32 = 0x0024_1618;
    pub(super) const SATISFIERS_KEY: u32 = 0x0023_938c;
    /// `"fences/fence.ai"`, `"Decay"`, `"minDecayTime"` and `"maxDecayTime"`, and the two globals they fill.
    pub(super) const FENCE_FILE: u32 = 0x0024_1654;
    pub(super) const DECAY_SECTION: u32 = 0x0024_163c;
    pub(super) const MIN_DECAY_TIME_KEY: u32 = 0x0024_1644;
    pub(super) const MAX_DECAY_TIME_KEY: u32 = 0x0024_162c;
    pub(super) const MIN_DECAY_TIME: u32 = 0x0023_883c;
    pub(super) const MAX_DECAY_TIME: u32 = 0x0023_8840;
    /// The global `map<string, int>` of user-type names to ids, and the counter the next new id comes from.
    pub(super) const USER_TYPE_MAP: u32 = 0x0024_35a0;
    pub(super) const USER_TYPE_COUNTER: u32 = 0x0024_3600;
}

/// Config section and key names, from the executable's own string table.
mod names {
    pub(super) const SECTION_INTEGERS: u32 = 0x0023_f870;
    pub(super) const SECTION_STRINGS: u32 = 0x0023_f9e8;
    pub(super) const SECTION_ESTHETIC_BONUS: u32 = 0x0023_fdb8;
    pub(super) const KEY_ESTHETIC_BONUS: u32 = 0x0023_f8d0;
    pub(super) const KEY_USED_THOUGHT: u32 = 0x0023_f538;
    pub(super) const KEY_PURCHASE_COST: u32 = 0x0023_fa00;
    pub(super) const KEY_NAME_ID: u32 = 0x0023_f9e0;
    pub(super) const KEY_HELP_ID: u32 = 0x0023_f9d8;
    pub(super) const KEY_HABITAT: u32 = 0x0023_f8c4;
    pub(super) const KEY_LOCATION: u32 = 0x0023_f8b8;
    pub(super) const KEY_ERA: u32 = 0x0023_f8b0;
    pub(super) const KEY_WALKABLE: u32 = 0x0023_fa20;
    pub(super) const KEY_WALKABLE_BY_TALL: u32 = 0x0023_fa10;
    pub(super) const KEY_RUBBLEABLE: u32 = 0x0023_fd0c;
    pub(super) const KEY_SELECTABLE: u32 = 0x0023_fcbc;
    pub(super) const KEY_DELETABLE: u32 = 0x0023_fd00;
    pub(super) const KEY_NEEDS_CONFIRM: u32 = 0x0023_fcf0;
    pub(super) const KEY_AUTO_ROTATE: u32 = 0x0023_fce4;
    pub(super) const KEY_FOLIAGE: u32 = 0x0023_fcd8;
    pub(super) const KEY_ROCK: u32 = 0x0023_fcd0;
    pub(super) const KEY_FOOD: u32 = 0x0023_fcc8;
    pub(super) const KEY_LAND: u32 = 0x0023_fe3c;
    pub(super) const KEY_SWIMS: u32 = 0x0023_fa78;
    pub(super) const KEY_UNDERWATER: u32 = 0x0023_fa6c;
    pub(super) const KEY_SURFACE: u32 = 0x0023_fa60;
    pub(super) const KEY_SUBMERGE: u32 = 0x0023_fe30;
    pub(super) const KEY_ONLY_SWIMS: u32 = 0x0023_fe24;
    pub(super) const KEY_HEIGHT: u32 = 0x0023_fa2c;
    pub(super) const KEY_DEPTH: u32 = 0x0023_fa58;
    pub(super) const KEY_GAWK_ONLY_FROM_FRONT: u32 = 0x0023_fe10;
    pub(super) const KEY_FOOTPRINT_X: u32 = 0x0023_fa4c;
    pub(super) const KEY_FOOTPRINT_Y: u32 = 0x0023_fa40;
    pub(super) const KEY_FOOTPRINT_Z: u32 = 0x0023_fa34;
    pub(super) const KEY_PLACEMENT_FOOTPRINT_X: u32 = 0x0023_fdf8;
    pub(super) const KEY_PLACEMENT_FOOTPRINT_Y: u32 = 0x0023_fde0;
    pub(super) const KEY_PLACEMENT_FOOTPRINT_Z: u32 = 0x0023_fdc8;
    pub(super) const KEY_INFO_IMAGE_NAME: u32 = 0x0023_fa80;
    pub(super) const KEY_MAX_FOOD_UNITS: u32 = 0x0023_fda8;
    pub(super) const KEY_STINK: u32 = 0x0023_fda0;
    pub(super) const KEY_ESTHETIC_WEIGHT: u32 = 0x0023_fd90;
    pub(super) const KEY_USES_TREE_RUBBLE: u32 = 0x0023_fd80;
    pub(super) const KEY_FORCES_SCENERY_RUBBLE: u32 = 0x0023_fd68;
    pub(super) const KEY_DEAD_ON_LAND: u32 = 0x0023_fd5c;
    pub(super) const KEY_DEAD_ON_FLAT_WATER: u32 = 0x0023_fd48;
    pub(super) const KEY_DEAD_UNDERWATER: u32 = 0x0023_fd38;
    pub(super) const KEY_BLOCKS_LOS: u32 = 0x0023_fd2c;
    pub(super) const KEY_DEAD_STATE_HEIGHT: u32 = 0x0023_fd18;
    pub(super) const KEY_AVOID_EDGES: u32 = 0x0023_f8d4;
    pub(super) const KEY_KEEPER_FOOD_TYPE: u32 = 0x0023_faa0;
    pub(super) const KEY_EXPLOSION_SOUND: u32 = 0x0024_0b3c;
    pub(super) const KEY_EXPLOSION_SOUND_ATTEN: u32 = 0x0024_0b4c;
    pub(super) const KEY_MATERIAL: u32 = 0x0023_f7e0;
    pub(super) const SECTION_SHAPES: u32 = 0x0023_f7d0;
    pub(super) const KEY_SHAPE: u32 = 0x0023_f7d8;
}

/// The first user type id, and the value the counter stops at: a new name takes the counter and bumps it, and from this
/// value up every new name gets `-1`.
const USER_TYPE_COUNTER_LIMIT: u32 = 0x55ef;

/// `BFEntityType::getString` (`0x4b486c`, thiscall, `RET 0x14`): `(section, key, out, config, log_error)`. `generated.rs`
/// types the out pointer as `i8`; vanilla's own body is called, as the vanilla loader does.
const ENTITY_GET_STRING: FunctionDef<unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32) -> u32> = FunctionDef::new(0x004b_486c);
/// `ZTBuildingType::pushSatisfier` (`0x460f66`): `__stdcall`, the string by value as three words.
pub(crate) const PUSH_SATISFIER: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32)> = FunctionDef::new(0x0046_0f66);

pub(crate) fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn read_u8(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

pub(crate) fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// The type's config through its vtable (`+0x30`, `getAnimationsAIFile`), `0` when it has none.
unsafe fn type_config(this: u32) -> u32 {
    let config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CONFIG) };
    unsafe { config(this) }
}

/// `BFConfigFile::getInt` on `config`, into `*out` when the key is present.
unsafe fn config_int(config: u32, key_rva: u32, out: u32) -> bool {
    low_byte_bool(unsafe { CONFIG_GET_INT.original()(config as *const u32, module_address(names::SECTION_INTEGERS), module_address(key_rva), out as *const u32) } as u32)
}

/// `BFEntityType::getInt` (the port) on the type's own config.
unsafe fn entity_int(this: u32, key_rva: u32, out: u32) -> bool {
    low_byte_bool(unsafe {
        ENTITY_GET_INT.hooked()(this as *const u32, module_address(names::SECTION_INTEGERS) as *const i8, module_address(key_rva) as *const i8, out as *const i32, std::ptr::null(), false)
    } as u32)
}

/// A flag read as an int that vanilla compares with `1`.
fn flag(value: i32) -> u8 {
    (value == 1) as u8
}

// ------------------------------------------------------------------------------------------------------------------
// Global loaders
// ------------------------------------------------------------------------------------------------------------------

/// `"<name>.ai"` as a NUL-terminated byte buffer.
pub(crate) fn global_file_path(name: &[u8]) -> Vec<u8> {
    let mut path = name.to_vec();
    path.extend(c_string_bytes(module_address(data::AI_SUFFIX)));
    path.push(0);
    path
}

/// `ZTSceneryType::loadGlobalCharacteristics` (`0x4bb022`).
pub(crate) unsafe fn scenery_load_global_characteristics(this: u32) -> bool {
    let guard = module_address(data::SCENERY_GLOBAL_LOADED_FLAG);
    if read_u8(guard) != 0 {
        return true;
    }
    let base = low_byte_bool(unsafe { ENTITY_LOAD_GLOBAL_CHARACTERISTICS.original()(this as *const u32) } as u32);
    let path = global_file_path(&c_string_bytes(module_address(data::SCENERY_FILE_NAME)));

    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let attempted = unsafe { config.attempt(&path) };
    unsafe { config.release() };
    save_to_memory::<u8>(guard, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    base & attempted
}

/// `ZTBuildingType::pushSatisfier` (`0x460f66`): appends a copy of the string `{begin, end, capacity}` to the global
/// `vector<string>`, then returns the argument's buffer to the pool.
pub(crate) unsafe fn push_satisfier(begin: u32, end: u32, capacity: u32) {
    let satisfiers = module_address(data::SATISFIERS);
    let copy = VanillaString::from_bytes(&range_bytes(begin, end)).release();
    let (vector_end, vector_capacity) = (read_u32(satisfiers + 4), read_u32(satisfiers + 8));
    if vector_end == vector_capacity {
        push_word_triple(satisfiers, copy);
    } else {
        for (index, word) in copy.into_iter().enumerate() {
            save_to_memory::<u32>(vector_end + index as u32 * 4, word);
        }
        save_to_memory::<u32>(satisfiers + 4, vector_end + 12);
    }
    if begin != 0 {
        unsafe { POOL_DEALLOCATE.original()(begin as *const u32, capacity.wrapping_sub(begin)) };
    }
}

fn push_word_triple(vector: u32, words: [u32; 3]) {
    crate::vanilla_vector::push_words(vector, words, |old_begin, old_capacity_bytes| {
        if old_begin != 0 {
            unsafe { POOL_DEALLOCATE.original()(old_begin as *const u32, old_capacity_bytes / 12 * 12) };
        }
    });
}

/// `ZTBuildingType::loadGlobalCharacteristics` (`0x4bbe6a`).
pub(crate) unsafe fn building_load_global_characteristics(this: u32) -> bool {
    use openzt_detour::generated::ztscenerytype::LOAD_GLOBAL_CHARACTERISTICS as SCENERY_LOAD_GLOBAL;
    let guard = module_address(data::BUILDING_GLOBAL_LOADED_FLAG);
    if read_u8(guard) != 0 {
        return true;
    }
    unsafe { SCENERY_LOAD_GLOBAL.hooked()(this as *const c_void) };
    let path = global_file_path(&object_bytes(building_class_tag()));

    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let attempted = unsafe { config.attempt(&path) };
    if attempted && config.entries() != 0 {
        let mut satisfiers = PoolVec::four_byte_elements();
        unsafe {
            GET_STRING_LIST.original()(
                config.address() as *const u32,
                satisfiers.out_pointer() as *mut u32,
                module_address(data::SATISFIERS_SECTION) as *const i8,
                module_address(data::SATISFIERS_KEY) as *const i8,
            )
        };
        for slot in (satisfiers.begin()..satisfiers.end()).step_by(4) {
            let name = VanillaString::from_bytes(&c_string_bytes(read_u32(slot))).release();
            unsafe { PUSH_SATISFIER.hooked()(name[0], name[1], name[2]) };
        }
    }
    unsafe { config.release() };
    save_to_memory::<u8>(guard, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    attempted
}

/// `ZTFenceType::loadGlobalCharacteristics` (`0x4bbda5`).
pub(crate) unsafe fn fence_load_global_characteristics(this: u32) -> bool {
    use openzt_detour::generated::ztscenerytype::LOAD_GLOBAL_CHARACTERISTICS as SCENERY_LOAD_GLOBAL;
    let guard = module_address(data::FENCE_GLOBAL_LOADED_FLAG);
    if read_u8(guard) != 0 {
        return true;
    }
    let config = unsafe { ScratchConfig::from_path(module_address(data::FENCE_FILE)) };
    let decay = |key_rva: u32, out_rva: u32| unsafe {
        low_byte_bool(CONFIG_GET_INT.original()(config.address() as *const u32, module_address(data::DECAY_SECTION), module_address(key_rva), module_address(out_rva) as *const u32) as u32)
    };
    let min_found = decay(data::MIN_DECAY_TIME_KEY, data::MIN_DECAY_TIME);
    let max_found = decay(data::MAX_DECAY_TIME_KEY, data::MAX_DECAY_TIME);
    let scenery = low_byte_bool(unsafe { SCENERY_LOAD_GLOBAL.hooked()(this as *const c_void) } as u32);
    save_to_memory::<u8>(guard, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    min_found & max_found & scenery
}

/// `ZTFoodType::loadGlobalCharacteristics` (`0x4c2461`).
pub(crate) unsafe fn food_load_global_characteristics(this: u32) -> bool {
    use openzt_detour::generated::ztscenerytype::LOAD_GLOBAL_CHARACTERISTICS as SCENERY_LOAD_GLOBAL;
    if read_u8(module_address(data::FOOD_GLOBAL_LOADED_FLAG)) != 0 {
        return true;
    }
    unsafe { SCENERY_LOAD_GLOBAL.hooked()(this as *const c_void) }
}

/// `ZTPathType::loadGlobalCharacteristics` (`0x4c2625`).
pub(crate) unsafe fn path_load_global_characteristics(this: u32) -> bool {
    use openzt_detour::generated::ztscenerytype::LOAD_GLOBAL_CHARACTERISTICS as SCENERY_LOAD_GLOBAL;
    let guard = module_address(data::PATH_GLOBAL_LOADED_FLAG);
    if read_u8(guard) == 0 {
        let result = unsafe { SCENERY_LOAD_GLOBAL.hooked()(this as *const c_void) };
        save_to_memory::<u8>(guard, result as u8);
    }
    read_u8(guard) != 0
}

// ------------------------------------------------------------------------------------------------------------------
// loadCharacteristics_noargs
// ------------------------------------------------------------------------------------------------------------------

/// The next id for a user-type name: the counter's value (and the counter moves on), or `-1` from the limit up.
fn next_user_type_id() -> u32 {
    let counter = module_address(data::USER_TYPE_COUNTER);
    let next = read_u32(counter);
    if next > USER_TYPE_COUNTER_LIMIT {
        return u32::MAX;
    }
    save_to_memory::<u32>(counter, next + 1);
    next
}

/// The part of `ZTSceneryType::loadCharacteristics_noargs` that runs when `cNameID` is a user type id: the type's id
/// (`+0x7c`) when it has one, else the id the global name map gives the subtype, registering a new name with the next
/// counter value. `cHelpID` follows the id in every case.
pub(crate) unsafe fn resolve_user_type_id(this: u32) {
    let known = read_u32(this + USER_TYPE_ID);
    if known != 0 {
        save_to_memory::<u32>(this + NAME_ID, known);
    } else {
        let name_pointer = read_u32(this + ZT_SUB_TYPE);
        let name = if name_pointer == 0 { Vec::new() } else { c_string_bytes(name_pointer) };
        let map = module_address(data::USER_TYPE_MAP);
        let id = match rb_string_map_find(map, &name) {
            Some(node) => read_u32(node + STRING_MAP_VALUE),
            None => {
                let id = next_user_type_id();
                let (node, _) = rb_string_map_find_or_insert(map, &name, &|key| VanillaString::from_bytes(key).release());
                save_to_memory::<u32>(node + STRING_MAP_VALUE, id);
                id
            }
        };
        save_to_memory::<u32>(this + NAME_ID, id);
        save_to_memory::<u32>(this + USER_TYPE_ID, id);
    }
    save_to_memory::<u32>(this + HELP_ID, read_u32(this + NAME_ID));
}

/// `BFCategory::setFromIntList` over a copy of the int list the config returned (vanilla's by-value argument, whose
/// buffer the callee returns to the pool).
unsafe fn set_esthetic_bonus(this: u32, list: &PoolVec) {
    let count = list.end().wrapping_sub(list.begin()) >> 2;
    let buffer = unsafe { POOL_ALLOCATE.original()(count * 4) } as u32;
    for word in 0..count {
        save_to_memory::<u32>(buffer + word * 4, read_u32(list.begin() + word * 4));
    }
    let end = buffer + count * 4;
    unsafe { SET_FROM_INT_LIST.hooked()((this + ESTHETIC_BONUS) as *const u32, buffer as *const i32, end as i32, end as i32) };
}

/// `cInfoImageName` into the type's info-image string.
unsafe fn load_info_image_name(this: u32) {
    let mut text = 0u32;
    let found = unsafe {
        ENTITY_GET_STRING.original()(this, module_address(names::SECTION_STRINGS), module_address(names::KEY_INFO_IMAGE_NAME), &mut text as *mut u32 as u32, 0, 0)
    };
    if !low_byte_bool(found) {
        return;
    }
    let length = c_string_bytes(text).len() as u32;
    unsafe { ASSIGN_RANGE.original()((this + INFO_IMAGE_NAME) as *const c_void, text as *const u32, (text + length) as *const u8, std::ptr::null()) };
}

/// Refills the thought vector from `cUsedThought`: the vector is emptied first and each id is appended with vanilla's
/// growth (double, one when empty), old buffers returned to the pool.
unsafe fn load_used_thoughts(this: u32, config: u32) {
    let vector = this + USED_THOUGHTS;
    save_to_memory::<u32>(vector + 4, read_u32(vector));
    if unsafe { IS_USER_TYPE.hooked()(this as *const u32) } {
        return;
    }
    let mut list = PoolVec::four_byte_elements();
    unsafe {
        GET_INT_LIST.original()(config as *const u32, list.out_pointer() as *mut u32, module_address(names::SECTION_INTEGERS) as *const i8, module_address(names::KEY_USED_THOUGHT) as *const i8)
    };
    for slot in (list.begin()..list.end()).step_by(4) {
        push_word(vector, read_u32(slot), |old_begin, old_capacity_bytes| {
            if old_begin != 0 {
                unsafe { POOL_DEALLOCATE.original()(old_begin as *const u32, old_capacity_bytes) };
            }
        });
    }
}

/// `ZTSceneryType::loadCharacteristics_noargs` (`0x4ba5b0`).
pub(crate) unsafe fn scenery_load_characteristics_noargs(this: u32) -> bool {
    save_to_memory::<f32>(this + PURCHASE_COST, 0.0);
    save_to_memory::<u32>(this + NAME_ID, 0);
    save_to_memory::<u32>(this + HELP_ID, 0);
    save_to_memory::<u32>(this + HABITAT, 0x24c2);
    save_to_memory::<u32>(this + LOCATION, 0x24c2);
    save_to_memory::<u32>(this + ERA, 0);
    save_to_memory::<u32>(this + HEIGHT, 0);
    save_to_memory::<u32>(this + DEPTH, 0);
    save_to_memory::<u32>(this + MAX_FOOD_UNITS, 0);
    save_to_memory::<u32>(this + STINK, 0);
    save_to_memory::<u32>(this + ESTHETIC_WEIGHT, 0);
    save_to_memory::<u8>(this + USES_TREE_RUBBLE, 0);
    save_to_memory::<u8>(this + FORCES_SCENERY_RUBBLE, 0);
    save_to_memory::<u32>(this + AVOID_EDGES, 0);

    let config = unsafe { type_config(this) };
    if config == 0 {
        return false;
    }
    unsafe { ENTITY_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32) };
    save_to_memory::<u32>(this + DEAD_STATE_HEIGHT, read_u32(this + HEIGHT));

    unsafe {
        CONFIG_GET_FLOAT.original()(config as *const u32, module_address(names::SECTION_INTEGERS), module_address(names::KEY_PURCHASE_COST), (this + PURCHASE_COST) as *const f32);
        config_int(config, names::KEY_NAME_ID, this + NAME_ID);
        config_int(config, names::KEY_HELP_ID, this + HELP_ID);
    }
    if unsafe { IS_USER_TYPE_ID.hooked()(read_u32(this + NAME_ID) as i32) } {
        unsafe { resolve_user_type_id(this) };
    }
    unsafe {
        config_int(config, names::KEY_HABITAT, this + HABITAT);
        config_int(config, names::KEY_LOCATION, this + LOCATION);
        config_int(config, names::KEY_ERA, this + ERA);
    }

    // Flags are read as ints, seeded with the default a missing key leaves, and converted once every read is done.
    let (mut walkable, mut walkable_by_tall, mut rubbleable, mut selectable, mut deletable, mut needs_confirm) = (0i32, 0i32, 1i32, 0i32, 1i32, 0i32);
    let (mut auto_rotate, mut foliage, mut rock, mut food, mut land, mut swims) = (0i32, 0i32, 0i32, 0i32, 1i32, 0i32);
    let (mut underwater, mut surface, mut submerge, mut only_swims, mut gawk_only_from_front) = (0i32, 0i32, 0i32, 0i32, 0i32);
    let address = |value: &mut i32| value as *mut i32 as u32;
    unsafe {
        config_int(config, names::KEY_WALKABLE, address(&mut walkable));
        config_int(config, names::KEY_WALKABLE_BY_TALL, address(&mut walkable_by_tall));
        config_int(config, names::KEY_RUBBLEABLE, address(&mut rubbleable));
        config_int(config, names::KEY_SELECTABLE, address(&mut selectable));
        config_int(config, names::KEY_DELETABLE, address(&mut deletable));
        config_int(config, names::KEY_NEEDS_CONFIRM, address(&mut needs_confirm));
        config_int(config, names::KEY_AUTO_ROTATE, address(&mut auto_rotate));
        config_int(config, names::KEY_FOLIAGE, address(&mut foliage));
        config_int(config, names::KEY_ROCK, address(&mut rock));
        config_int(config, names::KEY_FOOD, address(&mut food));
        config_int(config, names::KEY_LAND, address(&mut land));
        config_int(config, names::KEY_SWIMS, address(&mut swims));
        config_int(config, names::KEY_UNDERWATER, address(&mut underwater));
        config_int(config, names::KEY_SURFACE, address(&mut surface));
        config_int(config, names::KEY_SUBMERGE, address(&mut submerge));
        config_int(config, names::KEY_ONLY_SWIMS, address(&mut only_swims));
        config_int(config, names::KEY_HEIGHT, this + HEIGHT);
        config_int(config, names::KEY_DEPTH, this + DEPTH);
        config_int(config, names::KEY_GAWK_ONLY_FROM_FRONT, address(&mut gawk_only_from_front));
    }

    let mut footprint = [read_u32(this + FOOTPRINT) as i32, read_u32(this + FOOTPRINT + 4) as i32, read_u32(this + FOOTPRINT + 8) as i32];
    unsafe {
        config_int(config, names::KEY_FOOTPRINT_X, address(&mut footprint[0]));
        config_int(config, names::KEY_FOOTPRINT_Y, address(&mut footprint[1]));
        config_int(config, names::KEY_FOOTPRINT_Z, address(&mut footprint[2]));
    }
    for (index, value) in footprint.into_iter().enumerate() {
        save_to_memory::<i32>(this + FOOTPRINT + index as u32 * 4, value);
    }
    let mut placement = footprint;
    unsafe {
        config_int(config, names::KEY_PLACEMENT_FOOTPRINT_X, address(&mut placement[0]));
        config_int(config, names::KEY_PLACEMENT_FOOTPRINT_Y, address(&mut placement[1]));
        config_int(config, names::KEY_PLACEMENT_FOOTPRINT_Z, address(&mut placement[2]));
    }
    for (index, value) in placement.into_iter().enumerate() {
        save_to_memory::<i32>(this + PLACEMENT_FOOTPRINT + index as u32 * 4, value);
    }

    {
        let mut bonus = PoolVec::four_byte_elements();
        unsafe {
            GET_INT_LIST.original()(config as *const u32, bonus.out_pointer() as *mut u32, module_address(names::SECTION_ESTHETIC_BONUS) as *const i8, module_address(names::KEY_ESTHETIC_BONUS) as *const i8)
        };
        if bonus.end().wrapping_sub(bonus.begin()) & !3 != 0 {
            unsafe { set_esthetic_bonus(this, &bonus) };
        }
        unsafe { load_info_image_name(this) };
        let (mut uses_tree_rubble, mut forces_scenery_rubble, mut dead_on_land, mut dead_on_flat_water, mut dead_underwater, mut blocks_los) = (0i32, 0i32, 0i32, 0i32, 0i32, 1i32);
        unsafe {
            config_int(config, names::KEY_MAX_FOOD_UNITS, this + MAX_FOOD_UNITS);
            config_int(config, names::KEY_STINK, this + STINK);
            config_int(config, names::KEY_ESTHETIC_WEIGHT, this + ESTHETIC_WEIGHT);
            config_int(config, names::KEY_USES_TREE_RUBBLE, address(&mut uses_tree_rubble));
            config_int(config, names::KEY_FORCES_SCENERY_RUBBLE, address(&mut forces_scenery_rubble));
            config_int(config, names::KEY_DEAD_ON_LAND, address(&mut dead_on_land));
            config_int(config, names::KEY_DEAD_ON_FLAT_WATER, address(&mut dead_on_flat_water));
            config_int(config, names::KEY_DEAD_UNDERWATER, address(&mut dead_underwater));
            config_int(config, names::KEY_BLOCKS_LOS, address(&mut blocks_los));
            config_int(config, names::KEY_DEAD_STATE_HEIGHT, this + DEAD_STATE_HEIGHT);
            config_int(config, names::KEY_AVOID_EDGES, this + AVOID_EDGES);
        }
        drop(bonus);

        save_to_memory::<u8>(this + WALKABLE, flag(walkable));
        save_to_memory::<u8>(this + WALKABLE_BY_TALL, flag(walkable_by_tall));
        save_to_memory::<u8>(this + RUBBLEABLE, flag(rubbleable));
        save_to_memory::<u8>(this + SELECTABLE, flag(selectable));
        save_to_memory::<u8>(this + DELETABLE, flag(deletable));
        save_to_memory::<u8>(this + NEEDS_CONFIRM, flag(needs_confirm));
        save_to_memory::<u8>(this + GAWK_ONLY_FROM_FRONT, flag(gawk_only_from_front));
        save_to_memory::<u8>(this + AUTO_ROTATE, flag(auto_rotate));
        save_to_memory::<u8>(this + FOLIAGE, flag(foliage));
        save_to_memory::<u8>(this + ROCK, flag(rock));
        save_to_memory::<u8>(this + FOOD, flag(food));
        save_to_memory::<u8>(this + LAND, flag(land));
        save_to_memory::<u8>(this + SWIMS, flag(swims));
        save_to_memory::<u8>(this + UNDERWATER, flag(underwater));
        save_to_memory::<u8>(this + SURFACE, flag(surface));
        save_to_memory::<u8>(this + SUBMERGE, flag(submerge));
        save_to_memory::<u8>(this + ONLY_SWIMS, flag(only_swims));
        if flag(swims) != 0 && flag(underwater) == 0 && flag(land) == 0 {
            save_to_memory::<u8>(this + ONLY_SWIMS, 1);
        }
        save_to_memory::<u8>(this + USES_TREE_RUBBLE, flag(uses_tree_rubble));
        save_to_memory::<u8>(this + FORCES_SCENERY_RUBBLE, flag(forces_scenery_rubble));
        save_to_memory::<u8>(this + DEAD_ON_LAND, flag(dead_on_land));
        save_to_memory::<u8>(this + DEAD_ON_FLAT_WATER, flag(dead_on_flat_water));
        save_to_memory::<u8>(this + DEAD_UNDERWATER, flag(dead_underwater));
        save_to_memory::<u8>(this + BLOCKS_LOS, (blocks_los != 0) as u8);
    }

    unsafe { load_used_thoughts(this, config) };
    true
}

/// `ZTFoodType::loadCharacteristics_noargs` (`0x4c2473`).
pub(crate) unsafe fn food_load_characteristics_noargs(this: u32) -> bool {
    use openzt_detour::generated::ztscenerytype::LOAD_CHARACTERISTICS_NOARGS as SCENERY_NOARGS;
    let base = low_byte_bool(unsafe { SCENERY_NOARGS.hooked()(this as *const c_void) } as u32);
    if read_u32(this + CONFIG_LOADED) == 0 {
        return false;
    }
    let mut keeper_food_type = 0i32;
    let found = unsafe { entity_int(this, names::KEY_KEEPER_FOOD_TYPE, &mut keeper_food_type as *mut i32 as u32) };
    save_to_memory::<i32>(this + FOOD_KEEPER_FOOD_TYPE, keeper_food_type);
    base & found
}

/// `ZTRubbleType::loadCharacteristics_noargs` (`0x4c42a2`).
pub(crate) unsafe fn rubble_load_characteristics_noargs(this: u32) -> bool {
    use openzt_detour::generated::ztscenerytype::LOAD_CHARACTERISTICS_NOARGS as SCENERY_NOARGS;
    let config = unsafe { type_config(this) };
    if config == 0 {
        return false;
    }
    unsafe { SCENERY_NOARGS.hooked()(this as *const c_void) };
    let found = unsafe {
        CONFIG_GET_STRING.original()(config as *const u32, module_address(names::SECTION_INTEGERS) as *const u32, module_address(names::KEY_EXPLOSION_SOUND) as *const u32, (this + RUBBLE_EXPLOSION_SOUND) as *const u32)
    };
    if found {
        unsafe { entity_int(this, names::KEY_EXPLOSION_SOUND_ATTEN, this + RUBBLE_EXPLOSION_SOUND_ATTEN) };
    } else {
        save_to_memory::<u32>(this + RUBBLE_EXPLOSION_SOUND, 0);
    }
    true
}

/// `ZTPathType::loadCharacteristics_noargs` (`0x4c24cf`).
pub(crate) unsafe fn path_load_characteristics_noargs(this: u32) -> bool {
    use openzt_detour::generated::ztscenerytype::LOAD_CHARACTERISTICS_NOARGS as SCENERY_NOARGS;
    let base = low_byte_bool(unsafe { SCENERY_NOARGS.hooked()(this as *const c_void) } as u32);
    save_to_memory::<u32>(this + PATH_MATERIAL, 0);
    let config = unsafe { type_config(this) };
    if config == 0 {
        return false;
    }
    let material_found = unsafe { config_int(config, names::KEY_MATERIAL, this + PATH_MATERIAL) };
    let mut shapes = PoolVec::four_byte_elements();
    unsafe {
        GET_INT_LIST.original()(config as *const u32, shapes.out_pointer() as *mut u32, module_address(names::SECTION_SHAPES) as *const i8, module_address(names::KEY_SHAPE) as *const i8)
    };
    for (position, slot) in (shapes.begin()..shapes.end()).step_by(4).enumerate() {
        let node = rb_int_map_find_or_insert(this + PATH_SHAPE_MAP, read_u32(slot) as i32);
        save_to_memory::<u32>(node + 0x14, position as u32);
    }
    base & material_found
}

// ------------------------------------------------------------------------------------------------------------------
// Detours
// ------------------------------------------------------------------------------------------------------------------

#[detour_mod]
mod detours {
    use super::*;
    use openzt_detour::generated::{
        ztbuildingtype::LOAD_GLOBAL_CHARACTERISTICS as BUILDING_LOAD_GLOBAL,
        ztfencetype::LOAD_GLOBAL_CHARACTERISTICS as FENCE_LOAD_GLOBAL,
        ztfoodtype::{LOAD_CHARACTERISTICS_NOARGS as FOOD_LOAD_NOARGS, LOAD_GLOBAL_CHARACTERISTICS as FOOD_LOAD_GLOBAL},
        ztpathtype::{LOAD_CHARACTERISTICS_NOARGS as PATH_LOAD_NOARGS, LOAD_GLOBAL_CHARACTERISTICS as PATH_LOAD_GLOBAL},
        ztrubbletype::LOAD_CHARACTERISTICS_NOARGS as RUBBLE_LOAD_NOARGS,
        ztscenerytype::{LOAD_CHARACTERISTICS_NOARGS as SCENERY_LOAD_NOARGS, LOAD_GLOBAL_CHARACTERISTICS as SCENERY_LOAD_GLOBAL},
    };

    #[detour(SCENERY_LOAD_GLOBAL)]
    unsafe extern "thiscall" fn scenery_load_global_detour(this: *const c_void) -> bool {
        unsafe { scenery_load_global_characteristics(this as u32) }
    }

    #[detour(BUILDING_LOAD_GLOBAL)]
    unsafe extern "thiscall" fn building_load_global_detour(this: *const u32) -> bool {
        unsafe { building_load_global_characteristics(this as u32) }
    }

    #[detour(FENCE_LOAD_GLOBAL)]
    unsafe extern "thiscall" fn fence_load_global_detour(this: *const c_void) -> bool {
        unsafe { fence_load_global_characteristics(this as u32) }
    }

    #[detour(FOOD_LOAD_GLOBAL)]
    unsafe extern "thiscall" fn food_load_global_detour(this: *const c_void) -> bool {
        unsafe { food_load_global_characteristics(this as u32) }
    }

    #[detour(PATH_LOAD_GLOBAL)]
    unsafe extern "thiscall" fn path_load_global_detour(this: *const u32) -> bool {
        unsafe { path_load_global_characteristics(this as u32) }
    }

    #[detour(PUSH_SATISFIER)]
    unsafe extern "stdcall" fn push_satisfier_detour(begin: u32, end: u32, capacity: u32) {
        unsafe { push_satisfier(begin, end, capacity) }
    }

    #[detour(SCENERY_LOAD_NOARGS)]
    unsafe extern "thiscall" fn scenery_load_noargs_detour(this: *const c_void) -> bool {
        unsafe { scenery_load_characteristics_noargs(this as u32) }
    }

    #[detour(FOOD_LOAD_NOARGS)]
    unsafe extern "thiscall" fn food_load_noargs_detour(this: *const c_void) -> bool {
        unsafe { food_load_characteristics_noargs(this as u32) }
    }

    #[detour(RUBBLE_LOAD_NOARGS)]
    unsafe extern "thiscall" fn rubble_load_noargs_detour(this: *const u32) -> bool {
        unsafe { rubble_load_characteristics_noargs(this as u32) }
    }

    #[detour(PATH_LOAD_NOARGS)]
    unsafe extern "thiscall" fn path_load_noargs_detour(this: *const u32) -> bool {
        unsafe { path_load_characteristics_noargs(this as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn scenery_load_global(this: u32) -> bool {
            unsafe { super::SCENERY_LOAD_GLOBAL_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn building_load_global(this: u32) -> bool {
            unsafe { super::BUILDING_LOAD_GLOBAL_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn fence_load_global(this: u32) -> bool {
            unsafe { super::FENCE_LOAD_GLOBAL_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn food_load_global(this: u32) -> bool {
            unsafe { super::FOOD_LOAD_GLOBAL_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn path_load_global(this: u32) -> bool {
            unsafe { super::PATH_LOAD_GLOBAL_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn push_satisfier(begin: u32, end: u32, capacity: u32) {
            unsafe { super::PUSH_SATISFIER_DETOUR.call(begin, end, capacity) }
        }
        pub(crate) fn scenery_load_noargs(this: u32) -> bool {
            unsafe { super::SCENERY_LOAD_NOARGS_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn food_load_noargs(this: u32) -> bool {
            unsafe { super::FOOD_LOAD_NOARGS_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn rubble_load_noargs(this: u32) -> bool {
            unsafe { super::RUBBLE_LOAD_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn path_load_noargs(this: u32) -> bool {
            unsafe { super::PATH_LOAD_NOARGS_DETOUR.call(this as *const u32) }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztscenerytype_config detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::Ordering;

    pub(crate) use super::detours::test_real as real;
    use super::INITIALISED;

    /// Whether [`super::init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
