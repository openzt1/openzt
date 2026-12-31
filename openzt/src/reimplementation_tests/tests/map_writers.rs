//! Compares the map and tile writers (`openzt/src/bftile.rs`, the map section of `openzt/src/bfmap.rs` and
//! `openzt/src/bfterrainimage.rs`) against vanilla. Each case runs three poles on identical fixtures: vanilla's own body
//! through `.vanilla()`, the Rust function called directly, and the address through `.hooked()` (the detour glue).
//!
//! - `MAP_WRITERS_DETOURS_ENABLED`: the `bftile` and `bfterrainimage` detours (`bfmap`'s are in `BFMAP_DETOURS_ENABLED`).
//! - `MAP_WRITERS_FIXTURE`: standalone tiles, maps, fences, images, lists and trees. `addEdge` reads the live map's zoom,
//!   which the test varies and restores.
//! - `MAP_WRITERS_LIVE`: every tile and entity of the live map.

use std::ffi::c_void;
use std::fmt::Debug;

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfmap::{
        ADD_EDGE as MAP_ADD_EDGE, ADD_OVERLAY, ADD_SHADOW, CLEAR_TILE_TERRAIN, GET_ALL_NEIGHBORS, GET_HEIGHT_ABOVE_TERRAIN, GET_NEIGHBORS_0, GET_NEIGHBORS_1, GET_PROPER_DIRECTION, GET_SELECTION,
        REMOVE_EDGE as MAP_REMOVE_EDGE, REMOVE_OVERLAY, REMOVE_SHADOW, SAVE_TILE_TERRAIN, SET_HEIGHT_ABOVE_TERRAIN, WORLD_TO_TILE, WORLD_TO_VIRTUAL,
    },
    bfterrainimage::COMPUTE_IMAGE_SIZE,
    bftile::{ADD_EDGE, ADD_UNIT, GET_LOCAL_ELEVATION, IS_IN_ZOO, REMOVE_EDGE, REMOVE_UNIT},
    standalone::{EXPAND_RECT, SCALE_RECT},
};

use crate::bfentity::{
    geometry::{world_manager, world_map},
    APP, APP_GUARD, APP_GUARD_INIT,
};
use crate::bfmap::{self, GET_NEIGHBOR_2};
use crate::bftile::{self, SNAP_TO_EDGE};
use crate::globals::globals;
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};
use crate::vanilla_pool;
use crate::vanilla_rbtree::{rb_int_map_insert_words, rb_tree_destroy, walk_nodes, SET_NODE_SIZE};
use crate::ztmapview::BFTile;
use crate::ztmegatilemgr::live_support::pool_freelist_lengths;

const MAX_FAILURES: usize = 40;
pub(super) const TILE_WORDS: usize = 0x8c / 4;
pub(super) const TERRAIN_NODE_SIZE: u32 = 0x2c;

pub(crate) fn run_map_writers_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut status = bftile::live_support::detour_status();
    status.extend(crate::bfterrainimage::live_support::detour_status());
    let failures = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} not enabled")).collect();
    finish_test("MAP_WRITERS_DETOURS_ENABLED", failures, failure_log)
}

#[derive(Default)]
pub(super) struct Checks {
    pub(super) failures: Vec<String>,
    pub(super) cases: usize,
}

impl Checks {
    pub(super) fn compare<T: PartialEq + Debug>(&mut self, label: impl Fn() -> String, vanilla: T, port: T, hooked: T) {
        self.cases += 1;
        if self.failures.len() >= MAX_FAILURES {
            return;
        }
        if vanilla != port {
            self.failures.push(format!("{}: vanilla={vanilla:?} port={port:?}", label()));
        } else if vanilla != hooked {
            self.failures.push(format!("{}: vanilla={vanilla:?} hooked={hooked:?}", label()));
        }
    }
}

/// Which of the three implementations a fixture is run through.
#[derive(Clone, Copy)]
pub(super) enum Pole {
    Vanilla,
    Port,
    Hooked,
}

pub(super) fn three<T>(mut run: impl FnMut(Pole) -> T) -> [T; 3] {
    [run(Pole::Vanilla), run(Pole::Port), run(Pole::Hooked)]
}

macro_rules! check {
    ($checks:expr, $label:expr, $run:expr) => {{
        let [vanilla, port, hooked] = $crate::reimplementation_tests::tests::map_writers::three($run);
        $checks.compare(|| $label, vanilla, port, hooked);
    }};
}
pub(super) use check;

fn words<const N: usize>(address: u32) -> [u32; N] {
    get_from_memory(address)
}

/// Nodes left in each freelist while a change is measured; more than one measured call takes from a list.
const MEASURED_NODES: usize = 256;

/// How much each of the first 16 freelists grew (or shrank) while `run` ran.
///
/// The rest of each list is set aside meanwhile: earlier tests leave lists hundreds of thousands of nodes long, and the
/// live tests measure often enough that walking them in full takes hours.
pub(super) fn freelist_change(run: impl FnOnce()) -> Vec<isize> {
    let tails = detach_freelist_tails();
    let before = pool_freelist_lengths(16);
    run();
    let change = pool_freelist_lengths(16).iter().zip(&before).map(|(&after, &before)| after as isize - before as isize).collect();
    attach_freelist_tails(tails);
    change
}

fn freelist_head(bucket: usize) -> u32 {
    0x0063_8000 + 4 * bucket as u32
}

fn detach_freelist_tails() -> [u32; 16] {
    std::array::from_fn(|bucket| {
        let mut node: u32 = get_from_memory(freelist_head(bucket));
        for _ in 1..MEASURED_NODES {
            if node == 0 {
                break;
            }
            node = get_from_memory(node);
        }
        if node == 0 {
            return 0;
        }
        let tail = get_from_memory(node);
        save_to_memory(node, 0u32);
        tail
    })
}

fn attach_freelist_tails(tails: [u32; 16]) {
    for (bucket, tail) in tails.into_iter().enumerate().filter(|&(_, tail)| tail != 0) {
        // The link to write: the head if the list is now empty, else the last node's.
        let mut link = freelist_head(bucket);
        while get_from_memory::<u32>(link) != 0 {
            link = get_from_memory(link);
        }
        save_to_memory(link, tail);
    }
}

