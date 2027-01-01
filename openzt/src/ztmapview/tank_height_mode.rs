//! Stage 9: `ZTTankHeightMode` (`activate`, `handleLeftButtonDown`, `handleMouseMove`, `canAfford`,
//! `adjustPrice`, `handleLeftButtonUp`, `exit_override`, `checkHitTest`, `getMousePos`, `getHitBuffer`).

use openzt_detour::{
    generated::{
        bfuimgr::DISPLAY_HELP_0,
        ztmapview::SET_CURRENT_COST,
        zttankheightmode::{
            ACTIVATE,
            // Note: `ADJUST_PRICE` (`0x00489efc`) and `CAN_AFFORD` (`0x00489f53`) were swapped in Ghidra
            // when `generated.rs` was generated. Swapped and retyped in Ghidra; replace aliases after regen.
            ADJUST_PRICE as REAL_CAN_AFFORD,
            CAN_AFFORD as REAL_ADJUST_PRICE,
            EXIT_OVERRIDE,
            GET_HIT_BUFFER,
            HANDLE_LEFT_BUTTON_DOWN,
            HANDLE_LEFT_BUTTON_UP,
            HANDLE_MOUSE_MOVE,
        },
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry,
    bfmap, bfuimgr,
    globals::globals,
    leaf_queries,
    type_setters::is_cast_class,
    util::{game_import, get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    zoostatus::ZooStatus,
    zthabitat::tank_exhibit::ZTTankExhibit,
    ztmapview::{empty_pool_string, terraform_mode, undo_buffer},
};

/// `ZTTankHeightMode::checkHitTest` (`0x004fb5ab`): real ABI is `__thiscall` (`RET 0x4`), listed `stdcall` in `generated.rs`.
pub(crate) const CHECK_HIT_TEST_LOCAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef::new(0x004fb5ab);
/// `ZTTankHeightMode::getMousePos` (`0x004fb8fe`): returns `out_pos` in `EAX` (listed `-> ()` in `generated.rs`, retyped in Ghidra).
pub(crate) const GET_MOUSE_POS_LOCAL: FunctionDef<unsafe extern "stdcall" fn(*mut i32) -> *mut i32> = FunctionDef::new(0x004fb8fe);

const CAST_FENCE_RVA: u32 = 0x0023_8660;
const GET_CURSOR_POS_IAT_RVA: u32 = 0x0062_d214 - 0x40_0000;
const SCREEN_TO_CLIENT_IAT_RVA: u32 = 0x0062_d210 - 0x40_0000;

const MODE_ACTIVE: u32 = 0x04;
const MODE_FENCE: u32 = 0x08;
const MODE_TANK: u32 = 0x0c;
const MODE_START_HEIGHT: u32 = 0x10;
const MODE_DRAG_START_Y: u32 = 0x14;
const MODE_COST_NEG: u32 = 0x18;

const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_MOVING_FLAG_45A: u32 = 0x45a;

const ENTITY_POS: u32 = 0x114;
const ENTITY_TYPE: u32 = 0x128;
const FENCE_WALL_HEIGHT: u32 = 0x454;
const FENCE_IN_TANK: u32 = 0x464;
const FENCETYPE_IS_TANK_WALL: u32 = 0x193;
const TANK_HEIGHT: u32 = 0x184;

fn zoom_step(zoom: i32) -> i32 {
    if zoom > 1 {
        zoom << 4
    } else if zoom < -1 {
        -16 / zoom
    } else {
        16
    }
}

/// `ZTTankHeightMode::activate` (`0x00489d80`).
pub(crate) fn activate(mode: u32) {
    if get_from_memory::<u8>(mode + MODE_ACTIVE) != 0 {
        return;
    }
    save_to_memory(mode + MODE_ACTIVE, 1u8);
    let map_view = bfuimgr::map_view();
    let fence: u32 = get_from_memory(mode + MODE_FENCE);
    if fence != 0 && get_from_memory::<u8>(fence + FENCE_IN_TANK) != 0 {
        let tile = unsafe { geometry::get_tile(fence) };
        let hab = if tile == 0 {
            0
        } else {
            globals()
                .zthabitatmgr()
                .get_habitat_ptr(get_from_memory::<i32>(tile + 0x34), get_from_memory::<i32>(tile + 0x38))
        };
        if hab != 0 {
            let is_tank_fn: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hab, 0x20) };
            if low_byte_bool(unsafe { is_tank_fn(hab) }) {
                save_to_memory(mode + MODE_TANK, hab);
                let start_h: i32 = get_from_memory(hab + TANK_HEIGHT);
                save_to_memory(mode + MODE_START_HEIGHT, start_h);
                save_to_memory(mode + MODE_COST_NEG, 0.0f32);
                save_to_memory(map_view + MAPVIEW_MOVING_FLAG_45A, 1u8);
                unsafe { SET_CURRENT_COST.original()(map_view as *const u32, 0.0) };
                unsafe { DISPLAY_HELP_0.original()(bfuimgr::ui_mgr() as *const u32, 0, true) };
                return;
            }
        }
    }
    let exit_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x4) };
    unsafe { exit_fn(mode) };
}

