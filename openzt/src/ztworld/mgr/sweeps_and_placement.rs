//! Stage 4 of `BFWorldMgr` + `ZTWorldMgr`: world sweeps and placement / electric-fence queries.
//!
//! Covers all 16 Stage 4 `ZTWorldMgr` methods present in `generated.rs`:
//! - World sweeps (10): `guesticide`, `resetGuestsWithoutRemoving`, `resetScenery`,
//!   `resetAnimalCounts`, `healAllFences`, `rubbleAllCars`, `removeTransients`,
//!   `removeAllWaterEffects`, `removeAllTankOwnedTransients`, `restoreAllTankOwnedTransients`
//! - Placement & electric-fence queries (6): `createScenery`, `boxUpAndFindAPlaceForAnimal`,
//!   `findAPlaceForStaffMember`, `findAdjacentElectricFenceToAnimal`,
//!   `findAdjacentElectricFenceToSubtile`, `checkAdjacentElectricFenceToTileInDirection`
//!
//! Helpers with `generated.rs` entries that are ported as plain functions and not detoured:
//! - `ZTWorldMgr::checkAdjacentElectricFenceToSubtileInDirection` (`0x0042ee42`)
//! - `BFMap::getSubtileQuadrant` (`0x0042ee07`)

use std::ffi::c_void;
use std::ptr;

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfentity::SET_WORLD_POS,
    bfmap::{GET_NEIGHBOR_1, TILE_TO_WORLD, WORLD_TO_TILE},
    bftile::{IS_CLEAR_FOR_WALK, IS_IN_ZOO},
    msvc_std::RAND,
    zoostatus::INCREASE_DONATIONS,
    ztanimal::{BOX, SET_EGG},
    ztbuilding::REMOVE_USER_IF_PRESENT,
    ztfence::{IS_ELECTRIFIED, SET_HEALTHY},
    ztgamemgr::{ADD_CASH, GET_DATE},
    ztscenery::SET_FOOD_UNITS,
    zttankexhibit::{REMOVE_OWNED_TRANSIENTS, RESTORE_OWNED_TRANSIENTS},
    ztunit::SET_IS_REMOVED,
    ztworldmgr::{
        BOX_UP_AND_FIND_APLACE_FOR_ANIMAL, CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION, CREATE_SCENERY,
        FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL, FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE, FIND_APLACE_FOR_STAFF_MEMBER,
        GUESTICIDE, HEAL_ALL_FENCES, REMOVE_ALL_TANK_OWNED_TRANSIENTS, REMOVE_ALL_WATER_EFFECTS, REMOVE_TRANSIENTS,
        RESET_ANIMAL_COUNTS, RESET_GUESTS_WITHOUT_REMOVING, RESET_SCENERY, RESTORE_ALL_TANK_OWNED_TRANSIENTS,
        RUBBLE_ALL_CARS,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;
use windows::Win32::Foundation::FILETIME;

use crate::util::{function_at, get_from_memory, low_byte_bool, ref_from_memory, save_to_memory};
use crate::vanilla_rbtree;
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztguest::ZTGuest;
use crate::ztworld::mgr::statics::{
    lcg_next, zoo_base, COUNTER_MAP_RVA, GLOBAL_ZTGAMEMGR_RVA, GLOBAL_ZTHABITATMGR_RVA, GLOBAL_ZTWORLDMGR_RVA,
};
use crate::ztworld::mgr::ZTWorldMgr;

/// Module-local static data RVAs in `zoo.exe` (Ghidra VA minus `0x0040_0000`).
const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
const CAST_ZTFENCE_RVA: u32 = 0x0023_8660;
const CAST_ZTSCENERYTYPE_RVA: u32 = 0x0023_8670;
const CAST_ZTBUILDING_RVA: u32 = 0x0023_8680;
const CAST_ZTANIMAL_RVA: u32 = 0x0023_8690;
const CAST_ZTUNIT_RVA: u32 = 0x0023_86b0;
const CAST_ZTGUEST_RVA: u32 = 0x0023_8700;

/// Struct offsets in vanilla game types.
const BFMAP_OFFSET_IN_WORLD: u32 = 0x08;
const BFENTITY_TYPE_OFFSET: u32 = 0x128;
const BFENTITY_ROTATION_OFFSET: u32 = 0x12c;
const BFENTITY_VTABLE_SCALAR_DTOR: u32 = 0x18;
const BFENTITY_VTABLE_ADD_TO_MAP: u32 = 0x74;
const BFENTITY_VTABLE_REMOVE_FROM_MAP: u32 = 0x78;
const BFENTITY_VTABLE_VALIDATE_POSITION: u32 = 0x84;
const BFENTITY_VTABLE_SET_IS_REMOVED_WATER: u32 = 0xa8;
const ZTSCENERY_VTABLE_RUBBLE: u32 = 0x124;
const ZTSCENERY_VTABLE_RESET: u32 = 0x134;
const ZTSTAFF_VTABLE_RESET_AFTER_PLACE: u32 = 0x198;
const ZTANIMAL_VTABLE_GET_TILE_HABITAT: u32 = 0x248;
const ZTANIMAL_VTABLE_GET_HABITAT: u32 = 0x24c;
const ZTANIMAL_IS_BOXED_OFFSET: u32 = 0x395;
const ZTANIMAL_EGG_TIMER_OFFSET: u32 = 0x398;
const ZTANIMALTYPE_SHOCK_RANGE_OFFSET: u32 = 0x3ec;
const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const BFENTITYTYPE_VTABLE_GET_NAME_ID: u32 = 0x20;
const BFENTITYTYPE_VTABLE_CREATE: u32 = 0x24;
const BFENTITYTYPE_CODENAME_OFFSET: u32 = 0x98;
const BFWORLDMGR_VTABLE_ADD_ENTITY: u32 = 0x18;
const ZTAIMGR_VTABLE_UPDATE: u32 = 0x08;
const ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET: u32 = 0x1c;
const ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET: u32 = 0x20;
const ZTHABITATMGR_TILE_GRID_OFFSET: u32 = 0x28;
const ZTHABITATMGR_SUPPRESS_FLAG_OFFSET: u32 = 0x6d;
const ZTHABITAT_VTABLE_IS_TANK: u32 = 0x20;
const ZTHABITAT_IS_WORLD_OFFSET: u32 = 0x2c;
const ZTGAMEMGR_ZOOSTATUS_OFFSET: u32 = 0x10;
const BFTILE_SIZE: u32 = 0x8c;
const BFTILE_SUBTILES_OFFSET: u32 = 0x04;
const BFTILE_EDGES_OFFSET: u32 = 0x14;
const BFTILE_POS_X_OFFSET: u32 = 0x34;
const BFTILE_POS_Y_OFFSET: u32 = 0x38;
const BFTILE_POS_Z_OFFSET: u32 = 0x3c;
const BFTILE_FLAG_0X81_OFFSET: u32 = 0x81;
const BFTILE_FLAG_0X83_OFFSET: u32 = 0x83;
const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;

/// Car scenery name IDs rubbled by `ZTWorldMgr::rubbleAllCars`.
const CAR_NAME_IDS: [i32; 6] = [0x17fa, 0x17fb, 0x17fc, 0x17fe, 0x1801, 0x1817];
const CAR_RUBBLE_DONATION: f32 = 5500.0;

/// Calls `BFEntityType` vtable `+0x1c`: `isCastClass(tag_str) -> bool`.
unsafe fn vtable_entity_type_is_cast_class(type_ptr: u32, tag_ptr: u32) -> bool {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_IS_CAST_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(func) };
    unsafe { f(type_ptr as *const u32, tag_ptr as *const u32) != 0 }
}

