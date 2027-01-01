//! Stage 8: Bulldozing — `ZTBulldozerMode` (13 functions) plus `ZTMapView::removeHighlightedEntity`
//! (`0x00509176`) and `ZTMapView::setBulldozer` (`0x005096e8`). `ZTBulldozerMode::removeMultipleEntities_tail_0x4fb418`
//! (`0x004fb418`) is a 10-instruction compiler hot/cold split block of `removeMultipleEntities` and is subsumed by
//! the `0x005092f4` detour.

use openzt_detour::generated::{
    bfuimgr::{DISPLAY_HELP_0, DISPLAY_HELP_1, DISPLAY_MESSAGE_0},
    uielement::GET_SCREEN_POS,
    uiscrollingregion::CLEAR_SELECTION,
    ztbulldozermode::{
        ACTIVATE, CAN_DELETE, CHECK_MOUSE_OVER_ENTITY, CHECK_TANK_MERGE, EXIT_OVERRIDE, HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP, HANDLE_MOUSE_MOVE,
        HIGHLIGHT_MULTI_SELECTION, REMOVE_LEFTOVER_FENCES, REMOVE_MULTIPLE_ENTITIES, SELECT_TANK_MERGE_FENCE, SET_HIGHLIGHTED_ENTITY as BD_SET_HIGHLIGHTED_ENTITY,
    },
    ztmapview::{
        HIGHLIGHT_MAP, REMOVE_HIGHLIGHTED_ENTITY, SET_BULLDOZER, SET_CURRENT_COST, SET_HIGHLIGHTED_ENTITY as MAPVIEW_SET_HIGHLIGHTED_ENTITY,
        UNDO_LAST_ACTION_0, USE_CURSOR,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry,
    bfmap::{self, painting::terrain_paint_cost, sizing::set_selection},
    bftile, bfuimgr,
    globals::{get_module_base, globals},
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_rbtree::{rb_set_insert, rb_tree_clear, walk_nodes, SET_NODE_SIZE},
    ztbuilding::draw::lists_structures,
    ztmapview::{is_cast_class, is_tank_habitat, map_tile_ptr, removal, selection},
};

// Global RVAs (`zoo.exe` base `0x0040_0000`).
const BFUIMGR_RVA: u32 = 0x0023_8de0;
const FENCE_TAG_RVA: u32 = 0x0023_8660;
const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const PATH_TAG_RVA: u32 = 0x0023_86a0;
const TANKWALL_TAG_RVA: u32 = 0x0023_8720;
const RUBBLE_TAG_RVA: u32 = 0x0023_87e0;
const GET_SYSTEM_METRICS_IAT_RVA: u32 = 0x0022_d2e0;
const GET_ASYNC_KEY_STATE_IAT_RVA: u32 = 0x0022_d230;

// `ZTApp` dev-mode check constants.
const APP: u32 = crate::bfentity::APP;
const APP_GUARD: u32 = APP + 0x0c;
const APP_GUARD_INIT: u32 = 0x0044_1880;
const APP_DEV_MODE: u32 = 0x442;

// `ZTMapView` field offsets.
const MAPVIEW_FLAGS: u32 = 0x7c;
const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_SCROLLING_REGION: u32 = 0x364;
const MAPVIEW_SAVED_SEL_SIZE: u32 = 0x39c;
const MAPVIEW_BULLDOZER_MODE: u32 = 0x3f4;
const MAPVIEW_TERRAFORM_MODE: u32 = 0x3f8;
const MAPVIEW_MOUSE_OVER: u32 = 0x424;
const MAPVIEW_PREV_MOUSE_OVER: u32 = 0x428;
const MAPVIEW_HIGHLIGHTED: u32 = 0x434;
const MAPVIEW_SELECTED: u32 = 0x438;
const MAPVIEW_SHOW_SELECTION: u32 = 0x454;
const MAPVIEW_CANCEL_AND_UNDO: u32 = 0x455;
const MAPVIEW_ALLOW_CURSOR_CHANGE: u32 = 0x458;
const MAPVIEW_PAINT_PREVIEW: u32 = 0x45a;
const MAPVIEW_HIGHLIGHT_COLOR: u32 = 0x508;

// `BFMap` / `BFTile` / `BFEntity` offsets.
const MAP_SCROLL_X: u32 = 0x14;
const MAP_SCROLL_Y: u32 = 0x18;
const MAP_SEL_LEFT: u32 = 0x1c;
const MAP_SEL_RIGHT: u32 = 0x24;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_DRAW_SELECTION: u32 = 0x34;
const MAP_TILES: u32 = 0x38;
const TILE_SIZE: u32 = 0x8c;
const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const TILE_TERRAIN_FLAGS: u32 = 0x83;
const ENTITY_HELP_STR: u32 = 0x108;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = 0x12c;
const SCENERY_TYPE_DELETABLE: u32 = 0x129;
const SCENERY_TYPE_FOLIAGE_FLAG: u32 = 0x12a;
const TANKWALL_FLAG_0X464: u32 = 0x464;
const RUBBLE_GROUP_VEC_PTR: u32 = 0x158;
const WORLD_MGR_BULLDOZE_FLAGS: u32 = 0x3e;
const TF_IS_PAINTING: u32 = 0x14;
const TF_TERRAIN_INDEX: u32 = 0x18;

// `ZTBulldozerMode` field offsets.
const BD_ACTIVE: u32 = 0x04;
const BD_IS_MULTI_SELECTING: u32 = 0x08;
const BD_DRAG_CANCELLED: u32 = 0x09;
const BD_IS_REMOVING_MULTI: u32 = 0x0a;
const BD_START_TILE_X: u32 = 0x0c;
const BD_START_TILE_Y: u32 = 0x10;
const BD_START_TILE_Z: u32 = 0x14;
const BD_END_TILE_X: u32 = 0x18;
const BD_END_TILE_Y: u32 = 0x1c;
const BD_END_TILE_Z: u32 = 0x20;
const BD_START_MOUSE_X: u32 = 0x24;
const BD_START_MOUSE_Y: u32 = 0x28;
const BD_TANK_MERGE_SET: u32 = 0x2c;
const BD_MOUSE_DOWN: u32 = 0x38;

fn bfuimgr_ptr() -> *const u32 {
    (get_module_base("zoo.exe") as u32 + BFUIMGR_RVA) as *const u32
}

unsafe fn game_import<T: Copy>(iat_rva: u32) -> T {
    let slot = (get_module_base("zoo.exe") as u32 + iat_rva) as *const T;
    unsafe { *slot }
}

fn is_dev_mode() -> bool {
    if get_from_memory::<u32>(APP_GUARD) == 0 {
        save_to_memory(APP_GUARD, APP_GUARD_INIT);
    }
    get_from_memory::<u8>(APP + APP_DEV_MODE) != 0
}

fn valid_habitat_at_tile(tile: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    let tx: i32 = get_from_memory(tile + TILE_X);
    let ty: i32 = get_from_memory(tile + TILE_Y);
    let hab = globals().zthabitatmgr().get_habitat_ptr(tx, ty);
    if is_tank_habitat(hab) { hab } else { 0 }
}

fn set_draw_highlighted(entity: u32, enable: u32, color_ptr: u32) {
    let f: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(entity, 0xd0) };
    unsafe { f(entity, enable, color_ptr) };
}

