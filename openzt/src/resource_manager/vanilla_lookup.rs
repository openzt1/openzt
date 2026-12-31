//! Vanilla's `BFResourceMgr` lookups: the chain behind `BFResource::attempt` and `prepare`, which resolves a name
//! through the manager's entry map and its resource directories, and the `BFResource::find` listings.
//!
//! The entry map at `BFResourceMgr+0xc` is a `multimap<u32, BFResourcePtr>` keyed by the CRC-32 of the lower-cased
//! name, with `0x28`-byte nodes from `PoolAlloc`. The directories fill the entries, and list their files, through
//! their vtables.

use std::cmp::Ordering;

use openzt_detour::generated::bfresourcemgr::CONSTRUCTOR;

use crate::{
    globals::get_module_base,
    resource_manager::lazyresourcemap::deref_resource_ptr,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_rbtree::{compare_c_strings, rb_find, rb_increment, rb_multimap_insert_words, rb_set_insert_by, rb_tree_destroy, rb_tree_new, set_members, SET_NODE_SIZE},
    vanilla_string::c_string_bytes,
    zthelicopter::ATEXIT,
};

const RESOURCE_MGR_RVA: u32 = 0x0023_80c0;
const RESOURCE_MGR_INIT_FLAGS_RVA: u32 = 0x0023_80d8;
const RESOURCE_MGR_DESTRUCTOR_RVA: u32 = 0x0017_e827;
const NAME_BUFFER_RVA: u32 = 0x0023_8a98;
const NAME_HASH_RVA: u32 = 0x0023_8a94;
/// Indexed by the name byte read as signed, so the 128 bytes before it are read for non-ASCII names.
const LOWER_TABLE_RVA: u32 = 0x0023_47e4;
const CRC_TABLE_RVA: u32 = 0x0023_4864;
const MAX_NAME: usize = 0x104;

const ENTRY_MAP: u32 = 0xc;
const NODE_KEY: u32 = 0x10;
const NODE_ENTRY: u32 = 0x14;

/// Offsets within a `BFResourcePtr` entry.
mod entry {
    pub const ZIP_NAME: u32 = 0x4;
    pub const NAME: u32 = 0x8;
    pub const DATA: u32 = 0xc;
}

/// Byte offsets of a resource directory's virtual methods.
mod dir_slot {
    pub const FIND_PREFIX_SUFFIX: u32 = 0xc;
    pub const FIND_SUFFIX: u32 = 0x10;
    pub const LOAD: u32 = 0x14;
    pub const PREPARE: u32 = 0x18;
}

fn address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// The game's `BFResourceMgr`, constructed on first use as vanilla's accessor (`0x00402e76`) does.
pub(crate) fn instance() -> u32 {
    let flags_address = address(RESOURCE_MGR_INIT_FLAGS_RVA);
    let flags: u8 = get_from_memory(flags_address);
    let manager = address(RESOURCE_MGR_RVA);
    if flags & 1 == 0 {
        save_to_memory(flags_address, flags | 1);
        unsafe { CONSTRUCTOR.hooked()(manager as *const u32) };
        unsafe { ATEXIT.original()(address(RESOURCE_MGR_DESTRUCTOR_RVA) as i32) };
    }
    manager
}

fn crc32(data: u32, length: u32) -> u32 {
    let table = address(CRC_TABLE_RVA);
    !(0..length).fold(!0u32, |crc, offset| {
        let byte = u32::from(get_from_memory::<u8>(data + offset));
        get_from_memory::<u32>(table + ((crc ^ byte) & 0xff) * 4) ^ (crc >> 8)
    })
}

/// Lower-cases the C string `name` into the manager's name buffer and hashes it (`0x00403993`). Refuses a null,
/// empty or over-long name.
pub(crate) fn make_name(name: u32) -> bool {
    if name == 0 {
        return false;
    }
    let bytes = c_string_bytes(name);
    if bytes.is_empty() || bytes.len() >= MAX_NAME {
        return false;
    }
    let buffer = address(NAME_BUFFER_RVA);
    let table = address(LOWER_TABLE_RVA);
    for (offset, &byte) in (0u32..).zip(&bytes) {
        save_to_memory(buffer + offset, get_from_memory::<u8>(table.wrapping_add_signed(i32::from(byte as i8))));
    }
    save_to_memory(buffer + bytes.len() as u32, 0u8);
    save_to_memory(address(NAME_HASH_RVA), crc32(buffer, bytes.len() as u32));
    true
}

/// The map entry for `name`, whose hash `make_name` has left in place (`0x004038f5`): the one naming it, else the
/// first of the same hash that holds no data, else a new empty one.
fn entry_for(manager: u32, name: u32) -> u32 {
    let map = manager + ENTRY_MAP;
    let hash: u32 = get_from_memory(address(NAME_HASH_RVA));
    let head: u32 = get_from_memory(map);
    let mut spare = None;
    if let Some(mut node) = rb_find(map, hash) {
        while node != head && get_from_memory::<u32>(node + NODE_KEY) == hash {
            let candidate = node + NODE_ENTRY;
            if compare_c_strings(get_from_memory(candidate + entry::NAME), name) == Ordering::Equal {
                return candidate;
            }
            if spare.is_none() && get_from_memory::<u32>(candidate + entry::DATA) == 0 {
                spare = Some(candidate);
            }
            node = rb_increment(node);
        }
    }
    spare.unwrap_or_else(|| rb_multimap_insert_words(map, hash, &[0; 5]) + NODE_ENTRY)
}

