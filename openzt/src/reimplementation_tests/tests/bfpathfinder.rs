//! Compares `BFPathFinder`'s `estimate`, `cost`, `validate` and `getPenultimatePos` (production file
//! `openzt/src/bfpathfinder.rs`) against vanilla. The "real" pole runs the pre-detour body through
//! `bfpathfinder::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `BFPATHFINDER_DETOURS_ENABLED`: every detour is installed.
//! - `BFPATHFINDER_FIXTURE`: a standalone finder and node over a sweep of settings and positions. `estimate` over every
//!   mode, 2D and 3D; `cost` and `validate` map-less and with a map but no unit; `getPenultimatePos` over lists of
//!   length 0 to 4 built from vanilla's own freelist. Doubles are compared bit for bit.
//! - `BFPATHFINDER_STORAGE`: constructor, `init`, `setNodeMax`, `clearLists` and destructor on standalone finders, real
//!   against port: every plain field, the node array's contents, the heap vector's shape and the order in which nodes go
//!   back onto the shared freelist.
//! - `BFPATHFINDER_LIVE`: `cost` and `validate` on the live map with a real animal, over neighbour steps at tiles
//!   spread over the map, both search kinds and with and without a turn penalty.

use std::io::Write;

use openzt_detour::generated::{
    bfaimgr::GET_PATH_0,
    bfpathfinder::{CLEAR_LISTS, CONSTRUCTOR, COST, DESTRUCTOR, ESTIMATE, FIND_PATH, GET_PENULTIMATE_POS, INIT, SET_NODE_MAX, VALIDATE as FINDER_VALIDATE},
    msvc_std_vectorint::INSERT_N as VECTOR_INSERT_N,
    poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
};
use tracing::error;


use crate::bfentity::geometry::{tile_at, world_map};
use crate::bfpathfinder::{live_support as bfpathfinder_live_support, test_real as real};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::globals::{get_module_base, globals};
use crate::util::{function_at, get_from_memory, save_to_memory};
use crate::zoostatus::globals::raw_globals::ANIMAL_TYPE_CHECK_RVA;

const UNIT_TYPE: u32 = 0x128;
const UNIT_POS_X: u32 = 0x114;
const UNIT_POS_Y: u32 = 0x118;
use crate::vanilla_list::NodeList;

const MAX_FAILURES: usize = 40;
const FINDER_SIZE: usize = 0x90;
const NODE_SIZE: usize = 0x38;
const MAP: u32 = 0x08;
const MAP_BOUND: u32 = 0x0c;
const MODE: u32 = 0x30;
const MIN_COST: u32 = 0x34;
const THREE_D: u32 = 0x50;
const TURN_PENALTY: u32 = 0x58;
const NODE_POSITION: u32 = 0x18;
const NODE_DIRECTION: u32 = 0x30;
const NODE_HEIGHT_STEP: u32 = 0x34;

pub(crate) fn run_bfpathfinder_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFPATHFINDER_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = bfpathfinder_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

struct Fixture {
    finder: Vec<u64>,
    node: Vec<u64>,
}

impl Fixture {
    fn new() -> Self {
        Self { finder: vec![0; FINDER_SIZE / 8], node: vec![0; NODE_SIZE / 8] }
    }
    fn finder(&self) -> u32 {
        self.finder.as_ptr() as u32
    }
    fn node(&self) -> u32 {
        self.node.as_ptr() as u32
    }
    fn configure(&mut self, map: u32, mode: i32, min_cost: i32, three_d: bool, penalty: f64) {
        let finder = self.finder();
        save_to_memory(finder + MAP, map);
        save_to_memory(finder + MAP_BOUND, 20u32);
        save_to_memory(finder + MODE, mode);
        save_to_memory(finder + MIN_COST, min_cost);
        save_to_memory(finder + THREE_D, u32::from(three_d));
        save_to_memory(finder + TURN_PENALTY, penalty);
    }
    fn place_node(&mut self, position: [i32; 3], direction: i32, height_step: i32) {
        let node = self.node();
        for (index, value) in position.into_iter().enumerate() {
            save_to_memory(node + NODE_POSITION + index as u32 * 4, value);
        }
        save_to_memory(node + NODE_DIRECTION, direction);
        save_to_memory(node + NODE_HEIGHT_STEP, height_step);
    }
}

fn port_estimate(finder: u32, from: &[i32; 3], to: &[i32; 3]) -> f64 {
    unsafe { ESTIMATE.hooked()(finder as *const u32, from.as_ptr() as *const _, to.as_ptr() as *const _, std::ptr::null()) }
}

fn port_cost(finder: u32, node: u32, to: &[i32; 3], unit: u32) -> f64 {
    unsafe { COST.hooked()(finder as *const u32, node as *const u32, to.as_ptr() as *const _, unit as *const u32) }
}

fn port_validate(finder: u32, node: u32, to: &[i32; 3], unit: u32) -> u32 {
    unsafe { FINDER_VALIDATE.hooked()(finder as *const u32, node as *const u32, to.as_ptr() as *const _, unit as *const u32) }
}

fn positions() -> Vec<[i32; 3]> {
    let mut out = vec![[0, 0, 0], [5, 7, 0], [5, 7, 3], [-4, 2, -1], [19, 19, 12], [20, 0, 0], [0, 20, 0], [-1, 0, 0], [0, -1, 0], [3, 3, 13], [3, 3, -13], [3, 3, 12], [3, 3, -12]];
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                out.push([5 + dx, 5 + dy, dz]);
            }
        }
    }
    out
}

