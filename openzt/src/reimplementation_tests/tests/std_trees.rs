//! Compares the tree operations of `openzt/src/std_trees.rs`, the deque operations of `openzt/src/msvc_deque.rs`, the
//! range copy of `openzt/src/std_vectors.rs` and the game's `rand` (`openzt/src/game_rand.rs`) against vanilla. Each case
//! runs three poles from the same restored state: vanilla's own body through `.vanilla()`, the Rust function called
//! directly, and the address through `.hooked()` (the detour glue).
//!
//! - `STD_TREES_DETOURS_ENABLED`: every tree, deque and `rand` detour is installed.
//! - `STD_TREES_FIXTURE`: `rand` over many seeds and its test script; range copies of every length and overlap; every
//!   tree constructor; clears and destructors over random tree shapes, empty and rootless trees; the queue destructor;
//!   table growth over every table size, fill and request, both sliding the used entries and moving to a larger table;
//!   the queue's `clear` and element range destructor over queues of one to three blocks; `map<int, T>`'s `operator[]`
//!   and `insert` over random, ascending and descending keys with every kind of hint; the 36-byte-node map's
//!   `operator[]` over the same kinds of key; and the suitability map's `operator[]` over the same kinds of key and its
//!   assignment between trees of many sizes, to itself included.
//! - `STD_TREES_LIVE`: `rand` from the live seed, table growth, `clear` and range destruction on copies of every live
//!   entity's mixer queue, clears and destructors over copies of the live habitats' and the AI manager's trees,
//!   assignments, inserts and `operator[]` of the live habitats' suitability species, and the 36-byte-node `operator[]`
//!   over the live entities' type pointers.

use std::ffi::c_void;
use std::io::Write;

use openzt_detour::generated::{
    msvc_std::{COPY_UINT_0X404A04, DISTANCE_TREE_ITER_0X4018F7, DISTANCE_TREE_ITER_THUNK_0X42790D, RAND},
    msvc_std_dequegxmixerchain::{CLEAR_0X41BF8F, DESTROY_RANGE_0X411CAD, DESTRUCTOR_0X41DECC, REALLOCATE_MAP_0X612ABE},
    msvc_std_map_string_word::INSERT_0X40ACB3 as MAP_STRING_WORD_INSERT,
    msvc_std_mapint_float::{OPERATOR_INDEX as INT_MAP_INDEX, TREE as INT_FLOAT_MAP_CTOR},
    msvc_std_mapint_habitatsuitability::{
        OPERATOR_ASSIGN as SUITABILITY_MAP_ASSIGN, OPERATOR_INDEX as SUITABILITY_MAP_INDEX, TREE as SUITABILITY_MAP_CTOR,
        TREE_DTOR as SUITABILITY_MAP_DTOR,
    },
    msvc_std_tree20::{CLEAR_1 as TREE20_CLEAR, DESTROY as TREE20_DESTROY},
    msvc_std_tree32::{TREE32_DEFAULT_0X4B3805 as TREE32_DEFAULT_CTOR, TREE32_FLAG as TREE32_CTOR},
    msvc_std_tree36::{CLEAR as TREE36_CLEAR, OPERATOR_INDEX as TREE36_INDEX},
    msvc_std_tree40::TREE40_CTOR,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    zthabitat::{SPECIES_SUITABILITY_CACHE_ALLOC, SPECIES_SUITABILITY_CACHE_CLEAR, SPECIES_SUITABILITY_CACHE_DTOR},
    zthabitatsuitabilityrecord::CONSTRUCTOR as SUITABILITY_RECORD_CTOR,
};
use tracing::error;

use super::std_containers::{base, compare_poles, compare_poles_sizes, head_address, prime, Allocator, Pole, Rng, POLES};
use super::std_vectors_megatile::pattern_free_blocks;
use crate::game_rand::{self, live_support as rand_support};
use crate::globals::globals;
use crate::msvc_deque::{self, MsvcDeque, MIXER_QUEUE_BLOCK_BYTES};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off, write_success_line};
use crate::std_trees::{
    self, INT_FLOAT_NODE_SIZE, INT_MAP_INSERT, SUITABILITY_NODE_SIZE, TREE20_NODE_SIZE, TREE32_NODE_SIZE, TREE36_NODE_SIZE,
    TREE40_NODE_SIZE,
};
use crate::std_vectors;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_pool;
use crate::vanilla_rbtree::{rb_int_map_insert, rb_tree_clear, rb_tree_destroy, walk_nodes};
use crate::zthabitat::habitat::ZTHabitatSuitabilityRecord;
use crate::zthabitat::suitability_cache_keys;

const SEED_RVA: u32 = 0x0023_8060;
const AI_MGR_RVA: u32 = 0x0023_8098;
const AI_MGR_LISTENER_TREE: u32 = 0xc0;
const HABITAT_ESCAPE_TREE: u32 = 0x16c;
const HABITAT_SUITABILITY: u32 = 0x148;
const ENTITY_MIXER_QUEUE: u32 = 0x8c;
const ENTITY_TYPE: u32 = 0x128;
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

const CHAIN_BYTES: u32 = 0xc;
const CHAINS_PER_BLOCK: u32 = MIXER_QUEUE_BLOCK_BYTES / CHAIN_BYTES;
const QUEUE_TABLE: usize = 8;
/// Words no pole may follow: a destroyed element or block outside the queue would fault.
const POISON: u32 = 0xdead_0000;
/// The freelists the link vectors of up to ten links come from.
const LINK_CLASSES: [u32; 10] = [12, 24, 36, 48, 60, 72, 84, 96, 108, 120];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueueOperation {
    Clear,
    DestroyRange,
}

/// A mixer queue holding the elements `start..end` (positions counted from the first block's first element), each with a
/// `(links, capacity)` link vector.
#[derive(Clone, Debug)]
struct MixerQueue {
    start: u32,
    chains: Vec<(u32, u32)>,
}

impl MixerQueue {
    fn random(rng: &mut Rng, start: u32, length: u32) -> Self {
        let chains = (0..length)
            .map(|_| {
                let capacity = rng.next() % 13;
                (rng.next() % (capacity + 1), capacity)
            })
            .collect();
        MixerQueue { start, chains }
    }

    fn compare(&self, operation: QueueOperation, failures: &mut Vec<String>) {
        LINK_CLASSES.iter().for_each(|&size| prime(size));
        let end = self.start + self.chains.len() as u32;
        let used = end / CHAINS_PER_BLOCK + 1;
        let mut deque = Box::new([0u32; DEQUE_WORDS]);
        let address = deque.as_mut_ptr() as u32;
        let mut table = Box::new([0u32; QUEUE_TABLE]);
        let table_address = table.as_mut_ptr() as u32;
        let mut mixers = Box::new([[0u32; 16]; 4]);
        let mixers_address = mixers.as_mut_ptr() as u32;
        let label = format!("{operation:?} of a queue of {} chains from {}", self.chains.len(), self.start);
        compare_poles_sizes(failures, &label, &LINK_CLASSES, |pole| {
            let blocks: Vec<u32> = (0..used).map(|_| unsafe { OPERATOR_NEW.original()(MIXER_QUEUE_BLOCK_BYTES) as u32 }).collect();
            for &block in &blocks {
                (0..MIXER_QUEUE_BLOCK_BYTES).step_by(4).for_each(|offset| save_to_memory(block + offset, POISON));
            }
            for index in 0..QUEUE_TABLE as u32 {
                save_to_memory(table_address + index * 4, blocks.get(index as usize).copied().unwrap_or(POISON));
            }
            for mixer in 0..4 {
                save_to_memory(mixers_address + mixer * 0x40 + 0x20, 1000u32);
            }
            let element = |position: u32| blocks[(position / CHAINS_PER_BLOCK) as usize] + position % CHAINS_PER_BLOCK * CHAIN_BYTES;
            for (index, &(links, capacity)) in self.chains.iter().enumerate() {
                let bytes = capacity * CHAIN_BYTES;
                let buffer = if bytes == 0 { 0 } else { allocate(bytes) };
                for link in 0..capacity {
                    let mixer = (index as u32 + link) % 5;
                    let target = if link >= links { POISON } else if mixer == 4 { 0 } else { mixers_address + mixer * 0x40 };
                    for (word, value) in [target, link, index as u32].into_iter().enumerate() {
                        save_to_memory(buffer + link * CHAIN_BYTES + word as u32 * 4, value);
                    }
                }
                let at = element(self.start + index as u32);
                save_to_memory(at, buffer);
                save_to_memory(at + 4, buffer + links * CHAIN_BYTES);
                save_to_memory(at + 8, buffer + bytes);
            }
            let iterator = |position: u32| {
                let block = position / CHAINS_PER_BLOCK;
                let first = blocks[block as usize];
                [element(position), first, first + MIXER_QUEUE_BLOCK_BYTES, table_address + block * 4]
            };
            let (start, finish) = (iterator(self.start), iterator(end));
            for (offset, &word) in start.iter().chain(&finish).chain(&[table_address, QUEUE_TABLE as u32]).enumerate() {
                save_to_memory(address + offset as u32 * 4, word);
            }
            match (operation, pole) {
                (QueueOperation::Clear, Pole::Vanilla) => unsafe { CLEAR_0X41BF8F.vanilla()(address as *const u32) },
                (QueueOperation::Clear, Pole::Port) => msvc_deque::clear_mixer_queue(address),
                (QueueOperation::Clear, Pole::Hooked) => unsafe { CLEAR_0X41BF8F.hooked()(address as *const u32) },
                (QueueOperation::DestroyRange, Pole::Port) => msvc_deque::destroy_mixer_chains(start, finish[0]),
                (QueueOperation::DestroyRange, _) => {
                    let [a, b, c, d] = start;
                    let [e, f, g, h] = finish;
                    let destroy = match pole {
                        Pole::Vanilla => unsafe { DESTROY_RANGE_0X411CAD.vanilla() },
                        _ => unsafe { DESTROY_RANGE_0X411CAD.hooked() },
                    };
                    unsafe { destroy(a, b, c, d, e, f, g, h) };
                }
            }
            // Block addresses differ between poles, so each iterator word is recorded relative to its block.
            let mut state = Vec::new();
            for iterator in 0..2u32 {
                let words = words(address + iterator * 0x10, 4);
                let node = words[3].wrapping_sub(table_address) / 4;
                let block = blocks.get(node as usize).copied().unwrap_or(0);
                state.extend(words[..3].iter().map(|word| word.wrapping_sub(block)));
                state.push(node);
            }
            state.extend([0, 1, 2, 3].map(|mixer| get_from_memory::<u32>(mixers_address + mixer * 0x40 + 0x20)));
            let mut log = vec![state];
            log.extend(LINK_CLASSES.iter().map(|&size| freelist(size)));
            // `clear` keeps the first block and frees the rest.
            let surviving = if operation == QueueOperation::Clear { 1 } else { blocks.len() };
            for &block in blocks.iter().take(surviving) {
                unsafe { OPERATOR_DELETE.original()(block) };
            }
            log
        });
    }
}

