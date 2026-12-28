//! Compares `ZTScenery` (production file `openzt/src/ztscenery.rs`) against vanilla. The "real" pole runs the pre-detour
//! body through `ztscenery::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTSCENERY_DETOURS_ENABLED`: every detour is installed.
//! - `ZTSCENERY_FAKE`: the constructor, the type readers, `setAmountFoodUnitsDelta`, `setFoodUnits` on a non-poo type and
//!   `checkDeadState` on a type that is not a scenery type, over standalone entities with a fake type.
//! - `ZTSCENERY_LIVE`: the readers, `getHabitat`/`getTank`, `checkDeadState`, `getGawkTile` (with the game RNG pinned) and
//!   `save`'s bytes over the live world's scenery entities.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::io::Write;

use openzt_detour::generated::ztscenery::{
    CHECK_DEAD_STATE, CONSTRUCTOR, FORCE_IDLE_ANIM, LOAD, GET_ESTHETIC_BONUS, GET_GAWK_TILE, GET_HABITAT, GET_HEIGHT, GET_SELL_PRICE, GET_TANK, IS_SELECTABLE, SAVE, SET_AMOUNT_FOOD_UNITS_DELTA, SET_FOOD_UNITS,
};
use tracing::error;

use openzt_detour::generated::ztscenerytype::INIT_STATUS_VARS;

use super::bfentity_lifecycle::color_type;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off, write_battery_marker, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory};
use crate::ztmegatilemgr::entity_type_matches;
use crate::ztscenery::{live_support as ztscenery_live_support, test_real as real, ZTSCENERY_SIZE};

const GAME_RNG: u32 = 0x0063_8060;
const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const MAX_FAILURES: usize = 40;

pub(crate) fn run_ztscenery_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztscenery_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

extern "thiscall" fn fake_is_cast_class(_this: u32, _tag: u32) -> u32 {
    0
}

extern "thiscall" fn fake_purchase_cost(_this: u32) -> f32 {
    12.5
}

/// A fake type: `isCastClass` says no, the purchase cost is `12.5`, `+0x118` holds the initial food units and `+0xa4` a
/// string object for `name`.
fn build_type(seed: u32, name: &'static [u8]) -> u32 {
    let mut vtable = vec![0u32; 0x80];
    vtable[0x1c / 4] = fake_is_cast_class as *const () as usize as u32;
    vtable[0xa4 / 4] = fake_purchase_cost as *const () as usize as u32;
    let vtable = Box::leak(vtable.into_boxed_slice()).as_ptr() as u32;
    let mut words = FakeObject::<class::AnyEntityType>::new();
    words[0] = vtable;
    words[0x118 / 4] = seed;
    words[0xa4 / 4] = name.as_ptr() as u32;
    words[0xa8 / 4] = name.as_ptr() as u32 + name.len() as u32;
    words[0x64 / 4] = 33 + seed;
    words[0x124 / 4] = 77 + seed;
    let type_object = words.leak();
    unsafe { ((type_object + 0x128) as *mut u8).write((seed & 1) as u8) };
    type_object
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// `ZTSCENERY_FAKE`.
pub(crate) fn run_ztscenery_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let words = |entity: u32, offsets: &[u32]| -> Vec<u32> { offsets.iter().map(|offset| get_from_memory::<u32>(entity + offset)).collect() };

    for seed in [0u32, 1, 7] {
        let entity_type = build_type(seed, b"rock");
        let alloc = || Box::leak(vec![0xcdcd_cdcdu32; ZTSCENERY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
        let (r, p) = (alloc(), alloc());
        real::constructor(r, entity_type);
        unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type as i32) };
        // The vtable, the scalar block, the type and the food units.
        let scalars: Vec<u32> = std::iter::once(0).chain((0x114..0x158).step_by(4)).chain([0x13c]).collect();
        compare(&mut failures, &format!("seed {seed} constructor"), words(r, &scalars), words(p, &scalars));

        let this = p as *const std::ffi::c_void;
        for dead in [0u8, 1] {
            unsafe { ((r + 0x11) as *mut u8).write(dead) };
            unsafe { ((p + 0x11) as *mut u8).write(dead) };
            compare(&mut failures, &format!("seed {seed} dead {dead} getHeight"), real::get_height(r), unsafe { GET_HEIGHT.hooked()(this) });
        }
        compare(&mut failures, &format!("seed {seed} isSelectable"), real::is_selectable(r), unsafe { IS_SELECTABLE.hooked()(this) });
        compare(&mut failures, &format!("seed {seed} getSellPrice"), real::get_sell_price(r).to_bits(), unsafe { GET_SELL_PRICE.hooked()(this) }.to_bits());
        compare(&mut failures, &format!("seed {seed} checkDeadState"), real::check_dead_state(r), unsafe { CHECK_DEAD_STATE.hooked()(this) });

        for delta in [3, -1, -50, 0, i32::MAX, i32::MIN] {
            real::set_amount_food_units_delta(r, delta);
            unsafe { SET_AMOUNT_FOOD_UNITS_DELTA.hooked()(p as *const u32, delta) };
            compare(&mut failures, &format!("seed {seed} delta {delta}"), get_from_memory::<u32>(r + 0x154), get_from_memory::<u32>(p + 0x154));
        }
        for units in [0, 1, 2, 5, -4] {
            real::set_food_units(r, units);
            unsafe { SET_FOOD_UNITS.hooked()(this, units) };
            compare(&mut failures, &format!("seed {seed} setFoodUnits {units}"), get_from_memory::<u32>(r + 0x154), get_from_memory::<u32>(p + 0x154));
        }

        // A transient type saves nothing.
        unsafe { ((entity_type + 0x6d) as *mut u8).write(1) };
        io_redirect::begin_capture();
        let real_ok = real::save(r, std::ptr::null());
        let real_bytes = io_redirect::end_capture();
        io_redirect::begin_capture();
        let port_ok = unsafe { SAVE.hooked()(this, std::ptr::null()) };
        let port_bytes = io_redirect::end_capture();
        compare(&mut failures, &format!("seed {seed} transient save"), (real_ok, real_bytes), (port_ok, port_bytes));
    }

    finish_test(test_name, failures, failure_log)
}