pub(crate) fn run_bfpathfinder_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFPATHFINDER_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let mut fixture = Fixture::new();
    let cases = positions();
    let mut count = 0usize;

    for mode in [-1, 0, 1, 2, 3, 9] {
        for three_d in [false, true] {
            for min_cost in [1, 5, 17] {
                fixture.configure(0, mode, min_cost, three_d, 0.0);
                for from in &cases {
                    for to in &cases {
                        let (a, b) = (real::estimate(fixture.finder(), from, to), port_estimate(fixture.finder(), from, to));
                        compare(&mut failures, &format!("estimate mode {mode} 3d {three_d} min {min_cost} {from:?}->{to:?}"), a.to_bits(), b.to_bits());
                        count += 1;
                    }
                }
            }
        }
    }

    for three_d in [false, true] {
        for penalty in [0.0, 0.75, -0.0, f64::NAN] {
            for (direction, height_step) in [(0, 0), (3, 1), (-1, -2)] {
                fixture.configure(0, 0, 1, three_d, penalty);
                for from in &cases[..6] {
                    fixture.place_node(*from, direction, height_step);
                    for to in &cases {
                        let label = format!("3d {three_d} penalty {penalty} node dir {direction} step {height_step} {from:?}->{to:?}");
                        let (a, b) = (real::cost(fixture.finder(), fixture.node(), to, 0), port_cost(fixture.finder(), fixture.node(), to, 0));
                        compare(&mut failures, &format!("cost {label}"), a.to_bits(), b.to_bits());
                        let (a, b) = (real::validate(fixture.finder(), fixture.node(), to, 0), port_validate(fixture.finder(), fixture.node(), to, 0));
                        compare(&mut failures, &format!("validate {label}"), a, b);
                        count += 2;
                    }
                }
            }
        }
    }

    // A map but no unit: the unit-less cost is the table value; validate runs the real map rules on an empty unit.
    if let Some(map) = world_map() {
        fixture.configure(map, 0, 1, false, 0.0);
        for from in &cases[..4] {
            fixture.place_node(*from, 2, 0);
            for to in &cases {
                let (a, b) = (real::cost(fixture.finder(), fixture.node(), to, 0), port_cost(fixture.finder(), fixture.node(), to, 0));
                compare(&mut failures, &format!("cost (map, no unit) {from:?}->{to:?}"), a.to_bits(), b.to_bits());
                count += 1;
            }
        }
    }

    for length in 0..=4usize {
        count += penultimate_case(&mut failures, length);
    }

    finish_test(&format!("{test_name} ({count} cases)"), failures, failure_log)
}

/// A path list of `length` steps from vanilla's own 20-byte freelist, with a cell holding the sentinel as the list object.
fn pooled_list(length: usize) -> (u32, Box<u32>) {
    let node = || unsafe { POOL_ALLOCATE.original()(0x14) } as u32;
    let sentinel = node();
    let mut previous = sentinel;
    for index in 0..length {
        let step = node();
        save_to_memory(previous, step);
        save_to_memory(step + 4, previous);
        for (axis, value) in [index as i32 * 3 + 1, index as i32 * 5 + 2, index as i32 - 1].into_iter().enumerate() {
            save_to_memory(step + 8 + axis as u32 * 4, value);
        }
        previous = step;
    }
    save_to_memory(previous, sentinel);
    save_to_memory(sentinel + 4, previous);
    (sentinel, Box::new(sentinel))
}

fn drop_list(sentinel: u32) {
    let list = NodeList::path_steps(sentinel);
    list.clear();
    list.free_node(sentinel);
}

fn penultimate_case(failures: &mut Vec<String>, length: usize) -> usize {
    let (real_sentinel, real_cell) = pooled_list(length);
    let (port_sentinel, port_cell) = pooled_list(length);
    let real_out = real::get_penultimate_pos(&*real_cell as *const u32 as u32);
    let mut port_out = [0i32; 3];
    let returned = unsafe { GET_PENULTIMATE_POS.hooked()(port_out.as_mut_ptr() as *const u32, &*port_cell as *const u32 as *const i32) };
    compare(failures, &format!("getPenultimatePos length {length} returns the output pointer"), returned as u32, port_out.as_ptr() as u32);
    compare(failures, &format!("getPenultimatePos length {length} result"), real_out, port_out);
    let remaining = |sentinel: u32| NodeList::path_steps(sentinel).len();
    compare(failures, &format!("getPenultimatePos length {length} remaining"), remaining(real_sentinel), remaining(port_sentinel));
    drop_list(real_sentinel);
    drop_list(port_sentinel);
    1
}

/// Up to `limit` animals placed in the live world, as `(unit, tile x, tile y)`.
fn live_animals(limit: usize) -> Vec<(u32, i32, i32)> {
    let world = globals().ztworldmgr();
    let animal_arg = get_module_base("zoo.exe") as u32 + ANIMAL_TYPE_CHECK_RVA;
    let mut animals = Vec::new();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() && animals.len() < limit {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity == 0 {
            continue;
        }
        let ty: u32 = get_from_memory(entity + UNIT_TYPE);
        if ty == 0 {
            continue;
        }
        let vtable: u32 = get_from_memory(ty);
        let check = unsafe { function_at::<extern "thiscall" fn(u32, u32) -> bool>(get_from_memory::<u32>(vtable + 0x1c)) };
        if check(ty, animal_arg) {
            let (x, y): (i32, i32) = (get_from_memory(entity + UNIT_POS_X), get_from_memory(entity + UNIT_POS_Y));
            animals.push((entity, x >> 6, y >> 6));
        }
    }
    animals
}

pub(crate) fn run_bfpathfinder_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFPATHFINDER_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), failures, failure_log);
    };
    let animals = live_animals(6);
    if animals.is_empty() {
        return finish_test(&format!("{test_name} (skipped: no live animals)"), failures, failure_log);
    }
    let mut fixture = Fixture::new();
    let mut count = 0usize;
    for &(unit, x, y) in &animals {
        for three_d in [false, true] {
            for penalty in [0.0, 2.5] {
                fixture.configure(map, 0, 1, three_d, penalty);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1), (40, 40)] {
                    let (from, to) = ([x, y, 0], [x + dx, y + dy, i32::from(three_d && dx != 0)]);
                    fixture.place_node(from, 1, 0);
                    let label = format!("unit {unit:#x} 3d {three_d} penalty {penalty} {from:?}->{to:?}");
                    let (a, b) = (real::cost(fixture.finder(), fixture.node(), &to, unit), port_cost(fixture.finder(), fixture.node(), &to, unit));
                    compare(&mut failures, &format!("cost {label}"), a.to_bits(), b.to_bits());
                    count += 1;
                    // Vanilla's `BFMap::validate` does not bounds-check the destination; the search never passes one off the map.
                    if tile_at(map, to[0], to[1]) == 0 || tile_at(map, from[0], from[1]) == 0 {
                        continue;
                    }
                    let (a, b) = (real::validate(fixture.finder(), fixture.node(), &to, unit), port_validate(fixture.finder(), fixture.node(), &to, unit));
                    compare(&mut failures, &format!("validate {label}"), a, b);
                    count += 1;
                }
            }
        }
    }
    finish_test(&format!("{test_name} ({count} cases over {} animals)", animals.len()), failures, failure_log)
}

