//! Stage 7: Terraforming — `ZTEcon::canAfford`, `ZTMapView::commitTerraform`/`cancelTerraform`, and
//! `ZTTerraformMode` (17 detoured functions; `ZTTerraformMode::isTerraforming` at `0x00404fd2` is 4 bytes,
//! under `retour`'s 5-byte minimum, so it is provided as a Rust helper and left un-detoured).

use openzt_detour::{
    generated::{
        bfuimgr::GET_ELEMENT_1,
        uielement::GET_SCREEN_POS,
        ztmapview::{CANCEL_TERRAFORM as MAPVIEW_CANCEL_TERRAFORM, COMMIT_TERRAFORM as MAPVIEW_COMMIT_TERRAFORM, SET_CURRENT_COST, SET_MAP_SELECTION_SIZE, USE_CURSOR},
        ztterraformmode::{
            ACTIVATE, CANCEL_TERRAFORM, COMMIT_TERRAFORM, DO_TERRAFORM, DO_TERRAIN_PAINT, EXIT_OVERRIDE, HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP,
            HANDLE_MOUSE_MOVE, HIGHLIGHT, HILITE_HABITATS, UNHIGHLIGHT, UNHILITE_HABITATS,
        },
        ztui_terraform::{SET_MONEY_TEXT, SET_UNIT_COST},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfmap::{
        self,
        elevation::{adjust_cell, copy_full_to_single_tile_terrain, get_changed_elevations, restore_terrain},
        painting::{paint_cell, terrain_paint_cost},
        sizing::{set_selection, validate_tiles},
    },
    bfuimgr,
    globals::{get_module_base, globals},
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_list,
    vanilla_rbtree::{rb_set_insert, rb_tree_clear, walk_nodes, SET_NODE_SIZE},
    zoostatus::ZooStatus,
    zthabitatmgr::ZTHabitat,
    ztmapview::{empty_pool_string, map_tile_ptr, selection, undo_buffer},
};

// Missing from `generated.rs` — surfaced for generator regeneration.
pub(crate) use openzt_detour::generated::ztecon::CAN_AFFORD as ZTECON_CAN_AFFORD;
pub(crate) use openzt_detour::generated::ztterraformmode::SET_TERRAFORM_BRUSH_SIZE;
use openzt_detour::generated::bfuimgr::PLAY_SOUND;
use openzt_detour::generated::ztmapview::SET_MAP_GRID;
use openzt_detour::generated::ztui_main::SET_BULLDOZER_ENABLED;

// `ZTMapView` field offsets.
const MAPVIEW_FLAGS: u32 = 0x7c;
const MAPVIEW_FORE_COLOR: u32 = 0x345;
const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_BULLDOZER_MODE: u32 = 0x3f4;
const MAPVIEW_TERRAFORM_MODE: u32 = 0x3f8;
const MAPVIEW_SHOW_GRID: u32 = 0x44c;
const MAPVIEW_SHOW_SELECTION: u32 = 0x454;
const MAPVIEW_PAINT_PREVIEW: u32 = 0x45a;
const MAPVIEW_CURRENT_COST: u32 = 0x45c;

// `BFMap` field offsets.
const MAP_ZOOM: u32 = 0x0c;
const MAP_SCROLL_X: u32 = 0x14;
const MAP_SCROLL_Y: u32 = 0x18;
const MAP_SEL_LEFT: u32 = 0x1c;
const MAP_SEL_TOP: u32 = 0x20;
const MAP_SEL_RIGHT: u32 = 0x24;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_DRAW_SELECTION: u32 = 0x34;
const MAP_TILES: u32 = 0x38;
const MAP_CHANGED_ELEVATIONS: u32 = 0x48;
const MAP_TERRAFORM_COST: u32 = 0x58;
const TILE_SIZE: u32 = 0x8c;
const TILE_ELEVATION: u32 = 0x3c;

// `ZTTerraformMode` field offsets.
const TF_ACTIVE: u32 = 0x04;
const TF_IS_TERRAFORMING: u32 = 0x08;
const TF_IS_SMOOTH: u32 = 0x09;
const TF_IS_FLATTEN: u32 = 0x0a;
const TF_TARGET_LEVEL: u32 = 0x0c;
const TF_BRUSH_SIZE: u32 = 0x10;
const TF_IS_PAINTING: u32 = 0x14;
const TF_TERRAIN_INDEX: u32 = 0x18;
const TF_TILE_X: u32 = 0x1c;
const TF_TILE_Y: u32 = 0x20;
const TF_TILE_Z: u32 = 0x24;
const TF_LAST_MOUSE_X: u32 = 0x34;
const TF_LAST_MOUSE_Y: u32 = 0x38;
const TF_HILITED_HABITATS: u32 = 0x3c;
const TF_HILITED_COUNT: u32 = 0x40;

// Global RVAs (`zoo.exe` base `0x0040_0000`).
const TERRAIN_MGR_RVA: u32 = 0x0023_8058;
const SELECTION_COLOR_RVA: u32 = 0x0023_9350;
const TERRAIN_DETAIL_IDLE_RVA: u32 = 0x0023_ea70;
const TERRAIN_DETAIL_START_RVA: u32 = 0x0023_ea74;
const TERRAIN_DETAIL_DRAG_RVA: u32 = 0x0023_ea78;
const TERRAIN_MGR_DETAIL_FIELD: u32 = 0x0c;

const BULLDOZER_BUTTON_ID: i32 = 0x404;

/// `setTerraforming` (`0x004f1e6e`): sets `*flag_addr` and `GLOBAL_ZTAdvTerrainMgr->mbr_0xc` from the
/// terrain detail table.
fn set_terraforming(flag_addr: u32, state: i32) {
    let base = get_module_base("zoo.exe") as u32;
    let terrain_mgr: u32 = get_from_memory(base + TERRAIN_MGR_RVA);
    let (flag, detail_rva) = match state {
        0 => (1u8, TERRAIN_DETAIL_START_RVA),
        1 => (1u8, TERRAIN_DETAIL_DRAG_RVA),
        _ => (0u8, TERRAIN_DETAIL_IDLE_RVA),
    };
    save_to_memory::<u8>(flag_addr, flag);
    let detail: u32 = get_from_memory(base + detail_rva);
    save_to_memory::<u32>(terrain_mgr + TERRAIN_MGR_DETAIL_FIELD, detail);
}

fn selection_center(map: u32) -> (i32, i32, i32) {
    let left: i32 = get_from_memory(map + MAP_SEL_LEFT);
    let top: i32 = get_from_memory(map + MAP_SEL_TOP);
    let size: i32 = get_from_memory::<i32>(map + MAP_SEL_RIGHT) - left;
    let mut half = size / 2;
    if size % 2 == 0 {
        half -= 1;
    }
    (left + half, top + half, size)
}

/// `ZTEcon::canAfford` (`0x004fb08c`): true unless `cost > 0.0` and `cost > cash`.
pub(crate) fn can_afford(econ: u32, cost: f32) -> bool {
    let cash: f32 = get_from_memory(econ);
    !(cost > 0.0 && cost > cash)
}

/// `ZTTerraformMode::isTerraforming` (`0x00404fd2`, 4 bytes — too short to detour): returns `mode+0x8 != 0`.
#[allow(dead_code)]
pub(crate) fn is_terraforming(mode: u32) -> bool {
    get_from_memory::<u8>(mode + TF_IS_TERRAFORMING) != 0
}

/// `ZTTerraformMode::setTerraformBrushSize` (`0x004497f7`).
pub(crate) fn set_terraform_brush_size(mode: u32, mut size: i32) {
    let map_view = bfuimgr::map_view();
    bfuimgr::deselect_element(BULLDOZER_BUTTON_ID);
    if size < 1 {
        size = 1;
    }
    let ok = unsafe { SET_MAP_SELECTION_SIZE.original()(map_view as *const u32, size as u32) };
    if low_byte_bool(ok as u32) {
        save_to_memory::<i32>(mode + TF_BRUSH_SIZE, size);
    }
}

/// `ZTTerraformMode::unhiliteHabitats` (`0x004d9d8f`): unhighlights every habitat in the set at `+0x3c` and clears it.
pub(crate) fn unhilite_habitats(mode: u32) {
    let tree = mode + TF_HILITED_HABITATS;
    let head: u32 = get_from_memory(tree);
    for node in walk_nodes(head) {
        let hab: u32 = get_from_memory(node + 0x10);
        if hab != 0 {
            unsafe { ref_from_memory::<ZTHabitat>(hab) }.unhighlight();
        }
    }
    if get_from_memory::<u32>(mode + TF_HILITED_COUNT) != 0 {
        rb_tree_clear(tree, SET_NODE_SIZE);
    }
}

/// `ZTTerraformMode::unhighlight` (`0x004d9db8`): dispatches to vtable slot `+0x58` (`unhiliteHabitats`).
pub(crate) fn unhighlight(mode: u32) {
    let f: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x58) };
    unsafe { f(mode) };
}

