//! Compares the tile lifecycle and the map's persistence (`openzt/src/bfmap/persistence.rs` and the `BFTile` functions
//! it runs on) against vanilla, with the three poles of `map_writers`. The vanilla pole runs with those detours and the
//! tile writers' off, so vanilla's own calls reach vanilla. Saves are captured and loads replayed through `io_redirect`.
//!
//! - `MAP_PERSISTENCE_FIXTURE`: the stand-in world of `map_elevation`, with its terrain manager.
//! - `MAP_PERSISTENCE_LIVE`: the live map is saved, then loaded into a copy and saved again. The live map is only read.

use openzt_detour::generated::{
    bfmap::{CLEAR as MAP_CLEAR, LOAD as MAP_LOAD, SAVE as MAP_SAVE},
    bftile::{CLEAR, CONSTRUCTOR, LOAD, REMOVE_ALL_EDGES, SAVE},
};

use super::map_elevation::{take_calls, Rng, TerrainManager, Tiles, World, ENTITY_COUNT, HEIGHT, WIDTH};
use super::map_writers::{check, freelist_change, list_values, stock_freelist_with, Checks, Pole, TILE_WORDS};
use crate::bfentity::geometry::world_map;
use crate::bfmap::{self, persistence};
use crate::bftile;
use crate::detour_toggles;
use crate::reimplementation_tests::fake_object::GlobalOverride;
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};

const TERRAIN_MGR_RVA: u32 = 0x0023_8058;
/// The bytes a tile takes in a save.
const SAVED_TILE: usize = 10;
const VERSION: u32 = 0x100;

/// The `bftile` detours that vanilla's bodies compared here reach, and those bodies' own.
const TILE_CALLEES: [&str; 8] = ["CONSTRUCTOR", "CLEAR", "REMOVE_ALL_EDGES", "SAVE", "LOAD", "REMOVE_EDGE", "SET_TERRAIN_TYPE", "VALIDATE_POSITIONS"];

/// Runs vanilla code with the persistence, lifecycle and tile writer detours off.
fn real<R>(body: impl FnOnce() -> R) -> R {
    let select = |module: &str, name: &str| module.contains("bfmap::persistence") || (module.contains("bftile") && TILE_CALLEES.contains(&name));
    assert_eq!(detour_toggles::set_enabled_count(false, select), TILE_CALLEES.len() + 3, "persistence detours missing from the toggles");
    let answer = body();
    detour_toggles::set_enabled_count(true, select);
    answer
}

/// Runs a save, answering its result and the bytes it wrote.
fn captured(call: impl FnOnce(*const u32) -> bool) -> (bool, Vec<u8>) {
    let file = 0u32;
    io_redirect::begin_capture_for(&file as *const u32 as usize);
    let saved = call(&file);
    (saved, io_redirect::end_capture())
}

/// Runs a load over `bytes`, answering its result and how far it read.
fn replayed(bytes: &[u8], call: impl FnOnce(*const u32) -> bool) -> (bool, usize) {
    let file = 0u32;
    io_redirect::begin_replay_for(bytes.to_vec(), &file as *const u32 as usize);
    let loaded = call(&file);
    let read = io_redirect::replay_position();
    io_redirect::end_replay();
    (loaded, read)
}

fn remove_all_edges(pole: Pole, tile: u32) {
    let this = tile as *const u32;
    match pole {
        Pole::Port => bftile::remove_all_edges(tile),
        Pole::Vanilla => real(|| unsafe { REMOVE_ALL_EDGES.vanilla()(this) }),
        Pole::Hooked => unsafe { REMOVE_ALL_EDGES.hooked()(this) },
    }
}

fn clear_tile(pole: Pole, tile: u32) {
    let this = tile as *const u32;
    match pole {
        Pole::Port => bftile::clear(tile),
        Pole::Vanilla => real(|| unsafe { CLEAR.vanilla()(this) }),
        Pole::Hooked => unsafe { CLEAR.hooked()(this) },
    }
}