fn get_sell_price(entity: u32) -> f32 {
    let f: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(entity, 0x120) };
    unsafe { f(entity) }
}

fn highlight_map_inline(map_view: u32, enable: u8) {
    save_to_memory::<u8>(map_view + MAPVIEW_SHOW_SELECTION, enable);
    let flags: u32 = get_from_memory(map_view + MAPVIEW_FLAGS);
    if ((flags >> 2) & 1) != 0 {
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        save_to_memory::<u8>(map + MAP_DRAW_SELECTION, enable);
    }
}

fn is_in_rubble_group(rubble: u32, entity_id: i32) -> bool {
    let vec_ptr: u32 = get_from_memory(rubble + RUBBLE_GROUP_VEC_PTR);
    if vec_ptr == 0 {
        return false;
    }
    let mut cur: u32 = get_from_memory(vec_ptr);
    let end: u32 = get_from_memory(vec_ptr + 4);
    while cur != end {
        if get_from_memory::<i32>(cur) == entity_id {
            return true;
        }
        cur += 4;
    }
    false
}

fn push_unique(vec: &mut Vec<u32>, value: u32) {
    if !vec.contains(&value) {
        vec.push(value);
    }
}

fn collect_fence_with_tank_merge(mode: u32, fence: u32, entities: &mut Vec<u32>) {
    let mut merge_fence = check_tank_merge(mode, fence);
    if merge_fence == 0 || !is_cast_class(get_from_memory::<u32>(merge_fence + ENTITY_TYPE), TANKWALL_TAG_RVA) {
        merge_fence = 0;
    } else if get_from_memory::<u8>(merge_fence + TANKWALL_FLAG_0X464) == 0 {
        push_unique(entities, merge_fence);
    }
    push_unique(entities, fence);
    if merge_fence != 0 {
        if get_from_memory::<u8>(merge_fence + TANKWALL_FLAG_0X464) != 0 {
            push_unique(entities, merge_fence);
        }
        let fence_as_fence = if is_cast_class(get_from_memory::<u32>(fence + ENTITY_TYPE), FENCE_TAG_RVA) {
            fence
        } else {
            0
        };
        let head: u32 = get_from_memory(mode + BD_TANK_MERGE_SET);
        for node in walk_nodes(head) {
            let mf: u32 = get_from_memory(node + 0x10);
            if mf != fence_as_fence && mf != merge_fence {
                push_unique(entities, mf);
            }
        }
    }
}

fn entity_is_bulldoze_deletable(entity: u32) -> (bool, bool, bool) {
    if entity == 0 {
        return (false, false, false);
    }
    let etype: u32 = get_from_memory(entity + ENTITY_TYPE);
    let is_path = is_cast_class(etype, PATH_TAG_RVA);
    let is_scenery = is_cast_class(etype, SCENERY_TAG_RVA);
    let ok = is_path || (is_scenery && (get_from_memory::<u8>(etype + SCENERY_TYPE_DELETABLE) != 0 || is_dev_mode()));
    (ok, is_path, is_scenery)
}

