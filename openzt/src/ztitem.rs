//! Reimplementation of `ZTItem`'s type loader, characteristic loader, and global registry lookups
//! (`orchestrator/plans/type-loaders-followup-plan.md` stage 5).
//!
//! `ZTItem` is a standalone 48-byte (`0x30`) item-definition record (not a `BFEntityType` subclass
//! and not stored in `ZTWorldMgr`'s entity-type array; it has no vtable). Definitions live in the
//! static global `std::map<std::string, ZTItem*>` at `DAT_006390c8` (`ITEM_MAP_RVA = 0x0023_90c8`),
//! populated at boot by `ZTWorldMgr::loadTypes` calling `ZTItem::loadTypeMembers` (`0x00464b90`).
//!
//! Ported detours (5):
//! - `ZTItem::ZTItem` (`0x004651cf`)
//! - `ZTItem::loadCharacteristics` (`0x00464f00`)
//! - `ZTItem::loadTypeMembers` (`0x00464b90`)
//! - `ZTItem::getItem` (`0x004a84f3`)
//! - `ZTItem::getItemByID` (`0x00449f50`)
//!
//! Differences from vanilla:
//! - `loadCharacteristics` assigns `icon` (`+0x24`) through the out-of-line `std::string::assign`
//!   ([`crate::vanilla_string::assign_range`]), so the string contents match vanilla identically while capacity
//!   growth may differ from vanilla's inlined append/grow path.
//! - `getItem` / `getItemByID` return `0` / null safely if the global map head is null (or if
//!   `getItem`'s string pointer is null).

use std::ffi::c_void;

