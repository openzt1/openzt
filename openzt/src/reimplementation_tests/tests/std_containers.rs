//! Compares the `std::string` buffer release and the `std::list<T>` operations in `openzt/src/std_containers.rs`
//! against vanilla. Each scenario runs three poles from the same restored allocator state: vanilla's own body through
//! `.vanilla()`, the Rust function called directly, and the address through `.hooked()` (the detour glue). A pole's
//! log holds a dump after every step (every node's address, links and value words, plus the head and top of the
//! freelist and the allocator's arena words), so a difference in which block was taken or returned shows up as a
//! difference in the logs.
//!
//! - `STD_CONTAINERS_DETOURS_ENABLED`: every detour is installed.
//! - `STD_CONTAINERS_FIXTURE`: random scripts of constructor, insert, insert-range, erase and destructor over
//!   `list<uint>` objects; path-step inserts; the 24-byte and upgrade list constructors; buffer releases of every size
//!   class, the null and large cases; and the same constructors and inserts with an empty freelist (the refill path).
//! - `STD_CONTAINERS_LIVE`: copies the live staff assignment lists and tile unit lists through insert-range and the
//!   live unit path lists through the path-step insert, and erases the copies.

use std::ffi::c_void;
use std::io::Write;

use openzt_detour::generated::{
    msvc_std_list_ivec3::INSERT_IVEC3,
    msvc_std_list_ztbuildingupgrade::LIST_ZTBUILDING_UPGRADE,
    msvc_std_list24::LIST24_CTOR,
    msvc_std_listuint::{ERASE, INSERT, INSERT_RANGE, LIST, LIST_UINT_CTOR},
    msvc_std_pairint_float::PAIR,
    msvc_std_vector_plain::RELEASE_BUFFER,
    poolalloc::{DEALLOCATE_NULLABLE, REFILL},
    standalone::OPERATOR_NEW,
};
use tracing::error;

use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::std_containers::{self, live_support, FIND_0X4031B1};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, LIST24_NODE_SIZE, PATH_STEP_NODE_SIZE, UPGRADE_NODE_SIZE, WORD_NODE_SIZE};
use crate::vanilla_pool;
use crate::vanilla_rbtree::{rb_set_insert, rb_tree_destroy, SET_NODE_SIZE};
use crate::vanilla_string;
use crate::ztmegatilemgr::entity_type_matches;
use crate::ztstaff::{staff_offsets::ASSIGNED_HABITATS, STAFF_TYPE_TAG_RVA};

const MAX_FAILURES: usize = 40;
const FREELIST_TABLE_RVA: u32 = 0x0023_8000;
pub(super) const ARENA_CURRENT_RVA: u32 = 0x0023_8088;
pub(super) const ARENA_END_RVA: u32 = 0x0023_808c;
const ARENA_TOTAL_RVA: u32 = 0x0023_8144;
const CHAIN_DEPTH: usize = 96;
const DUMP_CHAIN: usize = 6;
const UNIT_PATH_LIST: u32 = 0x154;
const UNIT_TAG_RVA: u32 = 0x0023_86b0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pole {
    Vanilla,
    Port,
    Hooked,
}

pub(super) const POLES: [Pole; 3] = [Pole::Vanilla, Pole::Port, Pole::Hooked];

pub(super) fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

pub(super) fn head_address(size: u32) -> u32 {
    base() + FREELIST_TABLE_RVA + ((size - 1) >> 3) * 4
}

/// The head of the freelist for `size`, its first [`CHAIN_DEPTH`] blocks' first words and the allocator's arena words,
/// enough to put the allocator back exactly as it was before a pole ran.
pub(super) struct Allocator {
    head_address: u32,
    head: u32,
    chain: Vec<(u32, u32)>,
    arena: [u32; 3],
}

impl Allocator {
    pub(super) fn capture(size: u32) -> Self {
        let head_address = head_address(size);
        let head: u32 = get_from_memory(head_address);
        let mut chain = Vec::new();
        let mut node = head;
        while node != 0 && chain.len() < CHAIN_DEPTH {
            let next: u32 = get_from_memory(node);
            chain.push((node, next));
            node = next;
        }
        Allocator {
            head_address,
            head,
            chain,
            arena: [get_from_memory(base() + ARENA_CURRENT_RVA), get_from_memory(base() + ARENA_END_RVA), get_from_memory(base() + ARENA_TOTAL_RVA)],
        }
    }

    pub(super) fn restore(&self) {
        for &(node, next) in &self.chain {
            save_to_memory(node, next);
        }
        save_to_memory(self.head_address, self.head);
        save_to_memory(base() + ARENA_CURRENT_RVA, self.arena[0]);
        save_to_memory(base() + ARENA_END_RVA, self.arena[1]);
        save_to_memory(base() + ARENA_TOTAL_RVA, self.arena[2]);
    }

    /// The allocator words a dump records: arena words, freelist head and the first blocks of the chain.
    pub(super) fn dump(size: u32) -> Vec<u32> {
        let mut out = vec![get_from_memory(base() + ARENA_CURRENT_RVA), get_from_memory(base() + ARENA_END_RVA), get_from_memory(base() + ARENA_TOTAL_RVA)];
        let mut node: u32 = get_from_memory(head_address(size));
        out.push(node);
        for _ in 0..DUMP_CHAIN {
            if node == 0 {
                break;
            }
            node = get_from_memory(node);
            out.push(node);
        }
        out
    }
}

