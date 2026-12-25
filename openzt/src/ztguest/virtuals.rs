//! `ZTGuest`'s drawing virtuals and the small ones that forward to `ZTUnit`.
//!
//! Which guests `draw` draws follows two view flags of the world manager: one hides guests inside buildings whose config
//! lists `structures` under `Member`, the other hides every guest but the selected one and those inside such buildings.
//!
//! ## Differences from vanilla
//! - With no world manager nothing is drawn, where vanilla faults.
//! - Vanilla builds a temporary `std::string` to compare the `Member` keys against; the bytes are compared directly.

use openzt_detour::generated::ztguest::{DRAW, DRAW_AIINFO, FORCE_UIUPDATE, GET_HABITAT, GET_PATH_AWAY_FROM_TARGET, SET_RETURN_BUILDING_STRING, VF_RETURN0};
use openzt_detour::generated::ztui_guestinfo::FORCE_UPDATE;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfconfigfile,
    bfentity::{self, geometry::world_manager},
    bfuimgr,
    bfunit::{
        self,
        draw::{draw_line, AI_MGR_RVA, LINE_HEIGHT_RVA, TEXT_BUFFER_RVA},
    },
    globals::get_module_base,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, c_string_bytes},
    ztanimal::virtuals::AI_SHOW_STATS,
    ztgoalmaint::entity_casts_to,
    ztunit::ZTUnit,
};

const ENTITY_TYPE: u32 = 0x128;
const SCREEN_POSITION: u32 = 0xb4;
const DRAWN: u32 = 0x13e;
const GOAL: u32 = 0x170;
/// The position within the target tile, and that tile.
const TARGET_SUBPOSITION: u32 = 0x214;
const TARGET_TILE: u32 = 0x244;
const RETURN_BUILDING_STRING: u32 = 0x288;
/// The goals a guest uses a building with.
const BUILDING_GOALS: [u32; 3] = [0x68, 0x69, 0x6a];
const TILE_QUADRANTS: u32 = 0x4;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
/// Building type flags that rule out hiding its guests.
const TYPE_FLAG_A: u32 = 0x194;
const TYPE_FLAG_B: u32 = 0x1a6;
const VTABLE_TYPE_GET_CONFIG: u32 = 0x30;
/// `"Member"` and `"structures"`.
const MEMBER_SECTION_RVA: u32 = 0x0023_904c;
const STRUCTURES_RVA: u32 = 0x0023_cf4c;

const VIEW_FLAGS: u32 = 0x3e;
const SHOW_STRUCTURE_GUESTS: u8 = 0x2;
const SHOW_GUESTS: u8 = 0x4;
/// The map view's `list` whose first element's object is drawn even while guests are hidden.
const VIEW_LIST: u32 = 0x36c;

const VTABLE_GET_NON_PATH: u32 = 0x194;
const STATS_FORMAT_RVA: u32 = 0x0025_24dc;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// `ZTGuest::getHabitat` (`0x410ff9`).
pub(crate) fn get_habitat(this: u32) -> u32 {
    ZTUnit(this).get_habitat()
}

/// `ZTGuest::forceUIUpdate` (`0x431722`): refreshes the guest info panel.
pub(crate) fn force_ui_update() {
    unsafe { FORCE_UPDATE.original()(std::ptr::null()) };
}

/// `ZTGuest::getPathAwayFromTarget` (`0x50d14d`).
pub(crate) fn get_path_away_from_target(this: u32) -> bool {
    ZTUnit(this).get_path_away_from_target()
}

/// `ZTGuest::setReturnBuildingString(string)` (`0x596e27`).
pub(crate) fn set_return_building_string(this: u32, string: u32) {
    vanilla_string::assign(this + RETURN_BUILDING_STRING, string);
}

/// Whether `building`'s config lists `structures` among the keys of its `Member` section.
fn is_structures_member(building: u32) -> bool {
    let entity_type = word(building + ENTITY_TYPE);
    if get_from_memory::<u8>(entity_type + TYPE_FLAG_A) != 0 || get_from_memory::<u8>(entity_type + TYPE_FLAG_B) != 0 {
        return false;
    }
    let get_config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_TYPE_GET_CONFIG) };
    let config = unsafe { get_config(entity_type) };
    if config == 0 {
        return false;
    }
    let mut keys = [0u32; 3];
    let keys = keys.as_mut_ptr() as u32;
    bfconfigfile::get_keys(config, keys, module_address(MEMBER_SECTION_RVA));
    let structures = c_string_bytes(module_address(STRUCTURES_RVA));
    let found = (word(keys)..word(keys + 4)).step_by(4).any(|key| c_string_bytes(word(key)) == structures);
    vanilla_string::free_buffer(keys);
    found
}