fn check_queue_clears(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut rng = Rng(0x6a09_e667);
    let last = CHAINS_PER_BLOCK - 1;
    let spans = [
        (0, 0),
        (5, 0),
        (last, 0),
        (0, 1),
        (3, 7),
        (0, last),
        (last, 1),
        (30, 12),
        (30, 20),
        (0, CHAINS_PER_BLOCK),
        (7, CHAINS_PER_BLOCK + 9),
        (last, CHAINS_PER_BLOCK + 2),
        (40, CHAINS_PER_BLOCK + 2),
        (2, 2 * CHAINS_PER_BLOCK),
    ];
    for (start, length) in spans {
        let queue = MixerQueue::random(&mut rng, start, length);
        for operation in [QueueOperation::Clear, QueueOperation::DestroyRange] {
            queue.compare(operation, failures);
            cases += 1;
        }
    }
    // A queue that never allocated anything.
    for pole in POLES {
        let mut deque = Box::new([0u32; DEQUE_WORDS]);
        let address = deque.as_mut_ptr() as u32;
        match pole {
            Pole::Vanilla => unsafe { CLEAR_0X41BF8F.vanilla()(address as *const u32) },
            Pole::Port => msvc_deque::clear_mixer_queue(address),
            Pole::Hooked => unsafe { CLEAR_0X41BF8F.hooked()(address as *const u32) },
        }
        if *deque != [0; DEQUE_WORDS] {
            failures.push(format!("{pole:?} changed an empty queue: {deque:x?}"));
        }
        cases += 1;
    }
    cases
}

/// The shape of the live queue at `deque` as a [`MixerQueue`], if it has a table and is small enough to copy.
fn live_mixer_queue(deque: u32) -> Option<MixerQueue> {
    let queue = live_queue(deque)?;
    let (start_cur, start_first): (u32, u32) = (get_from_memory(deque), get_from_memory(deque + 4));
    let (finish_cur, finish_first): (u32, u32) = (get_from_memory(deque + 0x10), get_from_memory(deque + 0x14));
    let blocks = queue.blocks.len() as u32;
    if blocks as usize > 3 {
        return None;
    }
    let start = start_cur.wrapping_sub(start_first) / CHAIN_BYTES;
    let end = (blocks - 1) * CHAINS_PER_BLOCK + finish_cur.wrapping_sub(finish_first) / CHAIN_BYTES;
    if start >= CHAINS_PER_BLOCK || end < start {
        return None;
    }
    let chains = (start..end)
        .map(|position| {
            let at = queue.blocks[(position / CHAINS_PER_BLOCK) as usize] + position % CHAINS_PER_BLOCK * CHAIN_BYTES;
            let (begin, last, capacity): (u32, u32, u32) = (get_from_memory(at), get_from_memory(at + 4), get_from_memory(at + 8));
            let capacity = (capacity.wrapping_sub(begin) / CHAIN_BYTES).min(12);
            ((last.wrapping_sub(begin) / CHAIN_BYTES).min(capacity), capacity)
        })
        .collect();
    Some(MixerQueue { start, chains })
}

/// Every node of the map at `container`: address, colour, links, key and value, after the container's and the head's
/// words.
fn dump_map(container: u32, node_size: u32) -> Vec<u32> {
    let head: u32 = get_from_memory(container);
    let mut out = words(container, 3);
    out.push(u32::from(get_from_memory::<u8>(head)));
    out.extend(words(head + 4, 3));
    for node in walk_nodes(head).take(128) {
        out.push(node);
        out.push(u32::from(get_from_memory::<u8>(node)));
        out.extend(words(node + 4, node_size / 4 - 1));
    }
    out
}

#[derive(Clone, Copy, Debug)]
enum Keys {
    Narrow,
    Wide,
    Ascending,
    Descending,
}

impl Keys {
    fn draw(self, rng: &mut Rng, step: i32) -> i32 {
        match self {
            Keys::Narrow => (rng.next() % 41) as i32 - 20,
            Keys::Wide => match rng.next() % 6 {
                0 => i32::MIN,
                1 => i32::MAX,
                2 => 0,
                _ => rng.next() as i32,
            },
            Keys::Ascending => step * 3 - 100,
            Keys::Descending => 100 - step * 3,
        }
    }
}

/// Runs a script of `operator[]` calls and hinted inserts in every pole; returns how often each hint kind was used.
fn check_int_map(failures: &mut Vec<String>, keys: Keys, seed: u32, steps: i32) -> [usize; 4] {
    prime(INT_FLOAT_NODE_SIZE);
    let mut container = Box::new([0u32; 3]);
    let container = container.as_mut_ptr() as u32;
    let used = std::cell::Cell::new([0usize; 4]);
    compare_poles(failures, &format!("int map of {keys:?} keys, seed {seed:#x}"), INT_FLOAT_NODE_SIZE, |pole| {
        let mut rng = Rng(seed);
        save_to_memory(container + 8, 0u32);
        std_trees::construct_int_float_map(container, 0);
        let head: u32 = get_from_memory(container);
        let mut log = Vec::new();
        for step in 0..steps {
            let key = keys.draw(&mut rng, step);
            let value = rng.next();
            let answer = if rng.next() % 3 == 0 {
                let slot = match pole {
                    Pole::Vanilla => unsafe { INT_MAP_INDEX.vanilla()(container as *const c_void, &key) as u32 },
                    Pole::Port => std_trees::int_map_value(container, key),
                    Pole::Hooked => unsafe { INT_MAP_INDEX.hooked()(container as *const c_void, &key) as u32 },
                };
                let found: u32 = get_from_memory(slot);
                save_to_memory(slot, value);
                vec![slot, found]
            } else {
                let nodes: Vec<u32> = walk_nodes(head).take(128).collect();
                let kind = (rng.next() % 4) as usize;
                // The end, the beginning, the key's successor (the hint vanilla takes) and any node at all.
                let hint = match kind {
                    0 => head,
                    1 => get_from_memory(head + 8),
                    2 => nodes.iter().copied().find(|&node| get_from_memory::<i32>(node + 0x10) > key).unwrap_or(head),
                    _ => nodes.get(rng.next() as usize % (nodes.len() + 1)).copied().unwrap_or(head),
                };
                if pole == Pole::Port {
                    let mut counts = used.get();
                    counts[kind] += 1;
                    used.set(counts);
                }
                let pair = [key, value as i32];
                let mut result = 0u32;
                let result_address = std::ptr::addr_of_mut!(result);
                let returned_result = match pole {
                    Pole::Port => {
                        result = rb_int_map_insert(container, key, value);
                        true
                    }
                    _ => {
                        let insert = match pole {
                            Pole::Vanilla => unsafe { INT_MAP_INSERT.vanilla() },
                            _ => unsafe { INT_MAP_INSERT.hooked() },
                        };
                        let returned = unsafe { insert(container as *const c_void, result_address, hint as *const i8, pair.as_ptr()) };
                        returned == result_address as *const u32
                    }
                };
                vec![result, u32::from(returned_result)]
            };
            log.push(answer);
            log.push(dump_map(container, INT_FLOAT_NODE_SIZE));
        }
        rb_tree_destroy(container, INT_FLOAT_NODE_SIZE);
        log
    });
    used.get()
}

fn check_int_maps(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut hints = [0usize; 4];
    for (keys, seeds) in [(Keys::Narrow, 12), (Keys::Wide, 6), (Keys::Ascending, 4), (Keys::Descending, 4)] {
        for seed in 1..=seeds {
            let used = check_int_map(failures, keys, u32::wrapping_mul(seed, 0x9e37_79b9), 70);
            hints.iter_mut().zip(used).for_each(|(total, used)| *total += used);
            cases += 1;
        }
    }
    if hints.contains(&0) {
        failures.push(format!("an insert hint kind was never used: {hints:?}"));
    }
    cases
}

fn construct_tree36(container: u32) {
    let head = allocate(TREE36_NODE_SIZE);
    save_to_memory(head, 0u8);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(container, head);
    save_to_memory(container + 4, 0u32);
    save_to_memory(container + 8, 0u32);
}

/// Runs `operator[]` over `keys` in every pole, comparing each slot, the value found in it and the tree.
fn check_tree36_map(failures: &mut Vec<String>, label: &str, keys: &[u32]) {
    prime(TREE36_NODE_SIZE);
    let mut container = Box::new([0u32; 3]);
    let container = container.as_mut_ptr() as u32;
    compare_poles(failures, label, TREE36_NODE_SIZE, |pole| {
        construct_tree36(container);
        let mut log = Vec::new();
        for (step, &key) in (0u32..).zip(keys) {
            let slot = match pole {
                Pole::Vanilla => unsafe { TREE36_INDEX.vanilla()(container as *const u32, &key) as u32 },
                Pole::Port => std_trees::tree36_value(container, key),
                Pole::Hooked => unsafe { TREE36_INDEX.hooked()(container as *const u32, &key) as u32 },
            };
            log.push(vec![slot]);
            log.push(words(slot, 4));
            for word in 0..4 {
                save_to_memory(slot + word * 4, key.rotate_left(word) ^ step ^ 0x5a5a_0000);
            }
            log.push(dump_map(container, TREE36_NODE_SIZE));
        }
        rb_tree_destroy(container, TREE36_NODE_SIZE);
        log
    });
}