/// `ZTTerraformMode::highlight` (`0x004dc468`): dispatches to vtable slot `+0x54` (`hiliteHabitats`).
pub(crate) fn highlight(mode: u32) {
    let f: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x54) };
    unsafe { f(mode) };
}

/// `ZTTerraformMode::hiliteHabitats` (`0x004dc362`): unhighlights previous habitats, then in elevation mode
/// highlights every valid habitat overlapping the current map selection and records it in `+0x3c`.
pub(crate) fn hilite_habitats(mode: u32) {
    let unhilite: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x58) };
    unsafe { unhilite(mode) };
    if get_from_memory::<u8>(mode + TF_IS_PAINTING) != 0 {
        return;
    }
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let left: i32 = get_from_memory(map + MAP_SEL_LEFT);
    let top: i32 = get_from_memory(map + MAP_SEL_TOP);
    let size: i32 = get_from_memory::<i32>(map + MAP_SEL_RIGHT) - left;
    let hab_mgr = globals().zthabitatmgr();
    for x in left..(left + size) {
        for y in top..(top + size) {
            let hab = hab_mgr.get_habitat_ptr(x, y);
            if hab != 0 {
                let check: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hab, 0x20) };
                if low_byte_bool(unsafe { check(hab) }) {
                    unsafe { ref_from_memory::<ZTHabitat>(hab) }.highlight(true);
                    rb_set_insert(mode + TF_HILITED_HABITATS, hab);
                }
            }
        }
    }
}