fn construct_tile(pole: Pole, tile: u32) {
    let this = tile as *const u32;
    match pole {
        Pole::Port => bftile::construct(tile),
        Pole::Vanilla => assert_eq!(real(|| unsafe { CONSTRUCTOR.vanilla()(this) }), this),
        Pole::Hooked => assert_eq!(unsafe { CONSTRUCTOR.hooked()(this) }, this),
    }
}

fn save_tile(pole: Pole, tile: u32) -> (bool, Vec<u8>) {
    let this = tile as *const u32;
    captured(|file| match pole {
        Pole::Port => bftile::save(tile, file),
        Pole::Vanilla => real(|| unsafe { SAVE.vanilla()(this, file) }),
        Pole::Hooked => unsafe { SAVE.hooked()(this, file) },
    })
}

fn load_tile(pole: Pole, tile: u32, bytes: &[u8]) -> (bool, usize) {
    let this = tile as *const u32;
    replayed(bytes, |file| match pole {
        Pole::Port => bftile::load(tile, file as *const u8),
        Pole::Vanilla => real(|| unsafe { LOAD.vanilla()(this, file as *const u8, VERSION) }),
        Pole::Hooked => unsafe { LOAD.hooked()(this, file as *const u8, VERSION) },
    })
}

fn clear_map(pole: Pole, map: u32) {
    let this = map as *const u32;
    match pole {
        Pole::Port => persistence::clear(map),
        Pole::Vanilla => real(|| unsafe { MAP_CLEAR.vanilla()(this) }),
        Pole::Hooked => unsafe { MAP_CLEAR.hooked()(this) },
    }
}

fn save_map(pole: Pole, map: u32) -> (bool, Vec<u8>) {
    let this = map as *const u32;
    captured(|file| match pole {
        Pole::Port => persistence::save(map, file),
        Pole::Vanilla => real(|| unsafe { MAP_SAVE.vanilla()(this, file) }),
        Pole::Hooked => unsafe { MAP_SAVE.hooked()(this, file) },
    })
}

fn load_map(pole: Pole, map: u32, bytes: &[u8]) -> (bool, usize) {
    let this = map as *const u32;
    replayed(bytes, |file| match pole {
        Pole::Port => persistence::load(map, file as *const u8),
        Pole::Vanilla => real(|| unsafe { MAP_LOAD.vanilla()(this, file as *const u8, VERSION) }),
        Pole::Hooked => unsafe { MAP_LOAD.hooked()(this, file as *const u8, VERSION) },
    })
}

fn random_word(rng: &mut Rng) -> u32 {
    rng.below(0x1_0000) << 16 | rng.below(0x1_0000)
}

/// Fills what [`World::randomize`] leaves alone: the fences, the screen rectangle, the saved path, the image words and
/// every dirty flag.
fn scramble(world: &World, tile: u32, rng: &mut Rng) {
    for slot in 0..8 {
        let entity = if rng.chance(30) { world.entities.address(rng.below(ENTITY_COUNT) as usize) } else { 0 };
        save_to_memory(tile + 0x04 + slot * 4, entity);
    }
    for offset in (0x24..0x34).chain(0x40..0x80).step_by(4) {
        save_to_memory(tile + offset, random_word(rng));
    }
    save_to_memory(tile + 0x85, rng.below(256) as u8);
}

/// A tile's save record, with any terrain type (listed or not) and any edge word.
fn random_record(rng: &mut Rng) -> [u8; SAVED_TILE] {
    let mut record = [0u8; SAVED_TILE];
    record[..4].copy_from_slice(&(rng.between(-20, 20)).to_le_bytes());
    record[4] = rng.below(256) as u8;
    record[5] = if rng.chance(10) { rng.below(256) as u8 } else { rng.below(7) as u8 };
    record[6..].copy_from_slice(&random_word(rng).to_le_bytes());
    record
}

/// A tile's words after its list pointer, its listed units and whether an empty list links back to its sentinel.
pub(super) fn tile_state(tile: u32) -> (Vec<u32>, Vec<u32>, [bool; 2]) {
    let sentinel: u32 = get_from_memory(tile);
    let links = [get_from_memory::<u32>(sentinel) == sentinel, get_from_memory::<u32>(sentinel + 4) == sentinel];
    (get_from_memory::<[u32; TILE_WORDS]>(tile)[1..].to_vec(), list_values(tile), links)
}

