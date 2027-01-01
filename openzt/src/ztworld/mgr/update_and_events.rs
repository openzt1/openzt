//! Stage 5 of `BFWorldMgr` + `ZTWorldMgr`: `update`, water and ambient effects, events, and sounds.
//!
//! Covers these `ZTWorldMgr` methods present in `generated.rs`:
//! - Tick & effects (2): `update`, `addAmbientEffect`
//! - Events (2): `listen`, `getEvents`
//! - Sounds (4): `playSmileSound_0`, `playSmileSound_1`, `playFrownSound_0`, `playFrownSound_1`
//!   (`playTrickSound` and `playShowEndSound` remain vanilla as planned; `playShowSound` is in Stage 3.)
//!
//! Helpers with `generated.rs` entries that are ported as plain functions and not detoured, because
//! `update` is their only caller:
//! - `ZTWorldMgr::updateAmbientEntities` (`0x00435adf`), called from `update`
//! - `ZTWorldMgr::placeWaterEffect` (`0x00424708`), called from `update`
//! - `ZTWorldMgr::getWaterEffect` (`0x004247f9`), called from `place_water_effect`
//! - `ZTWorldMgr::newWaterEffect` (`0x00424825`), called from `get_water_effect`
//! - `ZTWorldMgr::removeWaterEffect` (`0x0041e2b0`), shared with `sweeps_and_placement::remove_water_effect`
//!
//! `ZTWorldMgr::sendEvent` (`0x005a8706`) is [`send_event`]. `listen` reaches [`get_events`] through the listener's
//! vtable slot.

use std::ffi::c_void;

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfentity::SET_WORLD_POS,
    bfmap::{GET_NEIGHBOR_1, TILE_TO_WORLD},
    bfunit::SEND_EVENT as BFUNIT_SEND_EVENT,
    poolalloc::{DEALLOCATE as POOLALLOC_DEALLOCATE, DEALLOCATE_N_4 as POOLALLOC_DEALLOCATE_N_4},
    zthabitatmgr::UPDATE as ZTHABITATMGR_UPDATE,
    ztshowinfo::HAS_KEEPER as ZTSHOWINFO_HAS_KEEPER,
    ztshowmgr::GET_SHOW_INFO as ZTSHOWMGR_GET_SHOW_INFO,
    ztworldmgr::{
        ADD_AMBIENT_EFFECT, GET_EVENTS, LISTEN, PLAY_FROWN_SOUND_0, PLAY_FROWN_SOUND_1, PLAY_SHOW_SOUND, PLAY_SMILE_SOUND_0,
        PLAY_SMILE_SOUND_1, SEND_EVENT, UPDATE,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::util::{function_at, get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::VanillaString;
use crate::vanilla_vector;
use crate::write_live;
use crate::ztworld::mgr::statics::{
    lcg_next, zoo_base, GLOBAL_ZTHABITATMGR_RVA, GLOBAL_ZTWORLDMGR_RVA, WATER_PLACE_TIMER_RVA, WATER_RECOUNT_TIMER_RVA,
    WATER_TILE_COUNT_RVA,
};
use crate::ztworld::mgr::stores::building_map;
use crate::ztworld::mgr::{sweeps_and_placement, ZTWorldMgr};

/// Module-local static data RVAs in `zoo.exe` (Ghidra VA minus `0x0040_0000`).
const CAST_ZTAMBIENTTYPE_RVA: u32 = 0x0023_8740;
const GLOBAL_ZTSHOWMGR_RVA: u32 = 0x0023_9008;
const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
const AI_MANAGER_LISTENER_OFFSET: u32 = 0x8;
const LISTENER_VTABLE_SEND_EVENT: u32 = 0x4;
/// The tag `sendEvent` stamps on what it forwards.
const SEND_EVENT_TAG: u32 = 0x57;

/// Struct offsets and vtable slots in vanilla game types.
const BFMAP_OFFSET_IN_WORLD: u32 = 0x08;
const EVENT_LISTENER_OFFSET_IN_WORLD: u32 = 0xb0;
const SMILE_SOUND_OFFSET_IN_WORLD: u32 = 0x1e0;
const FROWN_SOUND_OFFSET_IN_WORLD: u32 = 0x1e8;
const AMBIENT_EFFECTS_VEC_OFFSET: u32 = 0x20c;

const BFWORLDMGR_VTABLE_GET_TYPE: u32 = 0x0c;
const BFWORLDMGR_VTABLE_FIND_TYPES: u32 = 0x14;
const BFWORLDMGR_VTABLE_ADD_ENTITY: u32 = 0x18;
const BFWORLDMGR_VTABLE_ADD_TRANSIENT: u32 = 0x30;

const EVENT_LISTENER_VTABLE_GET_EVENTS: u32 = 0x08;
const EVENT_LISTENER_VTABLE_LISTEN: u32 = 0x10;
const EVENT_LISTENER_VTABLE_CLEANUP_EVENTS: u32 = 0x14;
const SNDSOUND_VTABLE_PLAY: u32 = 0x2c;

const BFENTITY_ID_OFFSET: u32 = crate::bfentity::ID;
const BFENTITY_TYPE_OFFSET: u32 = 0x128;
const BFENTITY_ROTATION_OFFSET: u32 = crate::bfentity::ROTATION;
const BFENTITY_VTABLE_SCALAR_DTOR: u32 = 0x18;
const BFENTITY_VTABLE_VALIDATE_POSITION: u32 = 0x84;

const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const BFENTITYTYPE_VTABLE_CREATE: u32 = 0x24;
const ZTAMBIENTTYPE_INTERVAL_OFFSET: u32 = 0x10c;

const ZTBUILDING_SHOW_ID_OFFSET: u32 = 0x1c4;
const ZTHABITATMGR_SUPPRESS_FLAG_OFFSET: u32 = 0x6d;

const BFTILE_SIZE: u32 = 0x8c;
const BFTILE_SUBTILES_OFFSET: u32 = 0x04;
const BFTILE_POS_X_OFFSET: u32 = 0x34;
const BFTILE_POS_Y_OFFSET: u32 = 0x38;
const BFTILE_POS_Z_OFFSET: u32 = 0x3c;
const BFTILE_FLAG_0X81_OFFSET: u32 = 0x81;
const BFTILE_FLAG_0X83_OFFSET: u32 = 0x83;

const BFEVENT_SIZE: u32 = 0x1c;

const WATER_EFFECT_MAX_AGE_MS: u32 = 4000;
const WATER_RECOUNT_INTERVAL_MS: i32 = 0xbbb; // 3003 ms (strictly greater)
const WATER_PLACE_INTERVAL_MS: i32 = 0x2bd; // 701 ms (strictly greater)

/// Calls `BFEntityType` vtable `+0x1c`: `isCastClass(tag_str) -> bool`.
unsafe fn vtable_entity_type_is_cast_class(type_ptr: u32, tag_ptr: u32) -> bool {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_IS_CAST_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(func) };
    unsafe { f(type_ptr as *const u32, tag_ptr as *const u32) != 0 }
}

/// Calls `BFEntityType` vtable `+0x24`: `create(flags) -> BFEntity*`.
unsafe fn vtable_entity_type_create(type_ptr: u32, flags: u32) -> u32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_CREATE);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> u32>(func) };
    unsafe { f(type_ptr as *const u32, flags) }
}

