//! Compares the small read-only queries in `openzt/src/leaf_queries.rs` against vanilla. Each case runs three poles:
//! vanilla's own body through `.vanilla()`, the Rust function called directly, and the address through `.hooked()` (the
//! detour glue). A bool-shaped vanilla return is compared on its low byte, as vanilla's callers read it.
//!
//! - `LEAF_QUERIES_DETOURS_ENABLED`: every detour is installed.
//! - `LEAF_QUERIES_FIXTURE`: fake objects for `ZTMapView::isUndoing`/`hasUndoAction` (lists of every shape, every kind
//!   and target), `ZTApp::getWorldMgr` (a replaced global), `BFApp::getInstalledExpansion`, `isSpecialDummySpecies`,
//!   `ZTStaff::isInvalidTile` and `tileWithinAVA` (a fake habitat manager holding a cell grid).
//! - `LEAF_QUERIES_LIVE`: the same queries against the live map view, app, world manager, entity types, staff and habitat
//!   cells.

use std::collections::BTreeSet;
use std::io::Write;

use openzt_detour::generated::{
    bfapp::GET_INSTALLED_EXPANSION,
    standalone::TILE_WITHIN_AVA,
    ztapp::GET_WORLD_MGR,
    ztmapview::{HAS_UNDO_ACTION, IS_UNDOING},
    ztspecies::IS_SPECIAL_DUMMY_SPECIES,
    ztstaff::IS_INVALID_TILE,
    ztui_general::GET_MAPVIEW,
};
use tracing::error;

use crate::bfentity::geometry::world_map;
use crate::bfmap;
use crate::globals::{get_module_base, globals};
use crate::leaf_queries::{self, live_support};
use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::util::{get_from_memory, low_byte_bool, save_to_memory};
use crate::zthabitat::support::RVA_CURRENT_SPECIES_ID_STASH;
use crate::ztshow::mgr::GLOBAL_ZTAPP_RVA;
use crate::ztmegatilemgr::entity_type_matches;
use crate::ztstaff::{staff_offsets::{SKIP_TILES_BEGIN, SKIP_TILES_END}, STAFF_TYPE_TAG_RVA};

const MAX_FAILURES: usize = 40;
const MAP_VIEW_SIZE: usize = 0x5ec;
const MAP_VIEW_UNDOING: u32 = 0x378;
const MAP_VIEW_UNDO_LIST: u32 = 0x37c;
const MAP_VIEW_TERRAIN_HIDDEN: u32 = 0x380;
const APP_EXPANSIONS: u32 = 0x444;
const SPECIES_ID: u32 = 0x1ec;
const TILE_SIZE: usize = 0x8c;
const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const HABITAT_MGR_CELL_COLUMNS: usize = 0x28;
const CELL_SIZE_WORDS: usize = 10;

pub(crate) fn run_leaf_queries_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LEAF_QUERIES_DETOURS_ENABLED";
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

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, vanilla: T, port: T, hooked: T) {
    if failures.len() >= MAX_FAILURES {
        return;
    }
    if vanilla != port {
        failures.push(format!("{label}: vanilla={vanilla:?} port={port:?}"));
    } else if vanilla != hooked {
        failures.push(format!("{label}: vanilla={vanilla:?} hooked={hooked:?}"));
    }
}

/// An undo-record list laid out as vanilla's: a sentinel and nodes of `{next, previous, kind, target}`.
struct UndoList {
    // fake-size-ok: a list node is four dwords, which is all the query reads.
    nodes: Vec<[u32; 4]>,
}

impl UndoList {
    fn new(records: &[(i32, i32)]) -> Self {
        let count = records.len() + 1;
        let mut nodes = vec![[0u32; 4]; count];
        let addresses: Vec<u32> = nodes.iter().map(|node| node.as_ptr() as u32).collect();
        for (index, node) in nodes.iter_mut().enumerate() {
            node[0] = addresses[(index + 1) % count];
            node[1] = addresses[(index + count - 1) % count];
            if index > 0 {
                node[2] = records[index - 1].0 as u32;
                node[3] = records[index - 1].1 as u32;
            }
        }
        UndoList { nodes }
    }