/// Makes sure the freelist for `size` holds more than [`CHAIN_DEPTH`] blocks, so a script never reaches the refill path.
pub(super) fn prime(size: u32) {
    loop {
        let mut length = 0;
        let mut node: u32 = get_from_memory(head_address(size));
        while node != 0 && length < CHAIN_DEPTH + 16 {
            length += 1;
            node = get_from_memory(node);
        }
        if length >= CHAIN_DEPTH + 16 {
            return;
        }
        // `refill` replaces the list head, so it runs on an emptied list and the old blocks are chained on afterwards.
        let head = head_address(size);
        let old: u32 = get_from_memory(head);
        save_to_memory(head, 0u32);
        let block = unsafe { REFILL.original()(size as i32) } as u32;
        let mut last: u32 = get_from_memory(head);
        if last == 0 {
            save_to_memory(head, old);
        } else {
            while get_from_memory::<u32>(last) != 0 {
                last = get_from_memory(last);
            }
            save_to_memory(last, old);
        }
        vanilla_pool::free(block, size);
    }
}

pub(super) struct Rng(pub(super) u32);

impl Rng {
    pub(super) fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() as usize) % bound.max(1)
    }

    fn value(&mut self) -> u32 {
        match self.next() % 8 {
            0 => 0,
            1 => u32::MAX,
            _ => self.next(),
        }
    }
}

/// The nodes of the list at `slot` after its sentinel, in order, bounded so a corrupt list cannot hang the test.
fn nodes_of(slot: u32) -> (u32, Vec<u32>) {
    let sentinel: u32 = get_from_memory(slot);
    let mut nodes = Vec::new();
    let mut node: u32 = get_from_memory(sentinel);
    while node != sentinel && node != 0 && nodes.len() < 200 {
        nodes.push(node);
        node = get_from_memory(node);
    }
    (sentinel, nodes)
}

/// Every node's address, links and `value_words` value words, the sentinel first, plus the allocator's words.
fn dump_list(slot: u32, value_words: u32, size: u32) -> Vec<u32> {
    let sentinel: u32 = get_from_memory(slot);
    let mut out = vec![sentinel];
    if sentinel != 0 {
        out.push(get_from_memory(sentinel));
        out.push(get_from_memory(sentinel + 4));
        let (_, nodes) = nodes_of(slot);
        for node in nodes {
            out.push(node);
            out.push(get_from_memory(node));
            out.push(get_from_memory(node + 4));
            for word in 0..value_words {
                out.push(get_from_memory(node + 8 + word * 4));
            }
        }
    }
    out.push(0xffff_ffff);
    out.extend(Allocator::dump(size));
    out
}

fn list_ctor(pole: Pole, slot: u32) {
    match pole {
        Pole::Vanilla => unsafe { LIST_UINT_CTOR.vanilla()(slot as *const c_void, 0) },
        Pole::Port => {
            vanilla_list::construct(slot, WORD_NODE_SIZE);
            slot as *const u32
        }
        Pole::Hooked => unsafe { LIST_UINT_CTOR.hooked()(slot as *const c_void, 0) },
    };
}

fn list_dtor(pole: Pole, slot: u32) {
    match pole {
        Pole::Vanilla => unsafe { LIST.vanilla()(slot as *const c_void) },
        Pole::Port => vanilla_list::destroy(slot, WORD_NODE_SIZE),
        Pole::Hooked => unsafe { LIST.hooked()(slot as *const c_void) },
    }
}

fn word_insert(pole: Pole, position: u32, value: u32) -> u32 {
    let mut result = 0u32;
    let result_address = &mut result as *mut u32 as u32;
    let returned = match pole {
        Pole::Vanilla => unsafe { INSERT.vanilla()(result_address as *const i32, position as i32, &value as *const u32 as *const i32) as u32 },
        Pole::Port => std_containers::word_insert(result_address, position, &value as *const u32 as u32),
        Pole::Hooked => unsafe { INSERT.hooked()(result_address as *const i32, position as i32, &value as *const u32 as *const i32) as u32 },
    };
    if returned != result_address {
        return 0xdead_0000;
    }
    result
}

fn word_erase(pole: Pole, slot: u32, first: u32, last: u32) -> u32 {
    let mut result = 0u32;
    let result_address = &mut result as *mut u32 as u32;
    match pole {
        Pole::Vanilla => unsafe { ERASE.vanilla()(slot as *const c_void, result_address as *const i32, first as *const i32, last as *const i32) },
        Pole::Port => save_to_memory(result_address, vanilla_list::erase_range(WORD_NODE_SIZE, first, last)),
        Pole::Hooked => unsafe { ERASE.hooked()(slot as *const c_void, result_address as *const i32, first as *const i32, last as *const i32) },
    }
    result
}

fn word_insert_range(pole: Pole, slot: u32, position: u32, first: u32, last: u32) {
    match pole {
        Pole::Vanilla => unsafe { INSERT_RANGE.vanilla()(slot as *const c_void, position as *const i32, first as *const i32, last as *const i32) },
        Pole::Port => std_containers::word_insert_range(position, first, last),
        Pole::Hooked => unsafe { INSERT_RANGE.hooked()(slot as *const c_void, position as *const i32, first as *const i32, last as *const i32) },
    }
}