fn snap_and_rects(checks: &mut Checks) {
    for direction in (-2..=10).map(|d: i32| d as u32).chain([u32::MAX, 0x8000_0000, 0x100]) {
        check!(checks, format!("snapToEdge({direction})"), |pole| {
            let mut out = [-1i32; 3];
            match pole {
                Pole::Port => (bftile::snap_to_edge(direction), true),
                Pole::Vanilla => {
                    let returned = unsafe { SNAP_TO_EDGE.vanilla()(out.as_mut_ptr(), direction) };
                    (out, returned == out.as_mut_ptr())
                }
                Pole::Hooked => {
                    let returned = unsafe { SNAP_TO_EDGE.hooked()(out.as_mut_ptr(), direction) };
                    (out, returned == out.as_mut_ptr())
                }
            }
        });
    }

    let values = [0, 1, -1, 7, -7, 100, -100, 12345, i32::MAX, i32::MIN];
    for zoom in [i32::MIN, -8, -3, -2, -1, 0, 1, 2, 3, 8, i32::MAX] {
        for (index, &value) in values.iter().enumerate() {
            let rect = [value, values[(index + 1) % values.len()], values[(index + 3) % values.len()], values[(index + 7) % values.len()]];
            let (dx, dy) = (values[(index + 4) % values.len()], values[(index + 5) % values.len()]);
            check!(checks, format!("scaleRect({rect:?}, {dx}, {dy}, {zoom})"), |pole| {
                let mut out = [0i32; 4];
                let [x0, y0, x1, y1] = rect;
                match pole {
                    Pole::Port => bftile::scale_rect(rect, dx, dy, zoom),
                    Pole::Vanilla => {
                        unsafe { SCALE_RECT.vanilla()(out.as_mut_ptr(), x0, y0, x1, y1, dx, dy, zoom) };
                        out
                    }
                    Pole::Hooked => {
                        unsafe { SCALE_RECT.hooked()(out.as_mut_ptr(), x0, y0, x1, y1, dx, dy, zoom) };
                        out
                    }
                }
            });
        }
    }
}

/// A fence whose image (`+0x74`) has three frames: two rectangles and an empty one.
struct Fence {
    fence: FakeObject<class::ZtFence>,
    _rects: Box<[[i32; 4]; 2]>,
    _frames: Box<[[u32; 3]; 3]>,
}

impl Fence {
    fn new() -> Self {
        let rects = Box::new([[-20, -30, 25, 10], [5, 6, 700, 800]]);
        let frames = Box::new([[rects[0].as_ptr() as u32, 0, 0], [rects[1].as_ptr() as u32, 0, 0], [0, 0, 0]]);
        let mut fence = FakeObject::<class::ZtFence>::new();
        fence.write(0x74, frames.as_ptr() as u32);
        fence.write(0x78, frames.as_ptr() as u32 + 36);
        Fence { fence, _rects: rects, _frames: frames }
    }

    fn set(&mut self, offset_x: i32, offset_y: i32, frame: u32) {
        self.fence.write(0x74 + 0x40, offset_x);
        self.fence.write(0x74 + 0x44, offset_y);
        self.fence.write(0x74 + 0x58, frame);
    }
}

const RECTS: [[i32; 4]; 4] = [[0, 0, 0, 0], [-1000, -1000, 1000, 1000], [50, 60, -50, -60], [i32::MAX, i32::MAX, i32::MIN, i32::MIN]];

fn edges(checks: &mut Checks) {
    let mut fence = Fence::new();
    for frame in [0, 1, 2, 3, 4, u32::MAX] {
        for zoom in [-3, -2, -1, 0, 1, 2, 4] {
            for (rect, (offset_x, offset_y)) in RECTS.into_iter().zip([(0, 0), (100, -50), (-7, 9), (i32::MAX, i32::MIN)]) {
                fence.set(offset_x, offset_y, frame);
                let image = fence.fence.addr() + 0x74;
                check!(checks, format!("expandRect({rect:?}, frame {frame}, zoom {zoom})"), |pole| {
                    let mut target = rect;
                    let address = target.as_mut_ptr() as u32;
                    match pole {
                        Pole::Port => bftile::expand_rect(address, image, zoom),
                        Pole::Vanilla => unsafe { EXPAND_RECT.vanilla()(address as *const u32, image as *const u32, zoom) },
                        Pole::Hooked => unsafe { EXPAND_RECT.hooked()(address as *const u32, image as *const u32, zoom) },
                    }
                    target
                });
            }
        }
    }

    let world = world_manager();
    if world == 0 {
        checks.failures.push("no world manager, addEdge was not exercised".to_string());
        return;
    }
    let real_zoom: i32 = get_from_memory(world + 0x14);
    let fence_address = {
        fence.set(3, -4, 0);
        fence.fence.addr()
    };
    let mut tile = FakeObject::<class::BfTile>::new();
    for zoom in [-2, 0, 1, 2] {
        save_to_memory(world + 0x14, zoom);
        for direction in -3i32..=9 {
            for occupied in [false, true] {
                check!(checks, format!("addEdge({direction}, occupied {occupied}, zoom {zoom})"), |pole| {
                    tile.reset();
                    if occupied {
                        for slot in 0x10..0x34 / 4 * 4 {
                            tile.write(slot, 0x11u8);
                        }
                    } else {
                        tile.write(0x24, [-8i32, -8, 8, 8]);
                    }
                    let added = match pole {
                        Pole::Port => u32::from(bftile::add_edge(tile.addr(), fence_address, direction)),
                        Pole::Vanilla => u32::from(unsafe { ADD_EDGE.vanilla()(tile.addr() as *const u32, fence_address as *const u32, direction as u32) }),
                        Pole::Hooked => u32::from(unsafe { ADD_EDGE.hooked()(tile.addr() as *const u32, fence_address as *const u32, direction as u32) }),
                    };
                    (added & 0xff, words::<TILE_WORDS>(tile.addr()))
                });
                check!(checks, format!("removeEdge({direction}, occupied {occupied})"), |pole| {
                    tile.reset();
                    if occupied {
                        for slot in 0x10..0x34 / 4 * 4 {
                            tile.write(slot, 0x11u8);
                        }
                    }
                    let removed = match pole {
                        Pole::Port => u32::from(bftile::remove_edge(tile.addr(), direction)),
                        Pole::Vanilla => u32::from(unsafe { REMOVE_EDGE.vanilla()(tile.addr() as *const u32, direction as i32) }),
                        Pole::Hooked => u32::from(unsafe { REMOVE_EDGE.hooked()(tile.addr() as *const u32, direction as i32) }),
                    };
                    (removed & 0xff, words::<TILE_WORDS>(tile.addr()))
                });
            }
        }
    }
    save_to_memory(world + 0x14, real_zoom);
}

pub(super) fn list_values(slot: u32) -> Vec<u32> {
    vanilla_list::nodes(get_from_memory(slot)).map(vanilla_list::value).collect()
}

pub(super) fn new_list(slot: u32, values: &[u32]) {
    vanilla_list::construct(slot, WORD_NODE_SIZE);
    for &value in values {
        vanilla_list::push_back(get_from_memory(slot), value);
    }
}

