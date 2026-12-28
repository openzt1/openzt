//! Vanilla's small-block freelists (`DAT_00638000 + ((size - 1) >> 3) * 4`), used the way vanilla's own inlined
//! allocate and deallocate paths use them. Blocks of up to `0x80` bytes are rounded up to a multiple of eight and
//! chained through their first word; larger blocks go to `operator new`/`delete`, which stay in vanilla.
//!
//! Anything freed here goes back onto the same list vanilla's `PoolAlloc` pops, so a block may be allocated by either
//! side and freed by the other.

use openzt_detour::generated::{poolalloc::REFILL, standalone::OPERATOR_DELETE};

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
};

/// The first freelist head (`DAT_00638000`) as an RVA from the `zoo.exe` base.
const FREELIST_TABLE_RVA: u32 = 0x0023_8000;

/// The largest block size that uses a freelist rather than `operator new`.
pub(crate) const SMALL_BLOCK_LIMIT: u32 = 0x80;

fn freelist_head(size: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + FREELIST_TABLE_RVA + ((size - 1) >> 3) * 4
}

/// Hands `block` of `size` bytes back to vanilla's allocator, as `PoolAlloc::deallocate` does: a small block is pushed
/// on its freelist, a larger one goes to `operator delete`. A null block is ignored, and so is a zero size (vanilla
/// would index the freelist table with `(0 - 1) >> 3`).
pub(crate) fn free(block: u32, size: u32) {
    if block == 0 {
        return;
    }
    if size > SMALL_BLOCK_LIMIT {
        unsafe { OPERATOR_DELETE.original()(block) };
        return;
    }
    if size == 0 {
        return;
    }
    let head = freelist_head(size);
    save_to_memory(block, get_from_memory::<u32>(head));
    save_to_memory(head, block);
}

/// Takes a block of `size` bytes (`1..=0x80`) off its freelist, refilling the list through vanilla's
/// `PoolAlloc::refill` when it is empty, as every vanilla `std::list` node allocation does.
pub(crate) fn allocate_small(size: u32) -> u32 {
    let head = freelist_head(size);
    let block: u32 = get_from_memory(head);
    if block == 0 {
        return unsafe { REFILL.original()(size as i32) } as u32;
    }
    save_to_memory(head, get_from_memory::<u32>(block));
    block
}
