//! `ZTGuestType`'s seven config and resource loaders, 7 detours:
//! - `loadCharacteristics_noargs` (`0x4c47dd`): `ZTUnitType`'s loader, the 70 defaults of the guest characteristics
//!   (before the config check), the two gawk vectors emptied (end set to begin), then the prefix chain.
//! - `loadCharacteristics` (`0x4c4cb9`): the 58 `<prefix>Characteristics/Integers` keys, the three trailing keys, the
//!   `cGawkTime`/`cGawkAttrTime` lists appended to their vectors, `cIsColorReplaced`, and `cSickPalName`.
//! - `loadBSFunctions` (`0x4223d3`), `loadAnimations` (`0x4c59a5`), `loadIcons_noargs` (`0x4c5802`): the zt type name
//!   (`+0x98`) first, then the default subtype, then no prefix.
//! - `loadAIPrefs` (`0x4c597d`): the `ShowGuestAIInfo` ini read.
//! - `loadGlobalCharacteristics` (`0x4c57d4`): once per process (vanilla's flag byte), reading the type's own config.
//!
//! Every config read goes through vanilla's `BFConfigFile`/`BFEntityType` getters on the config vanilla's `setType`
//! already loaded, and the type is written in place at its vanilla offsets. The two gawk vectors, the two global
//! `BehaviorSet` vectors and the palette map stay vanilla-owned and are written with vanilla's own growth.
//!
//! ## `loadCharacteristics_noargs`
//! After the defaults, a type with no config returns `ZTUnitType`'s result. With one: `loadCharacteristics` for
//! `<default subtype>/` (result replaces the base result; an empty default subtype or a failure runs it again with an
//! empty prefix and ANDs the result in), then `loadColorRepInfo` (vtable `+0xa0`) over `<zt type>/colorrep` whatever
//! `cIsColorReplaced` says, then, when the zt type (`+0x98`) differs from the default subtype, `loadCharacteristics` and
//! `ZTUnitType::loadCharacteristics` over `<zt type>/`. The result is the chain's result ANDed with the colour-rep one.
//!
//! ## `loadCharacteristics`
//! False with no config. With keys in `<prefix>Characteristics/Integers`: the 58 integer keys (their AND is the result),
//! `cTestFenceChance` and `cTapWallChance` (each zeroed first) and `cZapHappinessHit`, then each element of `cGawkTime`
//! and `cGawkAttrTime` appended to its vector. After that, whether or not the section had keys, `cIsColorReplaced`
//! (read through the config's own `getInt`, default `1`) sets byte `+0x5a`, and `cSickPalName` from
//! `<prefix>Characteristics/Strings` is ANDed in; when the result is still true the palette map it names is loaded into
//! `+0x2cc`.
//!
//! ## Differences from vanilla
//! - Returns are a clean `0`/`1`.
//! - `loadAIPrefs` skips a null `GLOBAL_ZTAIMgr` where vanilla dereferences it.