/// Calls `BFEntity` vtable `+0x18`: scalar deleting destructor `~BFEntity(flags)`.
unsafe fn vtable_entity_destroy(entity_ptr: u32, flags: u32) {
    let vtable = get_from_memory::<u32>(entity_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITY_VTABLE_SCALAR_DTOR);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> u32>(func) };
    let _ = unsafe { f(entity_ptr as *const u32, flags) };
}

/// Calls `BFEntity` vtable `+0x84`: `validatePosition(bool)`.
unsafe fn vtable_entity_validate_position(entity_ptr: u32, flag: u8) {
    let vtable = get_from_memory::<u32>(entity_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITY_VTABLE_VALIDATE_POSITION);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u8) -> u32>(func) };
    let _ = unsafe { f(entity_ptr as *const u32, flag) };
}

/// Calls `BFWorldMgr` vtable `+0x0c`: `getType(id) -> BFEntityType*`.
unsafe fn vtable_world_get_type(world_ptr: u32, type_id: i32) -> u32 {
    let vtable = get_from_memory::<u32>(world_ptr);
    let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_GET_TYPE);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, i32) -> u32>(func) };
    unsafe { f(world_ptr as *const u32, type_id) }
}

/// Calls `BFWorldMgr` vtable `+0x18`: `addEntity(entity) -> bool` (low byte).
unsafe fn vtable_world_add_entity(world_ptr: u32, entity_ptr: u32) -> bool {
    let vtable = get_from_memory::<u32>(world_ptr);
    let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_ADD_ENTITY);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32>(func) };
    low_byte_bool(unsafe { f(world_ptr as *const u32, entity_ptr as *const u32) })
}

/// Calls `BFWorldMgr` vtable `+0x30`: `addTransient(entity, tile) -> bool` (low byte).
unsafe fn vtable_world_add_transient(world_ptr: u32, entity_ptr: u32, tile_ptr: u32) -> bool {
    let vtable = get_from_memory::<u32>(world_ptr);
    let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_ADD_TRANSIENT);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32>(func) };
    low_byte_bool(unsafe { f(world_ptr as *const u32, entity_ptr as *const u32, tile_ptr as *const u32) })
}