use field_accessor_as_string::FieldAccessorAsString;
use field_accessor_as_string_trait::{FieldValue, FromFieldValue};
use openzt_detour::generated::{
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztitem::{CONSTRUCTOR as ZTITEM_CTOR, GET_ITEM, GET_ITEM_BY_ID, LOAD_CHARACTERISTICS, LOAD_TYPE_MEMBERS},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfunittype::ScratchConfig;
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::resource_manager::vanilla_lookup;
use crate::util::{get_from_memory, ref_from_memory, save_to_memory, LiveMemory};
use crate::std_trees::TREE20_NODE_SIZE;
use crate::vanilla_rbtree::{
    rb_increment, rb_tree_destroy,
    rb_string_map_find, rb_string_map_find_or_insert, walk_nodes, STRING_MAP_VALUE,
};
use crate::vanilla_pool;
use crate::vanilla_string::{self, c_string_bytes, object_bytes, VanillaString};
use crate::write_live;

/// `DAT_006390c8`: global `std::map<std::string, ZTItem*>` (`{head*, size}`).
const ITEM_MAP_RVA: u32 = 0x0023_90c8;
/// The key string of a node of that map.
const STRING_MAP_KEY: u32 = 0x10;
/// Size of `ZTItem` passed to vanilla's `operator_new`.
const ZTITEM_SIZE: u32 = 0x30;

const SECTION_ITEMS: &[u8] = b"items\0";
const EXT_CFG: &[u8] = b".cfg\0";
const SECTION_CHARACTERISTICS: &[u8] = b"characteristics\0";
const KEY_NAME_ID: &[u8] = b"nameID\0";
const KEY_ADULT_HAPPY_DELTA: &[u8] = b"adulthappydelta\0";
const KEY_CHILD_HAPPY_DELTA: &[u8] = b"childhappydelta\0";
const KEY_HUNGER_DELTA: &[u8] = b"hungerdelta\0";
const KEY_THIRST_DELTA: &[u8] = b"thirstdelta\0";
const KEY_BATHROOM_DELTA: &[u8] = b"bathroomdelta\0";
const KEY_ENERGY_DELTA: &[u8] = b"energydelta\0";
const KEY_CONSUME_NOW: &[u8] = b"consumenow\0";
const KEY_TRASH_WHEN_CONSUMED: &[u8] = b"trashwhenconsumed\0";
const KEY_REMOVE_WHEN_CONSUMED: &[u8] = b"removewhenconsumed\0";
const KEY_CONSUMED_THOUGHT_ID: &[u8] = b"consumedThoughtID\0";
const KEY_ICON: &[u8] = b"icon\0";

/// Vanilla `ZTItem` record (`0x30` bytes, no vtable).
///
/// Unwritten fields (hazard 2): `ZTItem::ZTItem` (`0x004651cf`) only initializes `icon` (`+0x24`)
/// before calling `loadCharacteristics`; missing integer keys in `[characteristics]` leave the
/// corresponding `i32` fields untouched, and `_pad_1f` (`+0x1f`) is never written.
#[derive(FieldAccessorAsString)]
#[repr(C)]
pub struct ZTItem {
    /// `+0x00`: `characteristics/nameID` (also used as lookup key by `ZTItem::getItemByID`).
    #[read_only]
    pub name_id: i32,
    /// `+0x04`: `characteristics/adulthappydelta`.
    pub adult_happy_delta: i32,
    /// `+0x08`: `characteristics/childhappydelta`.
    pub child_happy_delta: i32,
    /// `+0x0c`: `characteristics/hungerdelta`.
    pub hunger_delta: i32,
    /// `+0x10`: `characteristics/thirstdelta`.
    pub thirst_delta: i32,
    /// `+0x14`: `characteristics/bathroomdelta`.
    pub bathroom_delta: i32,
    /// `+0x18`: `characteristics/energydelta`.
    pub energy_delta: i32,
    /// `+0x1c`: `characteristics/consumenow == 1`.
    #[field_value(flag_value)]
    #[field_set(set_flag)]
    pub consume_now: u8,
    /// `+0x1d`: `characteristics/trashwhenconsumed == 1`.
    #[field_value(flag_value)]
    #[field_set(set_flag)]
    pub trash_when_consumed: u8,
    /// `+0x1e`: `characteristics/removewhenconsumed == 1`.
    #[field_value(flag_value)]
    #[field_set(set_flag)]
    pub remove_when_consumed: u8,
    /// `+0x1f`: unwritten padding byte.
    #[skip_field]
    pub _pad_1f: u8,
    /// `+0x20`: `characteristics/consumedThoughtID`.
    pub consumed_thought_id: i32,
    /// `+0x24..+0x30`: `characteristics/icon` (`std::string` `{begin, end, cap_end}`).
    #[field_value(string_value)]
    pub icon: [u32; 3],
    #[skip_field]
    pub _live: LiveMemory,
}

fn flag_value(flag: &u8) -> FieldValue {
    FieldValue::Bool(*flag != 0)
}

fn set_flag(flag: *mut u8, value: &FieldValue) -> Result<(), String> {
    let value = bool::from_field_value(value)?;
    save_to_memory(flag as u32, u8::from(value));
    Ok(())
}

fn string_value(string: &[u32; 3]) -> FieldValue {
    FieldValue::Text(object_bytes(string.as_ptr() as u32))
}

/// Every item record with the key it is defined under.
pub(crate) fn all_items() -> Vec<(Vec<u8>, u32)> {
    let head = get_from_memory::<u32>(item_map_addr());
    if head == 0 {
        return Vec::new();
    }
    walk_nodes(head)
        .map(|node| (object_bytes(node + STRING_MAP_KEY), get_from_memory::<u32>(node + STRING_MAP_VALUE)))
        .filter(|&(_, item)| item != 0)
        .collect()
}

const _: () = assert!(std::mem::size_of::<ZTItem>() == ZTITEM_SIZE as usize);
const _: () = assert!(std::mem::offset_of!(ZTItem, consumed_thought_id) == 0x20);
const _: () = assert!(std::mem::offset_of!(ZTItem, icon) == 0x24);

fn item_map_addr() -> u32 {
    get_module_base("zoo.exe") as u32 + ITEM_MAP_RVA
}

/// Vanilla `BFResource::find` result set (`std::set<const char*>`), destroyed via
/// `msvc_std::tree20::destroy` (`0x4f21c8`) on drop.
struct ResourceSet {
    words: Box<[u32; 3]>,
}

impl ResourceSet {
    unsafe fn find_items_cfg() -> Self {
        let set = Self { words: Box::new([0; 3]) };
        vanilla_lookup::find(set.words.as_ptr() as u32, Some(SECTION_ITEMS.as_ptr() as u32), EXT_CFG.as_ptr() as u32);
        set
    }

    fn path_ptrs(&self) -> Vec<u32> {
        let head = self.words[0];
        if head == 0 {
            return Vec::new();
        }
        walk_nodes(head).map(|node| get_from_memory::<u32>(node + 0x10)).collect()
    }
}

impl Drop for ResourceSet {
    fn drop(&mut self) {
        rb_tree_destroy(self.words.as_mut_ptr() as u32, TREE20_NODE_SIZE);
    }
}

unsafe fn config_get_int(cfg: u32, key: &[u8]) -> Option<i32> {
    let mut value: i32 = 0;
    let found = crate::bfconfigfile::get_int(cfg, SECTION_CHARACTERISTICS.as_ptr() as u32, key.as_ptr() as u32, &raw mut value as u32);
    found.then_some(value)
}

unsafe fn config_get_string(cfg: u32, section: *const u8, key: *const u8, buf: &mut [u8; 512]) -> (bool, u32) {
    buf[0] = 0;
    let mut out_ptr: u32 = buf.as_mut_ptr() as u32;
    let found = crate::bfconfigfile::get_string(cfg, section as u32, key as u32, &raw mut out_ptr as u32);
    (found, out_ptr)
}

unsafe fn config_keys(cfg: &ScratchConfig, section: *const u8) -> Vec<u32> {
    let mut keys = PoolVec::four_byte_elements();
    crate::bfconfigfile::get_keys(cfg.address(), keys.out_pointer() as u32, section as u32);
    let begin = keys.begin();
    let end = keys.end();
    if begin == 0 || end <= begin {
        return Vec::new();
    }
    (begin..end).step_by(4).map(get_from_memory::<u32>).collect()
}

/// Port of `ZTItem::loadCharacteristics` (`0x00464f00`).
///
/// Unconditionally queries all 12 keys under `[characteristics]`. Present integer keys update their
/// corresponding `ZTItem` field while absent integer keys leave the existing memory untouched.
/// The three boolean flags (`+0x1c..+0x1e`) are always written as `value == 1` (defaulting to `0`
/// when absent), and `icon` (`+0x24`) is always assigned from the returned string (empty when
/// absent). Returns `true` iff all 12 keys were present.
pub fn load_characteristics(this_ptr: *const c_void, cfg_ptr: *const c_void) -> bool {
    if this_ptr.is_null() || cfg_ptr.is_null() {
        return false;
    }
    let this = this_ptr as u32;
    let cfg = cfg_ptr as u32;
    let item = unsafe { ref_from_memory::<ZTItem>(this_ptr as *const u32) };

    let mut all_ok = true;

    let read_i32 = |key: &[u8]| unsafe { config_get_int(cfg, key) };

    if let Some(v) = read_i32(KEY_NAME_ID) {
        write_live!(item, name_id, v);
    } else {
        all_ok = false;
    }
    if let Some(v) = read_i32(KEY_ADULT_HAPPY_DELTA) {
        write_live!(item, adult_happy_delta, v);
    } else {
        all_ok = false;
    }
    if let Some(v) = read_i32(KEY_CHILD_HAPPY_DELTA) {
        write_live!(item, child_happy_delta, v);
    } else {
        all_ok = false;
    }
    if let Some(v) = read_i32(KEY_HUNGER_DELTA) {
        write_live!(item, hunger_delta, v);
    } else {
        all_ok = false;
    }
    if let Some(v) = read_i32(KEY_THIRST_DELTA) {
        write_live!(item, thirst_delta, v);
    } else {
        all_ok = false;
    }
    if let Some(v) = read_i32(KEY_BATHROOM_DELTA) {
        write_live!(item, bathroom_delta, v);
    } else {
        all_ok = false;
    }
    if let Some(v) = read_i32(KEY_ENERGY_DELTA) {
        write_live!(item, energy_delta, v);
    } else {
        all_ok = false;
    }

    let consume_now = match read_i32(KEY_CONSUME_NOW) {
        Some(v) => v,
        None => {
            all_ok = false;
            0
        }
    };
    let trash_when_consumed = match read_i32(KEY_TRASH_WHEN_CONSUMED) {
        Some(v) => v,
        None => {
            all_ok = false;
            0
        }
    };
    let remove_when_consumed = match read_i32(KEY_REMOVE_WHEN_CONSUMED) {
        Some(v) => v,
        None => {
            all_ok = false;
            0
        }
    };

    if let Some(v) = read_i32(KEY_CONSUMED_THOUGHT_ID) {
        write_live!(item, consumed_thought_id, v);
    } else {
        all_ok = false;
    }

    let mut buf = [0u8; 512];
    let (icon_ok, icon_ptr) = unsafe {
        config_get_string(cfg, SECTION_CHARACTERISTICS.as_ptr(), KEY_ICON.as_ptr(), &mut buf)
    };
    if !icon_ok {
        all_ok = false;
    }

    let icon_len = c_string_bytes(icon_ptr).len() as u32;
    let icon_field = this + std::mem::offset_of!(ZTItem, icon) as u32;
    vanilla_string::assign_range(icon_field, icon_ptr, icon_ptr + icon_len);

    write_live!(item, consume_now, u8::from(consume_now == 1));
    write_live!(item, trash_when_consumed, u8::from(trash_when_consumed == 1));
    write_live!(item, remove_when_consumed, u8::from(remove_when_consumed == 1));

    all_ok
}

/// Looks up an item in the global `DAT_006390c8` map by raw key bytes.
fn get_item_by_bytes(key: &[u8]) -> u32 {
    let map = item_map_addr();
    if get_from_memory::<u32>(map) == 0 {
        return 0;
    }
    match rb_string_map_find(map, key) {
        Some(node) => get_from_memory::<u32>(node + STRING_MAP_VALUE),
        None => 0,
    }
}

/// Port of `ZTItem::getItem` (`0x004a84f3`).
///
/// `name_ptr` points to a vanilla `std::string` (`{begin, end, cap_end}`).
pub fn get_item(name_ptr: *const u8) -> u32 {
    if name_ptr.is_null() {
        return 0;
    }
    let key = object_bytes(name_ptr as u32);
    get_item_by_bytes(&key)
}

/// Port of `ZTItem::getItemByID` (`0x00449f50`).
///
/// Walks the global `DAT_006390c8` RB-tree in order and returns the first non-null `ZTItem*` whose
/// `name_id` (`+0x00`) equals `id`, or null if none matches.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn loaded_item_ids() -> Vec<u32> {
    let head = get_from_memory::<u32>(item_map_addr());
    if head == 0 {
        return Vec::new();
    }
    walk_nodes(head).map(|node| get_from_memory::<u32>(node + STRING_MAP_VALUE)).filter(|&item| item != 0).map(get_from_memory::<u32>).collect()
}

