//! Stage 3 of `BFWorldMgr` + `ZTWorldMgr`: needs, building lists, gawk scenery list,
//! named object lists, and show associations/queries.
//!
//! Covers all 24 Stage 3 + follow-up Stage 1 `ZTWorldMgr` methods present in `generated.rs`:
//! - Needs & building lists (13): `getNeedIndex`, `getNeedFromIndex`, `satisfies`,
//!   `initBuildingMap`, `addToBuildingList`, `addToAllBuildingLists`, `removeFromBuildingList`,
//!   `removeFromAllBuildingLists`, `removeFromMemberLists`, `getBuildingList`, `getAttractions`,
//!   `getNumSites`, `getStaffList`
//! - Gawk scenery & object lists (6): `addToGawkSceneryList`, `getGawkScenery`,
//!   `removeFromGawkSceneryList`, `addToObjectList`, `removeFromObjectList`,
//!   `getObjectListObjects`
//! - Shows (5): `updateShowAssociations`, `getGrandstandsUpkeep`, `setGrandstandPrice`,
//!   `findNearestUnseenStartingShow`, `playShowSound`

use std::ffi::c_void;
use std::ptr;

use openzt_detour::generated::{
    bfentity::GET_TILE,
    poolalloc::{ALLOCATE as POOLALLOC_ALLOCATE, DEALLOCATE as POOLALLOC_DEALLOCATE},
    standalone::{OPERATOR_NEW, PLAY_SHOW_END_SOUND, PLAY_TRICK_SOUND},
    ztbuilding::{GET_UPKEEP, REMOVE_MEMBER},
    ztguest::SEEN_SHOW,
    zthabitat::GET_NUM_ANIMALS_0,
    zthabitatmgr::CAN_SEE_SHOW_FROM_BUILDING,
    ztui_zoostatus::FORCE_UPDATE as ZOOSTATUS_FORCE_UPDATE,
    ztworldmgr::{
        ADD_TO_ALL_BUILDING_LISTS, ADD_TO_BUILDING_LIST, ADD_TO_GAWK_SCENERY_LIST, ADD_TO_OBJECT_LIST, FIND_NEAREST_UNSEEN_STARTING_SHOW,
        GET_ATTRACTIONS, GET_BUILDING_LIST, GET_GAWK_SCENERY, GET_GRANDSTANDS_UPKEEP, GET_NEED_FROM_INDEX, GET_NEED_INDEX, GET_NUM_SITES,
        GET_OBJECT_LIST_OBJECTS, GET_STAFF_LIST, INIT_BUILDING_MAP, PLAY_SHOW_SOUND, REMOVE_FROM_ALL_BUILDING_LISTS,
        REMOVE_FROM_BUILDING_LIST, REMOVE_FROM_GAWK_SCENERY_LIST, REMOVE_FROM_MEMBER_LISTS, REMOVE_FROM_OBJECT_LIST, SATISFIES,
        SET_GRANDSTAND_PRICE, UPDATE_SHOW_ASSOCIATIONS,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::sound::{sndsound, Sound};
use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory};
use crate::vanilla_list;
use crate::vanilla_rbtree::{rb_u16_map_find_or_insert_string, rb_u16_map_find_or_insert_u32};
use crate::vanilla_string::{assign_range, c_string_bytes, object_bytes, VanillaString};
use crate::ztworld::mgr::statics::{
    lcg_next, zoo_base, GLOBAL_ZTGAMEMGR_RVA, GLOBAL_ZTHABITATMGR_RVA, GLOBAL_ZTWORLDMGR_RVA,
};
use crate::ztworld::mgr::stores::{building_map, gawk_scenery, need_names, object_lists};

/// Module-local static data RVAs in `zoo.exe` (Ghidra VA minus `0x0040_0000`).
const CAST_ZTGUEST_RVA: u32 = 0x0023_8700;
const MAX_DIST_TO_GO_TO_SHOW_RVA: u32 = 0x0023_95ac;
const MAX_DIST_TO_GO_TO_SHOW_INIT_RVA: u32 = 0x0023_95b0;
const GLOBAL_DX8SNDMGR_RVA: u32 = 0x0023_80a8;
const GLOBAL_ZTSHOWMGR_RVA: u32 = 0x0023_9008;
const SHOW_END_INIT_FLAG_RVA: u32 = 0x0024_6224;
const SHOW_END_ATTEN_MAPS_RVA: u32 = 0x0024_63d0;
const SHOW_END_NAME_MAPS_RVA: u32 = 0x0024_63f8;
const SHOW_END_SOUND_MAP_RVA: u32 = 0x0024_6420;
const SHOW_END_DEFAULT_ATTENUATION: u32 = 0x1f4;
const SHOW_END_MAP_STRIDE: u32 = 0xc;
const TRICK_SOUND_INIT_FLAG_RVA: u32 = 0x0024_ec44;
const TRICK_SOUND_SOUND_MAP_RVA: u32 = 0x0024_eb78;
const TRICK_SOUND_ATTEN_MAPS_RVA: u32 = 0x0024_eb88;
const TRICK_SOUND_NAME_MAPS_RVA: u32 = 0x0024_ebb0;
const ZTSHOWMGR_MIN_APPLAUSE_RATING_OFFSET: u32 = 0x14;
const BFENTITY_POS_OFFSET: u32 = 0xb4;

/// Offsets within `BFEntity`, `BFEntityType`, `ZTBuilding`, `BFTile`, `BFWorldMgr`, and `ZTHabitatMgr`.
const BFWORLDMGR_ENTITY_ARRAY_OFFSET: u32 = 0x80;
const BFENTITY_TYPE_OFFSET: u32 = 0x128;
const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const BFENTITYTYPE_VTABLE_GET_CONFIG_FILE: u32 = 0x30;
const BFTILE_POS_X_OFFSET: u32 = 0x34;
const BFTILE_POS_Y_OFFSET: u32 = 0x38;
const ZTBUILDING_GUEST_COUNT_OFFSET: u32 = crate::ztbuilding::building_offsets::OCCUPANCY;
const ZTBUILDING_SHOW_STARTING_OFFSET: u32 = crate::ztbuilding::building_offsets::TYPE_STATE;
const ZTBUILDING_COST_OFFSET: u32 = crate::ztbuilding::building_offsets::PRICE;
const ZTBUILDING_SHOW_ID_OFFSET: u32 = 0x1c4;
const ZTBUILDINGTYPE_MIN_COST_OFFSET: u32 = 0x17c;
const ZTBUILDINGTYPE_MAX_COST_OFFSET: u32 = 0x184;
const ZTGAMEMGR_MAX_COST_OFFSET: u32 = 0x1178;
const ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET: u32 = 0x1c;
const ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET: u32 = 0x20;

/// Calls `BFEntityType` vtable `+0x1c`: `isCastClass(tag_str) -> bool`.
unsafe fn vtable_entity_type_is_cast_class(type_ptr: u32, tag_ptr: u32) -> bool {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_IS_CAST_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(func) };
    unsafe { f(type_ptr as *const u32, tag_ptr as *const u32) != 0 }
}