/// `ZTMapView::commitTerraform` (`0x004da19c`): forwards to `ZTTerraformMode::commitTerraform` (vtable `+0x48`),
/// then updates show neighbors for every non-world habitat in the current map selection.
pub(crate) fn mapview_commit_terraform(map_view: u32, exit_mode: bool) {
    let tf_mode: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
    let commit: unsafe extern "thiscall" fn(u32, bool) = unsafe { virtual_method(tf_mode, 0x48) };
    unsafe { commit(tf_mode, exit_mode) };
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let left: i32 = get_from_memory(map + MAP_SEL_LEFT);
    let top: i32 = get_from_memory(map + MAP_SEL_TOP);
    let size: i32 = get_from_memory::<i32>(map + MAP_SEL_RIGHT) - left;
    let hab_mgr = globals().zthabitatmgr();
    for x in left..(left + size) {
        for y in top..(top + size) {
            let hab = hab_mgr.get_habitat_ptr(x, y);
            if hab != 0 && get_from_memory::<u8>(hab + 0x2c) == 0 {
                hab_mgr.update_show_neighbors(hab);
            }
        }
    }
}

/// `ZTTerraformMode::commitTerraform` (`0x004da252`): charges construction cost, notifies habitats of changed
/// elevations, snapshots terrain for undo, optionally exits terraform mode, and refreshes UI cost displays.
pub(crate) fn commit_terraform(mode: u32, exit_mode: bool) {
    let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(mode, 0x8) };
    if !low_byte_bool(unsafe { is_active(mode) }) {
        return;
    }
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let cost: f32 = get_from_memory(map + MAP_TERRAFORM_COST);
    if cost != 0.0 && !cost.is_nan() {
        let game_mgr = globals().ztgamemgr();
        let status_ptr = (game_mgr as *const _ as u32) + 0x10;
        unsafe { ref_from_memory::<ZooStatus>(status_ptr) }.spend_construction(cost);
        game_mgr.subtract_cash(cost);
        let mut list_head: u32 = 0;
        get_changed_elevations(&mut list_head as *mut u32 as u32, map + MAP_CHANGED_ELEVATIONS);
        let hab_mgr = globals().zthabitatmgr();
        for node in vanilla_list::nodes(list_head) {
            hab_mgr.terrain_tile_changed(vanilla_list::value(node));
        }
        copy_full_to_single_tile_terrain(map);
        bfmap::clear_tile_terrain(map, false);
        undo_buffer::clear_undo_actions(map_view, 1);
        let (b, e, c) = empty_pool_string();
        undo_buffer::add_undo_action(map_view, 3, 0, 0, 0, u32::MAX, cost.to_bits(), 0, 0, 0, 0, b, e, c);
        vanilla_list::clear(list_head);
        vanilla_list::free_node(list_head);
    }
    if exit_mode {
        let exit_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x4) };
        unsafe { exit_fn(mode) };
    }
    let current_cost = if get_from_memory::<u8>(mode + TF_IS_PAINTING) == 0 || exit_mode {
        0.0f32
    } else {
        -terrain_paint_cost(map, get_from_memory::<u32>(mode + TF_TERRAIN_INDEX))
    };
    unsafe { SET_CURRENT_COST.original()(map_view as *const u32, current_cost) };
    let unit_cost: f32 = get_from_memory(map_view + MAPVIEW_CURRENT_COST);
    unsafe { SET_UNIT_COST.original()(unit_cost) };
    let total_cost = bfmap::update_terrain_cost(map);
    unsafe { SET_MONEY_TEXT.original()(total_cost) };
}