fn check_tree36_maps(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut rng = Rng(0x3c6e_f372);
    for (kind, scripts) in [(Keys::Narrow, 12), (Keys::Wide, 6), (Keys::Ascending, 4), (Keys::Descending, 4)] {
        for script in 0..scripts {
            let keys: Vec<u32> = (0..70).map(|step| kind.draw(&mut rng, step) as u32).collect();
            check_tree36_map(failures, &format!("36-byte-node map of {kind:?} keys, script {script}"), &keys);
            cases += 1;
        }
    }
    cases
}

/// The suitability tree at `container` by structure: its size and comparator, then every node's colour, parent link and
/// payload in pre-order, then the keys the head calls first and last.
fn dump_suitability(container: u32) -> Vec<u32> {
    fn walk(node: u32, parent: u32, depth: u32, out: &mut Vec<u32>) {
        if node == 0 || depth > 32 {
            out.push(0);
            return;
        }
        out.push(1);
        out.push(u32::from(get_from_memory::<u8>(node)));
        out.push(u32::from(get_from_memory::<u32>(node + 4) == parent));
        out.extend(words(node + 0x10, 0x1d));
        walk(get_from_memory(node + 8), node, depth + 1, out);
        walk(get_from_memory(node + 0xc), node, depth + 1, out);
    }
    let head: u32 = get_from_memory(container);
    let mut out = vec![get_from_memory(container + 4), u32::from(get_from_memory::<u8>(container + 8)), u32::from(get_from_memory::<u8>(head))];
    walk(get_from_memory(head + 4), head, 0, &mut out);
    for offset in [8, 0xc] {
        let end: u32 = get_from_memory(head + offset);
        out.extend([u32::from(end == head), if end == head { 0 } else { get_from_memory(end + 0x10) }]);
    }
    out
}

fn build_suitability(container: u32, comparator: u8, keys: &[i32], salt: u32) {
    std_trees::construct_suitability_map(container, comparator);
    for &key in keys {
        let record = unsafe { SUITABILITY_MAP_INDEX.vanilla()(container as *const i32, &key) } as u32;
        for word in 0..0x1c {
            save_to_memory(record + word * 4, salt ^ (key as u32).rotate_left(word) ^ word);
        }
    }
}

/// Assigns a map of `source_keys` to one of `destination_keys` (or to itself) in every pole.
fn check_suitability_assign(failures: &mut Vec<String>, source_keys: &[i32], destination_keys: &[i32], to_itself: bool) {
    let mut containers = Box::new([[0u32; 3]; 2]);
    let destination = containers[0].as_mut_ptr() as u32;
    let source = containers[1].as_mut_ptr() as u32;
    let seen: Vec<Vec<Vec<u32>>> = POLES
        .iter()
        .map(|&pole| {
            build_suitability(source, 0x5a, source_keys, 0x1000_0001);
            build_suitability(destination, 0x11, destination_keys, 0x2000_0002);
            let target = if to_itself { source } else { destination };
            let answered = match pole {
                Pole::Vanilla => unsafe { SUITABILITY_MAP_ASSIGN.vanilla()(target as *const i32, source as *const i32) as u32 },
                Pole::Port => {
                    std_trees::assign_suitability_map(target, source);
                    target
                }
                Pole::Hooked => unsafe { SUITABILITY_MAP_ASSIGN.hooked()(target as *const i32, source as *const i32) as u32 },
            };
            let log = vec![vec![u32::from(answered == target)], dump_suitability(destination), dump_suitability(source)];
            rb_tree_destroy(destination, SUITABILITY_NODE_SIZE);
            rb_tree_destroy(source, SUITABILITY_NODE_SIZE);
            log
        })
        .collect();
    if seen[0] != seen[1] || seen[0] != seen[2] {
        let which: Vec<usize> = (0..3).filter(|&step| seen[0][step] != seen[1][step] || seen[0][step] != seen[2][step]).collect();
        failures.push(format!(
            "suitability map assignment, {} keys over {} (to itself: {to_itself}) differs in steps {which:?}",
            source_keys.len(),
            destination_keys.len()
        ));
    }
}

/// Runs `operator[]` over `keys` in every pole, comparing where each record sits, what it holds and the tree.
fn check_suitability_index(failures: &mut Vec<String>, label: &str, keys: &[i32]) {
    let mut container = Box::new([0u32; 3]);
    let container = container.as_mut_ptr() as u32;
    let seen: Vec<Vec<Vec<u32>>> = POLES
        .iter()
        .map(|&pole| {
            std_trees::construct_suitability_map(container, 0x5a);
            let head: u32 = get_from_memory(container);
            let mut log = Vec::new();
            for (step, &key) in (0u32..).zip(keys) {
                let slot = match pole {
                    Pole::Vanilla => unsafe { SUITABILITY_MAP_INDEX.vanilla()(container as *const i32, &key) as u32 },
                    Pole::Port => std_trees::suitability_map_value(container, key),
                    Pole::Hooked => unsafe { SUITABILITY_MAP_INDEX.hooked()(container as *const i32, &key) as u32 },
                };
                let position = walk_nodes(head).position(|node| node + 0x14 == slot).map_or(u32::MAX, |at| at as u32);
                let mut record = words(slot, 0x1c);
                // A new record's last two bytes are padding vanilla copies from its stack.
                record[0x1b] &= 0xffff;
                log.push(vec![position]);
                log.push(record);
                for word in 0..0x1c {
                    save_to_memory(slot + word * 4, step ^ (key as u32).rotate_left(word) ^ 0x3000_0003);
                }
                log.push(dump_suitability(container));
            }
            rb_tree_destroy(container, SUITABILITY_NODE_SIZE);
            log
        })
        .collect();
    for (pole, log) in POLES.iter().zip(&seen).skip(1) {
        if *log != seen[0] {
            let at = (0..seen[0].len()).find(|&i| seen[0].get(i) != log.get(i));
            failures.push(format!("{label}: {pole:?} differs from vanilla at entry {at:?}"));
        }
    }
}

fn check_suitability_indexes(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut rng = Rng(0xa54f_f53a);
    for (kind, scripts) in [(Keys::Narrow, 8), (Keys::Wide, 4), (Keys::Ascending, 2), (Keys::Descending, 2)] {
        for script in 0..scripts {
            let keys: Vec<i32> = (0..60).map(|step| kind.draw(&mut rng, step)).collect();
            check_suitability_index(failures, &format!("suitability map of {kind:?} keys, script {script}"), &keys);
            cases += 1;
        }
    }
    cases
}

fn check_suitability_assigns(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut rng = Rng(0xbb67_ae85);
    let mut keys = |count: usize| (0..count).map(|_| (rng.next() % 500) as i32 - 100).collect::<Vec<i32>>();
    for source in [0usize, 1, 2, 3, 7, 20, 60] {
        for destination in [0usize, 1, 5, 30] {
            let (source, destination) = (keys(source), keys(destination));
            check_suitability_assign(failures, &source, &destination, false);
            cases += 1;
        }
        check_suitability_assign(failures, &keys(source), &[], true);
        cases += 1;
    }
    cases
}

/// The head allocation, head release and `clear` of `ZTHabitat`'s own suitability map.
fn check_suitability_cache(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let mut container = Box::new([0u32; 3]);
    let container = container.as_mut_ptr() as u32;
    let delete_head = |container: u32| unsafe { OPERATOR_DELETE.original()(get_from_memory(container)) };

    let mut compare = |failures: &mut Vec<String>, label: &str, script: &dyn Fn(Pole) -> Vec<Vec<u32>>| {
        let seen: Vec<Vec<Vec<u32>>> = POLES.iter().map(|&pole| script(pole)).collect();
        if seen[0] != seen[1] || seen[0] != seen[2] {
            failures.push(format!("{label}: vanilla {:x?}, port {:x?}, hooked {:x?}", seen[0], seen[1], seen[2]));
        }
        cases += 1;
    };

    compare(failures, "suitability head allocation", &|pole| {
        for (offset, word) in [(0, 0xdead_beef_u32), (4, 0x11), (8, 0x22)] {
            save_to_memory(container + offset, word);
        }
        let this = container as *const c_void;
        let answered = match pole {
            Pole::Vanilla => unsafe { SPECIES_SUITABILITY_CACHE_ALLOC.vanilla()(this, 0) as u32 },
            Pole::Port => {
                std_trees::alloc_suitability_head(container);
                container
            }
            Pole::Hooked => unsafe { SPECIES_SUITABILITY_CACHE_ALLOC.hooked()(this, 0) as u32 },
        };
        let head: u32 = get_from_memory(container);
        let log = vec![vec![u32::from(answered == container), u32::from(head != 0 && head != 0xdead_beef)], words(container + 4, 2)];
        delete_head(container);
        log
    });

    for with_head in [false, true] {
        compare(failures, &format!("suitability head release, head present: {with_head}"), &|pole| {
            let head = if with_head { unsafe { OPERATOR_NEW.original()(SUITABILITY_NODE_SIZE) as u32 } } else { 0 };
            for (offset, word) in [(0, head), (4, 0x11), (8, 0x22)] {
                save_to_memory(container + offset, word);
            }
            let this = container as *const c_void;
            match pole {
                Pole::Vanilla => unsafe { SPECIES_SUITABILITY_CACHE_DTOR.vanilla()(this) },
                Pole::Port => std_trees::delete_suitability_head(container),
                Pole::Hooked => unsafe { SPECIES_SUITABILITY_CACHE_DTOR.hooked()(this) },
            }
            vec![vec![u32::from(get_from_memory::<u32>(container) == head)], words(container + 4, 2)]
        });
    }

    let clear = |pole: Pole| {
        let this = container as *const c_void;
        match pole {
            Pole::Vanilla => unsafe { SPECIES_SUITABILITY_CACHE_CLEAR.vanilla()(this) },
            Pole::Port => rb_tree_clear(container, SUITABILITY_NODE_SIZE),
            Pole::Hooked => unsafe { SPECIES_SUITABILITY_CACHE_CLEAR.hooked()(this) },
        }
    };
    for count in [0i32, 1, 2, 3, 7, 40] {
        let keys: Vec<i32> = (0..count).map(|key| (key * 37) % 101 - 50).collect();
        compare(failures, &format!("suitability clear of {count} keys"), &|pole| {
            build_suitability(container, 0x5a, &keys, 0x4000_0004);
            clear(pole);
            let log = vec![dump_suitability(container)];
            rb_tree_destroy(container, SUITABILITY_NODE_SIZE);
            log
        });
    }
    compare(failures, "suitability clear with a size of 0", &|pole| {
        std_trees::construct_suitability_map(container, 0x5a);
        let head: u32 = get_from_memory(container);
        save_to_memory(head + 8, 0x1234u32);
        clear(pole);
        let log = vec![words(head + 4, 1), words(head + 8, 1), words(container + 4, 1)];
        save_to_memory(head + 8, head);
        delete_head(container);
        log
    });
    cases
}

