//! Stage 2 of `BFWorldMgr` + `ZTWorldMgr`: entity membership, `clear`, `initAfterLoad`, and unlocks.
//!
//! Covers all 9 Stage 2 `BFWorldMgr` methods:
//! - Membership: `addEntity`, `removeEntity`, `addTransient`, `removeTransient`, `removeAllEntities`, `clear`
//! - Lifecycle / unlocks: `initAfterLoad`, `initUnlockedEntities`, `unlockEntity`

use std::ptr;

use openzt_detour::generated::{
    bfentity::GET_TILE,
    bfinifile::{READ as BFINIFILE_READ, WRITE as BFINIFILE_WRITE},
    bfmap::CLEAR as BFMAP_CLEAR,
    bftile::{ADD_UNIT as BFTILE_ADD_UNIT, REMOVE_UNIT as BFTILE_REMOVE_UNIT},
    bfworldmgr::{
        ADD_ENTITY, ADD_TRANSIENT, CLEAR, INIT_AFTER_LOAD, INIT_UNLOCKED_ENTITIES, REMOVE_ALL_ENTITIES, REMOVE_ENTITY, REMOVE_TRANSIENT,
        UNLOCK_ENTITY,
    },
    poolalloc::DEALLOCATE as POOLALLOC_DEALLOCATE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

#[cfg(not(test))]
use crate::bfunittype::CLASS_TAG_RVA as UNIT_CLASS_TAG_RVA;
#[cfg(not(test))]
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{function_at, get_from_memory, ref_from_memory, save_to_memory};
use crate::vanilla_rbtree;
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::vanilla_vector;
use crate::write_live;

use super::stores::{entity_id_index, unlock_map};
use super::ztworldmgr::BFWorldMgr;

/// Offset of embedded `BFMap` within `BFWorldMgr`.
const BFMAP_OFFSET: u32 = 0x08;

/// Offset of `BFWorldMgr::entity_array` (`std::vector<BFEntity*>`).
const ENTITY_ARRAY_OFFSET: u32 = 0x80;

/// Offset of `BFWorldMgr::unit_map` (`std::map<u32, BFEntity*>`).
const UNIT_MAP_OFFSET: u32 = 0x8c;

/// `BFEntity` field offsets.
const BFENTITY_ID_OFFSET: u32 = 0x124;
const BFENTITY_TYPE_OFFSET: u32 = 0x128;

/// `BFEntity` vtable offsets.
const BFENTITY_VTABLE_SCALAR_DTOR: u32 = 0x18;
const BFENTITY_VTABLE_INIT_AFTER_LOAD: u32 = 0x70;
const BFENTITY_VTABLE_ADD_TO_MAP: u32 = 0x74;
const BFENTITY_VTABLE_REMOVE_FROM_MAP: u32 = 0x78;

/// `BFEntityType` field offsets.
const BFENTITYTYPE_IS_TRANSIENT_OFFSET: u32 = 0x6d;
const BFENTITYTYPE_TYPE_STRING_OFFSET: u32 = 0x98;

/// `BFEntityType` vtable offsets.
const BFENTITYTYPE_VTABLE_GET_CLASS: u32 = 0x14;
const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const BFENTITYTYPE_VTABLE_GET_NAME_ID: u32 = 0x20;
const BFENTITYTYPE_VTABLE_SET_AVAILABLE: u32 = 0x3c;

/// `BFWorldMgr` vtable offsets.
const BFWORLDMGR_VTABLE_GET_TYPE: u32 = 0x0c;
const BFWORLDMGR_VTABLE_FIND_TYPES: u32 = 0x14;
const BFWORLDMGR_VTABLE_REMOVE_ALL_ENTITIES: u32 = 0x20;
const BFWORLDMGR_VTABLE_REMOVE_TRANSIENT: u32 = 0x34;

/// Calls `BFEntity` vtable `+0x18`: scalar deleting destructor `~BFEntity(delete_flag)`.
unsafe fn vtable_entity_scalar_dtor(entity_ptr: u32, delete_flag: u32) {
    let vtable = get_from_memory::<u32>(entity_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITY_VTABLE_SCALAR_DTOR);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32>(func) };
    unsafe { f(entity_ptr as *const u32, delete_flag) };
}

/// Calls `BFEntity` vtable `+0x70`: `initAfterLoad(version) -> bool` (low byte).
unsafe fn vtable_entity_init_after_load(entity_ptr: u32, version: u32) -> u8 {
    let vtable = get_from_memory::<u32>(entity_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITY_VTABLE_INIT_AFTER_LOAD);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> u8>(func) };
    unsafe { f(entity_ptr as *const u32, version) }
}

/// Calls `BFEntity` vtable `+0x74`: `addToMap() -> bool` (low byte).
unsafe fn vtable_entity_add_to_map(entity_ptr: u32) -> bool {
    let vtable = get_from_memory::<u32>(entity_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITY_VTABLE_ADD_TO_MAP);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u8>(func) };
    unsafe { f(entity_ptr as *const u32) != 0 }
}

