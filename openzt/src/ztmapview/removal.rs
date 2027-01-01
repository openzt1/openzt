//! The player's removal: `ZTMapView::removeEntity` (`0x0050a432`), `ZTMapView::removeEntityFromMap` (`0x0050a0b0`),
//! and `ZTMapView::confirmRemove` (`0x0050bf8d`). The bulldozer, the delete key, the panels' sell and fire buttons,
//! a tank merge and the cheats which clear things all go through these.

use openzt_detour::{
    generated::{
        bfuimgr::CONFIRM_DIALOG_1,
        ztmapview::{REMOVE_ENTITY, REMOVE_ENTITY_FROM_MAP, SET_HIGHLIGHTED_ENTITY},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;

use crate::{
    bfentity::geometry,
    bfmap,
    bfuimgr::get_element,
    globals::{get_module_base, globals},
    type_setters::{is_cast_class, UNIT_TAG_RVA},
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_pool, vanilla_string,
    zthabitatmgr::ZTHabitat,
    ztmapview::{empty_pool_string, entity_is, fences_and_habitats, is_tank_habitat, selection, temp_entities, undo_buffer},
};

/// `ZTMapView::confirmRemove` (`0x0050bf8d`, missing from `generated.rs`).
pub(crate) use openzt_detour::generated::ztmapview::CONFIRM_REMOVE;

/// `BFApp::buildString` (`0x0041ca7f`), variadic `cdecl` invoked with one extra `u32` format argument.
const BUILD_STRING_1: FunctionDef<unsafe extern "cdecl" fn(u32, *mut [u32; 3], u32, u32) -> *mut [u32; 3]> =
    FunctionDef::new(0x0041ca7f);

/// `ZTUI::habitatinfo::removeSelection` (`0x004a0932`, missing from `generated.rs`).
use openzt_detour::generated::ztui_habitatinfo::REMOVE_SELECTION;

const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;
const ENTITY_NAME_ID: u32 = crate::bfentity::NAME;
const HELI_STAFF_ID_PTR: u32 = 0x158;
const FENCE_TAG_RVA: u32 = 0x0023_8660;
const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const ANIMAL_TAG_RVA: u32 = 0x0023_8690;
const PATH_TAG_RVA: u32 = 0x0023_86a0;
const STAFF_TAG_RVA: u32 = 0x0023_8710;
const TANK_WALL_TAG_RVA: u32 = 0x0023_8720;
const KEEPER_TAG_RVA: u32 = 0x0023_8760;
const GUIDE_TAG_RVA: u32 = 0x0023_8770;
const MAINT_TAG_RVA: u32 = 0x0023_8780;
const RUBBLE_TAG_RVA: u32 = 0x0023_9100;
/// Set where removals neither pay nor ask for confirmation.
pub(crate) const NO_REFUNDS_RVA: u32 = 0x0023_b954;
const CONFIRM_DIALOG_TEXT_BASE_RVA: u32 = 0x0023_b944;
const CONFIRM_DIALOG_TEXT_OFF_RVA: u32 = 0x0023_b950;
const CONFIRM_DIALOG_LAYOUT_RVA: u32 = 0x0023_b968;
const SCENERY_SLOT_SELL_VALUE: u32 = 0x120;
const UNIT_SLOT_SELL_VALUE: u32 = 0x2a4;
const ENTITY_VT_SET_HIGHLIGHT: u32 = 0xd0;
const ANIMAL_VT_GET_HABITAT: u32 = 0x24c;
const STAFF_VT_GET_WAGE: u32 = 0x314;
const TYPE_VT_GET_TYPE_ID: u32 = 0x20;
const WORLD_VT_REMOVE_ENTITY: u32 = 0x1c;
const UI_ELEMENT_VT_SET_TEXT: u32 = 0xc4;
const HELI_PAD_TYPE_ID: i32 = 0x1f5f;
const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_IS_UNDOING: u32 = 0x378;
const MAPVIEW_BULLDOZER_MODE: u32 = 0x3f4;
const MAPVIEW_TERRAFORM_MODE: u32 = 0x3f8;
const MAPVIEW_IS_BULLDOZER_UI: u32 = 0x405;
const MAPVIEW_IS_MOVING_ENTITY: u32 = 0x40c;
const MAPVIEW_HOVER_ENTITY: u32 = 0x428;
const MAPVIEW_CONFIRMS: u32 = 0x456;

fn type_id(entity: u32) -> i32 {
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    let get_id: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(entity_type, TYPE_VT_GET_TYPE_ID) };
    unsafe { get_id(entity_type) }
}

fn set_entity_highlight(entity: u32, enabled: u32, color_ptr: u32) {
    let set_hl: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(entity, ENTITY_VT_SET_HIGHLIGHT) };
    unsafe { set_hl(entity, enabled, color_ptr) };
}

