//! Stage 6 `BFWorldMgr` + `ZTWorldMgr` persistence, lifecycle, type loading, and version-translation
//! reimplementations (`BFWorldMgr::{save, load}`, `ZTWorldMgr::{save, load, initAfterLoad, clear,
//! loadTypes, transToVer2, transToVer20}`).
//!
//! All methods take `&BFWorldMgr` / `&ZTWorldMgr` (never `&mut` over live memory) and write fields
//! through `write_live!` / `save_to_memory`, preserving vanilla's exact virtual-dispatch slots,
//! container allocation (`PoolAlloc`), and save/load wire format.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfaimgr::{LOAD as BFAIMGR_LOAD, SAVE as BFAIMGR_SAVE},
    bfentity::GET_TILE as BFENTITY_GET_TILE,
    bfworldmgr::{
        CLEAR as BFWORLDMGR_CLEAR, INIT_AFTER_LOAD as BFWORLDMGR_INIT_AFTER_LOAD, LOAD as BFWORLDMGR_LOAD, SAVE as BFWORLDMGR_SAVE,
        SET_MAP_DIMENSIONS as BFWORLDMGR_SET_MAP_DIMENSIONS,
    },
    msvc_crt::FREAD as READ_BYTES_FROM_FILE,
    poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
    standalone::{FSEEK, FTELL, WRITE_BYTES_TO_FILE},
    zoostatus::RATING_CHECKS as ZOOSTATUS_RATING_CHECKS,
    ztambienttype::LOAD_TYPE_MEMBERS as ZTAMBIENTTYPE_LOAD_TYPE_MEMBERS,
    ztanimaltype::LOAD_TYPE_MEMBERS as ZTANIMALTYPE_LOAD_TYPE_MEMBERS,
    ztawardmgr::{LOAD as ZTAWARDMGR_LOAD, SAVE as ZTAWARDMGR_SAVE},
    ztbuildingtype::LOAD_TYPE_MEMBERS as ZTBUILDINGTYPE_LOAD_TYPE_MEMBERS,
    ztfencetype::LOAD_TYPE_MEMBERS as ZTFENCETYPE_LOAD_TYPE_MEMBERS,
    ztfoodtype::LOAD_TYPE_MEMBERS as ZTFOODTYPE_LOAD_TYPE_MEMBERS,
    ztguesttype::LOAD_TYPE_MEMBERS as ZTGUESTTYPE_LOAD_TYPE_MEMBERS,
    zthabitatmgr::{
        CLEAR as ZTHABITATMGR_CLEAR, LOAD as ZTHABITATMGR_LOAD, MARK_ZOO_EXTERIOR as ZTHABITATMGR_MARK_ZOO_EXTERIOR,
        NAME_LOADED_HABITATS as ZTHABITATMGR_NAME_LOADED_HABITATS, RECALCULATE_CHARACTERISTICS as ZTHABITATMGR_RECALCULATE_CHARACTERISTICS, SAVE as ZTHABITATMGR_SAVE,
    },
    ztitem::LOAD_TYPE_MEMBERS as ZTITEM_LOAD_TYPE_MEMBERS,
    ztmainttaskpool::CLEAR as ZTMAINTTASKPOOL_CLEAR,
    ztmapview::CLEAR as ZTMAPVIEW_CLEAR,
    ztmegatilemgr::INIT as ZTMEGATILEMGR_INIT,
    ztpathtype::LOAD_TYPE_MEMBERS as ZTPATHTYPE_LOAD_TYPE_MEMBERS,
    ztrubbletype::LOAD_TYPE_MEMBERS as ZTRUBBLETYPE_LOAD_TYPE_MEMBERS,
    ztscenerytype::LOAD_TYPE_MEMBERS as ZTSCENERYTYPE_LOAD_TYPE_MEMBERS,
    ztshowmgr::{LOAD as ZTSHOWMGR_LOAD, SAVE as ZTSHOWMGR_SAVE},
    ztstafftype::LOAD_TYPE_MEMBERS as ZTSTAFFTYPE_LOAD_TYPE_MEMBERS,
    zttankfiltertype::LOAD_TYPE_MEMBERS as ZTTANKFILTERTYPE_LOAD_TYPE_MEMBERS,
    zttankwalltype::LOAD_TYPE_MEMBERS as ZTTANKWALLTYPE_LOAD_TYPE_MEMBERS,
    ztthoughtmgr::POPULATE_THOUGHTS as ZTTHOUGHTMGR_POPULATE_THOUGHTS,
    ztworldmgr::{
        CLEAR as ZTWORLDMGR_CLEAR, INIT_AFTER_LOAD as ZTWORLDMGR_INIT_AFTER_LOAD, INIT_BUILDING_MAP as ZTWORLDMGR_INIT_BUILDING_MAP, LOAD as ZTWORLDMGR_LOAD,
        LOAD_TYPES as ZTWORLDMGR_LOAD_TYPES, SAVE as ZTWORLDMGR_SAVE, TRANS_TO_VER2 as ZTWORLDMGR_TRANS_TO_VER2, TRANS_TO_VER20 as ZTWORLDMGR_TRANS_TO_VER20,
        UPDATE_SHOW_ASSOCIATIONS as ZTWORLDMGR_UPDATE_SHOW_ASSOCIATIONS,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::globals::globals;
use crate::save_trailer;
use crate::util::{function_at, get_from_memory, low_byte_bool, ref_from_memory};
use crate::vanilla_string::{self, VanillaString};
use crate::vanilla_vector::VanillaVector;
use crate::write_live;
use crate::ztworld::mgr::statics::{zoo_base, GLOBAL_ZTGAMEMGR_RVA, PARTICIPANT_LIST_HEAD_RVA};
use crate::ztworld::mgr::stores::{counter_map, entity_id_index, gawk_scenery};
use crate::ztworld::mgr::{BFWorldMgr, ZTWorldMgr};

// ---------------------------------------------------------------------------
// Constants & raw-memory offsets
// ---------------------------------------------------------------------------

/// `DAT_00638140`: splash-screen progress callback function pointer (`extern "stdcall" fn()`).
const NULL_STARTUP_PTR_RVA: u32 = 0x0023_8140;
/// `DAT_00638738`: 4-byte world save/load tag read/written by `BFWorldMgr::{save, load}`.
const ENTITY_ID_COUNTER_RVA: u32 = 0x0023_8738;
/// `0x00638fa0` (`UNK_00638f99 + 7`): global `ZTMaintTaskPool` embedded instance.
const GLOBAL_ZTMAINTTASKPOOL_RVA: u32 = 0x0023_8fa0;
/// `GLOBAL_ZTScenarioMgr` (`0x00638ff8`): pointer-typed global (`ZTScenarioMgr*`).
const GLOBAL_ZTSCENARIOMGR_RVA: u32 = 0x0023_8ff8;
/// `GLOBAL_ZTAwardMgr` (`0x006390e8`): directly-embedded `ZTAwardMgr` singleton.
const GLOBAL_ZTAWARDMGR_RVA: u32 = 0x0023_90e8;

const MAX_SAVE_STRING_LEN: u32 = 0x1000;
const WATER_EFFECT_COUNT: u32 = 100;
const WATER_EFFECT_ENTRY_SIZE: u32 = 8;

const SEEK_SET: i32 = 0;
const SEEK_CUR: i32 = 1;

// Struct field offsets
const BFWORLDMGR_BFMAP_OFFSET: u32 = 0x08;
const BFENTITY_TYPE_OFFSET: u32 = 0x128;
const BFENTITYTYPE_IS_TRANSIENT_OFFSET: u32 = 0x6d;
const BFENTITYTYPE_TYPE_NAME_OFFSET: u32 = 0x98;
const BFENTITYTYPE_SUBTYPE_NAME_OFFSET: u32 = 0xa4;
const BFTILE_FLAGS_0X85_OFFSET: u32 = 0x85;
const BFTILE_EXTERIOR_FLAG_MASK: u8 = 0x20;
const ZTHABITATMGR_MAP_SIZE_X_OFFSET: u32 = 0x08;
const ZTHABITATMGR_MAP_SIZE_Y_OFFSET: u32 = 0x0c;
const ZTGAMEMGR_ZOO_STATUS_OFFSET: u32 = 0x10;

// Vtable slot byte offsets
const BFENTITYTYPE_VTABLE_GET_CLASS: u32 = 0x14;
const BFENTITYTYPE_VTABLE_CREATE_ENTITY: u32 = 0x24;
const BFENTITYTYPE_VTABLE_LOAD_RESOURCES: u32 = 0x58;
const BFENTITY_VTABLE_DESTRUCTOR: u32 = 0x18;
const BFENTITY_VTABLE_SAVE: u32 = 0x68;
const BFENTITY_VTABLE_LOAD: u32 = 0x6c;
const BFWORLDMGR_VTABLE_FIND_TYPES: u32 = 0x14;
const BFWORLDMGR_VTABLE_ADD_ENTITY: u32 = 0x18;
const BFWORLDMGR_VTABLE_INIT_AFTER_LOAD: u32 = 0x40;
const BFWORLDMGR_VTABLE_CLEAR: u32 = 0x4c;
const PARTICIPANT_VTABLE_SAVE: u32 = 0x3c;
const PARTICIPANT_VTABLE_LOAD: u32 = 0x40;
const ZTSCENARIOMGR_VTABLE_SAVE: u32 = 0x24;
const ZTSCENARIOMGR_VTABLE_LOAD: u32 = 0x28;
const ZTGAMEMGR_VTABLE_SAVE: u32 = 0x08;
const ZTGAMEMGR_VTABLE_LOAD: u32 = 0x0c;
const ZTTHOUGHTMGR_VTABLE_SAVE: u32 = 0x04;
const ZTTHOUGHTMGR_VTABLE_LOAD: u32 = 0x08;
const ZTRESEARCHMGR_VTABLE_SAVE: u32 = 0x08;
const ZTRESEARCHMGR_VTABLE_LOAD: u32 = 0x0c;
const ZTMARKETINGMGR_VTABLE_SAVE: u32 = 0x08;
const ZTMARKETINGMGR_VTABLE_LOAD: u32 = 0x0c;

// ---------------------------------------------------------------------------
// RAII wrapper for PoolAlloc-backed RVO `std::vector<u32>`
// ---------------------------------------------------------------------------

struct PoolU32Vec {
    vec: VanillaVector<u32>,
}

impl PoolU32Vec {
    fn rvo_target() -> Self {
        Self { vec: VanillaVector::rvo_target() }
    }

    fn as_ptr(&mut self) -> *mut u32 {
        self.vec.as_ptr()
    }

    fn as_slice(&self) -> &[u32] {
        self.vec.as_slice()
    }
}

impl Drop for PoolU32Vec {
    fn drop(&mut self) {
        if !self.vec.begin.is_null() {
            let cap_bytes = (self.vec.cap_end as u32).saturating_sub(self.vec.begin as u32);
            if cap_bytes > 0 {
                unsafe { POOL_DEALLOCATE.original()(self.vec.begin as *const u32, cap_bytes) };
            }
            self.vec.begin = std::ptr::null_mut();
            self.vec.end = std::ptr::null_mut();
            self.vec.cap_end = std::ptr::null_mut();
        }
    }
}

// ---------------------------------------------------------------------------
// Pure helpers (unit-tested without zoo.exe)
// ---------------------------------------------------------------------------

/// Replacement subtype for `ZTWorldMgr::transToVer2`, or `None` if unchanged.
pub(crate) fn trans_to_ver2_replacement(subtype: &[u8]) -> Option<&'static str> {
    match subtype {
        b"buildings" => Some("building"),
        b"others" => Some("other"),
        _ => None,
    }
}