/// `ZTHabitatSuitabilityRecord`'s constructor over a dirty buffer with a guard word past the record.
fn check_suitability_record_constructor(failures: &mut Vec<String>) -> usize {
    let mut buffer = Box::new([0u32; 0x1d]);
    let record = buffer.as_mut_ptr() as u32;
    let seen: Vec<(bool, Vec<u32>)> = POLES
        .iter()
        .map(|&pole| {
            for word in 0..0x1d {
                save_to_memory(record + word * 4, 0xa5a5_a5a5u32);
            }
            let answered = match pole {
                Pole::Vanilla => unsafe { SUITABILITY_RECORD_CTOR.vanilla()(record as *const u32) as u32 },
                Pole::Port => ZTHabitatSuitabilityRecord::construct(record),
                Pole::Hooked => unsafe { SUITABILITY_RECORD_CTOR.hooked()(record as *const u32) as u32 },
            };
            (answered == record, words(record, 0x1d))
        })
        .collect();
    if seen[0] != seen[1] || seen[0] != seen[2] {
        failures.push(format!("suitability record constructor: vanilla {:x?}, port {:x?}, hooked {:x?}", seen[0], seen[1], seen[2]));
    }
    1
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
    let cleared = check_queue_clears(&mut failures);
    let inserted = check_int_maps(&mut failures);
    let assigned = check_suitability_assigns(&mut failures);
    let indexed = check_tree36_maps(&mut failures);
    let records = check_suitability_indexes(&mut failures);
    let caches = check_suitability_cache(&mut failures);
    let record_constructors = check_suitability_record_constructor(&mut failures);
    let groups = [copies, constructed, torn_down, destroyed, fits, slides, moves, cleared, inserted, assigned, indexed, records, caches, record_constructors];
    if groups.contains(&0) {
        failures.push(format!("a group ran no cases: {groups:?}"));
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
            if let Some(shape) = live_mixer_queue(entity + ENTITY_MIXER_QUEUE) {
                shape.compare(QueueOperation::Clear, &mut failures);
                shape.compare(QueueOperation::DestroyRange, &mut failures);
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

    let mut species_maps = 0;
    for index in 0..habitats.len() {
        let habitat = habitats.get_ptr(index);
        if habitat == 0 {
            continue;
        }
        let keys = suitability_cache_keys(habitat + HABITAT_SUITABILITY);
        if keys.is_empty() {
            continue;
        }
        check_suitability_assign(&mut failures, &keys, &[keys[0], -1], false);
        // Highest first, then every species again so the second half takes the existing entries.
        let script: Vec<i32> = keys.iter().rev().chain(&keys).copied().take(120).collect();
        check_suitability_index(&mut failures, &format!("suitability map of the species of {habitat:#x}"), &script);
        prime(INT_FLOAT_NODE_SIZE);
        let mut container = Box::new([0u32; 3]);
        let container = container.as_mut_ptr() as u32;
        compare_poles(&mut failures, &format!("int map of the species of {habitat:#x}"), INT_FLOAT_NODE_SIZE, |pole| {
            save_to_memory(container + 8, 0u32);
            std_trees::construct_int_float_map(container, 0);
            let mut log = Vec::new();
            for &key in keys.iter().take(60) {
                let slot = match pole {
                    Pole::Vanilla => unsafe { INT_MAP_INDEX.vanilla()(container as *const c_void, &key) as u32 },
                    Pole::Port => std_trees::int_map_value(container, key),
                    Pole::Hooked => unsafe { INT_MAP_INDEX.hooked()(container as *const c_void, &key) as u32 },
                };
                log.push(vec![slot]);
                log.push(dump_map(container, INT_FLOAT_NODE_SIZE));
            }
            rb_tree_destroy(container, INT_FLOAT_NODE_SIZE);
            log
        });
        species_maps += 1;
        if species_maps == 6 {
            break;
        }
    }

    // The escape cache is keyed by entity type pointers; repeats take the existing entry.
    let mut types: Vec<u32> = Vec::new();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() && types.len() < 70 {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity != 0 {
            types.push(get_from_memory(entity + ENTITY_TYPE));
        }
    }
    check_tree36_map(&mut failures, "36-byte-node map of the live entity types", &types);

    if types.is_empty() {
        failures.push("the live zoo has no entity".to_string());
    }
    if species_maps == 0 {
        failures.push("the live zoo has no habitat with suitability species".to_string());
    }
    if queues == 0 {
        failures.push("the live zoo has no mixer queue".to_string());
    }
    if trees.is_empty() {
        failures.push("the live zoo has no tree to copy".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

fn call_string_map_find(pole: Pole, container: u32, key_bytes: &[u8]) -> (u32, bool) {
    let key = crate::vanilla_string::VanillaString::from_bytes(key_bytes);
    let mut out = 0u32;
    let out_ptr = &mut out as *mut u32;
    match pole {
        Pole::Vanilla => {
            let ret = unsafe { std_trees::FIND_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_FRCQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q33STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING21_GENERIC_ITERATOR0.vanilla()(container as *const c_void, out_ptr.cast(), key.as_ptr() as *const u8) };
            (out, ret == out_ptr.cast())
        }
        Pole::Port => (std_trees::string_map_find(container, key.as_ptr() as u32), true),
        Pole::Hooked => {
            let ret = unsafe { std_trees::FIND_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_FRCQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q33STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING21_GENERIC_ITERATOR0.hooked()(container as *const c_void, out_ptr.cast(), key.as_ptr() as *const u8) };
            (out, ret == out_ptr.cast())
        }
    }
}

/// `STD_TREES_STRING_MAP_FIND_LIVE`: compares `map<string, T>::find` (`0x00401b9f`) across `.vanilla()`, the Rust
/// port and `.hooked()` on an empty map, a synthetic string map (including empty string, prefixes and high bytes for
/// unsigned order) and a live `ZTWorldMgr` string map.
pub(crate) fn run_std_trees_string_map_find_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let mut container_storage = Box::new([0u32; 3]);
    let container = container_storage.as_mut_ptr() as u32;
    std_trees::construct_tree32(container, 0);

    // Empty map.
    for key in [b"".as_slice(), b"alpha"] {
        let vanilla = call_string_map_find(Pole::Vanilla, container, key);
        for pole in [Pole::Port, Pole::Hooked] {
            let got = call_string_map_find(pole, container, key);
            if got != vanilla {
                failures.push(format!("empty map key={key:?}: {pole:?} {got:x?} != vanilla {vanilla:x?}"));
            }
        }
    }

    // Populated synthetic string map.
    let present: &[&[u8]] = &[b"", b"a", b"aa", b"ab", b"b", b"middle", b"zebra", b"\x80", b"\xff"];
    let absent: &[&[u8]] = &[b"\x01", b"aaa", b"ac", b"m", b"middle2", b"z", b"zzzz", b"\x7f", b"\xfe"];
    let make_key = |bytes: &[u8]| -> [u32; 3] {
        let mut slot = [0u32; 3];
        let ptr = slot.as_mut_ptr() as u32;
        let start = bytes.as_ptr() as u32;
        crate::vanilla_string::construct_range(ptr, start, start + bytes.len() as u32);
        slot
    };
    for &key in present {
        crate::vanilla_rbtree::rb_string_map_find_or_insert(container, key, &make_key);
    }
    for &key in present.iter().chain(absent.iter()) {
        let vanilla = call_string_map_find(Pole::Vanilla, container, key);
        for pole in [Pole::Port, Pole::Hooked] {
            let got = call_string_map_find(pole, container, key);
            if got != vanilla {
                failures.push(format!("synthetic map key={key:?}: {pole:?} {got:x?} != vanilla {vanilla:x?}"));
            }
        }
    }
    crate::vanilla_rbtree::rb_string_map_clear(container, &|node| {
        crate::vanilla_string::free_buffer(node + 0x10);
    });
    rb_tree_destroy(container, TREE32_NODE_SIZE);

    // Live string map from ZTWorldMgr (building map at RVA 0x239060).
    let live_map = crate::globals::get_module_base("zoo.exe") as u32 + 0x0023_9060;
    let live_head: u32 = get_from_memory(live_map);
    if live_head == 0 {
        failures.push("live building map head is null".to_string());
    } else {
        let mut live_keys: Vec<Vec<u8>> = Vec::new();
        for node in walk_nodes(live_head).take(40) {
            let begin: u32 = get_from_memory(node + 0x10);
            let end: u32 = get_from_memory(node + 0x14);
            let bytes = if begin == 0 || end <= begin {
                Vec::new()
            } else {
                unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }.to_vec()
            };
            live_keys.push(bytes);
        }
        live_keys.push(b"".to_vec());
        live_keys.push(b"__no_such_building__".to_vec());
        live_keys.push(b"zzzzzz".to_vec());
        for key in &live_keys {
            let vanilla = call_string_map_find(Pole::Vanilla, live_map, key);
            for pole in [Pole::Port, Pole::Hooked] {
                let got = call_string_map_find(pole, live_map, key);
                if got != vanilla {
                    failures.push(format!("live map key={:?}: {pole:?} {got:x?} != vanilla {vanilla:x?}", String::from_utf8_lossy(key)));
                }
            }
        }
    }

    finish_test("STD_TREES_STRING_MAP_FIND_LIVE", failures, failure_log)
}

fn call_string_map_lower_bound(pole: Pole, container: u32, key_bytes: &[u8]) -> (u32, bool) {
    let key = crate::vanilla_string::VanillaString::from_bytes(key_bytes);
    let mut out = 0u32;
    let out_ptr = &mut out as *mut u32;
    match pole {
        Pole::Vanilla => {
            let ret = unsafe { std_trees::TREE_LOWER_BOUND_0X407216.vanilla()(container as *const u32, out_ptr, key.as_ptr().cast()) };
            (out, ret == out_ptr)
        }
        Pole::Port => (std_trees::string_map_lower_bound(container, key.as_ptr() as u32), true),
        Pole::Hooked => {
            let ret = unsafe { std_trees::TREE_LOWER_BOUND_0X407216.hooked()(container as *const u32, out_ptr, key.as_ptr().cast()) };
            (out, ret == out_ptr)
        }
    }
}

/// `STD_TREES_STRING_MAP_LOWER_BOUND_LIVE`: compares `map<string, T>::lower_bound` (`0x00407216`) across
/// `.vanilla()`, the Rust port and `.hooked()` on an empty map, a synthetic string map (present, absent, prefix,
/// before-first, after-last and high-byte keys) and a live `ZTWorldMgr` string map.
pub(crate) fn run_std_trees_string_map_lower_bound_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let mut container_storage = Box::new([0u32; 3]);
    let container = container_storage.as_mut_ptr() as u32;
    std_trees::construct_tree32(container, 0);

    for key in [b"".as_slice(), b"alpha"] {
        let vanilla = call_string_map_lower_bound(Pole::Vanilla, container, key);
        for pole in [Pole::Port, Pole::Hooked] {
            let got = call_string_map_lower_bound(pole, container, key);
            if got != vanilla {
                failures.push(format!("empty map key={key:?}: {pole:?} {got:x?} != vanilla {vanilla:x?}"));
            }
        }
    }

    let present: &[&[u8]] = &[b"a", b"aa", b"ab", b"b", b"middle", b"zebra", b"\x80", b"\xfe"];
    let absent: &[&[u8]] = &[b"", b"\x01", b"aaa", b"ac", b"m", b"middle2", b"z", b"zzzz", b"\x7f", b"\xff"];
    let make_key = |bytes: &[u8]| -> [u32; 3] {
        let mut slot = [0u32; 3];
        let ptr = slot.as_mut_ptr() as u32;
        let start = bytes.as_ptr() as u32;
        crate::vanilla_string::construct_range(ptr, start, start + bytes.len() as u32);
        slot
    };
    for &key in present {
        crate::vanilla_rbtree::rb_string_map_find_or_insert(container, key, &make_key);
    }
    for &key in present.iter().chain(absent.iter()) {
        let vanilla = call_string_map_lower_bound(Pole::Vanilla, container, key);
        for pole in [Pole::Port, Pole::Hooked] {
            let got = call_string_map_lower_bound(pole, container, key);
            if got != vanilla {
                failures.push(format!("synthetic map key={key:?}: {pole:?} {got:x?} != vanilla {vanilla:x?}"));
            }
        }
    }
    crate::vanilla_rbtree::rb_string_map_clear(container, &|node| {
        crate::vanilla_string::free_buffer(node + 0x10);
    });
    rb_tree_destroy(container, TREE32_NODE_SIZE);

    let live_map = crate::globals::get_module_base("zoo.exe") as u32 + 0x0023_9060;
    let live_head: u32 = get_from_memory(live_map);
    if live_head == 0 {
        failures.push("live building map head is null".to_string());
    } else {
        let mut live_keys: Vec<Vec<u8>> = Vec::new();
        for node in walk_nodes(live_head).take(40) {
            let begin: u32 = get_from_memory(node + 0x10);
            let end: u32 = get_from_memory(node + 0x14);
            let bytes = if begin == 0 || end <= begin {
                Vec::new()
            } else {
                unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }.to_vec()
            };
            live_keys.push(bytes);
        }
        live_keys.push(b"".to_vec());
        live_keys.push(b"a".to_vec());
        live_keys.push(b"m".to_vec());
        live_keys.push(b"__no_such_building__".to_vec());
        live_keys.push(b"zzzzzz".to_vec());
        for key in &live_keys {
            let vanilla = call_string_map_lower_bound(Pole::Vanilla, live_map, key);
            for pole in [Pole::Port, Pole::Hooked] {
                let got = call_string_map_lower_bound(pole, live_map, key);
                if got != vanilla {
                    failures.push(format!("live map key={:?}: {pole:?} {got:x?} != vanilla {vanilla:x?}", String::from_utf8_lossy(key)));
                }
            }
        }
    }

    finish_test("STD_TREES_STRING_MAP_LOWER_BOUND_LIVE", failures, failure_log)
}

fn check_distance_pair(failures: &mut Vec<String>, label: &str, first: u32, last: u32, initial: i32) {
    let run_direct = |pole: Pole| -> i32 {
        let mut count = initial;
        match pole {
            Pole::Vanilla => unsafe { DISTANCE_TREE_ITER_0X4018F7.vanilla()(first as i32, last as i32, &mut count) },
            Pole::Port => std_trees::tree_iter_distance(first, last, &mut count as *mut i32 as u32),
            Pole::Hooked => unsafe { DISTANCE_TREE_ITER_0X4018F7.hooked()(first as i32, last as i32, &mut count) },
        }
        count
    };
    let run_thunk = |pole: Pole| -> i32 {
        let mut count = initial;
        match pole {
            Pole::Vanilla => with_ports_off(&["std_trees"], || unsafe {
                DISTANCE_TREE_ITER_THUNK_0X42790D.vanilla()(first as i32, last as i32, &mut count);
            }),
            Pole::Port => std_trees::tree_iter_distance(first, last, &mut count as *mut i32 as u32),
            Pole::Hooked => unsafe { DISTANCE_TREE_ITER_THUNK_0X42790D.hooked()(first as i32, last as i32, &mut count) },
        }
        count
    };

    let d_van = run_direct(Pole::Vanilla);
    for pole in [Pole::Port, Pole::Hooked] {
        let got = run_direct(pole);
        if got != d_van {
            failures.push(format!("direct {label} init={initial}: {pole:?} {got} != vanilla {d_van}"));
        }
    }
    let t_van = run_thunk(Pole::Vanilla);
    if t_van != d_van {
        failures.push(format!("thunk vanilla {label} init={initial}: {t_van} != direct vanilla {d_van}"));
    }
    for pole in [Pole::Port, Pole::Hooked] {
        let got = run_thunk(pole);
        if got != t_van {
            failures.push(format!("thunk {label} init={initial}: {pole:?} {got} != vanilla {t_van}"));
        }
    }
}

/// `STD_TREES_DISTANCE_LIVE`: compares `distance_tree_iter_0x4018f7` and its thunk `0x0042790d` across `.vanilla()`
/// (with `std_trees` detours switched off for the thunk's vanilla pole), the Rust port and `.hooked()`, on empty,
/// single-node, multi-node synthetic trees and live `ZTWorldMgr` / `BFAIMgr` / `ZTHabitat` trees.
pub(crate) fn run_std_trees_distance_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let mut container_storage = Box::new([0u32; 3]);
    let container = container_storage.as_mut_ptr() as u32;

    // Empty tree: head..head.
    std_trees::construct_int_float_map(container, 0);
    let head: u32 = get_from_memory(container);
    check_distance_pair(&mut failures, "empty", head, head, 0);
    check_distance_pair(&mut failures, "empty", head, head, 7);

    // Single-node tree.
    rb_int_map_insert(container, 10, 1);
    let leftmost: u32 = get_from_memory(head + 8);
    check_distance_pair(&mut failures, "single begin..end", leftmost, head, 0);
    check_distance_pair(&mut failures, "single begin..begin", leftmost, leftmost, 5);

    // Multi-node tree: test every ordered pair (i <= j) including end = head.
    for key in [5, 15, 2, 7, 12, 20, 1, 8, 13, 18, 25] {
        rb_int_map_insert(container, key, key as u32);
    }
    let mut iters: Vec<u32> = walk_nodes(head).collect();
    iters.push(head);
    for (i, &first) in iters.iter().enumerate() {
        for (j, &last) in iters.iter().enumerate().skip(i) {
            let init = if (i + j) % 3 == 0 { 11 } else { 0 };
            check_distance_pair(&mut failures, &format!("synth[{i}..{j}]"), first, last, init);
        }
    }
    rb_tree_destroy(container, INT_FLOAT_NODE_SIZE);

    // Live trees: ZTWorldMgr building map and BFAIMgr listener tree.
    let live_building_map = crate::globals::get_module_base("zoo.exe") as u32 + 0x0023_9060;
    let live_head: u32 = get_from_memory(live_building_map);
    if live_head == 0 {
        failures.push("live building map head is null".to_string());
    } else {
        let mut nodes: Vec<u32> = walk_nodes(live_head).collect();
        nodes.push(live_head);
        let len = nodes.len();
        let samples = [0, 1.min(len - 1), len / 2, len - 1];
        for &i in &samples {
            for &j in &samples {
                if i <= j {
                    check_distance_pair(&mut failures, &format!("live_building[{i}..{j}]"), nodes[i], nodes[j], 3);
                }
            }
        }
    }

    let ai_mgr: u32 = get_from_memory(base() + AI_MGR_RVA);
    if ai_mgr != 0 {
        let head: u32 = get_from_memory(ai_mgr + AI_MGR_LISTENER_TREE);
        if head != 0 {
            let first: u32 = get_from_memory(head + 8);
            check_distance_pair(&mut failures, "live_ai_listeners", first, head, 0);
        }
    }

    finish_test("STD_TREES_DISTANCE_LIVE", failures, failure_log)
}