fn sell_value(entity: u32) -> f32 {
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    let slot = if entity_type == 0 {
        return 0.0;
    } else if is_cast_class(entity_type, SCENERY_TAG_RVA) {
        SCENERY_SLOT_SELL_VALUE
    } else if is_cast_class(entity_type, UNIT_TAG_RVA) {
        UNIT_SLOT_SELL_VALUE
    } else {
        return 0.0;
    };
    // SAFETY: the entity is live and its class has the slot.
    let value = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> f32>(entity, slot) };
    unsafe { value(entity) }
}

/// `ZTMapView::confirmRemove` (`0x0050bf8d`): formats the confirmation prompt with the entity's name/id and
/// formatted money amount, sets it on the question dialog text element, and runs `BFUIMgr::confirmDialog`.
pub(crate) fn confirm_remove(map_view: u32, entity: u32, string_id: u32, amount: i32) -> bool {
    if get_from_memory::<u8>(map_view + MAPVIEW_CONFIRMS) == 0 {
        return true;
    }
    let app = crate::leaf_queries::app();
    let entity_name_arg: u32 = get_from_memory(entity + ENTITY_NAME_ID);
    let mut prompt = [0u32; 3];
    unsafe { BUILD_STRING_1.original()(app, &mut prompt as *mut [u32; 3], string_id, entity_name_arg) };
    let mut money = [0u32; 3];
    crate::bfinternat::get_money_text(&mut money as *mut [u32; 3] as u32, amount, true);
    if money[0] != money[1] {
        let mut bytes = Vec::new();
        let mut p = prompt[0];
        while p < prompt[1] {
            bytes.push(get_from_memory::<u8>(p));
            p += 1;
        }
        let mut m = money[0];
        while m < money[1] {
            bytes.push(get_from_memory::<u8>(m));
            m += 1;
        }
        vanilla_string::assign_range(
            &mut prompt as *mut [u32; 3] as u32,
            bytes.as_ptr() as u32,
            bytes.as_ptr() as u32 + bytes.len() as u32,
        );
    }
    if money[0] != 0 {
        vanilla_pool::free(money[0], money[2].wrapping_sub(money[0]));
    }
    let base = get_module_base("zoo.exe") as u32;
    let text_id = u32::from(get_from_memory::<u16>(base + CONFIRM_DIALOG_TEXT_BASE_RVA))
        + u32::from(get_from_memory::<u16>(base + CONFIRM_DIALOG_TEXT_OFF_RVA));
    let element = get_element(text_id as i32);
    if element != 0 {
        let (copy_begin, copy_end, copy_cap) = undo_buffer::copy_pool_string(prompt[0], prompt[1]);
        let set_text: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32) =
            unsafe { virtual_method(element, UI_ELEMENT_VT_SET_TEXT) };
        unsafe { set_text(element, copy_begin, copy_end, copy_cap, 0) };
    }
    let ui = crate::bfuimgr::ui_mgr();
    let layout = (base + CONFIRM_DIALOG_LAYOUT_RVA) as *const i8;
    let answer = unsafe { CONFIRM_DIALOG_1.hooked()(ui as *const u32, 0, std::ptr::null(), 4, layout, 1, 0, 0, 0) };
    if prompt[0] != 0 {
        vanilla_pool::free(prompt[0], prompt[2].wrapping_sub(prompt[0]));
    }
    answer == 6
}

