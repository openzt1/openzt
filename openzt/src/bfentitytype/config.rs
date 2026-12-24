//! `BFEntityType`'s config readers: the `getInt`/`getString`/`getArray` wrappers, `loadCharacteristics` (and its
//! no-argument form) and `loadBSFunctions`.
//!
//! Every read goes through the type's own `BFConfigFile` (`+0x80`, loaded by vanilla's `setType`) with vanilla's own
//! getters (`BFConfigFile::getInt`, `getString`, `getStringList`, `getIntList`), called with `.original()`; the config
//! engine itself is not reimplemented. A `char*` a getter returns is interned by the config tree and valid only while
//! that config stays loaded. The type is read and written in place at its vanilla offsets (style 1).
//!
//! `getString` (`0x4b486c`) and `getArray` (`0x4b557b`) are detoured alongside `getInt` (`0x4b4803`). In all three,
//! vanilla's `log_error` parameter has no observable effect in release builds: both branches of `if (log_error)` call
//! `this->getClass()` (vtable `+0x14`) and do nothing else (the debug logger was compiled out). Loaders in this crate
//! call the Rust functions directly to avoid re-entering the detours.
//!
//! `loadGlobalCharacteristics` (`0x4b4d8c`) never reads `this`: once per process it loads `<class tag>.ai` into a
//! scratch `BFConfigFile` and discards it. `getClass` (`0x5fe1c2`) returns that class-tag string object, and
//! `getSoundsAIFile` (`0x405ec4`) tail-calls the virtual `getAnimationsAIFile`.
//!
//! ## Differences from vanilla
//! - Return values are a clean `0`/`1` (vanilla sets only `AL`; every caller tests `AL`).
//! - `loadCharacteristics`: the section name is used through the caller's pointer rather than copied into a 512-byte
//!   stack buffer, so an over-long section name no longer overruns it. The default-subtype string is assigned through
//!   the out-of-line `assign`, so its content matches but its capacity can differ from the inlined append/grow.
//! - `loadBSFunctions`: the vanilla wrapper over `0x43c83e` builds the section as `"BehaviorSet\" + name` through
//!   temporary pool strings; here the section is a plain byte buffer. The helper itself (`0x43c83e`, 4 arguments, also
//!   called from two other places) is not detoured.


