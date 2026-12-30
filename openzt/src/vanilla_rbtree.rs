//! Vanilla MSVC `std::set` / `std::map` (Dinkumware red-black `_Tree`) layout compatibility.
//!
//! Reads and edits trees that live in vanilla memory, byte-compatible with what the game's own inlined
//! `_Tree::insert` / `erase` / `clear` produce, so vanilla code can keep walking a tree Rust has modified
//! (and Rust can read one vanilla built). The first users are `ZTHabitat`'s neighbour sets and portal map
//! and the `std::set<BFEntity*>` out-params `ZTTankExhibit` fills for vanilla callers.
//!
//! # Layout
//!
//! A tree container is `{head*, size}` (two words; the allocator and comparator are empty members laid out
//! before it, so a container sits at `member offset + 4` of the owning struct). The head is a node of the
//! same size as every other node whose `+0x4` is the root (0 when empty), `+0x8` the leftmost node and
//! `+0xc` the rightmost; an empty tree has both pointing back at the head, and the head is coloured red so
//! an iterator decrement can tell it from a real node. A node is `+0x0` colour (0 red, 1 black), `+0x4`
//! parent, `+0x8` left, `+0xc` right, `+0x10` key, and for a map `+0x14` the mapped value.
//!
//! # Allocation
//!
//! Nodes come from vanilla's `PoolAlloc` (size classes by `(size - 1) >> 3`), exactly like the game's own,
//! because vanilla may free them. Never free a vanilla-allocated node through Rust's allocator or the
//! reverse (see `AGENTS.md`, cross-allocator memory safety). `node_size` arguments name the size class the
//! nodes were allocated with: [`SET_NODE_SIZE`] for a set, [`MAP_NODE_SIZE`] for a map with a `u32` value.
//!
//! Keys are compared as unsigned 32-bit integers (`key < other`), which is vanilla's `std::less<T*>`.
//! Host unit tests allocate nodes from the Rust allocator instead of `PoolAlloc` (`cfg(test)`), which
//! needs a running game.

use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::{construct_default, construct_range, free_buffer};
#[cfg(not(test))]
use openzt_detour::generated::poolalloc::{ALLOCATE as POOLALLOC_ALLOCATE, DEALLOCATE as POOLALLOC_DEALLOCATE};

#[cfg(not(test))]
fn alloc_node(node_size: u32) -> u32 {
    unsafe { POOLALLOC_ALLOCATE.original()(node_size) as u32 }
}

#[cfg(not(test))]
fn free_node(node: u32, node_size: u32) {
    unsafe { POOLALLOC_DEALLOCATE.original()(node as *const u32, node_size) };
}

#[cfg(test)]
fn node_layout(node_size: u32) -> std::alloc::Layout {
    std::alloc::Layout::from_size_align(node_size as usize, 4).expect("valid node layout")
}

#[cfg(test)]
fn alloc_node(node_size: u32) -> u32 {
    unsafe { std::alloc::alloc_zeroed(node_layout(node_size)) as u32 }
}

#[cfg(test)]
fn free_node(node: u32, node_size: u32) {
    unsafe { std::alloc::dealloc(node as *mut u8, node_layout(node_size)) };
}

/// Walks a vanilla tree in sorted (in-order) order, yielding each node's own address - never the head
/// itself. `head_ptr` is the head node (`*container`). This is a direct, line-for-line translation of the
/// in-order-successor walk in `ZTHabitat_hiliteAmphibiousNeighbors.c`/`_hiliteShowNeighbors.c` (start at
/// the head's leftmost descendant; each step takes the right child's own leftmost descendant if a right
/// child exists, else climbs via `parent` while the current node is its parent's *right* child; terminate
/// when back at `head_ptr`), not a textbook re-derivation, to avoid an off-by-one divergence from the
/// shapes vanilla's own insert and erase produce.
///
/// Reads node memory lazily, one step per `next()`, so the tree must not be modified while iterating.
pub fn walk_nodes(head_ptr: u32) -> impl Iterator<Item = u32> {
    let mut current = get_from_memory::<u32>(head_ptr + 0x8);
    std::iter::from_fn(move || {
        if current == head_ptr {
            return None;
        }
        let node = current;

        let right_child = get_from_memory::<u32>(node + 0xc);
        if right_child == 0 {
            let mut parent = get_from_memory::<u32>(node + 0x4);
            let mut cursor = node;
            if cursor == get_from_memory::<u32>(parent + 0xc) {
                loop {
                    cursor = parent;
                    parent = get_from_memory::<u32>(cursor + 0x4);
                    if cursor != get_from_memory::<u32>(parent + 0xc) {
                        break;
                    }
                }
            }
            current = if get_from_memory::<u32>(cursor + 0xc) != parent { parent } else { cursor };
        } else {
            let mut right = right_child;
            let mut left_child = get_from_memory::<u32>(right + 0x8);
            let successor;
            loop {
                if left_child == 0 {
                    successor = right;
                    break;
                }
                right = left_child;
                left_child = get_from_memory::<u32>(left_child + 0x8);
            }
            current = successor;
        }
        Some(node)
    })
}

/// Keys (node `+0x10`, read as a `u32`) of the `std::set` or `std::map` whose head node is `head_ptr`, in
/// [`walk_nodes`]' order. Reads node memory lazily, one step per `next()`.
pub fn set_members(head_ptr: u32) -> impl Iterator<Item = u32> {
    walk_nodes(head_ptr).map(|node| get_from_memory::<u32>(node + 0x10))
}

/// Size of a `std::set<ZTHabitat*>` node (`color`, `parent`, `left`, `right`, `key`), allocated from
/// `PoolAlloc`'s size-class-2 freelist.
pub const SET_NODE_SIZE: u32 = 0x14;
pub const MAP_NODE_SIZE: u32 = 0x18;
const RB_RED: u8 = 0;
const RB_BLACK: u8 = 1;

fn rb_parent(node: u32) -> u32 {
    get_from_memory(node + 0x4)
}
fn rb_left(node: u32) -> u32 {
    get_from_memory(node + 0x8)
}
fn rb_right(node: u32) -> u32 {
    get_from_memory(node + 0xc)
}
fn rb_key(node: u32) -> u32 {
    get_from_memory(node + 0x10)
}
fn rb_color(node: u32) -> u8 {
    get_from_memory(node)
}

/// `_Lrotate` (`0x00403347`): `root_addr` is the address of the head's `_Parent` slot.
fn rb_rotate_left(x: u32, root_addr: u32) {
    let y = rb_right(x);
    save_to_memory(x + 0xc, rb_left(y));
    if rb_left(y) != 0 {
        save_to_memory(rb_left(y) + 0x4, x);
    }
    save_to_memory(y + 0x4, rb_parent(x));
    if x == get_from_memory::<u32>(root_addr) {
        save_to_memory(root_addr, y);
    } else if x == rb_left(rb_parent(x)) {
        save_to_memory(rb_parent(x) + 0x8, y);
    } else {
        save_to_memory(rb_parent(x) + 0xc, y);
    }
    save_to_memory(y + 0x8, x);
    save_to_memory(x + 0x4, y);
}

/// `_Rrotate` (`0x0040338e`), mirror of [`rb_rotate_left`].
fn rb_rotate_right(x: u32, root_addr: u32) {
    let y = rb_left(x);
    save_to_memory(x + 0x8, rb_right(y));
    if rb_right(y) != 0 {
        save_to_memory(rb_right(y) + 0x4, x);
    }
    save_to_memory(y + 0x4, rb_parent(x));
    if x == get_from_memory::<u32>(root_addr) {
        save_to_memory(root_addr, y);
    } else if x == rb_right(rb_parent(x)) {
        save_to_memory(rb_parent(x) + 0xc, y);
    } else {
        save_to_memory(rb_parent(x) + 0x8, y);
    }
    save_to_memory(y + 0xc, x);
    save_to_memory(x + 0x4, y);
}

/// Iterator decrement (`FUN_00403103`), including the `end()` (header) case.
fn rb_decrement(node: u32) -> u32 {
    if rb_color(node) == RB_RED && rb_parent(rb_parent(node)) == node {
        return rb_right(node);
    }
    let left = rb_left(node);
    if left == 0 {
        let mut parent = rb_parent(node);
        if node == rb_left(parent) {
            let mut cursor = parent;
            loop {
                parent = rb_parent(cursor);
                let was_left = cursor == rb_left(parent);
                cursor = parent;
                if !was_left {
                    break;
                }
            }
        }
        parent
    } else {
        let mut result = left;
        let mut next = rb_right(result);
        while next != 0 {
            result = next;
            next = rb_right(next);
        }
        result
    }
}