/// `ZTTerraformMode::exit_override` (`0x004da3bd`).
pub(crate) fn exit_override(mode: u32) {
    if get_from_memory::<u8>(mode + TF_ACTIVE) == 0 {
        return;
    }
    let map_view = bfuimgr::map_view();
    save_to_memory::<u8>(map_view + MAPVIEW_SHOW_SELECTION, 0);
    if (get_from_memory::<u32>(map_view + MAPVIEW_FLAGS) >> 2) & 1 != 0 {
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        save_to_memory::<u8>(map + MAP_DRAW_SELECTION, 0);
    }
    unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
    if get_from_memory::<u8>(map_view + MAPVIEW_SHOW_GRID) == 0 {
        unsafe { SET_MAP_GRID.original()(0) };
    }
    save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 0);
    let base = get_module_base("zoo.exe") as u32;
    let color: [u8; 3] = get_from_memory(map_view + MAPVIEW_FORE_COLOR);
    save_to_memory::<[u8; 3]>(base + SELECTION_COLOR_RVA, color);
    let unhilite: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x10) };
    unsafe { unhilite(mode) };
    if get_from_memory::<u8>(mode + TF_IS_TERRAFORMING) != 0 {
        set_terraforming(mode + TF_IS_TERRAFORMING, 2);
    }
    unsafe { SET_BULLDOZER_ENABLED.original()(1) };
    save_to_memory::<u8>(mode + TF_ACTIVE, 0);
}

/// `ZTTerraformMode::activate` (`0x004da485`).
pub(crate) fn activate(mode: u32) {
    if get_from_memory::<u8>(mode + TF_ACTIVE) != 0 {
        return;
    }
    save_to_memory::<u8>(mode + TF_ACTIVE, 1);
    let map_view = bfuimgr::map_view();
    selection::cancel_entity_move(map_view, 1);
    save_to_memory::<u8>(map_view + MAPVIEW_SHOW_SELECTION, 1);
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    if (get_from_memory::<u32>(map_view + MAPVIEW_FLAGS) >> 2) & 1 != 0 {
        save_to_memory::<u8>(map + MAP_DRAW_SELECTION, 1);
    }
    bfmap::clear_tile_terrain(map, false);
    if get_from_memory::<u8>(mode + TF_IS_PAINTING) != 0 {
        unsafe { USE_CURSOR.original()(map_view as *const u32, 6) };
        save_to_memory::<u8>(map_view + MAPVIEW_PAINT_PREVIEW, 1);
    } else {
        unsafe { USE_CURSOR.original()(map_view as *const u32, 3) };
    }
    unsafe { SET_BULLDOZER_ENABLED.original()(0) };
}

