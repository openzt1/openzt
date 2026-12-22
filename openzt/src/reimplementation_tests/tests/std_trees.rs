//! Compares the tree operations of `openzt/src/std_trees.rs`, the deque operations of `openzt/src/msvc_deque.rs`, the
//! range copy of `openzt/src/std_vectors.rs` and the game's `rand` (`openzt/src/game_rand.rs`) against vanilla. Each case
//! runs three poles from the same restored state: vanilla's own body through `.vanilla()`, the Rust function called
//! directly, and the address through `.hooked()` (the detour glue).
//!
//! - `STD_TREES_DETOURS_ENABLED`: every tree, deque and `rand` detour is installed.
//! - `STD_TREES_FIXTURE`: `rand` over many seeds and its test script; range copies of every length and overlap; every
//!   tree constructor; clears and destructors over random tree shapes, empty and rootless trees; the queue destructor;
//!   and table growth over every table size, fill and request, both sliding the used entries and moving to a larger table.
//! - `STD_TREES_LIVE`: `rand` from the live seed, table growth on copies of every live entity's mixer queue, and clears
//!   and destructors over copies of the live habitats' and the AI manager's trees.

use std::ffi::c_void;
use std::io::Write;

use openzt_detour::generated::{
    msvc_std::{COPY_UINT_0X404A04, RAND},
    msvc_std_dequegxmixerchain::{DESTRUCTOR_0X41DECC, REALLOCATE_MAP_0X612ABE},
    msvc_std_mapint_float::TREE as INT_FLOAT_MAP_CTOR,
    msvc_std_mapint_habitatsuitability::{TREE as SUITABILITY_MAP_CTOR, TREE_DTOR as SUITABILITY_MAP_DTOR},
    msvc_std_tree20::{CLEAR_1 as TREE20_CLEAR, DESTROY as TREE20_DESTROY},
    msvc_std_tree32::{TREE32_DEFAULT_0X4B3805 as TREE32_DEFAULT_CTOR, TREE32_FLAG as TREE32_CTOR},
    msvc_std_tree36::CLEAR as TREE36_CLEAR,
    msvc_std_tree40::TREE40_CTOR,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};
use tracing::error;

use super::std_containers::{base, compare_poles, compare_poles_sizes, head_address, prime, Allocator, Pole, Rng, POLES};
use super::std_vectors_megatile::pattern_free_blocks;
use crate::game_rand::{self, live_support as rand_support};
use crate::globals::globals;
use crate::msvc_deque::{self, MsvcDeque, MIXER_QUEUE_BLOCK_BYTES};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::std_trees::{
    self, INT_FLOAT_NODE_SIZE, SUITABILITY_NODE_SIZE, TREE20_NODE_SIZE, TREE32_NODE_SIZE, TREE36_NODE_SIZE, TREE40_NODE_SIZE,
};
use crate::std_vectors;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_pool;
use crate::vanilla_rbtree::{rb_tree_clear, rb_tree_destroy};

const SEED_RVA: u32 = 0x0023_8060;
const AI_MGR_RVA: u32 = 0x0023_8098;
const AI_MGR_LISTENER_TREE: u32 = 0xc0;
const HABITAT_ESCAPE_TREE: u32 = 0x16c;
const ENTITY_MIXER_QUEUE: u32 = 0x8c;
const POOLED_LIMIT: u32 = vanilla_pool::SMALL_BLOCK_LIMIT;
/// Words of a deque: two iterators, the table and its length.
const DEQUE_WORDS: usize = 10;

fn pool_class(bytes: u32) -> u32 {
    if bytes == 0 || bytes > POOLED_LIMIT {
        4
    } else {
        bytes
    }
}

fn allocate(bytes: u32) -> u32 {
    if bytes > POOLED_LIMIT {
        unsafe { OPERATOR_NEW.original()(bytes) as u32 }
    } else {
        vanilla_pool::allocate_small(bytes)
    }
}

/// The first 48 blocks of the freelist for `size`.
fn freelist(size: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut block: u32 = get_from_memory(head_address(size));
    while block != 0 && out.len() < 48 {
        out.push(block);
        block = get_from_memory(block);
    }
    out
}

fn words(address: u32, count: u32) -> Vec<u32> {
    (0..count).map(|index| get_from_memory(address + index * 4)).collect()
}

fn seed_address() -> u32 {
    base() + SEED_RVA
}

