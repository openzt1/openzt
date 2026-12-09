//! The config loaders of `ZTStaffType` and its four subclasses (`ZTKeeperType`, `ZTMaintType`, `ZTGuideType`,
//! `ZTHelicopterType`), 13 detours in one `#[detour_mod]` per class so a single class can be switched off:
//!
//! - `ZTStaffType::loadCharacteristics_noargs` (`0x4c3081`) and `loadCharacteristics` (`0x4c3783`).
//! - `ZTKeeperType::loadCharacteristics_noargs` (`0x4c32bd`) and `loadCharacteristics` (`0x4c34ae`).
//! - `ZTMaintType::loadCharacteristics_noargs` (`0x4c3bb3`) and `loadCharacteristics` (`0x4c3d44`).
//! - `ZTGuideType::loadCharacteristics_noargs` (`0x4c3ee2`), `loadCharacteristics` (`0x4c406f`), `loadIcons_noargs`
//!   (`0x4c2fd6`), `loadGlobalCharacteristics` (`0x4c3470`), `loadAIPrefs` (`0x4c3486`) and `getAnimRoot` (`0x4a9170`).
//! - `ZTHelicopterType::loadCharacteristics_noargs` (`0x4c42ff`).
//!
//! Every config read goes through vanilla's `BFConfigFile`/`BFEntityType` getters on the config vanilla's `setType`
//! already loaded, and the type is written in place at its vanilla offsets. Strings, vectors and the
//! `cTrainingIconName` list pointer stay vanilla-owned: a `std::string` field is overwritten through vanilla's own
//! `assign(first, last)` (`0x406c55`), a vector through the same growth vanilla uses.
//!
//! ## Shape shared by the five `loadCharacteristics_noargs`
//! 1. The class's base loader runs first (`ZTUnitType`'s for the staff root, the staff root's for its subclasses; the
//!    chain is a Rust call, never the parent's detoured address) and the class writes its defaults, before the config
//!    check, so a type with no config keeps the defaults and returns the base result.
//! 2. With a config, `loadCharacteristics` runs for `<default subtype>/` (result replaces the base result, `true`
//!    passed as the log flag). An empty default subtype, or a failed load, runs it again with an empty prefix and ANDs the
//!    result in; the failure is already in the result.
//! 3. When the zt sub type (`+0xa4`) differs from the default subtype, `loadCharacteristics` and the parent class's
//!    `loadCharacteristics` run again for `<zt sub type>/` (results ignored).
//! 4. The staff root alone then ANDs in `loadColorRepInfo` (vtable `+0xa0`) over `<zt sub type>/colorrep` when the type's
//!    `cIsColorReplaced` byte (`+0x5a`) is set.
//!
//! The log flag every `loadCharacteristics` receives is never read.
//!
//! ## Keyed readers
//! `ZTStaffType::loadCharacteristics` (false with no config, else true) reads `<prefix>Characteristics/Strings`
//! (`cGeneralInfoTextName`, `cPlaqueImageName`, the `cTrainingIconName` list pointer) when the section has keys, then
//! `<prefix>Characteristics/Integers` (`cWorkCheck`, `cChaseCheck`, `cDutiesTextID`, `cWeaponRange`, `cMonthlyCost`,
//! `cIsColorReplaced`, `cTrainingTooltip`) when that has keys. The keeper, maintenance and guide readers read their own
//! integer keys the same way. The keeper's `cSicklyAnimalPct` is the process global `GLOBAL_KEEPER_SICKLY_ANIMAL_PCT`.
//! The guide reader writes its four defaults after the config check and before the key read.
//!
//! ## Differences from vanilla
//! - Returns are a clean `0`/`1`.
//! - `ZTGuideType::loadAIPrefs` skips a null `GLOBAL_ZTAIMgr` where vanilla dereferences it.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfconfigfile::{GET_FLOAT as CONFIG_GET_FLOAT, GET_INT as CONFIG_GET_INT},
    bfentitytype::{GET_INT, LOAD_ICONS},
    bfinifile::READ as INI_READ,
    msvc_std_basic_string::ASSIGN_RANGE_0X406C55,
    ztguidetype::{
        GET_ANIM_ROOT as GUIDE_GET_ANIM_ROOT, LOAD_AIPREFS as GUIDE_LOAD_AIPREFS, LOAD_CHARACTERISTICS as GUIDE_LOAD_CHARACTERISTICS,
        LOAD_CHARACTERISTICS_NOARGS as GUIDE_LOAD_CHARACTERISTICS_NOARGS, LOAD_GLOBAL_CHARACTERISTICS as GUIDE_LOAD_GLOBAL_CHARACTERISTICS,
        LOAD_ICONS_NOARGS as GUIDE_LOAD_ICONS_NOARGS,
    },
    zthelicoptertype::LOAD_CHARACTERISTICS_NOARGS as HELICOPTER_LOAD_CHARACTERISTICS_NOARGS,
    ztkeepertype::{LOAD_CHARACTERISTICS as KEEPER_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as KEEPER_LOAD_CHARACTERISTICS_NOARGS},
    ztmainttype::{LOAD_CHARACTERISTICS as MAINT_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as MAINT_LOAD_CHARACTERISTICS_NOARGS},
    ztstafftype::{LOAD_CHARACTERISTICS as STAFF_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as STAFF_LOAD_CHARACTERISTICS_NOARGS},
    ztunittype::{
        LOAD_CHARACTERISTICS as UNIT_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as UNIT_LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS as UNIT_LOAD_GLOBAL_CHARACTERISTICS,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{get_array, get_string, BFEntityType, ZTGuideType, ZTHelicopterType, ZTKeeperType, ZTMaintType, ZTStaffType};
use crate::bfunittype::ScratchConfig;
use crate::util::{low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};
use crate::vanilla_vector::assign_words;
use crate::ztanimaltype_config::{concat_section, int_list, keys_non_empty, own_config, read_u8, rva, string_list_ptr, with_suffix};
use crate::ztscenerytype_config::{global_file_path, read_u32};
use crate::ztunittypes::SICKLY_ANIMAL_PCT_RVA;

const DEFAULT_SUBTYPE: u32 = offset_of!(BFEntityType, default_subtype) as u32;
const ZT_TYPE: u32 = offset_of!(BFEntityType, zt_type) as u32;
const ZT_SUB_TYPE: u32 = offset_of!(BFEntityType, zt_sub_type) as u32;
const IS_COLOR_REPLACED: u32 = 0x5a;
const AI_PREFS_WORD: u32 = 0x128;
const UNIT_MONTHLY_COST_SOURCE: u32 = 0x12c;

const WORK_CHECK: u32 = offset_of!(ZTStaffType, work_check) as u32;
const CHASE_CHECK: u32 = offset_of!(ZTStaffType, chase_check) as u32;
const MONTHLY_COST: u32 = offset_of!(ZTStaffType, monthly_cost) as u32;
const PLAQUE_IMAGE_NAME: u32 = offset_of!(ZTStaffType, plaque_image_name) as u32;
const GENERAL_INFO_TEXT_NAME: u32 = offset_of!(ZTStaffType, general_info_text_name) as u32;
const TRAINING_ICON_LIST: u32 = offset_of!(ZTStaffType, training_icon_list) as u32;
const TRAINING_TOOLTIP_IDS: u32 = offset_of!(ZTStaffType, training_tooltip_ids) as u32;
const DUTIES_TEXT_ID: u32 = offset_of!(ZTStaffType, duties_text_id) as u32;
const WEAPON_RANGE: u32 = offset_of!(ZTStaffType, weapon_range) as u32;
const DIRTY_FLAGS: u32 = offset_of!(ZTStaffType, dirty_flags) as u32;

const KEEPER_FOOD_UNITS_SECOND: u32 = offset_of!(ZTKeeperType, food_units_second) as u32;
const KEEPER_CLEAN_TIME: u32 = offset_of!(ZTKeeperType, clean_time) as u32;
const KEEPER_HEAL_UNITS_SECOND: u32 = offset_of!(ZTKeeperType, heal_units_second) as u32;
const KEEPER_FOOD_PER_TILE: u32 = offset_of!(ZTKeeperType, food_per_tile) as u32;
const KEEPER_CLEAN_TANK_PCT: u32 = offset_of!(ZTKeeperType, clean_tank_pct) as u32;
const KEEPER_CLEAN_TANK_THRESHOLD: u32 = offset_of!(ZTKeeperType, clean_tank_threshold) as u32;
const KEEPER_DIRT: u32 = offset_of!(ZTKeeperType, dirt) as u32;

const MAINT_CLEAN_TRASH_RADIUS: u32 = offset_of!(ZTMaintType, clean_trash_radius) as u32;
const MAINT_FIX_FENCE_MODIFIER: u32 = offset_of!(ZTMaintType, fix_fence_modifier) as u32;
const MAINT_CLEAR_INVALID_LIST_INTERVAL: u32 = offset_of!(ZTMaintType, clear_invalid_list_interval) as u32;

const GUIDE_INFORM_GUEST_TIME: u32 = offset_of!(ZTGuideType, inform_guest_time) as u32;
const GUIDE_TOUR_GUIDE_BONUS: u32 = offset_of!(ZTGuideType, tour_guide_bonus) as u32;
const GUIDE_CROWD_CHECK: u32 = offset_of!(ZTGuideType, crowd_check) as u32;
const GUIDE_CROWD_RADIUS: u32 = offset_of!(ZTGuideType, crowd_radius) as u32;
const GUIDE_FOLLOW_CHANCE: u32 = offset_of!(ZTGuideType, follow_chance) as u32;
const GUIDE_MAX_GROUP_SIZE: u32 = offset_of!(ZTGuideType, max_group_size) as u32;

const HELICOPTER_LOOP_SOUND_NAME: u32 = offset_of!(ZTHelicopterType, loop_sound_name) as u32;
const HELICOPTER_LOOP_SOUND_ATTEN: u32 = offset_of!(ZTHelicopterType, loop_sound_atten) as u32;

const VTABLE_LOAD_COLOR_REP_INFO: u32 = 0xa0;
const AI_MGR_PREFS_ENABLED_OFFSET: u32 = 0xf4;

const _: () = {
    assert!(DEFAULT_SUBTYPE == 0x10 && ZT_TYPE == 0x98 && ZT_SUB_TYPE == 0xa4);
    assert!(WORK_CHECK == 0x1b4 && CHASE_CHECK == 0x1b8 && MONTHLY_COST == 0x1bc);
    assert!(PLAQUE_IMAGE_NAME == 0x1c0 && GENERAL_INFO_TEXT_NAME == 0x1cc && TRAINING_ICON_LIST == 0x1d8);
    assert!(TRAINING_TOOLTIP_IDS == 0x1dc && DUTIES_TEXT_ID == 0x1e8 && WEAPON_RANGE == 0x1ec && DIRTY_FLAGS == 0x1f0);
    assert!(KEEPER_FOOD_UNITS_SECOND == 0x1f4 && KEEPER_CLEAN_TIME == 0x1f8 && KEEPER_HEAL_UNITS_SECOND == 0x1fc);
    assert!(KEEPER_FOOD_PER_TILE == 0x200 && KEEPER_CLEAN_TANK_PCT == 0x204 && KEEPER_CLEAN_TANK_THRESHOLD == 0x208 && KEEPER_DIRT == 0x20c);
    assert!(MAINT_CLEAN_TRASH_RADIUS == 0x1f4 && MAINT_FIX_FENCE_MODIFIER == 0x1f8 && MAINT_CLEAR_INVALID_LIST_INTERVAL == 0x1fc);
    assert!(GUIDE_INFORM_GUEST_TIME == 0x1f4 && GUIDE_TOUR_GUIDE_BONUS == 0x1f8 && GUIDE_CROWD_CHECK == 0x1fc);
    assert!(GUIDE_CROWD_RADIUS == 0x200 && GUIDE_FOLLOW_CHANCE == 0x204 && GUIDE_MAX_GROUP_SIZE == 0x208);
    assert!(HELICOPTER_LOOP_SOUND_NAME == 0x1f4 && HELICOPTER_LOOP_SOUND_ATTEN == 0x1f8);
};

/// Data addresses and config strings as RVAs from the `zoo.exe` base.
pub(crate) mod names {
    pub(crate) const SLASH_RVA: u32 = 0x0023_80a4;
    pub(crate) const COLOR_REP_RVA: u32 = 0x0023_feac;
    pub(crate) const GLOBAL_AI_MGR_RVA: u32 = 0x0023_8098;
    pub(crate) const INI_SECTION_AI_RVA: u32 = 0x0023_8db0;
    pub(crate) const INI_KEY_SHOW_STAFF_AI_INFO_RVA: u32 = 0x0025_2000;
    pub(crate) const CLASS_TAG_STAFF_RVA: u32 = 0x0023_8710;
    pub(crate) const GUIDE_GLOBAL_LOADED_FLAG_RVA: u32 = 0x0024_0a19;

    pub(crate) const SECTION_INTEGERS_RVA: u32 = 0x0023_f870;
    pub(crate) const SECTION_STRINGS_RVA: u32 = 0x0023_f9e8;

    pub(crate) const KEY_GENERAL_INFO_TEXT_NAME_RVA: u32 = 0x0023_fc08;
    pub(crate) const KEY_PLAQUE_IMAGE_NAME_RVA: u32 = 0x0023_fbf4;
    pub(crate) const KEY_TRAINING_ICON_NAME_RVA: u32 = 0x0024_0a6c;
    pub(crate) const KEY_WORK_CHECK_RVA: u32 = 0x0024_0a60;
    pub(crate) const KEY_CHASE_CHECK_RVA: u32 = 0x0023_fea0;
    pub(crate) const KEY_DUTIES_TEXT_ID_RVA: u32 = 0x0024_0a50;
    pub(crate) const KEY_WEAPON_RANGE_RVA: u32 = 0x0024_0a40;
    pub(crate) const KEY_MONTHLY_COST_RVA: u32 = 0x0024_0a30;
    pub(crate) const KEY_IS_COLOR_REPLACED_RVA: u32 = 0x0023_fe44;
    pub(crate) const KEY_TRAINING_TOOLTIP_RVA: u32 = 0x0024_0a1c;

    pub(crate) const KEY_FOOD_UNITS_SECOND_RVA: u32 = 0x0024_0a08;
    pub(crate) const KEY_CLEAN_TIME_RVA: u32 = 0x0024_09fc;
    pub(crate) const KEY_HEAL_UNITS_SECOND_RVA: u32 = 0x0024_09e8;
    pub(crate) const KEY_FOOD_PER_TILE_RVA: u32 = 0x0024_09d8;
    pub(crate) const KEY_SICKLY_ANIMAL_PCT_RVA: u32 = 0x0024_09c4;
    pub(crate) const KEY_CLEAN_TANK_PCT_RVA: u32 = 0x0024_09b4;
    pub(crate) const KEY_CLEAN_TANK_THRESHOLD_RVA: u32 = 0x0024_09a0;
    pub(crate) const KEY_DIRT_RVA: u32 = 0x0024_0998;

    pub(crate) const KEY_CLEAN_TRASH_RADIUS_RVA: u32 = 0x0024_0ab0;
    pub(crate) const KEY_FIX_FENCE_MODIFIER_RVA: u32 = 0x0024_0a9c;
    pub(crate) const KEY_CLEAR_INVALID_LIST_INTERVAL_RVA: u32 = 0x0024_0a80;

    pub(crate) const KEY_INFORM_GUEST_TIME_RVA: u32 = 0x0023_8fd0;
    pub(crate) const KEY_TOUR_GUIDE_BONUS_RVA: u32 = 0x0024_0b00;
    pub(crate) const KEY_CROWD_CHECK_RVA: u32 = 0x0024_0af4;
    pub(crate) const KEY_CROWD_RADIUS_RVA: u32 = 0x0024_0ae4;
    pub(crate) const KEY_FOLLOW_CHANCE_RVA: u32 = 0x0024_0ad4;
    pub(crate) const KEY_MAX_GROUP_SIZE_RVA: u32 = 0x0024_0ac4;

    pub(crate) const KEY_LOOP_SOUND_NAME_RVA: u32 = 0x0024_0b74;
    pub(crate) const KEY_LOOP_SOUND_ATTEN_RVA: u32 = 0x0024_0b64;
}

type LoadFn = unsafe fn(this: u32, prefix: u32, log_error: bool) -> bool;

/// Overwrites the vanilla string at `string` with the C string at `text` through vanilla's `assign(first, last)`.
unsafe fn assign_string(string: u32, text: u32) {
    let length = c_string_bytes(text).len() as u32;
    unsafe { ASSIGN_RANGE_0X406C55.original()(string as *const c_void, text as *const u32, (text + length) as *const u32, 0) };
}

/// One integer key read from `section` (a NUL-terminated buffer) into the field at `offset`, with the type's own config.
unsafe fn read_int(this: u32, section: &[u8], key_rva: u32, offset: u32) -> bool {
    low_byte_bool(unsafe {
        GET_INT.hooked()(this as *const u32, section.as_ptr() as *const i8, rva(key_rva) as *const i8, (this + offset) as *mut i32, std::ptr::null(), false)
    })
}

unsafe fn default_subtype_stage(this: u32, mut ok: bool, load: LoadFn) -> bool {
    let default_subtype = object_bytes(this + DEFAULT_SUBTYPE);
    let mut run_empty = default_subtype.is_empty();
    if !run_empty {
        let prefix = with_suffix(&default_subtype, names::SLASH_RVA);
        ok = unsafe { load(this, prefix.as_ptr() as u32, true) };
        if !ok {
            run_empty = true;
        }
    }
    if run_empty {
        let empty = VanillaString::from_bytes(&[]);
        ok &= unsafe { load(this, empty.as_ptr() as u32, true) };
    }
    ok
}

/// Runs each of `loads` over `<name>/` when the string at `name_offset` differs from the default subtype.
unsafe fn named_stage(this: u32, name_offset: u32, loads: &[LoadFn]) {
    let name = object_bytes(this + name_offset);
    if name != object_bytes(this + DEFAULT_SUBTYPE) {
        let prefix = with_suffix(&name, names::SLASH_RVA);
        for load in loads {
            unsafe { load(this, prefix.as_ptr() as u32, false) };
        }
    }
}

unsafe fn unit_load_characteristics(this: u32, prefix: u32, _log_error: bool) -> bool {
    unsafe { UNIT_LOAD_CHARACTERISTICS.original()(this as *const u32, prefix as *const i32, 0) }
}

unsafe fn load_color_rep_info(this: u32, section: &[u8]) -> bool {
    let method: unsafe extern "thiscall" fn(u32, *const u8, u32) -> u32 = unsafe { virtual_method(this, VTABLE_LOAD_COLOR_REP_INFO) };
    low_byte_bool(unsafe { method(this, section.as_ptr(), 0) })
}

// ---------------------------------------------------------------------------
// ZTStaffType
// ---------------------------------------------------------------------------

/// `ZTStaffType::loadCharacteristics` (`0x4c3783`).
pub(crate) unsafe fn staff_load_characteristics(this: u32, prefix_string: u32, _log_error: bool) -> bool {
    let config = own_config(this);
    if config == 0 {
        return false;
    }
    let prefix = object_bytes(prefix_string);

    let strings = concat_section(&prefix, names::SECTION_STRINGS_RVA);
    if unsafe { keys_non_empty(config, &strings) } {
        let mut text = 0u32;
        let out = &mut text as *mut u32 as u32;
        if unsafe { get_string(this, strings.as_ptr() as u32, rva(names::KEY_GENERAL_INFO_TEXT_NAME_RVA), out, 0, false) } {
            unsafe { assign_string(this + GENERAL_INFO_TEXT_NAME, text) };
        }
        if unsafe { get_string(this, strings.as_ptr() as u32, rva(names::KEY_PLAQUE_IMAGE_NAME_RVA), out, 0, false) } {
            unsafe { assign_string(this + PLAQUE_IMAGE_NAME, text) };
        }
        let icons = unsafe { string_list_ptr(config, strings.as_ptr() as u32, rva(names::KEY_TRAINING_ICON_NAME_RVA)) };
        if icons != 0 {
            save_to_memory::<u32>(this + TRAINING_ICON_LIST, icons);
        }
    }

    let integers = concat_section(&prefix, names::SECTION_INTEGERS_RVA);
    if unsafe { keys_non_empty(config, &integers) } {
        unsafe {
            read_int(this, &integers, names::KEY_WORK_CHECK_RVA, WORK_CHECK);
            read_int(this, &integers, names::KEY_CHASE_CHECK_RVA, CHASE_CHECK);
            read_int(this, &integers, names::KEY_DUTIES_TEXT_ID_RVA, DUTIES_TEXT_ID);
            read_int(this, &integers, names::KEY_WEAPON_RANGE_RVA, WEAPON_RANGE);
            CONFIG_GET_FLOAT.original()(config as *const u32, integers.as_ptr() as u32, rva(names::KEY_MONTHLY_COST_RVA), (this + MONTHLY_COST) as *const f32);
        }
        let mut color_replaced = 1i32;
        unsafe {
            CONFIG_GET_INT.original()(config as *const u32, integers.as_ptr() as u32, rva(names::KEY_IS_COLOR_REPLACED_RVA), &mut color_replaced as *mut i32 as *const u32);
        }
        save_to_memory::<u8>(this + IS_COLOR_REPLACED, (color_replaced == 1) as u8);

        let tooltips = unsafe { int_list(config, integers.as_ptr() as u32, rva(names::KEY_TRAINING_TOOLTIP_RVA)) };
        if tooltips.end().wrapping_sub(tooltips.begin()) >> 2 != 0 {
            assign_words(this + TRAINING_TOOLTIP_IDS, tooltips.begin(), tooltips.end());
        }
    }
    true
}

/// `ZTStaffType::loadCharacteristics_noargs` (`0x4c3081`).
pub(crate) unsafe fn staff_load_characteristics_noargs(this: u32) -> bool {
    save_to_memory::<u16>(this + DIRTY_FLAGS, 0);
    let mut ok = unsafe { UNIT_LOAD_CHARACTERISTICS_NOARGS.original()(this as *const u32) };
    save_to_memory::<i32>(this + WORK_CHECK, 5);
    save_to_memory::<i32>(this + CHASE_CHECK, 2);
    save_to_memory::<u32>(this + MONTHLY_COST, read_u32(this + UNIT_MONTHLY_COST_SOURCE));

    if own_config(this) == 0 {
        return ok;
    }
    ok = unsafe { default_subtype_stage(this, ok, staff_load_characteristics) };
    unsafe { named_stage(this, ZT_SUB_TYPE, &[staff_load_characteristics, unit_load_characteristics]) };

    if read_u8(this + IS_COLOR_REPLACED) != 0 {
        let section = concat_section(&object_bytes(this + ZT_SUB_TYPE), names::COLOR_REP_RVA);
        ok &= unsafe { load_color_rep_info(this, &section) };
    }
    ok
}

// ---------------------------------------------------------------------------
// ZTKeeperType
// ---------------------------------------------------------------------------

/// `ZTKeeperType::loadCharacteristics` (`0x4c34ae`).
pub(crate) unsafe fn keeper_load_characteristics(this: u32, prefix_string: u32, _log_error: bool) -> bool {
    let config = own_config(this);
    if config == 0 {
        return false;
    }
    let mut ok = true;
    let integers = concat_section(&object_bytes(prefix_string), names::SECTION_INTEGERS_RVA);
    if unsafe { keys_non_empty(config, &integers) } {
        let food_units = unsafe { read_int(this, &integers, names::KEY_FOOD_UNITS_SECOND_RVA, KEEPER_FOOD_UNITS_SECOND) };
        let clean_time = unsafe { read_int(this, &integers, names::KEY_CLEAN_TIME_RVA, KEEPER_CLEAN_TIME) };
        let heal_units = unsafe { read_int(this, &integers, names::KEY_HEAL_UNITS_SECOND_RVA, KEEPER_HEAL_UNITS_SECOND) };
        let food_per_tile = unsafe { read_int(this, &integers, names::KEY_FOOD_PER_TILE_RVA, KEEPER_FOOD_PER_TILE) };
        let sickly = low_byte_bool(unsafe {
            GET_INT.hooked()(
                this as *const u32,
                integers.as_ptr() as *const i8,
                rva(names::KEY_SICKLY_ANIMAL_PCT_RVA) as *const i8,
                rva(SICKLY_ANIMAL_PCT_RVA) as *mut i32,
                std::ptr::null(),
                false,
            )
        });
        ok = food_units & clean_time & heal_units & food_per_tile & sickly;
        unsafe {
            read_int(this, &integers, names::KEY_CLEAN_TANK_PCT_RVA, KEEPER_CLEAN_TANK_PCT);
            read_int(this, &integers, names::KEY_CLEAN_TANK_THRESHOLD_RVA, KEEPER_CLEAN_TANK_THRESHOLD);
            get_array(this, integers.as_ptr() as u32, rva(names::KEY_DIRT_RVA), this + KEEPER_DIRT, 0, false);
        }
    }
    ok
}

/// `ZTKeeperType::loadCharacteristics_noargs` (`0x4c32bd`).
pub(crate) unsafe fn keeper_load_characteristics_noargs(this: u32) -> bool {
    let mut ok = unsafe { staff_load_characteristics_noargs(this) };
    save_to_memory::<i32>(this + KEEPER_FOOD_UNITS_SECOND, 10);
    save_to_memory::<i32>(this + KEEPER_CLEAN_TIME, 2);
    save_to_memory::<i32>(this + KEEPER_HEAL_UNITS_SECOND, 10);
    save_to_memory::<i32>(this + KEEPER_FOOD_PER_TILE, 100);
    save_to_memory::<i32>(rva(SICKLY_ANIMAL_PCT_RVA), 10);
    save_to_memory::<i32>(this + KEEPER_CLEAN_TANK_PCT, 10);
    save_to_memory::<i32>(this + KEEPER_CLEAN_TANK_THRESHOLD, 100);

    if own_config(this) == 0 {
        return ok;
    }
    ok = unsafe { default_subtype_stage(this, ok, keeper_load_characteristics) };
    unsafe { named_stage(this, ZT_SUB_TYPE, &[keeper_load_characteristics, staff_load_characteristics]) };
    ok
}

// ---------------------------------------------------------------------------
// ZTMaintType
// ---------------------------------------------------------------------------

/// `ZTMaintType::loadCharacteristics` (`0x4c3d44`).
pub(crate) unsafe fn maint_load_characteristics(this: u32, prefix_string: u32, _log_error: bool) -> bool {
    let config = own_config(this);
    if config == 0 {
        return false;
    }
    let integers = concat_section(&object_bytes(prefix_string), names::SECTION_INTEGERS_RVA);
    if unsafe { keys_non_empty(config, &integers) } {
        unsafe {
            read_int(this, &integers, names::KEY_CLEAN_TRASH_RADIUS_RVA, MAINT_CLEAN_TRASH_RADIUS);
            read_int(this, &integers, names::KEY_FIX_FENCE_MODIFIER_RVA, MAINT_FIX_FENCE_MODIFIER);
            read_int(this, &integers, names::KEY_CLEAR_INVALID_LIST_INTERVAL_RVA, MAINT_CLEAR_INVALID_LIST_INTERVAL);
        }
    }
    true
}

/// `ZTMaintType::loadCharacteristics_noargs` (`0x4c3bb3`).
pub(crate) unsafe fn maint_load_characteristics_noargs(this: u32) -> bool {
    let mut ok = unsafe { staff_load_characteristics_noargs(this) };
    save_to_memory::<i32>(this + MAINT_CLEAN_TRASH_RADIUS, 0);
    save_to_memory::<i32>(this + MAINT_FIX_FENCE_MODIFIER, 0);
    save_to_memory::<i32>(this + MAINT_CLEAR_INVALID_LIST_INTERVAL, 10000);

    if own_config(this) == 0 {
        return ok;
    }
    ok = unsafe { default_subtype_stage(this, ok, maint_load_characteristics) };
    unsafe { named_stage(this, ZT_SUB_TYPE, &[maint_load_characteristics, staff_load_characteristics]) };
    ok
}

// ---------------------------------------------------------------------------
// ZTGuideType
// ---------------------------------------------------------------------------

/// `ZTGuideType::loadCharacteristics` (`0x4c406f`): the four crowd defaults are written once a config exists, before the
/// key read.
pub(crate) unsafe fn guide_load_characteristics(this: u32, prefix_string: u32, _log_error: bool) -> bool {
    let config = own_config(this);
    if config == 0 {
        return false;
    }
    let mut ok = true;
    save_to_memory::<i32>(this + GUIDE_CROWD_CHECK, 10);
    save_to_memory::<i32>(this + GUIDE_CROWD_RADIUS, 2);
    save_to_memory::<i32>(this + GUIDE_FOLLOW_CHANCE, 0x32);
    save_to_memory::<i32>(this + GUIDE_MAX_GROUP_SIZE, 0xc);

    let integers = concat_section(&object_bytes(prefix_string), names::SECTION_INTEGERS_RVA);
    if unsafe { keys_non_empty(config, &integers) } {
        const KEYS: [(u32, u32); 6] = [
            (names::KEY_INFORM_GUEST_TIME_RVA, GUIDE_INFORM_GUEST_TIME),
            (names::KEY_TOUR_GUIDE_BONUS_RVA, GUIDE_TOUR_GUIDE_BONUS),
            (names::KEY_CROWD_CHECK_RVA, GUIDE_CROWD_CHECK),
            (names::KEY_CROWD_RADIUS_RVA, GUIDE_CROWD_RADIUS),
            (names::KEY_FOLLOW_CHANCE_RVA, GUIDE_FOLLOW_CHANCE),
            (names::KEY_MAX_GROUP_SIZE_RVA, GUIDE_MAX_GROUP_SIZE),
        ];
        for (key_rva, offset) in KEYS {
            ok &= unsafe { read_int(this, &integers, key_rva, offset) };
        }
    }
    ok
}

/// `ZTGuideType::loadCharacteristics_noargs` (`0x4c3ee2`).
pub(crate) unsafe fn guide_load_characteristics_noargs(this: u32) -> bool {
    let mut ok = unsafe { staff_load_characteristics_noargs(this) };
    save_to_memory::<i32>(this + GUIDE_INFORM_GUEST_TIME, 5);
    save_to_memory::<i32>(this + GUIDE_TOUR_GUIDE_BONUS, 5);

    if own_config(this) == 0 {
        return ok;
    }
    ok = unsafe { default_subtype_stage(this, ok, guide_load_characteristics) };
    unsafe { named_stage(this, ZT_SUB_TYPE, &[guide_load_characteristics, staff_load_characteristics]) };
    ok
}

/// `ZTGuideType::loadIcons_noargs` (`0x4c2fd6`): `BFEntityType::loadIcons` over `<zt sub type>/`, its low byte returned.
pub(crate) unsafe fn guide_load_icons_noargs(this: u32) -> bool {
    let prefix = with_suffix(&object_bytes(this + ZT_SUB_TYPE), names::SLASH_RVA);
    low_byte_bool(unsafe { LOAD_ICONS.hooked()(this as *const u32, prefix.as_ptr()) })
}

/// `ZTGuideType::loadGlobalCharacteristics` (`0x4c3470`): once per process (vanilla's flag byte). `ZTUnitType`'s global
/// loader runs (result ignored), then `<CAST_ZTStaff>.ai` is loaded into a scratch `BFConfigFile` and discarded. The
/// flag is set whether or not the load worked; the result is the load's alone.
pub(crate) unsafe fn guide_load_global_characteristics(this: u32) -> bool {
    let flag = rva(names::GUIDE_GLOBAL_LOADED_FLAG_RVA);
    if read_u8(flag) != 0 {
        return true;
    }
    unsafe { UNIT_LOAD_GLOBAL_CHARACTERISTICS.original()(this as *const u32) };

    let path = global_file_path(&object_bytes(rva(names::CLASS_TAG_STAFF_RVA)));
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let attempted = unsafe { config.attempt(&path) };
    unsafe { config.release() };
    save_to_memory::<u8>(flag, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    attempted
}

/// The `ShowXAIInfo` ini read shared by the guide and guest `loadAIPrefs`: with the AI manager's `+0xf4` word set, the
/// type's `+0x128` word becomes `BFIniFile::read("AI", key, current)`. Always true.
pub(crate) unsafe fn load_ai_prefs_with_key(this: u32, key_rva: u32) -> bool {
    let ai_mgr = read_u32(rva(names::GLOBAL_AI_MGR_RVA));
    if ai_mgr == 0 || read_u32(ai_mgr + AI_MGR_PREFS_ENABLED_OFFSET) == 0 {
        return true;
    }
    let key = VanillaString::from_bytes(&c_string_bytes(rva(key_rva)));
    let section = VanillaString::from_bytes(&c_string_bytes(rva(names::INI_SECTION_AI_RVA)));
    let current = read_u32(this + AI_PREFS_WORD);
    let updated = unsafe { INI_READ.original()(section.as_ptr(), key.as_ptr(), current) };
    save_to_memory::<u32>(this + AI_PREFS_WORD, updated);
    true
}

/// `ZTGuideType::loadAIPrefs` (`0x4c3486`).
pub(crate) unsafe fn guide_load_ai_prefs(this: u32) -> bool {
    unsafe { load_ai_prefs_with_key(this, names::INI_KEY_SHOW_STAFF_AI_INFO_RVA) }
}

/// `ZTGuideType::getAnimRoot` (`0x4a9170`): `ZTStaff/`, then `<zt type>/` when the type has a name, then `<zt sub type>/`
/// when it also has a sub type, written as a vanilla string to `out`. Returns `out`.
pub(crate) unsafe fn guide_get_anim_root(this: u32, out: u32) -> u32 {
    let mut root = object_bytes(rva(names::CLASS_TAG_STAFF_RVA));
    root.extend(c_string_bytes(rva(names::SLASH_RVA)));
    let type_name = object_bytes(this + ZT_TYPE);
    if !type_name.is_empty() {
        root.extend(type_name);
        root.extend(c_string_bytes(rva(names::SLASH_RVA)));
        let sub_type = object_bytes(this + ZT_SUB_TYPE);
        if !sub_type.is_empty() {
            root.extend(sub_type);
            root.extend(c_string_bytes(rva(names::SLASH_RVA)));
        }
    }
    let words = VanillaString::from_bytes(&root).release();
    for (index, word) in words.into_iter().enumerate() {
        save_to_memory::<u32>(out + index as u32 * 4, word);
    }
    out
}

// ---------------------------------------------------------------------------
// ZTHelicopterType
// ---------------------------------------------------------------------------

/// `ZTHelicopterType::loadCharacteristics_noargs` (`0x4c42ff`): the staff loader, then `cLoopSoundName` and
/// `cLoopSoundAtten` read straight into the type when it has a config.
pub(crate) unsafe fn helicopter_load_characteristics_noargs(this: u32) -> bool {
    let ok = unsafe { staff_load_characteristics_noargs(this) };
    if own_config(this) != 0 {
        unsafe {
            get_string(this, rva(names::SECTION_STRINGS_RVA), rva(names::KEY_LOOP_SOUND_NAME_RVA), this + HELICOPTER_LOOP_SOUND_NAME, 0, false);
            GET_INT.hooked()(
                this as *const u32,
                rva(names::SECTION_INTEGERS_RVA) as *const i8,
                rva(names::KEY_LOOP_SOUND_ATTEN_RVA) as *const i8,
                (this + HELICOPTER_LOOP_SOUND_ATTEN) as *mut i32,
                std::ptr::null(),
                false,
            );
        }
    }
    ok
}

// ---------------------------------------------------------------------------
// Detours and wiring
// ---------------------------------------------------------------------------

#[detour_mod]
mod staff_detours {
    use super::*;

    #[detour(STAFF_LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const u32) -> bool {
        unsafe { staff_load_characteristics_noargs(this as u32) }
    }

    #[detour(STAFF_LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, prefix: *const i32, log_error: u32) -> bool {
        unsafe { staff_load_characteristics(this as u32, prefix as u32, log_error as u8 != 0) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { STAFF_LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_characteristics(this: u32, prefix: u32, log_error: bool) -> bool {
            unsafe { STAFF_LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, prefix as *const i32, log_error as u32) }
        }
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTStaffType::loadCharacteristics_noargs", STAFF_LOAD_CHARACTERISTICS_NOARGS_DETOUR.is_enabled()),
                ("ZTStaffType::loadCharacteristics", STAFF_LOAD_CHARACTERISTICS_DETOUR.is_enabled()),
            ]
        }
    }
}