/// Calls `BFEntityType` vtable `+0x30`: `getConfigFile() -> BFConfigFile*`.
unsafe fn vtable_entity_type_get_config_file(type_ptr: u32) -> u32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_CONFIG_FILE);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u32>(func) };
    unsafe { f(type_ptr as *const u32) }
}

/// Allocates an empty, self-linked 12-byte `std::list<u32>` sentinel from `PoolAlloc`.
unsafe fn allocate_list_sentinel() -> u32 {
    let sentinel = unsafe { POOLALLOC_ALLOCATE.original()(0xc) } as u32;
    save_to_memory(sentinel, sentinel);
    save_to_memory(sentinel + 4, sentinel);
    sentinel
}

/// Frees all nodes and the sentinel of a `std::list<u32>` back to vanilla's 12-byte freelist.
fn free_list_with_sentinel(sentinel: u32) {
    if sentinel != 0 {
        vanilla_list::clear(sentinel);
        vanilla_list::free_node(sentinel);
    }
}

/// Pure helper for `getNeedIndex`: scans a slice of need names and returns the matching index, or
/// `-1` if empty, or `(len - 1) as i8` if non-empty and not found (exact vanilla `.asm` quirk).
fn find_need_index_in_slice(needs: &[&[u8]], target: &[u8]) -> i8 {
    let mut idx: i8 = -1;
    for &need in needs {
        idx = idx.wrapping_add(1);
        if need == target {
            return idx;
        }
    }
    idx
}

/// Ports `ZTWorldMgr::getNeedIndex` (`0x0043aa46`).
pub fn get_need_index(need_str_ptr: u32) -> i8 {
    let target = object_bytes(need_str_ptr);
    need_names::find_index(&target)
}

/// Ports `ZTWorldMgr::getNeedFromIndex` (`0x0042aeaf`).
pub unsafe fn get_need_from_index(out_str_ptr: *const u32, index: u8) -> *const u32 {
    let bytes = need_names::get_from_index(index);
    let words = VanillaString::from_bytes(&bytes).release();
    let dst = out_str_ptr as u32;
    save_to_memory(dst, words[0]);
    save_to_memory(dst + 4, words[1]);
    save_to_memory(dst + 8, words[2]);
    out_str_ptr
}

/// Ports `ZTWorldMgr::satisfies` (`0x0041239d`).
pub unsafe fn satisfies(building_ptr: u32, need_str_ptr: u32, check_config: bool) -> u32 {
    if building_ptr == 0 {
        return 0;
    }
    let entity_type_ptr: u32 = get_from_memory(building_ptr + BFENTITY_TYPE_OFFSET);
    if entity_type_ptr == 0 {
        return 0;
    }

    let need_bytes = object_bytes(need_str_ptr);
    if !check_config {
        return u32::from(building_map::contains(&need_bytes, building_ptr));
    }

    u32::from(unsafe { type_satisfies(entity_type_ptr, &need_bytes) })
}

/// Whether the type's config lists `need` under `Satisfies`, as [`satisfies`] with `check_config` asks.
///
/// # Safety
/// `entity_type_ptr` is a loaded entity type.
pub(crate) unsafe fn type_satisfies(entity_type_ptr: u32, need_bytes: &[u8]) -> bool {
    let cfg_ptr = unsafe { vtable_entity_type_get_config_file(entity_type_ptr) };
    if cfg_ptr == 0 {
        return false;
    }

    let mut keys_vec = [0u32; 3];
    crate::bfconfigfile::get_keys(cfg_ptr, keys_vec.as_mut_ptr() as u32, c"Satisfies".as_ptr() as u32);

    let mut matched = false;
    let mut cur = keys_vec[0];
    let end = keys_vec[1];
    while cur != end {
        let key_cstr: u32 = get_from_memory(cur);
        if c_string_bytes(key_cstr) == need_bytes {
            matched = true;
            break;
        }
        cur = cur.wrapping_add(4);
    }

    if keys_vec[0] != 0 {
        let cap_bytes = ((keys_vec[2].wrapping_sub(keys_vec[0])) >> 2) << 2;
        unsafe { POOLALLOC_DEALLOCATE.original()(keys_vec[0] as *const u32, cap_bytes) };
    }

    matched
}

/// Pure helper for `initBuildingMap`: returns the deduplicated, byte-wise lexicographically sorted
/// key order produced when inserting `satisfiers` into `std::map<std::string, std::list<u32>>`.
#[cfg(test)]
fn init_building_map_key_order<'a>(satisfiers: &[&'a [u8]]) -> Vec<&'a [u8]> {
    let mut map = std::collections::BTreeMap::new();
    for &need in satisfiers {
        map.insert(need, ());
    }
    map.into_keys().collect()
}

/// Ports `ZTWorldMgr::initBuildingMap` (`0x004c75ae`).
pub unsafe fn init_building_map() -> u32 {
    let needs = need_names::all();
    building_map::init_from_needs(&needs);
    1
}

