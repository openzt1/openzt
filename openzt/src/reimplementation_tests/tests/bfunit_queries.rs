//! `BFUnit` live comparison of the cost, validity and terrain queries and the animation getters against the real
//! bodies, on live units (production files `openzt/src/bfunit/{queries,animation}.rs`).

use std::collections::BTreeSet;

use openzt_detour::generated::{
    bfentity::GET_TILE as BFENTITY_GET_TILE,
    bfmap::GET_NEIGHBOR_0 as BFMAP_GET_NEIGHBOR,
    bftile::GET_CORNER_ELEVATION,
    bfunit::{GET_EDGE_COST, GET_TERRAIN_COST},
};

use crate::bfunit::{bfunit_offsets, live_support as bfunit_live_support, BFUnit};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::tests::ztkeeper::{median_ns_per_call, PoleTimes, PERF_FAIL_RATIO};
use crate::util::{get_from_memory, save_to_memory};
use crate::ztmegatilemgr::entity_type_matches;

const WORLD_MGR_RVA: u32 = 0x0023_8040;
const UNIT_TAG_RVA: u32 = 0x0023_86b0;
const UNIT_ENTITY_TYPE: u32 = 0x128;
const UNIT_ROTATION: u32 = 0x12c;
const UNIT_SNAP_TO_GROUND: u32 = 0x140;
const TILE_EDGES: u32 = 0x14;
const TILE_TERRAIN_FLAGS: u32 = 0x83;
const TILE_HABITAT_FLAGS: u32 = 0x85;
const MAX_MISMATCHES: usize = 25;

fn world_entities() -> impl Iterator<Item = u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0)
}

/// One live unit per distinct entity type, so every subclass's vtable overrides take part.
fn unit_per_type(limit: usize) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    world_entities()
        .filter(|&entity| unsafe { entity_type_matches(entity, UNIT_TAG_RVA) })
        .filter(|&entity| seen.insert(get_from_memory::<u32>(entity + UNIT_ENTITY_TYPE)))
        .take(limit)
        .collect()
}

fn map_dimensions() -> (u32, u32) {
    let world = globals().ztworldmgr();
    (world.map_x_size, world.map_y_size)
}

/// A spread of live tiles, plus up to `limit` tiles with something on an edge, water or a habitat flag, plus the
/// map's corners, where neighbours run out.
fn query_tiles(limit: usize) -> Vec<u32> {
    let world = globals().ztworldmgr();
    let (width, height) = map_dimensions();
    let all: Vec<u32> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| world.get_tile_ptr(x, y)).collect();
    let interesting = |&tile: &u32| {
        (0..4).any(|edge| get_from_memory::<u32>(tile + TILE_EDGES + edge * 4) != 0)
            || get_from_memory::<u8>(tile + TILE_HABITAT_FLAGS) != 0
            || get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & 3 != 0
    };
    let mut tiles: Vec<u32> = all.iter().copied().filter(interesting).step_by(3).take(limit).collect();
    tiles.extend(all.iter().copied().step_by((all.len() / limit).max(1)));
    for (x, y) in [(0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1)] {
        tiles.push(world.get_tile_ptr(x, y));
    }
    tiles
}

fn tile_of_unit(unit: u32) -> u32 {
    unsafe { BFENTITY_GET_TILE.hooked()(unit as *const u32) as u32 }
}

struct Mismatches {
    failures: Vec<String>,
    count: usize,
}

impl Mismatches {
    fn new() -> Self {
        Mismatches { failures: Vec::new(), count: 0 }
    }

    fn check<T: PartialEq + std::fmt::Debug>(&mut self, label: impl FnOnce() -> String, real: T, port: T) {
        if real != port {
            self.count += 1;
            if self.count <= MAX_MISMATCHES {
                self.failures.push(format!("{}: real {real:?}, port {port:?}", label()));
            }
        }
    }

    fn finish(mut self) -> Vec<String> {
        if self.count > MAX_MISMATCHES {
            self.failures.push(format!("{} mismatches in total", self.count));
        }
        self.failures
    }
}

/// Runs `call` with the tile's habitat-flag byte put back afterwards, since a guest's terrain cost writes it.
fn keeping_flags<R>(tile: u32, call: impl FnOnce() -> R) -> R {
    let flags: u8 = get_from_memory(tile + TILE_HABITAT_FLAGS);
    let result = call();
    save_to_memory(tile + TILE_HABITAT_FLAGS, flags);
    result
}