#[detour_mod]
mod keeper_detours {
    use super::*;

    #[detour(KEEPER_LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const u32) -> bool {
        unsafe { keeper_load_characteristics_noargs(this as u32) }
    }

    #[detour(KEEPER_LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, prefix: *const i32, log_error: u32) -> bool {
        unsafe { keeper_load_characteristics(this as u32, prefix as u32, log_error as u8 != 0) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { KEEPER_LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_characteristics(this: u32, prefix: u32, log_error: bool) -> bool {
            unsafe { KEEPER_LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, prefix as *const i32, log_error as u32) }
        }
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTKeeperType::loadCharacteristics_noargs", KEEPER_LOAD_CHARACTERISTICS_NOARGS_DETOUR.is_enabled()),
                ("ZTKeeperType::loadCharacteristics", KEEPER_LOAD_CHARACTERISTICS_DETOUR.is_enabled()),
            ]
        }
    }
}

#[detour_mod]
mod maint_detours {
    use super::*;

    #[detour(MAINT_LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const c_void) -> bool {
        unsafe { maint_load_characteristics_noargs(this as u32) }
    }

    #[detour(MAINT_LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const i32, prefix: *const i32, log_error: u32) -> bool {
        unsafe { maint_load_characteristics(this as u32, prefix as u32, log_error as u8 != 0) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { MAINT_LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const c_void) }
        }
        pub(crate) fn load_characteristics(this: u32, prefix: u32, log_error: bool) -> bool {
            unsafe { MAINT_LOAD_CHARACTERISTICS_DETOUR.call(this as *const i32, prefix as *const i32, log_error as u32) }
        }
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTMaintType::loadCharacteristics_noargs", MAINT_LOAD_CHARACTERISTICS_NOARGS_DETOUR.is_enabled()),
                ("ZTMaintType::loadCharacteristics", MAINT_LOAD_CHARACTERISTICS_DETOUR.is_enabled()),
            ]
        }
    }
}