fn draw(pole: Pole) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { RAND.vanilla()() },
        Pole::Port => game_rand::rand(),
        Pole::Hooked => unsafe { RAND.hooked()() },
    }
}

/// Draws `count` times from `seed` in every pole and compares each draw and the seed it leaves.
fn check_rand(failures: &mut Vec<String>, seed: u32, count: usize) {
    let logs: Vec<Vec<(u32, u32)>> = POLES
        .iter()
        .map(|&pole| {
            save_to_memory(seed_address(), seed);
            (0..count).map(|_| (draw(pole), get_from_memory::<u32>(seed_address()))).collect()
        })
        .collect();
    if logs[0] != logs[1] || logs[0] != logs[2] {
        let at = (0..count).find(|&i| logs[0][i] != logs[1][i] || logs[0][i] != logs[2][i]);
        failures.push(format!("rand from seed {seed:#x} differs at draw {at:?}"));
    }
}

fn check_rand_script(failures: &mut Vec<String>) {
    let seed: u32 = get_from_memory(seed_address());
    rand_support::script_rand(&[11, 22]);
    rand_support::set_rand_intercept(true);
    let drawn = [draw(Pole::Port), draw(Pole::Hooked), draw(Pole::Port)];
    let calls = rand_support::rand_calls();
    rand_support::set_rand_intercept(false);
    if drawn != [11, 22, 11] || calls != 3 || get_from_memory::<u32>(seed_address()) != seed {
        failures.push(format!("scripted rand gave {drawn:?} in {calls} calls"));
    }
}

fn check_copy_words(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut buffer = Box::new([0u32; 32]);
    let address = buffer.as_mut_ptr() as u32;
    for first in [0u32, 4, 8, 9] {
        for length in [-3i32, -1, 0, 1, 2, 5, 8] {
            for destination in [0u32, 3, 4, 7, 8, 9, 10, 20] {
                let last = first.wrapping_add_signed(length);
                let mut results = Vec::new();
                for pole in POLES {
                    for (index, word) in buffer.iter_mut().enumerate() {
                        *word = 0x1000 + index as u32;
                    }
                    let (from, to, into) = (address + first * 4, address.wrapping_add(last.wrapping_mul(4)), address + destination * 4);
                    let end = match pole {
                        Pole::Vanilla => unsafe { COPY_UINT_0X404A04.vanilla()(from as *const u32, to as *const u32, into as *const u32) as u32 },
                        Pole::Port => std_vectors::copy_words(from, to, into),
                        Pole::Hooked => unsafe { COPY_UINT_0X404A04.hooked()(from as *const u32, to as *const u32, into as *const u32) as u32 },
                    };
                    results.push((end, words(address, 32)));
                }
                if results[0] != results[1] || results[0] != results[2] {
                    failures.push(format!("copy of {length} words from {first} to {destination} differs"));
                }
                cases += 1;
            }
        }
    }
    cases
}

#[derive(Clone, Copy, Debug)]
enum Ctor {
    Tree32,
    Tree32Default,
    IntFloatMap,
    Tree40,
}

impl Ctor {
    fn node_size(self) -> u32 {
        match self {
            Ctor::Tree32 | Ctor::Tree32Default => TREE32_NODE_SIZE,
            Ctor::IntFloatMap => INT_FLOAT_NODE_SIZE,
            Ctor::Tree40 => TREE40_NODE_SIZE,
        }
    }