/// `STD_TREES_MAP_STRING_WORD_INSERT_LIVE`: compares `msvc_std::map_string_word::insert_0x40acb3` across `.vanilla()`
/// (with `std_trees` and `std_containers` detours off), the Rust port and `.hooked()`, over new keys, duplicates,
/// empty and >128-byte keys.
pub(crate) fn run_std_trees_map_string_word_insert_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let long_key = "k".repeat(150);
    let entries: Vec<(&str, u32)> = vec![
        ("mango", 10),
        ("apple", 20),
        ("zebra", 30),
        ("", 40),
        ("mango", 999),
        ("banana", 50),
        ("a", 60),
        (long_key.as_str(), 70),
        (long_key.as_str(), 888),
        ("", 777),
        ("cherry", 80),
        ("date", 90),
    ];

    let run_pole = |pole: Pole| -> Result<(Vec<(bool, Vec<u8>, u32)>, Vec<(Vec<u8>, u32)>), String> {
        let mut container_storage = Box::new([0u32; 3]);
        let container = container_storage.as_mut_ptr() as u32;
        std_trees::construct_tree32(container, 0);
        let mut results = Vec::new();

        for &(key, value) in &entries {
            let key_str = crate::vanilla_string::VanillaString::new(key);
            let [b, e, c] = key_str.words();
            let pair = [b, e, c, value];
            let mut out = [0u32; 2];
            let ret = match pole {
                Pole::Vanilla => with_ports_off(&["std_trees", "std_containers"], || unsafe {
                    MAP_STRING_WORD_INSERT.vanilla()(container as *const u32, out.as_mut_ptr() as *const u32, pair.as_ptr() as *const u8) as u32
                }),
                Pole::Port => std_trees::string_word_map_insert(container, out.as_mut_ptr() as u32, pair.as_ptr() as u32),
                Pole::Hooked => unsafe {
                    MAP_STRING_WORD_INSERT.hooked()(container as *const u32, out.as_mut_ptr() as *const u32, pair.as_ptr() as *const u8) as u32
                },
            };
            if ret != out.as_mut_ptr() as u32 {
                return Err(format!("{pole:?} key={key:?}: ret {ret:#x} != out {:#x}", out.as_mut_ptr() as u32));
            }
            let node = out[0];
            let inserted = (out[1] & 0xff) != 0;
            let stored_key = crate::vanilla_string::object_bytes(node + 0x10);
            let stored_val: u32 = get_from_memory(node + 0x1c);
            results.push((inserted, stored_key, stored_val));
        }

        crate::vanilla_rbtree::rb_validate(container)?;
        let head: u32 = get_from_memory(container);
        let final_entries: Vec<(Vec<u8>, u32)> = walk_nodes(head)
            .map(|node| (crate::vanilla_string::object_bytes(node + 0x10), get_from_memory::<u32>(node + 0x1c)))
            .collect();
        crate::vanilla_rbtree::rb_string_map_clear(container, &|node| crate::vanilla_string::free_buffer(node + 0x10));
        rb_tree_destroy(container, crate::vanilla_rbtree::STRING_MAP_NODE_SIZE);
        Ok((results, final_entries))
    };

    match (run_pole(Pole::Vanilla), run_pole(Pole::Port), run_pole(Pole::Hooked)) {
        (Ok(van), Ok(port), Ok(hooked)) => {
            if port != van {
                failures.push(format!("port != vanilla: {port:?} vs {van:?}"));
            }
            if hooked != van {
                failures.push(format!("hooked != vanilla: {hooked:?} vs {van:?}"));
            }
        }
        (a, b, c) => {
            for (name, res) in [("vanilla", a), ("port", b), ("hooked", c)] {
                if let Err(err) = res {
                    failures.push(format!("{name}: {err}"));
                }
            }
        }
    }

    finish_test("STD_TREES_MAP_STRING_WORD_INSERT_LIVE", failures, failure_log)
}

