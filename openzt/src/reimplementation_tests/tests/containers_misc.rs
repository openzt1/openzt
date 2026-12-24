//! `BF3DSorter::sortPositions`, `BFAnimCache::getKey`, `vector<vector<int>>::resize` and the `ZTShowScriptItem` copy and
//! list insert against vanilla.

use openzt_detour::generated::{
    bf3dsorter::SORT_POSITIONS,
    bfanimcache::GET_KEY,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztshowscriptitem::CONSTRUCTOR_1,
};
use proptest::prelude::*;

use crate::{
    reimplementation_tests::{
        harness::{finish_test, write_battery_marker},
        NoopFailurePersistence,
    },
    std_vectors, util::{function_at, get_from_memory, save_to_memory}, vanilla_pool, vanilla_string,
    ztshow::script::{construct_item, list_insert_item},
};

const GUARD: i32 = 0x2000_0000;

/// `STD_SORT_POSITIONS`: random position lists sorted by vanilla and the port, compared with the guards around them.
/// Short lists repeat positions; long ones have distinct distances, since `posCompare` answering `<=` walks past a
/// long range of equal ones.
pub(crate) fn run_sort_positions_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_SORT_POSITIONS";
    let mut failures: Vec<String> = Vec::new();
    let config = ProptestConfig { cases: 300, failure_persistence: Some(Box::new(NoopFailurePersistence)), ..ProptestConfig::default() };
    let mut runner = proptest::test_runner::TestRunner::new(config);
    let strategy = (prop_oneof![0usize..=16, 17usize..=400], any::<u32>(), [-50i32..50, -50i32..50, -5i32..5]);
    let result = runner.run(&strategy, |(count, seed, origin)| {
        let mut state = seed | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        let positions: Vec<[i32; 3]> = if count <= 16 {
            (0..count).map(|_| [(next() % 5) as i32 - 2, (next() % 5) as i32 - 2, (next() % 2) as i32]).collect()
        } else {
            // Offsets along one axis from the origin, each at its own distance, shuffled.
            let mut offsets: Vec<i32> = (1..=count as i32).collect();
            for index in (1..count).rev() {
                offsets.swap(index, next() as usize % (index + 1));
            }
            offsets.into_iter().map(|offset| [origin[0] + offset, origin[1], origin[2]]).collect()
        };
        let run = |port: bool| {
            // A guard element either side, far from every origin.
            let mut buffer = vec![[GUARD; 3]; count + 2];
            buffer[1..=count].copy_from_slice(&positions);
            buffer[0] = [-1; 3];
            let first = buffer[1..].as_ptr() as u32;
            let vector = [first, first + count as u32 * 12, first + count as u32 * 12];
            if port {
                unsafe { SORT_POSITIONS.hooked()(vector.as_ptr() as *const i32, origin.as_ptr() as *const u32) };
            } else {
                unsafe { SORT_POSITIONS.vanilla()(vector.as_ptr() as *const i32, origin.as_ptr() as *const u32) };
            }
            buffer
        };
        prop_assert_eq!(run(false), run(true), "count {} origin {:?}", count, origin);
        Ok(())
    });
    if let Err(error) = result {
        failures.push(error.to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFANIMCACHE_GET_KEY`: every key of the animation cache, a changed copy of each and the empty path.
pub(crate) fn run_anim_cache_get_key_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFANIMCACHE_GET_KEY";
    let mut failures: Vec<String> = Vec::new();
    let cache: u32 = get_from_memory(crate::globals::get_module_base("zoo.exe") as u32 + 0x0023_8044);
    let head: u32 = get_from_memory(cache);
    let mut paths: Vec<Vec<u8>> = crate::vanilla_rbtree::walk_nodes(head)
        .map(|node| {
            let (begin, end): (u32, u32) = (get_from_memory(node + 0x10), get_from_memory(node + 0x14));
            (begin..end).map(get_from_memory::<u8>).collect()
        })
        .collect();
    let cached = paths.len();
    let changed: Vec<Vec<u8>> = paths.iter().take(200).flat_map(|path| [path[..path.len().saturating_sub(1)].to_vec(), [path.as_slice(), b"x"].concat()]).collect();
    paths.extend(changed);
    paths.push(Vec::new());
    for path in &paths {
        let path = std::ffi::CString::new(path.clone()).unwrap_or_default();
        let real = unsafe { GET_KEY.vanilla()(cache as *const u32, path.as_ptr()) };
        let port = unsafe { GET_KEY.hooked()(cache as *const u32, path.as_ptr()) };
        if real != port {
            failures.push(format!("{path:?}: real {real:?}, port {port:?}"));
        }
    }
    failures.truncate(12);
    write_battery_marker(failure_log, &format!("{test_name} coverage: cached={cached}"));
    if cached == 0 {
        failures.push("the animation cache is empty".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// Writes a `vector<int>` of `words` at `at` with a buffer from vanilla's pool.
fn make_words(at: u32, words: &[u32]) {
    save_to_memory(at, [0u32; 3]);
    if !words.is_empty() {
        crate::vanilla_vector::construct_words(at, words);
    }
}

/// The `(capacity, words)` of the `vector<int>` at `at`.
fn read_words(at: u32) -> (u32, Vec<u32>) {
    let [begin, end, capacity]: [u32; 3] = get_from_memory(at);
    (capacity.wrapping_sub(begin), (begin..end).step_by(4).map(get_from_memory).collect())
}

/// `STD_VECTOR_INT_COLUMNS_RESIZE`: `vector<vector<int>>::resize` over starting sizes, spare capacities, new sizes and
/// values, against vanilla.
pub(crate) fn run_int_columns_resize_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_VECTOR_INT_COLUMNS_RESIZE";
    let mut failures: Vec<String> = Vec::new();
    type Resize = unsafe extern "thiscall" fn(u32, u32, u32);
    let vanilla: Resize = unsafe { function_at(0x004b_b4cd) };
    let mut cases = 0;
    for start in [0u32, 1, 3] {
        for spare in [0u32, 1, 8] {
            for count in [0u32, 1, 2, 3, 4, 7, 12] {
                for value_length in [0u32, 1, 5, 40] {
                    let run = |port: bool| {
                        let value_words: Vec<u32> = (0..value_length).map(|index| 0x100 + index).collect();
                        let mut value = [0u32; 3];
                        make_words(value.as_mut_ptr() as u32, &value_words);
                        let capacity = start + spare;
                        let mut columns = [0u32; 3];
                        let vector = columns.as_mut_ptr() as u32;
                        if capacity != 0 {
                            let buffer = crate::std_vectors::allocate(capacity * 12);
                            save_to_memory(vector, [buffer, buffer + start * 12, buffer + capacity * 12]);
                            for column in 0..start {
                                make_words(buffer + column * 12, &vec![column + 1; column as usize + 1]);
                            }
                        }
                        if port {
                            std_vectors::word_columns_resize(vector, count, value.as_ptr() as u32);
                        } else {
                            unsafe { vanilla(vector, count, value.as_ptr() as u32) };
                        }
                        let [begin, end, capacity_end]: [u32; 3] = get_from_memory(vector);
                        let state: Vec<(u32, Vec<u32>)> = (begin..end).step_by(12).map(read_words).collect();
                        let shape = ((end - begin) / 12, (capacity_end - begin) / 12);
                        for column in (begin..end).step_by(12) {
                            vanilla_string::free_buffer(column);
                        }
                        if begin != 0 {
                            vanilla_pool::free(begin, capacity_end - begin);
                        }
                        vanilla_string::free_buffer(value.as_ptr() as u32);
                        (shape, state)
                    };
                    let (real, port) = (run(false), run(true));
                    cases += 1;
                    if real != port {
                        failures.push(format!("start {start} spare {spare} count {count} value {value_length}: real {real:?}, port {port:?}"));
                    }
                }
            }
        }
    }
    failures.truncate(12);
    finish_test(&format!("{test_name} ({cases} cases)"), failures, failure_log)
}

/// The words of the item at `item` that are not string pointers, and the capacity and bytes of its six strings.
fn item_state(item: u32) -> (Vec<u32>, Vec<(u32, Vec<u8>)>) {
    const STRINGS: [u32; 6] = [0x10, 0x1c, 0x28, 0x34, 0x64, 0x70];
    let words = (0..0x7cu32).step_by(4).filter(|&offset| !STRINGS.iter().any(|&string| (string..string + 12).contains(&offset))).map(|offset| get_from_memory(item + offset)).collect();
    let strings = STRINGS
        .iter()
        .map(|&string| {
            let [begin, end, capacity]: [u32; 3] = get_from_memory(item + string);
            (capacity - begin, (begin..end).map(get_from_memory::<u8>).collect())
        })
        .collect();
    (words, strings)
}

fn free_item_strings(item: u32) {
    for string in [0x10u32, 0x1c, 0x28, 0x34, 0x64, 0x70] {
        vanilla_string::free_buffer(item + string);
    }
}

/// `ZTSHOWSCRIPTITEM_COPY_AND_INSERT`: the copy constructor and `list<ZTShowScriptItem>::insert` against vanilla, over
/// items with filled fields and strings of several lengths.
pub(crate) fn run_show_item_copy_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOWSCRIPTITEM_COPY_AND_INSERT";
    let mut failures: Vec<String> = Vec::new();
    type Insert = unsafe extern "stdcall" fn(*mut u32, u32, u32) -> *mut u32;
    let vanilla_insert: Insert = unsafe { function_at(0x004b_919a) };

    for seed in 0..6u32 {
        let mut source = [0u32; 0x7c / 4];
        let item = source.as_mut_ptr() as u32;
        construct_item(item, seed);
        for (index, offset) in (0x4..0x64u32).step_by(4).enumerate() {
            if !(0x10..0x40).contains(&offset) {
                save_to_memory(item + offset, seed.wrapping_mul(0x9e37_79b9).wrapping_add(index as u32));
            }
        }
        for (index, string) in [0x10u32, 0x1c, 0x28, 0x34, 0x64, 0x70].into_iter().enumerate() {
            let text = "openzt".repeat((seed as usize * (index + 1)) % 30);
            vanilla_string::assign_range(item + string, text.as_ptr() as u32, text.as_ptr() as u32 + text.len() as u32);
        }

        let mut copies = [[0u32; 0x7c / 4]; 2];
        let [real, port] = &mut copies;
        let (real, port) = (real.as_mut_ptr(), port.as_mut_ptr());
        unsafe { CONSTRUCTOR_1.vanilla()(real, item) };
        unsafe { CONSTRUCTOR_1.hooked()(port, item) };
        if item_state(real as u32) != item_state(port as u32) {
            failures.push(format!("seed {seed} copy: real {:?}, port {:?}", item_state(real as u32), item_state(port as u32)));
        }
        free_item_strings(real as u32);
        free_item_strings(port as u32);

        // Two inserts before the sentinel and one before the first node, on each side.
        let run = |use_port: bool| {
            let sentinel = unsafe { OPERATOR_NEW.original()(0x84) } as u32;
            save_to_memory(sentinel, [sentinel, sentinel]);
            let insert = |before: u32| {
                if use_port {
                    list_insert_item(before, item)
                } else {
                    let mut out = 0u32;
                    unsafe { vanilla_insert(&mut out, before, item) };
                    out
                }
            };
            let first = insert(sentinel);
            let second = insert(sentinel);
            let third = insert(first);
            let nodes = [third, first, second];
            let linked = |node: u32, index: usize| {
                let [next, previous]: [u32; 2] = get_from_memory(node);
                next == nodes.get(index + 1).copied().unwrap_or(sentinel) && previous == if index == 0 { sentinel } else { nodes[index - 1] }
            };
            let links = nodes.iter().enumerate().all(|(index, &node)| linked(node, index)) && get_from_memory::<[u32; 2]>(sentinel) == [third, second];
            let states: Vec<_> = nodes.iter().map(|&node| item_state(node + 8)).collect();
            for node in nodes {
                free_item_strings(node + 8);
                unsafe { OPERATOR_DELETE.original()(node) };
            }
            unsafe { OPERATOR_DELETE.original()(sentinel) };
            (links, states)
        };
        let (real, port) = (run(false), run(true));
        if real != port || !real.0 {
            failures.push(format!("seed {seed} insert: real {real:?}, port {port:?}"));
        }
        free_item_strings(item);
    }
    failures.truncate(6);
    finish_test(test_name, failures, failure_log)
}
