//! `ZTAnimal`'s drawing virtuals and the small ones that forward to its base classes.
//!
//! ## Differences from vanilla
//! - `draw` draws no status icons for a type that is not a `ZTAnimalType`, or with no world manager, where vanilla faults.

use openzt_detour::generated::{
    gxmixer::DRAW as MIXER_DRAW,
    ztanimal::{DRAW, DRAW_AIINFO, FORCE_UIUPDATE, GET_HABITAT_FROM_VA, PICK_DEST, VF_RETURN0_0, VF_RETURN0_1},
    ztui_animalinfo::FORCE_UPDATE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{self, geometry::world_manager},
    bfunit::{
        self,
        draw::{draw_line, AI_MGR_RVA, LINE_HEIGHT_RVA, TEXT_BUFFER_RVA},
    },
    globals::get_module_base,
    gxmixer, ztunit,
    ztanimal::ANIMAL_TYPE_TAG_RVA,
    ztunit::ZTUnit,
    util::{get_from_memory, save_to_memory, virtual_method},
};

const ENTITY_TYPE: u32 = 0x128;
const SCREEN_POSITION: u32 = 0xb4;
/// `vector<{u8 layer, i32 time}>` of the status icons drawn over the animal, and the flag that shows them.
const ICONS_BEGIN: u32 = crate::ztanimal::animal_offsets::FACES;
const ICONS_END: u32 = crate::ztanimal::animal_offsets::FACES + 4;
const ICON_SIZE: u32 = 8;
const TYPE_ICON_OFFSET_Y: u32 = 0x41c;
const VTABLE_TYPE_IS_CAST_CLASS: u32 = 0x1c;
/// The two status icon mixers inside the world manager, and a mixer's screen position.
const LAYER_MIXER: u32 = 0xc0;
const BASE_MIXER: u32 = 0x128;
const MIXER_SCREEN: u32 = 0x40;

/// The `ZTAIMgr` toggle for the animal and guest stat lines.
pub(crate) const AI_SHOW_STATS: u32 = 0x100;
const VTABLE_IS_DOING_SHOW: u32 = 0x22c;
const STATS_FORMAT_RVA: u32 = 0x0025_2420;
const FAMILY_FORMAT_RVA: u32 = 0x0025_23f4;
const WATER_FORMAT_RVA: u32 = 0x0025_23b0;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// `ZTAnimal::forceUIUpdate` (`0x4279c3`): refreshes the animal info panel.
pub(crate) fn force_ui_update() {
    crate::ztanimal::ZTAnimal::refresh_selected_animal_habitat_rating();
    unsafe { FORCE_UPDATE.original()(std::ptr::null()) };
}

fn is_animal_type(entity_type: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u8 = unsafe { virtual_method(entity_type, VTABLE_TYPE_IS_CAST_CLASS) };
    unsafe { is_cast_class(entity_type, module_address(ANIMAL_TYPE_TAG_RVA)) != 0 }
}

/// `ZTAnimal::draw(canvas, x, y, zoom, tint)` (`0x433933`): the sprite, then the status icons at the same position.
pub(crate) unsafe fn draw(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    unsafe { bfentity::draw::draw(this, canvas, x, y, zoom, tint) };
    if get_from_memory::<u8>(this + crate::ztanimal::animal_offsets::HAS_FACES) == 0 {
        return;
    }
    let world = world_manager();
    if world == 0 {
        return;
    }
    let position: [u32; 3] = get_from_memory(this + SCREEN_POSITION);
    save_to_memory(world + LAYER_MIXER + MIXER_SCREEN, position);
    save_to_memory(world + BASE_MIXER + MIXER_SCREEN, position);
    let entity_type = word(this + ENTITY_TYPE);
    if !is_animal_type(entity_type) {
        return;
    }
    let offset_y: i32 = get_from_memory(entity_type + TYPE_ICON_OFFSET_Y);
    let mut icon = word(this + ICONS_BEGIN);
    while icon != word(this + ICONS_END) {
        let mixer = world + if get_from_memory::<u8>(icon) == 0 { BASE_MIXER } else { LAYER_MIXER };
        unsafe {
            gxmixer::set_time(mixer, get_from_memory(icon + 4), 0);
            MIXER_DRAW.original()(mixer as *const u32, canvas as *const u32, x, offset_y.wrapping_add(y), zoom, std::ptr::null());
        }
        icon += ICON_SIZE;
    }
}