/// Whether `ZTWorldMgr::transToVer20` rewrites `(subtype, codename) = (codename, "f")`.
pub(crate) fn trans_to_ver20_matches(entity_class: &[u8]) -> bool {
    entity_class == b"fences"
}

/// Whether a serialized string length is within vanilla's `< 0x1000` bound.
pub(crate) fn is_valid_save_string_len(len: u32) -> bool {
    len < MAX_SAVE_STRING_LEN
}

/// Computes the entity record payload length (`data_end - data_start`) written back at `size_pos`
/// by `BFWorldMgr::save`.
#[inline]
pub(crate) fn compute_entity_record_size(data_start: i32, data_end: i32) -> u32 {
    data_end.wrapping_sub(data_start) as u32
}

/// Pure helper modeling `BFWorldMgr::save`'s record-size placeholder/patch sequence against an
/// in-memory byte stream: reserves 4 zero bytes at `size_pos`, appends `payload`, patches
/// `compute_entity_record_size(data_start, data_end)` back at `size_pos`, and returns
/// `(size_pos, record_size, data_end)`.
#[cfg(test)]
fn patch_record_size_in_buffer(buf: &mut Vec<u8>, payload: &[u8]) -> (i32, u32, i32) {
    let size_pos = buf.len() as i32;
    buf.extend_from_slice(&0u32.to_le_bytes());
    let data_start = buf.len() as i32;
    buf.extend_from_slice(payload);
    let data_end = buf.len() as i32;
    let record_size = compute_entity_record_size(data_start, data_end);
    buf[size_pos as usize..(size_pos as usize) + 4].copy_from_slice(&record_size.to_le_bytes());
    (size_pos, record_size, data_end)
}

// ---------------------------------------------------------------------------
// Low-level file I/O helpers (routing through hooked fwrite/fread/fseek/ftell)
// ---------------------------------------------------------------------------

#[inline]
unsafe fn write_bytes(ptr: *const u8, size: u32, file: *const u32) -> bool {
    unsafe { WRITE_BYTES_TO_FILE.hooked()(ptr as *const u32, size, 1, file as *const i8) == 1 }
}