/// `ZTBulldozerMode::selectTankMergeFence` (`0x00508c23`): unhighlights and clears the tank-merge fence set at
/// `+0x2c`, then if `fence` is non-null inserts it and every shared fence between its two adjacent habitats into
/// `+0x2c` and highlights them.
pub(crate) fn select_tank_merge_fence(mode: u32, fence: u32) {
    let tree = mode + BD_TANK_MERGE_SET;
    let head: u32 = get_from_memory(tree);
    for node in walk_nodes(head) {
        let ent: u32 = get_from_memory(node + 0x10);
        if ent != 0 {
            set_draw_highlighted(ent, 0, 0);
        }
    }
    rb_tree_clear(tree, SET_NODE_SIZE);
    if fence == 0 {
        return;
    }
    rb_set_insert(tree, fence);
    let map_view = bfuimgr::map_view();
    set_draw_highlighted(fence, 1, map_view + MAPVIEW_HIGHLIGHT_COLOR);

    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let tile1 = unsafe { geometry::get_tile(fence) };
    let hab1 = valid_habitat_at_tile(tile1);
    let rot: u32 = get_from_memory(fence + ENTITY_ROTATION);
    let tile2 = bfmap::get_neighbor(map, tile1, rot);
    let hab2 = valid_habitat_at_tile(tile2);
    if hab1 == 0 || hab2 == 0 || hab1 == hab2 {
        return;
    }

    let begin: u32 = get_from_memory(hab1 + 0x48);
    let end: u32 = get_from_memory(hab1 + 0x4c);
    let mut pairs = Vec::with_capacity(((end - begin) / 8) as usize);
    let mut cur = begin;
    while cur != end {
        pairs.push((get_from_memory::<u32>(cur), get_from_memory::<u32>(cur + 4)));
        cur += 8;
    }
    for (t_a, t_b) in pairs {
        if valid_habitat_at_tile(t_b) != hab2 {
            continue;
        }
        let dir1 = bfmap::tile_direction(t_a, t_b);
        if dir1 != -1 {
            let f1: u32 = get_from_memory(t_a + 0x14 + ((dir1 / 2) as u32) * 4);
            if f1 != 0 && is_cast_class(get_from_memory::<u32>(f1 + ENTITY_TYPE), FENCE_TAG_RVA) {
                rb_set_insert(tree, f1);
                let mv = bfuimgr::map_view();
                set_draw_highlighted(f1, 1, mv + MAPVIEW_HIGHLIGHT_COLOR);
            }
        }
        let dir2 = bfmap::tile_direction(t_b, t_a);
        if dir2 != -1 {
            let f2: u32 = get_from_memory(t_b + 0x14 + ((dir2 / 2) as u32) * 4);
            if f2 != 0 && is_cast_class(get_from_memory::<u32>(f2 + ENTITY_TYPE), FENCE_TAG_RVA) {
                rb_set_insert(tree, f2);
                let mv = bfuimgr::map_view();
                set_draw_highlighted(f2, 1, mv + MAPVIEW_HIGHLIGHT_COLOR);
            }
        }
    }
}

/// `ZTBulldozerMode::checkTankMerge` (`0x005090b5`): for a fence separating two different habitats where the
/// opposite edge holds a tank wall, selects the merge-fence group and returns that opposite tank wall.
pub(crate) fn check_tank_merge(mode: u32, entity: u32) -> u32 {
    if entity == 0 {
        return 0;
    }
    if !is_cast_class(get_from_memory::<u32>(entity + ENTITY_TYPE), FENCE_TAG_RVA) {
        return 0;
    }
    let tile1 = unsafe { geometry::get_tile(entity) };
    let hab1 = valid_habitat_at_tile(tile1);
    if hab1 == 0 {
        return 0;
    }
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let rot: i32 = get_from_memory(entity + ENTITY_ROTATION);
    let tile2 = bfmap::get_neighbor(map, tile1, rot as u32);
    let hab2 = valid_habitat_at_tile(tile2);
    if hab2 == hab1 || rot == -1 || tile2 == 0 {
        return 0;
    }
    let opp = (rot as u32).wrapping_sub(4) & 7;
    let other_fence: u32 = get_from_memory(tile2 + 0x14 + (opp / 2) * 4);
    if other_fence == 0 || !is_cast_class(get_from_memory::<u32>(other_fence + ENTITY_TYPE), TANKWALL_TAG_RVA) {
        return 0;
    }
    select_tank_merge_fence(mode, other_fence);
    other_fence
}

/// `ZTBulldozerMode::canDelete` (`0x00508f36`): checks that `entity` is inside the zoo (unless dev mode) and,
/// if it is a tank-merge fence, that both adjacent habitats agree on whether they are filled tanks (`+0x4 != 0`).
pub(crate) fn can_delete(mode: u32, entity: u32) -> bool {
    if entity == 0 {
        return false;
    }
    if !is_dev_mode() {
        let tile = unsafe { geometry::get_tile(entity) };
        if !bftile::is_in_zoo(tile, true) {
            return false;
        }
    }
    if is_cast_class(get_from_memory::<u32>(entity + ENTITY_TYPE), FENCE_TAG_RVA) {
        let other_fence = check_tank_merge(mode, entity);
        if other_fence != 0 {
            let hab1 = valid_habitat_at_tile(unsafe { geometry::get_tile(entity) });
            let hab2 = valid_habitat_at_tile(unsafe { geometry::get_tile(other_fence) });
            if hab1 != 0 && hab2 != 0 {
                let filled2 = is_tank_habitat(hab2) && get_from_memory::<u32>(hab2 + 0x4) != 0;
                let filled1 = is_tank_habitat(hab1) && get_from_memory::<u32>(hab1 + 0x4) != 0;
                if filled1 != filled2 {
                    return false;
                }
            }
        }
    }
    true
}

/// `ZTBulldozerMode::setHighlightedEntity` (`0x00509144`): clears any tank-merge highlight, refreshes tank merge
/// for `entity`, and forwards to `ZTMapView::setHighlightedEntity`.
pub(crate) fn set_highlighted_entity(mode: u32, entity: u32) {
    select_tank_merge_fence(mode, 0);
    check_tank_merge(mode, entity);
    let map_view = bfuimgr::map_view();
    unsafe { MAPVIEW_SET_HIGHLIGHTED_ENTITY.original()(map_view as *const u32, entity as *const u32) };
}

