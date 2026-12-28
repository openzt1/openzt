//! The MSVC `std::string` operations and the `std::list<T>` operations vanilla instantiated over its small-block
//! freelists, ported so ported code and vanilla's own callers share one Rust implementation:
//!
//! - the pool deallocate clone `0x00401a2f` and the string/vector buffer release `0x004012ba`
//! - `std::string` ([`crate::vanilla_string`]): the range constructors `0x00401a94` / `0x00401cab` / `0x00401da8`, the
//!   copy constructor `0x0040495e`, the C-string constructor `0x0040505a`, the reserving constructors `0x00401d2d` (also vanilla's `vector<byte>(n)`) and
//!   `0x00404cf4`, `erase(first, last)` `0x00404b60`, `assign(first, last)` `0x00404c52` / `0x00406c55`,
//!   `assign(other)` `0x004ab456` and `append(first, last)` `0x004055f1` / `0x00405c1f` / `0x00405cc0` / `0x00405eff`
//! - `list<uint>` (`list<T*>`, any list of 12-byte nodes): constructor `0x0040143b`, destructor `0x0040f2f8`, `insert`
//!   `0x0040146c`, `erase(first, last)` `0x00412fb8`, `insert(position, first, last)` `0x004f323f`
//! - the 20-byte-node `insert` of a unit's path steps `0x00411013`, the 24-byte-node list constructor `0x00406db6` and
//!   the `list<ZTBuildingUpgrade>` (40-byte nodes) constructor `0x004bbec4`
//! - `_Tree::find` over unsigned keys `0x004031b1`, shared by every such `set` and `map`
//! - `pair<int, float>`'s constructor `0x00403192`, shared by every pair of two words
//!
//! Vanilla's `list<uint>::_Insert_range` (`0x0040fc5f`) and the shared constructor tail `0x0059c3b2` have no
//! `generated.rs` entry and no caller outside these functions; the loops are inlined here.
//!
//! The operations are the same for every element type that shares a node size, so a detour here changes every
//! vanilla class that uses these addresses. Nodes always come from and return to vanilla's own freelists
//! ([`crate::vanilla_pool`]).

use std::ffi::c_void;

use openzt_detour::generated::{
    msvc_std::COPY_BYTES_0X4049E2,
    msvc_std_basic_string::{
        APPEND_RANGE as STRING_APPEND, APPEND_RANGE_0X4055F1 as STRING_APPEND_4055F1, APPEND_RANGE_0X405CC0 as STRING_APPEND_405CC0, ASSIGN_0X4AB456 as STRING_ASSIGN,
        ASSIGN_RANGE as STRING_ASSIGN_RANGE, ASSIGN_RANGE_0X405C1F as STRING_APPEND_405C1F, ASSIGN_RANGE_0X406C55 as STRING_ASSIGN_RANGE_406C55,
        BASIC_STRING_0 as STRING_FREE_BUFFER, BASIC_STRING_1 as POOL_FREE, BASIC_STRING_2 as STRING_CTOR_401CAB,
        BASIC_STRING_3 as STRING_CTOR_401DA8, BASIC_STRING_4 as STRING_CTOR_RESERVED, BASIC_STRING_5 as STRING_CTOR_404D91,
        BASIC_STRING_RANGE as STRING_CTOR_RANGE,
        CONSTRUCT_CSTR_0X40505A as STRING_CTOR_CSTR, DEFAULT_CONSTRUCT_0X404D5E as STRING_CTOR_DEFAULT, ERASE_RANGE as STRING_ERASE,
        RESIZE_0X44F13A as STRING_RESIZE,
    },
    standalone::{ATOI, ATOL},
    msvc_std_list24::LIST24_CTOR,
    msvc_std_list_ivec3::INSERT_IVEC3 as LIST_PATH_STEP_INSERT,
    msvc_std_listbfpos::CLEAR_0X440AAA as LIST_PATH_STEP_CLEAR,
    msvc_std_list_ztbuildingupgrade::{
        ERASE_ZTBUILDING_UPGRADE as LIST_UPGRADE_ERASE, INSERT_ZTBUILDING_UPGRADE as LIST_UPGRADE_INSERT,
        LIST_ZTBUILDING_UPGRADE as LIST_UPGRADE_CTOR,
    },
    msvc_std_listbasic_string::DESTRUCTOR_0X5B0E55 as LIST_UPGRADE_DTOR,
    msvc_std_listuint::{
        ERASE as LIST_WORD_ERASE, INSERT as LIST_WORD_INSERT, INSERT_RANGE as LIST_WORD_INSERT_RANGE, LIST as LIST_WORD_DTOR,
        LIST_UINT_CTOR as LIST_WORD_CTOR,
    },
    msvc_std_pairint_float::PAIR as PAIR_CTOR,
    msvc_std_vectorbyte::VECTORBYTE as STRING_CTOR_BUFFER,
    uitext::SET_TEXT_0 as STRING_COPY_CTOR,
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    util::{get_from_memory, save_to_memory},
    vanilla_list::{self, LIST24_NODE_SIZE, PATH_STEP_NODE_SIZE, UPGRADE_NODE_SIZE, WORD_NODE_SIZE},
    vanilla_pool,
    vanilla_rbtree::rb_find,
    vanilla_string,
};

