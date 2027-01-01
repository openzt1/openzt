//! Stage 4 placement preview on `ZTMapView`: `isObjectSurfacePlacement` (`0x004dfae5`), `setTempEntity` (`0x004f189a`),
//! and `setEntityPosition` (`0x004ded90`, whose compiler hot/cold split continuations at `0x004e1564`, `0x004e68bf`,
//! and `0x004f885e` are non-callable internal tails completely subsumed by the `0x004ded90` detour).

use std::ffi::c_void;

use glam::i32::IVec3;
use openzt_detour::{
    generated::{
        bfmap::TILE_TO_WORLD,
        uielement::GET_SCREEN_POS,
        ztmapview::{HIGHLIGHT_MAP, SET_CURRENT_COST, SET_ENTITY_POSITION, SET_MAP_SELECTION_SIZE, SET_TEMP_ENTITY, USE_CURSOR},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        geometry,
        orientation,
    },
    bfmap, bftile,
    bftile::layout::{TILE_FENCES, TILE_SLOPE, TILE_TERRAIN_FLAGS, TILE_WATER_BITS},
    bfuimgr,
    globals::{get_module_base, globals},
    gxmixer, leaf_queries,
    type_setters::is_cast_class,
    util::{game_import, get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    ztmapview::{is_tank_habitat, placement_checks, selection, temp_entities, tile_habitat, ErrorStringId, ZTMapView},
    zttankfilter, zttankwall, ztui_panels,
};

/// `ZTMapView::isObjectSurfacePlacement` (`0x004dfae5`, missing from `generated.rs`; retyped in Ghidra to
/// `bool isObjectSurfacePlacement(BFEntity * param_1)`).
pub(crate) use openzt_detour::generated::ztmapview::IS_OBJECT_SURFACE_PLACEMENT;

const CAST_FENCE_RVA: u32 = 0x0023_8660;
const CAST_SCENERY_RVA: u32 = 0x0023_8670;
const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
const CAST_PATH_RVA: u32 = 0x0023_86a0;
const CAST_UNIT_RVA: u32 = 0x0023_86b0;
const CAST_GUEST_RVA: u32 = 0x0023_8700;
const CAST_STAFF_RVA: u32 = 0x0023_8710;
const CAST_TANKWALL_RVA: u32 = 0x0023_8720;
const CAST_TANK_FILTER_RVA: u32 = 0x0023_87a0;
const HABITAT_MGR_RVA: u32 = 0x0023_805c;

const GET_CURSOR_POS_IAT_RVA: u32 = 0x0062_d214 - 0x40_0000;
const SCREEN_TO_CLIENT_IAT_RVA: u32 = 0x0062_d210 - 0x40_0000;

const MAPVIEW_EDGE_DIR: u32 = 0x35c;
const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_TEMP_LIST: u32 = 0x368;
const MAPVIEW_ROTATION: u32 = 0x370;
const MAPVIEW_FREE_PLACEMENT: u32 = 0x3ad;
const MAPVIEW_PLACE_GATE_FLAG: u32 = 0x3ae;
const MAPVIEW_PLACE_GATE_FLAG2: u32 = 0x3af;
const MAPVIEW_BULLDOZER_MODE: u32 = 0x3f4;
const MAPVIEW_IS_BULLDOZER_UI: u32 = 0x405;
const MAPVIEW_IS_MOVING_ENTITY: u32 = 0x40c;
const MAPVIEW_CONFLICTING_TREE: u32 = 0x440;
const MAPVIEW_MOVING_FLAG_45A: u32 = 0x45a;
const MAPVIEW_CONFLICT_HL_COLOR: u32 = 0x504;

const ENTITY_MIXER: u32 = 0x74;
const ENTITY_VIRTUAL_POS: u32 = 0xb4;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;

const BUYA_INFO_PLAQUE_ID: i32 = 0x802;
const HIRESTAFF_INFO_PLAQUE_ID: i32 = 0xe73;
const UNDO_OR_PLACE_BTN_ID: i32 = 0xdfa;

fn apply_entity_dir_to_mixer(entity: u32, dir: u32) {
    let anim_set = gxmixer::get_anim_set(entity + ENTITY_MIXER);
    let mut flag = 0u32;
    let dir_to_set: unsafe extern "thiscall" fn(u32, u32, *mut u32, u32, u32) -> u32 = unsafe { virtual_method(entity, 0x80) };
    let set = unsafe { dir_to_set(entity, dir, &mut flag, anim_set, 0) };
    gxmixer::set_set(entity + ENTITY_MIXER, set, flag as u8);
}

fn tile_clear_for_walk(tile: u32) -> bool {
    for idx in 1u32..=4 {
        let slot: u32 = get_from_memory(tile + idx * 4);
        if slot == 0 {
            return true;
        }
        let can_walk: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(slot, 0xb4) };
        if low_byte_bool(unsafe { can_walk(slot) }) {
            return true;
        }
    }
    false
}