/// `ZTMapView::removeHighlightedEntity` (`0x00509176`): clears `+0x434` and removes the entity via
/// `removeSelectedEntity` (if it was also selected) or `removeEntity`.
pub(crate) fn remove_highlighted_entity(map_view: u32, delete_now: i8) {
    let highlighted: u32 = get_from_memory(map_view + MAPVIEW_HIGHLIGHTED);
    let selected: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
    save_to_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED, 0);
    if highlighted == selected {
        selection::remove_selected_entity(map_view, delete_now);
    } else {
        removal::remove_entity(map_view, highlighted, delete_now);
    }
}

/// `ZTBulldozerMode::checkMouseOverEntity` (`0x00508fce`): validates the hovered entity, computes its refund
/// cost (or tank-merge total), updates `setCurrentCost`, highlight, and help text.
pub(crate) fn check_mouse_over_entity(mode: u32, param_entity: u32) {
    let map_view = bfuimgr::map_view();
    let mouse_over: u32 = get_from_memory(map_view + MAPVIEW_MOUSE_OVER);
    if get_from_memory::<u8>(mode + BD_IS_MULTI_SELECTING) != 0 {
        return;
    }
    if !can_delete(mode, mouse_over) {
        select_tank_merge_fence(mode, 0);
        save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 0);
        unsafe { SET_CURRENT_COST.original()(map_view as *const u32, 0.0) };
        let get_system_metrics: unsafe extern "system" fn(i32) -> i32 = unsafe { game_import(GET_SYSTEM_METRICS_IAT_RVA) };
        let get_async_key_state: unsafe extern "system" fn(i32) -> i16 = unsafe { game_import(GET_ASYNC_KEY_STATE_IAT_RVA) };
        let vk = if unsafe { get_system_metrics(0x17) } != 0 { 2 } else { 1 };
        let state = unsafe { get_async_key_state(vk) } as u16;
        if (state & 0x8000) == 0 {
            unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), 0, true) };
        }
        return;
    }
    let set_hl: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(mode, 0x40) };
    if mouse_over == get_from_memory::<u32>(map_view + MAPVIEW_PREV_MOUSE_OVER) {
        unsafe { set_hl(mode, param_entity) };
        return;
    }
    let etype: u32 = get_from_memory(mouse_over + ENTITY_TYPE);
    let scenery_type = if etype != 0 && is_cast_class(etype, SCENERY_TAG_RVA) { etype } else { 0 };
    let path_type = if etype != 0 && is_cast_class(etype, PATH_TAG_RVA) { etype } else { 0 };

    let mut can_bulldoze = false;
    let mut cost: f32 = 0.0;
    if scenery_type != 0 {
        if get_from_memory::<u8>(scenery_type + SCENERY_TYPE_DELETABLE) != 0 {
            let target = if mouse_over != 0 && is_cast_class(get_from_memory::<u32>(mouse_over + ENTITY_TYPE), SCENERY_TAG_RVA) {
                mouse_over
            } else {
                0
            };
            cost = get_sell_price(target);
            can_bulldoze = true;
        }
    } else if path_type != 0 {
        let target = if mouse_over != 0 && is_cast_class(get_from_memory::<u32>(mouse_over + ENTITY_TYPE), PATH_TAG_RVA) {
            mouse_over
        } else {
            0
        };
        cost = get_sell_price(target);
        can_bulldoze = true;
    }

    if check_tank_merge(mode, mouse_over) != 0 {
        cost = 0.0;
        let head: u32 = get_from_memory(mode + BD_TANK_MERGE_SET);
        for node in walk_nodes(head) {
            let fence: u32 = get_from_memory(node + 0x10);
            cost += get_sell_price(fence);
        }
    }
    unsafe { SET_CURRENT_COST.original()(map_view as *const u32, cost) };
    if !can_bulldoze && !is_dev_mode() {
        unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), 0, true) };
        save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 0);
        return;
    }
    unsafe { set_hl(mode, mouse_over) };
    unsafe { DISPLAY_HELP_1.original()(bfuimgr_ptr(), (mouse_over + ENTITY_HELP_STR) as *const i32) };
    save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 1);
}

/// `ZTBulldozerMode::handleMouseMove` (`0x00509071`): updates drag-selection state and multi-selection
/// highlights while the left mouse button is held down.
pub(crate) fn handle_mouse_move(mode: u32, flags: u32, x: i32, y: i32) -> u32 {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };

    if (flags & 1) != 0 && get_from_memory::<u8>(mode + BD_MOUSE_DOWN) != 0 {
        let scroll_x: i32 = get_from_memory(map + MAP_SCROLL_X);
        let scroll_y: i32 = get_from_memory(map + MAP_SCROLL_Y);
        let world = bfmap::virtual_to_world(map, [scroll_x + (x - screen_pos[0]), scroll_y + (y - screen_pos[1]), 0]);
        let mut changed = false;
        if world[0] / 64 == get_from_memory::<i32>(mode + BD_START_TILE_X)
            && world[1] / 64 == get_from_memory::<i32>(mode + BD_START_TILE_Y)
            && (x - get_from_memory::<i32>(mode + BD_START_MOUSE_X)).abs() < 17
            && (y - get_from_memory::<i32>(mode + BD_START_MOUSE_Y)).abs() < 17
        {
            if get_from_memory::<u8>(mode + BD_IS_MULTI_SELECTING) == 1 {
                save_to_memory::<u8>(mode + BD_IS_MULTI_SELECTING, 0);
                changed = true;
                save_to_memory::<u32>(map_view + MAPVIEW_MOUSE_OVER, 0);
            }
        } else if get_from_memory::<u8>(mode + BD_IS_MULTI_SELECTING) == 0 && get_from_memory::<u8>(mode + BD_DRAG_CANCELLED) == 0 {
            changed = true;
            unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), 0, true) };
            let set_hl: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(mode, 0x40) };
            unsafe { set_hl(mode, 0) };
            save_to_memory::<u8>(mode + BD_IS_MULTI_SELECTING, 1);
        }

        let world2 = bfmap::virtual_to_world(map, [scroll_x + (x - screen_pos[0]), scroll_y + (y - screen_pos[1]), 0]);
        let mut wz = world2[2];
        if wz < 0 {
            wz -= 15;
        }
        let tz = wz / 16;
        let tx = world2[0] / 64;
        let ty = world2[1] / 64;
        if changed
            || tx != get_from_memory::<i32>(mode + BD_END_TILE_X)
            || ty != get_from_memory::<i32>(mode + BD_END_TILE_Y)
            || tz != get_from_memory::<i32>(mode + BD_END_TILE_Z)
        {
            let multi = get_from_memory::<u8>(mode + BD_IS_MULTI_SELECTING);
            highlight_map_inline(map_view, multi);
            highlight_multi_selection(mode, 0);
            save_to_memory::<i32>(mode + BD_END_TILE_X, tx);
            save_to_memory::<i32>(mode + BD_END_TILE_Y, ty);
            save_to_memory::<i32>(mode + BD_END_TILE_Z, tz);
            if get_from_memory::<u8>(mode + BD_IS_MULTI_SELECTING) != 0 {
                highlight_multi_selection(mode, 1);
            }
        }
    }
    0
}