/// Calls `BFEntity` vtable `+0x78`: `removeFromMap(flag: bool)`.
unsafe fn vtable_entity_remove_from_map(entity_ptr: u32, flag: bool) {
    let vtable = get_from_memory::<u32>(entity_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITY_VTABLE_REMOVE_FROM_MAP);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(func) };
    unsafe { f(entity_ptr as *const u32, flag) };
}

/// Calls `BFEntityType` vtable `+0x14`: `getClass() -> const std::string*`.
unsafe fn vtable_entity_type_get_class(type_ptr: u32) -> u32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u32>(func) };
    unsafe { f(type_ptr as *const u32) }
}

/// Calls `BFEntityType` vtable `+0x1c`: `isCastClass(class_tag) -> bool` (low byte).
unsafe fn vtable_entity_type_is_cast_class(type_ptr: u32, class_tag: *const u32) -> bool {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_IS_CAST_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(func) };
    unsafe { f(type_ptr as *const u32, class_tag) != 0 }
}

/// Calls `BFEntityType` vtable `+0x20`: `getNameId() -> i32`.
unsafe fn vtable_entity_type_get_name_id(type_ptr: u32) -> i32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_NAME_ID);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> i32>(func) };
    unsafe { f(type_ptr as *const u32) }
}

/// Calls `BFEntityType` vtable `+0x3c`: `setAvailable(available: bool)`.
unsafe fn vtable_entity_type_set_available(type_ptr: u32, available: bool) {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_SET_AVAILABLE);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(func) };
    unsafe { f(type_ptr as *const u32, available) };
}

/// Calls `BFWorldMgr` vtable `+0x0c`: `getType(id: i32) -> *const u32`.
unsafe fn vtable_world_get_type(world_ptr: u32, id: i32) -> u32 {
    let vtable = get_from_memory::<u32>(world_ptr);
    let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_GET_TYPE);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, i32) -> u32>(func) };
    unsafe { f(world_ptr as *const u32, id) }
}

/// Calls `BFWorldMgr` vtable `+0x14`: `findTypes(out_vec, class_str, type_str, subtype_str)`.
unsafe fn vtable_world_find_types(
    world_ptr: u32,
    out_vec: *mut [u32; 3],
    class_str: *const u32,
    type_str: *const u32,
    subtype_str: u32,
) {
    let vtable = get_from_memory::<u32>(world_ptr);
    let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_FIND_TYPES);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *mut [u32; 3], *const u32, *const u32, u32) -> *const u32>(func) };
    unsafe { f(world_ptr as *const u32, out_vec, class_str, type_str, subtype_str) };
}

/// Calls `BFWorldMgr` vtable `+0x20`: `removeAllEntities(flag: bool)`.
unsafe fn vtable_world_remove_all_entities(world_ptr: u32, flag: bool) {
    let vtable = get_from_memory::<u32>(world_ptr);
    let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_REMOVE_ALL_ENTITIES);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, bool)>(func) };
    unsafe { f(world_ptr as *const u32, flag) };
}

/// Calls `BFWorldMgr` vtable `+0x34`: `removeTransient(entity, delete_entity) -> u32`.
unsafe fn vtable_world_remove_transient(world_ptr: u32, entity_ptr: u32, delete_entity: bool) -> u32 {
    let vtable = get_from_memory::<u32>(world_ptr);
    let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_REMOVE_TRANSIENT);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> u32>(func) };
    unsafe { f(world_ptr as *const u32, entity_ptr as *const u32, delete_entity) }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod mock_ini {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct MockIniState {
        values: BTreeMap<(Vec<u8>, Vec<u8>), i32>,
        writes: Vec<(Vec<u8>, Vec<u8>, i32)>,
    }

    thread_local! {
        static MOCK_INI: RefCell<Option<MockIniState>> = const { RefCell::new(None) };
    }

    /// Runs `f` with an in-memory mock for `BFIniFile::{read, write}` used by
    /// `BFWorldMgr::{initUnlockedEntities, unlockEntity}`, returning `(result, recorded_writes,
    /// final_values)` without touching `zoo.ini` on disk.
    pub(crate) fn with_mock_ini<R>(
        initial: impl IntoIterator<Item = (&'static str, &'static str, i32)>,
        f: impl FnOnce() -> R,
    ) -> (R, Vec<(Vec<u8>, Vec<u8>, i32)>, BTreeMap<(Vec<u8>, Vec<u8>), i32>) {
        let mut values = BTreeMap::new();
        for (sec, key, val) in initial {
            values.insert((sec.as_bytes().to_vec(), key.as_bytes().to_vec()), val);
        }
        let prev = MOCK_INI.with(|cell| cell.borrow_mut().replace(MockIniState { values, writes: Vec::new() }));
        struct Restore(Option<MockIniState>);
        impl Drop for Restore {
            fn drop(&mut self) {
                MOCK_INI.with(|cell| *cell.borrow_mut() = self.0.take());
            }
        }
        let mut guard = Restore(prev);
        let result = f();
        let state = MOCK_INI.with(|cell| cell.borrow_mut().take()).unwrap_or_default();
        // Restore previous state before dropping guard.
        MOCK_INI.with(|cell| *cell.borrow_mut() = guard.0.take());
        (result, state.writes, state.values)
    }

    pub(super) fn try_read(section: &[u8], key: &[u8], default: i32) -> Option<i32> {
        MOCK_INI.with(|cell| {
            let borrow = cell.borrow();
            let state = borrow.as_ref()?;
            Some(state.values.get(&(section.to_vec(), key.to_vec())).copied().unwrap_or(default))
        })
    }

    pub(super) fn try_write(section: &[u8], key: &[u8], value: i32) -> bool {
        MOCK_INI.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else {
                return false;
            };
            state.writes.push((section.to_vec(), key.to_vec(), value));
            state.values.insert((section.to_vec(), key.to_vec()), value);
            true
        })
    }
}