/// Calls `BFEntityType` vtable `+0x20`: `getNameID() -> i32`.
unsafe fn vtable_entity_type_get_name_id(type_ptr: u32) -> i32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_NAME_ID);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> i32>(func) };
    unsafe { f(type_ptr as *const u32) }
}

/// Calls `BFEntityType` vtable `+0x24`: `create(bool) -> BFEntity*`.
unsafe fn vtable_entity_type_create(type_ptr: u32, flag: bool) -> u32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_CREATE);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, bool) -> u32>(func) };
    unsafe { f(type_ptr as *const u32, flag) }
}

/// Sets `DAT_0063e260[key] = 0`, inserting the key if not already present.
fn zero_counter_map_entry(key: &[u8]) {
    let map_addr = zoo_base() + COUNTER_MAP_RVA;
    let (node, _) = vanilla_rbtree::rb_string_map_find_or_insert(map_addr, key, &|b| VanillaString::from_bytes(b).release());
    save_to_memory(node + STRING_MAP_VALUE_OFFSET, 0i32);
}

/// Removes a single water effect entity, toggling `GLOBAL_ZTHabitatMgr + 0x6d` around the call
/// (matching `ZTWorldMgr::removeWaterEffect` at `0x0041e2b0`).
///
/// Stays inline (not detoured): Ghidra xrefs confirm its only callers are `ZTWorldMgr::getWaterEffect` (`0x004247f9`) and `ZTWorldMgr::removeAllWaterEffects` (`0x00479f0b`), both already ported.
pub(crate) unsafe fn remove_water_effect(entity_ptr: u32) {
    let hab_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    if hab_mgr != 0 {
        save_to_memory(hab_mgr + ZTHABITATMGR_SUPPRESS_FLAG_OFFSET, 1u8);
    }
    let vtable = get_from_memory::<u32>(entity_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITY_VTABLE_SET_IS_REMOVED_WATER);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u8, u8)>(func) };
    unsafe { f(entity_ptr as *const u32, 1, 0) };
    if hab_mgr != 0 {
        save_to_memory(hab_mgr + ZTHABITATMGR_SUPPRESS_FLAG_OFFSET, 0u8);
    }
}

/// Pure helper: returns whether a scenery name ID is one of the 6 car IDs rubbled by `rubbleAllCars`.
fn is_car_name_id(name_id: i32) -> bool {
    CAR_NAME_IDS.contains(&name_id)
}

/// Pure helper: `BFMap::getSubtileQuadrant` (`0x0042ee07`).
///
/// Computes the subtile quadrant (`1` = NE, `3` = SE, `5` = SW, `7` = NW) from world `(x, y)`.
/// Stays inline (not detoured): Ghidra xrefs confirm its only caller is `ZTWorldMgr::checkAdjacentElectricFenceToSubtileInDirection` (`0x0042ee42`), which is only called by the already-ported `ZTWorldMgr::findAdjacentElectricFenceToSubtile`.
fn subtile_quadrant(wx: i32, wy: i32) -> i32 {
    let xm = wx % 64;
    let ym = wy % 64;
    if xm <= 32 {
        if ym <= 32 { 7 } else { 5 }
    } else if ym <= 32 {
        1
    } else {
        3
    }
}

/// Pure helper: whether `ZTWorldMgr::checkAdjacentElectricFenceToSubtileInDirection` (`0x0042ee42`)
/// rejects `(quadrant, direction)` before checking the tile edge.
///
/// Stays inline (not detoured): Ghidra xrefs confirm its only caller is `ZTWorldMgr::findAdjacentElectricFenceToSubtile` (`0x00425e30`), which is already ported.
fn subtile_direction_blocked(quadrant: i32, direction: u32) -> bool {
    match direction {
        0 => quadrant == 3 || quadrant == 5,
        2 => quadrant == 7 || quadrant == 5,
        4 => quadrant == 7 || quadrant == 1,
        6 => quadrant == 1 || quadrant == 3,
        _ => false,
    }
}

// ============================================================================
// World sweeps (10 methods)
// ============================================================================

/// Ports `ZTWorldMgr::guesticide` (`0x004c9d8c`).
pub unsafe fn guesticide(world_ptr: *const u32, exclude_entity: *const i32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr) };
    let base = zoo_base();
    let guest_tag = base + CAST_ZTGUEST_RVA;
    let building_tag = base + CAST_ZTBUILDING_RVA;
    let unit_tag = base + CAST_ZTUNIT_RVA;
    let exclude = exclude_entity as u32;

    let mut cur = world.entity_array_start;
    while cur != world.entity_array_end {
        let entity_ptr: u32 = get_from_memory(cur);
        if entity_ptr != 0 && (exclude == 0 || entity_ptr != exclude) {
            let entity_type: u32 = get_from_memory(entity_ptr + BFENTITY_TYPE_OFFSET);
            if unsafe { vtable_entity_type_is_cast_class(entity_type, guest_tag) } {
                let guest = ZTGuest(entity_ptr);
                if guest.in_building_use_goal() {
                    let bldg_tile = guest.building_tile_ptr();
                    if bldg_tile != 0 {
                        let (ox, oy) = guest.building_offset_xy();
                        if (0..0x40).contains(&ox) && (0..0x40).contains(&oy) {
                            let idx = ((oy / 32) + (ox / 32) * 2) as u32;
                            let bldg_ptr: u32 = get_from_memory(bldg_tile + BFTILE_SUBTILES_OFFSET + idx * 4);
                            if bldg_ptr != 0 {
                                let bldg_type: u32 = get_from_memory(bldg_ptr + BFENTITY_TYPE_OFFSET);
                                if unsafe { vtable_entity_type_is_cast_class(bldg_type, building_tag) } {
                                    let slot_entity: u32 = get_from_memory(cur);
                                    unsafe {
                                        REMOVE_USER_IF_PRESENT.hooked()(bldg_ptr as *const u32, slot_entity as *const i32);
                                    }
                                }
                            }
                        }
                    }
                }
                let entity_type_after: u32 = get_from_memory(entity_ptr + BFENTITY_TYPE_OFFSET);
                if unsafe { vtable_entity_type_is_cast_class(entity_type_after, unit_tag) } {
                    unsafe {
                        SET_IS_REMOVED.hooked()(entity_ptr as *const u32, 1);
                    }
                }
            }
        }
        cur = cur.wrapping_add(4);
    }

    let aimgr: u32 = get_from_memory(base + GLOBAL_ZTAIMGR_RVA);
    let ai_vtable: u32 = get_from_memory(aimgr);
    let ai_update: u32 = get_from_memory(ai_vtable + ZTAIMGR_VTABLE_UPDATE);
    let ai_update_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32)>(ai_update) };
    unsafe { ai_update_fn(aimgr as *const u32, 1000) };

    let guest_tag_bytes = object_bytes(guest_tag);
    zero_counter_map_entry(&guest_tag_bytes);
}

