//! `BFEntityType`'s resource loaders: `loadAnimations` (and its prefixed form), `loadIcons` (and its no-argument form), `loadSounds`, `loadColorRepInfo` and
//! `loadUserData`.
//!
//! Like `config.rs`, every read goes through the type's config files with vanilla's own getters, and the type is
//! read and written in place at its vanilla offsets (style 1). The vectors these loaders fill live inside the type and
//! are `PoolAlloc` buffers, so they are assigned and grown with the helpers vanilla uses.
//!
//! ## Differences from vanilla
//! - Return values are a clean `0`/`1` (vanilla sets only `AL`; every caller tests `AL`).
//! - `loadIcons`: section names are plain byte buffers instead of temporary pool strings copied into a 512-byte stack
//!   buffer.
//! - `loadSounds`: `"Sounds"` is assigned into the section string through the out-of-line `assign`, so the content
//!   matches but the capacity can differ from the inlined copy loop.
//! - `loadColorRepInfo`: a type without a loaded config, or a `[colorrep]` section missing any of `color`, `ncolors`,
//!   `fullpal` or `colorpal`, returns false without touching the palette tables or the type's vectors (vanilla would
//!   dereference a null config or use uninitialised stack values). An entry whose own `ncolors` read fails adds the
//!   previous entry's count (`0` for the first), where vanilla adds whatever its stack slot held.
//! - `loadUserData`: the 0x14-byte user-data block is zero-filled (vanilla leaves it uninitialised, so a key that is
//!   missing from the config leaves garbage in its slot). Vanilla also stores `ZTApp::handleMessages`'s address into
//!   a null `GLOBAL_ZTApp`; that run-once sentinel is not reproduced, as in `ZTGameMgr::stop` and
//!   `ZTHabitat::createName`.
//! - `loadUserData`: the keys vector used to test whether a section exists is freed as each query completes rather than
//!   being reassigned from the fallback query.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfconfigfile::GET_INT as CONFIG_GET_INT,
    bfentitytype::{LOAD_ANIMATIONS, LOAD_ANIMATIONS_PREFIX, LOAD_COLOR_REP_INFO, LOAD_ICONS, LOAD_ICONS_NOARGS, LOAD_SOUNDS, LOAD_USER_DATA},
    gxgraphicsmgr::{COPY_PALETTE_MAP, LOAD_PALETTE_MAP},
    poolalloc::DEALLOCATE_N_4,
    standalone::OPERATOR_NEW,
};
use openzt_detour_macro::detour_mod;
use tracing::error;
use windows::Win32::Globalization::GetUserDefaultLCID;