#[inline]
unsafe fn write_u32(val: u32, file: *const u32) -> bool {
    unsafe { write_bytes(&val as *const u32 as *const u8, 4, file) }
}

#[inline]
unsafe fn read_bytes(dest: *mut u8, size: u32, file: *const u32) -> bool {
    unsafe { READ_BYTES_FROM_FILE.hooked()(dest as *const u32, size, 1, file as *const u8) == 1 }
}

#[inline]
unsafe fn read_u32(file: *const u32) -> Option<u32> {
    let mut val: u32 = 0;
    if unsafe { read_bytes(&mut val as *mut u32 as *mut u8, 4, file) } {
        Some(val)
    } else {
        None
    }
}

#[inline]
unsafe fn file_tell(file: *const u32) -> i32 {
    unsafe { FTELL.hooked()(file as *const c_void) }
}

#[inline]
unsafe fn file_seek(file: *const u32, offset: i32, origin: i32) -> bool {
    unsafe { FSEEK.hooked()(file as *const c_void, offset, origin) == 0 }
}

/// Writes a vanilla `std::string` at `string_addr` as `(u32 len, [u8; len])`, rejecting `len >= 0x1000`.
unsafe fn write_vanilla_string(string_addr: u32, file: *const u32) -> bool {
    let begin: u32 = get_from_memory(string_addr);
    let end: u32 = get_from_memory(string_addr + 4);
    let len = end.wrapping_sub(begin);
    if !is_valid_save_string_len(len) {
        return false;
    }
    let mut ok = unsafe { write_u32(len, file) };
    if len != 0 {
        ok = ok && unsafe { write_bytes(begin as *const u8, len, file) };
    }
    ok
}

/// Writes `bytes` as `(u32 len, [u8; len])`, rejecting `len >= 0x1000` (same wire format as
/// [`write_vanilla_string`], for strings held by a Rust-owned store).
unsafe fn write_bytes_string(bytes: &[u8], file: *const u32) -> bool {
    let len = bytes.len() as u32;
    if !is_valid_save_string_len(len) {
        return false;
    }
    let mut ok = unsafe { write_u32(len, file) };
    if len != 0 {
        ok = ok && unsafe { write_bytes(bytes.as_ptr(), len, file) };
    }
    ok
}

/// Reads a `(u32 len, [u8; len])` string from `file`, rejecting `len >= 0x1000`.
unsafe fn read_len_prefixed_bytes(file: *const u32) -> Option<Vec<u8>> {
    let len = unsafe { read_u32(file)? };
    if !is_valid_save_string_len(len) {
        return None;
    }
    if len == 0 {
        return Some(Vec::new());
    }
    let mut buf = vec![0u8; len as usize];
    if unsafe { read_bytes(buf.as_mut_ptr(), len, file) } {
        Some(buf)
    } else {
        None
    }
}

/// Assigns `bytes` into an existing caller-owned vanilla `std::string` at `dst_addr`.
fn assign_vanilla_string_bytes(dst_addr: u32, bytes: &[u8]) {
    let tmp = VanillaString::from_bytes(bytes);
    vanilla_string::assign(dst_addr, tmp.as_ptr() as u32);
}

/// Calls a 1-arg `bool`/`u8` returning virtual method `fn(this, arg1) -> u8` at `vtable + slot`.
#[inline]
unsafe fn call_vtable_1_u8(obj: u32, slot: u32, arg1: *const u32) -> bool {
    let vtable: u32 = get_from_memory(obj);
    let func_addr: u32 = get_from_memory(vtable + slot);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(func_addr) };
    unsafe { f(obj as *const u32, arg1) != 0 }
}

/// Calls a 2-arg `bool`/`u8` returning virtual method `fn(this, arg1, arg2) -> u8` at `vtable + slot`.
#[inline]
unsafe fn call_vtable_2_u8(obj: u32, slot: u32, arg1: *const u32, arg2: u32) -> bool {
    let vtable: u32 = get_from_memory(obj);
    let func_addr: u32 = get_from_memory(vtable + slot);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> u8>(func_addr) };
    unsafe { f(obj as *const u32, arg1, arg2) != 0 }
}

/// Calls `BFEntity`'s scalar deleting destructor (`vtable + 0x18`, flag `1`).
#[inline]
unsafe fn delete_entity(entity: u32) {
    let vtable: u32 = get_from_memory(entity);
    let dtor_addr: u32 = get_from_memory(vtable + BFENTITY_VTABLE_DESTRUCTOR);
    let dtor = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32>(dtor_addr) };
    unsafe { dtor(entity as *const u32, 1) };
}

/// Calls `this->findTypes(&mut out, &s_class, &s_type, &s_subtype)` via vtable `+0x14`.
#[inline]
unsafe fn call_find_types(this_ptr: u32, out: &mut PoolU32Vec, s_class: &VanillaString, s_type: &VanillaString, s_subtype: &VanillaString) {
    let vtable: u32 = get_from_memory(this_ptr);
    let func_addr: u32 = get_from_memory(vtable + BFWORLDMGR_VTABLE_FIND_TYPES);
    let f = unsafe {
        function_at::<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, u32) -> *const u32>(func_addr)
    };
    unsafe { f(this_ptr as *const u32, out.as_ptr(), s_class.as_ptr(), s_type.as_ptr(), s_subtype.as_ptr() as u32) };
}

/// Calls `entity_type->createEntity(0)` via vtable `+0x24`.
#[inline]
unsafe fn call_create_entity(entity_type: u32) -> u32 {
    let vtable: u32 = get_from_memory(entity_type);
    let func_addr: u32 = get_from_memory(vtable + BFENTITYTYPE_VTABLE_CREATE_ENTITY);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> u32>(func_addr) };
    unsafe { f(entity_type as *const u32, 0) }
}

/// Invokes the splash-screen progress callback at `DAT_00638140` if non-null.
#[inline]
unsafe fn call_null_startup() {
    let fn_ptr: u32 = get_from_memory(zoo_base() + NULL_STARTUP_PTR_RVA);
    if fn_ptr != 0 {
        let f = unsafe { function_at::<unsafe extern "stdcall" fn()>(fn_ptr) };
        unsafe { f() };
    }
}

/// Prunes gawk scenery entries whose tile is outside the zoo or marked with exterior flag `0x20`
/// (matching `ZTWorldMgr::pruneGawkScenery` at `0x005941f2`).
///
/// Stays inline (not detoured): Ghidra xrefs confirm its only caller is `ZTWorldMgr::initAfterLoad` (`0x004534e6`), which is already ported.
pub(crate) unsafe fn prune_gawk_scenery() {
    gawk_scenery::retain(|entity| {
        if entity == 0 {
            return true;
        }
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(entity as *const u32) } as u32;
        let in_zoo = crate::bftile::is_in_zoo(tile, true);
        let flags: u8 = get_from_memory(tile + BFTILE_FLAGS_0X85_OFFSET);
        in_zoo && (flags & BFTILE_EXTERIOR_FLAG_MASK) == 0
    });
}