/// Ports `ZTWorldMgr::resetGuestsWithoutRemoving` (`0x004c9eae`).
pub unsafe fn reset_guests_without_removing(world_ptr: u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    let base = zoo_base();
    let game_mgr: u32 = get_from_memory(base + GLOBAL_ZTGAMEMGR_RVA);
    let date = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let date_ptr = unsafe { GET_DATE.hooked()(game_mgr as *const u32, &date as *const FILETIME) };
    let date_val = unsafe { *date_ptr };
    let guest_tag = base + CAST_ZTGUEST_RVA;

    let mut cur = world.entity_array_start;
    while cur != world.entity_array_end {
        let entity_ptr: u32 = get_from_memory(cur);
        if entity_ptr != 0 {
            let entity_type: u32 = get_from_memory(entity_ptr + BFENTITY_TYPE_OFFSET);
            if unsafe { vtable_entity_type_is_cast_class(entity_type, guest_tag) } {
                ZTGuest(entity_ptr).set_date(date_val.dwLowDateTime, date_val.dwHighDateTime);
            }
        }
        cur = cur.wrapping_add(4);
    }
}

/// Ports `ZTWorldMgr::resetScenery` (`0x004c9f8a`).
pub unsafe fn reset_scenery(world_ptr: u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    let scenery_tag = zoo_base() + CAST_ZTSCENERYTYPE_RVA;

    let mut cur = world.entity_array_start;
    while cur != world.entity_array_end {
        let entity_ptr: u32 = get_from_memory(cur);
        if entity_ptr != 0 {
            let entity_type: u32 = get_from_memory(entity_ptr + BFENTITY_TYPE_OFFSET);
            if unsafe { vtable_entity_type_is_cast_class(entity_type, scenery_tag) } {
                let vtable: u32 = get_from_memory(entity_ptr);
                let reset_fn_addr: u32 = get_from_memory(vtable + ZTSCENERY_VTABLE_RESET);
                let reset_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32)>(reset_fn_addr) };
                unsafe { reset_fn(entity_ptr as *const u32) };
            }
        }
        cur = cur.wrapping_add(4);
    }
}

/// Ports `ZTWorldMgr::resetAnimalCounts` (`0x004c9fd4`).
pub unsafe fn reset_animal_counts() {
    let base = zoo_base();
    let world_ptr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    let animal_tag = base + CAST_ZTANIMAL_RVA;

    let mut cur = world.entity_type_array_start;
    while cur != world.entity_type_array_end {
        let type_ptr: u32 = get_from_memory(cur);
        if type_ptr != 0 && unsafe { vtable_entity_type_is_cast_class(type_ptr, animal_tag) } {
            let codename = object_bytes(type_ptr + BFENTITYTYPE_CODENAME_OFFSET);
            zero_counter_map_entry(&codename);
        }
        cur = cur.wrapping_add(4);
    }
}

/// Ports `ZTWorldMgr::healAllFences` (`0x004ca4fa`).
pub unsafe fn heal_all_fences(world_ptr: *const u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr) };
    let fence_tag = zoo_base() + CAST_ZTFENCE_RVA;

    let mut cur = world.entity_array_start;
    while cur != world.entity_array_end {
        let entity_ptr: u32 = get_from_memory(cur);
        if entity_ptr != 0 {
            let entity_type: u32 = get_from_memory(entity_ptr + BFENTITY_TYPE_OFFSET);
            if unsafe { vtable_entity_type_is_cast_class(entity_type, fence_tag) } {
                unsafe {
                    SET_HEALTHY.hooked()(entity_ptr as *const u32);
                }
            }
        }
        cur = cur.wrapping_add(4);
    }
}

/// Ports `ZTWorldMgr::rubbleAllCars` (`0x0060d8e3`).
pub unsafe fn rubble_all_cars(world_ptr: u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    let base = zoo_base();
    let scenery_tag = base + CAST_ZTSCENERYTYPE_RVA;

    // Snapshot the entity array first, matching vanilla's local vector copy, because rubbling
    // mutates the world's entity vector.
    let snapshot: Vec<u32> = world.entity_array().collect();
    if snapshot.is_empty() {
        return;
    }

    let mut rubbled_any = false;
    for entity_ptr in snapshot {
        if entity_ptr != 0 {
            let entity_type: u32 = get_from_memory(entity_ptr + BFENTITY_TYPE_OFFSET);
            if unsafe { vtable_entity_type_is_cast_class(entity_type, scenery_tag) } {
                let name_id = unsafe { vtable_entity_type_get_name_id(entity_type) };
                if is_car_name_id(name_id) {
                    let vtable: u32 = get_from_memory(entity_ptr);
                    let rubble_addr: u32 = get_from_memory(vtable + ZTSCENERY_VTABLE_RUBBLE);
                    let rubble_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32)>(rubble_addr) };
                    unsafe { rubble_fn(entity_ptr as *const u32) };
                    rubbled_any = true;
                }
            }
        }
    }

    if rubbled_any {
        let game_mgr: u32 = get_from_memory(base + GLOBAL_ZTGAMEMGR_RVA);
        unsafe {
            INCREASE_DONATIONS.hooked()((game_mgr + ZTGAMEMGR_ZOOSTATUS_OFFSET) as *const u32, CAR_RUBBLE_DONATION);
            ADD_CASH.hooked()(game_mgr as *const u32, CAR_RUBBLE_DONATION);
        }
    }
}