/// `ZTMapView::removeEntityFromMap` (`0x0050a0b0`): optional confirmation, money refund/undo-spend accounting,
/// undo-action recording (including tank-wall/habitat-name undo entries), habitat & world removal, fence/gate
/// repair, and saved-path cleanup.
pub(crate) fn remove_entity_from_map(map_view: u32, entity: u32, refund: f32, delete_now: i8, ask_confirm: u32, is_undo: i8) {
    let animal = if entity_is(entity, ANIMAL_TAG_RVA) { entity } else { 0 };
    let mut staff = if entity_is(entity, STAFF_TAG_RVA) { entity } else { 0 };
    let fence_check = if entity_is(entity, FENCE_TAG_RVA) { entity } else { 0 };
    let mut merge_habitats = false;

    if (ask_confirm & 0xff) != 0 {
        let mut scenery = if entity_is(entity, SCENERY_TAG_RVA) { entity } else { 0 };
        let mut merge_fence = if entity_is(entity, FENCE_TAG_RVA) { entity } else { 0 };
        let mut hab1 = 0u32;
        let mut hab2 = 0u32;
        if merge_fence != 0 {
            let fence_type: u32 = get_from_memory(merge_fence + ENTITY_TYPE);
            let is_fence_type = fence_type != 0 && is_cast_class(fence_type, FENCE_TAG_RVA);
            let can_form_habitat = is_fence_type && get_from_memory::<u8>(fence_type + 0x192) != 0;
            if can_form_habitat
                && fences_and_habitats::check_fence_deletes_habitat(map_view, merge_fence, &mut hab1, &mut hab2)
            {
                merge_habitats = true;
            } else {
                merge_fence = 0;
            }
        }
        if entity != 0 && type_id(entity) == HELI_PAD_TYPE_ID && entity_is(entity, BUILDING_TAG_RVA) {
            let heli_id: i32 = get_from_memory(get_from_memory::<u32>(entity + HELI_STAFF_ID_PTR));
            let heli = globals().ztworldmgr().get_entity(heli_id, true) as u32;
            if heli != 0 && entity_is(heli, STAFF_TAG_RVA) {
                staff = heli;
                scenery = 0;
            } else {
                staff = 0;
            }
        }
        let confirmed = if merge_fence != 0 {
            let ok = fences_and_habitats::confirm_merge_habitats(map_view, hab1, hab2);
            if ok {
                merge_habitats = true;
            }
            ok
        } else if animal != 0 || (scenery != 0 && get_from_memory::<u8>(get_from_memory::<u32>(scenery + ENTITY_TYPE) + 0x134) != 0) {
            confirm_remove(map_view, entity, 0x9a, refund as i32)
        } else if staff != 0 {
            let get_wage: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(staff, STAFF_VT_GET_WAGE) };
            let wage = unsafe { get_wage(staff) };
            confirm_remove(map_view, entity, 0x9b, wage as i32)
        } else {
            true
        };
        if !confirmed {
            set_entity_highlight(entity, 0, 0);
            unsafe { SET_HIGHLIGHTED_ENTITY.original()(map_view as *const u32, std::ptr::null()) };
            return;
        }
    }

    if get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) != 0 && temp_entities::get_temp_entity(map_view) == entity {
        selection::cancel_entity_move(map_view, 1);
        selection::set_selected_entity(map_view, 0, true);
    }

    if animal != 0 {
        unsafe { REMOVE_SELECTION.original()(animal as *const i32) };
    }

    if fence_check != 0 {
        let rot: i32 = get_from_memory(fence_check + ENTITY_ROTATION);
        if rot == -1 {
            return;
        }
        let tile = unsafe { geometry::get_tile(fence_check) };
        if get_from_memory::<u32>(tile + 0x14 + ((rot / 2) as u32) * 4) == 0 {
            return;
        }
    }

    if refund != 0.0 {
        let game = globals().ztgamemgr();
        let status = unsafe { ref_from_memory::<crate::zoostatus::ZooStatus>(globals().ztgamemgr_ptr() as u32 + 0x10) };
        if is_undo == 0 {
            if animal != 0 {
                status.refund_animal_cost(refund);
                game.add_cash(refund);
            } else if staff == 0 {
                status.refund_construction(refund);
                game.add_cash(refund);
            }
        } else if animal != 0 {
            status.buy_animal(-refund);
            game.subtract_cash(-refund);
        } else if staff == 0 {
            if entity != 0 && type_id(entity) == HELI_PAD_TYPE_ID {
                status.spend_keeper_wages_1(-refund);
                game.subtract_cash(-refund);
            } else {
                status.spend_construction(-refund);
                game.subtract_cash(-refund);
            }
        } else if entity != 0 {
            if entity_is(entity, KEEPER_TAG_RVA) {
                status.spend_keeper_wages_1(-refund);
                game.subtract_cash(-refund);
            } else if entity_is(entity, GUIDE_TAG_RVA) {
                status.spend_guide_wages(-refund);
                game.subtract_cash(-refund);
            } else if entity_is(entity, MAINT_TAG_RVA) {
                status.spend_maint_wages(-refund);
                game.subtract_cash(-refund);
            }
        }
    }

    let tile = unsafe { geometry::get_tile(entity) };
    let path_entity = if entity_is(entity, PATH_TAG_RVA) { entity } else { 0 };
    let fence_entity = if entity_is(entity, FENCE_TAG_RVA) { entity } else { 0 };

    if is_undo == 0 && delete_now == 0 && !entity_is(entity, RUBBLE_TAG_RVA) {
        if entity_is(entity, TANK_WALL_TAG_RVA) && get_from_memory::<u8>(entity + 0x464) != 0 {
            let wall_tile = unsafe { geometry::get_tile(entity) };
            let hab_mgr = globals().zthabitatmgr();
            let mut tank = if wall_tile == 0 {
                0
            } else {
                let x: i32 = get_from_memory(wall_tile + 0x34);
                let y: i32 = get_from_memory(wall_tile + 0x38);
                hab_mgr.get_habitat_ptr(x, y)
            };
            if !is_tank_habitat(tank) {
                tank = 0;
            }
            let tx: u32 = get_from_memory(wall_tile + 0x34);
            let ty: u32 = get_from_memory(wall_tile + 0x38);
            let filled = u32::from(get_from_memory::<u8>(tank + 0x198) != 0);
            let wall_type: u32 = get_from_memory(tank + 0x1a8);
            let salinity: u32 = get_from_memory(tank + 0x18c);
            let wall_height: u32 = get_from_memory(entity + 0x454);
            let owned_head: u32 = get_from_memory(tank + 0x40);
            let first_tile: u32 = get_from_memory(get_from_memory::<u32>(owned_head) + 8);
            let base_level: u32 = if first_tile == 0 { 0 } else { get_from_memory(first_tile + 0x3c) };
            for (kind, val) in [(7i32, wall_type), (6, salinity), (8, filled), (4, wall_height), (5, base_level)] {
                let (b, e, c) = empty_pool_string();
                undo_buffer::add_undo_action(map_view, kind, 0, 0, 0, u32::MAX, 0, tx, ty, val, 0, b, e, c);
            }
        }
        if fence_entity != 0 {
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            let rot: u32 = get_from_memory(fence_entity + ENTITY_ROTATION);
            let neighbor = bfmap::get_neighbor(map, tile, rot);
            let hab_mgr = globals().zthabitatmgr();
            let neighbor_hab = if neighbor == 0 {
                0
            } else {
                hab_mgr.get_habitat_ptr(get_from_memory::<i32>(neighbor + 0x34), get_from_memory::<i32>(neighbor + 0x38))
            };
            let tile_hab = if tile == 0 {
                0
            } else {
                hab_mgr.get_habitat_ptr(get_from_memory::<i32>(tile + 0x34), get_from_memory::<i32>(tile + 0x38))
            };
            merge_habitats |= neighbor_hab != tile_hab;
        }
        if merge_habitats {
            fences_and_habitats::add_habitat_name_undo_actions(map_view, fence_entity);
        }
        let (b, e, c) = empty_pool_string();
        undo_buffer::add_undo_action(map_view, 2, entity as i32, 0, 0, u32::MAX, 0, 0, 0, 0, 0, b, e, c);
    }

    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    let animal_type = if entity_type != 0 && is_cast_class(entity_type, ANIMAL_TAG_RVA) { entity_type } else { 0 };
    let bulldozer_mode: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
    if get_from_memory::<u8>(bulldozer_mode + 8) == 0 {
        globals().zthabitatmgr().entity_about_to_be_removed(entity);
    }
    set_entity_highlight(entity, 0, 0);
    if animal != 0 && animal_type != 0 {
        let get_hab: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(animal, ANIMAL_VT_GET_HABITAT) };
        let hab = unsafe { get_hab(animal) };
        if hab != 0 {
            let subtype_begin: u32 = get_from_memory(animal_type + 0xa4);
            if subtype_begin != 0 && get_from_memory::<u8>(subtype_begin) == b'y' {
                let species_key: i32 = get_from_memory(animal_type + 0x1ec);
                unsafe { ref_from_memory::<ZTHabitat>(hab) }.trigger_death_arrived(species_key);
            }
        }
    }
    let world = globals().ztworldmgr_ptr() as u32;
    let world_remove: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(world, WORLD_VT_REMOVE_ENTITY) };
    unsafe { world_remove(world, entity, u32::from(delete_now != 0)) };

    if is_undo == 0 && delete_now == 0 && entity_is(entity, FENCE_TAG_RVA) {
        unsafe { crate::ztfence::make_fence(entity) };
    }
    globals().zthabitatmgr().replace_gate();
    let bulldozer_mode: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
    if get_from_memory::<u8>(bulldozer_mode + 8) == 0 {
        globals().zthabitatmgr().entity_removed(tile, entity_type);
    }
    if fence_entity != 0
        && get_from_memory::<u8>(map_view + MAPVIEW_IS_UNDOING) != 0
        && get_from_memory::<u8>(map_view + MAPVIEW_IS_BULLDOZER_UI) != 0
    {
        save_to_memory::<u32>(map_view + MAPVIEW_HOVER_ENTITY, 0);
        unsafe { openzt_detour::generated::ztmapview::CHECK_MOUSE_OVER_ENTITY.original()(map_view as *const u32) };
    }
    if path_entity != 0 {
        let terraform_mode: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
        let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(terraform_mode, 8) };
        if low_byte_bool(unsafe { is_active(terraform_mode) }) {
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            bfmap::clear_saved_path(map, tile);
        }
    }
}

