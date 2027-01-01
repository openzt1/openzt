//! `ZTBuilding`'s drawing virtuals: `draw`, `drawUnderwaterSection`, `getAIInfoOn` and `drawAIInfo`.
//!
//! `draw` draws the building through `ZTScenery::draw`, then hands the users its slots show to `BFMap::drawSorterEntity`.
//! The world manager's view flag `0x2` shows structures; without it a building whose config lists `structures` under
//! `Member` is drawn only when it is the map view's first listed object.
//!
//! ## Differences from vanilla
//! - With no world manager nothing is drawn, where vanilla faults.
//! - A building whose type is not a `ZTBuildingType` draws no users, where vanilla faults.
//! - Vanilla builds temporary `std::string`s to compare the `Member` keys and to name the ini setting; the bytes are
//!   read directly.
//! - `drawAIInfo` formats each user into a larger buffer than vanilla's 256 bytes, and lists users as unfound with no
//!   world manager, where vanilla faults.

use std::mem::{offset_of, size_of};

use openzt_detour::generated::{
    bfmap::DRAW_SORTER_ENTITY,
    ztbuilding::{DRAW, DRAW_AIINFO, DRAW_UNDERWATER_SECTION, GET_AIINFO_ON},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{building_offsets, ZTBuilding};
use crate::{
    bfconfigfile, bfentity,
    bfentity::geometry::world_manager,
    bfentity::draw::game_sprintf,
    bfentitytype::{ZTBuildingSlotType, ZTBuildingType},
    bfinifile, bfuimgr,
    bfunit::draw::{draw_line, AI_MGR_RVA, LINE_HEIGHT_RVA, TEXT_BUFFER_RVA},
    globals::get_module_base,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, c_string_bytes},
    ztscenerytype::get_slot_ordering,
};

const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;
const DRAWN: u32 = 0x13e;
const VIEW_FLAGS: u32 = 0x3e;
const SHOW_STRUCTURES: u8 = 0x2;
const VTABLE_TYPE_GET_CONFIG: u32 = 0x30;
const VTABLE_SET_VISIBLE: u32 = 0xcc;
/// `"Member"` and `"structures"`.
const MEMBER_SECTION_RVA: u32 = 0x0023_904c;
const STRUCTURES_RVA: u32 = 0x0023_cf4c;
const TYPE_SLOTS: u32 = offset_of!(ZTBuildingType, slots) as u32;
const SLOT_RECORD_SIZE: u32 = size_of::<ZTBuildingSlotType>() as u32;
const SLOT_RECORD_SHOWS_USERS: u32 = offset_of!(ZTBuildingSlotType, has_draw_slots) as u32;
/// `"AI"` and `"ShowBuildingAIInfo"`, the setting's once-only flag and its value, and the AI manager's building toggle.
const AI_SECTION_RVA: u32 = 0x0023_8db0;
const AI_INFO_KEY_RVA: u32 = 0x0023_b91c;
const AI_INFO_READ_FLAG_RVA: u32 = 0x0023_8fc0;
const AI_INFO_SETTING_RVA: u32 = 0x0023_8fc8;

const NAME: u32 = crate::bfentity::NAME;
/// The mixer's screen position.
const SCREEN_X: u32 = 0xb4;
const SCREEN_Y: u32 = 0xb8;
const POSITION: u32 = crate::bfentity::POSITION;
const VTABLE_WORLD_GET_ENTITY: u32 = 0x24;
/// The users line takes no further user once it would pass this length.
const USERS_LINE_LIMIT: usize = 0xfa;
const USER_TEXT_SIZE: usize = 0x800;
const MAP_GRID_FORMAT_RVA: u32 = 0x0025_205c;
const USER_FORMAT_RVA: u32 = 0x0025_2050;
const UNFOUND_USER_RVA: u32 = 0x0025_2040;
/// `" "`.
const SEPARATOR_RVA: u32 = 0x0023_9110;
const OCCUPANCY_FORMAT_RVA: u32 = 0x0025_2038;
const TOTAL_USERS_FORMAT_RVA: u32 = 0x0025_2030;
const INCOME_FORMAT_RVA: u32 = 0x0025_2024;
/// `"%s"`.
const NAME_FORMAT_RVA: u32 = 0x0024_f24c;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