/// Ports `ZTWorldMgr::removeAllWaterEffects` (`0x00479f0b`).
pub unsafe fn remove_all_water_effects(world_ptr: u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    if world.animated_water == 0 {
        return;
    }

    let mut cur = world.water_effects_start;
    while cur != world.water_effects_end {
        let entity_ptr: u32 = get_from_memory(cur + 4);
        if entity_ptr != 0 {
            unsafe { remove_water_effect(entity_ptr) };
            save_to_memory(cur, 0u32);
            save_to_memory(cur + 4, 0u32);
        }
        cur = cur.wrapping_add(8);
    }
}

/// Ports `ZTWorldMgr::removeAllTankOwnedTransients` (`0x00479eba`).
pub unsafe fn remove_all_tank_owned_transients(world_ptr: u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    if world.animated_water == 0 {
        return;
    }

    let hab_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    let mut cur: u32 = get_from_memory(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET);
    while cur != get_from_memory::<u32>(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET) {
        let exhibit: u32 = get_from_memory(cur);
        let vtable: u32 = get_from_memory(exhibit);
        let is_tank_addr: u32 = get_from_memory(vtable + ZTHABITAT_VTABLE_IS_TANK);
        let is_tank_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u8>(is_tank_addr) };
        if unsafe { is_tank_fn(exhibit as *const u32) } != 0 {
            unsafe {
                REMOVE_OWNED_TRANSIENTS.hooked()(exhibit as *const u32);
            }
        }
        cur = cur.wrapping_add(4);
    }
}

/// Ports `ZTWorldMgr::restoreAllTankOwnedTransients` (`0x0047a162`).
pub unsafe fn restore_all_tank_owned_transients(world_ptr: u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    if world.animated_water == 0 {
        return;
    }

    let hab_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    let mut cur: u32 = get_from_memory(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET);
    while cur != get_from_memory::<u32>(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET) {
        let exhibit: u32 = get_from_memory(cur);
        let vtable: u32 = get_from_memory(exhibit);
        let is_tank_addr: u32 = get_from_memory(vtable + ZTHABITAT_VTABLE_IS_TANK);
        let is_tank_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u8>(is_tank_addr) };
        if unsafe { is_tank_fn(exhibit as *const u32) } != 0 {
            unsafe {
                RESTORE_OWNED_TRANSIENTS.hooked()(exhibit as *const u32);
            }
        }
        cur = cur.wrapping_add(4);
    }
}

/// Ports `ZTWorldMgr::removeTransients` (`0x00479efa`).
pub unsafe fn remove_transients(world_ptr: u32) {
    unsafe {
        REMOVE_ALL_WATER_EFFECTS.hooked()(world_ptr as i32);
        REMOVE_ALL_TANK_OWNED_TRANSIENTS.hooked()(world_ptr as i32);
    }
}

// ============================================================================
// Placement & electric-fence queries (6 methods)
// ============================================================================

/// Ports `ZTWorldMgr::createScenery` (`0x004fe07c`).
pub unsafe fn create_scenery(
    world_ptr: *const u32,
    scenery_type: *const u32,
    food_units: i32,
    tile_ptr: *const u32,
    offset: IVec3,
) -> *const u32 {
    if scenery_type.is_null() {
        return ptr::null();
    }
    let scenery = unsafe { vtable_entity_type_create(scenery_type as u32, false) };
    if scenery == 0 {
        return ptr::null();
    }

    unsafe {
        SET_FOOD_UNITS.hooked()(scenery as *const c_void, food_units);
    }

    let tile = tile_ptr as u32;
    let tile_pos = [
        get_from_memory::<i32>(tile + BFTILE_POS_X_OFFSET),
        get_from_memory::<i32>(tile + BFTILE_POS_Y_OFFSET),
        get_from_memory::<i32>(tile + BFTILE_POS_Z_OFFSET),
    ];

    let rotation = lcg_next() & 7;
    save_to_memory(scenery + BFENTITY_ROTATION_OFFSET, rotation);

    let global_world: u32 = get_from_memory(zoo_base() + GLOBAL_ZTWORLDMGR_RVA);
    let offset_arr = [offset.x, offset.y, offset.z];
    let mut world_pos_arr = [0i32; 3];
    let world_pos_ptr = unsafe {
        TILE_TO_WORLD.hooked()(
            (global_world + BFMAP_OFFSET_IN_WORLD) as *const u32,
            world_pos_arr.as_mut_ptr(),
            tile_pos.as_ptr(),
            offset_arr.as_ptr(),
        )
    };
    let world_pos = IVec3::new(
        unsafe { *world_pos_ptr },
        unsafe { *world_pos_ptr.add(1) },
        unsafe { *world_pos_ptr.add(2) },
    );
    unsafe {
        SET_WORLD_POS.hooked()(scenery as *const u32, &world_pos as *const IVec3);
    }

    let world_vtable: u32 = get_from_memory(world_ptr as u32);
    let add_entity_addr: u32 = get_from_memory(world_vtable + BFWORLDMGR_VTABLE_ADD_ENTITY);
    let add_entity_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32>(add_entity_addr) };
    let added = low_byte_bool(unsafe { add_entity_fn(world_ptr, scenery as *const u32) });

    let scenery_vtable: u32 = get_from_memory(scenery);
    if added {
        let validate_addr: u32 = get_from_memory(scenery_vtable + BFENTITY_VTABLE_VALIDATE_POSITION);
        let validate_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(validate_addr) };
        unsafe { validate_fn(scenery as *const u32, true) };
        scenery as *const u32
    } else {
        let dtor_addr: u32 = get_from_memory(scenery_vtable + BFENTITY_VTABLE_SCALAR_DTOR);
        let dtor_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32>(dtor_addr) };
        unsafe { dtor_fn(scenery as *const u32, 1) };
        ptr::null()
    }
}

/// Returns whether all 4 subtile slots (`tile + 0x04..0x14`) on `tile_ptr` are null.
#[inline]
fn tile_subtiles_empty(tile_ptr: u32) -> bool {
    (0..4u32).all(|i| get_from_memory::<u32>(tile_ptr + BFTILE_SUBTILES_OFFSET + i * 4) == 0)
}

/// Looks up the `ZTHabitat*` owning `(tx, ty)` in `GLOBAL_ZTHabitatMgr`'s tile grid (`+0x28`).
#[inline]
fn habitat_for_tile(hab_mgr: u32, tile_ptr: u32) -> u32 {
    let tx: i32 = get_from_memory(tile_ptr + BFTILE_POS_X_OFFSET);
    let ty: i32 = get_from_memory(tile_ptr + BFTILE_POS_Y_OFFSET);
    let grid: u32 = get_from_memory(hab_mgr + ZTHABITATMGR_TILE_GRID_OFFSET);
    let col: u32 = get_from_memory(grid.wrapping_add((tx as u32).wrapping_mul(0x0c)));
    get_from_memory(col.wrapping_add((ty as u32).wrapping_mul(0x28)))
}