/// Removes `entity` for what it sells for. `delete` destroys it at once; without it the removal can be undone.
pub(crate) fn remove_entity(map_view: u32, entity: u32, delete: i8) {
    if entity == 0 {
        return;
    }
    let value = sell_value(entity);
    let free = get_from_memory::<u8>(get_module_base("zoo.exe") as u32 + NO_REFUNDS_RVA) != 0;
    let value = if free { 0.0 } else { value };
    let ask = u32::from(!free);
    crate::scripting::sources::player_removing(entity, || {
        remove_entity_from_map(map_view, entity, value, delete, ask, 0);
    });
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(REMOVE_ENTITY)]
    unsafe extern "thiscall" fn remove_entity_detour(this: *const u32, entity: *const i32, delete: i8) {
        remove_entity(this as u32, entity as u32, delete);
    }

    #[detour(REMOVE_ENTITY_FROM_MAP)]
    unsafe extern "thiscall" fn remove_entity_from_map_detour(
        this: *const u32,
        entity: *const i32,
        refund: f32,
        delete_now: i8,
        ask_confirm: *const i32,
        is_undo: i8,
    ) {
        remove_entity_from_map(this as u32, entity as u32, refund, delete_now, ask_confirm as u32, is_undo);
    }

    #[detour(CONFIRM_REMOVE)]
    unsafe extern "thiscall" fn confirm_remove_detour(this: *const u32, entity: u32, string_id: *const u32, amount: u32) -> bool {
        confirm_remove(this as u32, entity, string_id as u32, amount as i32)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise the removal detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