#[detour_mod]
mod guide_detours {
    use super::*;

    #[detour(GUIDE_LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const c_void) -> bool {
        unsafe { guide_load_characteristics_noargs(this as u32) }
    }

    #[detour(GUIDE_LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, prefix: *const i32, log_error: u32) -> bool {
        unsafe { guide_load_characteristics(this as u32, prefix as u32, log_error as u8 != 0) }
    }

    #[detour(GUIDE_LOAD_ICONS_NOARGS)]
    unsafe extern "thiscall" fn load_icons_noargs_detour(this: *const c_void) -> bool {
        unsafe { guide_load_icons_noargs(this as u32) }
    }

    #[detour(GUIDE_LOAD_GLOBAL_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_global_detour(this: *const c_void) -> bool {
        unsafe { guide_load_global_characteristics(this as u32) }
    }

    #[detour(GUIDE_LOAD_AIPREFS)]
    unsafe extern "thiscall" fn load_ai_prefs_detour(this: *const u32) -> bool {
        unsafe { guide_load_ai_prefs(this as u32) }
    }

    #[detour(GUIDE_GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { guide_get_anim_root(this as u32, out as u32) as *const u32 }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { GUIDE_LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const c_void) }
        }
        pub(crate) fn load_characteristics(this: u32, prefix: u32, log_error: bool) -> bool {
            unsafe { GUIDE_LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, prefix as *const i32, log_error as u32) }
        }
        pub(crate) fn load_icons_noargs(this: u32) -> bool {
            unsafe { GUIDE_LOAD_ICONS_NOARGS_DETOUR.call(this as *const c_void) }
        }
        pub(crate) fn load_global(this: u32) -> bool {
            unsafe { GUIDE_LOAD_GLOBAL_CHARACTERISTICS_DETOUR.call(this as *const c_void) }
        }
        pub(crate) fn load_ai_prefs(this: u32) -> bool {
            unsafe { GUIDE_LOAD_AIPREFS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_anim_root(this: u32, out: u32) -> u32 {
            unsafe { GUIDE_GET_ANIM_ROOT_DETOUR.call(this as *const u32, out as *const c_void) as u32 }
        }
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGuideType::loadCharacteristics_noargs", GUIDE_LOAD_CHARACTERISTICS_NOARGS_DETOUR.is_enabled()),
                ("ZTGuideType::loadCharacteristics", GUIDE_LOAD_CHARACTERISTICS_DETOUR.is_enabled()),
                ("ZTGuideType::loadIcons_noargs", GUIDE_LOAD_ICONS_NOARGS_DETOUR.is_enabled()),
                ("ZTGuideType::loadGlobalCharacteristics", GUIDE_LOAD_GLOBAL_CHARACTERISTICS_DETOUR.is_enabled()),
                ("ZTGuideType::loadAIPrefs", GUIDE_LOAD_AIPREFS_DETOUR.is_enabled()),
                ("ZTGuideType::getAnimRoot", GUIDE_GET_ANIM_ROOT_DETOUR.is_enabled()),
            ]
        }
    }
}