fn tile_all_slots_empty(tile: u32) -> bool {
    (1u32..=4).all(|idx| get_from_memory::<u32>(tile + idx * 4) == 0)
}

fn tile_is_gently_sloped(tile: u32) -> bool {
    let slope: u8 = get_from_memory(tile + TILE_SLOPE);
    matches!(slope, 0 | 0x41 | 0x50 | 0x14 | 0x05)
}

fn set_error_if_unset(temp_entry: u32, error_id: u32) {
    if get_from_memory::<u32>(temp_entry + 0x14) == 0 {
        save_to_memory(temp_entry + 0x14, error_id);
    }
}

fn highlight_blocking_entities(map_view: u32, entity: u32, world_pos: &[i32; 3], temp_entry: u32) {
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let tree_ptr = map_view + MAPVIEW_CONFLICTING_TREE;
    if !bfmap::get_blocking_entities(map, entity, *world_pos, tree_ptr) {
        return;
    }
    let head: u32 = get_from_memory(tree_ptr);
    let mut node: u32 = get_from_memory(head + 8);
    let color_ptr = map_view + MAPVIEW_CONFLICT_HL_COLOR;
    while node != head {
        let blocking: u32 = get_from_memory(node + 0x10);
        let set_hl: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(blocking, 0xd0) };
        unsafe { set_hl(blocking, 1, color_ptr) };

        let right: u32 = get_from_memory(node + 0xc);
        if right != 0 {
            let mut cur = right;
            loop {
                let left: u32 = get_from_memory(cur + 8);
                if left == 0 {
                    break;
                }
                cur = left;
            }
            node = cur;
        } else {
            let mut cur = node;
            let mut parent: u32 = get_from_memory(cur + 4);
            while cur == get_from_memory::<u32>(parent + 0xc) {
                cur = parent;
                parent = get_from_memory(cur + 4);
            }
            node = if get_from_memory::<u32>(cur + 0xc) != parent { parent } else { cur };
        }
    }
    save_to_memory::<u8>(temp_entry + 8, 0);
    set_error_if_unset(temp_entry, 0x293b);
}

/// `ZTMapView::isObjectSurfacePlacement` (`0x004dfae5`): returns whether `entity` places on a tank's water surface
/// (scenery's surface flag `+0x131`, or a unit type's `isUnderwater` virtual `+0xc4`).
pub(crate) fn is_object_surface_placement(entity: u32) -> bool {
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if entity_type != 0 && is_cast_class(entity_type, CAST_SCENERY_RVA) {
        return get_from_memory::<u8>(entity_type + 0x131) != 0;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if entity_type != 0 && is_cast_class(entity_type, CAST_UNIT_RVA) {
        let is_underwater: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, 0xc4) };
        return low_byte_bool(unsafe { is_underwater(entity_type) });
    }
    false
}

/// Simulation-side effect of `ZTUI::general::updateDisplayLists` (`0x0040d37f`): when `DAT_00638589 == 0`,
/// `mapview` exists with `field_0x40c == 0`, and the first temp placement entity's type is no longer available
/// (`*(type + 0xcc) == 0`), clears the map view's temp entity via [`set_temp_entity`].
pub(crate) fn clear_unavailable_temp_entity() {
    let base = get_module_base("zoo.exe") as u32;
    if get_from_memory::<u8>(base + 0x0023_8589) != 0 {
        return;
    }
    let mv = bfuimgr::map_view();
    if mv == 0 || get_from_memory::<u8>(mv + 0x40c) != 0 {
        return;
    }
    let sentinel: u32 = get_from_memory(mv + MAPVIEW_TEMP_LIST + 4);
    if sentinel == 0 {
        return;
    }
    let first_node: u32 = get_from_memory(sentinel);
    if first_node == sentinel {
        return;
    }
    let entry: u32 = get_from_memory(first_node + 8);
    if entry == 0 {
        return;
    }
    let entity: u32 = get_from_memory(entry + 0x10);
    if entity == 0 {
        return;
    }
    let entity_type: u32 = get_from_memory(entity + 0x128);
    if entity_type != 0 && get_from_memory::<u8>(entity_type + 0xcc) == 0 {
        set_temp_entity(mv, 0, 0, false, true, true);
    }
}