// ---------------------------------------------------------------------------
// Ported method implementations
// ---------------------------------------------------------------------------

/// RAII guard that rebuilds `entity_id_index` from `entity_array` (`+0x80/+0x84`) if `load`
/// returns `false` halfway through.
struct LoadFailureIndexGuard {
    world_addr: u32,
    succeeded: bool,
}

impl LoadFailureIndexGuard {
    fn new(world_addr: u32) -> Self {
        Self {
            world_addr,
            succeeded: false,
        }
    }
}

impl Drop for LoadFailureIndexGuard {
    fn drop(&mut self) {
        if !self.succeeded {
            let start: u32 = get_from_memory(self.world_addr + 0x80);
            let end: u32 = get_from_memory(self.world_addr + 0x84);
            entity_id_index::rebuild_from_vector(self.world_addr, start, end);
        }
    }
}

impl BFWorldMgr {
    /// `BFWorldMgr::save` (`0x00477b4e`).
    pub fn save_world(&self, file: *const u32) -> bool {
        let this_ptr = self as *const Self as u32;

        // 1. 4-byte tag + BFMap::save (both run before checking either, matching vanilla).
        let tag_addr = zoo_base() + ENTITY_ID_COUNTER_RVA;
        let tag_ok = unsafe { write_bytes(tag_addr as *const u8, 4, file) };
        let map_ok = crate::bfmap::persistence::save(this_ptr + BFWORLDMGR_BFMAP_OFFSET, file);
        if !tag_ok || !map_ok {
            return false;
        }

        // 2. Entity count + per-entity header/record-size-patched payload.
        let initial_count = self.entity_array_end.wrapping_sub(self.entity_array_start) / 4;
        if !unsafe { write_u32(initial_count, file) } {
            return false;
        }

        let mut i: u32 = 0;
        loop {
            let start = self.entity_array_start;
            let end = self.entity_array_end;
            let count = end.wrapping_sub(start) / 4;
            if i >= count {
                break;
            }
            let entity: u32 = get_from_memory(start + i * 4);
            let entity_type: u32 = get_from_memory(entity + BFENTITY_TYPE_OFFSET);
            save_trailer::note_type(entity_type);

            // Three type-identifying strings: getClass() (vtable +0x14), type (+0x98), subtype (+0xa4).
            let type_vtable: u32 = get_from_memory(entity_type);
            let get_class_addr: u32 = get_from_memory(type_vtable + BFENTITYTYPE_VTABLE_GET_CLASS);
            let get_class = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u32>(get_class_addr) };
            let class_str_addr = unsafe { get_class(entity_type as *const u32) };

            if !unsafe { write_vanilla_string(class_str_addr, file) } {
                return false;
            }
            if !unsafe { write_vanilla_string(entity_type + BFENTITYTYPE_TYPE_NAME_OFFSET, file) } {
                return false;
            }
            if !unsafe { write_vanilla_string(entity_type + BFENTITYTYPE_SUBTYPE_NAME_OFFSET, file) } {
                return false;
            }

            // Placeholder record size, entity->save, then seek back to patch record size.
            let size_pos = unsafe { file_tell(file) };
            if !unsafe { write_u32(0, file) } {
                return false;
            }
            let data_start = unsafe { file_tell(file) };
            if !unsafe { call_vtable_1_u8(entity, BFENTITY_VTABLE_SAVE, file) } {
                return false;
            }
            let data_end = unsafe { file_tell(file) };
            let record_size = compute_entity_record_size(data_start, data_end);
            if !unsafe { file_seek(file, size_pos, SEEK_SET) } {
                return false;
            }
            if !unsafe { write_u32(record_size, file) } {
                return false;
            }
            if !unsafe { file_seek(file, data_end, SEEK_SET) } {
                return false;
            }

            i += 1;
        }

        // 3. BFUIMgr participant list (always empty in vanilla, walked faithfully).
        let mut ok = true;
        let part_head: u32 = get_from_memory(zoo_base() + PARTICIPANT_LIST_HEAD_RVA);
        if part_head != 0 {
            let mut node: u32 = get_from_memory(part_head);
            while node != part_head && node != 0 {
                let obj: u32 = get_from_memory(node + 8);
                ok &= unsafe { call_vtable_1_u8(obj, PARTICIPANT_VTABLE_SAVE, file) };
                node = get_from_memory(node);
            }
        }

