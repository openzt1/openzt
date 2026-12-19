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
    bfconfigfile::GET_KEYS as BFCONFIGFILE_GET_KEYS,
    bfentity::GET_TILE,
    bfinifile::READ as BFINIFILE_READ,
    bftile::IS_IN_ZOO,
    msvc_std_basic_string::BASIC_STRING_0,
    poolalloc::{ALLOCATE as POOLALLOC_ALLOCATE, DEALLOCATE as POOLALLOC_DEALLOCATE},
    standalone::{OPERATOR_DELETE, OPERATOR_NEW, PLAY_SHOW_END_SOUND, PLAY_TRICK_SOUND},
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

use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory};
use crate::vanilla_list;
use crate::vanilla_rbtree;
use crate::vanilla_string::{c_string_bytes, object_bytes, objects_equal, VanillaString};
use crate::vanilla_vector;
use crate::ztworld::mgr::statics::{
    lcg_next, zoo_base, BUILDING_MAP_RVA, GAWK_SCENERY_LIST_RVA, GLOBAL_ZTGAMEMGR_RVA, GLOBAL_ZTHABITATMGR_RVA, GLOBAL_ZTWORLDMGR_RVA,
    GRANDSTAND_KEY_RVA, OBJECT_LISTS_MAP_RVA, SATISFIERS_RVA,
};

/// Module-local static data RVAs in `zoo.exe` (Ghidra VA minus `0x0040_0000`).
const CAST_ZTGUEST_RVA: u32 = 0x0023_8700;
const MAX_DIST_TO_GO_TO_SHOW_RVA: u32 = 0x0023_95ac;
const MAX_DIST_TO_GO_TO_SHOW_INIT_RVA: u32 = 0x0023_95b0;

/// Offsets within `BFEntity`, `BFEntityType`, `ZTBuilding`, `BFTile`, `BFWorldMgr`, and `ZTHabitatMgr`.
const BFWORLDMGR_ENTITY_ARRAY_OFFSET: u32 = 0x80;
const BFENTITY_TYPE_OFFSET: u32 = 0x128;
const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const BFENTITYTYPE_VTABLE_GET_CONFIG_FILE: u32 = 0x30;
const BFTILE_POS_X_OFFSET: u32 = 0x34;
const BFTILE_POS_Y_OFFSET: u32 = 0x38;
const ZTBUILDING_GUEST_COUNT_OFFSET: u32 = 0x18c;
const ZTBUILDING_SHOW_STARTING_OFFSET: u32 = 0x19c;
const ZTBUILDING_COST_OFFSET: u32 = 0x1ac;
const ZTBUILDING_SHOW_ID_OFFSET: u32 = 0x1c4;
const ZTBUILDINGTYPE_MIN_COST_OFFSET: u32 = 0x17c;
const ZTBUILDINGTYPE_MAX_COST_OFFSET: u32 = 0x184;
const ZTGAMEMGR_MAX_COST_OFFSET: u32 = 0x1178;
const ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET: u32 = 0x1c;
const ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET: u32 = 0x20;
const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;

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
    let satisfiers_addr = zoo_base() + SATISFIERS_RVA;
    let start: u32 = get_from_memory(satisfiers_addr);
    let end: u32 = get_from_memory(satisfiers_addr + 4);
    let mut idx: i8 = -1;
    let mut cur = start;
    while cur != end {
        idx = idx.wrapping_add(1);
        if objects_equal(cur, need_str_ptr) {
            return idx;
        }
        cur = cur.wrapping_add(0xc);
    }
    idx
}

