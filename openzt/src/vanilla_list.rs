//! Vanilla MSVC `std::list<T>` node handling over vanilla's small-block freelists: 12-byte nodes (`list<uint>`,
//! `list<T*>`) and 20-byte nodes (a unit's path steps, `{next, previous, x, y, z}`).
//!
//! A list object is a pointer to its sentinel node. Every node, the sentinel included, is `{next +0x0, previous +0x4,
//! value +0x8}`, and the list is circular: an empty list's sentinel points at itself both ways. Nodes come from
//! vanilla's 12-byte small-block freelist (`DAT_00638004`) and go back onto it when erased, so nothing here touches
//! Rust's allocator. Insertion pops that same freelist ([`vanilla_pool::allocate_small`]) and links the node the way
//! vanilla's `list<T>::insert` does.

use crate::{
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
};

/// Head of vanilla's 12-byte small-block freelist (`DAT_00638004`) as an RVA from the `zoo.exe` base.
pub const FREELIST_12_RVA: u32 = 0x0023_8004;

pub(crate) const NODE_VALUE_OFFSET: u32 = 8;

/// Node size of a `list<uint>` or `list<T*>`.
pub const WORD_NODE_SIZE: u32 = 0xc;
/// Node size of a unit's path steps, `{next, previous, x, y, z}`.
pub const PATH_STEP_NODE_SIZE: u32 = 0x14;
/// Node size of the `list24` class (24-byte nodes, the same freelist as the path steps).
pub const LIST24_NODE_SIZE: u32 = 0x18;
/// Node size of a `list<ZTBuildingUpgrade>`.
pub const UPGRADE_NODE_SIZE: u32 = 0x28;

/// Pushes `node` on vanilla's 12-byte freelist, as every vanilla list erase does. A null node is ignored.
pub fn free_node(node: u32) {
    NodeList::words(0).free_node(node);
}

/// The nodes of the list whose sentinel is `sentinel`, in order, as raw addresses. The next link of each node is read
/// before the node is yielded, so a caller may unlink and free the node it was just given.
pub fn nodes(sentinel: u32) -> impl Iterator<Item = u32> {
    let mut node: u32 = get_from_memory(sentinel);
    std::iter::from_fn(move || {
        if node == sentinel {
            return None;
        }
        let current = node;
        node = get_from_memory(current);
        Some(current)
    })
}

/// The value word of `node`.
pub fn value(node: u32) -> u32 {
    get_from_memory(node + NODE_VALUE_OFFSET)
}

/// Unlinks `node` from its neighbours and pushes it on the freelist.
pub fn unlink_and_free(node: u32) {
    let next: u32 = get_from_memory(node);
    let previous: u32 = get_from_memory(node + 4);
    save_to_memory(previous, next);
    save_to_memory(next + 4, previous);
    free_node(node);
}

/// Unlinks and frees every node whose value is `target`, front to back.
pub fn remove_matching(sentinel: u32, target: u32) {
    for node in nodes(sentinel) {
        if value(node) == target {
            unlink_and_free(node);
        }
    }
}

/// Pushes every node onto the freelist front to back (so the last node ends up at the head) and leaves the list
/// empty and self-linked.
pub fn clear(sentinel: u32) {
    NodeList::words(sentinel).clear();
}

/// Inserts `value` at the front, before the first node.
pub fn push_front(sentinel: u32, value: u32) {
    let first: u32 = get_from_memory(sentinel);
    insert_before(WORD_NODE_SIZE, first, &value as *const u32 as u32, 1);
}

/// Appends `value` before the sentinel.
pub fn push_back(sentinel: u32, value: u32) {
    insert_before(WORD_NODE_SIZE, sentinel, &value as *const u32 as u32, 1);
}

/// `std::list<T>::insert(position, value)` over `node_size`-byte nodes: takes a node off the freelist, copies
/// `value_words` words from `value` into it and links it before `position`. Returns the new node.
pub fn insert_before(node_size: u32, position: u32, value: u32, value_words: u32) -> u32 {
    let node = vanilla_pool::allocate_small(node_size);
    for word in 0..value_words {
        save_to_memory(node + NODE_VALUE_OFFSET + word * 4, get_from_memory::<u32>(value + word * 4));
    }
    let previous: u32 = get_from_memory(position + 4);
    save_to_memory(node, position);
    save_to_memory(node + 4, previous);
    save_to_memory(previous, node);
    save_to_memory(position + 4, node);
    node
}

/// Links a path step holding the three words at `value` before `position` (the 20-byte-node `list<IVec3>::insert`).
pub fn insert_path_step(position: u32, value: u32) -> u32 {
    insert_before(PATH_STEP_NODE_SIZE, position, value, 3)
}

/// A `std::list<T>` constructor: writes the address of a fresh self-linked sentinel into the list object at `slot`.
/// The sentinel's value words are left as the freelist had them.
pub fn construct(slot: u32, node_size: u32) {
    save_to_memory(slot, 0u32);
    let sentinel = vanilla_pool::allocate_small(node_size);
    save_to_memory(sentinel, sentinel);
    save_to_memory(sentinel + 4, sentinel);
    save_to_memory(slot, sentinel);
}

/// A `std::list<T>` destructor: frees every node and then the sentinel, leaving the sentinel pointer in the object at
/// `slot` untouched, as vanilla does. An object that was never constructed (a null sentinel) is left alone.
pub fn destroy(slot: u32, node_size: u32) {
    let sentinel: u32 = get_from_memory(slot);
    if sentinel == 0 {
        return;
    }
    let list = NodeList::sized(sentinel, node_size);
    list.clear();
    list.free_node(sentinel);
}

