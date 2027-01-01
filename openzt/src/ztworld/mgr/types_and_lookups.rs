//! Stage 1 of `BFWorldMgr` + `ZTWorldMgr`: entity-type registry and entity/unit lookups.
//!
//! Covers all 10 Stage 1 `BFWorldMgr` methods:
//! - Types: `addType`, `getType`, `getDefaultType`, `findTypes`, `sortTypes`, `removeAllTypes`
//! - Lookups: `getEntity`, `getEntityReverse`, `getUnit`, `verifyEntity` (`VERIFY_ENTITY_0`)
//!
//! `bfworldmgr::VERIFY_ENTITY_1` (`0x005b66c4`) is a mislabeled cold-code fragment updating an
//! animal info panel (confirmed in Stage 0) and is intentionally not detoured.

use std::cmp::Ordering;
use std::ptr;

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfworldmgr::{
        ADD_TYPE, FIND_TYPES, GET_DEFAULT_TYPE, GET_ENTITY, GET_ENTITY_REVERSE, GET_TYPE, GET_UNIT, REMOVE_ALL_TYPES, SORT_TYPES,
        VERIFY_ENTITY_0,
    },
    poolalloc::{ALLOCATE as POOLALLOC_ALLOCATE, DEALLOCATE as POOLALLOC_DEALLOCATE},
};
use openzt_detour_macro::detour_mod;
use tracing::error;
use windows::Win32::Globalization::{CompareStringA, CSTR_GREATER_THAN, CSTR_LESS_THAN};

use crate::pool_vec::PoolVec;
use crate::util::{function_at, get_from_memory, ref_from_memory, save_to_memory};
use crate::vanilla_rbtree;
use crate::vanilla_vector;
use crate::write_live;

use super::stores::{entity_id_index, type_index};
use super::ztworldmgr::BFWorldMgr;

/// Offset of `BFWorldMgr::unit_map` (`std::map<u32, BFEntity*>`).
const UNIT_MAP_OFFSET: u32 = 0x8c;

/// Offset of `BFWorldMgr::entity_type_array` (`std::vector<BFEntityType*>`).
const ENTITY_TYPE_ARRAY_OFFSET: u32 = 0x98;

/// Offset of `BFEntity::id` (`i32`).
const BFENTITY_ID_OFFSET: u32 = crate::bfentity::ID;

/// Offset of `BFEntityType`'s default subtype `std::string` (passed as `param_4` by `getDefaultType`).
const BFENTITYTYPE_DEFAULT_SUBTYPE_OFFSET: u32 = 0x10;

/// Offset of `BFEntityType::type` (`std::string`, matched against `findTypes`'s `param_3`).
const BFENTITYTYPE_TYPE_STRING_OFFSET: u32 = 0x98;

/// Offset of `BFEntityType::subtype` (`std::string`, matched against `findTypes`'s `param_4`).
const BFENTITYTYPE_SUBTYPE_STRING_OFFSET: u32 = 0xa4;

/// `BFWorldMgr` vtable offsets.
const BFWORLDMGR_VTABLE_GET_TYPE: u32 = 0x0c;
const BFWORLDMGR_VTABLE_FIND_TYPES: u32 = 0x14;
const BFWORLDMGR_VTABLE_GET_UNIT: u32 = 0x2c;

/// `BFEntityType` vtable offsets.
const BFENTITYTYPE_VTABLE_SCALAR_DTOR: u32 = 0x0c;
const BFENTITYTYPE_VTABLE_LOAD_DATA: u32 = 0x10;
const BFENTITYTYPE_VTABLE_GET_CLASS: u32 = 0x14;
const BFENTITYTYPE_VTABLE_IS_CLASS: u32 = 0x18;
const BFENTITYTYPE_VTABLE_GET_NAME_ID: u32 = 0x20;

/// `LOCALE_USER_DEFAULT` (`0x0400`) passed by vanilla `BFEntityType::operator_lt` (`0x005fe2b5`).
const LOCALE_USER_DEFAULT: u32 = 0x400;

/// Compares two vanilla `std::string` objects (`{begin, end, cap_end}`) by raw byte content.
/// Mirrors `BFWorldMgr::findTypes`'s inlined length + `REPE CMPSB` comparison.
fn vanilla_string_eq(a_ptr: u32, b_ptr: u32) -> bool {
    let a_begin = get_from_memory::<u32>(a_ptr);
    let a_end = get_from_memory::<u32>(a_ptr + 4);
    let b_begin = get_from_memory::<u32>(b_ptr);
    let b_end = get_from_memory::<u32>(b_ptr + 4);

    let a_len = a_end.wrapping_sub(a_begin) as usize;
    let b_len = b_end.wrapping_sub(b_begin) as usize;
    if a_len != b_len {
        return false;
    }
    if a_len == 0 {
        return true;
    }
    let a_bytes = unsafe { std::slice::from_raw_parts(a_begin as *const u8, a_len) };
    let b_bytes = unsafe { std::slice::from_raw_parts(b_begin as *const u8, b_len) };
    a_bytes == b_bytes
}

/// Calls `BFEntityType` vtable `+0x0c`: scalar deleting destructor `~BFEntityType(flag)`.
unsafe fn vtable_entity_type_scalar_dtor(type_ptr: u32, delete_flag: u32) {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_SCALAR_DTOR);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32>(func) };
    unsafe { f(type_ptr as *const u32, delete_flag) };
}

/// Calls `BFEntityType` vtable `+0x10`: `loadData()`.
unsafe fn vtable_entity_type_load_data(type_ptr: u32) {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_LOAD_DATA);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32)>(func) };
    unsafe { f(type_ptr as *const u32) };
}