/// `_Tree::find(result, key)` (`0x004031b1`). It answers its output pointer in `EAX`, which every vanilla caller reads and
/// the `void` `generated.rs` entry does not say.
pub(crate) const TREE_FIND_WITH_RESULT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32, *const u32) -> *mut u32> = FunctionDef::new(0x0040_31b1);

/// `list<uint>::insert(position, value)`: links a node holding `*value` before `position`, writes it to `*result` and
/// returns `result`.
pub(crate) fn word_insert(result: u32, position: u32, value: u32) -> u32 {
    let node = vanilla_list::insert_before(WORD_NODE_SIZE, position, value, 1);
    save_to_memory(result, node);
    result
}

/// The 20-byte-node `insert` of a unit's path steps: the same as [`word_insert`] over three value words.
pub(crate) fn path_step_insert(result: u32, position: u32, value: u32) -> u32 {
    let node = vanilla_list::insert_before(PATH_STEP_NODE_SIZE, position, value, 3);
    save_to_memory(result, node);
    result
}

/// `list<BFPos>::clear()` (`0x00440aaa`): returns every 20-byte path-step node to the 24-byte freelist front to back
/// and leaves the sentinel self-linked.
pub(crate) fn path_step_clear(list_slot: u32) {
    let sentinel: u32 = get_from_memory(list_slot);
    vanilla_list::NodeList::path_steps(sentinel).clear();
}

/// `list<uint>::insert(position, first, last)`: inserts, in order, the value of every node of another list from
/// `first` up to, not including, `last`, each before `position`.
pub(crate) fn word_insert_range(position: u32, first: u32, last: u32) {
    let mut cursor = first;
    while cursor != last && cursor != 0 {
        vanilla_list::insert_before(WORD_NODE_SIZE, position, cursor + 8, 1);
        cursor = get_from_memory(cursor);
    }
}

/// `_Tree::find` over a tree with unsigned keys at `container`: writes the node holding `*key`, or the head (`end()`), to
/// `*result` and returns `result`.
pub(crate) fn tree_find(container: u32, result: u32, key: u32) -> u32 {
    let node = rb_find(container, get_from_memory(key)).unwrap_or_else(|| get_from_memory(container));
    save_to_memory(result, node);
    result
}

/// `pair<int, float>(first, second)`: copies the two words into `pair`, reading `second` after `first` is written.
pub(crate) fn construct_pair(pair: u32, first: u32, second: u32) -> u32 {
    save_to_memory(pair, get_from_memory::<u32>(first));
    save_to_memory(pair + 4, get_from_memory::<u32>(second));
    pair
}

/// `list<ZTBuildingUpgrade>::insert(result, position, value)` (`0x005902e7`): allocates a 40-byte node from vanilla's
/// pool freelist, copy-constructs the `ZTBuildingUpgrade` payload (name string + four words) into `node + 8`, links
/// `node` before `position`, writes `node` to `*result`, and returns `node`. Note: vanilla returns the output pointer
/// `result` in `EAX` (its one caller ignores it; `generated.rs` models the detour as returning `void`).
pub(crate) fn upgrade_insert(result: u32, position: u32, value: u32) -> u32 {
    let node = vanilla_pool::allocate_small(UPGRADE_NODE_SIZE);
    let payload = node + 8;
    save_to_memory(payload, 0u32);
    save_to_memory(payload + 4, 0u32);
    save_to_memory(payload + 8, 0u32);
    let name_begin: u32 = get_from_memory(value);
    let name_end: u32 = get_from_memory(value + 4);
    vanilla_string::construct_range(payload, name_begin, name_end);
    for word in 3..7 {
        save_to_memory(payload + word * 4, get_from_memory::<u32>(value + word * 4));
    }
    let previous: u32 = get_from_memory(position + 4);
    save_to_memory(node, position);
    save_to_memory(node + 4, previous);
    save_to_memory(previous, node);
    save_to_memory(position + 4, node);
    save_to_memory(result, node);
    node
}