use openzt_detour::generated::{
    bfentitytype::{
        GET_ARRAY, GET_CLASS, GET_INT, GET_SOUNDS_AIFILE, GET_STRING, LOAD_BSFUNCTIONS, LOAD_BSFUNCTIONS_PREFIX, LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::base::BFEntityType;
use crate::bfunittype::ScratchConfig;
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{self, c_string_bytes, object_bytes};
use crate::vanilla_vector::assign_words;

const CONFIG_FILE: u32 = std::mem::offset_of!(BFEntityType, type_config_file) as u32;
const CONFIG_LOADED: u32 = CONFIG_FILE + 4;
const DEFAULT_SUBTYPE: u32 = std::mem::offset_of!(BFEntityType, default_subtype) as u32;
const ICON_ZOOM: u32 = std::mem::offset_of!(BFEntityType, icon_zoom) as u32;
const EXPANSION_ID: u32 = std::mem::offset_of!(BFEntityType, expansion_id) as u32;
const MOVABLE: u32 = std::mem::offset_of!(BFEntityType, movable) as u32;
const USE_NUMBERS_IN_NAME: u32 = std::mem::offset_of!(BFEntityType, use_numbers_in_name) as u32;
const USES_REAL_SHADOWS: u32 = std::mem::offset_of!(BFEntityType, uses_real_shadows) as u32;
const HAS_SHADOW_IMAGES: u32 = std::mem::offset_of!(BFEntityType, has_shadow_images) as u32;
const FORCE_SHADOW_BLACK: u32 = std::mem::offset_of!(BFEntityType, force_shadow_black) as u32;
const DRAWS_LATE: u32 = std::mem::offset_of!(BFEntityType, draws_late) as u32;
const HAS_UNDERWATER_SECTION: u32 = std::mem::offset_of!(BFEntityType, has_underwater_section) as u32;
const IS_TRANSIENT: u32 = std::mem::offset_of!(BFEntityType, is_transient) as u32;
const USES_PLACEMENT_CUBE: u32 = std::mem::offset_of!(BFEntityType, uses_placement_cube) as u32;
const SHOW: u32 = std::mem::offset_of!(BFEntityType, show) as u32;
const HIT_THRESHOLD: u32 = std::mem::offset_of!(BFEntityType, hit_threshold) as u32;
const AVAILABLE_AT_STARTUP: u32 = std::mem::offset_of!(BFEntityType, available_at_startup) as u32;
const FOOTPRINTS: [u32; 6] = [
    std::mem::offset_of!(BFEntityType, footprintx) as u32,
    std::mem::offset_of!(BFEntityType, footprinty) as u32,
    std::mem::offset_of!(BFEntityType, footprintz) as u32,
    std::mem::offset_of!(BFEntityType, placement_footprintx) as u32,
    std::mem::offset_of!(BFEntityType, placement_footprinty) as u32,
    std::mem::offset_of!(BFEntityType, placement_footprintz) as u32,
];

/// The class-tag string object `BFEntityType::getClass` returns.
const CLASS_TAG_RVA: u32 = 0x0023_9360;
/// `".ai"`.
const AI_SUFFIX_RVA: u32 = 0x0023_f550;
/// Set once `loadGlobalCharacteristics` has made its attempt, whether or not it succeeded.
const GLOBAL_LOADED_FLAG_RVA: u32 = 0x0023_f546;

const VTABLE_GET_CLASS: u32 = 0x14;
pub(super) const VTABLE_GET_ANIMATIONS_AI_FILE: u32 = 0x30;

/// Config section and key names, read from the executable's own string table.
pub(super) mod names {
    pub(in super::super) const SECTION_INTEGERS_RVA: u32 = 0x0023_f870;
    pub(in super::super) const SECTION_GLOBAL_RVA: u32 = 0x0023_f9d0;
    pub(in super::super) const KEY_DEFAULT_SUBTYPE_RVA: u32 = 0x0023_f9c0;
    pub(in super::super) const KEY_AVAILABLE_AT_STARTUP_RVA: u32 = 0x0023_f9ac;
    pub(in super::super) const KEY_MOVEABLE_RVA: u32 = 0x0023_f9a0;
    pub(in super::super) const KEY_USE_NUMBERS_IN_NAME_RVA: u32 = 0x0023_f98c;
    pub(in super::super) const KEY_HAS_SHADOW_IMAGES_RVA: u32 = 0x0023_f978;
    pub(in super::super) const KEY_USES_REAL_SHADOWS_RVA: u32 = 0x0023_f964;
    pub(in super::super) const KEY_FORCE_SHADOW_BLACK_RVA: u32 = 0x0023_f950;
    pub(in super::super) const KEY_DRAWS_LATE_RVA: u32 = 0x0023_f944;
    pub(in super::super) const KEY_ICON_ZOOM_RVA: u32 = 0x0023_f88c;
    pub(in super::super) const KEY_EXPANSION_ID_RVA: u32 = 0x0023_f934;
    pub(in super::super) const KEY_HAS_UNDERWATER_SECTION_RVA: u32 = 0x0023_f91c;
    pub(in super::super) const KEY_IS_TRANSIENT_RVA: u32 = 0x0023_f90c;
    pub(in super::super) const KEY_USES_PLACEMENT_CUBE_RVA: u32 = 0x0023_f8f8;
    pub(in super::super) const KEY_SHOW_RVA: u32 = 0x0023_f8f0;
    pub(in super::super) const KEY_HIT_THRESHOLD_RVA: u32 = 0x0023_f8e0;
    /// `"BehaviorSet\"`.
    pub(in super::super) const SECTION_BEHAVIOR_SET_RVA: u32 = 0x0023_c2bc;
    /// `"f"`, the key of a behavior set's function list.
    pub(in super::super) const KEY_BEHAVIOR_FUNCTIONS_RVA: u32 = 0x0023_9014;
}

pub(super) fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn read_u8(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// `this + 0x80` when the type's own config is loaded, otherwise `0`.
pub(super) fn own_config(this: u32) -> u32 {
    if read_u32(this + CONFIG_LOADED) != 0 {
        this + CONFIG_FILE
    } else {
        0
    }
}

/// The caller's config, or the type's own when none is given.
fn resolve_config(this: u32, explicit: u32) -> u32 {
    if explicit != 0 {
        explicit
    } else {
        own_config(this)
    }
}

/// The type's own `getClass` (vtable `+0x14`). Vanilla calls it on every failed read and ignores the result.
pub(super) unsafe fn call_get_class(this: u32) {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) };
}

/// `BFEntityType::getAnimationsAIFile` through the vtable (`+0x30`).
pub(super) unsafe fn animations_ai_file(this: u32) -> u32 {
    let animations_config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_ANIMATIONS_AI_FILE) };
    unsafe { animations_config(this) }
}

