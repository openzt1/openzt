//! Undo execution on `ZTMapView`: `ZTMapView::undoLastAction` (`0x004de527`, subsuming its compiler split tail
//! `0x005b6710` reached from `0x004efcaa` and all non-contiguous basic-block ranges).
//!
//! Covers all 11 undo action kinds:
//! - `1`: undo placement (remove placed entity, or re-create & re-place replaced entity when `entity == 0`)
//! - `2`: undo removal (re-place removed entity; on failure with `suppress_habitat == 0`, displays dialog `0x9f`
//!   and returns early without clearing the undo buffer)
//! - `3`: undo terrain paint / elevation change (`getChangedTerrainBounds`, `terrainAboutToBeChanged`,
//!   `restoreTerrain`, `terrainChanged`, plus construction refund or terraform money-text update)
//! - `4..=8`: undo tank exhibit changes (`setTankHeight`, `setBaseLevel`, direct water level `+0x18c/+0x190`,
//!   `setWaterPurity`, `fill`/`drain`, plus construction refund)
//! - `9`: undo fence replacement pair (`replaceFence` + restore fence animation fields + construction refund)
//! - `10`: undo fence edge jump (`ZTFence::jumpTileEdge` under `GATE_CONVERSION_IN_PROGRESS_RVA`)
//! - `11`: undo habitat name and gate position (`ZTHabitat::setName`, `ZTHabitat::moveGateTo`)
//!
//! This module owns the single `#[detour(UNDO_LAST_ACTION_0)]` detour and wraps its body with
//! `crate::scripting::sources::undoing` so scripting events suppress build/buy/sell/remove reporting during undo.

