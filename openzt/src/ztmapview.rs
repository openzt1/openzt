use core::fmt;
use num_enum::FromPrimitive;
use openzt_detour_macro::detour_mod;
use tracing::info;

use crate::bfentity::geometry;
use crate::globals::{get_module_base, globals};
use crate::util::{get_from_memory, low_byte_bool, ref_from_memory, virtual_method, MemAddr};
use crate::zthabitatmgr::ZTHabitat;
use glam::i32::IVec3;

// 0049ccc3
// void __thiscall BFUIMgr::displayMessage(void *this,uint param_1,int param_2,BFTile *param_3,BFEntity *param_4,bool param_5, bool param_6)

// #[derive(Debug, PartialEq, Eq, FromPrimitive, Clone)]
// #[repr(u32)]
// pub enum ZTEntityTypeClass {
//     Animal = 0x630268,
//     Ambient = 0x62e1e8,
//     Guest = 0x62e330,
//     Fences = 0x63034c,
//     TourGuide = 0x62e8ac,
//     Building = 0x6307e4,
//     Scenery = 0x6303f4,
//     Food = 0x630544,
//     TankFilter = 0x630694,
//     Path = 0x63049c,
//     Rubble = 0x63073c,
//     TankWall = 0x6305ec,
//     Keeper = 0x62e7d8,
//     MaintenanceWorker = 0x62e704,
//     Drt = 0x62e980,
//     #[num_enum(default)]
//     Unknown = 0x0,
// }

// TODO: Impl Store for this, create own macro that ignores the padding OR type alias for the padding with a nop impl of Store
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct BFTile {
    /// Pointer to the sentinel node of this tile's own occupant list - the exact same
    /// [`crate::zthabitatmgr::TileListNode`] shape/pool `ZTHabitat::owned_tiles_ptr` (`+0x40`) uses, one
    /// level more nested ("everything currently standing on this tile" vs. "every tile a habitat owns").
    /// Confirmed directly against `ZTHabitat_resetUnitAI.asm` (`MOV EAX, dword ptr [EDI]` where `EDI` is
    /// the tile pointer, then walked identically to `owned_tiles_ptr`, calling vtable slot `+0x100` on
    /// each occupant's own payload) - see `ZTHabitat::reset_unit_ai`.
    pub(crate) unit_list_ptr: u32,
    /// The first three of the tile's four entity slots (`0x4..0x10`): the entities standing on its quadrants, one word
    /// each; the fourth is [`Self::entity_ptr`].
    pub(crate) quadrant_entities: [u32; 3],
    pub entity_ptr: u32, // 0x10 Pointer to the entity on this tile, if any
    pub north_fence: u32, // 0x14 Change to &ZTFence when that type exists
    pub east_fence: u32,  // 0x18
    pub south_fence: u32, // 0x1c
    pub west_fence: u32,  // 0x20
    padding_2: [u8; 0x34 - 0x24],
    pub pos: IVec3, // 0x034 + 0xc
    padding_3: [u8; 0x40],
    unknown_byte_1: u8,     // 0x080
    pub unknown_byte_2: u8, // 0x081
    /// `0x082`: two bits per edge direction, the cliff state the unit methods test.
    pub(crate) cliff_bits: u8,
    /// `0x083`: bits `0x3` mark water, bit `0x8` a walkable tile.
    pub(crate) terrain_flags: u8,
    unknown_byte_5: u8,     // 0x084
    /// `0x085`: bit `0x20` marks a ramp / tank tile.
    pub(crate) habitat_flags: u8,
    padding_4: [u8; 0x6],   // Full size 0x8c
}

const _: () = assert!(std::mem::size_of::<BFTile>() == 0x8c);
const _: () = assert!(std::mem::offset_of!(BFTile, entity_ptr) == 0x10);
const _: () = assert!(std::mem::offset_of!(BFTile, north_fence) == 0x14);
const _: () = assert!(std::mem::offset_of!(BFTile, pos) == 0x34);
const _: () = assert!(std::mem::offset_of!(BFTile, cliff_bits) == 0x82);
const _: () = assert!(std::mem::offset_of!(BFTile, terrain_flags) == 0x83);
const _: () = assert!(std::mem::offset_of!(BFTile, habitat_flags) == 0x85);

impl PartialEq for BFTile {
    fn eq(&self, other: &Self) -> bool {
        self.pos.x == other.pos.x && self.pos.y == other.pos.y
    }
}

impl fmt::Display for BFTile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BFTile {{ x: {}, y: {} }}", self.pos.x, self.pos.y)
    }
}

impl BFTile {
    pub fn new(pos: IVec3, unknown_byte_2: u8) -> Self {
        BFTile {
            unit_list_ptr: 0,
            quadrant_entities: [0; 3],
            entity_ptr: 0,
            north_fence: 0,
            east_fence: 0,
            south_fence: 0,
            west_fence: 0,
            padding_2: [0; 0x10],
            pos,
            padding_3: [0; 0x40],
            unknown_byte_1: 0,
            unknown_byte_2,
            cliff_bits: 0,
            terrain_flags: 0,
            unknown_byte_5: 0,
            habitat_flags: 0,
            padding_4: [0; 0x6],
        }
    }

    pub fn get_local_elevation(&self, pos: IVec3) -> i32 {
        // Helper function to perform integer division by 64
        // Equivalent to: 16 * val / 64
        fn scale_and_divide(val: i32) -> i32 {
            16 * val / 64
        }

        let x = pos.x;
        let y = pos.y;

        match self.unknown_byte_2 {
            0x1 => {
                if 64 - x > y {
                    // LABEL_12: return 16 * (-x) / 64 - 16 * y / 64
                    scale_and_divide(-x) - scale_and_divide(y)
                } else {
                    -16
                }
            }

            0x4 => {
                if x >= y {
                    0
                } else {
                    scale_and_divide(y) - scale_and_divide(x)
                }
            }

            0x5 => scale_and_divide(-x),

            0x10 => {
                if 64 - x >= y {
                    0
                } else {
                    scale_and_divide(y) + scale_and_divide(x) - 16
                }
            }

            0x11 => {
                if 64 - x <= y {
                    scale_and_divide(y) + scale_and_divide(x) - 32
                } else {
                    // LABEL_12: return 16 * (-x) / 64 - 16 * y / 64
                    scale_and_divide(-x) - scale_and_divide(y)
                }
            }

            0x14 => scale_and_divide(y),

            0x15 => {
                if x <= y {
                    0
                } else {
                    scale_and_divide(y) - scale_and_divide(x)
                }
            }

            0x19 => scale_and_divide(y) - scale_and_divide(x),

            0x40 => {
                if x <= y {
                    0
                } else {
                    // LABEL_17: return 16 * x / 64 - 16 * y / 64
                    scale_and_divide(x) - scale_and_divide(y)
                }
            }

            0x41 => scale_and_divide(-y),

            0x44 => {
                if x >= y {
                    // LABEL_17: return 16 * x / 64 - 16 * y / 64
                    scale_and_divide(x) - scale_and_divide(y)
                } else {
                    scale_and_divide(y) - scale_and_divide(x)
                }
            }

            0x45 => {
                if 64 - x >= y {
                    0
                } else {
                    scale_and_divide(-x) - scale_and_divide(y) + 16
                }
            }

            0x46 => scale_and_divide(-x) - scale_and_divide(y),

            0x50 => scale_and_divide(x),

            0x51 => {
                if x >= y {
                    0
                } else {
                    // LABEL_17: return 16 * x / 64 - 16 * y / 64
                    scale_and_divide(x) - scale_and_divide(y)
                }
            }

            0x54 => {
                if 64 - x > y {
                    scale_and_divide(x) + scale_and_divide(y)
                } else {
                    16
                }
            }

            0x64 => scale_and_divide(x) + scale_and_divide(y), // Note: was 100 in original, but 0x64 = 100

            0x91 => scale_and_divide(x) - scale_and_divide(y),

            _ => 0,
        }
    }
}

#[detour_mod]
pub mod zoo_ztmapview {
    use crate::util::get_from_memory;
    use crate::ztmapview::BFTile;
    use glam::i32::IVec3;
    use openzt_detour::generated::bftile::GET_LOCAL_ELEVATION;

    // use crate::{
    //     bfregistry::{add_to_registry, get_from_registry},
    //     util::{get_from_memory, get_string_from_memory},
    // };

    // #[hook(unsafe extern "thiscall" BFUIMgr_display_message, offset = 0x0009ccc3)]
    // fn prt_get(_this_prt: u32, param_1: u32, param_2: i32, param_3: u32, param_4: u32, param_5: bool, param_6: bool) {
    //     info!("BFUIMgr::displayMessage called with params: {}, {}, {}, {}, {}, {}", param_1, param_2, param_3, param_4, param_5, param_6);
    //     unsafe { BFUIMgr_display_message.call(_this_prt, param_1, param_2, param_3, param_4, param_5, param_6) };
    // }

    // 0040f24d int __thiscall OOAnalyzer::BFTile::getLocalElevation(BFTile *this,BFPos *param_1)
    #[detour(GET_LOCAL_ELEVATION)]
    unsafe extern "thiscall" fn get_local_elevation(_this: *const u32, pos: *const IVec3) -> i32 {
        let tile = get_from_memory::<BFTile>(_this);
        let pos_vec = get_from_memory::<IVec3>(pos as u32);
        tile.get_local_elevation(pos_vec)
    }
}

pub fn init() {
    if let Err(e) = unsafe { zoo_ztmapview::init_detours() } {
        info!("Error initialising zoo_ztmapview detours: {}", e);
    };
    tank_placement::init();
    undo_buffer::init();
    temp_entities::init();
    selection::init();
    removal::init();
    placement_checks::init();
    placement_preview::init();
    fences_and_habitats::init();
    map_clicks::init();
    terraform_mode::init();
    bulldozer_mode::init();
    assign_habitat_mode::init();
    tank_height_mode::init();
    tank_modify::init();
}

