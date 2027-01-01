//! Map click and mouse-move dispatch: `ZTMapView::handleMouseMove` (`0x004428a8`),
//! `ZTMapView::handleLeftButtonDown` (`0x004d83d7`), `ZTMapView::handleLeftButtonUp` (`0x004d8533`, subsuming
//! compiler hot/cold split tails `0x0048cc9d` and `0x005e7db0`), and `ZTMapView::handleRightButtonUp` (`0x004f96fd`).

use openzt_detour::{
    generated::{
        bfuimgr::{DISPLAY_HELP_0, DISPLAY_MESSAGE_0},
        uicontrol::{
            HANDLE_LEFT_BUTTON_DOWN as UICONTROL_HANDLE_LEFT_BUTTON_DOWN,
            HANDLE_LEFT_BUTTON_UP as UICONTROL_HANDLE_LEFT_BUTTON_UP, HANDLE_MOUSE_MOVE as UICONTROL_HANDLE_MOUSE_MOVE,
        },
        uielement::GET_SCREEN_POS,
        ztmapview::{
            HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP, HANDLE_MOUSE_MOVE, HANDLE_RIGHT_BUTTON_UP,
            USE_CURSOR,
        },
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry,
    bfentitytype, bfmap, bftile, bfuimgr,
    globals::{get_module_base, globals},
    type_setters::is_cast_class,
    ui_leaves,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_pool, vanilla_string,
    zoostatus::ZooStatus,
    ztanimal::ZTAnimal,
    zthabitatmgr::{ZTHabitat, ZTHabitatMgr},
    ztmapview::{
        entity_is, fences_and_habitats, place_entity, placement_checks, placement_preview, selection, temp_entities,
        undo_buffer, undo_last_action, ErrorStringId, ZTMapView,
    },
};

use openzt_detour::generated::bfuimgr::PLAY_SOUND;

const BFUIMGR_RVA: u32 = 0x0023_8de0;
const CAST_FENCE_RVA: u32 = 0x0023_8660;
const CAST_SCENERY_RVA: u32 = 0x0023_8670;
const CAST_BUILDING_RVA: u32 = 0x0023_8680;
const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
const CAST_GUEST_RVA: u32 = 0x0023_8700;
const CAST_STAFF_RVA: u32 = 0x0023_8710;
const CAST_HELICOPTER_RVA: u32 = 0x0023_8790;
const NON_EGG_KLUDGE_RVA: u32 = 0x0023_9357;
const PLACESOUND_RVA: u32 = 0x0023_b9a8;

const MAPVIEW_FLAGS: u32 = 0x7c;
const MAPVIEW_CAMERA_ROT: u32 = 0x35c;
const MAPVIEW_MAP: u32 = 0x360;
const MAPVIEW_TEMP_ENTITY_HEAD: u32 = 0x36c;
const MAPVIEW_AUTO_ROT: u32 = 0x370;
const MAPVIEW_UNDO_FLAG: u32 = 0x380;
const MAPVIEW_SNAKING: u32 = 0x3ae;
const MAPVIEW_FENCE_SNAKING: u32 = 0x3af;
const MAPVIEW_SKIP_NEXT_UP: u32 = 0x3b0;
const MAPVIEW_SNAKE_TYPE: u32 = 0x3b4;
const MAPVIEW_SNAKE_START: u32 = 0x3b8;
const MAPVIEW_SNAKE_CUR: u32 = 0x3c4;
const MAPVIEW_SNAKE_AXIS: u32 = 0x3d0;
const MAPVIEW_BULLDOZER_MODE: u32 = 0x3f4;
const MAPVIEW_TERRAFORM_MODE: u32 = 0x3f8;
const MAPVIEW_ASSIGN_MODE: u32 = 0x3fc;
const MAPVIEW_TANK_HEIGHT_MODE: u32 = 0x400;
const MAPVIEW_PLACE_GATE_MODE: u32 = 0x405;
const MAPVIEW_PLACE_GATE_TARGET: u32 = 0x408;
const MAPVIEW_IS_MOVING_ENTITY: u32 = 0x40c;
const MAPVIEW_HOVER_FENCE: u32 = 0x424;
const MAPVIEW_HIGHLIGHTED: u32 = 0x434;
const MAPVIEW_SELECTED: u32 = 0x438;
const MAPVIEW_HIGHLIGHT_MAP_FLAG: u32 = 0x454;
const MAPVIEW_CANCEL_AND_UNDO: u32 = 0x455;
const MAPVIEW_SHOW_HELP_FLAG: u32 = 0x458;
const MAPVIEW_DRAG_LIST_HEAD: u32 = 0x510;
const MAPVIEW_AMPH_HILITE_HAB: u32 = 0x514;
const MAPVIEW_SHOW_HILITE_HAB: u32 = 0x518;

const ENTITY_WORLD_POS: u32 = crate::bfentity::POSITION;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;
const SCENERY_TYPE_AUTOROTATE: u32 = 0x12d;
const ANIMAL_TYPE_LAYS_EGGS: u32 = 0x404;
const TANK_WATER_LEVEL: u32 = crate::zthabitat::tank_exhibit::tank_offsets::WATER_LEVEL;

const ZOO_ENTRANCE_ID_1: i32 = 0x1772;
const ZOO_ENTRANCE_ID_2: i32 = 0x191e;
const ZOO_ENTRANCE_ID_3: i32 = 0x1953;
const HELI_STAFF_TYPE_ID: i32 = 0x254e;
const HELI_PAD_TYPE_ID: i32 = 0x1f5f;

fn bfuimgr_ptr() -> *const u32 {
    (get_module_base("zoo.exe") as u32 + BFUIMGR_RVA) as *const u32
}

fn type_id(entity_type: u32) -> i32 {
    let get_id: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(entity_type, 0x20) };
    unsafe { get_id(entity_type) }
}

