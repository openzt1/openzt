//! The MSVC red-black `_Tree` (`std::map`/`std::set`) constructors, clears and destructors vanilla instantiated per node
//! size, ported so ported code and vanilla's own callers share one Rust implementation:
//!
//! - constructors: `0x00401e21` and `0x004b3805` (32-byte nodes, `BFConfigFile`'s tree), `0x00404b91`
//!   (`map<int,float>`), `0x004466d9` (the habitat suitability map), `0x004ab23b` (the head node of a 40-byte-node tree)
//! - `clear`: `0x00503875` (20-byte nodes), `0x0040f5bb` (36-byte nodes)
//! - destructors: `0x004f21c8` (20-byte nodes), `0x0044616d` (the habitat suitability map)
//!
//! The subtree erase helpers under them (`0x005038cc`, `0x004b4212`, `0x0041ed13`, `0x0041ed28`, `0x00402576`,
//! `0x004024f6`) have no `generated.rs` entry: [`crate::vanilla_rbtree`]'s erase is the Rust form of all of them.
//!
//! An address here serves every class whose map or set has that node size. Nodes come from and return to vanilla's own
//! allocator. A container is `{head, size, comparator byte}`; vanilla's layout is described in
//! [`crate::vanilla_rbtree`].

use std::ffi::c_void;

use openzt_detour::generated::{
    msvc_std_mapint_float::TREE as INT_FLOAT_MAP_CTOR,
    msvc_std_mapint_habitatsuitability::{TREE as SUITABILITY_MAP_CTOR, TREE_DTOR as SUITABILITY_MAP_DTOR},
    msvc_std_tree20::{CLEAR_1 as TREE20_CLEAR, DESTROY as TREE20_DESTROY},
    msvc_std_tree32::{TREE32_DEFAULT_0X4B3805 as TREE32_DEFAULT_CTOR, TREE32_FLAG as TREE32_CTOR},
    msvc_std_tree36::CLEAR as TREE36_CLEAR,
    msvc_std_tree40::TREE40_CTOR,
    standalone::OPERATOR_NEW,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{rb_tree_clear, rb_tree_destroy, MAP_NODE_SIZE, SET_NODE_SIZE},
};

pub(crate) const TREE20_NODE_SIZE: u32 = SET_NODE_SIZE;
pub(crate) const INT_FLOAT_NODE_SIZE: u32 = MAP_NODE_SIZE;
pub(crate) const TREE32_NODE_SIZE: u32 = 0x20;
pub(crate) const TREE36_NODE_SIZE: u32 = 0x24;
pub(crate) const TREE40_NODE_SIZE: u32 = 0x28;
pub(crate) const SUITABILITY_NODE_SIZE: u32 = 0x84;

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
    let head = unsafe { OPERATOR_NEW.original()(SUITABILITY_NODE_SIZE) } as u32;
    attach_head(container, head, comparator);
}

/// `0x004ab23b`: allocates a 40-byte-node tree's head into `container` and leaves the rest to the caller.
pub(crate) fn construct_tree40(container: u32) {
    save_to_memory(container, vanilla_pool::allocate_small(TREE40_NODE_SIZE));
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(TREE32_CTOR)]
    unsafe extern "thiscall" fn tree32_ctor_detour(this: *const u32, comparator: *const u8, _allocator: u32) -> *const u32 {
        construct_tree32(this as u32, get_from_memory(comparator as u32));
        this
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
