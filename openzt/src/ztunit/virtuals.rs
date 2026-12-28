//! `ZTUnit`'s virtuals that forward to `BFUnit` or answer a constant, and its goal overlay. The unit subclasses whose
//! vtables hold these inherit them unchanged.
//!
//! Three constant virtuals on the unit vtables are folded with unrelated classes, so the generated table files them
//! elsewhere: `+0x15c` answers true (`UIElement::loadState`, `0x41215f`, held by every UI element too), `+0x220` and
//! `+0x224` answer zero to two arguments (`0x4f0b1e`), and `+0x2f8` answers zero to one (`0x619472`). Each ignores
//! `this` and its arguments, so one detour is right for every holder.

use openzt_detour::generated::{
    uielement::LOAD_STATE,
    ztassignhabitatmode::NULLSUB as RETURN_ZERO_ONE_ARGUMENT,
    ztmapview::VF_RETURN0 as RETURN_ZERO_TWO_ARGUMENTS,
    ztunit::{GET_RETURN_BUILDING_STRING, GET_TERRAIN_COST, INVALIDATE_TARGET, IS_NEED_SATISFIER, PICK_DEST, SHOW_GOAL_INFO},
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfunit::{self, BFUnit},
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, c_string_bytes, VanillaString},
    zthelicopter::{lazy_symbol, LazySymbol},
};

/// `ZTUnit::fencesOK` (`0x612edb`), which forwards an `AL` result that `generated.rs` omits.
pub(crate) const FENCES_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const bool, *const bool) -> u32> = FunctionDef::new(0x0061_2edb);

/// The `std::string` `getReturnBuildingString` answers with: a lazily built copy of `""`.
pub(crate) const RETURN_BUILDING_STRING: LazySymbol = LazySymbol { guard_rva: 0x0025_5a0c, string_rva: 0x0025_5a10, text_rva: 0x0023_8084, destructor: 0x0060_ca6f };

const GOAL: u32 = 0x170;
const SUBGOAL: u32 = 0x174;
/// Goals below this are `BFUnit`'s movement modes.
const FIRST_UNIT_GOAL: i32 = 100;
/// The goal and subgoal name tables, indexed by id.
const GOAL_NAMES_RVA: u32 = 0x0023_f134;
const SUBGOAL_NAMES_RVA: u32 = 0x0025_20ac;
/// `"goal: %s"` and `" subgoal: "`.
const GOAL_FORMAT_RVA: u32 = 0x0024_f1cc;
const SUBGOAL_PREFIX_RVA: u32 = 0x0024_f1c0;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// Appends the C string at `source` to the one at `target`.
fn append_c_string(target: u32, source: u32) {
    let end = target + c_string_bytes(target).len() as u32;
    for (address, byte) in (end..).zip(c_string_bytes(source).into_iter().chain([0])) {
        save_to_memory(address, byte);
    }
}

/// `ZTUnit::showGoalInfo(buffer, x, y, lineHeight, canvas)` (`0x6131c3`): draws the goal and subgoal names a line above
/// `*y`.
pub(crate) unsafe fn show_goal_info(this: u32, buffer: u32, x: u32, y: u32, line_height: i32, canvas: u32) {
    let goal: i32 = get_from_memory(this + GOAL);
    if goal < FIRST_UNIT_GOAL {
        unsafe { bfunit::draw::show_goal_info(this, buffer, x, y, line_height, canvas) };
        return;
    }
    let name: u32 = get_from_memory(module_address(GOAL_NAMES_RVA).wrapping_add((goal as u32).wrapping_mul(4)));
    let mut text = VanillaString::from_bytes(&c_string_bytes(name));
    let string = &raw mut text as u32;
    unsafe { crate::bfentity::draw::game_sprintf()(buffer, module_address(GOAL_FORMAT_RVA), text.words()[0]) };
    let subgoal: u32 = get_from_memory(this + SUBGOAL);
    let subgoal_name: u32 = get_from_memory(module_address(SUBGOAL_NAMES_RVA).wrapping_add(subgoal.wrapping_mul(4)));
    vanilla_string::assign_range(string, subgoal_name, subgoal_name + c_string_bytes(subgoal_name).len() as u32);
    append_c_string(buffer, module_address(SUBGOAL_PREFIX_RVA));
    append_c_string(buffer, text.words()[0]);
    let line = get_from_memory::<i32>(y).wrapping_sub(line_height);
    save_to_memory(y, line);
    unsafe { bfunit::draw::draw_line(canvas, buffer, get_from_memory(x), line) };
}