use super::base::BFEntityType;
use super::config::{animations_ai_file, call_get_class, module_address, own_config, section_name, string_list};
use crate::pool_vec::PoolVec;
use crate::std_vectors;
use crate::string_registry::GLOBAL_BFAPP;
use crate::util::{function_at, get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{self, c_string_bytes, object_bytes, VanillaString};
use crate::vanilla_vector::{assign_words, push_word};

const CONFIG_FILE: u32 = std::mem::offset_of!(BFEntityType, type_config_file) as u32;
const DEFAULT_SUBTYPE: u32 = std::mem::offset_of!(BFEntityType, default_subtype) as u32;
const ICON_NAMES: u32 = std::mem::offset_of!(BFEntityType, icon_names) as u32;
const REPLACE_COLOR_PALETTES: u32 = std::mem::offset_of!(BFEntityType, replace_color_palettes) as u32;
const REPLACE_COLOR_COUNT: u32 = std::mem::offset_of!(BFEntityType, replace_color_count) as u32;
const REPLACE_COLOR_STARTS: u32 = std::mem::offset_of!(BFEntityType, replace_color_starts) as u32;
const REPLACE_COLOR_AUX: u32 = std::mem::offset_of!(BFEntityType, replace_color_aux) as u32;
const USER_DATA: u32 = std::mem::offset_of!(BFEntityType, user_data) as u32;
const ZT_TYPE: u32 = std::mem::offset_of!(BFEntityType, zt_type) as u32;
const ZT_SUB_TYPE: u32 = std::mem::offset_of!(BFEntityType, zt_sub_type) as u32;
const SOUND_TABLE_SIZE: u32 = std::mem::offset_of!(BFEntityType, sound_table) as u32 + 4;
const SOUND_SECTION: u32 = std::mem::offset_of!(BFEntityType, sound_section) as u32;
const ANIM_TABLE_SIZE: u32 = std::mem::offset_of!(BFEntityType, anim_table) as u32 + 4;
const ANIM_SECTION: u32 = std::mem::offset_of!(BFEntityType, anim_section) as u32;

const VTABLE_GET_SOUNDS_AI_FILE: u32 = 0x34;

/// `GLOBAL_ZTGraphicsMgr`: a pointer-typed global (one read gives the live graphics manager).
const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
/// Offset in the graphics manager of its vector of palette-map object pointers.
const GRAPHICS_PALETTE_MAPS: u32 = 0x154;
/// A palette-map object: entry count and pointer to its entry table.
const PALETTE_COUNT: u32 = 0x24;
const PALETTE_TABLE: u32 = 0x28;
/// Element size of the `vector<vector<int>>` at `replace_color_palettes`.
const PALETTE_LIST_STRIDE: u32 = 12;

const USER_DATA_SIZE: u32 = 0x14;
const USER_DATA_THOUGHTS: u32 = 0;
const USER_DATA_NAME: u32 = 4;
const USER_DATA_LONG_HELP: u32 = 8;
const USER_DATA_THE_STRING: u32 = 0xc;
const USER_DATA_GENERAL_INFO_FILE_NAME: u32 = 0x10;
/// The user-data section name's string id.
const USER_DATA_SECTION_STRING_ID: u32 = 0x55ff;
/// The `ZTApp` byte `loadUserData` sets for a user type whose type and subtype are neither of the two stock names.
const APP_CUSTOM_TYPE_FLAG: u32 = 0x446;
const SECTION_BUFFER_SIZE: usize = 512;

/// Names read from the executable's own string table.
mod names {
    /// `PTR_s_Icon_0063f898`: a pointer to `"Icon"`.
    pub(super) const ICON_POINTER_RVA: u32 = 0x0023_f898;
    /// `"/"`.
    pub(super) const SLASH_RVA: u32 = 0x0023_80a4;
    /// `PTR_s_Animations_0063fa90`: a pointer to `"Animations"`.
    pub(super) const ANIMATIONS_POINTER_RVA: u32 = 0x0023_fa90;
    /// `PTR_s_Sounds_0063f8a4`: a pointer to `"Sounds"`.
    pub(super) const SOUNDS_POINTER_RVA: u32 = 0x0023_f8a4;
    pub(super) const KEY_COLOR_RVA: u32 = 0x0023_f548;
    pub(super) const KEY_NCOLORS_RVA: u32 = 0x0023_fe58;
    pub(super) const KEY_FULL_PALETTE_RVA: u32 = 0x0023_fe78;
    pub(super) const KEY_COLOR_PALETTE_RVA: u32 = 0x0023_fe6c;
    pub(super) const KEY_REPLACE_RVA: u32 = 0x0023_fe64;
    pub(super) const KEY_PAL_RVA: u32 = 0x0023_fe60;
    pub(super) const KEY_NAME_RVA: u32 = 0x0024_35ec;
    pub(super) const KEY_LONG_HELP_RVA: u32 = 0x0024_35e0;
    pub(super) const KEY_THE_STRING_RVA: u32 = 0x0024_35d4;
    pub(super) const KEY_GENERAL_INFO_FILE_NAME_RVA: u32 = 0x0024_35bc;
    pub(super) const KEY_USED_THOUGHT_RVA: u32 = 0x0023_f538;
    pub(super) const STOCK_TYPE_RVA: u32 = 0x0024_35b0;
    pub(super) const STOCK_SUBTYPE_RVA: u32 = 0x0024_35f4;
    pub(super) const SECTION_DEFAULT_LCID_RVA: u32 = 0x0024_f0a0;
    pub(super) const KEY_LCID_RVA: u32 = 0x0024_f0ac;
    /// `"1033"`.
    pub(super) const FALLBACK_LCID_RVA: u32 = 0x0024_f098;
}

/// Vanilla's `vector<vector<int>>::resize(n, &value)` (`0x4bb4cd`, thiscall, `RET 8`).
const INT_VECTOR_LIST_RESIZE_ADDRESS: u32 = 0x004b_b4cd;

fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn pointer_target(rva: u32) -> u32 {
    read_u32(module_address(rva))
}

fn clear_string(string: u32) {
    let begin = read_u32(string);
    if begin != read_u32(string + 4) {
        save_to_memory::<u8>(begin, 0);
        save_to_memory::<u32>(string + 4, begin);
    }
}

fn assign_string(string: u32, text: u32) {
    let length = c_string_bytes(text).len() as u32;
    vanilla_string::assign_range(string, text, text + length);
}

/// `BFEntityType::loadIcons` (`0x4b4da2`): the first non-empty icon-name list among `<prefix>Icon`, then
/// `<default subtype>/Icon` (when there is a default subtype), then `Icon` (all with key `Icon`) is assigned to the
/// type's icon names. `prefix` is a string object. Fails when the type has no config or no list is non-empty; the
/// icon names are left alone then. Vanilla calls the type's `getClass` after the first attempt and after a failed last
/// one.
pub(crate) unsafe fn load_icons(this: u32, prefix: u32) -> bool {
    let config = own_config(this);
    if config == 0 {
        return false;
    }
    let icon = pointer_target(names::ICON_POINTER_RVA);
    let icon_text = c_string_bytes(icon);

    let section = section_name(&[&object_bytes(prefix), &icon_text]);
    let mut list = unsafe { string_list(config, section.as_ptr(), icon) };
    unsafe { call_get_class(this) };

    if list.is_empty() {
        let subtype = object_bytes(this + DEFAULT_SUBTYPE);
        if !subtype.is_empty() {
            let slash = c_string_bytes(module_address(names::SLASH_RVA));
            let section = section_name(&[&subtype, &slash, &icon_text]);
            list = unsafe { string_list(config, section.as_ptr(), icon) };
        }
        if list.is_empty() {
            list = unsafe { string_list(config, icon as *const u8, icon) };
            if list.is_empty() {
                unsafe { call_get_class(this) };
                return false;
            }
        }
    }
    assign_words(this + ICON_NAMES, list.begin(), list.end());
    true
}

/// `BFEntityType::loadAnimations` (`0x4bae0a`): the shared body with an empty prefix string. Subclasses override
/// vtable `+0x7c` with their own prefix; only this base slot is detoured.
pub(crate) unsafe fn load_animations(this: u32) -> bool {
    let prefix = VanillaString::new("");
    unsafe { load_animations_prefix(this, prefix.as_ptr() as u32) }
}

/// `BFEntityType::loadAnimations_prefix` (`0x4b4622`): for a type whose animation table is still empty, names the
/// animation section `<prefix>Animations` and keeps it only if the type's animations config has keys under it. `prefix`
/// is a string object. False, with the section name cleared, when there is no config or no key.
pub(crate) unsafe fn load_animations_prefix(this: u32, prefix: u32) -> bool {
    if read_u32(this + ANIM_TABLE_SIZE) != 0 {
        return true;
    }
    let mut section = object_bytes(prefix);
    section.extend(c_string_bytes(pointer_target(names::ANIMATIONS_POINTER_RVA)));
    let begin = section.as_ptr() as u32;
    vanilla_string::assign_range(this + ANIM_SECTION, begin, begin + section.len() as u32);

    let config = unsafe { animations_ai_file(this) };
    let has_keys = config != 0 && {
        let mut keys = PoolVec::four_byte_elements();
        crate::bfconfigfile::get_keys(config, keys.out_pointer() as u32, read_u32(this + ANIM_SECTION));
        !keys.is_empty()
    };
    if !has_keys {
        clear_string(this + ANIM_SECTION);
    }
    has_keys
}

/// `BFEntityType::loadIcons_noargs` (`0x4bae81`): the `Icon`/`Icon` list of the type's animations config
/// (`getAnimationsAIFile`, vtable `+0x30`), assigned to the icon names when non-empty. Always true; the type's
/// `getClass` is called twice.
pub(crate) unsafe fn load_icons_noargs(this: u32) -> bool {
    let config = unsafe { animations_ai_file(this) };
    let icon = pointer_target(names::ICON_POINTER_RVA);
    let list = if config != 0 { unsafe { string_list(config, icon as *const u8, icon) } } else { PoolVec::four_byte_elements() };
    unsafe { call_get_class(this) };
    if !list.is_empty() {
        assign_words(this + ICON_NAMES, list.begin(), list.end());
    }
    unsafe { call_get_class(this) };
    true
}

/// `BFEntityType::loadSounds` (`0x4b473f`): for a type whose sound table is still empty, names the sound section
/// `"Sounds"` and keeps it only if the type's sounds config (`getSoundsAIFile`, vtable `+0x34`) has keys under it;
/// otherwise the section name is cleared. Always true.
pub(crate) unsafe fn load_sounds(this: u32) -> bool {
    if read_u32(this + SOUND_TABLE_SIZE) != 0 {
        return true;
    }
    assign_string(this + SOUND_SECTION, pointer_target(names::SOUNDS_POINTER_RVA));

    let sounds_config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_SOUNDS_AI_FILE) };
    let config = unsafe { sounds_config(this) };
    let has_keys = config != 0 && {
        let mut keys = PoolVec::four_byte_elements();
        crate::bfconfigfile::get_keys(config, keys.out_pointer() as u32, read_u32(this + SOUND_SECTION));
        !keys.is_empty()
    };
    if !has_keys {
        clear_string(this + SOUND_SECTION);
    }
    true
}