/// Calls `BFEntityType` vtable `+0x14`: `getClass() -> const std::string*`.
unsafe fn vtable_entity_type_get_class(type_ptr: u32) -> *const u32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> *const u32>(func) };
    unsafe { f(type_ptr as *const u32) }
}

/// Calls `BFEntityType` vtable `+0x18`: `isClass(const std::string*) -> bool`.
unsafe fn vtable_entity_type_is_class(type_ptr: u32, class_name: *const u32) -> bool {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_IS_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(func) };
    unsafe { f(type_ptr as *const u32, class_name) != 0 }
}

/// Calls `BFEntityType` vtable `+0x20`: `getNameId() -> i32`.
unsafe fn vtable_entity_type_get_name_id(type_ptr: u32) -> i32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_NAME_ID);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> i32>(func) };
    unsafe { f(type_ptr as *const u32) }
}

/// Returns the NUL-terminated prefix of `buf` as an `&[i8]` slice for `CompareStringA`.
fn cstr_i8_slice(buf: &[u8; 512]) -> &[i8] {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const i8, len) }
}

/// Introsort threshold in elements (`0x40` bytes / 4 bytes per pointer = 16), matching
/// `BFWorldMgr::sortTypes` (`0x00464ed9`) and `FUN_005feaff`.
const MSVC_INTROSORT_THRESHOLD: usize = 16;

/// Median-of-three selector matching the inlined SGI STL `__median` in `0x00464ed9` / `0x005feaff`.
fn median_of_three<T, F: FnMut(&T, &T) -> bool>(a: usize, b: usize, c: usize, slice: &[T], less: &mut F) -> usize {
    if less(&slice[a], &slice[b]) {
        if less(&slice[b], &slice[c]) {
            b
        } else if less(&slice[a], &slice[c]) {
            c
        } else {
            a
        }
    } else if less(&slice[a], &slice[c]) {
        a
    } else if less(&slice[b], &slice[c]) {
        c
    } else {
        b
    }
}

/// SGI STL `__adjust_heap` + `__push_heap` matching `FUN_006062a1` / `FUN_005fec7a` / `FUN_00600e6b`.
fn adjust_heap<T: Clone, F: FnMut(&T, &T) -> bool>(slice: &mut [T], mut hole: usize, len: usize, value: T, less: &mut F) {
    let top_index = hole;
    let mut second_child = 2 * hole + 2;
    while second_child < len {
        if less(&slice[second_child], &slice[second_child - 1]) {
            second_child -= 1;
        }
        slice[hole] = slice[second_child].clone();
        hole = second_child;
        second_child = 2 * (second_child + 1);
    }
    if second_child == len {
        slice[hole] = slice[second_child - 1].clone();
        hole = second_child - 1;
    }
    while hole > top_index {
        let parent = (hole - 1) / 2;
        if !less(&slice[parent], &value) {
            break;
        }
        slice[hole] = slice[parent].clone();
        hole = parent;
    }
    slice[hole] = value;
}

/// SGI STL `__make_heap` (`FUN_006062a1`) + `__sort_heap` (`FUN_005fec7a` / `FUN_00600e6b`).
fn heap_sort<T: Clone, F: FnMut(&T, &T) -> bool>(slice: &mut [T], less: &mut F) {
    let len = slice.len();
    if len < 2 {
        return;
    }
    let mut parent = (len - 2) / 2;
    loop {
        let value = slice[parent].clone();
        adjust_heap(slice, parent, len, value, less);
        if parent == 0 {
            break;
        }
        parent -= 1;
    }
    let mut end = len;
    while end > 1 {
        end -= 1;
        let value = slice[end].clone();
        slice[end] = slice[0].clone();
        adjust_heap(slice, 0, end, value, less);
    }
}

/// SGI STL `__introsort_loop` matching `0x00464ed9` and `FUN_005feaff`.
fn introsort_loop<T: Clone, F: FnMut(&T, &T) -> bool>(
    slice: &mut [T],
    first: usize,
    mut last: usize,
    mut depth_limit: usize,
    less: &mut F,
) {
    while last - first > MSVC_INTROSORT_THRESHOLD {
        if depth_limit == 0 {
            heap_sort(&mut slice[first..last], less);
            return;
        }
        depth_limit -= 1;
        let mid = first + (last - first) / 2;
        let pivot_idx = median_of_three(first, mid, last - 1, slice, less);
        let pivot = slice[pivot_idx].clone();

        // __unguarded_partition
        let mut i = first;
        let mut j = last;
        loop {
            while less(&slice[i], &pivot) {
                i += 1;
            }
            j -= 1;
            while less(&pivot, &slice[j]) {
                j -= 1;
            }
            if i >= j {
                break;
            }
            slice.swap(i, j);
            i += 1;
        }

        introsort_loop(slice, i, last, depth_limit, less);
        last = i;
    }
}

/// SGI STL `__unguarded_linear_insert` (`FUN_004ea6e5`).
fn unguarded_linear_insert<T: Clone, F: FnMut(&T, &T) -> bool>(slice: &mut [T], mut last: usize, less: &mut F) {
    let val = slice[last].clone();
    let mut next = last - 1;
    while less(&val, &slice[next]) {
        slice[last] = slice[next].clone();
        last = next;
        if next == 0 {
            break;
        }
        next -= 1;
    }
    slice[last] = val;
}

