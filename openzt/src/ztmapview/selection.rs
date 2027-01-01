//! Map-view selection, conflicting-entity tracking, pickup, and cancellation:
//! `ZTMapView::clearConflictingEntities` (`0x0040248a`), `ZTMapView::prepareToDeleteEntity` (`0x0041e145`),
//! `ZTMapView::removeSelectedEntity` (`0x0048d065`), `ZTMapView::setSelectedEntity` (`0x004b2322`, subsuming
//! compiler tail-split `0x0048d0c3`), `ZTMapView::cancelEntityMove` (`0x00443df7`),
//! `ZTMapView::cancelCurrentOperation` (`0x004f9621`), and `ZTMapView::pickUpSelectedEntity` (`0x0046ab75`).

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        standalone::CLICK_LOAD_1,
        uiscrollingregion::CLEAR_SELECTION,
        ztmapview::{
            CANCEL_CURRENT_OPERATION, CANCEL_ENTITY_MOVE, CLEAR_CONFLICTING_ENTITIES, GET_HABITAT, HIGHLIGHT_MAP,
            PICK_UP_SELECTED_ENTITY, PREPARE_TO_DELETE_ENTITY, REMOVE_SELECTED_ENTITY, SET_HIGHLIGHTED_ENTITY,
            SET_SELECTED_ENTITY_0, USE_CURSOR,
        },
        ztui_animalinfo::{FORCE_UPDATE as ANIMALINFO_FORCE_UPDATE, SHOW as ANIMALINFO_SHOW},
        ztui_cbuildinginfo::SHOW as CBUILDINGINFO_SHOW,
        ztui_guestinfo::SHOW as GUESTINFO_SHOW,
        ztui_habitatinfo::{SELECT_TANK_BUTTON, SET_HABITAT},
        ztui_heliinfo::SHOW as HELIINFO_SHOW,
        ztui_ncbuildinginfo::SHOW as NCBUILDINGINFO_SHOW,
        ztui_showpanel::{SELECT_SHOW_TAB, SET_EXHIBIT, SHOW_0 as SHOWPANEL_HIDE, SHOW_1 as SHOWPANEL_SHOW},
        ztui_staffinfo::{FORCE_UIUPDATE as STAFFINFO_FORCE_UPDATE, SHOW as STAFFINFO_SHOW},
    },
};
use openzt_detour_macro::detour_mod;

use crate::{
    bfentity::orientation,
    bfentitytype,
    bfmap,
    bfuimgr::{self, get_element},
    globals::{get_module_base, globals},
    gxmixer, msvc_deque, std_containers, std_vectors,
    type_setters::is_cast_class,
    ui_leaves,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_pool, ztanimal,
    zthabitatmgr::ZTHabitat,
    ztmapview::{entity_is, placement_preview, removal, temp_entities},
    ztui_panels,
    ztunit::ZTUnit,
};

/// Vanilla helpers missing from `generated.rs` (mostly UI show/hide/selection and RB-tree erase).
use openzt_detour::generated::msvc_std_tree20::ERASE_KEY_0X47F919;
use openzt_detour::generated::bfentity::SET_DRAW_SELECTION_GRAPHIC;
use openzt_detour::generated::ztui_animalinfo;
use openzt_detour::generated::ztui_multianimal::SET_SELECTION as MULTIANIMAL_SET_SELECTION;
use openzt_detour::generated::ztui_guestinfo;
use openzt_detour::generated::ztui_multiguest::SET_SELECTION as MULTIGUEST_SET_SELECTION;
use openzt_detour::generated::ztui_heliinfo;
use openzt_detour::generated::ztui_staffinfo;
use openzt_detour::generated::ztui_multistaff::SET_SELECTION as MULTISTAFF_SET_SELECTION;
use openzt_detour::generated::ztui_ncbuildinginfo;
use openzt_detour::generated::ztui_cbuildinginfo;
use openzt_detour::generated::ztui_filterinfo;
use openzt_detour::generated::ztui_general::ARE_PLAQUES_SHOWN;
use openzt_detour::generated::ztui_general::COUNT_PANELS_SHOWN;