/// `list<ZTBuildingUpgrade>::erase(result, node)` (`0x00594f83`): unlinks `node`, releases its name string buffer,
/// returns `node` to the 40-byte freelist, writes the successor to `*result`, and returns the successor. Note: vanilla
/// returns the output pointer `result` in `EAX` (its one caller ignores it; `generated.rs` models the detour as
/// returning `void`).
pub(crate) fn upgrade_erase(result: u32, node: u32) -> u32 {
    let next: u32 = get_from_memory(node);
    let previous: u32 = get_from_memory(node + 4);
    save_to_memory(previous, next);
    save_to_memory(next + 4, previous);
    vanilla_string::free_buffer(node + 8);
    vanilla_list::NodeList::sized(0, UPGRADE_NODE_SIZE).free_node(node);
    save_to_memory(result, next);
    next
}

/// `list<ZTBuildingUpgrade>::~list()` (`0x005b0e55`): releases every element's name string and returns every node and
/// the sentinel to the 40-byte freelist, leaving the list's sentinel pointer field untouched.
pub(crate) fn upgrade_destroy(list_slot: u32) {
    let sentinel: u32 = get_from_memory(list_slot);
    if sentinel == 0 {
        return;
    }
    let list = vanilla_list::NodeList::sized(sentinel, UPGRADE_NODE_SIZE);
    for node in list.nodes() {
        vanilla_string::free_buffer(node + 8);
        list.free_node(node);
    }
    save_to_memory(sentinel, sentinel);
    save_to_memory(sentinel + 4, sentinel);
    list.free_node(sentinel);
}