/// `ZTTerraformMode::handleMouseMove` (`0x004dc202`).
pub(crate) fn handle_mouse_move(mode: u32, _flags: u32, x: i32, y: i32) -> u32 {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };

    if get_from_memory::<u8>(mode + TF_IS_TERRAFORMING) == 0 {
        let vx = get_from_memory::<i32>(map + MAP_SCROLL_X) + (x - screen_pos[0]);
        let vy = get_from_memory::<i32>(map + MAP_SCROLL_Y) + (y - screen_pos[1]);
        let world = bfmap::virtual_to_world(map, [vx, vy, 0]);
        let tile_x = world[0] / 64;
        let tile_y = world[1] / 64;
        let (center_x, center_y, size) = selection_center(map);
        if tile_x != center_x || tile_y != center_y {
            set_selection(map, tile_x, tile_y, size);
            if get_from_memory::<u8>(mode + TF_IS_PAINTING) == 0 {
                let hilite: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x54) };
                unsafe { hilite(mode) };
            }
            if get_from_memory::<u8>(mode + TF_IS_PAINTING) != 0 {
                let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
                let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(bulldozer, 0x8) };
                if !low_byte_bool(unsafe { is_active(bulldozer) }) {
                    let terrain_idx: u32 = get_from_memory(mode + TF_TERRAIN_INDEX);
                    bfmap::validate_selection(map, terrain_idx);
                    let paint_cost = terrain_paint_cost(map, terrain_idx);
                    unsafe { SET_CURRENT_COST.original()(map_view as *const u32, -paint_cost) };
                    let unit_cost: f32 = get_from_memory(map_view + MAPVIEW_CURRENT_COST);
                    unsafe { SET_UNIT_COST.original()(unit_cost) };
                }
            }
        }
    } else {
        let elem = unsafe { GET_ELEMENT_1.original()(bfuimgr::ui_mgr() as *const u32, x as u32, y as u32) };
        if elem as u32 == map_view {
            set_terraforming(mode + TF_IS_TERRAFORMING, 1);
            if get_from_memory::<u8>(mode + TF_IS_PAINTING) == 0 {
                let do_tf: unsafe extern "thiscall" fn(u32, i32, i32) = unsafe { virtual_method(mode, 0x50) };
                unsafe { do_tf(mode, x, y) };
                return 0;
            }
            let prev_x: i32 = get_from_memory(mode + TF_LAST_MOUSE_X);
            let prev_y: i32 = get_from_memory(mode + TF_LAST_MOUSE_Y);
            let step = if (x - prev_x).abs() > 16 || (y - prev_y).abs() > 16 {
                f32::from_bits(0x3dcc_cccd) // 0.1f32
            } else {
                1.0f32
            };
            let fx = x as f32;
            let fy = y as f32;
            let mut t = 0.0f32;
            loop {
                let cur_prev_y: i32 = get_from_memory(mode + TF_LAST_MOUSE_Y);
                let py = (fy - ((y - cur_prev_y) as f32) * t) as i32;
                let cur_prev_x: i32 = get_from_memory(mode + TF_LAST_MOUSE_X);
                let px = (fx - ((x - cur_prev_x) as f32) * t) as i32;
                let paint: unsafe extern "thiscall" fn(u32, i32, i32, bool) = unsafe { virtual_method(mode, 0x4c) };
                unsafe { paint(mode, px, py, false) };
                t += step;
                if t >= 1.0f32 {
                    break;
                }
            }
            save_to_memory::<i32>(mode + TF_LAST_MOUSE_Y, y);
            save_to_memory::<i32>(mode + TF_LAST_MOUSE_X, x);
        }
    }
    0
}

/// `ZTTerraformMode::handleLeftButtonUp` (`0x004dc588`).
pub(crate) fn handle_left_button_up(mode: u32, _flags: u32, _x: i32, _y: i32) -> u32 {
    let map_view = bfuimgr::map_view();
    if get_from_memory::<u8>(mode + TF_IS_TERRAFORMING) != 0 {
        set_terraforming(mode + TF_IS_TERRAFORMING, 2);
        if get_from_memory::<u8>(mode + TF_IS_PAINTING) == 0 {
            unsafe { USE_CURSOR.original()(map_view as *const u32, 3) };
        }
    }
    0
}

/// `ZTTerraformMode::handleLeftButtonDown` (`0x004dc5ba`).
pub(crate) fn handle_left_button_down(mode: u32, _flags: u32, x: i32, y: i32) -> u32 {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };
    let (center_x, center_y, size) = selection_center(map);
    bfmap::clear_tile_terrain(map, true);
    set_terraforming(mode + TF_IS_TERRAFORMING, 0);

    let vx = get_from_memory::<i32>(map + MAP_SCROLL_X) + (x - screen_pos[0]);
    let vy = get_from_memory::<i32>(map + MAP_SCROLL_Y) + (y - screen_pos[1]);
    let world = bfmap::virtual_to_world(map, [vx, vy, 0]);
    let tx = world[0] / 64;
    let ty = world[1] / 64;
    let tz = (if world[2] < 0 { world[2] - 15 } else { world[2] }) / 16;
    save_to_memory::<i32>(mode + TF_TILE_X, tx);
    save_to_memory::<i32>(mode + TF_TILE_Y, ty);
    save_to_memory::<i32>(mode + TF_TILE_Z, tz);
    save_to_memory::<i32>(mode + TF_LAST_MOUSE_Y, y);
    save_to_memory::<i32>(mode + TF_LAST_MOUSE_X, x);

    if tx != center_x || ty != center_y {
        set_selection(map, tx, ty, size);
    }
    if get_from_memory::<u8>(mode + TF_IS_PAINTING) != 0 {
        let paint: unsafe extern "thiscall" fn(u32, i32, i32, bool) = unsafe { virtual_method(mode, 0x4c) };
        unsafe { paint(mode, x, y, true) };
        return 0;
    }
    if get_from_memory::<u8>(mode + TF_IS_FLATTEN) == 0 {
        unsafe { USE_CURSOR.original()(map_view as *const u32, 4) };
        return 0;
    }
    let tile = map_tile_ptr(map, tx, ty);
    if tile != 0 {
        save_to_memory::<i32>(mode + TF_TARGET_LEVEL, get_from_memory::<i32>(tile + TILE_ELEVATION));
    }
    unsafe { USE_CURSOR.original()(map_view as *const u32, 5) };
    let do_tf: unsafe extern "thiscall" fn(u32, i32, i32) = unsafe { virtual_method(mode, 0x50) };
    unsafe { do_tf(mode, x, y) };
    0
}

