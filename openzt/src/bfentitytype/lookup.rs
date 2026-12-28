//! `BFEntityType`'s lookups: `getAnimRoot`, `getSoundRoot`, `getUnitCount`, `findAnim` and `findSound`.
//!
//! The type is read and written in place at its vanilla offsets (style 1). The two lookup tables (`anim_table` at
//! `+0xd0`, `sound_table` at `+0xe8`) are vanilla `map<const char*, ...>` trees ordered by an unsigned byte-wise
//! `strcmp`; their nodes (0x18 bytes) come from vanilla's freelist. Lookups and inserts run in Rust through
//! `vanilla_rbtree` (nodes from `PoolAlloc`'s own freelist), and the per-codename counters behind `getUnitCount`
//! (`0x63e260`) live in the Rust-owned `stores::counter_map`. Key pointers are the config's interned strings and are
//! not owned. The animation and sound config getters, `BFAnimCache` and the sound manager stay in vanilla.
//!
//! Subclasses override `getAnimRoot`/`getSoundRoot` (vtable `+0x28`/`+0x2c`), `getClass` (`+0x14`) and the two config
//! slots (`+0x30`/`+0x34`), so `findAnim`/`findSound` reach all of them through the vtable. Only `BFEntityType`'s own
//! `getAnimRoot`/`getSoundRoot` are detoured here.
//!
//! ## Differences from vanilla
//! - Path building uses a growing buffer instead of vanilla's 64-byte (`findAnim`) and 260-byte (`findSound`) stack
//!   buffers, which overflow on a longer path.
//! - `getUnitCount`/`findAnim`/`findSound` look the table entry up once where vanilla repeats the identical lookup
//!   after computing the new value.
//! - `findSound`: an allocation failure for the `SNDSound` returns null (vanilla stores null and dereferences it), and
//!   a sound list with fewer than two entries gives attenuation `0` (vanilla reads past the list when it is empty).
//!   Vanilla's decompile shows the attenuation call taking the config string, but the asm passes the `atoi` result.
//! - A table entry that exists but whose sound is not valid is replaced by a new sound and the old one is leaked,
//!   exactly as vanilla does.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfanimcache::{FIND_ANIM as CACHE_FIND_ANIM, GET_KEY as CACHE_GET_KEY},
    bfentitytype::{
        CHECK_TYPE, CONVERT_LIST_TO_INTS, CONVERT_STRING_TO_ID, FIND_ANIM, FIND_SOUND, GET_ANIM_ROOT, GET_SOUND_ROOT, GET_UNIT_COUNT,
    },
    gxlleanimset::{ATTEMPT_0 as ANIM_SET_ATTEMPT, DATA_SIZE as ANIM_SET_DATA_SIZE},
    standalone::OPERATOR_NEW,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::base::BFEntityType;
use super::config::{animations_ai_file, call_get_class, module_address, string_list};
use crate::gxlleanim;
use crate::pool_vec::PoolVec;
use crate::std_containers::c_atol;
use crate::std_vectors;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_rbtree::{
    rb_c_string_map_find_or_insert as c_string_entry, rb_find_c_string as find_c_string, rb_string_map_erase_node_sized,
    rb_string_map_find, rb_string_map_find_or_insert_with, STRING_MAP_NODE_SIZE, STRING_MAP_VALUE,
};
use crate::vanilla_string::{self, c_string_bytes, object_bytes, VanillaString};
use crate::ztanimaltype::world_manager;
use crate::ztworld::mgr::stores::counter_map;

const ANIM_TABLE: u32 = std::mem::offset_of!(BFEntityType, anim_table) as u32;
const ANIM_SECTION: u32 = std::mem::offset_of!(BFEntityType, anim_section) as u32;
const SOUND_TABLE: u32 = std::mem::offset_of!(BFEntityType, sound_table) as u32;
const SOUND_SECTION: u32 = std::mem::offset_of!(BFEntityType, sound_section) as u32;
const ZT_TYPE: u32 = std::mem::offset_of!(BFEntityType, zt_type) as u32;
const ZT_SUB_TYPE: u32 = std::mem::offset_of!(BFEntityType, zt_sub_type) as u32;

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_GET_ANIM_ROOT: u32 = 0x28;
const VTABLE_GET_SOUND_ROOT: u32 = 0x2c;
const VTABLE_GET_SOUNDS_AI_FILE: u32 = 0x34;

