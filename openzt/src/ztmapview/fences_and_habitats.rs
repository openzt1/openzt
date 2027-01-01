//! Stage 5 fences, tank walls and habitat changes on `ZTMapView`:
//! - `ZTMapView::replaceFence` (`0x00486965`)
//! - `ZTMapView::doSnake` (`0x0048e56c`, subsuming its non-callable switch-case split tail `0x0048f0fc`)
//! - `ZTMapView::doYSnake` (`0x0048eb89`)
//! - `ZTMapView::doXSnake` (`0x0048ec4b`)
//! - `ZTMapView::setTankWallSnakeOrder` (`0x0048edc3`)
//! - `ZTMapView::setPlaceGateMode` (`0x004e1064`)
//! - `ZTMapView::checkFenceDeletesHabitat` (`0x0050a6d5`)
//! - `ZTMapView::confirmMergeHabitats` (`0x0050a8d8`)
//! - `ZTMapView::addHabitatNameUndoActions` (`0x0050ae37`)

use glam::IVec3;
use openzt_detour::{
    generated::{
        bfmap::TILE_TO_WORLD,
        bfuimgr::CONFIRM_DIALOG_1,
        uielement::GET_SCREEN_POS,
        uiscrollingregion::CLEAR_SELECTION,
        ztmapview::{
            ADD_HABITAT_NAME_UNDO_ACTIONS, CHECK_FENCE_DELETES_HABITAT, CONFIRM_MERGE_HABITATS, DO_SNAKE, DO_XSNAKE, DO_YSNAKE,
            REPLACE_FENCE, SET_CURRENT_COST, SET_PLACE_GATE_MODE,
        },
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{geometry, orientation},
    bfmap, bftile,
    bfuimgr::get_element,
    globals::{get_module_base, globals},
    gxmixer, leaf_queries,
    type_setters::{is_cast_class, FENCE_TAG_RVA},
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_pool, ztfence,
    ztmapview::{empty_pool_string, is_tank_habitat, placement_preview, undo_buffer},
    ztui_panels,
};

/// `ZTMapView::setTankWallSnakeOrder` (`0x0048edc3`, missing from `generated.rs`).
pub(crate) use openzt_detour::generated::ztmapview::SET_TANK_WALL_SNAKE_ORDER;

/// `BFApp::buildString` (`0x0041ca7f`), variadic `cdecl` invoked with one extra `u32` format argument.
const BUILD_STRING_1: FunctionDef<unsafe extern "cdecl" fn(u32, *mut [u32; 3], u32, u32) -> *mut [u32; 3]> =
    FunctionDef::new(0x0041_ca7f);
/// `BFApp::buildString` (`0x0041ca7f`), variadic `cdecl` invoked with two extra `u32` format arguments.
const BUILD_STRING_2: FunctionDef<unsafe extern "cdecl" fn(u32, *mut [u32; 3], u32, u32, u32) -> *mut [u32; 3]> =
    FunctionDef::new(0x0041_ca7f);

const TANK_WALL_TAG_RVA: u32 = 0x0023_8720;
const EMPTY_TEXT_RVA: u32 = 0x0023_8084;
const GATE_CONVERSION_IN_PROGRESS_RVA: u32 = 0x0023_9148;
const CREATE_FLAG_RVA: u32 = 0x0023_51a4;
const SNAKE_GUARD_RVA: u32 = 0x0023_b848;
const SNAKE_LAST_TILE_RVA: u32 = 0x0023_b838;
const SNAKE_LAST_WORLD_RVA: u32 = 0x0023_b850;
const CONFIRM_DIALOG_TEXT_BASE_RVA: u32 = 0x0023_b944;
const CONFIRM_DIALOG_TEXT_OFF_RVA: u32 = 0x0023_b950;
const CONFIRM_DIALOG_LAYOUT_RVA: u32 = 0x0023_b968;

const MAPVIEW_DIR: u32 = 0x35c;
const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_SCROLLING: u32 = 0x364;
const MAPVIEW_TEMP_LIST: u32 = 0x36c;
const MAPVIEW_IS_EDGE_SNAKE: u32 = 0x3af;
const MAPVIEW_SNAKE_TYPE: u32 = 0x3b4;
const MAPVIEW_PREV_TILE: u32 = 0x3b8;
const MAPVIEW_START_TILE: u32 = 0x3c4;
const MAPVIEW_SNAKE_AXIS: u32 = 0x3d0;
const MAPVIEW_SAVED_DIR: u32 = 0x3d4;
const MAPVIEW_DIR_X: u32 = 0x3d8;
const MAPVIEW_DIR_Y: u32 = 0x3dc;
const MAPVIEW_PLACE_GATE_MODE: u32 = 0x405;
const MAPVIEW_MERGE_CONFIRM_LIST: u32 = 0x510;

const ENTITY_MIXER: u32 = 0x74;
const ENTITY_VIRTUAL_POS: u32 = 0xb4;
const ENTITY_WORLD_POS: u32 = crate::bfentity::POSITION;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;

const TYPE_VT_GET_CLASS: u32 = 0x14;
const TYPE_VT_CREATE: u32 = 0x24;
const ENTITY_VT_MORPH: u32 = 0x7c;
const ENTITY_VT_DIR_TO_SET: u32 = 0x80;
const ENTITY_VT_VALIDATE_POS: u32 = 0x84;
const WORLD_VT_ADD_ENTITY: u32 = 0x18;
const WORLD_VT_REMOVE_ENTITY: u32 = 0x1c;
const HABITAT_VT_IS_TANK: u32 = 0x20;
const UI_ELEMENT_VT_SET_TEXT: u32 = 0xc4;

const LIST12_NODE_BYTES: u32 = 12;
const LIST16_NODE_BYTES: u32 = 16;

fn tile_to_world_pos(map: u32, tile_pos: &[i32; 3], snap: &[i32; 3]) -> [i32; 3] {
    let mut world = [0i32; 3];
    unsafe {
        TILE_TO_WORLD.hooked()(map as *const u32, world.as_mut_ptr(), tile_pos.as_ptr(), snap.as_ptr());
    }
    world
}

fn create_snake_entity(map_view: u32) -> u32 {
    let entity_type: u32 = get_from_memory(map_view + MAPVIEW_SNAKE_TYPE);
    let flag: u8 = get_from_memory(get_module_base("zoo.exe") as u32 + CREATE_FLAG_RVA);
    let create_fn: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VT_CREATE) };
    unsafe { create_fn(entity_type, u32::from(flag)) }
}