/// `STD_TREES_STRING_WORD_MAP_INSERT_HINT_LIVE`: compares `AI_cls_0x404fd6::tree_insert_hint_0x4527c8` (`0x004527c8`)
/// across `.vanilla()` (with `std_trees` and `std_containers` detours off), the Rust port and `.hooked()`, exercising
/// empty-tree, begin, end, exact-middle, wrong-hint, duplicate, empty-key and >128-byte-key insertions.
pub(crate) fn run_std_trees_string_word_map_insert_hint_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let long_key = "h".repeat(150);
    #[derive(Clone, Copy)]
    enum HintKind {
        End,
        Begin,
        LowerBound,
        FirstNode,
    }
    let steps: Vec<(&str, u32, HintKind)> = vec![
        ("mango", 10, HintKind::End),
        ("apple", 20, HintKind::Begin),
        ("zebra", 30, HintKind::End),
        ("cherry", 40, HintKind::LowerBound),
        ("banana", 50, HintKind::End),
        ("mango", 999, HintKind::LowerBound),
        ("mango", 888, HintKind::End),
        ("date", 60, HintKind::FirstNode),
        ("", 70, HintKind::Begin),
        ("", 777, HintKind::Begin),
        (long_key.as_str(), 80, HintKind::LowerBound),
        (long_key.as_str(), 666, HintKind::End),
        ("fig", 90, HintKind::LowerBound),
    ];

    let run_pole = |pole: Pole| -> Result<(Vec<(Vec<u8>, u32)>, Vec<(Vec<u8>, u32)>), String> {
        let mut container_storage = Box::new([0u32; 3]);
        let container = container_storage.as_mut_ptr() as u32;
        std_trees::construct_tree32(container, 0);
        let mut results = Vec::new();

        for &(key, value, hint_kind) in &steps {
            let key_str = crate::vanilla_string::VanillaString::new(key);
            let [b, e, c] = key_str.words();
            let pair = [b, e, c, value];
            let head: u32 = get_from_memory(container);
            let hint = match hint_kind {
                HintKind::End => head,
                HintKind::Begin => get_from_memory(head + 8),
                HintKind::LowerBound => crate::vanilla_rbtree::rb_string_map_lower_bound(container, key.as_bytes()),
                HintKind::FirstNode => walk_nodes(head).next().unwrap_or(head),
            };
            let mut out = 0u32;
            let node = match pole {
                Pole::Vanilla => {
                    let ret = with_ports_off(&["std_trees", "std_containers"], || unsafe {
                        std_trees::TREE_INSERT_HINT_0X4527C8.vanilla()(
                            container as *const u32,
                            &raw mut out,
                            hint as *const i8,
                            pair.as_ptr().cast(),
                        ) as u32
                    });
                    if ret != &raw mut out as u32 {
                        return Err(format!("{pole:?} key={key:?}: ret {ret:#x} != out {:#x}", &raw mut out as u32));
                    }
                    out
                }
                Pole::Port => std_trees::string_word_map_insert_hint(container, pair.as_ptr() as u32),
                Pole::Hooked => {
                    let ret = unsafe {
                        std_trees::TREE_INSERT_HINT_0X4527C8.hooked()(
                            container as *const u32,
                            &raw mut out,
                            hint as *const i8,
                            pair.as_ptr().cast(),
                        ) as u32
                    };
                    if ret != &raw mut out as u32 {
                        return Err(format!("{pole:?} key={key:?}: ret {ret:#x} != out {:#x}", &raw mut out as u32));
                    }
                    out
                }
            };
            let stored_key = crate::vanilla_string::object_bytes(node + 0x10);
            let stored_val: u32 = get_from_memory(node + 0x1c);
            results.push((stored_key, stored_val));
        }

        crate::vanilla_rbtree::rb_validate(container)?;
        let head: u32 = get_from_memory(container);
        let final_entries: Vec<(Vec<u8>, u32)> = walk_nodes(head)
            .map(|node| (crate::vanilla_string::object_bytes(node + 0x10), get_from_memory::<u32>(node + 0x1c)))
            .collect();
        crate::vanilla_rbtree::rb_string_map_clear(container, &|node| crate::vanilla_string::free_buffer(node + 0x10));
        rb_tree_destroy(container, crate::vanilla_rbtree::STRING_MAP_NODE_SIZE);
        Ok((results, final_entries))
    };

    match (run_pole(Pole::Vanilla), run_pole(Pole::Port), run_pole(Pole::Hooked)) {
        (Ok(van), Ok(port), Ok(hooked)) => {
            if port != van {
                failures.push(format!("port != vanilla: {port:?} vs {van:?}"));
            }
            if hooked != van {
                failures.push(format!("hooked != vanilla: {hooked:?} vs {van:?}"));
            }
        }
        (a, b, c) => {
            for (name, res) in [("vanilla", a), ("port", b), ("hooked", c)] {
                if let Err(err) = res {
                    failures.push(format!("{name}: {err}"));
                }
            }
        }
    }

    finish_test("STD_TREES_STRING_WORD_MAP_INSERT_HINT_LIVE", failures, failure_log)
}

/// Preorder dump of an RB-tree's exact shape and node colours (independent of heap addresses),
/// paired with the header's colour, size, and leftmost/rightmost keys.
fn dump_tree_shape<K>(container: u32, key_of: &impl Fn(u32) -> K) -> (u8, u32, Option<K>, Option<K>, Vec<Option<(u8, K)>>) {
    fn preorder<K>(node: u32, key_of: &impl Fn(u32) -> K, out: &mut Vec<Option<(u8, K)>>) {
        if node == 0 {
            out.push(None);
            return;
        }
        let color: u8 = get_from_memory(node);
        out.push(Some((color, key_of(node))));
        preorder(get_from_memory(node + 8), key_of, out);
        preorder(get_from_memory(node + 0xc), key_of, out);
    }
    let head: u32 = get_from_memory(container);
    let size: u32 = get_from_memory(container + 4);
    let head_color: u8 = get_from_memory(head);
    let root: u32 = get_from_memory(head + 4);
    let left: u32 = get_from_memory(head + 8);
    let right: u32 = get_from_memory(head + 0xc);
    let leftmost = (left != head).then(|| key_of(left));
    let rightmost = (right != head).then(|| key_of(right));
    let mut nodes = Vec::new();
    preorder(root, key_of, &mut nodes);
    (head_color, size, leftmost, rightmost, nodes)
}