    fn sentinel(&self) -> u32 {
        self.nodes[0].as_ptr() as u32
    }
}

fn check_map_view(failures: &mut Vec<String>, map_view: u32, label: &str) {
    compare(
        failures,
        &format!("isUndoing({label})"),
        unsafe { IS_UNDOING.vanilla()(map_view as *const u32) },
        leaf_queries::is_undoing(map_view),
        unsafe { IS_UNDOING.hooked()(map_view as *const u32) },
    );
    for kind in -2..=7 {
        for target in [0, 1, 7, 9, -3, i32::MAX, i32::MIN] {
            compare(
                failures,
                &format!("hasUndoAction({label}, kind {kind}, target {target})"),
                low_byte_bool(unsafe { HAS_UNDO_ACTION.vanilla()(map_view as *const u32, kind, target) }),
                leaf_queries::has_undo_action(map_view, kind, target),
                low_byte_bool(unsafe { HAS_UNDO_ACTION.hooked()(map_view as *const u32, kind, target) }),
            );
        }
    }
}

fn check_map_view_fixture(failures: &mut Vec<String>) -> usize {
    let record_sets: [&[(i32, i32)]; 7] = [
        &[],
        &[(3, 0)],
        &[(1, 7)],
        &[(1, 7), (3, 9), (5, 0)],
        &[(3, 7), (3, 9), (2, 7)],
        &[(0, 0), (-2, -3), (7, 1)],
        &[(i32::MAX, i32::MAX), (i32::MIN, i32::MIN), (4, 9), (4, 7)],
    ];
    let mut cases = 0;
    for records in record_sets {
        let list = UndoList::new(records);
        for undoing in [0u8, 1, 2, 0x80, 0xff] {
            for terrain_hidden in [0u8, 1, 0xff] {
                // fake-size-ok: a map view is `MAP_VIEW_SIZE` bytes and the buffer is the whole class.
                let mut map_view = vec![0u32; MAP_VIEW_SIZE / 4];
                let base = map_view.as_mut_ptr() as u32;
                save_to_memory::<u8>(base + MAP_VIEW_UNDOING, undoing);
                save_to_memory::<u8>(base + MAP_VIEW_TERRAIN_HIDDEN, terrain_hidden);
                save_to_memory::<u32>(base + MAP_VIEW_UNDO_LIST, list.sentinel());
                check_map_view(failures, base, &format!("{} records, undoing {undoing}, hidden {terrain_hidden}", records.len()));
                cases += 1;
            }
        }
    }
    cases
}

fn check_world_mgr(failures: &mut Vec<String>, label: &str) {
    compare(
        failures,
        &format!("getWorldMgr({label})"),
        unsafe { GET_WORLD_MGR.vanilla()() },
        leaf_queries::world_mgr(),
        unsafe { GET_WORLD_MGR.hooked()() },
    );
}

fn check_expansion(failures: &mut Vec<String>, app: u32, number: u32) {
    compare(
        failures,
        &format!("getInstalledExpansion({:#x}, {number:#x})", get_from_memory::<u16>(app + APP_EXPANSIONS)),
        unsafe { GET_INSTALLED_EXPANSION.vanilla()(app as *const u32, number) },
        leaf_queries::installed_expansion(app, number),
        unsafe { GET_INSTALLED_EXPANSION.hooked()(app as *const u32, number) },
    );
}

