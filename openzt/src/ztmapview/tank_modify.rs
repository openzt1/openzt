//! Stage 9: `ZTUI::tankmodify` (`setSalinity`, `adjustTankHeight`, `adjustTankBase`, `drainTank`, `fillTank`).

use openzt_detour::generated::{
    bfuimgr::DISPLAY_MESSAGE_0,
    ztui_tankmodify::{ADJUST_TANK_BASE, ADJUST_TANK_HEIGHT, DRAIN_TANK, FILL_TANK, SET_SALINITY},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry,
    bfmap, bfuimgr,
    globals::{get_module_base, globals},
    util::{get_from_memory, ref_from_memory, virtual_method},
    zoostatus::ZooStatus,
    zthabitat::tank_exhibit::ZTTankExhibit,
    ztmapview::{empty_pool_string, terraform_mode, undo_buffer},
};

const TANK_PTR_RVA: u32 = 0x0023_9158;
const BASE_COST_RVA: u32 = 0x0023_e454;
const FRESH_COST_RVA: u32 = 0x0023_e464;
const SALT_COST_RVA: u32 = 0x0023_e468;

const TANK_OWNED_TILES: u32 = 0x40;
const TANK_HEIGHT: u32 = 0x184;
const TANK_FILLED: u32 = crate::zthabitat::tank_exhibit::tank_offsets::FILLED;
const TANK_WALL_TYPE: u32 = 0x1a8;

fn first_tile_base_level(tank_ptr: u32) -> i32 {
    let head: u32 = get_from_memory(tank_ptr + TANK_OWNED_TILES);
    let first_node: u32 = get_from_memory(head);
    let tile: u32 = get_from_memory(first_node + 8);
    if tile == 0 {
        0
    } else {
        get_from_memory(tile + 0x3c)
    }
}

/// `ZTUI::tankmodify::setSalinity` (`0x00468fe4`).
pub(crate) fn set_salinity(salinity: u32) {
    let elem = bfuimgr::get_element(0x1304);
    if elem != 0 {
        let set_fn: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(elem, 0xc8) };
        unsafe { set_fn(elem, salinity, 0) };
    }
}

/// `ZTUI::tankmodify::adjustTankHeight` (`0x004691cd`).
pub(crate) fn adjust_tank_height(delta: i32) {
    let base = get_module_base("zoo.exe") as u32;
    let game_mgr = globals().ztgamemgr();
    let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
    let tank = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) };
    let old_h: i32 = get_from_memory(tank_ptr + TANK_HEIGHT);
    let new_h = old_h.wrapping_add(delta);
    let cost = tank.get_cost_to_change_height(old_h, new_h);
    let econ = (game_mgr as *const _ as u32) + 0x0c;
    if terraform_mode::can_afford(econ, cost) {
        tank.set_tank_height(new_h);
        let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
        if get_from_memory::<i32>(tank_ptr + TANK_HEIGHT) != old_h {
            let zoo_status = unsafe { ref_from_memory::<ZooStatus>(((game_mgr as *const _ as u32) + 0x10) as *const u32) };
            zoo_status.spend_construction(cost);
            game_mgr.subtract_cash(cost);
            let map_view = bfuimgr::map_view();
            undo_buffer::clear_undo_actions(map_view, 1);
            let gate = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) }.habitat.get_gate();
            if gate != 0 {
                let tile = unsafe { geometry::get_tile(gate) };
                let tx: u32 = get_from_memory(tile + 0x34);
                let ty: u32 = get_from_memory(tile + 0x38);
                let (b, e, c) = empty_pool_string();
                undo_buffer::add_undo_action(map_view, 4, 0, 0, 0, u32::MAX, cost.to_bits(), tx, ty, old_h as u32, 0, b, e, c);
            }
        }
    } else {
        unsafe { DISPLAY_MESSAGE_0.hooked()(bfuimgr::ui_mgr() as *const u32, 0x2712, 5, std::ptr::null(), std::ptr::null(), true, false) };
    }
}

