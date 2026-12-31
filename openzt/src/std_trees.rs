//! The MSVC red-black `_Tree` (`std::map`/`std::set`) constructors, clears and destructors vanilla instantiated per node
//! size, ported so ported code and vanilla's own callers share one Rust implementation:
//!
//! - constructors: `0x00401e21` and `0x004b3805` (32-byte nodes, `BFConfigFile`'s tree), `0x00404b91`
//!   (`map<int,float>`), `0x004466d9` (the habitat suitability map), `0x004ab23b` (the head node of a 40-byte-node tree)
//! - `clear`: `0x00503875` (20-byte nodes), `0x0040f5bb` (36-byte nodes)
//! - destructors: `0x004f21c8` (20-byte nodes), `0x0044616d` (the habitat suitability map)
//! - `map<int, T>` with 4-byte values: `operator[]` `0x0040199b` and the hinted `insert` `0x0040a01d`
//! - the habitat suitability map's `operator[]` `0x004470e7` and `operator=` `0x00446370`
//! - `ZTHabitat`'s own suitability map: the head allocation `0x0044df16`, `clear` `0x00458f8e` and the head release
//!   `0x00458ecf`
//! - `map<T*, V>::operator[]` with a 16-byte value `0x004159cf` (36-byte nodes, `ZTHabitat`'s escape cache)
//!
//! The subtree erase helpers under them (`0x005038cc`, `0x004b4212`, `0x0041ed13`, `0x0041ed28`, `0x00402576`,
//! `0x004024f6`) have no `generated.rs` entry: [`crate::vanilla_rbtree`]'s erase is the Rust form of all of them.
//! Neither do the helpers under the insert and assignment: the hinted, unique and positional inserts `0x00409fa1`
//! (with its tail `0x005c0bd8`), `0x005a188c` and `0x0040a0cd`, the pair constructor `0x004030f0`, the insert rebalance
//! `0x00403035`, the iterator decrement `0x00403103`, the rotations `0x00403347` / `0x0040338e`, and the suitability
//! map's node copy `0x00446c4d` and subtree copy `0x0058cb06`. [`crate::vanilla_rbtree`]'s insert and copy cover them.
//!
//! The 36-byte-node `operator[]` is the only caller of the insert at `0x004a44e3`, which is left in vanilla so that the
//! `operator[]` trampoline stays vanilla throughout. The helpers under it (the hinted insert `0x004a457b` with its tail
//! `0x005c8199`, the unique insert `0x00605f37`, the positional insert `0x004a4649`, the node constructors `0x004a471b`
//! and `0x00606274`) are [`crate::vanilla_rbtree`]'s insert.
//!
//! The suitability map's `operator[]` inserts through `0x00446ab3`, which vanilla's habitat suitability getters also call
//! and which is left in vanilla so that the `operator[]` trampoline stays vanilla throughout. The helpers under it (the
//! hinted insert `0x004469e5` with its tail `0x005c809f`, the unique insert `0x00605d94`, the positional insert
//! `0x00446b73`, the node constructors `0x0058c8f5` and `0x00606252`, the iterator copy `0x0040100d`) are
//! [`crate::vanilla_rbtree`]'s insert.
//!
//! An address here serves every class whose map or set has that node size. Nodes come from and return to vanilla's own
//! allocator. A container is `{head, size, comparator byte}`; vanilla's layout is described in
//! [`crate::vanilla_rbtree`].

use std::ffi::c_void;

