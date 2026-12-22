//! The `vector<bool>` and `vector<ZTMegatile>` cases of the `std_vectors` tests, three poles each as there.
//!
//! Vanilla's copy and erase of a category map recurse through the hooked address, so those scripts also check the
//! result against what the operation should produce: the copy's tree shape, and the order the nodes are freed in.

use std::ffi::c_void;

use openzt_detour::generated::{
    msvc_std::COPY_ZTMEGATILE,
    msvc_std_mapint_float::{CLEAR_0 as MAP_CLEAR, COPY as MAP_COPY, ERASE as MAP_ERASE, MAPIF_COPY_DD33A as MAP_COPY_CTOR},
    msvc_std_vector_bool::{ERASE as BOOL_ERASE, INSERT_N as BOOL_INSERT_N},
    msvc_std_vector_bool_iterator::OPERATOR_PLUS_EQUAL,
    msvc_std_vectorvectorztmegatile::{ERASE_0X47CEA0, INSERT_N_0X58E9A0},
    msvc_std_vectorztmegatile::INSERT_N_0X4C8489 as MEGATILE_INSERT_N,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztmegatile::DESTRUCTOR,
    ztmegatilemgr::RECALCULATE_CHARACTERISTICS,
};

use super::std_containers::{compare_poles, compare_poles_sizes, head_address, prime, Allocator, Pole, Rng};
use crate::globals::globals;
use crate::std_vectors::{self, BitIterator, BOOL_BEGIN_WITH_RESULT, MEGATILE_COLUMN_SIZE, MEGATILE_MAP, MEGATILE_SIZE, MEGATILE_STINK, WORD_SIZE};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_pool;
use crate::vanilla_rbtree::{rb_erase_subtree, rb_int_map_find_or_insert, rb_map_copy_subtree, rb_tree_clear, walk_nodes, MAP_NODE_SIZE};

const POOLED_LIMIT: u32 = vanilla_pool::SMALL_BLOCK_LIMIT;

fn class_of(bytes: u32) -> u32 {
    if bytes == 0 || bytes > POOLED_LIMIT {
        WORD_SIZE
    } else {
        bytes
    }
}

fn allocate(bytes: u32) -> u32 {
    match bytes {
        0 => 0,
        bytes if bytes > POOLED_LIMIT => unsafe { OPERATOR_NEW.original()(bytes) as u32 },
        bytes => vanilla_pool::allocate_small(bytes),
    }
}

/// Writes `pattern` over everything but the chain word of the next blocks of `size`'s freelist, so bits a vector never
/// writes read the same in every pole.
pub(super) fn pattern_free_blocks(size: u32, pattern: u32) {
    let rounded = (size + 7) & !7;
    let mut block: u32 = get_from_memory(head_address(size));
    for _ in 0..4 {
        if block == 0 {
            return;
        }
        for offset in (4..rounded).step_by(4) {
            save_to_memory(block + offset, pattern);
        }
        block = get_from_memory(block);
    }
}

fn add_to_iterator(pole: Pole, iterator: u32, count: i32) {
    match pole {
        Pole::Vanilla => unsafe { OPERATOR_PLUS_EQUAL.vanilla()(iterator as *const bool, count) },
        Pole::Port => BitIterator::read(iterator).offset(count).write(iterator),
        Pole::Hooked => unsafe { OPERATOR_PLUS_EQUAL.hooked()(iterator as *const bool, count) },
    }
}

fn check_bit_iterator(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for bit in [0u32, 1, 15, 30, 31] {
        for count in [-1000i32, -70, -65, -64, -63, -33, -32, -31, -2, -1, 0, 1, 2, 31, 32, 33, 64, 70, 1000] {
            let word = 0x0010_0000u32;
            compare_poles(failures, &format!("iterator at bit {bit} += {count}"), WORD_SIZE, |pole| {
                let mut iterator = Box::new([word, bit]);
                add_to_iterator(pole, iterator.as_mut_ptr() as u32, count);
                vec![iterator.to_vec()]
            });
            let total = bit as i32 + count;
            let expected = BitIterator { word: word.wrapping_add((total.div_euclid(32) * 4) as u32), bit: total.rem_euclid(32) as u32 };
            if (BitIterator { word, bit }).offset(count) != expected {
                failures.push(format!("iterator at bit {bit} += {count}: not {expected:?}"));
            }
            cases += 1;
        }
    }
    cases
}

fn insert_bits(pole: Pole, vector: u32, position: BitIterator, count: u32, value: bool) {
    let (word, bit, value_word) = (position.word as *const u32, position.bit, value as u32 | 0xabcd_ef00);
    match pole {
        Pole::Vanilla => unsafe { BOOL_INSERT_N.vanilla()(vector as *const bool, word, bit, count, value_word) },
        Pole::Port => std_vectors::bool_insert_n(vector, position, count, value),
        Pole::Hooked => unsafe { BOOL_INSERT_N.hooked()(vector as *const bool, word, bit, count, value_word) },
    }
}

/// The bits of `[start, finish)`.
fn bits_of(vector: u32) -> Vec<bool> {
    let start = BitIterator::read(vector);
    let finish = BitIterator::read(vector + 8);
    let length = (finish.word.wrapping_sub(start.word) as i32 / 4) * 32 - start.bit as i32 + finish.bit as i32;
    (0..length)
        .map(|index| {
            let at = start.offset(index);
            get_from_memory::<u32>(at.word) & (1 << at.bit) != 0
        })
        .collect()
}

#[derive(Clone, Copy)]
struct BitCase {
    start_bit: u32,
    length: u32,
    /// `None` for a vector that was never allocated.
    words: Option<u32>,
    position: u32,
    count: u32,
    value: bool,
}