/// Calls `BFIniFile::read` (`0x004b2770`): `(section_str, key_str, default: i32) -> i32`.
unsafe fn bfinifile_read_int(section: &VanillaString, key: &VanillaString, default: i32) -> i32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(val) = mock_ini::try_read(&section.bytes(), &key.bytes(), default) {
        return val;
    }
    unsafe { BFINIFILE_READ.original()(section.as_ptr(), key.as_ptr(), default as u32) as i32 }
}

/// Calls `BFIniFile::write` (`0x004b298d`): `(section_str, key_str, value: i32)`.
unsafe fn bfinifile_write_int(section: &VanillaString, key: &VanillaString, value: i32) {
    #[cfg(feature = "reimplementation-tests")]
    if mock_ini::try_write(&section.bytes(), &key.bytes(), value) {
        return;
    }
    unsafe { BFINIFILE_WRITE.original()(section.as_ptr(), key.as_ptr(), value) };
}

/// Address of vanilla's global `"unit"` class-tag `std::string` (`DAT_006386b0`).
#[cfg(not(test))]
fn unit_class_tag_ptr() -> *const u32 {
    (get_module_base("zoo.exe") as u32 + UNIT_CLASS_TAG_RVA) as *const u32
}

#[cfg(test)]
fn unit_class_tag_ptr() -> *const u32 {
    0x0063_86b0 as *const u32
}

/// Frees a replaced `PoolAlloc`-owned `entity_array` buffer.
fn free_pool_buffer(old_buf: u32, old_cap_bytes: u32) {
    if old_buf != 0 {
        unsafe { POOLALLOC_DEALLOCATE.original()(old_buf as *const u32, old_cap_bytes) };
    }
}

/// Linearly searches `entity_array` for the first slot holding `entity_ptr`.
fn find_entity_slot(world_addr: u32, entity_ptr: u32) -> Option<u32> {
    let mut cursor = get_from_memory::<u32>(world_addr + ENTITY_ARRAY_OFFSET);
    let end = get_from_memory::<u32>(world_addr + ENTITY_ARRAY_OFFSET + 4);
    while cursor != end {
        if get_from_memory::<u32>(cursor) == entity_ptr {
            return Some(cursor);
        }
        cursor += 4;
    }
    None
}

impl BFWorldMgr {
    fn as_addr(&self) -> u32 {
        ptr::from_ref(self) as u32
    }

    /// Ports `BFWorldMgr::addEntity` (`0x00410556`).
    ///
    /// Pushes `entity_ptr` onto `entity_array` before invoking `entity->addToMap()` (vtable `+0x74`).
    /// On failure, pops the trailing slot (`entity_array_end -= 4`) and returns `0`. On success,
    /// registers units (`isCastClass("unit")`) in `unit_map[entity.id] = entity` and returns `1`.
    pub fn add_entity(&self, entity_ptr: u32) -> u32 {
        if entity_ptr == 0 {
            return 0;
        }
        let world_addr = self.as_addr();
        let vec_ptr = world_addr + ENTITY_ARRAY_OFFSET;
        let old_start = get_from_memory::<u32>(vec_ptr);
        let old_end = get_from_memory::<u32>(vec_ptr + 4);
        let entity_id = get_from_memory::<u32>(entity_ptr + BFENTITY_ID_OFFSET);
        vanilla_vector::push_word(vec_ptr, entity_ptr, free_pool_buffer);
        let new_start = get_from_memory::<u32>(vec_ptr);
        let new_end = get_from_memory::<u32>(vec_ptr + 4);
        entity_id_index::record_add(world_addr, old_start, old_end, new_start, new_end, entity_ptr, entity_id);

        let added = unsafe { vtable_entity_add_to_map(entity_ptr) };
        if !added {
            let cur_start = get_from_memory::<u32>(vec_ptr);
            let popped_end = get_from_memory::<u32>(vec_ptr + 4).wrapping_sub(4);
            write_live!(self, entity_array_end, popped_end);
            entity_id_index::rebuild_from_vector(world_addr, cur_start, popped_end);
            return 0;
        }

        let entity_type = get_from_memory::<u32>(entity_ptr + BFENTITY_TYPE_OFFSET);
        if entity_type != 0 && unsafe { vtable_entity_type_is_cast_class(entity_type, unit_class_tag_ptr()) } {
            let id = get_from_memory::<u32>(entity_ptr + BFENTITY_ID_OFFSET);
            let node = vanilla_rbtree::rb_map_find_or_insert(world_addr + UNIT_MAP_OFFSET, id);
            save_to_memory(node + 0x14, entity_ptr);
        }
        1
    }

