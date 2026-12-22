//! Vanilla MSVC `std::deque<T>` layout: the two iterators it keeps over its block table.
//!
//! The deque object holds a `start` and a `finish` iterator, each `{cur, first, last, node}`: `cur` is the element
//! position inside the block `[first, last)`, and `node` points at that block's slot in the table of block pointers.
//! Every block is a fixed number of bytes from `operator_new`, so a block goes back through `operator_delete`. The
//! table itself (`+0x20`, `+0x24` entries) comes from `PoolAlloc`.
//!
//! The mixer queue's destructor (`0x0041decc`) and table growth (`0x00612abe`) are detoured here.

use openzt_detour::generated::{
    msvc_std_dequegxmixerchain::{DESTRUCTOR_0X41DECC as QUEUE_DTOR, REALLOCATE_MAP_0X612ABE as QUEUE_GROW_MAP},
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    standalone::OPERATOR_DELETE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
};

/// The block size of the deque of mixer link vectors, the one the two detoured functions serve.
pub(crate) const MIXER_QUEUE_BLOCK_BYTES: u32 = 0x1f8;

const MAP: u32 = 0x20;
const MAP_SIZE: u32 = 0x24;

/// Offsets inside one iterator.
mod iterator {
    pub const CUR: u32 = 0;
    pub const FIRST: u32 = 4;
    pub const LAST: u32 = 8;
    pub const NODE: u32 = 12;
    pub const SIZE: u32 = 16;
}

/// A deque in vanilla memory, addressed by its `start` iterator (the `finish` iterator follows it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MsvcDeque {
    start: u32,
    block_bytes: u32,
}

impl MsvcDeque {
    /// `start` is the address of the `start` iterator; blocks hold `block_bytes` bytes of elements.
    pub fn new(start: u32, block_bytes: u32) -> Self {
        Self { start, block_bytes }
    }

    fn finish(self) -> u32 {
        self.start + iterator::SIZE
    }

    fn start_word(self, offset: u32) -> u32 {
        get_from_memory(self.start + offset)
    }

    fn finish_word(self, offset: u32) -> u32 {
        get_from_memory(self.finish() + offset)
    }

    /// Empties the deque as `clear()` does: `destroy_range(begin, end)` runs over every live element range, the blocks
    /// past the first go back to `operator_delete`, and `finish` is set equal to `start`. The first block stays.
    pub fn clear(self, destroy_range: impl Fn(u32, u32)) {
        let mut slot = self.start_word(iterator::NODE).wrapping_add(4);
        let finish_node = self.finish_word(iterator::NODE);
        while slot < finish_node {
            let block: u32 = get_from_memory(slot);
            destroy_range(block, block.wrapping_add(self.block_bytes));
            if block != 0 {
                unsafe { OPERATOR_DELETE.original()(block) };
            }
            slot = slot.wrapping_add(4);
        }
        if self.start_word(iterator::NODE) != finish_node {
            destroy_range(self.start_word(iterator::CUR), self.start_word(iterator::LAST));
            destroy_range(self.finish_word(iterator::FIRST), self.finish_word(iterator::CUR));
            let block = self.finish_word(iterator::FIRST);
            if block != 0 {
                unsafe { OPERATOR_DELETE.original()(block) };
            }
        } else {
            destroy_range(self.start_word(iterator::CUR), self.finish_word(iterator::CUR));
        }
        for offset in [iterator::CUR, iterator::FIRST, iterator::LAST, iterator::NODE] {
            save_to_memory(self.finish() + offset, self.start_word(offset));
        }
    }