/// Ports `ZTWorldMgr::boxUpAndFindAPlaceForAnimal` (`0x0060da6b`).
pub unsafe fn box_up_and_find_a_place_for_animal(animal_ptr: *const u32, origin_tile_ptr: *const u32) -> u32 {
    if origin_tile_ptr.is_null() || animal_ptr.is_null() {
        return 0;
    }

    let animal = animal_ptr as u32;
    let is_boxed: u8 = get_from_memory(animal + ZTANIMAL_IS_BOXED_OFFSET);
    if is_boxed == 0 {
        unsafe {
            BOX.hooked()(animal_ptr);
        }
    } else if get_from_memory::<i32>(animal + ZTANIMAL_EGG_TIMER_OFFSET) < 1 {
        unsafe {
            SET_EGG.hooked()(animal_ptr, false);
        }
    }

    let base = zoo_base();
    let world_ptr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    let origin_tile = origin_tile_ptr as u32;
    let origin_x: i32 = get_from_memory(origin_tile + BFTILE_POS_X_OFFSET);
    let origin_y: i32 = get_from_memory(origin_tile + BFTILE_POS_Y_OFFSET);

    let mut best_score: i32 = i32::MIN;
    let mut best_tile: u32 = origin_tile;
    let mut perfect_found = false;

    for r in 3i32..=50 {
        if perfect_found {
            break;
        }
        for dx in -r..=r {
            if perfect_found {
                break;
            }
            let dy_abs = r - dx.abs();
            let tx = origin_x.wrapping_add(dx);
            for side in 0..2 {
                if perfect_found {
                    break;
                }
                let dy = if side == 0 { -dy_abs } else { dy_abs };
                let ty = origin_y.wrapping_add(dy);
                let map_x = world.map_x_size as i32;
                let map_y = world.map_y_size as i32;
                if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
                    continue;
                }
                let tile = world.tile_array.wrapping_add(((map_x * ty + tx) as u32).wrapping_mul(BFTILE_SIZE));
                if tile == 0 {
                    continue;
                }
                let hab_mgr: u32 = get_from_memory(base + GLOBAL_ZTHABITATMGR_RVA);
                let hab = habitat_for_tile(hab_mgr, tile);
                if !low_byte_bool(unsafe { IS_IN_ZOO.original()(tile as *const u32, 1) }) {
                    continue;
                }
                if hab == 0 {
                    continue;
                }
                // Check tile entity list (`std::list<BFEntity*>` sentinel at `tile + 0x00`) is empty.
                let sentinel: u32 = get_from_memory(tile);
                if sentinel != 0 && get_from_memory::<u32>(sentinel) != sentinel {
                    continue;
                }
                if (get_from_memory::<u8>(tile + BFTILE_FLAG_0X83_OFFSET) & 3) != 0 {
                    continue;
                }
                if get_from_memory::<u8>(hab + ZTHABITAT_IS_WORLD_OFFSET) == 0 {
                    continue;
                }

                let is_clear = unsafe { IS_CLEAR_FOR_WALK.original()(tile as *const u32) } as i32;
                let subtiles_clear = tile_subtiles_empty(tile) as i32;
                let flag_81_zero = (get_from_memory::<u8>(tile + BFTILE_FLAG_0X81_OFFSET) == 0) as i32;
                let score = is_clear + subtiles_clear + flag_81_zero;
                if score > best_score {
                    best_score = score;
                    best_tile = tile;
                    if score == 3 {
                        perfect_found = true;
                    }
                }
            }
        }
    }

    if best_score > i32::MIN && best_tile != 0 {
        let vtable: u32 = get_from_memory(animal);
        let remove_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(get_from_memory(vtable + BFENTITY_VTABLE_REMOVE_FROM_MAP))
        };
        unsafe { remove_fn(animal_ptr, false) };

        let center = [0x20i32, 0x20, 0];
        let mut world_pos_arr = [0i32; 3];
        let world_pos_ptr = unsafe {
            TILE_TO_WORLD.hooked()(
                (world_ptr + BFMAP_OFFSET_IN_WORLD) as *const u32,
                world_pos_arr.as_mut_ptr(),
                (best_tile + BFTILE_POS_X_OFFSET) as *const i32,
                center.as_ptr(),
            )
        };
        let world_pos = IVec3::new(
            unsafe { *world_pos_ptr },
            unsafe { *world_pos_ptr.add(1) },
            unsafe { *world_pos_ptr.add(2) },
        );
        unsafe {
            SET_WORLD_POS.hooked()(animal_ptr, &world_pos as *const IVec3);
        }

        let vtable2: u32 = get_from_memory(animal);
        let add_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32)>(get_from_memory(vtable2 + BFENTITY_VTABLE_ADD_TO_MAP))
        };
        unsafe { add_fn(animal_ptr) };

        let vtable3: u32 = get_from_memory(animal);
        let validate_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(get_from_memory(vtable3 + BFENTITY_VTABLE_VALIDATE_POSITION))
        };
        unsafe { validate_fn(animal_ptr, true) };
        return 1;
    }

    0
}