        // 4. Scenario manager save (vtable +0x24).
        let scen_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTSCENARIOMGR_RVA);
        ok &= unsafe { call_vtable_1_u8(scen_mgr, ZTSCENARIOMGR_VTABLE_SAVE, file) };

        // 5. Per-codename counter map (DAT_0063e260): count + in-order (string, i32) pairs.
        let counters = counter_map::entries();
        let size_ok = unsafe { write_u32(counters.len() as u32, file) };
        ok &= size_ok;
        if !ok {
            return false;
        }

        for (name, count) in &counters {
            if !unsafe { write_bytes_string(name, file) } {
                return false;
            }
            if !unsafe { write_u32(*count as u32, file) } {
                return false;
            }
        }

        true
    }

    /// `BFWorldMgr::load` (`0x0044f280`).
    pub fn load_world(&self, file: *const u32, version: u32) -> bool {
        let this_ptr = self as *const Self as u32;
        let mut index_guard = LoadFailureIndexGuard::new(this_ptr);

        // 1. 4-byte tag + BFMap::load (both run before checking).
        let tag_addr = zoo_base() + ENTITY_ID_COUNTER_RVA;
        let tag_ok = unsafe { read_bytes(tag_addr as *mut u8, 4, file) };
        let map_ok = crate::bfmap::persistence::load(this_ptr + BFWORLDMGR_BFMAP_OFFSET, file as *const u8);
        if !tag_ok || !map_ok {
            return false;
        }

        // 2. Entity count + per-entity type resolution, instantiation, load, and insertion.
        let Some(entity_count) = (unsafe { read_u32(file) }) else {
            return false;
        };

        for _ in 0..entity_count {
            let Some(class_bytes) = (unsafe { read_len_prefixed_bytes(file) }) else {
                return false;
            };
            let Some(type_bytes) = (unsafe { read_len_prefixed_bytes(file) }) else {
                return false;
            };
            let Some(subtype_bytes) = (unsafe { read_len_prefixed_bytes(file) }) else {
                return false;
            };

            let record_size = if version > 0x45 {
                let Some(sz) = (unsafe { read_u32(file) }) else {
                    return false;
                };
                sz
            } else {
                0
            };

            let s_class = VanillaString::from_bytes(&class_bytes);
            let s_type = VanillaString::from_bytes(&type_bytes);
            let s_subtype = VanillaString::from_bytes(&subtype_bytes);

            let mut found = PoolU32Vec::rvo_target();
            unsafe { call_find_types(this_ptr, &mut found, &s_class, &s_type, &s_subtype) };

            if found.as_slice().is_empty() {
                // Fallback: search ("building", "building", subtype).
                let s_building_1 = VanillaString::new("building");
                let s_building_2 = VanillaString::new("building");
                let mut fallback = PoolU32Vec::rvo_target();
                unsafe { call_find_types(this_ptr, &mut fallback, &s_building_1, &s_building_2, &s_subtype) };

                if fallback.as_slice().is_empty() {
                    if version > 0x45 {
                        if !unsafe { file_seek(file, record_size as i32, SEEK_CUR) } {
                            return false;
                        }
                        continue;
                    }
                    return false;
                }

                let entity_type = fallback.as_slice()[0];
                let entity = unsafe { call_create_entity(entity_type) };
                if entity == 0 || !unsafe { call_vtable_2_u8(entity, BFENTITY_VTABLE_LOAD, file, version) } {
                    if entity != 0 {
                        unsafe { delete_entity(entity) };
                    }
                    return false;
                }
                if !unsafe { call_vtable_1_u8(this_ptr, BFWORLDMGR_VTABLE_ADD_ENTITY, entity as *const u32) } {
                    unsafe { delete_entity(entity) };
                }
            } else {
                let entity_type = found.as_slice()[0];
                let entity = unsafe { call_create_entity(entity_type) };
                if entity == 0 || !unsafe { call_vtable_2_u8(entity, BFENTITY_VTABLE_LOAD, file, version) } {
                    if entity != 0 {
                        unsafe { delete_entity(entity) };
                    }
                    return false;
                }
                let ent_type: u32 = get_from_memory(entity + BFENTITY_TYPE_OFFSET);
                let is_transient: u8 = get_from_memory(ent_type + BFENTITYTYPE_IS_TRANSIENT_OFFSET);
                if is_transient == 0 {
                    if !unsafe { call_vtable_1_u8(this_ptr, BFWORLDMGR_VTABLE_ADD_ENTITY, entity as *const u32) } {
                        unsafe { delete_entity(entity) };
                    }
                } else {
                    unsafe { delete_entity(entity) };
                }
            }
        }

        // 3. BFUIMgr participant list.
        let mut part_ok = true;
        let part_head: u32 = get_from_memory(zoo_base() + PARTICIPANT_LIST_HEAD_RVA);
        if part_head != 0 {
            let mut node: u32 = get_from_memory(part_head);
            while node != part_head && node != 0 {
                let obj: u32 = get_from_memory(node + 8);
                part_ok &= unsafe { call_vtable_2_u8(obj, PARTICIPANT_VTABLE_LOAD, file, version) };
                node = get_from_memory(node);
            }
        }
        if !part_ok {
            return false;
        }

        // 4. Scenario manager load (vtable +0x28).
        let scen_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTSCENARIOMGR_RVA);
        if !unsafe { call_vtable_2_u8(scen_mgr, ZTSCENARIOMGR_VTABLE_LOAD, file, version) } {
            return false;
        }

        // 5. Per-codename counter map (DAT_0063e260).
        let Some(counter_count) = (unsafe { read_u32(file) }) else {
            return false;
        };
        counter_map::clear();

        for _ in 0..counter_count {
            let Some(key_bytes) = (unsafe { read_len_prefixed_bytes(file) }) else {
                return false;
            };
            let Some(val) = (unsafe { read_u32(file) }) else {
                return false;
            };
            if val != 0 {
                counter_map::set(&key_bytes, val as i32);
            }
        }

        // 6. Validate map tiles.
        crate::bfmap::sizing::validate_tiles(this_ptr + BFWORLDMGR_BFMAP_OFFSET);
        index_guard.succeeded = true;
        true
    }
}

impl ZTWorldMgr {
    /// `ZTWorldMgr::save` (`0x0047704c`), then OpenZT's trailer after everything vanilla reads.
    pub fn save_world(&self, file: *const u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if crate::atomic_save::live_support::take_forced_world_save_failure() {
            crate::atomic_save::note_world_save(file, false);
            return false;
        }
        let (ok, trailer) = save_trailer::collect(file as *const u8, || self.save_world_data(file));
        let saved = ok && trailer.is_none_or(|bytes| unsafe { write_bytes(bytes.as_ptr(), bytes.len() as u32, file) });
        crate::atomic_save::note_world_save(file, saved);
        saved
    }

    fn save_world_data(&self, file: *const u32) -> bool {
        let this_ptr = self as *const Self as u32;
        let hab_mgr = globals().zthabitatmgr_ptr() as *const u32;
        let show_mgr = globals().ztshowmgr_ptr() as *const u32;
        let game_mgr = globals().ztgamemgr_ptr() as u32;
        let thought_mgr = globals().ztthoughtmgr_ptr() as u32;
        let ai_mgr = globals().ztaimgr_ptr();
        let research_mgr = globals().ztresearchmgr_ptr() as u32;
        let award_mgr = (zoo_base() + GLOBAL_ZTAWARDMGR_RVA) as *const u32;
        let marketing_mgr = globals().ztmarketingmgr_ptr() as u32;

        let chain_ok = unsafe {
            ZTHABITATMGR_SAVE.hooked()(hab_mgr, file as *const i8)
                && ZTSHOWMGR_SAVE.hooked()(show_mgr, file as *const i8)
                && BFWORLDMGR_SAVE.hooked()(this_ptr as *const u32, file)
                && call_vtable_1_u8(game_mgr, ZTGAMEMGR_VTABLE_SAVE, file)
                && call_vtable_1_u8(thought_mgr, ZTTHOUGHTMGR_VTABLE_SAVE, file)
                && BFAIMGR_SAVE.hooked()(ai_mgr, file as *const i8)
                && call_vtable_1_u8(research_mgr, ZTRESEARCHMGR_VTABLE_SAVE, file)
                && ZTAWARDMGR_SAVE.hooked()(award_mgr, file as *const i8)
                && call_vtable_1_u8(marketing_mgr, ZTMARKETINGMGR_VTABLE_SAVE, file)
                && crate::ztcheat::save(file as *const i8)
        };

        // Vanilla ALWAYS writes +0x208 (ms remainder) and +0x204 (play seconds), even if the chain failed.
        let ms_ok = unsafe { write_u32(self.play_time_ms, file) };
        let sec_ok = unsafe { write_u32(self.play_time_seconds, file) };
        chain_ok && ms_ok && sec_ok
    }