/// `BFUNIT_QUERIES_LIVE`: every cost, validity and terrain query against the real body, for one live unit of each
/// type over a spread of live tiles and the unit's own tile, in every direction, with the turn-cost and
/// ignore-blocking bytes both clear and set.
pub(crate) fn run_bfunit_queries_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use bfunit_live_support::real_queries as real;

    let test_name = "BFUNIT_QUERIES_LIVE";
    let units = unit_per_type(14);
    if units.is_empty() {
        return finish_test(test_name, vec!["the live world holds no unit".to_string()], failure_log);
    }
    let mut result = Mismatches::new();
    let tiles = query_tiles(220);
    let mut edge_costs = BTreeSet::new();
    let mut terrain_costs = BTreeSet::new();
    let map = (get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA) + 8) as *const u32;

    for &tile in &tiles {
        result.check(|| format!("isNonPathSteep {tile:#x}"), real::is_non_path_steep(tile), u32::from(BFUnit::is_non_path_steep(tile)));
    }

    for (index, &unit) in units.iter().enumerate() {
        let port = BFUnit(unit);
        let saved_flag: u8 = get_from_memory(unit + bfunit_offsets::TURN_COSTS_EXTRA);
        let saved_ignore: u8 = get_from_memory(unit + bfunit_offsets::IGNORES_BLOCKING);
        let saved_rotation: i32 = get_from_memory(unit + UNIT_ROTATION);
        let saved_snap: u8 = get_from_memory(unit + UNIT_SNAP_TO_GROUND);
        let label = |what: &str| format!("unit {index} {what}");

        for snap in [0u8, 1] {
            save_to_memory(unit + UNIT_SNAP_TO_GROUND, snap);
            result.check(|| label("isSnapToGround"), real::is_snap_to_ground(unit), u32::from(port.is_snap_to_ground()));
        }
        save_to_memory(unit + UNIT_SNAP_TO_GROUND, saved_snap);
        result.check(|| label("getMinHeight"), real::get_min_height(unit), port.get_min_height());
        result.check(|| label("getMaxHeight"), real::get_max_height(unit), port.get_max_height());
        result.check(|| label("getHeightAboveTerrain"), real::get_height_above_terrain(unit), port.get_height_above_terrain());

        let own = tile_of_unit(unit);
        let mut targets = tiles.clone();
        if own != 0 {
            targets.push(own);
        }
        for (turn_costs_extra, ignores, rotation) in [(0u8, 0u8, saved_rotation), (1, 1, 0), (1, 0, 3)] {
            save_to_memory(unit + bfunit_offsets::TURN_COSTS_EXTRA, turn_costs_extra);
            save_to_memory(unit + bfunit_offsets::IGNORES_BLOCKING, ignores);
            save_to_memory(unit + UNIT_ROTATION, rotation);
            // The modified states only differ on the unit's own tile and on blocked tiles, so they sample less.
            let stride = if turn_costs_extra == 0 { 1 } else { 9 };
            for tile in targets.iter().copied().step_by(stride).chain((own != 0).then_some(own)) {
                let label = |what: &str| format!("unit {index} tile {tile:#x} f{turn_costs_extra}{ignores} r{rotation} {what}");
                result.check(|| label("isSameTile"), real::is_same_tile(unit, tile), u8::from(port.is_same_tile(tile)));
                result.check(|| label("isMaxCostForAll"), real::is_max_cost_for_all(unit, tile), u32::from(port.is_max_cost_for_all(tile)));
                result.check(|| label("tileFilter"), real::tile_filter(unit, tile), port.tile_filter(tile));
                result.check(|| label("isBlocked"), real::is_blocked(unit, tile), u32::from(port.is_blocked(tile)));
                result.check(|| label("canIgnoreBlocking"), real::can_ignore_blocking(unit, tile), port.can_ignore_blocking(tile));
                result.check(|| label("getCost"), real::get_cost(unit, tile), port.get_cost(tile));
                let real_terrain = keeping_flags(tile, || real::get_terrain_cost(unit, tile));
                let port_terrain = keeping_flags(tile, || port.get_terrain_cost(tile));
                terrain_costs.insert(real_terrain);
                result.check(|| label("getTerrainCost"), real_terrain, port_terrain);
                for corner in [1, 7, 3, 5] {
                    let elevation = unsafe { GET_CORNER_ELEVATION.hooked()(tile as *const u32, corner) };
                    for height in [elevation - 1, elevation, elevation + 1] {
                        result.check(|| label("checkElevation"), real::check_elevation(unit, tile, 0, tile, height), port.check_elevation(tile, 0, tile, height));
                    }
                }
                for direction in (0..8u32).chain([u32::MAX]) {
                    let label = |what: &str| format!("unit {index} tile {tile:#x} f{turn_costs_extra}{ignores} r{rotation} d{} {what}", direction as i32);
                    if direction != u32::MAX {
                        result.check(|| label("cliffsOK"), real::cliffs_ok(unit, tile, direction), port.cliffs_ok(tile, direction));
                    }
                    let (mut real_a, mut real_b, mut port_a, mut port_b) = (7u8, 7u8, 7u8, 7u8);
                    let real_fences = real::fences_ok(unit, tile, direction, &mut real_a, &mut real_b);
                    let port_fences = u32::from(unsafe { port.fences_ok(tile, direction, &mut port_a, &mut port_b) });
                    result.check(|| label("fencesOK"), (real_fences & 0xff, real_a, real_b), (port_fences, port_a, port_b));

                    // Off the map there is no destination tile for `getPathCost`, and vanilla faults on the diagonal.
                    let neighbour = if direction == u32::MAX { tile } else { unsafe { BFMAP_GET_NEIGHBOR.hooked()(map, tile as *const u32, direction) } };
                    if neighbour == 0 {
                        continue;
                    }
                    let real_edge = keeping_flags(tile, || real::get_edge_cost(unit, tile, direction));
                    let port_edge = keeping_flags(tile, || port.get_edge_cost(tile, direction));
                    edge_costs.insert(real_edge);
                    result.check(|| label("getEdgeCost"), real_edge, port_edge);
                    let real_path = keeping_flags(neighbour, || real::get_path_cost(unit, tile, neighbour));
                    let port_path = keeping_flags(neighbour, || port.get_path_cost(tile, neighbour));
                    result.check(|| label("getPathCost"), real_path, port_path);
                }
            }
        }
        save_to_memory(unit + bfunit_offsets::TURN_COSTS_EXTRA, saved_flag);
        save_to_memory(unit + bfunit_offsets::IGNORES_BLOCKING, saved_ignore);
        save_to_memory(unit + UNIT_ROTATION, saved_rotation);
    }

    let mut failures = result.finish();
    // The fixture has to reach more than the open-ground answers for the comparison to mean anything.
    if edge_costs.len() < 3 || terrain_costs.len() < 3 {
        failures.push(format!("too few distinct costs: edge {edge_costs:?}, terrain {terrain_costs:?}"));
    }
    finish_test(test_name, failures, failure_log)
}