fn single_tiles(checks: &mut Checks) {
    let mut world = World::new(1, 1);
    let tile = world.tile(0, 0);
    let mut rng = Rng(0x10ad);
    let (mut listed, mut short, mut wetted) = (0usize, 0usize, 0usize);
    for case in 0..1_500 {
        world.randomize(&mut rng, false);
        scramble(&world, tile, &mut rng);
        let before = world.snapshot();
        listed += usize::from(!before[0].1.is_empty());

        check!(checks, format!("removeAllEdges(case {case})"), |pole| {
            world.restore(&before);
            remove_all_edges(pole, tile);
            tile_state(tile)
        });
        check!(checks, format!("BFTile::clear(case {case})"), |pole| {
            world.restore(&before);
            take_calls();
            let change = freelist_change(|| clear_tile(pole, tile));
            (tile_state(tile), take_calls(), change)
        });
        check!(checks, format!("BFTile::save(case {case})"), |pole| {
            world.restore(&before);
            (save_tile(pole, tile), tile_state(tile))
        });

        let record = random_record(&mut rng);
        let length = if rng.chance(25) { rng.below(SAVED_TILE as u32) as usize } else { SAVED_TILE };
        short += usize::from(length < SAVED_TILE);
        check!(checks, format!("BFTile::load(case {case}, {:02x?})", &record[..length]), |pole| {
            world.restore(&before);
            take_calls();
            let mut answer = (false, 0);
            let change = freelist_change(|| answer = load_tile(pole, tile, &record[..length]));
            (answer, tile_state(tile), take_calls(), change)
        });
        wetted += usize::from(get_from_memory::<u8>(tile + 0x83) & 0x3 != 0);
    }
    if listed < 100 || short < 200 || wetted < 150 {
        checks.failures.push(format!("{listed} tiles listed units, {short} streams were short and {wetted} loads left water"));
    }

    // Construction over whatever the memory held.
    stock_freelist_with(WORD_NODE_SIZE, 64);
    for case in 0..500 {
        let garbage: [u32; TILE_WORDS] = std::array::from_fn(|_| random_word(&mut rng));
        let mut raw = [0u32; TILE_WORDS];
        let address = raw.as_mut_ptr() as u32;
        check!(checks, format!("BFTile::BFTile(case {case})"), |pole| {
            save_to_memory(address, garbage);
            take_calls();
            let change = freelist_change(|| construct_tile(pole, address));
            let result = (tile_state(address), take_calls(), change);
            vanilla_list::destroy(address, WORD_NODE_SIZE);
            result
        });
    }
}

fn whole_maps(checks: &mut Checks) {
    let mut world = World::new(WIDTH, HEIGHT);
    let map = world.map();
    let mut rng = Rng(0x3a9);
    let full = (WIDTH * HEIGHT) as usize * SAVED_TILE;
    for case in 0..100 {
        world.randomize(&mut rng, false);
        let tiles: Vec<u32> = world.tile_list().collect();
        tiles.iter().for_each(|&tile| scramble(&world, tile, &mut rng));
        let before = world.snapshot();

        check!(checks, format!("BFMap::clear(case {case})"), |pole| {
            world.restore(&before);
            take_calls();
            let change = freelist_change(|| clear_map(pole, map));
            (world.snapshot(), take_calls(), change)
        });
        check!(checks, format!("BFMap::save(case {case})"), |pole| {
            world.restore(&before);
            (save_map(pole, map), world.snapshot())
        });

        let mut bytes: Vec<u8> = tiles.iter().flat_map(|_| random_record(&mut rng)).collect();
        if rng.chance(30) {
            bytes.truncate(rng.below(full as u32) as usize);
        }
        check!(checks, format!("BFMap::load(case {case}, {} of {full} bytes)", bytes.len()), |pole| {
            world.restore(&before);
            take_calls();
            let answer = load_map(pole, map, &bytes);
            (answer, world.snapshot(), take_calls())
        });
    }

    // A size whose product is not positive has no tiles; two negative sides have some.
    for (width, height) in [(0, HEIGHT), (WIDTH, 0), (-1, HEIGHT), (-2, -3)] {
        world.set(0x2c, width);
        world.set(0x30, height);
        // The snapshot covers the whole array, whatever size the map's header says.
        let before = world.snapshot();
        check!(checks, format!("BFMap::save({width} by {height})"), |pole| save_map(pole, map));
        check!(checks, format!("BFMap::clear({width} by {height})"), |pole| {
            world.restore(&before);
            clear_map(pole, map);
            world.snapshot()
        });
    }
    world.set(0x2c, WIDTH);
    world.set(0x30, HEIGHT);
}