    /// `ZTWorldMgr::load` (`0x00452e13`, ported from `.asm` for exact tail and version-gate fidelity).
    pub fn load_world(&self, file: *const u32, version: u32) -> bool {
        let this_ptr = self as *const Self as u32;
        let mut index_guard = LoadFailureIndexGuard::new(this_ptr);

        let mut ok = (unsafe { ZTWORLDMGR_INIT_BUILDING_MAP.hooked()() } & 1) != 0;
        if (7..=10).contains(&version) {
            let r1 = unsafe { read_u32(file) }.is_some();
            let r2 = unsafe { read_u32(file) }.is_some();
            let r3 = unsafe { read_u32(file) }.is_some();
            let r4 = unsafe { read_u32(file) }.is_some();
            ok = ok && r1 && r2 && r3 && r4;
        }

        let mapview = crate::bfuimgr::map_view() as *const u32;
        if !mapview.is_null() {
            unsafe { ZTMAPVIEW_CLEAR.hooked()(mapview) };
        }

        // Virtual call: this->clear() (vtable +0x4c).
        let vtable: u32 = get_from_memory(this_ptr);
        let clear_addr: u32 = get_from_memory(vtable + BFWORLDMGR_VTABLE_CLEAR);
        let clear_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32)>(clear_addr) };
        unsafe { clear_fn(this_ptr as *const u32) };

        let hab_mgr = globals().zthabitatmgr_ptr() as u32;
        ok &= unsafe { ZTHABITATMGR_LOAD.hooked()(hab_mgr as *const u32, file, version) };
        if !ok {
            return false;
        }

        if (11..0x1e).contains(&version) {
            let thought_mgr = globals().ztthoughtmgr_ptr() as u32;
            ok &= unsafe { call_vtable_2_u8(thought_mgr, ZTTHOUGHTMGR_VTABLE_LOAD, file, version) };
        }
        if !ok {
            return false;
        }

        if version > 0x60 {
            let show_mgr = globals().ztshowmgr_ptr() as *const u32;
            ok = unsafe { ZTSHOWMGR_LOAD.hooked()(show_mgr, file, version) };
        }

        let map_x: i32 = get_from_memory(hab_mgr + ZTHABITATMGR_MAP_SIZE_X_OFFSET);
        let map_y: i32 = get_from_memory(hab_mgr + ZTHABITATMGR_MAP_SIZE_Y_OFFSET);
        // Matches vanilla ZTWorldMgr::load (0x00452ea5): calls BFWorldMgr::setMapDimensions(this, map_x, map_y, 0).
        bfworldmgr_set_map_dimensions(this_ptr, map_x, map_y, false);
        globals().zthabitatmgr().create_world_habitat_from_fields();
        let megatile_mgr = globals().ztmegatilemgr_ptr() as *const u32;
        unsafe { ZTMEGATILEMGR_INIT.hooked()(megatile_mgr, map_x as u32, map_y as u32) };

        let base_ok = unsafe { BFWORLDMGR_LOAD.hooked()(this_ptr as *const u32, file, version) };
        ok &= base_ok;
        if !ok {
            return false;
        }

        unsafe { ZTHABITATMGR_NAME_LOADED_HABITATS.hooked()(hab_mgr as *const u32) };
        unsafe { ZTWORLDMGR_UPDATE_SHOW_ASSOCIATIONS.hooked()() };

        let game_mgr = globals().ztgamemgr_ptr() as u32;
        ok &= unsafe { call_vtable_2_u8(game_mgr, ZTGAMEMGR_VTABLE_LOAD, file, version) };
        if !ok {
            return false;
        }

        unsafe { ZTHABITATMGR_MARK_ZOO_EXTERIOR.hooked()(hab_mgr as *const u32) };

        if version < 0x1e {
            if version >= 0xb {
                let thought_mgr = globals().ztthoughtmgr_ptr() as *const u32;
                unsafe { ZTTHOUGHTMGR_POPULATE_THOUGHTS.hooked()(thought_mgr) };
            }
        } else {
            let thought_mgr = globals().ztthoughtmgr_ptr() as u32;
            ok &= unsafe { call_vtable_2_u8(thought_mgr, ZTTHOUGHTMGR_VTABLE_LOAD, file, version) };
            if ok && version > 0x22 {
                let ai_mgr = globals().ztaimgr_ptr();
                ok &= low_byte_bool(unsafe { BFAIMGR_LOAD.hooked()(ai_mgr, file as *const u8, version) });
                if ok {
                    let research_mgr = globals().ztresearchmgr_ptr() as u32;
                    ok &= unsafe { call_vtable_2_u8(research_mgr, ZTRESEARCHMGR_VTABLE_LOAD, file, version) };
                    if ok && version > 0x3a {
                        let award_mgr = (zoo_base() + GLOBAL_ZTAWARDMGR_RVA) as *const u32;
                        ok &= unsafe { ZTAWARDMGR_LOAD.hooked()(award_mgr, file, version) };
                        if ok {
                            if version > 0x3b {
                                let marketing_mgr = globals().ztmarketingmgr_ptr() as u32;
                                ok &= unsafe { call_vtable_2_u8(marketing_mgr, ZTMARKETINGMGR_VTABLE_LOAD, file, version) };
                            }
                            if ok && (0x59..=0x60).contains(&version) {
                                let show_mgr = globals().ztshowmgr_ptr() as *const u32;
                                ok = unsafe { ZTSHOWMGR_LOAD.hooked()(show_mgr, file, version) };
                            }
                        }
                    }
                }
            }
        }

        // Vanilla unconditionally calls ZTCheat::load before testing ok (ZTWorldMgr_load.asm .175).
        let cheat_ok = crate::ztcheat::load(file as *const u8, version);
        ok &= cheat_ok;
        if !ok {
            return false;
        }

        // Virtual call: this->initAfterLoad(version) (vtable +0x40).
        let vtable_after: u32 = get_from_memory(this_ptr);
        let init_after_addr: u32 = get_from_memory(vtable_after + BFWORLDMGR_VTABLE_INIT_AFTER_LOAD);
        let init_after_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> u8>(init_after_addr) };
        ok = unsafe { init_after_fn(this_ptr as *const u32, version) != 0 };
        if !ok {
            return false;
        }

        if version >= 0x3a {
            let mut ms_val = self.play_time_ms;
            let r1 = unsafe { read_bytes(&mut ms_val as *mut u32 as *mut u8, 4, file) };
            if r1 {
                write_live!(self, play_time_ms, ms_val);
            }
            let mut sec_val = self.play_time_seconds;
            let r2 = unsafe { read_bytes(&mut sec_val as *mut u32 as *mut u8, 4, file) };
            if r2 {
                write_live!(self, play_time_seconds, sec_val);
            }
            ok = ok && r1 && r2;
            if version < 0x43 {
                let r3 = unsafe { read_u32(file) }.is_some();
                ok = ok && r3;
            }
        }

        index_guard.succeeded = ok;
        ok
    }

    /// `ZTWorldMgr::initAfterLoad` (`0x004534e6`).
    pub fn init_after_load(&self, version: u32) -> bool {
        let this_ptr = self as *const Self as *const u32;
        let base_ok = low_byte_bool(unsafe { BFWORLDMGR_INIT_AFTER_LOAD.hooked()(this_ptr, version) });
        unsafe { prune_gawk_scenery() };
        crate::ztmaint::update_fence_list(true);
        let hab_mgr = globals().zthabitatmgr_ptr() as *const u32;
        unsafe { ZTHABITATMGR_RECALCULATE_CHARACTERISTICS.hooked()(hab_mgr) };
        let game_mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTGAMEMGR_RVA);
        if game_mgr == 0 {
            return false;
        }
        unsafe { ZOOSTATUS_RATING_CHECKS.hooked()((game_mgr + ZTGAMEMGR_ZOO_STATUS_OFFSET) as *const u32) };
        base_ok
    }

    /// `ZTWorldMgr::clear` (`0x004c6a77`).
    pub fn clear_world(&self) {
        let this_ptr = self as *const Self as *const u32;
        let task_pool = (zoo_base() + GLOBAL_ZTMAINTTASKPOOL_RVA) as *const c_void;
        unsafe { ZTMAINTTASKPOOL_CLEAR.hooked()(task_pool) };
        unsafe { BFWORLDMGR_CLEAR.hooked()(this_ptr) };
        let hab_mgr = globals().zthabitatmgr_ptr() as *const u32;
        unsafe { ZTHABITATMGR_CLEAR.hooked()(hab_mgr) };

        // Reset water_effects (+0x1f8) to 100 zeroed `{0u32, 0u32}` entries (800 bytes).
        let start = self.water_effects_start;
        let cap_end = self.water_effects_buffer_end;
        let cap_entries = cap_end.wrapping_sub(start) / WATER_EFFECT_ENTRY_SIZE;
        let needed_bytes = WATER_EFFECT_COUNT * WATER_EFFECT_ENTRY_SIZE;

        if start != 0 && cap_entries >= WATER_EFFECT_COUNT {
            unsafe { std::ptr::write_bytes(start as *mut u8, 0, needed_bytes as usize) };
            write_live!(self, water_effects_end, start + needed_bytes);
        } else {
            let new_buf = unsafe { POOL_ALLOCATE.original()(needed_bytes) } as u32;
            unsafe { std::ptr::write_bytes(new_buf as *mut u8, 0, needed_bytes as usize) };
            if start != 0 {
                let old_bytes = cap_entries * WATER_EFFECT_ENTRY_SIZE;
                unsafe { POOL_DEALLOCATE.original()(start as *const u32, old_bytes) };
            }
            write_live!(self, water_effects_start, new_buf);
            write_live!(self, water_effects_end, new_buf + needed_bytes);
            write_live!(self, water_effects_buffer_end, new_buf + needed_bytes);
        }

        // Clear ambient_effects (+0x20c) keeping its existing buffer.
        let amb_start = self.ambient_effects_start;
        write_live!(self, ambient_effects_end, amb_start);

        // Reset Rust-owned world stores.
        // Vanilla `clear` leaves the unlock map (`+0xa4`), the gawk list and the building lists alone:
        // the first is refilled by `initUnlockedEntities` (clearing it here would let `unlockEntity`
        // rewrite an already-unlocked id into the user INI in between), the other two are emptied
        // one entity at a time as `removeAllEntities` destroys each one.
        entity_id_index::clear(this_ptr as u32);
    }

    /// `ZTWorldMgr::loadTypes` (`0x004bf19a`).
    pub fn load_types(&self, load_resources: bool) -> bool {
        let mut ok = true;
        unsafe {
            call_null_startup();
            ok &= ZTITEM_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTFOODTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTPATHTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTFENCETYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTBUILDINGTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTANIMALTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTGUESTTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTSCENERYTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTSTAFFTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTAMBIENTTYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTRUBBLETYPE_LOAD_TYPE_MEMBERS.hooked()();
            call_null_startup();
            ok &= ZTTANKWALLTYPE_LOAD_TYPE_MEMBERS.hooked()();
            // Vanilla omits nullStartup before ZTTankFilterType::loadTypeMembers.
            ok &= ZTTANKFILTERTYPE_LOAD_TYPE_MEMBERS.hooked()();
        }

        if load_resources {
            let mut cur = self.base.entity_type_array_start;
            while cur != self.base.entity_type_array_end {
                let entity_type: u32 = get_from_memory(cur);
                let vtable: u32 = get_from_memory(entity_type);
                let func_addr: u32 = get_from_memory(vtable + BFENTITYTYPE_VTABLE_LOAD_RESOURCES);
                let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32)>(func_addr) };
                unsafe { f(entity_type as *const u32) };
                cur += 4;
            }
        }

        ok
    }

    /// `ZTWorldMgr::transToVer2` (`0x0060d478`).
    pub fn trans_to_ver2(&self, _entity_class: *const u32, entity_subtype: *const u32, _entity_codename: *const u32) {
        let subtype_bytes = vanilla_string::object_bytes(entity_subtype as u32);
        if let Some(replacement) = trans_to_ver2_replacement(&subtype_bytes) {
            assign_vanilla_string_bytes(entity_subtype as u32, replacement.as_bytes());
        }
    }

    /// `ZTWorldMgr::transToVer20` (`0x0060d58f`).
    pub fn trans_to_ver20(&self, entity_class: *const u32, entity_subtype: *const u32, entity_codename: *const u32) {
        let class_bytes = vanilla_string::object_bytes(entity_class as u32);
        if trans_to_ver20_matches(&class_bytes) {
            if entity_subtype != entity_codename {
                vanilla_string::assign(entity_subtype as u32, entity_codename as u32);
            }
            assign_vanilla_string_bytes(entity_codename as u32, b"f");
        }
    }
}