/// Ports `ZTWorldMgr::addToBuildingList` (`0x004516a9`).
pub unsafe fn add_to_building_list(need_str_ptr: u32, building_ptr: u32) -> u32 {
    let need_bytes = object_bytes(need_str_ptr);
    building_map::push(&need_bytes, building_ptr);
    unsafe { ZOOSTATUS_FORCE_UPDATE.hooked()() };
    if need_bytes.as_slice() == building_map::GRANDSTAND_KEY {
        unsafe { UPDATE_SHOW_ASSOCIATIONS.hooked()() };
    }
    1
}

/// Ports `ZTWorldMgr::addToAllBuildingLists` (`0x00451650`).
pub unsafe fn add_to_all_building_lists(this: *const u32, building_ptr: *const u32) -> u32 {
    let mut ok: u8 = 1;
    if !building_ptr.is_null() {
        for need in need_names::all() {
            let need_str = VanillaString::from_bytes(&need);
            let sat = unsafe { SATISFIES.hooked()(building_ptr as i32, need_str.as_ptr() as *const i8, ptr::without_provenance::<u32>(1)) };
            if low_byte_bool(sat) {
                let added = unsafe { ADD_TO_BUILDING_LIST.hooked()(this, need_str.as_ptr() as *const i8, building_ptr as u32) };
                ok &= (added & 0xff) as u8;
            }
        }
    }
    ok as u32
}

/// Ports `ZTWorldMgr::removeFromBuildingList` (`0x00500339`).
pub unsafe fn remove_from_building_list(need_str_ptr: u32, building_ptr: u32) -> u32 {
    let need_bytes = object_bytes(need_str_ptr);
    building_map::remove_all(&need_bytes, building_ptr);
    unsafe { ZOOSTATUS_FORCE_UPDATE.hooked()() };
    1
}

/// Ports `ZTWorldMgr::removeFromAllBuildingLists` (`0x005002ac`).
pub unsafe fn remove_from_all_building_lists(building_ptr: *const i32) -> u32 {
    let mut ok: u8 = 1;
    if !building_ptr.is_null() {
        for need in need_names::all() {
            let need_str = VanillaString::from_bytes(&need);
            let sat = unsafe { SATISFIES.hooked()(building_ptr as i32, need_str.as_ptr() as *const i8, ptr::null()) };
            if low_byte_bool(sat) {
                let removed = unsafe { REMOVE_FROM_BUILDING_LIST.hooked()(need_str.as_ptr() as *const u8, building_ptr) };
                ok &= (removed & 0xff) as u8;
            }
        }
    }
    ok as u32
}

/// Ports `ZTWorldMgr::removeFromMemberLists` (`0x0046b5bf`).
pub unsafe fn remove_from_member_lists(this: *const u32, member_ptr: i32) {
    let mut sentinel = unsafe { allocate_list_sentinel() };
    {
        let key = VanillaString::new("building");
        unsafe { GET_BUILDING_LIST.hooked()(this, key.as_ptr() as *const i32, &mut sentinel as *mut u32 as *const i32) };
    }
    for list_node in vanilla_list::nodes(sentinel) {
        let building_ptr = vanilla_list::value(list_node);
        unsafe { REMOVE_MEMBER.hooked()(building_ptr as *const u32, member_ptr) };
    }
    free_list_with_sentinel(sentinel);
}

/// Ports `ZTWorldMgr::getBuildingList` (`0x00413db8`).
pub fn get_building_list(need_str_ptr: u32, out_list_ptr: u32) {
    let need_bytes = object_bytes(need_str_ptr);
    building_map::assign_to_vanilla_list(&need_bytes, out_list_ptr);
}

/// Ports `ZTWorldMgr::getAttractions` (`0x00427f43`).
pub unsafe fn get_attractions(this: *const u32, out_list_ptr: *const i32) {
    let key = VanillaString::new("fun");
    unsafe { GET_BUILDING_LIST.hooked()(this, key.as_ptr() as *const i32, out_list_ptr) };
}

/// Ports `ZTWorldMgr::getNumSites` (`0x004281fd`).
pub unsafe fn get_num_sites() -> i32 {
    let base = zoo_base();
    let hab_mgr: u32 = get_from_memory(base + GLOBAL_ZTHABITATMGR_RVA);
    let world_mgr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);

    let mut count: i32 = 0;
    if hab_mgr != 0 {
        let mut cur: u32 = get_from_memory(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET);
        loop {
            let end: u32 = get_from_memory(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET);
            if cur == end {
                break;
            }
            let hab_ptr: u32 = get_from_memory(cur);
            if unsafe { GET_NUM_ANIMALS_0.hooked()(hab_ptr as *const u32, false) } != 0 {
                count = count.wrapping_add(1);
            }
            cur = cur.wrapping_add(4);
        }
    }

    let mut sentinel = unsafe { allocate_list_sentinel() };
    unsafe { GET_ATTRACTIONS.hooked()(world_mgr as *const u32, &mut sentinel as *mut u32 as *const i32) };
    let attractions = vanilla_list::NodeList::words(sentinel).len() as i32;
    free_list_with_sentinel(sentinel);

    count.wrapping_add(attractions)
}

/// Ports `ZTWorldMgr::getStaffList` (`0x0044642f`): returns `&this->base.entity_array_start` (`this + 0x80`).
pub fn get_staff_list(this: *const u32) -> i32 {
    (this as u32).wrapping_add(BFWORLDMGR_ENTITY_ARRAY_OFFSET) as i32
}

/// Ports `ZTWorldMgr::addToGawkSceneryList` (`0x00451785`).
pub unsafe fn add_to_gawk_scenery_list(entity_ptr: i32) -> bool {
    if entity_ptr != 0 {
        let tile = unsafe { GET_TILE.hooked()(entity_ptr as *const u32) };
        if crate::bftile::is_in_zoo(tile as u32, true) {
            gawk_scenery::push(entity_ptr as u32);
        }
    }
    true
}

/// Ports `ZTWorldMgr::getGawkScenery` (`0x00427fd9`).
pub fn get_gawk_scenery(out_list_ptr: u32) {
    gawk_scenery::assign_to_vanilla_list(out_list_ptr);
}

