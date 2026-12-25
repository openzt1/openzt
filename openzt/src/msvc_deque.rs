//! Vanilla MSVC `std::deque<T>` layout: the two iterators it keeps over its block table.
//!
//! The deque object holds a `start` and a `finish` iterator, each `{cur, first, last, node}`: `cur` is the element
//! position inside the block `[first, last)`, and `node` points at that block's slot in the table of block pointers.
//! Every block is a fixed number of bytes from `operator_new`, so a block goes back through `operator_delete`. The
//! table itself (`+0x20`, `+0x24` entries) comes from `PoolAlloc`.
//!
//! The mixer queue (`deque<vector<GXMixerLink>>`) destructor (`0x0041decc`), table growth (`0x00612abe`), `clear`
//! (`0x0041bf8f`), element range destructor (`0x00411cad`) and construction (`0x0040e4d6`) are detoured here, and the
//! `pop_front` that `GXMixer::advanceSet` inlines lives here too. The layers under the range destructor
//! (`0x00411c42`, `0x00411c2f`), the element loop `0x004a9077` and the large-block release `0x0040dcc8` are inlined.

use openzt_detour::generated::{
    msvc_std_dequegxmixerchain::{
        CLEAR_0X41BF8F as QUEUE_CLEAR, DESTROY_RANGE_0X411CAD as QUEUE_DESTROY_RANGE, DESTRUCTOR_0X41DECC as QUEUE_DTOR,
        INIT_0X40E4D6 as QUEUE_INIT, REALLOCATE_MAP_0X612ABE as QUEUE_GROW_MAP,
    },
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    std_vectors::{allocate, mixer_links_copy_construct, mixer_links_destroy, MIXER_LINK_SIZE},
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
};

/// The block size of the deque of mixer link vectors, the one the detoured functions serve.
pub(crate) const MIXER_QUEUE_BLOCK_BYTES: u32 = 0x1f8;

const _: () = assert!(MIXER_QUEUE_BLOCK_BYTES.is_multiple_of(MIXER_LINK_SIZE));

/// Destroys the `vector<GXMixerLink>` elements of a mixer queue from the iterator `first` (`{cur, first, last, node}`) up
/// to the element at `end`.
pub(crate) fn destroy_mixer_chains(first: [u32; 4], end: u32) {
    let [mut element, _, mut block_end, mut node] = first;
    while element != end {
        mixer_links_destroy(element);
        element = element.wrapping_add(MIXER_LINK_SIZE);
        if element == block_end {
            node = node.wrapping_add(4);
            element = get_from_memory(node);
            block_end = element.wrapping_add(MIXER_QUEUE_BLOCK_BYTES);
        }
    }
}