/// Whether the guest is using a building that [`is_structures_member`].
fn is_inside_structure(this: u32) -> bool {
    if !BUILDING_GOALS.contains(&word(this + GOAL)) {
        return false;
    }
    let tile = word(this + TARGET_TILE);
    if tile == 0 {
        return false;
    }
    let [x, y]: [i32; 2] = get_from_memory(this + TARGET_SUBPOSITION);
    if !(0..0x40).contains(&x) || !(0..0x40).contains(&y) {
        return false;
    }
    let quadrant = ((x / 32) * 2 + y / 32) as u32;
    let building = word(tile + TILE_QUADRANTS + quadrant * 4);
    building != 0 && entity_casts_to(building, BUILDING_TAG_RVA) && is_structures_member(building)
}

/// The object of the first element of the map view's list, or `0` for an empty list.
fn first_listed_object() -> u32 {
    let head = word(bfuimgr::map_view() + VIEW_LIST);
    let first = word(head);
    if first == head {
        0
    } else {
        word(word(first + 8) + 0x10)
    }
}

/// `ZTGuest::draw(canvas, x, y, zoom, tint)` (`0x434029`): `BFEntity::draw` unless the view hides the guest.
pub(crate) unsafe fn draw(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    let world = world_manager();
    if world == 0 {
        return;
    }
    let flags: u8 = get_from_memory(world + VIEW_FLAGS);
    if flags & SHOW_STRUCTURE_GUESTS == 0 && is_inside_structure(this) {
        save_to_memory(this + DRAWN, 0u8);
        return;
    }
    if flags & SHOW_GUESTS == 0 {
        save_to_memory(this + DRAWN, 0u8);
        if this != first_listed_object() && !is_inside_structure(this) {
            return;
        }
    }
    save_to_memory(this + DRAWN, 1u8);
    unsafe { bfentity::draw::draw(this, canvas, x, y, zoom, tint) };
}

/// `ZTGuest::drawAIInfo(canvas, x, y, zoom)` (`0x619050`): a stat line, then `BFUnit`'s overlay a line higher.
pub(crate) unsafe fn draw_ai_info(this: u32, canvas: u32, x: i32, mut y: i32) {
    if word(word(module_address(AI_MGR_RVA)) + AI_SHOW_STATS) != 0 {
        let left = get_from_memory::<i32>(this + SCREEN_POSITION).wrapping_sub(x);
        let base: i32 = get_from_memory(this + SCREEN_POSITION + 4);
        y = y.wrapping_add(get_from_memory(module_address(LINE_HEIGHT_RVA)));
        let get_non_path: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_NON_PATH) };
        let non_path = unsafe { get_non_path(this) };
        let buffer = module_address(TEXT_BUFFER_RVA);
        let field = |offset: u32| word(this + offset);
        unsafe {
            crate::bfentity::draw::game_sprintf()(buffer, module_address(STATS_FORMAT_RVA), field(0x2a8), field(0x2b0), field(0x2b8), field(0x2c8), field(0x2c0), non_path);
            draw_line(canvas, buffer, left, base.wrapping_sub(y));
        }
    }
    unsafe { bfunit::draw::draw_ai_info(this, canvas, x, y) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_HABITAT)]
    unsafe extern "thiscall" fn get_habitat_detour(this: *const u32) -> i32 {
        get_habitat(this as u32) as i32
    }

    #[detour(FORCE_UIUPDATE)]
    unsafe extern "thiscall" fn force_ui_update_detour(_this: *const u32) {
        force_ui_update()
    }

    #[detour(DRAW)]
    unsafe extern "thiscall" fn draw_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw(this as u32, canvas as u32, x, y, zoom, tint as u32) }
    }

    #[detour(GET_PATH_AWAY_FROM_TARGET)]
    unsafe extern "thiscall" fn get_path_away_from_target_detour(this: *const u32) -> bool {
        get_path_away_from_target(this as u32)
    }

    #[detour(SET_RETURN_BUILDING_STRING)]
    unsafe extern "thiscall" fn set_return_building_string_detour(this: *const u32, string: *const u32) {
        set_return_building_string(this as u32, string as u32)
    }

    #[detour(VF_RETURN0)]
    unsafe extern "thiscall" fn return_false_detour(_this: *const u32, _a: u32, _b: bool) -> u8 {
        0
    }

    #[detour(DRAW_AIINFO)]
    unsafe extern "thiscall" fn draw_ai_info_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, _zoom: i32) {
        unsafe { draw_ai_info(this as u32, canvas as u32, x, y) }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztguest virtual detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