use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfconfigfile::{GET_INT as CONFIG_GET_INT, GET_INT_LIST},
    bfentitytype::{GET_INT, LOAD_ICONS},
    gxgraphicsmgr::LOAD_PALETTE_MAP,
    poolalloc::DEALLOCATE_N_4,
    ztguesttype::{
        LOAD_AIPREFS, LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS, LOAD_GLOBAL_CHARACTERISTICS, LOAD_ICONS_NOARGS,
    },
    ztunittype::{
        LOAD_CHARACTERISTICS as UNIT_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as UNIT_LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS as UNIT_LOAD_GLOBAL_CHARACTERISTICS,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{get_string, BFEntityType, ZTGuestType};
use crate::pool_vec::PoolVec;
use crate::util::{function_at, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};
use crate::vanilla_vector::{assign_words, push_word};
use crate::ztanimaltype_config::{concat_section, keys_non_empty, own_config, read_u8, rva, string_list, with_suffix};
use crate::ztscenerytype_config::read_u32;
use crate::ztstafftype_config::{load_ai_prefs_with_key, names as staff_names};

const DEFAULT_SUBTYPE: u32 = offset_of!(BFEntityType, default_subtype) as u32;
const ZT_TYPE: u32 = offset_of!(BFEntityType, zt_type) as u32;
const IS_COLOR_REPLACED: u32 = 0x5a;
const SICK_PALETTE_MAP: u32 = offset_of!(ZTGuestType, sick_palette_map) as u32;
const GAWK_TIME: u32 = offset_of!(ZTGuestType, gawk_time) as u32;
const GAWK_ATTR_TIME: u32 = offset_of!(ZTGuestType, gawk_attr_time) as u32;
const TEST_FENCE_CHANCE: u32 = 0x2c0;
const ZAP_HAPPINESS_HIT: u32 = 0x2c4;
const TAP_WALL_CHANCE: u32 = 0x2c8;

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_LOAD_COLOR_REP_INFO: u32 = 0xa0;

/// `BFEntityType::loadAnimations_prefix` (`0x4b4622`).
const LOAD_ANIMATIONS_PREFIX_ADDRESS: u32 = 0x004b_4622;
/// `BFEntityType::loadBSFunctions_prefix` (`0x43c83e`).
const LOAD_BSFUNCTIONS_PREFIX_ADDRESS: u32 = 0x0043_c83e;

const _: () = {
    assert!(DEFAULT_SUBTYPE == 0x10 && ZT_TYPE == 0x98);
    assert!(SICK_PALETTE_MAP == 0x2cc && GAWK_TIME == 0x2d0 && GAWK_ATTR_TIME == 0x2dc);
};

/// Data addresses and config strings as RVAs from the `zoo.exe` base.
mod names {
    pub(super) const BACKSLASH_RVA: u32 = 0x0023_8ff0;
    pub(super) const GLOBAL_LOADED_FLAG_RVA: u32 = 0x0024_0fa6;
    pub(super) const KEY_SHOW_GUEST_AI_INFO_RVA: u32 = 0x0025_2554;

    pub(super) const KEY_TEST_FENCE_CHANCE_RVA: u32 = 0x0023_fc48;
    pub(super) const KEY_ZAP_HAPPINESS_HIT_RVA: u32 = 0x0024_0fc4;
    pub(super) const KEY_TAP_WALL_CHANCE_RVA: u32 = 0x0024_0fb4;
    pub(super) const KEY_GAWK_TIME_RVA: u32 = 0x0024_0fa8;
    pub(super) const KEY_GAWK_ATTR_TIME_RVA: u32 = 0x0024_1050;
    pub(super) const KEY_SICK_PAL_NAME_RVA: u32 = 0x0024_1040;

    // `loadBSFunctions`: the two behaviour-set names with a shortcut, and the vectors they copy.
    pub(super) const BS_WALK_RVA: u32 = 0x0023_9590;
    pub(super) const BS_ZOO_ROUTINE_RVA: u32 = 0x0023_95a0;
    pub(super) const GLOBAL_ZOO_ROUTINE_FUNCTIONS_RVA: u32 = 0x0023_95b8;
    pub(super) const GLOBAL_WALK_FUNCTIONS_RVA: u32 = 0x0023_95c8;

    // `loadGlobalCharacteristics`
    pub(super) const SECTION_BEHAVIOR_SET_ZOO_ROUTINE_RVA: u32 = 0x0024_1074;
    pub(super) const SECTION_BEHAVIOR_SET_WALK_RVA: u32 = 0x0024_1060;
    pub(super) const KEY_BEHAVIOR_SET_FUNCTIONS_RVA: u32 = 0x0023_9014;
    pub(super) const KEY_SEARCH_RADIUS_RVA: u32 = 0x0024_113c;
    pub(super) const KEY_UI_THRESHOLD_RVA: u32 = 0x0023_f678;
    pub(super) const KEY_RANDOM_STAT_NTH_RVA: u32 = 0x0024_112c;
    pub(super) const KEY_RANDOM_THIRST_MIN_RVA: u32 = 0x0024_1118;
    pub(super) const KEY_RANDOM_THIRST_MAX_RVA: u32 = 0x0024_1104;
    pub(super) const KEY_RANDOM_HUNGER_MIN_RVA: u32 = 0x0024_10f0;
    pub(super) const KEY_RANDOM_HUNGER_MAX_RVA: u32 = 0x0024_10dc;
    pub(super) const KEY_RANDOM_ENERGY_MIN_RVA: u32 = 0x0024_10c8;
    pub(super) const KEY_RANDOM_ENERGY_MAX_RVA: u32 = 0x0024_10b4;
    pub(super) const KEY_RANDOM_BATHROOM_MIN_RVA: u32 = 0x0024_10a0;
    pub(super) const KEY_RANDOM_BATHROOM_MAX_RVA: u32 = 0x0024_108c;
    pub(super) const GLOBAL_SEARCH_RADIUS_RVA: u32 = 0x0023_90d8;
    pub(super) const GLOBAL_UI_THRESHOLD_RVA: u32 = 0x0023_9024;
    pub(super) const GLOBAL_RANDOM_STAT_NTH_RVA: u32 = 0x0023_9114;
    pub(super) const GLOBAL_RANDOM_THIRST_MIN_RVA: u32 = 0x0023_e2b8;
    pub(super) const GLOBAL_RANDOM_THIRST_MAX_RVA: u32 = 0x0023_e2bc;
    pub(super) const GLOBAL_RANDOM_HUNGER_MIN_RVA: u32 = 0x0023_e2ac;
    pub(super) const GLOBAL_RANDOM_HUNGER_MAX_RVA: u32 = 0x0023_e2b0;
    pub(super) const GLOBAL_RANDOM_ENERGY_MIN_RVA: u32 = 0x0023_e2c4;
    pub(super) const GLOBAL_RANDOM_ENERGY_MAX_RVA: u32 = 0x0023_e2c8;
    pub(super) const GLOBAL_RANDOM_BATHROOM_MIN_RVA: u32 = 0x0023_e2cc;
    pub(super) const GLOBAL_RANDOM_BATHROOM_MAX_RVA: u32 = 0x0023_e2d0;
}

/// The 58 `Characteristics/Integers` keys whose results are ANDed: `(key RVA, field offset)`, in vanilla's read order.
const INT_KEYS: &[(u32, u32)] = &[
    (0x0023_fe80, 0x1b4), (0x0024_0f98, 0x1b8), (0x0024_0f88, 0x1bc),
    (0x0024_0f78, 0x1c0), (0x0024_0f64, 0x1c4), (0x0023_fe90, 0x1c8),
    (0x0023_fea0, 0x1cc), (0x0024_0f58, 0x1d0), (0x0024_0f44, 0x1d4),
    (0x0024_0f30, 0x1d8), (0x0024_0f18, 0x1dc), (0x0024_0f08, 0x1e0),
    (0x0023_fca8, 0x1e8), (0x0023_fc9c, 0x200), (0x0023_fc70, 0x210),
    (0x0023_fc5c, 0x214), (0x0024_0ef4, 0x218), (0x0023_fc20, 0x21c),
    (0x0023_fc34, 0x220), (0x0024_0ee0, 0x224), (0x0024_0ec8, 0x228),
    (0x0024_0eb4, 0x22c), (0x0024_0ea0, 0x230), (0x0024_0e8c, 0x234),
    (0x0024_0e78, 0x238), (0x0024_0e64, 0x23c), (0x0024_0e4c, 0x240),
    (0x0024_0e38, 0x244), (0x0024_0e24, 0x248), (0x0024_0e14, 0x24c),
    (0x0024_0e04, 0x250), (0x0024_0df0, 0x254), (0x0024_0ddc, 0x258),
    (0x0024_0dc4, 0x25c), (0x0024_0dac, 0x260), (0x0024_0d98, 0x264),
    (0x0024_0d80, 0x268), (0x0024_0d5c, 0x26c), (0x0024_0d48, 0x270),
    (0x0024_0d30, 0x274), (0x0024_0d14, 0x278), (0x0024_0d00, 0x27c),
    (0x0024_0ce4, 0x280), (0x0024_0ccc, 0x284), (0x0024_0cb4, 0x288),
    (0x0024_0ca0, 0x28c), (0x0024_0c8c, 0x290), (0x0024_0c78, 0x294),
    (0x0024_0c64, 0x298), (0x0024_0c50, 0x29c), (0x0023_f5a0, 0x2a0),
    (0x0024_1024, 0x2a4), (0x0024_100c, 0x2a8), (0x0024_0ff8, 0x2ac),
    (0x0024_0fe8, 0x2b0), (0x0023_fc84, 0x2b4), (0x0023_fc90, 0x2b8),
    (0x0024_0fd8, 0x2bc),
];

/// The defaults `loadCharacteristics_noargs` writes before the config check: `(field offset, value)`.
const DEFAULTS: &[(u32, i32)] = &[
    (0x1b4, 5), (0x1b8, 5), (0x1bc, 10), (0x1c0, 20), (0x1c4, 20), (0x1c8, 10), (0x1d0, 20), (0x1d4, 10), (0x1d8, 10),
    (0x1cc, 2), (0x1dc, 10), (0x1e0, 20), (0x1e4, 100), (0x1e8, 40), (0x1ec, -100), (0x1f0, 100), (0x1f4, 0), (0x1f8, 100),
    (0x1fc, 0), (0x200, 100), (0x204, 0), (0x208, 100), (0x20c, 0), (0x210, 10), (0x214, 90), (0x218, -10), (0x21c, 5),
    (0x220, 70), (0x224, -20), (0x228, 10), (0x22c, 10), (0x230, 60), (0x234, -20), (0x238, 5), (0x23c, 70), (0x240, -30),
    (0x244, 5), (0x248, -5), (0x258, 5), (0x290, 5), (0x24c, 10), (0x250, 15), (0x254, 20), (0x25c, 60), (0x260, 90),
    (0x264, -10), (0x268, 4), (0x26c, 4), (0x270, 20), (0x274, 10), (0x278, 4), (0x27c, -10), (0x280, 70), (0x284, -10),
    (0x288, 10), (0x28c, 10), (0x294, -5), (0x298, -10), (0x29c, -15), (0x2a0, -20), (0x2a4, 60), (0x2a8, 10), (0x2ac, -5),
    (0x2c0, 0), (0x2c8, 0), (0x2c4, -1), (0x2b0, 2), (0x2b4, 20), (0x2b8, -20), (0x2bc, 10), (0x2cc, 0),
];

/// The eleven `loadGlobalCharacteristics` keys ANDed into the result: `(key RVA, global RVA)`.
const GLOBAL_KEYS: &[(u32, u32)] = &[
    (names::KEY_SEARCH_RADIUS_RVA, names::GLOBAL_SEARCH_RADIUS_RVA),
    (names::KEY_UI_THRESHOLD_RVA, names::GLOBAL_UI_THRESHOLD_RVA),
    (names::KEY_RANDOM_STAT_NTH_RVA, names::GLOBAL_RANDOM_STAT_NTH_RVA),
    (names::KEY_RANDOM_THIRST_MIN_RVA, names::GLOBAL_RANDOM_THIRST_MIN_RVA),
    (names::KEY_RANDOM_THIRST_MAX_RVA, names::GLOBAL_RANDOM_THIRST_MAX_RVA),
    (names::KEY_RANDOM_HUNGER_MIN_RVA, names::GLOBAL_RANDOM_HUNGER_MIN_RVA),
    (names::KEY_RANDOM_HUNGER_MAX_RVA, names::GLOBAL_RANDOM_HUNGER_MAX_RVA),
    (names::KEY_RANDOM_ENERGY_MIN_RVA, names::GLOBAL_RANDOM_ENERGY_MIN_RVA),
    (names::KEY_RANDOM_ENERGY_MAX_RVA, names::GLOBAL_RANDOM_ENERGY_MAX_RVA),
    (names::KEY_RANDOM_BATHROOM_MIN_RVA, names::GLOBAL_RANDOM_BATHROOM_MIN_RVA),
    (names::KEY_RANDOM_BATHROOM_MAX_RVA, names::GLOBAL_RANDOM_BATHROOM_MAX_RVA),
];

/// The globals `loadGlobalCharacteristics` zeroes (or defaults) before reading, with their defaults.
const GLOBAL_DEFAULTS: &[(u32, i32)] = &[
    (names::GLOBAL_RANDOM_STAT_NTH_RVA, 0),
    (names::GLOBAL_RANDOM_THIRST_MIN_RVA, 0),
    (names::GLOBAL_RANDOM_THIRST_MAX_RVA, 0),
    (names::GLOBAL_RANDOM_HUNGER_MIN_RVA, 0),
    (names::GLOBAL_RANDOM_HUNGER_MAX_RVA, 0),
    (names::GLOBAL_RANDOM_ENERGY_MIN_RVA, 0),
    (names::GLOBAL_RANDOM_ENERGY_MAX_RVA, 0),
    (names::GLOBAL_RANDOM_BATHROOM_MIN_RVA, 0),
    (names::GLOBAL_RANDOM_BATHROOM_MAX_RVA, 0),
    (names::GLOBAL_SEARCH_RADIUS_RVA, 0xb),
    (names::GLOBAL_UI_THRESHOLD_RVA, 0x32),
];

unsafe fn read_key(this: u32, section: &[u8], key_rva: u32, offset: u32) -> bool {
    low_byte_bool(unsafe {
        GET_INT.hooked()(this as *const u32, section.as_ptr() as *const i8, rva(key_rva) as *const i8, (this + offset) as *mut i32, std::ptr::null(), false)
    })
}

/// Appends every element of the int list `key` of `section` to the vector header at `target`, one `push_back` at a time,
/// the way vanilla does.
unsafe fn append_int_list(config: u32, section: &[u8], key_rva: u32, target: u32) {
    let mut list = PoolVec::four_byte_elements();
    unsafe { GET_INT_LIST.original()(config as *const u32, list.out_pointer() as *mut u32, section.as_ptr() as *const i8, rva(key_rva) as *const i8) };
    let mut element = list.begin();
    while element != list.end() {
        push_word(target, read_u32(element), |begin, capacity_bytes| unsafe {
            DEALLOCATE_N_4.original()(begin as *const u32, (capacity_bytes >> 2) as i32)
        });
        element += 4;
    }
}

unsafe fn call_get_class(this: u32) {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) };
}