fn in_zoo_and_units(checks: &mut Checks) {
    let mut tile = FakeObject::<class::BfTile>::new();
    let (real_guard, real_dev_mode): (u32, u8) = (get_from_memory(APP_GUARD), get_from_memory(APP + 0x442));
    for flags in [0u8, 0x40, 0xbf, 0xff] {
        tile.write(0x83, flags);
        for dev_mode in [0u8, 1] {
            for guard in [0, APP_GUARD_INIT] {
                for allow in [false, true] {
                    check!(checks, format!("isInZoo(flags {flags:#x}, dev {dev_mode}, guard {guard:#x}, {allow})"), |pole| {
                        save_to_memory(APP_GUARD, guard);
                        save_to_memory(APP + 0x442, dev_mode);
                        let inside = match pole {
                            Pole::Port => u32::from(bftile::is_in_zoo(tile.addr(), allow)),
                            Pole::Vanilla => unsafe { IS_IN_ZOO.vanilla()(tile.addr() as *const u32, i8::from(allow)) },
                            Pole::Hooked => unsafe { IS_IN_ZOO.hooked()(tile.addr() as *const u32, i8::from(allow)) },
                        };
                        (inside, get_from_memory::<u32>(APP_GUARD))
                    });
                }
            }
        }
    }
    save_to_memory(APP_GUARD, real_guard);
    save_to_memory(APP + 0x442, real_dev_mode);

    for unit in [0, 1, 2, 3, 9] {
        check!(checks, format!("removeUnit({unit})"), |pole| {
            tile.reset();
            new_list(tile.addr(), &[1, 2, 1, 3, 1]);
            let change = freelist_change(|| match pole {
                Pole::Port => bftile::remove_unit(tile.addr(), unit),
                Pole::Vanilla => unsafe { REMOVE_UNIT.vanilla()(tile.addr() as *const u32, unit as *const i32) },
                Pole::Hooked => unsafe { REMOVE_UNIT.hooked()(tile.addr() as *const u32, unit as *const i32) },
            });
            let result = (list_values(tile.addr()), tile.read::<u8>(0x85), change);
            vanilla_list::destroy(tile.addr(), WORD_NODE_SIZE);
            result
        });
    }
}

/// A map header and tile array holding only the fields the ported functions touch.
pub(super) struct Map {
    // fake-size-ok: the functions under test reach no further than the overlay list at +0x64.
    header: Vec<u32>,
    pub(super) tiles: Vec<u32>,
    width: i32,
    height: i32,
}

impl Map {
    pub(super) fn new(width: i32, height: i32) -> Self {
        let mut tiles = vec![0u32; (width * height) as usize * TILE_WORDS];
        for (index, tile) in tiles.chunks_mut(TILE_WORDS).enumerate() {
            tile[0x34 / 4] = (index as i32 % width) as u32;
            tile[0x38 / 4] = (index as i32 / width) as u32;
        }
        let mut header = vec![0u32; 0x80 / 4];
        header[0x2c / 4] = width as u32;
        header[0x30 / 4] = height as u32;
        header[0x38 / 4] = tiles.as_ptr() as u32;
        Map { header, tiles, width, height }
    }

    pub(super) fn address(&self) -> u32 {
        self.header.as_ptr() as u32
    }

    pub(super) fn set(&mut self, offset: usize, value: u32) {
        self.header[offset / 4] = value;
    }
}

const COORDINATES: [i32; 20] = [i32::MIN, -1000, -129, -65, -64, -63, -33, -17, -16, -15, -1, 0, 1, 15, 16, 63, 64, 65, 1000, i32::MAX];

fn map_queries(checks: &mut Checks) {
    let positions = [[0, 0, 0], [5, -5, 2], [i32::MAX, i32::MIN, i32::MAX]];
    for direction in (0..=9).chain([0x8000_0000, u32::MAX, 0x100]) {
        for dz in [-1, 0, 5, i32::MAX] {
            for position in positions {
                check!(checks, format!("getNeighbor({position:?}, {direction}, {dz})"), |pole| {
                    // The output aliases the input, as some vanilla callers pass it.
                    let mut buffer = position;
                    let pointer = buffer.as_mut_ptr();
                    match pole {
                        Pole::Port => (bfmap::neighbor(position, direction as usize, dz), true),
                        Pole::Vanilla => {
                            let returned = unsafe { GET_NEIGHBOR_2.vanilla()(pointer, pointer, direction, dz) };
                            (buffer, returned == pointer)
                        }
                        Pole::Hooked => {
                            let returned = unsafe { GET_NEIGHBOR_2.hooked()(pointer, pointer, direction, dz) };
                            (buffer, returned == pointer)
                        }
                    }
                });
            }
        }
    }

    let mut map = Map::new(1, 1);
    let edges = [i32::MIN, -5, -1, 0, 1, 2, 7, 8, 100, i32::MAX];
    for left in edges {
        for right in edges {
            map.set(0x1c, left as u32);
            map.set(0x20, right.wrapping_mul(3) as u32);
            map.set(0x24, right as u32);
            let address = map.address();
            check!(checks, format!("getSelection(left {left}, right {right})"), |pole| {
                let (mut x, mut y, mut size) = (0i32, 0i32, 0u32);
                match pole {
                    Pole::Port => return bfmap::selection(address),
                    Pole::Vanilla => unsafe { GET_SELECTION.vanilla()(address as *const u32, &mut x, &mut y, &mut size) },
                    Pole::Hooked => unsafe { GET_SELECTION.hooked()(address as *const u32, &mut x, &mut y, &mut size) },
                }
                (x, y, size)
            });
        }
    }

    for x in COORDINATES {
        for y in COORDINATES {
            for z in COORDINATES {
                let position = [x, y, z];
                check!(checks, format!("worldToTile({position:?})"), |pole| {
                    let mut out = [0i32; 3];
                    match pole {
                        Pole::Port => (bfmap::world_to_grid(position), true),
                        Pole::Vanilla => {
                            let returned = unsafe { WORLD_TO_TILE.vanilla()(out.as_mut_ptr(), position.as_ptr()) };
                            (out, returned == out.as_ptr())
                        }
                        Pole::Hooked => {
                            let returned = unsafe { WORLD_TO_TILE.hooked()(out.as_mut_ptr(), position.as_ptr()) };
                            (out, returned == out.as_ptr())
                        }
                    }
                });
            }
        }
    }

    for rotation in [0, 1, 2, 3, 4, u32::MAX] {
        for zoom in [-8, -3, -2, -1, 0, 1, 2, 8] {
            map.set(0x10, rotation);
            map.set(0xc, zoom as u32);
            let address = map.address();
            for (index, x) in COORDINATES.into_iter().enumerate() {
                for step in [1, 3, 7] {
                    let position = [x, COORDINATES[(index + step) % COORDINATES.len()], COORDINATES[(index + step * 2) % COORDINATES.len()]];
                    check!(checks, format!("worldToVirtual({position:?}, rotation {rotation}, zoom {zoom})"), |pole| {
                        let mut out = [0i32; 3];
                        match pole {
                            Pole::Port => (bfmap::world_to_virtual(address, position), true),
                            Pole::Vanilla => {
                                let returned = unsafe { WORLD_TO_VIRTUAL.vanilla()(address as *const u32, out.as_mut_ptr(), position.as_ptr()) };
                                (out, returned == out.as_ptr())
                            }
                            Pole::Hooked => {
                                let returned = unsafe { WORLD_TO_VIRTUAL.hooked()(address as *const u32, out.as_mut_ptr(), position.as_ptr()) };
                                (out, returned == out.as_ptr())
                            }
                        }
                    });
                }
            }
        }
    }
}