/// Links a freshly `PoolAlloc`-allocated node holding `key` under `parent` and rebalances - the body of
/// `msvc_std::tree::meth_0x4fbeee` (`_Tree::_Insert` + inlined `_Insert_fixup`) with `force_left == 0`.
///
/// `node_size` is `SET_NODE_SIZE` for a set and `MAP_NODE_SIZE` for the show-portal map, whose
/// nodes carry a zero-initialised value word at `+0x14`. Returns the new node.
fn rb_set_insert_node(container: u32, parent: u32, key: u32, node_size: u32) -> u32 {
    rb_insert_node_by(container, parent, key, node_size, &|a, b| a < b)
}

/// [`rb_set_insert_node`] for any key order: `key_less(a, b)` is the container's comparator over the raw key words.
fn rb_insert_node_by(container: u32, parent: u32, key: u32, node_size: u32, key_less: &dyn Fn(u32, u32) -> bool) -> u32 {
    let head: u32 = get_from_memory(container);
    let go_left = parent == head || key_less(key, rb_key(parent));
    rb_insert_node_with(container, parent, node_size, go_left, |node| {
        save_to_memory(node + 0x10, key);
        if node_size == MAP_NODE_SIZE {
            save_to_memory(node + 0x14, 0u32);
        }
    })
}

/// The link-and-rebalance half of [`rb_insert_node_by`] for any node payload: a node of `node_size` bytes comes from
/// `PoolAlloc`, `init` fills its payload (`+0x10` onwards), and the node goes in as `parent`'s left child when
/// `go_left`, else its right child. The caller has already compared the key and chosen the side.
fn rb_insert_node_with(container: u32, parent: u32, node_size: u32, go_left: bool, init: impl FnOnce(u32)) -> u32 {
    let head: u32 = get_from_memory(container);
    let root_addr = head + 0x4;
    let node = alloc_node(node_size);
    if node != 0 {
        init(node);
    }

    if go_left {
        save_to_memory(parent + 0x8, node);
        if parent == head {
            save_to_memory(head + 0x4, node);
            save_to_memory(head + 0xc, node);
        } else if parent == rb_left(head) {
            save_to_memory(head + 0x8, node);
        }
    } else {
        save_to_memory(parent + 0xc, node);
        if parent == rb_right(head) {
            save_to_memory(head + 0xc, node);
        }
    }
    save_to_memory(node + 0x4, parent);
    save_to_memory(node + 0x8, 0u32);
    save_to_memory(node + 0xc, 0u32);
    save_to_memory(node, RB_RED);

    let mut x = node;
    while x != get_from_memory::<u32>(root_addr) {
        let p = rb_parent(x);
        if rb_color(p) != RB_RED {
            break;
        }
        let grandparent = rb_parent(p);
        let p_is_left = p == rb_left(grandparent);
        let uncle = if p_is_left { rb_right(grandparent) } else { rb_left(grandparent) };
        if uncle == 0 || rb_color(uncle) != RB_RED {
            let inner = if p_is_left { x == rb_right(p) } else { x == rb_left(p) };
            if inner {
                if p_is_left {
                    rb_rotate_left(p, root_addr);
                } else {
                    rb_rotate_right(p, root_addr);
                }
                x = p;
            }
            save_to_memory(rb_parent(x), RB_BLACK);
            let gp = rb_parent(rb_parent(x));
            save_to_memory(gp, RB_RED);
            if p_is_left {
                rb_rotate_right(gp, root_addr);
            } else {
                rb_rotate_left(gp, root_addr);
            }
        } else {
            save_to_memory(p, RB_BLACK);
            save_to_memory(uncle, RB_BLACK);
            save_to_memory(rb_parent(p), RB_RED);
            x = rb_parent(p);
        }
    }
    save_to_memory(get_from_memory::<u32>(root_addr), RB_BLACK);
    save_to_memory(container + 0x4, get_from_memory::<u32>(container + 0x4) + 1);
    node
}

/// Builds an empty tree in the unconstructed `{head*, size}` at `container`, its head from `PoolAlloc`.
pub fn rb_tree_new(container: u32, node_size: u32) {
    let head = alloc_node(node_size);
    save_to_memory(head, RB_RED);
    save_to_memory(head + 0x4, 0u32);
    save_to_memory(head + 0x8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(container, head);
    save_to_memory(container + 0x4, 0u32);
}

/// `multimap<u32, V>::insert({key, value})`: a new node holding the pair, after any with the same key.
pub fn rb_multimap_insert_words(container: u32, key: u32, value: &[u32]) -> u32 {
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if key < rb_key(node) { rb_left(node) } else { rb_right(node) };
    }
    let go_left = parent == head || key < rb_key(parent);
    rb_insert_node_with(container, parent, 0x14 + 4 * value.len() as u32, go_left, |node| {
        save_to_memory(node + 0x10, key);
        for (offset, &word) in (0x14u32..).step_by(4).zip(value) {
            save_to_memory(node + offset, word);
        }
    })
}

/// The node holding `key` in a vanilla-layout tree container at `container`, if any (`lower_bound`
/// followed by an equality check, as `get_show_portal`'s own inline descent does).
pub fn rb_find(container: u32, key: u32) -> Option<u32> {
    let head: u32 = get_from_memory(container);
    let mut candidate = head;
    let mut node = rb_parent(head);
    while node != 0 {
        if rb_key(node) < key {
            node = rb_right(node);
        } else {
            candidate = node;
            node = rb_left(node);
        }
    }
    (candidate != head && rb_key(candidate) <= key).then_some(candidate)
}

/// The unsigned byte-wise `strcmp` order of the NUL-terminated strings at `a` and `b`: the comparator of vanilla's
/// `map<const char*, T>` (`searchConfigMethod`, `0x409922`).
pub fn compare_c_strings(a: u32, b: u32) -> std::cmp::Ordering {
    let mut offset = 0;
    loop {
        let (left, right) = (get_from_memory::<u8>(a + offset), get_from_memory::<u8>(b + offset));
        if left != right {
            return left.cmp(&right);
        }
        if left == 0 {
            return std::cmp::Ordering::Equal;
        }
        offset += 1;
    }
}

/// The first node of a `map<const char*, T>` at `container` whose key is not before the C string `key`, or the head
/// node when there is none (`0x409922`).
pub fn rb_lower_bound_c_string(container: u32, key: u32) -> u32 {
    let head: u32 = get_from_memory(container);
    let mut candidate = head;
    let mut node = rb_parent(head);
    while node != 0 {
        if compare_c_strings(rb_key(node), key) == std::cmp::Ordering::Less {
            node = rb_right(node);
        } else {
            candidate = node;
            node = rb_left(node);
        }
    }
    candidate
}

/// The node of a `map<const char*, T>` at `container` whose key spells the C string `key`.
pub fn rb_find_c_string(container: u32, key: u32) -> Option<u32> {
    let head: u32 = get_from_memory(container);
    let node = rb_lower_bound_c_string(container, key);
    (node != head && compare_c_strings(key, rb_key(node)) != std::cmp::Ordering::Less).then_some(node)
}

/// `map<const char*, T>::operator[]`'s insert half over a map with `0x18`-byte nodes: the node for the C string `key`
/// (the pointer is stored as the key, not copied), inserting a zero-valued node from `PoolAlloc` when absent.
pub fn rb_c_string_map_find_or_insert(container: u32, key: u32) -> u32 {
    rb_c_string_map_find_or_insert_with(container, key, MAP_NODE_SIZE, |node| save_to_memory(node + 0x14, 0u32)).0
}

/// [`rb_c_string_map_find_or_insert`] over `node_size`-byte nodes whose value `init` fills. `init` is only run, and a
/// node only allocated, when the key is absent. Returns the node and whether it was inserted.
pub fn rb_c_string_map_find_or_insert_with(container: u32, key: u32, node_size: u32, init: impl FnOnce(u32)) -> (u32, bool) {
    if let Some(node) = rb_find_c_string(container, key) {
        return (node, false);
    }
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if compare_c_strings(key, rb_key(node)) == std::cmp::Ordering::Less { rb_left(node) } else { rb_right(node) };
    }
    let go_left = parent == head || compare_c_strings(key, rb_key(parent)) == std::cmp::Ordering::Less;
    let node = rb_insert_node_with(container, parent, node_size, go_left, |node| {
        save_to_memory(node + 0x10, key);
        init(node);
    });
    (node, true)
}