/// The player's removal: `ZTMapView::removeEntity` (`0x0050a432`), `ZTMapView::removeEntityFromMap` (`0x0050a0b0`),
/// and `ZTMapView::confirmRemove` (`0x0050bf8d`). The bulldozer, the delete key, the panels' sell and fire buttons,
/// a tank merge and the cheats which clear things all go through these.
pub(crate) mod removal {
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
        ztmapview::{fences_and_habitats, selection, temp_entities, undo_buffer},
    };

    /// `ZTMapView::confirmRemove` (`0x0050bf8d`, missing from `generated.rs`).
    pub(crate) use openzt_detour::generated::ztmapview::CONFIRM_REMOVE;

    /// `BFApp::buildString` (`0x0041ca7f`), variadic `cdecl` invoked with one extra `u32` format argument.
    const BUILD_STRING_1: FunctionDef<unsafe extern "cdecl" fn(u32, *mut [u32; 3], u32, u32) -> *mut [u32; 3]> =
        FunctionDef::new(0x0041ca7f);

    /// `ZTUI::habitatinfo::removeSelection` (`0x004a0932`, missing from `generated.rs`).
    use openzt_detour::generated::ztui_habitatinfo::REMOVE_SELECTION;

    /// `ZTMapView::checkMouseOverEntity` (`0x00433b30` / call at `0x005ce08d`: `0x5ce092 + (-0x19a562)` = `0x00433b30`).
    /// Wait: let's verify via `CHECK_MOUSE_OVER_ENTITY` in `generated.rs`!
    const ENTITY_TYPE: u32 = 0x128;
    const ENTITY_ROTATION: u32 = 0x12c;
    const ENTITY_NAME_ID: u32 = 0x108;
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
    const EMPTY_TEXT_RVA: u32 = 0x0023_8084;
    const SCENERY_SLOT_SELL_VALUE: u32 = 0x120;
    const UNIT_SLOT_SELL_VALUE: u32 = 0x2a4;
    const ENTITY_VT_SET_HIGHLIGHT: u32 = 0xd0;
    const ANIMAL_VT_GET_HABITAT: u32 = 0x24c;
    const STAFF_VT_GET_WAGE: u32 = 0x314;
    const TYPE_VT_GET_TYPE_ID: u32 = 0x20;
    const HABITAT_VT_IS_TANK: u32 = 0x20;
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

    fn entity_is(entity: u32, tag_rva: u32) -> bool {
        if entity == 0 {
            return false;
        }
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        entity_type != 0 && is_cast_class(entity_type, tag_rva)
    }

    fn type_id(entity: u32) -> i32 {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        let get_id: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(entity_type, TYPE_VT_GET_TYPE_ID) };
        unsafe { get_id(entity_type) }
    }

    fn set_entity_highlight(entity: u32, enabled: u32, color_ptr: u32) {
        let set_hl: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { virtual_method(entity, ENTITY_VT_SET_HIGHLIGHT) };
        unsafe { set_hl(entity, enabled, color_ptr) };
    }

    fn empty_pool_string() -> (u32, u32, u32) {
        let empty = get_module_base("zoo.exe") as u32 + EMPTY_TEXT_RVA;
        let len = vanilla_string::c_string_bytes(empty).len() as u32;
        undo_buffer::copy_pool_string(empty, empty + len)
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
                if tank != 0 {
                    let is_tank: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(tank, HABITAT_VT_IS_TANK) };
                    if !low_byte_bool(unsafe { is_tank(tank) }) {
                        tank = 0;
                    }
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
}


/// Map-view selection, conflicting-entity tracking, pickup, and cancellation:
/// `ZTMapView::clearConflictingEntities` (`0x0040248a`), `ZTMapView::prepareToDeleteEntity` (`0x0041e145`),
/// `ZTMapView::removeSelectedEntity` (`0x0048d065`), `ZTMapView::setSelectedEntity` (`0x004b2322`, subsuming
/// compiler tail-split `0x0048d0c3`), `ZTMapView::cancelEntityMove` (`0x00443df7`),
/// `ZTMapView::cancelCurrentOperation` (`0x004f9621`), and `ZTMapView::pickUpSelectedEntity` (`0x0046ab75`).
pub(crate) mod selection {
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
        bfentity::{self, orientation},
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
        ztmapview::{placement_preview, removal, temp_entities},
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
    const ENTITY_WORLD_POS: u32 = 0x114;
    const ENTITY_TYPE: u32 = 0x128;
    const ENTITY_ROTATION: u32 = 0x12c;
    const ENTITY_PICKED_UP: u32 = 0x143;
    const ANIMAL_BOXED: u32 = 0x394;
    const ANIMAL_EGG: u32 = 0x395;
    const ANIMAL_NEEDS_BOX: u32 = 0x3a3;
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