const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_SCROLL_REGION: u32 = 0x364;
const MAPVIEW_TEMP_ENTITY_HEAD: u32 = 0x36c;
const MAPVIEW_UNDO_FLAG: u32 = 0x380;
const MAPVIEW_PLACE_GATE_FLAG: u32 = 0x3ae;
const MAPVIEW_PLACE_GATE_FLAG2: u32 = 0x3af;
const MAPVIEW_PLACE_GATE_FLAG3: u32 = 0x3b0;
const MAPVIEW_PLACE_GATE_TYPE: u32 = 0x3b4;
const MAPVIEW_BULLDOZER_MODE: u32 = 0x3f4;
const MAPVIEW_TERRAFORM_MODE: u32 = 0x3f8;
const MAPVIEW_ASSIGN_MODE: u32 = 0x3fc;
const MAPVIEW_IS_BULLDOZER_UI: u32 = 0x405;
const MAPVIEW_IS_MOVING_ENTITY: u32 = 0x40c;
const MAPVIEW_SAVED_POS: u32 = 0x410;
const MAPVIEW_SAVED_ROT: u32 = 0x41c;
const MAPVIEW_SAVED_MAP_FIELD: u32 = 0x420;
const MAPVIEW_HIGHLIGHTED: u32 = 0x434;
const MAPVIEW_SELECTED: u32 = 0x438;
const MAPVIEW_IS_FOLLOWED: u32 = 0x43c;
const MAPVIEW_CONFLICTING_TREE: u32 = 0x440;
const MAPVIEW_CONFLICTING_COUNT: u32 = 0x444;
const MAPVIEW_MOVING_FLAG_45A: u32 = 0x45a;
const MAPVIEW_NORMAL_HL_COLOR: u32 = 0x4f8;
const MAPVIEW_BULLDOZER_HL_COLOR: u32 = 0x508;

const ENTITY_MIXER: u32 = 0x74;
const ENTITY_QUEUE: u32 = 0x8c;
const ENTITY_VIRTUAL_POS: u32 = 0xb4;
const ENTITY_WORLD_POS: u32 = crate::bfentity::POSITION;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;
const ENTITY_PICKED_UP: u32 = 0x143;
const WORLD_ENTITY_BEGIN: u32 = 0x80;
const WORLD_ENTITY_END: u32 = 0x84;

const CAST_FENCE_RVA: u32 = 0x0023_8660;
const CAST_SCENERY_RVA: u32 = 0x0023_8670;
const CAST_BUILDING_RVA: u32 = 0x0023_8680;
const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
const CAST_UNIT_RVA: u32 = 0x0023_86b0;
const CAST_GUEST_RVA: u32 = 0x0023_8700;
const CAST_STAFF_RVA: u32 = 0x0023_8710;
const CAST_TANK_FILTER_RVA: u32 = 0x0023_87a0;
const GATE_CREATE_FLAG_RVA: u32 = 0x0023_51a4;
const PICKUP_SOUND_RVA: u32 = 0x0023_c878;
const TANK_UI_FLAG_RVA: u32 = 0x0023_ead4;
const ANIM_CACHE_PTR_RVA: u32 = 0x0023_8044;

const TREE20_NODE_BYTES: u32 = 0x14;
const HELI_PAD_TYPE_ID: i32 = 0x1f5f;
const HELI_STAFF_TYPE_ID: i32 = 0x254e;
const SHOW_STAND_TYPE_ID_1: i32 = 0x1941;
const SHOW_STAND_TYPE_ID_2: i32 = 0x1a92;

fn type_id(entity_type: u32) -> i32 {
    let get_id: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(entity_type, 0x20) };
    unsafe { get_id(entity_type) }
}

fn set_entity_highlight(entity: u32, enabled: u32, color_ptr: u32) {
    let set_hl: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(entity, 0xd0) };
    unsafe { set_hl(entity, enabled, color_ptr) };
}

fn world_contains_entity(entity: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let world = globals().ztworldmgr_ptr() as u32;
    let mut cur: u32 = get_from_memory(world + WORLD_ENTITY_BEGIN);
    let end: u32 = get_from_memory(world + WORLD_ENTITY_END);
    while cur != end {
        let entry: u32 = get_from_memory(cur);
        if entry != 0 && entry == entity {
            return true;
        }
        cur += 4;
    }
    false
}

fn free_tree20_subtree(node: u32) {
    let mut cur = node;
    while cur != 0 {
        let right: u32 = get_from_memory(cur + 0xc);
        if right != 0 {
            free_tree20_subtree(right);
        }
        let left: u32 = get_from_memory(cur + 8);
        vanilla_pool::free(cur, TREE20_NODE_BYTES);
        cur = left;
    }
}