/// `std::map<ZTHabitat*, ZTFence*>::operator[]`'s insert half over the show-portal map at `container`
/// (`ZTHabitat+0x20`, `0x18`-byte nodes): returns the node for `key`, inserting a zero-valued one
/// when absent. The new node's position is the plain leaf insert of a unique key, so its shape matches
/// vanilla's `tree24::insert`.
pub fn rb_map_find_or_insert(container: u32, key: u32) -> u32 {
    if let Some(node) = rb_find(container, key) {
        return node;
    }
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if key < rb_key(node) { rb_left(node) } else { rb_right(node) };
    }
    rb_set_insert_node(container, parent, key, MAP_NODE_SIZE)
}

/// `map<T*, V>::insert({key, value})` over nodes holding an unsigned key and the value words from `+0x14`: the node
/// already holding `key`, else a new one holding the pair. Stands for vanilla's hinted insert too, for the reason
/// [`rb_int_map_insert`] gives.
pub fn rb_map_insert_words(container: u32, key: u32, value: &[u32]) -> u32 {
    rb_map_find_or_insert_with(container, key, 0x14 + 4 * value.len() as u32, |node| {
        for (word, &value) in (0u32..).zip(value) {
            save_to_memory(node + 0x14 + word * 4, value);
        }
    })
    .0
}

/// The node holding the unsigned `key`, else a new `node_size`-byte one whose value `init` fills. `init` is only run,
/// and a node only allocated, when the key is absent. Returns the node and whether it was inserted.
pub fn rb_map_find_or_insert_with(container: u32, key: u32, node_size: u32, init: impl FnOnce(u32)) -> (u32, bool) {
    if let Some(node) = rb_find(container, key) {
        return (node, false);
    }
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if key < rb_key(node) { rb_left(node) } else { rb_right(node) };
    }
    let go_left = parent == head || key < rb_key(parent);
    let node = rb_insert_node_with(container, parent, node_size, go_left, |node| {
        init(node);
        save_to_memory(node + 0x10, key);
    });
    (node, true)
}

/// Checks the structure of the tree at `container`: every parent pointer, no red node with a red child, equal black
/// heights, the head's root, leftmost and rightmost slots and the size word. Returns the node count. Key order is the
/// caller's to check.
pub fn rb_validate(container: u32) -> Result<u32, String> {
    fn walk(node: u32, parent: u32, count: &mut u32) -> Result<u32, String> {
        if node == 0 {
            return Ok(1);
        }
        *count += 1;
        if rb_parent(node) != parent {
            return Err(format!("node {node:#x}: parent {:#x}, expected {parent:#x}", rb_parent(node)));
        }
        if rb_color(node) == RB_RED && [rb_left(node), rb_right(node)].into_iter().any(|child| child != 0 && rb_color(child) == RB_RED) {
            return Err(format!("red node {node:#x} has a red child"));
        }
        let (left, right) = (walk(rb_left(node), node, count)?, walk(rb_right(node), node, count)?);
        if left != right {
            return Err(format!("unequal black height under {node:#x}: {left} and {right}"));
        }
        Ok(left + u32::from(rb_color(node) != RB_RED))
    }
    let head: u32 = get_from_memory(container);
    let root = rb_parent(head);
    let mut count = 0;
    if root != 0 {
        if rb_color(root) != RB_BLACK {
            return Err("root is red".to_string());
        }
        walk(root, head, &mut count)?;
        let nodes: Vec<u32> = walk_nodes(head).collect();
        if nodes.first() != Some(&rb_left(head)) || nodes.last() != Some(&rb_right(head)) {
            return Err("leftmost or rightmost slot of the head is wrong".to_string());
        }
    } else if rb_left(head) != head || rb_right(head) != head {
        return Err("empty tree: leftmost or rightmost does not point back at the head".to_string());
    }
    let size = get_from_memory::<u32>(container + 4);
    if size != count {
        return Err(format!("size word {size}, {count} nodes"));
    }
    Ok(count)
}

/// The first node of a map keyed by signed `int` at `container` whose key is not below `key`, or the head node when
/// there is none.
fn rb_lower_bound_int(container: u32, key: i32) -> u32 {
    let head: u32 = get_from_memory(container);
    let mut candidate = head;
    let mut node = rb_parent(head);
    while node != 0 {
        if (rb_key(node) as i32) < key {
            node = rb_right(node);
        } else {
            candidate = node;
            node = rb_left(node);
        }
    }
    candidate
}

/// The nodes of a `multimap` keyed by signed `int` at `container` that hold `key`: the first one and the node after the
/// last, which are equal when there is none.
pub fn rb_int_multimap_range(container: u32, key: i32) -> (u32, u32) {
    let mut end: u32 = get_from_memory(container);
    let mut node = rb_parent(end);
    while node != 0 {
        if key < rb_key(node) as i32 {
            end = node;
            node = rb_left(node);
        } else {
            node = rb_right(node);
        }
    }
    (rb_lower_bound_int(container, key), end)
}

/// The node of a map keyed by signed `int` at `container` whose key equals `key`, or `None` when absent.
pub fn rb_int_map_find(container: u32, key: i32) -> Option<u32> {
    let head: u32 = get_from_memory(container);
    let candidate = rb_lower_bound_int(container, key);
    if candidate != head && rb_key(candidate) as i32 == key {
        Some(candidate)
    } else {
        None
    }
}

/// `map<int, T>::operator[]`'s insert half over a map with `0x18`-byte nodes (`ZTPathType`'s shape map at `+0x16c`):
/// the node for the signed key, inserting a zero-valued node from `PoolAlloc` when absent. Keys order as signed ints, as
/// `std::less<int>` does; [`rb_map_find_or_insert`] orders unsigned (pointer keys).
pub fn rb_int_map_find_or_insert(container: u32, key: i32) -> u32 {
    rb_int_map_insert(container, key, 0)
}

/// `map<int, T>::insert({key, value})` over `0x18`-byte nodes: the node already holding `key`, else a new one holding the
/// pair. Stands for vanilla's hinted insert too (`0x00409fa1`): a new unique key has one leaf position and an existing one
/// is returned as it is, so the hint never changes the tree.
pub fn rb_int_map_insert(container: u32, key: i32, value: u32) -> u32 {
    rb_int_map_insert_words(container, key, &[value])
}

/// [`rb_int_map_insert`] for a value of any number of words, held from `+0x14` (the habitat suitability map's record).
pub fn rb_int_map_insert_words(container: u32, key: i32, value: &[u32]) -> u32 {
    let head: u32 = get_from_memory(container);
    let candidate = rb_lower_bound_int(container, key);
    if candidate != head && key >= rb_key(candidate) as i32 {
        return candidate;
    }
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if key < rb_key(node) as i32 { rb_left(node) } else { rb_right(node) };
    }
    let go_left = parent == head || key < rb_key(parent) as i32;
    rb_insert_node_with(container, parent, 0x14 + 4 * value.len() as u32, go_left, |node| {
        save_to_memory(node + 0x10, key as u32);
        for (word, &value) in (0u32..).zip(value) {
            save_to_memory(node + 0x14 + word * 4, value);
        }
    })
}

fn rb_u16_key(node: u32) -> u16 {
    get_from_memory(node + 0x10)
}

fn rb_lower_bound_u16(container: u32, key: u16) -> u32 {
    let head: u32 = get_from_memory(container);
    let mut candidate = head;
    let mut node = rb_parent(head);
    while node != 0 {
        if rb_u16_key(node) < key {
            node = rb_right(node);
        } else {
            candidate = node;
            node = rb_left(node);
        }
    }
    candidate
}

/// The node of a `map<u16, T>` at `container` whose key equals `key`, or `None` when absent.
pub fn rb_u16_map_find(container: u32, key: u16) -> Option<u32> {
    let head: u32 = get_from_memory(container);
    let candidate = rb_lower_bound_u16(container, key);
    if candidate != head && rb_u16_key(candidate) == key {
        Some(candidate)
    } else {
        None
    }
}