    /// Runs the constructor over `container`; returns whether it answered the container.
    fn run(self, pole: Pole, container: u32, comparator: u8) -> bool {
        let words = container as *const u32;
        let flag = &comparator as *const u8;
        let returned = match (self, pole) {
            (Ctor::Tree32, Pole::Vanilla) => unsafe { TREE32_CTOR.vanilla()(words, flag, 0) as u32 },
            (Ctor::Tree32, Pole::Hooked) => unsafe { TREE32_CTOR.hooked()(words, flag, 0) as u32 },
            (Ctor::Tree32, Pole::Port) => {
                std_trees::construct_tree32(container, comparator);
                container
            }
            (Ctor::Tree32Default, Pole::Vanilla) => unsafe { TREE32_DEFAULT_CTOR.vanilla()(words) as u32 },
            (Ctor::Tree32Default, Pole::Hooked) => unsafe { TREE32_DEFAULT_CTOR.hooked()(words) as u32 },
            (Ctor::Tree32Default, Pole::Port) => {
                std_trees::construct_tree32_default(container);
                container
            }
            (Ctor::IntFloatMap, Pole::Vanilla) => unsafe { INT_FLOAT_MAP_CTOR.vanilla()(words as *const c_void, flag, flag) as u32 },
            (Ctor::IntFloatMap, Pole::Hooked) => unsafe { INT_FLOAT_MAP_CTOR.hooked()(words as *const c_void, flag, flag) as u32 },
            (Ctor::IntFloatMap, Pole::Port) => {
                std_trees::construct_int_float_map(container, comparator);
                container
            }
            (Ctor::Tree40, Pole::Vanilla) => unsafe { TREE40_CTOR.vanilla()(words, 0) as u32 },
            (Ctor::Tree40, Pole::Hooked) => unsafe { TREE40_CTOR.hooked()(words, 0) as u32 },
            (Ctor::Tree40, Pole::Port) => {
                std_trees::construct_tree40(container);
                container
            }
        };
        returned == container
    }
}

fn check_constructors(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut heap = Box::new([0u32; 4]);
    let mut stack = [0u32; 4];
    for ctor in [Ctor::Tree32, Ctor::Tree32Default, Ctor::IntFloatMap, Ctor::Tree40] {
        let size = ctor.node_size();
        prime(size);
        for container in [heap.as_mut_ptr() as u32, stack.as_mut_ptr() as u32] {
            for (comparator, pattern) in [(0u8, 0u32), (1, 0x5a5a_c3c3), (0x7f, u32::MAX), (0xff, 0x0102_0304)] {
                compare_poles(failures, &format!("{ctor:?} at {container:#x}, comparator {comparator:#x}"), size, |pole| {
                    pattern_free_blocks(size, pattern);
                    for offset in (0..16).step_by(4) {
                        save_to_memory(container + offset, 0xaaaa_aaaau32);
                    }
                    let returned = ctor.run(pole, container, comparator);
                    let head: u32 = get_from_memory(container);
                    vec![vec![u32::from(returned)], words(container, 4), words(head, size / 4), Allocator::dump(size)]
                });
                cases += 1;
            }
        }
    }

    // The suitability map's head comes from `operator new`, so its address differs between poles.
    let container = heap.as_mut_ptr() as u32;
    for comparator in [0i32, 1, 0x1ff] {
        let mut seen = Vec::new();
        for pole in POLES {
            for offset in (0..16).step_by(4) {
                save_to_memory(container + offset, 0xaaaa_aaaau32);
            }
            let dummy = 0i8;
            let returned = match pole {
                Pole::Vanilla => unsafe { SUITABILITY_MAP_CTOR.vanilla()(container as *const i32, &comparator, &dummy) as u32 },
                Pole::Port => {
                    std_trees::construct_suitability_map(container, comparator as u8);
                    container
                }
                Pole::Hooked => unsafe { SUITABILITY_MAP_CTOR.hooked()(container as *const i32, &comparator, &dummy) as u32 },
            };
            let head: u32 = get_from_memory(container);
            let links: Vec<bool> = [8u32, 0xc].iter().map(|&offset| get_from_memory::<u32>(head + offset) == head).collect();
            seen.push((returned == container, words(container + 4, 3), get_from_memory::<u8>(head), get_from_memory::<u32>(head + 4), links));
            unsafe { OPERATOR_DELETE.original()(head) };
        }
        if seen[0] != seen[1] || seen[0] != seen[2] {
            failures.push(format!("suitability map constructor, comparator {comparator:#x}: {seen:x?}"));
        }
        cases += 1;
    }
    cases
}

/// A binary tree shape: `children[i]` holds node `i`'s left and right children as indices plus one, `0` for none. Node 0
/// is the root. Erasing reads only the child links, so a shape need not be balanced or ordered.
#[derive(Clone)]
struct Shape(Vec<[usize; 2]>);

impl Shape {
    fn random(rng: &mut Rng, count: usize) -> Self {
        let mut children = vec![[0usize; 2]; count];
        for node in 1..count {
            let mut parent = 0;
            loop {
                let side = (rng.next() % 2) as usize;
                if children[parent][side] == 0 {
                    children[parent][side] = node + 1;
                    break;
                }
                parent = children[parent][side] - 1;
            }
        }
        Shape(children)
    }