/// Ports `ZTWorldMgr::findAPlaceForStaffMember` (`0x0060dd71`).
pub unsafe fn find_a_place_for_staff_member(staff_ptr: *const u32, origin_tile_ptr: *const c_void) -> u32 {
    if origin_tile_ptr.is_null() || staff_ptr.is_null() {
        return 0;
    }

    let base = zoo_base();
    let world_ptr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    let origin_tile = origin_tile_ptr as u32;
    let origin_x: i32 = get_from_memory(origin_tile + BFTILE_POS_X_OFFSET);
    let origin_y: i32 = get_from_memory(origin_tile + BFTILE_POS_Y_OFFSET);

    let mut best_score: i32 = i32::MIN;
    let mut best_tile: u32 = origin_tile;
    let mut perfect_found = false;

    for r in 1i32..=50 {
        if perfect_found {
            break;
        }
        for dx in -r..=r {
            if perfect_found {
                break;
            }
            let dy_abs = r - dx.abs();
            let tx = origin_x.wrapping_add(dx);
            for side in 0..2 {
                if perfect_found {
                    break;
                }
                let dy = if side == 0 { -dy_abs } else { dy_abs };
                let ty = origin_y.wrapping_add(dy);
                let map_x = world.map_x_size as i32;
                let map_y = world.map_y_size as i32;
                if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
                    continue;
                }
                let tile = world.tile_array.wrapping_add(((map_x * ty + tx) as u32).wrapping_mul(BFTILE_SIZE));
                if tile == 0 {
                    continue;
                }
                let hab_mgr: u32 = get_from_memory(base + GLOBAL_ZTHABITATMGR_RVA);
                let hab = habitat_for_tile(hab_mgr, tile);
                if !low_byte_bool(unsafe { IS_IN_ZOO.original()(tile as *const u32, 1) }) {
                    continue;
                }
                if hab == 0 {
                    continue;
                }
                if (get_from_memory::<u8>(tile + BFTILE_FLAG_0X83_OFFSET) & 3) != 0 {
                    continue;
                }
                if get_from_memory::<u8>(hab + ZTHABITAT_IS_WORLD_OFFSET) == 0 {
                    continue;
                }

                let is_clear = unsafe { IS_CLEAR_FOR_WALK.original()(tile as *const u32) } as i32;
                let subtiles_clear = tile_subtiles_empty(tile) as i32;
                // Vanilla computes `is_clear + subtiles_clear` (max 2) while testing `== 3` for early exit.
                let score = is_clear + subtiles_clear;
                if score > best_score {
                    best_score = score;
                    best_tile = tile;
                    if score == 3 {
                        perfect_found = true;
                    }
                }
            }
        }
    }

    if best_score > i32::MIN && best_tile != 0 {
        let staff = staff_ptr as u32;
        let vtable: u32 = get_from_memory(staff);
        let remove_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(get_from_memory(vtable + BFENTITY_VTABLE_REMOVE_FROM_MAP))
        };
        unsafe { remove_fn(staff_ptr, false) };

        let center = [0x20i32, 0x20, 0];
        let mut world_pos_arr = [0i32; 3];
        let world_pos_ptr = unsafe {
            TILE_TO_WORLD.hooked()(
                (world_ptr + BFMAP_OFFSET_IN_WORLD) as *const u32,
                world_pos_arr.as_mut_ptr(),
                (best_tile + BFTILE_POS_X_OFFSET) as *const i32,
                center.as_ptr(),
            )
        };
        let mut wx = unsafe { *world_pos_ptr };
        let mut wy = unsafe { *world_pos_ptr.add(1) };
        let wz = unsafe { *world_pos_ptr.add(2) };

        let jitter_x = (unsafe { RAND.original()() } as i32) % 32;
        wx = wx.wrapping_add(jitter_x);
        let jitter_y = (unsafe { RAND.original()() } as i32) % 32;
        wy = wy.wrapping_add(jitter_y);

        let world_pos = IVec3::new(wx, wy, wz);
        unsafe {
            SET_WORLD_POS.hooked()(staff_ptr, &world_pos as *const IVec3);
        }

        let vtable2: u32 = get_from_memory(staff);
        let add_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32)>(get_from_memory(vtable2 + BFENTITY_VTABLE_ADD_TO_MAP))
        };
        unsafe { add_fn(staff_ptr) };

        let vtable3: u32 = get_from_memory(staff);
        let validate_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(get_from_memory(vtable3 + BFENTITY_VTABLE_VALIDATE_POSITION))
        };
        unsafe { validate_fn(staff_ptr, true) };

        let vtable4: u32 = get_from_memory(staff);
        let reset_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32, u32, u32, u32)>(get_from_memory(
                vtable4 + ZTSTAFF_VTABLE_RESET_AFTER_PLACE,
            ))
        };
        unsafe { reset_fn(staff_ptr, 1, 0, 1) };
        return 1;
    }

    0
}

/// Ports `ZTWorldMgr::checkAdjacentElectricFenceToTileInDirection` (`0x0042ec8b`).
pub unsafe fn check_adjacent_electric_fence_to_tile_in_direction(pos: *const i32, direction: u32) -> bool {
    let base = zoo_base();
    let world_ptr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };
    let bfmap_ptr = (world_ptr + BFMAP_OFFSET_IN_WORLD) as *const u32;

    let mut tile_pos = [0i32; 3];
    let tile_pos_ptr = unsafe { WORLD_TO_TILE.original()(tile_pos.as_mut_ptr(), pos) };
    let tx = unsafe { *tile_pos_ptr };
    let ty = unsafe { *tile_pos_ptr.add(1) };

    let map_x = world.map_x_size as i32;
    let map_y = world.map_y_size as i32;
    if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
        return false;
    }

    let tile = world.tile_array.wrapping_add(((map_x * ty + tx) as u32).wrapping_mul(BFTILE_SIZE));
    if tile == 0 {
        return false;
    }

    // Subtile obstruction checks along the requested edge.
    if matches!(direction, 0 | 1 | 7)
        && (get_from_memory::<u32>(tile + 0x04) != 0 || get_from_memory::<u32>(tile + 0x0c) != 0)
    {
        return false;
    }
    if matches!(direction, 3..=5)
        && (get_from_memory::<u32>(tile + 0x08) != 0 || get_from_memory::<u32>(tile + 0x10) != 0)
    {
        return false;
    }
    if direction == 2
        && (get_from_memory::<u32>(tile + 0x0c) != 0 || get_from_memory::<u32>(tile + 0x10) != 0)
    {
        return false;
    }
    if direction == 6
        && (get_from_memory::<u32>(tile + 0x04) != 0 || get_from_memory::<u32>(tile + 0x08) != 0)
    {
        return false;
    }

    let fence_tag = base + CAST_ZTFENCE_RVA;

    if direction != u32::MAX {
        let edge_idx = (direction as i32) / 2;
        let edge: u32 = get_from_memory(tile.wrapping_add(BFTILE_EDGES_OFFSET).wrapping_add((edge_idx * 4) as u32));
        if edge != 0 {
            let edge_type: u32 = get_from_memory(edge + BFENTITY_TYPE_OFFSET);
            if unsafe { vtable_entity_type_is_cast_class(edge_type, fence_tag) } {
                return unsafe { IS_ELECTRIFIED.hooked()(edge as *const c_void) };
            }
        }
    }

    let neighbor = unsafe { GET_NEIGHBOR_1.hooked()(bfmap_ptr, tile as *const u32, direction) };
    if neighbor != 0 && neighbor != tile && direction != u32::MAX {
        let opp = direction.wrapping_sub(4) & 7;
        let opp_edge: u32 = get_from_memory(neighbor.wrapping_add(BFTILE_EDGES_OFFSET).wrapping_add((opp / 2) * 4));
        if opp_edge != 0 {
            let opp_type: u32 = get_from_memory(opp_edge + BFENTITY_TYPE_OFFSET);
            if unsafe { vtable_entity_type_is_cast_class(opp_type, fence_tag) }
                && unsafe { IS_ELECTRIFIED.hooked()(opp_edge as *const c_void) }
            {
                return true;
            }
        }
    }

    false
}