/// The node of a `map<u16, T>` at `container` holding `key`, else a new `node_size`-byte node whose value `init` fills.
/// `init` runs only when the key is absent. Returns `(node, inserted)`.
pub fn rb_u16_map_find_or_insert_with(container: u32, key: u16, node_size: u32, init: impl FnOnce(u32)) -> (u32, bool) {
    if let Some(node) = rb_u16_map_find(container, key) {
        return (node, false);
    }
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if key < rb_u16_key(node) { rb_left(node) } else { rb_right(node) };
    }
    let go_left = parent == head || key < rb_u16_key(parent);
    let node = rb_insert_node_with(container, parent, node_size, go_left, |node| {
        save_to_memory(node + 0x10, key);
        init(node);
    });
    (node, true)
}

/// `map<u16, u32>::operator[]` (`0x005a7d8c`) over `0x18`-byte nodes: returns the node for `key`, inserting a
/// zero-valued node from `PoolAlloc` when absent.
pub fn rb_u16_map_find_or_insert_u32(container: u32, key: u16) -> u32 {
    rb_u16_map_find_or_insert_with(container, key, MAP_NODE_SIZE, |node| save_to_memory(node + 0x14, 0u32)).0
}

/// `map<u16, std::string>::operator[]` (`0x005a7df7`) over `0x20`-byte nodes: returns the node for `key`, inserting a
/// default-constructed `std::string` node from `PoolAlloc` when absent.
pub fn rb_u16_map_find_or_insert_string(container: u32, key: u16) -> u32 {
    rb_u16_map_find_or_insert_with(container, key, 0x20, |node| {
        construct_default(node + 0x14);
    })
    .0
}

/// A node of a `map<string, int>`: `0x20` bytes with the key string (`{begin, end, capacity}`) at `+0x10` and the value
/// at `+0x1c`.
pub const STRING_MAP_NODE_SIZE: u32 = 0x20;
/// Offset of a `map<string, int>` node's value.
pub const STRING_MAP_VALUE: u32 = 0x1c;

/// The order of a node's key string (at `+0x10`) against `key`, compared where the string lies: every config value is
/// looked up in the string table.
fn compare_string_key(node: u32, key: &[u8]) -> std::cmp::Ordering {
    let (begin, end): (u32, u32) = (get_from_memory(node + 0x10), get_from_memory(node + 0x14));
    let stored: &[u8] = if begin == 0 || end <= begin { &[] } else { unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) } };
    stored.cmp(key)
}

/// `lower_bound(key)` on a `map<string, T>` (`0x004053e4`): the first node whose key is `>= key`, or `head` when
/// every key is smaller.
pub fn rb_string_map_lower_bound(container: u32, key: &[u8]) -> u32 {
    let head: u32 = get_from_memory(container);
    let mut candidate = head;
    let mut node = rb_parent(head);
    while node != 0 {
        if compare_string_key(node, key).is_lt() {
            node = rb_right(node);
        } else {
            candidate = node;
            node = rb_left(node);
        }
    }
    candidate
}

/// The node of the `map<string, T>` at `container` whose key spells `key`. The order is vanilla's string compare:
/// unsigned bytes over the common length, then the shorter string first.
pub fn rb_string_map_find(container: u32, key: &[u8]) -> Option<u32> {
    let head: u32 = get_from_memory(container);
    let candidate = rb_string_map_lower_bound(container, key);
    (candidate != head && compare_string_key(candidate, key).is_le()).then_some(candidate)
}

/// `map<string, int>::operator[]`'s insert half: the node for `key`, and whether it was just inserted. A new node comes
/// from `PoolAlloc`, its key is the three words `make_key` builds (a vanilla-allocated string, which the tree owns from
/// then on) and its value is `0`.
pub fn rb_string_map_find_or_insert(container: u32, key: &[u8], make_key: &dyn Fn(&[u8]) -> [u32; 3]) -> (u32, bool) {
    rb_string_map_find_or_insert_with(container, key, STRING_MAP_NODE_SIZE, |node| {
        for (index, word) in make_key(key).into_iter().enumerate() {
            save_to_memory(node + 0x10 + index as u32 * 4, word);
        }
        save_to_memory(node + STRING_MAP_VALUE, 0u32);
    })
}

/// [`rb_string_map_find_or_insert`] over `node_size`-byte nodes of any `map<string, T>`: `init` fills the whole payload,
/// the key string at `+0x10` included, and is only run when the key is absent.
pub fn rb_string_map_find_or_insert_with(container: u32, key: &[u8], node_size: u32, init: impl FnOnce(u32)) -> (u32, bool) {
    if let Some(node) = rb_string_map_find(container, key) {
        return (node, false);
    }
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if compare_string_key(node, key).is_gt() { rb_left(node) } else { rb_right(node) };
    }
    let go_left = parent == head || compare_string_key(parent, key).is_gt();
    (rb_insert_node_with(container, parent, node_size, go_left, init), true)
}

/// A node of a `set<string>`: `0x1c` bytes with the key string (`{begin, end, capacity}`) at `+0x10`.
pub const STRING_SET_NODE_SIZE: u32 = 0x1c;

/// `set<string>::insert` (`0x00537d5f`) over the set at `container`: unless a node already spells `key`, a node from
/// `PoolAlloc` takes a vanilla-allocated copy of it. Returns whether it was inserted.
pub fn rb_string_set_insert(container: u32, key: &[u8]) -> bool {
    if rb_string_map_find(container, key).is_some() {
        return false;
    }
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        node = if compare_string_key(node, key).is_gt() { rb_left(node) } else { rb_right(node) };
    }
    let go_left = parent == head || compare_string_key(parent, key).is_gt();
    let first = key.as_ptr() as u32;
    rb_insert_node_with(container, parent, STRING_SET_NODE_SIZE, go_left, |node| {
        save_to_memory(node + 0x10, [0u32; 3]);
        construct_range(node + 0x10, first, first + key.len() as u32);
    });
    true
}

/// `clear()` of the `set<string>` at `container`: each right subtree first, then the node's string and the node, then
/// down the left spine (`0x005372e3`).
pub fn rb_string_set_clear(container: u32) {
    fn erase(mut node: u32) {
        while node != 0 {
            erase(rb_right(node));
            let left = rb_left(node);
            free_buffer(node + 0x10);
            free_node(node, STRING_SET_NODE_SIZE);
            node = left;
        }
    }
    if get_from_memory::<u32>(container + 0x4) == 0 {
        return;
    }
    let head: u32 = get_from_memory(container);
    erase(rb_parent(head));
    save_to_memory(head + 0x8, head);
    save_to_memory(head + 0x4, 0u32);
    save_to_memory(head + 0xc, head);
    save_to_memory(container + 0x4, 0u32);
}

/// `std::set<ptr>::insert` over a vanilla-layout set whose `{head*, size}` pair lives at `container`
/// (`ZTHabitat+0x8` amphibious neighbours, `+0x14` show neighbours). Returns whether `key` was newly
/// inserted. Matches `addAmphibiousNeighbor`'s inline find-then-`_Insert` (and `0x005b355e` for the show
/// set).
pub fn rb_set_insert(container: u32, key: u32) -> bool {
    rb_set_insert_by(container, key, &|a, b| a < b).1
}

/// `_Tree::insert` of a unique key into a set ordered by `key_less` over the raw key words: descend to the would-be
/// parent, and for a left-going leaf that isn't the leftmost node compare against its in-order predecessor before
/// inserting. Returns the node holding the key (the new one, or the one already there) and whether it was inserted.
pub fn rb_set_insert_by(container: u32, key: u32, key_less: &dyn Fn(u32, u32) -> bool) -> (u32, bool) {
    let head: u32 = get_from_memory(container);
    let mut parent = head;
    let mut went_left = true;
    let mut node = rb_parent(head);
    while node != 0 {
        parent = node;
        went_left = key_less(key, rb_key(node));
        node = if went_left { rb_left(node) } else { rb_right(node) };
    }
    let mut predecessor = parent;
    if went_left {
        if parent == rb_left(head) {
            return (rb_insert_node_by(container, parent, key, SET_NODE_SIZE, key_less), true);
        }
        predecessor = rb_decrement(parent);
    }
    if key_less(rb_key(predecessor), key) {
        (rb_insert_node_by(container, parent, key, SET_NODE_SIZE, key_less), true)
    } else {
        (predecessor, false)
    }
}

/// Frees `node`'s whole subtree: right subtree recursively, then the node, then loops down the left
/// spine - `msvc_std::tree20::_Erase_0x49304a`'s shape. `node_size` is the pool size class the nodes came
/// from (`0x14` for the sets, `0x18` for the show-portal map; both land in the same bucket).
pub fn rb_erase_subtree(mut node: u32, node_size: u32) {
    while node != 0 {
        rb_erase_subtree(rb_right(node), node_size);
        let left = rb_left(node);
        free_node(node, node_size);
        node = left;
    }
}