    fn chain(count: usize, side: usize) -> Self {
        let mut children = vec![[0usize; 2]; count];
        for node in 1..count {
            children[node - 1][side] = node + 1;
        }
        Shape(children)
    }

    /// The shape of the tree under `node` in vanilla memory.
    fn of_live(node: u32) -> Self {
        fn walk(node: u32, children: &mut Vec<[usize; 2]>) -> usize {
            if node == 0 || children.len() >= 60 {
                return 0;
            }
            let index = children.len();
            children.push([0, 0]);
            let left = walk(get_from_memory(node + 8), children);
            let right = walk(get_from_memory(node + 0xc), children);
            children[index] = [left, right];
            index + 1
        }
        let mut children = Vec::new();
        walk(node, &mut children);
        Shape(children)
    }

    /// Builds a head node and the shape's nodes from vanilla's allocator and points `container` at them.
    fn build(&self, container: u32, node_size: u32, size_word: u32) {
        let head = allocate(node_size);
        let nodes: Vec<u32> = self.0.iter().map(|_| allocate(node_size)).collect();
        let link = |index: usize| if index == 0 { 0 } else { nodes[index - 1] };
        for (node, children) in nodes.iter().zip(&self.0) {
            save_to_memory(node + 8, link(children[0]));
            save_to_memory(node + 0xc, link(children[1]));
        }
        save_to_memory(head, 0u32);
        save_to_memory(head + 4, nodes.first().copied().unwrap_or(0));
        save_to_memory(head + 8, nodes.first().copied().unwrap_or(head));
        save_to_memory(head + 0xc, nodes.last().copied().unwrap_or(head));
        save_to_memory(container, head);
        save_to_memory(container + 4, size_word);
        save_to_memory(container + 8, 0x77u32);
    }
}

#[derive(Clone, Copy, Debug)]
enum Teardown {
    Tree20Clear,
    Tree20Destroy,
    Tree36Clear,
    SuitabilityDestroy,
}

impl Teardown {
    fn node_size(self) -> u32 {
        match self {
            Teardown::Tree20Clear | Teardown::Tree20Destroy => TREE20_NODE_SIZE,
            Teardown::Tree36Clear => TREE36_NODE_SIZE,
            Teardown::SuitabilityDestroy => SUITABILITY_NODE_SIZE,
        }
    }

    fn run(self, pole: Pole, container: u32) {
        let words = container as *const u32;
        match (self, pole) {
            (Teardown::Tree20Clear, Pole::Vanilla) => unsafe { TREE20_CLEAR.vanilla()(words) },
            (Teardown::Tree20Clear, Pole::Port) => rb_tree_clear(container, TREE20_NODE_SIZE),
            (Teardown::Tree20Clear, Pole::Hooked) => unsafe { TREE20_CLEAR.hooked()(words) },
            (Teardown::Tree20Destroy, Pole::Vanilla) => unsafe { TREE20_DESTROY.vanilla()(words) },
            (Teardown::Tree20Destroy, Pole::Port) => rb_tree_destroy(container, TREE20_NODE_SIZE),
            (Teardown::Tree20Destroy, Pole::Hooked) => unsafe { TREE20_DESTROY.hooked()(words) },
            (Teardown::Tree36Clear, Pole::Vanilla) => unsafe { TREE36_CLEAR.vanilla()(words) },
            (Teardown::Tree36Clear, Pole::Port) => rb_tree_clear(container, TREE36_NODE_SIZE),
            (Teardown::Tree36Clear, Pole::Hooked) => unsafe { TREE36_CLEAR.hooked()(words) },
            (Teardown::SuitabilityDestroy, Pole::Vanilla) => unsafe { SUITABILITY_MAP_DTOR.vanilla()(words as *const i32) },
            (Teardown::SuitabilityDestroy, Pole::Port) => rb_tree_destroy(container, SUITABILITY_NODE_SIZE),
            (Teardown::SuitabilityDestroy, Pole::Hooked) => unsafe { SUITABILITY_MAP_DTOR.hooked()(words as *const i32) },
        }
    }