fn world_scenery() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && get_from_memory::<u32>(entity + 0x128) != 0 && unsafe { entity_type_matches(entity, SCENERY_TAG_RVA) })
        .collect()
}

/// `ZTSCENERY_LIVE`.
pub(crate) fn run_ztscenery_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = world_scenery();
    if entities.is_empty() {
        failures.push("no live scenery".to_string());
    }
    let base = get_module_base("zoo.exe") as u32;
    let _ = base;
    let (mut with_tank, mut with_habitat, mut dead, mut gawk) = (0, 0, 0, 0);

    for entity in entities.into_iter().take(600) {
        let label = format!("entity {entity:#x}");
        let this = entity as *const std::ffi::c_void;
        compare(&mut failures, &format!("{label} getHeight"), real::get_height(entity), unsafe { GET_HEIGHT.hooked()(this) });
        compare(&mut failures, &format!("{label} isSelectable"), real::is_selectable(entity), unsafe { IS_SELECTABLE.hooked()(this) });
        compare(&mut failures, &format!("{label} getSellPrice"), real::get_sell_price(entity).to_bits(), unsafe { GET_SELL_PRICE.hooked()(this) }.to_bits());
        let (real_habitat, port_habitat) = (real::get_habitat(entity), unsafe { GET_HABITAT.hooked()(this) });
        compare(&mut failures, &format!("{label} getHabitat"), real_habitat, port_habitat);
        let (real_tank, port_tank) = (real::get_tank(entity), unsafe { GET_TANK.hooked()(this) } as u32);
        compare(&mut failures, &format!("{label} getTank"), real_tank, port_tank);
        let (real_dead, port_dead) = (real::check_dead_state(entity), unsafe { CHECK_DEAD_STATE.hooked()(this) });
        compare(&mut failures, &format!("{label} checkDeadState"), real_dead, port_dead);
        // The four esthetic categories the megatile recalculation reads, plus ids outside that range.
        for category in [0x251f, 0x2520, 0x2521, 0x2522, 0, 1, 0x2523] {
            compare(&mut failures, &format!("{label} getEstheticBonus {category:#x}"), real::get_esthetic_bonus(entity, category), unsafe { GET_ESTHETIC_BONUS.hooked()(this, category as i32) });
        }
        // `forceIdleAnim` only acts on an entity showing its dead animation. Both poles must leave every other entity untouched.
        if get_from_memory::<u8>(entity + 0x11) == 0 {
            let snapshot = || unsafe { std::slice::from_raw_parts(entity as *const u8, ZTSCENERY_SIZE) }.to_vec();
            let before = snapshot();
            real::force_idle_anim(entity);
            let after_real = snapshot();
            unsafe { FORCE_IDLE_ANIM.hooked()(entity as *const u32) };
            compare(&mut failures, &format!("{label} forceIdleAnim on a live entity"), (before == after_real, before == snapshot()), (true, true));
        }
        with_habitat += usize::from(real_habitat != 0);
        with_tank += usize::from(real_tank != 0);
        dead += usize::from(real_dead);

        if get_from_memory::<u32>(entity + 0x128) != 0 {
            // `getGawkTile` is only defined for an entity that stands on a tile.
            let tile = unsafe { openzt_detour::generated::bfentity::GET_TILE.hooked()(entity as *const u32) };
            if tile != 0 {
                let seed = 0x1357_9bdfu32 ^ entity;
                save_to_memory(GAME_RNG, seed);
                let real_tile = real::get_gawk_tile(entity);
                let real_rng = get_from_memory::<u32>(GAME_RNG);
                save_to_memory(GAME_RNG, seed);
                let port_tile = unsafe { GET_GAWK_TILE.hooked()(this) } as u32;
                compare(&mut failures, &format!("{label} getGawkTile"), (real_tile, real_rng), (port_tile, get_from_memory::<u32>(GAME_RNG)));
                gawk += usize::from(real_tile != 0);
            }
        }

        io_redirect::begin_capture();
        let real_ok = real::save(entity, std::ptr::null());
        let real_bytes = io_redirect::end_capture();
        io_redirect::begin_capture();
        let port_ok = unsafe { SAVE.hooked()(this, std::ptr::null()) };
        let port_bytes = io_redirect::end_capture();
        compare(&mut failures, &format!("{label} save"), (real_ok, real_bytes), (port_ok, port_bytes));
    }
    if gawk == 0 {
        failures.push("no entity had a gawk tile".to_string());
    }
    tracing::info!("{test_name}: habitats={with_habitat} tanks={with_tank} dead={dead} gawk={gawk}");
    finish_test(test_name, failures, failure_log)
}

fn is_food_type(entity_type: u32) -> bool {
    let vtable: u32 = get_from_memory(entity_type);
    let check: extern "thiscall" fn(u32, u32) -> bool = unsafe { std::mem::transmute(get_from_memory::<u32>(vtable + 0x1c) as usize) };
    check(entity_type, get_module_base("zoo.exe") as u32 + 0x0023_86c0)
}