// ---------------------------------------------------------------------------
// `loadCharacteristics` and `loadCharacteristics_noargs`
// ---------------------------------------------------------------------------

/// `ZTGuestType::loadCharacteristics` (`0x4c4cb9`).
pub(crate) unsafe fn load_characteristics(this: u32, prefix_string: u32, _log_error: bool) -> bool {
    let config = own_config(this);
    if config == 0 {
        return false;
    }
    let prefix = object_bytes(prefix_string);
    let mut ok = true;

    let integers = concat_section(&prefix, staff_names::SECTION_INTEGERS_RVA);
    if unsafe { keys_non_empty(config, &integers) } {
        for &(key_rva, offset) in INT_KEYS {
            ok &= unsafe { read_key(this, &integers, key_rva, offset) };
        }
        save_to_memory::<i32>(this + TEST_FENCE_CHANCE, 0);
        unsafe { read_key(this, &integers, names::KEY_TEST_FENCE_CHANCE_RVA, TEST_FENCE_CHANCE) };
        unsafe { read_key(this, &integers, names::KEY_ZAP_HAPPINESS_HIT_RVA, ZAP_HAPPINESS_HIT) };
        save_to_memory::<i32>(this + TAP_WALL_CHANCE, 0);
        unsafe { read_key(this, &integers, names::KEY_TAP_WALL_CHANCE_RVA, TAP_WALL_CHANCE) };
        unsafe { append_int_list(config, &integers, names::KEY_GAWK_TIME_RVA, this + GAWK_TIME) };
        unsafe { append_int_list(config, &integers, names::KEY_GAWK_ATTR_TIME_RVA, this + GAWK_ATTR_TIME) };
    }

    let mut color_replaced = 1i32;
    unsafe {
        CONFIG_GET_INT.original()(config as *const u32, integers.as_ptr() as u32, rva(staff_names::KEY_IS_COLOR_REPLACED_RVA), &mut color_replaced as *mut i32 as *const u32);
    }
    save_to_memory::<u8>(this + IS_COLOR_REPLACED, (color_replaced == 1) as u8);

    let strings = concat_section(&prefix, staff_names::SECTION_STRINGS_RVA);
    let mut palette_name = 0u32;
    let found = unsafe {
        get_string(this, strings.as_ptr() as u32, rva(names::KEY_SICK_PAL_NAME_RVA), &mut palette_name as *mut u32 as u32, 0, false)
    };
    ok &= found;
    if ok {
        let graphics = read_u32(rva(GRAPHICS_MGR_RVA));
        let id = unsafe { LOAD_PALETTE_MAP.original()(graphics as *const std::ffi::c_void, palette_name as *const u8) };
        save_to_memory::<i32>(this + SICK_PALETTE_MAP, id);
    }
    ok
}

