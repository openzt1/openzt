//! Entity placement on `ZTMapView`: `ZTMapView::placeEntityOnMap` (`0x004d9088`, subsuming all 18 non-contiguous
//! basic-block ranges including `0x005cdb40..0x005cde5d`).
//!
//! Covers replacing a fence (`replaceFence`), replacing or painting water beneath a path (`saveTileTerrain`,
//! `getSelection`/`setSelection`/`paintCell`), putting down a moved entity (building rotation adjustment, guest
//! water/tank drop), adding a new entity to `BFWorldMgr`, undo action recording or undo clearing, `ZooStatus` and
//! `ZTGameMgr` cost/refund accounting by class, `ZTHabitatMgr::entityAboutToBePlaced`/`entityPlaced`, and
//! post-placement selection/UI panel refreshes.
//!
//! This module owns the single `#[detour(PLACE_ENTITY_ON_MAP)]` detour and wraps its body with
//! `crate::scripting::sources::placing` (event reporting) and `crate::roofs::entity_placed` (auto-hiding newly placed
//! roofs when roofs are hidden).

use std::ffi::c_void;

use openzt_detour::generated::{
    ztmapview::PLACE_ENTITY_ON_MAP,
    ztui_animalinfo::FORCE_UPDATE as ANIMALINFO_FORCE_UPDATE,
    ztui_guestinfo::FORCE_UPDATE as GUESTINFO_FORCE_UPDATE,
    ztui_staffinfo::FORCE_UIUPDATE as STAFFINFO_FORCE_UPDATE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry,
    bfmap,
    globals::{get_module_base, globals},
    leaf_queries,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    zoostatus::ZooStatus,
    ztanimal::ZTAnimal,
    ztgame::mgr::ztgamemgr::ZTGameMgr,
    ztmapview::{empty_pool_string, entity_is, fences_and_habitats, is_cast_class, selection, temp_entities, undo_buffer},
};

const WORLD_MGR_RVA: u32 = 0x0023_8040;
const GAME_MGR_RVA: u32 = 0x0023_8048;
const TERRAIN_MGR_RVA: u32 = 0x0023_8058;

const CAST_FENCE_RVA: u32 = 0x0023_8660;
const CAST_BUILDING_RVA: u32 = 0x0023_8680;
const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
const CAST_PATH_RVA: u32 = 0x0023_86a0;
const CAST_GUEST_RVA: u32 = 0x0023_8700;
const CAST_STAFF_RVA: u32 = 0x0023_8710;
const CAST_KEEPER_RVA: u32 = 0x0023_8760;
const CAST_GUIDE_RVA: u32 = 0x0023_8770;
const CAST_MAINT_RVA: u32 = 0x0023_8780;

const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_UNDO_FLAG: u32 = 0x380;
const MAPVIEW_SUPPRESS_HABITAT: u32 = 0x404;
const MAPVIEW_IS_MOVING_ENTITY: u32 = 0x40c;
const MAPVIEW_SAVED_MAP_DIR: u32 = 0x420;

const TILE_POS_X: u32 = 0x34;
const TILE_POS_Y: u32 = 0x38;
const TILE_PATH_TYPE: u32 = 0x4c;
const TILE_TERRAIN_FLAGS: u32 = 0x83;
const TILE_HABITAT_FLAGS: u32 = 0x85;

const ENTITY_WORLD_POS: u32 = crate::bfentity::POSITION;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;
const ENTITY_PICKED_UP: u32 = 0x143;

const ZOO_STATUS_OFFSET: u32 = 0x10;
const HELI_PAD_TYPE_ID: i32 = 0x1f5f;

const WORLD_VT_ADD_ENTITY: u32 = 0x18;
const TYPE_VT_GET_ID: u32 = 0x20;
const ENTITY_VT_SCALAR_DTOR: u32 = 0x18;
const ENTITY_VT_ADD_TO_MAP: u32 = 0x74;
const ENTITY_VT_MORPH: u32 = 0x7c;
const ENTITY_VT_VALIDATE_POS: u32 = 0x84;
const ENTITY_VT_DROP: u32 = 0xc8;
const GUEST_VT_SET_WATER: u32 = 0x274;

fn type_id(entity_type: u32) -> i32 {
    if entity_type == 0 {
        return 0;
    }
    let get_id: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(entity_type, TYPE_VT_GET_ID) };
    unsafe { get_id(entity_type) }
}