/// `STD_TREES_STRING_SET_INSERT_LIVE`: compares `msvc_std::set<string>::insert_0x607ab7` (`0x00607ab7`) across
/// `.vanilla()` (with `std_trees` and `std_containers` detours off), the Rust port and `.hooked()`, exercising
/// empty-tree, ascending, descending, duplicate, empty-string and >128-byte-string insertions.
pub(crate) fn run_std_trees_string_set_insert_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let long_key = "s".repeat(150);
    let keys: Vec<&str> = vec![
        "mango",
        "apple",
        "zebra",
        "cherry",
        "mango",
        "banana",
        "",
        "",
        long_key.as_str(),
        long_key.as_str(),
        "date",
        "apple",
        "fig",
    ];

    let run_pole = |pole: Pole| -> Result<_, String> {
        let mut container_storage = Box::new([0u32; 3]);
        let container = container_storage.as_mut_ptr() as u32;
        let head = allocate(crate::vanilla_rbtree::STRING_SET_NODE_SIZE);
        save_to_memory(head, 0u8);
        save_to_memory(head + 4, 0u32);
        save_to_memory(head + 8, head);
        save_to_memory(head + 0xc, head);
        save_to_memory(container, head);
        save_to_memory(container + 4, 0u32);
        save_to_memory(container + 8, 0u32);

        let mut results = Vec::new();
        for &key in &keys {
            let key_str = crate::vanilla_string::VanillaString::new(key);
            let words = key_str.words();
            let mut out = [0u32; 2];
            let ret = match pole {
                Pole::Vanilla => with_ports_off(&["std_trees", "std_containers"], || unsafe {
                    std_trees::INSERT_0X607AB7.vanilla()(container as *const u32, out.as_mut_ptr(), words.as_ptr().cast()) as u32
                }),
                Pole::Port => std_trees::string_set_insert(container, out.as_mut_ptr() as u32, words.as_ptr() as u32),
                Pole::Hooked => unsafe {
                    std_trees::INSERT_0X607AB7.hooked()(container as *const u32, out.as_mut_ptr(), words.as_ptr().cast()) as u32
                },
            };
            if ret != out.as_mut_ptr() as u32 {
                return Err(format!("{pole:?} key={key:?}: ret {ret:#x} != out {:#x}", out.as_mut_ptr() as u32));
            }
            let node = out[0];
            let inserted = (out[1] & 0xff) != 0;
            let stored = crate::vanilla_string::object_bytes(node + 0x10);
            results.push((stored, inserted));
        }

        crate::vanilla_rbtree::rb_validate(container)?;
        let shape = dump_tree_shape(container, &|node| crate::vanilla_string::object_bytes(node + 0x10));
        crate::vanilla_rbtree::rb_string_set_clear(container);
        rb_tree_destroy(container, crate::vanilla_rbtree::STRING_SET_NODE_SIZE);
        Ok((results, shape))
    };

    match (run_pole(Pole::Vanilla), run_pole(Pole::Port), run_pole(Pole::Hooked)) {
        (Ok(van), Ok(port), Ok(hooked)) => {
            if port != van {
                failures.push(format!("port != vanilla: {port:?} vs {van:?}"));
            }
            if hooked != van {
                failures.push(format!("hooked != vanilla: {hooked:?} vs {van:?}"));
            }
        }
        (a, b, c) => {
            for (name, res) in [("vanilla", a), ("port", b), ("hooked", c)] {
                if let Err(err) = res {
                    failures.push(format!("{name}: {err}"));
                }
            }
        }
    }

    finish_test("STD_TREES_STRING_SET_INSERT_LIVE", failures, failure_log)
}

/// `STD_TREES_PTR_SET_INSERT_LIVE`: compares `msvc_std::set<ptr>::insert_0x5b355e` (`0x005b355e`) across `.vanilla()`
/// (with `std_trees` detours off), the Rust port and `.hooked()`, checking return value, `inserted` flag, stored key,
/// tree validity and final sorted keys across ascending, descending and pseudo-random sequences with duplicates.
pub(crate) fn run_std_trees_ptr_set_insert_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let mut state = 0x9e37_79b9u32;
    let mut keys: Vec<u32> = (1..=16).map(|i| 0x1000 + i * 0x10).collect();
    keys.extend((1..=16).rev().map(|i| 0x2000 + i * 0x10));
    for _ in 0..80 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        keys.push(0x1000 + ((state >> 16) % 32) * 0x10);
    }

    let run_pole = |pole: Pole| -> Result<_, String> {
        let mut container_storage = Box::new([0u32; 3]);
        let container = container_storage.as_mut_ptr() as u32;
        let head = allocate(TREE20_NODE_SIZE);
        save_to_memory(head, 0u8);
        save_to_memory(head + 4, 0u32);
        save_to_memory(head + 8, head);
        save_to_memory(head + 0xc, head);
        save_to_memory(container, head);
        save_to_memory(container + 4, 0u32);
        save_to_memory(container + 8, 0u32);

        let mut results = Vec::new();
        for &key in &keys {
            let mut out = [0u32; 2];
            let ret = match pole {
                Pole::Vanilla => with_ports_off(&["std_trees"], || unsafe {
                    openzt_detour::generated::msvc_std_setptr::INSERT_0X5B355E.vanilla()(
                        container as *const u32,
                        out.as_mut_ptr() as *const i8,
                        &key,
                    ) as u32
                }),
                Pole::Port => std_trees::ptr_set_insert(container, out.as_mut_ptr() as u32, key),
                Pole::Hooked => unsafe {
                    openzt_detour::generated::msvc_std_setptr::INSERT_0X5B355E.hooked()(
                        container as *const u32,
                        out.as_mut_ptr() as *const i8,
                        &key,
                    ) as u32
                },
            };
            if ret != out.as_mut_ptr() as u32 {
                return Err(format!("{pole:?} key={key:#x}: ret {ret:#x} != out {:#x}", out.as_mut_ptr() as u32));
            }
            let node = out[0];
            let inserted = (out[1] & 0xff) != 0;
            let stored: u32 = get_from_memory(node + 0x10);
            results.push((stored, inserted));
        }

        crate::vanilla_rbtree::rb_validate(container)?;
        let shape = dump_tree_shape(container, &|node| get_from_memory::<u32>(node + 0x10));
        rb_tree_destroy(container, TREE20_NODE_SIZE);
        Ok((results, shape))
    };

    match (run_pole(Pole::Vanilla), run_pole(Pole::Port), run_pole(Pole::Hooked)) {
        (Ok(van), Ok(port), Ok(hooked)) => {
            if port != van {
                failures.push(format!("port != vanilla: {port:?} vs {van:?}"));
            }
            if hooked != van {
                failures.push(format!("hooked != vanilla: {hooked:?} vs {van:?}"));
            }
        }
        (a, b, c) => {
            for (name, res) in [("vanilla", a), ("port", b), ("hooked", c)] {
                if let Err(err) = res {
                    failures.push(format!("{name}: {err}"));
                }
            }
        }
    }

    finish_test("STD_TREES_PTR_SET_INSERT_LIVE", failures, failure_log)
}

/// `STD_TREES_ITERATOR_HELPERS_LIVE`: compares `msvc_std_tree::ITERATOR_ASSIGN` (`0x00401000`),
/// `msvc_std_tree::ITERATOR_DEREF` (`0x004017d8`) and `msvc_std_listuint::BEGIN` (`0x00404a67`) across `.vanilla()`,
/// the Rust port and `.hooked()`, verifying both `*out` and that `EAX == out`.
pub(crate) fn run_std_trees_iterator_helpers_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let head = [0x1111_2222u32, 0x3333_4444, 0x5555_6666, 0x7777_8888];
    let container = [head.as_ptr() as u32, 3u32, 0u32];

    for (label, which) in [("iterator_assign", 0u8), ("iterator_deref", 1u8), ("tree_begin", 2u8)] {
        let mut results = Vec::new();
        for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
            let mut out = 0xdead_beefu32;
            let ret = match (which, pole) {
                (0, Pole::Vanilla) => unsafe { std_trees::ITERATOR_ASSIGN.vanilla()(container.as_ptr(), &raw mut out) as u32 },
                (0, Pole::Port) => std_trees::tree_iterator_assign(container.as_ptr() as u32, &raw mut out as u32),
                (0, Pole::Hooked) => unsafe { std_trees::ITERATOR_ASSIGN.hooked()(container.as_ptr(), &raw mut out) as u32 },
                (1, Pole::Vanilla) => unsafe { std_trees::ITERATOR_DEREF.vanilla()(container.as_ptr(), &raw mut out) as u32 },
                (1, Pole::Port) => std_trees::tree_iterator_deref(container.as_ptr() as u32, &raw mut out as u32),
                (1, Pole::Hooked) => unsafe { std_trees::ITERATOR_DEREF.hooked()(container.as_ptr(), &raw mut out) as u32 },
                (2, Pole::Vanilla) => unsafe { std_trees::TREE_BEGIN.vanilla()(container.as_ptr() as *const c_void, &raw mut out) as u32 },
                (2, Pole::Port) => std_trees::tree_begin(container.as_ptr() as u32, &raw mut out as u32),
                (2, Pole::Hooked) => unsafe { std_trees::TREE_BEGIN.hooked()(container.as_ptr() as *const c_void, &raw mut out) as u32 },
                _ => unreachable!(),
            };
            results.push((ret == &raw mut out as u32, out));
        }
        if results[0] != results[1] || results[0] != results[2] || !results[0].0 {
            failures.push(format!("{label}: mismatch {results:x?}"));
        }
    }

    finish_test("STD_TREES_ITERATOR_HELPERS_LIVE", failures, failure_log)
}