/// `BFUNIT_QUERIES_PERF_LIVE`: per-call time of the pathfinder's hot queries, release battery only. The real body
/// reaches its direct callees' ports, so the ratio covers each function's own work and its virtual calls.
pub(crate) fn run_bfunit_queries_perf_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use bfunit_live_support::real_queries as real;
    use std::hint::black_box;

    let test_name = "BFUNIT_QUERIES_PERF_LIVE";
    if cfg!(debug_assertions) {
        write_success_line(failure_log, &format!("{test_name} (skipped: debug build)"));
        return false;
    }
    let Some(&unit) = unit_per_type(1).first() else {
        return finish_test(test_name, vec!["the live world holds no unit".to_string()], failure_log);
    };
    let (width, height) = map_dimensions();
    let world = globals().ztworldmgr();
    let limit = 60.min(width - 1).min(height - 1);
    let tiles: Vec<u32> = (1..limit).flat_map(|y| (1..limit).map(move |x| (x, y))).map(|(x, y)| world.get_tile_ptr(x, y)).collect();
    let flags: Vec<u8> = tiles.iter().map(|&tile| get_from_memory(tile + TILE_HABITAT_FLAGS)).collect();
    let pairs: Vec<(u32, u32)> = tiles.iter().flat_map(|&tile| (0u32..8).map(move |direction| (tile, direction))).collect();
    let mut results: Vec<PoleTimes> = Vec::new();

    {
        let mut vanilla = || {
            for &tile in &tiles {
                black_box(real::get_terrain_cost(unit, black_box(tile)));
            }
        };
        let mut port = || {
            for &tile in &tiles {
                black_box(BFUnit(unit).get_terrain_cost(black_box(tile)));
            }
        };
        let mut hooked = || {
            for &tile in &tiles {
                black_box(unsafe { GET_TERRAIN_COST.hooked()(unit as *const u32, black_box(tile) as *const u32) });
            }
        };
        let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, tiles.len());
        results.push(PoleTimes { label: format!("getTerrainCost ({} tiles)", tiles.len()), vanilla: times[0], port: times[1], hooked: times[2] });
    }
    {
        let mut vanilla = || {
            for &(tile, direction) in &pairs {
                black_box(real::get_edge_cost(unit, black_box(tile), direction));
            }
        };
        let mut port = || {
            for &(tile, direction) in &pairs {
                black_box(BFUnit(unit).get_edge_cost(black_box(tile), direction));
            }
        };
        let mut hooked = || {
            for &(tile, direction) in &pairs {
                black_box(unsafe { GET_EDGE_COST.hooked()(unit as *const u32, black_box(tile) as *const u32, direction) });
            }
        };
        let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, pairs.len());
        results.push(PoleTimes { label: format!("getEdgeCost ({} tile/direction pairs)", pairs.len()), vanilla: times[0], port: times[1], hooked: times[2] });
    }
    for (&tile, &flags) in tiles.iter().zip(&flags) {
        save_to_memory(tile + TILE_HABITAT_FLAGS, flags);
    }

    let summary = results.iter().map(PoleTimes::summary).collect::<Vec<_>>().join("; ");
    if results.iter().any(|result| result.hooked / result.vanilla > PERF_FAIL_RATIO) {
        return finish_test(test_name, vec![format!("hooked is more than {PERF_FAIL_RATIO}x vanilla: {summary}")], failure_log);
    }
    write_success_line(failure_log, &format!("{test_name} ({summary})"));
    false
}