/// MSVC CRT `atol` (`0x00405199`) and `atoi` (`0x00405218`): skips C-locale whitespace (`0x09..=0x0d` and `0x20`),
/// takes an optional `-` or `+`, accumulates ASCII decimal digits with 32-bit wrapping arithmetic, and negates on `-`.
/// Stops at the first non-digit (including NUL).
pub(crate) fn c_atol(text: *const i8) -> i32 {
    let mut ptr = text as u32;
    loop {
        let b: u8 = get_from_memory(ptr);
        if b == b' ' || (0x09..=0x0d).contains(&b) {
            ptr = ptr.wrapping_add(1);
        } else {
            break;
        }
    }
    let first: u8 = get_from_memory(ptr);
    ptr = ptr.wrapping_add(1);
    let negative = first == b'-';
    let mut ch = if first == b'-' || first == b'+' {
        let next: u8 = get_from_memory(ptr);
        ptr = ptr.wrapping_add(1);
        next
    } else {
        first
    };
    let mut value: i32 = 0;
    while ch.is_ascii_digit() {
        value = value.wrapping_mul(10).wrapping_add(i32::from(ch - b'0'));
        ch = get_from_memory(ptr);
        ptr = ptr.wrapping_add(1);
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// `msvc_std::copy_bytes_0x4049e2` (`0x004049e2`): copies `(last - first)` bytes forward from `first` to `dst` when
/// `(last as i32).wrapping_sub(first as i32) > 0`, returning the updated `dst` pointer.
pub(crate) fn copy_bytes(first: u32, last: u32, mut dst: u32) -> u32 {
    let count = (last as i32).wrapping_sub(first as i32);
    if count > 0 {
        let mut src = first;
        for _ in 0..count {
            let byte: u8 = get_from_memory(src);
            save_to_memory(dst, byte);
            src = src.wrapping_add(1);
            dst = dst.wrapping_add(1);
        }
    }
    dst
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(POOL_FREE)]
    unsafe extern "stdcall" fn pool_free_detour(block: *const u32, size: u32) {
        vanilla_pool::free(block as u32, size);
    }

    #[detour(STRING_FREE_BUFFER)]
    unsafe extern "thiscall" fn string_free_buffer_detour(this: *const c_void) {
        vanilla_string::free_buffer(this as u32);
    }

    #[detour(STRING_CTOR_RANGE)]
    unsafe extern "thiscall" fn string_ctor_range_detour(this: *const c_void, first: *const u32, last: i32) {
        vanilla_string::construct_range(this as u32, first as u32, last as u32);
    }

    #[detour(STRING_CTOR_401CAB)]
    unsafe extern "thiscall" fn string_ctor_401cab_detour(this: *const c_void, first: *const u32, last: i32, _allocator: u32) {
        vanilla_string::construct_range(this as u32, first as u32, last as u32);
    }

    #[detour(STRING_CTOR_401DA8)]
    unsafe extern "thiscall" fn string_ctor_401da8_detour(this: *const c_void, first: *const u8, last: i32) {
        vanilla_string::construct_range(this as u32, first as u32, last as u32);
    }

    #[detour(STRING_CTOR_404D91)]
    unsafe extern "thiscall" fn string_ctor_404d91_detour(this: *const c_void, first: *const u8, last: i32, _allocator: u32) {
        vanilla_string::construct_range(this as u32, first as u32, last as u32);
    }

    #[detour(STRING_COPY_CTOR)]
    unsafe extern "thiscall" fn string_copy_ctor_detour(this: *const u32, source: i32) -> *const u32 {
        vanilla_string::construct_copy(this as u32, source as u32) as *const u32
    }

    #[detour(STRING_CTOR_CSTR)]
    unsafe extern "thiscall" fn string_ctor_cstr_detour(this: *const c_void, cstr: *const i8, _allocator: u32) -> *const u32 {
        vanilla_string::construct_cstr(this as u32, cstr as u32) as *const u32
    }

    #[detour(STRING_CTOR_DEFAULT)]
    unsafe extern "thiscall" fn string_ctor_default_detour(this: *const c_void) -> *const u32 {
        vanilla_string::construct_default(this as u32) as *const u32
    }

    #[detour(STRING_CTOR_BUFFER)]
    unsafe extern "thiscall" fn string_ctor_buffer_detour(this: *const u8, size: *const u32) {
        vanilla_string::construct_buffer(this as u32, size as u32);
    }

    #[detour(STRING_CTOR_RESERVED)]
    unsafe extern "thiscall" fn string_ctor_reserved_detour(this: *const c_void, _allocator: u32, size: *const u32) -> *const i32 {
        vanilla_string::construct_reserved(this as u32, size as u32) as *const i32
    }

    #[detour(STRING_ERASE)]
    unsafe extern "thiscall" fn string_erase_detour(this: *const c_void, first: *const u32, last: *const u32) -> *const u32 {
        vanilla_string::erase_range(this as u32, first as u32, last as u32) as *const u32
    }

    #[detour(STRING_RESIZE)]
    unsafe extern "thiscall" fn string_resize_detour(this: *const c_void, new_size: u32, fill: i8) {
        vanilla_string::resize(this as u32, new_size, fill as u8);
    }

    #[detour(ATOL)]
    unsafe extern "cdecl" fn atol_detour(text: *const i8) -> i32 {
        c_atol(text)
    }

    #[detour(ATOI)]
    unsafe extern "cdecl" fn atoi_detour(text: *const i8) -> i32 {
        c_atol(text)
    }

    #[detour(STRING_ASSIGN_RANGE)]
    unsafe extern "thiscall" fn string_assign_range_detour(this: *const c_void, first: *const u32, last: *const u8, _tag: *const u8) -> *const i32 {
        vanilla_string::assign_range(this as u32, first as u32, last as u32) as *const i32
    }

    #[detour(STRING_ASSIGN_RANGE_406C55)]
    unsafe extern "thiscall" fn string_assign_range_406c55_detour(this: *const c_void, first: *const u32, last: *const u32, _tag: u32) -> *const i32 {
        vanilla_string::assign_range(this as u32, first as u32, last as u32) as *const i32
    }

    #[detour(STRING_ASSIGN)]
    unsafe extern "thiscall" fn string_assign_detour(this: *const c_void, source: *const i32) -> *const i32 {
        vanilla_string::assign(this as u32, source as u32) as *const i32
    }

    #[detour(STRING_APPEND)]
    unsafe extern "thiscall" fn string_append_detour(this: *const c_void, first: *const u32, last: *const u32, _tag: u32) -> *const u32 {
        vanilla_string::append_range(this as u32, first as u32, last as u32) as *const u32
    }

    #[detour(STRING_APPEND_4055F1)]
    unsafe extern "thiscall" fn string_append_4055f1_detour(this: *const c_void, first: *const u32, last: *const u32, _tag: u32) -> *const u32 {
        vanilla_string::append_range(this as u32, first as u32, last as u32) as *const u32
    }

    #[detour(STRING_APPEND_405C1F)]
    unsafe extern "thiscall" fn string_append_405c1f_detour(this: *const c_void, first: *const u32, last: *const u32, _tag: u32) -> *const u32 {
        vanilla_string::append_range(this as u32, first as u32, last as u32) as *const u32
    }

    #[detour(STRING_APPEND_405CC0)]
    unsafe extern "thiscall" fn string_append_405cc0_detour(this: *const c_void, first: *const u8, last: *const u8, _tag: i32) -> *const i32 {
        vanilla_string::append_range(this as u32, first as u32, last as u32) as *const i32
    }

    #[detour(LIST_WORD_CTOR)]
    unsafe extern "thiscall" fn list_word_ctor_detour(this: *const c_void, _allocator: u32) -> *const u32 {
        vanilla_list::construct(this as u32, WORD_NODE_SIZE);
        this as *const u32
    }

    #[detour(LIST_WORD_DTOR)]
    unsafe extern "thiscall" fn list_word_dtor_detour(this: *const c_void) {
        vanilla_list::destroy(this as u32, WORD_NODE_SIZE);
    }

    #[detour(LIST_WORD_INSERT)]
    unsafe extern "stdcall" fn list_word_insert_detour(result: *const i32, position: i32, value: *const i32) -> *const i32 {
        word_insert(result as u32, position as u32, value as u32) as *const i32
    }

    #[detour(LIST_WORD_ERASE)]
    unsafe extern "thiscall" fn list_word_erase_detour(_this: *const c_void, result: *const i32, first: *const i32, last: *const i32) {
        save_to_memory(result as u32, vanilla_list::erase_range(WORD_NODE_SIZE, first as u32, last as u32));
    }

    #[detour(LIST_WORD_INSERT_RANGE)]
    unsafe extern "thiscall" fn list_word_insert_range_detour(_this: *const c_void, position: *const i32, first: *const i32, last: *const i32) {
        word_insert_range(position as u32, first as u32, last as u32);
    }

    #[detour(LIST_PATH_STEP_INSERT)]
    unsafe extern "stdcall" fn list_path_step_insert_detour(result: *const i32, position: i32, value: *const i32) -> *const i32 {
        path_step_insert(result as u32, position as u32, value as u32) as *const i32
    }

    #[detour(LIST_PATH_STEP_CLEAR)]
    unsafe extern "thiscall" fn list_path_step_clear_detour(this: *const c_void) {
        path_step_clear(this as u32);
    }

    #[detour(LIST24_CTOR)]
    unsafe extern "thiscall" fn list24_ctor_detour(this: *const u32, _allocator: u32) -> *const u32 {
        vanilla_list::construct(this as u32, LIST24_NODE_SIZE);
        this
    }

    #[detour(TREE_FIND_WITH_RESULT)]
    unsafe extern "thiscall" fn tree_find_detour(this: *const u32, result: *mut u32, key: *const u32) -> *mut u32 {
        tree_find(this as u32, result as u32, key as u32) as *mut u32
    }

    #[detour(PAIR_CTOR)]
    unsafe extern "thiscall" fn pair_ctor_detour(this: *const c_void, first: *const u32, second: *const u32) -> *const u32 {
        construct_pair(this as u32, first as u32, second as u32) as *const u32
    }

    #[detour(LIST_UPGRADE_CTOR)]
    unsafe extern "thiscall" fn list_upgrade_ctor_detour(this: *const u32, _allocator: *const c_void) -> *const u32 {
        vanilla_list::construct(this as u32, UPGRADE_NODE_SIZE);
        this
    }

    #[detour(LIST_UPGRADE_INSERT)]
    unsafe extern "stdcall" fn list_upgrade_insert_detour(result: *const i32, position: i32, value: *const u32) {
        upgrade_insert(result as u32, position as u32, value as u32);
    }

    #[detour(LIST_UPGRADE_ERASE)]
    unsafe extern "stdcall" fn list_upgrade_erase_detour(result: *const i32, node: *const i32) {
        upgrade_erase(result as u32, node as u32);
    }

    #[detour(LIST_UPGRADE_DTOR)]
    unsafe extern "thiscall" fn list_upgrade_dtor_detour(this: *const u32) {
        upgrade_destroy(this as u32);
    }

    #[detour(COPY_BYTES_0X4049E2)]
    unsafe extern "cdecl" fn copy_bytes_detour(first: *const u8, last: *const u8, dst: *const u8) -> *const u8 {
        copy_bytes(first as u32, last as u32, dst as u32) as *const u8
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise std container detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