    fn entity_is(entity: u32, tag_rva: u32) -> bool {
        if entity == 0 {
            return false;
        }
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        entity_type != 0 && is_cast_class(entity_type, tag_rva)
    }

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
            let is_egg_animal = is_cast_class(etype, CAST_ANIMAL_RVA) && get_from_memory::<u8>(entity + ANIMAL_EGG) != 0;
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
            if get_from_memory::<u8>(entity + ANIMAL_NEEDS_BOX) != 0 {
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

        if animal != 0 && (get_from_memory::<u8>(animal + ANIMAL_BOXED) != 0 || get_from_memory::<u8>(animal + ANIMAL_EGG) != 0) {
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
        let _ = bfentity::geometry::get_tile;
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
}


/// The map view's undo buffer: `ZTMapView::checkUndoBuffer` (`0x004fa68c`), `ZTUndoBuffer::removeAction`
/// (`0x004fa670`), `ZTUndoBuffer::clear` (`0x004f15c8`), `ZTMapView::clearUndoActions` (`0x004f16f0`),
/// `UBEntry::UBEntry` (`0x004f8b35`), `ZTUndoBuffer::addAction` (`0x004f8a1f`), and `ZTMapView::addUndoAction`
/// (`0x005b32de`).
pub(crate) mod undo_buffer {
    use openzt_detour::{
        generated::{
            uielement::SET_TOOLTIP_ID,
            ztmapview::{ADD_UNDO_ACTION, CHECK_UNDO_BUFFER, CLEAR_UNDO_ACTIONS},
            ztundobuffer::{ADD_ACTION, CLEAR, REMOVE_ACTION},
        },
    };
    use openzt_detour_macro::detour_mod;

    use crate::{
        bfuimgr::get_element,
        globals::get_module_base,
        util::{get_from_memory, save_to_memory, virtual_method},
        vanilla_pool, vanilla_string,
    };

    /// `UBEntry::UBEntry` (`0x004f8b35`).
    pub(crate) use openzt_detour::generated::ubentry::CONSTRUCTOR as UB_ENTRY_CTOR;

    /// The undo buffer in the map view, and the list of actions in the buffer.
    const MAPVIEW_UNDO_BUFFER: u32 = 0x374;
    const BUFFER_LOCKED: u32 = 0x4;
    const BUFFER_ACTIONS: u32 = 0x8;
    const BUFFER_PENDING_CLEAR: u32 = 0xc;
    /// An action's list node: its links, kind, entity and vector, and the node's size.
    const ACTION_PREVIOUS: u32 = 0x4;
    const ACTION_KIND: u32 = 0x8;
    const ACTION_ENTITY: u32 = 0xc;
    const ACTION_VECTOR: u32 = 0x38;
    const ACTION_VECTOR_CAPACITY: u32 = 0x40;
    const ACTION_NODE_BYTES: u32 = 0x48;
    /// The kind of action `checkUndoBuffer` drops for a removed entity.
    const PLACEMENT_ACTION: u32 = 1;
    const REMOVAL_ACTION: u32 = 2;
    const ENTITY_VT_DELETING_DTOR: u32 = 0x18;
    const UNDO_BUTTON_ELEMENT: i32 = 0x433;
    /// The undo button's description string and the word cleared with it.
    const BUTTON_TEXT: u32 = 0xc;
    const BUTTON_WORD: u32 = 0x54;
    const EMPTY_TEXT_RVA: u32 = 0x0023_8084;
    const ELEMENT_VT_ENABLE: u32 = 0x68;
    const ELEMENT_VT_DISABLE: u32 = 0x6c;
    const APP_UNDO_DISABLED: u32 = 0x441;

    /// Unlinks the action at `node` and frees its vector and itself.
    fn erase_action(node: u32) {
        let next: u32 = get_from_memory(node);
        let previous: u32 = get_from_memory(node + ACTION_PREVIOUS);
        save_to_memory(previous, next);
        save_to_memory(next + ACTION_PREVIOUS, previous);
        let vector: u32 = get_from_memory(node + ACTION_VECTOR);
        vanilla_pool::free(vector, get_from_memory::<u32>(node + ACTION_VECTOR_CAPACITY).wrapping_sub(vector));
        vanilla_pool::free(node, ACTION_NODE_BYTES);
    }

    /// Allocates a pool-backed copy of the byte range `[begin..end]` with a trailing NUL byte.
    pub(crate) fn copy_pool_string(begin: u32, end: u32) -> (u32, u32, u32) {
        let len = end.wrapping_sub(begin);
        let alloc_bytes = len.wrapping_add(1);
        let dst = crate::std_vectors::allocate(alloc_bytes);
        if (len as i32) > 0 {
            for i in 0..len {
                let byte: u8 = get_from_memory(begin + i);
                save_to_memory(dst + i, byte);
            }
        }
        let dst_end = if (len as i32) > 0 { dst.wrapping_add(len) } else { dst };
        save_to_memory::<u8>(dst_end, 0);
        (dst, dst_end, dst.wrapping_add(alloc_bytes))
    }

    /// `UBEntry::UBEntry` (`0x004f8b35`): constructs an undo buffer entry in place at `this` and frees the
    /// passed-by-value `std::string` (`str_begin..str_cap`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn construct_ub_entry(
        this: u32,
        action: u32,
        entity: u32,
        p3: u32,
        pos_ptr: u32,
        p5: u32,
        p6: u32,
        p7: u32,
        p8: u32,
        p9: u32,
        p10: u32,
        str_begin: u32,
        str_end: u32,
        str_cap: u32,
    ) -> u32 {
        save_to_memory::<u32>(this, action);
        save_to_memory::<u32>(this + 0x04, entity);
        save_to_memory::<u32>(this + 0x08, p3);
        save_to_memory::<u32>(this + 0x0c, 0);
        save_to_memory::<u32>(this + 0x10, 0);
        save_to_memory::<u32>(this + 0x14, 0);
        save_to_memory::<u32>(this + 0x18, p5);
        save_to_memory::<u32>(this + 0x1c, p6);
        save_to_memory::<u32>(this + 0x20, p7);
        save_to_memory::<u32>(this + 0x24, p8);
        save_to_memory::<u32>(this + 0x28, p9);
        save_to_memory::<u32>(this + 0x2c, p10);
        let (dst, dst_end, dst_cap) = copy_pool_string(str_begin, str_end);
        save_to_memory::<u32>(this + 0x30, dst);
        save_to_memory::<u32>(this + 0x34, dst_end);
        save_to_memory::<u32>(this + 0x38, dst_cap);
        if pos_ptr != 0 {
            save_to_memory::<u32>(this + 0x0c, get_from_memory::<u32>(pos_ptr));
            save_to_memory::<u32>(this + 0x10, get_from_memory::<u32>(pos_ptr + 4));
            save_to_memory::<u32>(this + 0x14, get_from_memory::<u32>(pos_ptr + 8));
        }
        if str_begin != 0 {
            vanilla_pool::free(str_begin, str_cap.wrapping_sub(str_begin));
        }
        this
    }

    /// `ZTUndoBuffer::clear` (`0x004f15c8`): optionally deletes held removal entities (action kind 2), clears the
    /// pending-clear flag, and returns every list node and its label buffer to the vanilla pool.
    pub(crate) fn clear(buffer: u32, delete_entities: i8) {
        if delete_entities != 0 {
            let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
            let mut node: u32 = get_from_memory(head);
            while node != get_from_memory::<u32>(buffer + BUFFER_ACTIONS) {
                if get_from_memory::<u32>(node + ACTION_KIND) == REMOVAL_ACTION {
                    let entity: u32 = get_from_memory(node + ACTION_ENTITY);
                    if entity != 0 {
                        let delete_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 =
                            unsafe { virtual_method(entity, ENTITY_VT_DELETING_DTOR) };
                        unsafe { delete_entity(entity, 1) };
                    }
                }
                node = get_from_memory(node);
            }
        }
        save_to_memory::<u8>(buffer + BUFFER_PENDING_CLEAR, 0);
        let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
        let mut node: u32 = get_from_memory(head);
        while node != get_from_memory::<u32>(buffer + BUFFER_ACTIONS) {
            let next: u32 = get_from_memory(node);
            let vector: u32 = get_from_memory(node + ACTION_VECTOR);
            let cap: u32 = get_from_memory(node + ACTION_VECTOR_CAPACITY);
            if vector != 0 {
                vanilla_pool::free(vector, cap.wrapping_sub(vector));
            }
            if node != 0 {
                vanilla_pool::free(node, ACTION_NODE_BYTES);
            }
            node = next;
        }
        let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
        save_to_memory::<u32>(head, head);
        save_to_memory::<u32>(head + ACTION_PREVIOUS, head);
    }

    /// `ZTUndoBuffer::addAction` (`0x004f8a1f`): appends an action to the undo buffer when unlocked, clearing any
    /// previous pending-clear batch first, and frees the passed-by-value label string.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_action(
        buffer: u32,
        action: i32,
        entity: u32,
        p3: u32,
        pos_ptr: u32,
        p5: u32,
        p6: u32,
        p7: u32,
        p8: u32,
        p9: u32,
        p10: u32,
        str_begin: u32,
        str_end: u32,
        str_cap: u32,
    ) {
        if get_from_memory::<u8>(buffer + BUFFER_LOCKED) == 0 {
            if get_from_memory::<u8>(buffer + BUFFER_PENDING_CLEAR) != 0 {
                clear(buffer, 1);
            }
            if action != 0 {
                let node = crate::std_vectors::allocate(ACTION_NODE_BYTES);
                let (copy_begin, copy_end, copy_cap) = copy_pool_string(str_begin, str_end);
                construct_ub_entry(
                    node + 8,
                    action as u32,
                    entity,
                    p3,
                    pos_ptr,
                    p5,
                    p6,
                    p7,
                    p8,
                    p9,
                    p10,
                    copy_begin,
                    copy_end,
                    copy_cap,
                );
                let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
                let prev: u32 = get_from_memory(head + ACTION_PREVIOUS);
                save_to_memory::<u32>(node, head);
                save_to_memory::<u32>(node + ACTION_PREVIOUS, prev);
                save_to_memory::<u32>(prev, node);
                save_to_memory::<u32>(head + ACTION_PREVIOUS, node);
            }
        }
        if str_begin != 0 {
            vanilla_pool::free(str_begin, str_cap.wrapping_sub(str_begin));
        }
    }

    fn reset_undo_button() {
        let button = get_element(UNDO_BUTTON_ELEMENT);
        if button == 0 {
            return;
        }
        save_to_memory(button + BUTTON_WORD, 0u32);
        let empty = get_module_base("zoo.exe") as u32 + EMPTY_TEXT_RVA;
        let length = vanilla_string::c_string_bytes(empty).len() as u32;
        vanilla_string::assign_range(button + BUTTON_TEXT, empty, empty + length);
        let disable: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(button, ELEMENT_VT_DISABLE) };
        unsafe { disable(button) };
    }

    /// `ZTMapView::clearUndoActions` (`0x004f16f0`): clears the undo buffer and empties and disables the undo button.
    pub(crate) fn clear_undo_actions(map_view: u32, delete_entities: i8) {
        clear(map_view + MAPVIEW_UNDO_BUFFER, delete_entities);
        reset_undo_button();
    }

    /// `ZTMapView::addUndoAction` (`0x005b32de`): enables the undo button and pushes an undo entry unless undo is
    /// disabled or a duplicate removal action for the same entity already exists. Always frees the passed-by-value
    /// label string.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_undo_action(
        map_view: u32,
        action: i32,
        entity: i32,
        p3: u32,
        pos_ptr: u32,
        p5: u32,
        p6: u32,
        p7: u32,
        p8: u32,
        p9: u32,
        p10: u32,
        str_begin: u32,
        str_end: u32,
        str_cap: u32,
    ) {
        #[cfg(feature = "reimplementation-tests")]
        if crate::reimplementation_tests::map_view_recorder::intercept_add_undo_action(
            action, entity, p3, pos_ptr, p5, p6, p7, p8, p9, p10, str_begin, str_end, str_cap,
        ) {
            return;
        }
        let app = crate::leaf_queries::app();
        if get_from_memory::<u8>(app + APP_UNDO_DISABLED) == 0 {
            if action != 0 {
                let button = get_element(UNDO_BUTTON_ELEMENT);
                if button != 0 {
                    unsafe { SET_TOOLTIP_ID.original()(button as *const u32, UNDO_BUTTON_ELEMENT as u32 as *const u32) };
                    let enable: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(button, ELEMENT_VT_ENABLE) };
                    unsafe { enable(button) };
                }
            }
            if action != REMOVAL_ACTION as i32 || !crate::leaf_queries::has_undo_action(map_view, REMOVAL_ACTION as i32, entity) {
                let (copy_begin, copy_end, copy_cap) = copy_pool_string(str_begin, str_end);
                add_action(
                    map_view + MAPVIEW_UNDO_BUFFER,
                    action,
                    entity as u32,
                    p3,
                    pos_ptr,
                    p5,
                    p6,
                    p7,
                    p8,
                    p9,
                    p10,
                    copy_begin,
                    copy_end,
                    copy_cap,
                );
            }
        }
        if str_begin != 0 {
            vanilla_pool::free(str_begin, str_cap.wrapping_sub(str_begin));
        }
    }

    /// `ZTUndoBuffer::removeAction`: erases every action of `kind` on `entity`, answering whether there was one.
    pub(crate) fn remove_action(buffer: u32, kind: u32, entity: u32) -> bool {
        let actions = buffer + BUFFER_ACTIONS;
        let mut node: u32 = get_from_memory(get_from_memory::<u32>(actions));
        let mut removed = false;
        while node != get_from_memory::<u32>(actions) {
            let next: u32 = get_from_memory(node);
            if get_from_memory::<u32>(node + ACTION_KIND) == kind && get_from_memory::<u32>(node + ACTION_ENTITY) == entity {
                erase_action(node);
                removed = true;
            }
            node = next;
        }
        removed
    }

    /// `ZTMapView::checkUndoBuffer`: forgets the placement of `entity`, and empties and disables the undo button when
    /// nothing is left to undo.
    pub(crate) fn check_undo_buffer(map_view: u32, entity: u32) {
        #[cfg(feature = "reimplementation-tests")]
        {
            let intercept = *live_support::CHECK_UNDO_BUFFER.lock().unwrap();
            if intercept.is_some_and(|intercept| intercept(entity)) {
                return;
            }
        }
        remove_action(map_view + MAPVIEW_UNDO_BUFFER, PLACEMENT_ACTION, entity);
        let sentinel: u32 = get_from_memory(map_view + MAPVIEW_UNDO_BUFFER + BUFFER_ACTIONS);
        if get_from_memory::<u32>(sentinel) != sentinel {
            return;
        }
        reset_undo_button();
    }

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(CHECK_UNDO_BUFFER)]
        unsafe extern "thiscall" fn check_undo_buffer_detour(this: *const u32, entity: *const i32) {
            check_undo_buffer(this as u32, entity as u32);
        }

        #[detour(REMOVE_ACTION)]
        unsafe extern "thiscall" fn remove_action_detour(this: *const u32, kind: *const i32, entity: *const i32) -> u32 {
            u32::from(remove_action(this as u32, kind as u32, entity as u32))
        }

        #[detour(CLEAR)]
        unsafe extern "thiscall" fn clear_detour(this: *const u32, delete_entities: i8) {
            clear(this as u32, delete_entities);
        }

        #[detour(CLEAR_UNDO_ACTIONS)]
        unsafe extern "thiscall" fn clear_undo_actions_detour(this: *const u32, delete_entities: i8) {
            clear_undo_actions(this as u32, delete_entities);
        }

        #[detour(UB_ENTRY_CTOR)]
        #[allow(clippy::too_many_arguments)]
        unsafe extern "thiscall" fn ub_entry_ctor_detour(
            this: *const std::ffi::c_void,
            action: u32,
            entity: u32,
            p3: u32,
            pos_ptr: *const u32,
            p5: u32,
            p6: u32,
            p7: u32,
            p8: u32,
            p9: u32,
            p10: u32,
            str_begin: *const u32,
            str_end: i32,
            str_cap: i32,
        ) -> *const u32 {
            construct_ub_entry(
                this as u32,
                action,
                entity,
                p3,
                pos_ptr as u32,
                p5,
                p6,
                p7,
                p8,
                p9,
                p10,
                str_begin as u32,
                str_end as u32,
                str_cap as u32,
            ) as *const u32
        }

        #[detour(ADD_ACTION)]
        #[allow(clippy::too_many_arguments)]
        unsafe extern "thiscall" fn add_action_detour(
            this: *const u32,
            action: i32,
            entity: u32,
            p3: u32,
            pos_ptr: *const u32,
            p5: u32,
            p6: u32,
            p7: u32,
            p8: u32,
            p9: u32,
            p10: *const i32,
            str_begin: *const u32,
            str_end: i32,
            str_cap: i32,
        ) {
            add_action(
                this as u32,
                action,
                entity,
                p3,
                pos_ptr as u32,
                p5,
                p6,
                p7,
                p8,
                p9,
                p10 as u32,
                str_begin as u32,
                str_end as u32,
                str_cap as u32,
            );
        }

        #[detour(ADD_UNDO_ACTION)]
        #[allow(clippy::too_many_arguments)]
        unsafe extern "thiscall" fn add_undo_action_detour(
            this: *const u32,
            action: i32,
            entity: i32,
            p3: u32,
            pos_ptr: *const u32,
            p5: u32,
            p6: u32,
            p7: u32,
            p8: u32,
            p9: u32,
            p10: *const i32,
            str_begin: *const u32,
            str_end: i32,
            str_cap: i32,
        ) {
            add_undo_action(
                this as u32,
                action,
                entity,
                p3,
                pos_ptr as u32,
                p5,
                p6,
                p7,
                p8,
                p9,
                p10 as u32,
                str_begin as u32,
                str_end as u32,
                str_cap as u32,
            );
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to initialise undo buffer detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        /// Answers `true` to stand in for `checkUndoBuffer`, given the entity.
        pub(crate) static CHECK_UNDO_BUFFER: std::sync::Mutex<Option<fn(u32) -> bool>> = std::sync::Mutex::new(None);

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            super::detours::status()
        }
    }
}