/// Ports `ZTWorldMgr::findAdjacentElectricFenceToAnimal` (`0x004a3383`).
pub unsafe fn find_adjacent_electric_fence_to_animal(_world_ptr: *const u32, animal_ptr: *const u32, pos: *const i32) -> u32 {
    let base = zoo_base();
    let world_ptr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };

    let animal = animal_ptr as u32;
    let animal_type: u32 = get_from_memory(animal + BFENTITY_TYPE_OFFSET);
    let shock_range: i32 = get_from_memory(animal_type + ZTANIMALTYPE_SHOCK_RANGE_OFFSET);
    let step = shock_range.wrapping_mul(0x40);

    let px = unsafe { *pos };
    let py = unsafe { *pos.add(1) };
    let checks: [(u32, i32, i32); 4] = [(0, 0, -step), (2, step, 0), (4, 0, step), (6, -step, 0)];

    for (dir, dx, dy) in checks {
        let cand = [px.wrapping_add(dx), py.wrapping_add(dy), 0];
        let tx = cand[0] / 64;
        let ty = cand[1] / 64;
        let map_x = world.map_x_size as i32;
        let map_y = world.map_y_size as i32;
        if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
            continue;
        }
        let tile = world.tile_array.wrapping_add(((map_x * ty + tx) as u32).wrapping_mul(BFTILE_SIZE));
        if tile == 0 {
            continue;
        }

        let vtable: u32 = get_from_memory(animal);
        let tile_hab_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32>(get_from_memory(
                vtable + ZTANIMAL_VTABLE_GET_TILE_HABITAT,
            ))
        };
        let tile_hab = unsafe { tile_hab_fn(animal_ptr, tile as *const u32) };

        let vtable2: u32 = get_from_memory(animal);
        let self_hab_fn = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32) -> u32>(get_from_memory(vtable2 + ZTANIMAL_VTABLE_GET_HABITAT))
        };
        let self_hab = unsafe { self_hab_fn(animal_ptr) };

        if tile_hab == self_hab
            && unsafe { CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION.hooked()(cand.as_ptr(), dir) }
        {
            return dir;
        }
    }

    u32::MAX
}

/// Ports `ZTWorldMgr::findAdjacentElectricFenceToSubtile` (`0x00425e30`).
///
/// A position outside the map has no tile; vanilla dereferences that null pointer. The port returns `u32::MAX`
/// (no adjacent fence), the same value it returns for an occupied subtile.
pub unsafe fn find_adjacent_electric_fence_to_subtile(#[allow(unused_variables)] world_ptr: *const u32, world_pos: *const IVec3) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(dir) = test_intercept::find_adjacent_electric_fence_to_subtile(world_ptr, world_pos) {
        return dir;
    }

    let base = zoo_base();
    let world_ptr: u32 = get_from_memory(base + GLOBAL_ZTWORLDMGR_RVA);
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(world_ptr as *const u32) };

    let pos = unsafe { *world_pos };
    let tx = pos.x / 64;
    let ty = pos.y / 64;
    let map_x = world.map_x_size as i32;
    let map_y = world.map_y_size as i32;
    let tile = if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
        0
    } else {
        world.tile_array.wrapping_add(((map_x * ty + tx) as u32).wrapping_mul(BFTILE_SIZE))
    };
    if tile == 0 {
        return u32::MAX;
    }

    // Preserve vanilla's exact subtile indexing (`(x % 32) * 2 + (y % 32)`).
    let sx = pos.x % 32;
    let sy = pos.y % 32;
    let subtile_slot: u32 = get_from_memory(
        tile.wrapping_add(BFTILE_SUBTILES_OFFSET)
            .wrapping_add(((sy + sx * 2) * 4) as u32),
    );
    if subtile_slot != 0 {
        return u32::MAX;
    }

    let quadrant = subtile_quadrant(pos.x, pos.y);
    let pos_arr = [pos.x, pos.y, pos.z];
    for dir in [0u32, 2, 4, 6] {
        if subtile_direction_blocked(quadrant, dir) {
            continue;
        }
        if unsafe { CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION.hooked()(pos_arr.as_ptr(), dir) } {
            return dir;
        }
    }

    u32::MAX
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GUESTICIDE)]
    unsafe extern "thiscall" fn ztworldmgr_guesticide(this: *const u32, exclude_entity: *const i32) {
        unsafe { guesticide(this, exclude_entity) }
    }

    #[detour(RESET_GUESTS_WITHOUT_REMOVING)]
    unsafe extern "fastcall" fn ztworldmgr_reset_guests_without_removing(this: i32) {
        unsafe { reset_guests_without_removing(this as u32) }
    }

    #[detour(RESET_SCENERY)]
    unsafe extern "fastcall" fn ztworldmgr_reset_scenery(this: i32) {
        unsafe { reset_scenery(this as u32) }
    }

    #[detour(RESET_ANIMAL_COUNTS)]
    unsafe extern "stdcall" fn ztworldmgr_reset_animal_counts() {
        unsafe { reset_animal_counts() }
    }

    #[detour(HEAL_ALL_FENCES)]
    unsafe extern "thiscall" fn ztworldmgr_heal_all_fences(this: *const u32) {
        unsafe { heal_all_fences(this) }
    }

    #[detour(RUBBLE_ALL_CARS)]
    unsafe extern "fastcall" fn ztworldmgr_rubble_all_cars(this: i32) {
        unsafe { rubble_all_cars(this as u32) }
    }

    #[detour(REMOVE_TRANSIENTS)]
    unsafe extern "fastcall" fn ztworldmgr_remove_transients(this: i32) {
        unsafe { remove_transients(this as u32) }
    }

    #[detour(REMOVE_ALL_WATER_EFFECTS)]
    unsafe extern "fastcall" fn ztworldmgr_remove_all_water_effects(this: i32) {
        unsafe { remove_all_water_effects(this as u32) }
    }

    #[detour(REMOVE_ALL_TANK_OWNED_TRANSIENTS)]
    unsafe extern "fastcall" fn ztworldmgr_remove_all_tank_owned_transients(this: i32) {
        unsafe { remove_all_tank_owned_transients(this as u32) }
    }

    #[detour(RESTORE_ALL_TANK_OWNED_TRANSIENTS)]
    unsafe extern "fastcall" fn ztworldmgr_restore_all_tank_owned_transients(this: i32) {
        unsafe { restore_all_tank_owned_transients(this as u32) }
    }

    #[detour(CREATE_SCENERY)]
    unsafe extern "thiscall" fn ztworldmgr_create_scenery(
        this: *const u32,
        scenery_type: *const u32,
        food_units: i32,
        tile: *const u32,
        offset: IVec3,
    ) -> *const u32 {
        unsafe { create_scenery(this, scenery_type, food_units, tile, offset) }
    }

    #[detour(BOX_UP_AND_FIND_APLACE_FOR_ANIMAL)]
    unsafe extern "stdcall" fn ztworldmgr_box_up_and_find_a_place_for_animal(
        animal: *const u32,
        tile: *const u32,
    ) -> u32 {
        unsafe { box_up_and_find_a_place_for_animal(animal, tile) }
    }

    #[detour(FIND_APLACE_FOR_STAFF_MEMBER)]
    unsafe extern "stdcall" fn ztworldmgr_find_a_place_for_staff_member(
        staff: *const u32,
        tile: *const c_void,
    ) -> u32 {
        unsafe { find_a_place_for_staff_member(staff, tile) }
    }

    #[detour(FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL)]
    unsafe extern "thiscall" fn ztworldmgr_find_adjacent_electric_fence_to_animal(
        this: *const u32,
        animal: *const u32,
        pos: *const i32,
    ) -> u32 {
        unsafe { find_adjacent_electric_fence_to_animal(this, animal, pos) }
    }

    #[detour(FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE)]
    unsafe extern "thiscall" fn ztworldmgr_find_adjacent_electric_fence_to_subtile(
        this: *const u32,
        world_pos: *const IVec3,
    ) -> u32 {
        unsafe { find_adjacent_electric_fence_to_subtile(this, world_pos) }
    }

    #[detour(CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION)]
    unsafe extern "stdcall" fn ztworldmgr_check_adjacent_electric_fence_to_tile_in_direction(
        pos: *const i32,
        direction: u32,
    ) -> bool {
        unsafe { check_adjacent_electric_fence_to_tile_in_direction(pos, direction) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![
            ("ZTWorldMgr::guesticide", GUESTICIDE_DETOUR.is_enabled()),
            (
                "ZTWorldMgr::resetGuestsWithoutRemoving",
                RESET_GUESTS_WITHOUT_REMOVING_DETOUR.is_enabled(),
            ),
            ("ZTWorldMgr::resetScenery", RESET_SCENERY_DETOUR.is_enabled()),
            ("ZTWorldMgr::resetAnimalCounts", RESET_ANIMAL_COUNTS_DETOUR.is_enabled()),
            ("ZTWorldMgr::healAllFences", HEAL_ALL_FENCES_DETOUR.is_enabled()),
            ("ZTWorldMgr::rubbleAllCars", RUBBLE_ALL_CARS_DETOUR.is_enabled()),
            ("ZTWorldMgr::removeTransients", REMOVE_TRANSIENTS_DETOUR.is_enabled()),
            ("ZTWorldMgr::removeAllWaterEffects", REMOVE_ALL_WATER_EFFECTS_DETOUR.is_enabled()),
            (
                "ZTWorldMgr::removeAllTankOwnedTransients",
                REMOVE_ALL_TANK_OWNED_TRANSIENTS_DETOUR.is_enabled(),
            ),
            (
                "ZTWorldMgr::restoreAllTankOwnedTransients",
                RESTORE_ALL_TANK_OWNED_TRANSIENTS_DETOUR.is_enabled(),
            ),
            ("ZTWorldMgr::createScenery", CREATE_SCENERY_DETOUR.is_enabled()),
            (
                "ZTWorldMgr::boxUpAndFindAPlaceForAnimal",
                BOX_UP_AND_FIND_APLACE_FOR_ANIMAL_DETOUR.is_enabled(),
            ),
            (
                "ZTWorldMgr::findAPlaceForStaffMember",
                FIND_APLACE_FOR_STAFF_MEMBER_DETOUR.is_enabled(),
            ),
            (
                "ZTWorldMgr::findAdjacentElectricFenceToAnimal",
                FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL_DETOUR.is_enabled(),
            ),
            (
                "ZTWorldMgr::findAdjacentElectricFenceToSubtile",
                FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE_DETOUR.is_enabled(),
            ),
            (
                "ZTWorldMgr::checkAdjacentElectricFenceToTileInDirection",
                CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION_DETOUR.is_enabled(),
            ),
        ]
    }
}