/// Regression: `ZTScenery::load` must keep the saved food units of every food type. The class-string constant it compares
/// against was once one byte early (an empty string), so every pile loaded from a save came back empty and no animal
/// could find food.
pub(crate) fn run_ztscenery_load_keeps_food_units_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_LOAD_KEEPS_FOOD_UNITS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let mut food_types = 0;
    let world = globals().ztworldmgr();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 || !is_food_type(entity_type) {
            continue;
        }
        food_types += 1;
        if !unsafe { crate::ztscenery::keeps_food_units_on_load(entity_type) } {
            failures.push(format!("food type {entity_type:#x} would have its units reset on load"));
        }
    }
    if food_types == 0 {
        failures.push("no live food types".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

extern "thiscall" fn fake_class_food(_this: u32) -> u32 {
    *FOOD_CLASS.get_or_init(|| string_object(b"food"))
}

extern "thiscall" fn fake_class_other(_this: u32) -> u32 {
    *OTHER_CLASS.get_or_init(|| string_object(b"rock"))
}

static FOOD_CLASS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
static OTHER_CLASS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

/// A leaked vanilla-shaped string object (`begin`, `end`) over `text`.
fn string_object(text: &'static [u8]) -> u32 {
    let words = Box::leak(Box::new([text.as_ptr() as u32, text.as_ptr() as u32 + text.len() as u32, 0u32]));
    words.as_ptr() as u32
}

/// A fake type whose class string (vtable `+0x14`) is `food` or `rock`, optionally transient.
fn build_load_type(seed: u32, food_class: bool, transient: bool) -> u32 {
    let entity_type = build_type(seed, b"rock");
    let vtable: u32 = get_from_memory(entity_type);
    let class_fn: extern "thiscall" fn(u32) -> u32 = if food_class { fake_class_food } else { fake_class_other };
    save_to_memory(vtable + 0x14, class_fn as usize as u32);
    unsafe { ((entity_type + 0x6d) as *mut u8).write(u8::from(transient)) };
    entity_type
}

/// The first live type named like dino poo, whose name routes `load` through the animation and rename path.
fn live_poo_type() -> Option<u32> {
    live_poo_types().first().copied()
}

/// Every live type named like dino poo.
fn live_poo_types() -> Vec<u32> {
    let base = get_module_base("zoo.exe") as u32;
    let names = [crate::vanilla_string::c_string_bytes(base + 0x0023_8830), crate::vanilla_string::c_string_bytes(base + 0x0023_8838)];
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity_type| entity_type != 0 && names.contains(&crate::vanilla_string::object_bytes(entity_type + 0xa4)))
        .collect()
}

/// `ZTSCENERY_LOAD_VERSIONS`: `load` over versions 9, 10, `0x5d` and `0x5e`, crossed with a food type, a plain type, a
/// transient type and (when the zoo has one) a dino-poo type, and over an exact, a short and an empty stream. Compares the
/// result, the bytes consumed and the scalar state, including the food-unit word. Nothing touches the live zoo.
pub(crate) fn run_ztscenery_load_versions_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_LOAD_VERSIONS";
    let mut failures: Vec<String> = Vec::new();
    let alloc = || Box::leak(vec![0xcdcd_cdcdu32; ZTSCENERY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    // `+0x124` (entity id counter) and `+0x148` (AI time slot) are assigned by the constructor, one more per entity built.
    let scalars: Vec<u32> = std::iter::once(0).chain((0x114..0x158).step_by(4)).filter(|&offset| offset != 0x124 && offset != 0x148).collect();

    // A real save of a plain entity holding three food units supplies the stream.
    let source_type = build_load_type(2, false, false);
    let source = alloc();
    real::constructor(source, source_type);
    save_to_memory(source + 0x154, 3u32);
    io_redirect::begin_capture();
    let saved = real::save(source, std::ptr::null());
    let stream = io_redirect::end_capture();
    if !saved || stream.len() < 8 {
        failures.push(format!("source save gave {} bytes, ok {saved}", stream.len()));
        return finish_test(test_name, failures, failure_log);
    }

    let mut kinds: Vec<(&str, u32)> = vec![
        ("food", build_load_type(4, true, false)),
        ("plain", build_load_type(6, false, false)),
        ("transient", build_load_type(8, false, true)),
    ];
    match live_poo_type() {
        Some(poo) => kinds.push(("poo", poo)),
        None => tracing::info!("{test_name}: no live dino-poo type; that case is skipped"),
    }
    let mut cases = 0;
    for (kind, entity_type) in kinds {
        for version in [9u32, 10, 0x5d, 0x5e] {
            for length in [stream.len(), stream.len() - 1, 4, 0] {
                let (r, p) = (alloc(), alloc());
                real::constructor(r, entity_type);
                unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type as i32) };
                for entity in [r, p] {
                    save_to_memory(entity + 0x154, 0x77u32);
                }
                let label = format!("{kind} version {version:#x} length {length}");
                io_redirect::begin_replay(stream[..length].to_vec());
                let real_ok = real::load(r, std::ptr::null(), version);
                let real_used = io_redirect::replay_position();
                io_redirect::end_replay();
                io_redirect::begin_replay(stream[..length].to_vec());
                let port_ok = unsafe { LOAD.hooked()(p as *const std::ffi::c_void, std::ptr::null(), version) };
                let port_used = io_redirect::replay_position();
                io_redirect::end_replay();
                compare(&mut failures, &format!("{label} result"), real_ok, port_ok);
                compare(&mut failures, &format!("{label} bytes consumed"), real_used, port_used);
                compare(&mut failures, &format!("{label} food units"), get_from_memory::<u32>(r + 0x154), get_from_memory::<u32>(p + 0x154));
                compare(&mut failures, &format!("{label} state"), words(r, &scalars), words(p, &scalars));
                cases += 1;
            }
        }
    }
    tracing::info!("{test_name}: {cases} cases");
    finish_test(test_name, failures, failure_log)
}

fn words(entity: u32, offsets: &[u32]) -> Vec<u32> {
    offsets.iter().map(|offset| get_from_memory::<u32>(entity + offset)).collect()
}

const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const TILE_SIZE: u32 = 0x8c;
const TYPE_HAS_TRICKS: u32 = 0x6f;
const TYPE_GAWK_VALUE: u32 = 0x120;
const HABITAT_MGR_SNAPSHOT_BYTES: u32 = 0x100;

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