/// `ZTTankHeightMode::handleLeftButtonDown` (`0x00489e38`).
pub(crate) fn handle_left_button_down(mode: u32, _flags: u32, _x: i32, y: i32) -> u32 {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let scroll_y: i32 = get_from_memory(map + 0x18);
    save_to_memory(mode + MODE_DRAG_START_Y, scroll_y.wrapping_add(y));
    0
}

/// `ZTTankHeightMode::canAfford` (`0x00489efc`; misnamed `adjustPrice` in old `generated.rs`).
pub(crate) fn can_afford(mode: u32, delta: i32) -> bool {
    let start_h: i32 = get_from_memory(mode + MODE_START_HEIGHT);
    let tank: u32 = get_from_memory(mode + MODE_TANK);
    let cost = unsafe { ref_from_memory::<ZTTankExhibit>(tank as *const u32) }.get_cost_to_change_height(start_h, start_h.wrapping_add(delta));
    let econ = (globals().ztgamemgr() as *const _ as u32) + 0x0c;
    terraform_mode::can_afford(econ, cost)
}

/// `ZTTankHeightMode::adjustPrice` (`0x00489f53`; misnamed `canAfford` in old `generated.rs`).
pub(crate) fn adjust_price(mode: u32, delta: i32) {
    let map_view = bfuimgr::map_view();
    let start_h: i32 = get_from_memory(mode + MODE_START_HEIGHT);
    let tank: u32 = get_from_memory(mode + MODE_TANK);
    let cost = unsafe { ref_from_memory::<ZTTankExhibit>(tank as *const u32) }.get_cost_to_change_height(start_h, start_h.wrapping_add(delta));
    let neg_cost = -cost;
    save_to_memory(mode + MODE_COST_NEG, neg_cost);
    unsafe { SET_CURRENT_COST.original()(map_view as *const u32, neg_cost) };
}

/// `ZTTankHeightMode::handleMouseMove` (`0x00489e6c`).
pub(crate) fn handle_mouse_move(mode: u32, _flags: u32, _x: i32, y: i32) -> u32 {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let step = zoom_step(get_from_memory::<i32>(map + 0xc));
    let start_h: i32 = get_from_memory(mode + MODE_START_HEIGHT);
    let drag_y: i32 = get_from_memory(mode + MODE_DRAG_START_Y);
    let scroll_y: i32 = get_from_memory(map + 0x18);
    let tank: u32 = get_from_memory(mode + MODE_TANK);
    let tank_ref = unsafe { ref_from_memory::<ZTTankExhibit>(tank as *const u32) };
    tank_ref.set_tank_height(start_h.wrapping_add(drag_y.wrapping_sub(scroll_y.wrapping_add(y)) / step));
    let mut delta = get_from_memory::<i32>(tank + TANK_HEIGHT).wrapping_sub(start_h);
    while !can_afford(mode, delta) {
        delta -= 1;
    }
    tank_ref.set_tank_height(start_h.wrapping_add(delta));
    adjust_price(mode, delta);
    0
}

/// `ZTTankHeightMode::handleLeftButtonUp` (`0x00489fc3`).
pub(crate) fn handle_left_button_up(mode: u32) -> u32 {
    let exit_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x4) };
    unsafe { exit_fn(mode) };
    0
}

/// `ZTTankHeightMode::exit_override` (`0x00489fcd`).
pub(crate) fn exit_override(mode: u32) {
    if get_from_memory::<u8>(mode + MODE_ACTIVE) == 0 {
        return;
    }
    let map_view = bfuimgr::map_view();
    save_to_memory(map_view + MAPVIEW_MOVING_FLAG_45A, 0u8);
    let tank: u32 = get_from_memory(mode + MODE_TANK);
    let start_h: i32 = get_from_memory(mode + MODE_START_HEIGHT);
    if tank != 0 && get_from_memory::<i32>(tank + TANK_HEIGHT) != start_h {
        let cost = -get_from_memory::<f32>(mode + MODE_COST_NEG);
        let game_mgr = globals().ztgamemgr();
        let zoo_status = unsafe { ref_from_memory::<ZooStatus>(((game_mgr as *const _ as u32) + 0x10) as *const u32) };
        zoo_status.spend_construction(cost);
        game_mgr.subtract_cash(cost);
        let map_view = bfuimgr::map_view();
        undo_buffer::clear_undo_actions(map_view, 1);
        let fence: u32 = get_from_memory(mode + MODE_FENCE);
        let tile = unsafe { geometry::get_tile(fence) };
        let tx: u32 = get_from_memory(tile + 0x34);
        let ty: u32 = get_from_memory(tile + 0x38);
        let (b, e, c) = empty_pool_string();
        undo_buffer::add_undo_action(map_view, 4, 0, 0, 0, u32::MAX, cost.to_bits(), tx, ty, start_h as u32, 0, b, e, c);
    }
    save_to_memory(mode + MODE_FENCE, 0u32);
    save_to_memory(mode + MODE_TANK, 0u32);
    save_to_memory(mode + MODE_ACTIVE, 0u8);
}