fn count_temp_entities(map_view: u32) -> i32 {
    let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
    let mut count = 0i32;
    let mut node: u32 = get_from_memory(head);
    while node != head {
        count += 1;
        node = get_from_memory(node);
    }
    count
}

fn mode_is_active(mode: u32) -> bool {
    let is_active: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(mode, 0x8) };
    low_byte_bool(unsafe { is_active(mode) })
}

fn mode_mouse_move(mode: u32, flags: u32, x: i32, y: i32) {
    let handler: unsafe extern "thiscall" fn(u32, u32, i32, i32) -> u32 = unsafe { virtual_method(mode, 0x20) };
    unsafe { handler(mode, flags, x, y) };
}

fn mode_lbutton_down(mode: u32, flags: u32, x: i32, y: i32) {
    let handler: unsafe extern "thiscall" fn(u32, u32, i32, i32) -> u32 = unsafe { virtual_method(mode, 0x24) };
    unsafe { handler(mode, flags, x, y) };
}

fn mode_lbutton_up(mode: u32, flags: u32, x: i32, y: i32) {
    let handler: unsafe extern "thiscall" fn(u32, u32, i32, i32) -> u32 = unsafe { virtual_method(mode, 0x28) };
    unsafe { handler(mode, flags, x, y) };
}

fn tile_fence_at_rot(tile: u32, rot: u32) -> u32 {
    if rot == u32::MAX {
        0
    } else {
        let slot = ((rot as i32) / 2) as u32;
        get_from_memory::<u32>(tile + 0x14 + slot * 4)
    }
}

fn habitat_at_tile(tile: u32) -> u32 {
    if tile == 0 {
        0
    } else {
        let tx: i32 = get_from_memory(tile + 0x34);
        let ty: i32 = get_from_memory(tile + 0x38);
        globals().zthabitatmgr().get_habitat_ptr(tx, ty)
    }
}