pub(crate) mod tank_placement {
    use openzt_detour_macro::detour_mod;

    #[detour_mod]
    mod detours {
        use openzt_detour::generated::ztmapview::CHECK_TANK_PLACEMENT;

        use crate::util::save_to_memory;
        use crate::ztmapview::{ErrorStringId, ZTMapView};

        #[detour(CHECK_TANK_PLACEMENT)]
        unsafe extern "stdcall" fn check_tank_placement(entity: *const u32, tile: *const u32, response_ptr: *mut u32) -> bool {
            match ZTMapView::check_tank_placement(entity as u32, tile as u32) {
                Ok(()) => true,
                Err(reason) => {
                    // Vanilla leaves the caller's value alone for a refusal with no message
                    if !response_ptr.is_null() && reason != ErrorStringId::UnknownError {
                        save_to_memory(response_ptr, reason as u32);
                    }
                    false
                }
            }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Error initialising checkTankPlacement detour: {e}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}


pub struct ZTMapView {
    pad: [u8; 0x5ec], // Not currently using this struct, so just padding it out to the size of the class
}

#[derive(Debug, PartialEq, Eq, FromPrimitive, Clone)]
#[repr(u32)]
pub enum ErrorStringId {
    #[default]
    UnknownError = 0x0000, // Unknown error
    ObjectTooCloseToLadderOrPlatform = 0x2942,    // Objects cannot be placed too close to the ladder or platform of the tank.
    ObjectCannotBePlacedInTank = 0x293f,          // This object can not be placed in a tank.
    ObjectMustBePlacedInADeeperTank = 0x2940,     // This object must be placed in a deeper tank.
    EggsMustBePlacedOnLand = 0x294a,              // Eggs must be placed on land.
    AnimalMustBePlacedInATankWithWater = 0x293a,  // This animal must be placed in a tank with water in it.
    AnimalMustBePlacedOnLand = 0x2939,            // This animal doesn't swim in tanks and must be placed in a land exhibit.
    StaffCannotBePlacedInTank = 0x2943,           // This staff member can not be placed in a tank.
    ShowObjectMustBePlacedInShowTank = 0x293e,    // Show objects can only be placed in show exhibits.
    ObjectCannotBePlacedAgainstTankWall = 0x2967, // This object cannot be placed next to a tank wall.
    ObjectCannotBePlacedInShowTank = 0x2941,      // Only show toys and animals that can do tricks can be placed in show tanks.
}

/// The `isCastClass` tags, as RVAs.
const RVA_CAST_SCENERY_TYPE: u32 = 0x0023_8670;
const RVA_CAST_ANIMAL: u32 = 0x0023_8690;
const RVA_CAST_UNIT: u32 = 0x0023_86b0;
const RVA_CAST_STAFF: u32 = 0x0023_8710;
const RVA_CAST_KEEPER: u32 = 0x0023_8760;

const ENTITY_TYPE: u32 = 0x128;
/// Animal flag bytes: boxed, and an egg.
const ANIMAL_BOXED: u32 = 0x394;
const ANIMAL_EGG: u32 = 0x395;
/// `BFEntityType` fields: the depth a surface object needs, and the show, underwater and surface flags.
const TYPE_DEPTH: u32 = 0x68;
const TYPE_SHOW: u32 = 0x6f;
const TYPE_UNDERWATER: u32 = 0x130;
const TYPE_SURFACE: u32 = 0x131;
/// `ZTTankExhibit` fields: the water level and whether the tank is filled.
const TANK_WATER_LEVEL: u32 = 0x188;
const TANK_FILLED: u32 = 0x198;

const HABITAT_VT_IS_TANK: u32 = 0x20;
const TYPE_VT_IS_CAST_CLASS: u32 = 0x1c;
/// `ZTUnitType`: whether the unit lives in water.
const TYPE_VT_IS_UNDERWATER: u32 = 0xc4;
/// `BFEntity::getDepth(tile)`.
const ENTITY_VT_GET_DEPTH: u32 = 0xe8;

unsafe fn is_cast_class(entity_type: u32, tag: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let cast: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { cast(entity_type, get_module_base("zoo.exe") as u32 + tag) })
}

impl ZTMapView {
    /// `ZTMapView::checkTankPlacement` (`0x004df688`): whether the entity may be placed on the tile, as far as
    /// tank exhibits care. `Err(UnknownError)` is a refusal for which vanilla gives no message. A null entity
    /// over a tank is refused, where vanilla reads through it.
    pub fn check_tank_placement(entity: impl MemAddr, tile_ptr: u32) -> Result<(), ErrorStringId> {
        let entity = entity.as_u32();
        if tile_ptr == 0 {
            return Ok(());
        }
        let pos = get_from_memory::<BFTile>(tile_ptr).pos;
        let habitat = globals().zthabitatmgr().get_habitat_ptr(pos.x, pos.y);
        if habitat == 0 {
            return Ok(());
        }
        let is_tank: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(habitat, HABITAT_VT_IS_TANK) };
        if !low_byte_bool(unsafe { is_tank(habitat) }) {
            return Ok(());
        }
        if entity == 0 {
            return Err(ErrorStringId::UnknownError);
        }

        let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
        let is = |tag| unsafe { is_cast_class(entity_type, tag) };
        // By reference: the gate tile lookup compares the habitat's own address
        let habitat_ref = unsafe { ref_from_memory::<ZTHabitat>(habitat) };
        if !is(RVA_CAST_KEEPER) && unsafe { geometry::is_on_tile(entity, habitat_ref.gate_tile_in_ptr()) } {
            return Err(ErrorStringId::ObjectTooCloseToLadderOrPlatform);
        }

        let water_level = || get_from_memory::<i32>(habitat + TANK_WATER_LEVEL);
        let is_scenery = is(RVA_CAST_SCENERY_TYPE);
        if is_scenery {
            let underwater = get_from_memory::<u8>(entity_type + TYPE_UNDERWATER) != 0;
            let surface = get_from_memory::<u8>(entity_type + TYPE_SURFACE) != 0;
            if !underwater && !surface {
                return Err(ErrorStringId::ObjectCannotBePlacedInTank);
            }
            if surface && water_level() < get_from_memory::<i32>(entity_type + TYPE_DEPTH) {
                return Err(ErrorStringId::ObjectMustBePlacedInADeeperTank);
            }
        }