/// `clear()` of a vanilla-layout tree container at `container` (`{head*, size}`): a no-op when
/// `size == 0`, else frees every node back to `PoolAlloc` and resets the head to the empty shape.
pub fn rb_tree_clear(container: u32, node_size: u32) {
    if get_from_memory::<u32>(container + 0x4) == 0 {
        return;
    }
    let head: u32 = get_from_memory(container);
    rb_erase_subtree(rb_parent(head), node_size);
    save_to_memory(head + 0x8, head);
    save_to_memory(head + 0x4, 0u32);
    save_to_memory(head + 0xc, head);
    save_to_memory(container + 0x4, 0u32);
}

/// The destructor of a vanilla-layout tree container: [`rb_tree_clear`], then the head node goes back too. The
/// container's words are left as they are.
pub fn rb_tree_destroy(container: u32, node_size: u32) {
    rb_tree_clear(container, node_size);
    let head: u32 = get_from_memory(container);
    if head != 0 {
        free_node(head, node_size);
    }
}

/// Allocates a copy of a node's colour and payload (`+0x10` onwards), with no children. The parent is not set.
fn rb_copy_node(source: u32, node_size: u32) -> u32 {
    let node = alloc_node(node_size);
    for offset in (0x10..node_size).step_by(4) {
        save_to_memory(node + offset, get_from_memory::<u32>(source + offset));
    }
    save_to_memory(node, rb_color(source));
    save_to_memory(node + 0x8, 0u32);
    save_to_memory(node + 0xc, 0u32);
    node
}

/// Copies the subtree of a map with `node_size`-byte nodes rooted at `source` and hangs it under `parent`
/// (`0x00604f2d`, `0x0058cb06`): each right subtree recursively, then down the left spine. Returns the new root.
pub fn rb_map_copy_subtree(source: u32, parent: u32, node_size: u32) -> u32 {
    let root = rb_copy_node(source, node_size);
    save_to_memory(root + 0x4, parent);
    if rb_right(source) != 0 {
        save_to_memory(root + 0xc, rb_map_copy_subtree(rb_right(source), root, node_size));
    }
    let mut tail = root;
    let mut source = rb_left(source);
    while source != 0 {
        let node = rb_copy_node(source, node_size);
        save_to_memory(tail + 0x8, node);
        save_to_memory(node + 0x4, tail);
        if rb_right(source) != 0 {
            save_to_memory(node + 0xc, rb_map_copy_subtree(rb_right(source), node, node_size));
        }
        tail = node;
        source = rb_left(source);
    }
    root
}

/// Fills the empty map at `destination` with a copy of the tree of the map at `source` and links its head's root,
/// leftmost and rightmost slots. The size word is left to the caller. Returns whether there was anything to copy.
pub fn rb_map_copy_tree(destination: u32, source: u32, node_size: u32) -> bool {
    let head: u32 = get_from_memory(destination);
    let source_root = rb_parent(get_from_memory(source));
    if source_root == 0 {
        save_to_memory(head + 0x4, 0u32);
        save_to_memory(head + 0x8, head);
        save_to_memory(head + 0xc, head);
        return false;
    }
    let root = rb_map_copy_subtree(source_root, head, node_size);
    save_to_memory(head + 0x4, root);
    let (mut leftmost, mut rightmost) = (root, root);
    while rb_left(leftmost) != 0 {
        leftmost = rb_left(leftmost);
    }
    while rb_right(rightmost) != 0 {
        rightmost = rb_right(rightmost);
    }
    save_to_memory(head + 0x8, leftmost);
    save_to_memory(head + 0xc, rightmost);
    true
}

/// Iterator increment (`msvc_std::tree::meth_0x427950`), including the climb off the rightmost node
/// onto the header.
pub fn rb_increment(node: u32) -> u32 {
    let right = rb_right(node);
    if right != 0 {
        let mut result = right;
        while rb_left(result) != 0 {
            result = rb_left(result);
        }
        return result;
    }
    let mut cursor = node;
    let mut parent = rb_parent(node);
    if cursor == rb_right(parent) {
        loop {
            cursor = parent;
            parent = rb_parent(cursor);
            if cursor != rb_right(parent) {
                break;
            }
        }
    }
    if rb_right(cursor) != parent {
        cursor = parent;
    }
    cursor
}

fn rb_set_color(node: u32, color: u8) {
    save_to_memory(node, color);
}

/// A null child counts as black, as in the vanilla rebalance's `x == 0 || *x == 1` tests.
fn rb_is_black(node: u32) -> bool {
    node == 0 || rb_color(node) != RB_RED
}

/// Unlinks `z` from the tree under `head` and rebalances - `FUN_0040a3da` (`_Rebalance_for_erase`),
/// with `head+4`/`+8`/`+0xc` as its root/leftmost/rightmost slots. Returns the node to free (always
/// `z`); the caller owns the free and the size decrement.
fn rb_rebalance_for_erase(z: u32, head: u32) -> u32 {
    let root_addr = head + 0x4;
    let min_addr = head + 0x8;
    let max_addr = head + 0xc;
    let root = || get_from_memory::<u32>(root_addr);

    let mut y = z;
    let mut x: u32;
    let mut x_parent: u32;
    let z_left = rb_left(z);

    if z_left == 0 {
        x = rb_right(z);
    } else {
        let z_right = rb_right(z);
        x = z_left;
        if z_right != 0 {
            y = z_right;
            while rb_left(y) != 0 {
                y = rb_left(y);
            }
            x = rb_right(y);
            if y != z {
                save_to_memory(z_left + 0x4, y);
                save_to_memory(y + 0x8, rb_left(z));
                x_parent = y;
                if y != z_right {
                    x_parent = rb_parent(y);
                    if x != 0 {
                        save_to_memory(x + 0x4, x_parent);
                    }
                    save_to_memory(rb_parent(y) + 0x8, x);
                    save_to_memory(y + 0xc, rb_right(z));
                    save_to_memory(rb_right(z) + 0x4, y);
                }
                if root() == z {
                    save_to_memory(root_addr, y);
                } else {
                    let parent = rb_parent(z);
                    if rb_left(parent) == z {
                        save_to_memory(parent + 0x8, y);
                    } else {
                        save_to_memory(parent + 0xc, y);
                    }
                }
                save_to_memory(y + 0x4, rb_parent(z));
                let (y_color, z_color) = (rb_color(y), rb_color(z));
                rb_set_color(y, z_color);
                rb_set_color(z, y_color);
                return rb_erase_fixup(z, x, x_parent, head);
            }
        }
    }

    x_parent = rb_parent(y);
    if x != 0 {
        save_to_memory(x + 0x4, x_parent);
    }
    if root() == z {
        save_to_memory(root_addr, x);
    } else {
        let parent = rb_parent(z);
        if rb_left(parent) == z {
            save_to_memory(parent + 0x8, x);
        } else {
            save_to_memory(parent + 0xc, x);
        }
    }
    if get_from_memory::<u32>(min_addr) == z {
        if rb_right(z) == 0 {
            save_to_memory(min_addr, rb_parent(z));
        } else {
            let mut leftmost = x;
            while rb_left(leftmost) != 0 {
                leftmost = rb_left(leftmost);
            }
            save_to_memory(min_addr, leftmost);
        }
    }
    if get_from_memory::<u32>(max_addr) == z {
        if rb_left(z) == 0 {
            save_to_memory(max_addr, rb_parent(z));
        } else {
            let mut rightmost = x;
            while rb_right(rightmost) != 0 {
                rightmost = rb_right(rightmost);
            }
            save_to_memory(max_addr, rightmost);
        }
    }
    rb_erase_fixup(y, x, x_parent, head)
}