/// What a finished search leaves behind, with every address replaced by an index: the outcome, the error code, the node
/// array's contents (parents as indices), the open heap's order, the result path and the id tree's keys.
fn search_outcome(finder: u32, found: bool) -> Vec<u32> {
    let nodes: u32 = get_from_memory(finder + NODE_ARRAY);
    let used: u32 = get_from_memory(finder + NODES_USED);
    let index_of = |pointer: u32| if pointer == 0 { u32::MAX } else { (pointer - nodes) / NODE_SIZE as u32 };
    let mut out = vec![u32::from(found), get_from_memory(finder + 0x88), get_from_memory::<u32>(finder + THREE_D) & 0xff, used];
    out.extend((0..6u32).map(|index| get_from_memory::<u32>(finder + 0x14 + index * 4)));
    out.push(get_from_memory(finder + 0x2c));
    for node in 0..used {
        let base = nodes + node * NODE_SIZE as u32;
        out.extend((0..0x28u32 / 4).map(|word| get_from_memory::<u32>(base + word * 4)));
        out.push(index_of(get_from_memory(base + 0x28)));
        out.extend([get_from_memory::<u32>(base + 0x2c), get_from_memory(base + 0x30), get_from_memory(base + 0x34)]);
    }
    let heap_begin: u32 = get_from_memory(finder + HEAP_BEGIN);
    let heap_len = get_from_memory::<u32>(finder + HEAP_END).wrapping_sub(heap_begin) / 4;
    out.push(heap_len);
    out.extend((0..heap_len).map(|index| index_of(get_from_memory(heap_begin + index * 4))));
    let sentinel: u32 = get_from_memory(finder + PATH_LIST);
    out.extend(NodeList::path_steps(sentinel).nodes().flat_map(|step| [get_from_memory::<u32>(step + 8), get_from_memory(step + 12), get_from_memory(step + 16)]));
    out.push(get_from_memory(finder + TREE_SIZE));
    out
}

/// `BFPATHFINDER_SEARCH`: vanilla `findPath` against the port on two finders over the live map, from live animals to
/// nearby and far tiles, with and without a partial path, with four and eight neighbours. Every search must leave the
/// same outcome, node array, open heap and result path.
pub(crate) fn run_bfpathfinder_search_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFPATHFINDER_SEARCH";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), failures, failure_log);
    };
    // Spread over the entity list so animals outside tanks (flat searches) are covered as well as tank ones.
    let animals: Vec<_> = live_animals(160).into_iter().step_by(3).collect();
    if animals.is_empty() {
        return finish_test(&format!("{test_name} (skipped: no live animals)"), failures, failure_log);
    }
    let mut buffers = [vec![0xcccc_ccccu32; FINDER_SIZE / 4], vec![0xcccc_ccccu32; FINDER_SIZE / 4]];
    for buffer in &mut buffers {
        buffer[0x38 / 4] = 20;
    }
    let [real_finder, port_finder] = [buffers[0].as_mut_ptr() as u32, buffers[1].as_mut_ptr() as u32];
    real::constructor(real_finder, map, 1);
    unsafe { CONSTRUCTOR.hooked()(port_finder as *const u32, map as i32, 1) };
    let sample = super::real_unit::sample_tiles(8);
    let mut count = 0usize;
    let mut found_count = 0usize;
    let mut three_d_count = 0usize;
    let mut with_path = 0usize;
    for &(unit, x, y) in &animals {
        let nearby = [(0, 0), (2, 0), (0, 3), (-4, 1), (5, 5), (-7, -3), (10, 0), (0, -12), (14, 9), (1, 1)].map(|(dx, dy)| ((x + dx).max(0) as u32, (y + dy).max(0) as u32));
        for &(tx, ty) in nearby.iter().chain(&sample) {
            for partial in [false, true] {
                for diagonal in [0u32, 1] {
                    let (start, goal) = ([x, y, 0], [tx as i32, ty as i32, 0]);
                    for finder in [real_finder, port_finder] {
                        save_to_memory(finder + 0x4c, diagonal);
                    }
                    let real_found = real::find_path(real_finder, &start, &goal, unit, partial);
                    let port_found = unsafe { FIND_PATH.hooked()(port_finder as *const u32, start.as_ptr(), goal.as_ptr(), unit as i32, i8::from(partial)) } & 0xff != 0;
                    let (real_outcome, port_outcome) = (search_outcome(real_finder, real_found), search_outcome(port_finder, port_found));
                    found_count += usize::from(real_found);
                    three_d_count += usize::from(get_from_memory::<u8>(real_finder + THREE_D) != 0);
                    with_path += usize::from(NodeList::path_steps(get_from_memory(real_finder + PATH_LIST)).len() > 1);
                    count += 1;
                    compare(&mut failures, &format!("found unit {unit:#x} {start:?}->{goal:?} partial {partial} diagonal {diagonal}"), real_found, port_found);
                    if let Some(difference) = first_difference(&real_outcome, &port_outcome) {
                        if failures.len() < MAX_FAILURES {
                            failures.push(format!("outcome unit {unit:#x} {start:?}->{goal:?} partial {partial} diagonal {diagonal}: {difference}"));
                        }
                    }
                }
            }
        }
    }
    real::destructor(real_finder);
    unsafe { DESTRUCTOR.hooked()(port_finder as *const u32) };
    finish_test(&format!("{test_name} ({count} searches over {} animals, {found_count} found, {with_path} with a path, {three_d_count} in 3D)", animals.len()), failures, failure_log)
}

/// One `getPath` answer and everything it changes: the result, the unit's path steps and the failure cache.
#[derive(PartialEq, Debug)]
struct PathAnswer {
    found: bool,
    steps: Vec<[i32; 3]>,
    cache: Vec<(u32, i8)>,
}

fn unit_steps(unit: u32) -> Vec<[i32; 3]> {
    NodeList::path_steps(get_from_memory(unit + UNIT_PATH_LIST)).nodes().map(|node| [get_from_memory(node + 8), get_from_memory(node + 12), get_from_memory(node + 16)]).collect()
}