/// `ZTUI::tankmodify::adjustTankBase` (`0x0046937e`).
pub(crate) fn adjust_tank_base(delta: i32) {
    let base = get_module_base("zoo.exe") as u32;
    let game_mgr = globals().ztgamemgr();
    let cost: f32 = get_from_memory(base + BASE_COST_RVA);
    let econ = (game_mgr as *const _ as u32) + 0x0c;
    if terraform_mode::can_afford(econ, cost) {
        let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
        let old_base = first_tile_base_level(tank_ptr);
        let map = (globals().ztworldmgr() as *const _ as u32) + 0x8;
        bfmap::clear_tile_terrain(map, true);
        let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
        unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) }.set_base_level(old_base.wrapping_add(delta));
        let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
        let new_base = first_tile_base_level(tank_ptr);
        if new_base != old_base {
            let cost_now: f32 = get_from_memory(base + BASE_COST_RVA);
            let zoo_status = unsafe { ref_from_memory::<ZooStatus>(((game_mgr as *const _ as u32) + 0x10) as *const u32) };
            zoo_status.spend_construction(cost_now);
            game_mgr.subtract_cash(cost_now);
            let map_view = bfuimgr::map_view();
            undo_buffer::clear_undo_actions(map_view, 1);
            let (b, e, c) = empty_pool_string();
            let cost_undo: f32 = get_from_memory(base + BASE_COST_RVA);
            undo_buffer::add_undo_action(map_view, 3, 0, 0, 0, u32::MAX, cost_undo.to_bits(), 0, 0, 0, 0, b, e, c);
        }
    } else {
        unsafe { DISPLAY_MESSAGE_0.hooked()(bfuimgr::ui_mgr() as *const u32, 0x2712, 5, std::ptr::null(), std::ptr::null(), true, false) };
    }
}

/// `ZTUI::tankmodify::drainTank` (`0x00611487`).
pub(crate) fn drain_tank() {
    let base = get_module_base("zoo.exe") as u32;
    let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
    let old_wall_type: u32 = get_from_memory(tank_ptr + TANK_WALL_TYPE);
    unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) }.drain();
    let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
    if get_from_memory::<u8>(tank_ptr + TANK_FILLED) == 0 {
        let map_view = bfuimgr::map_view();
        undo_buffer::clear_undo_actions(map_view, 1);
        let gate = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) }.habitat.get_gate();
        if gate != 0 {
            let tile = unsafe { geometry::get_tile(gate) };
            let tx: u32 = get_from_memory(tile + 0x34);
            let ty: u32 = get_from_memory(tile + 0x38);
            let (b1, e1, c1) = empty_pool_string();
            undo_buffer::add_undo_action(map_view, 7, 0, 0, 0, u32::MAX, 0, tx, ty, old_wall_type, 0, b1, e1, c1);
            let (b2, e2, c2) = empty_pool_string();
            undo_buffer::add_undo_action(map_view, 8, 0, 0, 0, u32::MAX, 0, tx, ty, 1, 0, b2, e2, c2);
        }
    }
}

/// `ZTUI::tankmodify::fillTank` (`0x006115f2`).
pub(crate) fn fill_tank(salinity: i32) {
    let base = get_module_base("zoo.exe") as u32;
    let cost: f32 = if salinity > 0 {
        get_from_memory(base + SALT_COST_RVA)
    } else {
        get_from_memory(base + FRESH_COST_RVA)
    };
    let game_mgr = globals().ztgamemgr();
    let econ = (game_mgr as *const _ as u32) + 0x0c;
    if terraform_mode::can_afford(econ, cost) {
        let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
        let tank = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) };
        tank.set_salinity(salinity);
        let zoo_status = unsafe { ref_from_memory::<ZooStatus>(((game_mgr as *const _ as u32) + 0x10) as *const u32) };
        zoo_status.spend_construction(cost);
        game_mgr.subtract_cash(cost);
        let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
        unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) }.fill();
        let map_view = bfuimgr::map_view();
        undo_buffer::clear_undo_actions(map_view, 1);
        let tank_ptr: u32 = get_from_memory(base + TANK_PTR_RVA);
        let gate = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr as *const u32) }.habitat.get_gate();
        if gate != 0 {
            let tile = unsafe { geometry::get_tile(gate) };
            let tx: u32 = get_from_memory(tile + 0x34);
            let ty: u32 = get_from_memory(tile + 0x38);
            let (b, e, c) = empty_pool_string();
            undo_buffer::add_undo_action(map_view, 8, 0, 0, 0, u32::MAX, cost.to_bits(), tx, ty, 0, 0, b, e, c);
        }
    } else {
        unsafe { DISPLAY_MESSAGE_0.hooked()(bfuimgr::ui_mgr() as *const u32, 0x2712, 5, std::ptr::null(), std::ptr::null(), true, false) };
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_SALINITY)]
    unsafe extern "cdecl" fn set_salinity_detour(salinity: u32) {
        set_salinity(salinity);
    }

    #[detour(ADJUST_TANK_HEIGHT)]
    unsafe extern "cdecl" fn adjust_tank_height_detour(delta: i32) {
        adjust_tank_height(delta);
    }

    #[detour(ADJUST_TANK_BASE)]
    unsafe extern "cdecl" fn adjust_tank_base_detour(delta: i32) {
        adjust_tank_base(delta);
    }

    #[detour(DRAIN_TANK)]
    unsafe extern "stdcall" fn drain_tank_detour() {
        drain_tank();
    }

    #[detour(FILL_TANK)]
    unsafe extern "cdecl" fn fill_tank_detour(salinity: i32) {
        fill_tank(salinity);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview tank_modify detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