/// SGI STL `__insertion_sort` (`FUN_00429b8c` + `FUN_004b1d83` / `FUN_004ea6e5`).
fn insertion_sort<T: Clone, F: FnMut(&T, &T) -> bool>(slice: &mut [T], less: &mut F) {
    for i in 1..slice.len() {
        if less(&slice[i], &slice[0]) {
            slice[0..=i].rotate_right(1);
        } else {
            unguarded_linear_insert(slice, i, less);
        }
    }
}

/// Ports the SGI STL / STLport `std::sort` inlined into `BFWorldMgr::sortTypes` (`0x00464ed9`)
/// and its helpers (`FUN_005feaff`, `FUN_006062a1`, `FUN_005fec7a`, `FUN_00600e6b`,
/// `FUN_004ea6e5`, `FUN_00429b8c`), preserving exact tie-breaking pointer order.
pub(crate) fn msvc_introsort<T: Clone, F: FnMut(&T, &T) -> bool>(slice: &mut [T], mut less: F) {
    let len = slice.len();
    if len <= 1 {
        return;
    }
    let mut k = 0usize;
    let mut n = len;
    while n != 1 {
        n >>= 1;
        k += 1;
    }
    introsort_loop(slice, 0, len, k * 2, &mut less);
    if len > MSVC_INTROSORT_THRESHOLD {
        insertion_sort(&mut slice[..MSVC_INTROSORT_THRESHOLD], &mut less);
        for i in MSVC_INTROSORT_THRESHOLD..len {
            unguarded_linear_insert(slice, i, &mut less);
        }
    } else {
        insertion_sort(slice, &mut less);
    }
}