use openzt_detour::{
    generated::{
        bfuimgr::CONFIRM_DIALOG_1,
        ztmapview::{SET_HIGHLIGHTED_ENTITY, UNDO_LAST_ACTION_0},
        ztui_terraform::SET_MONEY_TEXT,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::orientation,
    bfmap,
    bfuimgr::get_element,
    globals::{get_module_base, globals},
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
    vanilla_pool,
    zoostatus::ZooStatus,
    ztfence,
    ztgame::mgr::ztgamemgr::ZTGameMgr,
    zthabitat::{support::GATE_CONVERSION_IN_PROGRESS_RVA, tank_exhibit::ZTTankExhibit},
    zthabitatmgr::ZTHabitat,
    ztmapview::{
        entity_is, fences_and_habitats, is_cast_class, is_tank_habitat, map_tile_ptr, place_entity, removal,
        selection, terraform_mode, tile_habitat, undo_buffer,
    },
    ztunit::ZTUnit,
};

/// `BFApp::buildString` (`0x0041ca7f`), variadic `cdecl` invoked with one extra `u32` format argument.
const BUILD_STRING_1: FunctionDef<unsafe extern "cdecl" fn(u32, *mut [u32; 3], u32, u32) -> *mut [u32; 3]> =
    FunctionDef::new(0x0041_ca7f);

const WORLD_MGR_RVA: u32 = 0x0023_8040;
const GAME_MGR_RVA: u32 = 0x0023_8048;

const CAST_FENCE_RVA: u32 = 0x0023_8660;
const CAST_SCENERY_RVA: u32 = 0x0023_8670;
const CAST_UNIT_RVA: u32 = 0x0023_86b0;

const CONFIRM_DIALOG_TEXT_BASE_RVA: u32 = 0x0023_b944;
const CONFIRM_DIALOG_TEXT_OFF_RVA: u32 = 0x0023_b950;
const EXCLAIM_LAYOUT_RVA: u32 = 0x0023_cc18;

const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_UNDO_BUFFER: u32 = 0x374;
const MAPVIEW_UNDO_HEAD: u32 = 0x37c;
const MAPVIEW_SUPPRESS_HABITAT: u32 = 0x404;
const MAPVIEW_HIGHLIGHTED_ENTITY: u32 = 0x434;
const MAPVIEW_SELECTED_ENTITY: u32 = 0x438;

const NODE_PREV: u32 = 0x04;
const NODE_KIND: u32 = 0x08;
const NODE_ENTITY: u32 = 0x0c;
const NODE_ENTITY_TYPE: u32 = 0x10;
const NODE_WORLD_POS: u32 = 0x14;
const NODE_ROTATION: u32 = 0x20;
const NODE_COST: u32 = 0x24;
const NODE_P7: u32 = 0x28;
const NODE_P8: u32 = 0x2c;
const NODE_P9: u32 = 0x30;
const NODE_P10: u32 = 0x34;
const NODE_STRING: u32 = 0x38;

const ENTITY_NAME_BEGIN: u32 = crate::bfentity::NAME;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;


const TANK_CURRENT_WATER_TYPE: u32 = crate::zthabitat::tank_exhibit::tank_offsets::CURRENT_WATER_TYPE;
const TANK_PENDING_WATER_TYPE: u32 = crate::zthabitat::tank_exhibit::tank_offsets::PENDING_WATER_TYPE;
const TANK_IS_FILLED: u32 = crate::zthabitat::tank_exhibit::tank_offsets::FILLED;

const HABITAT_EXTERIOR_FLAG: u32 = 0x2c;
const ZOO_STATUS_OFFSET: u32 = 0x10;

const TYPE_VT_CREATE: u32 = 0x24;
const SCENERY_TYPE_VT_COST: u32 = 0xa4;
const UNIT_TYPE_VT_COST: u32 = 0xbc;
const SCENERY_VT_SELL_VALUE: u32 = 0x120;
const UNIT_VT_SELL_VALUE: u32 = 0x2a4;
const UI_ELEMENT_VT_SET_TEXT: u32 = 0xc4;

const FAILED_UNDO_STRING_ID: u32 = 0x9f;

/// Inlined `BFWorldMgr::verifyEntity` (`0x004efc6f..0x004efcb6` / `0x005b6710`): checks whether `entity` is
/// still present in `world_mgr`'s entity vector (`+0x80..+0x84`).
fn verify_world_entity(world_mgr: u32, entity: u32) -> bool {
    if entity == 0 || world_mgr == 0 {
        return false;
    }
    let mut cur: u32 = get_from_memory(world_mgr + 0x80);
    let end: u32 = get_from_memory(world_mgr + 0x84);
    while cur != end {
        let candidate: u32 = get_from_memory(cur);
        if candidate != 0 && candidate == entity {
            return true;
        }
        cur = cur.wrapping_add(4);
    }
    false
}

/// Restores saved fence animation fields (`+0x164`, `+0x160`, `+0x15c`) from an undo entry and refreshes the
/// fence's animation twice, matching `0x00487dcd..0x00487e05` and `0x004de7ac..0x004de7e0`.
fn restore_fence_anim_fields(fence: u32, node: u32) {
    let val_160: u32 = get_from_memory(node + NODE_P7);
    save_to_memory::<u8>(fence + crate::ztfence::BROKEN, 0);
    save_to_memory::<u32>(fence + crate::ztfence::CONDITION, val_160);
    unsafe { ztfence::set_animation(fence, 0, 0) };
    let val_15c: u32 = get_from_memory(node + NODE_P8);
    save_to_memory::<u32>(fence + crate::ztfence::STRENGTH, val_15c);
    unsafe { ztfence::set_animation(fence, 0, 0) };
}

fn spend_construction_and_cash(game_mgr: u32, amount: f32) {
    let gm = unsafe { ref_from_memory::<ZTGameMgr>(game_mgr) };
    let zs = unsafe { ref_from_memory::<ZooStatus>(game_mgr + ZOO_STATUS_OFFSET) };
    zs.spend_construction(amount);
    gm.subtract_cash(amount);
}

fn show_failed_undo_dialog(base: u32, entity: u32) {
    let text_id = u32::from(get_from_memory::<u16>(base + CONFIRM_DIALOG_TEXT_BASE_RVA))
        + u32::from(get_from_memory::<u16>(base + CONFIRM_DIALOG_TEXT_OFF_RVA));
    let element = get_element(text_id as i32);
    if element == 0 {
        return;
    }
    let app = crate::leaf_queries::app();
    let entity_name_cstr: u32 = get_from_memory(entity + ENTITY_NAME_BEGIN);
    let mut msg = [0u32; 3];
    unsafe { BUILD_STRING_1.original()(app, &mut msg as *mut [u32; 3], FAILED_UNDO_STRING_ID, entity_name_cstr) };
    let (copy_begin, copy_end, copy_cap) = undo_buffer::copy_pool_string(msg[0], msg[1]);
    let set_text: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32) =
        unsafe { virtual_method(element, UI_ELEMENT_VT_SET_TEXT) };
    unsafe { set_text(element, copy_begin, copy_end, copy_cap, 0) };
    let ui = crate::bfuimgr::ui_mgr();
    let layout = (base + EXCLAIM_LAYOUT_RVA) as *const i8;
    unsafe { CONFIRM_DIALOG_1.hooked()(ui as *const u32, 0, std::ptr::null(), 0, layout, 1, 0, 0, 0) };
    if msg[0] != 0 {
        vanilla_pool::free(msg[0], msg[2].wrapping_sub(msg[0]));
    }
}