/// Ports `ZTWorldMgr::removeFromGawkSceneryList` (`0x0050059c`).
pub fn remove_from_gawk_scenery_list(entity_ptr: *const i32) -> u32 {
    if !entity_ptr.is_null() {
        gawk_scenery::remove_all(entity_ptr as u32);
    }
    1
}

/// Ports `ZTWorldMgr::addToObjectList` (`0x004fdf04`).
pub fn add_to_object_list(list_name_ptr: u32, value: u32) {
    let key_bytes = object_bytes(list_name_ptr);
    object_lists::add(&key_bytes, value);
}

/// Ports `ZTWorldMgr::removeFromObjectList` (`0x004fe8f7`).
pub fn remove_from_object_list(list_name_ptr: u32, target: i32) {
    let key_bytes = object_bytes(list_name_ptr);
    object_lists::remove(&key_bytes, target as u32);
}

/// Ports `ZTWorldMgr::getObjectListObjects` (`0x004a25b5`).
///
/// Compatibility shim returning a pointer to a vanilla-shaped `std::vector<u32>` rebuilt from
/// [`object_lists`] on each call, or `0` if no list with that name exists. Both known callers
/// (`ZTMaint::isMatchingEntityInWorld` and `ZTMaint::findClosestEntity`) now read the Rust store
/// directly; this shim remains for any unforeseen caller and `.vanilla()` tests. A shipped build
/// logs a warning on every call, since reaching it means a vanilla caller was missed.
pub fn get_object_list_objects(list_name_ptr: u32) -> u32 {
    #[cfg(not(feature = "reimplementation-tests"))]
    tracing::warn!("ZTWorldMgr::getObjectListObjects called from an unported vanilla caller; returning a transient vector");
    let key_bytes = object_bytes(list_name_ptr);
    object_lists::get_vanilla_vector_ptr(&key_bytes)
}

/// Pure helper for `ZTBuilding::setCost` (`0x00474ef2`): applies the four sequential float clamps
/// (zero floor, `GLOBAL_ZTGameMgr +0x1178` global max, building type min `+0x17c`, and building
/// type max `+0x184`) in vanilla's exact order.
fn clamp_building_cost(price: f32, global_max: f32, type_min: f32, type_max: f32) -> f32 {
    let mut cost = price;
    if cost < 0.0 {
        cost = 0.0;
    }
    if global_max < cost {
        cost = global_max;
    }
    if cost < type_min {
        cost = type_min;
    }
    if type_max < cost {
        cost = type_max;
    }
    cost
}

/// Plain private port of `ZTBuilding::setCost` (`0x00474ef2`, renamed from `FUN_00474ef2` in
/// Ghidra; not yet in `generated.rs`).
///
/// Stores `price` at `ZTBuilding +0x1ac` after clamping it against `0.0`,
/// `GLOBAL_ZTGameMgr +0x1178`, `ZTBuildingType +0x17c` (min), and `ZTBuildingType +0x184` (max).
fn ztbuilding_set_cost(building_ptr: u32, price: f32) {
    let game_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTGAMEMGR_RVA);
    let global_max: f32 = get_from_memory(game_mgr + ZTGAMEMGR_MAX_COST_OFFSET);
    let building_type: u32 = get_from_memory(building_ptr + BFENTITY_TYPE_OFFSET);
    let type_min: f32 = get_from_memory(building_type + ZTBUILDINGTYPE_MIN_COST_OFFSET);
    let type_max: f32 = get_from_memory(building_type + ZTBUILDINGTYPE_MAX_COST_OFFSET);
    let clamped = clamp_building_cost(price, global_max, type_min, type_max);
    save_to_memory(building_ptr + ZTBUILDING_COST_OFFSET, clamped);
}

/// Ports `ZTWorldMgr::setGrandstandPrice` (`0x004742ed`).
pub unsafe fn set_grandstand_price(show_id: i16, price: f32) {
    let hab_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    for building_ptr in building_map::get_list(building_map::GRANDSTAND_KEY) {
        let b_show_id =
            (unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, building_ptr as *const u32) } & 0xffff) as i16;
        if b_show_id == show_id {
            ztbuilding_set_cost(building_ptr, price);
        }
    }
}

/// Ports `ZTWorldMgr::updateShowAssociations` (`0x005b3068`).
pub unsafe fn update_show_associations() {
    let hab_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    for building_ptr in building_map::get_list(building_map::GRANDSTAND_KEY) {
        let show_id = (unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, building_ptr as *const u32) } & 0xffff) as u16;
        if show_id != 0 {
            save_to_memory(building_ptr + ZTBUILDING_SHOW_ID_OFFSET, show_id);
        }
    }
}

/// Ports `ZTWorldMgr::getGrandstandsUpkeep` (`0x0059e8f0`).
pub unsafe fn get_grandstands_upkeep(show_id: i16) -> f32 {
    let hab_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    let mut total = 0.0f32;
    for building_ptr in building_map::get_list(building_map::GRANDSTAND_KEY) {
        let b_show_id =
            (unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, building_ptr as *const u32) } & 0xffff) as i16;
        if b_show_id == show_id {
            total += unsafe { GET_UPKEEP.hooked()(building_ptr as *const u32) };
        }
    }
    total
}