/// `BFUNIT_ANIM_GETTERS_LIVE`: the symbol, speed and animation getters and `setAnimSpeed` against the real bodies on
/// one live unit of each type.
pub(crate) fn run_bfunit_anim_getters_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use bfunit_live_support::real_animation as real;

    let test_name = "BFUNIT_ANIM_GETTERS_LIVE";
    let units = unit_per_type(40);
    if units.is_empty() {
        return finish_test(test_name, vec!["the live world holds no unit".to_string()], failure_log);
    }
    let mut result = Mismatches::new();
    let mut found = 0usize;
    for (index, &unit) in units.iter().enumerate() {
        let port = BFUnit(unit);
        let label = |what: &str| format!("unit {index} {what}");
        result.check(|| label("getIdleAnimSymbol"), real::get_idle_anim_symbol(unit), port.get_idle_anim_symbol());
        result.check(|| label("getSlowAnimSymbol"), real::get_slow_anim_symbol(unit), port.get_slow_anim_symbol());
        result.check(|| label("getMediumAnimSymbol"), real::get_medium_anim_symbol(unit), port.get_medium_anim_symbol());
        result.check(|| label("getFastAnimSymbol"), real::get_fast_anim_symbol(unit), port.get_fast_anim_symbol());
        result.check(|| label("getSlowAnimSpeed"), real::get_slow_anim_speed(unit), port.get_slow_anim_speed());
        result.check(|| label("getMediumAnimSpeed"), real::get_medium_anim_speed(unit), port.get_medium_anim_speed());
        result.check(|| label("getFastAnimSpeed"), real::get_fast_anim_speed(unit), port.get_fast_anim_speed());
        for force in [false, true] {
            let real_anim = real::get_idle_anim(unit, force);
            result.check(|| label("getIdleAnim"), real_anim, port.get_idle_anim(force));
            found += usize::from(real_anim != 0);
        }
        result.check(|| label("getIconAnim"), real::get_icon_anim(unit), port.get_icon_anim());
        result.check(|| label("getMoveAnim"), real::get_move_anim(unit), port.get_move_anim());
        for symbol in [port.get_idle_anim_symbol(), port.get_fast_anim_symbol()] {
            let name: u32 = get_from_memory(symbol);
            if name != 0 && name != get_from_memory::<u32>(symbol + 4) {
                // `getMoveAnim(name)` takes the string object `findAnim` reads.
                result.check(|| label("getMoveAnim(name)"), real::find_move_anim(unit, symbol), port.find_move_anim(symbol));
            }
        }
        let saved: u16 = get_from_memory(unit + bfunit_offsets::ANIM_SPEED_PERCENT);
        for percent in [0u16, 100, 0xfffe] {
            real::set_anim_speed(unit, percent);
            let real_value: u16 = get_from_memory(unit + bfunit_offsets::ANIM_SPEED_PERCENT);
            save_to_memory(unit + bfunit_offsets::ANIM_SPEED_PERCENT, !percent);
            port.set_anim_speed(percent);
            result.check(|| label("setAnimSpeed"), real_value, get_from_memory::<u16>(unit + bfunit_offsets::ANIM_SPEED_PERCENT));
        }
        save_to_memory(unit + bfunit_offsets::ANIM_SPEED_PERCENT, saved);
    }
    let mut failures = result.finish();
    if found == 0 {
        failures.push("no unit had an idle animation".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