/// `ZTMapView::clearConflictingEntities` (`0x0040248a`): unhighlights and removes `entity` from the conflicting
/// entities set (`+0x440`), or unhighlights and clears the entire set when `entity == 0`.
pub(crate) fn clear_conflicting_entities(map_view: u32, entity: u32) {
    let tree = map_view + MAPVIEW_CONFLICTING_TREE;
    let head: u32 = get_from_memory(tree);
    if entity == 0 {
        let mut node: u32 = get_from_memory(head + 8);
        while node != get_from_memory::<u32>(tree) {
            let item: u32 = get_from_memory(node + 0x10);
            set_entity_highlight(item, 0, 0);
            let right: u32 = get_from_memory(node + 0xc);
            if right != 0 {
                node = right;
                let mut left: u32 = get_from_memory(node + 8);
                while left != 0 {
                    node = left;
                    left = get_from_memory(node + 8);
                }
            } else {
                let mut parent: u32 = get_from_memory(node + 4);
                while node == get_from_memory::<u32>(parent + 0xc) {
                    node = parent;
                    parent = get_from_memory(node + 4);
                }
                if get_from_memory::<u32>(node + 0xc) != parent {
                    node = parent;
                }
            }
        }
        if get_from_memory::<u32>(map_view + MAPVIEW_CONFLICTING_COUNT) != 0 {
            let head: u32 = get_from_memory(tree);
            let root: u32 = get_from_memory(head + 4);
            free_tree20_subtree(root);
            save_to_memory::<u32>(head + 8, head);
            save_to_memory::<u32>(head + 4, 0);
            save_to_memory::<u32>(head + 0xc, head);
            save_to_memory::<u32>(map_view + MAPVIEW_CONFLICTING_COUNT, 0);
        }
    } else {
        let mut found = 0u32;
        let key = entity;
        std_containers::tree_find(tree, &mut found as *mut u32 as u32, &key as *const u32 as u32);
        if found != head {
            set_entity_highlight(entity, 0, 0);
            unsafe { ERASE_KEY_0X47F919.original()(tree as *const u32, &key as *const u32) };
        }
    }
}

/// `ZTMapView::prepareToDeleteEntity` (`0x0041e145`): cancels an active move if deleting the picked-up animal,
/// clears highlight/selection if they point at `entity`, and removes `entity` from conflicting entities.
pub(crate) fn prepare_to_delete_entity(map_view: u32, entity: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if crate::reimplementation_tests::map_view_recorder::intercept_prepare_to_delete(entity) {
        return;
    }
    if entity_is(entity, CAST_ANIMAL_RVA) && entity == temp_entities::get_temp_entity(map_view) {
        cancel_entity_move(map_view, 1);
    }
    let highlighted: u32 = get_from_memory(map_view + MAPVIEW_HIGHLIGHTED);
    if highlighted != 0 && entity == highlighted {
        unsafe { SET_HIGHLIGHTED_ENTITY.original()(map_view as *const u32, std::ptr::null()) };
    }
    let selected: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if selected != 0 && entity == selected {
        set_selected_entity(map_view, 0, true);
    }
    clear_conflicting_entities(map_view, entity);
}

/// `ZTMapView::removeSelectedEntity` (`0x0048d065`): clears highlight/selection on the selected entity, sets the
/// undo flag when appropriate, and calls `removeEntity`.
pub(crate) fn remove_selected_entity(map_view: u32, delete_now: i8) {
    let selected: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if selected == 0 {
        return;
    }
    if selected == get_from_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED) {
        save_to_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED, 0);
    }
    set_selected_entity(map_view, 0, true);
    if delete_now == 0 {
        let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
        if get_from_memory::<u8>(bulldozer + 8) == 0 {
            save_to_memory::<u8>(map_view + MAPVIEW_UNDO_FLAG, 1);
        }
    }
    removal::remove_entity(map_view, selected, delete_now);
}