/// Tail of [`rb_rebalance_for_erase`] (`LAB_0040a428`): restores the black-height invariant when the
/// physically removed node `y` was black. `x` is the node that took its place (possibly null) under
/// `x_parent`.
fn rb_erase_fixup(y: u32, mut x: u32, mut x_parent: u32, head: u32) -> u32 {
    let root_addr = head + 0x4;
    let root = || get_from_memory::<u32>(root_addr);

    if rb_color(y) != RB_RED {
        while x != root() {
            if x != 0 && rb_color(x) != RB_BLACK {
                break;
            }
            let parent = x_parent;
            if x == rb_left(parent) {
                let mut sibling = rb_right(parent);
                if rb_color(sibling) == RB_RED {
                    rb_set_color(sibling, RB_BLACK);
                    rb_set_color(parent, RB_RED);
                    rb_rotate_left(parent, root_addr);
                    sibling = rb_right(parent);
                }
                if !rb_is_black(rb_left(sibling)) || !rb_is_black(rb_right(sibling)) {
                    if rb_is_black(rb_right(sibling)) {
                        if rb_left(sibling) != 0 {
                            rb_set_color(rb_left(sibling), RB_BLACK);
                        }
                        rb_set_color(sibling, RB_RED);
                        rb_rotate_right(sibling, root_addr);
                        sibling = rb_right(parent);
                    }
                    rb_set_color(sibling, rb_color(parent));
                    rb_set_color(parent, RB_BLACK);
                    if rb_right(sibling) != 0 {
                        rb_set_color(rb_right(sibling), RB_BLACK);
                    }
                    rb_rotate_left(parent, root_addr);
                    break;
                }
                rb_set_color(sibling, RB_RED);
            } else {
                let mut sibling = rb_left(parent);
                if rb_color(sibling) == RB_RED {
                    rb_set_color(sibling, RB_BLACK);
                    rb_set_color(parent, RB_RED);
                    rb_rotate_right(parent, root_addr);
                    sibling = rb_left(parent);
                }
                if !rb_is_black(rb_right(sibling)) || !rb_is_black(rb_left(sibling)) {
                    if rb_is_black(rb_left(sibling)) {
                        if rb_right(sibling) != 0 {
                            rb_set_color(rb_right(sibling), RB_BLACK);
                        }
                        rb_set_color(sibling, RB_RED);
                        rb_rotate_left(sibling, root_addr);
                        sibling = rb_left(parent);
                    }
                    rb_set_color(sibling, rb_color(parent));
                    rb_set_color(parent, RB_BLACK);
                    if rb_left(sibling) != 0 {
                        rb_set_color(rb_left(sibling), RB_BLACK);
                    }
                    rb_rotate_right(parent, root_addr);
                    break;
                }
                rb_set_color(sibling, RB_RED);
            }
            x = parent;
            x_parent = rb_parent(parent);
            if parent == root() {
                break;
            }
        }
        if x != 0 {
            rb_set_color(x, RB_BLACK);
        }
    }
    y
}

/// `std::set<ptr>::erase(key)` over a vanilla-layout set whose `{head*, size}` pair lives at
/// `container`: `removeAmphibiousNeighbor`'s `equal_range` + `erase(first, last)` (`0x59f5d5`). Erasing
/// the whole tree takes vanilla's clear path ([`rb_tree_clear`]); otherwise each node in the range is
/// unlinked with [`rb_rebalance_for_erase`], freed to `PoolAlloc`, and the size decremented. An absent
/// key is a no-op.
pub fn rb_set_erase(container: u32, key: u32) {
    rb_erase_key(container, key, SET_NODE_SIZE);
}

/// `std::map<ZTHabitat*, ZTFence*>::erase(key)` over the show-portal map at `container` - the same
/// erase as [`rb_set_erase`] over `0x18`-byte nodes.
pub fn rb_map_erase(container: u32, key: u32) {
    rb_erase_key(container, key, MAP_NODE_SIZE);
}

/// Unlinks and frees a single node from a `map<string, V>` with `node_size`-byte nodes at `container`.
/// Calls `destroy_node(node)` on the unlinked node (to release its value and key string) before
/// returning it to `PoolAlloc`, and decrements the map's size word.
pub fn rb_string_map_erase_node_sized(container: u32, node: u32, node_size: u32, destroy_node: &dyn Fn(u32)) {
    let head: u32 = get_from_memory(container);
    if node == 0 || node == head {
        return;
    }
    let freed = rb_rebalance_for_erase(node, head);
    destroy_node(freed);
    free_node(freed, node_size);
    save_to_memory(container + 0x4, get_from_memory::<u32>(container + 0x4).saturating_sub(1));
}

/// Unlinks and frees a single node from a `map<string, u32>` (`0x20`-byte nodes) at `container`.
/// Calls `destroy_key(node + 0x10)` on the unlinked node before returning it to `PoolAlloc`, and
/// decrements the map's size word.
pub fn rb_string_map_erase_node(container: u32, node: u32, destroy_key: &dyn Fn(u32)) {
    rb_string_map_erase_node_sized(container, node, STRING_MAP_NODE_SIZE, &|freed| destroy_key(freed + 0x10));
}

