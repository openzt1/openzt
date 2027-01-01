//! `BFUnit`'s AI debug overlay (`drawAIInfo`, `showGoalInfo`) and its two constant virtuals.
//!
//! `drawAIInfo` writes one line per fact above the sprite, moving up by the line height each time, building the text in
//! vanilla's own global buffer and string. Which facts are shown follows the `ZTAIMgr` debug toggles.
//!
//! ## Differences from vanilla
//! - The text colour is always white; vanilla leaves the colour word's fourth byte to whatever the stack held.
//! - An animation with no name is handed to `sprintf` as a null string, where vanilla faults copying it.

use openzt_detour::generated::{
    bfunit::{DRAW_AIINFO, GET_NON_PATH_COST, SHOW_GOAL_INFO, VF_RETURN0},
    gxcanvas::STRING,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::BFUnit;
use crate::{
    bfentity::draw::game_sprintf,
    globals::get_module_base,
    gxmixer,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, c_string_bytes},
};

const POSITION_X: u32 = crate::bfentity::POSITION;
const POSITION_Y: u32 = 0x118;
const ENTITY_TYPE: u32 = 0x128;
const ID: u32 = crate::bfentity::ID;
const NAME: u32 = crate::bfentity::NAME;
const MIXER: u32 = 0x74;
/// The mixer's screen position.
const SCREEN_X: u32 = 0xb4;
const SCREEN_Y: u32 = 0xb8;
/// The embedded behavior set, its name, current call and child.
const BEHAVIOR_SET: u32 = 0x14;
const SET_CALL: u32 = 0x34;
const SET_NAME: u32 = 0x40;
const SET_CHILD: u32 = 0x4c;
/// The behavior set's call history, a `vector<string>`.
const HISTORY_BEGIN: u32 = 0x14;
const HISTORY_END: u32 = 0x18;
const STRING_SIZE: i32 = 0xc;
const PENDING_CALL: u32 = 0xdc;
const GOAL_MODE: u32 = 0x170;
const FROZEN: u32 = crate::ztunit::unit_offsets::FINISHED;
const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const ANIM_DATA: u32 = 0x14;
const DATA_NAME: u32 = 0x08;

const VTABLE_TYPE_IS_CAST_CLASS: u32 = 0x1c;
const VTABLE_SHOW_GOAL_INFO: u32 = 0x1dc;

const AI_FROZEN_DETAIL: u32 = 0xfc;
const AI_SHOW_ID: u32 = 0xf8;
const AI_SHOW_CALLS: u32 = 0x108;
const AI_SHOW_ANIM: u32 = crate::bfentity::POSITION;
const AI_SHOW_GOAL: u32 = 0x118;

pub(crate) const AI_MGR_RVA: u32 = 0x0023_8098;
pub(crate) const LINE_HEIGHT_RVA: u32 = 0x0023_6170;
/// The global `std::string` each overlay line's text goes through, and the `sprintf` buffer.
const TEXT_STRING_RVA: u32 = 0x0024_8770;
pub(crate) const TEXT_BUFFER_RVA: u32 = 0x0025_43b8;
/// The class-tag string object `drawAIInfo` asks the type to be castable to.
const TYPE_TAG_RVA: u32 = 0x0023_86b0;
/// The goal mode names: `""`, `"random"`, `"special"`.
const GOAL_MODE_NAMES_RVA: u32 = 0x0024_6240;

const TOP_CALL_FORMAT_RVA: u32 = 0x0024_f1b0;
const BOTTOM_CALL_FORMAT_RVA: u32 = 0x0024_f1a0;
const FRAME_FORMAT_RVA: u32 = 0x0024_f190;
const HISTORY_FORMAT_RVA: u32 = 0x0024_f188;
const PENDING_FORMAT_RVA: u32 = 0x0024_f180;
const AT_TILE_FORMAT_RVA: u32 = 0x0024_f168;
const MOVING_FORMAT_RVA: u32 = 0x0024_f148;
const FROZEN_FORMAT_RVA: u32 = 0x0024_f138;
const ID_FORMAT_RVA: u32 = 0x0024_f128;
const GOAL_FORMAT_RVA: u32 = 0x0024_f1cc;
/// `" subgoal: "`.
const SUBGOAL_RVA: u32 = 0x0024_f1c0;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// Draws the C string at `text` in white.
pub(crate) unsafe fn draw_line(canvas: u32, text: u32, x: i32, y: i32) {
    let white = 0x00ff_ffffu32;
    unsafe { STRING.original()(canvas as *const u32, text, &raw const white, x, y) };
}