/// `ZTMapView::setPlaceGateMode` (`0x004e1064`): toggles gate-placement mode; enabling clears the scrolling
/// region selection and deselects the bulldozer, while disabling clears the temp preview entity.
pub(crate) fn set_place_gate_mode(map_view: u32, enable: bool) {
    if (get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_MODE) != 0) == enable {
        return;
    }
    save_to_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_MODE, u8::from(enable));
    if enable {
        let scrolling: u32 = get_from_memory(map_view + MAPVIEW_SCROLLING);
        if scrolling != 0 {
            unsafe { CLEAR_SELECTION.original()(scrolling as *const u32) };
        }
        ztui_panels::deselect_bulldozer();
    } else {
        placement_preview::set_temp_entity(map_view, 0, 0, false, true, true);
    }
}

/// `ZTMapView::doYSnake` (`0x0048eb89`): extends a dragged line of preview entities along the Y axis.
pub(crate) fn do_y_snake(map_view: u32, tile_pos: u32, delta_y: i32, step: i32) {
    if step == 0 {
        return;
    }
    if get_from_memory::<u8>(map_view + MAPVIEW_IS_EDGE_SNAKE) != 0 {
        let dir_y: u32 = get_from_memory(map_view + MAPVIEW_DIR_Y);
        save_to_memory::<u32>(map_view + MAPVIEW_DIR, dir_y);
    }
    let mut cur_y: i32 = get_from_memory(map_view + MAPVIEW_START_TILE + 4);
    if cur_y == cur_y.wrapping_add(delta_y) {
        return;
    }
    loop {
        let next_y = get_from_memory::<i32>(tile_pos + 4).wrapping_add(step);
        save_to_memory::<i32>(tile_pos + 4, next_y);
        let dir: u32 = get_from_memory(map_view + MAPVIEW_DIR);
        let snap = bftile::snap_to_edge(dir);
        let cur_tile: [i32; 3] = get_from_memory(tile_pos);
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        let world = tile_to_world_pos(map, &cur_tile, &snap);
        let entity = create_snake_entity(map_view);
        placement_preview::set_temp_entity(map_view, entity, world.as_ptr() as u32, true, true, true);
        cur_y = cur_y.wrapping_add(step);
        let start_y: i32 = get_from_memory(map_view + MAPVIEW_START_TILE + 4);
        if cur_y == start_y.wrapping_add(delta_y) {
            break;
        }
    }
}

/// `ZTMapView::doXSnake` (`0x0048ec4b`): extends a dragged line of preview entities along the X axis.
pub(crate) fn do_x_snake(map_view: u32, tile_pos: u32, delta_x: i32, step: i32) {
    if step == 0 {
        return;
    }
    if get_from_memory::<u8>(map_view + MAPVIEW_IS_EDGE_SNAKE) != 0 {
        let dir_x: u32 = get_from_memory(map_view + MAPVIEW_DIR_X);
        save_to_memory::<u32>(map_view + MAPVIEW_DIR, dir_x);
    }
    let mut cur_x: i32 = get_from_memory(map_view + MAPVIEW_START_TILE);
    if cur_x == cur_x.wrapping_add(delta_x) {
        return;
    }
    loop {
        let next_x = get_from_memory::<i32>(tile_pos).wrapping_add(step);
        save_to_memory::<i32>(tile_pos, next_x);
        let dir: u32 = get_from_memory(map_view + MAPVIEW_DIR);
        let snap = bftile::snap_to_edge(dir);
        let cur_tile: [i32; 3] = get_from_memory(tile_pos);
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        let world = tile_to_world_pos(map, &cur_tile, &snap);
        let entity = create_snake_entity(map_view);
        placement_preview::set_temp_entity(map_view, entity, world.as_ptr() as u32, true, true, true);
        cur_x = cur_x.wrapping_add(step);
        let start_x: i32 = get_from_memory(map_view + MAPVIEW_START_TILE);
        if cur_x == start_x.wrapping_add(delta_x) {
            break;
        }
    }
}