pub fn get_item_by_id(id: i32) -> *const i32 {
    let head = get_from_memory::<u32>(item_map_addr());
    if head == 0 {
        return std::ptr::null();
    }
    for node in walk_nodes(head) {
        let item_ptr = get_from_memory::<u32>(node + STRING_MAP_VALUE);
        if item_ptr != 0 && get_from_memory::<i32>(item_ptr) == id {
            return item_ptr as *const i32;
        }
    }
    std::ptr::null()
}

/// The key the item with `id` is defined under.
pub(crate) fn item_name(id: u32) -> Option<Vec<u8>> {
    let head = get_from_memory::<u32>(item_map_addr());
    if head == 0 {
        return None;
    }
    walk_nodes(head)
        .find(|&node| {
            let item = get_from_memory::<u32>(node + STRING_MAP_VALUE);
            item != 0 && get_from_memory::<u32>(item) == id
        })
        .map(|node| object_bytes(node + STRING_MAP_KEY))
}

/// Port of `ZTItem::ZTItem` (`0x004651cf`) over the `0x30`-byte record at `this`: gives `icon` an empty 8-byte
/// buffer, then loads the characteristics from the config file named by the C string at `path`, if it opens.
/// Returns `this`.
pub(crate) fn construct(this: u32, path: u32) -> u32 {
    let icon = this + std::mem::offset_of!(ZTItem, icon) as u32;
    vanilla_string::construct_reserved(icon, 8);
    save_to_memory(get_from_memory::<u32>(icon + 4), 0u8);

    let cfg = unsafe { ScratchConfig::new_empty() };
    unsafe { cfg.release() };
    if crate::bfconfigfile::attempt(cfg.address(), path) {
        load_characteristics(this as *const c_void, cfg.address() as *const c_void);
    }
    unsafe {
        cfg.release();
        cfg.tear_down();
    }
    this
}