fn heights(checks: &mut Checks) {
    let in_tile = [-63, -48, -33, -32, -31, -17, -16, -1, 0, 1, 16, 17, 31, 32, 33, 47, 48, 63];
    let mut tile = FakeObject::<class::BfTile>::new();
    for slope in 0..=255u8 {
        tile.write(0x81, slope);
        for x in in_tile {
            for y in in_tile {
                let position = IVec3::new(x, y, 0);
                let vanilla = unsafe { GET_LOCAL_ELEVATION.vanilla()(tile.addr() as *const u32, &position) };
                let port = get_from_memory::<BFTile>(tile.addr() as *const BFTile).get_local_elevation(position);
                checks.compare(|| format!("getLocalElevation(slope {slope:#x}, {x}, {y})"), vanilla, port, port);
            }
        }
    }

    let mut map = Map::new(3, 2);
    let along = [-64, -63, -33, -1, 0, 1, 31, 32, 63, 64, 100, 127, 128, 191, 192, 300];
    let levels = [-33, -17, -16, -15, -1, 0, 1, 15, 16, 100];
    for slope in [0x00, 0x01, 0x04, 0x05, 0x10, 0x11, 0x14, 0x15, 0x19, 0x40, 0x41, 0x44, 0x45, 0x46, 0x50, 0x51, 0x54, 0x64, 0x91, 0xff] {
        for (index, tile) in map.tiles.chunks_mut(TILE_WORDS).enumerate() {
            tile[0x3c / 4] = (index as i32 - 2) as u32;
            tile[0x81 / 4] = (slope as u32) << ((0x81 % 4) * 8);
        }
        let address = map.address();
        for x in along {
            for y in along {
                for z in levels {
                    let position = IVec3::new(x, y, z);
                    check!(checks, format!("getHeightAboveTerrain(slope {slope:#x}, {position:?})"), |pole| match pole {
                        Pole::Port => bfmap::height_above_terrain(address, position.to_array()),
                        Pole::Vanilla => unsafe { GET_HEIGHT_ABOVE_TERRAIN.vanilla()(address as *const u32, &position) },
                        Pole::Hooked => unsafe { GET_HEIGHT_ABOVE_TERRAIN.hooked()(address as *const u32, &position) },
                    });
                    for height in [-100, 0, 7, i32::MAX] {
                        check!(checks, format!("setHeightAboveTerrain(slope {slope:#x}, {position:?}, {height})"), |pole| {
                            let mut moved = position.to_array();
                            let pointer = moved.as_mut_ptr();
                            match pole {
                                Pole::Port => bfmap::set_height_above_terrain(address, pointer as u32, height),
                                Pole::Vanilla => unsafe { SET_HEIGHT_ABOVE_TERRAIN.vanilla()(address as *const u32, pointer as *const u32, height) },
                                Pole::Hooked => unsafe { SET_HEIGHT_ABOVE_TERRAIN.hooked()(address as *const u32, pointer as *const u32, height) },
                            }
                            moved
                        });
                    }
                }
            }
        }
    }
}

fn fence_removal(checks: &mut Checks) {
    let mut map = Map::new(3, 2);
    let mut entity = FakeObject::<class::ZtFence>::new();
    for (x, y) in [(0, 0), (70, 65), (191, 127), (-1, -63), (-64, 0), (192, 0), (0, 128), (1000, 1000)] {
        entity.write(0x114, x);
        entity.write(0x118, y);
        let on_map = (0..map.width).contains(&(x / 64)) && (0..map.height).contains(&(y / 64));
        for rotation in -3i32..=9 {
            // Vanilla faults removing an even edge from a tile off the map.
            if !on_map && rotation % 2 == 0 {
                continue;
            }
            entity.write(0x12c, rotation);
            let (address, entity_address) = (map.address(), entity.addr());
            check!(checks, format!("BFMap::removeEdge(at {x}, {y}, rotation {rotation})"), |pole| {
                map.tiles.iter_mut().enumerate().for_each(|(index, word)| *word = if (4..13).contains(&(index % TILE_WORDS)) { index as u32 } else { 0 });
                match pole {
                    Pole::Port => bfmap::remove_edge(address, entity_address),
                    Pole::Vanilla => unsafe { MAP_REMOVE_EDGE.vanilla()(address as *const u32, entity_address as i32) },
                    Pole::Hooked => unsafe { MAP_REMOVE_EDGE.hooked()(address as *const u32, entity_address as i32) },
                }
                map.tiles.clone()
            });
        }
    }
}

fn overlays(checks: &mut Checks) {
    let mut map = Map::new(1, 1);
    let slot = map.address() + 0x64;
    check!(checks, "addOverlay/removeOverlay sequence".to_string(), |pole| {
        new_list(slot, &[]);
        // So that no pole refills the freelist halfway, which would count as growth.
        let spare: Vec<u32> = (0..16).map(|_| vanilla_pool::allocate_small(WORD_NODE_SIZE)).collect();
        spare.into_iter().for_each(|node| vanilla_pool::free(node, WORD_NODE_SIZE));
        let address = slot - 0x64;
        let mut seen = Vec::new();
        let change = freelist_change(|| {
            for (add, entity) in [(true, 0u32), (true, 10), (true, 20), (true, 10), (true, 30), (false, 0), (false, 10), (false, 99), (false, 30), (true, 40)] {
                let answer = match (add, pole) {
                    (true, Pole::Port) => u32::from(bfmap::add_overlay(address, entity)),
                    (true, Pole::Vanilla) => u32::from(unsafe { ADD_OVERLAY.vanilla()(address as *const u32, entity as i32) }),
                    (true, Pole::Hooked) => u32::from(unsafe { ADD_OVERLAY.hooked()(address as *const u32, entity as i32) }),
                    (false, pole) => {
                        match pole {
                            Pole::Port => bfmap::remove_overlay(address, entity),
                            Pole::Vanilla => unsafe { REMOVE_OVERLAY.vanilla()(address as *const u32, entity as *const i32) },
                            Pole::Hooked => unsafe { REMOVE_OVERLAY.hooked()(address as *const u32, entity as *const i32) },
                        }
                        0
                    }
                };
                seen.push((answer, list_values(slot)));
            }
        });
        vanilla_list::destroy(slot, WORD_NODE_SIZE);
        (seen, change)
    });
    map.set(0x64, 0);
}