/// Ports `ZTWorldMgr::getNeedFromIndex` (`0x0042aeaf`).
pub unsafe fn get_need_from_index(out_str_ptr: *const u32, index: u8) -> *const u32 {
    let satisfiers_addr = zoo_base() + SATISFIERS_RVA;
    let start: u32 = get_from_memory(satisfiers_addr);
    let end: u32 = get_from_memory(satisfiers_addr + 4);
    let count = (end as i32).wrapping_sub(start as i32) / 0xc;

    let bytes = if (index as i32) < count {
        object_bytes(start.wrapping_add((index as u32) * 0xc))
    } else {
        Vec::new()
    };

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
        let map_addr = zoo_base() + BUILDING_MAP_RVA;
        if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &need_bytes) {
            let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            for list_node in vanilla_list::nodes(sentinel) {
                if vanilla_list::value(list_node) == building_ptr {
                    return 1;
                }
            }
        }
        return 0;
    }

    let cfg_ptr = unsafe { vtable_entity_type_get_config_file(entity_type_ptr) };
    if cfg_ptr == 0 {
        return 0;
    }

    let mut keys_vec = [0u32; 3];
    unsafe {
        BFCONFIGFILE_GET_KEYS.hooked()(
            cfg_ptr as *const u32,
            keys_vec.as_mut_ptr(),
            c"Satisfies".as_ptr() as *const u8,
        );
    }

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

    u32::from(matched)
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
    let base = zoo_base();
    let map_addr = base + BUILDING_MAP_RVA;
    let map_size: u32 = get_from_memory(map_addr + 4);
    if map_size != 0 {
        vanilla_rbtree::rb_string_map_clear(map_addr, &|node| {
            let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            free_list_with_sentinel(sentinel);
            unsafe { BASIC_STRING_0.original()((node + 0x10) as *const c_void) };
        });
    }

    let satisfiers_addr = base + SATISFIERS_RVA;
    let start: u32 = get_from_memory(satisfiers_addr);
    let mut cur = start;
    loop {
        let end: u32 = get_from_memory(satisfiers_addr + 4);
        if cur == end {
            break;
        }
        let key_bytes = object_bytes(cur);
        let (node, inserted) =
            vanilla_rbtree::rb_string_map_find_or_insert(map_addr, &key_bytes, &|b| VanillaString::from_bytes(b).release());
        if inserted {
            let sentinel = unsafe { allocate_list_sentinel() };
            save_to_memory(node + STRING_MAP_VALUE_OFFSET, sentinel);
        } else {
            let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            vanilla_list::clear(sentinel);
        }
        cur = cur.wrapping_add(0xc);
    }
    1
}

/// Ports `ZTWorldMgr::addToBuildingList` (`0x004516a9`).
pub unsafe fn add_to_building_list(need_str_ptr: u32, building_ptr: u32) -> u32 {
    let base = zoo_base();
    let map_addr = base + BUILDING_MAP_RVA;
    let need_bytes = object_bytes(need_str_ptr);
    if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &need_bytes) {
        let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        vanilla_list::push_back(sentinel, building_ptr);
    }
    unsafe { ZOOSTATUS_FORCE_UPDATE.hooked()() };
    if objects_equal(need_str_ptr, base + GRANDSTAND_KEY_RVA) {
        unsafe { UPDATE_SHOW_ASSOCIATIONS.hooked()() };
    }
    1
}

/// Ports `ZTWorldMgr::addToAllBuildingLists` (`0x00451650`).
pub unsafe fn add_to_all_building_lists(this: *const u32, building_ptr: *const u32) -> u32 {
    let mut ok: u8 = 1;
    if !building_ptr.is_null() {
        let satisfiers_addr = zoo_base() + SATISFIERS_RVA;
        let mut cur: u32 = get_from_memory(satisfiers_addr);
        loop {
            let end: u32 = get_from_memory(satisfiers_addr + 4);
            if cur == end {
                break;
            }
            let sat = unsafe { SATISFIES.hooked()(building_ptr as i32, cur as *const i8, ptr::without_provenance::<u32>(1)) };
            if low_byte_bool(sat) {
                let added = unsafe { ADD_TO_BUILDING_LIST.hooked()(this, cur as *const i8, building_ptr as u32) };
                ok &= (added & 0xff) as u8;
            }
            cur = cur.wrapping_add(0xc);
        }
    }
    ok as u32
}

/// Ports `ZTWorldMgr::removeFromBuildingList` (`0x00500339`).
pub unsafe fn remove_from_building_list(need_str_ptr: u32, building_ptr: u32) -> u32 {
    let map_addr = zoo_base() + BUILDING_MAP_RVA;
    let need_bytes = object_bytes(need_str_ptr);
    if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &need_bytes) {
        let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        vanilla_list::remove_matching(sentinel, building_ptr);
    }
    unsafe { ZOOSTATUS_FORCE_UPDATE.hooked()() };
    1
}

/// Ports `ZTWorldMgr::removeFromAllBuildingLists` (`0x005002ac`).
pub unsafe fn remove_from_all_building_lists(building_ptr: *const i32) -> u32 {
    let mut ok: u8 = 1;
    if !building_ptr.is_null() {
        let satisfiers_addr = zoo_base() + SATISFIERS_RVA;
        let mut cur: u32 = get_from_memory(satisfiers_addr);
        loop {
            let end: u32 = get_from_memory(satisfiers_addr + 4);
            if cur == end {
                break;
            }
            let sat = unsafe { SATISFIES.hooked()(building_ptr as i32, cur as *const i8, ptr::null()) };
            if low_byte_bool(sat) {
                let removed = unsafe { REMOVE_FROM_BUILDING_LIST.hooked()(cur as *const u8, building_ptr) };
                ok &= (removed & 0xff) as u8;
            }
            cur = cur.wrapping_add(0xc);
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
    let map_addr = zoo_base() + BUILDING_MAP_RVA;
    let need_bytes = object_bytes(need_str_ptr);
    if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &need_bytes) {
        let src_field_addr = node + STRING_MAP_VALUE_OFFSET;
        if out_list_ptr == src_field_addr {
            return;
        }
        let src_sentinel: u32 = get_from_memory(src_field_addr);
        let dst_sentinel: u32 = get_from_memory(out_list_ptr);
        vanilla_list::assign(dst_sentinel, src_sentinel);
    } else if out_list_ptr != 0 {
        let dst_sentinel: u32 = get_from_memory(out_list_ptr);
        if dst_sentinel != 0 {
            vanilla_list::clear(dst_sentinel);
        }
    }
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
        let in_zoo = unsafe { IS_IN_ZOO.hooked()(tile as *const u32, 1) };
        if low_byte_bool(in_zoo) {
            let sentinel: u32 = get_from_memory(zoo_base() + GAWK_SCENERY_LIST_RVA);
            vanilla_list::push_back(sentinel, entity_ptr as u32);
        }
    }
    true
}