/// `ZTMapView::setSelectedEntity` (`0x004b2322`, subsuming compiler tail-split `0x0048d0c3`): updates selection
/// graphics, hides the previous entity's info panel, stores the new selection, and shows its info panel when
/// `show_panel` is true.
pub(crate) fn set_selected_entity(map_view: u32, entity: u32, show_panel: bool) {
    let prev: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if entity != prev {
        if prev != 0 {
            unsafe { SET_DRAW_SELECTION_GRAPHIC.original()(prev as *const u32, 0) };
            let cur_sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
            if cur_sel == get_from_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED) {
                let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
                let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(bulldozer, 8) };
                let color_ptr = if low_byte_bool(unsafe { is_active(bulldozer) }) {
                    map_view + MAPVIEW_BULLDOZER_HL_COLOR
                } else {
                    map_view + MAPVIEW_NORMAL_HL_COLOR
                };
                set_entity_highlight(cur_sel, 1, color_ptr);
            } else {
                set_entity_highlight(cur_sel, 0, 0);
            }
            let cur_sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
            if world_contains_entity(cur_sel) {
                let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
                if entity_is(sel, CAST_ANIMAL_RVA) {
                    unsafe { ztui_animalinfo::HIDE.original()() };
                    unsafe { MULTIANIMAL_SET_SELECTION.original()(0) };
                    if !entity_is(entity, CAST_ANIMAL_RVA) {
                        ztui_panels::hide_keeper_info();
                        let temp = temp_entities::get_temp_entity(map_view);
                        if temp == 0 || !entity_is(temp, CAST_ANIMAL_RVA) {
                            ztui_panels::hide_info_plaque();
                        }
                    }
                } else if entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_GUEST_RVA) {
                    unsafe { ztui_guestinfo::HIDE.original()() };
                    unsafe { MULTIGUEST_SET_SELECTION.original()(0 as *const i32) };
                } else if entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_STAFF_RVA) {
                    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
                    if type_id(get_from_memory(sel + ENTITY_TYPE)) == HELI_STAFF_TYPE_ID {
                        unsafe { ztui_heliinfo::HIDE.original()() };
                    } else {
                        unsafe { ztui_staffinfo::HIDE.original()() };
                        unsafe { MULTISTAFF_SET_SELECTION.original()(0 as *const i32) };
                        bfuimgr::deselect_element(0xdfa);
                    }
                } else {
                    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
                    let scenery = if entity_is(sel, CAST_SCENERY_RVA) { sel } else { 0 };
                    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
                    if entity_is(sel, CAST_BUILDING_RVA) {
                        let is_on_map: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(scenery, 0xa4) };
                        if low_byte_bool(unsafe { is_on_map(scenery) }) {
                            let btype: u32 = get_from_memory(sel + ENTITY_TYPE);
                            if type_id(btype) == HELI_PAD_TYPE_ID {
                                unsafe { ztui_heliinfo::HIDE.original()() };
                            } else if get_from_memory::<u8>(btype + 0x23d) == 0 {
                                unsafe { ztui_ncbuildinginfo::HIDE.original()() };
                            } else {
                                unsafe { ztui_cbuildinginfo::HIDE.original()() };
                            }
                            let tid = type_id(btype);
                            if tid == SHOW_STAND_TYPE_ID_1 || tid == SHOW_STAND_TYPE_ID_2 {
                                unsafe { SHOWPANEL_HIDE.original()() };
                            }
                        }
                    } else if scenery != 0 {
                        let is_on_map: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(scenery, 0xa4) };
                        if low_byte_bool(unsafe { is_on_map(scenery) })
                            && entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_TANK_FILTER_RVA)
                        {
                            unsafe { ztui_filterinfo::HIDE.original()() };
                        }
                    }
                }
            }
            save_to_memory::<u8>(map_view + MAPVIEW_IS_FOLLOWED, 0);
        }
        save_to_memory::<u32>(map_view + MAPVIEW_SELECTED, entity);
    }

    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if sel == 0 {
        return;
    }
    unsafe { SET_DRAW_SELECTION_GRAPHIC.original()(sel as *const u32, 1) };
    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    let on_map = if world_contains_entity(sel) {
        let is_on_map: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(sel, 0xa4) };
        low_byte_bool(unsafe { is_on_map(sel) })
    } else {
        false
    };
    if !on_map {
        save_to_memory::<u32>(map_view + MAPVIEW_SELECTED, 0);
        return;
    }

    if show_panel {
        let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
        if entity_is(sel, CAST_ANIMAL_RVA) {
            unsafe { ANIMALINFO_SHOW.original()() };
            unsafe { MULTIANIMAL_SET_SELECTION.original()(get_from_memory(map_view + MAPVIEW_SELECTED)) };
        } else if entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_GUEST_RVA) {
            unsafe { GUESTINFO_SHOW.original()() };
            unsafe { MULTIGUEST_SET_SELECTION.original()(get_from_memory(map_view + MAPVIEW_SELECTED)) };
        } else if entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_STAFF_RVA) {
            unsafe { STAFFINFO_SHOW.original()() };
            unsafe { MULTISTAFF_SET_SELECTION.original()(get_from_memory(map_view + MAPVIEW_SELECTED)) };
        } else if entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_BUILDING_RVA) {
            let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
            let btype: u32 = get_from_memory(sel + ENTITY_TYPE);
            if type_id(btype) == HELI_PAD_TYPE_ID {
                unsafe { HELIINFO_SHOW.original()() };
            } else if get_from_memory::<u8>(btype + 0x23d) == 0 {
                unsafe { NCBUILDINGINFO_SHOW.original()() };
            } else {
                unsafe { CBUILDINGINFO_SHOW.original()() };
            }
            let tid = type_id(btype);
            if tid == SHOW_STAND_TYPE_ID_1 || tid == SHOW_STAND_TYPE_ID_2 {
                let hab = globals().zthabitatmgr().habitat_seen_from_building(sel);
                if hab != 0 && unsafe { ref_from_memory::<ZTHabitat>(hab) }.is_show_tank() {
                    unsafe { SET_EXHIBIT.original()(hab as i32) };
                    unsafe { SELECT_SHOW_TAB.original()(0x2b77) };
                    unsafe { SHOWPANEL_SHOW.original()() };
                }
            }
        } else if entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_FENCE_RVA) {
            let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
            let ftype: u32 = get_from_memory(sel + ENTITY_TYPE);
            let sub_begin: u32 = get_from_memory(ftype + 0xa4);
            let sub_end: u32 = get_from_memory(ftype + 0xa8);
            let first_byte = if sub_end > sub_begin { get_from_memory::<u8>(sub_begin) } else { 0 };
            if first_byte == b'g' {
                let base = get_module_base("zoo.exe") as u32;
                let was_tank_ui = get_from_memory::<u8>(base + TANK_UI_FLAG_RVA);
                let radio = get_element(0x401);
                if radio != 0 {
                    let btn = get_element(0x41a);
                    if btn != 0 && ((get_from_memory::<u32>(btn + 0x7c) >> 3) & 1) == 0 {
                        ui_leaves::select_radio_button(radio, btn);
                        let select_btn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(btn, 0x50) };
                        let post_select: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(btn, 0xa4) };
                        unsafe {
                            select_btn(btn);
                            post_select(btn);
                        }
                    }
                }
                let hab = unsafe { GET_HABITAT.original()(map_view as *const u32, sel as i32) };
                unsafe { SET_HABITAT.original()(hab as *const i32) };
                if was_tank_ui == 0 {
                    unsafe { SELECT_TANK_BUTTON.original()() };
                }
            }
        } else if entity_is(get_from_memory(map_view + MAPVIEW_SELECTED), CAST_TANK_FILTER_RVA) {
            unsafe { ztui_filterinfo::SHOW.original()() };
        }
    }

    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if sel != 0 {
        let on_select: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(sel, 0x9c) };
        unsafe { on_select(sel, 0) };
    }
}