/// Core implementation of `ZTMapView::undoLastAction` (`0x004de527`).
fn undo_last_action_inner(map_view: u32) {
    let base = get_module_base("zoo.exe") as u32;
    let head: u32 = get_from_memory(map_view + MAPVIEW_UNDO_HEAD);

    // Pre-scan: if 2+ removal actions (kind 2) carry a non-null entity, suppress habitat recalculation
    // (and failed-undo dialogs) for the batch.
    let mut seen_removal = false;
    let mut scan: u32 = get_from_memory(head);
    while scan != head {
        if get_from_memory::<u32>(scan + NODE_KIND) == 2 && get_from_memory::<u32>(scan + NODE_ENTITY) != 0 {
            if seen_removal {
                save_to_memory::<u8>(map_view + MAPVIEW_SUPPRESS_HABITAT, 1);
                break;
            }
            seen_removal = true;
        }
        scan = get_from_memory(scan);
    }

    let buffer = map_view + MAPVIEW_UNDO_BUFFER;
    undo_buffer::lock(buffer, true);

    // Reverse iteration over `std::list`: `it` starts at `head` (`rbegin().base()`), terminates when
    // `it == head->next` (`rend().base()`), and each step inspects `node = it->prev`.
    let mut it = head;
    loop {
        let cur_head: u32 = get_from_memory(map_view + MAPVIEW_UNDO_HEAD);
        let begin_node: u32 = get_from_memory(cur_head);
        if it == begin_node {
            break;
        }

        let node: u32 = get_from_memory(it + NODE_PREV);
        let kind: u32 = get_from_memory(node + NODE_KIND);

        match kind {
            1 | 2 => {
                let entity: u32 = get_from_memory(node + NODE_ENTITY);
                let entity_type: u32 = if entity == 0 {
                    get_from_memory(node + NODE_ENTITY_TYPE)
                } else if kind == 2 {
                    get_from_memory(entity + ENTITY_TYPE)
                } else {
                    let world_mgr: u32 = get_from_memory(base + WORLD_MGR_RVA);
                    if verify_world_entity(world_mgr, entity) {
                        get_from_memory(entity + ENTITY_TYPE)
                    } else {
                        0
                    }
                };

                if entity_type != 0 {
                    let scenery_type = if is_cast_class(entity_type, CAST_SCENERY_RVA) { entity_type } else { 0 };
                    let unit_type = if is_cast_class(entity_type, CAST_UNIT_RVA) { entity_type } else { 0 };
                    let mut cost_val = 0.0f32;

                    if kind == 1 {
                        if scenery_type != 0 {
                            let get_cost: unsafe extern "thiscall" fn(u32) -> f32 =
                                unsafe { virtual_method(scenery_type, SCENERY_TYPE_VT_COST) };
                            cost_val = unsafe { get_cost(scenery_type) };
                        } else if unit_type != 0 {
                            let get_cost: unsafe extern "thiscall" fn(u32) -> f32 =
                                unsafe { virtual_method(unit_type, UNIT_TYPE_VT_COST) };
                            cost_val = unsafe { get_cost(unit_type) };
                        }

                        if entity == 0 {
                            let create_fn: unsafe extern "thiscall" fn(u32, u32) -> u32 =
                                unsafe { virtual_method(entity_type, TYPE_VT_CREATE) };
                            let created = unsafe { create_fn(entity_type, 1) };
                            if created != 0 {
                                unsafe { orientation::set_world_pos(created, node + NODE_WORLD_POS) };
                                let rot: i32 = get_from_memory(node + NODE_ROTATION);
                                save_to_memory::<i32>(created + ENTITY_ROTATION, rot);
                                let neg_cost = -get_from_memory::<f32>(node + NODE_COST);
                                let placed = place_entity::place_entity_on_map(map_view, created, neg_cost, true);
                                if placed != 0 && entity_is(placed, CAST_FENCE_RVA) {
                                    restore_fence_anim_fields(placed, node);
                                }
                            }
                        } else {
                            let selected: u32 = get_from_memory(map_view + MAPVIEW_SELECTED_ENTITY);
                            if entity == selected {
                                if entity_is(selected, CAST_UNIT_RVA) && ZTUnit(selected).has_building_use_goal() {
                                    it = node;
                                    continue;
                                }
                                selection::set_selected_entity(map_view, 0, true);
                            }
                            if entity == get_from_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED_ENTITY) {
                                unsafe { SET_HIGHLIGHTED_ENTITY.original()(map_view as *const u32, std::ptr::null()) };
                            }
                            selection::clear_conflicting_entities(map_view, entity);
                            removal::remove_entity_from_map(map_view, entity, cost_val, 1, 0, 1);
                        }
                    } else {
                        // kind == 2: undo removal by placing the entity back on the map.
                        if scenery_type != 0 {
                            let scenery = if entity_is(entity, CAST_SCENERY_RVA) { entity } else { 0 };
                            if scenery != 0 {
                                let get_val: unsafe extern "thiscall" fn(u32) -> f32 =
                                    unsafe { virtual_method(scenery, SCENERY_VT_SELL_VALUE) };
                                cost_val = unsafe { get_val(scenery) };
                            }
                        } else if unit_type != 0 {
                            let unit = if entity_is(entity, CAST_UNIT_RVA) { entity } else { 0 };
                            if unit != 0 {
                                let get_val: unsafe extern "thiscall" fn(u32) -> f32 =
                                    unsafe { virtual_method(unit, UNIT_VT_SELL_VALUE) };
                                cost_val = unsafe { get_val(unit) };
                            }
                        }

                        let placed = place_entity::place_entity_on_map(map_view, entity, cost_val, true);
                        if placed == 0 && get_from_memory::<u8>(map_view + MAPVIEW_SUPPRESS_HABITAT) == 0 {
                            show_failed_undo_dialog(base, entity);
                            undo_buffer::lock(buffer, false);
                            return;
                        }
                    }
                }
            }
            3 => {
                let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                let (x, y, size) = bfmap::changed_terrain_bounds(map, true);
                if size > 0 && !globals().zthabitatmgr_ptr().is_null() {
                    globals().zthabitatmgr().terrain_about_to_be_changed(x, y, size);
                }
                bfmap::elevation::restore_terrain(map, true);
                if size > 0 && !globals().zthabitatmgr_ptr().is_null() {
                    globals().zthabitatmgr().terrain_changed();
                }

                let game_mgr: u32 = get_from_memory(base + GAME_MGR_RVA);
                let cost: f32 = get_from_memory(node + NODE_COST);
                if cost != 0.0 && !cost.is_nan() {
                    spend_construction_and_cash(game_mgr, -cost);
                } else {
                    let map_cost: f32 = get_from_memory(map + 0x58);
                    let display = if terraform_mode::can_afford(game_mgr + 0xc, map_cost) {
                        map_cost
                    } else {
                        -map_cost
                    };
                    unsafe { SET_MONEY_TEXT.original()(display) };
                }
            }
            4..=8 => {
                let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                let tx: i32 = get_from_memory(node + NODE_P7);
                let ty: i32 = get_from_memory(node + NODE_P8);
                let tile = map_tile_ptr(map, tx, ty);
                let hab = tile_habitat(tile);
                let tank_ptr = if is_tank_habitat(hab) { hab } else { 0 };
                if tank_ptr != 0 {
                    let val: u32 = get_from_memory(node + NODE_P9);
                    let tank = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr) };
                    let mut refund = true;
                    match kind {
                        4 => tank.set_tank_height(val as i32),
                        5 => tank.set_base_level(val as i32),
                        6 => {
                            save_to_memory::<u32>(tank_ptr + TANK_CURRENT_WATER_TYPE, val);
                            save_to_memory::<u32>(tank_ptr + TANK_PENDING_WATER_TYPE, val);
                        }
                        7 => tank.set_water_purity(val as i32),
                        8 => {
                            let want_filled = (val as i32) > 0;
                            if want_filled {
                                tank.fill();
                            } else {
                                tank.drain();
                            }
                            let is_filled = get_from_memory::<u8>(tank_ptr + TANK_IS_FILLED) != 0;
                            if is_filled != want_filled {
                                refund = false;
                            }
                        }
                        _ => unreachable!(),
                    }
                    if refund {
                        let game_mgr: u32 = get_from_memory(base + GAME_MGR_RVA);
                        let neg_cost = -get_from_memory::<f32>(node + NODE_COST);
                        spend_construction_and_cash(game_mgr, neg_cost);
                    }
                }
            }
            9 => {
                let ent1: u32 = get_from_memory(node + NODE_ENTITY);
                let cur_fence = if entity_is(ent1, CAST_FENCE_RVA) { ent1 } else { 0 };
                let saved_cost: f32 = get_from_memory(node + NODE_COST);

                // Consume the first entry of the pair and inspect the preceding entry (`node2`).
                it = node;
                let node2: u32 = get_from_memory(it + NODE_PREV);
                let ent2: u32 = get_from_memory(node2 + NODE_ENTITY);
                let old_fence = if entity_is(ent2, CAST_FENCE_RVA) { ent2 } else { 0 };

                let replaced = fences_and_habitats::replace_fence(map_view, cur_fence, old_fence, 0.0, true);
                if replaced != 0 {
                    restore_fence_anim_fields(replaced, node2);
                }
                let game_mgr: u32 = get_from_memory(base + GAME_MGR_RVA);
                spend_construction_and_cash(game_mgr, -saved_cost);
                it = node2;
                continue;
            }
            10 => {
                let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                let tx: i32 = get_from_memory(node + NODE_P7);
                let ty: i32 = get_from_memory(node + NODE_P8);
                let tile = map_tile_ptr(map, tx, ty);
                if tile != 0 {
                    let rot: i32 = get_from_memory(node + NODE_ROTATION);
                    if rot != -1 {
                        let edge_idx = (rot / 2) as u32;
                        let fence: u32 = get_from_memory(tile + 0x14 + edge_idx.wrapping_mul(4));
                        if entity_is(fence, CAST_FENCE_RVA) {
                            let flag_addr = base + GATE_CONVERSION_IN_PROGRESS_RVA;
                            let prev_flag: u8 = get_from_memory(flag_addr);
                            save_to_memory::<u8>(flag_addr, 1);
                            unsafe { ztfence::jump_tile_edge(fence) };
                            save_to_memory::<u8>(flag_addr, prev_flag);
                        }
                    }
                }
            }
            11 => {
                let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                let tx: i32 = get_from_memory(node + NODE_P7);
                let ty: i32 = get_from_memory(node + NODE_P8);
                let tile = map_tile_ptr(map, tx, ty);
                if tile != 0 {
                    let hab = tile_habitat(tile);
                    if hab != 0 && get_from_memory::<u8>(hab + HABITAT_EXTERIOR_FLAG) == 0 {
                        unsafe { ref_from_memory::<ZTHabitat>(hab) }.set_name(node + NODE_STRING);
                    }
                    let gate_rot: i32 = get_from_memory(node + NODE_ROTATION);
                    if gate_rot != -1 {
                        let gx: i32 = get_from_memory(node + NODE_P9);
                        let gy: i32 = get_from_memory(node + NODE_P10);
                        let gate_tile = map_tile_ptr(map, gx, gy);
                        if gate_tile != 0 && hab != 0 {
                            unsafe { ref_from_memory::<ZTHabitat>(hab) }.move_gate_to(gate_tile, gate_rot as u32);
                        }
                    }
                }
            }
            _ => {}
        }

        it = node;
    }

    save_to_memory::<u8>(map_view + MAPVIEW_SUPPRESS_HABITAT, 0);
    undo_buffer::clear_undo_actions(map_view, 0);
    undo_buffer::lock(buffer, false);
}

/// `ZTMapView::undoLastAction` (`0x004de527`) with scripting event suppression.
pub(crate) fn undo_last_action(map_view: u32) {
    let _undoing = crate::scripting::sources::undoing();
    undo_last_action_inner(map_view);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(UNDO_LAST_ACTION_0)]
    unsafe extern "thiscall" fn undo_last_action_detour(this: *const u32) {
        undo_last_action(this as u32);
    }
}

pub(crate) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview::undo_last_action detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