fn path_step_insert(pole: Pole, position: u32, value: &[u32; 3]) -> u32 {
    let mut result = 0u32;
    let result_address = &mut result as *mut u32 as u32;
    let returned = match pole {
        Pole::Vanilla => unsafe { INSERT_IVEC3.vanilla()(result_address as *const i32, position as i32, value.as_ptr() as *const i32) as u32 },
        Pole::Port => std_containers::path_step_insert(result_address, position, value.as_ptr() as u32),
        Pole::Hooked => unsafe { INSERT_IVEC3.hooked()(result_address as *const i32, position as i32, value.as_ptr() as *const i32) as u32 },
    };
    if returned != result_address {
        return 0xdead_0000;
    }
    result
}

fn list24_ctor(pole: Pole, slot: u32) {
    match pole {
        Pole::Vanilla => unsafe { LIST24_CTOR.vanilla()(slot as *const u32, 0) },
        Pole::Port => {
            vanilla_list::construct(slot, LIST24_NODE_SIZE);
            slot as *const u32
        }
        Pole::Hooked => unsafe { LIST24_CTOR.hooked()(slot as *const u32, 0) },
    };
}

fn upgrade_list_ctor(pole: Pole, slot: u32) {
    match pole {
        Pole::Vanilla => unsafe { LIST_ZTBUILDING_UPGRADE.vanilla()(slot as *const u32, std::ptr::null()) },
        Pole::Port => {
            vanilla_list::construct(slot, UPGRADE_NODE_SIZE);
            slot as *const u32
        }
        Pole::Hooked => unsafe { LIST_ZTBUILDING_UPGRADE.hooked()(slot as *const u32, std::ptr::null()) },
    };
}

fn pool_free(pole: Pole, block: u32, size: u32) {
    match pole {
        Pole::Vanilla => unsafe { DEALLOCATE_NULLABLE.vanilla()(block as *const u32, size) },
        Pole::Port => vanilla_pool::free(block, size),
        Pole::Hooked => unsafe { DEALLOCATE_NULLABLE.hooked()(block as *const u32, size) },
    }
}

fn string_free_buffer(pole: Pole, string: u32) {
    match pole {
        Pole::Vanilla => unsafe { RELEASE_BUFFER.vanilla()(string as *const u32) },
        Pole::Port => vanilla_string::free_buffer(string),
        Pole::Hooked => unsafe { RELEASE_BUFFER.hooked()(string as *const u32) },
    }
}

/// Runs `script` once per pole from the allocator state captured now, and reports every step whose dump differs.
pub(super) fn compare_poles(failures: &mut Vec<String>, label: &str, size: u32, script: impl Fn(Pole) -> Vec<Vec<u32>>) {
    compare_poles_sizes(failures, label, &[size], script);
}

/// [`compare_poles`] for a script that takes or frees blocks of more than one size class.
pub(super) fn compare_poles_sizes(failures: &mut Vec<String>, label: &str, sizes: &[u32], script: impl Fn(Pole) -> Vec<Vec<u32>>) {
    let allocators: Vec<Allocator> = sizes.iter().map(|&size| Allocator::capture(size)).collect();
    let mut logs: Vec<Vec<Vec<u32>>> = Vec::new();
    for pole in POLES {
        allocators.iter().for_each(Allocator::restore);
        logs.push(script(pole));
    }
    allocators.iter().for_each(Allocator::restore);
    for (index, pole) in POLES.iter().enumerate().skip(1) {
        if failures.len() >= MAX_FAILURES {
            return;
        }
        if logs[0].len() != logs[index].len() {
            failures.push(format!("{label}: {pole:?} ran {} steps, vanilla {}", logs[index].len(), logs[0].len()));
            continue;
        }
        for (step, (vanilla, other)) in logs[0].iter().zip(&logs[index]).enumerate() {
            if vanilla != other {
                failures.push(format!("{label}: step {step} differs, vanilla {vanilla:x?} {pole:?} {other:x?}"));
                break;
            }
        }
    }
}

/// Positions a script can pick: every node and the sentinel.
fn pick(rng: &mut Rng, slot: u32) -> u32 {
    let (sentinel, nodes) = nodes_of(slot);
    let choice = rng.below(nodes.len() + 1);
    nodes.get(choice).copied().unwrap_or(sentinel)
}

/// An ordered pair of positions of the list at `slot`, the first at or before the second (the second may be the sentinel).
fn pick_range(rng: &mut Rng, slot: u32) -> (u32, u32) {
    let (sentinel, nodes) = nodes_of(slot);
    let mut places = nodes;
    places.push(sentinel);
    let a = rng.below(places.len());
    let b = a + rng.below(places.len() - a);
    (places[a], places[b])
}