/// Refills the freelist for `size`-byte nodes so no pole takes a fresh batch, which would count as growth.
pub(super) fn stock_freelist(size: u32) {
    stock_freelist_with(size, 64);
}

pub(super) fn stock_freelist_with(size: u32, count: usize) {
    let spare: Vec<u32> = (0..count).map(|_| vanilla_pool::allocate_small(size)).collect();
    spare.into_iter().for_each(|node| vanilla_pool::free(node, size));
}

fn units(checks: &mut Checks) {
    let world = world_manager();
    if world == 0 {
        checks.failures.push("no world manager, addUnit was not exercised".to_string());
        return;
    }
    let real_zoom: i32 = get_from_memory(world + 0x14);
    let mut unit = Fence::new();
    let mut tile = FakeObject::<class::BfTile>::new();
    stock_freelist(WORD_NODE_SIZE);
    for zoom in [-2, 0, 1, 3] {
        save_to_memory(world + 0x14, zoom);
        for frame in [0, 1, 2, 3] {
            for (rect, offset) in RECTS.into_iter().zip([(0, 0), (100, -50), (-7, 9), (i32::MAX, i32::MIN)]) {
                unit.set(offset.0, offset.1, frame);
                let entity = unit.fence.addr();
                check!(checks, format!("addUnit(frame {frame}, zoom {zoom}, {rect:?})"), |pole| {
                    tile.reset();
                    tile.write(0x24, rect);
                    new_list(tile.addr(), &[7, 8]);
                    let mut added = false;
                    let change = freelist_change(|| {
                        added = match pole {
                            Pole::Port => bftile::add_unit(tile.addr(), entity),
                            Pole::Vanilla => unsafe { ADD_UNIT.vanilla()(tile.addr() as *const u32, entity as *const u32) },
                            Pole::Hooked => unsafe { ADD_UNIT.hooked()(tile.addr() as *const u32, entity as *const u32) },
                        }
                    });
                    let values = list_values(tile.addr());
                    vanilla_list::destroy(tile.addr(), WORD_NODE_SIZE);
                    // The first word is the list's sentinel, a fresh allocation in every pole.
                    (added, values, words::<TILE_WORDS>(tile.addr())[1..].to_vec(), change)
                });
            }
        }
    }
    save_to_memory(world + 0x14, real_zoom);
}

fn fence_placement(checks: &mut Checks) {
    let mut map = Map::new(3, 2);
    let mut fence = Fence::new();
    fence.set(3, -4, 0);
    for (x, y) in [(0, 0), (70, 65), (191, 127), (-1, -63), (-64, 0), (192, 0), (0, 128), (i32::MIN, i32::MAX)] {
        fence.fence.write(0x114, x);
        fence.fence.write(0x118, y);
        for direction in -3i32..=9 {
            for occupied in [false, true] {
                let (address, entity) = (map.address(), fence.fence.addr());
                check!(checks, format!("BFMap::addEdge(at {x}, {y}, direction {direction}, occupied {occupied})"), |pole| {
                    map.tiles.iter_mut().enumerate().for_each(|(index, word)| *word = if occupied && (5..9).contains(&(index % TILE_WORDS)) { 0x1111 } else { 0 });
                    for (index, tile) in map.tiles.chunks_mut(TILE_WORDS).enumerate() {
                        tile[0x34 / 4] = (index as i32 % 3) as u32;
                        tile[0x38 / 4] = (index as i32 / 3) as u32;
                    }
                    let added = match pole {
                        Pole::Port => u32::from(bfmap::add_edge(address, entity, direction as u32)),
                        Pole::Vanilla => u32::from(unsafe { MAP_ADD_EDGE.vanilla()(address as *const u32, entity as i32, direction as u32) }),
                        Pole::Hooked => u32::from(unsafe { MAP_ADD_EDGE.hooked()(address as *const u32, entity as i32, direction as u32) }),
                    };
                    (added & 0xff, map.tiles.clone())
                });
            }
        }
        let (address, port_answer) = (map.address(), bfmap::add_edge(map.address(), 0, 0));
        let vanilla_answer = u32::from(unsafe { MAP_ADD_EDGE.vanilla()(address as *const u32, 0, 0) });
        checks.compare(|| "BFMap::addEdge(null)".to_string(), vanilla_answer, u32::from(port_answer), u32::from(port_answer));
    }
}

/// A node's colour and key, then its subtrees, in pre-order; `None` marks a missing child.
fn tree_shape(node: u32, shape: &mut Vec<Option<(u8, u32)>>) {
    if node == 0 {
        shape.push(None);
        return;
    }
    shape.push(Some((get_from_memory(node), get_from_memory(node + 0x10))));
    tree_shape(get_from_memory(node + 8), shape);
    tree_shape(get_from_memory(node + 0xc), shape);
}