/// `ZTMapView::setTempEntity` (`0x004f189a`): sets or clears the map view's placement-preview entity, updates info
/// plaques, UI controls, preview cost, cursor, and positions the entity via [`set_entity_position`].
pub(crate) fn set_temp_entity(map_view: u32, entity: u32, pos_ptr: u32, append: bool, calc_cost: bool, reset_rot: bool) {
    selection::clear_conflicting_entities(map_view, 0);
    selection::cancel_entity_move(map_view, 1);
    if !append {
        unsafe { temp_entities::clear_temp_entity_list(map_view + MAPVIEW_TEMP_LIST) };
    }
    let buy_plaque = bfuimgr::get_element(BUYA_INFO_PLAQUE_ID);
    if buy_plaque != 0 {
        let slot = if entity == 0 { 0x6c } else { 0x68 };
        let f: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(buy_plaque, slot) };
        unsafe { f(buy_plaque) };
    }
    let hire_plaque = bfuimgr::get_element(HIRESTAFF_INFO_PLAQUE_ID);
    if hire_plaque != 0 {
        let slot = if entity == 0 { 0x6c } else { 0x68 };
        let f: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(hire_plaque, slot) };
        unsafe { f(hire_plaque) };
    }

    if entity == 0 {
        unsafe { HIGHLIGHT_MAP.original()(map_view as *const u32, 0) };
        if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG) == 1 {
            save_to_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG, 0);
            save_to_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG2, 0);
        }
        let bd_mode: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
        let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(bd_mode, 8) };
        if !low_byte_bool(unsafe { is_active(bd_mode) }) {
            unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
        }
        save_to_memory::<u8>(map_view + MAPVIEW_MOVING_FLAG_45A, 0);
        unsafe { SET_CURRENT_COST.original()(map_view as *const u32, 0.0) };
        bfuimgr::enable_element(UNDO_OR_PLACE_BTN_ID);
        return;
    }

    ztui_panels::hide_misc_panels(0);
    ztui_panels::deselect_bulldozer();
    bfuimgr::deselect_element(UNDO_OR_PLACE_BTN_ID);
    bfuimgr::disable_element(UNDO_OR_PLACE_BTN_ID);

    if reset_rot {
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        let map_rot: i32 = get_from_memory(map + 0x10);
        let dir = ((-2i32).wrapping_sub(map_rot).wrapping_shl(1) as u32) & 7;
        apply_entity_dir_to_mixer(entity, dir);
        save_to_memory::<u32>(entity + ENTITY_ROTATION, dir);
    }

    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    let scenery_type = if entity_type != 0 && is_cast_class(entity_type, CAST_SCENERY_RVA) {
        entity_type
    } else {
        0
    };
    let unit_type = if entity_type != 0 && is_cast_class(entity_type, CAST_UNIT_RVA) {
        entity_type
    } else {
        0
    };

    let mut cost = 0.0f32;
    if calc_cost {
        if scenery_type != 0 {
            let get_cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(scenery_type, 0xa4) };
            cost = unsafe { get_cost(scenery_type) };
        } else if unit_type != 0 {
            let get_cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(unit_type, 0xbc) };
            cost = unsafe { get_cost(unit_type) };
            if entity_type != 0
                && is_cast_class(entity_type, CAST_ANIMAL_RVA)
                && get_from_memory::<u8>(entity_type + 0x54) == 1
                && globals().ztgamemgr().is_game_date(u32::MAX, 10)
            {
                cost *= 0.5;
            }
        }
    }

    let temp_entry = unsafe { temp_entities::add_temp_entity(map_view + MAPVIEW_TEMP_LIST, entity, cost.to_bits()) };
    if temp_entry != 0 {
        let et: u32 = get_from_memory(entity + ENTITY_TYPE);
        let is_path = is_cast_class(et, CAST_PATH_RVA);
        save_to_memory::<u8>(temp_entry + 0xa, u8::from(is_path));
        let et: u32 = get_from_memory(entity + ENTITY_TYPE);
        let is_fence = is_cast_class(et, CAST_FENCE_RVA);
        save_to_memory::<u8>(temp_entry + 0xb, u8::from(is_fence));
        let highlight = if is_fence
            && get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG) == 0
            && get_from_memory::<u8>(map_view + MAPVIEW_IS_BULLDOZER_UI) == 0
        {
            unsafe { SET_MAP_SELECTION_SIZE.original()(map_view as *const u32, 1) };
            1u8
        } else {
            0u8
        };
        unsafe { HIGHLIGHT_MAP.original()(map_view as *const u32, highlight) };
        let entry_cost: f32 = get_from_memory(temp_entry + 4);
        unsafe { SET_CURRENT_COST.original()(map_view as *const u32, -entry_cost) };
        save_to_memory::<u8>(map_view + MAPVIEW_MOVING_FLAG_45A, 1);
    }

    let world_pos = if pos_ptr == 0 {
        let mut pt = [0i32; 2];
        let get_cursor_pos: unsafe extern "system" fn(*mut [i32; 2]) -> i32 = unsafe { game_import(GET_CURSOR_POS_IAT_RVA) };
        unsafe { get_cursor_pos(&mut pt) };
        let hwnd: u32 = get_from_memory(leaf_queries::app() + 0x4c4);
        let screen_to_client: unsafe extern "system" fn(u32, *mut [i32; 2]) -> i32 = unsafe { game_import(SCREEN_TO_CLIENT_IAT_RVA) };
        unsafe { screen_to_client(hwnd, &mut pt) };
        let mut screen_pos = [0i32; 2];
        unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        let virt = [
            get_from_memory::<i32>(map + 0x14).wrapping_add(pt[0].wrapping_sub(screen_pos[0])),
            get_from_memory::<i32>(map + 0x18).wrapping_add(pt[1].wrapping_sub(screen_pos[1])),
            0,
        ];
        bfmap::virtual_to_world(map, virt)
    } else {
        get_from_memory::<[i32; 3]>(pos_ptr)
    };

    if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG) == 0 {
        unsafe { USE_CURSOR.original()(map_view as *const u32, 8) };
    }
    set_entity_position(map_view, temp_entry, world_pos[0], world_pos[1], world_pos[2], reset_rot);
}