/// Whether the entity type's config lists `structures` among the keys of its `Member` section.
pub(crate) fn lists_structures(entity_type: u32) -> bool {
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

fn has_no_users(this: u32) -> bool {
    word(this + building_offsets::USERS) == word(this + building_offsets::USERS + 4)
}

/// `.hooked()` so that the live tests' recorder on this unported function sees the call.
fn draw_sorter_entity(entity: u32) {
    unsafe { DRAW_SORTER_ENTITY.hooked()(entity as *const i32) };
}

/// The index into a slot record's draw orders for the building's rotation.
fn facing_order(rotation: u32) -> i32 {
    match rotation {
        2 => 1,
        4 => 2,
        6 => 3,
        _ => 0,
    }
}

/// Draws the users of one slot: all of its draw users in the order the type gives for the building's rotation, or, for a
/// slot that does not show them, its top user. A top user that no longer qualifies is yanked and made visible.
unsafe fn draw_slot_users(building: ZTBuilding, building_type: u32, index: u32) {
    let records = word(building_type + TYPE_SLOTS);
    let count = (word(building_type + TYPE_SLOTS + 4).wrapping_sub(records) as i32 / SLOT_RECORD_SIZE as i32) as u32;
    let shows_users = index < count && byte(records + index * SLOT_RECORD_SIZE + SLOT_RECORD_SHOWS_USERS) != 0;
    if shows_users {
        let ordering = unsafe { get_slot_ordering(building_type, index, facing_order(word(building.0 + ENTITY_ROTATION))) };
        let entries = (word(ordering + 4).wrapping_sub(word(ordering)) as i32 >> 2) as u32;
        for entry in 0..entries {
            let position = word(word(ordering) + entry * 4);
            let user = word(building.slot(index).draw_users().0.wrapping_add(position.wrapping_mul(4)));
            if user != 0 {
                draw_sorter_entity(user);
            }
        }
        return;
    }
    let (user, drawable) = building.slot(index).top_user();
    if user == 0 {
        return;
    }
    if drawable {
        draw_sorter_entity(user);
    } else {
        building.yank_user(user);
        let set_visible: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(user, VTABLE_SET_VISIBLE) };
        unsafe { set_visible(user, 1) };
    }
}

/// `ZTBuilding::draw(canvas, x, y, zoom, tint)` (`0x433aaf`).
pub(crate) unsafe fn draw(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    let world = world_manager();
    if world == 0 {
        return;
    }
    let building = ZTBuilding(this);
    if byte(world + VIEW_FLAGS) & SHOW_STRUCTURES == 0 && this != bfuimgr::map_view_first_listed_object() && lists_structures(building.entity_type()) {
        save_to_memory(this + DRAWN, 0u8);
        return;
    }
    save_to_memory(this + DRAWN, 1u8);
    if has_no_users(this) {
        unsafe { crate::ztscenery::draw(this, canvas, x, y, zoom, tint) };
        return;
    }
    if byte(building.entity_type() + offset_of!(ZTBuildingType, hide_building) as u32) == 0 {
        unsafe { crate::ztscenery::draw(this, canvas, x, y, zoom, tint) };
    }
    let entity_type = building.entity_type();
    let flag = |offset: usize| byte(entity_type + offset as u32) != 0;
    if !flag(offset_of!(ZTBuildingType, draw_user)) && (flag(offset_of!(ZTBuildingType, hide_user)) || flag(offset_of!(ZTBuildingType, user_stays_outside))) {
        return;
    }
    let slots = building.slot_count();
    let building_type = building.building_type();
    if building_type == 0 {
        return;
    }
    for index in 0..slots.max(0) as u32 {
        unsafe { draw_slot_users(building, building_type, index) };
    }
}

/// `ZTBuilding::drawUnderwaterSection(canvas, x, y, zoom, tint)` (`0x4a7972`): nothing while a building that hides
/// itself has users.
pub(crate) unsafe fn draw_underwater_section(this: u32, canvas: u32, zoom: i32, tint: u32) {
    if has_no_users(this) || byte(ZTBuilding(this).entity_type() + offset_of!(ZTBuildingType, hide_building) as u32) == 0 {
        unsafe { bfentity::draw::draw_underwater_section(this, canvas, zoom, tint) };
    }
}

/// `ZTBuilding::getAIInfoOn` (`0x433b0e`): the `ShowBuildingAIInfo` setting, read once, and the AI manager's toggle.
pub(crate) fn get_ai_info_on() -> u32 {
    let read = module_address(AI_INFO_READ_FLAG_RVA);
    if byte(read) & 1 == 0 {
        save_to_memory(read, byte(read) | 1);
        // `BFIniFile::read` takes anything whose first word is a `char*`.
        let section = module_address(AI_SECTION_RVA);
        let key = module_address(AI_INFO_KEY_RVA);
        let value = bfinifile::read(&section as *const u32 as u32, &key as *const u32 as u32, 0);
        save_to_memory(module_address(AI_INFO_SETTING_RVA), value);
    }
    if word(module_address(AI_INFO_SETTING_RVA)) == 0 {
        return 0;
    }
    let ai = word(module_address(AI_MGR_RVA));
    u32::from(ai != 0 && word(ai + crate::ztaimgr::manager::aimgr_offsets::SHOW_AI_INFO) != 0)
}