/// Port of `ZTItem::loadTypeMembers` (`0x00464b90`).
///
/// Scans `BFResource::find("items", ".cfg")`, parses each manifest's `[items]` section, and for
/// each `key = path` either reloads characteristics on the existing `ZTItem` (opening `path` in a
/// `ScratchConfig` and calling `loadCharacteristics` unconditionally, matching vanilla) or
/// allocates and constructs a new `ZTItem` (`operator_new(0x30)` + `ZTItem::ZTItem`) and inserts
/// `(key, item)` into `DAT_006390c8`. Returns `true` if at least one manifest `.cfg` succeeded
/// `BFConfigFile::attempt`.
pub fn load_type_members() -> bool {
    let mut ok = false;
    let mut value_buf = [0u8; 512];
    let files = unsafe { ResourceSet::find_items_cfg() };

    for path_ptr in files.path_ptrs() {
        let mut path_nul = c_string_bytes(path_ptr);
        path_nul.push(0);
        let cfg = unsafe { ScratchConfig::new_empty() };
        unsafe { cfg.release() };
        if unsafe { cfg.attempt(&path_nul) } {
            let keys = unsafe { config_keys(&cfg, SECTION_ITEMS.as_ptr()) };
            for key_ptr in keys {
                let (_, value_ptr) = unsafe {
                    config_get_string(cfg.address(), SECTION_ITEMS.as_ptr(), key_ptr as *const u8, &mut value_buf)
                };
                let key_bytes = c_string_bytes(key_ptr);
                let existing = get_item_by_bytes(&key_bytes);

                let (item, created) = if existing == 0 {
                    let raw = unsafe { OPERATOR_NEW.hooked()(ZTITEM_SIZE) as u32 };
                    if raw == 0 {
                        (0u32, true)
                    } else {
                        (construct(raw, value_ptr), true)
                    }
                } else {
                    let mut val_nul = c_string_bytes(value_ptr);
                    val_nul.push(0);
                    let item_cfg = unsafe { ScratchConfig::new_empty() };
                    unsafe {
                        item_cfg.release();
                        let _ = item_cfg.attempt(&val_nul);
                    }
                    load_characteristics(existing as *const c_void, item_cfg.address() as *const c_void);
                    unsafe {
                        item_cfg.release();
                        item_cfg.tear_down();
                    }
                    (existing, false)
                };

                if item != 0 && created {
                    let map = item_map_addr();
                    let (node, _) = rb_string_map_find_or_insert(map, &key_bytes, &|bytes| {
                        VanillaString::from_bytes(bytes).release()
                    });
                    save_to_memory::<u32>(node + STRING_MAP_VALUE, item);
                }
            }
            ok = true;
        }
        unsafe {
            cfg.release();
            cfg.tear_down();
        }
    }

    ok
}