/// `BFPATHFINDER_GETPATH`: `BFAIMgr::getPath` real against port. Each pole runs the same request sequence on a live
/// unit from a flushed failure cache (repeats included, so destinations cross the failure threshold), and every answer,
/// the unit's resulting path and the cache's entries must match request by request.
pub(crate) fn run_bfpathfinder_getpath_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::ztaimgr::live_support::{failure_cache_entries, failure_cache_flush, failure_cache_vanilla_entries, real_bfaimgr_get_path};
    let test_name = "BFPATHFINDER_GETPATH";
    let mut failures: Vec<String> = Vec::new();
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    if manager == 0 {
        return finish_test(&format!("{test_name} (skipped: no AI manager)"), failures, failure_log);
    }
    let animals: Vec<_> = live_animals(160).into_iter().step_by(3).collect();
    let sample = super::real_unit::sample_tiles(8);
    let mut count = 0usize;
    let mut found_count = 0usize;
    let mut refused_entries = 0usize;
    for &(unit, x, y) in &animals {
        let mut requests: Vec<([i32; 3], [i32; 3], bool)> = Vec::new();
        let nearby = [(0, 0), (2, 0), (0, 3), (-4, 1), (5, 5), (-7, -3), (10, 0), (0, -12), (14, 9), (1, 1), (-1, 70), (200, 3)].map(|(dx, dy)| (x + dx, y + dy));
        for pass in 0..3 {
            for &(tx, ty) in nearby.iter().chain(sample.iter().map(|&(tx, ty)| (tx as i32, ty as i32)).collect::<Vec<_>>().iter()) {
                for flag in [false, true] {
                    requests.push(([x, y, 0], [tx, ty, 0], flag));
                }
            }
            let _ = pass;
        }
        let run = |port: bool| -> Vec<PathAnswer> {
            failure_cache_flush(manager);
            requests
                .iter()
                .map(|(start, goal, flag)| {
                    let found = if port {
                        unsafe { GET_PATH_0.hooked()(manager as *const u32, start.as_ptr() as *const _, goal.as_ptr() as *const _, unit as *const u32, *flag) }
                    } else {
                        real_bfaimgr_get_path(manager as *const u32, start, goal, unit as *const u32, *flag)
                    };
                    PathAnswer { found, steps: unit_steps(unit), cache: if port { failure_cache_entries(manager) } else { failure_cache_vanilla_entries(manager) } }
                })
                .collect()
        };
        let real_answers = run(false);
        let port_answers = run(true);
        for (index, (real_answer, port_answer)) in real_answers.iter().zip(&port_answers).enumerate() {
            count += 1;
            found_count += usize::from(real_answer.found);
            refused_entries += real_answer.cache.iter().filter(|(_, value)| *value < 0).count();
            if real_answer != port_answer && failures.len() < MAX_FAILURES {
                failures.push(format!("unit {unit:#x} request {index} {:?}: real {real_answer:?} port {port_answer:?}", requests[index]));
            }
        }
        failure_cache_flush(manager);
    }
    finish_test(&format!("{test_name} ({count} requests over {} animals, {found_count} found, {refused_entries} refusing entries seen)", animals.len()), failures, failure_log)
}

/// `BFPATHFINDER_PERF_COMPARE_LIVE`: per-call time of `findPath` and `BFAIMgr::getPath`, release battery only. Three
/// poles each: vanilla's body (through the detour's call-through), the Rust body called directly and the hooked address
/// the game calls. `findPath` runs on a standalone finder over the live map from live animals to nearby and sampled
/// tiles with four and eight neighbours and with a partial path; `getPath` runs the same kind of requests through the
/// AI manager from an empty failure cache. The timings are logged on the pass line; this is the baseline for moving the
/// finder's storage to Rust.
pub(crate) fn run_bfpathfinder_perf_compare_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::tests::ztkeeper::{median_ns_per_call, PoleTimes, PERF_FAIL_RATIO};
    use crate::ztaimgr::live_support::{failure_cache_flush, port_bfaimgr_get_path, real_bfaimgr_get_path};
    use std::hint::black_box;

    let test_name = "BFPATHFINDER_PERF_COMPARE_LIVE";
    if cfg!(debug_assertions) {
        write_success_line(failure_log, &format!("{test_name} (skipped: debug build)"));
        return false;
    }
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        return finish_test(test_name, vec!["the live world has no map".to_string()], failure_log);
    };
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    if manager == 0 {
        return finish_test(test_name, vec!["the live world has no AI manager".to_string()], failure_log);
    }
    let animals: Vec<_> = live_animals(160).into_iter().step_by(3).take(12).collect();
    if animals.is_empty() {
        return finish_test(test_name, vec!["the live world has no animals".to_string()], failure_log);
    }
    let sample = super::real_unit::sample_tiles(8);
    let mut requests: Vec<(u32, [i32; 3], [i32; 3])> = Vec::new();
    for &(unit, x, y) in &animals {
        let nearby = [(0, 0), (2, 0), (0, 3), (-4, 1), (5, 5), (-7, -3), (10, 0), (0, -12), (14, 9), (1, 1)].map(|(dx, dy)| ((x + dx).max(0), (y + dy).max(0)));
        for &(tx, ty) in nearby.iter().chain(sample.iter().map(|&(tx, ty)| (tx as i32, ty as i32)).collect::<Vec<_>>().iter()) {
            requests.push((unit, [x, y, 0], [tx, ty, 0]));
        }
    }

    // Vanilla's search reads a vanilla-shaped tree and the port's reads its own, so each gets a finder built by its constructor.
    let mut buffers = [vec![0xcccc_ccccu32; FINDER_SIZE / 4], vec![0xcccc_ccccu32; FINDER_SIZE / 4]];
    for buffer in &mut buffers {
        buffer[0x38 / 4] = 20;
    }
    let [real_finder, finder] = [buffers[0].as_mut_ptr() as u32, buffers[1].as_mut_ptr() as u32];
    real::constructor(real_finder, map, 1);
    unsafe { CONSTRUCTOR.hooked()(finder as *const u32, map as i32, 1) };
    let mut results: Vec<PoleTimes> = Vec::new();
    for (label, diagonal, partial) in [("findPath, 4 neighbours", 0u32, false), ("findPath, 8 neighbours", 1, false), ("findPath, partial path", 1, true)] {
        save_to_memory(finder + 0x4c, diagonal);
        save_to_memory(real_finder + 0x4c, diagonal);
        let mut vanilla = || {
            for (unit, start, goal) in &requests {
                black_box(real::find_path(real_finder, black_box(start), goal, *unit, partial));
            }
        };
        let mut port = || {
            for &(unit, start, goal) in &requests {
                black_box(unsafe { crate::bfpathfinder::find_path(finder, black_box(start), goal, unit, partial) });
            }
        };
        let mut hooked = || {
            for (unit, start, goal) in &requests {
                black_box(unsafe { FIND_PATH.hooked()(finder as *const u32, black_box(start.as_ptr()), goal.as_ptr(), *unit as i32, i8::from(partial)) });
            }
        };
        let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, requests.len());
        results.push(PoleTimes { label: format!("{label} ({} searches)", requests.len()), vanilla: times[0], port: times[1], hooked: times[2] });
    }
    real::destructor(real_finder);
    unsafe { DESTRUCTOR.hooked()(finder as *const u32) };

    {
        let mut vanilla = || {
            failure_cache_flush(manager);
            for (unit, start, goal) in &requests {
                black_box(real_bfaimgr_get_path(manager as *const u32, black_box(start), goal, *unit as *const u32, false));
            }
        };
        let mut port = || {
            failure_cache_flush(manager);
            for (unit, start, goal) in &requests {
                black_box(unsafe { port_bfaimgr_get_path(manager, black_box(start.as_ptr() as u32), goal.as_ptr() as u32, *unit, false) });
            }
        };
        let mut hooked = || {
            failure_cache_flush(manager);
            for (unit, start, goal) in &requests {
                black_box(unsafe { GET_PATH_0.hooked()(manager as *const u32, black_box(start.as_ptr()) as *const _, goal.as_ptr() as *const _, *unit as *const u32, false) });
            }
        };
        let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, requests.len());
        results.push(PoleTimes { label: format!("getPath ({} requests)", requests.len()), vanilla: times[0], port: times[1], hooked: times[2] });
        failure_cache_flush(manager);
    }

    let summary = results.iter().map(PoleTimes::summary).collect::<Vec<_>>().join("; ");
    for result in &results {
        if result.hooked / result.vanilla > PERF_FAIL_RATIO {
            failures.push(format!("hooked is more than {PERF_FAIL_RATIO}x vanilla: {}", result.summary()));
        }
    }
    if failures.is_empty() {
        write_success_line(failure_log, &format!("{test_name} ({summary})"));
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

const AIMGR_SLOT_GET_PATH: u32 = 0x18;
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
const UNIT_PATH_LIST: u32 = 0x154;

/// One recorded search: where it started and went, whether `getPath` found a path, and the steps it left on the unit.
/// A failed search that writes no new path records that, not the unit's earlier path, which is whatever the unit was
/// last doing.
fn record_search(unit: u32, start: [i32; 3], goal: [i32; 3], flag: u32) -> String {
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    let find = unsafe { function_at::<unsafe extern "thiscall" fn(u32, *const i32, *const i32, u32, u32) -> u32>(get_from_memory::<u32>(get_from_memory::<u32>(manager) + AIMGR_SLOT_GET_PATH)) };
    let before = unit_steps(unit);
    let found = unsafe { find(manager, start.as_ptr(), goal.as_ptr(), unit, flag) } & 0xff;
    let steps = unit_steps(unit);
    let left = if found == 0 && (steps == before || steps.is_empty()) { "no new path".to_string() } else { format!("steps {} {steps:?}", steps.len()) };
    format!("{start:?} -> {goal:?} flag {flag} found {found} {left}")
}

fn recorder_pass(animals: &[(u32, i32, i32)], tiles: &[(u32, u32)]) -> Vec<String> {
    let mut records = Vec::new();
    for (index, &(unit, x, y)) in animals.iter().enumerate() {
        let nearby = [(2, 0), (0, 3), (-4, 1), (5, 5), (-7, -3), (10, 0), (0, -12), (14, 9), (1, 1)].map(|(dx, dy)| ((x + dx).max(0) as u32, (y + dy).max(0) as u32));
        for &(tx, ty) in nearby.iter().chain(tiles) {
            for flag in [0u32, 1] {
                records.push(format!("unit {index}: {}", record_search(unit, [x, y, 0], [tx as i32, ty as i32, 0], flag)));
            }
        }
    }
    records
}

/// `BFPATHFINDER_RECORDER`: runs vanilla's whole search (`BFAIMgr::getPath` through the manager's vtable, which drives
/// `findPath`) from live animals to tiles spread over the map, in both partial-path modes, and writes every result to
/// `bfpathfinder_recorded_paths.txt` next to the test log. The search stages compare their output against this file.
/// The first pass starts from an empty failure cache; a repeat pass counts how many answers the cache then changes.
pub(crate) fn run_bfpathfinder_recorder_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFPATHFINDER_RECORDER";
    let failures: Vec<String> = Vec::new();
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    if manager == 0 {
        return finish_test(&format!("{test_name} (skipped: no AI manager)"), failures, failure_log);
    }
    let animals = live_animals(4);
    let tiles = super::real_unit::sample_tiles(8);
    crate::ztaimgr::live_support::failure_cache_flush(manager);
    let started = std::time::Instant::now();
    let first = recorder_pass(&animals, &tiles);
    let micros_per_search = started.elapsed().as_micros() / first.len().max(1) as u128;
    let second = recorder_pass(&animals, &tiles);
    // Not a failure: the manager's failure cache counts searches, so a repeat can answer differently from the first.
    let unstable = first.iter().zip(&second).filter(|(a, b)| a != b).count();
    let path = std::env::var("OPENZT_TEST_LOG").map(|log| std::path::PathBuf::from(log).with_file_name("bfpathfinder_recorded_paths.txt")).unwrap_or_else(|_| "bfpathfinder_recorded_paths.txt".into());
    let _ = std::fs::write(&path, first.join("\n"));
    let found = first.iter().filter(|record| record.contains("found 1")).count();
    finish_test(&format!("{test_name} ({} searches, {found} found, took {micros_per_search} us per search (vanilla baseline for this build profile), {unstable} differ on a repeat pass (failure cache), written beside the test log)", first.len()), failures, failure_log)
}