/// `GLOBAL_BFAnimCache`: a pointer-typed global.
const ANIM_CACHE_RVA: u32 = 0x0023_8044;
/// `GLOBAL_DX8SndMgr`: a pointer-typed global, null while sound is unavailable.
const SOUND_MANAGER_RVA: u32 = 0x0023_80a8;
/// `BFEntityType`'s global string-to-id map (`std::map<std::string, int>`, `0x006435a0`, RVA `0x002435a0`).
const STRING_TO_ID_MAP_RVA: u32 = 0x0024_35a0;

/// `SNDSound`'s vtable (`.rdata`, a raw address).
const SND_SOUND_VTABLE: u32 = 0x0063_0bc0;
const SOUND_VTABLE_PREPARE: u32 = 0x0c;
const SOUND_VTABLE_VALID: u32 = 0x14;
const SOUND_VTABLE_SET_BASE_ATTENUATION: u32 = 0x48;
const SOUND_SIZE: u32 = 8;

/// The value of a `map<const char*, T>` node.
const C_STRING_NODE_VALUE: u32 = 0x14;

/// The path separator, extension of an animation file and extension of a sound file in the executable's string table
/// (`0x6380a4`, `0x63809c`, `0x63952c`).
const SEPARATOR: &[u8] = b"/";
const ANIMATION_EXTENSION: &[u8] = b".ani";
const SOUND_EXTENSION: &[u8] = b".wav";

fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn read_u8(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

/// The `/`-terminated directory string of `getAnimRoot`/`getSoundRoot`: the class name, then the type name when there
/// is one, then (animations only) the subtype name when there is a type name.
fn root_bytes(class: &[u8], type_name: &[u8], subtype: Option<&[u8]>) -> Vec<u8> {
    let mut root = [class, SEPARATOR].concat();
    if !type_name.is_empty() {
        root.extend([type_name, SEPARATOR].concat());
        if let Some(subtype) = subtype.filter(|subtype| !subtype.is_empty()) {
            root.extend([subtype, SEPARATOR].concat());
        }
    }
    root
}

unsafe fn class_bytes(this: u32) -> Vec<u8> {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    let class = unsafe { get_class(this) };
    if class == 0 {
        Vec::new()
    } else {
        object_bytes(class)
    }
}

/// Builds `root` as a vanilla string at `out` and returns `out`.
unsafe fn write_string(out: u32, root: &[u8]) -> u32 {
    let words = VanillaString::from_bytes(root).release();
    for (index, word) in words.into_iter().enumerate() {
        save_to_memory::<u32>(out + index as u32 * 4, word);
    }
    out
}

/// `BFEntityType::getAnimRoot` (`0x40cf82`): the type's directory for animation files, `class/type/subtype/`, written
/// as a vanilla string to `out`.
pub(crate) unsafe fn get_anim_root(this: u32, out: u32) -> u32 {
    let class = unsafe { class_bytes(this) };
    let root = root_bytes(&class, &object_bytes(this + ZT_TYPE), Some(&object_bytes(this + ZT_SUB_TYPE)));
    unsafe { write_string(out, &root) }
}

/// `BFEntityType::getSoundRoot` (`0x430835`): `class/type/`, written as a vanilla string to `out`.
pub(crate) unsafe fn get_sound_root(this: u32, out: u32) -> u32 {
    let class = unsafe { class_bytes(this) };
    let root = root_bytes(&class, &object_bytes(this + ZT_TYPE), None);
    unsafe { write_string(out, &root) }
}

/// `BFEntityType::getUnitCount` (`0x4f6cc5`): how many units of `name` (a string object) exist, adding one first when
/// `increment` is set. The shared per-codename counters live in `stores::counter_map`; a name with no entry gets one.
pub(crate) unsafe fn get_unit_count(name: u32, increment: bool) -> i32 {
    let name = object_bytes(name);
    if increment {
        counter_map::add(&name, 1)
    } else {
        counter_map::get_or_insert_zero(&name)
    }
}

/// The animation path of `findAnim`: `root + text + "/" + text + ".ani"`, or `text` itself when it already names a
/// `.ani` file.
fn animation_path(root: &[u8], text: &[u8]) -> Vec<u8> {
    let mut path = if contains(text, ANIMATION_EXTENSION) { text.to_vec() } else { [root, text, SEPARATOR, text, ANIMATION_EXTENSION].concat() };
    path.push(0);
    path
}

/// The sound path of `findSound`: `root + text + ".wav"`, or `text` itself when it already names a `.wav` file.
fn sound_path(root: &[u8], text: &[u8]) -> Vec<u8> {
    let mut path = if contains(text, SOUND_EXTENSION) { text.to_vec() } else { [root, text, SOUND_EXTENSION].concat() };
    path.push(0);
    path
}

/// A vanilla string a callee builds into storage the caller never initialised, destroyed with vanilla's destructor.
struct CalleeString([u32; 3]);

impl CalleeString {
    fn new() -> Self {
        Self([0; 3])
    }

    fn out(&mut self) -> *mut u32 {
        self.0.as_mut_ptr()
    }

    fn begin(&self) -> u32 {
        unsafe { self.0.as_ptr().read_volatile() }
    }
}

impl Drop for CalleeString {
    fn drop(&mut self) {
        if self.begin() != 0 {
            crate::vanilla_string::free_buffer(self.0.as_ptr() as u32);
        }
    }
}

/// The pointer of the config key in `keys` (a `vector<char*>` from `getKeys`) that spells `name`, if any.
fn find_key(keys: &PoolVec, name: &[u8]) -> Option<u32> {
    (keys.begin()..keys.end()).step_by(4).map(read_u32).find(|&key| c_string_bytes(key) == name)
}

fn animation_cache() -> u32 {
    read_u32(module_address(ANIM_CACHE_RVA))
}

fn cache_find_anim(path: u32) -> u32 {
    anim_cache_find_anim(animation_cache(), path, 0)
}

unsafe fn config_string(config: u32, section: u32, name: u32) -> Option<u32> {
    let mut text = 0u32;
    let found = crate::bfconfigfile::get_string(config, section, name, &raw mut text as u32);
    (found && text != 0).then_some(text)
}

/// `BFEntityType::findAnim` (`0x402062`): the animation for `name` (a C string). A name already in the type's table is
/// answered from `BFAnimCache` with the path stored there. Otherwise the path is built from the animations config
/// (`root + file + "/" + file + ".ani"`), loaded through `BFAnimCache`, and its interned copy is stored in the table.
/// Null when the type has no animations config, the name is not in the animation section, or it is not one of the
/// section's keys.
pub(crate) unsafe fn find_anim(this: u32, name: u32) -> u32 {
    let table = this + ANIM_TABLE;
    if let Some(node) = find_c_string(table, name) {
        return cache_find_anim(read_u32(node + C_STRING_NODE_VALUE));
    }

    let mut root = CalleeString::new();
    let get_anim_root: unsafe extern "thiscall" fn(u32, *mut u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_ANIM_ROOT) };
    unsafe { get_anim_root(this, root.out()) };
    let config = unsafe { animations_ai_file(this) };
    let section = read_u32(this + ANIM_SECTION);
    let text = if config == 0 { None } else { unsafe { config_string(config, section, name) } };
    let Some(text) = text else {
        unsafe { call_get_class(this) };
        return 0;
    };
    let path = animation_path(&c_string_bytes(root.begin()), &c_string_bytes(text));

    let mut keys = PoolVec::four_byte_elements();
    crate::bfconfigfile::get_keys(config, keys.out_pointer() as u32, section);
    let Some(key) = find_key(&keys, &c_string_bytes(name)) else {
        return 0;
    };

    let anim = cache_find_anim(path.as_ptr() as u32);
    let interned = cache_key(animation_cache(), path.as_ptr() as u32);
    if interned != 0 {
        let node = c_string_entry(table, key);
        save_to_memory::<u32>(node + C_STRING_NODE_VALUE, interned);
    }
    anim
}