/// Size of a `std::map<std::string, ZTItem*>` node.
pub(crate) const ITEM_NODE_SIZE: u32 = 0x20;

/// Frees a subtree of the item map's nodes and their key strings: each right subtree first, then down the left spine.
fn erase_item_nodes(mut node: u32) {
    while node != 0 {
        erase_item_nodes(get_from_memory(node + 0xc));
        let left: u32 = get_from_memory(node + 0x8);
        vanilla_string::free_buffer(node + 0x10);
        vanilla_pool::free(node, ITEM_NODE_SIZE);
        node = left;
    }
}

/// `ZTItem::unloadTypeMembers` (`0x0057d336`, no `generated.rs` entry): deletes every registered item and empties the
/// item map, keeping its head.
pub(crate) fn unload_type_members() {
    let map = item_map_addr();
    let mut node: u32 = get_from_memory(get_from_memory::<u32>(map) + 0x8);
    while node != get_from_memory::<u32>(map) {
        let item: u32 = get_from_memory(node + STRING_MAP_VALUE);
        if item != 0 {
            vanilla_string::free_buffer(item + std::mem::offset_of!(ZTItem, icon) as u32);
            unsafe { OPERATOR_DELETE.original()(item) };
        }
        node = rb_increment(node);
    }
    if get_from_memory::<u32>(map + 4) == 0 {
        return;
    }
    let head: u32 = get_from_memory(map);
    erase_item_nodes(get_from_memory(head + 0x4));
    save_to_memory(head + 0x8, head);
    save_to_memory(head + 0x4, 0u32);
    save_to_memory(head + 0xc, head);
    save_to_memory(map + 4, 0u32);
}