/// `ZTMapView::cancelEntityMove` (`0x00443df7`): restores a picked-up entity to its saved world position and
/// rotation, re-adds it to the map, optionally reselects it, clears the temp entity, and refreshes the info panel.
pub(crate) fn cancel_entity_move(map_view: u32, reselect: u32) {
    if get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) == 0 {
        return;
    }
    save_to_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY, 0);
    let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
    let first: u32 = get_from_memory(head);
    if first == head {
        return;
    }
    let temp: u32 = get_from_memory(first + 8);
    let entity: u32 = get_from_memory(temp + 0x10);
    let saved_pos = [
        get_from_memory::<i32>(map_view + MAPVIEW_SAVED_POS),
        get_from_memory::<i32>(map_view + MAPVIEW_SAVED_POS + 4),
        get_from_memory::<i32>(map_view + MAPVIEW_SAVED_POS + 8),
    ];
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let vpos = bfmap::world_to_virtual(map, saved_pos);
    save_to_memory::<[i32; 3]>(entity + ENTITY_VIRTUAL_POS, vpos);
    unsafe { orientation::set_world_pos(entity, map_view + MAPVIEW_SAVED_POS) };
    let saved_rot: u32 = get_from_memory(map_view + MAPVIEW_SAVED_ROT);
    save_to_memory::<u32>(entity + ENTITY_ROTATION, saved_rot);

    let mixer = entity + ENTITY_MIXER;
    let idx: u32 = get_from_memory(mixer + 0x58);
    let begin: u32 = get_from_memory(mixer);
    let end: u32 = get_from_memory(mixer + 4);
    let count = ((end as i32).wrapping_sub(begin as i32) / 0xc) as u32;
    let anim_set: u32 = if idx < count { get_from_memory(begin + idx * 0xc) } else { 0 };
    let mut local_flag: u8 = 0;
    let dir_to_set: unsafe extern "thiscall" fn(u32, u32, *mut u8, u32, u32) -> u32 = unsafe { virtual_method(entity, 0x80) };
    let new_set = unsafe { dir_to_set(entity, saved_rot, &mut local_flag as *mut u8, anim_set, 0) };
    gxmixer::set_set(mixer, new_set, local_flag);

    let add_to_map: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(entity, 0x74) };
    unsafe { add_to_map(entity) };
    save_to_memory::<u8>(entity + ENTITY_PICKED_UP, 0);
    if (reselect & 0xff) != 0 {
        set_selected_entity(map_view, entity, true);
    }
    let post_place: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(entity, 0xc8) };
    unsafe { post_place(entity) };
    save_to_memory::<u32>(temp + 0x10, 0);
    placement_preview::set_temp_entity(map_view, 0, 0, false, true, true);
    unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };

    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if entity_is(sel, CAST_STAFF_RVA) {
        unsafe { STAFFINFO_FORCE_UPDATE.original()(std::ptr::null::<c_void>()) };
        return;
    }
    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if entity_is(sel, CAST_ANIMAL_RVA) {
        crate::ztanimal::ZTAnimal::refresh_selected_animal_habitat_rating();
        unsafe { ANIMALINFO_FORCE_UPDATE.original()(std::ptr::null::<c_void>()) };
    }
}