        let is_unit = is(RVA_CAST_UNIT);
        let is_underwater_unit = || {
            let underwater: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VT_IS_UNDERWATER) };
            low_byte_bool(unsafe { underwater(entity_type) })
        };
        if is(RVA_CAST_ANIMAL) {
            if get_from_memory::<u8>(entity + ANIMAL_EGG) != 0 {
                return Err(ErrorStringId::EggsMustBePlacedOnLand);
            }
            if is_unit
                && is_underwater_unit()
                && get_from_memory::<u8>(entity + ANIMAL_BOXED) == 0
                && (get_from_memory::<u8>(habitat + TANK_FILLED) == 0 || water_level() < 1)
            {
                return Err(ErrorStringId::AnimalMustBePlacedInATankWithWater);
            }
            let get_depth: unsafe extern "thiscall" fn(u32, u32) -> i32 = unsafe { virtual_method(entity, ENTITY_VT_GET_DEPTH) };
            if water_level() < unsafe { get_depth(entity, tile_ptr) } {
                return Err(ErrorStringId::ObjectMustBePlacedInADeeperTank);
            }
        }
        if is_unit && !is_underwater_unit() {
            return Err(if is(RVA_CAST_STAFF) { ErrorStringId::StaffCannotBePlacedInTank } else { ErrorStringId::AnimalMustBePlacedOnLand });
        }

        // Only show scenery (the toys and props) is kept out of normal tanks; show animals are not
        let show_tank = habitat_ref.is_show_tank_dispatched();
        let shows = entity_type != 0 && get_from_memory::<u8>(entity_type + TYPE_SHOW) != 0;
        if show_tank && !shows {
            return Err(ErrorStringId::ObjectCannotBePlacedInShowTank);
        }
        if is_scenery && !show_tank && shows {
            return Err(ErrorStringId::ShowObjectMustBePlacedInShowTank);
        }

        if unsafe { geometry::check_avoid_edges(entity, tile_ptr) } {
            return Err(if is_scenery { ErrorStringId::ObjectCannotBePlacedAgainstTankWall } else { ErrorStringId::UnknownError });
        }

        // A unit cannot be placed on a tile with a surface object
        if is_unit {
            let occupant = get_from_memory::<BFTile>(tile_ptr).entity_ptr;
            if occupant != 0 {
                let occupant_type = get_from_memory::<u32>(occupant + ENTITY_TYPE);
                if unsafe { is_cast_class(occupant_type, RVA_CAST_SCENERY_TYPE) } && get_from_memory::<u8>(occupant_type + TYPE_SURFACE) != 0 {
                    return Err(ErrorStringId::UnknownError);
                }
            }
        }
        Ok(())
    }
}

/// Temporary placement-preview entities owned by `ZTMapView`: `ZTMVTempEntity::~ZTMVTempEntity` (`0x004df59d`),
/// `ZTMVTempEntityList::clear` (`0x00443e12`), `ZTMVTempEntityList::~ZTMVTempEntityList` (`0x0060a912`),
/// `ZTMVTempEntityList::addEntity` (`0x004df44e`), and `ZTMapView::getTempEntity` (`0x00443c33`).
pub(crate) mod temp_entities {
    use std::ffi::c_void;

    use openzt_detour::{
        generated::{
            standalone::{OPERATOR_DELETE, OPERATOR_NEW},
            ztmvtempentity::DESTRUCTOR as TEMP_ENTITY_DESTRUCTOR,
            ztmvtempentitylist::{
                ADD_ENTITY as TEMP_ENTITY_LIST_ADD_ENTITY, CLEAR as TEMP_ENTITY_LIST_CLEAR, DESTRUCTOR as TEMP_ENTITY_LIST_DESTRUCTOR,
            },
        },
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use crate::{
        globals::get_module_base,
        util::{get_from_memory, save_to_memory, virtual_method},
        vanilla_pool,
    };

    /// `ZTMapView::getTempEntity` (`0x00443c33`).
    pub(crate) use openzt_detour::generated::ztmapview::GET_TEMP_ENTITY;

    const TEMP_ENTITY_VTABLE_RVA: u32 = 0x0023_51a0;
    const TEMP_ENTITY_LIST_VTABLE_RVA: u32 = 0x0023_58a8;
    const TEMP_ENTITY_BYTES: u32 = 0x18;
    const MAPVIEW_TEMP_ENTITY_HEAD: u32 = 0x36c;
    const ENTITY_VT_DELETING_DTOR: u32 = 0x18;
    const LIST_NODE_BYTES: u32 = 12;

    /// `ZTMVTempEntityList::addEntity` (`0x004df44e`): allocates a `0x18`-byte `ZTMVTempEntity`, initialises its
    /// vtable, `entity` (`+0x10`), and `tile` (`+0x4`), zeroes `+0x8..+0xe`, and appends it to the list at `+0x4`.
    pub(crate) unsafe fn add_temp_entity(this: u32, entity: u32, param_2: u32) -> u32 {
        let item = unsafe { OPERATOR_NEW.original()(TEMP_ENTITY_BYTES) } as u32;
        if item == 0 {
            return 0;
        }
        save_to_memory::<[u8; 6]>(item + 0x8, [0; 6]);
        let base = get_module_base("zoo.exe") as u32;
        save_to_memory::<u32>(item, base + TEMP_ENTITY_VTABLE_RVA);
        save_to_memory::<u32>(item + 0x10, entity);
        save_to_memory::<u32>(item + 0x4, param_2);
        let head: u32 = get_from_memory(this + 4);
        let mut out = 0u32;
        let value = item;
        crate::std_containers::word_insert(&mut out as *mut u32 as u32, head, &value as *const u32 as u32);
        item
    }

    /// `ZTMapView::getTempEntity` (`0x00443c33`): returns the entity pointer of the first temporary entity in the map
    /// view's preview list, or `0` if the list is empty.
    pub(crate) fn get_temp_entity(map_view: u32) -> u32 {
        let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
        let first: u32 = get_from_memory(head);
        if first == head {
            return 0;
        }
        let temp: u32 = get_from_memory(first + 8);
        get_from_memory::<u32>(temp + 0x10)
    }

    /// `ZTMVTempEntity::~ZTMVTempEntity` (`0x004df59d`): deletes the owned entity (`+0x10`) via vtable `+0x18(1)`,
    /// zeroes `+0x10`, `+0x4`, and `+0x8..=+0xd`, and frees `this` via `operator_delete` when `flags & 1 != 0`.
    pub(crate) unsafe fn destroy_temp_entity(this: u32, flags: u32) -> u32 {
        let base = get_module_base("zoo.exe") as u32;
        save_to_memory::<u32>(this, base + TEMP_ENTITY_VTABLE_RVA);
        let entity: u32 = get_from_memory(this + 0x10);
        if entity != 0 {
            let delete_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity, ENTITY_VT_DELETING_DTOR) };
            unsafe { delete_entity(entity, 1) };
        }
        save_to_memory::<u32>(this + 0x10, 0);
        save_to_memory::<u32>(this + 0x4, 0);
        save_to_memory::<[u8; 6]>(this + 0x8, [0; 6]);
        if (flags & 1) != 0 {
            unsafe { OPERATOR_DELETE.original()(this) };
        }
        this
    }

    /// `ZTMVTempEntityList::clear` (`0x00443e12`): invokes the virtual deleting destructor (slot `0`, arg `1`) on
    /// every non-null `ZTMVTempEntity*` in the `std::list` at `+0x4`, returns all list nodes to the 12-byte pool
    /// (`DAT_00638004`), and resets the sentinel links.
    pub(crate) unsafe fn clear_temp_entity_list(this: u32) {
        let head: u32 = get_from_memory(this + 4);
        let mut node: u32 = get_from_memory(head);
        while node != get_from_memory::<u32>(this + 4) {
            let next: u32 = get_from_memory(node);
            let item: u32 = get_from_memory(node + 8);
            if item != 0 {
                let delete_item: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(item, 0) };
                unsafe { delete_item(item, 1) };
            }
            node = next;
        }
        let head: u32 = get_from_memory(this + 4);
        let mut node: u32 = get_from_memory(head);
        while node != get_from_memory::<u32>(this + 4) {
            let next: u32 = get_from_memory(node);
            if node != 0 {
                vanilla_pool::free(node, LIST_NODE_BYTES);
            }
            node = next;
        }
        let head: u32 = get_from_memory(this + 4);
        save_to_memory::<u32>(head, head);
        save_to_memory::<u32>(head + 4, head);
    }

    /// `ZTMVTempEntityList::~ZTMVTempEntityList` (`0x0060a912`): clears the list, returns the sentinel node to the
    /// 12-byte pool (`DAT_00638004`), and frees `this` via `operator_delete` when `flags & 1 != 0`.
    pub(crate) unsafe fn destroy_temp_entity_list(this: u32, flags: u8) -> u32 {
        let base = get_module_base("zoo.exe") as u32;
        save_to_memory::<u32>(this, base + TEMP_ENTITY_LIST_VTABLE_RVA);
        unsafe { clear_temp_entity_list(this) };
        let head: u32 = get_from_memory(this + 4);
        if head != 0 {
            vanilla_pool::free(head, LIST_NODE_BYTES);
        }
        if (flags & 1) != 0 {
            unsafe { OPERATOR_DELETE.original()(this) };
        }
        this
    }

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(TEMP_ENTITY_DESTRUCTOR)]
        unsafe extern "thiscall" fn temp_entity_destructor_detour(this: *const u32, flags: u32) -> *const c_void {
            unsafe { destroy_temp_entity(this as u32, flags) as *const c_void }
        }

        #[detour(TEMP_ENTITY_LIST_CLEAR)]
        unsafe extern "thiscall" fn temp_entity_list_clear_detour(this: *const u32) {
            unsafe { clear_temp_entity_list(this as u32) };
        }

        #[detour(TEMP_ENTITY_LIST_DESTRUCTOR)]
        unsafe extern "thiscall" fn temp_entity_list_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
            unsafe { destroy_temp_entity_list(this as u32, flags) as *const u32 }
        }

        #[detour(TEMP_ENTITY_LIST_ADD_ENTITY)]
        unsafe extern "thiscall" fn temp_entity_list_add_entity_detour(this: *const u32, entity: u32, param_2: *const i32) -> *const u32 {
            unsafe { add_temp_entity(this as u32, entity, param_2 as u32) as *const u32 }
        }

        #[detour(GET_TEMP_ENTITY)]
        unsafe extern "thiscall" fn get_temp_entity_detour(this: *const u32) -> u32 {
            get_temp_entity(this as u32)
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztmapview temp_entities detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}