/// `BFUnit::getNonPathCost` (`0x4113d7`), and the other virtuals folded onto it.
pub(crate) fn get_non_path_cost() -> u32 {
    1
}

/// The virtual at `+0x1f4` (`0x61ff2f`): false.
pub(crate) fn return_false() -> u8 {
    0
}

/// `BFUnit::showGoalInfo(buffer, x, y, lineHeight, canvas)` (`0x602b6a`): draws the goal mode a line above `*y`.
pub(crate) unsafe fn show_goal_info(this: u32, buffer: u32, x: u32, y: u32, line_height: i32, canvas: u32) {
    let name = word(module_address(GOAL_MODE_NAMES_RVA) + word(this + GOAL_MODE) * 4);
    unsafe { game_sprintf()(buffer, module_address(GOAL_FORMAT_RVA), name) };
    let end = buffer + c_string_bytes(buffer).len() as u32;
    for (address, byte) in (end..).zip(c_string_bytes(module_address(SUBGOAL_RVA)).into_iter().chain([0])) {
        save_to_memory(address, byte);
    }
    let line = get_from_memory::<i32>(y).wrapping_sub(line_height);
    save_to_memory(y, line);
    unsafe { draw_line(canvas, buffer, get_from_memory(x), line) };
}

/// The overlay's cursor and the global text state it builds each line in.
struct Overlay {
    canvas: u32,
    x: i32,
    y: i32,
}

impl Overlay {
    fn buffer() -> u32 {
        module_address(TEXT_BUFFER_RVA)
    }

    /// Copies the `std::string` at `source` into the global string and returns its characters.
    fn text(source: u32) -> u32 {
        let target = module_address(TEXT_STRING_RVA);
        if source != target {
            vanilla_string::assign_range(target, word(source), word(source + 4));
        }
        word(target)
    }

    unsafe fn line(&mut self) {
        self.y = self.y.wrapping_sub(get_from_memory(module_address(LINE_HEIGHT_RVA)));
        unsafe { draw_line(self.canvas, Self::buffer(), self.x, self.y) };
    }
}