/// `ZTMapView::handleMouseMove` (`0x004428a8`): routes mouse movement to the active edit mode or snake drag,
/// or updates the current placement-preview entity position and tile selection.
pub(crate) fn handle_mouse_move(map_view: u32, flags: u32, x: i32, y: i32) -> u32 {
    unsafe { UICONTROL_HANDLE_MOUSE_MOVE.original()(map_view as *const u32, flags, x, y) };
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };

    let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
    if mode_is_active(bulldozer) {
        mode_mouse_move(bulldozer, flags, x, y);
        return 0;
    }
    if get_from_memory::<u8>(map_view + MAPVIEW_SNAKING) != 0 {
        fences_and_habitats::do_snake(map_view, x, y);
        return 0;
    }
    let terraform: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
    if mode_is_active(terraform) {
        mode_mouse_move(terraform, flags, x, y);
        return 0;
    }
    if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_MODE) != 0 {
        return 0;
    }
    let assign: u32 = get_from_memory(map_view + MAPVIEW_ASSIGN_MODE);
    if mode_is_active(assign) {
        mode_mouse_move(assign, flags, x, y);
        return 0;
    }

    if count_temp_entities(map_view) < 1 {
        let tank_height: u32 = get_from_memory(map_view + MAPVIEW_TANK_HEIGHT_MODE);
        if mode_is_active(tank_height) {
            mode_mouse_move(tank_height, flags, x, y);
        }
        return 0;
    }

    let dx = x - screen_pos[0];
    let dy = y - screen_pos[1];
    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
    let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
    let last_node: u32 = get_from_memory(head + 4);
    let temp_entry: u32 = get_from_memory(last_node + 8);
    let virt = [get_from_memory::<i32>(map + 0x14) + dx, get_from_memory::<i32>(map + 0x18) + dy, 0];
    let mut world = bfmap::virtual_to_world(map, virt);
    save_to_memory::<u8>(temp_entry + 0xd, 0);

    let temp_ent: u32 = get_from_memory(temp_entry + 0x10);
    if (temp_ent != 0 && entity_is(temp_ent, CAST_GUEST_RVA)) || placement_preview::is_object_surface_placement(temp_ent) {
        let mut surface_pos = [0i32; 3];
        let base_tile = placement_checks::get_base_tile_under_water_surface(
            map_view,
            surface_pos.as_mut_ptr() as u32,
            x,
            y,
        );
        if base_tile != 0 {
            let mut hab = habitat_at_tile(base_tile);
            if hab != 0 {
                let is_tank: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hab, 0x20) };
                if !low_byte_bool(unsafe { is_tank(hab) }) {
                    hab = 0;
                }
            }
            let water_level: i32 = get_from_memory(hab + TANK_WATER_LEVEL);
            world = [surface_pos[0], surface_pos[1], surface_pos[2].wrapping_add(water_level << 4)];
            save_to_memory::<u8>(temp_entry + 0xd, 1);
        }
    }

    placement_preview::set_entity_position(map_view, temp_entry, world[0], world[1], world[2], true);

    if get_from_memory::<u8>(temp_entry + 0xb) != 0 {
        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
        let virt2 = [get_from_memory::<i32>(map + 0x14) + dx, get_from_memory::<i32>(map + 0x18) + dy, 0];
        let world2 = bfmap::virtual_to_world(map, virt2);
        let tx = world2[0] / 64;
        let ty = world2[1] / 64;
        let sel_min_x: i32 = get_from_memory(map + 0x1c);
        let sel_min_y: i32 = get_from_memory(map + 0x20);
        let sel_max_x: i32 = get_from_memory(map + 0x24);
        let span = sel_max_x - sel_min_x;
        let mut half = span / 2;
        if span % 2 == 0 {
            half -= 1;
        }
        if tx != sel_min_x + half || ty != sel_min_y + half {
            bfmap::sizing::set_selection(map, tx, ty, 1);
        }
    }
    0
}