/// `ZTMapView::cancelCurrentOperation` (`0x004f9621`): exits the highest-priority active UI overlay, edit mode,
/// gate placement, plaque, entity move, selection, or panel; opens the load menu if nothing is active and
/// `allow_load_menu` is non-zero.
pub(crate) fn cancel_current_operation(map_view: u32, allow_load_menu: u32) {
    let temp_entity = temp_entities::get_temp_entity(map_view);

    let overlay = get_element(0x26);
    if overlay != 0 && (get_from_memory::<u32>(overlay + 0x7c) & 1) == 0 {
        let hide: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(overlay, 0x48) };
        unsafe { hide(overlay) };
        return;
    }

    let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
    let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(bulldozer, 8) };
    if low_byte_bool(unsafe { is_active(bulldozer) }) {
        let exit_mode: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(bulldozer, 0x1c) };
        unsafe { exit_mode(bulldozer, allow_load_menu) };
        return;
    }

    if get_from_memory::<u8>(map_view + MAPVIEW_IS_BULLDOZER_UI) != 0 {
        bfuimgr::deselect_element(0xca8);
        return;
    }

    let assign: u32 = get_from_memory(map_view + MAPVIEW_ASSIGN_MODE);
    let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(assign, 8) };
    if low_byte_bool(unsafe { is_active(assign) }) {
        let exit_mode: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(assign, 0x1c) };
        unsafe { exit_mode(assign, allow_load_menu) };
        return;
    }

    let terraform: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
    let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(terraform, 8) };
    if low_byte_bool(unsafe { is_active(terraform) }) {
        let exit_mode: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(terraform, 0x1c) };
        unsafe { exit_mode(terraform, allow_load_menu) };
        return;
    }

    if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG) != 0 {
        save_to_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG, 0);
        save_to_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG2, 0);
        save_to_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG3, 1);
        unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
        let gate_type: u32 = get_from_memory(map_view + MAPVIEW_PLACE_GATE_TYPE);
        let flag = u32::from(get_from_memory::<u8>(get_module_base("zoo.exe") as u32 + GATE_CREATE_FLAG_RVA));
        let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(gate_type, 0x24) };
        let new_entity = unsafe { create(gate_type, flag) };
        placement_preview::set_temp_entity(map_view, new_entity, 0, false, true, true);
        let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
        let first_temp: u32 = get_from_memory(get_from_memory::<u32>(head) + 8);
        if first_temp != 0 && get_from_memory::<u8>(first_temp + 0xb) != 0 {
            unsafe { HIGHLIGHT_MAP.original()(map_view as *const u32, 1) };
        }
        return;
    }

    if low_byte_bool(unsafe { ARE_PLAQUES_SHOWN.original()() as u32 }) {
        ztui_panels::hide_plaques(0);
        return;
    }

    if temp_entity != 0 {
        cancel_entity_move(map_view, 1);
        let scroll: u32 = get_from_memory(map_view + MAPVIEW_SCROLL_REGION);
        if scroll != 0 {
            unsafe { CLEAR_SELECTION.original()(scroll as *const u32) };
        }
        return;
    }

    if get_from_memory::<u32>(map_view + MAPVIEW_SELECTED) != 0 {
        set_selected_entity(map_view, 0, true);
        return;
    }

    let elem = get_element(0x3ee);
    if elem != 0 && ((get_from_memory::<u32>(elem + 0x7c) >> 3) & 1) != 0 {
        bfuimgr::deselect_element(0x3ee);
        return;
    }

    if unsafe { COUNT_PANELS_SHOWN.original()() } >= 1 {
        crate::ztui_panels::hide_all_layouts(0);
        return;
    }

    if (allow_load_menu & 0xff) != 0 {
        unsafe { CLICK_LOAD_1.original()() };
    }
}