/// `BFEntityType::getClass` (`0x5fe1c2`).
pub(crate) fn get_class() -> u32 {
    module_address(CLASS_TAG_RVA)
}

/// `BFEntityType::getSoundsAIFile` (`0x405ec4`).
pub(crate) unsafe fn get_sounds_ai_file(this: u32) -> u32 {
    unsafe { animations_ai_file(this) }
}

/// `BFEntityType::loadGlobalCharacteristics` (`0x4b4d8c`): true on later calls, otherwise whether the file loaded.
pub(crate) unsafe fn load_global_characteristics() -> bool {
    let flag = module_address(GLOBAL_LOADED_FLAG_RVA);
    if read_u8(flag) != 0 {
        return true;
    }
    let tag = get_class();
    let mut path: Vec<u8> = (read_u32(tag)..read_u32(tag + 4)).map(read_u8).collect();
    path.extend(c_string_bytes(module_address(AI_SUFFIX_RVA)));
    path.push(0);

    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let attempted = unsafe { config.attempt(&path) };
    unsafe { config.release() };
    save_to_memory::<u8>(flag, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    attempted
}

/// Concatenates `parts` into a NUL-terminated byte buffer, a section name for a vanilla config getter.
pub(super) fn section_name(parts: &[&[u8]]) -> Vec<u8> {
    let mut name: Vec<u8> = parts.concat();
    name.push(0);
    name
}

/// `BFConfigFile::getStringList` into a fresh pool vector.
pub(super) unsafe fn string_list(config: u32, section: *const u8, key: u32) -> PoolVec {
    let mut list = PoolVec::four_byte_elements();
    crate::bfconfigfile::get_string_list(config, list.out_pointer() as u32, section as u32, key);
    list
}

/// `BFEntityType::getInt` (`0x4b4803`): reads an int from `config` (the type's own when `config` is null) into `*out`.
/// A missing config fails without touching `*out`; a failed read calls the type's `getClass` regardless of `log_error`
/// (both branches are identical in vanilla's release binary).
pub(crate) unsafe fn get_int(this: u32, section: u32, key: u32, out: u32, config: u32, _log_error: bool) -> bool {
    let config = resolve_config(this, config);
    if config == 0 {
        return false;
    }
    let mut value = 0i32;
    let found = crate::bfconfigfile::get_int(config, section, key, &raw mut value as u32);
    if found {
        save_to_memory::<i32>(out, value);
        return true;
    }
    unsafe { call_get_class(this) };
    false
}

/// `BFEntityType::getString` (`0x4b486c`): as [`get_int`], for an interned C string pointer written to `*out`.
/// Both `log_error` branches in vanilla call only `getClass` and return false.
pub(crate) unsafe fn get_string(this: u32, section: u32, key: u32, out: u32, config: u32, _log_error: bool) -> bool {
    let config = resolve_config(this, config);
    if config == 0 {
        return false;
    }
    let mut value = 0u32;
    let found = crate::bfconfigfile::get_string(config, section, key, &raw mut value as u32);
    if found {
        save_to_memory::<u32>(out, value);
        return true;
    }
    unsafe { call_get_class(this) };
    false
}

/// `BFEntityType::getArray` (`0x4b557b`): reads an int list into the caller's `vector<int>` at `out`. Returns true
/// whenever a config exists; an empty list, or one whose first element is `0`, leaves `out` alone and calls `getClass`
/// (identically for both values of `log_error`).
pub(crate) unsafe fn get_array(this: u32, section: u32, key: u32, out: u32, config: u32, _log_error: bool) -> bool {
    let config = resolve_config(this, config);
    if config == 0 {
        return false;
    }
    let mut list = PoolVec::four_byte_elements();
    crate::bfconfigfile::get_int_list(config, list.out_pointer() as u32, section, key);
    if list.is_empty() || read_u32(list.begin()) == 0 {
        unsafe { call_get_class(this) };
    } else {
        assign_words(out, list.begin(), list.end());
    }
    true
}

fn assign_default_subtype(this: u32, text: u32) {
    let length = c_string_bytes(text).len() as u32;
    vanilla_string::assign_range(this + DEFAULT_SUBTYPE, text, text + length);
}

/// A flag byte from an int that vanilla compares with `1`.
fn flag(value: i32) -> u8 {
    (value == 1) as u8
}

/// The current value of a flag byte as the seed of its int read.
fn seed(address: u32) -> i32 {
    (read_u8(address) != 0) as i32
}

/// `BFEntityType::loadCharacteristics` (`0x4b4903`) for the section named by the C string at `section`: clears the
/// default subtype, then reads the type's characteristics. Fails only when the type has no config.
pub(crate) unsafe fn load_characteristics_section(this: u32, section: u32) -> bool {
    let begin = read_u32(this + DEFAULT_SUBTYPE);
    if begin != read_u32(this + DEFAULT_SUBTYPE + 4) {
        save_to_memory::<u8>(begin, 0);
        save_to_memory::<u32>(this + DEFAULT_SUBTYPE + 4, begin);
    }
    if own_config(this) == 0 {
        return false;
    }

    let mut subtype_text = 0u32;
    if unsafe { get_string(this, section, module_address(names::KEY_DEFAULT_SUBTYPE_RVA), &mut subtype_text as *mut u32 as u32, 0, false) } {
        assign_default_subtype(this, subtype_text);
    }

    let mut available = seed(this + AVAILABLE_AT_STARTUP);
    let found = unsafe { get_int(this, section, module_address(names::KEY_AVAILABLE_AT_STARTUP_RVA), &mut available as *mut i32 as u32, 0, false) };
    save_to_memory::<u8>(this + AVAILABLE_AT_STARTUP, if found { flag(available) } else { 1 });

    let config = this + CONFIG_FILE;
    let integers = module_address(names::SECTION_INTEGERS_RVA);
    let direct = |key_rva: u32, seed_value: i32| -> (bool, i32) {
        let mut value = seed_value;
        let found = crate::bfconfigfile::get_int(config, integers, module_address(key_rva), &raw mut value as u32);
        (found, value)
    };
    let through_type = |key_rva: u32, seed_value: i32| -> i32 {
        let mut value = seed_value;
        unsafe { get_int(this, integers, module_address(key_rva), &mut value as *mut i32 as u32, 0, false) };
        value
    };

    let (_, moveable) = direct(names::KEY_MOVEABLE_RVA, seed(this + MOVABLE));
    save_to_memory::<u8>(this + MOVABLE, flag(moveable));
    for (field, key_rva) in [
        (USE_NUMBERS_IN_NAME, names::KEY_USE_NUMBERS_IN_NAME_RVA),
        (HAS_SHADOW_IMAGES, names::KEY_HAS_SHADOW_IMAGES_RVA),
        (USES_REAL_SHADOWS, names::KEY_USES_REAL_SHADOWS_RVA),
        (FORCE_SHADOW_BLACK, names::KEY_FORCE_SHADOW_BLACK_RVA),
        (DRAWS_LATE, names::KEY_DRAWS_LATE_RVA),
    ] {
        let (found, value) = direct(key_rva, seed(this + field));
        if found {
            save_to_memory::<u8>(this + field, flag(value));
        }
    }

    unsafe { get_int(this, integers, module_address(names::KEY_ICON_ZOOM_RVA), this + ICON_ZOOM, 0, false) };
    let expansion = through_type(names::KEY_EXPANSION_ID_RVA, 0);
    save_to_memory::<u8>(this + EXPANSION_ID, expansion as u8);
    for (field, key_rva) in [
        (HAS_UNDERWATER_SECTION, names::KEY_HAS_UNDERWATER_SECTION_RVA),
        (IS_TRANSIENT, names::KEY_IS_TRANSIENT_RVA),
        (USES_PLACEMENT_CUBE, names::KEY_USES_PLACEMENT_CUBE_RVA),
        (SHOW, names::KEY_SHOW_RVA),
    ] {
        let value = through_type(key_rva, seed(this + field));
        save_to_memory::<u8>(this + field, flag(value));
    }
    unsafe { get_int(this, integers, module_address(names::KEY_HIT_THRESHOLD_RVA), this + HIT_THRESHOLD, 0, false) };
    true
}

/// `BFEntityType::loadCharacteristics` (`0x4b4903`): `section_holder` points at a string-like whose first word is the
/// section name's C string.
pub(crate) unsafe fn load_characteristics(this: u32, section_holder: u32) -> bool {
    unsafe { load_characteristics_section(this, read_u32(section_holder)) }
}

/// `BFEntityType::loadCharacteristics_noargs` (`0x4b4c2a`): sets the six footprint ints to `1`, then loads the
/// `"Global"` section. Vanilla calls `loadCharacteristics` directly, not through the vtable.
pub(crate) unsafe fn load_characteristics_noargs(this: u32) -> bool {
    for offset in FOOTPRINTS {
        save_to_memory::<i32>(this + offset, 1);
    }
    unsafe { load_characteristics_section(this, module_address(names::SECTION_GLOBAL_RVA)) }
}

/// `BFEntityType::loadBSFunctions` (`0x4166fe`): assigns the function list of the behavior set named by the string
/// object `name` into the caller's `vector<char*>` at `out`, even when that list is empty. Returns whether `out` holds
/// anything afterwards; without an animations config, false and `out` untouched.
pub(crate) unsafe fn load_bs_functions(this: u32, out: u32, name: u32) -> bool {
    let section = section_name(&[&c_string_bytes(module_address(names::SECTION_BEHAVIOR_SET_RVA)), &object_bytes(name)]);
    let config = unsafe { animations_ai_file(this) };
    if config == 0 {
        return false;
    }
    let list = unsafe { string_list(config, section.as_ptr(), module_address(names::KEY_BEHAVIOR_FUNCTIONS_RVA)) };
    assign_words(out, list.begin(), list.end());
    read_u32(out + 4) != read_u32(out)
}

/// `BFEntityType::loadBSFunctions_prefix` (`0x43c83e`): as [`load_bs_functions`] for the section
/// `<prefix>BehaviorSet\<name>`, both string objects. Without an animations config, false and `out` untouched.
pub(crate) unsafe fn load_bs_functions_prefix(this: u32, out: u32, name: u32, prefix: u32) -> bool {
    let section = section_name(&[&object_bytes(prefix), &c_string_bytes(module_address(names::SECTION_BEHAVIOR_SET_RVA)), &object_bytes(name)]);
    let config = unsafe { animations_ai_file(this) };
    if config == 0 {
        return false;
    }
    let list = unsafe { string_list(config, section.as_ptr(), module_address(names::KEY_BEHAVIOR_FUNCTIONS_RVA)) };
    assign_words(out, list.begin(), list.end());
    read_u32(out + 4) != read_u32(out)
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class() as *const u32
    }

    #[detour(GET_SOUNDS_AIFILE)]
    unsafe extern "thiscall" fn get_sounds_ai_file_detour(this: *const u32) -> *const u32 {
        unsafe { get_sounds_ai_file(this as u32) as *const u32 }
    }

    #[detour(LOAD_GLOBAL_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_global_characteristics_detour(_this: *const u32) -> u8 {
        unsafe { load_global_characteristics() as u8 }
    }

    #[detour(GET_INT)]
    unsafe extern "thiscall" fn get_int_detour(this: *const u32, section: *const i8, key: *const i8, out: *const i32, config: *const u32, log_error: bool) -> bool {
        unsafe { get_int(this as u32, section as u32, key as u32, out as u32, config as u32, log_error) }
    }

    #[detour(GET_STRING)]
    unsafe extern "thiscall" fn get_string_detour(this: *const u32, section: *const i8, key: *const i8, out: *const i8, config: *const u32, log_error: bool) -> bool {
        unsafe { get_string(this as u32, section as u32, key as u32, out as u32, config as u32, log_error) }
    }

    #[detour(GET_ARRAY)]
    unsafe extern "thiscall" fn get_array_detour(this: *const u32, section: *const i8, key: *const i8, out: *const i32, config: *const u32, log_error: bool) -> bool {
        unsafe { get_array(this as u32, section as u32, key as u32, out as u32, config as u32, log_error) }
    }

    #[detour(LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, section_holder: *const i8, _unused: u32) -> *const i16 {
        unsafe { load_characteristics(this as u32, section_holder as u32) as usize as *const i16 }
    }

    #[detour(LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_characteristics_noargs_detour(this: *const u32) -> u32 {
        unsafe { load_characteristics_noargs(this as u32) as u32 }
    }

    #[detour(LOAD_BSFUNCTIONS)]
    unsafe extern "thiscall" fn load_bs_functions_detour(this: *const u32, out: *const u32, name: *const u32) -> bool {
        unsafe { load_bs_functions(this as u32, out as u32, name as u32) }
    }

    #[detour(LOAD_BSFUNCTIONS_PREFIX)]
    unsafe extern "thiscall" fn load_bs_functions_prefix_detour(this: *const u32, out: *const i32, name: *const i32, prefix: *const i32) -> u32 {
        unsafe { load_bs_functions_prefix(this as u32, out as u32, name as u32, prefix as u32) as u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_int(this: u32, section: u32, key: u32, out: u32, config: u32, log_error: bool) -> bool {
            unsafe { super::GET_INT_DETOUR.call(this as *const u32, section as *const i8, key as *const i8, out as *const i32, config as *const u32, log_error) }
        }
        pub(crate) fn get_string(this: u32, section: u32, key: u32, out: u32, config: u32, log_error: bool) -> bool {
            unsafe { super::GET_STRING_DETOUR.call(this as *const u32, section as *const i8, key as *const i8, out as *const i8, config as *const u32, log_error) }
        }
        pub(crate) fn get_array(this: u32, section: u32, key: u32, out: u32, config: u32, log_error: bool) -> bool {
            unsafe { super::GET_ARRAY_DETOUR.call(this as *const u32, section as *const i8, key as *const i8, out as *const i32, config as *const u32, log_error) }
        }
        pub(crate) fn load_characteristics(this: u32, section_holder: u32) -> bool {
            unsafe { super::LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, section_holder as *const i8, 1) as usize & 0xff != 0 }
        }
        pub(crate) fn load_characteristics_noargs(this: u32) -> bool {
            unsafe { super::LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn load_bs_functions(this: u32, out: u32, name: u32) -> bool {
            unsafe { super::LOAD_BSFUNCTIONS_DETOUR.call(this as *const u32, out as *const u32, name as *const u32) }
        }
        pub(crate) fn load_bs_functions_prefix(this: u32, out: u32, name: u32, prefix: u32) -> bool {
            unsafe { super::LOAD_BSFUNCTIONS_PREFIX_DETOUR.call(this as *const u32, out as *const i32, name as *const i32, prefix as *const i32) & 0xff != 0 }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentitytype config detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_names_are_nul_terminated_concatenations() {
        assert_eq!(section_name(&[b"f_", b"Icon"]), b"f_Icon\0");
        assert_eq!(section_name(&[b"BehaviorSet\\", b"walk"]), b"BehaviorSet\\walk\0");
        assert_eq!(section_name(&[b"Sub", b"/", b"Icon"]), b"Sub/Icon\0");
        assert_eq!(section_name(&[b"", b""]), b"\0");
    }

    #[test]
    fn flags_are_set_only_by_exactly_one() {
        assert_eq!(flag(1), 1);
        assert_eq!(flag(0), 0);
        assert_eq!(flag(2), 0);
        assert_eq!(flag(-1), 0);
    }
}