/// `ZTWorldMgr::sendEvent` (`0x005a8706`): hands the event to the AI manager's listener (the sub-object at
/// `ZTAIMgr +0x8`, virtual `+0x4`) with source id `0` and tag `0x57`. Nothing happens without an AI manager.
pub(crate) fn send_event(kind: u16, target: u32, flag: u8, value: u32, extra: u16, count: u16) {
    let ai_manager: u32 = get_from_memory(zoo_base() + GLOBAL_ZTAIMGR_RVA);
    if ai_manager == 0 {
        return;
    }
    let listener = ai_manager + AI_MANAGER_LISTENER_OFFSET;
    let send: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32, u32, u32) =
        unsafe { virtual_method(listener, LISTENER_VTABLE_SEND_EVENT) };
    unsafe { send(listener, kind as u32, target, flag as u32, 0, SEND_EVENT_TAG, value, extra as u32, count as u32) };
}

/// Pure helper: computes updated `(play_time_seconds, play_time_ms)` after advancing by `delta_ms`.
#[inline]
pub(crate) fn advance_play_time(play_time_seconds: u32, play_time_ms: u32, delta_ms: u32) -> (u32, u32) {
    let total_ms = play_time_ms.wrapping_add(delta_ms);
    (play_time_seconds.wrapping_add(total_ms / 1000), total_ms % 1000)
}

/// Pure helper: whether a `ZTWorldMgr::listen` event ID belongs to the show-forwarding switch arm.
#[inline]
pub(crate) fn is_forwarded_show_event(event_id: u32) -> bool {
    matches!(
        event_id,
        0x2711 | 0x2712 | 0x2713 | 0x2715 | 0x2717 | 0x272a | 0x272b | 0x272c | 0x272d
    )
}

/// Computes tile pointer for `(x, y)` matching vanilla's inline bounds check on `BFMap`.
#[inline]
fn map_tile_at(world_ptr: u32, x: i32, y: i32) -> u32 {
    let map_x = get_from_memory::<i32>(world_ptr + 0x34);
    let map_y = get_from_memory::<i32>(world_ptr + 0x38);
    if x < 0 || y < 0 || x >= map_x || y >= map_y {
        return 0;
    }
    let tile_array = get_from_memory::<u32>(world_ptr + 0x40);
    if tile_array == 0 {
        return 0;
    }
    let idx = (map_x * y + x) as u32;
    tile_array.wrapping_add(idx.wrapping_mul(BFTILE_SIZE))
}

/// Port of `ZTWorldMgr::newWaterEffect` (`0x00424825`).
///
/// Lazily caches the `"objects"/"other"/"waterwv1"` `BFEntityType*` at `this + 0x1f4`, then
/// creates a new water-effect entity via `vtable[+0x24](0)`.
/// Stays inline (not detoured): Ghidra xrefs confirm its only caller is `ZTWorldMgr::getWaterEffect` (`0x004247f9`), reached only from the already-ported `ZTWorldMgr::update`.
pub(crate) fn new_water_effect(this_ptr: u32) -> u32 {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(this_ptr as *const u32) };
    let mut water_type = world.water_effect_type;
    if water_type == 0 {
        let s_type = VanillaString::from_bytes(b"objects");
        let s_subtype = VanillaString::from_bytes(b"other");
        let s_codename = VanillaString::from_bytes(b"waterwv1");

        let mut out_vec = [0u32; 3];
        let global_world = get_from_memory::<u32>(zoo_base() + GLOBAL_ZTWORLDMGR_RVA);
        let vtable = get_from_memory::<u32>(global_world);
        let find_types_fn = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_FIND_TYPES);
        unsafe {
            let f = function_at::<
                unsafe extern "thiscall" fn(*const u32, *mut u32, *const u32, *const u32, *const u32) -> *mut u32,
            >(find_types_fn);
            let _ = f(
                global_world as *const u32,
                out_vec.as_mut_ptr(),
                s_type.as_ptr(),
                s_subtype.as_ptr(),
                s_codename.as_ptr(),
            );
        }

        let start = out_vec[0];
        let end = out_vec[1];
        let cap_end = out_vec[2];
        let count = (end.wrapping_sub(start) as i32) >> 2;
        if count <= 0 {
            write_live!(world, water_effect_type, 0);
            if start != 0 {
                let cap_count = (cap_end.wrapping_sub(start) as i32) >> 2;
                unsafe { POOLALLOC_DEALLOCATE_N_4.original()(start as *const u32, cap_count) };
            }
            return 0;
        }

        water_type = get_from_memory::<u32>(start);
        write_live!(world, water_effect_type, water_type);
        let cap_count = (cap_end.wrapping_sub(start) as i32) >> 2;
        unsafe { POOLALLOC_DEALLOCATE_N_4.original()(start as *const u32, cap_count) };
    }

    unsafe { vtable_entity_type_create(water_type, 0) }
}