fn word_script(seed: u32, pole: Pole) -> Vec<Vec<u32>> {
    let mut rng = Rng(seed | 1);
    let mut log = Vec::new();
    let slots = Box::new([0u32; 2]);
    let (list, source) = (slots.as_ptr() as u32, slots.as_ptr() as u32 + 4);
    list_ctor(pole, list);
    list_ctor(pole, source);
    log.push([dump_list(list, 1, WORD_NODE_SIZE), dump_list(source, 1, WORD_NODE_SIZE)].concat());
    for _ in 0..rng.below(7) {
        let value = rng.value();
        word_insert(pole, get_from_memory(source), value);
    }
    log.push([dump_list(list, 1, WORD_NODE_SIZE), dump_list(source, 1, WORD_NODE_SIZE)].concat());
    for _ in 0..rng.below(7) {
        let position = pick(&mut rng, list);
        let value = rng.value();
        let node = word_insert(pole, position, value);
        log.push(vec![node]);
    }
    log.push([dump_list(list, 1, WORD_NODE_SIZE), dump_list(source, 1, WORD_NODE_SIZE)].concat());
    for _ in 0..rng.below(3) {
        let position = pick(&mut rng, list);
        let (first, last) = pick_range(&mut rng, source);
        word_insert_range(pole, list, position, first, last);
        log.push([dump_list(list, 1, WORD_NODE_SIZE), dump_list(source, 1, WORD_NODE_SIZE)].concat());
    }
    for _ in 0..rng.below(3) {
        let (first, last) = pick_range(&mut rng, list);
        let result = word_erase(pole, list, first, last);
        log.push(vec![result]);
        log.push(dump_list(list, 1, WORD_NODE_SIZE));
    }
    list_dtor(pole, source);
    log.push(dump_list(list, 1, WORD_NODE_SIZE));
    list_dtor(pole, list);
    log.push(Allocator::dump(WORD_NODE_SIZE));
    log
}

fn path_step_script(seed: u32, pole: Pole) -> Vec<Vec<u32>> {
    let mut rng = Rng(seed | 1);
    let mut log = Vec::new();
    let slot_box = Box::new([0u32; 1]);
    let slot = slot_box.as_ptr() as u32;
    list24_ctor(pole, slot);
    log.push(dump_list(slot, 3, PATH_STEP_NODE_SIZE));
    for _ in 0..rng.below(8) {
        let position = pick(&mut rng, slot);
        let value = [rng.value(), rng.value(), rng.value()];
        let node = path_step_insert(pole, position, &value);
        log.push(vec![node]);
        log.push(dump_list(slot, 3, PATH_STEP_NODE_SIZE));
    }
    vanilla_list::destroy(slot, PATH_STEP_NODE_SIZE);
    log.push(Allocator::dump(PATH_STEP_NODE_SIZE));
    log
}

fn upgrade_script(pole: Pole) -> Vec<Vec<u32>> {
    let slot_box = Box::new([0u32; 1]);
    let slot = slot_box.as_ptr() as u32;
    upgrade_list_ctor(pole, slot);
    let mut log = vec![dump_list(slot, 0, UPGRADE_NODE_SIZE)];
    vanilla_list::destroy(slot, UPGRADE_NODE_SIZE);
    log.push(Allocator::dump(UPGRADE_NODE_SIZE));
    log
}

/// The constructors and inserts with `size`'s freelist emptied, so every pole takes vanilla's refill path.
fn refill_script(size: u32, pole: Pole) -> Vec<Vec<u32>> {
    save_to_memory(head_address(size), 0u32);
    let slot_box = Box::new([0u32; 1]);
    let slot = slot_box.as_ptr() as u32;
    let mut log = Vec::new();
    match size {
        WORD_NODE_SIZE => {
            list_ctor(pole, slot);
            for value in [1u32, 2, 3] {
                word_insert(pole, get_from_memory(slot), value);
            }
            log.push(dump_list(slot, 1, size));
        }
        PATH_STEP_NODE_SIZE => {
            list24_ctor(pole, slot);
            for value in [[1u32, 2, 3], [4, 5, 6]] {
                path_step_insert(pole, get_from_memory(slot), &value);
            }
            log.push(dump_list(slot, 3, size));
        }
        _ => {
            upgrade_list_ctor(pole, slot);
            log.push(dump_list(slot, 0, size));
        }
    }
    log
}

fn check_buffer_release(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for size in [1u32, 7, 8, 9, 12, 16, 17, 20, 24, 25, 32, 40, 64, 100, 127, 128] {
        prime(size);
        compare_poles(failures, &format!("pool_free({size})"), size, |pole| {
            let block = vanilla_pool::allocate_small(size);
            let mut log = vec![Allocator::dump(size)];
            pool_free(pole, block, size);
            log.push(Allocator::dump(size));
            log.push(vec![get_from_memory(block), block]);
            log
        });
        compare_poles(failures, &format!("string_free_buffer({size})"), size, |pole| {
            let block = vanilla_pool::allocate_small(size);
            let string = Box::new([block, block + size.min(3), block + size]);
            let address = string.as_ptr() as u32;
            string_free_buffer(pole, address);
            vec![Allocator::dump(size), vec![get_from_memory(block), block], vec![string[0], string[1], string[2]]]
        });
        cases += 2;
    }
    compare_poles(failures, "pool_free(null)", WORD_NODE_SIZE, |pole| {
        pool_free(pole, 0, WORD_NODE_SIZE);
        pool_free(pole, 0, 0x200);
        vec![Allocator::dump(WORD_NODE_SIZE)]
    });
    compare_poles(failures, "string_free_buffer(empty)", WORD_NODE_SIZE, |pole| {
        let string = Box::new([0u32; 3]);
        string_free_buffer(pole, string.as_ptr() as u32);
        vec![Allocator::dump(WORD_NODE_SIZE), string.to_vec()]
    });
    for pole in POLES {
        for size in [0x81u32, 0x100, 0x1000] {
            let block = unsafe { OPERATOR_NEW.original()(size) } as u32;
            let before = Allocator::dump(WORD_NODE_SIZE);
            pool_free(pole, block, size);
            if Allocator::dump(WORD_NODE_SIZE) != before {
                failures.push(format!("pool_free({size:#x}) with {pole:?} touched the freelists"));
            }
            let block = unsafe { OPERATOR_NEW.original()(size) } as u32;
            let string = Box::new([block, block + 1, block + size]);
            string_free_buffer(pole, string.as_ptr() as u32);
            if string[0] != block || string[2] != block + size {
                failures.push(format!("string_free_buffer({size:#x}) with {pole:?} changed the string"));
            }
            cases += 2;
        }
    }
    let before = Allocator::dump(WORD_NODE_SIZE);
    pool_free(Pole::Port, 0x1234_5000, 0);
    if Allocator::dump(WORD_NODE_SIZE) != before {
        failures.push("pool_free with a zero size changed the freelists".to_string());
    }
    cases + 1
}