/// Appends the C string bytes of `source` to the C string at `target`.
fn append(target: u32, source: &[u8]) {
    let end = target + c_string_bytes(target).len() as u32;
    for (address, byte) in (end..).zip(source.iter().copied().chain([0])) {
        save_to_memory(address, byte);
    }
}

/// `ZTBuilding::drawAIInfo(canvas, x, y, zoom)` (`0x611764`); `zoom` is unused. Lines go up from the sprite: the map
/// square while frozen detail is on; for a building with slots its users, occupancy, total users and income; then its
/// name.
pub(crate) unsafe fn draw_ai_info(this: u32, canvas: u32, x: i32, y: i32) {
    let x = get_from_memory::<i32>(this + SCREEN_X).wrapping_sub(x);
    let mut y = get_from_memory::<i32>(this + SCREEN_Y).wrapping_sub(y);
    let line_height = get_from_memory::<i32>(module_address(LINE_HEIGHT_RVA));
    let buffer = module_address(TEXT_BUFFER_RVA);
    let sprintf = unsafe { game_sprintf() };
    let mut line = || {
        y = y.wrapping_sub(line_height);
        unsafe { draw_line(canvas, buffer, x, y) };
    };

    let ai = word(module_address(AI_MGR_RVA));
    if ai != 0 && word(ai + crate::ztaimgr::manager::aimgr_offsets::SHOW_POSITION) != 0 {
        let tile_x = get_from_memory::<i32>(this + POSITION) / 64;
        let tile_y = get_from_memory::<i32>(this + POSITION + 4) / 64;
        unsafe { sprintf(buffer, module_address(MAP_GRID_FORMAT_RVA), tile_x, tile_y) };
        line();
    }
    if ZTBuilding(this).slot_count() != 0 {
        save_to_memory(buffer, 0u8);
        let world = world_manager();
        let mut user = word(this + building_offsets::USERS);
        while user != word(this + building_offsets::USERS + 4) {
            let (id, location) = (word(user), word(user + 4));
            let entity = if world == 0 {
                0
            } else {
                let get_entity: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = unsafe { virtual_method(world, VTABLE_WORLD_GET_ENTITY) };
                unsafe { get_entity(world, id, 1) }
            };
            let mut text = [0u8; USER_TEXT_SIZE];
            let text = text.as_mut_ptr() as u32;
            unsafe {
                if entity != 0 {
                    sprintf(text, module_address(USER_FORMAT_RVA), word(entity + NAME), location);
                } else {
                    sprintf(text, module_address(UNFOUND_USER_RVA));
                }
            }
            let text = c_string_bytes(text);
            if c_string_bytes(buffer).len() + text.len() > USERS_LINE_LIMIT {
                break;
            }
            append(buffer, &text);
            append(buffer, &c_string_bytes(module_address(SEPARATOR_RVA)));
            user += 8;
        }
        line();
        unsafe {
            sprintf(buffer, module_address(OCCUPANCY_FORMAT_RVA), word(this + building_offsets::OCCUPANCY));
            line();
            sprintf(buffer, module_address(TOTAL_USERS_FORMAT_RVA), word(this + building_offsets::TOTAL_USERS));
            line();
            sprintf(buffer, module_address(INCOME_FORMAT_RVA), f64::from(get_from_memory::<f32>(this + building_offsets::TOTAL_INCOME)));
            line();
        }
    }
    unsafe { sprintf(buffer, module_address(NAME_FORMAT_RVA), word(this + NAME)) };
    line();
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(DRAW_AIINFO)]
    unsafe extern "thiscall" fn draw_ai_info_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, _zoom: i32) {
        unsafe { draw_ai_info(this as u32, canvas as u32, x, y) }
    }

    #[detour(DRAW)]
    unsafe extern "thiscall" fn draw_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw(this as u32, canvas as u32, x, y, zoom, tint as u32) }
    }

    #[detour(DRAW_UNDERWATER_SECTION)]
    unsafe extern "thiscall" fn draw_underwater_section_detour(this: *const u32, canvas: *const u32, _x: i32, _y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw_underwater_section(this as u32, canvas as u32, zoom, tint as u32) }
    }

    #[detour(GET_AIINFO_ON)]
    unsafe extern "thiscall" fn get_ai_info_on_detour(_this: *const u32) -> u32 {
        get_ai_info_on()
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztbuilding draw detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn status() -> Vec<(&'static str, bool)> {
    detours::status()
}