fn shadows(checks: &mut Checks) {
    let mut map = Map::new(1, 1);
    let address = map.address();
    let container = address + 0x68;
    stock_freelist(SET_NODE_SIZE);
    // Scattered keys with repeats, then every other one removed, then all of them.
    let keys: Vec<u32> = (0..48u32).map(|index| (index.wrapping_mul(29) % 41 + 1) * 4).chain([u32::MAX, 0x8000_0000, 4]).collect();
    check!(checks, "addShadow/removeShadow sequence".to_string(), |pole| {
        let head = vanilla_pool::allocate_small(SET_NODE_SIZE);
        save_to_memory(head, 0u32);
        save_to_memory(head + 4, 0u32);
        save_to_memory(head + 8, head);
        save_to_memory(head + 0xc, head);
        save_to_memory(container, [head, 0]);

        let mut present = std::collections::BTreeSet::new();
        let mut seen = Vec::new();
        let adds = std::iter::once(0).chain(keys.iter().copied()).map(|key| (true, key));
        let removes = keys.iter().copied().step_by(2).chain(keys.iter().copied()).map(|key| (false, key));
        let change = freelist_change(|| {
            for (add, key) in adds.chain(removes) {
                let answer = if add {
                    if key != 0 {
                        present.insert(key);
                    }
                    match pole {
                        Pole::Port => u32::from(bfmap::add_shadow(address, key)),
                        Pole::Vanilla => u32::from(unsafe { ADD_SHADOW.vanilla()(address as *const u32, key as *const std::ffi::c_void) }),
                        Pole::Hooked => u32::from(unsafe { ADD_SHADOW.hooked()(address as *const u32, key as *const std::ffi::c_void) }),
                    }
                } else {
                    // Vanilla corrupts the tree removing a key that is not in it.
                    if !present.remove(&key) {
                        continue;
                    }
                    match pole {
                        Pole::Port => bfmap::remove_shadow(address, key),
                        Pole::Vanilla => unsafe { REMOVE_SHADOW.vanilla()(address as *const u32, key) },
                        Pole::Hooked => unsafe { REMOVE_SHADOW.hooked()(address as *const u32, key) },
                    }
                    0
                };
                let mut shape = Vec::new();
                tree_shape(get_from_memory(head + 4), &mut shape);
                let ends = [head + 8, head + 0xc].map(|slot| {
                    let node: u32 = get_from_memory(slot);
                    (node != head).then(|| get_from_memory::<u32>(node + 0x10))
                });
                seen.push((answer, get_from_memory::<u32>(container + 4), ends, shape));
            }
        });
        rb_tree_destroy(container, SET_NODE_SIZE);
        (seen, change)
    });

    // Removing an absent key, which only the port survives.
    let head = vanilla_pool::allocate_small(SET_NODE_SIZE);
    save_to_memory(head, 0u32);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(container, [head, 0]);
    bfmap::add_shadow(address, 8);
    let before = (words::<4>(head), get_from_memory::<u32>(container + 4));
    bfmap::remove_shadow(address, 12);
    bfmap::remove_shadow(address, 0);
    let after = (words::<4>(head), get_from_memory::<u32>(container + 4));
    checks.compare(|| "removeShadow(absent)".to_string(), before, after, after);
    rb_tree_destroy(container, SET_NODE_SIZE);
    map.set(0x68, 0);
    map.set(0x6c, 0);
}

/// Runs a call that fills a `vector` header and returns its words, its spare capacity and the freelist change, then
/// frees the buffer.
pub(super) fn filled_vector(fill: impl FnOnce(u32)) -> (Vec<u32>, u32, Vec<isize>) {
    let mut header = [0u32; 3];
    let out = header.as_mut_ptr() as u32;
    let change = freelist_change(|| fill(out));
    let [begin, end, capacity_end] = header;
    let values = (begin..end).step_by(4).map(get_from_memory::<u32>).collect();
    vanilla_pool::free(begin, capacity_end - begin);
    (values, capacity_end - end, change)
}

fn check_tile_neighbors(checks: &mut Checks, map: u32, tile: u32) {
    let map_pointer = map as *const u32;
    check!(checks, format!("getNeighbors(tile {tile:#x})"), |pole| filled_vector(|out| match pole {
        Pole::Port => bfmap::write_neighbors(map, out, tile),
        Pole::Vanilla => assert_eq!(unsafe { GET_NEIGHBORS_0.vanilla()(map_pointer, out as *const u32, tile as i32) }, out as *const u32),
        Pole::Hooked => assert_eq!(unsafe { GET_NEIGHBORS_0.hooked()(map_pointer, out as *const u32, tile as i32) }, out as *const u32),
    }));
    check!(checks, format!("getAllNeighbors(tile {tile:#x})"), |pole| filled_vector(|out| match pole {
        Pole::Port => bfmap::write_all_neighbors(map, out, tile),
        Pole::Vanilla => assert_eq!(unsafe { GET_ALL_NEIGHBORS.vanilla()(map_pointer, out as *const u32, tile as i32) }, out as *const u32),
        Pole::Hooked => assert_eq!(unsafe { GET_ALL_NEIGHBORS.hooked()(map_pointer, out as *const u32, tile as i32) }, out as *const u32),
    }));
}

fn check_position_neighbors(checks: &mut Checks, map: u32, position: [i32; 3], dz: i32) {
    let map_pointer = map as *const u32;
    check!(checks, format!("getNeighbors({position:?}, {dz})"), |pole| filled_vector(|out| match pole {
        Pole::Port => bfmap::write_position_neighbors(out, position, dz),
        Pole::Vanilla => assert_eq!(unsafe { GET_NEIGHBORS_1.vanilla()(map_pointer, out as *const i32, position.as_ptr(), dz) }, out as *const u32),
        Pole::Hooked => assert_eq!(unsafe { GET_NEIGHBORS_1.hooked()(map_pointer, out as *const i32, position.as_ptr(), dz) }, out as *const u32),
    }));
}

fn neighbor_vectors(checks: &mut Checks) {
    let map = Map::new(4, 3);
    for size in [16, 32, 48] {
        stock_freelist(size);
    }
    for tile in (0..12).map(|index| bfmap::get_tile_at(map.address(), index % 4, index / 4)).chain([0]) {
        check_tile_neighbors(checks, map.address(), tile);
    }
    for position in [[0, 0, 0], [5, -5, 2], [-1, 1, -1], [i32::MAX, i32::MIN, i32::MAX]] {
        for dz in [-1, 0, 1, i32::MAX] {
            check_position_neighbors(checks, map.address(), position, dz);
        }
    }
}

/// An empty tree of tile-terrain nodes at `container`, then `count` entries.
pub(super) fn new_terrain_tree(container: u32, count: i32) {
    let head = vanilla_pool::allocate_small(TERRAIN_NODE_SIZE);
    save_to_memory(head, 0u32);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(container, head);
    save_to_memory(container + 4, 0u32);
    for key in 0..count {
        rb_int_map_insert_words(container, key.wrapping_mul(37) % 101, &[0; 6]);
    }
}

/// A tree's size and whether its head links are those of an empty tree.
fn tree_state(container: u32) -> (u32, bool) {
    let head: u32 = get_from_memory(container);
    let [_, root, left, right] = words::<4>(head);
    (get_from_memory(container + 4), root == 0 && left == head && right == head)
}

fn terrain_clear(checks: &mut Checks) {
    let mut map = Map::new(1, 1);
    let address = map.address();
    for (saved, pending, listed) in [(0, 0, 0), (20, 7, 5), (1, 40, 1), (33, 0, 9)] {
        for flag in [false, true] {
            check!(checks, format!("clearTileTerrain({flag}) with {saved} saved, {pending} pending, {listed} listed"), |pole| {
                new_terrain_tree(address + 0x3c, saved);
                new_terrain_tree(address + 0x4c, pending);
                new_list(address + 0x48, &(1..=listed).collect::<Vec<u32>>());
                let change = freelist_change(|| match pole {
                    Pole::Port => bfmap::clear_tile_terrain(address, flag),
                    Pole::Vanilla => unsafe { CLEAR_TILE_TERRAIN.vanilla()(address as *const u32, i8::from(flag)) },
                    Pole::Hooked => unsafe { CLEAR_TILE_TERRAIN.hooked()(address as *const u32, i8::from(flag)) },
                });
                let result = (tree_state(address + 0x3c), tree_state(address + 0x4c), list_values(address + 0x48), change);
                rb_tree_destroy(address + 0x3c, TERRAIN_NODE_SIZE);
                rb_tree_destroy(address + 0x4c, TERRAIN_NODE_SIZE);
                vanilla_list::destroy(address + 0x48, WORD_NODE_SIZE);
                result
            });
        }
    }
    for offset in [0x3c, 0x40, 0x48, 0x4c, 0x50] {
        map.set(offset, 0);
    }
}