/// Clears a `map<string, u32>` (`0x20`-byte nodes) at `container`, invoking `destroy_node(node)`
/// on every node (to free its value and string key) before returning the `0x20`-byte node to
/// `PoolAlloc`, then resets the sentinel head and size to empty.
pub fn rb_string_map_clear(container: u32, destroy_node: &dyn Fn(u32)) {
    let head: u32 = get_from_memory(container);
    if head == 0 {
        return;
    }
    let nodes: Vec<u32> = walk_nodes(head).collect();
    for node in nodes {
        destroy_node(node);
        free_node(node, STRING_MAP_NODE_SIZE);
    }
    save_to_memory(head + 0x4, 0u32);
    save_to_memory(head + 0x8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(container + 0x4, 0u32);
}

fn rb_erase_key(container: u32, key: u32, node_size: u32) {
    let head: u32 = get_from_memory(container);

    let mut upper = head;
    let mut node = rb_parent(head);
    while node != 0 {
        if key < rb_key(node) {
            upper = node;
            node = rb_left(node);
        } else {
            node = rb_right(node);
        }
    }
    let mut lower = head;
    node = rb_parent(head);
    while node != 0 {
        if rb_key(node) >= key {
            lower = node;
            node = rb_left(node);
        } else {
            node = rb_right(node);
        }
    }

    rb_erase_range(container, lower, upper, node_size);
}

/// `_Tree::erase(first, last)` over the node iterators `first` and `last`: erasing the whole tree takes the clear path
/// ([`rb_tree_clear`], `0x005006e2` under it), otherwise each node of the range is unlinked, freed to `PoolAlloc` and
/// counted off.
pub fn rb_erase_range(container: u32, mut first: u32, last: u32, node_size: u32) {
    let head: u32 = get_from_memory(container);
    if first == rb_left(head) && last == head {
        rb_tree_clear(container, node_size);
        return;
    }
    while first != last {
        let erased = first;
        first = rb_increment(first);
        let freed = rb_rebalance_for_erase(erased, head);
        free_node(freed, node_size);
        save_to_memory(container + 0x4, get_from_memory::<u32>(container + 0x4) - 1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_string::object_bytes;
    use std::collections::{BTreeMap, BTreeSet};

    /// Allocates a zeroed `{head*, size}` container plus an empty head node, the shape vanilla's
    /// constructor leaves: red head, no root, leftmost and rightmost pointing back at the head.
    fn new_tree() -> u32 {
        let container = alloc_node(8);
        let head = alloc_node(MAP_NODE_SIZE);
        save_to_memory(container, head);
        save_to_memory(container + 4, 0u32);
        save_to_memory(head, RB_RED);
        save_to_memory(head + 0x4, 0u32);
        save_to_memory(head + 0x8, head);
        save_to_memory(head + 0xc, head);
        container
    }

    fn head_of(container: u32) -> u32 {
        get_from_memory(container)
    }

    /// Black node count down every path from `node` to a leaf, panicking on any red-black violation:
    /// wrong parent pointer, red node with a red child, or unequal black heights.
    fn black_height(node: u32, parent: u32) -> u32 {
        if node == 0 {
            return 1;
        }
        assert_eq!(rb_parent(node), parent, "parent pointer of node {node:#x}");
        if rb_color(node) == RB_RED {
            for child in [rb_left(node), rb_right(node)] {
                assert!(child == 0 || rb_color(child) != RB_RED, "red node {node:#x} has a red child");
            }
        }
        let left = black_height(rb_left(node), node);
        let right = black_height(rb_right(node), node);
        assert_eq!(left, right, "unequal black height under {node:#x}");
        left + u32::from(rb_color(node) != RB_RED)
    }

    /// Asserts the tree at `container` holds exactly `expected` (sorted keys), with a valid red-black shape,
    /// head bookkeeping and size word.
    fn check_tree(container: u32, expected: &[u32]) {
        let head = head_of(container);
        assert_eq!(get_from_memory::<u32>(container + 4) as usize, expected.len(), "size word");
        assert_eq!(set_members(head).collect::<Vec<_>>(), expected, "in-order keys");
        let root = rb_parent(head);
        if expected.is_empty() {
            assert_eq!(root, 0, "empty tree has a root");
            assert_eq!(rb_left(head), head, "empty tree leftmost");
            assert_eq!(rb_right(head), head, "empty tree rightmost");
            return;
        }
        assert_eq!(rb_parent(root), head, "root's parent is the head");
        assert_eq!(rb_color(root), RB_BLACK, "root is black");
        let nodes: Vec<u32> = walk_nodes(head).collect();
        assert_eq!(rb_left(head), nodes[0], "leftmost pointer");
        assert_eq!(rb_right(head), *nodes.last().unwrap(), "rightmost pointer");
        black_height(root, head);
    }

    struct Rng(u32);
    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0
        }
    }

    fn key_for(raw: u32, spread: u32) -> u32 {
        0x1000 + (raw % spread) * 4
    }

    #[test]
    fn empty_tree_walks_nothing_and_finds_nothing() {
        let container = new_tree();
        check_tree(container, &[]);
        assert_eq!(rb_find(container, 0x1000), None);
        rb_tree_clear(container, SET_NODE_SIZE);
        rb_set_erase(container, 0x1000);
        check_tree(container, &[]);
    }

    #[test]
    fn set_insert_reports_new_vs_duplicate_and_keeps_order() {
        let container = new_tree();
        for key in [0x30, 0x10, 0x20, 0x10, 0x30, 0x40] {
            let expected_new = !set_members(head_of(container)).any(|k| k == key);
            assert_eq!(rb_set_insert(container, key), expected_new, "insert {key:#x}");
        }
        check_tree(container, &[0x10, 0x20, 0x30, 0x40]);
        rb_tree_clear(container, SET_NODE_SIZE);
    }

    #[test]
    fn ascending_and_descending_inserts_stay_balanced() {
        for descending in [false, true] {
            let container = new_tree();
            let keys: Vec<u32> = (0..200u32).map(|i| 0x1000 + i * 4).collect();
            let order: Vec<u32> = if descending { keys.iter().rev().copied().collect() } else { keys.clone() };
            for (i, &key) in order.iter().enumerate() {
                assert!(rb_set_insert(container, key));
                if i % 17 == 0 {
                    let mut so_far: Vec<u32> = order[..=i].to_vec();
                    so_far.sort_unstable();
                    check_tree(container, &so_far);
                }
            }
            check_tree(container, &keys);
            for (i, &key) in keys.iter().enumerate() {
                rb_set_erase(container, key);
                check_tree(container, &keys[i + 1..]);
            }
        }
    }

    #[test]
    fn set_random_insert_erase_matches_btreeset() {
        for seed in [1u32, 0xdead_beef, 0x1234_5678, 0x0bad_f00d] {
            let mut rng = Rng(seed);
            let container = new_tree();
            let mut reference: BTreeSet<u32> = BTreeSet::new();
            for step in 0..3000 {
                let key = key_for(rng.next(), 97);
                match rng.next() % 8 {
                    0..=3 => {
                        assert_eq!(rb_set_insert(container, key), reference.insert(key), "insert {key:#x} step {step}");
                    }
                    4..=6 => {
                        rb_set_erase(container, key);
                        reference.remove(&key);
                    }
                    _ => {
                        if rng.next() % 16 == 0 {
                            rb_tree_clear(container, SET_NODE_SIZE);
                            reference.clear();
                        }
                    }
                }
                if step % 7 == 0 || reference.len() < 3 {
                    check_tree(container, &reference.iter().copied().collect::<Vec<_>>());
                }
            }
            check_tree(container, &reference.iter().copied().collect::<Vec<_>>());
            rb_tree_clear(container, SET_NODE_SIZE);
            check_tree(container, &[]);
        }
    }

    #[test]
    fn find_or_insert_with_fills_only_new_nodes_and_stays_balanced() {
        const NODE_SIZE: u32 = 0x48;
        for descending in [false, true] {
            let container = new_tree();
            let mut keys: Vec<u32> = (0..64u32).map(|i| 0x1000 + i * 4).collect();
            if descending {
                keys.reverse();
            }
            for &key in &keys {
                let (node, inserted) = rb_map_find_or_insert_with(container, key, NODE_SIZE, |node| save_to_memory(node + 0x14, !key));
                assert!(inserted);
                assert_eq!((rb_key(node), get_from_memory::<u32>(node + 0x14)), (key, !key));
                let again = rb_map_find_or_insert_with(container, key, NODE_SIZE, |_| panic!("key {key:#x} is already there"));
                assert_eq!(again, (node, false));
            }
            keys.sort_unstable();
            check_tree(container, &keys);
            rb_tree_clear(container, NODE_SIZE);
        }
    }

    #[test]
    fn erase_absent_key_changes_nothing() {
        let container = new_tree();
        for key in [0x20, 0x10, 0x30] {
            rb_set_insert(container, key);
        }
        rb_set_erase(container, 0x18);
        rb_set_erase(container, 0x99);
        check_tree(container, &[0x10, 0x20, 0x30]);
        rb_tree_clear(container, SET_NODE_SIZE);
    }

    #[test]
    fn erasing_the_only_key_empties_the_tree() {
        let container = new_tree();
        rb_set_insert(container, 0x1000);
        rb_set_erase(container, 0x1000);
        check_tree(container, &[]);
        assert!(rb_set_insert(container, 0x1000));
        check_tree(container, &[0x1000]);
        rb_tree_clear(container, SET_NODE_SIZE);
    }

    #[test]
    fn rb_find_is_exact_match_only() {
        let container = new_tree();
        for key in [0x10, 0x30, 0x50] {
            rb_set_insert(container, key);
        }
        for (key, present) in [(0x10, true), (0x30, true), (0x50, true), (0x0, false), (0x20, false), (0x40, false), (0x60, false)] {
            let found = rb_find(container, key);
            assert_eq!(found.is_some(), present, "find {key:#x}");
            if let Some(node) = found {
                assert_eq!(rb_key(node), key);
            }
        }
        rb_tree_clear(container, SET_NODE_SIZE);
    }

    #[test]
    fn map_find_or_insert_reuses_nodes_and_keeps_values() {
        let container = new_tree();
        let node = rb_map_find_or_insert(container, 0x2000);
        assert_eq!(get_from_memory::<u32>(node + 0x14), 0, "new value is zero");
        save_to_memory(node + 0x14, 0xabcd_u32);
        assert_eq!(rb_map_find_or_insert(container, 0x2000), node, "same node for the same key");
        let other = rb_map_find_or_insert(container, 0x1000);
        save_to_memory(other + 0x14, 0x1111_u32);
        assert_eq!(get_from_memory::<u32>(rb_find(container, 0x2000).unwrap() + 0x14), 0xabcd);
        assert_eq!(get_from_memory::<u32>(rb_find(container, 0x1000).unwrap() + 0x14), 0x1111);
        check_tree(container, &[0x1000, 0x2000]);
        rb_map_erase(container, 0x2000);
        check_tree(container, &[0x1000]);
        assert_eq!(rb_find(container, 0x2000), None);
        rb_tree_clear(container, MAP_NODE_SIZE);
    }

    #[test]
    fn map_random_operations_match_btreemap() {
        for seed in [7u32, 0xcafe_f00d] {
            let mut rng = Rng(seed);
            let container = new_tree();
            let mut reference: BTreeMap<u32, u32> = BTreeMap::new();
            for step in 0..2000 {
                let key = key_for(rng.next(), 61);
                if rng.next() % 3 == 0 {
                    rb_map_erase(container, key);
                    reference.remove(&key);
                } else {
                    let value = rng.next();
                    let node = rb_map_find_or_insert(container, key);
                    assert_eq!(get_from_memory::<u32>(node + 0x14), reference.get(&key).copied().unwrap_or(0), "step {step}");
                    save_to_memory(node + 0x14, value);
                    reference.insert(key, value);
                }
                if step % 9 == 0 {
                    check_tree(container, &reference.keys().copied().collect::<Vec<_>>());
                }
            }
            check_tree(container, &reference.keys().copied().collect::<Vec<_>>());
            for (&key, &value) in &reference {
                assert_eq!(get_from_memory::<u32>(rb_find(container, key).unwrap() + 0x14), value);
            }
            rb_tree_clear(container, MAP_NODE_SIZE);
            check_tree(container, &[]);
        }
    }

    #[test]
    fn map_copy_reproduces_keys_values_and_shape() {
        for count in [0u32, 1, 2, 7, 64] {
            let source = new_tree();
            for index in 0..count {
                save_to_memory(rb_map_find_or_insert(source, 0x1000 + index * 4) + 0x14, index);
            }
            let copy = new_tree();
            assert_eq!(rb_map_copy_tree(copy, source, MAP_NODE_SIZE), count != 0);
            save_to_memory(copy + 4, count);
            check_tree(copy, &(0..count).map(|index| 0x1000 + index * 4).collect::<Vec<_>>());
            let shape = |container: u32| -> Vec<(u8, u32, u32)> {
                walk_nodes(head_of(container)).map(|node| (rb_color(node), rb_key(node), get_from_memory(node + 0x14))).collect()
            };
            assert_eq!(shape(copy), shape(source));
            rb_tree_clear(source, MAP_NODE_SIZE);
            rb_tree_clear(copy, MAP_NODE_SIZE);
        }
    }

    #[test]
    fn clear_frees_every_node_and_tree_is_reusable() {
        let container = new_tree();
        for i in 0..50 {
            rb_set_insert(container, 0x1000 + i * 4);
        }
        rb_tree_clear(container, SET_NODE_SIZE);
        check_tree(container, &[]);
        for key in [0x5, 0x3, 0x9] {
            rb_set_insert(container, key);
        }
        check_tree(container, &[0x3, 0x5, 0x9]);
        rb_tree_clear(container, SET_NODE_SIZE);
    }

    fn leak_c_string(text: &str) -> u32 {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        Box::leak(bytes.into_boxed_slice()).as_ptr() as u32
    }

    #[test]
    fn c_string_compare_is_unsigned_bytewise() {
        let (a, b, high, low) = (leak_c_string("abc"), leak_c_string("abd"), leak_c_string("\u{e9}"), leak_c_string("z"));
        assert_eq!(compare_c_strings(a, a), std::cmp::Ordering::Equal);
        assert_eq!(compare_c_strings(a, b), std::cmp::Ordering::Less);
        assert_eq!(compare_c_strings(leak_c_string("ab"), a), std::cmp::Ordering::Less);
        assert_eq!(compare_c_strings(leak_c_string(""), a), std::cmp::Ordering::Less);
        // 0xc3 sorts after 'z' as an unsigned byte, as vanilla's strcmp does.
        assert_eq!(compare_c_strings(high, low), std::cmp::Ordering::Greater);
    }

    #[test]
    fn c_string_map_find_or_insert_keeps_order_and_balance() {
        let container = new_tree();
        let mut rng = Rng(0x2545_f491);
        let mut expected: BTreeMap<Vec<u8>, u32> = BTreeMap::new();
        for _ in 0..400 {
            let text = format!("key_{}", rng.next() % 150);
            let key = leak_c_string(&text);
            let node = rb_c_string_map_find_or_insert(container, key);
            let first_time = !expected.contains_key(text.as_bytes());
            if first_time {
                assert_eq!(get_from_memory::<u32>(node + 0x14), 0, "a new node's value is zero");
                expected.insert(text.as_bytes().to_vec(), node);
            }
            assert_eq!(expected[text.as_bytes()], node, "{text} resolves to its first node");
            // The lookup finds the node through a different pointer with the same text.
            assert_eq!(rb_find_c_string(container, leak_c_string(&text)), Some(node));
        }
        let head = head_of(container);
        let in_order: Vec<Vec<u8>> = walk_nodes(head).map(|node| crate::vanilla_string::c_string_bytes(rb_key(node))).collect();
        assert_eq!(in_order, expected.keys().cloned().collect::<Vec<_>>());
        assert_eq!(get_from_memory::<u32>(container + 4) as usize, expected.len());
        black_height(rb_parent(head), head);
        assert_eq!(rb_find_c_string(container, leak_c_string("missing")), None);
        assert_eq!(rb_lower_bound_c_string(container, leak_c_string("zzz")), head);
        rb_tree_clear(container, MAP_NODE_SIZE);
        check_tree(container, &[]);
    }

    #[test]
    fn int_map_orders_signed_and_keeps_balance() {
        let container = new_tree();
        let mut rng = Rng(0x1357_9bdf);
        let mut expected: BTreeMap<i32, u32> = BTreeMap::new();
        for _ in 0..400 {
            let key = (rng.next() % 61) as i32 - 30;
            let node = rb_int_map_find_or_insert(container, key);
            if !expected.contains_key(&key) {
                assert_eq!(get_from_memory::<u32>(node + 0x14), 0, "a new node's value is zero");
                expected.insert(key, node);
            }
            assert_eq!(expected[&key], node, "{key} resolves to its first node");
        }
        let head = head_of(container);
        let in_order: Vec<i32> = walk_nodes(head).map(|node| rb_key(node) as i32).collect();
        assert_eq!(in_order, expected.keys().copied().collect::<Vec<_>>(), "negative keys sort before positive ones");
        assert_eq!(get_from_memory::<u32>(container + 4) as usize, expected.len());
        black_height(rb_parent(head), head);
    }

    /// A key string `{begin, end, capacity}` over a leaked buffer, standing in for a vanilla-allocated string.
    fn leaked_key_words(text: &[u8]) -> [u32; 3] {
        let mut bytes = text.to_vec();
        bytes.push(0);
        let begin = Box::leak(bytes.into_boxed_slice()).as_ptr() as u32;
        [begin, begin + text.len() as u32, begin + text.len() as u32 + 1]
    }

    #[test]
    fn string_map_orders_like_vanilla_and_keeps_balance() {
        let container = new_tree();
        let mut rng = Rng(0x0bad_cafe);
        let mut expected: BTreeMap<Vec<u8>, u32> = BTreeMap::new();
        let names: Vec<Vec<u8>> = (0..90u32).map(|i| format!("name{}{}", i % 7, "x".repeat((i % 5) as usize)).into_bytes()).chain([b"".to_vec(), vec![0xe9, b'a'], b"z".to_vec()]).collect();
        for _ in 0..500 {
            let name = &names[rng.next() as usize % names.len()];
            let (node, inserted) = rb_string_map_find_or_insert(container, name, &leaked_key_words);
            assert_eq!(inserted, !expected.contains_key(name), "inserted flag for {name:?}");
            if inserted {
                assert_eq!(get_from_memory::<u32>(node + STRING_MAP_VALUE), 0, "a new node's value is zero");
                expected.insert(name.clone(), node);
            }
            assert_eq!(expected[name], node);
            assert_eq!(rb_string_map_find(container, name), Some(node));
        }
        let head = head_of(container);
        let in_order: Vec<Vec<u8>> = walk_nodes(head).map(|node| object_bytes(node + 0x10)).collect();
        assert_eq!(in_order, expected.keys().cloned().collect::<Vec<_>>(), "byte-wise order, shorter prefix first");
        assert_eq!(get_from_memory::<u32>(container + 4) as usize, expected.len());
        black_height(rb_parent(head), head);
        assert_eq!(rb_string_map_find(container, b"absent"), None);

        // Erase half the keys via rb_string_map_erase_node and verify balance + order.
        let destroyed = std::cell::Cell::new(0usize);
        let to_erase: Vec<Vec<u8>> = expected.keys().step_by(2).cloned().collect();
        for key in &to_erase {
            let node = rb_string_map_find(container, key).expect("key present before erase");
            rb_string_map_erase_node(container, node, &|_| {
                destroyed.set(destroyed.get() + 1);
            });
            expected.remove(key);
            assert_eq!(rb_string_map_find(container, key), None);
        }
        assert_eq!(destroyed.get(), to_erase.len());
        let in_order_after: Vec<Vec<u8>> = walk_nodes(head).map(|node| object_bytes(node + 0x10)).collect();
        assert_eq!(in_order_after, expected.keys().cloned().collect::<Vec<_>>());
        assert_eq!(get_from_memory::<u32>(container + 4) as usize, expected.len());
        black_height(rb_parent(head), head);

        // Clear remaining entries via rb_string_map_clear.
        let cleared = std::cell::Cell::new(0usize);
        rb_string_map_clear(container, &|_| {
            cleared.set(cleared.get() + 1);
        });
        assert_eq!(cleared.get(), expected.len());
        assert_eq!(get_from_memory::<u32>(container + 4), 0);
        assert_eq!(rb_parent(head), 0);
        assert_eq!(rb_left(head), head);
        assert_eq!(rb_right(head), head);
    }
}