/// `BFPATHFINDER_HEAP_GROWTH`: growing a full `vector<Node*>` by one element, vanilla's `insert_n` against the port. Both
/// vectors are appended to 70 times (growing only when full, as `addOpenNode` does); after every append the size, the
/// capacity and every element must match, which covers vanilla's pool-sized and `operator new`-sized buffers.
pub(crate) fn run_bfpathfinder_heap_growth_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFPATHFINDER_HEAP_GROWTH";
    let mut failures: Vec<String> = Vec::new();
    let (mut real, mut port) = ([0u32; 3], [0u32; 3]);
    let (real_triple, port_triple) = (real.as_mut_ptr() as u32, port.as_mut_ptr() as u32);
    let snapshot = |triple: u32| -> (u32, u32, Vec<u32>) {
        let (begin, end, capacity_end): (u32, u32, u32) = (get_from_memory(triple), get_from_memory(triple + 4), get_from_memory(triple + 8));
        (end.wrapping_sub(begin) / 4, capacity_end.wrapping_sub(begin) / 4, (0..end.wrapping_sub(begin) / 4).map(|index| get_from_memory(begin + index * 4)).collect())
    };
    let (mut growths, mut previous_capacity) = (0usize, 0u32);
    for step in 0..70u32 {
        let value = 0x1000_0000 + step * 8;
        for (triple, is_port) in [(real_triple, false), (port_triple, true)] {
            let end: u32 = get_from_memory(triple + 4);
            if end == get_from_memory::<u32>(triple + 8) {
                if is_port {
                    bfpathfinder_live_support::heap_push_back_full(triple, value);
                } else {
                    unsafe { VECTOR_INSERT_N.vanilla()(triple as *const i32, end as *const u32, &value, 1) };
                }
            } else {
                if end != 0 {
                    save_to_memory(end, value);
                }
                save_to_memory(triple + 4, end + 4);
            }
        }
        let (real_state, port_state) = (snapshot(real_triple), snapshot(port_triple));
        growths += usize::from(real_state.1 != previous_capacity);
        previous_capacity = real_state.1;
        compare(&mut failures, &format!("append {step}: size, capacity, elements"), &real_state, &port_state);
    }
    if growths < 7 {
        failures.push(format!("only {growths} growths in 70 appends; the test does not reach vanilla's buffer sizes"));
    }
    for (triple, is_port) in [(real_triple, false), (port_triple, true)] {
        let (begin, capacity_end): (u32, u32) = (get_from_memory(triple), get_from_memory(triple + 8));
        if is_port {
            if !bfpathfinder_live_support::heap_buffer_is_rust_owned(begin) {
                failures.push("the port's grown buffer is not Rust-owned".to_string());
            }
            bfpathfinder_live_support::heap_free(begin, capacity_end.wrapping_sub(begin));
        } else {
            unsafe { POOL_DEALLOCATE.original()(begin as *const u32, capacity_end.wrapping_sub(begin)) };
        }
    }
    finish_test(test_name, failures, failure_log)
}