fn check_special_dummy(failures: &mut Vec<String>, species_type: u32, stash: i32) {
    let _stash = GlobalOverride::install_addr(RVA_CURRENT_SPECIES_ID_STASH, stash as u32);
    compare(
        failures,
        &format!("isSpecialDummySpecies({species_type:#x} id {:#x}, stash {stash:#x})", get_from_memory::<u32>(species_type + SPECIES_ID)),
        unsafe { IS_SPECIAL_DUMMY_SPECIES.vanilla()(species_type as i32) },
        leaf_queries::is_special_dummy_species(species_type),
        unsafe { IS_SPECIAL_DUMMY_SPECIES.hooked()(species_type as i32) },
    );
}

fn check_invalid_tile(failures: &mut Vec<String>, staff: u32, tile: u32) {
    compare(
        failures,
        &format!("isInvalidTile({staff:#x}, {tile:#x})"),
        unsafe { IS_INVALID_TILE.vanilla()(staff as *const u32, tile as *const u32) },
        leaf_queries::is_invalid_tile(staff, tile),
        unsafe { IS_INVALID_TILE.hooked()(staff as *const u32, tile as *const u32) },
    );
}

fn check_within_ava(failures: &mut Vec<String>, tile: u32, habitat: u32) {
    compare(
        failures,
        &format!("tileWithinAVA({tile:#x}, {habitat:#x})"),
        low_byte_bool(unsafe { TILE_WITHIN_AVA.vanilla()(tile as i32, habitat as i32) }),
        leaf_queries::tile_within_ava(tile, habitat),
        low_byte_bool(unsafe { TILE_WITHIN_AVA.hooked()(tile as i32, habitat as i32) }),
    );
}

#[repr(C, align(4))]
struct Tile([u8; TILE_SIZE]);

impl Tile {
    fn at(x: i32, y: i32) -> Self {
        let mut tile = Tile([0; TILE_SIZE]);
        tile.0[TILE_X as usize..TILE_X as usize + 4].copy_from_slice(&x.to_le_bytes());
        tile.0[TILE_Y as usize..TILE_Y as usize + 4].copy_from_slice(&y.to_le_bytes());
        tile
    }

    fn address(&self) -> u32 {
        self.0.as_ptr() as u32
    }
}

pub(crate) fn run_leaf_queries_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LEAF_QUERIES_FIXTURE";
    let mut failures: Vec<String> = Vec::new();

    let map_view_cases = check_map_view_fixture(&mut failures);

    let world_mgr_fake = FakeObject::<class::ZtWorldMgr>::new();
    for value in [0, 0x1234_5678, 0xffff_ffff, world_mgr_fake.addr()] {
        let _world = GlobalOverride::install_addr(global::ZT_WORLD_MGR, value);
        check_world_mgr(&mut failures, &format!("{value:#x}"));
    }

    // fake-size-ok: `BFApp::getInstalledExpansion` reads only the word at +0x444.
    let mut app = vec![0u32; 0x500 / 4];
    let app_address = app.as_mut_ptr() as u32;
    let mut expansion_cases = 0;
    for word in [0u16, 1, 2, 3, 4, 0x8000, 0xffff, 0x1234, 0x00ff, 0xff00] {
        save_to_memory::<u16>(app_address + APP_EXPANSIONS, word);
        save_to_memory::<u16>(app_address + APP_EXPANSIONS + 2, 0xabcd);
        let mut numbers: Vec<u32> = (0..=0x40).collect();
        numbers.extend((0..32).map(|bit| 1u32 << bit));
        numbers.extend([0xffff, 0x1_0000, 0x1_0001, 0xffff_0000, 0xffff_ffff, 0x1234_5678, 0x8000_8000]);
        for number in numbers {
            check_expansion(&mut failures, app_address, number);
            expansion_cases += 1;
        }
    }

    let mut species = FakeObject::<class::AnyEntityType>::new();
    let species_ids = [0u32, 1, 2, 0x1ec, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff];
    let mut species_cases = 0;
    for &id in &species_ids {
        species.write::<u32>(SPECIES_ID as usize, id);
        for stash in species_ids {
            check_special_dummy(&mut failures, species.addr(), stash as i32);
            species_cases += 1;
        }
    }

    let mut staff = FakeObject::<class::ZtKeeper>::new();
    let tile_pool: Vec<Tile> = (0..8).map(|index| Tile::at(index, index * 2)).collect();
    let tile_addresses: Vec<u32> = tile_pool.iter().map(Tile::address).collect();
    let skip_sets: [&[usize]; 6] = [&[], &[0], &[7], &[0, 1, 2, 3, 4, 5, 6, 7], &[3, 5], &[2, 2, 2]];
    let mut invalid_tile_cases = 0;
    for skipped in skip_sets {
        let mut skip_vector: Vec<u32> = skipped.iter().map(|&index| tile_addresses[index]).collect();
        // A skipped null tile is a legitimate entry.
        if skipped.len() == 3 {
            skip_vector.push(0);
        }
        let begin = skip_vector.as_ptr() as u32;
        staff.write::<u32>(SKIP_TILES_BEGIN as usize, begin);
        staff.write::<u32>(SKIP_TILES_END as usize, begin + skip_vector.len() as u32 * 4);
        for &tile in tile_addresses.iter().chain([0, 0xdead_beef, begin].iter()) {
            check_invalid_tile(&mut failures, staff.addr(), tile);
            invalid_tile_cases += 1;
        }
    }

    let within_ava_cases = check_within_ava_fixture(&mut failures);

    finish_test(
        &format!("{test_name} ({map_view_cases} map views, {expansion_cases} expansion, {species_cases} species, {invalid_tile_cases} staff tile, {within_ava_cases} ava cases)"),
        failures,
        failure_log,
    )
}