use openzt_detour::generated::{
    bftile_bfmap_tree::BFMAP_TREE,
    msvc_std::{DISTANCE_TREE_ITER_0X4018F7, DISTANCE_TREE_ITER_THUNK_0X42790D},
    msvc_std_map_string_word::INSERT_0X40ACB3 as MAP_STRING_WORD_INSERT,
    msvc_std_mapbasic_string_bfscenarioinfo::MAP as TREE80_CTOR,
    msvc_std_mapint_float::{OPERATOR_INDEX as INT_MAP_INDEX, TREE as INT_FLOAT_MAP_CTOR},
    msvc_std_mapint_habitatsuitability::{
        OPERATOR_ASSIGN as SUITABILITY_MAP_ASSIGN, OPERATOR_INDEX as SUITABILITY_MAP_INDEX, TREE as SUITABILITY_MAP_CTOR, TREE_DTOR as SUITABILITY_MAP_DTOR,
    },
    msvc_std_mapint_int::TREE_CTOR as TREE24_DEFAULT_CTOR,
    msvc_std_setptr::INSERT_0X5B355E as SET_PTR_INSERT,
    msvc_std_tree20::{CLEAR_1 as TREE20_CLEAR, DESTROY as TREE20_DESTROY},
    msvc_std_tree24::{CLEAR_0X4024C3 as TREE24_CLEAR, TREE24_CTOR as TREE24_BASE_CTOR},
    msvc_std_tree32::{TREE32_CTOR as TREE32_BASE_CTOR, TREE32_DEFAULT_0X4B3805 as TREE32_DEFAULT_CTOR, TREE32_FLAG as TREE32_CTOR},
    msvc_std_tree36::{CLEAR as TREE36_CLEAR, OPERATOR_INDEX as TREE36_INDEX},
    msvc_std_tree40::TREE40_CTOR,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    zthabitat::{
        SPECIES_SUITABILITY_CACHE_ALLOC as SUITABILITY_CACHE_ALLOC, SPECIES_SUITABILITY_CACHE_CLEAR as SUITABILITY_CACHE_CLEAR,
        SPECIES_SUITABILITY_CACHE_DTOR as SUITABILITY_CACHE_DTOR,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{
        rb_increment, rb_int_map_find_or_insert, rb_int_map_insert, rb_int_map_insert_words, rb_map_copy_tree, rb_map_insert_words,
        rb_set_insert_by, rb_string_map_find, rb_string_map_find_or_insert_with, rb_string_map_lower_bound, rb_tree_clear, rb_tree_destroy,
        MAP_NODE_SIZE, SET_NODE_SIZE, STRING_MAP_NODE_SIZE, STRING_MAP_VALUE, STRING_SET_NODE_SIZE,
    },
    vanilla_string,
};

pub(crate) const TREE20_NODE_SIZE: u32 = SET_NODE_SIZE;
pub(crate) const INT_FLOAT_NODE_SIZE: u32 = MAP_NODE_SIZE;
pub(crate) const TREE32_NODE_SIZE: u32 = 0x20;
pub(crate) const TREE36_NODE_SIZE: u32 = 0x24;
pub(crate) const TREE40_NODE_SIZE: u32 = 0x28;
pub(crate) const TREE48_NODE_SIZE: u32 = 0x30;
pub(crate) const TREE80_NODE_SIZE: u32 = 0x50;
pub(crate) const SUITABILITY_NODE_SIZE: u32 = 0x84;

/// `map<int, T>::insert(hint, pair)`. It answers its result pointer in `EAX`, which callers dereference.
pub(crate) use openzt_detour::generated::msvc_std_mapint_float::INSERT as INT_MAP_INSERT;

/// `map<string, T>::find(key)` (`0x00401b9f`). It writes the matching node (or `head` when absent) into `out` and
/// returns `out` in `EAX`, which the `void` `generated.rs` entry does not say.
pub(crate) use openzt_detour::generated::standalone::FIND_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_FRCQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q33STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING21_GENERIC_ITERATOR0;

/// `map<string, T>::lower_bound(key)` (`0x00407216`). It writes the first node with key `>= key` (or `head` when
/// every key is smaller) into `out` and returns `out` in `EAX`, which the `void` `generated.rs` entry does not say.
pub(crate) use openzt_detour::generated::ai_cls_0x404fd6::TREE_LOWER_BOUND_0X407216;

/// `map<string, u32>::insert(hint, pair)` (`0x004527c8`). It writes the resulting node pointer into `out` and returns
/// `out` in `EAX`, which callers dereference and the `void` `generated.rs` entry does not say.
pub(crate) use openzt_detour::generated::ai_cls_0x404fd6::TREE_INSERT_HINT_0X4527C8;

/// `set<string>::insert(key)` (`0x00607ab7`). Writes `{node, inserted_byte}` into `out` and returns `out` in `EAX`,
/// which the `void` `generated.rs` entry does not say.
pub(crate) use openzt_detour::generated::msvc_std_setstring::INSERT_0X607AB7;

/// `tree::end()` / `list::end()` / `iterator_assign` (`0x00401000`): copies `*this` into `*out` and returns `out` in
/// `EAX`, which callers dereference and the `void` `generated.rs` entry does not say.
pub(crate) use openzt_detour::generated::msvc_std_tree::ITERATOR_ASSIGN;

/// `list::begin()` / `iterator_deref` (`0x004017d8`): copies `**this` into `*out` and returns `out` in `EAX`, which
/// callers dereference and the `void` `generated.rs` entry does not say.
pub(crate) use openzt_detour::generated::msvc_std_tree::ITERATOR_DEREF;

/// `tree::begin()` (`0x00404a67`, named `msvc_std_listuint::BEGIN` in `generated.rs`): copies `*(*this + 8)`
/// (`head->left`) into `*out` and returns `out` in `EAX`, which callers dereference and the `void` `generated.rs`
/// entry does not say.
pub(crate) use openzt_detour::generated::msvc_std_listuint::BEGIN as TREE_BEGIN;

/// `msvc_std::tree24::tree24_ctor` (`0x00404fd6`): `_Rb_tree_base` constructor allocating only the
/// 24-byte sentinel node from `PoolAlloc` and storing it at `*container`. Returns `container`.
pub(crate) fn construct_tree24_base(container: u32) -> u32 {
    save_to_memory(container, 0u32);
    let head = vanilla_pool::allocate_small(MAP_NODE_SIZE);
    save_to_memory(container, head);
    container
}

/// `msvc_std::map<int, int>::Tree_CTOR` (`0x004beef1`): an empty 24-byte-node tree whose comparator byte is the top
/// byte of `container` (from vanilla's uninitialized stack slot after `PUSH ECX`).
pub(crate) fn construct_tree24_default(container: u32) {
    save_to_memory(container, 0u32);
    attach_head(container, vanilla_pool::allocate_small(MAP_NODE_SIZE), (container >> 24) as u8);
}

/// `msvc_std::map<basic_string, BFScenarioInfo>::map` (`0x00525e40`, named `MAPIF_ASSIGN` in `generated.rs`):
/// an empty 80-byte-node red-black tree with `comparator`.
pub(crate) fn construct_tree80(container: u32, comparator: u8) {
    save_to_memory(container, 0u32);
    attach_head(container, vanilla_pool::allocate_small(TREE80_NODE_SIZE), comparator);
}

/// `msvc_std::tree32::tree32_CTOR` (`0x00409a84`): `_Rb_tree_base` constructor allocating only the
/// 32-byte sentinel node from `PoolAlloc` and storing it at `*container`. Returns `container`.
pub(crate) fn construct_tree32_base(container: u32) -> u32 {
    save_to_memory(container, 0u32);
    let head = vanilla_pool::allocate_small(TREE32_NODE_SIZE);
    save_to_memory(container, head);
    container
}

/// `map<string, T>::find(key)` at `0x00401b9f`: returns the matching node address, or `head` when absent.
pub(crate) fn string_map_find(container: u32, key_string: u32) -> u32 {
    let begin: u32 = get_from_memory(key_string);
    let end: u32 = get_from_memory(key_string + 4);
    let bytes: &[u8] = if begin == 0 || end <= begin {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }
    };
    rb_string_map_find(container, bytes).unwrap_or_else(|| get_from_memory(container))
}