const HEAP_BEGIN: u32 = 0x60;
const HEAP_END: u32 = 0x64;
const HEAP_CAP_END: u32 = 0x68;
const PATH_LIST: u32 = 0x70;
const NODE_ARRAY: u32 = 0x74;
const NODES_USED: u32 = 0x78;
const TREE_HEAD: u32 = 0x7c;
const TREE_SIZE: u32 = 0x80;
const NODE_MAX: u32 = 0x3c;
const NODE_FREELIST_RVA: u32 = 0x0023_8008;

/// Everything about a finder's storage that does not depend on where the blocks landed.
fn storage_snapshot(finder: u32) -> Vec<u32> {
    let mut out: Vec<u32> = (0..0x90u32 / 4).map(|index| get_from_memory(finder + index * 4)).collect();
    for pointer_field in [HEAP_BEGIN, HEAP_END, HEAP_CAP_END, PATH_LIST, NODE_ARRAY, TREE_HEAD] {
        out[(pointer_field / 4) as usize] = 0;
    }
    let begin: u32 = get_from_memory(finder + HEAP_BEGIN);
    out.push(get_from_memory::<u32>(finder + HEAP_END).wrapping_sub(begin));
    out.push(get_from_memory::<u32>(finder + HEAP_CAP_END).wrapping_sub(begin));
    out.push(u32::from(begin != 0));
    let heap_used = (get_from_memory::<u32>(finder + HEAP_END).wrapping_sub(begin) / 4).min(8);
    out.extend((0..heap_used).map(|index| get_from_memory::<u32>(begin + index * 4)));
    let sentinel: u32 = get_from_memory(finder + PATH_LIST);
    out.push(u32::from(get_from_memory::<u32>(sentinel) == sentinel && get_from_memory::<u32>(sentinel + 4) == sentinel));
    let head: u32 = get_from_memory(finder + TREE_HEAD);
    out.extend([u32::from(get_from_memory::<u8>(head)), get_from_memory::<u32>(head + 4), u32::from(get_from_memory::<u32>(head + 8) == head), u32::from(get_from_memory::<u32>(head + 0xc) == head)]);
    let nodes: u32 = get_from_memory(finder + NODE_ARRAY);
    let count: u32 = get_from_memory(finder + NODE_MAX);
    out.push(u32::from(nodes != 0));
    if nodes != 0 {
        out.extend((0..count.min(4000) * 14).map(|index| get_from_memory::<u32>(nodes + index * 4)));
    }
    out
}

fn first_difference(real_value: &[u32], port_value: &[u32]) -> Option<String> {
    if real_value.len() != port_value.len() {
        return Some(format!("length real={} port={}", real_value.len(), port_value.len()));
    }
    real_value.iter().zip(port_value).position(|(a, b)| a != b).map(|index| format!("word {index}: real={:#x} port={:#x}", real_value[index], port_value[index]))
}

/// The freelist's first `limit` blocks that are not tree blocks, as indices into `populated.known` (`usize::MAX` for a
/// block not in it). A vanilla finder's tree head and nodes come from the freelist and go back to it; the port's tree
/// does not use it, so those blocks are left out of the comparison.
fn freelist_order(populated: &Populated, limit: usize) -> Vec<usize> {
    let mut order = Vec::new();
    let mut block: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + NODE_FREELIST_RVA);
    while block != 0 && order.len() < limit {
        if !populated.tree_blocks.contains(&block) {
            order.push(populated.known.iter().position(|&candidate| candidate == block).unwrap_or(usize::MAX));
        }
        block = get_from_memory(block);
    }
    order
}

/// What [`populate`] put in a finder: the list blocks the freelist comparison indexes, and the vanilla tree blocks it skips.
struct Populated {
    known: Vec<u32>,
    tree_blocks: Vec<u32>,
}

/// Makes sure the pool's `0x18`-byte freelist is deeper than any walk in [`freelist_order`]. The walk reads past the
/// blocks a case frees into whatever was already free (and the real pole's leftovers), so a run that starts with a shallow
/// list, which depends on what the game freed before the test, would end the real pole's walk early and not the port's.
fn deepen_freelist() {
    const BLOCKS: usize = 64;
    let blocks: Vec<u32> = (0..BLOCKS).map(|_| unsafe { POOL_ALLOCATE.original()(0x18) } as u32).collect();
    for block in blocks {
        unsafe { POOL_DEALLOCATE.original()(block as *const u32, 0x18) };
    }
}

/// Fills a finder's list with `list_steps` path nodes and its tree with five entries: hand-linked pool nodes for a
/// vanilla-shaped tree, entries recorded through the port for a Rust one.
fn populate(finder: u32, list_steps: usize) -> Populated {
    deepen_freelist();
    let pool = || unsafe { POOL_ALLOCATE.original()(0x18) } as u32;
    let sentinel: u32 = get_from_memory(finder + PATH_LIST);
    let mut known = vec![sentinel];
    let mut previous = sentinel;
    for _ in 0..list_steps {
        let step = pool();
        save_to_memory(previous, step);
        save_to_memory(step + 4, previous);
        known.push(step);
        previous = step;
    }
    save_to_memory(previous, sentinel);
    save_to_memory(sentinel + 4, previous);

    if bfpathfinder_live_support::tree_is_rust_owned(finder) {
        let array: u32 = get_from_memory(finder + NODE_ARRAY);
        for index in 0..5u32 {
            bfpathfinder_live_support::tree_insert(finder, 100 + index as i32, array + index * NODE_SIZE as u32);
        }
        save_to_memory(finder + NODES_USED, 3u32);
        return Populated { known, tree_blocks: Vec::new() };
    }
    let head: u32 = get_from_memory(finder + TREE_HEAD);
    let mut tree_blocks = vec![head];
    let nodes: Vec<u32> = (0..5).map(|_| pool()).collect();
    // root with children a (left) and b (right); a has right child c; b has left child d.
    let [root, a, b, c, d] = [nodes[0], nodes[1], nodes[2], nodes[3], nodes[4]];
    for (node, parent, left, right) in [(root, head, a, b), (a, root, 0, c), (b, root, d, 0), (c, a, 0, 0), (d, b, 0, 0)] {
        save_to_memory(node, 0u32);
        save_to_memory(node + 4, parent);
        save_to_memory(node + 8, left);
        save_to_memory(node + 0xc, right);
    }
    save_to_memory(head + 4, root);
    save_to_memory(head + 8, a);
    save_to_memory(head + 0xc, b);
    save_to_memory(finder + TREE_SIZE, 5u32);
    save_to_memory(finder + NODES_USED, 3u32);
    tree_blocks.extend(nodes);
    Populated { known, tree_blocks }
}