#[detour_mod]
mod helicopter_detours {
    use super::*;

    #[detour(HELICOPTER_LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const c_void) -> bool {
        unsafe { helicopter_load_characteristics_noargs(this as u32) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { HELICOPTER_LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const c_void) }
        }
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![("ZTHelicopterType::loadCharacteristics_noargs", HELICOPTER_LOAD_CHARACTERISTICS_NOARGS_DETOUR.is_enabled())]
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

pub fn init() {
    let mut failed = false;
    unsafe {
        if let Err(e) = staff_detours::init_detours() {
            error!("Failed to initialise ztstafftype_config staff detours: {e:?}");
            failed = true;
        }
        if let Err(e) = keeper_detours::init_detours() {
            error!("Failed to initialise ztstafftype_config keeper detours: {e:?}");
            failed = true;
        }
        if let Err(e) = maint_detours::init_detours() {
            error!("Failed to initialise ztstafftype_config maint detours: {e:?}");
            failed = true;
        }
        if let Err(e) = guide_detours::init_detours() {
            error!("Failed to initialise ztstafftype_config guide detours: {e:?}");
            failed = true;
        }
        if let Err(e) = helicopter_detours::init_detours() {
            error!("Failed to initialise ztstafftype_config helicopter detours: {e:?}");
            failed = true;
        }
    }
    if !failed {
        INITIALISED.store(true, Ordering::Relaxed);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;
    use crate::util::get_from_memory;

    pub(crate) use super::guide_detours::test_real as guide_real;
    pub(crate) use super::helicopter_detours::test_real as helicopter_real;
    pub(crate) use super::keeper_detours::test_real as keeper_real;
    pub(crate) use super::maint_detours::test_real as maint_real;
    pub(crate) use super::staff_detours::test_real as staff_real;

    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::Relaxed)
    }

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = staff_real::status();
        status.extend(keeper_real::status());
        status.extend(maint_real::status());
        status.extend(guide_real::status());
        status.extend(helicopter_real::status());
        status
    }

    /// Runs `body` with every detour of this module switched off, so a "real" pole that calls into the module's other
    /// addresses (the base loaders) reaches vanilla's own bodies. The detour whose trampoline `body` calls stays usable.
    pub(crate) fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
        let switched = crate::detour_toggles::set_enabled(false, |module, _| module.contains("ztstafftype_config"));
        let result = body();
        let _ = crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
        result
    }

    pub(crate) fn guide_global_flag() -> u32 {
        rva(names::GUIDE_GLOBAL_LOADED_FLAG_RVA)
    }

    pub(crate) fn ai_mgr_flag_address() -> u32 {
        let ai_mgr = read_u32(rva(names::GLOBAL_AI_MGR_RVA));
        if ai_mgr == 0 {
            0
        } else {
            ai_mgr + AI_MGR_PREFS_ENABLED_OFFSET
        }
    }

    pub(crate) fn read_byte(address: u32) -> u8 {
        get_from_memory::<u8>(address)
    }
}