/// `ZTMapView::doSnake` (`0x0048e56c`, subsuming its non-callable switch-case split tail `0x0048f0fc`):
/// updates the dragged line of preview fences/paths/tank walls from the anchor tile to the mouse position,
/// computing L-shaped corner segments for edge-snapped fences and marking unaffordable entries invalid.
pub(crate) fn do_snake(map_view: u32, mouse_x: i32, mouse_y: i32) {
    let base = get_module_base("zoo.exe") as u32;
    let guard_addr = base + SNAKE_GUARD_RVA;
    let last_tile_addr = base + SNAKE_LAST_TILE_RVA;
    let last_world_addr = base + SNAKE_LAST_WORLD_RVA;

    let mut guard: u8 = get_from_memory(guard_addr);
    if (guard & 1) == 0 {
        guard |= 1;
        save_to_memory::<u8>(guard_addr, guard);
        save_to_memory::<[i32; 3]>(last_world_addr, [0, 0, 0]);
    }
    if (guard & 2) == 0 {
        guard |= 2;
        save_to_memory::<u8>(guard_addr, guard);
        save_to_memory::<[i32; 3]>(last_tile_addr, [0, 0, 0]);
    }

    let mut screen_pos = [0i32; 3];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };

    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let virt = [
        get_from_memory::<i32>(map + 0x14).wrapping_add(mouse_x.wrapping_sub(screen_pos[0])),
        get_from_memory::<i32>(map + 0x18).wrapping_add(mouse_y.wrapping_sub(screen_pos[1])),
        0,
    ];
    let world = bfmap::virtual_to_world(map, virt);
    let (wx, wy, wz) = (world[0], world[1], world[2]);
    let tz_adj = if wz < 0 { wz.wrapping_sub(0xf) } else { wz };
    let tz = tz_adj / 16;
    let mut tx = wx / 64;
    let mut ty = wy / 64;
    let local_x = wx % 64;
    let local_y = wy % 64;

    let last_tile: [i32; 3] = get_from_memory(last_tile_addr);
    let last_world: [i32; 3] = get_from_memory(last_world_addr);
    let is_edge = get_from_memory::<u8>(map_view + MAPVIEW_IS_EDGE_SNAKE) != 0;
    if last_tile[0] == tx
        && last_tile[1] == ty
        && last_tile[2] == tz
        && (!is_edge || wx.wrapping_sub(last_world[0]).wrapping_abs() <= 16)
        && wy.wrapping_sub(last_world[1]).wrapping_abs() <= 16
    {
        return;
    }

    bfmap::sizing::set_selection(map, tx, ty, 1);
    save_to_memory::<[i32; 3]>(last_world_addr, [wx, wy, wz]);
    save_to_memory::<[i32; 3]>(last_tile_addr, [tx, ty, tz]);

    let start_x: i32 = get_from_memory(map_view + MAPVIEW_START_TILE);
    let start_y: i32 = get_from_memory(map_view + MAPVIEW_START_TILE + 4);
    let mut dx = tx.wrapping_sub(start_x);
    let mut dy = ty.wrapping_sub(start_y);
    let mut step_x = dx.signum();
    let mut step_y = dy.signum();

    let mut corner_y_flag = false;
    let mut corner_x_flag = false;
    let mut trim_x_flag = false;
    let mut trim_y_flag = false;

    let prev_tile: [i32; 3] = get_from_memory(map_view + MAPVIEW_PREV_TILE);
    let at_prev = prev_tile[0] == tx && prev_tile[1] == ty && prev_tile[2] == tz;
    let cur_axis: u8 = get_from_memory(map_view + MAPVIEW_SNAKE_AXIS);
    if at_prev && cur_axis != 0 {
        save_to_memory::<u8>(map_view + MAPVIEW_SNAKE_AXIS, 0);
    } else if cur_axis == 0 && (dx != 0 || dy != 0) {
        let new_axis = if step_x.wrapping_mul(dx) <= step_y.wrapping_mul(dy) { 2 } else { 1 };
        save_to_memory::<u8>(map_view + MAPVIEW_SNAKE_AXIS, new_axis);
    }

    if is_edge {
        let dir: u32 = get_from_memory(map_view + MAPVIEW_DIR);
        let axis: u8 = if dir == 0 || dir == 4 { 1 } else { 2 };
        save_to_memory::<u8>(map_view + MAPVIEW_SNAKE_AXIS, axis);
        save_to_memory::<u32>(map_view + MAPVIEW_SAVED_DIR, dir);

        let start_tile: [i32; 3] = get_from_memory(map_view + MAPVIEW_START_TILE);
        if axis == 1 {
            save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, dir);
            let anchor = tile_to_world_pos(map, &start_tile, &bftile::snap_to_edge(dir));
            if dir == 0 {
                if wx < anchor[0] {
                    if wy < anchor[1] {
                        save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 2);
                        tx = tx.wrapping_sub(1);
                    } else {
                        save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 6);
                    }
                } else if wy < anchor[1] {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 6);
                    tx = tx.wrapping_add(1);
                } else {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 2);
                }
            } else if wx > anchor[0] {
                if wy > anchor[1] {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 6);
                    tx = tx.wrapping_add(1);
                } else {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 2);
                }
            } else if wy <= anchor[1] {
                save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 6);
            } else {
                save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, 2);
                tx = tx.wrapping_sub(1);
            }
        } else {
            save_to_memory::<u32>(map_view + MAPVIEW_DIR_Y, dir);
            let anchor = tile_to_world_pos(map, &start_tile, &bftile::snap_to_edge(dir));
            if dir == 6 {
                if wy < anchor[1] {
                    if wx < anchor[0] {
                        save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 4);
                        ty = ty.wrapping_sub(1);
                    } else {
                        save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 0);
                    }
                } else if wx < anchor[0] {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 0);
                    ty = ty.wrapping_add(1);
                } else {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 4);
                }
            } else if wy > anchor[1] {
                if wx > anchor[0] {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 0);
                    ty = ty.wrapping_add(1);
                } else {
                    save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 4);
                }
            } else if wx <= anchor[0] {
                save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 0);
            } else {
                save_to_memory::<u32>(map_view + MAPVIEW_DIR_X, 4);
                ty = ty.wrapping_sub(1);
            }
        }

        dx = tx.wrapping_sub(start_x);
        dy = ty.wrapping_sub(start_y);
        step_x = dx.signum();
        step_y = dy.signum();

        match get_from_memory::<u32>(map_view + MAPVIEW_DIR) {
            0 if step_y > 0 || (step_y == 0 && local_y > 0x20) => corner_x_flag = true,
            2 if step_x < 0 || (step_x == 0 && local_x < 0x20) => corner_y_flag = true,
            4 if step_y < 0 || (step_y == 0 && local_y < 0x20) => corner_x_flag = true,
            6 if step_x > 0 || (step_x == 0 && local_x > 0x20) => corner_y_flag = true,
            _ => {}
        }

        let axis_now: u8 = get_from_memory(map_view + MAPVIEW_SNAKE_AXIS);
        let dir_y: u32 = get_from_memory(map_view + MAPVIEW_DIR_Y);
        let dir_x: u32 = get_from_memory(map_view + MAPVIEW_DIR_X);
        trim_x_flag = axis_now == 1 && ((dir_y == 6 && step_x > 0) || (dir_y == 2 && step_x < 0));
        trim_y_flag = axis_now == 2 && ((dir_x == 4 && step_y < 0) || (dir_x == 0 && step_y > 0));
    }

    let mut cur_tile: [i32; 3] = get_from_memory(map_view + MAPVIEW_START_TILE);
    let dir0: u32 = get_from_memory(map_view + MAPVIEW_DIR);
    let world0 = tile_to_world_pos(map, &cur_tile, &bftile::snap_to_edge(dir0));
    let ent0 = create_snake_entity(map_view);
    placement_preview::set_temp_entity(map_view, ent0, world0.as_ptr() as u32, false, true, true);

    let axis_run: u8 = get_from_memory(map_view + MAPVIEW_SNAKE_AXIS);
    if axis_run != 0 && (step_x != 0 || step_y != 0 || get_from_memory::<u8>(map_view + MAPVIEW_IS_EDGE_SNAKE) != 0) {
        if axis_run == 1 {
            if trim_x_flag {
                dx = dx.wrapping_sub(step_x);
            }
            do_x_snake(map_view, cur_tile.as_mut_ptr() as u32, dx, step_x);
            if trim_x_flag {
                cur_tile[0] = cur_tile[0].wrapping_add(step_x);
            }
            if corner_x_flag {
                let dir_y: u32 = get_from_memory(map_view + MAPVIEW_DIR_Y);
                save_to_memory::<u32>(map_view + MAPVIEW_DIR, dir_y);
                let world_c = tile_to_world_pos(map, &cur_tile, &bftile::snap_to_edge(dir_y));
                let ent_c = create_snake_entity(map_view);
                placement_preview::set_temp_entity(map_view, ent_c, world_c.as_ptr() as u32, true, true, true);
            }
            do_y_snake(map_view, cur_tile.as_mut_ptr() as u32, dy, step_y);
        } else {
            if trim_y_flag {
                dy = dy.wrapping_sub(step_y);
            }
            do_y_snake(map_view, cur_tile.as_mut_ptr() as u32, dy, step_y);
            if trim_y_flag {
                cur_tile[1] = cur_tile[1].wrapping_add(step_y);
            }
            if corner_y_flag {
                let dir_x: u32 = get_from_memory(map_view + MAPVIEW_DIR_X);
                save_to_memory::<u32>(map_view + MAPVIEW_DIR, dir_x);
                let world_c = tile_to_world_pos(map, &cur_tile, &bftile::snap_to_edge(dir_x));
                let ent_c = create_snake_entity(map_view);
                placement_preview::set_temp_entity(map_view, ent_c, world_c.as_ptr() as u32, true, true, true);
            }
            do_x_snake(map_view, cur_tile.as_mut_ptr() as u32, dx, step_x);
        }
    }

    if get_from_memory::<u8>(map_view + MAPVIEW_IS_EDGE_SNAKE) != 0 {
        let saved_dir: u32 = get_from_memory(map_view + MAPVIEW_SAVED_DIR);
        save_to_memory::<u32>(map_view + MAPVIEW_DIR, saved_dir);
    }

    let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_LIST);
    let mut total: f32 = 0.0;
    let mut node: u32 = get_from_memory(head);
    while node != head {
        let next: u32 = get_from_memory(node);
        let entry: u32 = get_from_memory(node + 8);
        if get_from_memory::<u8>(entry + 8) != 0 {
            let cost: f32 = get_from_memory(entry + 4);
            let next_total = total + cost;
            let cash: f32 = get_from_memory(globals().ztgamemgr_ptr() as u32 + 0xc);
            if next_total <= 0.0 || next_total <= cash {
                total = next_total;
            } else {
                save_to_memory::<u8>(entry + 8, 0);
            }
        }
        node = next;
    }
    unsafe { SET_CURRENT_COST.original()(map_view as *const u32, -total) };
}