/// How many entries `loadColorRepInfo` copies from the loaded palette map into the copy: the first `ncolors + 1`,
/// bounded by the source's entry count (both signed, as vanilla compares them).
pub(crate) fn palette_copy_len(ncolors: i32, source_count: i32) -> usize {
    let wanted = ncolors.wrapping_add(1);
    if wanted <= 0 || source_count <= 0 {
        0
    } else {
        wanted.min(source_count) as usize
    }
}

/// The start offset `loadColorRepInfo` stores for one `replace` entry and the running total after it: the first entry
/// starts at the `[color]` section's `ncolors`, each next one after the previous entry's own `ncolors`.
pub(crate) fn advance_start(running: &mut i32, entry_count: i32) -> i32 {
    let start = *running;
    *running = start.wrapping_add(entry_count);
    start
}

/// `BFEntityType::loadColorRepInfo` (`0x4bb159`): reads the `[colorrep]`-style section `section` (the type's own
/// config unless `config_param` names another for the per-entry lists). The `color` entry names a section with the
/// base `ncolors`, a `fullpal` palette to copy and a `colorpal` palette to load; the first `ncolors + 1` entries of the
/// loaded palette are copied into the copy. Each name in `replace` then contributes its start offset, a clear
/// `vector<int>` slot (`+0x38`/`+0x44` are resized to the entry count) and the ids of the palette maps loaded from its
/// `pal` list. Returns the AND of every config read.
pub(crate) unsafe fn load_color_rep_info(this: u32, section: u32, config_param: u32) -> bool {
    let own = own_config(this);
    if own == 0 {
        return false;
    }
    let config = if config_param != 0 { config_param } else { own };
    let graphics = pointer_target(GRAPHICS_MGR_RVA);

    let mut color_name = 0u32;
    let mut ncolors = 0i32;
    let mut full_palette = 0u32;
    let mut color_palette = 0u32;
    let found_color = crate::bfconfigfile::get_string(own, section, module_address(names::KEY_COLOR_RVA), &raw mut color_name as u32);
    if !found_color {
        return false;
    }
    let found_ncolors = unsafe { CONFIG_GET_INT.original()(own as *const u32, color_name, module_address(names::KEY_NCOLORS_RVA), &mut ncolors as *mut i32 as *const u32) };
    let found_full = crate::bfconfigfile::get_string(own, color_name, module_address(names::KEY_FULL_PALETTE_RVA), &raw mut full_palette as u32);
    let found_palette = crate::bfconfigfile::get_string(own, color_name, module_address(names::KEY_COLOR_PALETTE_RVA), &raw mut color_palette as u32);
    if !(found_ncolors && found_full && found_palette) {
        return false;
    }
    let mut all_found = true;

    let copy_index = unsafe { COPY_PALETTE_MAP.original()(graphics as *const c_void, full_palette as *const u8) } as u32;
    let palette_index = unsafe { LOAD_PALETTE_MAP.original()(graphics as *const c_void, color_palette as *const u8) } as u32;
    let palette_maps = read_u32(graphics + GRAPHICS_PALETTE_MAPS);
    let copy_target = read_u32(palette_maps + copy_index * 4);
    let source = read_u32(palette_maps + palette_index * 4);
    let copy_len = palette_copy_len(ncolors, get_from_memory::<i32>(source + PALETTE_COUNT));
    for entry in 0..copy_len as u32 {
        let value = read_u32(read_u32(source + PALETTE_TABLE) + entry * 4);
        save_to_memory::<u32>(read_u32(copy_target + PALETTE_TABLE) + entry * 4, value);
    }

    let names_list = unsafe { string_list(own, section as *const u8, module_address(names::KEY_REPLACE_RVA)) };
    let entry_count = ((names_list.end().wrapping_sub(names_list.begin())) as i32) >> 2;
    save_to_memory::<i32>(this + REPLACE_COLOR_COUNT, entry_count);

    let zero = 0i32;
    let zero_address = &zero as *const i32 as u32;
    std_vectors::word_resize(this + REPLACE_COLOR_STARTS, entry_count as u32, zero_address);
    std_vectors::word_resize(this + REPLACE_COLOR_AUX, entry_count as u32, zero_address);

    let palettes = this + REPLACE_COLOR_PALETTES;
    let (mut element, end) = (read_u32(palettes), read_u32(palettes + 4));
    while element != end {
        std_vectors::free_buffer(element, std_vectors::WORD_SIZE);
        element += PALETTE_LIST_STRIDE;
    }
    save_to_memory::<u32>(palettes + 4, read_u32(palettes));
    let empty_vector = [0u32; 3];
    let resize_vectors: unsafe extern "thiscall" fn(u32, u32, *const u32) = unsafe { function_at(INT_VECTOR_LIST_RESIZE_ADDRESS) };
    unsafe { resize_vectors(palettes, entry_count as u32, empty_vector.as_ptr()) };

    let mut running = ncolors;
    let mut count = 0i32;
    for index in 0..entry_count as u32 {
        let entry_name = read_u32(names_list.begin() + index * 4);
        all_found &= unsafe { CONFIG_GET_INT.original()(config as *const u32, entry_name, module_address(names::KEY_NCOLORS_RVA), &mut count as *mut i32 as *const u32) };
        let start = advance_start(&mut running, count);
        save_to_memory::<i32>(read_u32(this + REPLACE_COLOR_STARTS) + index * 4, start);

        let palette_names = unsafe { string_list(config, entry_name as *const u8, module_address(names::KEY_PAL_RVA)) };
        let mut name = palette_names.begin();
        while name != palette_names.end() {
            let id = unsafe { LOAD_PALETTE_MAP.original()(graphics as *const c_void, read_u32(name) as *const u8) } as u32;
            let list = read_u32(palettes) + index * PALETTE_LIST_STRIDE;
            push_word(list, id, |begin, capacity_bytes| unsafe { DEALLOCATE_N_4.original()(begin as *const u32, (capacity_bytes >> 2) as i32) });
            name += 4;
        }
    }
    all_found
}