pub(crate) fn run_bfpathfinder_storage_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFPATHFINDER_STORAGE";
    let mut failures: Vec<String> = Vec::new();
    let mut count = 0usize;
    let map = world_map().unwrap_or(0);
    // The port owns node arrays; a finder built through vanilla's constructor holds one vanilla allocated.
    let owned = |finder: u32| {
        bfpathfinder_live_support::node_array_is_rust_owned(get_from_memory(finder + NODE_ARRAY))
            && bfpathfinder_live_support::heap_buffer_is_rust_owned(get_from_memory(finder + HEAP_BEGIN))
            && bfpathfinder_live_support::tree_is_rust_owned(finder)
    };
    let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
    if manager != 0 && !owned(manager + 0x10) {
        failures.push("the live AI manager's finder does not hold a Rust-owned node array, heap buffer and node tree".to_string());
    }

    for (label, map_arg, min_cost) in [("map-less", 0u32, 2u32), ("live map", map, 3)] {
        if label == "live map" && map == 0 {
            continue;
        }
        let mut real_buffer = vec![0xcccc_ccccu32; FINDER_SIZE / 4];
        let mut port_buffer = real_buffer.clone();
        for buffer in [&mut real_buffer, &mut port_buffer] {
            buffer[0x38 / 4] = 20;
        }
        let (real_finder, port_finder) = (real_buffer.as_mut_ptr() as u32, port_buffer.as_mut_ptr() as u32);
        real::constructor(real_finder, map_arg, min_cost);
        unsafe { CONSTRUCTOR.hooked()(port_finder as *const u32, map_arg as i32, min_cost) };
        if let Some(difference) = first_difference(&storage_snapshot(real_finder), &storage_snapshot(port_finder)) {
            failures.push(format!("constructor ({label}): {difference}"));
        }
        if owned(real_finder) || !owned(port_finder) {
            failures.push(format!("constructor ({label}): node array, heap buffer and tree owned by Rust: real {}, port {}", owned(real_finder), owned(port_finder)));
        }
        count += 1;

        // setNodeMax: shrink, grow within the heap's capacity, grow past it, and grow with entries in the heap.
        let configured: u32 = get_from_memory(real_finder + NODE_MAX);
        for finder in [real_finder, port_finder] {
            let begin: u32 = get_from_memory(finder + HEAP_BEGIN);
            for index in 0..4u32 {
                save_to_memory(begin + index * 4, 0x1000 + index);
            }
            save_to_memory(finder + HEAP_END, begin + 16);
        }
        for new_max in [7, configured, configured + 300, 2, configured + 1000, 0] {
            real::set_node_max(real_finder, new_max);
            unsafe { SET_NODE_MAX.hooked()(port_finder as *const u32, new_max) };
            if let Some(difference) = first_difference(&storage_snapshot(real_finder), &storage_snapshot(port_finder)) {
                failures.push(format!("setNodeMax {new_max} ({label}): {difference}"));
            }
            if owned(real_finder) || !owned(port_finder) {
                failures.push(format!("setNodeMax {new_max} ({label}): node array, heap buffer and tree owned by Rust: real {}, port {}", owned(real_finder), owned(port_finder)));
            }
            count += 1;
        }
        real::set_node_max(real_finder, configured);
        unsafe { SET_NODE_MAX.hooked()(port_finder as *const u32, configured) };

        // init after a search left state behind.
        for finder in [real_finder, port_finder] {
            save_to_memory(finder + 0x50, 1u8);
            save_to_memory(finder + 0x20, 3i32);
            save_to_memory(finder + 0x24, 4i32);
            save_to_memory(finder + 0x28, 5i32);
            save_to_memory(finder + 0x58, 1.5f64);
            save_to_memory(finder + 0x88, 3u32);
        }
        let (real_known, port_known) = (populate(real_finder, 3), populate(port_finder, 3));
        real::init(real_finder);
        let real_order = freelist_order(&real_known, 10);
        unsafe { INIT.hooked()(port_finder as *const u32) };
        let port_order = freelist_order(&port_known, 10);
        if let Some(difference) = first_difference(&storage_snapshot(real_finder), &storage_snapshot(port_finder)) {
            failures.push(format!("init ({label}): {difference}"));
        }
        compare(&mut failures, &format!("init ({label}) freelist order"), real_order, port_order);
        count += 2;

        // clearLists over a populated list and tree.
        let (real_known, port_known) = (populate(real_finder, 4), populate(port_finder, 4));
        for finder in [real_finder, port_finder] {
            let begin: u32 = get_from_memory(finder + HEAP_BEGIN);
            save_to_memory(finder + HEAP_END, begin + 8);
        }
        real::clear_lists(real_finder);
        let real_order = freelist_order(&real_known, 9);
        unsafe { CLEAR_LISTS.hooked()(port_finder as *const u32) };
        let port_order = freelist_order(&port_known, 9);
        if let Some(difference) = first_difference(&storage_snapshot(real_finder), &storage_snapshot(port_finder)) {
            failures.push(format!("clearLists ({label}): {difference}"));
        }
        compare(&mut failures, &format!("clearLists ({label}) freelist order"), real_order, port_order);
        count += 2;

        // destructor over a populated list and tree.
        let (real_known, port_known) = (populate(real_finder, 2), populate(port_finder, 2));
        real::destructor(real_finder);
        let real_order = freelist_order(&real_known, 7);
        unsafe { DESTRUCTOR.hooked()(port_finder as *const u32) };
        let port_order = freelist_order(&port_known, 7);
        compare(&mut failures, &format!("destructor ({label}) freelist order"), real_order, port_order);
        count += 1;
    }
    finish_test(&format!("{test_name} ({count} cases)"), failures, failure_log)
}