/// A word that points into committed memory is per-run state (a heap address); it reads as a marker. A one-past-the-end
/// pointer (a string's capacity word) lands on the next page when its buffer ends at a page boundary, and that page may be
/// uncommitted, so the byte before the value is checked as well.
fn masked(value: u32) -> u32 {
    if super::load_equivalence::points_into_memory(value) || (value > 0x10000 && super::load_equivalence::points_into_memory(value - 1)) {
        0xaaaa_aaaa
    } else {
        value
    }
}

fn entity_count(tile: u32) -> u32 {
    let head = word(tile);
    let (mut node, mut count) = (word(head), 0);
    while node != head && count < 1000 {
        node = word(node);
        count += 1;
    }
    count
}

/// The gawk list's entity words, with `this` shown as `1`.
fn gawk_list(this: u32) -> Vec<u32> {
    crate::ztworld::mgr::stores::gawk_scenery::snapshot()
        .into_iter()
        .map(|v| if v == this { 1 } else { v })
        .collect()
}

/// Everything a map-path call can change that the test can read: the tiles around `tile`, the gawk list, the habitat
/// manager's leading bytes and the game RNG.
#[derive(PartialEq, Debug, Clone)]
struct MapState {
    tiles: Vec<u32>,
    gawk: Vec<u32>,
    habitat_manager: Vec<u32>,
    rng: u32,
}

fn map_state(map: u32, tile_x: i32, tile_y: i32, this: u32) -> MapState {
    let mut tiles = Vec::new();
    for dy in -3..=3 {
        for dx in -3..=3 {
            let tile = crate::bfentity::geometry::tile_at(map, tile_x + dx, tile_y + dy);
            if tile == 0 {
                continue;
            }
            tiles.push(entity_count(tile));
            tiles.extend((4..TILE_SIZE).step_by(4).map(|offset| masked(word(tile + offset))));
        }
    }
    let manager = crate::globals::globals().zthabitatmgr_ptr() as u32;
    MapState {
        tiles,
        gawk: gawk_list(this),
        habitat_manager: (0..HABITAT_MGR_SNAPSHOT_BYTES).step_by(4).map(|offset| masked(word(manager + offset))).collect(),
        rng: word(GAME_RNG),
    }
}

/// Compares two word vectors and reports only the differing indices.
fn compare_words(failures: &mut Vec<String>, label: &str, a: &[u32], b: &[u32]) {
    if a == b || failures.len() >= MAX_FAILURES {
        return;
    }
    let diffs: Vec<String> = (0..a.len().max(b.len())).filter(|&i| a.get(i) != b.get(i)).take(8).map(|i| format!("[{i}] {:?} vs {:?}", a.get(i), b.get(i))).collect();
    failures.push(format!("{label}: {} words (lengths {} {}); {}", (0..a.len().max(b.len())).filter(|&i| a.get(i) != b.get(i)).count(), a.len(), b.len(), diffs.join(", ")));
}

fn compare_state(failures: &mut Vec<String>, label: &str, a: &MapState, b: &MapState) {
    compare_words(failures, &format!("{label} tiles"), &a.tiles, &b.tiles);
    compare_words(failures, &format!("{label} gawk"), &a.gawk, &b.gawk);
    compare_words(failures, &format!("{label} habitat manager"), &a.habitat_manager, &b.habitat_manager);
    compare(failures, &format!("{label} rng"), a.rng, b.rng);
}

fn entity_scalars(entity: u32) -> Vec<u32> {
    // `+0x124` (entity id) and `+0x148` (AI time slot) advance per construction. Only the low byte of `+0x144` (the dither
    // flag) is meaningful: the three bytes after it are padding, and stale heap there can make the dword look like a pointer.
    (0x114..0x158)
        .step_by(4)
        .filter(|&offset| offset != 0x124 && offset != 0x148)
        .map(|offset| if offset == 0x144 { word(entity + offset) & 0xff } else { masked(word(entity + offset)) })
        .collect()
}

fn tile_xy(map: u32, tile: u32) -> (i32, i32) {
    let index = (tile - word(map + 0x38)) / TILE_SIZE;
    let width = word(map + MAP_WIDTH);
    ((index % width) as i32, (index / width) as i32)
}