/// `ZTMapView::setTankWallSnakeOrder` (`0x0048edc3`): when the temp-entity snake holds tank walls, reorders
/// the list so walls with an edge neighbor or existing fence on their tile edge come first, followed by the rest.
pub(crate) fn set_tank_wall_snake_order(map_view: u32) {
    let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_LIST);
    let first_node: u32 = get_from_memory(head);
    let first_entry: u32 = get_from_memory(first_node + 8);
    let first_entity: u32 = get_from_memory(first_entry + 0x10);
    let first_type: u32 = get_from_memory(first_entity + ENTITY_TYPE);
    if first_type == 0 || !is_cast_class(first_type, TANK_WALL_TAG_RVA) {
        return;
    }

    let mut entries = Vec::new();
    let mut node: u32 = get_from_memory(head);
    while node != head {
        let next: u32 = get_from_memory(node);
        entries.push(get_from_memory::<u32>(node + 8));
        vanilla_pool::free(node, LIST12_NODE_BYTES);
        node = next;
    }
    save_to_memory::<u32>(head, head);
    save_to_memory::<u32>(head + 4, head);

    let mut connected = Vec::with_capacity(entries.len());
    let mut disconnected = Vec::new();
    for entry in entries {
        let ent: u32 = get_from_memory(entry + 0x10);
        let fence = if ent != 0 && is_cast_class(get_from_memory(ent + ENTITY_TYPE), FENCE_TAG_RVA) {
            ent
        } else {
            0
        };
        let has_neighbor = unsafe { ztfence::has_edge_neighbor(fence) };
        let has_existing_edge = if has_neighbor {
            true
        } else {
            let rot: i32 = get_from_memory(fence + ENTITY_ROTATION);
            if rot != -1 {
                let tile = unsafe { geometry::get_tile(fence) };
                get_from_memory::<u32>(tile + 0x14 + ((rot / 2) as u32) * 4) != 0
            } else {
                false
            }
        };
        if has_existing_edge {
            connected.push(entry);
        } else {
            disconnected.push(entry);
        }
    }

    for entry in connected.into_iter().chain(disconnected) {
        let new_node = vanilla_pool::allocate_small(LIST12_NODE_BYTES);
        let prev: u32 = get_from_memory(head + 4);
        save_to_memory::<u32>(new_node, head);
        save_to_memory::<u32>(new_node + 4, prev);
        save_to_memory::<u32>(new_node + 8, entry);
        save_to_memory::<u32>(prev, new_node);
        save_to_memory::<u32>(head + 4, new_node);
    }
}