fn user_default_lcid_text() -> Vec<u8> {
    unsafe { GetUserDefaultLCID() }.to_string().into_bytes()
}

fn keys_of(config: u32, section: &[u8]) -> PoolVec {
    let mut keys = PoolVec::four_byte_elements();
    crate::bfconfigfile::get_keys(config, keys.out_pointer() as u32, section.as_ptr() as u32);
    keys
}

/// The user-data section name: the localised string `0x55ff`; when the config has no such section, the user's locale id
/// in decimal; when it has no such section either, the `LCID` of `[defaultLCID]`, or `1033`.
unsafe fn user_data_section(config: u32) -> Vec<u8> {
    let mut buffer = [0u8; SECTION_BUFFER_SIZE];
    unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, USER_DATA_SECTION_STRING_ID as *const u32, buffer.as_mut_ptr()) };
    let mut section = buffer.iter().copied().take_while(|&byte| byte != 0).collect::<Vec<u8>>();
    section.push(0);
    if !keys_of(config, &section).is_empty() {
        return section;
    }

    section = user_default_lcid_text();
    section.push(0);
    if !keys_of(config, &section).is_empty() {
        return section;
    }

    let mut text = 0u32;
    let found = crate::bfconfigfile::get_string(config, module_address(names::SECTION_DEFAULT_LCID_RVA), module_address(names::KEY_LCID_RVA), &raw mut text as u32);
    section = c_string_bytes(if found { text } else { module_address(names::FALLBACK_LCID_RVA) });
    section.push(0);
    section
}