fn check_within_ava_fixture(failures: &mut Vec<String>) -> usize {
    const COLUMNS: i32 = 3;
    const ROWS: i32 = 4;
    let owner_a = FakeObject::<class::ZtHabitat>::new();
    let owner_b = FakeObject::<class::ZtHabitat>::new();
    // fake-size-ok: a viewing area is read only through its first dword, the owning habitat.
    let viewing_areas: Vec<[u32; 4]> = [owner_a.addr(), owner_b.addr(), 0x1357_9bdf, owner_a.addr()].iter().map(|&owner| [owner, 0, 0, 0]).collect();

    let mut columns: Vec<Vec<[u32; CELL_SIZE_WORDS]>> = (0..COLUMNS).map(|_| vec![[0u32; CELL_SIZE_WORDS]; ROWS as usize]).collect();
    for x in 0..COLUMNS as usize {
        for y in 0..ROWS as usize {
            let cell = &mut columns[x][y];
            // Spread viewing areas over the eight slots: different slots and owners per cell, some cells empty.
            for slot in 0..8usize {
                let selector = (x * 5 + y * 3 + slot * 7) % 9;
                if selector < viewing_areas.len() {
                    cell[1 + slot] = viewing_areas[selector].as_ptr() as u32;
                }
            }
            if (x + y) % 4 == 0 {
                cell[1..9].fill(0);
            }
        }
    }
    let column_entries: Vec<[u32; 3]> = columns
        .iter()
        .map(|rows| {
            let start = rows.as_ptr() as u32;
            [start, start + ROWS as u32 * 0x28, start + ROWS as u32 * 0x28]
        })
        .collect();

    let mut habitat_mgr = FakeObject::<class::ZtHabitatMgr>::new();
    let entries_start = column_entries.as_ptr() as u32;
    habitat_mgr.write::<u32>(HABITAT_MGR_CELL_COLUMNS, entries_start);
    habitat_mgr.write::<u32>(HABITAT_MGR_CELL_COLUMNS + 4, entries_start + COLUMNS as u32 * 12);
    let _installed = GlobalOverride::install(global::ZT_HABITAT_MGR, &habitat_mgr);

    let tiles: Vec<Tile> = (0..COLUMNS).flat_map(|x| (0..ROWS).map(move |y| Tile::at(x, y))).collect();
    let habitats = [owner_a.addr(), owner_b.addr(), 0x1357_9bdf, 0, 0xdead_beef];
    let mut cases = 0;
    let mut positives = 0;
    for tile in &tiles {
        for habitat in habitats {
            check_within_ava(failures, tile.address(), habitat);
            positives += usize::from(leaf_queries::tile_within_ava(tile.address(), habitat));
            cases += 1;
        }
    }
    if positives == 0 || positives == cases {
        failures.push(format!("tileWithinAVA fixture is degenerate: {positives} of {cases} cases true"));
    }
    cases
}