/// `ZTTerraformMode::doTerraform` (`0x004819b4`).
pub(crate) fn do_terraform(mode: u32, x: i32, y: i32) {
    let map_view = bfuimgr::map_view();
    let mut target_level: i32 = get_from_memory(mode + TF_TARGET_LEVEL);
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let dx = (x - get_from_memory::<i32>(mode + TF_LAST_MOUSE_X)).abs();
    let dy = (y - get_from_memory::<i32>(mode + TF_LAST_MOUSE_Y)).abs();
    let is_flatten = get_from_memory::<u8>(mode + TF_IS_FLATTEN);
    let is_smooth = get_from_memory::<u8>(mode + TF_IS_SMOOTH);

    if (is_flatten == 1 && (dx > 15 || dy > 7)) || (is_smooth == 1 && dx > 15) {
        save_to_memory::<i32>(mode + TF_LAST_MOUSE_X, x);
        if is_flatten == 0 && dy > 32 {
            save_to_memory::<i32>(mode + TF_LAST_MOUSE_Y, y);
        }
        let mut screen_pos = [0i32; 2];
        unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };
        let vx = get_from_memory::<i32>(map + MAP_SCROLL_X) + (x - screen_pos[0]);
        let vy = get_from_memory::<i32>(map + MAP_SCROLL_Y) + (y - screen_pos[1]);
        let world = bfmap::virtual_to_world(map, [vx, vy, 0]);
        let tx = world[0] / 64;
        let ty = world[1] / 64;
        let tz = (if world[2] < 0 { world[2] - 15 } else { world[2] }) / 16;
        save_to_memory::<i32>(mode + TF_TILE_X, tx);
        save_to_memory::<i32>(mode + TF_TILE_Y, ty);
        save_to_memory::<i32>(mode + TF_TILE_Z, tz);
        let (center_x, center_y, size) = selection_center(map);
        if tx != center_x || ty != center_y {
            set_selection(map, tx, ty, size);
        }
    }

    let tx: i32 = get_from_memory(mode + TF_TILE_X);
    let ty: i32 = get_from_memory(mode + TF_TILE_Y);
    let tile = map_tile_ptr(map, tx, ty);
    if tile == 0 {
        return;
    }
    let cur_elev: i32 = get_from_memory(tile + TILE_ELEVATION);
    let mut steps: i32 = 1;
    let sound_id: i32;
    if get_from_memory::<u8>(mode + TF_IS_FLATTEN) == 0 {
        let zoom: i32 = get_from_memory(map + MAP_ZOOM);
        let px_per_step: i32 = if zoom == -2 {
            8
        } else if zoom == 2 {
            32
        } else {
            16
        };
        let last_y: i32 = get_from_memory(mode + TF_LAST_MOUSE_Y);
        if cur_elev < 12 && (last_y - y) >= px_per_step {
            let delta = last_y - y;
            steps = delta / px_per_step + i32::from(delta % px_per_step > px_per_step / 2);
            if cur_elev + steps > 12 {
                steps = 12 - cur_elev;
            }
            sound_id = 2;
            save_to_memory::<i32>(mode + TF_LAST_MOUSE_Y, y);
            target_level = 10000;
        } else {
            if cur_elev < -11 {
                return;
            }
            let delta = y - last_y;
            if delta < px_per_step {
                return;
            }
            steps = delta / px_per_step + i32::from(delta % px_per_step > px_per_step / 2);
            if cur_elev - steps < -12 {
                steps = cur_elev + 12;
            }
            sound_id = 3;
            save_to_memory::<i32>(mode + TF_LAST_MOUSE_Y, y);
            target_level = -10000;
        }
    } else {
        sound_id = 4;
    }

    let mut bx: i32 = get_from_memory(map + MAP_SEL_LEFT);
    let mut by: i32 = get_from_memory(map + MAP_SEL_TOP);
    let mut bsize: i32 = get_from_memory::<i32>(map + MAP_SEL_RIGHT) - bx;
    if get_from_memory::<u8>(mode + TF_IS_SMOOTH) != 0 {
        bx -= 24;
        by -= 24;
        bsize += 48;
        if bx < 0 {
            bx = 0;
        }
        if by < 0 {
            by = 0;
        }
        let map_w: i32 = get_from_memory(map + MAP_WIDTH);
        let map_h: i32 = get_from_memory(map + MAP_HEIGHT);
        if bx + bsize > map_w {
            bsize = map_w - bx;
        }
        if by + bsize > map_h {
            bsize = map_h - by;
        }
    }

    let hab_mgr = globals().zthabitatmgr();
    hab_mgr.terrain_about_to_be_changed(bx, by, bsize);
    let mut changed = false;
    if steps != 0 {
        for _ in 0..steps {
            if adjust_cell(map, target_level, get_from_memory::<u8>(mode + TF_IS_SMOOTH) != 0) {
                changed = true;
            }
        }
        if changed {
            validate_tiles(map);
            let (b, e, c) = empty_pool_string();
            undo_buffer::add_undo_action(map_view, 3, 0, 0, 0, u32::MAX, 0, 0, 0, 0, 0, b, e, c);
            unsafe { PLAY_SOUND.original()(bfuimgr::ui_mgr() as *const u32, sound_id) };
        }
    }
    hab_mgr.terrain_changed();
    let mut cost = bfmap::update_terrain_cost(map);
    let econ = (globals().ztgamemgr() as *const _ as u32) + 0x0c;
    if !can_afford(econ, cost) {
        cost = -cost;
    }
    unsafe { SET_MONEY_TEXT.original()(cost) };
}