/// Compares two NUL-terminated display-name buffers with `CompareStringA(LOCALE_USER_DEFAULT, 0, ...)`,
/// matching `BFEntityType::operator_lt` (`0x005fe2b5`) / `entityTypeCompare` (`0x005fea92`).
fn compare_type_name_buffers(a: &[u8; 512], b: &[u8; 512]) -> Ordering {
    let cmp = unsafe { CompareStringA(LOCALE_USER_DEFAULT, 0, cstr_i8_slice(a), cstr_i8_slice(b)) };
    if cmp == CSTR_LESS_THAN {
        Ordering::Less
    } else if cmp == CSTR_GREATER_THAN {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

impl BFWorldMgr {
    /// Virtual dispatch to `BFWorldMgr::getType` (`vtable + 0x0c`).
    fn vtable_get_type(&self, id: i32) -> u32 {
        let this_ptr = self as *const Self as *const u32;
        let vtable = get_from_memory::<u32>(this_ptr as u32);
        let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_GET_TYPE);
        let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, i32) -> *const i32>(func) };
        unsafe { f(this_ptr, id) as u32 }
    }

    /// Virtual dispatch to `BFWorldMgr::findTypes` (`vtable + 0x14`).
    fn vtable_find_types(&self, out_vec: *const u32, class_name: *const u32, type_name: *const u32, subtype_name: u32) -> *const u32 {
        let this_ptr = self as *const Self as *const u32;
        let vtable = get_from_memory::<u32>(this_ptr as u32);
        let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_FIND_TYPES);
        let f = unsafe {
            function_at::<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, u32) -> *const u32>(func)
        };
        unsafe { f(this_ptr, out_vec, class_name, type_name, subtype_name) }
    }

    /// Virtual dispatch to `BFWorldMgr::getUnit` (`vtable + 0x2c`).
    fn vtable_get_unit(&self, id: i32) -> u32 {
        let this_ptr = self as *const Self as *const u32;
        let vtable = get_from_memory::<u32>(this_ptr as u32);
        let func = get_from_memory::<u32>(vtable + BFWORLDMGR_VTABLE_GET_UNIT);
        let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, i32) -> u32>(func) };
        unsafe { f(this_ptr, id) }
    }

    /// Ports `BFWorldMgr::addType` (`0x004be2bd`).
    pub fn add_type(&self, entity_type: *const u32) -> *const i32 {
        let type_ptr = entity_type as u32;
        if type_ptr == 0 {
            return ptr::null();
        }
        unsafe { vtable_entity_type_load_data(type_ptr) };

        let world_addr = self as *const Self as u32;
        let vec_ptr = world_addr + ENTITY_TYPE_ARRAY_OFFSET;
        let old_start = get_from_memory::<u32>(vec_ptr);
        let old_end = get_from_memory::<u32>(vec_ptr + 4);
        vanilla_vector::push_word(vec_ptr, type_ptr, |old_begin, old_bytes| {
            if old_begin != 0 {
                unsafe { POOLALLOC_DEALLOCATE.original()(old_begin as *const u32, old_bytes) };
            }
        });
        let new_start = get_from_memory::<u32>(vec_ptr);
        let new_end = get_from_memory::<u32>(vec_ptr + 4);
        let name_id = unsafe { vtable_entity_type_get_name_id(type_ptr) };
        type_index::record_add(world_addr, old_start, old_end, new_start, new_end, type_ptr, name_id);

        // Vanilla calls `getClass()` after pushing and discards the return value.
        unsafe { vtable_entity_type_get_class(type_ptr) };
        type_ptr as *const i32
    }

    /// Ports `BFWorldMgr::getType` (`0x00410d48`).
    pub fn get_type(&self, id: i32) -> *const i32 {
        let start = self.entity_type_array_start;
        let end = self.entity_type_array_end;
        if start == end {
            return ptr::null();
        }
        let world_addr = self as *const Self as u32;
        // A hit is re-checked against the type's live name id, and a miss falls back to the scan, so
        // a stale index can only cost time, never return a wrong or missing type.
        if let Some(hit) = type_index::lookup(world_addr, start, end, id)
            && hit != 0
            && unsafe { vtable_entity_type_get_name_id(hit) } == id
        {
            return hit as *const i32;
        }
        let mut cursor = start;
        while cursor != end {
            let type_ptr = get_from_memory::<u32>(cursor);
            if type_ptr != 0 && unsafe { vtable_entity_type_get_name_id(type_ptr) } == id {
                return type_ptr as *const i32;
            }
            cursor += 4;
        }
        ptr::null()
    }

    /// Ports `BFWorldMgr::getDefaultType` (`0x0046e532`).
    pub fn get_default_type(&self, id: i32) -> i32 {
        let type_ptr = self.vtable_get_type(id);
        if type_ptr == 0 {
            return 0;
        }
        let class_name = unsafe { vtable_entity_type_get_class(type_ptr) };
        let type_name = (type_ptr + BFENTITYTYPE_TYPE_STRING_OFFSET) as *const u32;
        let default_subtype = type_ptr + BFENTITYTYPE_DEFAULT_SUBTYPE_OFFSET;

        let mut results = PoolVec::sized(4);
        self.vtable_find_types(results.out_pointer() as *const u32, class_name, type_name, default_subtype);
        if !results.is_empty() {
            get_from_memory::<i32>(results.begin())
        } else {
            0
        }
    }

    /// Collects matching `BFEntityType*` pointers for `find_types` without touching `PoolAlloc`.
    fn collect_matching_types(&self, class_name: *const u32, type_name: *const u32, subtype_name: u32) -> Vec<u32> {
        let mut matches = Vec::new();
        let mut cursor = self.entity_type_array_start;
        while cursor != self.entity_type_array_end {
            let type_ptr = get_from_memory::<u32>(cursor);
            let class_ok = class_name.is_null() || unsafe { vtable_entity_type_is_class(type_ptr, class_name) };
            if class_ok {
                let type_ok = type_name.is_null() || vanilla_string_eq(type_name as u32, type_ptr + BFENTITYTYPE_TYPE_STRING_OFFSET);
                if type_ok {
                    let subtype_ok =
                        subtype_name == 0 || vanilla_string_eq(subtype_name, type_ptr + BFENTITYTYPE_SUBTYPE_STRING_OFFSET);
                    if subtype_ok {
                        matches.push(type_ptr);
                    }
                }
            }
            cursor += 4;
        }
        matches
    }

    /// Ports `BFWorldMgr::findTypes` (`0x004aa240`).
    ///
    /// Constructs the RVO `std::vector<BFEntityType*>` at `out_vec` with a `PoolAlloc`-backed buffer
    /// of exact capacity `matches.len() * 4` (or `{0, 0, 0}` when empty), matching vanilla's copy-out.
    pub fn find_types(
        &self,
        out_vec: *const u32,
        class_name: *const u32,
        type_name: *const u32,
        subtype_name: u32,
    ) -> *const u32 {
        let matches = self.collect_matching_types(class_name, type_name, subtype_name);
        let out_addr = out_vec as u32;
        if matches.is_empty() {
            save_to_memory(out_addr, 0u32);
            save_to_memory(out_addr + 4, 0u32);
            save_to_memory(out_addr + 8, 0u32);
        } else {
            let byte_len = (matches.len() as u32) * 4;
            let buf = unsafe { POOLALLOC_ALLOCATE.original()(byte_len) } as u32;
            if buf != 0 {
                for (i, &ptr) in matches.iter().enumerate() {
                    save_to_memory(buf + (i as u32) * 4, ptr);
                }
            }
            save_to_memory(out_addr, buf);
            save_to_memory(out_addr + 4, buf.wrapping_add(byte_len));
            save_to_memory(out_addr + 8, buf.wrapping_add(byte_len));
        }
        out_vec
    }

    /// Ports `BFWorldMgr::sortTypes` (`0x00464ed9`).
    ///
    /// Sorts `entity_type_array` in place by localized display name (`BFApp::loadString` on each
    /// type's `getNameId()`, ordered by `CompareStringA(LOCALE_USER_DEFAULT, 0, ...)`), matching
    /// `entityTypeCompare` (`0x005fea92`) / `BFEntityType::operator_lt` (`0x005fe2b5`).
    /// Uses `msvc_introsort` so ties preserve vanilla's exact pointer order while still loading
    /// each display string once into a zero-filled 512-byte buffer.
    pub fn sort_types(&self) {
        let start = self.entity_type_array_start;
        let end = self.entity_type_array_end;
        let byte_len = end.wrapping_sub(start);
        if byte_len <= 4 {
            return;
        }
        let count = (byte_len / 4) as usize;
        let app = crate::leaf_queries::app() as *const u32;

        let mut names: Vec<[u8; 512]> = Vec::with_capacity(count);
        let mut entries: Vec<(u32, i32, usize)> = Vec::with_capacity(count);
        for i in 0..count {
            let type_ptr = get_from_memory::<u32>(start + (i as u32) * 4);
            let name_id = unsafe { vtable_entity_type_get_name_id(type_ptr) };
            let mut buf = [0u8; 512];
            unsafe { LOAD_STRING.hooked()(app, name_id as u32 as *const u32, buf.as_mut_ptr()) };
            names.push(buf);
            entries.push((type_ptr, name_id, i));
        }

        msvc_introsort(&mut entries, |a, b| compare_type_name_buffers(&names[a.2], &names[b.2]) == Ordering::Less);

        for (i, &(type_ptr, _, _)) in entries.iter().enumerate() {
            save_to_memory(start + (i as u32) * 4, type_ptr);
        }
        let world_addr = self as *const Self as u32;
        type_index::rebuild_from_pairs(
            world_addr,
            start,
            end,
            entries.into_iter().map(|(type_ptr, name_id, _)| (name_id, type_ptr)),
        );
    }

    /// Ports `BFWorldMgr::removeAllTypes` (`0x0050072b`).
    ///
    /// Invokes each non-null type's scalar deleting destructor (`vtable + 0x0c`, flag `1`),
    /// nulls its slot, and resets `entity_type_array_end` to `entity_type_array_start` without
    /// freeing the backing vector buffer.
    pub fn remove_all_types(&self) {
        let mut cursor = self.entity_type_array_start;
        while cursor != self.entity_type_array_end {
            let type_ptr = get_from_memory::<u32>(cursor);
            if type_ptr != 0 {
                unsafe { vtable_entity_type_scalar_dtor(type_ptr, 1) };
                save_to_memory(cursor, 0u32);
            }
            cursor += 4;
        }
        write_live!(self, entity_type_array_end, self.entity_type_array_start);
        type_index::clear(self as *const Self as u32);
    }

    /// Whether an index answer is still consistent with the entity's own id. `0` (indexed and absent)
    /// has nothing to check; the index's bounds and endpoint check covers that case. A stale hit
    /// returns `false` so the caller falls back to the linear scan.
    fn entity_hit_is_current(hit: u32, id: i32) -> bool {
        hit == 0 || get_from_memory::<i32>(hit + BFENTITY_ID_OFFSET) == id
    }

    /// Forward linear scan of `entity_array` for the first entity with `id`.
    fn linear_scan_entity(&self, id: i32) -> u32 {
        let mut cursor = self.entity_array_start;
        let end = self.entity_array_end;
        while cursor != end {
            let entity_ptr = get_from_memory::<u32>(cursor);
            if entity_ptr != 0 && get_from_memory::<i32>(entity_ptr + BFENTITY_ID_OFFSET) == id {
                return entity_ptr;
            }
            cursor += 4;
        }
        0
    }

    /// Reverse linear scan of `entity_array` for the last entity with `id`.
    fn linear_scan_entity_reverse(&self, id: i32) -> u32 {
        let start = self.entity_array_start;
        let mut cursor = self.entity_array_end;
        while cursor != start {
            cursor -= 4;
            let entity_ptr = get_from_memory::<u32>(cursor);
            if entity_ptr != 0 && get_from_memory::<i32>(entity_ptr + BFENTITY_ID_OFFSET) == id {
                return entity_ptr;
            }
        }
        0
    }

    /// Ports `BFWorldMgr::getEntity` (`0x0041176c`).
    pub fn get_entity(&self, id: i32, check_units: bool) -> i32 {
        if check_units {
            let unit = self.vtable_get_unit(id);
            if unit != 0 {
                return unit as i32;
            }
        }
        let start = self.entity_array_start;
        let end = self.entity_array_end;
        if start == end {
            return 0;
        }
        let world_addr = self as *const Self as u32;
        if let Some(hit) = entity_id_index::lookup_first(world_addr, start, end, id as u32)
            && Self::entity_hit_is_current(hit, id)
        {
            #[cfg(debug_assertions)]
            {
                let scanned = self.linear_scan_entity(id);
                debug_assert_eq!(
                    hit, scanned,
                    "entity_id_index::lookup_first diverged from linear scan for world={world_addr:#x} id={id}"
                );
            }
            return hit as i32;
        }
        self.linear_scan_entity(id) as i32
    }

    /// Ports `BFWorldMgr::getEntityReverse` (`0x00505348`).
    pub fn get_entity_reverse(&self, id: i32, check_units: bool) -> u32 {
        if check_units {
            let unit = self.vtable_get_unit(id);
            if unit != 0 {
                return unit;
            }
        }
        let start = self.entity_array_start;
        let end = self.entity_array_end;
        if start == end {
            return 0;
        }
        let world_addr = self as *const Self as u32;
        if let Some(hit) = entity_id_index::lookup_last(world_addr, start, end, id as u32)
            && Self::entity_hit_is_current(hit, id)
        {
            #[cfg(debug_assertions)]
            {
                let scanned = self.linear_scan_entity_reverse(id);
                debug_assert_eq!(
                    hit, scanned,
                    "entity_id_index::lookup_last diverged from linear scan for world={world_addr:#x} id={id}"
                );
            }
            return hit;
        }
        self.linear_scan_entity_reverse(id)
    }

    /// Ports `BFWorldMgr::getUnit` (`0x00411797`).
    pub fn get_unit(&self, id: i32) -> u32 {
        if self.unit_map_head == 0 {
            return 0;
        }
        let container = (self as *const Self as u32) + UNIT_MAP_OFFSET;
        match vanilla_rbtree::rb_find(container, id as u32) {
            Some(node) => get_from_memory::<u32>(node + 0x14),
            None => 0,
        }
    }

    /// Ports `BFWorldMgr::verifyEntity` (`0x00443ffa`, `VERIFY_ENTITY_0`).
    pub fn verify_entity(&self, entity: *const u32) -> u8 {
        let target = entity as u32;
        if target == 0 {
            return 0;
        }
        let mut cursor = self.entity_array_start;
        let end = self.entity_array_end;
        while cursor != end {
            let entity_ptr = get_from_memory::<u32>(cursor);
            if entity_ptr != 0 && entity_ptr == target {
                return 1;
            }
            cursor += 4;
        }
        0
    }
}