/// `ZTMapView::checkFenceDeletesHabitat` (`0x0050a6d5`): writes the habitats on both sides of `fence` into
/// `out_hab1`/`out_hab2` and returns whether removing `fence` would merge/delete a habitat (including tank rules).
pub(crate) fn check_fence_deletes_habitat(map_view: u32, fence: u32, out_hab1: &mut u32, out_hab2: &mut u32) -> bool {
    let mut result = false;
    let tile = unsafe { geometry::get_tile(fence) };
    let rot: i32 = get_from_memory(fence + ENTITY_ROTATION);
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let neighbor = bfmap::get_neighbor(map, tile, rot as u32);
    let hab_mgr = globals().zthabitatmgr();

    let hab1 = if tile == 0 {
        0
    } else {
        hab_mgr.get_habitat_ptr(get_from_memory(tile + 0x34), get_from_memory(tile + 0x38))
    };
    *out_hab1 = hab1;

    let hab2 = if neighbor == 0 {
        0
    } else {
        hab_mgr.get_habitat_ptr(get_from_memory(neighbor + 0x34), get_from_memory(neighbor + 0x38))
    };
    *out_hab2 = hab2;

    if neighbor == 0 || hab1 == hab2 {
        return false;
    }

    let opp_fence = if rot == -1 {
        0
    } else {
        let opp_dir = rot.wrapping_sub(4) & 7;
        if opp_dir == -1 {
            0
        } else {
            let candidate: u32 = get_from_memory(neighbor + 0x14 + ((opp_dir / 2) as u32) * 4);
            if candidate != 0 && is_cast_class(get_from_memory(candidate + ENTITY_TYPE), FENCE_TAG_RVA) {
                candidate
            } else {
                0
            }
        }
    };

    if opp_fence == 0 {
        result = true;
    } else {
        let opp_type_raw: u32 = get_from_memory(opp_fence + ENTITY_TYPE);
        let opp_type = if opp_type_raw != 0 && is_cast_class(opp_type_raw, FENCE_TAG_RVA) {
            opp_type_raw
        } else {
            0
        };
        if get_from_memory::<u8>(opp_type + 0x192) == 0 {
            result = true;
        }
    }

    if is_tank_habitat(hab1) && is_tank_habitat(hab2) {
        return opp_fence != 0;
    }

    if fence != 0
        && is_cast_class(get_from_memory(fence + ENTITY_TYPE), TANK_WALL_TAG_RVA)
        && get_from_memory::<u8>(fence + crate::zttankwall::HAS_HEIGHT) != 0
    {
        if opp_fence != 0 {
            let opp_type_raw: u32 = get_from_memory(opp_fence + ENTITY_TYPE);
            let opp_type = if opp_type_raw != 0 && is_cast_class(opp_type_raw, FENCE_TAG_RVA) {
                opp_type_raw
            } else {
                0
            };
            if get_from_memory::<u8>(opp_type + 0x193) == 0 {
                return result;
            }
        }
        return true;
    }

    result
}

