//! `BFEntityType`'s constructor (`0x4be045`), non-deleting destructor (`0x500783`) and scalar-deleting destructor
//! (`0x5fe1a4`, vtable `+0x0c`).
//!
//! The type is read and written in place at its vanilla offsets (style 1): derived constructors embed the base and call
//! it, and every loader reads the type through raw offsets. Everything that owns memory is built and torn down through
//! vanilla's own helpers, so each buffer and node stays on the allocator that later frees it:
//! - the five strings (`+0x10`, `+0x98`, `+0xa4`, `+0xdc`, `+0xf4`) by vanilla's `basic_string(cap = 8)` constructor
//!   (`0x404cf4`) and destructor (`0x4012ba`);
//! - the animation and sound tables (`+0xd0`, `+0xe8`) by the `map` constructor `0x404b91` (head node from the 0x18-byte
//!   freelist `0x638008`) and `vanilla_rbtree`'s clear; the head nodes go back to that freelist directly;
//! - the two `BFConfigFile`s (`+0x80`, `+0x8c`) by the vanilla tree constructors `0x401e21`/`0x4b3805` and
//!   `BFConfigFile::release` (`0x40a5bc`), so their `tree_root` is a real header node; the clear `0x401e85` and the
//!   return of the head node to the 0x20-byte freelist `0x63800c` follow in the destructor;
//! - the vectors by `0x4012e8` (`vector<int>`), `0x402970`/`0x40dce2` (buffer free for 12/20-byte elements) and the
//!   element destroyers `0x4f255f`/`0x500eb1`.
//!
//! The constructor ends with the ported `setType` and `setSubtype`.
//!
//! ## Differences from vanilla
//! - `+0x34` (the replace-colour count) is zeroed; vanilla leaves it as the allocation held it until `loadColorRepInfo`
//!   runs.
//! - The comparator byte stored in each tree header (`+0x88`, `+0x94`, `+0xd8`, `+0xf0`... the third word of the `map`
//!   and `BFConfigFile` headers) is `0`; vanilla copies a byte of `this`. The comparator is an empty class and nothing
//!   reads the byte.
//! - The non-deleting destructor returns `this`; vanilla returns whatever the last helper left in `EAX`, and every caller
//!   ignores it.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfconfigfile::{ATTEMPT_0 as CONFIG_ATTEMPT, RELEASE as CONFIG_RELEASE},
    bfentitytype::{CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, SET_SUBTYPE, SET_TYPE},
    msvc_std_basic_string::{APPEND_RANGE, BASIC_STRING_0, BASIC_STRING_4},
    msvc_std_mapint_float::TREE as MAP_TREE,
    msvc_std_tree32::TREE32_FLAG,
    msvc_std_vector_t_4::VECTOR_T_4,
    msvc_std_vectorgxmixerlink::FREE_BUFFER_0X402970,
    standalone::OPERATOR_DELETE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::orchestration::unload_data;
use crate::globals::get_module_base;
use crate::util::{function_at, get_from_memory, save_to_memory};
use crate::vanilla_rbtree::{rb_tree_clear, MAP_NODE_SIZE};

/// `ISRItemInitializer`'s vtable (`0x630d2c`), the one the constructor starts with.
const VTABLE_INITIALIZER_RVA: u32 = 0x0023_0d2c;
/// `BFEntityType`'s vtable (`0x62e28c`).
const VTABLE_BFENTITYTYPE_RVA: u32 = 0x0022_e28c;
/// Head of the 0x18-byte node freelist (`DAT_00638008`) the animation and sound tables draw from.
const MAP_NODE_FREELIST_RVA: u32 = 0x0023_8008;
/// Head of the 0x20-byte node freelist (`DAT_0063800c`) the config files' tree headers draw from.
const CONFIG_NODE_FREELIST_RVA: u32 = 0x0023_800c;

/// Initial capacity of every string the constructor builds.
const STRING_CAPACITY: u32 = 8;
const ELEMENTS_STRIDE: u32 = 0x14;
const PALETTE_STRIDE: u32 = 0xc;