// ---------------------------------------------------------------------------
// Detours
// ---------------------------------------------------------------------------

/// `BFWorldMgr::setMapDimensions` (`0x004c85c0`): forwards to the embedded `BFMap` at `+0x8`.
pub(crate) fn bfworldmgr_set_map_dimensions(this: u32, width: i32, height: i32, compute: bool) {
    crate::bfmap::sizing::set_map_dimensions(this.wrapping_add(8), width, height, compute);
}

/// How often the game has loaded its types.
#[cfg(feature = "reimplementation-tests")]
pub(crate) static GAME_TYPE_LOADS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[detour_mod]
mod detours {
    use super::*;

    #[detour(BFWORLDMGR_SET_MAP_DIMENSIONS)]
    unsafe extern "thiscall" fn bfworldmgr_set_map_dimensions_detour(this: *const u32, width: i32, height: i32, compute: i8) {
        bfworldmgr_set_map_dimensions(this as u32, width, height, compute != 0);
    }

    #[detour(BFWORLDMGR_SAVE)]
    unsafe extern "thiscall" fn bfworldmgr_save(this: *const u32, file: *const u32) -> bool {
        let world = unsafe { ref_from_memory::<BFWorldMgr>(this) };
        world.save_world(file)
    }

    #[detour(BFWORLDMGR_LOAD)]
    unsafe extern "thiscall" fn bfworldmgr_load(this: *const u32, file: *const u32, version: u32) -> bool {
        let world = unsafe { ref_from_memory::<BFWorldMgr>(this) };
        world.load_world(file, version)
    }