/// The pair constructor with separate sources and with sources that overlap the pair being built.
fn check_pair(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    // Word 0 and 1 are the pair; 2 and 3 are outside it.
    for (first, second) in [(2usize, 3usize), (3, 2), (2, 2), (2, 0), (1, 2), (1, 0)] {
        let run = |pole: Pole| {
            let mut words = [0x1111_1111u32, 0x2222_2222, 0x3333_3333, 0x4444_4444];
            let base = words.as_mut_ptr();
            let pair = base as u32;
            let (first, second) = (unsafe { base.add(first) }, unsafe { base.add(second) });
            let returned = match pole {
                Pole::Port => std_containers::construct_pair(pair, first as u32, second as u32),
                Pole::Vanilla => unsafe { PAIR.vanilla()(pair as *const c_void, first, second) as u32 },
                Pole::Hooked => unsafe { PAIR.hooked()(pair as *const c_void, first, second) as u32 },
            };
            (words, returned == pair)
        };
        let (vanilla, port, hooked) = (run(Pole::Vanilla), run(Pole::Port), run(Pole::Hooked));
        cases += 1;
        if vanilla != port || vanilla != hooked {
            failures.push(format!("pair from words {first} and {second}: vanilla={vanilla:x?} port={port:x?} hooked={hooked:x?}"));
        }
    }
    cases
}

fn check_tree_find(failures: &mut Vec<String>) -> usize {
    let head = vanilla_pool::allocate_small(SET_NODE_SIZE);
    save_to_memory(head, [0, 0, head, head]);
    let header = Box::new([head, 0u32]);
    let container = header.as_ptr() as u32;
    let keys: Vec<u32> = (1..=40u32).map(|index| index.wrapping_mul(0x9e37_79b9) & !3).chain([0, 4, u32::MAX, 0x8000_0000, 0x7fff_fffc]).collect();
    let mut cases = 0;
    // The first round probes the empty tree; each later one probes after another insert.
    for inserted in std::iter::once(None).chain(keys.iter().step_by(2).map(Some)) {
        if let Some(&key) = inserted {
            rb_set_insert(container, key);
        }
        for key in keys.iter().flat_map(|&key| [key, key.wrapping_add(1), key.wrapping_sub(1)]) {
            let run = |pole: Pole| {
                let mut result = 0u32;
                let slot = &mut result as *mut u32;
                let returned = match pole {
                    Pole::Port => std_containers::tree_find(container, slot as u32, &key as *const u32 as u32) as *mut u32,
                    Pole::Vanilla => unsafe { FIND_0X4031B1.vanilla()(container as *const u32, slot.cast(), &key).cast_mut().cast() },
                    Pole::Hooked => unsafe { FIND_0X4031B1.hooked()(container as *const u32, slot.cast(), &key).cast_mut().cast() },
                };
                (result, returned == slot)
            };
            let (vanilla, port, hooked) = (run(Pole::Vanilla), run(Pole::Port), run(Pole::Hooked));
            cases += 1;
            if (vanilla != port || vanilla != hooked) && failures.len() < 40 {
                failures.push(format!("find({key:#x}) after {inserted:?}: vanilla={vanilla:?} port={port:?} hooked={hooked:?}"));
            }
        }
    }
    rb_tree_destroy(container, SET_NODE_SIZE);
    cases
}

pub(crate) fn run_std_containers_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_CONTAINERS_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