    fn compare(self, failures: &mut Vec<String>, label: &str, shape: &Shape, size_word: u32) {
        let node_size = self.node_size();
        let pooled = node_size <= POOLED_LIMIT;
        if pooled {
            prime(node_size);
        }
        let mut container = Box::new([0u32; 3]);
        let container = container.as_mut_ptr() as u32;
        compare_poles(failures, &format!("{self:?} {label}"), pool_class(node_size), |pole| {
            shape.build(container, node_size, size_word);
            let head: u32 = get_from_memory(container);
            self.run(pole, container);
            if pooled {
                vec![words(container, 3), words(head, 4), freelist(node_size)]
            } else {
                // The nodes went to `operator delete`: only the container is left to look at.
                vec![words(container + 4, 2)]
            }
        });
    }
}

const TEARDOWNS: [Teardown; 4] = [Teardown::Tree20Clear, Teardown::Tree20Destroy, Teardown::Tree36Clear, Teardown::SuitabilityDestroy];

fn check_teardowns(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut rng = Rng(0x2545_f491);
    for teardown in TEARDOWNS {
        for count in [1usize, 2, 3, 7, 15, 40] {
            for _ in 0..3 {
                teardown.compare(failures, &format!("random tree of {count}"), &Shape::random(&mut rng, count), count as u32);
                cases += 1;
            }
            for side in 0..2 {
                teardown.compare(failures, &format!("chain of {count} on side {side}"), &Shape::chain(count, side), count as u32);
                cases += 1;
            }
        }
        teardown.compare(failures, "empty", &Shape(Vec::new()), 0);
        teardown.compare(failures, "no root, size set", &Shape(Vec::new()), 3);
        cases += 2;
    }
    // A destructor over a container that never got a head.
    for pole in POLES {
        let mut container = Box::new([0u32; 3]);
        let address = container.as_mut_ptr() as u32;
        Teardown::Tree20Destroy.run(pole, address);
        if *container != [0; 3] {
            failures.push(format!("{pole:?} changed a headless tree: {container:x?}"));
        }
        cases += 1;
    }
    cases
}

fn queue_destroy(pole: Pole, deque: u32) {
    match pole {
        Pole::Vanilla => unsafe { DESTRUCTOR_0X41DECC.vanilla()(deque as *const u32) },
        Pole::Port => MsvcDeque::new(deque, MIXER_QUEUE_BLOCK_BYTES).destroy(),
        Pole::Hooked => unsafe { DESTRUCTOR_0X41DECC.hooked()(deque as *const u32) },
    }
}

fn check_queue_destructor(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut deque = Box::new([0u32; DEQUE_WORDS]);
    let address = deque.as_mut_ptr() as u32;
    for map_size in [4u32, 8, 32, 33, 64] {
        for (first, blocks) in [(0u32, 1u32), (1, 2), (map_size - 1, 1), (0, 4), (1, 0)] {
            let bytes = map_size * 4;
            if bytes <= POOLED_LIMIT {
                prime(bytes);
            }
            compare_poles(failures, &format!("queue destructor, table {map_size}, {blocks} blocks at {first}"), pool_class(bytes), |pole| {
                let map = allocate(bytes);
                for index in 0..map_size {
                    // Slots outside the used range hold a pointer that would fault if it were freed.
                    let inside = index >= first && index < first + blocks;
                    let block = if !inside {
                        0xdead_0000
                    } else if blocks > 2 && index == first + 1 {
                        0
                    } else {
                        unsafe { OPERATOR_NEW.original()(MIXER_QUEUE_BLOCK_BYTES) as u32 }
                    };
                    save_to_memory(map + index * 4, block);
                }
                for offset in 0..DEQUE_WORDS as u32 {
                    save_to_memory(address + offset * 4, 0x100 + offset);
                }
                save_to_memory(address + 0xc, map + first * 4);
                save_to_memory(address + 0x1c, (map + first * 4).wrapping_add(blocks.wrapping_mul(4)).wrapping_sub(4));
                save_to_memory(address + 0x20, map);
                save_to_memory(address + 0x24, map_size);
                queue_destroy(pole, address);
                let log = vec![words(address, DEQUE_WORDS as u32), if bytes <= POOLED_LIMIT { freelist(bytes) } else { Vec::new() }];
                log
            });
            cases += 1;
        }
    }
    // Without a table the destructor touches nothing.
    for pole in POLES {
        deque.fill(0);
        deque[3] = 0xdead_0000;
        deque[7] = 0xdead_0100;
        let before = *deque;
        queue_destroy(pole, deque.as_mut_ptr() as u32);
        if *deque != before {
            failures.push(format!("{pole:?} changed a queue with no table"));
        }
        cases += 1;
    }
    cases
}