/// `ZTSCENERY_MAP_LIVE`: `addToMap`, `removeFromMap`, `init` and `validatePosition` on throwaway entities placed on empty
/// land and tank tiles, in four pole orders (real/real, port/port, real/port, port/real). The first order is the reference;
/// every later one must leave the same tiles, gawk list, habitat manager bytes and RNG, and removal must restore the state
/// from before the add. The throwaway entities are leaked and never stay on the map.
pub(crate) fn run_ztscenery_map_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztscenery::{ADD_TO_MAP, INIT, REMOVE_FROM_MAP, VALIDATE_POSITION};
    let test_name = "ZTSCENERY_MAP_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = crate::bfentity::geometry::world_map() else {
        failures.push("no world map".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    // Live types without tricks, one with a gawk value and one without (a few more of each for variety).
    let mut gawk_types: Vec<u32> = Vec::new();
    let mut plain_types: Vec<u32> = Vec::new();
    for entity in world_scenery() {
        let entity_type = word(entity + 0x128);
        if entity_type == 0 || get_from_memory::<u8>(entity_type + TYPE_HAS_TRICKS) != 0 {
            continue;
        }
        let list = if word(entity_type + TYPE_GAWK_VALUE) as i32 > 0 { &mut gawk_types } else { &mut plain_types };
        if !list.contains(&entity_type) && list.len() < 2 {
            list.push(entity_type);
        }
    }
    let types: Vec<u32> = gawk_types.iter().chain(&plain_types).copied().collect();
    if gawk_types.is_empty() || plain_types.is_empty() {
        failures.push(format!("live types: {} with a gawk value, {} without", gawk_types.len(), plain_types.len()));
    }

    let (width, height) = (word(map + MAP_WIDTH) as i32, word(map + MAP_HEIGHT) as i32);
    let empty_tiles: Vec<u32> = (0..width * height)
        .map(|index| crate::bfentity::geometry::tile_at(map, index % width, index / width))
        .filter(|&tile| tile != 0 && entity_count(tile) == 0)
        .collect();
    let tank_tiles: Vec<u32> = empty_tiles.iter().copied().filter(|&tile| crate::ztscenery::get_tank_of_tile(tile) != 0).step_by(37).take(4).collect();
    let land_tiles: Vec<u32> = empty_tiles.iter().copied().filter(|&tile| crate::ztscenery::get_tank_of_tile(tile) == 0).step_by(211).take(6).collect();
    if tank_tiles.is_empty() {
        tracing::info!("{test_name}: no empty tank tile; the tank case is skipped");
    }

    let alloc = || Box::leak(vec![0xcdcd_cdcdu32; ZTSCENERY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    let (mut placed, mut refused, mut gawk_changed) = (0, 0, 0);
    for &entity_type in &types {
        for (kind, tiles) in [("land", &land_tiles), ("tank", &tank_tiles)] {
            for &tile in tiles {
                let (tile_x, tile_y) = tile_xy(map, tile);
                let mut reference: Option<(MapState, MapState, Vec<u32>, bool)> = None;
                for (add_real, remove_real) in [(true, true), (false, false), (true, false), (false, true)] {
                    let label = format!("type {entity_type:#x} {kind} tile ({tile_x},{tile_y}) add {} remove {}", if add_real { "real" } else { "port" }, if remove_real { "real" } else { "port" });
                    let entity = alloc();
                    real::constructor(entity, entity_type);
                    save_to_memory(entity + 0x114, (tile_x * 64 + 32) as u32);
                    save_to_memory(entity + 0x118, (tile_y * 64 + 32) as u32);
                    save_to_memory(entity + 0x11c, 0u32);
                    // `init` on the unplaced entity.
                    if add_real {
                        real::init(entity);
                    } else {
                        unsafe { INIT.hooked()(entity as *const std::ffi::c_void, 0) };
                    }
                    let before = map_state(map, tile_x, tile_y, entity);
                    save_to_memory(GAME_RNG, 0x2468_ace1u32);
                    let added = if add_real { real::add_to_map(entity) } else { unsafe { ADD_TO_MAP.hooked()(entity as *const u32) } };
                    let after_add = map_state(map, tile_x, tile_y, entity);
                    let mut scalars = entity_scalars(entity);
                    if added {
                        placed += 1;
                        // `validatePosition` with and without snapping, on the placed entity.
                        for snap in [false, true] {
                            if add_real {
                                real::validate_position(entity, snap);
                            } else {
                                unsafe { VALIDATE_POSITION.hooked()(entity as *const std::ffi::c_void, i8::from(snap)) };
                            }
                            scalars.extend(entity_scalars(entity));
                        }
                        if remove_real {
                            real::remove_from_map(entity, false);
                        } else {
                            unsafe { REMOVE_FROM_MAP.hooked()(entity as *const std::ffi::c_void, 0) };
                        }
                    } else {
                        refused += 1;
                    }
                    let after_remove = map_state(map, tile_x, tile_y, entity);
                    gawk_changed += usize::from(after_add.gawk != before.gawk);
                    // A tank tile's characteristics are recomputed lazily, so only a land tile returns to its old words (vanilla
                    // included); every pole order must still agree with the reference.
                    if added && kind == "land" {
                        // Removal restores everything except the RNG (placement may draw from it) and heap-pointer words.
                        compare_words(&mut failures, &format!("{label} removal restores tiles"), &before.tiles, &after_remove.tiles);
                        compare_words(&mut failures, &format!("{label} removal restores gawk list"), &before.gawk, &after_remove.gawk);
                    }
                    match &reference {
                        None => reference = Some((after_add, after_remove, scalars, added)),
                        Some((ref_add, ref_remove, ref_scalars, ref_added)) => {
                            compare(&mut failures, &format!("{label} added"), *ref_added, added);
                            compare_state(&mut failures, &format!("{label} state after add"), ref_add, &after_add);
                            compare_state(&mut failures, &format!("{label} state after remove"), ref_remove, &after_remove);
                            compare_words(&mut failures, &format!("{label} entity scalars"), ref_scalars, &scalars);
                        }
                    }
                }
            }
        }
    }
    if placed == 0 {
        failures.push(format!("addToMap never placed an entity (refused {refused})"));
    }
    if !gawk_types.is_empty() && gawk_changed == 0 {
        failures.push("the gawk list never changed (list layout or gawk type wrong)".to_string());
    }
    tracing::info!("{test_name}: types={} land={} tank={} placed={placed} refused={refused} gawk_changes={gawk_changed}", types.len(), land_tiles.len(), tank_tiles.len());
    finish_test(test_name, failures, failure_log)
}

/// A masked copy of the whole entity, minus the words that advance per construction.
fn entity_words(entity: u32) -> Vec<u32> {
    (0..ZTSCENERY_SIZE as u32).step_by(4).filter(|&offset| offset != 0x124 && offset != 0x148).map(|offset| masked(word(entity + offset))).collect()
}

/// The same words unmasked, for asking whether one entity changed across a call. [`masked`] would hide a change to a word
/// whose old and new values both fall in committed memory, which a `0xcdcdcdcd`-filled entity's words do under page heap.
fn raw_entity_words(entity: u32) -> Vec<u32> {
    (0..ZTSCENERY_SIZE as u32).step_by(4).filter(|&offset| offset != 0x124 && offset != 0x148).map(|offset| word(entity + offset)).collect()
}

/// `ZTSCENERY_ANIM_LIVE`: `forceDeadAnim`, `forceIdleAnim` from the dead state, and `setFoodUnits` on a dino-poo type (the
/// animation and name swap), on standalone entities of live types, real against port. `update`'s mermaid replacement is not
/// covered: it creates and hides world entities, and the zoo has no mermaid filter to start from.
pub(crate) fn run_ztscenery_anim_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztscenery::{FORCE_DEAD_ANIM, FORCE_IDLE_ANIM};
    let test_name = "ZTSCENERY_ANIM_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let alloc = || Box::leak(vec![0xcdcd_cdcdu32; ZTSCENERY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    let mut types: Vec<u32> = Vec::new();
    for entity in world_scenery() {
        let entity_type = word(entity + 0x128);
        if entity_type != 0 && !types.contains(&entity_type) && types.len() < 12 {
            types.push(entity_type);
        }
    }
    if types.is_empty() {
        failures.push("no live scenery types".to_string());
    }
    let mut dead_changed = 0;
    for &entity_type in &types {
        let (r, p) = (alloc(), alloc());
        real::constructor(r, entity_type);
        real::constructor(p, entity_type);
        let before_dead = raw_entity_words(r);
        real::force_dead_anim(r);
        unsafe { FORCE_DEAD_ANIM.hooked()(p as *const std::ffi::c_void) };
        let label = format!("type {entity_type:#x}");
        compare_words(&mut failures, &format!("{label} forceDeadAnim"), &entity_words(r), &entity_words(p));
        dead_changed += usize::from(raw_entity_words(r) != before_dead);
        // Calling it again changes nothing.
        let settled = entity_words(p);
        unsafe { FORCE_DEAD_ANIM.hooked()(p as *const std::ffi::c_void) };
        compare_words(&mut failures, &format!("{label} forceDeadAnim twice"), &settled, &entity_words(p));
        real::force_idle_anim(r);
        unsafe { FORCE_IDLE_ANIM.hooked()(p as *const u32) };
        compare_words(&mut failures, &format!("{label} forceIdleAnim from dead"), &entity_words(r), &entity_words(p));
        compare(&mut failures, &format!("{label} dead flag after idle"), get_from_memory::<u8>(r + 0x11), get_from_memory::<u8>(p + 0x11));
    }
    if dead_changed == 0 {
        failures.push("forceDeadAnim never changed an entity".to_string());
    }

    // Vanilla dereferences `findAnim`'s result unguarded, so a poo type is only run through the units whose animation it has.
    let has_anim = |entity_type: u32, rva: u32| unsafe { openzt_detour::generated::bfentitytype::FIND_ANIM.hooked()(entity_type as *const u32, (get_module_base("zoo.exe") as u32 + rva) as *const i8) } as u32 != 0;
    let poo_types = live_poo_types();
    if poo_types.is_empty() {
        failures.push("no live dino-poo type".to_string());
    }
    let mut poo_cases = 0;
    for poo in poo_types {
        for units in [1, 2, 0, 3, 1, 2, -1] {
            let needed = match units {
                1 => 0x0023_8dc4,
                2 => 0x0023_cf60,
                _ => 0x0023_87d4,
            };
            if !has_anim(poo, needed) {
                continue;
            }
            let (r, p) = (alloc(), alloc());
            real::constructor(r, poo);
            real::constructor(p, poo);
            real::set_food_units(r, units);
            unsafe { SET_FOOD_UNITS.hooked()(p as *const std::ffi::c_void, units) };
            compare_words(&mut failures, &format!("poo {poo:#x} setFoodUnits {units}"), &entity_words(r), &entity_words(p));
            compare(&mut failures, &format!("poo {poo:#x} setFoodUnits {units} name"), crate::vanilla_string::object_bytes(r + 0x108), crate::vanilla_string::object_bytes(p + 0x108));
            poo_cases += 1;
        }
    }
    tracing::info!("{test_name}: poo cases={poo_cases}");
    finish_test(test_name, failures, failure_log)
}

const RUBBLE_TYPE_VTABLE: u32 = 0x0063_073c;
const ENTITY_COUNTER: u32 = 0x0063_8738;
const RUBBLE_GROUP: u32 = 0x158;
const RUBBLE_SOURCE: u32 = 0x15c;
const WORLD_VTABLE_REMOVE_ENTITY: u32 = 0x1c;

fn world_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(word).filter(|&entity| entity != 0).collect()
}