pub fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialize ZTWorldMgr Stage 4 detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod test_intercept {
    use glam::i32::IVec3;
    use std::sync::Mutex;

    pub(crate) static FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE: Mutex<Option<fn(*const u32, *const IVec3) -> u32>> = Mutex::new(None);

    pub(super) fn find_adjacent_electric_fence_to_subtile(world_ptr: *const u32, world_pos: *const IVec3) -> Option<u32> {
        (*FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.lock().unwrap()).map(|hook| hook(world_ptr, world_pos))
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
    fn car_name_ids_match_vanilla() {
        for id in [0x17fa, 0x17fb, 0x17fc, 0x17fe, 0x1801, 0x1817] {
            assert!(is_car_name_id(id));
        }
        assert!(!is_car_name_id(0x17fd));
        assert!(!is_car_name_id(0x17ff));
        assert!(!is_car_name_id(0));
    }

    #[test]
    fn subtile_quadrant_and_blocking_match_vanilla() {
        assert_eq!(subtile_quadrant(0, 0), 7);
        assert_eq!(subtile_quadrant(32, 32), 7);
        assert_eq!(subtile_quadrant(32, 33), 5);
        assert_eq!(subtile_quadrant(33, 32), 1);
        assert_eq!(subtile_quadrant(33, 33), 3);
        assert_eq!(subtile_quadrant(64 + 40, 64 + 10), 1);

        // North (0) blocked on SE (3) and SW (5)
        assert!(subtile_direction_blocked(3, 0));
        assert!(subtile_direction_blocked(5, 0));
        assert!(!subtile_direction_blocked(7, 0));
        assert!(!subtile_direction_blocked(1, 0));

        // East (2) blocked on NW (7) and SW (5)
        assert!(subtile_direction_blocked(7, 2));
        assert!(subtile_direction_blocked(5, 2));
        assert!(!subtile_direction_blocked(1, 2));
        assert!(!subtile_direction_blocked(3, 2));

        // South (4) blocked on NW (7) and NE (1)
        assert!(subtile_direction_blocked(7, 4));
        assert!(subtile_direction_blocked(1, 4));
        assert!(!subtile_direction_blocked(3, 4));
        assert!(!subtile_direction_blocked(5, 4));

        // West (6) blocked on NE (1) and SE (3)
        assert!(subtile_direction_blocked(1, 6));
        assert!(subtile_direction_blocked(3, 6));
        assert!(!subtile_direction_blocked(5, 6));
        assert!(!subtile_direction_blocked(7, 6));
    }
}