/// A queue about to grow: a table of `map_size` slots whose used run of `used` blocks starts at slot `first`.
#[derive(Clone, Debug)]
struct Growth {
    map_size: u32,
    first: u32,
    blocks: Vec<u32>,
    count: u32,
}

impl Growth {
    fn new_size(&self) -> Option<u32> {
        let used = self.blocks.len() as u32;
        let slots_before = self.first + used - 1;
        let fits = self.count + 1 <= self.map_size - slots_before;
        let slides = self.map_size > (used + self.count) * 2;
        (!fits && !slides).then(|| self.map_size.max(self.count) + self.map_size + 2)
    }

    fn compare(&self, failures: &mut Vec<String>) {
        let used = self.blocks.len() as u32;
        let old_bytes = self.map_size * 4;
        let new_bytes = self.new_size().map(|size| size * 4);
        let classes = [pool_class(old_bytes), pool_class(new_bytes.unwrap_or(0))];
        classes.iter().for_each(|&class| prime(class));
        let mut deque = Box::new([0u32; DEQUE_WORDS]);
        let address = deque.as_mut_ptr() as u32;
        compare_poles_sizes(failures, &format!("grow {self:x?}"), &classes, |pole| {
            pattern_free_blocks(classes[1], 0x5a5a_c3c3);
            let map = allocate(old_bytes);
            for index in 0..self.map_size {
                let block = index.checked_sub(self.first).and_then(|at| self.blocks.get(at as usize));
                save_to_memory(map + index * 4, block.copied().unwrap_or(0x2000_0000 + index));
            }
            let first_node = map + self.first * 4;
            let last_node = first_node + (used - 1) * 4;
            let start = [self.blocks[0] + 0x18, self.blocks[0], self.blocks[0] + MIXER_QUEUE_BLOCK_BYTES, first_node];
            let last = self.blocks[used as usize - 1];
            let finish = [last + 0x30, last, last + MIXER_QUEUE_BLOCK_BYTES, last_node];
            for (offset, &word) in start.iter().chain(&finish).chain(&[map, self.map_size]).enumerate() {
                save_to_memory(address + offset as u32 * 4, word);
            }
            match pole {
                Pole::Vanilla => unsafe { REALLOCATE_MAP_0X612ABE.vanilla()(address as *const u32, self.count) },
                Pole::Port => MsvcDeque::new(address, MIXER_QUEUE_BLOCK_BYTES).reallocate_map(self.count),
                Pole::Hooked => unsafe { REALLOCATE_MAP_0X612ABE.hooked()(address as *const u32, self.count) },
            }
            let new_map: u32 = get_from_memory(address + 0x20);
            let new_map_size: u32 = get_from_memory(address + 0x24);
            // Node pointers as table slots, so a table from `operator new` compares across poles.
            let mut state = words(address, DEQUE_WORDS as u32);
            for node in [3usize, 7] {
                state[node] = (state[node].wrapping_sub(new_map) as i32 / 4) as u32;
            }
            let moved = new_map != map;
            state[8] = u32::from(moved);
            let entries = if moved { words(new_map + state[3] * 4, used) } else { words(map, self.map_size) };
            let mut log = vec![state, entries];
            log.extend(classes.iter().map(|&class| freelist(class)));
            if moved && new_map_size * 4 > POOLED_LIMIT {
                unsafe { OPERATOR_DELETE.original()(new_map) };
            }
            if !moved && old_bytes > POOLED_LIMIT {
                unsafe { OPERATOR_DELETE.original()(map) };
            }
            log
        });
    }
}

fn check_queue_growth(failures: &mut Vec<String>) -> (usize, usize, usize) {
    let (mut fits, mut slides, mut moves) = (0, 0, 0);
    for map_size in [2u32, 8, 9, 16, 24, 32, 40] {
        for used in [1u32, 2, 3, 5, map_size / 2, map_size] {
            if used == 0 || used > map_size {
                continue;
            }
            let room = map_size - used;
            let mut firsts = vec![0, room / 2, room, room.min(1), room.saturating_sub(1)];
            firsts.dedup();
            for first in firsts {
                for count in [1u32, 2, 3, 5, 12, 40] {
                    let blocks = (0..used).map(|index| 0x1000_0000 + index * MIXER_QUEUE_BLOCK_BYTES).collect();
                    let growth = Growth { map_size, first, blocks, count };
                    growth.compare(failures);
                    if growth.new_size().is_some() {
                        moves += 1;
                    } else if count < map_size - (first + used - 1) {
                        fits += 1;
                    } else {
                        slides += 1;
                    }
                }
            }
        }
    }
    (fits, slides, moves)
}