#[detour_mod]
mod ztitem_detours {
    use super::*;

    #[detour(ZTITEM_CTOR)]
    unsafe extern "thiscall" fn detour_constructor(this: *const c_void, path: *const u8) -> *const c_void {
        construct(this as u32, path as u32) as *const c_void
    }

    #[detour(LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn detour_load_characteristics(this: *const c_void, cfg: *const c_void) -> bool {
        load_characteristics(this, cfg)
    }

    #[detour(LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn detour_load_type_members() -> bool {
        load_type_members()
    }

    #[detour(GET_ITEM)]
    unsafe extern "cdecl" fn detour_get_item(name: *const u8) -> u32 {
        get_item(name)
    }

    #[detour(GET_ITEM_BY_ID)]
    unsafe extern "cdecl" fn detour_get_item_by_id(id: i32) -> *const i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(ptr) = crate::ztitem::live_support::intercept::get_item_by_id(id) {
            return ptr as *const i32;
        }
        get_item_by_id(id)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![
            ("ZTItem::ZTItem", ZTITEM_CTOR_DETOUR.is_enabled()),
            ("ZTItem::loadCharacteristics", LOAD_CHARACTERISTICS_DETOUR.is_enabled()),
            ("ZTItem::loadTypeMembers", LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
            ("ZTItem::getItem", GET_ITEM_DETOUR.is_enabled()),
            ("ZTItem::getItemByID", GET_ITEM_BY_ID_DETOUR.is_enabled()),
        ]
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) unsafe fn load_characteristics(this: *const c_void, cfg: *const c_void) -> bool {
            unsafe { LOAD_CHARACTERISTICS_DETOUR.call(this, cfg) }
        }

        /// Runs `body` with `.vanilla()` reaching vanilla's own constructor.
        pub(crate) fn with_vanilla_constructor<R>(body: impl FnOnce() -> R) -> R {
            unsafe { ZTITEM_CTOR_DETOUR.disable().expect("disable ZTItem constructor detour") };
            let result = body();
            unsafe { ZTITEM_CTOR_DETOUR.enable().expect("enable ZTItem constructor detour") };
            result
        }

        pub(crate) unsafe fn load_type_members() -> bool {
            with_vanilla_constructor(|| unsafe { LOAD_TYPE_MEMBERS_DETOUR.call() })
        }

        pub(crate) unsafe fn get_item(name: *const u8) -> u32 {
            unsafe { GET_ITEM_DETOUR.call(name) }
        }

        pub(crate) unsafe fn get_item_by_id(id: i32) -> *const i32 {
            unsafe { GET_ITEM_BY_ID_DETOUR.call(id) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { ztitem_detours::init_detours() } {
        error!("Failed to initialize ztitem detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) use super::ztitem_detours::{detour_status, test_real};

    pub(crate) mod intercept {
        use std::sync::Mutex;

        /// `(item_id) -> Some(item_ptr)`.
        pub(crate) static GET_ITEM_BY_ID: Mutex<Option<fn(i32) -> Option<u32>>> = Mutex::new(None);

        pub(in crate::ztitem) fn get_item_by_id(id: i32) -> Option<u32> {
            let hook = *GET_ITEM_BY_ID.lock().unwrap();
            hook.and_then(|hook| hook(id))
        }
    }
}