/// `STD_TREES_TREE32_BASE_CTOR_LIVE`: compares `msvc_std_tree32::TREE32_CTOR` (`0x00409a84`) across `.vanilla()`,
/// `std_trees::construct_tree32_base`, and `.hooked()`, verifying `EAX == this`, `*this != 0`, and clean return of the
/// 32-byte node to `vanilla_pool`.
pub(crate) fn run_std_trees_tree32_base_ctor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::msvc_std_tree32::TREE32_CTOR as TREE32_BASE_CTOR;

    let mut failures = Vec::new();
    let mut results = Vec::new();
    for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
        let mut slot = 0xdead_beefu32;
        let this = &raw mut slot;
        let ret = match pole {
            Pole::Vanilla => unsafe { TREE32_BASE_CTOR.vanilla()(this, 0) as u32 },
            Pole::Port => std_trees::construct_tree32_base(this as u32),
            Pole::Hooked => unsafe { TREE32_BASE_CTOR.hooked()(this, 0) as u32 },
        };
        let head = slot;
        if head != 0 {
            crate::vanilla_pool::free(head, TREE32_NODE_SIZE);
        }
        results.push((ret == this as u32, head != 0));
    }
    if results[0] != (true, true) || results[1] != results[0] || results[2] != results[0] {
        failures.push(format!("tree32_base_ctor mismatch: {results:?}"));
    }

    finish_test("STD_TREES_TREE32_BASE_CTOR_LIVE", failures, failure_log)
}

/// `STD_TREES_BFMAP_TREE_CTOR_LIVE`: compares `bftile_bfmap_tree::BFMAP_TREE` (`0x0046493e`) across `.vanilla()`,
/// `std_trees::construct_tree48`, and `.hooked()`, checking return value, container words, comparator byte, head node
/// shape, and 48-byte freelist state.
pub(crate) fn run_std_trees_bfmap_tree_ctor_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bftile_bfmap_tree::BFMAP_TREE;

    let mut failures = Vec::new();
    prime(std_trees::TREE48_NODE_SIZE);
    for comparator in [0u8, 1, 0x5a, 0xff] {
        compare_poles(&mut failures, &format!("bfmap_tree comparator={comparator:#x}"), std_trees::TREE48_NODE_SIZE, |pole| {
            let mut slot = Box::new([0xdead_beefu32; 3]);
            let container = slot.as_mut_ptr() as u32;
            let ret = match pole {
                Pole::Vanilla => unsafe { BFMAP_TREE.vanilla()(slot.as_ptr(), &comparator as *const u8, 0) as u32 },
                Pole::Port => {
                    std_trees::construct_tree48(container, comparator);
                    container
                }
                Pole::Hooked => unsafe { BFMAP_TREE.hooked()(slot.as_ptr(), &comparator as *const u8, 0) as u32 },
            };
            let head: u32 = get_from_memory(container);
            let size: u32 = get_from_memory(container + 4);
            let comp: u8 = get_from_memory(container + 8);
            let color: u8 = get_from_memory(head);
            let parent: u32 = get_from_memory(head + 4);
            let left_self = u32::from(get_from_memory::<u32>(head + 8) == head);
            let right_self = u32::from(get_from_memory::<u32>(head + 0xc) == head);
            let summary = vec![
                u32::from(ret == container),
                u32::from(head != 0),
                size,
                u32::from(comp),
                u32::from(color),
                parent,
                left_self,
                right_self,
            ];
            rb_tree_destroy(container, std_trees::TREE48_NODE_SIZE);
            vec![summary, Allocator::dump(std_trees::TREE48_NODE_SIZE)]
        });
    }

    finish_test("STD_TREES_BFMAP_TREE_CTOR_LIVE", failures, failure_log)
}

/// `STD_TREES_STAGE26_LIVE`: compares `tree24::tree24_ctor` (`0x00404fd6`), `map<int,int>::Tree_CTOR` (`0x004beef1`),
/// `tree24::clear_0x4024c3` (`0x004024c3`), and `map<basic_string,BFScenarioInfo>::map` (`0x00525e40`, `MAPIF_ASSIGN`)
/// across `.vanilla()`, the Rust port, and `.hooked()`.
pub(crate) fn run_std_trees_stage26_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        msvc_std_mapbasic_string_bfscenarioinfo::MAP as TREE80_CTOR,
        msvc_std_mapint_int::TREE_CTOR as TREE24_DEFAULT_CTOR,
        msvc_std_tree24::{CLEAR_0X4024C3 as TREE24_CLEAR, TREE24_CTOR as TREE24_BASE_CTOR},
    };
    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::vanilla_rbtree::{rb_int_map_find_or_insert, rb_tree_clear, MAP_NODE_SIZE};

    let mut failures = Vec::new();
    prime(MAP_NODE_SIZE);
    prime(std_trees::TREE80_NODE_SIZE);

    // 1. tree24_ctor (0x00404fd6): allocates only the 24-byte sentinel node into *this.
    compare_poles(&mut failures, "tree24_base_ctor", MAP_NODE_SIZE, |pole| {
        let mut slot = Box::new([0xdead_beefu32; 3]);
        let container = slot.as_mut_ptr() as u32;
        let ret = match pole {
            Pole::Vanilla => unsafe { TREE24_BASE_CTOR.vanilla()(slot.as_ptr(), 0) as u32 },
            Pole::Port => std_trees::construct_tree24_base(container),
            Pole::Hooked => unsafe { TREE24_BASE_CTOR.hooked()(slot.as_ptr(), 0) as u32 },
        };
        let head: u32 = get_from_memory(container);
        let untouched = [get_from_memory::<u32>(container + 4), get_from_memory::<u32>(container + 8)];
        if head != 0 {
            crate::vanilla_pool::free(head, MAP_NODE_SIZE);
        }
        vec![vec![u32::from(ret == container), u32::from(head != 0), untouched[0], untouched[1]], Allocator::dump(MAP_NODE_SIZE)]
    });

    // 2. map<int,int>::Tree_CTOR (0x004beef1): full empty 24-byte-node tree with default comparator.
    compare_poles(&mut failures, "tree24_default_ctor", MAP_NODE_SIZE, |pole| {
        let mut slot = Box::new([0xdead_beefu32; 3]);
        let container = slot.as_mut_ptr() as u32;
        let ret = match pole {
            Pole::Vanilla => unsafe { TREE24_DEFAULT_CTOR.vanilla()(slot.as_ptr() as *const i32) as u32 },
            Pole::Port => {
                std_trees::construct_tree24_default(container);
                container
            }
            Pole::Hooked => unsafe { TREE24_DEFAULT_CTOR.hooked()(slot.as_ptr() as *const i32) as u32 },
        };
        let head: u32 = get_from_memory(container);
        let size: u32 = get_from_memory(container + 4);
        let comp: u8 = get_from_memory(container + 8);
        let color: u8 = get_from_memory(head);
        let parent: u32 = get_from_memory(head + 4);
        let left_self = u32::from(get_from_memory::<u32>(head + 8) == head);
        let right_self = u32::from(get_from_memory::<u32>(head + 0xc) == head);
        let summary = vec![
            u32::from(ret == container),
            u32::from(head != 0),
            size,
            u32::from(comp == (container >> 24) as u8),
            u32::from(color),
            parent,
            left_self,
            right_self,
        ];
        rb_tree_destroy(container, MAP_NODE_SIZE);
        vec![summary, Allocator::dump(MAP_NODE_SIZE)]
    });

    // 3. tree24::clear_0x4024c3 (0x004024c3): empty, single, and multi-node 24-byte-node trees.
    for count in [0i32, 1, 5, 15] {
        compare_poles(&mut failures, &format!("tree24_clear count={count}"), MAP_NODE_SIZE, |pole| {
            let mut slot = Box::new([0u32; 3]);
            let container = slot.as_mut_ptr() as u32;
            std_trees::construct_tree24(container, 0);
            for k in 0..count {
                let node = rb_int_map_find_or_insert(container, k * 7 - 20);
                save_to_memory(node + 0x14, (k as u32) + 100);
            }
            match pole {
                Pole::Vanilla => with_ports_off(&["std_trees"], || unsafe {
                    TREE24_CLEAR.vanilla()(slot.as_ptr());
                }),
                Pole::Port => rb_tree_clear(container, MAP_NODE_SIZE),
                Pole::Hooked => unsafe { TREE24_CLEAR.hooked()(slot.as_ptr()) },
            }
            let head: u32 = get_from_memory(container);
            let size: u32 = get_from_memory(container + 4);
            let parent: u32 = get_from_memory(head + 4);
            let left_self = u32::from(get_from_memory::<u32>(head + 8) == head);
            let right_self = u32::from(get_from_memory::<u32>(head + 0xc) == head);
            rb_tree_destroy(container, MAP_NODE_SIZE);
            vec![vec![size, parent, left_self, right_self], Allocator::dump(MAP_NODE_SIZE)]
        });
    }

    // 4. map<basic_string,BFScenarioInfo>::map (0x00525e40): 80-byte-node tree constructor.
    for comparator in [0u8, 1, 0x5a, 0xff] {
        compare_poles(&mut failures, &format!("tree80_ctor comp={comparator:#x}"), std_trees::TREE80_NODE_SIZE, |pole| {
            let mut slot = Box::new([0xdead_beefu32; 3]);
            let container = slot.as_mut_ptr() as u32;
            let ret = match pole {
                Pole::Vanilla => unsafe { TREE80_CTOR.vanilla()(slot.as_ptr() as *const u32, &comparator as *const u8, 0) as u32 },
                Pole::Port => {
                    std_trees::construct_tree80(container, comparator);
                    container
                }
                Pole::Hooked => unsafe { TREE80_CTOR.hooked()(slot.as_ptr() as *const u32, &comparator as *const u8, 0) as u32 },
            };
            let head: u32 = get_from_memory(container);
            let size: u32 = get_from_memory(container + 4);
            let comp: u8 = get_from_memory(container + 8);
            let color: u8 = get_from_memory(head);
            let parent: u32 = get_from_memory(head + 4);
            let left_self = u32::from(get_from_memory::<u32>(head + 8) == head);
            let right_self = u32::from(get_from_memory::<u32>(head + 0xc) == head);
            let summary = vec![
                u32::from(ret == container),
                u32::from(head != 0),
                size,
                u32::from(comp),
                u32::from(color),
                parent,
                left_self,
                right_self,
            ];
            rb_tree_destroy(container, std_trees::TREE80_NODE_SIZE);
            vec![summary, Allocator::dump(std_trees::TREE80_NODE_SIZE)]
        });
    }

    finish_test("STD_TREES_STAGE26_LIVE", failures, failure_log)
}