/// `GLOBAL_ZTGraphicsMgr` (`0x638050`), the pointer the palette-map loader takes as `this`.
const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;

unsafe fn load_color_rep_info(this: u32, section: &[u8]) -> bool {
    let method: unsafe extern "thiscall" fn(u32, *const u8, u32) -> u32 = unsafe { virtual_method(this, VTABLE_LOAD_COLOR_REP_INFO) };
    low_byte_bool(unsafe { method(this, section.as_ptr(), 0) })
}

/// `ZTGuestType::loadCharacteristics_noargs` (`0x4c47dd`).
pub(crate) unsafe fn load_characteristics_noargs(this: u32) -> bool {
    let mut ok = unsafe { UNIT_LOAD_CHARACTERISTICS_NOARGS.original()(this as *const u32) };
    for &(offset, value) in DEFAULTS {
        save_to_memory::<i32>(this + offset, value);
    }
    save_to_memory::<u32>(this + GAWK_TIME + 4, read_u32(this + GAWK_TIME));
    save_to_memory::<u32>(this + GAWK_ATTR_TIME + 4, read_u32(this + GAWK_ATTR_TIME));

    if own_config(this) == 0 {
        return ok;
    }

    let default_subtype = object_bytes(this + DEFAULT_SUBTYPE);
    let mut run_empty = default_subtype.is_empty();
    if !run_empty {
        let prefix = with_suffix(&default_subtype, staff_names::SLASH_RVA);
        ok = unsafe { load_characteristics(this, prefix.as_ptr() as u32, true) };
        if !ok {
            run_empty = true;
        }
    }
    if run_empty {
        let empty = VanillaString::from_bytes(&[]);
        ok &= unsafe { load_characteristics(this, empty.as_ptr() as u32, true) };
    }

    let type_name = object_bytes(this + ZT_TYPE);
    let section = concat_section(&type_name, staff_names::COLOR_REP_RVA);
    let color_rep = unsafe { load_color_rep_info(this, &section) };

    if type_name != default_subtype {
        let prefix = with_suffix(&type_name, staff_names::SLASH_RVA);
        unsafe {
            load_characteristics(this, prefix.as_ptr() as u32, false);
            UNIT_LOAD_CHARACTERISTICS.original()(this as *const u32, prefix.as_ptr() as *const i32, 0);
        }
    }
    ok & color_rep
}