pub(crate) fn run_std_trees_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_TREES_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = std_trees::live_support::detour_status()
        .into_iter()
        .chain(msvc_deque::live_support::detour_status())
        .chain(rand_support::detour_status())
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

pub(crate) fn run_std_trees_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_TREES_FIXTURE";
    let mut failures: Vec<String> = Vec::new();

    let seed: u32 = get_from_memory(seed_address());
    let mut rng = Rng(0x9e37_79b9);
    for seed in [0u32, 1, u32::MAX, 0x0026_9ec3, 0x7fff_ffff, 0x8000_0000] {
        check_rand(&mut failures, seed, 100);
    }
    for _ in 0..500 {
        check_rand(&mut failures, rng.next(), 4);
    }
    save_to_memory(seed_address(), seed);
    check_rand_script(&mut failures);

    let copies = check_copy_words(&mut failures);
    let constructed = check_constructors(&mut failures);
    let torn_down = check_teardowns(&mut failures);
    let destroyed = check_queue_destructor(&mut failures);
    let (fits, slides, moves) = check_queue_growth(&mut failures);
    if copies == 0 || constructed == 0 || torn_down == 0 || destroyed == 0 || fits == 0 || slides == 0 || moves == 0 {
        failures.push(format!(
            "a group ran no cases: copies {copies}, constructors {constructed}, teardowns {torn_down}, destructors {destroyed}, growth {fits}/{slides}/{moves}"
        ));
    }
    finish_test(test_name, failures, failure_log)
}

/// The used run of the live queue at `deque`, if it has a table.
fn live_queue(deque: u32) -> Option<Growth> {
    let map: u32 = get_from_memory(deque + 0x20);
    if map == 0 {
        return None;
    }
    let map_size: u32 = get_from_memory(deque + 0x24);
    let (first_node, last_node): (u32, u32) = (get_from_memory(deque + 0xc), get_from_memory(deque + 0x1c));
    if map_size == 0 || map_size > 64 || first_node < map || last_node < first_node || last_node >= map + map_size * 4 {
        return None;
    }
    let first = (first_node - map) / 4;
    let blocks = words(first_node, (last_node - first_node) / 4 + 1);
    Some(Growth { map_size, first, blocks, count: 1 })
}

pub(crate) fn run_std_trees_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_TREES_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let seed: u32 = get_from_memory(seed_address());
    check_rand(&mut failures, seed, 1000);
    save_to_memory(seed_address(), seed);

    let world = globals().ztworldmgr();
    let mut queues = 0;
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() && queues < 40 {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity == 0 {
            continue;
        }
        if let Some(queue) = live_queue(entity + ENTITY_MIXER_QUEUE) {
            for count in [1, queue.map_size] {
                Growth { count, ..queue.clone() }.compare(&mut failures);
            }
            queues += 1;
        }
    }

    let mut trees: Vec<(Teardown, u32)> = Vec::new();
    let habitats = globals().zthabitatmgr().exhibit_array();
    for index in 0..habitats.len() {
        let habitat = habitats.get_ptr(index);
        if habitat != 0 {
            trees.push((Teardown::Tree36Clear, habitat + HABITAT_ESCAPE_TREE));
        }
    }
    let ai_mgr: u32 = get_from_memory(base() + AI_MGR_RVA);
    if ai_mgr != 0 {
        trees.push((Teardown::Tree20Clear, ai_mgr + AI_MGR_LISTENER_TREE));
        trees.push((Teardown::Tree20Destroy, ai_mgr + AI_MGR_LISTENER_TREE));
    }
    for &(teardown, tree) in &trees {
        let head: u32 = get_from_memory(tree);
        if head == 0 {
            continue;
        }
        let shape = Shape::of_live(get_from_memory(head + 4));
        let count = shape.0.len() as u32;
        teardown.compare(&mut failures, &format!("copy of the live tree at {tree:#x}"), &shape, count);
    }

    if queues == 0 {
        failures.push("the live zoo has no mixer queue".to_string());
    }
    if trees.is_empty() {
        failures.push("the live zoo has no tree to copy".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