/// `ZTTankHeightMode::getMousePos` (`0x004fb8fe`).
pub(crate) fn get_mouse_pos(out_pos: *mut i32) -> *mut i32 {
    let mut pt = [0i32; 2];
    let get_cursor_pos: unsafe extern "system" fn(*mut [i32; 2]) -> i32 = unsafe { game_import(GET_CURSOR_POS_IAT_RVA) };
    unsafe { get_cursor_pos(&mut pt) };
    let hwnd: u32 = get_from_memory(leaf_queries::app() + 0x4c4);
    let screen_to_client: unsafe extern "system" fn(u32, *mut [i32; 2]) -> i32 = unsafe { game_import(SCREEN_TO_CLIENT_IAT_RVA) };
    unsafe { screen_to_client(hwnd, &mut pt) };
    unsafe {
        out_pos.write(pt[0]);
        out_pos.add(1).write(pt[1]);
        out_pos.add(2).write(0);
    }
    out_pos
}

/// `ZTTankHeightMode::getHitBuffer` (`0x004fb95b`).
pub(crate) fn get_hit_buffer(amount: i32) -> i32 {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let zoom: i32 = get_from_memory(map + 0xc);
    if zoom > 1 {
        zoom.wrapping_mul(amount)
    } else if zoom < -1 {
        (amount / zoom).wrapping_neg()
    } else {
        amount
    }
}

/// `ZTTankHeightMode::checkHitTest` (`0x004fb5ab`).
pub(crate) fn check_hit_test(_mode: u32, fence: u32) -> bool {
    if fence == 0 {
        return false;
    }
    let fence_type: u32 = get_from_memory(fence + ENTITY_TYPE);
    if fence_type == 0 || !is_cast_class(fence_type, CAST_FENCE_RVA) {
        return false;
    }
    if get_from_memory::<u8>(fence_type + FENCETYPE_IS_TANK_WALL) == 0 || get_from_memory::<u8>(fence + FENCE_IN_TANK) == 0 {
        return false;
    }
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let mut mouse = [0i32; 3];
    get_mouse_pos(mouse.as_mut_ptr());
    let fence_pos: [i32; 3] = get_from_memory(fence + ENTITY_POS);
    let virt = bfmap::world_to_virtual(map, fence_pos);
    let scroll_y: i32 = get_from_memory(map + 0x18);
    let wall_h: i32 = get_from_memory(fence + FENCE_WALL_HEIGHT);
    let step = zoom_step(get_from_memory::<i32>(map + 0xc));
    let top_y = virt[1].wrapping_sub(scroll_y).wrapping_sub(step.wrapping_mul(wall_h));
    mouse[1] <= top_y.wrapping_add(get_hit_buffer(0x14))
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ACTIVATE)]
    unsafe extern "thiscall" fn activate_detour(this: *const u32) {
        activate(this as u32);
    }

    #[detour(HANDLE_LEFT_BUTTON_DOWN)]
    unsafe extern "thiscall" fn handle_left_button_down_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_left_button_down(this as u32, flags, x, y)
    }

    #[detour(HANDLE_MOUSE_MOVE)]
    unsafe extern "thiscall" fn handle_mouse_move_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_mouse_move(this as u32, flags, x, y)
    }

    #[detour(REAL_CAN_AFFORD)]
    unsafe extern "thiscall" fn can_afford_detour(this: *const u32, delta: i32) -> u32 {
        u32::from(can_afford(this as u32, delta))
    }

    #[detour(REAL_ADJUST_PRICE)]
    unsafe extern "thiscall" fn adjust_price_detour(this: *const u32, delta: i32) {
        adjust_price(this as u32, delta);
    }

    #[detour(HANDLE_LEFT_BUTTON_UP)]
    unsafe extern "thiscall" fn handle_left_button_up_detour(this: *const u32, _flags: u32, _x: i32, _y: i32) -> u32 {
        handle_left_button_up(this as u32)
    }

    #[detour(EXIT_OVERRIDE)]
    unsafe extern "thiscall" fn exit_override_detour(this: *const u32) {
        exit_override(this as u32);
    }

    #[detour(CHECK_HIT_TEST_LOCAL)]
    unsafe extern "thiscall" fn check_hit_test_detour(this: *const u32, fence: *const u32) -> bool {
        check_hit_test(this as u32, fence as u32)
    }

    #[detour(GET_MOUSE_POS_LOCAL)]
    unsafe extern "stdcall" fn get_mouse_pos_detour(out_pos: *mut i32) -> *mut i32 {
        get_mouse_pos(out_pos)
    }

    #[detour(GET_HIT_BUFFER)]
    unsafe extern "stdcall" fn get_hit_buffer_detour(amount: i32) -> i32 {
        get_hit_buffer(amount)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview tank_height_mode detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