// ---------------------------------------------------------------------------
// Resource loaders
// ---------------------------------------------------------------------------

unsafe fn call_load_animations_prefix(this: u32, prefix: &VanillaString) -> bool {
    let helper: unsafe extern "thiscall" fn(u32, *const u32) -> u32 = unsafe { function_at(LOAD_ANIMATIONS_PREFIX_ADDRESS) };
    low_byte_bool(unsafe { helper(this, prefix.as_ptr()) })
}

/// `ZTGuestType::loadAnimations` (`0x4c59a5`): `<zt type>/`, then `<default subtype>/` when it is not empty, then no
/// prefix; `getClass` when all three miss.
pub(crate) unsafe fn load_animations(this: u32) -> bool {
    let type_prefix = with_suffix(&object_bytes(this + ZT_TYPE), staff_names::SLASH_RVA);
    if unsafe { call_load_animations_prefix(this, &type_prefix) } {
        return true;
    }
    let default_subtype = object_bytes(this + DEFAULT_SUBTYPE);
    if !default_subtype.is_empty() {
        let prefix = with_suffix(&default_subtype, staff_names::SLASH_RVA);
        if unsafe { call_load_animations_prefix(this, &prefix) } {
            return true;
        }
    }
    let empty = VanillaString::from_bytes(&[]);
    if unsafe { call_load_animations_prefix(this, &empty) } {
        return true;
    }
    unsafe { call_get_class(this) };
    false
}