const ELEMENTS: u32 = 0x04;
const DEFAULT_SUBTYPE: u32 = 0x10;
const ICON_NAMES: u32 = 0x1c;
const REPLACE_COLOR_PALETTES: u32 = 0x28;
const REPLACE_COLOR_COUNT: u32 = 0x34;
const REPLACE_COLOR_STARTS: u32 = 0x38;
const REPLACE_COLOR_AUX: u32 = 0x44;
const TYPE_CONFIG_FILE: u32 = 0x80;
const SECOND_CONFIG_FILE: u32 = 0x8c;
const ZT_TYPE: u32 = 0x98;
const ZT_SUB_TYPE: u32 = 0xa4;
const ANIM_TABLE: u32 = 0xd0;
const ANIM_SECTION: u32 = 0xdc;
const SOUND_TABLE: u32 = 0xe8;
const SOUND_SECTION: u32 = 0xf4;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn read(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn write_u32(address: u32, value: u32) {
    save_to_memory::<u32>(address, value);
}

fn write_u8(address: u32, value: u8) {
    save_to_memory::<u8>(address, value);
}

fn write_zero_words(address: u32, words: u32) {
    for index in 0..words {
        write_u32(address + index * 4, 0);
    }
}

/// An empty string of capacity 8 with its first byte cleared, built by vanilla's constructor at `slot`.
unsafe fn construct_string(slot: u32) {
    unsafe { BASIC_STRING_4.original()(slot as *const c_void, 0, STRING_CAPACITY as *const u32) };
    write_u8(read(slot + 4), 0);
}

unsafe fn destroy_string(slot: u32) {
    unsafe { BASIC_STRING_0.original()(slot as *const c_void) };
}

/// Pushes a tree's head node back on the freelist at `freelist_rva`.
fn return_head_node(head: u32, freelist_rva: u32) {
    if head != 0 {
        let freelist = module_address(freelist_rva);
        write_u32(head, read(freelist));
        write_u32(freelist, head);
    }
}

unsafe fn config_release(config: u32) {
    unsafe { CONFIG_RELEASE.original()(config as *const u32) };
}

/// `BFEntityType::BFEntityType` (`0x4be045`): builds a type in place at `this` (`0x100` bytes of uninitialised memory)
/// named `type_name` (a string object), with `subtype` (a string object) and the config file at `config_path` (a C string,
/// possibly empty). Derived constructors overwrite the vtable afterwards.
pub(crate) unsafe fn construct(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe {
        write_u32(this, module_address(VTABLE_INITIALIZER_RVA));
        write_zero_words(this + ELEMENTS, 3);
        construct_string(this + DEFAULT_SUBTYPE);
        write_zero_words(this + ICON_NAMES, 3);
        write_zero_words(this + REPLACE_COLOR_PALETTES, 3);
        write_u32(this + REPLACE_COLOR_COUNT, 0);
        write_zero_words(this + REPLACE_COLOR_STARTS, 3);
        write_zero_words(this + REPLACE_COLOR_AUX, 3);

        write_u32(this + 0x50, 0);
        write_u8(this + 0x54, 0);
        write_u8(this + 0x55, 0);
        write_u8(this + 0x56, 1);
        write_u8(this + 0x57, 0);
        write_u8(this + 0x58, 0);
        write_u8(this + 0x59, 1);
        write_u8(this + 0x5a, 0);
        write_u8(this + 0x5b, 1);
        write_u8(this + 0x5c, 0);
        write_u8(this + 0x5d, 0);
        write_u8(this + 0x5e, 1);
        write_u8(this + 0x60, 0);
        write_u32(this + 0x64, 0);
        write_u32(this + 0x68, 0);
        for offset in 0x6c..=0x6f {
            write_u8(this + offset, 0);
        }
        write_u32(this + 0x70, 0);
        write_u32(this + 0x74, 0);

        let comparator = 0u8;
        TREE32_FLAG.original()((this + TYPE_CONFIG_FILE) as *const u32, &comparator, 0);
        config_release(this + TYPE_CONFIG_FILE);
        let tree32_default: unsafe extern "thiscall" fn(u32) = function_at(TREE32_DEFAULT_ADDRESS);
        tree32_default(this + SECOND_CONFIG_FILE);
        config_release(this + SECOND_CONFIG_FILE);

        construct_string(this + ZT_TYPE);
        construct_string(this + ZT_SUB_TYPE);
        write_zero_words(this + 0xb0, 7);
        write_u8(this + 0xcc, 1);

        MAP_TREE.original()((this + ANIM_TABLE) as *const c_void, &comparator, &comparator);
        construct_string(this + ANIM_SECTION);
        MAP_TREE.original()((this + SOUND_TABLE) as *const c_void, &comparator, &comparator);
        construct_string(this + SOUND_SECTION);

        write_u32(this, module_address(VTABLE_BFENTITYTYPE_RVA));
        set_type(this, type_name, config_path);
        set_subtype(this, subtype);
        write_u32(this + 0x78, 0);
        write_u32(this + 0x7c, 0);
    }
    this
}

/// Whether the string object at `string` holds no characters.
fn string_is_empty(string: u32) -> bool {
    read(string) == read(string + 4)
}

/// `std::string::assign(first, last)` of the string object at `source` into the one at `target`, as vanilla inlines it:
/// the characters both strings have room for are copied over, a longer source then goes through vanilla's `append`
/// (which owns the growth policy), and a shorter one cuts the target at the copied length.
unsafe fn assign_string(target: u32, source: u32) {
    let (first, last) = (read(source), read(source + 4));
    let (begin, end) = (read(target), read(target + 4));
    let (source_len, target_len) = (last.wrapping_sub(first), end.wrapping_sub(begin));
    let copied = source_len.min(target_len);
    for offset in 0..copied {
        write_u8(begin + offset, get_from_memory::<u8>(first + offset));
    }
    if source_len > copied {
        unsafe { APPEND_RANGE.original()(target as *const c_void, (first + copied) as *const u32, last as *const u32, 0) };
    } else if copied < target_len {
        write_u8(begin + copied, 0);
        write_u32(target + 4, begin + copied);
    }
}

/// `BFEntityType::setType` (`0x4be24e`): sets the type name (the string object `type_name`) and, when `config_path` (a C
/// string) is non-empty, loads that file into the type's own config. An empty name changes nothing, config included.
/// A null `config_path` counts as empty (vanilla dereferences it).
pub(crate) unsafe fn set_type(this: u32, type_name: u32, config_path: u32) {
    if string_is_empty(type_name) {
        return;
    }
    if type_name != this + ZT_TYPE {
        unsafe { assign_string(this + ZT_TYPE, type_name) };
    }
    if config_path != 0 && get_from_memory::<u8>(config_path) != 0 {
        unsafe { CONFIG_ATTEMPT.original()((this + TYPE_CONFIG_FILE) as *const u32, config_path as *const i8) };
    }
}

/// `BFEntityType::setSubtype` (`0x4be30f`): sets the subtype name from the string object `subtype`; an empty name changes
/// nothing.
pub(crate) unsafe fn set_subtype(this: u32, subtype: u32) {
    if string_is_empty(subtype) || subtype == this + ZT_SUB_TYPE {
        return;
    }
    unsafe { assign_string(this + ZT_SUB_TYPE, subtype) };
}

/// `BFEntityType::~BFEntityType` (`0x500783`): tears the type down without freeing it. The vtable is reset first so the
/// `unloadData` substeps reach `BFEntityType`'s own slots.
pub(crate) unsafe fn destroy(this: u32) {
    unsafe {
        write_u32(this, module_address(VTABLE_BFENTITYTYPE_RVA));
        config_release(this + TYPE_CONFIG_FILE);
        config_release(this + SECOND_CONFIG_FILE);
        unload_data(this);

        destroy_string(this + SOUND_SECTION);
        rb_tree_clear(this + SOUND_TABLE, MAP_NODE_SIZE);
        return_head_node(read(this + SOUND_TABLE), MAP_NODE_FREELIST_RVA);

        destroy_string(this + ANIM_SECTION);
        rb_tree_clear(this + ANIM_TABLE, MAP_NODE_SIZE);
        return_head_node(read(this + ANIM_TABLE), MAP_NODE_FREELIST_RVA);

        destroy_string(this + ZT_SUB_TYPE);
        destroy_string(this + ZT_TYPE);

        let clear_config_tree: unsafe extern "thiscall" fn(u32) = function_at(TREE_CLEAR_CONFIG_ADDRESS);
        for config in [SECOND_CONFIG_FILE, TYPE_CONFIG_FILE] {
            config_release(this + config);
            clear_config_tree(this + config);
            return_head_node(read(this + config), CONFIG_NODE_FREELIST_RVA);
        }

        VECTOR_T_4.original()((this + REPLACE_COLOR_AUX) as *const u32);
        VECTOR_T_4.original()((this + REPLACE_COLOR_STARTS) as *const u32);

        let destroy_int_vector: unsafe extern "thiscall" fn(u32, u32) -> u32 = function_at(INT_VECTOR_DESTROY_ADDRESS);
        let mut palette = read(this + REPLACE_COLOR_PALETTES);
        let palettes_end = read(this + REPLACE_COLOR_PALETTES + 4);
        while palette != palettes_end {
            destroy_int_vector(palette, 0);
            palette = palette.wrapping_add(PALETTE_STRIDE);
        }
        FREE_BUFFER_0X402970.original()((this + REPLACE_COLOR_PALETTES) as *const u32);

        VECTOR_T_4.original()((this + ICON_NAMES) as *const u32);
        destroy_string(this + DEFAULT_SUBTYPE);

        let destroy_element: unsafe extern "thiscall" fn(u32, u32) -> u32 = function_at(ELEMENT_DESTROY_ADDRESS);
        let mut element = read(this + ELEMENTS);
        let elements_end = read(this + ELEMENTS + 4);
        while element != elements_end {
            destroy_element(element, 0);
            element = element.wrapping_add(ELEMENTS_STRIDE);
        }
        let free_elements_buffer: unsafe extern "thiscall" fn(u32) = function_at(ELEMENTS_FREE_BUFFER_ADDRESS);
        free_elements_buffer(this + ELEMENTS);
    }
}

/// `BFEntityType::~BFEntityType` scalar-deleting form (`0x5fe1a4`): destroys, then frees the object when bit 0 of `flags`
/// is set. Returns `this`.
pub(crate) unsafe fn destroy_and_delete(this: u32, flags: u8) -> u32 {
    unsafe {
        destroy(this);
        if flags & 1 != 0 {
            OPERATOR_DELETE.original()(this);
        }
    }
    this
}

/// `0x4b3805`: the default tree constructor for the second config file (thiscall, no stack arguments).
const TREE32_DEFAULT_ADDRESS: u32 = 0x004b_3805;
/// `0x401e85`: clears a `BFConfigFile`'s tree (thiscall, no stack arguments).
const TREE_CLEAR_CONFIG_ADDRESS: u32 = 0x0040_1e85;
/// `0x4f255f`: `vector<int>` destroy (thiscall, `RET 4`; bit 0 of the argument frees the object).
const INT_VECTOR_DESTROY_ADDRESS: u32 = 0x004f_255f;
/// `0x500eb1`: destroys one 0x14-byte element of the `+0x04` vector (thiscall, `RET 4`; bit 0 frees the object).
const ELEMENT_DESTROY_ADDRESS: u32 = 0x0050_0eb1;
/// `0x40dce2`: frees the `+0x04` vector's buffer (thiscall, no stack arguments).
const ELEMENTS_FREE_BUFFER_ADDRESS: u32 = 0x0040_dce2;

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const u32, config_path: *const i8) -> *const u32 {
        unsafe { construct(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const i32 {
        unsafe { destroy_and_delete(this as u32, flags) as *const i32 }
    }

    #[detour(SET_TYPE)]
    unsafe extern "thiscall" fn set_type_detour(this: *const u32, type_name: *const u32, config_path: *const i8) {
        unsafe { set_type(this as u32, type_name as u32, config_path as u32) }
    }

    #[detour(SET_SUBTYPE)]
    unsafe extern "thiscall" fn set_subtype_detour(this: *const u32, subtype: *const u32) {
        unsafe { set_subtype(this as u32, subtype as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const u32, config_path as *const i8) as u32 }
        }
        pub(crate) fn set_type(this: u32, type_name: u32, config_path: u32) {
            unsafe { super::SET_TYPE_DETOUR.call(this as *const u32, type_name as *const u32, config_path as *const i8) };
        }
        pub(crate) fn set_subtype(this: u32, subtype: u32) {
            unsafe { super::SET_SUBTYPE_DETOUR.call(this as *const u32, subtype as *const u32) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentitytype lifecycle detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