pub(crate) fn run_leaf_queries_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LEAF_QUERIES_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    let map_view = unsafe { GET_MAPVIEW.vanilla()() } as u32;
    if map_view != 0 {
        check_map_view(&mut failures, map_view, "live");
    }
    check_world_mgr(&mut failures, "live");

    let app: u32 = get_from_memory(base + GLOBAL_ZTAPP_RVA);
    if app != 0 {
        for number in (0..=0x20u32).chain((0..32).map(|bit| 1u32 << bit)).chain([0xffff, 0xffff_ffff]) {
            check_expansion(&mut failures, app, number);
        }
    }

    let world = globals().ztworldmgr();
    let mut entity_types = BTreeSet::new();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity != 0 {
            let entity_type: u32 = get_from_memory(entity + 0x128);
            if entity_type != 0 {
                entity_types.insert(entity_type);
            }
        }
    }
    let entity_types: Vec<u32> = entity_types.into_iter().take(80).collect();
    let mut species_cases = 0;
    for &entity_type in &entity_types {
        for &other in &entity_types {
            check_special_dummy(&mut failures, entity_type, get_from_memory::<i32>(other + SPECIES_ID));
            species_cases += 1;
        }
    }

    let mut staff_cases = 0;
    let map = world_map();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() {
        let staff: u32 = get_from_memory(slot);
        slot += 4;
        if staff == 0 || !unsafe { entity_type_matches(staff, STAFF_TYPE_TAG_RVA) } {
            continue;
        }
        let mut tiles: Vec<u32> = vec![0];
        let (skip_begin, skip_end): (u32, u32) = (get_from_memory(staff + SKIP_TILES_BEGIN), get_from_memory(staff + SKIP_TILES_END));
        tiles.extend((skip_begin..skip_end).step_by(4).map(get_from_memory::<u32>));
        if let Some(map) = map {
            tiles.extend([(0, 0), (3, 4), (20, 20), (60, 60)].iter().map(|&(x, y)| bfmap::get_tile_at(map, x, y)));
        }
        for tile in tiles {
            check_invalid_tile(&mut failures, staff, tile);
            staff_cases += 1;
        }
    }

    let mut ava_cases = 0;
    if let Some(map) = map {
        let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
        let habitat_mgr = globals().zthabitatmgr();
        let mut owners: BTreeSet<u32> = BTreeSet::from([0, 0xdead_beef]);
        for y in 0..height {
            for x in 0..width {
                if let Some(cell) = habitat_mgr.get_habitat_cell_addr(x, y) {
                    for slot in 0..8 {
                        let viewing_area: u32 = get_from_memory(cell + 4 + slot * 4);
                        if viewing_area != 0 && owners.len() < 12 {
                            owners.insert(get_from_memory(viewing_area));
                        }
                    }
                }
            }
        }
        for y in 0..height {
            for x in 0..width {
                let tile = bfmap::get_tile_at(map, x, y);
                if tile != 0 && habitat_mgr.get_habitat_cell_addr(x, y).is_some() {
                    for &owner in &owners {
                        check_within_ava(&mut failures, tile, owner);
                        ava_cases += 1;
                    }
                }
            }
        }
    }

    finish_test(&format!("{test_name} ({species_cases} species, {staff_cases} staff tile, {ava_cases} ava cases)"), failures, failure_log)
}