/// `BFUnit::drawAIInfo(canvas, x, y, zoom)` (`0x602481`); `zoom` is unused.
pub(crate) unsafe fn draw_ai_info(this: u32, canvas: u32, x: i32, y: i32) {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return;
    }
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u8 = unsafe { virtual_method(entity_type, VTABLE_TYPE_IS_CAST_CLASS) };
    if unsafe { is_cast_class(entity_type, module_address(TYPE_TAG_RVA)) } == 0 {
        return;
    }
    let mut overlay = Overlay { canvas, x: get_from_memory::<i32>(this + SCREEN_X).wrapping_sub(x), y: get_from_memory::<i32>(this + SCREEN_Y).wrapping_sub(y) };
    let buffer = Overlay::buffer();
    let toggle = |offset: u32| word(word(module_address(AI_MGR_RVA)) + offset) != 0;
    let format = |rva: u32| module_address(rva);
    let sprintf = unsafe { game_sprintf() };

    if toggle(AI_SHOW_CALLS) {
        unsafe {
            sprintf(buffer, format(TOP_CALL_FORMAT_RVA), Overlay::text(this + BEHAVIOR_SET + SET_CALL));
            overlay.line();
        }
        let mut set = this + BEHAVIOR_SET;
        while word(set + SET_CHILD) != 0 {
            set = word(set + SET_CHILD);
        }
        unsafe {
            sprintf(buffer, format(BOTTOM_CALL_FORMAT_RVA), Overlay::text(set + SET_CALL));
            overlay.line();
        }
    }
    if toggle(AI_SHOW_ANIM) {
        let anim = unsafe { gxmixer::get_anim(this + MIXER) };
        if anim != 0 {
            let data = word(anim + ANIM_DATA);
            let name = if data == 0 { 0 } else { word(data + DATA_NAME) };
            let text = if name == 0 { Vec::new() } else { c_string_bytes(name) };
            for (index, byte) in text.into_iter().chain([0]).enumerate() {
                save_to_memory(buffer + index as u32, byte);
            }
            unsafe {
                let frame = gxmixer::get_current_frame(this + MIXER);
                sprintf(buffer, format(FRAME_FORMAT_RVA), name, frame);
                overlay.line();
            }
        }
    }
    if toggle(AI_SHOW_GOAL) {
        let show: unsafe extern "thiscall" fn(u32, u32, *mut i32, *mut i32, i32, u32) = unsafe { virtual_method(this, VTABLE_SHOW_GOAL_INFO) };
        let line_height = get_from_memory(module_address(LINE_HEIGHT_RVA));
        unsafe { show(this, buffer, &raw mut overlay.x, &raw mut overlay.y, line_height, canvas) };
    }
    let history = (word(this + HISTORY_END).wrapping_sub(word(this + HISTORY_BEGIN)) as i32) / STRING_SIZE;
    if history > 0 {
        let last = word(this + HISTORY_END) - STRING_SIZE as u32;
        unsafe {
            sprintf(buffer, format(HISTORY_FORMAT_RVA), history + 1, Overlay::text(last));
            overlay.line();
        }
    }
    let pending = Overlay::text(this + PENDING_CALL);
    if word(module_address(TEXT_STRING_RVA) + 4) != pending {
        unsafe {
            sprintf(buffer, format(PENDING_FORMAT_RVA), pending);
            overlay.line();
        }
    }
    let name = word(this + BEHAVIOR_SET + SET_NAME);
    let frozen = get_from_memory::<u8>(this + FROZEN) as u32;
    if toggle(AI_FROZEN_DETAIL) {
        let tile_x = get_from_memory::<i32>(this + POSITION_X) / 64;
        let tile_y = get_from_memory::<i32>(this + POSITION_Y) / 64;
        let destination = BFUnit(this).get_dest_tile();
        unsafe {
            if destination != 0 && (tile_x != get_from_memory(destination + TILE_X) || tile_y != get_from_memory(destination + TILE_Y)) {
                sprintf(buffer, format(MOVING_FORMAT_RVA), name, tile_x, tile_y, word(destination + TILE_X), word(destination + TILE_Y), frozen);
            } else {
                sprintf(buffer, format(AT_TILE_FORMAT_RVA), name, tile_x, tile_y, frozen);
            }
        }
    } else {
        unsafe { sprintf(buffer, format(FROZEN_FORMAT_RVA), name, frozen) };
    }
    unsafe { overlay.line() };
    if toggle(AI_SHOW_ID) {
        unsafe {
            sprintf(buffer, format(ID_FORMAT_RVA), word(this + NAME), word(this + ID));
            overlay.line();
        }
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_NON_PATH_COST)]
    unsafe extern "thiscall" fn get_non_path_cost_detour(_this: *const u32) -> u32 {
        get_non_path_cost()
    }

    #[detour(VF_RETURN0)]
    unsafe extern "thiscall" fn return_false_detour(_this: *const u32, _position: *const glam::IVec3) -> u8 {
        return_false()
    }

    #[detour(SHOW_GOAL_INFO)]
    unsafe extern "thiscall" fn show_goal_info_detour(this: *const u32, buffer: *const i8, x: *const i32, y: *const i32, line_height: i32, canvas: *const u32) {
        unsafe { show_goal_info(this as u32, buffer as u32, x as u32, y as u32, line_height, canvas as u32) }
    }

    #[detour(DRAW_AIINFO)]
    unsafe extern "thiscall" fn draw_ai_info_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, _zoom: i32) {
        unsafe { draw_ai_info(this as u32, canvas as u32, x, y) }
    }

}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit draw detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