/// The manager's resource directories, in search order.
fn directories(manager: u32) -> impl Iterator<Item = u32> {
    let count = (get_from_memory::<u32>(manager + 4).wrapping_sub(get_from_memory::<u32>(manager)) as i32) >> 2;
    (0..count as u32).map(move |index| get_from_memory::<u32>(get_from_memory::<u32>(manager) + index * 4))
}

/// `BFResourceMgr::load` (`0x00403817`): the entry for `name` with its data loaded, or `0`.
fn load(manager: u32, name: u32) -> u32 {
    if name == 0 || get_from_memory::<u8>(name) == 0 || !make_name(name) {
        return 0;
    }
    let found = entry_for(manager, name);
    if get_from_memory::<u32>(found + entry::DATA) == 0 {
        save_to_memory(found + entry::NAME, address(NAME_BUFFER_RVA));
        for directory in directories(manager) {
            let load = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32) -> u32>(directory, dir_slot::LOAD) };
            if low_byte_bool(load(directory, found, get_from_memory(address(NAME_HASH_RVA)))) {
                break;
            }
        }
    }
    if get_from_memory::<u32>(found + entry::DATA) != 0 {
        found
    } else {
        0
    }
}

/// `BFResourceMgr::prepare` (`0x00404855`): the entry for `name` once a directory has claimed it, or `0`.
fn prepare_entry(manager: u32, name: u32) -> u32 {
    if name == 0 || get_from_memory::<u8>(name) == 0 || !make_name(name) {
        return 0;
    }
    let found = entry_for(manager, name);
    if get_from_memory::<u32>(found + entry::DATA) == 0 && get_from_memory::<u32>(found + entry::NAME) == 0 {
        save_to_memory(found + entry::NAME, address(NAME_BUFFER_RVA));
        for directory in directories(manager) {
            let prepare = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32, u32) -> u32>(directory, dir_slot::PREPARE) };
            if low_byte_bool(prepare(directory, found, get_from_memory(address(NAME_HASH_RVA)), 0)) {
                break;
            }
        }
    }
    if get_from_memory::<u32>(found + entry::ZIP_NAME) != 0 {
        found
    } else {
        0
    }
}

/// `BFResource::setHandle` (`0x004038af`): releases the resource the handle at `slot` holds and holds `found`.
pub(crate) fn set_handle(slot: u32, found: u32) {
    let old: u32 = get_from_memory(slot);
    if old == found {
        return;
    }
    if old != 0 {
        deref_resource_ptr(old);
    }
    save_to_memory(slot, found);
    if found != 0 {
        save_to_memory(found, get_from_memory::<u32>(found).wrapping_add(1));
    }
}

/// `BFResource::attempt` (`0x00403891`): points the handle at `slot` at the loaded resource called `name`.
pub(crate) fn attempt(slot: u32, name: u32) -> bool {
    let found = load(instance(), name);
    set_handle(slot, found);
    get_from_memory::<u32>(slot) != 0
}

/// `BFResource::prepare` (`0x004047f4`): [`attempt`] without reading the resource's data.
pub(crate) fn prepare(slot: u32, name: u32) -> bool {
    let found = prepare_entry(instance(), name);
    set_handle(slot, found);
    get_from_memory::<u32>(slot) != 0
}

/// `BFResource::find` (`0x004b41f2` with a prefix, `0x004bf910` without): builds in the unconstructed
/// `set<const char*>` at `out_set` the names every directory lists under `suffix`, ordered by spelling.
pub(crate) fn find(out_set: u32, prefix: Option<u32>, suffix: u32) {
    let manager = instance();
    rb_tree_new(out_set, SET_NODE_SIZE);
    save_to_memory(out_set + 8, 0u8);
    for directory in directories(manager) {
        let mut listed = [0u32; 3];
        let listed_address = listed.as_mut_ptr() as u32;
        match prefix {
            Some(prefix) => {
                let list = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32, u32) -> u32>(directory, dir_slot::FIND_PREFIX_SUFFIX) };
                list(directory, listed_address, prefix, suffix);
            }
            None => {
                let list = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32) -> u32>(directory, dir_slot::FIND_SUFFIX) };
                list(directory, listed_address, suffix);
            }
        }
        for name in set_members(get_from_memory(listed_address)) {
            rb_set_insert_by(out_set, name, &|a, b| compare_c_strings(a, b) == Ordering::Less);
        }
        rb_tree_destroy(listed_address, SET_NODE_SIZE);
    }
    #[cfg(feature = "reimplementation-tests")]
    crate::reimplementation_tests::synthetic_config::append_matches(out_set, prefix, suffix);
}