    /// Ports `BFWorldMgr::removeEntity` (`0x0041e09e`).
    ///
    /// Forwards entities whose type has `isTransient != 0` to virtual `removeTransient` (vtable `+0x34`).
    /// Otherwise removes the first matching slot from `entity_array`, erases units from `unit_map`,
    /// calls `entity->removeFromMap(false)` (vtable `+0x78`), and deletes the entity (vtable `+0x18`,
    /// flag `1`) when `delete_entity` is true.
    pub fn remove_entity(&self, entity_ptr: u32, delete_entity: bool) -> u32 {
        if entity_ptr == 0 {
            return 0;
        }
        let world_addr = self.as_addr();
        let entity_type = get_from_memory::<u32>(entity_ptr + BFENTITY_TYPE_OFFSET);
        if entity_type != 0 && get_from_memory::<u8>(entity_type + BFENTITYTYPE_IS_TRANSIENT_OFFSET) != 0 {
            return unsafe { vtable_world_remove_transient(world_addr, entity_ptr, delete_entity) };
        }

        let Some(slot) = find_entity_slot(world_addr, entity_ptr) else {
            return 0;
        };
        let vec_ptr = world_addr + ENTITY_ARRAY_OFFSET;
        let old_start = get_from_memory::<u32>(vec_ptr);
        let old_end = get_from_memory::<u32>(vec_ptr + 4);
        let found = get_from_memory::<u32>(slot);
        let found_id = if found != 0 {
            get_from_memory::<u32>(found + BFENTITY_ID_OFFSET)
        } else {
            0
        };
        vanilla_vector::erase_element(vec_ptr, slot, 4);
        let new_start = get_from_memory::<u32>(vec_ptr);
        let new_end = get_from_memory::<u32>(vec_ptr + 4);
        entity_id_index::record_remove(world_addr, old_start, old_end, new_start, new_end, found, found_id);

        if found == 0 {
            return 0;
        }

        let found_type = get_from_memory::<u32>(found + BFENTITY_TYPE_OFFSET);
        if found_type != 0 && unsafe { vtable_entity_type_is_cast_class(found_type, unit_class_tag_ptr()) } {
            let id = get_from_memory::<u32>(found + BFENTITY_ID_OFFSET);
            vanilla_rbtree::rb_map_erase(world_addr + UNIT_MAP_OFFSET, id);
        }

        unsafe { vtable_entity_remove_from_map(found, false) };
        if delete_entity {
            unsafe { vtable_entity_scalar_dtor(found, 1) };
        }
        1
    }

    /// Ports `BFWorldMgr::addTransient` (`0x0043f2b5`).
    ///
    /// Adds `entity_ptr` to `tile_ptr` via `BFTile::addUnit`; on success, appends `entity_ptr` to
    /// `entity_array` and returns `1`.
    pub fn add_transient(&self, entity_ptr: u32, tile_ptr: u32) -> u32 {
        if entity_ptr == 0 {
            return 0;
        }
        let added = unsafe { BFTILE_ADD_UNIT.hooked()(tile_ptr as *const u32, entity_ptr as *const u32) };
        if !added {
            return 0;
        }
        let world_addr = self.as_addr();
        let vec_ptr = world_addr + ENTITY_ARRAY_OFFSET;
        let old_start = get_from_memory::<u32>(vec_ptr);
        let old_end = get_from_memory::<u32>(vec_ptr + 4);
        let entity_id = get_from_memory::<u32>(entity_ptr + BFENTITY_ID_OFFSET);
        vanilla_vector::push_word(vec_ptr, entity_ptr, free_pool_buffer);
        let new_start = get_from_memory::<u32>(vec_ptr);
        let new_end = get_from_memory::<u32>(vec_ptr + 4);
        entity_id_index::record_add(world_addr, old_start, old_end, new_start, new_end, entity_ptr, entity_id);
        1
    }