unsafe fn call_load_bsfunctions_prefix(this: u32, out_vec: u32, name: u32, prefix: &VanillaString) -> bool {
    let helper: unsafe extern "thiscall" fn(u32, u32, u32, *const u32) -> u32 = unsafe { function_at(LOAD_BSFUNCTIONS_PREFIX_ADDRESS) };
    low_byte_bool(unsafe { helper(this, out_vec, name, prefix.as_ptr()) })
}

/// Copies the global behaviour-function vector at `source` into the caller's vector, unless it is that vector.
fn copy_global_functions(out_vec: u32, source: u32) {
    if out_vec != source {
        assign_words(out_vec, read_u32(source), read_u32(source + 4));
    }
}

/// `ZTGuestType::loadBSFunctions` (`0x4223d3`): `bWalk` and `bZooRoutine` copy a global vector and succeed; any other
/// name tries `<zt type>\`, then `<default subtype>\` when it is not empty, then no prefix.
pub(crate) unsafe fn load_bsfunctions(this: u32, out_vec: u32, name: u32) -> bool {
    let wanted = object_bytes(name);
    if wanted == c_string_bytes(rva(names::BS_WALK_RVA)) {
        copy_global_functions(out_vec, rva(names::GLOBAL_WALK_FUNCTIONS_RVA));
        return true;
    }
    if wanted == c_string_bytes(rva(names::BS_ZOO_ROUTINE_RVA)) {
        copy_global_functions(out_vec, rva(names::GLOBAL_ZOO_ROUTINE_FUNCTIONS_RVA));
        return true;
    }

    let type_prefix = with_suffix(&object_bytes(this + ZT_TYPE), names::BACKSLASH_RVA);
    if unsafe { call_load_bsfunctions_prefix(this, out_vec, name, &type_prefix) } {
        return true;
    }
    let default_subtype = object_bytes(this + DEFAULT_SUBTYPE);
    if !default_subtype.is_empty() {
        let prefix = with_suffix(&default_subtype, names::BACKSLASH_RVA);
        if unsafe { call_load_bsfunctions_prefix(this, out_vec, name, &prefix) } {
            return true;
        }
    }
    let empty = VanillaString::from_bytes(&[]);
    unsafe { call_load_bsfunctions_prefix(this, out_vec, name, &empty) }
}