/// Stage 3 placement checks on `ZTMapView`: `checkLandPlacement` (`0x004df3e8`),
/// `checkFencePlacement` (`0x004e027a`), and `getBaseTileUnderWaterSurface` (`0x004e18a2`).
pub(crate) mod placement_checks {
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use crate::{
        bfentity::{
            geometry::{self, tile_at},
            APP, APP_GUARD, APP_GUARD_INIT,
        },
        bfmap, bftile,
        bftile::layout::{TILE_BUILDING_SLOT, TILE_FENCES, TILE_FLAGS, TILE_HEIGHT, TILE_POSITION, TILE_TANK_BIT, TILE_TERRAIN_FLAGS, TILE_WATER_BITS},
        globals::get_module_base,
        type_setters::{is_cast_class, FENCE_TAG_RVA},
        util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method, world_to_tile},
        vanilla_pool, ztscenerytype,
    };

    const SCENERY_TAG_RVA: u32 = 0x0023_8670;
    const HABITAT_MGR_RVA: u32 = 0x0023_805c;
    const MAX_TANK_HEIGHT_RVA: u32 = 0x0023_af18;
    const APP_DEV_MODE: u32 = 0x442;
    const ENTITY_TYPE: u32 = 0x128;

    /// `ZTMapView::checkLandPlacement` (`0x004df3e8`, missing from `generated.rs`).
    pub(crate) use openzt_detour::generated::ztmapview::CHECK_LAND_PLACEMENT;

    /// `ZTMapView::checkFencePlacement` (`0x004e027a`, missing from `generated.rs`).
    pub(crate) use openzt_detour::generated::ztmapview::CHECK_FENCE_PLACEMENT;

    /// `ZTMapView::getBaseTileUnderWaterSurface` (`0x004e18a2`, missing from `generated.rs`).
    pub(crate) use openzt_detour::generated::ztmapview::GET_BASE_TILE_UNDER_WATER_SURFACE;

    fn tile_habitat(tile: u32) -> u32 {
        if tile == 0 {
            return 0;
        }
        let hab_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + HABITAT_MGR_RVA);
        if hab_mgr == 0 {
            return 0;
        }
        let tx: u32 = get_from_memory(tile + TILE_POSITION);
        let ty: u32 = get_from_memory(tile + TILE_POSITION + 4);
        let col_base: u32 = get_from_memory(hab_mgr + 0x28);
        let row_base: u32 = get_from_memory(col_base + tx * 0xc);
        get_from_memory(row_base + ty * 0x28)
    }

    fn is_tank_exhibit(habitat: u32) -> bool {
        habitat != 0 && low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, 0x20)(habitat) })
    }

    fn tile_is_water_or_tank(tile: u32) -> bool {
        (get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS) != 0 || (get_from_memory::<u8>(tile + TILE_FLAGS) & TILE_TANK_BIT) != 0
    }

    fn is_dev_mode() -> bool {
        if get_from_memory::<u32>(APP_GUARD) == 0 {
            save_to_memory(APP_GUARD, APP_GUARD_INIT);
        }
        get_from_memory::<u8>(APP + APP_DEV_MODE) != 0
    }

    /// `ZTMapView::checkLandPlacement` (`0x004df3e8`): for scenery types that cannot be placed on land
    /// (`entity_type + 0x12e == 0`), verifies that the entity's tile (for fences) or every tile in its footprint (for
    /// other scenery) is water or a tank tile.
    pub(crate) fn check_land_placement(entity: u32) -> bool {
        if entity == 0 {
            return true;
        }
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if entity_type == 0 || !is_cast_class(entity_type, SCENERY_TAG_RVA) {
            return true;
        }
        if get_from_memory::<u8>(entity_type + 0x12e) != 0 {
            return true;
        }
        if is_cast_class(entity_type, FENCE_TAG_RVA) {
            let tile = unsafe { geometry::get_tile(entity) };
            return tile_is_water_or_tank(tile);
        }
        let mut tiles_vec = [0u32; 3];
        unsafe { geometry::get_tiles(entity, tiles_vec.as_mut_ptr() as u32) };
        let begin = tiles_vec[0];
        let end = tiles_vec[1];
        let cap = tiles_vec[2];
        let mut ok = true;
        let mut cursor = begin;
        while cursor != end {
            let tile: u32 = get_from_memory(cursor);
            if !tile_is_water_or_tank(tile) {
                ok = false;
                break;
            }
            cursor = cursor.wrapping_add(4);
        }
        if begin != 0 {
            let byte_cap = ((cap.wrapping_sub(begin) as i32 >> 2) << 2) as u32;
            vanilla_pool::free(begin, byte_cap);
        }
        ok
    }

    /// `ZTMapView::checkFencePlacement` (`0x004e027a`): validates placing `fence` on `tile` at grid `(tile_x, tile_y)`
    /// along the current edge direction (`map_view + 0x35c`).
    pub(crate) fn check_fence_placement(map_view: u32, fence: u32, tile: u32, tile_x: i32, tile_y: i32) -> bool {
        let edge_dir: i32 = get_from_memory(map_view + 0x35c);
        let existing_fence = if edge_dir != -1 {
            let f: u32 = get_from_memory(tile + TILE_FENCES + ((edge_dir / 2) as u32) * 4);
            if f != 0 && is_cast_class(get_from_memory(f + ENTITY_TYPE), FENCE_TAG_RVA) {
                f
            } else {
                0
            }
        } else {
            0
        };

        if !bftile::is_in_zoo(tile, true) {
            return false;
        }

        if existing_fence != 0 {
            let et: u32 = get_from_memory(existing_fence + ENTITY_TYPE);
            let ef_type = if et != 0 && is_cast_class(et, FENCE_TAG_RVA) { et } else { 0 };
            if ef_type != 0 && get_from_memory::<u8>(ef_type + 0x190) != 0 && !is_dev_mode() {
                return false;
            }
        }

        let hab = tile_habitat(tile);
        if is_tank_exhibit(hab) {
            let ft: u32 = get_from_memory(fence + ENTITY_TYPE);
            let f_type = if ft != 0 && is_cast_class(ft, FENCE_TAG_RVA) { ft } else { 0 };
            if f_type == 0 || get_from_memory::<u8>(f_type + 0x193) == 0 {
                return false;
            }
        }
        if is_tank_exhibit(hab) {
            let tank_has_water = is_tank_exhibit(hab) && get_from_memory::<u32>(hab + 4) != 0;
            let ft: u32 = get_from_memory(fence + ENTITY_TYPE);
            let fence_is_water = ft != 0 && is_cast_class(ft, FENCE_TAG_RVA) && get_from_memory::<u8>(ft + 0x6f) != 0;
            if tank_has_water != fence_is_water {
                return false;
            }
        }

        let map: u32 = get_from_memory(map_view + 0x360);
        let neighbor = bfmap::get_neighbor(map, tile, edge_dir as u32);
        let mut ok = !bftile::has_shared_entity(tile, neighbor);

        if ok {
            if get_from_memory::<u8>(map_view + 0x3ac) != 0 {
                let mut x = tile_x.wrapping_sub(4);
                let x_end = tile_x.wrapping_add(4);
                while x <= x_end && ok {
                    let dx = tile_x.wrapping_sub(x);
                    let mut y = tile_y.wrapping_sub(4);
                    let y_end = tile_y.wrapping_add(4);
                    while y <= y_end && ok {
                        let dy = tile_y.wrapping_sub(y);
                        let map: u32 = get_from_memory(map_view + 0x360);
                        let t = tile_at(map, x, y);
                        if t != 0 && bftile::is_in_zoo(t, true) {
                            if bftile::has_unit(t, [0, 0, 0, 0]) {
                                let head: u32 = get_from_memory(t);
                                let mut node: u32 = get_from_memory(head);
                                while node != head {
                                    let next: u32 = get_from_memory(node);
                                    let u: u32 = get_from_memory(node + 8);
                                    if unsafe { geometry::get_tile(u) } == t {
                                        let mut fp = [0i32; 3];
                                        let fp_ptr = unsafe {
                                            virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3], u8) -> *const [i32; 3]>(u, 0x94)(u, &mut fp, 0)
                                        };
                                        let fp = get_from_memory::<[i32; 3]>(fp_ptr as u32);
                                        if (fp[0] > 2 || fp[1] > 2) && dx.abs().wrapping_mul(2) <= fp[0] / 2 && dy.abs().wrapping_mul(2) <= fp[1] / 2 {
                                            ok = false;
                                            break;
                                        }
                                    }
                                    node = next;
                                }
                            }
                            if ok {
                                let ent: u32 = get_from_memory(t + TILE_BUILDING_SLOT);
                                if ent != 0 && unsafe { geometry::get_tile(ent) } == t {
                                    let mut fp = [0i32; 3];
                                    let fp_ptr = unsafe {
                                        virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3], u8) -> *const [i32; 3]>(ent, 0x94)(ent, &mut fp, 0)
                                    };
                                    let fp = get_from_memory::<[i32; 3]>(fp_ptr as u32);
                                    let mut pfp = [0i32; 3];
                                    let pfp_ptr = unsafe {
                                        virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3]) -> *const [i32; 3]>(ent, 0x98)(ent, &mut pfp)
                                    };
                                    let pfp = get_from_memory::<[i32; 3]>(pfp_ptr as u32);
                                    if pfp != fp {
                                        let mut pfp2 = [0i32; 3];
                                        let pfp2_ptr = unsafe {
                                            virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3]) -> *const [i32; 3]>(ent, 0x98)(ent, &mut pfp2)
                                        };
                                        let pfp2 = get_from_memory::<[i32; 3]>(pfp2_ptr as u32);
                                        let fx: i32 = get_from_memory(fence + 0x114);
                                        let fy: i32 = get_from_memory(fence + 0x118);
                                        let ex: i32 = get_from_memory(ent + 0x114);
                                        let ey: i32 = get_from_memory(ent + 0x118);
                                        let bx = i32::from(fx > ex);
                                        let by = i32::from(fy > ey);
                                        if fx.wrapping_sub(ex).abs().wrapping_add(bx) < pfp2[0].wrapping_mul(32) / 2
                                            && fy.wrapping_sub(ey).abs().wrapping_add(by) < pfp2[1].wrapping_mul(32) / 2
                                        {
                                            ok = false;
                                        }
                                    }
                                }
                            }
                        }
                        y = y.wrapping_add(1);
                    }
                    x = x.wrapping_add(1);
                }
            }
            if ok {
                let ent: u32 = get_from_memory(tile + TILE_BUILDING_SLOT);
                if ent != 0 {
                    let et: u32 = get_from_memory(ent + ENTITY_TYPE);
                    if et != 0 && is_cast_class(et, SCENERY_TAG_RVA) && unsafe { ztscenerytype::is_zoo_gate(et) } {
                        ok = false;
                    }
                }
            }
        }
        ok
    }

    /// `ZTMapView::getBaseTileUnderWaterSurface` (`0x004e18a2`): rays across tank exhibits from the screen point
    /// `(screen_x, screen_y)` to find the deepest tank base tile whose water surface projects onto `screen_y`, writing
    /// its world position into `out_pos` and returning the tile pointer (or `0`).
    pub(crate) fn get_base_tile_under_water_surface(map_view: u32, out_pos: u32, screen_x: i32, screen_y: i32) -> u32 {
        let map: u32 = get_from_memory(map_view + 0x360);
        let rot: i32 = get_from_memory(map + 0x10);
        let step_x: i32 = if rot == 1 || rot == 2 { 32 } else { -32 };
        let step_y: i32 = if rot == 0 || rot == 1 { 32 } else { -32 };
        let zoom: i32 = get_from_memory(map + 0xc);
        let height_scale: i32 = if zoom > 1 {
            zoom << 4
        } else if zoom < -1 {
            -16 / zoom
        } else {
            16
        };

        let virt = [
            get_from_memory::<i32>(map + 0x14).wrapping_add(screen_x),
            get_from_memory::<i32>(map + 0x18).wrapping_add(screen_y),
            0,
        ];
        let mut world = bfmap::virtual_to_world(map, virt);
        let max_steps: i32 = get_from_memory::<i32>(get_module_base("zoo.exe") as u32 + MAX_TANK_HEIGHT_RVA).wrapping_add(0x30);
        if max_steps <= 0 {
            return 0;
        }

        let mut best_tile: u32 = 0;
        for _ in 0..max_steps {
            let map: u32 = get_from_memory(map_view + 0x360);
            let tile = tile_at(map, world_to_tile(world[0]), world_to_tile(world[1]));
            if tile != 0 {
                let hab = tile_habitat(tile);
                if is_tank_exhibit(hab) {
                    world[2] = get_from_memory::<i32>(tile + TILE_HEIGHT) << 4;
                    let map: u32 = get_from_memory(map_view + 0x360);
                    let v = bfmap::world_to_virtual(map, world);
                    let tank_height: i32 = get_from_memory(hab + 0x188);
                    let projected = v[1].wrapping_sub(get_from_memory::<i32>(map + 0x18)).wrapping_sub(screen_y) / height_scale;
                    if tank_height == projected {
                        save_to_memory(out_pos, world);
                        best_tile = tile;
                    }
                }
            }
            world[0] = world[0].wrapping_add(step_x);
            world[1] = world[1].wrapping_add(step_y);
        }
        best_tile
    }

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(CHECK_LAND_PLACEMENT)]
        unsafe extern "stdcall" fn check_land_placement_detour(entity: *const std::ffi::c_void, _tile: *const std::ffi::c_void) -> bool {
            check_land_placement(entity as u32)
        }

        #[detour(CHECK_FENCE_PLACEMENT)]
        unsafe extern "thiscall" fn check_fence_placement_detour(this: *const u32, fence: *const std::ffi::c_void, tile: *const u32, tile_x: i32, tile_y: i32, _tile_z: i32) -> bool {
            check_fence_placement(this as u32, fence as u32, tile as u32, tile_x, tile_y)
        }

        #[detour(GET_BASE_TILE_UNDER_WATER_SURFACE)]
        unsafe extern "thiscall" fn get_base_tile_under_water_surface_detour(this: *const u32, out_pos: *const i32, screen_x: i32, screen_y: i32) -> i32 {
            get_base_tile_under_water_surface(this as u32, out_pos as u32, screen_x, screen_y) as *const u32 as i32
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztmapview placement_checks detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}