    /// The destructor: every live block goes back to `operator_delete` and the table to `PoolAlloc`. The elements are
    /// not destroyed and the deque's words are left as they are.
    pub fn destroy(self) {
        let map: u32 = get_from_memory(self.start + MAP);
        if map == 0 {
            return;
        }
        let end = self.finish_word(iterator::NODE).wrapping_add(4);
        let mut slot = self.start_word(iterator::NODE);
        while slot < end {
            let block: u32 = get_from_memory(slot);
            if block != 0 {
                unsafe { OPERATOR_DELETE.original()(block) };
            }
            slot = slot.wrapping_add(4);
        }
        let map_size: u32 = get_from_memory(self.start + MAP_SIZE);
        vanilla_pool::free(map, map_size.wrapping_mul(4));
    }

    /// Makes room in the block table for `count` more blocks after `finish`'s, when there is none: the used entries move
    /// to the middle of the table if it is more than twice what is needed, else into a larger one.
    pub fn reallocate_map(self, count: u32) {
        let map: u32 = get_from_memory(self.start + MAP);
        let map_size: u32 = get_from_memory(self.start + MAP_SIZE);
        let finish_node = self.finish_word(iterator::NODE);
        let slots_before = (finish_node.wrapping_sub(map) as i32 >> 2) as u32;
        if count.wrapping_add(1) <= map_size.wrapping_sub(slots_before) {
            return;
        }
        let first_node = self.start_word(iterator::NODE);
        let used = ((finish_node.wrapping_sub(first_node) as i32 >> 2) as u32).wrapping_add(1);
        let needed = used.wrapping_add(count);
        let used_end = finish_node.wrapping_add(4);
        let live = used_end.wrapping_sub(first_node) as i32 >> 2;
        let new_first = if map_size > needed.wrapping_mul(2) {
            let new_first = map.wrapping_add((map_size.wrapping_sub(needed) >> 1) * 4);
            for index in 0..live.max(0) as u32 {
                // Overlapping moves: down copies from the front, up copies from the back.
                let (from, to) = if new_first < first_node {
                    (first_node + index * 4, new_first + index * 4)
                } else {
                    (used_end - (index + 1) * 4, new_first.wrapping_add(used * 4) - (index + 1) * 4)
                };
                save_to_memory(to, get_from_memory::<u32>(from));
            }
            new_first
        } else {
            let new_size = map_size.max(count).wrapping_add(map_size).wrapping_add(2);
            let new_map = if new_size != 0 { unsafe { POOLALLOC_ALLOCATE.original()(new_size.wrapping_mul(4)) as u32 } } else { 0 };
            let new_first = new_map.wrapping_add((new_size.wrapping_sub(needed) >> 1) * 4);
            for index in 0..live.max(0) as u32 {
                save_to_memory(new_first + index * 4, get_from_memory::<u32>(first_node + index * 4));
            }
            if map != 0 {
                vanilla_pool::free(map, map_size.wrapping_mul(4));
            }
            save_to_memory(self.start + MAP, new_map);
            save_to_memory(self.start + MAP_SIZE, new_size);
            new_first
        };
        self.point_at_node(self.start, new_first);
        self.point_at_node(self.finish(), new_first.wrapping_add(used.wrapping_mul(4)).wrapping_sub(4));
    }

    /// Points the iterator at `iterator` to the block in table slot `node`, leaving its `cur`.
    fn point_at_node(self, iterator: u32, node: u32) {
        save_to_memory(iterator + iterator::NODE, node);
        let first: u32 = get_from_memory(node);
        save_to_memory(iterator + iterator::FIRST, first);
        save_to_memory(iterator + iterator::LAST, first.wrapping_add(self.block_bytes));
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(QUEUE_DTOR)]
    unsafe extern "thiscall" fn queue_dtor_detour(this: *const u32) {
        MsvcDeque::new(this as u32, MIXER_QUEUE_BLOCK_BYTES).destroy();
    }

    #[detour(QUEUE_GROW_MAP)]
    unsafe extern "thiscall" fn queue_grow_map_detour(this: *const u32, count: u32) {
        MsvcDeque::new(this as u32, MIXER_QUEUE_BLOCK_BYTES).reallocate_map(count);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise deque detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