/// `ZTGuestType::loadIcons_noargs` (`0x4c5802`): `<zt type>/`, then `<default subtype>/` when it is not empty, then no
/// prefix. Always true.
pub(crate) unsafe fn load_icons_noargs(this: u32) -> bool {
    let type_prefix = with_suffix(&object_bytes(this + ZT_TYPE), staff_names::SLASH_RVA);
    if low_byte_bool(unsafe { LOAD_ICONS.hooked()(this as *const u32, type_prefix.as_ptr()) }) {
        return true;
    }
    let default_subtype = object_bytes(this + DEFAULT_SUBTYPE);
    if !default_subtype.is_empty() {
        let prefix = with_suffix(&default_subtype, staff_names::SLASH_RVA);
        if low_byte_bool(unsafe { LOAD_ICONS.hooked()(this as *const u32, prefix.as_ptr()) }) {
            return true;
        }
    }
    let empty = VanillaString::from_bytes(&[]);
    unsafe { LOAD_ICONS.hooked()(this as *const u32, empty.as_ptr()) };
    true
}

/// `ZTGuestType::loadAIPrefs` (`0x4c597d`).
pub(crate) unsafe fn load_ai_prefs(this: u32) -> bool {
    unsafe { load_ai_prefs_with_key(this, names::KEY_SHOW_GUEST_AI_INFO_RVA) }
}

// ---------------------------------------------------------------------------
// `loadGlobalCharacteristics`
// ---------------------------------------------------------------------------

unsafe fn assign_global_functions(config: u32, section_rva: u32, target_rva: u32) {
    let mut section = c_string_bytes(rva(section_rva));
    section.push(0);
    let list = unsafe { string_list(config, &section, rva(names::KEY_BEHAVIOR_SET_FUNCTIONS_RVA)) };
    assign_words(rva(target_rva), list.begin(), list.end());
}

/// `ZTGuestType::loadGlobalCharacteristics` (`0x4c57d4`): once per process (vanilla's flag byte, set at the end whether
/// or not there was a config). `ZTUnitType`'s global loader runs first. With a config, the eleven random-stat globals take
/// their defaults and `Characteristics/Integers` fills them (the AND of the reads and `ZTUnitType`'s result is the
/// answer), and the `bZooRoutine`/`bWalk` behaviour-set lists replace the two global vectors.
pub(crate) unsafe fn load_global_characteristics(this: u32) -> bool {
    let flag = rva(names::GLOBAL_LOADED_FLAG_RVA);
    if read_u8(flag) != 0 {
        return true;
    }
    let mut ok = unsafe { UNIT_LOAD_GLOBAL_CHARACTERISTICS.original()(this as *const u32) };

    let config = own_config(this);
    if config != 0 {
        for &(global_rva, value) in GLOBAL_DEFAULTS {
            save_to_memory::<i32>(rva(global_rva), value);
        }
        let integers = concat_section(&[], staff_names::SECTION_INTEGERS_RVA);
        if unsafe { keys_non_empty(config, &integers) } {
            for &(key_rva, global_rva) in GLOBAL_KEYS {
                ok &= low_byte_bool(unsafe {
                    GET_INT.hooked()(
                        this as *const u32,
                        integers.as_ptr() as *const i8,
                        rva(key_rva) as *const i8,
                        rva(global_rva) as *mut i32,
                        config as *const u32,
                        false,
                    )
                });
            }
        }
        unsafe {
            assign_global_functions(config, names::SECTION_BEHAVIOR_SET_ZOO_ROUTINE_RVA, names::GLOBAL_ZOO_ROUTINE_FUNCTIONS_RVA);
            assign_global_functions(config, names::SECTION_BEHAVIOR_SET_WALK_RVA, names::GLOBAL_WALK_FUNCTIONS_RVA);
        }
    }
    save_to_memory::<u8>(flag, 1);
    ok
}

// ---------------------------------------------------------------------------
// Detours and wiring
// ---------------------------------------------------------------------------

#[detour_mod]
mod detours {
    use super::*;

