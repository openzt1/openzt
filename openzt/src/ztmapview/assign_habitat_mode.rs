//! Stage 9: `ZTAssignHabitatMode` (`activate`, `checkMouseOverEntity` including its `0x005e60ce` hot/cold split tail,
//! `exit_override`, and `handleLeftButtonUp`).

use openzt_detour::generated::{
    bfuimgr::{DISPLAY_HELP_0, DISPLAY_MESSAGE_0, PLAY_SOUND},
    uielement::GET_SCREEN_POS,
    ztassignhabitatmode::{ACTIVATE, CHECK_MOUSE_OVER_ENTITY, EXIT_OVERRIDE, HANDLE_LEFT_BUTTON_UP},
    ztmapview::{HIGHLIGHT_MAP, USE_CURSOR},
    ztui_staffinfo::FORCE_UIUPDATE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfmap, bfuimgr,
    globals::globals,
    leaf_queries,
    type_setters::is_cast_class,
    util::{game_import, get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    zthabitatmgr::ZTHabitat,
    ztstaff::ZTStaff,
};

const CAST_STAFF_RVA: u32 = 0x0023_8710;
const GET_CURSOR_POS_IAT_RVA: u32 = 0x0062_d214 - 0x40_0000;
const SCREEN_TO_CLIENT_IAT_RVA: u32 = 0x0062_d210 - 0x40_0000;

const MODE_ACTIVE: u32 = 0x04;
const MODE_STAFF: u32 = 0x08;
const MODE_HABITAT: u32 = 0x0c;

const MAPVIEW_FLAGS: u32 = 0x7c;
const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_SELECTED_ENTITY: u32 = 0x438;
const MAPVIEW_HIGHLIGHT: u32 = 0x454;

const ENTITY_TYPE: u32 = 0x128;
const HABITAT_IS_WORLD: u32 = 0x2c;

fn set_map_highlight_inline(map_view: u32, enable: u8) {
    save_to_memory(map_view + MAPVIEW_HIGHLIGHT, enable);
    if (get_from_memory::<u32>(map_view + MAPVIEW_FLAGS) >> 2) & 1 != 0 {
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        save_to_memory(map + 0x34, enable);
    }
}

/// `ZTAssignHabitatMode::activate` (`0x00471cd7`).
pub(crate) fn activate(mode: u32) {
    if get_from_memory::<u8>(mode + MODE_ACTIVE) != 0 {
        return;
    }
    save_to_memory(mode + MODE_ACTIVE, 1u8);
    let map_view = bfuimgr::map_view();
    let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED_ENTITY);
    let staff = if sel != 0 && is_cast_class(get_from_memory::<u32>(sel + ENTITY_TYPE), CAST_STAFF_RVA) {
        sel
    } else {
        0
    };
    save_to_memory(mode + MODE_STAFF, staff);
    if staff == 0 {
        let exit_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x4) };
        unsafe { exit_fn(mode) };
        return;
    }
    bfuimgr::deselect_element(0x404);
    unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
    save_to_memory(mode + MODE_HABITAT, 0u32);
}

/// `ZTAssignHabitatMode::checkMouseOverEntity` (`0x00471d52`, subsuming hot/cold split tail `0x005e60ce`).
pub(crate) fn check_mouse_over_entity(mode: u32, _entity: u32) {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);

    let mut pt = [0i32; 2];
    let get_cursor_pos: unsafe extern "system" fn(*mut [i32; 2]) -> i32 = unsafe { game_import(GET_CURSOR_POS_IAT_RVA) };
    unsafe { get_cursor_pos(&mut pt) };
    let hwnd: u32 = get_from_memory(leaf_queries::app() + 0x4c4);
    let screen_to_client: unsafe extern "system" fn(u32, *mut [i32; 2]) -> i32 = unsafe { game_import(SCREEN_TO_CLIENT_IAT_RVA) };
    unsafe { screen_to_client(hwnd, &mut pt) };

    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };

    let vx = get_from_memory::<i32>(map + 0x14).wrapping_add(pt[0].wrapping_sub(screen_pos[0]));
    let vy = get_from_memory::<i32>(map + 0x18).wrapping_add(pt[1].wrapping_sub(screen_pos[1]));
    let world = bfmap::virtual_to_world(map, [vx, vy, 0]);
    let tx = world[0] / 64;
    let ty = world[1] / 64;
    bfmap::sizing::set_selection(map, tx, ty, 1);

    let map_w: i32 = get_from_memory(map + 0x2c);
    let map_h: i32 = get_from_memory(map + 0x30);
    let tile = if tx >= 0 && ty >= 0 && tx < map_w && ty < map_h {
        let tiles_base: u32 = get_from_memory(map + 0x38);
        tiles_base.wrapping_add(((map_w.wrapping_mul(ty).wrapping_add(tx)) as u32).wrapping_mul(0x8c))
    } else {
        0
    };

    let hab = if tile == 0 {
        0
    } else {
        globals()
            .zthabitatmgr()
            .get_habitat_ptr(get_from_memory::<i32>(tile + 0x34), get_from_memory::<i32>(tile + 0x38))
    };

    let prev_hab: u32 = get_from_memory(mode + MODE_HABITAT);
    if prev_hab == hab {
        return;
    }
    if prev_hab != 0 {
        unsafe { ref_from_memory::<ZTHabitat>(prev_hab as *const u32) }.unhighlight();
    }
    save_to_memory(mode + MODE_HABITAT, hab);
    if hab != 0 && get_from_memory::<u8>(hab + HABITAT_IS_WORLD) == 0 {
        let staff: u32 = get_from_memory(mode + MODE_STAFF);
        let hab_ref = unsafe { ref_from_memory::<ZTHabitat>(hab as *const u32) };
        let blocked = hab_ref.block_service(staff, true, true);
        hab_ref.highlight(blocked == 0);
        set_map_highlight_inline(map_view, 1);
        unsafe { DISPLAY_HELP_0.original()(bfuimgr::ui_mgr() as *const u32, 0xe06, true) };
        unsafe { USE_CURSOR.original()(map_view as *const u32, 1) };
        return;
    }
    unsafe { HIGHLIGHT_MAP.original()(map_view as *const u32, 0) };
    unsafe { DISPLAY_HELP_0.original()(bfuimgr::ui_mgr() as *const u32, 0, true) };
    unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
}