/// `ZTBulldozerMode::highlightMultiSelection` (`0x00509605`): sets/clears the selection bit (`0x80`) on every
/// tile in the drag rectangle and updates entity highlights/cost via `removeMultipleEntities(mode, 1, enable)`.
pub(crate) fn highlight_multi_selection(mode: u32, enable: u32) {
    let map_view = bfuimgr::map_view();
    let sx: i32 = get_from_memory(mode + BD_START_TILE_X);
    let ex: i32 = get_from_memory(mode + BD_END_TILE_X);
    let sy: i32 = get_from_memory(mode + BD_START_TILE_Y);
    let ey: i32 = get_from_memory(mode + BD_END_TILE_Y);
    let (x0, x1) = if ex < sx { (ex, sx) } else { (sx, ex) };
    let (y0, y1) = if ey < sy { (ey, sy) } else { (sy, ey) };
    let bit = (enable as u8) << 7;
    for x in x0..=x1 {
        for y in y0..=y1 {
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            let tile = map_tile_ptr(map, x, y);
            if tile != 0 {
                let flags: u8 = get_from_memory(tile + TILE_TERRAIN_FLAGS);
                save_to_memory::<u8>(tile + TILE_TERRAIN_FLAGS, (flags & 0x7f) | bit);
            }
        }
    }
    remove_multiple_entities(mode, 1, enable);
}

/// `ZTBulldozerMode::removeMultipleEntities` (`0x005092f4`): collects paths, scenery (respecting rubble groups,
/// world bulldoze filters for structures and foliage), and fences/tank-merge groups across the drag rectangle,
/// then either highlights and totals their refund cost (`highlight_only != 0`) or removes them.
pub(crate) fn remove_multiple_entities(mode: u32, highlight_only: i8, highlight_flag: u32) {
    let map_view = bfuimgr::map_view();
    let sx: i32 = get_from_memory(mode + BD_START_TILE_X);
    let ex: i32 = get_from_memory(mode + BD_END_TILE_X);
    let sy: i32 = get_from_memory(mode + BD_START_TILE_Y);
    let ey: i32 = get_from_memory(mode + BD_END_TILE_Y);
    let (x0, x1) = if ex < sx { (ex, sx) } else { (sx, ex) };
    let (y0, y1) = if ey < sy { (ey, sy) } else { (sy, ey) };

    let mut total_cost: f32 = 0.0;
    let mut entities: Vec<u32> = Vec::new();
    let mut rubbles: Vec<u32> = Vec::new();

    for x in x0..=x1 {
        for y in y0..=y1 {
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            let tile = map_tile_ptr(map, x, y);
            if tile == 0 {
                continue;
            }
            if !bftile::is_in_zoo(tile, true) && !is_dev_mode() {
                continue;
            }

            // 1. Paths in the tile's occupant list.
            let sentinel: u32 = get_from_memory(tile);
            if sentinel != 0 {
                let mut node: u32 = get_from_memory(sentinel);
                while node != sentinel {
                    let ent: u32 = get_from_memory(node + 8);
                    if ent != 0 && is_cast_class(get_from_memory::<u32>(ent + ENTITY_TYPE), PATH_TAG_RVA) {
                        push_unique(&mut entities, ent);
                    }
                    node = get_from_memory(node);
                }
            }

            // 2. Scenery in the tile's 4 quadrant slots (+0x04..+0x14).
            let world_flags: u8 = get_from_memory((globals().ztworldmgr() as *const _ as u32) + WORLD_MGR_BULLDOZE_FLAGS);
            for slot in 0..4u32 {
                let ent: u32 = get_from_memory(tile + 0x04 + slot * 4);
                if ent == 0 {
                    continue;
                }
                let etype: u32 = get_from_memory(ent + ENTITY_TYPE);
                if !is_cast_class(etype, SCENERY_TAG_RVA) {
                    continue;
                }
                let mut skip = false;
                if is_cast_class(etype, RUBBLE_TAG_RVA) {
                    let ent_id: i32 = get_from_memory(ent + ENTITY_ID);
                    if rubbles.is_empty() {
                        rubbles.push(ent);
                    } else if rubbles.iter().any(|&r| is_in_rubble_group(r, ent_id)) {
                        skip = true;
                        if highlight_only == 0 {
                            set_draw_highlighted(ent, 0, 0);
                        } else {
                            set_draw_highlighted(ent, highlight_flag, map_view + MAPVIEW_HIGHLIGHT_COLOR);
                        }
                    } else {
                        rubbles.push(ent);
                    }
                }
                if is_cast_class(etype, BUILDING_TAG_RVA) && ((world_flags >> 1) & 1) == 0 && lists_structures(etype) {
                    skip = true;
                }
                if is_cast_class(etype, SCENERY_TAG_RVA) && get_from_memory::<u8>(etype + SCENERY_TYPE_FOLIAGE_FLAG) != 0 && (world_flags & 1) == 0 {
                    continue;
                }
                if !skip {
                    push_unique(&mut entities, ent);
                }
            }

            // 3. Fences on the tile's 4 edges (+0x14..+0x24).
            for slot in 0..4u32 {
                let fence: u32 = get_from_memory(tile + 0x14 + slot * 4);
                if fence != 0 && can_delete(mode, fence) {
                    collect_fence_with_tank_merge(mode, fence, &mut entities);
                }
            }
        }
    }

    select_tank_merge_fence(mode, 0);
    for ent in entities {
        let (ok, is_path, is_scenery) = entity_is_bulldoze_deletable(ent);
        if !ok {
            continue;
        }
        if highlight_only == 0 {
            set_draw_highlighted(ent, 0, 0);
            if ent == get_from_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED) {
                remove_highlighted_entity(map_view, 0);
            } else if ent == get_from_memory::<u32>(map_view + MAPVIEW_SELECTED) {
                selection::remove_selected_entity(map_view, 0);
            } else {
                removal::remove_entity(map_view, ent, 0);
            }
        } else {
            set_draw_highlighted(ent, highlight_flag, map_view + MAPVIEW_HIGHLIGHT_COLOR);
            if is_scenery || is_path {
                total_cost += get_sell_price(ent);
            }
        }
    }
    if (highlight_flag as u8) != 0 {
        unsafe { SET_CURRENT_COST.original()(map_view as *const u32, total_cost) };
        if total_cost != 0.0 {
            save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 1);
        }
    }
}