/// `std::list<T>::erase(first, last)`: unlinks and frees the nodes from `first` up to, not including, `last`. Returns
/// `last`.
pub fn erase_range(node_size: u32, first: u32, last: u32) -> u32 {
    let list = NodeList::sized(0, node_size);
    let mut cursor = first;
    while cursor != last && cursor != 0 {
        let node = cursor;
        cursor = get_from_memory(node);
        list.unlink_and_free(node);
    }
    last
}

/// Assigns the elements of `src_sentinel` into `dst_sentinel`, matching MSVC `std::list<u32>::operator=`:
/// overwrites existing destination nodes in place, erases any excess destination nodes, and appends
/// any remaining source values via [`push_back`].
pub fn assign(dst_sentinel: u32, src_sentinel: u32) {
    if dst_sentinel == src_sentinel {
        return;
    }
    let mut dst_node: u32 = get_from_memory(dst_sentinel);
    let mut src_node: u32 = get_from_memory(src_sentinel);
    while dst_node != dst_sentinel && src_node != src_sentinel {
        let val = value(src_node);
        save_to_memory(dst_node + NODE_VALUE_OFFSET, val);
        dst_node = get_from_memory(dst_node);
        src_node = get_from_memory(src_node);
    }
    if src_node == src_sentinel {
        while dst_node != dst_sentinel {
            let next: u32 = get_from_memory(dst_node);
            unlink_and_free(dst_node);
            dst_node = next;
        }
    } else {
        while src_node != src_sentinel {
            push_back(dst_sentinel, value(src_node));
            src_node = get_from_memory(src_node);
        }
    }
}

/// Assigns `values` into `dst_sentinel`, matching MSVC `std::list<u32>::operator=`: overwrites
/// existing destination nodes in place, erases any excess destination nodes, and appends any
/// remaining values via [`push_back`].
pub fn assign_slice(dst_sentinel: u32, values: &[u32]) {
    let mut dst_node: u32 = get_from_memory(dst_sentinel);
    let mut iter = values.iter().copied();
    while dst_node != dst_sentinel {
        let Some(val) = iter.next() else {
            break;
        };
        save_to_memory(dst_node + NODE_VALUE_OFFSET, val);
        dst_node = get_from_memory(dst_node);
    }
    while dst_node != dst_sentinel {
        let next: u32 = get_from_memory(dst_node);
        unlink_and_free(dst_node);
        dst_node = next;
    }
    for val in iter {
        push_back(dst_sentinel, val);
    }
}

/// A vanilla list over any node size, identified by its sentinel and the freelist its nodes come from. Nothing here
/// uses Rust's allocator: new nodes come off that freelist and erased nodes go back onto it exactly as vanilla's erase
/// leaves them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeList {
    sentinel: u32,
    node_size: u32,
}

impl NodeList {
    /// A list of 12-byte nodes.
    pub fn words(sentinel: u32) -> Self {
        Self::sized(sentinel, WORD_NODE_SIZE)
    }

    /// A list of 20-byte nodes (`{next, previous, x, y, z}` path steps).
    pub fn path_steps(sentinel: u32) -> Self {
        Self::sized(sentinel, PATH_STEP_NODE_SIZE)
    }

    /// A list of `node_size`-byte nodes.
    pub fn sized(sentinel: u32, node_size: u32) -> Self {
        Self { sentinel, node_size }
    }

    pub fn sentinel(self) -> u32 {
        self.sentinel
    }

    /// The nodes in order; the next link is read before a node is yielded, so the node may be unlinked and freed.
    pub fn nodes(self) -> impl Iterator<Item = u32> {
        nodes(self.sentinel)
    }

    /// How many nodes the list holds.
    pub fn len(self) -> usize {
        self.nodes().count()
    }

    pub fn is_empty(self) -> bool {
        get_from_memory::<u32>(self.sentinel) == self.sentinel
    }

    /// The node reached by following `n` next links from the first node (`0` is the first). Like vanilla's unchecked
    /// walk it does not stop at the end: an `n` past the last node lands on the sentinel.
    pub fn nth(self, n: usize) -> u32 {
        let mut node: u32 = get_from_memory(self.sentinel);
        for _ in 0..n {
            node = get_from_memory(node);
        }
        node
    }

    /// The last node, or the sentinel when the list is empty.
    pub fn last(self) -> u32 {
        get_from_memory(self.sentinel + 4)
    }

    /// Pushes `node` on this list's freelist.
    pub fn free_node(self, node: u32) {
        vanilla_pool::free(node, self.node_size);
    }

    /// Unlinks `node` from its neighbours and pushes it on this list's freelist.
    pub fn unlink_and_free(self, node: u32) {
        let next: u32 = get_from_memory(node);
        let previous: u32 = get_from_memory(node + 4);
        save_to_memory(previous, next);
        save_to_memory(next + 4, previous);
        self.free_node(node);
    }

    /// Unlinks the last node and frees it. Does nothing on an empty list.
    pub fn pop_back(self) {
        if self.is_empty() {
            return;
        }
        let last = self.last();
        let (previous, next): (u32, u32) = (get_from_memory(last + 4), get_from_memory(last));
        save_to_memory(previous, next);
        save_to_memory(next + 4, previous);
        self.free_node(last);
    }

    /// Frees every node front to back and leaves the list empty and self-linked.
    pub fn clear(self) {
        for node in self.nodes() {
            self.free_node(node);
        }
        save_to_memory(self.sentinel, self.sentinel);
        save_to_memory(self.sentinel + 4, self.sentinel);
    }
}