    #[detour(ZTWORLDMGR_SAVE)]
    unsafe extern "thiscall" fn ztworldmgr_save(this: *const u32, file: *const u32) -> bool {
        let world = unsafe { ref_from_memory::<ZTWorldMgr>(this) };
        world.save_world(file)
    }

    #[detour(ZTWORLDMGR_LOAD)]
    unsafe extern "thiscall" fn ztworldmgr_load(this: *const u32, file: *const u32, version: u32) -> bool {
        let world = unsafe { ref_from_memory::<ZTWorldMgr>(this) };
        world.load_world(file, version)
    }

    #[detour(ZTWORLDMGR_INIT_AFTER_LOAD)]
    unsafe extern "thiscall" fn ztworldmgr_init_after_load(this: *const u32, version: u32) -> bool {
        let world = unsafe { ref_from_memory::<ZTWorldMgr>(this) };
        world.init_after_load(version)
    }

    #[detour(ZTWORLDMGR_CLEAR)]
    unsafe extern "thiscall" fn ztworldmgr_clear(this: *const u32) {
        let world = unsafe { ref_from_memory::<ZTWorldMgr>(this) };
        world.clear_world();
    }

    #[detour(ZTWORLDMGR_LOAD_TYPES)]
    unsafe extern "thiscall" fn ztworldmgr_load_types(this: *const u32, load_resources: bool) -> bool {
        let world = unsafe { ref_from_memory::<ZTWorldMgr>(this) };
        let loaded = world.load_types(load_resources);
        // Mods' scripts look up and change types, so they run once the game's own world has them.
        if this as u32 == crate::globals::globals().ztworldmgr_ptr() as u32 {
            #[cfg(feature = "reimplementation-tests")]
            GAME_TYPE_LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if cfg!(feature = "experimental") {
                crate::scripting::mod_scripts::run_queued();
            }
        }
        loaded
    }

    #[detour(ZTWORLDMGR_TRANS_TO_VER2)]
    unsafe extern "thiscall" fn ztworldmgr_trans_to_ver2(
        this: *const u32,
        entity_class: *const u32,
        entity_subtype: *const u32,
        entity_codename: *const u32,
    ) {
        let world = unsafe { ref_from_memory::<ZTWorldMgr>(this) };
        world.trans_to_ver2(entity_class, entity_subtype, entity_codename);
    }

    #[detour(ZTWORLDMGR_TRANS_TO_VER20)]
    unsafe extern "thiscall" fn ztworldmgr_trans_to_ver20(
        this: *const u32,
        entity_class: *const u32,
        entity_subtype: *const u32,
        entity_codename: *const u32,
    ) {
        let world = unsafe { ref_from_memory::<ZTWorldMgr>(this) };
        world.trans_to_ver20(entity_class, entity_subtype, entity_codename);
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![
            ("BFWorldMgr::save", BFWORLDMGR_SAVE_DETOUR.is_enabled()),
            ("BFWorldMgr::load", BFWORLDMGR_LOAD_DETOUR.is_enabled()),
            ("BFWorldMgr::setMapDimensions", BFWORLDMGR_SET_MAP_DIMENSIONS_DETOUR.is_enabled()),
            ("ZTWorldMgr::save", ZTWORLDMGR_SAVE_DETOUR.is_enabled()),
            ("ZTWorldMgr::load", ZTWORLDMGR_LOAD_DETOUR.is_enabled()),
            ("ZTWorldMgr::initAfterLoad", ZTWORLDMGR_INIT_AFTER_LOAD_DETOUR.is_enabled()),
            ("ZTWorldMgr::clear", ZTWORLDMGR_CLEAR_DETOUR.is_enabled()),
            ("ZTWorldMgr::loadTypes", ZTWORLDMGR_LOAD_TYPES_DETOUR.is_enabled()),
            ("ZTWorldMgr::transToVer2", ZTWORLDMGR_TRANS_TO_VER2_DETOUR.is_enabled()),
            ("ZTWorldMgr::transToVer20", ZTWORLDMGR_TRANS_TO_VER20_DETOUR.is_enabled()),
        ]
    }
}

pub fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise BFWorldMgr/ZTWorldMgr persistence_and_types detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::detour_status()
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trans_to_ver2_maps_plural_subtypes_only() {
        assert_eq!(trans_to_ver2_replacement(b"buildings"), Some("building"));
        assert_eq!(trans_to_ver2_replacement(b"others"), Some("other"));
        assert_eq!(trans_to_ver2_replacement(b"building"), None);
        assert_eq!(trans_to_ver2_replacement(b"other"), None);
        assert_eq!(trans_to_ver2_replacement(b"fences"), None);
        assert_eq!(trans_to_ver2_replacement(b""), None);
    }

    #[test]
    fn trans_to_ver20_matches_fences_only() {
        assert!(trans_to_ver20_matches(b"fences"));
        assert!(!trans_to_ver20_matches(b"fence"));
        assert!(!trans_to_ver20_matches(b"buildings"));
        assert!(!trans_to_ver20_matches(b""));
    }

    #[test]
    fn save_string_length_limit_matches_vanilla() {
        assert!(is_valid_save_string_len(0));
        assert!(is_valid_save_string_len(0x0fff));
        assert!(!is_valid_save_string_len(0x1000));
        assert!(!is_valid_save_string_len(u32::MAX));
    }

    #[test]
    fn entity_record_size_patching_arithmetic() {
        assert_eq!(compute_entity_record_size(100, 100), 0);
        assert_eq!(compute_entity_record_size(104, 256), 152);
        assert_eq!(compute_entity_record_size(0x7fff_fffc_i32, i32::MAX), 3);
        assert_eq!(compute_entity_record_size(i32::MAX, i32::MIN), 1);

        // Full placeholder + payload + seek-back patch sequence across consecutive records.
        let mut stream = vec![0xaa, 0xbb, 0xcc, 0xdd]; // preceding header bytes
        let (pos0, sz0, end0) = patch_record_size_in_buffer(&mut stream, &[]);
        assert_eq!((pos0, sz0, end0), (4, 0, 8));
        assert_eq!(&stream[4..8], &0u32.to_le_bytes());

        let (pos1, sz1, end1) = patch_record_size_in_buffer(&mut stream, &[1, 2, 3, 4, 5]);
        assert_eq!((pos1, sz1, end1), (8, 5, 17));
        assert_eq!(&stream[8..12], &5u32.to_le_bytes());
        assert_eq!(&stream[12..17], &[1, 2, 3, 4, 5]);
        assert_eq!(stream.len(), end1 as usize);
    }
}