/// `map<string, T>::lower_bound(key)` at `0x00407216`: returns the first node whose key is `>= key`, or `head`.
pub(crate) fn string_map_lower_bound(container: u32, key_string: u32) -> u32 {
    let begin: u32 = get_from_memory(key_string);
    let end: u32 = get_from_memory(key_string + 4);
    let bytes: &[u8] = if begin == 0 || end <= begin {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }
    };
    rb_string_map_lower_bound(container, bytes)
}

/// Inserts a copy of the `{string, u32}` pair at `pair` into the `0x20`-byte-node tree at `container` if its key is
/// not yet present, returning `(node, inserted)`.
fn string_word_map_find_or_insert(container: u32, pair: u32) -> (u32, bool) {
    let begin: u32 = get_from_memory(pair);
    let end: u32 = get_from_memory(pair + 4);
    let bytes: &[u8] = if begin == 0 || end <= begin {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }
    };
    rb_string_map_find_or_insert_with(container, bytes, STRING_MAP_NODE_SIZE, |node| {
        vanilla_string::construct_copy(node + 0x10, pair);
        save_to_memory(node + STRING_MAP_VALUE, get_from_memory::<u32>(pair + 0x0c));
    })
}

/// `map<string, u32>::insert(pair<string, u32>)` (`0x0040acb3`): inserts a copy of the `{string, u32}` pair at `pair`
/// if its key is not yet in the `0x20`-byte-node tree at `container`, writes `{node, inserted_byte}` into `out`, and
/// returns `out`.
pub(crate) fn string_word_map_insert(container: u32, out: u32, pair: u32) -> u32 {
    let (node, inserted) = string_word_map_find_or_insert(container, pair);
    save_to_memory(out, node);
    save_to_memory(out + 4, u8::from(inserted));
    out
}