pub(crate) fn run_map_persistence_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    let terrain = TerrainManager::new();
    let installed = GlobalOverride::install_addr(TERRAIN_MGR_RVA, terrain.address());
    single_tiles(&mut checks);
    whole_maps(&mut checks);
    drop(installed);
    finish_test(&format!("MAP_PERSISTENCE_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

/// The tiles of a copy that differ from the live ones it was made from, by index.
fn changes(copy: &World, live: &Tiles) -> Vec<(usize, Vec<u32>, Vec<u32>)> {
    copy.snapshot().into_iter().zip(live).enumerate().filter(|(_, (now, before))| now != *before).map(|(index, (now, _))| (index, now.0, now.1)).collect()
}

/// The fields a save holds of the tile at `address`.
fn saved_fields(address: u32) -> (i32, [u8; 3]) {
    (get_from_memory(address + 0x3c), get_from_memory(address + 0x80))
}

pub(crate) fn run_map_persistence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_PERSISTENCE_LIVE";
    let mut checks = Checks::default();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), checks.failures, failure_log);
    };
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
    let tiles: Vec<u32> = (0..height).flat_map(|y| (0..width).map(move |x| bfmap::get_tile_at(map, x, y))).filter(|&tile| tile != 0).collect();
    if tiles.len() != (width * height) as usize || tiles.is_empty() {
        checks.failures.push(format!("the live {width} by {height} map has {} tiles", tiles.len()));
        return finish_test(test_name, checks.failures, failure_log);
    }

    let [vanilla, port, hooked] = super::map_writers::three(|pole| save_map(pole, map));
    let (saved, bytes) = vanilla.clone();
    checks.compare(|| "BFMap::save(live map)".to_string(), vanilla, port, hooked);
    if !saved || bytes.len() != tiles.len() * SAVED_TILE {
        checks.failures.push(format!("saving the live map answered {saved} with {} bytes for {} tiles", bytes.len(), tiles.len()));
        return finish_test(test_name, checks.failures, failure_log);
    }

    let live: Tiles = tiles.iter().map(|&tile| (tile_state(tile).0, list_values(tile))).collect();
    let fields: Vec<_> = tiles.iter().map(|&tile| saved_fields(tile)).collect();
    let copy = World::new(width, height);
    check!(checks, "BFMap::load(live save)".to_string(), |pole| {
        copy.restore(&live);
        let answer = load_map(pole, copy.map(), &bytes);
        let loaded: Vec<_> = copy.tile_list().map(saved_fields).collect();
        let lost = loaded.iter().zip(&fields).filter(|(loaded, saved)| loaded != saved).count();
        (answer, lost, save_map(pole, copy.map()).1 == bytes, changes(&copy, &live))
    });
    copy.restore(&live);
    let answer = load_map(Pole::Port, copy.map(), &bytes);
    let lost = copy.tile_list().map(saved_fields).zip(&fields).filter(|(loaded, saved)| loaded != *saved).count();
    if answer != (true, bytes.len()) || lost != 0 || save_map(Pole::Port, copy.map()).1 != bytes {
        checks.failures.push(format!("the live map did not survive a round trip: load answered {answer:?} and {lost} tiles differ"));
    }
    check!(checks, "BFMap::clear(copy of the live map)".to_string(), |pole| {
        copy.restore(&live);
        clear_map(pole, copy.map());
        changes(&copy, &live)
    });
    finish_test(&format!("{test_name} ({} tiles, {} cases)", tiles.len(), checks.cases), checks.failures, failure_log)
}