/// `clear()` of the mixer queue whose `start` iterator is at `deque`.
pub(crate) fn clear_mixer_queue(deque: u32) {
    MsvcDeque::new(deque, MIXER_QUEUE_BLOCK_BYTES).clear(|mut element, end| {
        while element != end {
            mixer_links_destroy(element);
            element = element.wrapping_add(MIXER_LINK_SIZE);
        }
    });
}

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

    /// The constructor's `_Init(count)`: a block table of at least eight entries with the `count / per_block + 1` blocks
    /// in its middle, `start` at the first element and `finish` at element `count`.
    pub fn init(self, count: u32, element_size: u32) {
        let per_block = self.block_bytes / element_size;
        let blocks = count / per_block + 1;
        let map_size = blocks.wrapping_add(2).max(8);
        save_to_memory(self.start + MAP_SIZE, map_size);
        let map = allocate(map_size.wrapping_mul(4));
        save_to_memory(self.start + MAP, map);
        let first_node = map + ((map_size - blocks) >> 1) * 4;
        for index in 0..blocks {
            save_to_memory(first_node + index * 4, unsafe { OPERATOR_NEW.original()(self.block_bytes) } as u32);
        }
        self.point_at_node(self.start, first_node);
        save_to_memory(self.start + iterator::CUR, self.start_word(iterator::FIRST));
        self.point_at_node(self.finish(), first_node + (blocks - 1) * 4);
        save_to_memory(self.finish() + iterator::CUR, self.finish_word(iterator::FIRST) + count % per_block * element_size);
    }

    /// The last element of a deque of 4-byte values, or `None` when it is empty.
    pub fn back_word(self) -> Option<u32> {
        let mut end = self.finish_word(iterator::CUR);
        if end == self.start_word(iterator::CUR) {
            return None;
        }
        if end == self.finish_word(iterator::FIRST) {
            let node = self.finish_word(iterator::NODE);
            end = get_from_memory::<u32>(node - 4).wrapping_add(self.block_bytes);
        }
        Some(get_from_memory(end - 4))
    }

    /// `push_back` of a 4-byte value (`0x0044c80a`, with the in-block case its callers inline).
    pub fn push_back_word(self, value: u32) {
        let cur = self.finish_word(iterator::CUR);
        let store = || {
            if cur != 0 {
                save_to_memory(cur, value);
            }
        };
        if cur != self.finish_word(iterator::LAST).wrapping_sub(4) {
            store();
            save_to_memory(self.finish() + iterator::CUR, cur.wrapping_add(4));
            return;
        }
        self.reallocate_map(1);
        let block = unsafe { OPERATOR_NEW.original()(self.block_bytes) } as u32;
        let node = self.finish_word(iterator::NODE).wrapping_add(4);
        save_to_memory(node, block);
        store();
        self.point_at_node(self.finish(), node);
        save_to_memory(self.finish() + iterator::CUR, self.finish_word(iterator::FIRST));
    }

    /// `pop_back()` of a non-empty deque of 4-byte values (`0x005b37ef`, `0x00620605`): an emptied last block goes back to
    /// `operator_delete`.
    pub fn pop_back_word(self) {
        let cur = self.finish_word(iterator::CUR);
        let block = self.finish_word(iterator::FIRST);
        if cur != block {
            save_to_memory(self.finish() + iterator::CUR, cur.wrapping_sub(4));
            return;
        }
        if block != 0 {
            unsafe { OPERATOR_DELETE.original()(block) };
        }
        self.point_at_node(self.finish(), self.finish_word(iterator::NODE).wrapping_sub(4));
        save_to_memory(self.finish() + iterator::CUR, self.finish_word(iterator::LAST).wrapping_sub(4));
    }

    /// Pushes a copy of the `vector<GXMixerLink>` at `source` onto the back of the mixer queue (`deque::push_back`).
    pub(crate) fn push_back_mixer_chain(self, source: u32) {
        let cur = self.finish_word(iterator::CUR);
        if cur != self.finish_word(iterator::LAST).wrapping_sub(MIXER_LINK_SIZE) {
            if cur != 0 {
                mixer_links_copy_construct(cur, source);
            }
            save_to_memory(self.finish() + iterator::CUR, cur.wrapping_add(MIXER_LINK_SIZE));
            return;
        }
        let mut tmp = [0u32; 3];
        let tmp_addr = tmp.as_mut_ptr() as u32;
        mixer_links_copy_construct(tmp_addr, source);
        self.reallocate_map(1);
        let block = unsafe { OPERATOR_NEW.original()(self.block_bytes) } as u32;
        let node = self.finish_word(iterator::NODE).wrapping_add(4);
        save_to_memory(node, block);
        let cur = self.finish_word(iterator::CUR);
        if cur != 0 {
            mixer_links_copy_construct(cur, tmp_addr);
        }
        self.point_at_node(self.finish(), node);
        save_to_memory(self.finish() + iterator::CUR, self.finish_word(iterator::FIRST));
        mixer_links_destroy(tmp_addr);
    }

    /// `pop_front()`: `destroy` runs on the front element, and a block left empty goes back to `operator_delete`.
    pub fn pop_front(self, element_size: u32, destroy: impl FnOnce(u32)) {
        let element = self.start_word(iterator::CUR);
        destroy(element);
        if element != self.start_word(iterator::LAST).wrapping_sub(element_size) {
            save_to_memory(self.start + iterator::CUR, element.wrapping_add(element_size));
            return;
        }
        let block = self.start_word(iterator::FIRST);
        if block != 0 {
            unsafe { OPERATOR_DELETE.original()(block) };
        }
        self.point_at_node(self.start, self.start_word(iterator::NODE).wrapping_add(4));
        save_to_memory(self.start + iterator::CUR, self.start_word(iterator::FIRST));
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

    #[detour(QUEUE_CLEAR)]
    unsafe extern "thiscall" fn queue_clear_detour(this: *const u32) {
        clear_mixer_queue(this as u32);
    }

    /// Both iterators arrive by value; only the end iterator's `cur` is read.
    #[detour(QUEUE_DESTROY_RANGE)]
    unsafe extern "cdecl" fn queue_destroy_range_detour(cur: u32, first: u32, last: u32, node: u32, end: u32, _end_first: u32, _end_last: u32, _end_node: u32) {
        destroy_mixer_chains([cur, first, last, node], end);
    }

    #[detour(QUEUE_INIT)]
    unsafe extern "thiscall" fn queue_init_detour(this: *const u32, count: u32) {
        MsvcDeque::new(this as u32, MIXER_QUEUE_BLOCK_BYTES).init(count, MIXER_LINK_SIZE);
    }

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