    /// Ports `BFWorldMgr::removeTransient` (`0x0041e221`).
    ///
    /// Removes the first matching slot from `entity_array`, detaches the entity from its tile via
    /// `BFEntity::getTile` + `BFTile::removeUnit`, and deletes the entity when `delete_entity` is true.
    pub fn remove_transient(&self, entity_ptr: u32, delete_entity: bool) -> u32 {
        let world_addr = self.as_addr();
        let Some(slot) = find_entity_slot(world_addr, entity_ptr) else {
            return 0;
        };
        let vec_ptr = world_addr + ENTITY_ARRAY_OFFSET;
        let old_start = get_from_memory::<u32>(vec_ptr);
        let old_end = get_from_memory::<u32>(vec_ptr + 4);
        let found = get_from_memory::<u32>(slot);
        let found_id = if found != 0 {
            get_from_memory::<u32>(found + BFENTITY_ID_OFFSET)
        } else {
            0
        };
        vanilla_vector::erase_element(vec_ptr, slot, 4);
        let new_start = get_from_memory::<u32>(vec_ptr);
        let new_end = get_from_memory::<u32>(vec_ptr + 4);
        entity_id_index::record_remove(world_addr, old_start, old_end, new_start, new_end, found, found_id);

        if found == 0 {
            return 0;
        }

        let tile_ptr = unsafe { GET_TILE.hooked()(entity_ptr as *const u32) } as u32;
        unsafe { BFTILE_REMOVE_UNIT.hooked()(tile_ptr as *const u32, entity_ptr as *const i32) };
        if delete_entity && entity_ptr != 0 {
            unsafe { vtable_entity_scalar_dtor(entity_ptr, 1) };
        }
        1
    }

    /// Ports `BFWorldMgr::removeAllEntities` (`0x005b1149`).
    ///
    /// Walks `entity_array` (re-reading `entity_array_end` each iteration), erasing each unit from
    /// `unit_map`, calling `entity->removeFromMap(param)` (vtable `+0x78`), deleting the entity
    /// (vtable `+0x18`, flag `1`), and nulling its slot. Then resets `entity_array_end = entity_array_start`
    /// and clears any remaining nodes from `unit_map`.
    pub fn remove_all_entities(&self, flag: bool) {
        let world_addr = self.as_addr();
        // Drop the side index before nulling slots so any reentrant `getEntity` during
        // `removeFromMap` / destructor falls back cleanly to a linear scan.
        entity_id_index::clear(world_addr);
        let mut cursor = get_from_memory::<u32>(world_addr + ENTITY_ARRAY_OFFSET);
        while cursor != get_from_memory::<u32>(world_addr + ENTITY_ARRAY_OFFSET + 4) {
            let entity_ptr = get_from_memory::<u32>(cursor);
            if entity_ptr != 0 {
                let entity_type = get_from_memory::<u32>(entity_ptr + BFENTITY_TYPE_OFFSET);
                if entity_type != 0 && unsafe { vtable_entity_type_is_cast_class(entity_type, unit_class_tag_ptr()) } {
                    let id = get_from_memory::<u32>(entity_ptr + BFENTITY_ID_OFFSET);
                    vanilla_rbtree::rb_map_erase(world_addr + UNIT_MAP_OFFSET, id);
                }
                unsafe {
                    vtable_entity_remove_from_map(entity_ptr, flag);
                    vtable_entity_scalar_dtor(entity_ptr, 1);
                }
            }
            save_to_memory(cursor, 0u32);
            cursor += 4;
        }

        let start = get_from_memory::<u32>(world_addr + ENTITY_ARRAY_OFFSET);
        write_live!(self, entity_array_end, start);
        entity_id_index::clear(world_addr);

        if get_from_memory::<u32>(world_addr + UNIT_MAP_OFFSET + 4) != 0 {
            vanilla_rbtree::rb_tree_clear(world_addr + UNIT_MAP_OFFSET, vanilla_rbtree::MAP_NODE_SIZE);
        }
    }

    /// Ports `BFWorldMgr::clear` (`0x004c6b18`).
    ///
    /// Calls virtual `removeAllEntities(true)` (vtable `+0x20`) then `BFMap::clear(&this->bfmap)`.
    pub fn clear(&self) {
        let world_addr = self.as_addr();
        unsafe {
            vtable_world_remove_all_entities(world_addr, true);
            BFMAP_CLEAR.hooked()((world_addr + BFMAP_OFFSET) as *const u32);
        }
        entity_id_index::clear(world_addr);
    }

    /// Ports `BFWorldMgr::initAfterLoad` (`0x00593f2f`).
    ///
    /// Calls `entity->initAfterLoad(version)` (vtable `+0x70`) on every entity in `entity_array`
    /// (re-reading `entity_array_end` each iteration), bitwise-ANDing the low-byte results starting
    /// from `1`, then calls `initUnlockedEntities()`.
    pub fn init_after_load(&self, version: u32) -> u32 {
        let world_addr = self.as_addr();
        let mut ok: u8 = 1;
        let mut cursor = get_from_memory::<u32>(world_addr + ENTITY_ARRAY_OFFSET);
        while cursor != get_from_memory::<u32>(world_addr + ENTITY_ARRAY_OFFSET + 4) {
            let entity_ptr = get_from_memory::<u32>(cursor);
            let res = unsafe { vtable_entity_init_after_load(entity_ptr, version) };
            ok &= res;
            cursor += 4;
        }
        self.init_unlocked_entities();
        u32::from(ok)
    }