/// `ZTBulldozerMode::removeLeftoverFences` (`0x0050bd6d`): second pass after `removeMultipleEntities` to clear
/// any remaining deletable fences (and their tank-merge partners) in the drag rectangle.
pub(crate) fn remove_leftover_fences(mode: u32) {
    let map_view = bfuimgr::map_view();
    let sx: i32 = get_from_memory(mode + BD_START_TILE_X);
    let ex: i32 = get_from_memory(mode + BD_END_TILE_X);
    let sy: i32 = get_from_memory(mode + BD_START_TILE_Y);
    let ey: i32 = get_from_memory(mode + BD_END_TILE_Y);
    let (x0, x1) = if ex < sx { (ex, sx) } else { (sx, ex) };
    let (y0, y1) = if ey < sy { (ey, sy) } else { (sy, ey) };

    let mut entities: Vec<u32> = Vec::new();
    for x in x0..=x1 {
        for y in y0..=y1 {
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            let tile = map_tile_ptr(map, x, y);
            if tile == 0 {
                continue;
            }
            if !bftile::is_in_zoo(tile, true) && !is_dev_mode() {
                continue;
            }
            for slot in 0..4u32 {
                let fence: u32 = get_from_memory(tile + 0x14 + slot * 4);
                if fence != 0 && can_delete(mode, fence) {
                    collect_fence_with_tank_merge(mode, fence, &mut entities);
                }
            }
        }
    }

    select_tank_merge_fence(mode, 0);
    for ent in entities {
        let (ok, _, _) = entity_is_bulldoze_deletable(ent);
        if !ok {
            continue;
        }
        set_draw_highlighted(ent, 0, 0);
        if ent == get_from_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED) {
            remove_highlighted_entity(map_view, 0);
        } else if ent == get_from_memory::<u32>(map_view + MAPVIEW_SELECTED) {
            selection::remove_selected_entity(map_view, 0);
        } else {
            removal::remove_entity(map_view, ent, 0);
        }
    }
}

/// `ZTMapView::setBulldozer` (`0x005096e8`): exits bulldozer mode when `enable == 0`, or activates it (when
/// terraform mode is not active) and clears the active scrolling-region selection.
pub(crate) fn set_bulldozer(map_view: u32, enable: i8) {
    let bd: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
    if enable == 0 {
        let exit_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(bd, 0x04) };
        unsafe { exit_fn(bd) };
    } else {
        let tf: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
        let tf_active_fn: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(tf, 0x08) };
        if !low_byte_bool(unsafe { tf_active_fn(tf) }) {
            let activate_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(bd, 0x00) };
            unsafe { activate_fn(bd) };
            let list_box: u32 = get_from_memory(map_view + MAPVIEW_SCROLLING_REGION);
            if list_box != 0 {
                unsafe { CLEAR_SELECTION.original()(list_box as *const u32) };
            }
        }
    }
}

/// `ZTBulldozerMode::activate` (`0x00509735`): activates bulldozer mode, cancels any entity move, clears map
/// highlight, sets the bulldozer cursor (7), and resets drag flags.
pub(crate) fn activate(mode: u32) {
    if get_from_memory::<u8>(mode + BD_ACTIVE) == 0 {
        save_to_memory::<u8>(mode + BD_ACTIVE, 1);
        let map_view = bfuimgr::map_view();
        selection::cancel_entity_move(map_view, 1);
        highlight_map_inline(map_view, 0);
        unsafe { USE_CURSOR.original()(map_view as *const u32, 7) };
        save_to_memory::<u8>(map_view + MAPVIEW_ALLOW_CURSOR_CHANGE, 1);
        save_to_memory::<u8>(mode + BD_IS_MULTI_SELECTING, 0);
        save_to_memory::<u8>(mode + BD_DRAG_CANCELLED, 0);
        save_to_memory::<u8>(mode + BD_MOUSE_DOWN, 0);
    }
}