/// `ZTTerraformMode::doTerrainPaint` (`0x004dce9a`).
pub(crate) fn do_terrain_paint(mode: u32, x: i32, y: i32, force: bool) {
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };
    let vx = get_from_memory::<i32>(map + MAP_SCROLL_X) + (x - screen_pos[0]);
    let vy = get_from_memory::<i32>(map + MAP_SCROLL_Y) + (y - screen_pos[1]);
    let world = bfmap::virtual_to_world(map, [vx, vy, 0]);
    let tx = world[0] / 64;
    let ty = world[1] / 64;
    let tz = (if world[2] < 0 { world[2] - 15 } else { world[2] }) / 16;
    save_to_memory::<i32>(mode + TF_TILE_X, tx);
    save_to_memory::<i32>(mode + TF_TILE_Y, ty);
    save_to_memory::<i32>(mode + TF_TILE_Z, tz);

    let (center_x, center_y, size) = selection_center(map);
    if force || tx != center_x || ty != center_y {
        set_selection(map, tx, ty, size);
        let bx: i32 = get_from_memory(map + MAP_SEL_LEFT);
        let by: i32 = get_from_memory(map + MAP_SEL_TOP);
        let bsize: i32 = get_from_memory::<i32>(map + MAP_SEL_RIGHT) - bx;
        let hab_mgr = globals().zthabitatmgr();
        hab_mgr.terrain_about_to_be_changed(bx, by, bsize);
        let terrain_idx: u32 = get_from_memory(mode + TF_TERRAIN_INDEX);
        let info = bfmap::loaded_terrain_info(terrain_idx);
        if paint_cell(map, info) {
            let (b, e, c) = empty_pool_string();
            undo_buffer::add_undo_action(map_view, 3, 0, 0, 0, u32::MAX, 0, 0, 0, 0, 0, b, e, c);
            unsafe { PLAY_SOUND.original()(bfuimgr::ui_mgr() as *const u32, 7) };
            let mut cost = bfmap::update_terrain_cost(map);
            let econ = (globals().ztgamemgr() as *const _ as u32) + 0x0c;
            if !can_afford(econ, cost) {
                cost = -cost;
            }
            unsafe { SET_MONEY_TEXT.original()(cost) };
        }
        unsafe { SET_CURRENT_COST.original()(map_view as *const u32, 0.0) };
        let unit_cost: f32 = get_from_memory(map_view + MAPVIEW_CURRENT_COST);
        unsafe { SET_UNIT_COST.original()(unit_cost) };
        hab_mgr.terrain_changed();
        bfmap::validate_selection(map, terrain_idx);
    }
}

/// `ZTMapView::cancelTerraform` (`0x006097ef`): forwards to `ZTTerraformMode::cancelTerraform` (vtable `+0x44`).
pub(crate) fn mapview_cancel_terraform(map_view: u32, exit_mode: bool) {
    let tf_mode: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
    let cancel: unsafe extern "thiscall" fn(u32, bool) = unsafe { virtual_method(tf_mode, 0x44) };
    unsafe { cancel(tf_mode, exit_mode) };
}