/// Stage 4 placement preview on `ZTMapView`: `isObjectSurfacePlacement` (`0x004dfae5`), `setTempEntity` (`0x004f189a`),
/// and `setEntityPosition` (`0x004ded90`, whose compiler hot/cold split continuations at `0x004e1564`, `0x004e68bf`,
/// and `0x004f885e` are non-callable internal tails completely subsumed by the `0x004ded90` detour).
pub(crate) mod placement_preview {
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
        bftile::layout::{TILE_FENCES, TILE_POSITION, TILE_SLOPE, TILE_TERRAIN_FLAGS, TILE_WATER_BITS},
        bfuimgr,
        globals::{get_module_base, globals},
        gxmixer, leaf_queries,
        type_setters::is_cast_class,
        util::{game_import, get_from_memory, low_byte_bool, save_to_memory, virtual_method},
        ztmapview::{placement_checks, selection, temp_entities, ErrorStringId, ZTMapView},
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
    const ENTITY_ROTATION: u32 = 0x12c;
    const ANIMAL_BOXED: u32 = 0x394;
    const ANIMAL_EGG: u32 = 0x395;

    const BUYA_INFO_PLAQUE_ID: i32 = 0x802;
    const HIRESTAFF_INFO_PLAQUE_ID: i32 = 0xe73;
    const UNDO_OR_PLACE_BTN_ID: i32 = 0xdfa;

    fn tile_habitat(tile: u32) -> u32 {
        if tile == 0 {
            return 0;
        }
        let hab_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + HABITAT_MGR_RVA);
        if hab_mgr == 0 {
            return 0;
        }
        let tx: u32 = get_from_memory(tile + TILE_POSITION);
        let ty: u32 = get_from_memory(tile + TILE_POSITION + 4);
        let col_base: u32 = get_from_memory(hab_mgr + 0x28);
        let row_base: u32 = get_from_memory(col_base + tx * 0xc);
        get_from_memory(row_base + ty * 0x28)
    }

    fn is_tank_exhibit(habitat: u32) -> bool {
        habitat != 0 && low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, 0x20)(habitat) })
    }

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
                            && is_tank_exhibit(habitat)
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
                        set_error_if_unset(temp_entry, if get_from_memory::<u8>(entity + ANIMAL_EGG) == 0 { 0x2949 } else { 0x294a });
                    } else {
                        set_error_if_unset(temp_entry, 0x293a);
                    }
                }
                if fp_x > 2 || fp_y > 2 {
                    let ignore_occ = get_from_memory::<u8>(entity + ANIMAL_BOXED) == 0;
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
                if get_from_memory::<u8>(entity + ANIMAL_BOXED) == 0 && (habitat == 0 || get_from_memory::<u8>(habitat + 0x2c) != 0) {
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
                    && (!is_animal || get_from_memory::<u8>(entity + ANIMAL_BOXED) == 0)
                    && !is_tank_exhibit(habitat)
                {
                    save_to_memory::<u8>(temp_entry + 8, 0);
                    set_error_if_unset(temp_entry, 0x293a);
                }
            }

            selection::clear_conflicting_entities(map_view, 0);
            if get_from_memory::<u8>(temp_entry + 8) == 0 {
                highlight_blocking_entities(map_view, get_from_memory(temp_entry + 0x10), &world_pos, temp_entry);
            }
            if is_tank_exhibit(habitat) && get_from_memory::<u8>(temp_entry + 0xd) == 0 {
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
}

/// Stage 5 fences, tank walls and habitat changes on `ZTMapView`:
/// - `ZTMapView::replaceFence` (`0x00486965`)
/// - `ZTMapView::doSnake` (`0x0048e56c`, subsuming its non-callable switch-case split tail `0x0048f0fc`)
/// - `ZTMapView::doYSnake` (`0x0048eb89`)
/// - `ZTMapView::doXSnake` (`0x0048ec4b`)
/// - `ZTMapView::setTankWallSnakeOrder` (`0x0048edc3`)
/// - `ZTMapView::setPlaceGateMode` (`0x004e1064`)
/// - `ZTMapView::checkFenceDeletesHabitat` (`0x0050a6d5`)
/// - `ZTMapView::confirmMergeHabitats` (`0x0050a8d8`)
/// - `ZTMapView::addHabitatNameUndoActions` (`0x0050ae37`)
pub(crate) mod fences_and_habitats {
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
        util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
        vanilla_pool, vanilla_string, ztfence,
        ztmapview::{placement_preview, undo_buffer},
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
    const ENTITY_WORLD_POS: u32 = 0x114;
    const ENTITY_TYPE: u32 = 0x128;
    const ENTITY_ROTATION: u32 = 0x12c;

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

    fn empty_pool_string() -> (u32, u32, u32) {
        let empty = get_module_base("zoo.exe") as u32 + EMPTY_TEXT_RVA;
        let len = vanilla_string::c_string_bytes(empty).len() as u32;
        undo_buffer::copy_pool_string(empty, empty + len)
    }

    fn is_tank_habitat(hab: u32) -> bool {
        if hab == 0 {
            return false;
        }
        let is_tank: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hab, HABITAT_VT_IS_TANK) };
        low_byte_bool(unsafe { is_tank(hab) })
    }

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
            && get_from_memory::<u8>(fence + 0x464) != 0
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

        let saved_15c: u32 = get_from_memory(old_fence + 0x15c);
        let saved_160: u32 = get_from_memory(old_fence + 0x160);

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
}