/// `ZTAnimal::drawAIInfo(canvas, x, y, zoom)` (`0x613641`): three stat lines downwards, then `BFUnit`'s overlay a line
/// higher.
pub(crate) unsafe fn draw_ai_info(this: u32, canvas: u32, x: i32, mut y: i32) {
    if word(word(module_address(AI_MGR_RVA)) + AI_SHOW_STATS) != 0 {
        let line_height: i32 = get_from_memory(module_address(LINE_HEIGHT_RVA));
        let left = get_from_memory::<i32>(this + SCREEN_POSITION).wrapping_sub(x);
        y = y.wrapping_add(line_height);
        let mut top = get_from_memory::<i32>(this + SCREEN_POSITION + 4).wrapping_sub(y);
        let buffer = module_address(TEXT_BUFFER_RVA);
        let sprintf = unsafe { crate::bfentity::draw::game_sprintf() };
        let field = |offset: u32| word(this + offset);
        let byte = |offset: u32| u32::from(get_from_memory::<u8>(this + offset));
        unsafe {
            sprintf(buffer, module_address(STATS_FORMAT_RVA), field(crate::ztanimal::animal_offsets::HAPPINESS), field(crate::ztanimal::animal_offsets::HUNGER), field(crate::ztanimal::animal_offsets::HEALTH), field(crate::ztanimal::animal_offsets::TIREDNESS));
            draw_line(canvas, buffer, left, top);
            sprintf(buffer, module_address(FAMILY_FORMAT_RVA), field(crate::ztanimal::animal_offsets::MATE_ID), field(crate::ztanimal::animal_offsets::PARENT_MATE_ID), field(crate::ztanimal::animal_offsets::PARENT_ID), field(crate::ztunit::unit_offsets::PREDATOR), field(crate::ztanimal::animal_offsets::TARGET_UNIT_ID));
            top = top.wrapping_add(line_height);
            draw_line(canvas, buffer, left, top);
            let water = field(0x380);
            let is_doing_show: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(this, VTABLE_IS_DOING_SHOW);
            let doing_show = is_doing_show(this) & 0xff;
            sprintf(buffer, module_address(WATER_FORMAT_RVA), water, byte(0x20e), byte(0x210), byte(crate::ztanimal::animal_offsets::RAMPAGING), byte(crate::ztanimal::animal_offsets::TARGETING_BUILDING), doing_show);
            draw_line(canvas, buffer, left, top.wrapping_add(line_height));
        }
    }
    unsafe { bfunit::draw::draw_ai_info(this, canvas, x, y) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(FORCE_UIUPDATE)]
    unsafe extern "thiscall" fn force_ui_update_detour(_this: *const u32) {
        force_ui_update()
    }

    #[detour(DRAW)]
    unsafe extern "thiscall" fn draw_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw(this as u32, canvas as u32, x, y, zoom, tint as u32) }
    }

    #[detour(VF_RETURN0_0)]
    unsafe extern "thiscall" fn return_zero_detour(_this: *const u32, _a: u32, _b: u32, _c: u32) -> u32 {
        0
    }

    #[detour(VF_RETURN0_1)]
    unsafe extern "thiscall" fn return_false_detour(_this: *const u32, _a: u32, _b: u32, _c: u32) -> u8 {
        0
    }

    #[detour(DRAW_AIINFO)]
    unsafe extern "thiscall" fn draw_ai_info_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, _zoom: i32) {
        unsafe { draw_ai_info(this as u32, canvas as u32, x, y) }
    }

    #[detour(PICK_DEST)]
    unsafe extern "thiscall" fn pick_dest_detour(this: *const u32, position: *const glam::IVec3) {
        ztunit::virtuals::pick_dest(this as u32, position as u32)
    }

    #[detour(GET_HABITAT_FROM_VA)]
    unsafe extern "thiscall" fn get_habitat_from_va_detour(this: *const u32) -> u32 {
        ZTUnit(this as u32).get_habitat_from_va()
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztanimal virtual detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