/// What `turnToRubble` left behind, with entity ids made relative to the first piece.
#[derive(PartialEq, Debug, Clone)]
struct Rubble {
    pieces: Vec<Vec<u32>>,
    group_ids: Vec<Vec<u32>>,
    saved: Vec<u8>,
}

/// `ZTSCENERY_RUBBLE_LIVE`: `turnToRubble` on a throwaway scenery entity placed on an empty land tile, real against port with
/// the RNG and the entity id counter pinned, then a real-saved piece replayed through real and port `load`. The pieces and
/// their group are removed afterwards through the world manager (which frees the group), and the id counter is restored.
pub(crate) fn run_ztscenery_rubble_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztrubble::LOAD as RUBBLE_LOAD;
    use openzt_detour::generated::ztscenery::TURN_TO_RUBBLE;
    let test_name = "ZTSCENERY_RUBBLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = crate::bfentity::geometry::world_map() else {
        failures.push("no world map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    // Index 11 of a piece's scalars is `+0x144`: the dither flag is the low byte; the three bytes after it are padding that vanilla never writes (stale heap), so only the flag byte is compared.
    let world = globals().ztworldmgr_ptr() as u32;
    let rubble_type = {
        let world_mgr = globals().ztworldmgr();
        (world_mgr.entity_type_array_start..world_mgr.entity_type_array_end).step_by(4).map(word).find(|&entity_type| entity_type != 0 && word(entity_type) == RUBBLE_TYPE_VTABLE)
    };
    let Some(rubble_type) = rubble_type else {
        failures.push("no live rubble type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let mut scenery_types: Vec<u32> = Vec::new();
    for entity in world_scenery() {
        let entity_type = word(entity + 0x128);
        if entity_type != 0 && word(entity_type) != RUBBLE_TYPE_VTABLE && get_from_memory::<u8>(entity_type + TYPE_HAS_TRICKS) == 0 && !scenery_types.contains(&entity_type) && scenery_types.len() < 10 {
            scenery_types.push(entity_type);
        }
    }
    let (width, height) = (word(map + MAP_WIDTH) as i32, word(map + MAP_HEIGHT) as i32);
    let land_tiles: Vec<u32> = (0..width * height)
        .map(|index| crate::bfentity::geometry::tile_at(map, index % width, index / width))
        .filter(|&tile| tile != 0 && entity_count(tile) == 0 && crate::ztscenery::get_tank_of_tile(tile) == 0)
        .step_by(53)
        .take(30)
        .collect();
    let alloc = || Box::leak(vec![0xcdcd_cdcdu32; ZTSCENERY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    let saved_counter = word(ENTITY_COUNTER);
    let mut groups_seen = 0;
    let (mut attempts, mut refused_placements) = (0, 0);

    for &entity_type in &scenery_types {
        for &tile in &land_tiles {
            if groups_seen >= 8 {
                break;
            }
            let (tile_x, tile_y) = tile_xy(map, tile);
            let mut runs: Vec<Rubble> = Vec::new();
            for (run, port) in [false, true, false, true].into_iter().enumerate() {
                let label = format!("type {entity_type:#x} tile ({tile_x},{tile_y}) {} run {run}", if port { "port" } else { "real" });
                let entity = alloc();
                real::constructor(entity, entity_type);
                save_to_memory(entity + 0x114, (tile_x * 64 + 32) as u32);
                save_to_memory(entity + 0x118, (tile_y * 64 + 32) as u32);
                save_to_memory(entity + 0x11c, 0u32);
                if !real::add_to_map(entity) {
                    refused_placements += 1;
                    break;
                }
                attempts += 1;
                let before_world = world_entities();
                save_to_memory(ENTITY_COUNTER, saved_counter);
                save_to_memory(GAME_RNG, 0x1357_9bdfu32);
                if port {
                    unsafe { TURN_TO_RUBBLE.hooked()(entity as *const std::ffi::c_void) };
                } else {
                    real::turn_to_rubble(entity);
                }
                let created: Vec<u32> = world_entities().into_iter().filter(|piece| !before_world.contains(piece)).collect();
                let first_id = created.first().map_or(0, |&piece| word(piece + 0x124));
                let result = Rubble {
                    // Word 7 is the dither colour (`+0x134`), which no constructor initialises: it holds whatever the allocator left.
                    pieces: created.iter().map(|&piece| entity_scalars(piece).into_iter().enumerate().map(|(index, value)| match index { 11 => value & 0xff, 7 => 0, _ => value }).chain([word(piece + RUBBLE_SOURCE), word(piece + 0x124).wrapping_sub(first_id)]).collect()).collect(),
                    group_ids: created
                        .iter()
                        .map(|&piece| {
                            let group = word(piece + RUBBLE_GROUP);
                            if group == 0 { Vec::new() } else { crate::ztrubble::group_ids(group).into_iter().map(|id| id.wrapping_sub(first_id)).collect() }
                        })
                        .collect(),
                    saved: created.first().map_or(Vec::new(), |&piece| {
                        io_redirect::begin_capture();
                        // The real body reads vanilla's group shape only, so a port-built group goes through the port.
                        let _ = if port { unsafe { crate::ztrubble::save(piece, std::ptr::null()) } } else { crate::ztrubble::test_real::save(piece, std::ptr::null()) };
                        io_redirect::end_capture()
                    }),
                };
                if run == 0 && !created.is_empty() {
                    groups_seen += 1;
                    // Replay the real-saved piece through both `load`s onto standalone pieces.
                    let loaded = [true, false].map(|use_real| {
                        let piece = Box::leak(vec![0xcdcd_cdcdu32; crate::ztrubble::ZTRUBBLE_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
                        crate::ztrubble::test_real::constructor(piece, rubble_type);
                        io_redirect::begin_replay(result.saved.clone());
                        let ok = if use_real {
                            crate::ztrubble::test_real::load(piece, std::ptr::null(), 0x60)
                        } else {
                            unsafe { RUBBLE_LOAD.hooked()(piece as *const u32, std::ptr::null(), 0x60) }
                        };
                        io_redirect::end_replay();
                        let group = word(piece + RUBBLE_GROUP);
                        (ok, word(piece + RUBBLE_SOURCE), if group == 0 { Vec::new() } else { crate::ztrubble::group_ids(group) })
                    });
                    compare(&mut failures, &format!("{label} load of a real save"), loaded[0].clone(), loaded[1].clone());
                }
                // Remove the pieces through the world manager; the first one's removal takes the rest of the group with it.
                if let Some(&first) = created.first() {
                    unsafe {
                        let remove: unsafe extern "thiscall" fn(u32, u32, u32) = crate::util::virtual_method(world, WORLD_VTABLE_REMOVE_ENTITY);
                        remove(world, first, 1);
                    }
                    let leftover = world_entities().into_iter().filter(|piece| created.contains(piece)).count();
                    compare(&mut failures, &format!("{label} pieces left in the world after removal"), 0, leftover);
                }
                runs.push(result);
            }
            if runs.len() == 4 {
                // Words that differ between two runs of the same pole are per-run state (stale heap bytes, a draw-order
                // counter) and are not compared.
                let label = format!("type {entity_type:#x} tile ({tile_x},{tile_y})");
                compare(&mut failures, &format!("{label} piece count"), runs[0].pieces.len(), runs[1].pieces.len());
                compare(&mut failures, &format!("{label} piece count across runs"), (runs[0].pieces.len(), runs[1].pieces.len()), (runs[2].pieces.len(), runs[3].pieces.len()));
                for index in 0..runs[0].pieces.len().min(runs[1].pieces.len()) {
                    let stable = |a: &Vec<u32>, b: &Vec<u32>, c: &Vec<u32>, d: &Vec<u32>| -> (Vec<u32>, Vec<u32>) {
                        let keep: Vec<usize> = (0..a.len().min(b.len()).min(c.len()).min(d.len())).filter(|&i| a[i] == c[i] && b[i] == d[i]).collect();
                        (keep.iter().map(|&i| a[i]).collect(), keep.iter().map(|&i| b[i]).collect())
                    };
                    if let (Some(a), Some(b), Some(c), Some(d)) = (runs[0].pieces.get(index), runs[1].pieces.get(index), runs[2].pieces.get(index), runs[3].pieces.get(index)) {
                        let (real_words, port_words) = stable(a, b, c, d);
                        compare_words(&mut failures, &format!("{label} piece {index}"), &real_words, &port_words);
                    }
                }
                compare(&mut failures, &format!("{label} group ids"), &runs[0].group_ids, &runs[1].group_ids);
                compare(&mut failures, &format!("{label} saved bytes"), &runs[0].saved, &runs[1].saved);
            }
        }
    }
    save_to_memory(ENTITY_COUNTER, saved_counter);
    if groups_seen == 0 {
        failures.push(format!("turnToRubble never produced a piece ({attempts} turned, {refused_placements} refused, {} types, {} tiles)", scenery_types.len(), land_tiles.len()));
    }
    tracing::info!("{test_name}: groups={groups_seen}");
    finish_test(test_name, failures, failure_log)
}

/// `(label, vtable rva)` of every class whose `initStatusVars` slot holds the `ZTScenery` thunk.
const INIT_STATUS_VARS_CLASSES: [(&str, u32); 8] = [
    ("fence", 0x0022_d808),
    ("scenery", 0x0022_d950),
    ("path", 0x0022_da88),
    ("tank wall", 0x0022_dbc0),
    ("food", 0x0022_dd08),
    ("tank filter", 0x0022_de40),
    ("rubble", 0x0022_df78),
    ("unit", 0x0022_fd58),
];
const INIT_STATUS_VARS_SEED: u32 = 0x1357_9bdf;

/// Runs `initStatusVars` on `entity` from an empty colour-choice vector and answers the choices, the capacity and the game
/// RNG it left. The entity's vector words and the RNG are restored.
fn init_status_vars_pole(entity: u32, port: bool) -> (Vec<u8>, u32, u32) {
    let vector = entity + 0xfc;
    let saved: [u32; 3] = get_from_memory(vector);
    let saved_rng: u32 = get_from_memory(GAME_RNG);
    save_to_memory(vector, [0u32; 3]);
    save_to_memory(GAME_RNG, INIT_STATUS_VARS_SEED);
    let target = unsafe { if port { INIT_STATUS_VARS.hooked() } else { INIT_STATUS_VARS.vanilla() } };
    unsafe { target(entity as *const u32) };
    let [begin, end, capacity]: [u32; 3] = get_from_memory(vector);
    let outcome = ((begin..end).map(get_from_memory::<u8>).collect(), capacity.wrapping_sub(begin), get_from_memory(GAME_RNG));
    crate::std_vectors::free_buffer(vector, 1);
    save_to_memory(vector, saved);
    save_to_memory(GAME_RNG, saved_rng);
    outcome
}

/// `ZTSCENERY_INIT_STATUS_VARS_LIVE`: the `ZTScenery::initStatusVars` thunk over live entities of each class that holds it,
/// and over a fixture of each class with a type that has colour sets.
pub(crate) fn run_ztscenery_init_status_vars_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_INIT_STATUS_VARS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let world = globals().ztworldmgr();
    let entities: Vec<u32> = (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && get_from_memory::<u32>(entity + 0x128) != 0)
        .collect();

    let mut cases: Vec<(String, u32)> = Vec::new();
    let mut live = 0;
    for (label, rva) in INIT_STATUS_VARS_CLASSES {
        let mut types = std::collections::HashSet::new();
        for &entity in entities.iter().filter(|&&entity| get_from_memory::<u32>(entity) == base + rva) {
            if types.len() < 10 && types.insert(get_from_memory::<u32>(entity + 0x128)) {
                cases.push((format!("{label} {entity:#x}"), entity));
                live += 1;
            }
        }
        for count in [4usize, 0] {
            let mut fixture = FakeObject::<class::AnyEntity>::new();
            fixture[0] = base + rva;
            for word in 0xfc / 4..0x108 / 4 {
                fixture[word] = 0;
            }
            fixture[0x128 / 4] = color_type(&[3, 1, 5, 2], count);
            cases.push((format!("{label} fixture, {count} colour sets"), fixture.leak()));
        }
    }

    let real: Vec<(Vec<u8>, u32, u32)> = with_ports_off(&["bfentity::lifecycle"], || cases.iter().map(|&(_, entity)| init_status_vars_pole(entity, false)).collect());
    let mut rolled = 0;
    for ((label, entity), real) in cases.iter().zip(real) {
        let port = init_status_vars_pole(*entity, true);
        rolled += usize::from(!real.0.is_empty());
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!("{label}: real={real:?} port={port:?}"));
        }
    }

    if live == 0 || rolled == 0 {
        failures.push(format!("vacuous run: live={live} with choices={rolled}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: cases={} live={live} with choices={rolled}", cases.len()));
    finish_test(test_name, failures, failure_log)
}