#[detour_mod]
mod bfworldmgr_types_and_lookups_detours {
    use super::*;

    #[detour(ADD_TYPE)]
    unsafe extern "thiscall" fn add_type(this: *const u32, entity_type: *const u32) -> *const i32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.add_type(entity_type)
    }

    #[detour(GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32, id: i32) -> *const i32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.get_type(id)
    }

    #[detour(GET_DEFAULT_TYPE)]
    unsafe extern "thiscall" fn get_default_type(this: *const u32, id: i32) -> i32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.get_default_type(id)
    }

    #[detour(FIND_TYPES)]
    unsafe extern "thiscall" fn find_types(
        this: *const u32,
        out_vec: *const u32,
        class_name: *const u32,
        type_name: *const u32,
        subtype_name: u32,
    ) -> *const u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.find_types(out_vec, class_name, type_name, subtype_name)
    }

    #[detour(SORT_TYPES)]
    unsafe extern "thiscall" fn sort_types(this: *const u32) {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.sort_types()
    }

    #[detour(REMOVE_ALL_TYPES)]
    unsafe extern "thiscall" fn remove_all_types(this: *const u32) {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.remove_all_types()
    }

    #[detour(GET_ENTITY)]
    unsafe extern "thiscall" fn get_entity(this: *const u32, id: i32, check_units: bool) -> i32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.get_entity(id, check_units)
    }

    #[detour(GET_ENTITY_REVERSE)]
    unsafe extern "thiscall" fn get_entity_reverse(this: *const u32, id: i32, check_units: bool) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.get_entity_reverse(id, check_units)
    }

    #[detour(GET_UNIT)]
    unsafe extern "thiscall" fn get_unit(this: *const u32, id: i32) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.get_unit(id)
    }

    #[detour(VERIFY_ENTITY_0)]
    unsafe extern "thiscall" fn verify_entity(this: *const u32, entity: *const u32) -> u8 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.verify_entity(entity)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![
            ("BFWorldMgr::addType", ADD_TYPE_DETOUR.is_enabled()),
            ("BFWorldMgr::getType", GET_TYPE_DETOUR.is_enabled()),
            ("BFWorldMgr::getDefaultType", GET_DEFAULT_TYPE_DETOUR.is_enabled()),
            ("BFWorldMgr::findTypes", FIND_TYPES_DETOUR.is_enabled()),
            ("BFWorldMgr::sortTypes", SORT_TYPES_DETOUR.is_enabled()),
            ("BFWorldMgr::removeAllTypes", REMOVE_ALL_TYPES_DETOUR.is_enabled()),
            ("BFWorldMgr::getEntity", GET_ENTITY_DETOUR.is_enabled()),
            ("BFWorldMgr::getEntityReverse", GET_ENTITY_REVERSE_DETOUR.is_enabled()),
            ("BFWorldMgr::getUnit", GET_UNIT_DETOUR.is_enabled()),
            ("BFWorldMgr::verifyEntity", VERIFY_ENTITY_0_DETOUR.is_enabled()),
        ]
    }
}