/// A cache node's key string (`std::string` at `+0x10`) and value (`GXLLEAnimSet` at `+0x1c`, `0x28` bytes).
const CACHE_NODE_KEY: u32 = 0x10;
const CACHE_NODE_SET: u32 = 0x1c;
const CACHE_NODE_SIZE: u32 = 0x44;
const CACHE_DATA_SIZE_TOTAL: u32 = 0x0c;
const CACHE_SET_ANIMS: u32 = 0x10;
const CACHE_SET_CACHED_FLAG: u32 = 0x24;
const CACHE_SET_PARAM_FLAG: u32 = 0x25;

/// `BFAnimCache::findAnim` (`0x00401fdd`): returns the cached `GXLLEAnimSet*` for the C string at `path`, loading it
/// into a new `0x44`-byte tree node on a miss. On load success, adds `GXLLEAnimSet::dataSize` to `cache+0xc` and sets
/// the two flags at `set+0x24 = 1`, `set+0x25 = flag`. On load failure, erases the inserted node and returns `0`.
pub(crate) fn anim_cache_find_anim(cache: u32, path: u32, flag: u8) -> u32 {
    let bytes = c_string_bytes(path);
    if let Some(node) = rb_string_map_find(cache, &bytes) {
        return node + CACHE_NODE_SET;
    }
    let first = bytes.as_ptr() as u32;
    let last = first.wrapping_add(bytes.len() as u32);
    let (node, _inserted) = rb_string_map_find_or_insert_with(cache, &bytes, CACHE_NODE_SIZE, |node| {
        save_to_memory(node + CACHE_NODE_KEY, [0u32; 3]);
        vanilla_string::construct_range(node + CACHE_NODE_KEY, first, last);
        save_to_memory(node + CACHE_NODE_SET, [0u32; 10]);
    });
    let set = node + CACHE_NODE_SET;
    if unsafe { ANIM_SET_ATTEMPT.original()(set as *const c_void, path as *const i8) } {
        let size = unsafe { ANIM_SET_DATA_SIZE.original()(set as *const c_void) };
        let total = get_from_memory::<i32>(cache + CACHE_DATA_SIZE_TOTAL).wrapping_add(size);
        save_to_memory(cache + CACHE_DATA_SIZE_TOTAL, total);
        save_to_memory(set + CACHE_SET_CACHED_FLAG, 1u8);
        save_to_memory(set + CACHE_SET_PARAM_FLAG, flag);
        set
    } else {
        rb_string_map_erase_node_sized(cache, node, CACHE_NODE_SIZE, &|erased| {
            gxlleanim::release_set(erased + CACHE_NODE_SET);
            std_vectors::free_buffer(erased + CACHE_NODE_SET + CACHE_SET_ANIMS, gxlleanim::ANIM_SIZE);
            vanilla_string::free_buffer(erased + CACHE_NODE_KEY);
        });
        0
    }
}

/// `BFAnimCache::getKey` (`0x0040c904`): the begin pointer of the cache's own copy of the key equal to the C string at
/// `path`, or `0` when it has none. The cache starts with its `map<string, ...>`.
pub(crate) fn cache_key(cache: u32, path: u32) -> u32 {
    rb_string_map_find(cache, &c_string_bytes(path)).map_or(0, |node| read_u32(node + CACHE_NODE_KEY))
}