/// `ZTUnit::invalidateTarget` (`0x5b24ae`).
pub(crate) fn invalidate_target(this: u32) {
    BFUnit(this).invalidate_target();
}

/// `ZTUnit::pickDest(position)` (`0x613065`).
pub(crate) fn pick_dest(this: u32, position: u32) {
    BFUnit(this).pick_dest(position);
}

/// `ZTUnit::isNeedSatisfier(tile, position)` (`0x60c9b3`): no unit satisfies a need unless its class says so.
pub(crate) fn is_need_satisfier() -> u8 {
    0
}

/// `ZTUnit::getReturnBuildingString` (`0x60c9bd`).
pub(crate) fn get_return_building_string() -> u32 {
    lazy_symbol(RETURN_BUILDING_STRING)
}

/// The virtual at `+0x15c` (`0x41215f`): a load that reads nothing and succeeds.
pub(crate) fn load_nothing() -> u8 {
    1
}

/// The virtuals at `+0x220`/`+0x224` (`0x4f0b1e`) and `+0x2f8` (`0x619472`).
pub(crate) fn return_zero() -> u32 {
    0
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(LOAD_STATE)]
    unsafe extern "thiscall" fn load_nothing_detour(_this: *const u32, _file: *const u32, _version: u32) -> u8 {
        load_nothing()
    }

    #[detour(RETURN_ZERO_TWO_ARGUMENTS)]
    unsafe extern "thiscall" fn return_zero_two_detour(_this: *const u32, _a: u32, _b: u32) -> u32 {
        return_zero()
    }

    #[detour(RETURN_ZERO_ONE_ARGUMENT)]
    unsafe extern "thiscall" fn return_zero_one_detour(_this: *const u32, _a: u32) -> u32 {
        return_zero()
    }

    #[detour(SHOW_GOAL_INFO)]
    unsafe extern "thiscall" fn show_goal_info_detour(this: *const u32, buffer: *const i8, x: *const i32, y: *const i32, line_height: i32, canvas: *const u32) {
        unsafe { show_goal_info(this as u32, buffer as u32, x as u32, y as u32, line_height, canvas as u32) }
    }

    #[detour(INVALIDATE_TARGET)]
    unsafe extern "thiscall" fn invalidate_target_detour(this: *const u32) {
        invalidate_target(this as u32)
    }

    #[detour(PICK_DEST)]
    unsafe extern "thiscall" fn pick_dest_detour(this: *const u32, position: *const glam::IVec3) {
        pick_dest(this as u32, position as u32)
    }

    #[detour(IS_NEED_SATISFIER)]
    unsafe extern "thiscall" fn is_need_satisfier_detour(_this: *const u32, _tile: *const u32, _position: *const glam::IVec3) -> u8 {
        is_need_satisfier()
    }

    #[detour(GET_RETURN_BUILDING_STRING)]
    unsafe extern "thiscall" fn get_return_building_string_detour(_this: *const u32) -> *const u32 {
        get_return_building_string() as *const u32
    }

    #[detour(FENCES_OK)]
    unsafe extern "thiscall" fn fences_ok_detour(this: *const u32, tile: *const u32, direction: u32, penalty: *const bool, slowed: *const bool) -> u32 {
        u32::from(unsafe { BFUnit(this as u32).fences_ok(tile as u32, direction, penalty as *mut u8, slowed as *mut u8) })
    }

    #[detour(GET_TERRAIN_COST)]
    unsafe extern "thiscall" fn get_terrain_cost_detour(this: *const u32, tile: *const u32) -> i32 {
        BFUnit(this as u32).get_terrain_cost(tile as u32)
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztunit virtual detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