    /// Marks every loaded `BFEntityType` matching `entity_type`'s class/type and `id` as available
    /// (`setAvailable(true)` at vtable `+0x3c`), shared by `initUnlockedEntities` and `unlockEntity`.
    fn unlock_matching_types(&self, entity_type: u32, id: i32) {
        let world_addr = self.as_addr();
        let class_str_ptr = unsafe { vtable_entity_type_get_class(entity_type) };
        let class_str = VanillaString::from_bytes(&object_bytes(class_str_ptr));
        let type_str = VanillaString::from_bytes(&object_bytes(entity_type + BFENTITYTYPE_TYPE_STRING_OFFSET));

        let mut found = PoolVec::four_byte_elements();
        unsafe {
            vtable_world_find_types(world_addr, found.out_pointer(), class_str.as_ptr(), type_str.as_ptr(), 0);
        }

        let mut cursor = found.begin();
        let end = found.end();
        while cursor != end {
            let candidate = get_from_memory::<u32>(cursor);
            if unsafe { vtable_entity_type_get_name_id(candidate) } == id {
                unsafe { vtable_entity_type_set_available(candidate, true) };
            }
            cursor += 4;
        }
    }

    /// Ports `BFWorldMgr::initUnlockedEntities` (`0x004533bc`).
    ///
    /// Reads `[user] unlockCount` and `unlockEntity0..unlockEntity{count-1}` from the user INI,
    /// clears and repopulates `stores::unlock_map`, and marks matching entity types available.
    pub fn init_unlocked_entities(&self) {
        let world_addr = self.as_addr();
        let section = VanillaString::new("user");
        let count_key = VanillaString::new("unlockCount");
        let count = unsafe { bfinifile_read_int(&section, &count_key, 0) };

        unlock_map::clear(world_addr);

        for i in 0..count {
            let key = VanillaString::new(&format!("unlockEntity{i}"));
            let id = unsafe { bfinifile_read_int(&section, &key, 0) };
            if id > 0 {
                let entity_type = unsafe { vtable_world_get_type(world_addr, id) };
                if entity_type != 0 {
                    unlock_map::insert(world_addr, id);
                    self.unlock_matching_types(entity_type, id);
                }
            }
        }
    }

    /// Ports `BFWorldMgr::unlockEntity` (`0x00598cdc`).
    ///
    /// For a positive `id` not already in `stores::unlock_map`, writes `unlockEntity{old_count} = id`
    /// to `[user]` in the user INI, inserts `id` into `stores::unlock_map`, marks matching loaded
    /// types available, and writes `unlockCount = old_count + 1`.
    pub fn unlock_entity(&self, id: i32) {
        if id <= 0 {
            return;
        }
        let world_addr = self.as_addr();
        if unlock_map::contains(world_addr, id) {
            return;
        }

        let section = VanillaString::new("user");
        let count_key = VanillaString::new("unlockCount");
        let old_count = unsafe { bfinifile_read_int(&section, &count_key, 0) };

        let entity_key = VanillaString::new(&format!("unlockEntity{old_count}"));
        unsafe { bfinifile_write_int(&section, &entity_key, id) };

        unlock_map::insert(world_addr, id);

        let entity_type = unsafe { vtable_world_get_type(world_addr, id) };
        if entity_type != 0 {
            self.unlock_matching_types(entity_type, id);
        }

        unsafe { bfinifile_write_int(&section, &count_key, old_count.wrapping_add(1)) };
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ADD_ENTITY)]
    unsafe extern "thiscall" fn add_entity(this: *const u32, entity: *const u32) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.add_entity(entity as u32)
    }

    #[detour(REMOVE_ENTITY)]
    unsafe extern "thiscall" fn remove_entity(this: *const u32, entity: *const u32, delete_entity: bool) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.remove_entity(entity as u32, delete_entity)
    }

    #[detour(ADD_TRANSIENT)]
    unsafe extern "thiscall" fn add_transient(this: *const u32, entity: *const u32, tile: *const u32) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.add_transient(entity as u32, tile as u32)
    }

    #[detour(REMOVE_TRANSIENT)]
    unsafe extern "thiscall" fn remove_transient(this: *const u32, entity: *const u32, delete_entity: bool) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.remove_transient(entity as u32, delete_entity)
    }

    #[detour(REMOVE_ALL_ENTITIES)]
    unsafe extern "thiscall" fn remove_all_entities(this: *const u32, flag: bool) {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.remove_all_entities(flag)
    }

    #[detour(CLEAR)]
    unsafe extern "thiscall" fn clear(this: *const u32) {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.clear()
    }

    #[detour(INIT_AFTER_LOAD)]
    unsafe extern "thiscall" fn init_after_load(this: *const u32, version: u32) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.init_after_load(version)
    }

    #[detour(INIT_UNLOCKED_ENTITIES)]
    unsafe extern "thiscall" fn init_unlocked_entities(this: *const u32) {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.init_unlocked_entities()
    }

    #[detour(UNLOCK_ENTITY)]
    unsafe extern "thiscall" fn unlock_entity(this: *const u32, id: i32) {
        #[cfg(feature = "reimplementation-tests")]
        if crate::reimplementation_tests::unlock_entity_recorder::try_record(this as u32, id) {
            return;
        }
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.unlock_entity(id)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![
            ("BFWorldMgr::addEntity", ADD_ENTITY_DETOUR.is_enabled()),
            ("BFWorldMgr::removeEntity", REMOVE_ENTITY_DETOUR.is_enabled()),
            ("BFWorldMgr::addTransient", ADD_TRANSIENT_DETOUR.is_enabled()),
            ("BFWorldMgr::removeTransient", REMOVE_TRANSIENT_DETOUR.is_enabled()),
            ("BFWorldMgr::removeAllEntities", REMOVE_ALL_ENTITIES_DETOUR.is_enabled()),
            ("BFWorldMgr::clear", CLEAR_DETOUR.is_enabled()),
            ("BFWorldMgr::initAfterLoad", INIT_AFTER_LOAD_DETOUR.is_enabled()),
            ("BFWorldMgr::initUnlockedEntities", INIT_UNLOCKED_ENTITIES_DETOUR.is_enabled()),
            ("BFWorldMgr::unlockEntity", UNLOCK_ENTITY_DETOUR.is_enabled()),
        ]
    }
}