fn check_proper_directions(checks: &mut Checks, from: u32, to: u32) {
    let position = |tile: u32| (tile != 0).then(|| words::<2>(tile + 0x34).map(|word| word as i32));
    check!(checks, format!("getProperDirection({:?}, {:?})", position(from), position(to)), |pole| filled_vector(|out| {
        let pointer = out as *const c_void;
        match pole {
            Pole::Port => bfmap::write_proper_directions(out, from, to),
            Pole::Vanilla => assert_eq!(unsafe { GET_PROPER_DIRECTION.vanilla()(pointer, from as i32, to as i32) }, pointer),
            Pole::Hooked => assert_eq!(unsafe { GET_PROPER_DIRECTION.hooked()(pointer, from as i32, to as i32) }, pointer),
        }
    }));
}

fn proper_directions(checks: &mut Checks) {
    let map = Map::new(2, 1);
    let [from, to] = [0, 1].map(|x| bfmap::get_tile_at(map.address(), x, 0));
    stock_freelist(16);
    let extremes = [i32::MIN, i32::MIN + 1, -1, 0, 1, i32::MAX];
    let near = (-6..=6).flat_map(|x| (-6..=6).map(move |y| (x, y)));
    let far = extremes.iter().flat_map(|&x| extremes.iter().map(move |&y| (x, y)));
    for (x, y) in near.chain(far) {
        for [origin_x, origin_y] in [[0i32, 0], [7, -3]] {
            save_to_memory(from + 0x34, [origin_x, origin_y]);
            save_to_memory(to + 0x34, [origin_x.wrapping_add(x), origin_y.wrapping_add(y)]);
            check_proper_directions(checks, from, to);
        }
    }
    for (from, to) in [(0, to), (from, 0), (0, 0), (from, from)] {
        check_proper_directions(checks, from, to);
    }
}

fn save_tile_terrain(pole: Pole, map: u32, tile: u32) {
    match pole {
        Pole::Port => bfmap::save_tile_terrain(map, tile),
        Pole::Vanilla => unsafe { SAVE_TILE_TERRAIN.vanilla()(map as *const u32, tile as *const u32) },
        Pole::Hooked => unsafe { SAVE_TILE_TERRAIN.hooked()(map as *const u32, tile as *const u32) },
    }
}

pub(super) type TerrainTree = (u32, Vec<Option<(u8, u32)>>, Vec<(u32, [u32; 6])>);

/// A terrain map's size, shape and records, without the record byte vanilla leaves unset.
pub(super) fn terrain_tree(container: u32) -> TerrainTree {
    let head: u32 = get_from_memory(container);
    let mut shape = Vec::new();
    tree_shape(get_from_memory(head + 4), &mut shape);
    let records = walk_nodes(head)
        .map(|node| {
            let mut record = words::<6>(node + 0x14);
            record[4] &= 0x00ff_ffff;
            (get_from_memory(node + 0x10), record)
        })
        .collect();
    (get_from_memory(container + 4), shape, records)
}

fn terrain_save(checks: &mut Checks) {
    const COUNT: usize = 64;
    let mut map = Map::new(1, 1);
    let address = map.address();
    let tiles = Map::new(COUNT as i32, 1);
    let tile = |index: usize| bfmap::get_tile_at(tiles.address(), index as i32, 0);
    let set_up = || {
        for index in 0..COUNT {
            let seed = (index as u32).wrapping_mul(0x9e37_79b9);
            // Positions that repeat, and some whose key wraps.
            let position = match index % 16 {
                13 => [-1i32, -1],
                14 => [0x10000, 5],
                15 => [0x8000, -7],
                _ => [(index * 7 % 3) as i32, (index * 29 % 101) as i32],
            };
            save_to_memory(tile(index) + 0x34, position);
            save_to_memory(tile(index) + 0x3c, index as i32 - 30);
            save_to_memory(tile(index) + 0x4c, seed.rotate_left(7));
            // +0x80..+0x83 hold the slope byte at +0x81; +0x85 is the flag byte.
            save_to_memory(tile(index) + 0x80, seed);
            save_to_memory(tile(index) + 0x85, (seed >> 24) as u8);
        }
    };
    // More than the seeded and saved entries of both trees together.
    stock_freelist_with(TERRAIN_NODE_SIZE, 512);
    for (saved, pending) in [(0, 0), (20, 7), (1, 40), (90, 90)] {
        check!(checks, format!("saveTileTerrain with {saved} saved, {pending} pending"), |pole| {
            set_up();
            new_terrain_tree(address + 0x3c, saved);
            new_terrain_tree(address + 0x4c, pending);
            let change = freelist_change(|| {
                for index in 0..COUNT {
                    save_tile_terrain(pole, address, tile(index));
                }
                // A second save after the terrain changed keeps the first record.
                for index in 0..COUNT {
                    save_to_memory(tile(index) + 0x3c, 100 + index as i32);
                    save_tile_terrain(pole, address, tile(index));
                }
            });
            let flags: Vec<u8> = (0..COUNT).map(|index| get_from_memory(tile(index) + 0x85)).collect();
            let result = (terrain_tree(address + 0x3c), terrain_tree(address + 0x4c), flags, change);
            rb_tree_destroy(address + 0x3c, TERRAIN_NODE_SIZE);
            rb_tree_destroy(address + 0x4c, TERRAIN_NODE_SIZE);
            result
        });
    }
    for offset in [0x3c, 0x40, 0x4c, 0x50] {
        map.set(offset, 0);
    }
}

fn run_compute_image_size(pole: Pole, this: u32) -> [i32; 4] {
    match pole {
        Pole::Port => crate::bfterrainimage::compute_image_size(this),
        Pole::Vanilla => unsafe { COMPUTE_IMAGE_SIZE.vanilla()(this as *const std::ffi::c_void) },
        Pole::Hooked => unsafe { COMPUTE_IMAGE_SIZE.hooked()(this as *const std::ffi::c_void) },
    }
    get_from_memory(this + 0x1c)
}