/// Ports `ZTWorldMgr::getGawkScenery` (`0x00427fd9`).
pub fn get_gawk_scenery(out_list_ptr: u32) {
    let gawk_list_addr = zoo_base() + GAWK_SCENERY_LIST_RVA;
    if out_list_ptr == gawk_list_addr {
        return;
    }
    let src_sentinel: u32 = get_from_memory(gawk_list_addr);
    let dst_sentinel: u32 = get_from_memory(out_list_ptr);
    vanilla_list::assign(dst_sentinel, src_sentinel);
}

/// Ports `ZTWorldMgr::removeFromGawkSceneryList` (`0x0050059c`).
pub fn remove_from_gawk_scenery_list(entity_ptr: *const i32) -> u32 {
    if !entity_ptr.is_null() {
        let sentinel: u32 = get_from_memory(zoo_base() + GAWK_SCENERY_LIST_RVA);
        vanilla_list::remove_matching(sentinel, entity_ptr as u32);
    }
    1
}

/// Ports `ZTWorldMgr::addToObjectList` (`0x004fdf04`).
pub unsafe fn add_to_object_list(list_name_ptr: u32, value: u32) {
    let map_addr = zoo_base() + OBJECT_LISTS_MAP_RVA;
    let key_bytes = object_bytes(list_name_ptr);
    let (node, inserted) =
        vanilla_rbtree::rb_string_map_find_or_insert(map_addr, &key_bytes, &|b| VanillaString::from_bytes(b).release());
    if inserted {
        let vec_ptr = unsafe { OPERATOR_NEW.original()(0xc) } as u32;
        if vec_ptr != 0 {
            save_to_memory(vec_ptr, 0u32);
            save_to_memory(vec_ptr + 4, 0u32);
            save_to_memory(vec_ptr + 8, 0u32);
        }
        save_to_memory(node + STRING_MAP_VALUE_OFFSET, vec_ptr);
    }

    let vec_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
    if vec_ptr != 0 {
        vanilla_vector::push_word(vec_ptr, value, |old_buf, byte_cap| unsafe {
            if old_buf != 0 {
                POOLALLOC_DEALLOCATE.original()(old_buf as *const u32, byte_cap);
            }
        });
    }
}

/// Ports `ZTWorldMgr::removeFromObjectList` (`0x004fe8f7`).
pub unsafe fn remove_from_object_list(list_name_ptr: u32, target: i32) {
    let map_addr = zoo_base() + OBJECT_LISTS_MAP_RVA;
    let key_bytes = object_bytes(list_name_ptr);
    let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &key_bytes) else {
        return;
    };

    let vec_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
    if vec_ptr == 0 {
        return;
    }

    let start: u32 = get_from_memory(vec_ptr);
    let end: u32 = get_from_memory(vec_ptr + 4);
    let cap_end: u32 = get_from_memory(vec_ptr + 8);
    if start == end {
        return;
    }

    let mut cur = start;
    while cur != end && get_from_memory::<i32>(cur) != target {
        cur = cur.wrapping_add(4);
    }
    if cur == end {
        return;
    }

    let mut shift = cur;
    while shift.wrapping_add(4) != end {
        let next_val: i32 = get_from_memory(shift.wrapping_add(4));
        save_to_memory(shift, next_val);
        shift = shift.wrapping_add(4);
    }

    let new_end = end.wrapping_sub(4);
    save_to_memory(vec_ptr + 4, new_end);

    if new_end == start {
        if start != 0 {
            let cap_bytes = ((cap_end.wrapping_sub(start)) >> 2) << 2;
            unsafe { POOLALLOC_DEALLOCATE.original()(start as *const u32, cap_bytes) };
        }
        unsafe { OPERATOR_DELETE.original()(vec_ptr) };
        vanilla_rbtree::rb_string_map_erase_node(map_addr, node, &|key_str_addr| unsafe {
            BASIC_STRING_0.original()(key_str_addr as *const c_void);
        });
    }
}