    #[detour(LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const u32) -> bool {
        unsafe { load_characteristics_noargs(this as u32) }
    }

    #[detour(LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, prefix: *const u32, log_error: u32) -> bool {
        unsafe { load_characteristics(this as u32, prefix as u32, log_error as u8 != 0) }
    }

    #[detour(LOAD_BSFUNCTIONS)]
    unsafe extern "thiscall" fn load_bsfunctions_detour(this: *const u32, out_vec: *const u32, name: *const u32) -> bool {
        unsafe { load_bsfunctions(this as u32, out_vec as u32, name as u32) }
    }

    #[detour(LOAD_ANIMATIONS)]
    unsafe extern "thiscall" fn load_animations_detour(this: *const u32) -> bool {
        unsafe { load_animations(this as u32) }
    }

    #[detour(LOAD_ICONS_NOARGS)]
    unsafe extern "thiscall" fn load_icons_noargs_detour(this: *const u32) -> bool {
        unsafe { load_icons_noargs(this as u32) }
    }

    #[detour(LOAD_AIPREFS)]
    unsafe extern "thiscall" fn load_ai_prefs_detour(this: *const u32) -> bool {
        unsafe { load_ai_prefs(this as u32) }
    }

    #[detour(LOAD_GLOBAL_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_global_detour(this: *const u32) -> bool {
        unsafe { load_global_characteristics(this as u32) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_characteristics(this: u32, prefix: u32, log_error: bool) -> bool {
            unsafe { LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, prefix as *const u32, log_error as u32) }
        }
        pub(crate) fn load_bsfunctions(this: u32, out_vec: u32, name: u32) -> bool {
            unsafe { LOAD_BSFUNCTIONS_DETOUR.call(this as *const u32, out_vec as *const u32, name as *const u32) }
        }
        pub(crate) fn load_animations(this: u32) -> bool {
            unsafe { LOAD_ANIMATIONS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_icons_noargs(this: u32) -> bool {
            unsafe { LOAD_ICONS_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_ai_prefs(this: u32) -> bool {
            unsafe { LOAD_AIPREFS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_global(this: u32) -> bool {
            unsafe { LOAD_GLOBAL_CHARACTERISTICS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGuestType::loadCharacteristics_noargs", LOAD_CHARACTERISTICS_NOARGS_DETOUR.is_enabled()),
                ("ZTGuestType::loadCharacteristics", LOAD_CHARACTERISTICS_DETOUR.is_enabled()),
                ("ZTGuestType::loadBSFunctions", LOAD_BSFUNCTIONS_DETOUR.is_enabled()),
                ("ZTGuestType::loadAnimations", LOAD_ANIMATIONS_DETOUR.is_enabled()),
                ("ZTGuestType::loadIcons_noargs", LOAD_ICONS_NOARGS_DETOUR.is_enabled()),
                ("ZTGuestType::loadAIPrefs", LOAD_AIPREFS_DETOUR.is_enabled()),
                ("ZTGuestType::loadGlobalCharacteristics", LOAD_GLOBAL_CHARACTERISTICS_DETOUR.is_enabled()),
            ]
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztguesttype_config detours: {e:?}");
        return;
    }
    INITIALISED.store(true, Ordering::Relaxed);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;
    use crate::globals::get_module_base;
    use crate::util::get_from_memory;

    pub(crate) use super::detours::test_real as real;

    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::Relaxed)
    }

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::test_real::status()
    }

    /// Runs `body` with every detour of this module switched off, so a "real" pole that calls into the module's other
    /// addresses reaches vanilla's own bodies. The detour whose trampoline `body` calls stays usable.
    pub(crate) fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
        let switched = crate::detour_toggles::set_enabled(false, |module, _| module.contains("ztguesttype_config"));
        let result = body();
        let _ = crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
        result
    }

    pub(crate) fn global_loaded_flag() -> u32 {
        rva(names::GLOBAL_LOADED_FLAG_RVA)
    }

    /// Every global `loadGlobalCharacteristics` writes, plus both behaviour-function vector headers (three words each).
    pub(crate) fn global_addresses() -> Vec<u32> {
        let mut addresses: Vec<u32> = GLOBAL_DEFAULTS.iter().map(|&(global_rva, _)| rva(global_rva)).collect();
        for vector in [names::GLOBAL_ZOO_ROUTINE_FUNCTIONS_RVA, names::GLOBAL_WALK_FUNCTIONS_RVA] {
            addresses.extend([rva(vector), rva(vector) + 4, rva(vector) + 8]);
        }
        addresses
    }

    pub(crate) fn module_base() -> u32 {
        get_module_base("zoo.exe") as u32
    }

    pub(crate) fn read_byte(address: u32) -> u8 {
        get_from_memory::<u8>(address)
    }
}