/// Map click and mouse-move dispatch: `ZTMapView::handleMouseMove` (`0x004428a8`),
/// `ZTMapView::handleLeftButtonDown` (`0x004d83d7`), `ZTMapView::handleLeftButtonUp` (`0x004d8533`, subsuming
/// compiler hot/cold split tails `0x0048cc9d` and `0x005e7db0`), and `ZTMapView::handleRightButtonUp` (`0x004f96fd`).
pub(crate) mod map_clicks {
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
                PLACE_ENTITY_ON_MAP, UNDO_LAST_ACTION_0, USE_CURSOR,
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
            fences_and_habitats, placement_checks, placement_preview, selection, temp_entities, undo_buffer,
            ErrorStringId, ZTMapView,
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

    const ENTITY_WORLD_POS: u32 = 0x114;
    const ENTITY_TYPE: u32 = 0x128;
    const ENTITY_ROTATION: u32 = 0x12c;
    const HELI_BASE_ID: u32 = 0x294;
    const ANIMAL_EGG: u32 = 0x395;
    const ANIMAL_NAME_STR: u32 = 0x26c;
    const SCENERY_TYPE_AUTOROTATE: u32 = 0x12d;
    const ANIMAL_TYPE_LAYS_EGGS: u32 = 0x404;
    const TANK_WATER_LEVEL: u32 = 0x188;

    const ZOO_ENTRANCE_ID_1: i32 = 0x1772;
    const ZOO_ENTRANCE_ID_2: i32 = 0x191e;
    const ZOO_ENTRANCE_ID_3: i32 = 0x1953;
    const HELI_STAFF_TYPE_ID: i32 = 0x254e;
    const HELI_PAD_TYPE_ID: i32 = 0x1f5f;

    fn bfuimgr_ptr() -> *const u32 {
        (get_module_base("zoo.exe") as u32 + BFUIMGR_RVA) as *const u32
    }

    fn entity_is(entity: u32, tag_rva: u32) -> bool {
        if entity == 0 {
            return false;
        }
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        entity_type != 0 && is_cast_class(entity_type, tag_rva)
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
                    let base_id: i32 = get_from_memory(hl + HELI_BASE_ID);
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
                if etype != 0 && !(is_cast_class(etype, CAST_ANIMAL_RVA) && get_from_memory::<u8>(new_sel + ANIMAL_EGG) != 0) {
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
                        let placed =
                            unsafe { PLACE_ENTITY_ON_MAP.hooked()(map_view as *const u32, ent as *const u32, cost, 0) }
                                as u32;
                        if placed != 0 {
                            any_placed = true;
                            last_placed_pos = get_from_memory(placed + ENTITY_WORLD_POS);
                            save_to_memory::<u32>(item + 0x10, 0);
                            if entity_is(placed, CAST_ANIMAL_RVA) && get_from_memory::<u8>(placed + ANIMAL_EGG) != 0 {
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
                                vanilla_string::assign(young_animal + ANIMAL_NAME_STR, last_entity + ANIMAL_NAME_STR);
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
            unsafe { UNDO_LAST_ACTION_0.hooked()(map_view as *const u32) };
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
}

/// Stage 7: Terraforming — `ZTEcon::canAfford`, `ZTMapView::commitTerraform`/`cancelTerraform`, and
/// `ZTTerraformMode` (17 detoured functions; `ZTTerraformMode::isTerraforming` at `0x00404fd2` is 4 bytes,
/// under `retour`'s 5-byte minimum, so it is provided as a Rust helper and left un-detoured).
pub(crate) mod terraform_mode {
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
        ztmapview::{selection, undo_buffer},
    };

    // Missing from `generated.rs` — surfaced for generator regeneration.
    pub(crate) use openzt_detour::generated::ztecon::CAN_AFFORD as ZTECON_CAN_AFFORD;
    pub(crate) use openzt_detour::generated::ztterraformmode::SET_TERRAFORM_BRUSH_SIZE;
    use openzt_detour::generated::bfuimgr::PLAY_SOUND;
    use openzt_detour::generated::ztmapview::SET_MAP_GRID;
    use openzt_detour::generated::ztui_main::SET_BULLDOZER_ENABLED;

    fn empty_pool_string() -> (u32, u32, u32) {
        let begin = crate::std_vectors::allocate(1);
        save_to_memory::<u8>(begin, 0);
        (begin, begin, begin + 1)
    }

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

    fn map_tile_ptr(map: u32, tx: i32, ty: i32) -> u32 {
        let width: i32 = get_from_memory(map + MAP_WIDTH);
        let height: i32 = get_from_memory(map + MAP_HEIGHT);
        if tx < 0 || ty < 0 || tx >= width || ty >= height {
            return 0;
        }
        let tiles: u32 = get_from_memory(map + MAP_TILES);
        tiles.wrapping_add(((width * ty + tx) as u32).wrapping_mul(TILE_SIZE))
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
}

/// Stage 8: Bulldozing — `ZTBulldozerMode` (13 functions) plus `ZTMapView::removeHighlightedEntity`
/// (`0x00509176`) and `ZTMapView::setBulldozer` (`0x005096e8`). `ZTBulldozerMode::removeMultipleEntities_tail_0x4fb418`
/// (`0x004fb418`) is a 10-instruction compiler hot/cold split block of `removeMultipleEntities` and is subsumed by
/// the `0x005092f4` detour.
pub(crate) mod bulldozer_mode {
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
        ztmapview::{removal, selection},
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

    fn is_cast_class(entity_type: u32, tag_rva: u32) -> bool {
        if entity_type == 0 {
            return false;
        }
        let tag = get_module_base("zoo.exe") as u32 + tag_rva;
        let f: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, 0x1c) };
        low_byte_bool(unsafe { f(entity_type, tag) })
    }

    fn is_valid_habitat(hab: u32) -> bool {
        if hab == 0 {
            return false;
        }
        let f: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hab, 0x20) };
        low_byte_bool(unsafe { f(hab) })
    }

    fn valid_habitat_at_tile(tile: u32) -> u32 {
        if tile == 0 {
            return 0;
        }
        let tx: i32 = get_from_memory(tile + TILE_X);
        let ty: i32 = get_from_memory(tile + TILE_Y);
        let hab = globals().zthabitatmgr().get_habitat_ptr(tx, ty);
        if is_valid_habitat(hab) { hab } else { 0 }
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

    fn map_tile_ptr(map: u32, tx: i32, ty: i32) -> u32 {
        let width: i32 = get_from_memory(map + MAP_WIDTH);
        let height: i32 = get_from_memory(map + MAP_HEIGHT);
        if tx < 0 || ty < 0 || tx >= width || ty >= height {
            return 0;
        }
        let tiles: u32 = get_from_memory(map + MAP_TILES);
        tiles + ((ty * width + tx) as u32) * TILE_SIZE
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
                    let filled2 = is_valid_habitat(hab2) && get_from_memory::<u32>(hab2 + 0x4) != 0;
                    let filled1 = is_valid_habitat(hab1) && get_from_memory::<u32>(hab1 + 0x4) != 0;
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
}

/// Stage 9: `ZTAssignHabitatMode` (`activate`, `checkMouseOverEntity` including its `0x005e60ce` hot/cold split tail,
/// `exit_override`, and `handleLeftButtonUp`).
pub(crate) mod assign_habitat_mode {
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
}

/// Stage 9: `ZTTankHeightMode` (`activate`, `handleLeftButtonDown`, `handleMouseMove`, `canAfford`,
/// `adjustPrice`, `handleLeftButtonUp`, `exit_override`, `checkHitTest`, `getMousePos`, `getHitBuffer`).
pub(crate) mod tank_height_mode {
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
        ztmapview::{terraform_mode, undo_buffer},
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

    fn empty_pool_string() -> (u32, u32, u32) {
        let p = crate::std_vectors::allocate(1);
        save_to_memory::<u8>(p, 0);
        (p, p, p + 1)
    }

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
}

/// Stage 9: `ZTUI::tankmodify` (`setSalinity`, `adjustTankHeight`, `adjustTankBase`, `drainTank`, `fillTank`).
pub(crate) mod tank_modify {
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
        util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
        zoostatus::ZooStatus,
        zthabitat::tank_exhibit::ZTTankExhibit,
        ztmapview::{terraform_mode, undo_buffer},
    };

    const TANK_PTR_RVA: u32 = 0x0023_9158;
    const BASE_COST_RVA: u32 = 0x0023_e454;
    const FRESH_COST_RVA: u32 = 0x0023_e464;
    const SALT_COST_RVA: u32 = 0x0023_e468;

    const TANK_OWNED_TILES: u32 = 0x40;
    const TANK_HEIGHT: u32 = 0x184;
    const TANK_FILLED: u32 = 0x198;
    const TANK_WALL_TYPE: u32 = 0x1a8;

    fn empty_pool_string() -> (u32, u32, u32) {
        let p = crate::std_vectors::allocate(1);
        save_to_memory::<u8>(p, 0);
        (p, p, p + 1)
    }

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
}
