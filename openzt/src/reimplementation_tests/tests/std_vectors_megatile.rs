//! The `vector<bool>` and `vector<ZTMegatile>` cases of the `std_vectors` tests, three poles each as there.
//!
//! Vanilla's copy and erase of a category map recurse through the hooked address, so those scripts also check the
//! result against what the operation should produce: the copy's tree shape, and the order the nodes are freed in.

use std::ffi::c_void;

use openzt_detour::generated::{
    msvc_std::COPY_ZTMEGATILE,
    msvc_std_mapint_float::{COPY as MAP_COPY, ERASE as MAP_ERASE},
    msvc_std_vector_bool::INSERT_N as BOOL_INSERT_N,
    msvc_std_vector_bool_iterator::OPERATOR_PLUS_EQUAL,
    msvc_std_vectorvectorztmegatile::ERASE_0X47CEA0,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztmegatile::DESTRUCTOR,
    ztmegatilemgr::RECALCULATE_CHARACTERISTICS,
};

use super::std_containers::{compare_poles, compare_poles_sizes, head_address, prime, Allocator, Pole, Rng};
use crate::globals::globals;
use crate::std_vectors::{self, BitIterator, MEGATILE_COLUMN_SIZE, MEGATILE_MAP, MEGATILE_SIZE, MEGATILE_STINK, WORD_SIZE};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_pool;
use crate::vanilla_rbtree::{rb_erase_subtree, rb_int_map_find_or_insert, rb_map_copy_subtree, walk_nodes, MAP_NODE_SIZE};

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
fn pattern_free_blocks(size: u32, pattern: u32) {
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
                Pole::Port => rb_map_copy_subtree(root, parent),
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

/// Returns the number of cases per group.
pub(super) fn check_fixtures(failures: &mut Vec<String>) -> [usize; 6] {
    [
        check_bit_iterator(failures),
        check_bool_insert(failures),
        check_destructor(failures),
        check_map_erase_and_copy(failures),
        check_megatile_copy(failures),
        check_column_erase(failures),
    ]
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