impl BitCase {
    fn run(self, failures: &mut Vec<String>) {
        let BitCase { start_bit, length, words, position, count, value } = self;
        let old_bytes = words.unwrap_or(0) * WORD_SIZE;
        let grows = words.is_none_or(|words| words * 32 - start_bit < length + count);
        let new_bytes = if grows && count != 0 { (length + length.max(count)).div_ceil(32) * WORD_SIZE } else { 0 };
        let (old, new) = (class_of(old_bytes), class_of(new_bytes));
        prime(old);
        prime(new);
        let mut rng = Rng(0x9e37_79b9 ^ (length * 131 + count * 17 + position));
        let before: Vec<bool> = (0..length).map(|_| rng.next() & 1 != 0).collect();
        let mut expected = before.clone();
        expected.splice(position as usize..position as usize, std::iter::repeat_n(value, count as usize));
        let label = format!("insert {count} x {value} bits into {length} at {position}, start bit {start_bit}, words {words:?}");
        let wrong = std::cell::Cell::new(false);
        compare_poles_sizes(failures, &label, &[old, new], |pole| {
            pattern_free_blocks(new, 0x5a5a_c3c3);
            let buffer = allocate(old_bytes);
            for offset in (0..old_bytes).step_by(4) {
                save_to_memory(buffer + offset, 0x3c3c_9696u32);
            }
            let mut header = Box::new([0u32; 5]);
            let vector = header.as_mut_ptr() as u32;
            if words.is_some() {
                let start = BitIterator { word: buffer, bit: start_bit };
                start.write(vector);
                start.offset(length as i32).write(vector + 8);
                save_to_memory(vector + 0x10, buffer + old_bytes);
                for (index, &bit) in before.iter().enumerate() {
                    let at = start.offset(index as i32);
                    let word: u32 = get_from_memory(at.word);
                    save_to_memory(at.word, if bit { word | 1 << at.bit } else { word & !(1 << at.bit) });
                }
            }
            let start = BitIterator::read(vector);
            insert_bits(pole, vector, start.offset(position as i32), count, value);
            if bits_of(vector) != expected {
                wrong.set(true);
            }
            let [first, first_bit, finish, finish_bit, end]: [u32; 5] = get_from_memory(vector);
            let bytes = end.wrapping_sub(first);
            let pooled = bytes <= POOLED_LIMIT;
            let shape = vec![if pooled { first } else { 1 }, first_bit, finish.wrapping_sub(first), finish_bit, bytes];
            let held: Vec<u32> = if pooled {
                (first..end).step_by(4).map(get_from_memory::<u32>).collect()
            } else {
                bits_of(vector).into_iter().map(u32::from).collect()
            };
            if !pooled {
                unsafe { OPERATOR_DELETE.original()(first) };
            }
            vec![shape, held, Allocator::dump(old), Allocator::dump(new)]
        });
        if wrong.get() {
            failures.push(format!("{label}: the bits are not the inserted sequence"));
        }
    }
}