pub(crate) fn init_detours() {
    if let Err(e) = unsafe { bfworldmgr_types_and_lookups_detours::init_detours() } {
        error!("Failed to initialise BFWorldMgr types/lookups detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    bfworldmgr_types_and_lookups_detours::detour_status()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::ffi::CStr;

    thread_local! {
        static LOAD_DATA_CALLS: Cell<u32> = const { Cell::new(0) };
        static GET_CLASS_CALLS: Cell<u32> = const { Cell::new(0) };
        static DTOR_CALLS: Cell<u32> = const { Cell::new(0) };
        static LAST_DTOR_FLAG: Cell<u32> = const { Cell::new(0) };
    }

    #[repr(C)]
    struct FakeEntity {
        _pad: [u8; BFENTITY_ID_OFFSET as usize],
        id: i32,
    }

    impl FakeEntity {
        fn new(id: i32) -> Self {
            Self {
                _pad: [0u8; BFENTITY_ID_OFFSET as usize],
                id,
            }
        }
    }

    #[repr(C)]
    struct FakeVanillaString {
        begin: u32,
        end: u32,
        cap_end: u32,
    }

    impl FakeVanillaString {
        fn from_bytes(bytes: &[u8]) -> Self {
            if bytes.is_empty() {
                Self {
                    begin: 0,
                    end: 0,
                    cap_end: 0,
                }
            } else {
                let start = bytes.as_ptr() as u32;
                let end = start + bytes.len() as u32;
                Self {
                    begin: start,
                    end,
                    cap_end: end,
                }
            }
        }
    }

    #[repr(C)]
    struct FakeEntityType {
        vtable: u32,
        _pad_0x04: [u8; 0x0c],
        default_subtype: FakeVanillaString,
        _pad_0x1c: [u8; 0x7c],
        type_str: FakeVanillaString,
        subtype_str: FakeVanillaString,
        name_id: i32,
        class_cstr: *const u8,
    }

    const _: () = assert!(std::mem::offset_of!(FakeEntityType, default_subtype) == BFENTITYTYPE_DEFAULT_SUBTYPE_OFFSET as usize);
    const _: () = assert!(std::mem::offset_of!(FakeEntityType, type_str) == BFENTITYTYPE_TYPE_STRING_OFFSET as usize);
    const _: () = assert!(std::mem::offset_of!(FakeEntityType, subtype_str) == BFENTITYTYPE_SUBTYPE_STRING_OFFSET as usize);

    unsafe extern "thiscall" fn fake_dtor(_this: *const u32, flag: u32) -> *const u32 {
        DTOR_CALLS.with(|c| c.set(c.get() + 1));
        LAST_DTOR_FLAG.with(|f| f.set(flag));
        ptr::null()
    }

    unsafe extern "thiscall" fn fake_load_data(_this: *const u32) {
        LOAD_DATA_CALLS.with(|c| c.set(c.get() + 1));
    }

    unsafe extern "thiscall" fn fake_get_class(this: *const u32) -> *const u8 {
        GET_CLASS_CALLS.with(|c| c.set(c.get() + 1));
        unsafe { (*(this as *const FakeEntityType)).class_cstr }
    }

    unsafe extern "thiscall" fn fake_is_class(this: *const u32, class_name: *const u32) -> u8 {
        let ours = unsafe { CStr::from_ptr((*(this as *const FakeEntityType)).class_cstr as *const i8) };
        let wanted = unsafe { CStr::from_ptr(class_name as *const i8) };
        u8::from(ours == wanted)
    }

    unsafe extern "thiscall" fn fake_get_name_id(this: *const u32) -> i32 {
        unsafe { (*(this as *const FakeEntityType)).name_id }
    }

    fn fake_entity_type_vtable() -> [u32; 9] {
        [
            0,
            0,
            0,
            fake_dtor as *const () as u32,
            fake_load_data as *const () as u32,
            fake_get_class as *const () as u32,
            fake_is_class as *const () as u32,
            0,
            fake_get_name_id as *const () as u32,
        ]
    }

    unsafe extern "thiscall" fn fake_world_get_unit(this: *const u32, id: i32) -> u32 {
        unsafe { ref_from_memory::<BFWorldMgr>(this) }.get_unit(id)
    }

    fn fake_world_vtable() -> [u32; 12] {
        let mut vt = [0u32; 12];
        vt[(BFWORLDMGR_VTABLE_GET_UNIT / 4) as usize] = fake_world_get_unit as *const () as u32;
        vt
    }

    fn make_empty_world(vtable: &[u32; 12]) -> BFWorldMgr {
        let mut world: BFWorldMgr = unsafe { std::mem::zeroed() };
        world.vtable = vtable.as_ptr() as u32;
        world
    }

    #[test]
    fn verify_entity_checks_membership_and_nulls() {
        let vt = fake_world_vtable();
        let mut world = make_empty_world(&vt);
        let e1 = FakeEntity::new(10);
        let e2 = FakeEntity::new(20);
        let e3 = FakeEntity::new(30);
        let arr = [0u32, &e1 as *const _ as u32, &e2 as *const _ as u32];
        world.entity_array_start = arr.as_ptr() as u32;
        world.entity_array_end = unsafe { arr.as_ptr().add(arr.len()) as u32 };
        world.entity_array_buffer_end = world.entity_array_end;

        assert_eq!(world.verify_entity(ptr::null()), 0);
        assert_eq!(world.verify_entity(&e1 as *const _ as *const u32), 1);
        assert_eq!(world.verify_entity(&e2 as *const _ as *const u32), 1);
        assert_eq!(world.verify_entity(&e3 as *const _ as *const u32), 0);
    }

    #[test]
    fn get_entity_and_reverse_handle_duplicates_and_unit_map() {
        let vt = fake_world_vtable();
        let mut world = make_empty_world(&vt);
        let e_first = FakeEntity::new(42);
        let e_second = FakeEntity::new(42);
        let e_unit = FakeEntity::new(42);
        let arr = [0u32, &e_first as *const _ as u32, &e_second as *const _ as u32];
        world.entity_array_start = arr.as_ptr() as u32;
        world.entity_array_end = unsafe { arr.as_ptr().add(arr.len()) as u32 };
        world.entity_array_buffer_end = world.entity_array_end;

        // Without unit map entry: get_entity finds first, get_entity_reverse finds last.
        assert_eq!(world.get_entity(42, false), &e_first as *const _ as i32);
        assert_eq!(world.get_entity_reverse(42, false), &e_second as *const _ as u32);
        assert_eq!(world.get_entity(999, false), 0);
        assert_eq!(world.get_entity_reverse(999, false), 0);

        // Build a minimal 1-node RB-tree for unit_map: key=42 -> &e_unit.
        #[repr(C)]
        struct RbNode {
            color: u32,
            parent: u32,
            left: u32,
            right: u32,
            key: u32,
            value: u32,
        }
        let mut head = RbNode {
            color: 0,
            parent: 0,
            left: 0,
            right: 0,
            key: 0,
            value: 0,
        };
        let node = RbNode {
            color: 1,
            parent: &head as *const _ as u32,
            left: 0,
            right: 0,
            key: 42,
            value: &e_unit as *const _ as u32,
        };
        head.parent = &node as *const _ as u32;
        head.left = &node as *const _ as u32;
        head.right = &node as *const _ as u32;
        world.unit_map_head = &head as *const _ as u32;
        world.unit_map_size = 1;

        assert_eq!(world.get_unit(42), &e_unit as *const _ as u32);
        assert_eq!(world.get_unit(43), 0);
        assert_eq!(world.get_entity(42, true), &e_unit as *const _ as i32);
        assert_eq!(world.get_entity_reverse(42, true), &e_unit as *const _ as u32);
        // check_units = false bypasses the unit map.
        assert_eq!(world.get_entity(42, false), &e_first as *const _ as i32);
        assert_eq!(world.get_entity_reverse(42, false), &e_second as *const _ as u32);
    }

    #[test]
    fn get_type_find_types_add_type_and_remove_all_types() {
        let vt = fake_world_vtable();
        let type_vt = fake_entity_type_vtable();
        let mut world = make_empty_world(&vt);

        let animal_class = b"animal\0";
        let building_class = b"building\0";
        let type_a = FakeEntityType {
            vtable: type_vt.as_ptr() as u32,
            _pad_0x04: [0; 0x0c],
            default_subtype: FakeVanillaString::from_bytes(b"m"),
            _pad_0x1c: [0; 0x7c],
            type_str: FakeVanillaString::from_bytes(b"lion"),
            subtype_str: FakeVanillaString::from_bytes(b"m"),
            name_id: 5001,
            class_cstr: animal_class.as_ptr(),
        };
        let type_b = FakeEntityType {
            vtable: type_vt.as_ptr() as u32,
            _pad_0x04: [0; 0x0c],
            default_subtype: FakeVanillaString::from_bytes(b"m"),
            _pad_0x1c: [0; 0x7c],
            type_str: FakeVanillaString::from_bytes(b"lion"),
            subtype_str: FakeVanillaString::from_bytes(b"f"),
            name_id: 5002,
            class_cstr: animal_class.as_ptr(),
        };
        let type_c = FakeEntityType {
            vtable: type_vt.as_ptr() as u32,
            _pad_0x04: [0; 0x0c],
            default_subtype: FakeVanillaString::from_bytes(b""),
            _pad_0x1c: [0; 0x7c],
            type_str: FakeVanillaString::from_bytes(b"burger"),
            subtype_str: FakeVanillaString::from_bytes(b""),
            name_id: 6001,
            class_cstr: building_class.as_ptr(),
        };

        // Pre-allocate vector storage with capacity 4 so add_type never touches PoolAlloc.
        let mut storage = [0u32; 4];
        world.entity_type_array_start = storage.as_mut_ptr() as u32;
        world.entity_type_array_end = world.entity_type_array_start;
        world.entity_type_array_buffer_end = unsafe { storage.as_mut_ptr().add(4) as u32 };

        LOAD_DATA_CALLS.with(|c| c.set(0));
        GET_CLASS_CALLS.with(|c| c.set(0));

        assert!(world.add_type(ptr::null()).is_null());
        assert_eq!(world.add_type(&type_a as *const _ as *const u32), &type_a as *const _ as *const i32);
        assert_eq!(world.add_type(&type_b as *const _ as *const u32), &type_b as *const _ as *const i32);
        assert_eq!(world.add_type(&type_c as *const _ as *const u32), &type_c as *const _ as *const i32);
        assert_eq!(LOAD_DATA_CALLS.with(|c| c.get()), 3);
        assert_eq!(GET_CLASS_CALLS.with(|c| c.get()), 3);

        // get_type
        assert_eq!(world.get_type(5001), &type_a as *const _ as *const i32);
        assert_eq!(world.get_type(6001), &type_c as *const _ as *const i32);
        assert!(world.get_type(9999).is_null());

        // collect_matching_types
        let lion_str = FakeVanillaString::from_bytes(b"lion");
        let f_str = FakeVanillaString::from_bytes(b"f");
        assert_eq!(world.collect_matching_types(ptr::null(), ptr::null(), 0).len(), 3);
        assert_eq!(
            world.collect_matching_types(animal_class.as_ptr() as *const u32, ptr::null(), 0),
            vec![&type_a as *const _ as u32, &type_b as *const _ as u32]
        );
        assert_eq!(
            world.collect_matching_types(
                animal_class.as_ptr() as *const u32,
                &lion_str as *const _ as *const u32,
                &f_str as *const _ as u32
            ),
            vec![&type_b as *const _ as u32]
        );

        // remove_all_types
        DTOR_CALLS.with(|c| c.set(0));
        LAST_DTOR_FLAG.with(|f| f.set(0));
        world.remove_all_types();
        assert_eq!(DTOR_CALLS.with(|c| c.get()), 3);
        assert_eq!(LAST_DTOR_FLAG.with(|f| f.get()), 1);
        assert_eq!(world.entity_type_array_end, world.entity_type_array_start);
        assert_eq!(storage[0..3], [0, 0, 0]);
    }

    #[test]
    fn msvc_introsort_handles_empty_short_long_all_equal_and_heap_fallback() {
        let mut empty: Vec<i32> = vec![];
        msvc_introsort(&mut empty, |a, b| a < b);
        assert!(empty.is_empty());

        let mut single = vec![7];
        msvc_introsort(&mut single, |a, b| a < b);
        assert_eq!(single, vec![7]);

        // Short (< 16) with ties: insertion sort is stable.
        let mut short: Vec<(u32, usize)> = [2, 0, 1, 0, 2, 1, 0, 3, 1, 2, 3, 0]
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, i))
            .collect();
        msvc_introsort(&mut short, |a, b| a.0 < b.0);
        assert!(short.windows(2).all(|w| w[0].0 <= w[1].0));
        assert_eq!(
            short.iter().filter(|x| x.0 == 0).map(|x| x.1).collect::<Vec<_>>(),
            vec![1, 3, 6, 11]
        );

        // Long (>= 40) with ties: sorted by key and preserves exact multiset.
        let mut long: Vec<(usize, usize)> = (0..64).map(|i| ((i * 7 + (i / 3)) % 5, i)).collect();
        msvc_introsort(&mut long, |a, b| a.0 < b.0);
        assert!(long.windows(2).all(|w| w[0].0 <= w[1].0));
        let mut tags: Vec<usize> = long.iter().map(|x| x.1).collect();
        tags.sort_unstable();
        assert_eq!(tags, (0..64).collect::<Vec<_>>());

        // Direct heap_sort check (exercises depth_limit == 0 fallback).
        let mut heap_input: Vec<i32> = (0..40).map(|i| (i * 13 + 7) % 11).collect();
        let mut expected = heap_input.clone();
        expected.sort();
        heap_sort(&mut heap_input, &mut |a, b| a < b);
        assert_eq!(heap_input, expected);
    }
}