pub fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise BFWorldMgr membership/lifecycle detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::detour_status()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static CALL_LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static NEXT_ADD_TO_MAP_RESULT: std::cell::Cell<u8> = const { std::cell::Cell::new(1) };
    }

    unsafe extern "thiscall" fn fake_is_cast_class_true(_this: *const u32, _tag: *const u32) -> u8 {
        1
    }

    unsafe extern "thiscall" fn fake_is_cast_class_false(_this: *const u32, _tag: *const u32) -> u8 {
        0
    }

    unsafe extern "thiscall" fn fake_add_to_map(this: *const u32) -> u8 {
        let res = NEXT_ADD_TO_MAP_RESULT.with(|c| c.get());
        CALL_LOG.with(|log| log.borrow_mut().push(format!("addToMap({:#x})->{res}", this as u32)));
        res
    }

    unsafe extern "thiscall" fn fake_remove_from_map(this: *const u32, flag: bool) {
        CALL_LOG.with(|log| log.borrow_mut().push(format!("removeFromMap({:#x},{flag})", this as u32)));
    }

    unsafe extern "thiscall" fn fake_scalar_dtor(this: *const u32, flag: u32) -> *const u32 {
        CALL_LOG.with(|log| log.borrow_mut().push(format!("dtor({:#x},{flag})", this as u32)));
        this
    }

    unsafe extern "thiscall" fn fake_remove_transient(_this: *const u32, entity: *const u32, del: bool) -> u32 {
        CALL_LOG.with(|log| log.borrow_mut().push(format!("removeTransient({:#x},{del})", entity as u32)));
        1
    }

    fn make_empty_rb_head() -> Box<[u32; 6]> {
        let mut head = Box::new([0u32; 6]);
        let addr = head.as_mut_ptr() as u32;
        head[0] = 0; // color = red
        head[1] = 0; // parent/root = null
        head[2] = addr; // left = head
        head[3] = addr; // right = head
        head
    }

    fn make_type_vtable(is_unit: bool) -> Box<[u32; 16]> {
        let mut vt = Box::new([0u32; 16]);
        vt[(BFENTITYTYPE_VTABLE_IS_CAST_CLASS / 4) as usize] =
            if is_unit { fake_is_cast_class_true as usize } else { fake_is_cast_class_false as usize } as u32;
        vt
    }

    fn make_entity_vtable() -> Box<[u32; 32]> {
        let mut vt = Box::new([0u32; 32]);
        vt[(BFENTITY_VTABLE_SCALAR_DTOR / 4) as usize] = fake_scalar_dtor as usize as u32;
        vt[(BFENTITY_VTABLE_ADD_TO_MAP / 4) as usize] = fake_add_to_map as usize as u32;
        vt[(BFENTITY_VTABLE_REMOVE_FROM_MAP / 4) as usize] = fake_remove_from_map as usize as u32;
        vt
    }

    fn make_world_vtable() -> Box<[u32; 16]> {
        let mut vt = Box::new([0u32; 16]);
        vt[(BFWORLDMGR_VTABLE_REMOVE_TRANSIENT / 4) as usize] = fake_remove_transient as usize as u32;
        vt
    }

    fn make_fake_type(vtable_addr: u32, is_transient: bool) -> Box<[u8; 0x80]> {
        let mut buf = Box::new([0u8; 0x80]);
        buf[0..4].copy_from_slice(&vtable_addr.to_le_bytes());
        buf[BFENTITYTYPE_IS_TRANSIENT_OFFSET as usize] = u8::from(is_transient);
        buf
    }

    fn make_fake_entity(vtable_addr: u32, id: u32, type_addr: u32) -> Box<[u8; 0x140]> {
        let mut buf = Box::new([0u8; 0x140]);
        buf[0..4].copy_from_slice(&vtable_addr.to_le_bytes());
        buf[BFENTITY_ID_OFFSET as usize..BFENTITY_ID_OFFSET as usize + 4].copy_from_slice(&id.to_le_bytes());
        buf[BFENTITY_TYPE_OFFSET as usize..BFENTITY_TYPE_OFFSET as usize + 4].copy_from_slice(&type_addr.to_le_bytes());
        buf
    }

    #[test]
    fn add_and_remove_entity_updates_array_and_unit_map() {
        CALL_LOG.with(|l| l.borrow_mut().clear());
        let world_vt = make_world_vtable();
        let ent_vt = make_entity_vtable();
        let unit_type_vt = make_type_vtable(true);
        let scenery_type_vt = make_type_vtable(false);

        let unit_type = make_fake_type(unit_type_vt.as_ptr() as u32, false);
        let scenery_type = make_fake_type(scenery_type_vt.as_ptr() as u32, false);
        let transient_type = make_fake_type(scenery_type_vt.as_ptr() as u32, true);

        let unit = make_fake_entity(ent_vt.as_ptr() as u32, 42, unit_type.as_ptr() as u32);
        let scenery = make_fake_entity(ent_vt.as_ptr() as u32, 99, scenery_type.as_ptr() as u32);
        let transient = make_fake_entity(ent_vt.as_ptr() as u32, 7, transient_type.as_ptr() as u32);

        let mut backing = vec![0u32; 8];
        let unit_head = make_empty_rb_head();
        let mut world: BFWorldMgr = unsafe { std::mem::zeroed() };
        world.vtable = world_vt.as_ptr() as u32;
        world.entity_array_start = backing.as_mut_ptr() as u32;
        world.entity_array_end = backing.as_mut_ptr() as u32;
        world.entity_array_buffer_end = unsafe { backing.as_mut_ptr().add(backing.len()) } as u32;
        world.unit_map_head = unit_head.as_ptr() as u32;

        // Null entity returns 0.
        assert_eq!(world.add_entity(0), 0);

        // Failed addToMap pops the pushed slot and returns 0.
        NEXT_ADD_TO_MAP_RESULT.with(|c| c.set(0));
        assert_eq!(world.add_entity(unit.as_ptr() as u32), 0);
        assert_eq!(world.entity_array_end, world.entity_array_start);
        assert_eq!(world.unit_map_size, 0);

        // Succeeding addToMap inserts unit into both entity_array and unit_map.
        NEXT_ADD_TO_MAP_RESULT.with(|c| c.set(1));
        assert_eq!(world.add_entity(unit.as_ptr() as u32), 1);
        assert_eq!(world.add_entity(scenery.as_ptr() as u32), 1);
        assert_eq!((world.entity_array_end - world.entity_array_start) / 4, 2);
        assert_eq!(world.unit_map_size, 1);
        assert_eq!(world.get_unit(42), unit.as_ptr() as u32);
        assert_eq!(world.get_unit(99), 0);

        // Transient remove forwards to vtable removeTransient.
        CALL_LOG.with(|l| l.borrow_mut().clear());
        assert_eq!(world.remove_entity(transient.as_ptr() as u32, true), 1);
        CALL_LOG.with(|l| assert_eq!(l.borrow().as_slice(), &[format!("removeTransient({:#x},true)", transient.as_ptr() as u32)]));

        // Remove unit with delete_entity = true erases from unit_map, calls removeFromMap(false) and dtor(1).
        CALL_LOG.with(|l| l.borrow_mut().clear());
        assert_eq!(world.remove_entity(unit.as_ptr() as u32, true), 1);
        assert_eq!((world.entity_array_end - world.entity_array_start) / 4, 1);
        assert_eq!(world.unit_map_size, 0);
        assert_eq!(world.get_unit(42), 0);
        CALL_LOG.with(|l| {
            assert_eq!(
                l.borrow().as_slice(),
                &[
                    format!("removeFromMap({:#x},false)", unit.as_ptr() as u32),
                    format!("dtor({:#x},1)", unit.as_ptr() as u32),
                ]
            );
        });

        // removeAllEntities(true) removes remaining scenery with flag=true and resets entity_array_end.
        CALL_LOG.with(|l| l.borrow_mut().clear());
        world.remove_all_entities(true);
        assert_eq!(world.entity_array_end, world.entity_array_start);
        assert_eq!(backing[0], 0);
        CALL_LOG.with(|l| {
            assert_eq!(
                l.borrow().as_slice(),
                &[
                    format!("removeFromMap({:#x},true)", scenery.as_ptr() as u32),
                    format!("dtor({:#x},1)", scenery.as_ptr() as u32),
                ]
            );
        });
    }
}