/// `ZTMapView::setEntityPosition` (`0x004ded90`): snaps a placement-preview entity onto the grid/edge, moves it,
/// validates placement (setting `temp_entry + 0x8` valid flag and `+0x14` error string id), highlights blocking
/// entities, updates fence/path/tank-wall preview state, and refreshes the displayed cost.
pub(crate) fn set_entity_position(map_view: u32, temp_entry: u32, pos_x: i32, pos_y: i32, pos_z: i32, update_dir: bool) {
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let tile = bfmap::world_to_tile_ptr(map, [pos_x, pos_y, pos_z]);
    let entity: u32 = get_from_memory(temp_entry + 0x10);
    if entity == 0 || tile == 0 {
        return;
    }

    let habitat = tile_habitat(tile);

    let tx = pos_x / 64;
    let ty = pos_y / 64;
    let tz = if pos_z < 0 { pos_z.wrapping_sub(15) / 16 } else { pos_z / 16 };
    let sub_z = if pos_z < 0 { (pos_z % 16).wrapping_add(16) } else { pos_z % 16 };
    let sub_x = pos_x % 64;
    let sub_y = pos_y % 64;

    let mut fp_buf = [0i32; 3];
    let get_fp: unsafe extern "thiscall" fn(u32, *mut [i32; 3], u8) -> *const [i32; 3] = unsafe { virtual_method(entity, 0x94) };
    let fp_ptr = unsafe { get_fp(entity, &mut fp_buf, 0) };
    let fp = get_from_memory::<[i32; 3]>(fp_ptr as u32);
    let fp_x = fp[0];
    let fp_y = fp[1];

    let is_path = get_from_memory::<u8>(temp_entry + 0xa) != 0;
    let is_fence = get_from_memory::<u8>(temp_entry + 0xb) != 0;

    let mut world_pos = [pos_x, pos_y, pos_z];
    if get_from_memory::<u8>(map_view + MAPVIEW_FREE_PLACEMENT) == 0 {
        let offset = if fp_x == 1 && fp_y == 1 && !is_fence && !is_path {
            [(sub_x / 32) * 32 + 16, (sub_y / 32) * 32 + 16, sub_z]
        } else if is_fence {
            if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_FLAG) == 0 {
                let edge_dir: u32 = if sub_x < sub_y {
                    if sub_y <= 64 - sub_x { 6 } else { 4 }
                } else if sub_y <= 64 - sub_x {
                    0
                } else {
                    2
                };
                save_to_memory::<u32>(map_view + MAPVIEW_EDGE_DIR, edge_dir);
            }
            bftile::snap_to_edge(get_from_memory::<u32>(map_view + MAPVIEW_EDGE_DIR))
        } else if is_path {
            [32, 32, 0]
        } else {
            let ox = if fp_x == 1 {
                (sub_x / 32) * 32 + 16
            } else if (fp_x / 2) % 2 != 0 {
                32
            } else {
                0
            };
            let oy = if fp_y == 1 {
                (sub_y / 32) * 32 + 16
            } else if (fp_y / 2) % 2 != 0 {
                32
            } else {
                0
            };
            [ox, oy, 0]
        };
        let tile_pos = [tx, ty, tz];
        let mut out = [0i32; 3];
        unsafe {
            TILE_TO_WORLD.hooked()(
                get_from_memory::<u32>(map_view + MAPVIEW_MAP) as *const u32,
                out.as_mut_ptr(),
                tile_pos.as_ptr(),
                offset.as_ptr(),
            );
        }
        world_pos = out;
    }

    if get_from_memory::<u8>(temp_entry + 0xd) != 0 {
        world_pos[2] = pos_z;
    }

    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let virt = bfmap::world_to_virtual(map, world_pos);
    let entity: u32 = get_from_memory(temp_entry + 0x10);
    save_to_memory::<[i32; 3]>(entity + ENTITY_VIRTUAL_POS, virt);
    unsafe { orientation::set_world_pos(entity, world_pos.as_ptr() as u32) };

    if get_from_memory::<u8>(map_view + MAPVIEW_FREE_PLACEMENT) != 0 {
        return;
    }

    save_to_memory::<u32>(temp_entry + 0x14, 0);
    save_to_memory::<u8>(temp_entry + 9, 0);
    save_to_memory::<u8>(temp_entry + 8, 1);

    let entity: u32 = get_from_memory(temp_entry + 0x10);
    let entity_type: u32 = if entity != 0 { get_from_memory(entity + ENTITY_TYPE) } else { 0 };
    let is_unit = entity != 0 && is_cast_class(entity_type, CAST_UNIT_RVA);

    if !is_unit {
        if !bftile::is_in_zoo(tile, true) {
            save_to_memory::<u8>(temp_entry + 8, 0);
            set_error_if_unset(temp_entry, 0x2847);
        }
        if is_path {
            let can_path = bfmap::can_add_path(get_from_memory(map_view + MAPVIEW_MAP), world_pos);
            save_to_memory::<u8>(temp_entry + 8, u8::from(can_path));
            if can_path
                && let Err(reason) = ZTMapView::check_tank_placement(get_from_memory::<u32>(temp_entry + 0x10), tile)
            {
                save_to_memory::<u8>(temp_entry + 8, 0);
                if reason != ErrorStringId::UnknownError {
                    set_error_if_unset(temp_entry, reason as u32);
                }
            }
            let ent: u32 = get_from_memory(temp_entry + 0x10);
            let slot_84: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(ent, 0x84) };
            unsafe { slot_84(ent, 1) };
        } else if is_fence {
            let dir: u32 = get_from_memory(map_view + MAPVIEW_EDGE_DIR);
            let ent: u32 = get_from_memory(temp_entry + 0x10);
            save_to_memory::<u32>(ent + ENTITY_ROTATION, dir);
            apply_entity_dir_to_mixer(ent, dir);
            let fence_ptr = if ent != 0 && is_cast_class(get_from_memory(ent + ENTITY_TYPE), CAST_FENCE_RVA) {
                ent
            } else {
                0
            };
            let ok = (get_from_memory::<u8>(temp_entry + 8) & u8::from(placement_checks::check_fence_placement(map_view, fence_ptr, tile, tx, ty)))
                != 0;
            save_to_memory::<u8>(temp_entry + 8, u8::from(ok));
            if ok && !placement_checks::check_land_placement(get_from_memory(temp_entry + 0x10)) {
                let ent: u32 = get_from_memory(temp_entry + 0x10);
                let slot_c0: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(ent, 0xc0) };
                if low_byte_bool(unsafe { slot_c0(ent) }) {
                    save_to_memory::<u8>(temp_entry + 8, 0);
                    set_error_if_unset(temp_entry, 0x2944);
                }
            }
            let ent: u32 = get_from_memory(temp_entry + 0x10);
            let slot_84: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(ent, 0x84) };
            unsafe { slot_84(ent, 1) };
        } else {
            if update_dir && get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) == 0 {
                let map_rot: i32 = get_from_memory(get_from_memory::<u32>(map_view + MAPVIEW_MAP) + 0x10);
                let view_rot: i32 = get_from_memory(map_view + MAPVIEW_ROTATION);
                let dir = ((view_rot.wrapping_sub(map_rot)).wrapping_mul(2).wrapping_sub(4) as u32) & 7;
                let ent: u32 = get_from_memory(temp_entry + 0x10);
                save_to_memory::<u32>(ent + ENTITY_ROTATION, dir);
                apply_entity_dir_to_mixer(ent, dir);
            }
            if get_from_memory::<u8>(temp_entry + 8) != 0 {
                let ent: u32 = get_from_memory(temp_entry + 0x10);
                if ent != 0 && is_cast_class(get_from_memory(ent + ENTITY_TYPE), CAST_TANK_FILTER_RVA) {
                    let res = unsafe { zttankfilter::check_can_place(tile, get_from_memory(ent + ENTITY_ROTATION)) };
                    if res == u32::MAX {
                        save_to_memory::<u8>(temp_entry + 8, 0);
                        set_error_if_unset(temp_entry, 0x2915);
                    } else {
                        let ent: u32 = get_from_memory(temp_entry + 0x10);
                        save_to_memory::<u32>(ent + ENTITY_ROTATION, res);
                        apply_entity_dir_to_mixer(ent, res);
                    }
                }
                if get_from_memory::<u8>(temp_entry + 8) != 0 {
                    if !placement_checks::check_land_placement(get_from_memory(temp_entry + 0x10)) {
                        save_to_memory::<u8>(temp_entry + 8, 0);
                        set_error_if_unset(temp_entry, 0x2944);
                    }
                    if get_from_memory::<u8>(temp_entry + 8) != 0
                        && is_tank_habitat(habitat)
                        && is_object_surface_placement(get_from_memory(temp_entry + 0x10))
                        && get_from_memory::<u8>(temp_entry + 0xd) == 0
                    {
                        save_to_memory::<u8>(temp_entry + 8, 0);
                    }
                }
            }
            if get_from_memory::<u8>(temp_entry + 8) != 0
                && let Err(reason) = ZTMapView::check_tank_placement(get_from_memory::<u32>(temp_entry + 0x10), tile)
            {
                save_to_memory::<u8>(temp_entry + 8, 0);
                if reason != ErrorStringId::UnknownError {
                    set_error_if_unset(temp_entry, reason as u32);
                }
            }
            selection::clear_conflicting_entities(map_view, 0);
            let ent: u32 = get_from_memory(temp_entry + 0x10);
            let can_add = bfmap::occupancy::can_add_entity(get_from_memory(map_view + MAPVIEW_MAP), ent, world_pos.as_ptr() as u32, false, 0);
            let ok = (get_from_memory::<u8>(temp_entry + 8) & u8::from(can_add)) != 0;
            save_to_memory::<u8>(temp_entry + 8, u8::from(ok));
            if !ok {
                highlight_blocking_entities(map_view, get_from_memory(temp_entry + 0x10), &world_pos, temp_entry);
            }
        }
    } else {
        if update_dir {
            let dir = if get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) != 0 {
                get_from_memory::<u32>(entity + ENTITY_ROTATION)
            } else {
                let map_rot: i32 = get_from_memory(get_from_memory::<u32>(map_view + MAPVIEW_MAP) + 0x10);
                ((-2i32).wrapping_sub(map_rot).wrapping_shl(1) as u32) & 7
            };
            unsafe { orientation::set_direction(entity, dir) };
        }
        let mut rect_buf = [0i32; 4];
        let get_rect: unsafe extern "thiscall" fn(u32, *mut [i32; 4]) -> *const [i32; 4] = unsafe { virtual_method(entity, 0x24) };
        let rect = get_from_memory::<[i32; 4]>(unsafe { get_rect(entity, &mut rect_buf) } as u32);

        let is_staff = is_cast_class(entity_type, CAST_STAFF_RVA);
        let is_guest = is_cast_class(entity_type, CAST_GUEST_RVA);
        let is_animal = is_cast_class(entity_type, CAST_ANIMAL_RVA);

        if !bftile::is_in_zoo(tile, true) {
            save_to_memory::<u8>(temp_entry + 8, 0);
            set_error_if_unset(temp_entry, 0x2847);
        }

        let is_water_tile = (get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS) != 0;
        if is_staff {
            let ok = (tile_clear_for_walk(tile) || get_from_memory::<u8>(temp_entry + 0xd) != 0)
                && !bftile::has_unit(tile, rect)
                && (low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, 0xbc)(entity) }) || !is_water_tile);
            if !ok {
                save_to_memory::<u8>(temp_entry + 8, 0);
            }
        } else if is_guest {
            let ok = tile_all_slots_empty(tile) && !bftile::has_unit(tile, rect) && tile_is_gently_sloped(tile);
            let prev = get_from_memory::<u8>(temp_entry + 8);
            save_to_memory::<u8>(temp_entry + 8, prev & u8::from(ok));
        } else if is_animal {
            let walk_ok = (tile_clear_for_walk(tile) || get_from_memory::<u8>(temp_entry + 0xd) != 0)
                && !bftile::has_unit(tile, rect)
                && (tile_is_gently_sloped(tile) || get_from_memory::<i32>(entity + 0x150) < 4);
            let prev = get_from_memory::<u8>(temp_entry + 8);
            save_to_memory::<u8>(temp_entry + 8, prev & u8::from(walk_ok));

            let can_swim = low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, 0xbc)(entity) });
            if !can_swim && is_water_tile {
                let is_aquatic = low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, 0x170)(entity) });
                save_to_memory::<u8>(temp_entry + 8, 0);
                if !is_aquatic {
                    set_error_if_unset(temp_entry, if get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::EGG) == 0 { 0x2949 } else { 0x294a });
                } else {
                    set_error_if_unset(temp_entry, 0x293a);
                }
            }
            if fp_x > 2 || fp_y > 2 {
                let ignore_occ = get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::BOXED) == 0;
                let can_add = bfmap::occupancy::can_add_entity(
                    get_from_memory(map_view + MAPVIEW_MAP),
                    get_from_memory(temp_entry + 0x10),
                    world_pos.as_ptr() as u32,
                    ignore_occ,
                    0,
                );
                let prev = get_from_memory::<u8>(temp_entry + 8);
                save_to_memory::<u8>(temp_entry + 8, prev & u8::from(can_add));
            }
            if get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::BOXED) == 0 && (habitat == 0 || get_from_memory::<u8>(habitat + 0x2c) != 0) {
                let is_aquatic = low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, 0x170)(entity) });
                save_to_memory::<u8>(temp_entry + 8, 0);
                set_error_if_unset(temp_entry, if is_aquatic { 0x293a } else { 0x277c });
            }
        } else {
            let ok = tile_all_slots_empty(tile) && !bftile::has_unit(tile, rect) && !is_water_tile;
            let prev = get_from_memory::<u8>(temp_entry + 8);
            save_to_memory::<u8>(temp_entry + 8, prev & u8::from(ok));
        }

        if get_from_memory::<u8>(temp_entry + 8) != 0 {
            if let Err(reason) = ZTMapView::check_tank_placement(get_from_memory::<u32>(temp_entry + 0x10), tile) {
                save_to_memory::<u8>(temp_entry + 8, 0);
                if reason != ErrorStringId::UnknownError {
                    set_error_if_unset(temp_entry, reason as u32);
                }
            }
            if get_from_memory::<u8>(temp_entry + 8) != 0
                && low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, 0x170)(entity) })
                && (!is_animal || get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::BOXED) == 0)
                && !is_tank_habitat(habitat)
            {
                save_to_memory::<u8>(temp_entry + 8, 0);
                set_error_if_unset(temp_entry, 0x293a);
            }
        }

        selection::clear_conflicting_entities(map_view, 0);
        if get_from_memory::<u8>(temp_entry + 8) == 0 {
            highlight_blocking_entities(map_view, get_from_memory(temp_entry + 0x10), &world_pos, temp_entry);
        }
        if is_tank_habitat(habitat) && get_from_memory::<u8>(temp_entry + 0xd) == 0 {
            save_to_memory::<u8>(temp_entry + 8, 0);
        }
    }

    // Update preview cost and tank-wall preview geometry.
    if is_path {
        let ent: u32 = get_from_memory(temp_entry + 0x10);
        let ent_tile = unsafe { geometry::get_tile(ent) };
        let et: u32 = get_from_memory(ent + ENTITY_TYPE);
        let scenery_type = if et != 0 && is_cast_class(et, CAST_SCENERY_RVA) { et } else { 0 };
        let get_cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(scenery_type, 0xa4) };
        let mut cost = unsafe { get_cost(scenery_type) };
        save_to_memory::<f32>(temp_entry + 4, cost);
        save_to_memory::<u8>(temp_entry + 0xc, 0);
        if (get_from_memory::<u8>(ent_tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS) != 0 {
            cost += bfmap::painting::terrain_paint_cost(get_from_memory(map_view + MAPVIEW_MAP), 3);
            save_to_memory::<f32>(temp_entry + 4, cost);
        }
        if (get_from_memory::<u8>(ent_tile + TILE_TERRAIN_FLAGS) & 8) != 0 {
            save_to_memory::<u8>(temp_entry + 0xc, 1);
            if get_from_memory::<u32>(ent + ENTITY_TYPE) == get_from_memory::<u32>(ent_tile + 0x4c) {
                save_to_memory::<f32>(temp_entry + 4, 0.0);
            }
        }
    } else if is_fence && get_from_memory::<u8>(map_view + MAPVIEW_IS_BULLDOZER_UI) == 0 {
        let ent: u32 = get_from_memory(temp_entry + 0x10);
        let et: u32 = get_from_memory(ent + ENTITY_TYPE);
        let scenery_type = if et != 0 && is_cast_class(et, CAST_SCENERY_RVA) { et } else { 0 };
        let get_cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(scenery_type, 0xa4) };
        let cost = unsafe { get_cost(scenery_type) };
        save_to_memory::<u8>(temp_entry + 0xc, 0);
        save_to_memory::<f32>(temp_entry + 4, cost);

        let ent_tile = unsafe { geometry::get_tile(ent) };
        let dir: i32 = get_from_memory(ent + ENTITY_ROTATION);
        let existing = if dir == -1 {
            0
        } else {
            get_from_memory::<u32>(ent_tile + TILE_FENCES + ((dir / 2) as u32) * 4)
        };
        if existing != 0 {
            save_to_memory::<u8>(temp_entry + 0xc, 1);
            let e_type: u32 = get_from_memory(ent + ENTITY_TYPE);
            let ex_type: u32 = get_from_memory(existing + ENTITY_TYPE);
            let a_begin: u32 = get_from_memory(e_type + 0x98);
            let a_len = get_from_memory::<u32>(e_type + 0x9c).wrapping_sub(a_begin) as usize;
            let b_begin: u32 = get_from_memory(ex_type + 0x98);
            let b_len = get_from_memory::<u32>(ex_type + 0x9c).wrapping_sub(b_begin) as usize;
            let same_name = a_len == b_len
                && (a_len == 0
                    || unsafe { std::slice::from_raw_parts(a_begin as *const u8, a_len) == std::slice::from_raw_parts(b_begin as *const u8, b_len) });
            if same_name
                && is_cast_class(ex_type, CAST_FENCE_RVA)
                && get_from_memory::<i32>(existing + 0x160) > get_from_memory::<i32>(ex_type + 0x170)
            {
                save_to_memory::<f32>(temp_entry + 4, 0.0);
            }
        }

        let tw_entity = if ent != 0 && is_cast_class(get_from_memory(ent + ENTITY_TYPE), CAST_TANKWALL_RVA) {
            ent
        } else {
            0
        };
        let tw_existing = if existing != 0 && is_cast_class(get_from_memory(existing + ENTITY_TYPE), CAST_TANKWALL_RVA) {
            existing
        } else {
            0
        };
        if tw_entity != 0 {
            let h = if tw_existing != 0 { get_from_memory::<i32>(tw_existing + 0x454) } else { 0 };
            save_to_memory::<u8>(tw_entity + 0x465, 1);
            if h > 0 {
                unsafe { zttankwall::set_both_edges_fence(tw_entity) };
            }
            unsafe { zttankwall::set_wall_height(tw_entity, h) };
        }
    }

    let display_cost = if get_from_memory::<u8>(temp_entry + 8) == 0 {
        0.0f32
    } else {
        -get_from_memory::<f32>(temp_entry + 4)
    };
    unsafe { SET_CURRENT_COST.original()(map_view as *const u32, display_cost) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(IS_OBJECT_SURFACE_PLACEMENT)]
    unsafe extern "stdcall" fn is_object_surface_placement_detour(entity: *const u32) -> bool {
        is_object_surface_placement(entity as u32)
    }

    #[detour(SET_TEMP_ENTITY)]
    unsafe extern "thiscall" fn set_temp_entity_detour(
        this: *const u32,
        entity: *const u32,
        pos: *const IVec3,
        append: bool,
        calc_cost: bool,
        reset_rot: bool,
    ) {
        set_temp_entity(this as u32, entity as u32, pos as u32, append, calc_cost, reset_rot);
    }

    #[detour(SET_ENTITY_POSITION)]
    unsafe extern "thiscall" fn set_entity_position_detour(
        this: *const u32,
        temp_entry: i32,
        pos_x: *const c_void,
        pos_y: u32,
        pos_z: u32,
        update_dir: u32,
    ) {
        set_entity_position(
            this as u32,
            temp_entry as u32,
            pos_x as i32,
            pos_y as i32,
            pos_z as i32,
            (update_dir & 0xff) != 0,
        );
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview placement_preview detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