/// `ZTTerraformMode::cancelTerraform` (`0x00619368`).
pub(crate) fn cancel_terraform(mode: u32, exit_mode: bool) {
    let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(mode, 0x8) };
    if !low_byte_bool(unsafe { is_active(mode) }) {
        return;
    }
    let map_view = bfuimgr::map_view();
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let (bx, by, bsize) = bfmap::changed_terrain_bounds(map, true);
    let hab_mgr = globals().zthabitatmgr();
    if bsize > 0 {
        hab_mgr.terrain_about_to_be_changed(bx, by, bsize);
    }
    restore_terrain(map, false);
    if bsize > 0 {
        hab_mgr.terrain_changed();
    }
    bfmap::clear_tile_terrain(map, true);
    undo_buffer::clear_undo_actions(map_view, 1);
    let mut cost = bfmap::update_terrain_cost(map);
    let econ = (globals().ztgamemgr() as *const _ as u32) + 0x0c;
    if !can_afford(econ, cost) {
        cost = -cost;
    }
    if exit_mode {
        let exit_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mode, 0x4) };
        unsafe { exit_fn(mode) };
    }
    unsafe { SET_MONEY_TEXT.original()(cost) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ZTECON_CAN_AFFORD)]
    unsafe extern "thiscall" fn can_afford_detour(this: *const std::ffi::c_void, cost: f32) -> bool {
        can_afford(this as u32, cost)
    }

    #[detour(SET_TERRAFORM_BRUSH_SIZE)]
    unsafe extern "thiscall" fn set_terraform_brush_size_detour(this: *const u32, size: u32) {
        set_terraform_brush_size(this as u32, size as i32);
    }

    #[detour(UNHILITE_HABITATS)]
    unsafe extern "thiscall" fn unhilite_habitats_detour(this: *const u32) {
        unhilite_habitats(this as u32);
    }

    #[detour(UNHIGHLIGHT)]
    unsafe extern "thiscall" fn unhighlight_detour(this: *const u32) {
        unhighlight(this as u32);
    }

    #[detour(HIGHLIGHT)]
    unsafe extern "thiscall" fn highlight_detour(this: *const u32) {
        highlight(this as u32);
    }

    #[detour(HILITE_HABITATS)]
    unsafe extern "thiscall" fn hilite_habitats_detour(this: *const u32) {
        hilite_habitats(this as u32);
    }

    #[detour(MAPVIEW_COMMIT_TERRAFORM)]
    unsafe extern "thiscall" fn mapview_commit_terraform_detour(this: *const u32, exit_mode: bool) {
        mapview_commit_terraform(this as u32, exit_mode);
    }

    #[detour(COMMIT_TERRAFORM)]
    unsafe extern "thiscall" fn commit_terraform_detour(this: *const u32, exit_mode: bool) {
        commit_terraform(this as u32, exit_mode);
    }

    #[detour(EXIT_OVERRIDE)]
    unsafe extern "thiscall" fn exit_override_detour(this: *const u32) {
        exit_override(this as u32);
    }

    #[detour(ACTIVATE)]
    unsafe extern "thiscall" fn activate_detour(this: *const u32) {
        activate(this as u32);
    }

    #[detour(HANDLE_MOUSE_MOVE)]
    unsafe extern "thiscall" fn handle_mouse_move_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_mouse_move(this as u32, flags, x, y)
    }

    #[detour(HANDLE_LEFT_BUTTON_UP)]
    unsafe extern "thiscall" fn handle_left_button_up_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_left_button_up(this as u32, flags, x, y)
    }

    #[detour(HANDLE_LEFT_BUTTON_DOWN)]
    unsafe extern "thiscall" fn handle_left_button_down_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_left_button_down(this as u32, flags, x, y)
    }

    #[detour(DO_TERRAFORM)]
    unsafe extern "thiscall" fn do_terraform_detour(this: *const u32, x: i32, y: i32) {
        do_terraform(this as u32, x, y);
    }

    #[detour(DO_TERRAIN_PAINT)]
    unsafe extern "thiscall" fn do_terrain_paint_detour(this: *const u32, x: i32, y: i32, force: bool) {
        do_terrain_paint(this as u32, x, y, force);
    }

    #[detour(MAPVIEW_CANCEL_TERRAFORM)]
    unsafe extern "thiscall" fn mapview_cancel_terraform_detour(this: *const u32, exit_mode: bool) {
        mapview_cancel_terraform(this as u32, exit_mode);
    }

    #[detour(CANCEL_TERRAFORM)]
    unsafe extern "thiscall" fn cancel_terraform_detour(this: *const u32, exit_mode: bool) {
        cancel_terraform(this as u32, exit_mode);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview terraform_mode detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