/// `map<string, u32>::insert(hint, pair<string, u32>)` (`0x004527c8`): returns the existing or newly inserted node
/// address for `pair`'s key.
pub(crate) fn string_word_map_insert_hint(container: u32, pair: u32) -> u32 {
    string_word_map_find_or_insert(container, pair).0
}

/// `set<string>::insert(key)` (`0x00607ab7`, covering `0x006085ce`): inserts a copy of the `std::string` at
/// `key_string` into the `0x1c`-byte-node set at `container` if absent, writes `{node, inserted_byte}` into `out`,
/// and returns `out`.
pub(crate) fn string_set_insert(container: u32, out: u32, key_string: u32) -> u32 {
    let begin: u32 = get_from_memory(key_string);
    let end: u32 = get_from_memory(key_string + 4);
    let bytes: &[u8] = if begin == 0 || end <= begin {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }
    };
    let (node, inserted) = rb_string_map_find_or_insert_with(container, bytes, STRING_SET_NODE_SIZE, |node| {
        vanilla_string::construct_copy(node + 0x10, key_string);
    });
    save_to_memory(out, node);
    save_to_memory(out + 4, u8::from(inserted));
    out
}

/// `set<ptr>::insert(key)` (`0x005b355e`, covering `0x00404f5f`): inserts `key` into the 20-byte-node set at
/// `container` if absent, writes `{node, inserted_byte}` into `out`, and returns `out`.
pub(crate) fn ptr_set_insert(container: u32, out: u32, key: u32) -> u32 {
    let (node, inserted) = rb_set_insert_by(container, key, &|a, b| a < b);
    save_to_memory(out, node);
    save_to_memory(out + 4, u8::from(inserted));
    out
}

/// `0x00401000` (`msvc_std_tree::ITERATOR_ASSIGN`): copies `*this` into `*out` and returns `out`.
pub(crate) fn tree_iterator_assign(this: u32, out: u32) -> u32 {
    save_to_memory(out, get_from_memory::<u32>(this));
    out
}

/// `0x004017d8` (`msvc_std_tree::ITERATOR_DEREF`): copies `**this` into `*out` and returns `out`.
pub(crate) fn tree_iterator_deref(this: u32, out: u32) -> u32 {
    let head: u32 = get_from_memory(this);
    save_to_memory(out, get_from_memory::<u32>(head));
    out
}

/// `0x00404a67` (`msvc_std_listuint::BEGIN`, really `tree::begin()`): copies `*(*this + 8)` into `*out` and returns
/// `out`.
pub(crate) fn tree_begin(this: u32, out: u32) -> u32 {
    let head: u32 = get_from_memory(this);
    save_to_memory(out, get_from_memory::<u32>(head + 8));
    out
}

/// `std::distance(first, last, n)` over red-black tree iterators (`0x004018f7`, thunk `0x0042790d`): adds the number
/// of in-order steps from `first` to `last` into the `i32` at `out_count`.
pub(crate) fn tree_iter_distance(mut first: u32, last: u32, out_count: u32) {
    while first != last {
        first = rb_increment(first);
        save_to_memory(out_count, get_from_memory::<i32>(out_count).wrapping_add(1));
    }
}

/// Makes `container` an empty tree headed by `head`: a red head with no root whose leftmost and rightmost links point
/// back at itself.
fn attach_head(container: u32, head: u32, comparator: u8) {
    save_to_memory(container, head);
    save_to_memory(container + 4, 0u32);
    save_to_memory(container + 8, comparator);
    save_to_memory(head, 0u8);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
}

/// An empty tree of 24-byte nodes with the given comparator byte, as the constructor at `0x00404fd6` and the inlined
/// copies of it leave a container.
pub(crate) fn construct_tree24(container: u32, comparator: u8) {
    attach_head(container, vanilla_pool::allocate_small(MAP_NODE_SIZE), comparator);
}