/// `ZTMapView::handleLeftButtonDown` (`0x004d83d7`): clears the drag list, dispatches to the active edit mode
/// or tank-height hit test when no placement preview is active, or begins a fence/path snake drag.
pub(crate) fn handle_left_button_down(map_view: u32, flags: u32, x: i32, y: i32) -> u32 {
    unsafe { UICONTROL_HANDLE_LEFT_BUTTON_DOWN.original()(map_view as *const u32, flags, x, y) };
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(map_view as *const u32, screen_pos.as_mut_ptr()) };

    let mut help_id: i32 = 0;
    save_to_memory::<u8>(map_view + MAPVIEW_UNDO_FLAG, 1);

    // Clear the 0x10-byte-node circular list at +0x510.
    let list_head: u32 = get_from_memory(map_view + MAPVIEW_DRAG_LIST_HEAD);
    let mut node: u32 = get_from_memory(list_head);
    while node != list_head {
        let next: u32 = get_from_memory(node);
        if node != 0 {
            vanilla_pool::free(node, 0x10);
        }
        node = next;
    }
    let list_head: u32 = get_from_memory(map_view + MAPVIEW_DRAG_LIST_HEAD);
    save_to_memory::<u32>(list_head, list_head);
    save_to_memory::<u32>(list_head + 4, list_head);

    if count_temp_entities(map_view) < 1 {
        let terraform: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
        let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
        if mode_is_active(terraform) && !mode_is_active(bulldozer) {
            mode_lbutton_down(terraform, flags, x, y);
        } else if mode_is_active(bulldozer) {
            help_id = 0x434;
            mode_lbutton_down(bulldozer, flags, x, y);
        } else {
            let assign: u32 = get_from_memory(map_view + MAPVIEW_ASSIGN_MODE);
            if mode_is_active(assign) {
                mode_lbutton_down(assign, flags, x, y);
            } else {
                let mut fence: u32 = get_from_memory(map_view + MAPVIEW_HOVER_FENCE);
                if fence == 0 || !entity_is(fence, CAST_FENCE_RVA) {
                    fence = 0;
                }
                let tank_height: u32 = get_from_memory(map_view + MAPVIEW_TANK_HEIGHT_MODE);
                if crate::ztmapview::tank_height_mode::check_hit_test(tank_height, fence) {
                    let subtype_ptr: u32 = get_from_memory(get_from_memory::<u32>(fence + ENTITY_TYPE) + 0xa4);
                    if get_from_memory::<u8>(subtype_ptr) != b'g' {
                        save_to_memory::<u32>(tank_height + 8, fence);
                        let activate: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(tank_height, 0x0) };
                        unsafe { activate(tank_height) };
                        mode_lbutton_down(tank_height, flags, x, y);
                    }
                }
            }
        }
    } else {
        let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
        let first_temp: u32 = get_from_memory(get_from_memory::<u32>(head) + 8);
        let entity_type: u32 = get_from_memory(get_from_memory::<u32>(first_temp + 0x10) + ENTITY_TYPE);
        if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_MODE) == 0
            && (get_from_memory::<u8>(first_temp + 0xb) != 0 || get_from_memory::<u8>(first_temp + 0xa) != 0)
        {
            save_to_memory::<u8>(map_view + MAPVIEW_SNAKING, 1);
            let is_fence_snake: u8 = get_from_memory(first_temp + 0xb);
            save_to_memory::<u8>(map_view + MAPVIEW_FENCE_SNAKING, is_fence_snake);
            if is_fence_snake == 0 {
                help_id = 0x436;
            } else {
                help_id = 0x435;
                save_to_memory::<u8>(map_view + MAPVIEW_HIGHLIGHT_MAP_FLAG, 0);
                if (get_from_memory::<u32>(map_view + MAPVIEW_FLAGS) >> 2) & 1 != 0 {
                    let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                    save_to_memory::<u8>(map + 0x34, 0);
                }
            }
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            save_to_memory::<u32>(map_view + MAPVIEW_SNAKE_TYPE, entity_type);
            let virt = [
                get_from_memory::<i32>(map + 0x14) + (x - screen_pos[0]),
                get_from_memory::<i32>(map + 0x18) + (y - screen_pos[1]),
                0,
            ];
            let world = bfmap::virtual_to_world(map, virt);
            let mut z = world[2];
            if z < 0 {
                z -= 15;
            }
            let mut start_x = world[0] / 64;
            let mut start_y = world[1] / 64;
            let tz = z / 16;
            let cur_x = start_x;
            let cur_y = start_y;
            if is_fence_snake != 0 {
                let cam_rot: i32 = get_from_memory(map_view + MAPVIEW_CAMERA_ROT);
                if cam_rot == 4 {
                    start_y += 1;
                }
                if cam_rot == 2 {
                    start_x += 1;
                }
            }
            save_to_memory::<[i32; 3]>(map_view + MAPVIEW_SNAKE_START, [start_x, start_y, tz]);
            save_to_memory::<[i32; 3]>(map_view + MAPVIEW_SNAKE_CUR, [cur_x, cur_y, tz]);
            bfmap::sizing::set_selection(map, cur_x, cur_y, 1);
            save_to_memory::<u8>(map_view + MAPVIEW_SNAKE_AXIS, 0);
            unsafe { USE_CURSOR.original()(map_view as *const u32, 2) };
        }
    }

    let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
    if get_from_memory::<u8>(map_view + MAPVIEW_SHOW_HELP_FLAG) != 0 || mode_is_active(bulldozer) {
        unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), help_id, true) };
        save_to_memory::<u8>(map_view + MAPVIEW_SHOW_HELP_FLAG, 0);
    } else if help_id > 0 {
        unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), 0, true) };
    }
    0
}