/// `ZTMapView::confirmMergeHabitats` (`0x0050a8d8`): deduplicates habitat-pair prompts in the list at `+0x510`,
/// formats the merge/delete question for the two habitats, and runs `BFUIMgr::confirmDialog`.
pub(crate) fn confirm_merge_habitats(map_view: u32, hab1: u32, hab2: u32) -> bool {
    let (lo, hi) = if hab1 < hab2 { (hab1, hab2) } else { (hab2, hab1) };
    let head: u32 = get_from_memory(map_view + MAPVIEW_MERGE_CONFIRM_LIST);
    let mut node: u32 = get_from_memory(head);
    while node != head {
        if get_from_memory::<u32>(node + 8) == lo && get_from_memory::<u32>(node + 12) == hi {
            return false;
        }
        node = get_from_memory(node);
    }

    let new_node = vanilla_pool::allocate_small(LIST16_NODE_BYTES);
    let prev: u32 = get_from_memory(head + 4);
    save_to_memory::<u32>(new_node, head);
    save_to_memory::<u32>(new_node + 4, prev);
    save_to_memory::<u32>(new_node + 8, lo);
    save_to_memory::<u32>(new_node + 12, hi);
    save_to_memory::<u32>(prev, new_node);
    save_to_memory::<u32>(head + 4, new_node);

    let app = leaf_queries::app();
    let mut prompt = [0u32; 3];
    let hab1_default = get_from_memory::<u8>(hab1 + 0x2c) != 0;
    let hab2_default = get_from_memory::<u8>(hab2 + 0x2c) != 0;
    if !hab1_default && !hab2_default {
        let name1: u32 = get_from_memory(hab1 + 0x154);
        let name2: u32 = get_from_memory(hab2 + 0x154);
        unsafe { BUILD_STRING_2.original()(app, &mut prompt as *mut [u32; 3], 0x9c, name1, name2) };
    } else if !hab1_default {
        let str_id = if is_tank_habitat(hab1) { 0xa0 } else { 0x9d };
        let name1: u32 = get_from_memory(hab1 + 0x154);
        unsafe { BUILD_STRING_1.original()(app, &mut prompt as *mut [u32; 3], str_id, name1) };
    } else {
        let str_id = if is_tank_habitat(hab2) { 0xa0 } else { 0x9d };
        let name2: u32 = get_from_memory(hab2 + 0x154);
        unsafe { BUILD_STRING_1.original()(app, &mut prompt as *mut [u32; 3], str_id, name2) };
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

/// `ZTMapView::addHabitatNameUndoActions` (`0x0050ae37`): records kind-`0xb` undo actions saving the name and
/// gate position of each non-default habitat adjacent to `fence`.
pub(crate) fn add_habitat_name_undo_actions(map_view: u32, fence: u32) {
    if fence == 0 {
        return;
    }
    let hab_mgr = globals().zthabitatmgr();
    let record_for_tile = |tile: u32| {
        if tile == 0 {
            return;
        }
        let tx: i32 = get_from_memory(tile + 0x34);
        let ty: i32 = get_from_memory(tile + 0x38);
        let hab = hab_mgr.get_habitat_ptr(tx, ty);
        if hab != 0 && get_from_memory::<u8>(hab + 0x2c) == 0 {
            let gate_tile: u32 = get_from_memory(hab + 0x8c);
            let (gx, gy, grot) = if gate_tile != 0 {
                (
                    get_from_memory::<u32>(gate_tile + 0x34),
                    get_from_memory::<u32>(gate_tile + 0x38),
                    get_from_memory::<u32>(hab + 0x90),
                )
            } else {
                (0, 0, u32::MAX)
            };
            let name_begin: u32 = get_from_memory(hab + 0x154);
            let name_end: u32 = get_from_memory(hab + 0x158);
            let (b, e, c) = undo_buffer::copy_pool_string(name_begin, name_end);
            undo_buffer::add_undo_action(
                map_view,
                0xb,
                0,
                0,
                0,
                grot,
                0,
                tx as u32,
                ty as u32,
                gx,
                gy,
                b,
                e,
                c,
            );
        }
    };

    let tile = unsafe { geometry::get_tile(fence) };
    record_for_tile(tile);
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let rot: u32 = get_from_memory(fence + ENTITY_ROTATION);
    let neighbor = bfmap::get_neighbor(map, tile, rot);
    record_for_tile(neighbor);
}

/// `ZTMapView::replaceFence` (`0x00486965`): replaces `old_fence` with `new_fence_template`'s type — morphing in
/// place when both share a class, or removing and recreating across classes (e.g. fence <-> tank wall), with
/// habitat merge confirmation, `fenceReplaced` notification, and undo-action recording.
pub(crate) fn replace_fence(map_view: u32, old_fence: u32, new_fence_template: u32, cost: f32, is_undo: bool) -> u32 {
    let new_type_raw: u32 = get_from_memory(new_fence_template + ENTITY_TYPE);
    let new_type = if new_type_raw != 0 && is_cast_class(new_type_raw, FENCE_TAG_RVA) {
        new_type_raw
    } else {
        0
    };
    let old_type_raw: u32 = get_from_memory(old_fence + ENTITY_TYPE);
    let old_type = if old_type_raw != 0 && is_cast_class(old_type_raw, FENCE_TAG_RVA) {
        old_type_raw
    } else {
        0
    };
    let new_rot: u32 = get_from_memory(new_fence_template + ENTITY_ROTATION);
    let mut merged = false;

    if get_from_memory::<u8>(old_type + 0x192) != 0 && get_from_memory::<u8>(new_type + 0x192) == 0 {
        let mut hab1 = 0u32;
        let mut hab2 = 0u32;
        if check_fence_deletes_habitat(map_view, old_fence, &mut hab1, &mut hab2)
            && !(is_tank_habitat(hab1) && is_tank_habitat(hab2))
            && leaf_queries::is_undoing(map_view) == 0
        {
            if !confirm_merge_habitats(map_view, hab1, hab2) {
                return old_fence;
            }
            merged = true;
        }
    }

    let saved_15c: u32 = get_from_memory(old_fence + crate::ztfence::STRENGTH);
    let saved_160: u32 = get_from_memory(old_fence + crate::ztfence::CONDITION);

    let get_class_old: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(old_type, TYPE_VT_GET_CLASS) };
    let get_class_new: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(new_type, TYPE_VT_GET_CLASS) };
    let old_cls = unsafe { get_class_old(old_type) };
    let new_cls = unsafe { get_class_new(new_type) };
    let old_begin: u32 = get_from_memory(old_cls);
    let old_len = get_from_memory::<u32>(old_cls + 4).wrapping_sub(old_begin) as usize;
    let new_begin: u32 = get_from_memory(new_cls);
    let new_len = get_from_memory::<u32>(new_cls + 4).wrapping_sub(new_begin) as usize;
    let same_class = old_len == new_len
        && (old_len == 0
            || unsafe {
                std::slice::from_raw_parts(old_begin as *const u8, old_len)
                    == std::slice::from_raw_parts(new_begin as *const u8, new_len)
            });

    if same_class {
        if merged {
            add_habitat_name_undo_actions(map_view, old_fence);
        }
        let morph: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(old_fence, ENTITY_VT_MORPH) };
        unsafe { morph(old_fence, new_type, 0) };
        let validate: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(old_fence, ENTITY_VT_VALIDATE_POS) };
        unsafe { validate(old_fence, 1) };
        let rot: u32 = get_from_memory(old_fence + ENTITY_ROTATION);
        let tile = unsafe { geometry::get_tile(old_fence) };
        globals().zthabitatmgr().fence_replaced(tile, rot);
        if is_undo {
            return old_fence;
        }
        let world_pos: [i32; 3] = get_from_memory(old_fence + ENTITY_WORLD_POS);
        let (b, e, c) = empty_pool_string();
        undo_buffer::add_undo_action(
            map_view,
            1,
            0,
            old_type,
            world_pos.as_ptr() as u32,
            new_rot,
            cost.to_bits(),
            saved_160,
            saved_15c,
            0,
            0,
            b,
            e,
            c,
        );
        return old_fence;
    }

    let base = get_module_base("zoo.exe") as u32;
    let old_can_form = get_from_memory::<u8>(old_type + 0x192) != 0;
    let new_can_form = get_from_memory::<u8>(new_type + 0x192) != 0;
    if old_can_form {
        if new_can_form {
            save_to_memory::<u8>(base + GATE_CONVERSION_IN_PROGRESS_RVA, 1);
        }
    } else if new_can_form {
        let rot: i32 = get_from_memory(old_fence + ENTITY_ROTATION);
        let tile = unsafe { geometry::get_tile(old_fence) };
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        let neighbor = bfmap::get_neighbor(map, tile, rot as u32);
        if rot != -1 {
            let opp_dir = rot.wrapping_sub(4) & 7;
            if opp_dir != -1 {
                let opp: u32 = get_from_memory(neighbor + 0x14 + ((opp_dir / 2) as u32) * 4);
                if opp != 0 && is_cast_class(get_from_memory(opp + ENTITY_TYPE), FENCE_TAG_RVA) {
                    let opp_type_raw: u32 = get_from_memory(opp + ENTITY_TYPE);
                    let opp_type = if opp_type_raw != 0 && is_cast_class(opp_type_raw, FENCE_TAG_RVA) {
                        opp_type_raw
                    } else {
                        0
                    };
                    if get_from_memory::<u8>(opp_type + 0x192) != 0 {
                        save_to_memory::<u8>(base + GATE_CONVERSION_IN_PROGRESS_RVA, 1);
                    }
                }
            }
        }
    }

    let rot: u32 = get_from_memory(old_fence + ENTITY_ROTATION);
    let world_pos: [i32; 3] = get_from_memory(old_fence + ENTITY_WORLD_POS);
    let subtype_ptr: u32 = get_from_memory(get_from_memory::<u32>(old_fence + ENTITY_TYPE) + 0xa4);
    let was_gate = get_from_memory::<u8>(subtype_ptr) == b'g';

    let world_mgr = globals().ztworldmgr_ptr() as u32;
    let remove_ent: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(world_mgr, WORLD_VT_REMOVE_ENTITY) };
    unsafe { remove_ent(world_mgr, old_fence, u32::from(is_undo)) };

    let create_fn: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(new_type, TYPE_VT_CREATE) };
    let created = unsafe { create_fn(new_type, 0) };
    let new_fence = if created != 0 && is_cast_class(get_from_memory(created + ENTITY_TYPE), FENCE_TAG_RVA) {
        created
    } else {
        0
    };

    if was_gate {
        unsafe { ztfence::make_gate(new_fence) };
    } else {
        unsafe { ztfence::make_fence(new_fence) };
    }

    let mixer = new_fence + ENTITY_MIXER;
    let anim_idx: u32 = get_from_memory(mixer + 0x58);
    let vec_begin: u32 = get_from_memory(mixer);
    let vec_end: u32 = get_from_memory(mixer + 4);
    let count = (vec_end.wrapping_sub(vec_begin) as i32) / 12;
    let anim_set = if anim_idx < (count as u32) {
        get_from_memory::<u32>(vec_begin + anim_idx * 12)
    } else {
        0
    };
    let mut flip_flag: u8 = 0;
    let dir_to_set: unsafe extern "thiscall" fn(u32, u32, *mut u8, u32, u32) -> u32 =
        unsafe { virtual_method(new_fence, ENTITY_VT_DIR_TO_SET) };
    let set_idx = unsafe { dir_to_set(new_fence, rot, &mut flip_flag, anim_set, 0) };
    gxmixer::set_set(mixer, set_idx, flip_flag);

    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let virt = bfmap::world_to_virtual(map, world_pos);
    save_to_memory::<[i32; 3]>(new_fence + ENTITY_VIRTUAL_POS, virt);
    unsafe { orientation::set_world_pos(new_fence, world_pos.as_ptr() as u32) };
    save_to_memory::<u32>(new_fence + ENTITY_ROTATION, rot);

    let add_ent: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(world_mgr, WORLD_VT_ADD_ENTITY) };
    unsafe { add_ent(world_mgr, new_fence) };
    save_to_memory::<u8>(base + GATE_CONVERSION_IN_PROGRESS_RVA, 0);

    let validate: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(new_fence, ENTITY_VT_VALIDATE_POS) };
    unsafe { validate(new_fence, 1) };
    let new_rot_final: u32 = get_from_memory(new_fence + ENTITY_ROTATION);
    let new_tile = unsafe { geometry::get_tile(new_fence) };
    globals().zthabitatmgr().fence_replaced(new_tile, new_rot_final);

    if is_undo {
        return new_fence;
    }

    let (b1, e1, c1) = empty_pool_string();
    undo_buffer::add_undo_action(
        map_view,
        9,
        old_fence as i32,
        0,
        0,
        u32::MAX,
        0,
        saved_160,
        saved_15c,
        0,
        0,
        b1,
        e1,
        c1,
    );
    let (b2, e2, c2) = empty_pool_string();
    undo_buffer::add_undo_action(
        map_view,
        9,
        new_fence as i32,
        0,
        0,
        u32::MAX,
        cost.to_bits(),
        0,
        0,
        0,
        0,
        b2,
        e2,
        c2,
    );
    new_fence
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(REPLACE_FENCE)]
    unsafe extern "thiscall" fn replace_fence_detour(
        this: *const u32,
        old_fence: *const u32,
        new_fence: *const u32,
        cost: f32,
        is_undo: bool,
    ) -> *const i32 {
        replace_fence(this as u32, old_fence as u32, new_fence as u32, cost, is_undo) as *const i32
    }

    #[detour(DO_SNAKE)]
    unsafe extern "thiscall" fn do_snake_detour(this: *const u32, mouse_x: i32, mouse_y: i32) {
        do_snake(this as u32, mouse_x, mouse_y);
    }

    #[detour(DO_YSNAKE)]
    unsafe extern "thiscall" fn do_y_snake_detour(this: *const u32, tile_pos: *const IVec3, delta_y: i32, step: i32) {
        do_y_snake(this as u32, tile_pos as u32, delta_y, step);
    }

    #[detour(DO_XSNAKE)]
    unsafe extern "thiscall" fn do_x_snake_detour(this: *const u32, tile_pos: *const IVec3, delta_x: i32, step: i32) {
        do_x_snake(this as u32, tile_pos as u32, delta_x, step);
    }

    #[detour(SET_TANK_WALL_SNAKE_ORDER)]
    unsafe extern "fastcall" fn set_tank_wall_snake_order_detour(this: *const u32) {
        set_tank_wall_snake_order(this as u32);
    }

    #[detour(SET_PLACE_GATE_MODE)]
    unsafe extern "thiscall" fn set_place_gate_mode_detour(this: *const u32, enable: bool) {
        set_place_gate_mode(this as u32, enable);
    }

    #[detour(CHECK_FENCE_DELETES_HABITAT)]
    unsafe extern "thiscall" fn check_fence_deletes_habitat_detour(
        this: *const u32,
        fence: *const u32,
        out_hab1: *const i32,
        out_hab2: *const i32,
    ) -> bool {
        let mut h1 = 0u32;
        let mut h2 = 0u32;
        let res = check_fence_deletes_habitat(this as u32, fence as u32, &mut h1, &mut h2);
        save_to_memory::<u32>(out_hab1 as u32, h1);
        save_to_memory::<u32>(out_hab2 as u32, h2);
        res
    }

    #[detour(CONFIRM_MERGE_HABITATS)]
    unsafe extern "thiscall" fn confirm_merge_habitats_detour(this: *const u32, hab1: *const u32, hab2: *const u32) -> bool {
        confirm_merge_habitats(this as u32, hab1 as u32, hab2 as u32)
    }

    #[detour(ADD_HABITAT_NAME_UNDO_ACTIONS)]
    unsafe extern "thiscall" fn add_habitat_name_undo_actions_detour(this: *const u32, fence: *const u32) {
        add_habitat_name_undo_actions(this as u32, fence as u32);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview fences_and_habitats detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