/// Core implementation of `ZTMapView::placeEntityOnMap` (`0x004d9088`).
fn place_entity_on_map_inner(map_view: u32, entity: u32, cost: f32, is_undo: bool) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    let world_mgr: u32 = get_from_memory(base + WORLD_MGR_RVA);
    let game_mgr: u32 = get_from_memory(base + GAME_MGR_RVA);

    let mut ret_val = entity;
    let staff_entity = if entity_is(entity, CAST_STAFF_RVA) { entity } else { 0 };
    let guest_entity = if entity_is(entity, CAST_GUEST_RVA) { entity } else { 0 };

    if get_from_memory::<u8>(map_view + MAPVIEW_SUPPRESS_HABITAT) == 0 && !globals().zthabitatmgr_ptr().is_null() {
        globals().zthabitatmgr().entity_about_to_be_placed(entity);
    }

    let mut was_moving = false;
    let mut cur_entity = entity;

    if get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) != 0
        && cur_entity == temp_entities::get_temp_entity(map_view)
    {
        // Putting down a previously picked-up entity.
        was_moving = true;
        if cur_entity != 0 && entity_is(cur_entity, CAST_BUILDING_RVA) {
            let rot: i32 = get_from_memory(cur_entity + ENTITY_ROTATION);
            if rot != -1 {
                let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                let saved_dir: i32 = get_from_memory(map_view + MAPVIEW_SAVED_MAP_DIR);
                let map_dir: i32 = get_from_memory(map + 0x10);
                let new_rot = rot.wrapping_add(saved_dir.wrapping_sub(map_dir).wrapping_mul(2)) & 7;
                save_to_memory::<i32>(cur_entity + ENTITY_ROTATION, new_rot);
            }
        }
        let add_to_map: unsafe extern "thiscall" fn(u32) =
            unsafe { virtual_method(cur_entity, ENTITY_VT_ADD_TO_MAP) };
        unsafe { add_to_map(cur_entity) };
        save_to_memory::<u8>(cur_entity + ENTITY_PICKED_UP, 0);

        if guest_entity != 0 {
            let tile = unsafe { geometry::get_tile(guest_entity) };
            if (get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & 0x3) != 0
                || (get_from_memory::<u8>(tile + TILE_HABITAT_FLAGS) & 0x20) != 0
            {
                let set_water: unsafe extern "thiscall" fn(u32, u32) =
                    unsafe { virtual_method(guest_entity, GUEST_VT_SET_WATER) };
                unsafe { set_water(guest_entity, 1) };
            }
        }
    } else {
        // Placing a new entity (or replacing an existing fence/path).
        let mut do_add = true;

        if cur_entity != 0 {
            if entity_is(cur_entity, CAST_FENCE_RVA) {
                let tile = unsafe { geometry::get_tile(cur_entity) };
                let rot: i32 = get_from_memory(cur_entity + ENTITY_ROTATION);
                if rot != -1 {
                    let edge_idx = rot / 2;
                    let existing: u32 = get_from_memory(tile + 0x14 + (edge_idx as u32).wrapping_mul(4));
                    if entity_is(existing, CAST_FENCE_RVA) {
                        let replaced =
                            fences_and_habitats::replace_fence(map_view, existing, cur_entity, cost, is_undo);
                        let destroy: unsafe extern "thiscall" fn(u32, u32) =
                            unsafe { virtual_method(cur_entity, ENTITY_VT_SCALAR_DTOR) };
                        unsafe { destroy(cur_entity, 1) };
                        cur_entity = 0;
                        ret_val = replaced;
                        do_add = false;
                    }
                }
            } else if entity_is(cur_entity, CAST_PATH_RVA) {
                let tile = unsafe { geometry::get_tile(cur_entity) };
                let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                bfmap::save_tile_terrain(map, tile);
                let path_rot: i32 = get_from_memory(cur_entity + ENTITY_ROTATION);
                let terrain_flags: u8 = get_from_memory(tile + TILE_TERRAIN_FLAGS);

                if (terrain_flags & 0x8) != 0 {
                    // Tile already has a path: morph the existing path to the new type.
                    let new_type_raw: u32 = get_from_memory(cur_entity + ENTITY_TYPE);
                    let new_type = if is_cast_class(new_type_raw, CAST_PATH_RVA) { new_type_raw } else { 0 };
                    let old_type_raw: u32 = get_from_memory(tile + TILE_PATH_TYPE);
                    let old_type = if is_cast_class(old_type_raw, CAST_PATH_RVA) { old_type_raw } else { 0 };

                    let mut existing_path = 0u32;
                    let head: u32 = get_from_memory(tile);
                    if head != 0 {
                        let mut node: u32 = get_from_memory(head);
                        while node != head {
                            let candidate: u32 = get_from_memory(node + 8);
                            if entity_is(candidate, CAST_PATH_RVA) {
                                existing_path = candidate;
                                break;
                            }
                            node = get_from_memory(node);
                        }
                    }

                    if existing_path != 0 {
                        let morph: unsafe extern "thiscall" fn(u32, u32, u32) =
                            unsafe { virtual_method(existing_path, ENTITY_VT_MORPH) };
                        unsafe { morph(existing_path, new_type, 1) };
                        save_to_memory::<u32>(tile + TILE_PATH_TYPE, new_type);
                        let validate_pos: unsafe extern "thiscall" fn(u32, u32) =
                            unsafe { virtual_method(existing_path, ENTITY_VT_VALIDATE_POS) };
                        unsafe { validate_pos(existing_path, 1) };

                        if !is_undo && new_type != old_type {
                            let pos: [i32; 3] = get_from_memory(existing_path + ENTITY_WORLD_POS);
                            let (s_b, s_e, s_c) = empty_pool_string();
                            undo_buffer::add_undo_action(
                                map_view,
                                1,
                                0,
                                old_type,
                                pos.as_ptr() as u32,
                                path_rot as u32,
                                cost.to_bits(),
                                0,
                                0,
                                0,
                                0,
                                s_b,
                                s_e,
                                s_c,
                            );
                        }

                        let destroy: unsafe extern "thiscall" fn(u32, u32) =
                            unsafe { virtual_method(cur_entity, ENTITY_VT_SCALAR_DTOR) };
                        unsafe { destroy(cur_entity, 1) };
                        cur_entity = 0;
                        ret_val = existing_path;
                    }
                    do_add = false;
                } else if (terrain_flags & 0x3) != 0 {
                    // Tile has water: paint terrain type index 3 (land) beneath the path first.
                    let (sel_x, sel_y, sel_size) = bfmap::selection(map);
                    let tx: i32 = get_from_memory(tile + TILE_POS_X);
                    let ty: i32 = get_from_memory(tile + TILE_POS_Y);
                    bfmap::sizing::set_selection(map, tx, ty, 1);

                    let terrain_mgr: u32 = get_from_memory(base + TERRAIN_MGR_RVA);
                    let info = if terrain_mgr != 0 {
                        let begin: u32 = get_from_memory(terrain_mgr + 0x10);
                        let end: u32 = get_from_memory(terrain_mgr + 0x14);
                        let count = (end.wrapping_sub(begin) as i32) / 0x30;
                        if (count as u32) > 3 {
                            begin.wrapping_add(0x90)
                        } else {
                            0
                        }
                    } else {
                        0
                    };

                    let painted = bfmap::painting::paint_cell(map, info);
                    bfmap::sizing::set_selection(map, sel_x, sel_y, sel_size as i32);

                    if !leaf_queries::has_undo_action(map_view, 3, 0)
                        || get_from_memory::<u8>(map_view + MAPVIEW_UNDO_FLAG) != 0
                    {
                        let (s_b, s_e, s_c) = empty_pool_string();
                        undo_buffer::add_undo_action(
                            map_view,
                            3,
                            0,
                            0,
                            0,
                            u32::MAX,
                            0,
                            0,
                            0,
                            0,
                            0,
                            s_b,
                            s_e,
                            s_c,
                        );
                    }
                    do_add = painted;
                }
            }
        }

        if do_add {
            let add_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 =
                unsafe { virtual_method(world_mgr, WORLD_VT_ADD_ENTITY) };
            if !low_byte_bool(unsafe { add_entity(world_mgr, cur_entity) }) {
                return 0;
            }
            if !is_undo {
                let entity_type: u32 = get_from_memory(cur_entity + ENTITY_TYPE);
                if staff_entity != 0 || type_id(entity_type) == HELI_PAD_TYPE_ID {
                    undo_buffer::clear_undo_actions(map_view, 1);
                } else {
                    let (s_b, s_e, s_c) = empty_pool_string();
                    undo_buffer::add_undo_action(
                        map_view,
                        1,
                        cur_entity as i32,
                        0,
                        0,
                        u32::MAX,
                        0,
                        0,
                        0,
                        0,
                        0,
                        s_b,
                        s_e,
                        s_c,
                    );
                }
            } else {
                let validate_pos: unsafe extern "thiscall" fn(u32, u32) =
                    unsafe { virtual_method(cur_entity, ENTITY_VT_VALIDATE_POS) };
                unsafe { validate_pos(cur_entity, 1) };
            }
        }

        // Cost / refund accounting by entity class.
        if cost != 0.0 && !cost.is_nan() {
            let gm = unsafe { ref_from_memory::<ZTGameMgr>(game_mgr) };
            let zs = unsafe { ref_from_memory::<ZooStatus>(game_mgr + ZOO_STATUS_OFFSET) };

            if is_undo && cost > 0.0 {
                let refund = -cost;
                if cur_entity != 0 && entity_is(cur_entity, CAST_ANIMAL_RVA) {
                    zs.refund_animal_cost(refund);
                    gm.add_cash(refund);
                } else if cur_entity != 0
                    && (entity_is(cur_entity, CAST_STAFF_RVA)
                        || type_id(get_from_memory(cur_entity + ENTITY_TYPE)) == HELI_PAD_TYPE_ID)
                {
                    // Staff and helipad placements do not refund on undo.
                } else {
                    zs.refund_construction(refund);
                    gm.add_cash(refund);
                }
            } else {
                if cur_entity != 0 && entity_is(cur_entity, CAST_ANIMAL_RVA) {
                    zs.buy_animal(cost);
                } else if cur_entity != 0 && entity_is(cur_entity, CAST_KEEPER_RVA) {
                    zs.spend_keeper_wages_1(cost);
                } else if cur_entity != 0 && entity_is(cur_entity, CAST_GUIDE_RVA) {
                    zs.spend_guide_wages(cost);
                } else if cur_entity != 0 && entity_is(cur_entity, CAST_MAINT_RVA) {
                    zs.spend_maint_wages(cost);
                } else if cur_entity != 0 && type_id(get_from_memory(cur_entity + ENTITY_TYPE)) == HELI_PAD_TYPE_ID {
                    zs.spend_keeper_wages_1(cost);
                } else {
                    zs.spend_construction(cost);
                }
                gm.subtract_cash(cost);
            }
        }
    }

    if cur_entity != 0 {
        if get_from_memory::<u8>(map_view + MAPVIEW_SUPPRESS_HABITAT) == 0 && !globals().zthabitatmgr_ptr().is_null() {
            globals().zthabitatmgr().entity_placed(cur_entity);
        }
        if get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) != 0 && was_moving {
            selection::set_selected_entity(map_view, cur_entity, true);
            let on_placed: unsafe extern "thiscall" fn(u32) =
                unsafe { virtual_method(cur_entity, ENTITY_VT_DROP) };
            unsafe { on_placed(cur_entity) };

            if staff_entity != 0 {
                unsafe { STAFFINFO_FORCE_UPDATE.original()(std::ptr::null::<c_void>()) };
            } else if entity_is(cur_entity, CAST_ANIMAL_RVA) {
                ZTAnimal::refresh_selected_animal_habitat_rating();
                unsafe { ANIMALINFO_FORCE_UPDATE.original()(std::ptr::null::<c_void>()) };
            } else if guest_entity != 0 {
                unsafe { GUESTINFO_FORCE_UPDATE.original()(std::ptr::null::<c_void>()) };
            }
        } else {
            let on_placed: unsafe extern "thiscall" fn(u32) =
                unsafe { virtual_method(cur_entity, ENTITY_VT_DROP) };
            unsafe { on_placed(cur_entity) };
        }
    }

    ret_val
}

/// `ZTMapView::placeEntityOnMap` (`0x004d9088`) with scripting event reporting and roof auto-hiding.
pub(crate) fn place_entity_on_map(map_view: u32, entity: u32, cost: f32, is_undo: bool) -> u32 {
    let placed = crate::scripting::sources::placing(entity, || {
        place_entity_on_map_inner(map_view, entity, cost, is_undo) as *const i32
    }) as u32;
    crate::roofs::entity_placed(entity, placed);
    placed
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(PLACE_ENTITY_ON_MAP)]
    unsafe extern "thiscall" fn place_entity_on_map_detour(
        this: *const u32,
        entity: *const u32,
        cost: f32,
        is_undo: i32,
    ) -> *const i32 {
        place_entity_on_map(this as u32, entity as u32, cost, (is_undo & 0xff) != 0) as *const i32
    }
}

pub(crate) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview::place_entity detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