/// `BFEntityType::loadUserData` (`0x597337`, only reached from `loadData`, for user types): allocates the 0x14-byte
/// user-data block if there is none and fills it from `config`'s user-data section: name, long help, string and general
/// info file name (`+4..+0x10`) and the used-thoughts list pointer (`+0`). Returns whether the name was found. A type
/// that was found and whose type and subtype strings differ from both stock names sets the `ZTApp` custom-type byte.
pub(crate) unsafe fn load_user_data(this: u32, config: u32) -> bool {
    if read_u32(this + USER_DATA) == 0 {
        let block = unsafe { OPERATOR_NEW.original()(USER_DATA_SIZE) } as u32;
        if block != 0 {
            for word in 0..USER_DATA_SIZE / 4 {
                save_to_memory::<u32>(block + word * 4, 0);
            }
        }
        save_to_memory::<u32>(this + USER_DATA, block);
    }

    let section = unsafe { user_data_section(config) };
    let block = read_u32(this + USER_DATA);
    if block == 0 {
        return false;
    }

    let section_ptr = section.as_ptr() as u32;
    let found_name = unsafe { get_string_direct(config, section_ptr, names::KEY_NAME_RVA, block + USER_DATA_NAME) };
    unsafe {
        get_string_direct(config, section_ptr, names::KEY_LONG_HELP_RVA, block + USER_DATA_LONG_HELP);
        get_string_direct(config, section_ptr, names::KEY_THE_STRING_RVA, block + USER_DATA_THE_STRING);
        get_string_direct(config, section_ptr, names::KEY_GENERAL_INFO_FILE_NAME_RVA, block + USER_DATA_GENERAL_INFO_FILE_NAME);
    }
    let thoughts = crate::bfconfigfile::get_string_list_ptr(config, section_ptr, module_address(names::KEY_USED_THOUGHT_RVA));
    save_to_memory::<u32>(block + USER_DATA_THOUGHTS, thoughts);

    if found_name {
        let is_stock_type = object_bytes(this + ZT_TYPE) == c_string_bytes(module_address(names::STOCK_TYPE_RVA));
        let is_stock_subtype = object_bytes(this + ZT_SUB_TYPE) == c_string_bytes(module_address(names::STOCK_SUBTYPE_RVA));
        if !is_stock_type && !is_stock_subtype {
            let app = crate::leaf_queries::app();
            save_to_memory::<u8>(app + APP_CUSTOM_TYPE_FLAG, 1);
        }
    }
    found_name
}