/// The constructor at `0x00401e21`: an empty tree of 32-byte nodes with the given comparator byte.
pub(crate) fn construct_tree32(container: u32, comparator: u8) {
    attach_head(container, vanilla_pool::allocate_small(TREE32_NODE_SIZE), comparator);
}

/// The constructor at `0x004b3805`. Its comparator byte is whatever vanilla's stack slot holds, which is the top byte of
/// the container's own address.
pub(crate) fn construct_tree32_default(container: u32) {
    construct_tree32(container, (container >> 24) as u8);
}

/// `map<int, float>`'s constructor (`0x00404b91`).
pub(crate) fn construct_int_float_map(container: u32, comparator: u8) {
    attach_head(container, vanilla_pool::allocate_small(INT_FLOAT_NODE_SIZE), comparator);
}

/// The habitat suitability map's constructor (`0x004466d9`); its head is too large for the pool.
pub(crate) fn construct_suitability_map(container: u32, comparator: u8) {
    alloc_suitability_head(container);
    attach_head(container, get_from_memory(container), comparator);
}

/// `0x0044df16`: allocates a suitability map's head node into `container` and leaves the rest to the caller.
pub(crate) fn alloc_suitability_head(container: u32) {
    save_to_memory(container, 0u32);
    let head = unsafe { OPERATOR_NEW.original()(SUITABILITY_NODE_SIZE) } as u32;
    save_to_memory(container, head);
}

/// `0x00458ecf`: releases a suitability map's head node, if it has one. The container's words are left as they are.
pub(crate) fn delete_suitability_head(container: u32) {
    let head: u32 = get_from_memory(container);
    if head != 0 {
        unsafe { OPERATOR_DELETE.original()(head) };
    }
}

/// `0x004ab23b`: allocates a 40-byte-node tree's head into `container` and leaves the rest to the caller.
pub(crate) fn construct_tree40(container: u32) {
    save_to_memory(container, vanilla_pool::allocate_small(TREE40_NODE_SIZE));
}

/// `BFTile::BFMap_tree::BFMap_tree` (`0x0046493e`): constructs an empty 48-byte-node red-black tree with `comparator`.
pub(crate) fn construct_tree48(container: u32, comparator: u8) {
    save_to_memory(container, 0u32);
    attach_head(container, vanilla_pool::allocate_small(TREE48_NODE_SIZE), comparator);
}

/// `map<int, T>::operator[]`: the address of the value of `key` in the map at `container`, inserting a zero value when
/// the key is absent.
pub(crate) fn int_map_value(container: u32, key: i32) -> u32 {
    rb_int_map_find_or_insert(container, key) + 0x14
}

/// The habitat suitability map's `operator[]`: the address of the record of `key` in the map at `container`, inserting a
/// zeroed `0x70`-byte record when the key is absent. Vanilla leaves the last two (padding) bytes of a new record
/// undefined.
pub(crate) fn suitability_map_value(container: u32, key: i32) -> u32 {
    rb_int_map_insert_words(container, key, &[0; (SUITABILITY_NODE_SIZE as usize - 0x14) / 4]) + 0x14
}

/// `map<T*, V>::operator[]` with a 16-byte value: the address of the value of `key` in the map at `container`, inserting
/// a zeroed value when the key is absent.
pub(crate) fn tree36_value(container: u32, key: u32) -> u32 {
    rb_map_insert_words(container, key, &[0; 4]) + 0x14
}