/// `ZTMapView::handleLeftButtonUp` (`0x004d8533`, subsuming compiler hot/cold split tails `0x0048cc9d` and
/// `0x005e7db0`): dispatches mode release, selects/picks up entities, or commits placement/gate replacement.
pub(crate) fn handle_left_button_up(map_view: u32, flags: u32, x: i32, y: i32) -> u32 {
    unsafe { UICONTROL_HANDLE_LEFT_BUTTON_UP.original()(map_view as *const u32, flags, x, y) };
    let base = get_module_base("zoo.exe") as u32;

    if count_temp_entities(map_view) < 1 {
        let terraform: u32 = get_from_memory(map_view + MAPVIEW_TERRAFORM_MODE);
        if mode_is_active(terraform) {
            let is_dragging: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(terraform, 0x40) };
            if low_byte_bool(unsafe { is_dragging(terraform) }) {
                mode_lbutton_up(terraform, flags, x, y);
                return 0;
            }
        }
        let bulldozer: u32 = get_from_memory(map_view + MAPVIEW_BULLDOZER_MODE);
        if mode_is_active(bulldozer) {
            mode_lbutton_up(bulldozer, flags, x, y);
            return 0;
        }
        let assign: u32 = get_from_memory(map_view + MAPVIEW_ASSIGN_MODE);
        if mode_is_active(assign) {
            mode_lbutton_up(assign, flags, x, y);
            return 0;
        }
        let tank_height: u32 = get_from_memory(map_view + MAPVIEW_TANK_HEIGHT_MODE);
        if mode_is_active(tank_height) {
            mode_lbutton_up(tank_height, flags, x, y);
            return 0;
        }

        let hl: u32 = get_from_memory(map_view + MAPVIEW_HIGHLIGHTED);
        if hl != 0 {
            let tid = type_id(get_from_memory(hl + ENTITY_TYPE));
            if tid == ZOO_ENTRANCE_ID_1 || tid == ZOO_ENTRANCE_ID_2 || tid == ZOO_ENTRANCE_ID_3 {
                let radio_set = bfuimgr::get_element(0x401);
                if radio_set == 0 {
                    return 0;
                }
                let btn = bfuimgr::get_element(0x3f6);
                if btn == 0 {
                    return 0;
                }
                if (get_from_memory::<u32>(btn + 0x7c) >> 3) & 1 == 0 {
                    ui_leaves::select_radio_button(radio_set, btn);
                    let select_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(btn, 0x50) };
                    let activate_fn: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(btn, 0xa4) };
                    unsafe {
                        select_fn(btn);
                        activate_fn(btn);
                    }
                }
                return 0;
            }
            if tid == HELI_STAFF_TYPE_ID {
                if !entity_is(hl, CAST_HELICOPTER_RVA) {
                    return 0;
                }
                let base_id: i32 = get_from_memory(hl + crate::zthelicopter::heli_offsets::HELIBASE);
                let helibase = if base_id == 0 {
                    0
                } else {
                    let world = globals().ztworldmgr_ptr() as u32;
                    let get_ent: unsafe extern "thiscall" fn(u32, i32, u8) -> u32 = unsafe { virtual_method(world, 0x24) };
                    let ent = unsafe { get_ent(world, base_id, 1) };
                    if ent != 0 && entity_is(ent, CAST_BUILDING_RVA) {
                        ent
                    } else {
                        0
                    }
                };
                let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
                if sel == 0 || sel != helibase {
                    selection::set_selected_entity(map_view, helibase, true);
                } else {
                    selection::set_selected_entity(map_view, 0, true);
                }
                return 0;
            }
            if tid == HELI_PAD_TYPE_ID {
                let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
                if sel == 0 || sel != hl {
                    selection::set_selected_entity(map_view, hl, true);
                } else {
                    selection::set_selected_entity(map_view, 0, true);
                }
                return 0;
            }
        }

        let sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
        if sel != 0 && hl == sel && get_from_memory::<u8>(get_from_memory::<u32>(sel + ENTITY_TYPE) + 0x55) != 0 {
            selection::pick_up_selected_entity(map_view);
            return 0;
        }

        if hl != 0 {
            let can_select: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hl, 0xa4) };
            if !low_byte_bool(unsafe { can_select(hl) }) {
                if hl != sel {
                    selection::set_selected_entity(map_view, 0, true);
                }
                return 0;
            }
        }

        selection::set_selected_entity(map_view, hl, true);
        let new_sel: u32 = get_from_memory(map_view + MAPVIEW_SELECTED);
        if new_sel != 0 {
            let etype: u32 = get_from_memory(new_sel + ENTITY_TYPE);
            if etype != 0 && !(is_cast_class(etype, CAST_ANIMAL_RVA) && get_from_memory::<u8>(new_sel + crate::ztanimal::animal_offsets::EGG) != 0) {
                let sound = unsafe { bfentitytype::find_sound(etype, base + PLACESOUND_RVA) };
                if sound != 0 {
                    let play: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(sound, 0x2c) };
                    unsafe { play(sound) };
                }
            }
        }
        return 0;
    }

    let skip_up: u8 = get_from_memory(map_view + MAPVIEW_SKIP_NEXT_UP);
    save_to_memory::<u8>(map_view + MAPVIEW_CANCEL_AND_UNDO, 0);
    if skip_up == 1 {
        save_to_memory::<u8>(map_view + MAPVIEW_SKIP_NEXT_UP, 0);
    } else {
        let mut any_placed = false;
        if get_from_memory::<u8>(map_view + MAPVIEW_SNAKING) != 0 {
            unsafe { DISPLAY_HELP_0.original()(bfuimgr_ptr(), 0, true) };
        }

        let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
        let first_temp: u32 = get_from_memory(get_from_memory::<u32>(head) + 8);
        let first_type: u32 = get_from_memory(get_from_memory::<u32>(first_temp + 0x10) + ENTITY_TYPE);
        let mut last_placed_pos = [0i32; 3];

        if get_from_memory::<u8>(map_view + MAPVIEW_FENCE_SNAKING) != 0 {
            save_to_memory::<u8>(map_view + MAPVIEW_HIGHLIGHT_MAP_FLAG, 1);
            if (get_from_memory::<u32>(map_view + MAPVIEW_FLAGS) >> 2) & 1 != 0 {
                let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                save_to_memory::<u8>(map + 0x34, 1);
            }
            fences_and_habitats::set_tank_wall_snake_order(map_view);
        }
        if get_from_memory::<u8>(map_view + MAPVIEW_SNAKING) == 1
            && get_from_memory::<u8>(map_view + MAPVIEW_FENCE_SNAKING) == 0
        {
            let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
            bfmap::clear_tile_terrain(map, true);
        }

        save_to_memory::<u8>(map_view + MAPVIEW_SNAKING, 0);
        save_to_memory::<u8>(map_view + MAPVIEW_FENCE_SNAKING, 0);

        let mut hired_staff = false;
        let mut placed_egg = false;
        let mut last_entity = 0u32;
        let game_mgr = globals().ztgamemgr_ptr() as u32;

        let mut node: u32 = get_from_memory(get_from_memory::<u32>(map_view + MAPVIEW_TEMP_ENTITY_HEAD));
        while node != get_from_memory::<u32>(map_view + MAPVIEW_TEMP_ENTITY_HEAD) {
            let item: u32 = get_from_memory(node + 8);
            let mut next_node: u32 = get_from_memory(node);
            last_entity = get_from_memory(item + 0x10);

            if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_MODE) == 0 {
                let valid = get_from_memory::<u8>(item + 8) != 0;
                let cost: f32 = get_from_memory(item + 4);
                let cash: f32 = get_from_memory(game_mgr + 0xc);
                let can_afford = cost <= 0.0 || cost <= cash;

                if valid && can_afford {
                    unsafe { USE_CURSOR.original()(map_view as *const u32, 1) };
                    let ent: u32 = get_from_memory(item + 0x10);
                    if get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) == 0
                        && entity_is(ent, CAST_STAFF_RVA)
                    {
                        hired_staff = true;
                    }
                    let placed = place_entity::place_entity_on_map(map_view, ent, cost, false);
                    if placed != 0 {
                        any_placed = true;
                        last_placed_pos = get_from_memory(placed + ENTITY_WORLD_POS);
                        save_to_memory::<u32>(item + 0x10, 0);
                        if entity_is(placed, CAST_ANIMAL_RVA) && get_from_memory::<u8>(placed + crate::ztanimal::animal_offsets::EGG) != 0 {
                            placed_egg = true;
                        }
                    }
                } else {
                    let msg_id = if valid && !can_afford {
                        Some(0x2712u32)
                    } else {
                        let explicit: u32 = get_from_memory(item + 0x14);
                        if explicit != 0 {
                            Some(explicit)
                        } else {
                            let ent: u32 = get_from_memory(item + 0x10);
                            let tile = unsafe { geometry::get_tile(ent) };
                            if !valid && !bftile::is_in_zoo(tile, false) {
                                Some(0x2847u32)
                            } else {
                                match ZTMapView::check_tank_placement(ent, tile) {
                                    Err(reason) => Some(if reason == ErrorStringId::UnknownError { 0 } else { reason as u32 }),
                                    Ok(()) => {
                                        let water_only: unsafe extern "thiscall" fn(u32) -> u32 =
                                            unsafe { virtual_method(ent, 0xc0) };
                                        if low_byte_bool(unsafe { water_only(ent) }) {
                                            let t = unsafe { geometry::get_tile(ent) };
                                            if (get_from_memory::<u8>(t + 0x83) & 3) == 0 {
                                                Some(0x2944u32)
                                            } else {
                                                None
                                            }
                                        } else {
                                            None
                                        }
                                    }
                                }
                            }
                        }
                    };
                    if let Some(id) = msg_id {
                        unsafe {
                            DISPLAY_MESSAGE_0.hooked()(
                                bfuimgr_ptr(),
                                id,
                                5,
                                std::ptr::null(),
                                std::ptr::null(),
                                true,
                                false,
                            );
                        }
                    }
                }
            } else if get_from_memory::<u32>(map_view + MAPVIEW_PLACE_GATE_TARGET) != 0 {
                let cost: f32 = get_from_memory(item + 4);
                let cash: f32 = get_from_memory(game_mgr + 0xc);
                if !(cost <= 0.0 || cost <= cash) {
                    unsafe {
                        DISPLAY_MESSAGE_0.hooked()(
                            bfuimgr_ptr(),
                            0x2712,
                            5,
                            std::ptr::null(),
                            std::ptr::null(),
                            true,
                            false,
                        );
                    }
                } else {
                    let ent: u32 = get_from_memory(item + 0x10);
                    let tile = unsafe { geometry::get_tile(ent) };
                    let rot: u32 = get_from_memory(ent + ENTITY_ROTATION);
                    let target_fence = tile_fence_at_rot(tile, rot);
                    let mut hab = habitat_at_tile(tile);
                    if get_from_memory::<u8>(hab + 0x2c) != 0 {
                        let map: u32 = get_from_memory(map_view + MAPVIEW_MAP);
                        let nb = bfmap::get_neighbor(map, tile, rot);
                        hab = habitat_at_tile(nb);
                    }
                    let old_gate_rot: i32 = get_from_memory(hab + 0x90);
                    let old_gate = if old_gate_rot == -1 {
                        0
                    } else {
                        let gate_tile: u32 = get_from_memory(hab + 0x8c);
                        tile_fence_at_rot(gate_tile, old_gate_rot as u32)
                    };
                    if old_gate != target_fence {
                        undo_buffer::clear_undo_actions(map_view, 1);
                        if old_gate != 0 {
                            ZTHabitatMgr::replace_gate_with_fence(old_gate);
                            let create_name: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(old_gate, 0x20) };
                            unsafe { create_name(old_gate) };
                        }
                        globals().zthabitatmgr().replace_fence_with_gate(target_fence);
                        save_to_memory::<u32>(hab + 0x8c, tile);
                        save_to_memory::<u32>(hab + 0x90, rot);
                        let new_gate = tile_fence_at_rot(tile, rot);
                        let set_name: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(new_gate, 0x1c) };
                        unsafe { set_name(new_gate, hab + 0x154) };
                        any_placed = true;
                        let status = unsafe { ref_from_memory::<ZooStatus>(game_mgr + 0x10) };
                        status.spend_construction(cost);
                        globals().ztgamemgr().subtract_cash(cost);
                        placement_preview::set_temp_entity(map_view, 0, 0, false, true, true);
                        next_node = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
                    }
                }
            }

            if get_from_memory::<u8>(map_view + MAPVIEW_CANCEL_AND_UNDO) != 0
                || next_node == get_from_memory::<u32>(map_view + MAPVIEW_TEMP_ENTITY_HEAD)
            {
                break;
            }
            node = next_node;
        }

        if any_placed {
            let played_custom = if first_type != 0 && !placed_egg {
                let snd = unsafe { bfentitytype::find_sound(first_type, base + PLACESOUND_RVA) };
                if snd != 0 {
                    let play: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(snd, 0x2c) };
                    unsafe { play(snd) };
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if !played_custom {
                unsafe { PLAY_SOUND.original()(bfuimgr_ptr(), 5) };
            }

            if first_type != 0
                && is_cast_class(first_type, CAST_SCENERY_RVA)
                && get_from_memory::<u8>(first_type + SCENERY_TYPE_AUTOROTATE) != 0
            {
                let next_rot = get_from_memory::<i32>(map_view + MAPVIEW_AUTO_ROT) + 1;
                save_to_memory::<i32>(map_view + MAPVIEW_AUTO_ROT, if next_rot > 3 { 0 } else { next_rot });
            }

            if get_from_memory::<u8>(map_view + MAPVIEW_PLACE_GATE_MODE) == 0
                && get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) == 0
            {
                let animal_type = if first_type != 0 && is_cast_class(first_type, CAST_ANIMAL_RVA) {
                    first_type
                } else {
                    0
                };
                if get_from_memory::<u8>(base + NON_EGG_KLUDGE_RVA) == 0
                    && animal_type != 0
                    && get_from_memory::<u8>(animal_type + ANIMAL_TYPE_LAYS_EGGS) != 0
                {
                    let mut young_str = [0u32; 3];
                    let y_bytes = b"y";
                    vanilla_string::construct_range(
                        young_str.as_mut_ptr() as u32,
                        y_bytes.as_ptr() as u32,
                        y_bytes.as_ptr() as u32 + 1,
                    );
                    let mut out_vec = [0u32; 3];
                    let world = globals().ztworldmgr_ptr() as u32;
                    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(first_type, 0x14) };
                    let class_str = unsafe { get_class(first_type) };
                    let find_types: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32) =
                        unsafe { virtual_method(world, 0x14) };
                    unsafe {
                        find_types(
                            world,
                            out_vec.as_mut_ptr() as u32,
                            class_str,
                            first_type + 0x98,
                            young_str.as_ptr() as u32,
                        );
                    }
                    if (out_vec[1].wrapping_sub(out_vec[0]) & 0xffff_fffc) != 0 {
                        let young_type: u32 = get_from_memory(out_vec[0]);
                        let create_fn: unsafe extern "thiscall" fn(u32, u8) -> u32 =
                            unsafe { virtual_method(young_type, 0x24) };
                        let young_animal = unsafe { create_fn(young_type, 0) };
                        if last_entity != 0 {
                            vanilla_string::assign(young_animal + crate::ztanimal::animal_offsets::GENDER_TEXT, last_entity + crate::ztanimal::animal_offsets::GENDER_TEXT);
                        }
                        ZTAnimal(young_animal).set_egg(true);
                        placement_preview::set_temp_entity(
                            map_view,
                            young_animal,
                            last_placed_pos.as_ptr() as u32,
                            false,
                            true,
                            true,
                        );
                    }
                    if out_vec[0] != 0 {
                        let cap_bytes = ((out_vec[2].wrapping_sub(out_vec[0]) as i32) >> 2) << 2;
                        vanilla_pool::free(out_vec[0], cap_bytes as u32);
                    }
                    if young_str[0] != 0 {
                        vanilla_pool::free(young_str[0], young_str[2].wrapping_sub(young_str[0]));
                    }
                } else {
                    let create_fn: unsafe extern "thiscall" fn(u32, u8) -> u32 =
                        unsafe { virtual_method(first_type, 0x24) };
                    let next_ent = unsafe { create_fn(first_type, 0) };
                    placement_preview::set_temp_entity(
                        map_view,
                        next_ent,
                        last_placed_pos.as_ptr() as u32,
                        false,
                        true,
                        true,
                    );
                }
            }

            if get_from_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY) != 0 {
                save_to_memory::<u8>(map_view + MAPVIEW_IS_MOVING_ENTITY, 0);
                placement_preview::set_temp_entity(map_view, 0, 0, false, true, true);
                unsafe { USE_CURSOR.original()(map_view as *const u32, 0) };
            }

            if hired_staff {
                crate::ztui_panels::randomize_sex();
            }
        } else {
            unsafe { PLAY_SOUND.original()(bfuimgr_ptr(), 6) };
            if count_temp_entities(map_view) > 1 {
                let cur_temp = temp_entities::get_temp_entity(map_view);
                let pos: [i32; 3] = get_from_memory(cur_temp + ENTITY_WORLD_POS);
                let create_fn: unsafe extern "thiscall" fn(u32, u8) -> u32 =
                    unsafe { virtual_method(first_type, 0x24) };
                let fresh = unsafe { create_fn(first_type, 0) };
                placement_preview::set_temp_entity(map_view, fresh, pos.as_ptr() as u32, false, true, true);
            }
        }
    }

    if get_from_memory::<u8>(map_view + MAPVIEW_CANCEL_AND_UNDO) != 0 {
        undo_last_action::undo_last_action(map_view);
    }
    0
}