/// `BFConfigFile::getString` writing its interned pointer straight to `out`.
unsafe fn get_string_direct(config: u32, section: u32, key_rva: u32, out: u32) -> bool {
    crate::bfconfigfile::get_string(config, section, module_address(key_rva), out)
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(LOAD_ICONS)]
    unsafe extern "thiscall" fn load_icons_detour(this: *const u32, prefix: *const u32) -> u32 {
        unsafe { load_icons(this as u32, prefix as u32) as u32 }
    }

    #[detour(LOAD_ICONS_NOARGS)]
    unsafe extern "thiscall" fn load_icons_noargs_detour(this: *const u32) -> u32 {
        unsafe { load_icons_noargs(this as u32) as u32 }
    }

    #[detour(LOAD_ANIMATIONS)]
    unsafe extern "thiscall" fn load_animations_detour(this: *const u32) -> bool {
        unsafe { load_animations(this as u32) }
    }

    #[detour(LOAD_ANIMATIONS_PREFIX)]
    unsafe extern "thiscall" fn load_animations_prefix_detour(this: *const u32, prefix: *const i32) -> u32 {
        unsafe { load_animations_prefix(this as u32, prefix as u32) as u32 }
    }

    #[detour(LOAD_SOUNDS)]
    unsafe extern "thiscall" fn load_sounds_detour(this: *const u32) -> u32 {
        unsafe { load_sounds(this as u32) as u32 }
    }

    #[detour(LOAD_COLOR_REP_INFO)]
    unsafe extern "thiscall" fn load_color_rep_info_detour(this: *const u32, section: *const i8, config: *const u32) -> u32 {
        unsafe { load_color_rep_info(this as u32, section as u32, config as u32) as u32 }
    }

    #[detour(LOAD_USER_DATA)]
    unsafe extern "thiscall" fn load_user_data_detour(this: *const u32, config: *const i32) -> u32 {
        unsafe { load_user_data(this as u32, config as u32) as u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn load_icons(this: u32, prefix: u32) -> bool {
            unsafe { super::LOAD_ICONS_DETOUR.call(this as *const u32, prefix as *const u32) & 0xff != 0 }
        }
        pub(crate) fn load_icons_noargs(this: u32) -> bool {
            unsafe { super::LOAD_ICONS_NOARGS_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn load_animations(this: u32) -> bool {
            unsafe { super::LOAD_ANIMATIONS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_animations_prefix(this: u32, prefix: u32) -> bool {
            unsafe { super::LOAD_ANIMATIONS_PREFIX_DETOUR.call(this as *const u32, prefix as *const i32) & 0xff != 0 }
        }
        pub(crate) fn load_sounds(this: u32) -> bool {
            unsafe { super::LOAD_SOUNDS_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn load_color_rep_info(this: u32, section: u32, config: u32) -> bool {
            unsafe { super::LOAD_COLOR_REP_INFO_DETOUR.call(this as *const u32, section as *const i8, config as *const u32) & 0xff != 0 }
        }
        pub(crate) fn load_user_data(this: u32, config: u32) -> bool {
            unsafe { super::LOAD_USER_DATA_DETOUR.call(this as *const u32, config as *const i32) & 0xff != 0 }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentitytype resource detours: {e:?}");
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
    fn palette_copy_is_bounded_by_ncolors_plus_one_and_the_source_count() {
        assert_eq!(palette_copy_len(15, 256), 16);
        assert_eq!(palette_copy_len(15, 10), 10);
        assert_eq!(palette_copy_len(0, 256), 1);
        assert_eq!(palette_copy_len(-1, 256), 0);
        assert_eq!(palette_copy_len(-5, 256), 0);
        assert_eq!(palette_copy_len(15, 0), 0);
        assert_eq!(palette_copy_len(15, -3), 0);
        assert_eq!(palette_copy_len(i32::MAX, 256), 0);
    }

    #[test]
    fn starts_are_a_running_total_beginning_at_the_base_count() {
        let mut running = 4;
        let starts: Vec<i32> = [3, 5, 2].into_iter().map(|count| advance_start(&mut running, count)).collect();
        assert_eq!(starts, vec![4, 7, 12]);
        assert_eq!(running, 14);
        let mut running = i32::MAX;
        assert_eq!(advance_start(&mut running, 1), i32::MAX);
        assert_eq!(running, i32::MIN);
    }

    #[test]
    fn icon_section_names() {
        assert_eq!(section_name(&[b"a_", b"Icon"]), b"a_Icon\0");
        assert_eq!(section_name(&[b"sub", b"/", b"Icon"]), b"sub/Icon\0");
    }
}