pub(crate) fn run_std_containers_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_CONTAINERS_FIXTURE";
    let mut failures: Vec<String> = Vec::new();

    let released = check_buffer_release(&mut failures);
    let found = check_tree_find(&mut failures);
    let paired = check_pair(&mut failures);

    prime(WORD_NODE_SIZE);
    let mut word_cases = 0;
    for seed in 1..=300u32 {
        compare_poles(&mut failures, &format!("word script {seed}"), WORD_NODE_SIZE, |pole| word_script(seed.wrapping_mul(0x9e37_79b9), pole));
        word_cases += 1;
    }

    prime(PATH_STEP_NODE_SIZE);
    let mut path_cases = 0;
    for seed in 1..=150u32 {
        compare_poles(&mut failures, &format!("path step script {seed}"), PATH_STEP_NODE_SIZE, |pole| path_step_script(seed.wrapping_mul(0x85eb_ca6b), pole));
        path_cases += 1;
    }
    compare_poles(&mut failures, "upgrade list constructor", UPGRADE_NODE_SIZE, upgrade_script);

    let mut refill_cases = 0;
    for size in [WORD_NODE_SIZE, PATH_STEP_NODE_SIZE, UPGRADE_NODE_SIZE] {
        let remaining = get_from_memory::<u32>(base() + ARENA_END_RVA).wrapping_sub(get_from_memory::<u32>(base() + ARENA_CURRENT_RVA));
        if remaining < 0x1000 {
            // A refill that needs a new chunk calls `operator new`, so two poles would not carve the same block.
            failures.push(format!("refill case {size:#x} skipped: only {remaining:#x} arena bytes left"));
            continue;
        }
        prime(size);
        compare_poles(&mut failures, &format!("refill {size:#x}"), size, |pole| refill_script(size, pole));
        refill_cases += 1;
    }

    if released == 0 || found == 0 || paired == 0 ||word_cases == 0 || path_cases == 0 || refill_cases == 0 {
        failures.push("fixture ran no cases".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_std_containers_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_CONTAINERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world = globals().ztworldmgr();

    let mut sources: Vec<u32> = Vec::new();
    let mut paths: Vec<u32> = Vec::new();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity == 0 {
            continue;
        }
        if unsafe { entity_type_matches(entity, STAFF_TYPE_TAG_RVA) } {
            sources.push(entity + ASSIGNED_HABITATS);
        }
        if unsafe { entity_type_matches(entity, UNIT_TAG_RVA) } && get_from_memory::<u32>(entity + UNIT_PATH_LIST) != 0 && paths.len() < 300 {
            paths.push(entity + UNIT_PATH_LIST);
        }
    }
    if let Some(map) = crate::bfentity::geometry::world_map() {
        for (x, y) in [(0, 0), (3, 4), (10, 10), (20, 20), (40, 40), (60, 60), (80, 80)] {
            let tile = crate::bfmap::get_tile_at(map, x, y);
            if tile != 0 {
                sources.push(tile);
            }
        }
    }

    prime(WORD_NODE_SIZE);
    let mut copied = 0usize;
    for &source in &sources {
        let source_slot = source;
        if nodes_of(source_slot).1.len() >= 60 {
            continue;
        }
        compare_poles(&mut failures, &format!("copy list at {source:#x}"), WORD_NODE_SIZE, |pole| {
            let sentinel: u32 = get_from_memory(source_slot);
            let slot_box = Box::new([0u32; 1]);
            let slot = slot_box.as_ptr() as u32;
            list_ctor(pole, slot);
            let destination: u32 = get_from_memory(slot);
            word_insert_range(pole, slot, destination, get_from_memory(sentinel), sentinel);
            let mut log = vec![dump_list(slot, 1, WORD_NODE_SIZE)];
            let (_, nodes) = nodes_of(slot);
            if let Some(&middle) = nodes.get(nodes.len() / 2) {
                word_erase(pole, slot, middle, destination);
                log.push(dump_list(slot, 1, WORD_NODE_SIZE));
            }
            list_dtor(pole, slot);
            log.push(Allocator::dump(WORD_NODE_SIZE));
            log
        });
        copied += 1;
    }

    prime(PATH_STEP_NODE_SIZE);
    let mut path_copies = 0usize;
    for &path_slot in &paths {
        let sentinel: u32 = get_from_memory(path_slot);
        let steps: Vec<[u32; 3]> = {
            let mut steps = Vec::new();
            let mut node: u32 = get_from_memory(sentinel);
            while node != sentinel && node != 0 && steps.len() < 64 {
                steps.push([get_from_memory(node + 8), get_from_memory(node + 12), get_from_memory(node + 16)]);
                node = get_from_memory(node);
            }
            steps
        };
        compare_poles(&mut failures, &format!("copy path at {path_slot:#x}"), PATH_STEP_NODE_SIZE, |pole| {
            let slot_box = Box::new([0u32; 1]);
            let slot = slot_box.as_ptr() as u32;
            list24_ctor(pole, slot);
            for step in &steps {
                path_step_insert(pole, get_from_memory(slot), step);
            }
            let log = vec![dump_list(slot, 3, PATH_STEP_NODE_SIZE)];
            vanilla_list::destroy(slot, PATH_STEP_NODE_SIZE);
            log
        });
        path_copies += 1;
    }

    if copied == 0 {
        failures.push("the live zoo has no list to copy".to_string());
    }
    if path_copies == 0 {
        failures.push("the live zoo has no unit path list to copy".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port test for `list<ZTBuildingUpgrade>`'s `insert` (`0x005902e7`), `erase` (`0x00594f83`),
/// and destructor (`0x005b0e55`).
pub(crate) fn run_std_containers_upgrade_list_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        msvc_std_list_ztbuildingupgrade::{ERASE_ZTBUILDING_UPGRADE, INSERT_ZTBUILDING_UPGRADE},
        msvc_std_listztbuildingupgrade::DESTRUCTOR_0X5B0E55,
    };
    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::vanilla_string::VanillaString;

    let test_name = "STD_CONTAINERS_UPGRADE_LIST_LIVE";
    let mut failures = Vec::new();
    let pool_sizes = [8u32, UPGRADE_NODE_SIZE];
    for &sz in &pool_sizes {
        prime(sz);
    }
    let allocators: Vec<Allocator> = pool_sizes.iter().map(|&sz| Allocator::capture(sz)).collect();

    let dump_upgrades = |slot: u32| -> Vec<(Vec<u8>, i32, i32, i32, i32)> {
        let sentinel: u32 = get_from_memory(slot);
        vanilla_list::NodeList::sized(sentinel, UPGRADE_NODE_SIZE)
            .nodes()
            .map(|node| {
                let payload = node + 8;
                (
                    vanilla_string::object_bytes(payload),
                    get_from_memory(payload + 0x0c),
                    get_from_memory(payload + 0x10),
                    get_from_memory(payload + 0x14),
                    get_from_memory(payload + 0x18),
                )
            })
            .collect()
    };

    let run_pole = |pole: Pole| {
        allocators.iter().for_each(Allocator::restore);
        let mut slot = 0u32;
        let slot_ptr = &mut slot as *mut u32 as u32;
        vanilla_list::construct(slot_ptr, UPGRADE_NODE_SIZE);
        let sentinel: u32 = get_from_memory(slot_ptr);

        let samples: [(&[u8], i32, i32, i32, i32); 3] = [
            (b"short", 10, 250, 5, 3),
            (b"", 20, 100, -1, 0),
            (b"icons/long_upgrade_icon_path_name", 30, 500, 12, 8),
        ];

        let mut inserted_nodes = Vec::new();
        for (idx, &(name, id, upkeep, adult, child)) in samples.iter().enumerate() {
            let s = VanillaString::from_bytes(name);
            let words = [
                get_from_memory::<u32>(s.as_ptr() as u32),
                get_from_memory::<u32>(s.as_ptr() as u32 + 4),
                get_from_memory::<u32>(s.as_ptr() as u32 + 8),
                id as u32,
                upkeep as u32,
                adult as u32,
                child as u32,
            ];
            let pos = if idx == 1 { inserted_nodes[0] } else { sentinel };
            let mut out_node = 0i32;
            match pole {
                Pole::Vanilla => with_ports_off(&["std_containers"], || unsafe {
                    INSERT_ZTBUILDING_UPGRADE.vanilla()(&mut out_node as *mut i32, pos as i32, words.as_ptr());
                }),
                Pole::Port => {
                    std_containers::upgrade_insert(&mut out_node as *mut i32 as u32, pos, words.as_ptr() as u32);
                }
                Pole::Hooked => unsafe {
                    INSERT_ZTBUILDING_UPGRADE.hooked()(&mut out_node as *mut i32, pos as i32, words.as_ptr());
                },
            }
            inserted_nodes.push(out_node as u32);
        }
        let after_inserts = dump_upgrades(slot_ptr);

        let middle = inserted_nodes[0];
        let expected_next: u32 = get_from_memory(middle);
        let mut out_next = 0i32;
        match pole {
            Pole::Vanilla => with_ports_off(&["std_containers"], || unsafe {
                ERASE_ZTBUILDING_UPGRADE.vanilla()(&mut out_next as *mut i32, middle as *const i32);
            }),
            Pole::Port => {
                std_containers::upgrade_erase(&mut out_next as *mut i32 as u32, middle);
            }
            Pole::Hooked => unsafe {
                ERASE_ZTBUILDING_UPGRADE.hooked()(&mut out_next as *mut i32, middle as *const i32);
            },
        }
        let next_matched = out_next as u32 == expected_next;
        let after_erase = dump_upgrades(slot_ptr);
        let freelists_before_dtor: Vec<Vec<u32>> = pool_sizes.iter().map(|&sz| Allocator::dump(sz)).collect();

        match pole {
            Pole::Vanilla => with_ports_off(&["std_containers"], || unsafe {
                DESTRUCTOR_0X5B0E55.vanilla()(slot_ptr as *const u32);
            }),
            Pole::Port => std_containers::upgrade_destroy(slot_ptr),
            Pole::Hooked => unsafe {
                DESTRUCTOR_0X5B0E55.hooked()(slot_ptr as *const u32);
            },
        }
        let slot_after_dtor: u32 = get_from_memory(slot_ptr);
        let freelists_after_dtor: Vec<Vec<u32>> = pool_sizes.iter().map(|&sz| Allocator::dump(sz)).collect();
        let dtor_freed = freelists_after_dtor != freelists_before_dtor;
        (after_inserts, next_matched, after_erase, slot_after_dtor, dtor_freed, freelists_after_dtor)
    };

    let vanilla = run_pole(Pole::Vanilla);
    let port = run_pole(Pole::Port);
    let hooked = run_pole(Pole::Hooked);
    allocators.iter().for_each(Allocator::restore);
    if vanilla != port {
        failures.push(format!("port differs from vanilla: vanilla={vanilla:?} port={port:?}"));
    }
    if vanilla != hooked {
        failures.push(format!("hooked differs from vanilla: vanilla={vanilla:?} hooked={hooked:?}"));
    }
    if !vanilla.1 {
        failures.push("erase did not return the erased node's successor".to_string());
    }
    if !vanilla.4 {
        failures.push("destructor did not return nodes to the freelists".to_string());
    }

    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port test for `list<BFPos>::clear()` (`0x00440aaa`).
pub(crate) fn run_std_containers_path_step_clear_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::msvc_std_listbfpos::CLEAR_0X440AAA;
    use crate::reimplementation_tests::harness::with_ports_off;

    let test_name = "STD_CONTAINERS_PATH_STEP_CLEAR_LIVE";
    let mut failures = Vec::new();
    prime(PATH_STEP_NODE_SIZE);

    let cases: [(&str, &[[u32; 3]]); 3] = [
        ("empty", &[]),
        ("single", &[[10, 20, 30]]),
        ("three", &[[1, 2, 3], [4, 5, 6], [7, 8, 9]]),
    ];

    for &(label, steps) in &cases {
        compare_poles(&mut failures, label, PATH_STEP_NODE_SIZE, |pole| {
            let slot_box = Box::new([0u32; 1]);
            let slot = slot_box.as_ptr() as u32;
            vanilla_list::construct(slot, PATH_STEP_NODE_SIZE);
            let sentinel: u32 = get_from_memory(slot);
            for step in steps {
                vanilla_list::insert_path_step(sentinel, step.as_ptr() as u32);
            }
            let before = dump_list(slot, 3, PATH_STEP_NODE_SIZE);
            match pole {
                Pole::Vanilla => with_ports_off(&["std_containers"], || unsafe {
                    CLEAR_0X440AAA.vanilla()(slot as *const c_void);
                }),
                Pole::Port => std_containers::path_step_clear(slot),
                Pole::Hooked => unsafe {
                    CLEAR_0X440AAA.hooked()(slot as *const c_void);
                },
            }
            let after = dump_list(slot, 3, PATH_STEP_NODE_SIZE);
            vanilla_list::destroy(slot, PATH_STEP_NODE_SIZE);
            vec![before, after, Allocator::dump(PATH_STEP_NODE_SIZE)]
        });
    }

    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port test for `msvc_std::copy_bytes_0x4049e2` (`0x004049e2`).
pub(crate) fn run_std_containers_copy_bytes_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::msvc_std::COPY_BYTES_0X4049E2;

    let test_name = "STD_CONTAINERS_COPY_BYTES_LIVE";
    let mut failures = Vec::new();

    let cases: [(&str, usize, usize, usize); 6] = [
        ("empty", 4, 4, 20),
        ("reversed", 12, 4, 20),
        ("single", 3, 4, 20),
        ("seven", 2, 9, 24),
        ("thirty_two", 0, 32, 32),
        ("overlap_forward", 4, 16, 8),
    ];

    for (label, first_off, last_off, dst_off) in cases {
        let mut results = Vec::new();
        for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
            let mut buf = [0u8; 64];
            for (idx, b) in buf.iter_mut().enumerate() {
                *b = (idx as u8).wrapping_mul(7).wrapping_add(0x11);
            }
            let base = buf.as_mut_ptr() as u32;
            let first = base + first_off as u32;
            let last = base + last_off as u32;
            let dst = base + dst_off as u32;
            let ret = match pole {
                Pole::Vanilla => unsafe { COPY_BYTES_0X4049E2.vanilla()(first as *const u8, last as *const u8, dst as *const u8) as u32 },
                Pole::Port => std_containers::copy_bytes(first, last, dst),
                Pole::Hooked => unsafe { COPY_BYTES_0X4049E2.hooked()(first as *const u8, last as *const u8, dst as *const u8) as u32 },
            };
            results.push((ret.wrapping_sub(base), buf));
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: port mismatch: real={:?} port={:?}", results[0], results[1]));
        }
        if results[0] != results[2] {
            failures.push(format!("{label}: hooked mismatch: real={:?} hooked={:?}", results[0], results[2]));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port test for `msvc_std::basic_string<>::basic_string<>` (`0x00404d91`, `BASIC_STRING_3`).
pub(crate) fn run_std_containers_basic_string_5_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::msvc_std_basic_string::BASIC_STRING_3;

    let test_name = "STD_CONTAINERS_BASIC_STRING_5_LIVE";
    let mut failures = Vec::new();
    let samples: [(&str, Vec<u8>); 6] = [
        ("empty", Vec::new()),
        ("one", b"x".to_vec()),
        ("short", b"zoo tycoon".to_vec()),
        ("pool_edge_127", vec![b'a'; 127]),
        ("heap_128", vec![b'b'; 128]),
        ("heap_200", (0u8..200).map(|i| b'!' + (i % 90)).collect()),
    ];

    for (label, bytes) in &samples {
        let alloc_size = (bytes.len() as u32) + 1;
        if alloc_size <= 0x80 {
            prime(alloc_size);
        }
        let mut results = Vec::new();
        for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
            let mut slot = Box::new([0xdead_beefu32; 3]);
            let this = slot.as_mut_ptr() as u32;
            let first = bytes.as_ptr() as u32;
            let last = first.wrapping_add(bytes.len() as u32);
            match pole {
                Pole::Vanilla => unsafe {
                    BASIC_STRING_3.vanilla()(this as *const c_void, first as *const u8, last as i32, 0);
                },
                Pole::Port => {
                    crate::vanilla_string::construct_range(this, first, last);
                }
                Pole::Hooked => unsafe {
                    BASIC_STRING_3.hooked()(this as *const c_void, first as *const u8, last as i32, 0);
                },
            }
            let begin: u32 = get_from_memory(this);
            let end: u32 = get_from_memory(this + 4);
            let cap: u32 = get_from_memory(this + 8);
            let copied: Vec<u8> = (0..end.wrapping_sub(begin)).map(|i| get_from_memory(begin + i)).collect();
            let nul: u8 = get_from_memory(end);
            crate::vanilla_string::free_buffer(this);
            let pool = if alloc_size <= 0x80 { Allocator::dump(alloc_size) } else { Vec::new() };
            results.push((end.wrapping_sub(begin), cap.wrapping_sub(begin), copied, nul, pool));
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: port mismatch"));
        }
        if results[0] != results[2] {
            failures.push(format!("{label}: hooked mismatch"));
        }
        if results[0].2 != *bytes || results[0].3 != 0 {
            failures.push(format!("{label}: unexpected bytes or missing NUL"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