fn low_byte_set(value: u32) -> bool {
    value & 0xff != 0
}

/// `BFEntityType::findSound` (`0x44084b`): the usable `SNDSound` for `name` (a C string). A sound already in the
/// type's table is returned when its `valid` slot says it holds a sound. Otherwise, with a sound manager and a sound
/// section, the file named by the sounds config (`root + file + ".wav"`) is loaded into a new `SNDSound` through the
/// manager and stored in the table under the config's key; the optional second number of the config entry is set as
/// its base attenuation. Null when anything is missing or the load fails (the empty sound stays in the table).
pub(crate) unsafe fn find_sound(this: u32, name: u32) -> u32 {
    let table = this + SOUND_TABLE;
    if let Some(node) = find_c_string(table, name) {
        let sound = read_u32(node + C_STRING_NODE_VALUE);
        if sound != 0 {
            let valid: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(sound, SOUND_VTABLE_VALID) };
            if low_byte_set(unsafe { valid(sound) }) {
                return sound;
            }
        }
    }

    let manager = read_u32(module_address(SOUND_MANAGER_RVA));
    let section = read_u32(this + SOUND_SECTION);
    if manager == 0 || section == read_u32(this + SOUND_SECTION + 4) {
        return 0;
    }

    let mut root = CalleeString::new();
    let get_sound_root: unsafe extern "thiscall" fn(u32, *mut u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_SOUND_ROOT) };
    unsafe { get_sound_root(this, root.out()) };
    let sounds_config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_SOUNDS_AI_FILE) };
    let config = unsafe { sounds_config(this) };
    let text = if config == 0 { None } else { unsafe { config_string(config, section, name) } };
    let Some(text) = text else {
        return 0;
    };

    let list = unsafe { string_list(config, section as *const u8, name) };
    let entries = list.end().wrapping_sub(list.begin()) / 4;
    let attenuation = if entries >= 2 { c_atol(read_u32(list.begin() + 4) as *const i8) } else { 0 };
    let path = sound_path(&c_string_bytes(root.begin()), &c_string_bytes(text));

    let mut keys = PoolVec::four_byte_elements();
    crate::bfconfigfile::get_keys(config, keys.out_pointer() as u32, section);
    let Some(key) = find_key(&keys, &c_string_bytes(name)) else {
        return 0;
    };

    let sound = unsafe { OPERATOR_NEW.original()(SOUND_SIZE) } as u32;
    if sound == 0 {
        return 0;
    }
    save_to_memory::<u32>(sound, SND_SOUND_VTABLE);
    save_to_memory::<u32>(sound + 4, 0);
    let node = c_string_entry(table, key);
    save_to_memory::<u32>(node + C_STRING_NODE_VALUE, sound);

    let prepare: unsafe extern "thiscall" fn(u32, u32, *const u8) -> u32 = unsafe { virtual_method(sound, SOUND_VTABLE_PREPARE) };
    if !low_byte_set(unsafe { prepare(sound, manager, path.as_ptr()) }) {
        return 0;
    }
    if attenuation != 0 {
        let set_attenuation: unsafe extern "thiscall" fn(u32, i32) = unsafe { virtual_method(sound, SOUND_VTABLE_SET_BASE_ATTENUATION) };
        unsafe { set_attenuation(sound, attenuation) };
    }
    sound
}

/// The world manager's `findTypes`: `(out vector*, class string*, type string*, subtype string*)`.
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;

/// `BFEntityType::checkType` (`0x4be3ec`): the first type the world lists under the class string object at `class` with
/// the type and subtype named by the two C strings, or `0`.
pub(crate) unsafe fn check_type(class: u32, type_name: u32, subtype: u32) -> u32 {
    type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], u32, u32, u32) -> *const [u32; 3];
    let type_name = VanillaString::from_bytes(&c_string_bytes(type_name));
    let subtype = VanillaString::from_bytes(&c_string_bytes(subtype));
    let world = world_manager();
    let mut found = PoolVec::four_byte_elements();
    let find_types: FindTypes = unsafe { virtual_method(world, WORLD_VTABLE_FIND_TYPES) };
    unsafe { find_types(world, found.out_pointer(), class, type_name.as_ptr() as u32, subtype.as_ptr() as u32) };
    if found.is_empty() {
        0
    } else {
        read_u32(found.begin())
    }
}