fn image_sizes(checks: &mut Checks) {
    // `{width, height, x origin, y origin}` headers, the width's top bit being a flag.
    let headers: [[u16; 4]; 6] = [[40, 30, 0, 0], [0x8000 | 64, 32, 10, 20], [1, 1, -100i16 as u16, -200i16 as u16], [0x7fff, 0xffff, 0x7fff, 0x8000], [0, 0, 5, 5], [200, 90, 100, 45]];
    let images: Vec<[u32; 6]> = headers.iter().map(|header| [0, 0, 0, 0, 0, header.as_ptr() as u32]).collect();
    let image = |index: usize| images[index % images.len()].as_ptr() as u32;
    for sources in 0u32..64 {
        for shift in 0..headers.len() {
            let pick = |bit: u32, index: usize| if sources & (1 << bit) != 0 { image(index + shift) } else { 0 };
            let overlays: [[u32; 3]; 3] = [[pick(1, 1), -40i32 as u32, 70], [0, 1000, 1000], [pick(2, 2), 300, -90i32 as u32]];
            // fake-size-ok: computeImageSize reaches no further than the rectangle ending at +0x2c.
            let mut this = vec![0u32; 0x40 / 4];
            this[0] = overlays.as_ptr() as u32;
            this[1] = overlays.as_ptr() as u32 + if sources & 0b110 != 0 { 36 } else { 0 };
            this[0xc / 4] = pick(0, 0);
            this[0x14 / 4] = pick(3, 3);
            this[0x18 / 4] = pick(4, 4);
            let address = this.as_mut_ptr() as u32;
            check!(checks, format!("computeImageSize(sources {sources:#b}, shift {shift})"), |pole| {
                save_to_memory(address + 0x1c, [1i32, 2, 3, 4]);
                run_compute_image_size(pole, address)
            });
        }
    }
}

pub(crate) fn run_map_writers_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    snap_and_rects(&mut checks);
    edges(&mut checks);
    in_zoo_and_units(&mut checks);
    map_queries(&mut checks);
    heights(&mut checks);
    fence_removal(&mut checks);
    overlays(&mut checks);
    terrain_clear(&mut checks);
    image_sizes(&mut checks);
    units(&mut checks);
    fence_placement(&mut checks);
    shadows(&mut checks);
    neighbor_vectors(&mut checks);
    proper_directions(&mut checks);
    terrain_save(&mut checks);
    finish_test(&format!("MAP_WRITERS_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

pub(crate) fn run_map_writers_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_WRITERS_LIVE";
    let mut checks = Checks::default();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), checks.failures, failure_log);
    };
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
    for size in [16, 32, 48] {
        stock_freelist(size);
    }
    let mut live_tiles = Vec::new();
    let centre = bfmap::get_tile_at(map, width / 2, height / 2);
    let mut tiles = 0;
    for y in 0..height {
        for x in 0..width {
            let tile = bfmap::get_tile_at(map, x, y);
            if tile == 0 {
                continue;
            }
            tiles += 1;
            for allow in [false, true] {
                check!(checks, format!("isInZoo(tile {x}, {y}, {allow})"), |pole| match pole {
                    Pole::Port => u32::from(bftile::is_in_zoo(tile, allow)),
                    Pole::Vanilla => unsafe { IS_IN_ZOO.vanilla()(tile as *const u32, i8::from(allow)) },
                    Pole::Hooked => unsafe { IS_IN_ZOO.hooked()(tile as *const u32, i8::from(allow)) },
                });
            }
            check!(checks, format!("computeImageSize(tile {x}, {y})"), |pole| run_compute_image_size(pole, tile + 0x50));
            check_tile_neighbors(&mut checks, map, tile);
            check_position_neighbors(&mut checks, map, [x, y, 0], 0);
            check_proper_directions(&mut checks, tile, centre);
            check_proper_directions(&mut checks, centre, tile);
            live_tiles.push(tile);
        }
    }

    // Every live tile recorded into the empty maps of a standalone map header, restoring the live tiles' flags.
    let mut view = Map::new(1, 1);
    let view_address = view.address();
    check!(checks, "saveTileTerrain(every live tile)".to_string(), |pole| {
        new_terrain_tree(view_address + 0x3c, 0);
        new_terrain_tree(view_address + 0x4c, 0);
        let flags: Vec<u8> = live_tiles
            .iter()
            .map(|&tile| {
                let before: u8 = get_from_memory(tile + 0x85);
                save_tile_terrain(pole, view_address, tile);
                let after: u8 = get_from_memory(tile + 0x85);
                save_to_memory(tile + 0x85, before);
                after
            })
            .collect();
        let result = (terrain_tree(view_address + 0x3c), terrain_tree(view_address + 0x4c), flags);
        rb_tree_destroy(view_address + 0x3c, TERRAIN_NODE_SIZE);
        rb_tree_destroy(view_address + 0x4c, TERRAIN_NODE_SIZE);
        result
    });
    for offset in [0x3c, 0x40, 0x4c, 0x50] {
        view.set(offset, 0);
    }

    check!(checks, "getSelection(live map)".to_string(), |pole| {
        let (mut x, mut y, mut size) = (0i32, 0i32, 0u32);
        match pole {
            Pole::Port => return bfmap::selection(map),
            Pole::Vanilla => unsafe { GET_SELECTION.vanilla()(map as *const u32, &mut x, &mut y, &mut size) },
            Pole::Hooked => unsafe { GET_SELECTION.hooked()(map as *const u32, &mut x, &mut y, &mut size) },
        }
        (x, y, size)
    });

    let world = globals().ztworldmgr();
    let mut entities = 0;
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity == 0 {
            continue;
        }
        entities += 1;
        let position: [i32; 3] = get_from_memory(entity + 0x114);
        check!(checks, format!("worldToVirtual(live {position:?})"), |pole| {
            let mut out = [0i32; 3];
            match pole {
                Pole::Port => return bfmap::world_to_virtual(map, position),
                Pole::Vanilla => unsafe { WORLD_TO_VIRTUAL.vanilla()(map as *const u32, out.as_mut_ptr(), position.as_ptr()) },
                Pole::Hooked => unsafe { WORLD_TO_VIRTUAL.hooked()(map as *const u32, out.as_mut_ptr(), position.as_ptr()) },
            };
            out
        });
        let at = IVec3::from_array(position);
        check!(checks, format!("getHeightAboveTerrain(live {position:?})"), |pole| match pole {
            Pole::Port => bfmap::height_above_terrain(map, position),
            Pole::Vanilla => unsafe { GET_HEIGHT_ABOVE_TERRAIN.vanilla()(map as *const u32, &at) },
            Pole::Hooked => unsafe { GET_HEIGHT_ABOVE_TERRAIN.hooked()(map as *const u32, &at) },
        });
    }
    if tiles == 0 || entities == 0 {
        checks.failures.push(format!("nothing to compare: {tiles} tiles, {entities} entities"));
    }

    finish_test(&format!("{test_name} ({tiles} tiles, {entities} entities, {} cases)", checks.cases), checks.failures, failure_log)
}