/// `ZTBulldozerMode::exit_override` (`0x005097db`): clears multi-selection and highlighted entity, restores
/// cursor (including terraform-mode cursor/cost if terraform is active), and resets bulldozer flags.
pub(crate) fn exit_override(mode: u32) {
    if get_from_memory::<u8>(mode + BD_ACTIVE) == 0 {
        return;
    }
    let map_view = bfuimgr::map_view();
    save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 0);
    highlight_multi_selection(mode, 0);
    highlight_map_inline(map_view, 0);
    if get_from_memory::<u32>(map_view + MAPVIEW_HIGHLIGHTED) != 0 {
        let set_hl: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(mode, 0x40) };
        unsafe { set_hl(mode, 0) };
        unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), 0, true) };
    }
    let tf: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
    let tf_active_fn: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(tf, 0x08) };
    if !low_byte_bool(unsafe { tf_active_fn(tf) }) {
        unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
    } else {
        unsafe { HIGHLIGHT_MAP.original()(map_view as *const u32, 1) };
        if get_from_memory::<u8>(tf + TF_IS_PAINTING) != 0 {
            unsafe { USE_CURSOR.original()(map_view as *const u32, 6) };
            let terrain_idx: u32 = get_from_memory(tf + TF_TERRAIN_INDEX);
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            let cost = terrain_paint_cost(map, terrain_idx);
            unsafe { SET_CURRENT_COST.original()(map_view as *const u32, -cost) };
            save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 1);
            save_to_memory::<u8>(mode + BD_IS_MULTI_SELECTING, 0);
            save_to_memory::<u8>(mode + BD_DRAG_CANCELLED, 0);
            save_to_memory::<u8>(mode + BD_ACTIVE, 0);
            return;
        }
        unsafe { USE_CURSOR.original()(map_view as *const u32, 3) };
    }
    save_to_memory::<u8>(mode + BD_IS_MULTI_SELECTING, 0);
    save_to_memory::<u8>(mode + BD_DRAG_CANCELLED, 0);
    save_to_memory::<u8>(mode + BD_ACTIVE, 0);
}

/// `ZTBulldozerMode::handleLeftButtonDown` (`0x00509a31`): records drag start tile and screen coordinates,
/// saves the current map selection size, and collapses the map selection to 1x1 at the clicked tile.
pub(crate) fn handle_left_button_down(mode: u32, _flags: u32, x: i32, y: i32) -> u32 {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };
    save_to_memory::<u8>(mode + BD_MOUSE_DOWN, 1);

    let scroll_x: i32 = get_from_memory(map + MAP_SCROLL_X);
    let scroll_y: i32 = get_from_memory(map + MAP_SCROLL_Y);
    let world = bfmap::virtual_to_world(map, [scroll_x + (x - screen_pos[0]), scroll_y + (y - screen_pos[1]), 0]);
    let mut wz = world[2];
    if wz < 0 {
        wz -= 15;
    }
    let tx = world[0] / 64;
    let ty = world[1] / 64;
    let tz = wz / 16;
    save_to_memory::<i32>(mode + BD_START_TILE_X, tx);
    save_to_memory::<i32>(mode + BD_START_TILE_Y, ty);
    save_to_memory::<i32>(mode + BD_START_TILE_Z, tz);
    save_to_memory::<i32>(mode + BD_END_TILE_X, tx);
    save_to_memory::<i32>(mode + BD_END_TILE_Y, ty);
    save_to_memory::<i32>(mode + BD_END_TILE_Z, tz);
    save_to_memory::<i32>(mode + BD_START_MOUSE_X, x);
    save_to_memory::<i32>(mode + BD_START_MOUSE_Y, y);

    let sel_size = (get_from_memory::<i32>(map + MAP_SEL_RIGHT) - get_from_memory::<i32>(map + MAP_SEL_LEFT)) as u32;
    save_to_memory::<u32>(map_view + MAPVIEW_SAVED_SEL_SIZE, sel_size);
    set_selection(map, tx, ty, 1);
    0
}