/// `BFPATHFINDER_MAKE_ID`: `makeID` (a recursive tree erase that returns each node to the `0x18`-byte freelist) over trees of
/// several shapes, real against port: the order the nodes land on the freelist must match, node by creation index.
pub(crate) fn run_bfpathfinder_make_id_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfpathfinder::MAKE_ID;
    let test_name = "BFPATHFINDER_MAKE_ID";
    let mut failures: Vec<String> = Vec::new();
    // (left child, right child) by node index; node 0 is the root.
    let shapes: Vec<(&str, Vec<(Option<usize>, Option<usize>)>)> = vec![
        ("single", vec![(None, None)]),
        ("left chain", (0..6).map(|i| (if i < 5 { Some(i + 1) } else { None }, None)).collect()),
        ("right chain", (0..6).map(|i| (None, if i < 5 { Some(i + 1) } else { None })).collect()),
        ("balanced", (0..7).map(|i| (if 2 * i + 1 < 7 { Some(2 * i + 1) } else { None }, if 2 * i + 2 < 7 { Some(2 * i + 2) } else { None })).collect()),
        ("lopsided", vec![(Some(1), Some(2)), (Some(3), None), (None, Some(4)), (None, None), (Some(5), Some(6)), (None, None), (None, None)]),
    ];
    let freelist_head = || -> u32 { get_from_memory(get_module_base("zoo.exe") as u32 + NODE_FREELIST_RVA) };
    // Nothing to erase: a null root frees nothing on either pole.
    for port in [false, true] {
        deepen_freelist();
        let before = freelist_head();
        if port {
            unsafe { MAKE_ID.hooked()(std::ptr::null(), 0) };
        } else {
            real::make_id(0, 0);
        }
        if freelist_head() != before {
            failures.push(format!("a null root changed the freelist (port {port})"));
        }
    }
    for (name, shape) in &shapes {
        let mut orders: Vec<Vec<usize>> = Vec::new();
        for port in [false, true] {
            deepen_freelist();
            let blocks: Vec<u32> = shape.iter().map(|_| unsafe { POOL_ALLOCATE.original()(0x18) } as u32).collect();
            for (index, &(left, right)) in shape.iter().enumerate() {
                save_to_memory(blocks[index] + 8, left.map_or(0, |child| blocks[child]));
                save_to_memory(blocks[index] + 0xc, right.map_or(0, |child| blocks[child]));
            }
            if port {
                unsafe { MAKE_ID.hooked()(std::ptr::null(), blocks[0]) };
            } else {
                real::make_id(0, blocks[0]);
            }
            let mut order = Vec::new();
            let mut block = freelist_head();
            while order.len() < shape.len() {
                match blocks.iter().position(|&candidate| candidate == block) {
                    Some(index) => order.push(index),
                    None => break,
                }
                block = get_from_memory(block);
            }
            orders.push(order);
        }
        compare(&mut failures, &format!("{name}: freelist order after makeID"), orders[0].clone(), orders[1].clone());
        if orders[0].len() != shape.len() {
            failures.push(format!("{name}: only {} of {} nodes reached the freelist", orders[0].len(), shape.len()));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFPATHFINDER_FAILURE_CACHE`: the Rust failure cache's rules (a destination flips to refusing at the threshold, counts
/// its refusals back to zero and is erased; a success counts an entry down), a manager destroyed and recreated at the same
/// address starting empty without touching another manager's entries, and `flush` emptying the live manager's cache.
pub(crate) fn run_bfpathfinder_failure_cache_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::ztaimgr::live_support::{
        failure_cache_discard, failure_cache_entries, failure_cache_flush, failure_cache_record_failure, failure_cache_record_success, failure_cache_refuses,
    };
    let test_name = "BFPATHFINDER_FAILURE_CACHE";
    let mut failures: Vec<String> = Vec::new();
    let threshold: i8 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_9532);
    // Fake manager addresses: the cache is keyed by the address and never dereferences it.
    let (first, second) = (0x7e57_0000u32, 0x7e57_1000u32);
    failure_cache_discard(first);
    failure_cache_discard(second);

    if threshold < 2 {
        failures.push(format!("threshold {threshold} is too small to test"));
        return finish_test(test_name, failures, failure_log);
    }
    for _ in 0..threshold - 1 {
        failure_cache_record_failure(first, 7);
    }
    compare(&mut failures, "below the threshold", (failure_cache_refuses(first, 7), failure_cache_entries(first)), (false, vec![(7, threshold - 1)]));
    failure_cache_record_failure(first, 7);
    compare(&mut failures, "at the threshold the entry flips negative", failure_cache_entries(first), vec![(7, -threshold)]);
    // Each refusal counts back towards zero, where the entry is erased.
    let mut refusals = 0;
    while failure_cache_refuses(first, 7) && refusals <= threshold as i32 + 1 {
        refusals += 1;
    }
    compare(&mut failures, "refusals before the entry is erased", (refusals, failure_cache_entries(first)), (threshold as i32, vec![]));
    compare(&mut failures, "an erased entry no longer refuses", failure_cache_refuses(first, 7), false);

    // Successes count an entry down and erase it at zero; an unknown key is ignored.
    failure_cache_record_failure(first, 9);
    failure_cache_record_failure(first, 9);
    failure_cache_record_success(first, 9);
    compare(&mut failures, "a success counts down", failure_cache_entries(first), vec![(9, 1)]);
    failure_cache_record_success(first, 9);
    failure_cache_record_success(first, 1234);
    compare(&mut failures, "success at zero erases, unknown key ignored", failure_cache_entries(first), vec![]);

    // Managers are independent; discarding one (its constructor or destructor) leaves the other alone and a manager
    // recreated at the same address starts empty.
    failure_cache_record_failure(first, 3);
    failure_cache_record_failure(second, 4);
    failure_cache_discard(first);
    compare(&mut failures, "discard empties only that manager", (failure_cache_entries(first), failure_cache_entries(second)), (vec![], vec![(4, 1)]));
    failure_cache_record_failure(first, 5);
    failure_cache_discard(first);
    compare(&mut failures, "a recreated manager starts empty", failure_cache_entries(first), vec![]);
    failure_cache_discard(second);

    // `flush` on the live manager empties its Rust map and its vanilla-shaped tree.
    let manager = get_from_memory::<u32>(0x0063_8098);
    if manager == 0 {
        failures.push("GLOBAL_ZTAIMgr is null".to_string());
    } else {
        failure_cache_flush(manager);
        failure_cache_record_failure(manager, 11);
        failure_cache_record_failure(manager, 12);
        compare(&mut failures, "live manager holds the recorded entries", failure_cache_entries(manager).len(), 2);
        failure_cache_flush(manager);
        compare(&mut failures, "flush empties the Rust map", failure_cache_entries(manager), vec![]);
        compare(&mut failures, "flush leaves the vanilla tree empty", crate::ztaimgr::live_support::failure_cache_vanilla_entries(manager), vec![]);
    }
    finish_test(test_name, failures, failure_log)
}