/// `ZTMapView::handleRightButtonUp` (`0x004f96fd`): cancels the current operation and clears any amphibious or
/// show-neighbor habitat highlights.
pub(crate) fn handle_right_button_up(map_view: u32, _flags: u32, _x: i32, _y: i32) -> u32 {
    selection::cancel_current_operation(map_view, 0);
    let amph_hab: u32 = get_from_memory(map_view + MAPVIEW_AMPH_HILITE_HAB);
    if amph_hab != 0 {
        unsafe { ref_from_memory::<ZTHabitat>(amph_hab) }.hilite_amphibious_neighbors(false);
        save_to_memory::<u32>(map_view + MAPVIEW_AMPH_HILITE_HAB, 0);
    }
    let show_hab: u32 = get_from_memory(map_view + MAPVIEW_SHOW_HILITE_HAB);
    if show_hab != 0 {
        unsafe { ref_from_memory::<ZTHabitat>(show_hab) }.hilite_show_neighbors(false);
        save_to_memory::<u32>(map_view + MAPVIEW_SHOW_HILITE_HAB, 0);
    }
    0
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(HANDLE_MOUSE_MOVE)]
    unsafe extern "thiscall" fn handle_mouse_move_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_mouse_move(this as u32, flags, x, y)
    }

    #[detour(HANDLE_LEFT_BUTTON_DOWN)]
    unsafe extern "thiscall" fn handle_left_button_down_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_left_button_down(this as u32, flags, x, y)
    }

    #[detour(HANDLE_LEFT_BUTTON_UP)]
    unsafe extern "thiscall" fn handle_left_button_up_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_left_button_up(this as u32, flags, x, y)
    }

    #[detour(HANDLE_RIGHT_BUTTON_UP)]
    unsafe extern "thiscall" fn handle_right_button_up_detour(this: *const u32, flags: u32, x: i32, y: i32) -> u32 {
        handle_right_button_up(this as u32, flags, x, y)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview map_clicks detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