fn check_bool_insert(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for start_bit in [0u32, 3] {
        for length in [0u32, 1, 5, 29, 32, 33, 64, 70] {
            for spare in [0u32, 1, 3] {
                let words = (start_bit + length).div_ceil(32).max(1) + spare;
                for count in [0u32, 1, 4, 31, 33, 70] {
                    let mut positions = vec![0, length / 2, length];
                    positions.dedup();
                    for position in positions {
                        for value in [false, true] {
                            BitCase { start_bit, length, words: Some(words), position, count, value }.run(failures);
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    for count in [1u32, 4, 40] {
        BitCase { start_bit: 0, length: 0, words: None, position: 0, count, value: false }.run(failures);
        cases += 1;
    }
    // Buffers above the freelist limit, on both sides of the move.
    for (length, words, count) in [(1000u32, 32u32, 200u32), (1100, 35, 100), (900, 40, 60)] {
        BitCase { start_bit: 0, length, words: Some(words), position: length / 3, count, value: true }.run(failures);
        cases += 1;
    }
    cases
}

/// `vector<bool>::erase` over every kind of range and `begin`.
fn check_bool_erase_and_begin(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for start_bit in [0u32, 3, 31] {
        for length in [0u32, 1, 4, 7, 33, 70] {
            let mut firsts = vec![0, 1.min(length), 4.min(length), length / 2, length];
            firsts.dedup();
            for first in firsts {
                let mut lasts = vec![first, (first + 1).min(length), length];
                lasts.dedup();
                for last in lasts {
                    let label = format!("erase bits {first}..{last} of {length}, start bit {start_bit}");
                    compare_poles(failures, &label, WORD_SIZE, |pole| {
                        let mut rng = Rng(0x2545_f491 ^ (length * 131 + first * 17 + last));
                        let mut buffer: Vec<u32> = (0..(start_bit + length).div_ceil(32).max(1)).map(|_| rng.next() as u32).collect();
                        let base = buffer.as_mut_ptr() as u32;
                        let start = BitIterator { word: base, bit: start_bit };
                        let mut header = Box::new([0u32; 5]);
                        let vector = header.as_mut_ptr() as u32;
                        start.write(vector);
                        start.offset(length as i32).write(vector + 8);
                        let (from, to) = (start.offset(first as i32), start.offset(last as i32));
                        let mut out = Box::new([0u32; 2]);
                        let out_words = out.as_mut_ptr();
                        match pole {
                            Pole::Vanilla => unsafe { BOOL_ERASE.vanilla()(vector as *const bool, out_words, from.word as *const u32, from.bit, to.word as *const u32, to.bit) },
                            Pole::Port => {
                                std_vectors::bool_erase(vector, from, to);
                                from.write(out_words as u32);
                            }
                            Pole::Hooked => unsafe { BOOL_ERASE.hooked()(vector as *const bool, out_words, from.word as *const u32, from.bit, to.word as *const u32, to.bit) },
                        }
                        let finish = BitIterator::read(vector + 8);
                        let mut begin = [0u32; 2];
                        let returned = match pole {
                            Pole::Vanilla => unsafe { BOOL_BEGIN_WITH_RESULT.vanilla()(vector as *const u32, begin.as_mut_ptr()) },
                            Pole::Port => {
                                BitIterator::read(vector).write(begin.as_mut_ptr() as u32);
                                begin.as_mut_ptr()
                            }
                            Pole::Hooked => unsafe { BOOL_BEGIN_WITH_RESULT.hooked()(vector as *const u32, begin.as_mut_ptr()) },
                        };
                        vec![
                            vec![out[0].wrapping_sub(base), out[1], finish.word.wrapping_sub(base), finish.bit],
                            vec![u32::from(returned == begin.as_mut_ptr()), begin[0].wrapping_sub(base), begin[1]],
                            buffer,
                        ]
                    });
                    cases += 1;
                }
            }
        }
    }
    cases
}

/// Builds a megatile at `megatile` whose category map holds `keys` entries.
fn build_megatile(megatile: u32, seed: u32, keys: u32) {
    let head = vanilla_pool::allocate_small(MAP_NODE_SIZE);
    save_to_memory(head, 0u8);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(megatile, seed);
    let map = megatile + MEGATILE_MAP;
    save_to_memory(map, head);
    save_to_memory(map + 4, 0u32);
    // Distinct per seed, so a copy that drops the comparator byte shows.
    save_to_memory(map + 8, (seed * 37) as u8);
    for index in 0..keys {
        // Out of order, so a map of three or more has both subtrees.
        let key = (index * 5 + seed) % 11;
        let node = rb_int_map_find_or_insert(map, key as i32);
        save_to_memory(node + 0x14, seed * 100 + key);
    }
    save_to_memory(megatile + MEGATILE_STINK, 0x3f80_0000u32 + seed);
}

/// Every written word of a megatile and its tree, with node addresses.
fn dump_megatile(megatile: u32) -> Vec<u32> {
    let map = megatile + MEGATILE_MAP;
    let head: u32 = get_from_memory(map);
    let mut out = vec![get_from_memory(megatile), head, get_from_memory(map + 4), get_from_memory::<u8>(map + 8) as u32, get_from_memory(megatile + MEGATILE_STINK)];
    out.push(get_from_memory::<u8>(head) as u32);
    out.extend([4, 8, 0xc].map(|offset| get_from_memory::<u32>(head + offset)));
    for node in walk_nodes(head) {
        out.push(node);
        out.push(get_from_memory::<u8>(node) as u32);
        out.extend([4, 8, 0xc, 0x10, 0x14].map(|offset| get_from_memory::<u32>(node + offset)));
    }
    out
}

/// The colour, key, value and parent's key of every node in order, which fixes the tree's shape.
fn tree_shape(root: u32, above: u32) -> Vec<u32> {
    fn walk(node: u32, above: u32, parent_key: u32, out: &mut Vec<u32>) {
        if node == 0 {
            return;
        }
        let key: u32 = get_from_memory(node + 0x10);
        walk(get_from_memory(node + 8), above, key, out);
        out.extend([get_from_memory::<u8>(node) as u32, key, get_from_memory(node + 0x14), parent_key]);
        walk(get_from_memory(node + 0xc), above, key, out);
    }
    let mut out = Vec::new();
    walk(root, above, above, &mut out);
    out
}

/// A megatile without addresses.
fn megatile_contents(megatile: u32) -> Vec<u32> {
    let map = megatile + MEGATILE_MAP;
    let head: u32 = get_from_memory(map);
    let mut out = vec![get_from_memory(megatile), get_from_memory(map + 4), get_from_memory::<u8>(map + 8) as u32, get_from_memory(megatile + MEGATILE_STINK)];
    out.extend(tree_shape(get_from_memory(head + 4), u32::MAX));
    out
}

/// The blocks a `clear` of the map leaves on top of the freelist: the nodes in ascending key order.
fn nodes_of_map(megatile: u32) -> Vec<u32> {
    walk_nodes(get_from_memory(megatile + MEGATILE_MAP)).collect()
}

fn freelist(size: u32, length: usize) -> Vec<u32> {
    let mut block: u32 = get_from_memory(head_address(size));
    let mut out = Vec::new();
    while block != 0 && out.len() < length {
        out.push(block);
        block = get_from_memory(block);
    }
    out
}

fn destruct_megatile(pole: Pole, megatile: u32, flags: u8) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { DESTRUCTOR.vanilla()(megatile as *const u32, flags) },
        Pole::Port => std_vectors::megatile_destruct(megatile, flags),
        Pole::Hooked => unsafe { DESTRUCTOR.hooked()(megatile as *const u32, flags) },
    }
}

fn check_destructor(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    prime(MAP_NODE_SIZE);
    for keys in [0u32, 1, 2, 3, 7, 11] {
        for flags in [0u8, 1] {
            let wrong = std::cell::Cell::new(false);
            compare_poles(failures, &format!("destroy a megatile with {keys} categories, flags {flags}"), MAP_NODE_SIZE, |pole| {
                let mut local = Box::new([0u32; 5]);
                let megatile = if flags & 1 != 0 { unsafe { OPERATOR_NEW.original()(MEGATILE_SIZE) as u32 } } else { local.as_mut_ptr() as u32 };
                build_megatile(megatile, 3, keys);
                let head: u32 = get_from_memory(megatile + MEGATILE_MAP);
                let mut freed = vec![head];
                freed.extend(nodes_of_map(megatile));
                let returned = destruct_megatile(pole, megatile, flags);
                if freelist(MAP_NODE_SIZE, freed.len()) != freed {
                    wrong.set(true);
                }
                let mut log = vec![Allocator::dump(MAP_NODE_SIZE), vec![(returned == megatile) as u32]];
                if flags & 1 == 0 {
                    log.push(local[1..3].to_vec());
                }
                log
            });
            if wrong.get() {
                failures.push(format!("destroy a megatile with {keys} categories: freed blocks out of order"));
            }
            cases += 1;
        }
    }
    cases
}

fn check_map_erase_and_copy(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for keys in [0u32, 1, 2, 3, 5, 8, 11] {
        let wrong = std::cell::Cell::new(false);
        compare_poles(failures, &format!("erase a tree of {keys}"), MAP_NODE_SIZE, |pole| {
            let mut megatile = Box::new([0u32; 5]);
            let at = megatile.as_mut_ptr() as u32;
            build_megatile(at, 4, keys);
            let head: u32 = get_from_memory(at + MEGATILE_MAP);
            let root: u32 = get_from_memory(head + 4);
            let freed = nodes_of_map(at);
            let this = (at + MEGATILE_MAP) as *const c_void;
            match pole {
                Pole::Vanilla => unsafe { MAP_ERASE.vanilla()(this, root) },
                Pole::Port => rb_erase_subtree(root, MAP_NODE_SIZE),
                Pole::Hooked => unsafe { MAP_ERASE.hooked()(this, root) },
            }
            if freelist(MAP_NODE_SIZE, freed.len()) != freed {
                wrong.set(true);
            }
            vec![Allocator::dump(MAP_NODE_SIZE)]
        });
        if wrong.get() {
            failures.push(format!("erase a tree of {keys}: freed blocks out of order"));
        }
        cases += 1;
        if keys == 0 {
            continue;
        }
        let wrong = std::cell::Cell::new(false);
        compare_poles(failures, &format!("copy a tree of {keys}"), MAP_NODE_SIZE, |pole| {
            let mut megatile = Box::new([0u32; 5]);
            let at = megatile.as_mut_ptr() as u32;
            build_megatile(at, 4, keys);
            let head: u32 = get_from_memory(at + MEGATILE_MAP);
            let root: u32 = get_from_memory(head + 4);
            let parent = 0x0012_3450u32;
            let this = (at + MEGATILE_MAP) as *const c_void;
            let copy = match pole {
                Pole::Vanilla => unsafe { MAP_COPY.vanilla()(this, root, parent) as u32 },
                Pole::Port => rb_map_copy_subtree(root, parent, MAP_NODE_SIZE),
                Pole::Hooked => unsafe { MAP_COPY.hooked()(this, root, parent) as u32 },
            };
            let shape = tree_shape(copy, parent);
            if shape != tree_shape(root, parent) || get_from_memory::<u32>(copy + 4) != parent {
                wrong.set(true);
            }
            vec![shape, vec![copy], Allocator::dump(MAP_NODE_SIZE)]
        });
        if wrong.get() {
            failures.push(format!("copy a tree of {keys}: the copy differs from its source"));
        }
        cases += 1;
    }
    cases
}

/// The block sizes the megatile vector scripts take from the freelists.
fn megatile_sizes() -> Vec<u32> {
    let mut sizes = vec![MAP_NODE_SIZE];
    sizes.extend((1..=6).map(|count| count * MEGATILE_SIZE));
    sizes
}

fn copy_megatiles(pole: Pole, first: u32, last: u32, destination: u32) -> u32 {
    let (from, to, out) = (first as *const c_void, last as *const c_void, destination as *const c_void);
    match pole {
        Pole::Vanilla => unsafe { COPY_ZTMEGATILE.vanilla()(from, to, out) as u32 },
        Pole::Port => std_vectors::megatiles_copy(first, last, destination),
        Pole::Hooked => unsafe { COPY_ZTMEGATILE.hooked()(from, to, out) as u32 },
    }
}

fn check_megatile_copy(failures: &mut Vec<String>) -> usize {
    let sizes = megatile_sizes();
    sizes.iter().for_each(|&size| prime(size));
    let mut cases = 0;
    for count in 0..=4u32 {
        for onto_itself in [false, true] {
            let wrong = std::cell::Cell::new(false);
            compare_poles_sizes(failures, &format!("copy {count} megatiles, onto itself {onto_itself}"), &sizes, |pole| {
                let source = allocate(5 * MEGATILE_SIZE);
                let other = allocate(5 * MEGATILE_SIZE);
                for index in 0..5 {
                    build_megatile(source + index * MEGATILE_SIZE, index + 1, index % 4);
                    build_megatile(other + index * MEGATILE_SIZE, index + 7, (index + 2) % 5);
                }
                let destination = if onto_itself { source } else { other };
                let expected: Vec<Vec<u32>> = (0..count).map(|index| megatile_contents(source + index * MEGATILE_SIZE)).collect();
                let returned = copy_megatiles(pole, source, source + count * MEGATILE_SIZE, destination);
                let copied: Vec<Vec<u32>> = (0..count).map(|index| megatile_contents(destination + index * MEGATILE_SIZE)).collect();
                if copied != expected {
                    wrong.set(true);
                }
                let mut log: Vec<Vec<u32>> = (0..5).map(|index| dump_megatile(destination + index * MEGATILE_SIZE)).collect();
                log.push(vec![returned - destination]);
                log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
                log
            });
            if wrong.get() {
                failures.push(format!("copy {count} megatiles: the copies differ from their sources"));
            }
            cases += 1;
        }
    }
    cases
}

fn erase_columns(pole: Pole, vector: u32, first: u32, last: u32) -> u32 {
    let (this, from, to) = (vector as *const u32, first as *const c_void, last as *const c_void);
    match pole {
        Pole::Vanilla => unsafe { ERASE_0X47CEA0.vanilla()(this, from, to) as u32 },
        Pole::Port => std_vectors::megatile_columns_erase(vector, first, last),
        Pole::Hooked => unsafe { ERASE_0X47CEA0.hooked()(this, from, to) as u32 },
    }
}

/// `(size, capacity)` per column, so the moves cover every branch of the column assignment.
const COLUMN_LAYOUTS: [[(u32, u32); 5]; 3] = [[(1, 1), (3, 3), (2, 4), (0, 0), (4, 4)], [(4, 4), (0, 3), (2, 2), (3, 5), (1, 6)], [(2, 6), (2, 2), (0, 0), (1, 3), (3, 3)]];

fn check_column_erase(failures: &mut Vec<String>) -> usize {
    let sizes = megatile_sizes();
    sizes.iter().for_each(|&size| prime(size));
    let mut cases = 0;
    for (layout, columns) in COLUMN_LAYOUTS.iter().enumerate() {
        for first in 0..=5u32 {
            for last in first..=5 {
                let label = format!("erase columns {first}..{last} of layout {layout}");
                let wrong = std::cell::Cell::new(false);
                compare_poles_sizes(failures, &label, &sizes, |pole| {
                    let mut words = Box::new([0u32; 15]);
                    let mut contents: Vec<Vec<Vec<u32>>> = Vec::new();
                    for (column, &(size, capacity)) in columns.iter().enumerate() {
                        let begin = allocate(capacity * MEGATILE_SIZE);
                        for index in 0..size {
                            let seed = column as u32 * 6 + index + 1;
                            build_megatile(begin + index * MEGATILE_SIZE, seed, seed % 3);
                        }
                        words[column * 3..column * 3 + 3].copy_from_slice(&[begin, begin + size * MEGATILE_SIZE, begin + capacity * MEGATILE_SIZE]);
                        contents.push((0..size).map(|index| megatile_contents(begin + index * MEGATILE_SIZE)).collect());
                    }
                    let start = words.as_mut_ptr() as u32;
                    let mut header = Box::new([start, start + 5 * MEGATILE_COLUMN_SIZE, start + 5 * MEGATILE_COLUMN_SIZE]);
                    let vector = header.as_mut_ptr() as u32;
                    let returned = erase_columns(pole, vector, start + first * MEGATILE_COLUMN_SIZE, start + last * MEGATILE_COLUMN_SIZE);
                    contents.drain(first as usize..last as usize);
                    let mut log = vec![vec![(header[1] - start), (returned - start)]];
                    let mut kept = Vec::new();
                    for column in (start..header[1]).step_by(MEGATILE_COLUMN_SIZE as usize) {
                        let [begin, end, capacity]: [u32; 3] = get_from_memory(column);
                        log.push(vec![begin, end, capacity]);
                        let megatiles = || (begin..end).step_by(MEGATILE_SIZE as usize);
                        log.extend(megatiles().map(dump_megatile));
                        kept.push(megatiles().map(megatile_contents).collect::<Vec<_>>());
                    }
                    if kept != contents {
                        wrong.set(true);
                    }
                    log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
                    log
                });
                if wrong.get() {
                    failures.push(format!("{label}: the columns left are not the ones expected"));
                }
                cases += 1;
            }
        }
    }
    cases
}

fn clear_map(pole: Pole, map: u32) {
    match pole {
        Pole::Vanilla => unsafe { MAP_CLEAR.vanilla()(map as *const c_void) },
        Pole::Port => rb_tree_clear(map, MAP_NODE_SIZE),
        Pole::Hooked => unsafe { MAP_CLEAR.hooked()(map as *const c_void) },
    }
}

/// Copy-constructs the map at `source` in the header at `map`. Returns whether the call returned `map`.
fn construct_map(pole: Pole, map: u32, source: u32) -> bool {
    let (this, from) = (map as *const c_void, source as *const i32);
    let returned = match pole {
        Pole::Vanilla => unsafe { MAP_COPY_CTOR.vanilla()(this, from) as u32 },
        Pole::Port => {
            std_vectors::map_copy_construct(map, source);
            map
        }
        Pole::Hooked => unsafe { MAP_COPY_CTOR.hooked()(this, from) as u32 },
    };
    returned == map
}

fn check_map_clear_and_construct(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    prime(MAP_NODE_SIZE);
    for keys in [0u32, 1, 2, 3, 5, 8, 11] {
        let wrong = std::cell::Cell::new(false);
        compare_poles(failures, &format!("clear a map of {keys}"), MAP_NODE_SIZE, |pole| {
            let mut megatile = Box::new([0u32; 5]);
            let at = megatile.as_mut_ptr() as u32;
            build_megatile(at, 4, keys);
            let freed = nodes_of_map(at);
            clear_map(pole, at + MEGATILE_MAP);
            if freelist(MAP_NODE_SIZE, freed.len()) != freed || megatile[2] != 0 {
                wrong.set(true);
            }
            vec![dump_megatile(at), Allocator::dump(MAP_NODE_SIZE)]
        });
        if wrong.get() {
            failures.push(format!("clear a map of {keys}: the map is not empty or its nodes were freed out of order"));
        }

        let wrong = std::cell::Cell::new(false);
        compare_poles(failures, &format!("copy construct a map of {keys}"), MAP_NODE_SIZE, |pole| {
            let mut source = Box::new([0u32; 5]);
            let source = source.as_mut_ptr() as u32;
            build_megatile(source, 4, keys);
            // The words around the map, and the bytes after its comparator, must keep their pattern.
            let mut copy = Box::new([0xcdcd_cdcdu32; 5]);
            let at = copy.as_mut_ptr() as u32;
            let returned = construct_map(pole, at + MEGATILE_MAP, source + MEGATILE_MAP);
            let root = |megatile: u32| get_from_memory::<u32>(get_from_memory::<u32>(megatile + MEGATILE_MAP) + 4);
            let head: u32 = get_from_memory(at + MEGATILE_MAP);
            if tree_shape(root(at), head) != tree_shape(root(source), head) || copy[2] != keys {
                wrong.set(true);
            }
            vec![dump_megatile(at), vec![copy[3], returned as u32], Allocator::dump(MAP_NODE_SIZE)]
        });
        if wrong.get() {
            failures.push(format!("copy construct a map of {keys}: the copy differs from its source"));
        }
        cases += 2;
    }
    cases
}

fn insert_megatiles(pole: Pole, vector: u32, position: u32, count: u32, value: u32) {
    let (this, at, from) = (vector as *const u32, position as *const c_void, value as *const c_void);
    match pole {
        Pole::Vanilla => unsafe { MEGATILE_INSERT_N.vanilla()(this, at, count, from) },
        Pole::Port => std_vectors::megatile_insert_n(vector, position, count, value),
        Pole::Hooked => unsafe { MEGATILE_INSERT_N.hooked()(this, at, count, from) },
    }
}

#[derive(Clone, Copy, Debug)]
struct InsertCase {
    size: u32,
    capacity: u32,
    position: u32,
    count: u32,
    /// The element inserted when it is one of the vector's own.
    own_value: Option<u32>,
}

impl InsertCase {
    fn run(self, failures: &mut Vec<String>, sizes: &[u32]) {
        let InsertCase { size, capacity, position, count, own_value } = self;
        let wrong = std::cell::Cell::new(false);
        compare_poles_sizes(failures, &format!("insert megatiles, {self:?}"), sizes, |pole| {
            let begin = allocate(capacity * MEGATILE_SIZE);
            for index in 0..size {
                build_megatile(begin + index * MEGATILE_SIZE, index + 1, index % 3);
            }
            let mut outside = Box::new([0u32; 5]);
            let outside = outside.as_mut_ptr() as u32;
            build_megatile(outside, 9, 2);
            let value = own_value.map_or(outside, |index| begin + index * MEGATILE_SIZE);
            let mut expected: Vec<Vec<u32>> = (0..size).map(|index| megatile_contents(begin + index * MEGATILE_SIZE)).collect();
            let inserted = megatile_contents(value);
            expected.splice(position as usize..position as usize, std::iter::repeat_n(inserted, count as usize));
            let mut header = Box::new([begin, begin + size * MEGATILE_SIZE, begin + capacity * MEGATILE_SIZE]);
            insert_megatiles(pole, header.as_mut_ptr() as u32, begin + position * MEGATILE_SIZE, count, value);
            let [first, end, capacity_end] = *header;
            let elements = || (first..end).step_by(MEGATILE_SIZE as usize);
            if elements().map(megatile_contents).ne(expected.iter().cloned()) {
                wrong.set(true);
            }
            let bytes = capacity_end - first;
            let pooled = bytes <= POOLED_LIMIT;
            let mut log = vec![vec![if pooled { first } else { 1 }, end - first, bytes]];
            log.extend(elements().map(dump_megatile));
            log.push(dump_megatile(outside));
            log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
            if !pooled {
                unsafe { OPERATOR_DELETE.original()(first) };
            }
            log
        });
        if wrong.get() {
            failures.push(format!("insert megatiles, {self:?}: the elements are not the inserted sequence"));
        }
    }
}

fn check_megatile_insert(failures: &mut Vec<String>) -> usize {
    let sizes = megatile_sizes();
    sizes.iter().for_each(|&size| prime(size));
    let mut cases = 0;
    let mut run = |case: InsertCase, failures: &mut Vec<String>| {
        case.run(failures, &sizes);
        cases += 1;
    };
    for size in 0..=3u32 {
        for spare in [0u32, 1, 3] {
            for count in 0..=3u32 {
                let mut positions = vec![0, size / 2, size];
                positions.dedup();
                for position in positions {
                    let mut values = vec![None];
                    if size > 0 {
                        values.extend([Some(0), Some(size - 1)]);
                        values.dedup();
                    }
                    for own_value in values {
                        run(InsertCase { size, capacity: size + spare, position, count, own_value }, failures);
                    }
                }
            }
        }
    }
    // Buffers above the freelist limit, on both sides of the move, and a tail longer than the insert.
    for (size, capacity, position, count) in [(5u32, 5u32, 2u32, 3u32), (6, 9, 1, 2), (5, 7, 0, 1), (2, 8, 1, 5)] {
        run(InsertCase { size, capacity, position, count, own_value: Some(size - 1) }, failures);
    }
    cases
}

fn insert_columns(pole: Pole, vector: u32, position: u32, count: u32, value: u32) {
    let (this, at, from) = (vector as *const u32, position as *const c_void, value as *const c_void);
    match pole {
        Pole::Vanilla => unsafe { INSERT_N_0X58E9A0.vanilla()(this, at, count, from) },
        Pole::Port => std_vectors::megatile_columns_insert_n(vector, position, count, value),
        Pole::Hooked => unsafe { INSERT_N_0X58E9A0.hooked()(this, at, count, from) },
    }
}

/// Builds at `column` a vector of `size` megatiles with room for `capacity`.
fn build_column(column: u32, seed: u32, size: u32, capacity: u32) {
    let begin = allocate(capacity * MEGATILE_SIZE);
    for index in 0..size {
        build_megatile(begin + index * MEGATILE_SIZE, seed + index, (seed + index) % 3);
    }
    save_to_memory(column, begin);
    save_to_memory(column + 4, begin + size * MEGATILE_SIZE);
    save_to_memory(column + 8, begin + capacity * MEGATILE_SIZE);
}

fn megatiles_of(column: u32) -> impl Iterator<Item = u32> {
    let [begin, end]: [u32; 2] = get_from_memory(column);
    (begin..end).step_by(MEGATILE_SIZE as usize)
}

fn column_contents(column: u32) -> Vec<Vec<u32>> {
    megatiles_of(column).map(megatile_contents).collect()
}

/// The block sizes the column scripts take from the freelists, for megatiles, nodes and outer buffers.
fn column_sizes() -> Vec<u32> {
    let mut sizes = megatile_sizes();
    sizes.extend((1..=10).map(|count| count * MEGATILE_COLUMN_SIZE));
    sizes
}

impl InsertCase {
    /// [`InsertCase::run`] one level up: the elements are columns of megatiles.
    fn run_columns(self, failures: &mut Vec<String>, sizes: &[u32]) {
        let InsertCase { size, capacity, position, count, own_value } = self;
        let wrong = std::cell::Cell::new(false);
        compare_poles_sizes(failures, &format!("insert megatile columns, {self:?}"), sizes, |pole| {
            let begin = allocate(capacity * MEGATILE_COLUMN_SIZE);
            for index in 0..size {
                let length = [2, 1, 0, 1][index as usize % 4];
                build_column(begin + index * MEGATILE_COLUMN_SIZE, index * 3 + 1, length, length + index % 2);
            }
            let mut outside = Box::new([0u32; 3]);
            let outside = outside.as_mut_ptr() as u32;
            build_column(outside, 40, 2, 3);
            let value = own_value.map_or(outside, |index| begin + index * MEGATILE_COLUMN_SIZE);
            let mut expected: Vec<Vec<Vec<u32>>> = (0..size).map(|index| column_contents(begin + index * MEGATILE_COLUMN_SIZE)).collect();
            let inserted = column_contents(value);
            expected.splice(position as usize..position as usize, std::iter::repeat_n(inserted, count as usize));
            let mut header = Box::new([begin, begin + size * MEGATILE_COLUMN_SIZE, begin + capacity * MEGATILE_COLUMN_SIZE]);
            insert_columns(pole, header.as_mut_ptr() as u32, begin + position * MEGATILE_COLUMN_SIZE, count, value);
            let [first, end, capacity_end] = *header;
            let columns = || (first..end).step_by(MEGATILE_COLUMN_SIZE as usize);
            if columns().map(column_contents).ne(expected.iter().cloned()) {
                wrong.set(true);
            }
            let bytes = capacity_end - first;
            let pooled = bytes <= POOLED_LIMIT;
            let mut log = vec![vec![if pooled { first } else { 1 }, end - first, bytes]];
            for column in columns().chain([outside]) {
                log.push(get_from_memory::<[u32; 3]>(column).to_vec());
                log.extend(megatiles_of(column).map(dump_megatile));
            }
            log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
            if !pooled {
                unsafe { OPERATOR_DELETE.original()(first) };
            }
            log
        });
        if wrong.get() {
            failures.push(format!("insert megatile columns, {self:?}: the columns are not the inserted sequence"));
        }
    }
}

fn check_column_insert(failures: &mut Vec<String>) -> usize {
    let sizes = column_sizes();
    sizes.iter().for_each(|&size| prime(size));
    let mut cases = 0;
    for size in 0..=3u32 {
        for spare in [0u32, 1, 3] {
            for count in 0..=3u32 {
                let mut positions = vec![0, size / 2, size];
                positions.dedup();
                for position in positions {
                    let mut values = vec![None];
                    if size > 0 {
                        values.extend([Some(0), Some(size - 1)]);
                        values.dedup();
                    }
                    for own_value in values {
                        InsertCase { size, capacity: size + spare, position, count, own_value }.run_columns(failures, &sizes);
                        cases += 1;
                    }
                }
            }
        }
    }
    // Outer buffers above the freelist limit, on both sides of the move and in place.
    for (size, capacity, position, count) in [(6u32, 6u32, 2u32, 6u32), (11, 11, 3, 1), (8, 13, 1, 2), (2, 11, 1, 5)] {
        InsertCase { size, capacity, position, count, own_value: Some(size - 1) }.run_columns(failures, &sizes);
        cases += 1;
    }
    cases
}

/// Inserts copies of runs of live megatiles, as columns, into a new grid, through both the reallocating and the in-place
/// paths, then erases them. Returns how many runs were used.
pub(super) fn check_live_column_inserts(failures: &mut Vec<String>) -> usize {
    let mgr_ptr = globals().ztmegatilemgr_ptr();
    if mgr_ptr.is_null() {
        failures.push("the live zoo has no megatile manager".to_string());
        return 0;
    }
    let mgr = unsafe { &*mgr_ptr };
    let sizes = column_sizes();
    sizes.iter().for_each(|&size| prime(size));
    let mut used = 0;
    let starts = (0..mgr.megatile_columns()).flat_map(|column| (0..mgr.megatile_rows_in_column(column)).map(move |row| (column, row)));
    for (column, row) in starts {
        if used >= 8 {
            break;
        }
        let Some(first_megatile) = mgr.megatile(column, row) else {
            continue;
        };
        let source = std::ptr::from_ref(first_megatile) as u32;
        // A run short enough that the copies stay within the primed freelist.
        let (mut length, mut nodes, mut keys) = (0, 0, 0);
        while length < (mgr.megatile_rows_in_column(column) - row).min(5) as u32 {
            let size: u32 = get_from_memory(source + length * MEGATILE_SIZE + MEGATILE_MAP + 4);
            if nodes + size + 1 > 14 {
                break;
            }
            (length, nodes, keys) = (length + 1, nodes + size + 1, keys + size);
        }
        // Runs starting on a filled map, so the eight used differ from each other.
        if keys == 0 || get_from_memory::<u32>(source + MEGATILE_MAP + 4) == 0 {
            continue;
        }
        let end = source + length * MEGATILE_SIZE;
        let mut live = Box::new([source, end, end]);
        let live = live.as_mut_ptr() as u32;
        let contents = column_contents(live);
        let wrong = std::cell::Cell::new(false);
        compare_poles_sizes(failures, &format!("insert the live megatiles from column {column} row {row}"), &sizes, |pole| {
            let mut header = Box::new([0u32; 3]);
            let vector = header.as_mut_ptr() as u32;
            let at = |index: u32| get_from_memory::<u32>(vector) + index * MEGATILE_COLUMN_SIZE;
            insert_columns(pole, vector, 0, 2, live);
            insert_columns(pole, vector, at(0), 1, at(1));
            insert_columns(pole, vector, at(1), 1, live);
            let [first, end, capacity_end]: [u32; 3] = get_from_memory(vector);
            let columns = || (first..end).step_by(MEGATILE_COLUMN_SIZE as usize);
            if end - first != 4 * MEGATILE_COLUMN_SIZE || columns().any(|copy| column_contents(copy) != contents) {
                wrong.set(true);
            }
            let mut log = vec![vec![first, end - first, capacity_end - first]];
            for copy in columns() {
                log.push(get_from_memory::<[u32; 3]>(copy).to_vec());
                log.extend(megatiles_of(copy).map(dump_megatile));
            }
            erase_columns(pole, vector, first, end);
            vanilla_pool::free(first, capacity_end - first);
            log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
            log
        });
        if wrong.get() {
            failures.push(format!("insert the live megatiles from column {column} row {row}: the copies differ from them"));
        }
        used += 1;
    }
    used
}

/// Returns the number of cases per group.
pub(super) fn check_fixtures(failures: &mut Vec<String>) -> [usize; 10] {
    [
        check_bit_iterator(failures),
        check_bool_insert(failures),
        check_bool_erase_and_begin(failures),
        check_destructor(failures),
        check_map_erase_and_copy(failures),
        check_megatile_copy(failures),
        check_column_erase(failures),
        check_map_clear_and_construct(failures),
        check_megatile_insert(failures),
        check_column_insert(failures),
    ]
}

/// Inserts copies of live megatiles into a new vector, through both the reallocating and the in-place paths, and copies
/// and clears their category maps. Returns how many megatiles were used.
pub(super) fn check_live_inserts(failures: &mut Vec<String>) -> usize {
    let mgr_ptr = globals().ztmegatilemgr_ptr();
    if mgr_ptr.is_null() {
        failures.push("the live zoo has no megatile manager".to_string());
        return 0;
    }
    let mgr = unsafe { &*mgr_ptr };
    let sizes = megatile_sizes();
    sizes.iter().for_each(|&size| prime(size));
    let mut used = 0;
    let cells = (0..mgr.megatile_columns()).flat_map(|column| (0..mgr.megatile_rows_in_column(column)).map(move |row| (column, row)));
    for megatile in cells.filter_map(|(column, row)| mgr.megatile(column, row)) {
        let source = std::ptr::from_ref(megatile) as u32;
        let keys: u32 = get_from_memory(source + MEGATILE_MAP + 4);
        // The copies must fit the primed freelist.
        if keys == 0 || keys > 6 {
            continue;
        }
        if used >= 12 {
            break;
        }
        let contents = megatile_contents(source);
        let wrong = std::cell::Cell::new(false);
        compare_poles_sizes(failures, &format!("insert the live megatile at {source:#x}"), &sizes, |pole| {
            let mut header = Box::new([0u32; 3]);
            let vector = header.as_mut_ptr() as u32;
            let at = |index: u32| get_from_memory::<u32>(vector) + index * MEGATILE_SIZE;
            insert_megatiles(pole, vector, 0, 2, source);
            insert_megatiles(pole, vector, at(0), 1, at(1));
            insert_megatiles(pole, vector, at(1), 1, source);
            let [first, end, capacity_end]: [u32; 3] = get_from_memory(vector);
            let elements = || (first..end).step_by(MEGATILE_SIZE as usize);
            if end - first != 4 * MEGATILE_SIZE || elements().any(|element| megatile_contents(element) != contents) {
                wrong.set(true);
            }
            let mut log = vec![vec![first, end - first, capacity_end - first]];
            log.extend(elements().map(dump_megatile));

            let mut copy = Box::new([0u32; 5]);
            let copy = copy.as_mut_ptr() as u32;
            construct_map(pole, copy + MEGATILE_MAP, source + MEGATILE_MAP);
            log.push(dump_megatile(copy));
            clear_map(pole, copy + MEGATILE_MAP);
            log.push(dump_megatile(copy));
            vanilla_pool::free(get_from_memory(copy + MEGATILE_MAP), MAP_NODE_SIZE);

            for element in elements() {
                destruct_megatile(pole, element, 0);
            }
            vanilla_pool::free(first, capacity_end - first);
            log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
            log
        });
        if wrong.get() {
            failures.push(format!("insert the live megatile at {source:#x}: the elements differ from it"));
        }
        used += 1;
    }
    used
}

/// Copies the live megatile grid's columns and category maps, then destroys the copies. Returns how many non-empty maps
/// were among them.
pub(super) fn check_live(failures: &mut Vec<String>) -> usize {
    let mgr_ptr = globals().ztmegatilemgr_ptr();
    if mgr_ptr.is_null() {
        failures.push("the live zoo has no megatile manager".to_string());
        return 0;
    }
    unsafe { RECALCULATE_CHARACTERISTICS.vanilla()(mgr_ptr as *const u32) };
    let mgr = unsafe { &*mgr_ptr };
    let sizes = megatile_sizes();
    sizes.iter().for_each(|&size| prime(size));
    let mut maps = 0;
    for column in 0..mgr.megatile_columns() {
        let rows = mgr.megatile_rows_in_column(column);
        for row in (0..rows).step_by(5) {
            if maps >= 40 {
                return maps;
            }
            let count = (rows - row).min(5) as u32;
            let Some(megatile) = mgr.megatile(column, row) else {
                continue;
            };
            let source = std::ptr::from_ref(megatile) as u32;
            let filled = (0..count).filter(|index| get_from_memory::<u32>(source + index * MEGATILE_SIZE + MEGATILE_MAP + 4) != 0).count();
            if filled == 0 {
                continue;
            }
            // Vanilla's copy trusts the tree to fit the primed freelist.
            let nodes: u32 = (0..count).map(|index| get_from_memory::<u32>(source + index * MEGATILE_SIZE + MEGATILE_MAP + 4) + 1).sum();
            if nodes > 80 {
                continue;
            }
            let expected: Vec<Vec<u32>> = (0..count).map(|index| megatile_contents(source + index * MEGATILE_SIZE)).collect();
            let wrong = std::cell::Cell::new(false);
            compare_poles_sizes(failures, &format!("copy the live megatiles at {source:#x}"), &sizes, |pole| {
                let destination = allocate(count * MEGATILE_SIZE);
                for index in 0..count {
                    build_megatile(destination + index * MEGATILE_SIZE, index + 1, 0);
                }
                copy_megatiles(pole, source, source + count * MEGATILE_SIZE, destination);
                let mut log: Vec<Vec<u32>> = (0..count).map(|index| dump_megatile(destination + index * MEGATILE_SIZE)).collect();
                if (0..count).map(|index| megatile_contents(destination + index * MEGATILE_SIZE)).ne(expected.iter().cloned()) {
                    wrong.set(true);
                }
                for index in 0..count {
                    destruct_megatile(pole, destination + index * MEGATILE_SIZE, 0);
                }
                log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
                log
            });
            if wrong.get() {
                failures.push(format!("copy the live megatiles at {source:#x}: the copies differ from their sources"));
            }
            maps += filled;
        }
    }
    maps
}