/// Port of `ZTWorldMgr::getWaterEffect` (`0x004247f9`).
///
/// Finds the first water-effect slot with `age_ms > 4000`, retires any existing entity in that
/// slot, resets its age to 0, allocates a fresh entity via [`new_water_effect`], and returns the
/// slot pointer (or `0` if no slot has expired).
/// Stays inline (not detoured): Ghidra xrefs confirm its only caller is `ZTWorldMgr::placeWaterEffect` (`0x00424708`), reached only from the already-ported `ZTWorldMgr::update`.
pub(crate) fn get_water_effect(this_ptr: u32) -> u32 {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(this_ptr as *const u32) };
    let mut cur = world.water_effects_start;
    let end = world.water_effects_end;
    while cur != end {
        let age = get_from_memory::<u32>(cur);
        if age > WATER_EFFECT_MAX_AGE_MS {
            let existing = get_from_memory::<u32>(cur + 4);
            if existing != 0 {
                unsafe { sweeps_and_placement::remove_water_effect(existing) };
            }
            save_to_memory(cur, 0u32);
            let entity = new_water_effect(this_ptr);
            save_to_memory(cur + 4, entity);
            return cur;
        }
        cur = cur.wrapping_add(8);
    }
    0
}

/// Port of `ZTWorldMgr::placeWaterEffect` (`0x00424708`).
///
/// Acquires an expired water-effect slot, assigns a random rotation (`lcg_next() & 7`), positions
/// the entity at the centre `(0x20, 0x20, 0)` of `tile_ptr`, adds it as a transient while
/// suppressing habitat updates (`GLOBAL_ZTHabitatMgr + 0x6d`), and validates its position.
/// Stays inline (not detoured): Ghidra xrefs confirm its only caller is `ZTWorldMgr::update` (`0x00435921`), which is already ported.
pub(crate) fn place_water_effect(this_ptr: u32, tile_ptr: u32) -> bool {
    let global_world = get_from_memory::<u32>(zoo_base() + GLOBAL_ZTWORLDMGR_RVA);
    let slot = get_water_effect(this_ptr);
    if slot == 0 {
        return false;
    }
    let entity = get_from_memory::<u32>(slot + 4);
    if entity == 0 {
        return false;
    }

    let tile_pos = IVec3::new(
        get_from_memory::<i32>(tile_ptr + BFTILE_POS_X_OFFSET),
        get_from_memory::<i32>(tile_ptr + BFTILE_POS_Y_OFFSET),
        get_from_memory::<i32>(tile_ptr + BFTILE_POS_Z_OFFSET),
    );
    let local_pos = IVec3::new(0x20, 0x20, 0);

    let hab_mgr = get_from_memory::<u32>(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    if hab_mgr != 0 {
        save_to_memory(hab_mgr + ZTHABITATMGR_SUPPRESS_FLAG_OFFSET, 1u8);
    }

    let rotation = lcg_next() & 7;
    save_to_memory(entity + BFENTITY_ROTATION_OFFSET, rotation);

    let mut world_pos = IVec3::ZERO;
    let bfmap_ptr = (global_world + BFMAP_OFFSET_IN_WORLD) as *const u32;
    let world_pos_ptr = unsafe {
        TILE_TO_WORLD.hooked()(
            bfmap_ptr,
            (&mut world_pos as *mut IVec3) as *const i32,
            (&tile_pos as *const IVec3) as *const i32,
            (&local_pos as *const IVec3) as *const i32,
        )
    };
    unsafe { SET_WORLD_POS.hooked()(entity as *const u32, world_pos_ptr as *const IVec3) };

    let added = unsafe { vtable_world_add_transient(global_world, entity, tile_ptr) };

    if hab_mgr != 0 {
        save_to_memory(hab_mgr + ZTHABITATMGR_SUPPRESS_FLAG_OFFSET, 0u8);
    }

    if !added {
        unsafe { vtable_entity_destroy(entity, 1) };
        save_to_memory(slot + 4, 0u32);
        return false;
    }

    unsafe { vtable_entity_validate_position(entity, 1) };
    true
}

/// Port of `ZTWorldMgr::updateAmbientEntities` (`0x00435adf`).
///
/// Stays inline (not detoured): Ghidra xrefs confirm its only caller is `ZTWorldMgr::update` (`0x00435921`), which is already ported.
pub(crate) fn update_ambient_entities(this_ptr: u32) {
    let world = unsafe { ref_from_memory::<ZTWorldMgr>(this_ptr as *const u32) };
    let mut cur = world.ambient_effects_start;
    if cur == world.ambient_effects_end {
        return;
    }

    let cast_ambient_tag = zoo_base() + CAST_ZTAMBIENTTYPE_RVA;
    loop {
        let now_secs = world.play_time_seconds as i32;
        let last_time = get_from_memory::<i32>(cur);
        let type_ptr = get_from_memory::<u32>(cur + 4);
        if type_ptr != 0 {
            let interval = get_from_memory::<i32>(type_ptr + ZTAMBIENTTYPE_INTERVAL_OFFSET);
            if now_secs.wrapping_sub(last_time) >= interval && interval != 0 {
                save_to_memory(cur, now_secs as u32);
                let entity = unsafe { vtable_entity_type_create(type_ptr, 0) };
                if entity != 0 {
                    let ent_type = get_from_memory::<u32>(entity + BFENTITY_TYPE_OFFSET);
                    if unsafe { vtable_entity_type_is_cast_class(ent_type, cast_ambient_tag) }
                        && !unsafe { vtable_world_add_entity(this_ptr, entity) }
                    {
                        unsafe { vtable_entity_destroy(entity, 1) };
                    }
                }
            }
        }
        cur = cur.wrapping_add(8);
        if cur == world.ambient_effects_end {
            break;
        }
    }
}

/// Port of `ZTWorldMgr::update` (`0x00435921`).
pub(crate) fn update(this_ptr: u32, delta_ms: u32) {
    let hab_mgr = get_from_memory::<u32>(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    unsafe { ZTHABITATMGR_UPDATE.hooked()(hab_mgr as *const u32, delta_ms) };

    let world = unsafe { ref_from_memory::<ZTWorldMgr>(this_ptr as *const u32) };

    if world.animated_water != 0 {
        // 1. Age water effects and retire any older than 4000 ms.
        let mut slot = world.water_effects_start;
        if slot != world.water_effects_end {
            loop {
                let age = get_from_memory::<u32>(slot).wrapping_add(delta_ms);
                save_to_memory(slot, age);
                if age > WATER_EFFECT_MAX_AGE_MS {
                    let entity = get_from_memory::<u32>(slot + 4);
                    if entity != 0 {
                        unsafe { sweeps_and_placement::remove_water_effect(entity) };
                        save_to_memory(slot, 0u32);
                        save_to_memory(slot + 4, 0u32);
                    }
                }
                slot = slot.wrapping_add(8);
                if slot == world.water_effects_end {
                    break;
                }
            }
        }

        // 2. Periodically recount water tiles (preserves vanilla's transposed loop bounds).
        //
        // The loops compare `x` against `+0x38` (the map's y size) and `y` against `+0x34` (its x size). On a
        // non-square map they therefore reach tiles outside the grid, where vanilla dereferences a null tile
        // (`NULL + 0x83`) and crashes. The port skips those (`map_tile_at` returns 0) and otherwise matches
        // vanilla; the real zoo is square, so the two never differ in practice.
        let global_world = get_from_memory::<u32>(zoo_base() + GLOBAL_ZTWORLDMGR_RVA);
        let recount_addr = zoo_base() + WATER_RECOUNT_TIMER_RVA;
        let place_addr = zoo_base() + WATER_PLACE_TIMER_RVA;
        let count_addr = zoo_base() + WATER_TILE_COUNT_RVA;

        let recount_timer = get_from_memory::<i32>(recount_addr).wrapping_add(delta_ms as i32);
        save_to_memory(recount_addr, recount_timer);
        if recount_timer > WATER_RECOUNT_INTERVAL_MS {
            save_to_memory(recount_addr, 0i32);
            save_to_memory(count_addr, 0i32);
            let mut x = 0i32;
            while x < get_from_memory::<i32>(global_world + 0x38) {
                let mut y = 0i32;
                while y < get_from_memory::<i32>(global_world + 0x34) {
                    let tile = map_tile_at(global_world, x, y);
                    if tile != 0 && (get_from_memory::<u8>(tile + BFTILE_FLAG_0X83_OFFSET) & 3) != 0 {
                        let c = get_from_memory::<i32>(count_addr).wrapping_add(1);
                        save_to_memory(count_addr, c);
                    }
                    y += 1;
                }
                x += 1;
            }
        }

        // 3. Periodically attempt to place one new water effect on an open water tile.
        let place_timer = get_from_memory::<i32>(place_addr).wrapping_add(delta_ms as i32);
        save_to_memory(place_addr, place_timer);
        let water_tile_count = get_from_memory::<i32>(count_addr);
        if place_timer > WATER_PLACE_INTERVAL_MS && water_tile_count > 0 {
            save_to_memory(place_addr, 0i32);
            let bfmap_ptr = (global_world + BFMAP_OFFSET_IN_WORLD) as *const u32;
            let mut placed = false;
            let mut x = 0i32;
            while !placed && x < get_from_memory::<i32>(global_world + 0x38) {
                let mut y = 0i32;
                while !placed && y < get_from_memory::<i32>(global_world + 0x34) {
                    let tile = map_tile_at(global_world, x, y);
                    if tile != 0 && (get_from_memory::<u8>(tile + BFTILE_FLAG_0X83_OFFSET) & 3) != 0 {
                        let subtiles_empty = (0..4u32)
                            .all(|i| get_from_memory::<u32>(tile + BFTILE_SUBTILES_OFFSET + i * 4) == 0);
                        let no_flag_8 = (get_from_memory::<u8>(tile + BFTILE_FLAG_0X83_OFFSET) & 8) == 0;
                        let flag_81_zero = get_from_memory::<u8>(tile + BFTILE_FLAG_0X81_OFFSET) == 0;
                        if subtiles_empty && no_flag_8 && flag_81_zero {
                            let r = lcg_next() as i32;
                            if r % water_tile_count == 0 {
                                let neighbors_water = [0u32, 4, 2, 6].into_iter().all(|dir| {
                                    let n = unsafe { GET_NEIGHBOR_1.hooked()(bfmap_ptr, tile as *const u32, dir) };
                                    n == 0 || (get_from_memory::<u8>(n + BFTILE_FLAG_0X83_OFFSET) & 3) != 0
                                });
                                if neighbors_water && place_water_effect(this_ptr, tile) {
                                    placed = true;
                                }
                            }
                        }
                    }
                    y += 1;
                }
                x += 1;
            }
        }
    }

    // 4. Advance play time.
    let (new_secs, new_ms) = advance_play_time(world.play_time_seconds, world.play_time_ms, delta_ms);
    write_live!(world, play_time_seconds, new_secs);
    write_live!(world, play_time_ms, new_ms);

    // 5. Update scheduled ambient effects.
    update_ambient_entities(this_ptr);

    // 6. Dispatch event listener `listen()` and `cleanupEvents()` on `this + 0xb0`.
    let listener_ptr = this_ptr + EVENT_LISTENER_OFFSET_IN_WORLD;
    let vtable = get_from_memory::<u32>(listener_ptr);
    let listen_fn = get_from_memory::<u32>(vtable + EVENT_LISTENER_VTABLE_LISTEN);
    unsafe {
        let f = function_at::<unsafe extern "thiscall" fn(*const u32)>(listen_fn);
        f(listener_ptr as *const u32);
    }
    let vtable = get_from_memory::<u32>(listener_ptr);
    let cleanup_fn = get_from_memory::<u32>(vtable + EVENT_LISTENER_VTABLE_CLEANUP_EVENTS);
    unsafe {
        let f = function_at::<unsafe extern "thiscall" fn(*const u32)>(cleanup_fn);
        f(listener_ptr as *const u32);
    }
}

/// The event kind the world listens for.
const WORLD_EVENT_KIND: u32 = 0x57;

/// Port of `ZTWorldMgr::getEvents` (`0x00435b7a`, listener slot `+0x8`): the listener's own three-argument `getEvents`
/// for target `0` and the world's kind.
pub(crate) unsafe fn get_events(listener_ptr: u32, events: u32) {
    type GetEvents = unsafe extern "thiscall" fn(u32, u32, u32, u32);
    unsafe { virtual_method::<GetEvents>(listener_ptr, 0xc)(listener_ptr, events, 0, WORLD_EVENT_KIND) }
}

/// Port of `ZTWorldMgr::listen` (`0x00435b24`).
///
/// Note: `this_listener` is the `BFEventListenerInterface` subobject at `ZTWorldMgr + 0xb0`.
pub(crate) fn listen(listener_ptr: u32) {
    // 1. Populate the listener's event vector (`listener + 4`) via virtual `getEvents`.
    let events_vec_ptr = listener_ptr + 4;
    let vtable = get_from_memory::<u32>(listener_ptr);
    let get_events_fn = get_from_memory::<u32>(vtable + EVENT_LISTENER_VTABLE_GET_EVENTS);
    unsafe {
        let f = function_at::<unsafe extern "thiscall" fn(*const u32, *const u32)>(get_events_fn);
        f(listener_ptr as *const u32, events_vec_ptr as *const u32);
    }

    // 2. First pass: record the first active `0x2717` (show-end) event's show ID, matching vanilla's `break`.
    let mut ended_show_id: Option<u32> = None;
    let mut scan = get_from_memory::<u32>(events_vec_ptr);
    let scan_end = get_from_memory::<u32>(events_vec_ptr + 4);
    while scan != scan_end {
        if get_from_memory::<u16>(scan + 0x18) < 2 && get_from_memory::<u16>(scan + 0x16) == 0x2717 {
            ended_show_id = Some(get_from_memory::<u32>(scan + 0x08));
            break;
        }
        scan = scan.wrapping_add(BFEVENT_SIZE);
    }

    // 3. Second pass: dispatch each active event.
    let mut cur = get_from_memory::<u32>(events_vec_ptr);
    if cur == get_from_memory::<u32>(events_vec_ptr + 4) {
        return;
    }

    loop {
        if get_from_memory::<u16>(cur + 0x18) < 2 {
            let show_id = get_from_memory::<u32>(cur + 0x08);
            let event_id = get_from_memory::<u16>(cur + 0x16) as u32;
            let show_mgr = get_from_memory::<u32>(zoo_base() + GLOBAL_ZTSHOWMGR_RVA);
            let show_info = unsafe { ZTSHOWMGR_GET_SHOW_INFO.hooked()(show_mgr as *const u32, show_id as u16) } as u32;

            let allow = event_id != 0x2711
                || (show_info != 0 && unsafe { ZTSHOWINFO_HAS_KEEPER.hooked()(show_info as *const u32) });

            if allow {
                if is_forwarded_show_event(event_id) {
                    let param_a = get_from_memory::<u32>(cur + 0x10);
                    let param_b = get_from_memory::<u16>(cur + 0x14);

                    // Forward to habitat ('H').
                    unsafe {
                        BFUNIT_SEND_EVENT.hooked()(
                            listener_ptr as *const u32,
                            event_id as u16,
                            show_id,
                            b'H',
                            0,
                            b'W',
                            param_a,
                            param_b,
                            0,
                        );
                    }

                    let effective_event_id = if event_id == 0x2713 { 0x2712 } else { event_id };

                    // Forward to all grandstands associated with `show_id`.
                    for building_ptr in building_map::get_list(building_map::GRANDSTAND_KEY) {
                        if building_ptr != 0
                            && get_from_memory::<u16>(building_ptr + ZTBUILDING_SHOW_ID_OFFSET) as u32 == show_id
                        {
                            let building_id = get_from_memory::<u32>(building_ptr + BFENTITY_ID_OFFSET);
                            unsafe {
                                BFUNIT_SEND_EVENT.hooked()(
                                    listener_ptr as *const u32,
                                    effective_event_id as u16,
                                    building_id,
                                    b'B',
                                    0,
                                    b'W',
                                    param_a,
                                    param_b,
                                    0,
                                );
                            }
                        }
                    }

                    let in_ended = ended_show_id == Some(show_id);
                    if effective_event_id == 0x2715 {
                        if in_ended {
                            send_event(0x2736, 0, b'W', show_id, 0, 0x87);
                        } else {
                            send_event(0x2735, 0, b'W', show_id, param_a as u16, 0x87);
                        }
                    } else if in_ended || effective_event_id == 0x2717 {
                        send_event(0x2736, 0, b'W', show_id, 0, 0x87);
                    } else {
                        unsafe { PLAY_SHOW_SOUND.hooked()(show_id, 0, effective_event_id as *const i32) };
                    }
                } else if event_id == 0x2735 || event_id == 0x2736 {
                    let arg1 = get_from_memory::<u32>(cur + 0x10);
                    let arg2 = get_from_memory::<u16>(cur + 0x14);
                    unsafe { PLAY_SHOW_SOUND.hooked()(arg1, arg2, event_id as *const i32) };
                }
            }
        }

        cur = cur.wrapping_add(BFEVENT_SIZE);
        if cur == get_from_memory::<u32>(events_vec_ptr + 4) {
            break;
        }
    }
}

/// Port of `ZTWorldMgr::addAmbientEffect` (`0x0059148e`).
pub(crate) fn add_ambient_effect(this_ptr: u32, type_id: i32) {
    let mut type_ptr = unsafe { vtable_world_get_type(this_ptr, type_id) };
    if type_ptr == 0 || !unsafe { vtable_entity_type_is_cast_class(type_ptr, zoo_base() + CAST_ZTAMBIENTTYPE_RVA) } {
        type_ptr = 0;
    }

    vanilla_vector::push_pair(this_ptr + AMBIENT_EFFECTS_VEC_OFFSET, 0, type_ptr, |begin, byte_cap| {
        if begin != 0 {
            unsafe { POOLALLOC_DEALLOCATE.original()(begin as *const u32, byte_cap) };
        }
    });
}

/// Port of `ZTWorldMgr::playSmileSound` (`0x004d954a` / `0x004dbf90`).
pub(crate) fn play_smile_sound(this_ptr: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if crate::reimplementation_tests::generate_faces_recorder::intercept_smile_sound(this_ptr) {
        return;
    }
    play_sound_at(this_ptr, SMILE_SOUND_OFFSET_IN_WORLD);
}

/// Port of `ZTWorldMgr::playFrownSound` (`0x004d9573` / `0x005acf8a`).
pub(crate) fn play_frown_sound(this_ptr: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if crate::reimplementation_tests::generate_faces_recorder::intercept_frown_sound(this_ptr) {
        return;
    }
    play_sound_at(this_ptr, FROWN_SOUND_OFFSET_IN_WORLD);
}

#[inline]
fn play_sound_at(this_ptr: u32, sound_offset: u32) {
    let sound_ptr = this_ptr + sound_offset;
    let vtable = get_from_memory::<u32>(sound_ptr);
    let play_fn = get_from_memory::<u32>(vtable + SNDSOUND_VTABLE_PLAY);
    unsafe {
        let f = function_at::<unsafe extern "thiscall" fn(*const u32)>(play_fn);
        f(sound_ptr as *const u32);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn ztworldmgr_update(this: *const u32, delta_ms: u32) {
        update(this as u32, delta_ms);
    }

    #[detour(SEND_EVENT)]
    unsafe extern "thiscall" fn ztworldmgr_send_event(_this: *const u32, kind: u16, target: u32, flag: u8, value: u32, extra: u16, count: u16) {
        send_event(kind, target, flag, value, extra, count);
    }

    #[detour(GET_EVENTS)]
    unsafe extern "thiscall" fn ztworldmgr_get_events(this: *const u32, events: *const c_void) {
        unsafe { get_events(this as u32, events as u32) }
    }

    #[detour(LISTEN)]
    unsafe extern "thiscall" fn ztworldmgr_listen(this: *const u32) {
        listen(this as u32);
    }

    #[detour(ADD_AMBIENT_EFFECT)]
    unsafe extern "thiscall" fn ztworldmgr_add_ambient_effect(this: *const u32, type_id: i32) {
        add_ambient_effect(this as u32, type_id);
    }

    #[detour(PLAY_SMILE_SOUND_0)]
    unsafe extern "thiscall" fn ztworldmgr_play_smile_sound_0(this: *const u32) {
        play_smile_sound(this as u32);
    }

    #[detour(PLAY_SMILE_SOUND_1)]
    unsafe extern "thiscall" fn ztworldmgr_play_smile_sound_1(this: *const u32) {
        play_smile_sound(this as u32);
    }

    #[detour(PLAY_FROWN_SOUND_0)]
    unsafe extern "thiscall" fn ztworldmgr_play_frown_sound_0(this: *const u32) {
        play_frown_sound(this as u32);
    }

    #[detour(PLAY_FROWN_SOUND_1)]
    unsafe extern "thiscall" fn ztworldmgr_play_frown_sound_1(this: *const u32) {
        play_frown_sound(this as u32);
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![
            ("ZTWorldMgr::update", UPDATE_DETOUR.is_enabled()),
            ("ZTWorldMgr::listen", LISTEN_DETOUR.is_enabled()),
            ("ZTWorldMgr::getEvents", GET_EVENTS_DETOUR.is_enabled()),
            ("ZTWorldMgr::sendEvent", SEND_EVENT_DETOUR.is_enabled()),
            ("ZTWorldMgr::addAmbientEffect", ADD_AMBIENT_EFFECT_DETOUR.is_enabled()),
            ("ZTWorldMgr::playSmileSound_0", PLAY_SMILE_SOUND_0_DETOUR.is_enabled()),
            ("ZTWorldMgr::playSmileSound_1", PLAY_SMILE_SOUND_1_DETOUR.is_enabled()),
            ("ZTWorldMgr::playFrownSound_0", PLAY_FROWN_SOUND_0_DETOUR.is_enabled()),
            ("ZTWorldMgr::playFrownSound_1", PLAY_FROWN_SOUND_1_DETOUR.is_enabled()),
        ]
    }
}

pub fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialize ZTWorldMgr update_and_events detours: {:?}", e);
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
    fn advance_play_time_carries_seconds_and_remainder() {
        assert_eq!(advance_play_time(10, 250, 500), (10, 750));
        assert_eq!(advance_play_time(10, 750, 500), (11, 250));
        assert_eq!(advance_play_time(0, 999, 2001), (3, 0));
    }

    #[test]
    fn forwarded_show_event_matches_vanilla_jump_table() {
        let forwarded = [0x2711, 0x2712, 0x2713, 0x2715, 0x2717, 0x272a, 0x272b, 0x272c, 0x272d];
        for id in 0x2710..=0x2738 {
            assert_eq!(is_forwarded_show_event(id), forwarded.contains(&id), "id={id:#x}");
        }
    }
}