/// Ports `ZTWorldMgr::findNearestUnseenStartingShow` (`0x00440f0c`).
pub unsafe fn find_nearest_unseen_starting_show(entity_ptr: *const c_void) -> u32 {
    let base = zoo_base();
    let entity = entity_ptr as u32;
    let guest = if entity != 0 {
        let type_ptr: u32 = get_from_memory(entity + BFENTITY_TYPE_OFFSET);
        if type_ptr != 0 && unsafe { vtable_entity_type_is_cast_class(type_ptr, base + CAST_ZTGUEST_RVA) } {
            entity
        } else {
            0
        }
    } else {
        0
    };

    let init_addr = base + MAX_DIST_TO_GO_TO_SHOW_INIT_RVA;
    let max_dist_addr = base + MAX_DIST_TO_GO_TO_SHOW_RVA;
    if get_from_memory::<u8>(init_addr) == 0 {
        save_to_memory(init_addr, 1u8);
        let default_val: i32 = get_from_memory(max_dist_addr);
        let section = VanillaString::new("AI");
        let key = VanillaString::new("maxDistToGoToShow");
        let val = crate::bfinifile::read(section.as_ptr() as u32, key.as_ptr() as u32, default_val);
        save_to_memory(max_dist_addr, val);
    }

    let entity_tile = unsafe { GET_TILE.hooked()(entity as *const u32) } as u32;
    let mut best_building: u32 = 0;
    let mut best_dist: i32 = i32::MAX;

    for building_ptr in building_map::get_list(building_map::GRANDSTAND_KEY) {
        if get_from_memory::<i32>(building_ptr + ZTBUILDING_SHOW_STARTING_OFFSET) > 0 {
            let b_tile = unsafe { GET_TILE.hooked()(building_ptr as *const u32) } as u32;
            let base_dist = if entity_tile == 0 || b_tile == 0 {
                i32::MAX
            } else {
                let dx = get_from_memory::<i32>(b_tile + BFTILE_POS_X_OFFSET)
                    .wrapping_sub(get_from_memory::<i32>(entity_tile + BFTILE_POS_X_OFFSET))
                    .wrapping_abs();
                let dy = get_from_memory::<i32>(b_tile + BFTILE_POS_Y_OFFSET)
                    .wrapping_sub(get_from_memory::<i32>(entity_tile + BFTILE_POS_Y_OFFSET))
                    .wrapping_abs();
                dx.wrapping_add(dy)
            };
            let jitter = (lcg_next() % 15) as i32;
            let dist = base_dist.wrapping_add(jitter);
            if dist < best_dist && guest != 0 && !unsafe { SEEN_SHOW.hooked()(guest as *const u32, building_ptr as i32) } {
                best_dist = dist;
                best_building = building_ptr;
            }
        }
    }

    let max_dist: i32 = get_from_memory(max_dist_addr);
    if best_dist <= max_dist {
        best_building
    } else {
        0
    }
}

/// Ports `ZTWorldMgr::playShowSound` (`0x005a28fb`).
pub unsafe fn play_show_sound(show_id: u32, param_2: u16, sound_type_raw: *const i32) {
    let sound_type = (sound_type_raw as usize) as u16;
    if !matches!(sound_type, 0x272a | 0x272c | 0x272d | 0x2735 | 0x2736) {
        return;
    }

    let hab_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    let mut matching: Vec<u32> = Vec::new();
    for building_ptr in building_map::get_list(building_map::GRANDSTAND_KEY) {
        let b_show_id =
            unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, building_ptr as *const u32) } & 0xffff;
        if b_show_id == show_id {
            matching.push(building_ptr);
        }
    }

    if matching.is_empty() {
        return;
    }

    let mut total_guests: i32 = 0;
    for &b in &matching {
        total_guests = total_guests.wrapping_add(get_from_memory::<i32>(b + ZTBUILDING_GUEST_COUNT_OFFSET));
    }

    let idx = (lcg_next() as usize) % matching.len();
    let chosen = matching[idx];
    if matches!(sound_type, 0x272a | 0x272c | 0x272d) {
        unsafe { play_trick_sound(chosen, sound_type, total_guests) };
    } else {
        unsafe { play_show_end_sound(chosen, sound_type, total_guests, param_2 as u32) };
    }
}

/// Ports `playTrickSound` (`0x005a7601`).
///
/// Lazily populates the three guest-count tiers of `map<u16, std::string>` (`0x64ebb0`) and
/// `map<u16, u32>` (`0x64eb88`) for keys `0x272a` (boo), `0x272c` (applause, tiered by guest
/// count), and `0x272d` (ovation), then loads and plays the cached `SNDSound` (`0x64eb78`) at
/// `building + 0xb4`.
pub unsafe fn play_trick_sound(building: u32, sound_type: u16, total_guests: i32) {
    let base = zoo_base();
    if get_from_memory::<u8>(base + TRICK_SOUND_INIT_FLAG_RVA) == 0 {
        save_to_memory(base + TRICK_SOUND_INIT_FLAG_RVA, 1u8);
        let name_maps = base + TRICK_SOUND_NAME_MAPS_RVA;
        let atten_maps = base + TRICK_SOUND_ATTEN_MAPS_RVA;
        set_show_end_entry(name_maps, atten_maps, 0x272a, b"sounds/boo.wav");
        set_show_end_entry(name_maps, atten_maps, 0x272c, b"sounds/applsvs.wav");
        set_show_end_entry(name_maps + SHOW_END_MAP_STRIDE, atten_maps + SHOW_END_MAP_STRIDE, 0x272c, b"sounds/applssm.wav");
        set_show_end_entry(name_maps + 2 * SHOW_END_MAP_STRIDE, atten_maps + 2 * SHOW_END_MAP_STRIDE, 0x272c, b"sounds/applsmd.wav");
        set_show_end_entry(name_maps, atten_maps, 0x272d, b"sounds/ovat.wav");
    }

    if total_guests == 0 {
        return;
    }

    let tier: u32 = if sound_type == 0x272c {
        if total_guests >= 50 {
            2
        } else if total_guests >= 30 {
            1
        } else {
            0
        }
    } else {
        0
    };

    let name_node = rb_u16_map_find_or_insert_string(base + TRICK_SOUND_NAME_MAPS_RVA + tier * SHOW_END_MAP_STRIDE, sound_type);
    let atten_node = rb_u16_map_find_or_insert_u32(base + TRICK_SOUND_ATTEN_MAPS_RVA + tier * SHOW_END_MAP_STRIDE, sound_type);
    let attenuation: i32 = get_from_memory::<u32>(atten_node + 0x14) as i32;
    let snd_mgr: u32 = get_from_memory(base + GLOBAL_DX8SNDMGR_RVA);

    let sound_map = base + TRICK_SOUND_SOUND_MAP_RVA;
    let sound_node = rb_u16_map_find_or_insert_u32(sound_map, sound_type);
    if get_from_memory::<u32>(sound_node + 0x14) == 0 {
        let sound_ptr = unsafe { OPERATOR_NEW.original()(8) } as u32;
        if sound_ptr != 0 {
            sndsound::construct(sound_ptr);
        }
        save_to_memory(sound_node + 0x14, sound_ptr);
    }

    let sound_ptr: u32 = get_from_memory(sound_node + 0x14);
    if sound_ptr != 0 {
        let name_cstr = get_from_memory::<u32>(name_node + 0x14) as *const i8;
        Sound(sound_ptr).attempt(snd_mgr, name_cstr);
    }

    let sound_ptr: u32 = get_from_memory(sound_node + 0x14);
    if sound_ptr != 0 && Sound(sound_ptr).valid() {
        Sound(sound_ptr).set_base_attenuation(attenuation);
        Sound(sound_ptr).play(building.wrapping_add(BFENTITY_POS_OFFSET));
    }
}