/// `BFEntityType::convertStringToID` (`0x0059779f`): parses `name` (a C string) with `atoi`; returns the number
/// directly when it is at least `100`, otherwise lowercases the string and looks it up in the global string-to-id map
/// at `0x006435a0`, inserting `(lowercase_name, 0)` when absent and returning the stored id.
pub(crate) fn convert_string_to_id(name: u32) -> i32 {
    let parsed = c_atol(name as *const i8);
    if parsed >= 100 {
        return parsed;
    }
    let mut lower = c_string_bytes(name);
    lower.make_ascii_lowercase();
    let map = module_address(STRING_TO_ID_MAP_RVA);
    let (node, _) = rb_string_map_find_or_insert_with(map, &lower, STRING_MAP_NODE_SIZE, |node| {
        vanilla_string::construct_range(
            node + 0x10,
            lower.as_ptr() as u32,
            (lower.as_ptr() as u32).wrapping_add(lower.len() as u32),
        );
        save_to_memory(node + STRING_MAP_VALUE, 0i32);
    });
    get_from_memory(node + STRING_MAP_VALUE)
}

/// `BFEntityType::convertListToInts` (`0x00597886`): converts a `vector<const char*>` at `names` into ids in the
/// `vector<int>` at `out_ids`. Does nothing when `names` is null or empty; otherwise resizes `out_ids` to match
/// `names`'s length and fills it via [`convert_string_to_id`].
pub(crate) fn convert_list_to_ints(names: u32, out_ids: u32) {
    if names == 0 {
        return;
    }
    let begin = read_u32(names);
    let end = read_u32(names + 4);
    let byte_len = end.wrapping_sub(begin);
    if (byte_len & !3) == 0 {
        return;
    }
    let count = (byte_len as i32 >> 2) as u32;
    let zero = 0u32;
    std_vectors::word_resize(out_ids, count, &raw const zero as u32);
    let mut cursor = read_u32(names);
    let mut offset = 0u32;
    while cursor != read_u32(names + 4) {
        let id = convert_string_to_id(read_u32(cursor));
        let dst = read_u32(out_ids);
        save_to_memory(dst + offset, id);
        cursor = cursor.wrapping_add(4);
        offset = offset.wrapping_add(4);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CACHE_FIND_ANIM)]
    unsafe extern "thiscall" fn cache_find_anim_detour(this: *const u32, path: *const u32, flag: i8) -> *const i8 {
        anim_cache_find_anim(this as u32, path as u32, flag as u8) as *const i8
    }

    #[detour(CACHE_GET_KEY)]
    unsafe extern "thiscall" fn cache_get_key_detour(this: *const u32, path: *const i8) -> *const i8 {
        cache_key(this as u32, path as u32) as *const i8
    }

    #[detour(GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_anim_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_sound_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_UNIT_COUNT)]
    unsafe extern "cdecl" fn get_unit_count_detour(name: *const c_void, increment: bool) -> i32 {
        unsafe { get_unit_count(name as u32, increment) }
    }

    #[detour(CHECK_TYPE)]
    unsafe extern "cdecl" fn check_type_detour(class: u32, type_name: *const u32, subtype: *const u32) -> u32 {
        unsafe { check_type(class, type_name as u32, subtype as u32) }
    }

    #[detour(FIND_ANIM)]
    unsafe extern "thiscall" fn find_anim_detour(this: *const u32, name: *const i8) -> *const i8 {
        unsafe { find_anim(this as u32, name as u32) as *const i8 }
    }

    #[detour(FIND_SOUND)]
    unsafe extern "thiscall" fn find_sound_detour(this: *const u32, name: *const i8) -> *const i32 {
        unsafe { find_sound(this as u32, name as u32) as *const i32 }
    }

    #[detour(CONVERT_STRING_TO_ID)]
    unsafe extern "cdecl" fn convert_string_to_id_detour(name: *const u8) -> i32 {
        convert_string_to_id(name as u32)
    }

    #[detour(CONVERT_LIST_TO_INTS)]
    unsafe extern "stdcall" fn convert_list_to_ints_detour(names: *const i32, out_ids: *const i32) {
        convert_list_to_ints(names as u32, out_ids as u32);
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_anim_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_ANIM_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn get_sound_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_SOUND_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn get_unit_count(name: u32, increment: bool) -> i32 {
            unsafe { super::GET_UNIT_COUNT_DETOUR.call(name as *const std::ffi::c_void, increment) }
        }
        pub(crate) fn check_type(class: u32, type_name: u32, subtype: u32) -> u32 {
            unsafe { super::CHECK_TYPE_DETOUR.call(class, type_name as *const u32, subtype as *const u32) }
        }
        pub(crate) fn find_anim(this: u32, name: u32) -> u32 {
            unsafe { super::FIND_ANIM_DETOUR.call(this as *const u32, name as *const i8) as u32 }
        }
        pub(crate) fn find_sound(this: u32, name: u32) -> u32 {
            unsafe { super::FIND_SOUND_DETOUR.call(this as *const u32, name as *const i8) as u32 }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentitytype lookup detours: {e:?}");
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
    use std::cmp::Ordering;

    use super::*;

    #[test]
    fn anim_root_nests_subtype_inside_type() {
        assert_eq!(root_bytes(b"animals", b"elephant", Some(b"f")), b"animals/elephant/f/");
        assert_eq!(root_bytes(b"animals", b"elephant", Some(b"")), b"animals/elephant/");
        assert_eq!(root_bytes(b"animals", b"", Some(b"f")), b"animals/");
        assert_eq!(root_bytes(b"", b"", Some(b"")), b"/");
    }

    #[test]
    fn sound_root_has_no_subtype() {
        assert_eq!(root_bytes(b"animals", b"elephant", None), b"animals/elephant/");
        assert_eq!(root_bytes(b"animals", b"", None), b"animals/");
    }

    #[test]
    fn animation_path_repeats_the_file_name_as_a_directory() {
        assert_eq!(animation_path(b"animals/elephant/", b"idle"), b"animals/elephant/idle/idle.ani\0");
        assert_eq!(animation_path(b"animals/elephant/", b"idle.ani"), b"idle.ani\0");
        assert_eq!(animation_path(b"animals/elephant/", b"x.anim"), b"x.anim\0");
        assert_eq!(animation_path(b"", b""), b"/.ani\0");
    }

    #[test]
    fn sound_path_appends_the_extension_once() {
        assert_eq!(sound_path(b"animals/elephant/", b"roar"), b"animals/elephant/roar.wav\0");
        assert_eq!(sound_path(b"animals/elephant/", b"sounds/roar.wav"), b"sounds/roar.wav\0");
    }

    #[test]
    fn ranges_order_by_bytes_then_length() {
        assert_eq!(<[u8]>::cmp(b"ab", b"abc"), Ordering::Less);
        assert_eq!(<[u8]>::cmp(b"b", b"abc"), Ordering::Greater);
        assert_eq!(<[u8]>::cmp(b"abc", b"abc"), Ordering::Equal);
        assert_eq!(<[u8]>::cmp(&[0xff], &[0x01]), Ordering::Greater);
        assert_eq!(<[u8]>::cmp(b"", b"a"), Ordering::Less);
    }

    #[test]
    fn substring_search_matches_strstr() {
        assert!(contains(b"a.ani", b".ani"));
        assert!(contains(b".ani", b".ani"));
        assert!(!contains(b".an", b".ani"));
        assert!(!contains(b"", b".ani"));
    }
}