/// `ZTMapView::pickUpSelectedEntity` (`0x0046ab75`): picks up the currently selected movable entity, plays its
/// pickup sound, detaches unit/animal/guest state, removes it from the map, saves its prior transform for
/// cancellation, and resets its mixer to the idle animation.
pub(crate) fn pick_up_selected_entity(map_view: u32) {
    let entity: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    if entity == 0 {
        return;
    }
    let etype: u32 = get_from_memory(entity + ENTITY_TYPE);
    if get_from_memory::<u8>(etype + 0x55) == 0 {
        return;
    }
    let base = get_module_base("zoo.exe") as u32;
    if etype != 0 {
        let is_egg_animal = is_cast_class(etype, CAST_ANIMAL_RVA) && get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::EGG) != 0;
        if !is_egg_animal {
            let sound = unsafe { bfentitytype::find_sound(get_from_memory(entity + ENTITY_TYPE), base + PICKUP_SOUND_RVA) };
            if sound != 0 {
                let play: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(sound, 0x2c) };
                unsafe { play(sound) };
            }
        }
    }
    ztui_panels::hide_object_panels(0);
    set_selected_entity(map_view, 0, true);

    if entity_is(entity, CAST_UNIT_RVA) {
        ZTUnit(entity).remove_from_building_if_present();
        msvc_deque::clear_mixer_queue(entity + ENTITY_QUEUE);
        let slot_198: unsafe extern "thiscall" fn(u32, u32, u32, u32) = unsafe { virtual_method(entity, 0x198) };
        let slot_19c: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(entity, 0x19c) };
        let slot_2c4: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(entity, 0x2c4) };
        unsafe {
            slot_198(entity, 1, 1, 1);
            slot_19c(entity);
            slot_2c4(entity);
        }
    }

    let saved_x: u32 = get_from_memory(entity + ENTITY_WORLD_POS);
    let saved_y: u32 = get_from_memory(entity + ENTITY_WORLD_POS + 4);
    let saved_z: u32 = get_from_memory(entity + ENTITY_WORLD_POS + 8);
    let saved_rot: u32 = get_from_memory(entity + ENTITY_ROTATION);

    let animal = if entity_is(entity, CAST_ANIMAL_RVA) {
        if get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::ESCAPED) != 0 {
            ztanimal::ZTAnimal(entity).box_animal();
        }
        entity
    } else {
        0
    };

    if entity_is(entity, CAST_GUEST_RVA) {
        let slot_294: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(entity, 0x294) };
        unsafe { slot_294(entity, 0) };
    }

    save_to_memory::<u8>(entity + ENTITY_PICKED_UP, 1);
    let remove_from_map: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(entity, 0x78) };
    unsafe { remove_from_map(entity, 0) };
    placement_preview::set_temp_entity(map_view, entity, 0, false, false, false);
    save_to_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY, 1);
    save_to_memory::<u8>(map_view + MAPVIEW_MOVING_FLAG_45A, 0);
    save_to_memory::<u32>(map_view + MAPVIEW_SAVED_POS, saved_x);
    save_to_memory::<u32>(map_view + MAPVIEW_SAVED_POS + 4, saved_y);
    save_to_memory::<u32>(map_view + MAPVIEW_SAVED_POS + 8, saved_z);
    save_to_memory::<u32>(map_view + MAPVIEW_SAVED_ROT, saved_rot);
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    save_to_memory::<u32>(map_view + MAPVIEW_SAVED_MAP_FIELD, get_from_memory::<u32>(map + 0x10));

    if animal != 0 && (get_from_memory::<u8>(animal + crate::ztanimal::animal_offsets::BOXED) != 0 || get_from_memory::<u8>(animal + crate::ztanimal::animal_offsets::EGG) != 0) {
        return;
    }
    let get_idle: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity, 0x8c) };
    let idle = unsafe { get_idle(entity, 1) };
    if idle == 0 {
        let etype: u32 = get_from_memory(entity + ENTITY_TYPE);
        let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(etype, 0x14) };
        unsafe { get_class(etype) };
        return;
    }
    save_to_memory::<u32>(idle + 0x20, get_from_memory::<u32>(idle + 0x20).wrapping_add(1));
    let anim_cache: u32 = get_from_memory(base + ANIM_CACHE_PTR_RVA);
    save_to_memory::<u32>(idle + 0x1c, get_from_memory::<u32>(anim_cache + 0x20));
    let link = [idle, 0u32, 0u32];
    let mut links_vec = [0u32; 3];
    std_vectors::mixer_links_push_back(&mut links_vec as *mut [u32; 3] as u32, link.as_ptr() as u32);
    let mixer = entity + ENTITY_MIXER;
    gxmixer::set_base(mixer, &links_vec as *const [u32; 3] as u32, true);
    unsafe { gxmixer::total_clear(mixer) };
    let mut cur = links_vec[0];
    while cur != links_vec[1] {
        let ptr: u32 = get_from_memory(cur);
        if ptr != 0 {
            save_to_memory::<u32>(ptr + 0x20, get_from_memory::<u32>(ptr + 0x20).wrapping_sub(1));
        }
        cur += 0xc;
    }
    std_vectors::mixer_links_destroy(&mut links_vec as *mut [u32; 3] as u32);
    save_to_memory::<u32>(idle + 0x20, get_from_memory::<u32>(idle + 0x20).wrapping_sub(1));
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CLEAR_CONFLICTING_ENTITIES)]
    unsafe extern "thiscall" fn clear_conflicting_entities_detour(this: *const u32, entity: *const i32) {
        clear_conflicting_entities(this as u32, entity as u32);
    }

    #[detour(PREPARE_TO_DELETE_ENTITY)]
    unsafe extern "thiscall" fn prepare_to_delete_entity_detour(this: *const u32, entity: *const u32) {
        prepare_to_delete_entity(this as u32, entity as u32);
    }

    #[detour(REMOVE_SELECTED_ENTITY)]
    unsafe extern "thiscall" fn remove_selected_entity_detour(this: *const u32, delete_now: i8) {
        remove_selected_entity(this as u32, delete_now);
    }

    #[detour(SET_SELECTED_ENTITY_0)]
    unsafe extern "thiscall" fn set_selected_entity_detour(this: *const u32, entity: *const u32, show_panel: bool) {
        set_selected_entity(this as u32, entity as u32, show_panel);
    }

    #[detour(CANCEL_ENTITY_MOVE)]
    unsafe extern "thiscall" fn cancel_entity_move_detour(this: *const u32, reselect: u32) {
        cancel_entity_move(this as u32, reselect);
    }

    #[detour(CANCEL_CURRENT_OPERATION)]
    unsafe extern "thiscall" fn cancel_current_operation_detour(this: *const u32, allow_load_menu: u32) {
        cancel_current_operation(this as u32, allow_load_menu);
    }

    #[detour(PICK_UP_SELECTED_ENTITY)]
    unsafe extern "thiscall" fn pick_up_selected_entity_detour(this: *const u32) {
        pick_up_selected_entity(this as u32);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise selection detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
