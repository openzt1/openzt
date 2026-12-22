//! `BFUnit` live comparison of the per-tick work, goals, arrival checks and decisions against the real bodies, on twin
//! animals over live tiles (production file `openzt/src/bfunit/tick.rs`).

use openzt_detour::generated::{
    bfcoggoal::SET_TARGET_POS as COG_SET_TARGET_POS,
    bfentity::{GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE},
    bfunit::UPDATE_POSITION,
};

use super::real_unit::{flush_path_failure_cache, owned_ambient_state, build_unit, destroy_unit, live_animal_types, place_at, sample_tiles, with_rand_seed};
use crate::ztunit::{live_support::real as real_unit, ZTUnit};
use crate::bfbehaviorset::live_support::bind as bind_behavior_set;
use crate::bfunit::{bfunit_offsets, live_support::move_offsets, live_support::real_destinations, live_support::real_tick as real, BFUnit, MOVE_MODE_3D_PATH, MOVE_MODE_FREE, MOVE_MODE_PATH};
use crate::globals::globals;
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::tests::ztkeeper::{median_ns_per_call, PoleTimes, PERF_FAIL_RATIO};
use crate::util::{get_from_memory, save_to_memory};
use crate::ztaimgr::live_support::{TargetList, VanillaPool};

const POSITION: u32 = 0x114;
const NO_POSITION: u32 = 0x0063_9370;
const TILE_FLAGS: u32 = 0x85;
/// The behavior set embedded in an entity; a fixture's set must be bound to it before a script can load.
const BEHAVIOR_SET: u32 = 0x14;
/// The `BFEntity` byte `stop` sets.
const ENTITY_STOPPED: u32 = 0xf9;

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn tile_pointers(count: usize) -> Vec<((u32, u32), u32)> {
    let world = globals().ztworldmgr();
    sample_tiles(count).into_iter().map(|tile| (tile, world.get_tile_ptr(tile.0, tile.1))).collect()
}

/// The cog goal's words, with heap pointers reduced to whether they are set.
fn cog_goal(unit: u32) -> Vec<u32> {
    (bfunit_offsets::COG_GOAL..bfunit_offsets::MOVE_MODE)
        .step_by(4)
        .filter(|&offset| offset != bfunit_offsets::COG_GOAL_OWNER)
        .map(|offset| get_from_memory::<u32>(unit + offset))
        // The game's heap starts around 8 MiB (above the 6.5 MiB image) and can reach above 2 GiB; the top 64 KiB is
        // left alone so that `-1` and its neighbours compare.
        .map(|word| if word > 0x0080_0000 && word < 0xFFFF_0000 { 1 } else { word })
        .collect()
}

/// Everything a tick method can change on a unit that two twins can be compared on.
#[derive(Debug, PartialEq)]
struct State {
    cog_goal: Vec<u32>,
    path: Vec<[i32; 3]>,
    destination: [i32; 3],
    position: [i32; 3],
    move_mode: u32,
    /// Moving, finished, cog-invalid and turning bytes.
    flags: [u8; 4],
    has_move_object: bool,
}

fn state(unit: u32) -> State {
    State {
        cog_goal: cog_goal(unit),
        path: TargetList::of_unit(unit).positions(),
        destination: get_from_memory(unit + bfunit_offsets::DESTINATION),
        position: get_from_memory(unit + POSITION),
        move_mode: get_from_memory(unit + bfunit_offsets::MOVE_MODE),
        flags: get_from_memory(unit + bfunit_offsets::MOVING),
        has_move_object: get_from_memory::<u32>(unit + bfunit_offsets::MOVE_OBJECT) != 0,
    }
}

fn push_path(unit: u32, nodes: i32) {
    for index in 0..nodes {
        unsafe { TargetList::of_unit(unit).push_back(&mut VanillaPool, [index, index + 1, 0]) };
    }
}

fn twins(ty: u32, tile: (u32, u32)) -> (u32, u32) {
    let (a, b) = (build_unit(ty), build_unit(ty));
    for unit in [a, b] {
        place_at(unit, tile);
    }
    (a, b)
}