/// `ZTAssignHabitatMode::exit_override` (`0x00471f3a`).
pub(crate) fn exit_override(mode: u32) {
    if get_from_memory::<u8>(mode + MODE_ACTIVE) == 0 {
        return;
    }
    let map_view = bfuimgr::map_view();
    let prev_hab: u32 = get_from_memory(mode + MODE_HABITAT);
    if prev_hab != 0 {
        unsafe { ref_from_memory::<ZTHabitat>(prev_hab as *const u32) }.unhighlight();
    }
    set_map_highlight_inline(map_view, 0);
    unsafe { DISPLAY_HELP_0.original()(bfuimgr::ui_mgr() as *const u32, 0, true) };
    unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
    save_to_memory(mode + MODE_HABITAT, 0u32);
    save_to_memory(mode + MODE_ACTIVE, 0u8);
}

/// `ZTAssignHabitatMode::handleLeftButtonUp` (`0x00472061`).
pub(crate) fn handle_left_button_up(mode: u32) -> u32 {
    let staff: u32 = get_from_memory(mode + MODE_STAFF);
    let hab: u32 = get_from_memory(mode + MODE_HABITAT);
    if staff == 0 || hab == 0 {
        return 0;
    }
    let hab_ref = unsafe { ref_from_memory::<ZTHabitat>(hab as *const u32) };
    let blocked = hab_ref.block_service(staff, true, true);
    if blocked == 1 {
        unsafe { DISPLAY_MESSAGE_0.hooked()(bfuimgr::ui_mgr() as *const u32, 0x2853, 3, std::ptr::null(), std::ptr::null(), true, false) };
        unsafe { PLAY_SOUND.original()(bfuimgr::ui_mgr() as *const u32, 6) };
        return 0;
    }
    if blocked != 2 {
        ZTStaff(staff).assign_habitat(hab);
        unsafe { FORCE_UIUPDATE.original()(std::ptr::null()) };
        return 0;
    }
    let is_tank_fn: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hab, 0x20) };
    let is_tank = low_byte_bool(unsafe { is_tank_fn(hab) });
    let has_surrounding_species = hab_ref.surrounding_species().next().is_some();
    let staff_type: u32 = get_from_memory(staff + ENTITY_TYPE);
    let get_type_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(staff_type, 0x20) };
    let msg_id = match unsafe { get_type_id(staff_type) } {
        0x251c => Some(if !is_tank && !has_surrounding_species { 0x2859 } else { 0x2850 }),
        0x254f => Some(if !is_tank && !has_surrounding_species { 0x2859 } else { 0x2854 }),
        0x2550 => Some(if is_tank && !has_surrounding_species { 0x2859 } else { 0x2858 }),
        _ => None,
    };
    if let Some(id) = msg_id {
        unsafe { DISPLAY_MESSAGE_0.hooked()(bfuimgr::ui_mgr() as *const u32, id, 3, std::ptr::null(), std::ptr::null(), true, false) };
    }
    unsafe { PLAY_SOUND.original()(bfuimgr::ui_mgr() as *const u32, 6) };
    0
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ACTIVATE)]
    unsafe extern "thiscall" fn activate_detour(this: *const u32) {
        activate(this as u32);
    }

    #[detour(CHECK_MOUSE_OVER_ENTITY)]
    unsafe extern "thiscall" fn check_mouse_over_entity_detour(this: *const u32, entity: *const u32) {
        check_mouse_over_entity(this as u32, entity as u32);
    }

    #[detour(EXIT_OVERRIDE)]
    unsafe extern "thiscall" fn exit_override_detour(this: *const u32) {
        exit_override(this as u32);
    }

    #[detour(HANDLE_LEFT_BUTTON_UP)]
    unsafe extern "thiscall" fn handle_left_button_up_detour(this: *const u32, _flags: u32, _x: i32, _y: i32) -> u32 {
        handle_left_button_up(this as u32)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview assign_habitat_mode detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