/// `ZTBulldozerMode::handleLeftButtonUp` (`0x0050989a`): performs single-entity or multi-selection removal,
/// clears drag/highlight state, restores the saved map selection size, and triggers undo if cancelled mid-delete.
pub(crate) fn handle_left_button_up(mode: u32) -> u32 {
    let map_view = bfuimgr::map_view();
    unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), 0, true) };
    select_tank_merge_fence(mode, 0);
    save_to_memory::<u8>(map_view + MAPVIEW_CANCEL_AND_UNDO, 0);

    if get_from_memory::<u8>(mode + BD_IS_MULTI_SELECTING) == 0 {
        if get_from_memory::<u8>(mode + BD_DRAG_CANCELLED) == 0 {
            let highlighted: u32 = get_from_memory(map_view + MAPVIEW_HIGHLIGHTED);
            if highlighted == 0 {
                let mouse_over: u32 = get_from_memory(map_view + MAPVIEW_MOUSE_OVER);
                if mouse_over != 0
                    && is_cast_class(get_from_memory::<u32>(mouse_over + ENTITY_TYPE), TANKWALL_TAG_RVA)
                    && !can_delete(mode, mouse_over)
                {
                    unsafe {
                        DISPLAY_MESSAGE_0.hooked()(bfuimgr_ptr(), 0x294b, 5, std::ptr::null(), std::ptr::null(), true, false);
                    }
                }
            } else {
                let (ok, _, _) = entity_is_bulldoze_deletable(highlighted);
                if ok {
                    let merge_fence = check_tank_merge(mode, highlighted);
                    if merge_fence != 0
                        && is_cast_class(get_from_memory::<u32>(merge_fence + ENTITY_TYPE), TANKWALL_TAG_RVA)
                        && get_from_memory::<u8>(merge_fence + TANKWALL_FLAG_0X464) == 0
                    {
                        removal::remove_entity(map_view, merge_fence, 0);
                        remove_highlighted_entity(map_view, 0);
                    } else {
                        remove_highlighted_entity(map_view, 0);
                        if merge_fence != 0 {
                            removal::remove_entity(map_view, merge_fence, 0);
                        }
                    }
                }
            }
        } else {
            save_to_memory::<u8>(mode + BD_DRAG_CANCELLED, 0);
        }
    } else {
        save_to_memory::<u8>(mode + BD_IS_REMOVING_MULTI, 1);
        remove_multiple_entities(mode, 0, 1);
        remove_leftover_fences(mode);
        save_to_memory::<u8>(mode + BD_IS_REMOVING_MULTI, 0);
    }

    highlight_multi_selection(mode, 0);
    highlight_map_inline(map_view, 0);
    save_to_memory::<u8>(mode + BD_IS_MULTI_SELECTING, 0);
    set_selection(
        get_from_memory::<u32>(map_view + MAPVIEW_MAP),
        get_from_memory::<i32>(mode + BD_START_TILE_X),
        get_from_memory::<i32>(mode + BD_START_TILE_Y),
        get_from_memory::<i32>(map_view + MAPVIEW_SAVED_SEL_SIZE),
    );
    if get_from_memory::<u8>(map_view + MAPVIEW_CANCEL_AND_UNDO) != 0 {
        unsafe { UNDO_LAST_ACTION_0.hooked()(map_view as *const u32) };
    }
    save_to_memory::<u8>(mode + BD_MOUSE_DOWN, 0);
    0
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SELECT_TANK_MERGE_FENCE)]
    unsafe extern "thiscall" fn select_tank_merge_fence_detour(this: *const u32, fence: *const i32) {
        select_tank_merge_fence(this as u32, fence as u32);
    }

    #[detour(CAN_DELETE)]
    unsafe extern "thiscall" fn can_delete_detour(this: *const u32, entity: i32) -> u32 {
        u32::from(can_delete(this as u32, entity as u32))
    }

    #[detour(CHECK_MOUSE_OVER_ENTITY)]
    unsafe extern "thiscall" fn check_mouse_over_entity_detour(this: *const u32, entity: *const u32) {
        check_mouse_over_entity(this as u32, entity as u32);
    }

    #[detour(HANDLE_MOUSE_MOVE)]
    unsafe extern "thiscall" fn handle_mouse_move_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_mouse_move(this as u32, flags, x, y)
    }

    #[detour(CHECK_TANK_MERGE)]
    unsafe extern "thiscall" fn check_tank_merge_detour(this: *const u32, entity: i32) -> *const i32 {
        check_tank_merge(this as u32, entity as u32) as *const i32
    }

    #[detour(BD_SET_HIGHLIGHTED_ENTITY)]
    unsafe extern "thiscall" fn set_highlighted_entity_detour(this: *const u32, entity: *const u32) {
        set_highlighted_entity(this as u32, entity as u32);
    }

    #[detour(REMOVE_HIGHLIGHTED_ENTITY)]
    unsafe extern "thiscall" fn remove_highlighted_entity_detour(this: *const u32, delete_now: i8) {
        remove_highlighted_entity(this as u32, delete_now);
    }

    #[detour(REMOVE_MULTIPLE_ENTITIES)]
    unsafe extern "thiscall" fn remove_multiple_entities_detour(this: *const u32, highlight_only: i8, highlight_flag: u32) {
        remove_multiple_entities(this as u32, highlight_only, highlight_flag);
    }

    #[detour(HIGHLIGHT_MULTI_SELECTION)]
    unsafe extern "thiscall" fn highlight_multi_selection_detour(this: *const u32, enable: u32) {
        highlight_multi_selection(this as u32, enable);
    }

    #[detour(SET_BULLDOZER)]
    unsafe extern "thiscall" fn set_bulldozer_detour(this: *const u32, enable: i8) {
        set_bulldozer(this as u32, enable);
    }

    #[detour(ACTIVATE)]
    unsafe extern "thiscall" fn activate_detour(this: *const u32) {
        activate(this as u32);
    }

    #[detour(EXIT_OVERRIDE)]
    unsafe extern "fastcall" fn exit_override_detour(this: *const i32) {
        exit_override(this as u32);
    }

    #[detour(HANDLE_LEFT_BUTTON_UP)]
    unsafe extern "fastcall" fn handle_left_button_up_detour(this: u32, _edx: u32, _flags: i32, _x: i32, _y: u32) -> u32 {
        handle_left_button_up(this)
    }

    #[detour(HANDLE_LEFT_BUTTON_DOWN)]
    unsafe extern "thiscall" fn handle_left_button_down_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_left_button_down(this as u32, flags, x, y)
    }

    #[detour(REMOVE_LEFTOVER_FENCES)]
    unsafe extern "fastcall" fn remove_leftover_fences_detour(this: i32) {
        remove_leftover_fences(this as u32);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview bulldozer_mode detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
