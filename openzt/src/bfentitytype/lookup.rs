//! `BFEntityType`'s lookups: `getAnimRoot`, `getSoundRoot`, `getUnitCount`, `findAnim` and `findSound`.
//!
//! The type is read and written in place at its vanilla offsets (style 1). The two lookup tables (`anim_table` at
//! `+0xd0`, `sound_table` at `+0xe8`) are vanilla `map<const char*, ...>` trees ordered by an unsigned byte-wise
//! `strcmp`; their nodes (0x18 bytes) are allocated from vanilla's freelist, so a lookup walks them in Rust but every
//! insertion goes through vanilla's own insert helper (`0x40c985`), and the `map<string, uint>` behind `getUnitCount`
//! (`0x63e260`) is kept in vanilla the same way (`0x4527c8`). Key pointers are the config's interned strings and are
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

use std::cmp::Ordering;
use std::ffi::c_void;

use openzt_detour::generated::{
    bfanimcache::FIND_ANIM as CACHE_FIND_ANIM,
    bfconfigfile::{GET_KEYS, GET_STRING as CONFIG_GET_STRING},
    bfentitytype::{FIND_ANIM, FIND_SOUND, GET_ANIM_ROOT, GET_SOUND_ROOT, GET_UNIT_COUNT},
    msvc_std_basic_string::BASIC_STRING_0,
    standalone::{ATOI, OPERATOR_NEW},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::base::BFEntityType;
use super::config::{animations_ai_file, call_get_class, module_address, string_list};
use crate::pool_vec::PoolVec;
use crate::util::{function_at, get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};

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
/// `DAT_0063e260`: the `map<string, uint>` of unit counts per name (the header is the global itself).
const UNIT_COUNTS_RVA: u32 = 0x0023_e260;

/// `BFAnimCache::getKey` (`0x40c904`): the interned copy of a path, or null. `thiscall(cache, path)`, `RET 4`.
const ANIM_CACHE_GET_KEY_ADDRESS: u32 = 0x0040_c904;
/// Vanilla's `insert(hint, pair)` for a `map<const char*, T>` (`0x40c985`): `thiscall(map, out iterator, hint node,
/// &pair)`, `RET 0xc`.
const C_STRING_MAP_INSERT_ADDRESS: u32 = 0x0040_c985;
/// The same for the `map<string, uint>` (`0x4527c8`).
const STRING_MAP_INSERT_ADDRESS: u32 = 0x0045_27c8;

/// `SNDSound`'s vtable (`.rdata`, a raw address).
const SND_SOUND_VTABLE: u32 = 0x0063_0bc0;
const SOUND_VTABLE_PREPARE: u32 = 0x0c;
const SOUND_VTABLE_VALID: u32 = 0x14;
const SOUND_VTABLE_SET_BASE_ATTENUATION: u32 = 0x48;
const SOUND_SIZE: u32 = 8;

const NODE_PARENT: u32 = 4;
const NODE_LEFT: u32 = 8;
const NODE_RIGHT: u32 = 0xc;
const NODE_KEY: u32 = 0x10;
/// The value of a `map<const char*, T>` node.
const C_STRING_NODE_VALUE: u32 = 0x14;
/// The count of a `map<string, uint>` node (its key is the 12-byte string at `+0x10`).
const STRING_NODE_COUNT: u32 = 0x1c;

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

/// The unsigned byte-wise `strcmp` ordering of the NUL-terminated strings at `a` and `b`.
fn compare_c_strings(a: u32, b: u32) -> Ordering {
    let mut offset = 0;
    loop {
        let (left, right) = (read_u8(a + offset), read_u8(b + offset));
        if left != right {
            return left.cmp(&right);
        }
        if left == 0 {
            return Ordering::Equal;
        }
        offset += 1;
    }
}

/// The first node of the `map<const char*, T>` at `table` whose key is not before the C string `key`, or the head
/// node when there is none (`0x409922`).
fn lower_bound_c_string(table: u32, key: u32) -> u32 {
    let head = read_u32(table);
    let mut candidate = head;
    let mut node = read_u32(head + NODE_PARENT);
    while node != 0 {
        if compare_c_strings(read_u32(node + NODE_KEY), key) == Ordering::Less {
            node = read_u32(node + NODE_RIGHT);
        } else {
            candidate = node;
            node = read_u32(node + NODE_LEFT);
        }
    }
    candidate
}

/// The node of the `map<const char*, T>` at `table` holding exactly the C string `key` (`searchConfigMethod`).
fn find_c_string(table: u32, key: u32) -> Option<u32> {
    let node = lower_bound_c_string(table, key);
    (node != read_u32(table) && compare_c_strings(key, read_u32(node + NODE_KEY)) != Ordering::Less).then_some(node)
}

/// `map::operator[]` over a `map<const char*, T>`: the node for `key`, inserting `{key, 0}` through vanilla's insert
/// when there is none.
unsafe fn c_string_entry(table: u32, key: u32) -> u32 {
    if let Some(node) = find_c_string(table, key) {
        return node;
    }
    let hint = lower_bound_c_string(table, key);
    let insert: unsafe extern "thiscall" fn(u32, *mut u32, u32, *const [u32; 2]) = unsafe { function_at(C_STRING_MAP_INSERT_ADDRESS) };
    let pair = [key, 0u32];
    let mut inserted = 0u32;
    unsafe { insert(table, &mut inserted, hint, &pair) };
    inserted
}

fn string_range_bytes(begin: u32, end: u32) -> Vec<u8> {
    if begin == 0 || end <= begin {
        return Vec::new();
    }
    (begin..end).map(read_u8).collect()
}

/// The first node of the `map<string, uint>` at `table` whose key is not before `name`, or the head node (`0x407216`).
fn lower_bound_string(table: u32, name: &[u8]) -> u32 {
    let head = read_u32(table);
    let mut candidate = head;
    let mut node = read_u32(head + NODE_PARENT);
    while node != 0 {
        let key = string_range_bytes(read_u32(node + NODE_KEY), read_u32(node + NODE_KEY + 4));
        if key.as_slice().cmp(name) == Ordering::Less {
            node = read_u32(node + NODE_RIGHT);
        } else {
            candidate = node;
            node = read_u32(node + NODE_LEFT);
        }
    }
    candidate
}

/// `map::operator[]` over the `map<string, uint>` at `table`: the node for the string object at `name`, inserting
/// `{name, 0}` (with a vanilla copy of the string) through vanilla's insert when there is none.
unsafe fn string_entry(table: u32, name: u32) -> u32 {
    let name_bytes = object_bytes(name);
    let hint = lower_bound_string(table, &name_bytes);
    if hint != read_u32(table) {
        let key = string_range_bytes(read_u32(hint + NODE_KEY), read_u32(hint + NODE_KEY + 4));
        if name_bytes.cmp(&key) != Ordering::Less {
            return hint;
        }
    }
    let copy = VanillaString::from_bytes(&name_bytes);
    let [begin, end, capacity_end] = copy.words();
    let pair = [begin, end, capacity_end, 0u32];
    let insert: unsafe extern "thiscall" fn(u32, *mut u32, u32, *const [u32; 4]) = unsafe { function_at(STRING_MAP_INSERT_ADDRESS) };
    let mut inserted = 0u32;
    unsafe { insert(table, &mut inserted, hint, &pair) };
    inserted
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
/// `increment` is set. The shared `map<string, uint>` is vanilla's; a name with no entry gets one.
pub(crate) unsafe fn get_unit_count(name: u32, increment: bool) -> i32 {
    let node = unsafe { string_entry(module_address(UNIT_COUNTS_RVA), name) };
    let count = read_u32(node + STRING_NODE_COUNT);
    if !increment {
        return count as i32;
    }
    let next = count.wrapping_add(1);
    save_to_memory::<u32>(node + STRING_NODE_COUNT, next);
    next as i32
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
            unsafe { BASIC_STRING_0.original()(self.0.as_ptr() as *const c_void) };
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

unsafe fn cache_find_anim(path: u32) -> u32 {
    unsafe { CACHE_FIND_ANIM.hooked()(animation_cache() as *const u32, path as *const u32, 0) as u32 }
}

unsafe fn config_string(config: u32, section: u32, name: u32) -> Option<u32> {
    let mut text = 0u32;
    let found = unsafe { CONFIG_GET_STRING.original()(config as *const u32, section as *const u32, name as *const u32, &mut text as *mut u32 as *const u32) };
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
        return unsafe { cache_find_anim(read_u32(node + C_STRING_NODE_VALUE)) };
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
    unsafe { GET_KEYS.original()(config as *const u32, keys.out_pointer() as *const u32, section as *const u8) };
    let Some(key) = find_key(&keys, &c_string_bytes(name)) else {
        return 0;
    };

    let anim = unsafe { cache_find_anim(path.as_ptr() as u32) };
    let get_key: unsafe extern "thiscall" fn(u32, *const u8) -> u32 = unsafe { function_at(ANIM_CACHE_GET_KEY_ADDRESS) };
    let interned = unsafe { get_key(animation_cache(), path.as_ptr()) };
    if interned != 0 {
        let node = unsafe { c_string_entry(table, key) };
        save_to_memory::<u32>(node + C_STRING_NODE_VALUE, interned);
    }
    anim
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
    let attenuation = if entries >= 2 { unsafe { ATOI.original()(read_u32(list.begin() + 4) as *const i8) } } else { 0 };
    let path = sound_path(&c_string_bytes(root.begin()), &c_string_bytes(text));

    let mut keys = PoolVec::four_byte_elements();
    unsafe { GET_KEYS.original()(config as *const u32, keys.out_pointer() as *const u32, section as *const u8) };
    let Some(key) = find_key(&keys, &c_string_bytes(name)) else {
        return 0;
    };

    let sound = unsafe { OPERATOR_NEW.original()(SOUND_SIZE) } as u32;
    if sound == 0 {
        return 0;
    }
    save_to_memory::<u32>(sound, SND_SOUND_VTABLE);
    save_to_memory::<u32>(sound + 4, 0);
    let node = unsafe { c_string_entry(table, key) };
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

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_anim_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_sound_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_UNIT_COUNT)]
    unsafe extern "cdecl" fn get_unit_count_detour(name: *const u8, increment: *const i8) -> i32 {
        unsafe { get_unit_count(name as u32, increment as usize & 0xff != 0) }
    }

    #[detour(FIND_ANIM)]
    unsafe extern "thiscall" fn find_anim_detour(this: *const u32, name: *const i8) -> *const i8 {
        unsafe { find_anim(this as u32, name as u32) as *const i8 }
    }

    #[detour(FIND_SOUND)]
    unsafe extern "thiscall" fn find_sound_detour(this: *const u32, name: *const i8) -> *const i32 {
        unsafe { find_sound(this as u32, name as u32) as *const i32 }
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
            unsafe { super::GET_UNIT_COUNT_DETOUR.call(name as *const u8, increment as usize as *const i8) }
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