/// Ports `ZTWorldMgr::getObjectListObjects` (`0x004a25b5`).
///
/// Looks up `list_name_ptr` in `DAT_0063b0f0` and returns the stored `std::vector<u32>*` pointer,
/// or `0` if no list with that name exists.
pub fn get_object_list_objects(list_name_ptr: u32) -> u32 {
    let map_addr = zoo_base() + OBJECT_LISTS_MAP_RVA;
    let key_bytes = object_bytes(list_name_ptr);
    let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &key_bytes) else {
        return 0;
    };
    get_from_memory(node + STRING_MAP_VALUE_OFFSET)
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
    let base = zoo_base();
    let map_addr = base + BUILDING_MAP_RVA;
    let key_bytes = object_bytes(base + GRANDSTAND_KEY_RVA);
    let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &key_bytes) else {
        return;
    };

    let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
    let hab_mgr: u32 = get_from_memory(base + GLOBAL_ZTHABITATMGR_RVA);
    for list_node in vanilla_list::nodes(sentinel) {
        let building_ptr = vanilla_list::value(list_node);
        let b_show_id =
            (unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, building_ptr as *const u32) } & 0xffff) as i16;
        if b_show_id == show_id {
            ztbuilding_set_cost(building_ptr, price);
        }
    }
}

/// Ports `ZTWorldMgr::updateShowAssociations` (`0x005b3068`).
pub unsafe fn update_show_associations() {
    let base = zoo_base();
    let map_addr = base + BUILDING_MAP_RVA;
    let key_bytes = object_bytes(base + GRANDSTAND_KEY_RVA);
    let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &key_bytes) else {
        return;
    };

    let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
    let hab_mgr: u32 = get_from_memory(base + GLOBAL_ZTHABITATMGR_RVA);
    for list_node in vanilla_list::nodes(sentinel) {
        let building_ptr = vanilla_list::value(list_node);
        let show_id = (unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, building_ptr as *const u32) } & 0xffff) as u16;
        if show_id != 0 {
            save_to_memory(building_ptr + ZTBUILDING_SHOW_ID_OFFSET, show_id);
        }
    }
}

/// Ports `ZTWorldMgr::getGrandstandsUpkeep` (`0x0059e8f0`).
pub unsafe fn get_grandstands_upkeep(show_id: i16) -> f32 {
    let base = zoo_base();
    let map_addr = base + BUILDING_MAP_RVA;
    let key_bytes = object_bytes(base + GRANDSTAND_KEY_RVA);
    let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &key_bytes) else {
        return 0.0;
    };

    let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
    let hab_mgr: u32 = get_from_memory(base + GLOBAL_ZTHABITATMGR_RVA);
    let mut total = 0.0f32;
    for list_node in vanilla_list::nodes(sentinel) {
        let building_ptr = vanilla_list::value(list_node);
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
        let val = unsafe { BFINIFILE_READ.hooked()(section.as_ptr(), key.as_ptr(), default_val as u32) } as i32;
        save_to_memory(max_dist_addr, val);
    }

    let entity_tile = unsafe { GET_TILE.hooked()(entity as *const u32) } as u32;
    let mut best_building: u32 = 0;
    let mut best_dist: i32 = i32::MAX;

    let map_addr = base + BUILDING_MAP_RVA;
    let key_bytes = object_bytes(base + GRANDSTAND_KEY_RVA);
    if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &key_bytes) {
        let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        for list_node in vanilla_list::nodes(sentinel) {
            let building_ptr = vanilla_list::value(list_node);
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

    let base = zoo_base();
    let map_addr = base + BUILDING_MAP_RVA;
    let key_bytes = object_bytes(base + GRANDSTAND_KEY_RVA);
    let mut matching: Vec<u32> = Vec::new();

    if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, &key_bytes) {
        let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        let hab_mgr: u32 = get_from_memory(base + GLOBAL_ZTHABITATMGR_RVA);
        for list_node in vanilla_list::nodes(sentinel) {
            let building_ptr = vanilla_list::value(list_node);
            let b_show_id =
                unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, building_ptr as *const u32) } & 0xffff;
            if b_show_id == show_id {
                matching.push(building_ptr);
            }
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
        unsafe { PLAY_TRICK_SOUND.hooked()(chosen as *const u32, sound_type, total_guests) };
    } else {
        unsafe { PLAY_SHOW_END_SOUND.hooked()(chosen as *const u32, sound_type, total_guests, param_2 as u32) };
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
        unsafe { add_to_object_list(list_name as u32, value) }
    }

    #[detour(REMOVE_FROM_OBJECT_LIST)]
    unsafe extern "stdcall" fn detour_remove_from_object_list(list_name: *const u8, target: i32) {
        unsafe { remove_from_object_list(list_name as u32, target) }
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