fn destroy(pair: (u32, u32)) {
    destroy_unit(pair.0);
    destroy_unit(pair.1);
}

fn queue_call(unit: u32, name: &[u8]) {
    let words = unsafe { crate::bfentity::new_owned_name(name) };
    unsafe { crate::bfentity::set_pending_bs(unit, words, 1, 1) };
}

/// A name from the type's own ambient list, so a behavior set of that name exists.
fn ambient_name(ty: u32) -> Option<Vec<u8>> {
    let (begin, end): (u32, u32) = (get_from_memory(ty + 4), get_from_memory(ty + 8));
    (begin != end).then(|| crate::vanilla_string::object_bytes(begin + 8))
}

/// `BFUNIT_STOP_EVERYTHING_LIVE`: `stopEverything` with every argument combination, and `updateGoals`,
/// `updateSubGoals`, `invalidateTarget`, `abortGoal`, `goalSet` and `pickDest` over goals with and without a path.
pub(crate) fn run_bfunit_goal_methods_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_GOAL_METHODS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tile = sample_tiles(1)[0];
    for ty in types {
        for goal in [1i32, 0x1c, 0x69] {
            for nodes in [0, 3] {
                let setup = || {
                    let pair = twins(ty, tile);
                    for unit in [pair.0, pair.1] {
                        real::goal_set(unit, goal, 1);
                        push_path(unit, nodes);
                        save_to_memory(unit + bfunit_offsets::MOVING, 1u8);
                        queue_call(unit, b"queued");
                    }
                    pair
                };
                let label = format!("type {ty:#x} goal {goal:#x} nodes {nodes}");

                let pair = (twins(ty, tile), nodes);
                for unit in [pair.0 .0, pair.0 .1] {
                    push_path(unit, nodes);
                }
                real::goal_set(pair.0 .0, goal, 3);
                BFUnit(pair.0 .1).goal_set(goal, 3);
                compare(&mut failures, &format!("{label} goalSet"), state(pair.0 .0), state(pair.0 .1));
                destroy(pair.0);

                for bits in 0..8u8 {
                    let (clear_goal, idle, clear_queue) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
                    let (a, b) = setup();
                    with_rand_seed(7, || real::stop_everything(a, clear_goal, idle, clear_queue));
                    with_rand_seed(7, || BFUnit(b).stop_everything(clear_goal, idle, clear_queue));
                    let label = format!("{label} stopEverything {clear_goal} {idle} {clear_queue}");
                    compare(&mut failures, &label, state(a), state(b));
                    compare(&mut failures, &format!("{label} behavior set"), owned_ambient_state(a), owned_ambient_state(b));
                    destroy((a, b));

                    let (a, b) = setup();
                    with_rand_seed(7, || real_unit::stop_everything(a, clear_goal, idle, clear_queue));
                    with_rand_seed(7, || ZTUnit(b).stop_everything(clear_goal, idle, clear_queue));
                    compare(&mut failures, &format!("{label} ZTUnit"), state(a), state(b));
                    destroy((a, b));
                }

                type Method = (&'static str, fn(u32), fn(u32));
                let methods: [Method; 5] = [
                    ("updateGoals", real::update_goals, |unit| BFUnit(unit).update_goals()),
                    ("updateSubGoals", real::update_sub_goals, |unit| BFUnit(unit).update_sub_goals()),
                    ("invalidateTarget", real::invalidate_target, |unit| BFUnit(unit).invalidate_target()),
                    ("abortGoal", |unit| real::abort_goal(unit, 1), |unit| BFUnit(unit).abort_goal()),
                    (
                        "pickDest",
                        |unit| real::pick_dest(unit, unit + bfunit_offsets::DESTINATION),
                        |unit| BFUnit(unit).pick_dest(unit + bfunit_offsets::DESTINATION),
                    ),
                ];
                for (name, run_real, run_port) in methods {
                    let (a, b) = setup();
                    with_rand_seed(7, || run_real(a));
                    with_rand_seed(7, || run_port(b));
                    compare(&mut failures, &format!("{label} {name}"), state(a), state(b));
                    destroy((a, b));
                }
            }
        }
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_CHECK_DONE_LIVE`: `checkDone` and `checkDoneSub` with targets on and off the unit, under the idle goal and
/// another, in each movement mode.
pub(crate) fn run_bfunit_check_done_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_CHECK_DONE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tiles = tile_pointers(3);
    let none: [i32; 3] = get_from_memory(NO_POSITION);
    let (mut done, mut sub_done) = (0usize, 0usize);
    for ty in types {
        for &(from, own_tile) in &tiles {
            let own_position = [(from.0 * 64 + 32) as i32, (from.1 * 64 + 32) as i32, 0];
            for target in [own_position, [own_position[0] + 640, own_position[1], 0], none] {
                for goal in [1u32, 2] {
                    for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH, MOVE_MODE_3D_PATH] {
                        let (a, b) = twins(ty, from);
                        for unit in [a, b] {
                            save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
                            unsafe { COG_SET_TARGET_POS.hooked()((unit + bfunit_offsets::COG_GOAL) as *const u32, target.as_ptr()) };
                            save_to_memory(unit + bfunit_offsets::GOAL_ID, goal);
                            save_to_memory(unit + bfunit_offsets::COG_INVALID, 1u8);
                        }
                        let label = format!("type {ty:#x} {from:?} target {target:?} goal {goal} mode {mode}");
                        let (real_answer, port_answer) = (real::check_done(a), BFUnit(b).check_done());
                        compare(&mut failures, &format!("{label} checkDone"), real_answer, port_answer);
                        compare(&mut failures, &format!("{label} checkDone state"), state(a), state(b));
                        done += usize::from(real_answer);
                        destroy((a, b));
                    }
                }
            }
            for sub_tile in [own_tile, tiles[0].1.wrapping_add(0x8c), 0] {
                let (a, b) = twins(ty, from);
                for unit in [a, b] {
                    save_to_memory(unit + bfunit_offsets::COG_GOAL_SUB_TILE, sub_tile);
                }
                let label = format!("type {ty:#x} {from:?} sub tile {sub_tile:#x}");
                let (real_answer, port_answer) = (real::check_done_sub(a), BFUnit(b).check_done_sub());
                compare(&mut failures, &format!("{label} checkDoneSub"), real_answer, port_answer);
                compare(&mut failures, &format!("{label} checkDoneSub state"), state(a), state(b));
                sub_done += usize::from(real_answer);
                destroy((a, b));
            }
        }
    }
    if done == 0 || sub_done == 0 {
        failures.push(format!("no case was done: checkDone {done}, checkDoneSub {sub_done}"));
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_ARRIVAL_LIVE`: `intoNewTile` (including a tile flagged for 3D movement) and `reachedDestination`.
pub(crate) fn run_bfunit_arrival_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_ARRIVAL_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tiles = tile_pointers(5);
    for ty in types {
        for &(from, own_tile) in &tiles {
            let original: u8 = get_from_memory(own_tile + TILE_FLAGS);
            for flags in [original & !0x20, original | 0x20] {
                save_to_memory(own_tile + TILE_FLAGS, flags);
                for mode in [MOVE_MODE_FREE, MOVE_MODE_PATH, MOVE_MODE_3D_PATH] {
                    let (a, b) = twins(ty, from);
                    for unit in [a, b] {
                        save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
                    }
                    real::into_new_tile(a, 2);
                    BFUnit(b).into_new_tile(2);
                    compare(&mut failures, &format!("type {ty:#x} {from:?} flags {flags:#x} mode {mode} intoNewTile"), state(a), state(b));

                    save_to_memory(a + bfunit_offsets::MOVE_MODE, mode);
                    save_to_memory(b + bfunit_offsets::MOVE_MODE, mode);
                    let mut grid = [0i32; 3];
                    let result = unsafe { BFENTITY_GET_GRID_POS.hooked()(a as *const u32, grid.as_mut_ptr()) };
                    let here: [i32; 3] = get_from_memory(result as u32);
                    for [x, y, z] in [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 1]] {
                        let target = [here[0] + x, here[1] + y, here[2] + z];
                        compare(
                            &mut failures,
                            &format!("type {ty:#x} {from:?} mode {mode} reachedDestination {x} {y} {z}"),
                            real::reached_destination(a, target.as_ptr() as u32),
                            BFUnit(b).reached_destination(target.as_ptr() as u32),
                        );
                    }
                    destroy((a, b));
                }
            }
            save_to_memory(own_tile + TILE_FLAGS, original);
        }
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_DECIDE_LIVE`: `decide` and `decideSub` over goals, target tiles and paths.
pub(crate) fn run_bfunit_decide_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_DECIDE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(3);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tiles = tile_pointers(4);
    let (mut walked, mut started) = (0usize, 0usize);
    for &ty in &types {
        for &(from, own_tile) in &tiles {
            for goal in [1u32, 2] {
                for target_tile in [0u32, own_tile] {
                    for nodes in [0, 2] {
                        for seed in [3u32, 1234] {
                            for sub in [false, true] {
                                let (a, b) = twins(ty, from);
                                for unit in [a, b] {
                                    bind_behavior_set(unit + BEHAVIOR_SET, unit);
                                    save_to_memory(unit + bfunit_offsets::GOAL_ID, goal);
                                    let field = if sub { bfunit_offsets::COG_GOAL_SUB_TILE } else { bfunit_offsets::THOUGHT_STATE };
                                    save_to_memory(unit + field, target_tile);
                                    save_to_memory(unit + ENTITY_STOPPED, 1u8);
                                    save_to_memory(unit + bfunit_offsets::FINISHED, 0u8);
                                    push_path(unit, nodes);
                                }
                                let before: [i32; 3] = get_from_memory(a + bfunit_offsets::DESTINATION);
                                let label = format!("type {ty:#x} {from:?} goal {goal} tile {target_tile:#x} nodes {nodes} seed {seed} sub {sub}");
                                let real_answer = with_rand_seed(seed, || if sub { real::decide_sub(a) } else { real::decide(a) });
                                let port_answer = with_rand_seed(seed, || if sub { BFUnit(b).decide_sub() } else { BFUnit(b).decide() });
                                compare(&mut failures, &format!("{label} answer"), real_answer, port_answer);
                                compare(&mut failures, &format!("{label} state"), state(a), state(b));
                                compare(&mut failures, &format!("{label} behavior set"), owned_ambient_state(a), owned_ambient_state(b));
                                walked += usize::from(get_from_memory::<[i32; 3]>(a + bfunit_offsets::DESTINATION) != before);
                                started += usize::from(real_answer);
                                destroy((a, b));
                            }
                        }
                    }
                }
            }
        }
    }
    if walked == 0 || started == 0 {
        failures.push(format!("destinations picked: {walked}, movement sets started: {started}"));
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_MOVEMENT_TICK_LIVE`: `getNextPos` over near, far and overflowing destinations, and `updatePosition` of
/// moving twins.
pub(crate) fn run_bfunit_movement_tick_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_MOVEMENT_TICK_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tiles = tile_pointers(4);
    let mut moved = 0usize;
    for &ty in &types {
        let (a, b) = twins(ty, tiles[0].0);
        let offsets = [
            [0, 0, 0],
            [3, 4, 0],
            [-300, 400, 0],
            [641, -257, 96],
            [1, 1, 1],
            [0, 0, 500],
            [46_340, 0, 0],
            [46_341, 0, 0],
            [100_000, 70_000, 5],
            [-7, 0, 0],
        ];
        let here: [i32; 3] = get_from_memory(a + POSITION);
        for offset in offsets {
            let destination: [i32; 3] = std::array::from_fn(|axis| here[axis].wrapping_add(offset[axis]));
            for step in [0u32, 1, 5, 64, 500, 46_340, 50_000, u32::MAX] {
                for unit in [a, b] {
                    save_to_memory(unit + bfunit_offsets::DESTINATION, destination);
                }
                let (mut real_out, mut port_out) = ([0i32; 4], [0i32; 4]);
                real::get_next_pos(a, real_out.as_mut_ptr() as u32, real_out.as_mut_ptr() as u32 + 12, step);
                BFUnit(b).get_next_pos(port_out.as_mut_ptr() as u32, port_out.as_mut_ptr() as u32 + 12, step);
                compare(&mut failures, &format!("getNextPos {offset:?} step {step}"), real_out, port_out);
            }
        }
        destroy((a, b));

        // Walk a hand-built path one tile east at a time, so the move object progresses without a path search.
        for &(from, from_tile) in &tiles {
            let start: [i32; 3] = get_from_memory(from_tile + std::mem::offset_of!(crate::ztmapview::BFTile, pos) as u32);
            for length in [0i32, 1, 3] {
                for elapsed in [0u32, 16, 64, 1000] {
                    // One unit at a time, so each pole starts from the same state.
                    let run = |port: bool| {
                        let unit = build_unit(ty);
                        place_at(unit, from);
                        save_to_memory(unit + bfunit_offsets::SPEED, 40u32);
                        let end = [start[0] + length, start[1], start[2]];
                        BFUnit(unit).set_grid_dest(end.as_ptr() as u32);
                        for step in 1..=length {
                            unsafe { TargetList::of_unit(unit).push_back(&mut VanillaPool, [start[0] + step, start[1], start[2]]) };
                        }
                        save_to_memory(unit + bfunit_offsets::MOVING, 1u8);
                        let snapshots: Vec<(State, i32)> = with_rand_seed(9, || {
                            (0..4)
                                .map(|_| {
                                    if port {
                                        BFUnit(unit).update_position(elapsed);
                                    } else {
                                        real::update_position(unit, elapsed);
                                    }
                                    (state(unit), unsafe { BFENTITY_GET_TILE.hooked()(unit as *const u32) })
                                })
                                .collect()
                        });
                        unsafe { TargetList::of_unit(unit).clear(&mut VanillaPool) };
                        // Moving registers the unit on the tiles it enters.
                        for &(_, tile) in &snapshots {
                            if tile != 0 {
                                crate::vanilla_list::remove_matching(get_from_memory(tile as u32), unit);
                            }
                        }
                        destroy_unit(unit);
                        snapshots
                    };
                    let (real_run, port_run) = (run(false), run(true));
                    moved += usize::from(real_run.first().map(|first| first.0.position) != real_run.last().map(|last| last.0.position));
                    compare(&mut failures, &format!("type {ty:#x} {from:?} path {length} elapsed {elapsed} updatePosition"), real_run, port_run);
                }
            }
        }
    }
    if moved == 0 {
        failures.push("no unit moved".to_string());
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_PATHED_MOVEMENT_LIVE`: `updatePosition` of a unit walking a path `getPath` found. Vanilla is run twice
/// first, so a divergence between its own runs is told apart from one between vanilla and the port.
pub(crate) fn run_bfunit_pathed_movement_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_PATHED_MOVEMENT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tiles = tile_pointers(5);
    let (mut paths, mut moved) = (0usize, 0usize);
    for &ty in &types {
        for &(from, _) in &tiles {
            for &(to, to_tile) in &tiles {
                if from == to {
                    continue;
                }
                let grid: [i32; 3] = get_from_memory(to_tile + std::mem::offset_of!(crate::ztmapview::BFTile, pos) as u32);
                for elapsed in [16u32, 64] {
                    let run = |port: bool| {
                        flush_path_failure_cache();
                        let unit = build_unit(ty);
                        place_at(unit, from);
                        save_to_memory(unit + bfunit_offsets::SPEED, 400u32);
                        with_rand_seed(9, || {
                            let found = real_destinations::get_path(unit, grid.as_ptr() as u32, 0);
                            real_destinations::set_grid_dest(unit, grid.as_ptr() as u32);
                            save_to_memory(unit + bfunit_offsets::MOVING, 1u8);
                            let length = TargetList::of_unit(unit).positions().len();
                            let snapshots: Vec<(State, u32)> = (0..40)
                                .map(|_| {
                                    if port {
                                        BFUnit(unit).update_position(elapsed);
                                    } else {
                                        real::update_position(unit, elapsed);
                                    }
                                    (state(unit), unsafe { BFENTITY_GET_TILE.hooked()(unit as *const u32) } as u32)
                                })
                                .collect();
                            unsafe { TargetList::of_unit(unit).clear(&mut VanillaPool) };
                            for &(_, tile) in &snapshots {
                                if tile != 0 {
                                    crate::vanilla_list::remove_matching(get_from_memory(tile), unit);
                                }
                            }
                            destroy_unit(unit);
                            (found, length, snapshots)
                        })
                    };
                    let label = format!("type {ty:#x} {from:?} -> {to:?} elapsed {elapsed}");
                    let (first, second, port) = (run(false), run(false), run(true));
                    paths += usize::from(first.1 != 0);
                    moved += usize::from(first.2.first().map(|s| s.0.position) != first.2.last().map(|s| s.0.position));
                    for (what, other) in [("vanilla twice", &second), ("vanilla and port", &port)] {
                        if (first.0, first.1) != (other.0, other.1) {
                            failures.push(format!("{label} {what}: (found, path length) {:?} and {:?}", (first.0, first.1), (other.0, other.1)));
                        } else if let Some(step) = first.2.iter().zip(&other.2).position(|(x, y)| x != y) {
                            failures.push(format!("{label} {what}: update {step} {:?} and {:?}", first.2[step], other.2[step]));
                        }
                    }
                }
            }
        }
    }
    if paths == 0 || moved == 0 {
        failures.push(format!("paths found: {paths}, units that moved: {moved}"));
    }
    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}

/// The timings of `updatePosition` over `unit`, which runs vanilla movement, against `port_unit`, which
/// holds the same state; `rewind` undoes what a call changed, so every call does the same work.
fn time_update_position(label: &str, unit: u32, port_unit: u32, rewind: &dyn Fn(u32)) -> PoleTimes {
    use std::hint::black_box;

    const CALLS: usize = 10_000;
    let call = |unit: u32, run: fn(u32, u32)| {
        (0..CALLS).for_each(|_| {
            rewind(unit);
            run(black_box(unit), 16);
        })
    };
    let mut vanilla = || call(unit, real::update_position);
    let mut port = || call(port_unit, |unit, elapsed| BFUnit(unit).update_position(elapsed));
    let mut hooked = || call(port_unit, |unit, elapsed| unsafe { UPDATE_POSITION.hooked()(unit as *const u32, elapsed) });
    let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, CALLS);
    PoleTimes { label: label.to_string(), vanilla: times[0], port: times[1], hooked: times[2] }
}

/// `BFUNIT_TICK_PERF_LIVE`: the cost of `updatePosition` on a unit that is not moving, where the forwarding wrapper
/// is the largest share of the call, and on units moving within a tile in each mode.
pub(crate) fn run_bfunit_tick_perf_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_TICK_PERF_LIVE";
    if cfg!(debug_assertions) {
        write_success_line(failure_log, &format!("{test_name} (skipped: debug build)"));
        return false;
    }
    let types = live_animal_types(1);
    let Some(&ty) = types.first() else {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    };
    let tile = sample_tiles(1)[0];
    let tile_position: [i32; 3] = get_from_memory(globals().ztworldmgr().get_tile_ptr(tile.0, tile.1) + std::mem::offset_of!(crate::ztmapview::BFTile, pos) as u32);
    let mut results = Vec::new();
    for (label, mode) in [("idle", None), ("moving free", Some(MOVE_MODE_FREE)), ("moving path", Some(MOVE_MODE_PATH)), ("moving 3D", Some(MOVE_MODE_3D_PATH))] {
        let (a, b) = twins(ty, tile);
        for unit in [a, b] {
            if let Some(mode) = mode {
                save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
                // One unit of distance per call of 16 time units.
                save_to_memory(unit + bfunit_offsets::SPEED, 63u32);
                save_to_memory(unit + bfunit_offsets::MOVING, 1u8);
                save_to_memory(unit + POSITION + 8, tile_position[2] * 16);
                let here: [i32; 3] = get_from_memory(unit + POSITION);
                save_to_memory(unit + bfunit_offsets::DESTINATION, [here[0] + 2000, here[1], here[2]]);
                let next = [tile_position[0] + 1, tile_position[1], tile_position[2]];
                if mode == MOVE_MODE_PATH {
                    save_to_memory(unit + bfunit_offsets::DESTINATION, [next[0] * 64 + 32, next[1] * 64 + 32, next[2] * 16]);
                    unsafe { TargetList::of_unit(unit).push_back(&mut VanillaPool, tile_position) };
                }
                if mode != MOVE_MODE_FREE {
                    unsafe { TargetList::of_unit(unit).push_back(&mut VanillaPool, next) };
                }
            }
        }
        let start: [i32; 3] = get_from_memory(b + POSITION);
        // The first update builds the move object.
        real::update_position(a, 16);
        BFUnit(b).update_position(16);
        if mode.is_some() && get_from_memory::<[i32; 3]>(b + POSITION) == start {
            return finish_test(test_name, vec![format!("{label}: the unit did not move")], failure_log);
        }
        let rewind = |unit: u32| {
            save_to_memory(unit + POSITION, start);
            if mode == Some(MOVE_MODE_3D_PATH) {
                save_to_memory(get_from_memory::<u32>(unit + bfunit_offsets::MOVE_OBJECT) + move_offsets::COVERED, 0i32);
            }
        };
        results.push(time_update_position(&format!("updatePosition ({label} unit)"), a, b, &rewind));
        for unit in [a, b] {
            unsafe { TargetList::of_unit(unit).clear(&mut VanillaPool) };
            let on: i32 = unsafe { BFENTITY_GET_TILE.hooked()(unit as *const u32) };
            if on != 0 {
                crate::vanilla_list::remove_matching(get_from_memory(on as u32), unit);
            }
        }
        destroy((a, b));
    }
    let summary = results.iter().map(PoleTimes::summary).collect::<Vec<_>>().join("; ");
    if results.iter().any(|result| result.hooked / result.vanilla > PERF_FAIL_RATIO) {
        return finish_test(test_name, vec![format!("hooked is more than {PERF_FAIL_RATIO}x vanilla: {summary}")], failure_log);
    }
    write_success_line(failure_log, &format!("{test_name} ({summary})"));
    false
}

/// `BFUNIT_RUN_BEHAVIOR_SET_LIVE`: `runBehaviorSet` with nothing queued, with a queued call of the type's own ambient
/// set, and with a set that keeps running.
pub(crate) fn run_bfunit_run_behavior_set_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_RUN_BEHAVIOR_SET_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(4);
    if types.is_empty() {
        return finish_test(test_name, vec!["no animal in the live zoo".to_string()], failure_log);
    }
    let tile = sample_tiles(1)[0];
    let mut ran = 0usize;
    for ty in types {
        let Some(name) = ambient_name(ty) else { continue };
        for queued in [false, true] {
            for keeps_running in [0u8, 1] {
                for seed in [1u32, 99] {
                    let (a, b) = twins(ty, tile);
                    for unit in [a, b] {
                        save_to_memory(unit + 0x6d, keeps_running);
                        if queued {
                            queue_call(unit, &name);
                        }
                    }
                    let before = owned_ambient_state(a);
                    let label = format!("type {ty:#x} queued={queued} keeps={keeps_running} seed={seed}");
                    with_rand_seed(seed, || {
                        real::run_behavior_set(a);
                        real::run_behavior_set(a);
                    });
                    with_rand_seed(seed, || {
                        BFUnit(b).run_behavior_set();
                        BFUnit(b).run_behavior_set();
                    });
                    compare(&mut failures, &format!("{label} behavior set"), owned_ambient_state(a), owned_ambient_state(b));
                    compare(&mut failures, &format!("{label} state"), state(a), state(b));
                    ran += usize::from(owned_ambient_state(a) != before);
                    destroy((a, b));
                }
            }
        }
    }
    if ran == 0 {
        failures.push("no case changed a behavior set".to_string());
    }
    failures.truncate(30);
    finish_test(test_name, failures, failure_log)
}