/// The habitat suitability map's `operator=`: `destination` is emptied and filled with copies of `source`'s nodes.
pub(crate) fn assign_suitability_map(destination: u32, source: u32) {
    if destination == source {
        return;
    }
    rb_tree_clear(destination, SUITABILITY_NODE_SIZE);
    save_to_memory(destination + 4, 0u32);
    save_to_memory(destination + 8, get_from_memory::<u8>(source + 8));
    if rb_map_copy_tree(destination, source, SUITABILITY_NODE_SIZE) {
        save_to_memory(destination + 4, get_from_memory::<u32>(source + 4));
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(TREE32_CTOR)]
    unsafe extern "thiscall" fn tree32_ctor_detour(this: *const u32, comparator: *const u8, _allocator: u32) -> *const u32 {
        construct_tree32(this as u32, get_from_memory(comparator as u32));
        this
    }

    #[detour(TREE32_BASE_CTOR)]
    unsafe extern "thiscall" fn tree32_base_ctor_detour(this: *const u32, _allocator: u32) -> *const u32 {
        construct_tree32_base(this as u32) as *const u32
    }

    #[detour(TREE32_DEFAULT_CTOR)]
    unsafe extern "thiscall" fn tree32_default_ctor_detour(this: *const u32) -> *const u32 {
        construct_tree32_default(this as u32);
        this
    }

    #[detour(INT_FLOAT_MAP_CTOR)]
    unsafe extern "thiscall" fn int_float_map_ctor_detour(this: *const c_void, comparator: *const u8, _allocator: *const u8) -> *const u32 {
        construct_int_float_map(this as u32, get_from_memory(comparator as u32));
        this as *const u32
    }

    #[detour(SUITABILITY_MAP_CTOR)]
    unsafe extern "thiscall" fn suitability_map_ctor_detour(this: *const i32, comparator: *const i32, _allocator: *const i8) -> *const u32 {
        construct_suitability_map(this as u32, get_from_memory(comparator as u32));
        this as *const u32
    }

    #[detour(TREE40_CTOR)]
    unsafe extern "thiscall" fn tree40_ctor_detour(this: *const u32, _allocator: u32) -> *const u32 {
        construct_tree40(this as u32);
        this
    }

    #[detour(FIND_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_FRCQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q33STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING21_GENERIC_ITERATOR0)]
    unsafe extern "thiscall" fn string_map_find_detour(this: *const c_void, result: *const i32, key: *const u8) -> *const i32 {
        save_to_memory(result as u32, string_map_find(this as u32, key as u32));
        result
    }

    #[detour(TREE_LOWER_BOUND_0X407216)]
    unsafe extern "thiscall" fn string_map_lower_bound_detour(this: *const u32, result: *const u32, key: *const c_void) -> *const u32 {
        save_to_memory(result as u32, string_map_lower_bound(this as u32, key as u32));
        result
    }

    #[detour(MAP_STRING_WORD_INSERT)]
    unsafe extern "thiscall" fn map_string_word_insert_detour(this: *const u32, out: *const u32, pair: *const u8) -> *const u32 {
        string_word_map_insert(this as u32, out as u32, pair as u32) as *const u32
    }

    #[detour(TREE_INSERT_HINT_0X4527C8)]
    unsafe extern "thiscall" fn string_word_map_insert_hint_detour(this: *const u32, result: *const u32, _hint: *const i8, pair: *const c_void) -> *const u32 {
        save_to_memory(result as u32, string_word_map_insert_hint(this as u32, pair as u32));
        result
    }

    #[detour(INSERT_0X607AB7)]
    unsafe extern "thiscall" fn string_set_insert_detour(this: *const u32, out: *const u32, key: *const c_void) -> *const u32 {
        string_set_insert(this as u32, out as u32, key as u32) as *mut u32
    }

    #[detour(SET_PTR_INSERT)]
    unsafe extern "thiscall" fn set_ptr_insert_detour(this: *const u32, out: *const i8, key: *const u32) -> *const i8 {
        ptr_set_insert(this as u32, out as u32, get_from_memory(key as u32)) as *const i8
    }

    #[detour(ITERATOR_ASSIGN)]
    unsafe extern "thiscall" fn tree_iterator_assign_detour(this: *const u32, out: *const u32) -> *const u32 {
        tree_iterator_assign(this as u32, out as u32) as *mut u32
    }

    #[detour(ITERATOR_DEREF)]
    unsafe extern "thiscall" fn tree_iterator_deref_detour(this: *const u32, out: *const u32) -> *const u32 {
        tree_iterator_deref(this as u32, out as u32) as *mut u32
    }

    #[detour(TREE_BEGIN)]
    unsafe extern "thiscall" fn tree_begin_detour(this: *const c_void, out: *const u32) -> *const u32 {
        tree_begin(this as u32, out as u32) as *mut u32
    }

    #[detour(DISTANCE_TREE_ITER_0X4018F7)]
    unsafe extern "cdecl" fn distance_tree_iter_detour(first: i32, last: i32, out_count: *const i32) {
        tree_iter_distance(first as u32, last as u32, out_count as u32);
    }

    #[detour(DISTANCE_TREE_ITER_THUNK_0X42790D)]
    unsafe extern "cdecl" fn distance_tree_iter_thunk_detour(first: i32, last: i32, out_count: *const i32) {
        tree_iter_distance(first as u32, last as u32, out_count as u32);
    }

    #[detour(INT_MAP_INSERT)]
    unsafe extern "thiscall" fn int_map_insert_detour(this: *const c_void, result: *const u32, _hint: *const i8, pair: *const i32) -> *const u32 {
        let pair = pair as u32;
        save_to_memory(result as u32, rb_int_map_insert(this as u32, get_from_memory(pair), get_from_memory(pair + 4)));
        result
    }

    #[detour(INT_MAP_INDEX)]
    unsafe extern "thiscall" fn int_map_index_detour(this: *const c_void, key: *const i32) -> *const i8 {
        int_map_value(this as u32, get_from_memory(key as u32)) as *const i8
    }

    #[detour(TREE36_INDEX)]
    unsafe extern "thiscall" fn tree36_index_detour(this: *const u32, key: *const u32) -> *const i8 {
        tree36_value(this as u32, get_from_memory(key as u32)) as *const i8
    }

    #[detour(SUITABILITY_MAP_INDEX)]
    unsafe extern "thiscall" fn suitability_map_index_detour(this: *const i32, key: *const i32) -> i32 {
        suitability_map_value(this as u32, get_from_memory(key as u32)) as i32
    }

    #[detour(SUITABILITY_MAP_ASSIGN)]
    unsafe extern "thiscall" fn suitability_map_assign_detour(this: *const i32, source: *const i32) -> *const u32 {
        assign_suitability_map(this as u32, source as u32);
        this as *const u32
    }

    #[detour(TREE20_CLEAR)]
    unsafe extern "thiscall" fn tree20_clear_detour(this: *const u32) {
        rb_tree_clear(this as u32, TREE20_NODE_SIZE);
    }

    #[detour(TREE36_CLEAR)]
    unsafe extern "thiscall" fn tree36_clear_detour(this: *const u32) {
        rb_tree_clear(this as u32, TREE36_NODE_SIZE);
    }

    #[detour(TREE20_DESTROY)]
    unsafe extern "thiscall" fn tree20_destroy_detour(this: *const u32) {
        rb_tree_destroy(this as u32, TREE20_NODE_SIZE);
    }

    #[detour(SUITABILITY_MAP_DTOR)]
    unsafe extern "thiscall" fn suitability_map_dtor_detour(this: *const i32) {
        rb_tree_destroy(this as u32, SUITABILITY_NODE_SIZE);
    }

    #[detour(SUITABILITY_CACHE_ALLOC)]
    unsafe extern "thiscall" fn suitability_cache_alloc_detour(this: *const c_void, _allocator: u32) -> *const u32 {
        alloc_suitability_head(this as u32);
        this as *const u32
    }

    #[detour(SUITABILITY_CACHE_CLEAR)]
    unsafe extern "thiscall" fn suitability_cache_clear_detour(this: *const c_void) {
        rb_tree_clear(this as u32, SUITABILITY_NODE_SIZE);
    }

    #[detour(SUITABILITY_CACHE_DTOR)]
    unsafe extern "thiscall" fn suitability_cache_dtor_detour(this: *const c_void) {
        delete_suitability_head(this as u32);
    }

    #[detour(BFMAP_TREE)]
    unsafe extern "thiscall" fn bfmap_tree_ctor_detour(this: *const u32, comparator: *const u8, _allocator: u32) -> *const u32 {
        construct_tree48(this as u32, get_from_memory(comparator as u32));
        this
    }

    #[detour(TREE24_BASE_CTOR)]
    unsafe extern "thiscall" fn tree24_base_ctor_detour(this: *const u32, _allocator: u32) -> *const u32 {
        construct_tree24_base(this as u32) as *const u32
    }

    #[detour(TREE24_DEFAULT_CTOR)]
    unsafe extern "thiscall" fn tree24_default_ctor_detour(this: *const i32) -> *const u32 {
        construct_tree24_default(this as u32);
        this as *const u32
    }

    #[detour(TREE24_CLEAR)]
    unsafe extern "thiscall" fn tree24_clear_detour(this: *const u32) {
        rb_tree_clear(this as u32, MAP_NODE_SIZE);
    }

    #[detour(TREE80_CTOR)]
    unsafe extern "thiscall" fn tree80_ctor_detour(this: *const u32, comparator: *const u8, _allocator: u32) -> *const u32 {
        construct_tree80(this as u32, get_from_memory(comparator as u32));
        this
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise std tree detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