fn set_show_end_entry(name_map: u32, atten_map: u32, key: u16, sound_path: &[u8]) {
    let name_node = rb_u16_map_find_or_insert_string(name_map, key);
    let first = sound_path.as_ptr() as u32;
    let last = first.wrapping_add(sound_path.len() as u32);
    assign_range(name_node + 0x14, first, last);
    let atten_node = rb_u16_map_find_or_insert_u32(atten_map, key);
    save_to_memory(atten_node + 0x14, SHOW_END_DEFAULT_ATTENUATION);
}

/// Ports `playShowEndSound` (`0x0047b0d4`).
///
/// Lazily populates the three guest-count tiers of `map<u16, std::string>` (`0x6463f8`) and
/// `map<u16, u32>` (`0x6463d0`) for keys `0x2735` (applause) and `0x2736` (boo), then loads and
/// plays the cached `SNDSound` (`0x646420`) at `building + 0xb4`.
pub unsafe fn play_show_end_sound(building: u32, mut sound_type: u16, total_guests: i32, show_rating: u32) {
    let base = zoo_base();
    if get_from_memory::<u8>(base + SHOW_END_INIT_FLAG_RVA) == 0 {
        save_to_memory(base + SHOW_END_INIT_FLAG_RVA, 1u8);
        let name_maps = base + SHOW_END_NAME_MAPS_RVA;
        let atten_maps = base + SHOW_END_ATTEN_MAPS_RVA;
        set_show_end_entry(name_maps, atten_maps, 0x2735, b"sounds/clap.wav");
        set_show_end_entry(name_maps + SHOW_END_MAP_STRIDE, atten_maps + SHOW_END_MAP_STRIDE, 0x2735, b"sounds/applsmd.wav");
        set_show_end_entry(name_maps + 2 * SHOW_END_MAP_STRIDE, atten_maps + 2 * SHOW_END_MAP_STRIDE, 0x2735, b"sounds/ovat.wav");
        set_show_end_entry(name_maps, atten_maps, 0x2736, b"sounds/boo.wav");
        set_show_end_entry(name_maps + SHOW_END_MAP_STRIDE, atten_maps + SHOW_END_MAP_STRIDE, 0x2736, b"sounds/boo.wav");
        set_show_end_entry(name_maps + 2 * SHOW_END_MAP_STRIDE, atten_maps + 2 * SHOW_END_MAP_STRIDE, 0x2736, b"sounds/boo.wav");
    }

    if total_guests == 0 {
        return;
    }

    let show_mgr: u32 = get_from_memory(base + GLOBAL_ZTSHOWMGR_RVA);
    if (show_rating & 0xffff) <= get_from_memory::<u32>(show_mgr + ZTSHOWMGR_MIN_APPLAUSE_RATING_OFFSET) {
        sound_type = 0x2736;
    }

    let tier: u32 = if total_guests >= 50 {
        2
    } else if total_guests >= 30 {
        1
    } else {
        0
    };

    let name_node = rb_u16_map_find_or_insert_string(base + SHOW_END_NAME_MAPS_RVA + tier * SHOW_END_MAP_STRIDE, sound_type);
    let atten_node = rb_u16_map_find_or_insert_u32(base + SHOW_END_ATTEN_MAPS_RVA + tier * SHOW_END_MAP_STRIDE, sound_type);
    let attenuation: i32 = get_from_memory::<u32>(atten_node + 0x14) as i32;
    let snd_mgr: u32 = get_from_memory(base + GLOBAL_DX8SNDMGR_RVA);

    let sound_map = base + SHOW_END_SOUND_MAP_RVA;
    let sound_node = rb_u16_map_find_or_insert_u32(sound_map, sound_type);
    if get_from_memory::<u32>(sound_node + 0x14) == 0 {
        let sound_ptr = unsafe { OPERATOR_NEW.original()(8) } as u32;
        if sound_ptr != 0 {
            sndsound::construct(sound_ptr);
        }
        save_to_memory(sound_node + 0x14, sound_ptr);
    }

    let sound_ptr: u32 = get_from_memory(sound_node + 0x14);
    if sound_ptr != 0 {
        let name_cstr = get_from_memory::<u32>(name_node + 0x14) as *const i8;
        Sound(sound_ptr).attempt(snd_mgr, name_cstr);
    }

    let sound_ptr: u32 = get_from_memory(sound_node + 0x14);
    if sound_ptr != 0 && Sound(sound_ptr).valid() {
        Sound(sound_ptr).set_base_attenuation(attenuation);
        Sound(sound_ptr).play(building.wrapping_add(BFENTITY_POS_OFFSET));
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod test_intercept {
    use std::sync::Mutex;

    pub(crate) static GET_NEED_INDEX: Mutex<Option<unsafe extern "cdecl" fn(*const i8) -> i8>> = Mutex::new(None);
    pub(crate) static SATISFIES: Mutex<Option<unsafe extern "cdecl" fn(i32, *const i8, *const u32) -> u32>> = Mutex::new(None);
    pub(crate) static GET_NUM_SITES: Mutex<Option<unsafe extern "stdcall" fn() -> i32>> = Mutex::new(None);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_NEED_INDEX)]
    unsafe extern "cdecl" fn detour_get_need_index(need_str: *const i8) -> i8 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(f) = *test_intercept::GET_NEED_INDEX.lock().unwrap() {
            return unsafe { f(need_str) };
        }
        get_need_index(need_str as u32)
    }

    #[detour(GET_NEED_FROM_INDEX)]
    unsafe extern "cdecl" fn detour_get_need_from_index(out_str: *const u32, index: u8) -> *const u32 {
        unsafe { get_need_from_index(out_str, index) }
    }

    #[detour(SATISFIES)]
    unsafe extern "cdecl" fn detour_satisfies(building: i32, need_str: *const i8, check_config: *const u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(f) = *test_intercept::SATISFIES.lock().unwrap() {
            return unsafe { f(building, need_str, check_config) };
        }
        unsafe { satisfies(building as u32, need_str as u32, ((check_config as usize) & 0xff) != 0) }
    }

    #[detour(INIT_BUILDING_MAP)]
    unsafe extern "stdcall" fn detour_init_building_map() -> u32 {
        unsafe { init_building_map() }
    }

    #[detour(ADD_TO_BUILDING_LIST)]
    unsafe extern "thiscall" fn detour_add_to_building_list(_this: *const u32, need_str: *const i8, building: u32) -> u32 {
        unsafe { add_to_building_list(need_str as u32, building) }
    }

    #[detour(ADD_TO_ALL_BUILDING_LISTS)]
    unsafe extern "thiscall" fn detour_add_to_all_building_lists(this: *const u32, building: *const u32) -> u32 {
        unsafe { add_to_all_building_lists(this, building) }
    }

    #[detour(REMOVE_FROM_BUILDING_LIST)]
    unsafe extern "stdcall" fn detour_remove_from_building_list(need_str: *const u8, building: *const i32) -> u32 {
        unsafe { remove_from_building_list(need_str as u32, building as u32) }
    }

    #[detour(REMOVE_FROM_ALL_BUILDING_LISTS)]
    unsafe extern "thiscall" fn detour_remove_from_all_building_lists(_this: *const u32, building: *const i32) -> u32 {
        unsafe { remove_from_all_building_lists(building) }
    }

    #[detour(REMOVE_FROM_MEMBER_LISTS)]
    unsafe extern "thiscall" fn detour_remove_from_member_lists(this: *const u32, member: i32) {
        unsafe { remove_from_member_lists(this, member) }
    }

    #[detour(GET_BUILDING_LIST)]
    unsafe extern "thiscall" fn detour_get_building_list(_this: *const u32, need_str: *const i32, out_list: *const i32) {
        get_building_list(need_str as u32, out_list as u32)
    }

    #[detour(GET_ATTRACTIONS)]
    unsafe extern "thiscall" fn detour_get_attractions(this: *const u32, out_list: *const i32) {
        unsafe { get_attractions(this, out_list) }
    }

    #[detour(GET_NUM_SITES)]
    unsafe extern "stdcall" fn detour_get_num_sites() -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(f) = *test_intercept::GET_NUM_SITES.lock().unwrap() {
            return unsafe { f() };
        }
        unsafe { get_num_sites() }
    }

    #[detour(GET_STAFF_LIST)]
    unsafe extern "thiscall" fn detour_get_staff_list(this: *const u32) -> i32 {
        get_staff_list(this)
    }

    #[detour(ADD_TO_GAWK_SCENERY_LIST)]
    unsafe extern "stdcall" fn detour_add_to_gawk_scenery_list(entity: i32) -> bool {
        unsafe { add_to_gawk_scenery_list(entity) }
    }

    #[detour(GET_GAWK_SCENERY)]
    unsafe extern "thiscall" fn detour_get_gawk_scenery(_this: *const u32, out_list: *const i32) {
        get_gawk_scenery(out_list as u32)
    }

    #[detour(REMOVE_FROM_GAWK_SCENERY_LIST)]
    unsafe extern "stdcall" fn detour_remove_from_gawk_scenery_list(entity: *const i32) -> u32 {
        remove_from_gawk_scenery_list(entity)
    }

    #[detour(ADD_TO_OBJECT_LIST)]
    unsafe extern "stdcall" fn detour_add_to_object_list(list_name: *const u8, value: u32) {
        add_to_object_list(list_name as u32, value);
    }

    #[detour(REMOVE_FROM_OBJECT_LIST)]
    unsafe extern "stdcall" fn detour_remove_from_object_list(list_name: *const u8, target: i32) {
        remove_from_object_list(list_name as u32, target);
    }

    #[detour(GET_OBJECT_LIST_OBJECTS)]
    unsafe extern "stdcall" fn detour_get_object_list_objects(list_name: *const u8) -> u32 {
        get_object_list_objects(list_name as u32)
    }

    #[detour(SET_GRANDSTAND_PRICE)]
    unsafe extern "stdcall" fn detour_set_grandstand_price(show_id: i16, price: f32) {
        unsafe { set_grandstand_price(show_id, price) }
    }

    #[detour(UPDATE_SHOW_ASSOCIATIONS)]
    unsafe extern "stdcall" fn detour_update_show_associations() {
        unsafe { update_show_associations() }
    }

    #[detour(GET_GRANDSTANDS_UPKEEP)]
    unsafe extern "thiscall" fn detour_get_grandstands_upkeep(_this: *const u32, show_id: i16) -> f32 {
        unsafe { get_grandstands_upkeep(show_id) }
    }

    #[detour(FIND_NEAREST_UNSEEN_STARTING_SHOW)]
    unsafe extern "stdcall" fn detour_find_nearest_unseen_starting_show(entity: *const c_void) -> u32 {
        unsafe { find_nearest_unseen_starting_show(entity) }
    }

    #[detour(PLAY_SHOW_SOUND)]
    unsafe extern "stdcall" fn detour_play_show_sound(show_id: u32, param_2: u16, sound_type: *const i32) {
        unsafe { play_show_sound(show_id, param_2, sound_type) }
    }

    #[detour(PLAY_SHOW_END_SOUND)]
    unsafe extern "cdecl" fn detour_play_show_end_sound(building: *const u32, sound_type: u16, total_guests: i32, show_rating: u32) {
        unsafe { play_show_end_sound(building as u32, sound_type, total_guests, show_rating) }
    }

    #[detour(PLAY_TRICK_SOUND)]
    unsafe extern "cdecl" fn detour_play_trick_sound(building: *const u32, sound_type: u16, total_guests: i32) {
        unsafe { play_trick_sound(building as u32, sound_type, total_guests) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![
            ("ZTWorldMgr::getNeedIndex", GET_NEED_INDEX_DETOUR.is_enabled()),
            ("ZTWorldMgr::getNeedFromIndex", GET_NEED_FROM_INDEX_DETOUR.is_enabled()),
            ("ZTWorldMgr::satisfies", SATISFIES_DETOUR.is_enabled()),
            ("ZTWorldMgr::initBuildingMap", INIT_BUILDING_MAP_DETOUR.is_enabled()),
            ("ZTWorldMgr::addToBuildingList", ADD_TO_BUILDING_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::addToAllBuildingLists", ADD_TO_ALL_BUILDING_LISTS_DETOUR.is_enabled()),
            ("ZTWorldMgr::removeFromBuildingList", REMOVE_FROM_BUILDING_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::removeFromAllBuildingLists", REMOVE_FROM_ALL_BUILDING_LISTS_DETOUR.is_enabled()),
            ("ZTWorldMgr::removeFromMemberLists", REMOVE_FROM_MEMBER_LISTS_DETOUR.is_enabled()),
            ("ZTWorldMgr::getBuildingList", GET_BUILDING_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::getAttractions", GET_ATTRACTIONS_DETOUR.is_enabled()),
            ("ZTWorldMgr::getNumSites", GET_NUM_SITES_DETOUR.is_enabled()),
            ("ZTWorldMgr::getStaffList", GET_STAFF_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::addToGawkSceneryList", ADD_TO_GAWK_SCENERY_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::getGawkScenery", GET_GAWK_SCENERY_DETOUR.is_enabled()),
            ("ZTWorldMgr::removeFromGawkSceneryList", REMOVE_FROM_GAWK_SCENERY_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::addToObjectList", ADD_TO_OBJECT_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::removeFromObjectList", REMOVE_FROM_OBJECT_LIST_DETOUR.is_enabled()),
            ("ZTWorldMgr::getObjectListObjects", GET_OBJECT_LIST_OBJECTS_DETOUR.is_enabled()),
            ("ZTWorldMgr::setGrandstandPrice", SET_GRANDSTAND_PRICE_DETOUR.is_enabled()),
            ("ZTWorldMgr::updateShowAssociations", UPDATE_SHOW_ASSOCIATIONS_DETOUR.is_enabled()),
            ("ZTWorldMgr::getGrandstandsUpkeep", GET_GRANDSTANDS_UPKEEP_DETOUR.is_enabled()),
            ("ZTWorldMgr::findNearestUnseenStartingShow", FIND_NEAREST_UNSEEN_STARTING_SHOW_DETOUR.is_enabled()),
            ("ZTWorldMgr::playShowSound", PLAY_SHOW_SOUND_DETOUR.is_enabled()),
            ("playShowEndSound", PLAY_SHOW_END_SOUND_DETOUR.is_enabled()),
            ("playTrickSound", PLAY_TRICK_SOUND_DETOUR.is_enabled()),
        ]
    }
}

pub fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialize ZTWorldMgr Stage 3 detours: {}", e);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::detour_status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_need_index_matches_vanilla_found_and_not_found_quirk() {
        assert_eq!(find_need_index_in_slice(&[], b"hunger"), -1);
        let needs: &[&[u8]] = &[b"hunger", b"thirst", b"bathroom", b"fun"];
        assert_eq!(find_need_index_in_slice(needs, b"hunger"), 0);
        assert_eq!(find_need_index_in_slice(needs, b"bathroom"), 2);
        assert_eq!(find_need_index_in_slice(needs, b"fun"), 3);
        // Vanilla quirk: returns last index (len - 1) when non-empty and not found.
        assert_eq!(find_need_index_in_slice(needs, b"missing"), 3);
    }

    #[test]
    fn get_staff_list_returns_entity_array_offset() {
        let fake_this = 0x1000_2000 as *const u32;
        assert_eq!(get_staff_list(fake_this), 0x1000_2080_u32 as i32);
    }

    #[test]
    fn clamp_building_cost_matches_vanilla_bounds() {
        // Within all bounds.
        assert_eq!(clamp_building_cost(15.0, 100.0, 5.0, 50.0), 15.0);
        // Below 0.0 -> clamped to 0.0, then raised to type_min.
        assert_eq!(clamp_building_cost(-10.0, 100.0, 5.0, 50.0), 5.0);
        assert_eq!(clamp_building_cost(-10.0, 100.0, 0.0, 50.0), 0.0);
        // Above global_max -> clamped to global_max (and type_max if lower).
        assert_eq!(clamp_building_cost(200.0, 100.0, 5.0, 150.0), 100.0);
        assert_eq!(clamp_building_cost(200.0, 100.0, 5.0, 50.0), 50.0);
        // Below type_min but non-negative.
        assert_eq!(clamp_building_cost(2.0, 100.0, 5.0, 50.0), 5.0);
        // Global max below type_min: type_min still wins (clamped in vanilla's order), then type_max.
        assert_eq!(clamp_building_cost(20.0, 3.0, 5.0, 50.0), 5.0);
    }

    #[test]
    fn init_building_map_key_order_is_sorted_and_deduplicated() {
        assert!(init_building_map_key_order(&[]).is_empty());

        let satisfiers: &[&[u8]] = &[
            b"thirst",
            b"hunger",
            b"fun",
            b"bathroom",
            b"hunger", // duplicate: initBuildingMap clears existing list rather than inserting twice
            b"grandstand",
            b"fun2",
            b"Fun", // ASCII uppercase sorts before lowercase in std::string::operator<
            b"building",
            b"",
        ];
        assert_eq!(
            init_building_map_key_order(satisfiers),
            vec![
                &b""[..],
                b"Fun",
                b"bathroom",
                b"building",
                b"fun",
                b"fun2",
                b"grandstand",
                b"hunger",
                b"thirst",
            ]
        );
    }
}
