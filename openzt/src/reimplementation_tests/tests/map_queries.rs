//! Compares the read-only tile and position queries (`openzt/src/bftile.rs` and the query section of
//! `openzt/src/bfmap.rs`) against vanilla, with the same three poles as `map_writers`. The detours themselves are covered
//! by `BFMAP_DETOURS_ENABLED` and `MAP_WRITERS_DETOURS_ENABLED`.
//!
//! - `MAP_QUERIES_FIXTURE`: standalone tiles and maps, and fake occupants that record the order they are asked in.
//! - `MAP_QUERIES_LIVE`: every tile of the live map with its live occupants and units.

use std::sync::Mutex;

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfmap::{GET_SELECTION_FOR_DRAWING, GET_SUBTILE_QUADRANT, TILE_IN_SELECTION, WORLD_TO_TILE_OFFSET, WORLD_TO_TILE_PTR},
    bftile::{CAN_CHANGE_SHAPE, GET_MAX_ELEVATION, GET_MIN_ELEVATION, HAS_UNIT, IS_CLEAR_FOR_WALK, IS_CLEAR_FOR_WALK_BY},
};

use super::map_writers::{check, filled_vector, stock_freelist, Checks, Map, Pole, TILE_WORDS};
use crate::bfentity::{geometry::world_map, APP, APP_GUARD, APP_GUARD_INIT};
use crate::bfmap::{self, GET_ALL_NEIGHBORS_0X420E06, VIRTUAL_TO_WORLD};
use crate::bftile::{self, CAN_CHANGE_ELEVATION};
use crate::globals::globals;
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};

/// The virtual calls made on fake entities, as `(slot, entity, argument)`.
static CALLS: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

/// Where a fake entity keeps what its virtual methods answer.
const ANSWER: usize = 0x200;
const SCREEN_RECT: usize = 0x204;
const FOOTPRINT: usize = 0x214;
/// Whether the screen rectangle is returned through the caller's buffer rather than from the entity itself.
const RECT_BY_BUFFER: usize = 0x220;

fn record(slot: u32, entity: u32, argument: u32) {
    CALLS.lock().unwrap().push((slot, entity, argument));
}

unsafe extern "thiscall" fn is_walkable(this: u32) -> u32 {
    record(0xb4, this, 0);
    get_from_memory(this + ANSWER as u32)
}

unsafe extern "thiscall" fn is_walkable_by(this: u32, unit: u32) -> u32 {
    record(0xb8, this, unit);
    get_from_memory(this + ANSWER as u32)
}

unsafe extern "thiscall" fn get_screen_rect(this: u32, out: *mut i32) -> *const i32 {
    record(0x24, this, 0);
    let own = this + SCREEN_RECT as u32;
    if get_from_memory::<u32>(this + RECT_BY_BUFFER as u32) == 0 {
        return own as *const i32;
    }
    save_to_memory(out as u32, get_from_memory::<[i32; 4]>(own));
    out
}

unsafe extern "thiscall" fn get_footprint(this: u32, _out: *mut i32, flag: u32) -> *const i32 {
    record(0x94, this, flag & 0xff);
    (this + FOOTPRINT as u32) as *const i32
}

struct Entities {
    entities: Vec<FakeObject<class::AnyEntity>>,
    _vtable: Box<[u32; 0x200 / 4]>,
}

impl Entities {
    fn new(count: usize) -> Self {
        let mut vtable = Box::new([0u32; 0x200 / 4]);
        vtable[0x24 / 4] = get_screen_rect as *const () as u32;
        vtable[0x94 / 4] = get_footprint as *const () as u32;
        vtable[0xb4 / 4] = is_walkable as *const () as u32;
        vtable[0xb8 / 4] = is_walkable_by as *const () as u32;
        let entities = (0..count)
            .map(|_| {
                let mut entity = FakeObject::<class::AnyEntity>::new();
                entity.write(0, vtable.as_ptr() as u32);
                entity
            })
            .collect();
        Entities { entities, _vtable: vtable }
    }
}

/// Runs `call` and returns its answer with the virtual calls it made.
fn recorded<T>(call: impl FnOnce() -> T) -> (T, Vec<(u32, u32, u32)>) {
    CALLS.lock().unwrap().clear();
    let answer = call();
    (answer, std::mem::take(&mut *CALLS.lock().unwrap()))
}

fn clear_for_walk(pole: Pole, tile: u32) -> bool {
    match pole {
        Pole::Port => bftile::is_clear_for_walk(tile),
        Pole::Vanilla => unsafe { IS_CLEAR_FOR_WALK.vanilla()(tile as *const u32) },
        Pole::Hooked => unsafe { IS_CLEAR_FOR_WALK.hooked()(tile as *const u32) },
    }
}

fn clear_for_walk_by(pole: Pole, tile: u32, unit: u32) -> bool {
    match pole {
        Pole::Port => bftile::is_clear_for_walk_by(tile, unit),
        Pole::Vanilla => unsafe { IS_CLEAR_FOR_WALK_BY.vanilla()(tile as *const u32, unit as *const u32) },
        Pole::Hooked => unsafe { IS_CLEAR_FOR_WALK_BY.hooked()(tile as *const u32, unit as *const u32) },
    }
}

fn has_unit(pole: Pole, tile: u32, rect: [i32; 4]) -> bool {
    let [left, top, right, bottom] = rect;
    match pole {
        Pole::Port => bftile::has_unit(tile, rect),
        Pole::Vanilla => unsafe { HAS_UNIT.vanilla()(tile as *const u32, left, top, right, bottom) },
        Pole::Hooked => unsafe { HAS_UNIT.hooked()(tile as *const u32, left, top, right, bottom) },
    }
}

fn can_change_elevation(pole: Pole, tile: u32) -> bool {
    match pole {
        Pole::Port => bftile::can_change_elevation(tile),
        Pole::Vanilla => unsafe { CAN_CHANGE_ELEVATION.vanilla()(tile as *const std::ffi::c_void) },
        Pole::Hooked => unsafe { CAN_CHANGE_ELEVATION.hooked()(tile as *const std::ffi::c_void) },
    }
}

fn can_change_shape(pole: Pole, tile: u32) -> u32 {
    match pole {
        Pole::Port => u32::from(bftile::can_change_shape(tile)),
        Pole::Vanilla => u32::from(unsafe { CAN_CHANGE_SHAPE.vanilla()(tile as *const u32) }),
        Pole::Hooked => u32::from(unsafe { CAN_CHANGE_SHAPE.hooked()(tile as *const u32) }),
    }
}

fn elevation_range(pole: Pole, tile: u32) -> (i32, i32) {
    let tile_pointer = tile as *const u32;
    match pole {
        Pole::Port => (bftile::min_elevation(tile), bftile::max_elevation(tile)),
        Pole::Vanilla => unsafe { (GET_MIN_ELEVATION.vanilla()(tile_pointer), GET_MAX_ELEVATION.vanilla()(tile_pointer)) },
        Pole::Hooked => unsafe { (GET_MIN_ELEVATION.hooked()(tile_pointer), GET_MAX_ELEVATION.hooked()(tile_pointer)) },
    }
}

fn selection_for_drawing(pole: Pole, map: u32) -> (i32, i32, i32) {
    let (mut x, mut y, mut size) = (0i32, 0i32, 0i32);
    match pole {
        Pole::Port => return bfmap::selection_for_drawing(map),
        Pole::Vanilla => unsafe { GET_SELECTION_FOR_DRAWING.vanilla()(map as *const u32, &mut x, &mut y, &mut size) },
        Pole::Hooked => unsafe { GET_SELECTION_FOR_DRAWING.hooked()(map as *const u32, &mut x, &mut y, &mut size) },
    }
    (x, y, size)
}

fn tile_in_selection(pole: Pole, map: u32, tile: u32) -> i32 {
    match pole {
        Pole::Port => i32::from(bfmap::tile_in_selection(map, tile)),
        Pole::Vanilla => i32::from(unsafe { TILE_IN_SELECTION.vanilla()(map as *const u32, tile as *const u32) }),
        Pole::Hooked => i32::from(unsafe { TILE_IN_SELECTION.hooked()(map as *const u32, tile as *const u32) }),
    }
}

fn subtile_quadrant(pole: Pole, x: i32, y: i32) -> i32 {
    let position = [x as u32, y as u32];
    match pole {
        Pole::Port => bfmap::subtile_quadrant(x, y),
        Pole::Vanilla => unsafe { GET_SUBTILE_QUADRANT.vanilla()(position.as_ptr()) },
        Pole::Hooked => unsafe { GET_SUBTILE_QUADRANT.hooked()(position.as_ptr()) },
    }
}

fn tile_under_position(pole: Pole, map: u32, position: [i32; 3]) -> u32 {
    let vector = IVec3::from_array(position);
    match pole {
        Pole::Port => bfmap::world_to_tile_ptr(map, position),
        Pole::Vanilla => unsafe { WORLD_TO_TILE_PTR.vanilla()(map as *const u32, &vector) as u32 },
        Pole::Hooked => unsafe { WORLD_TO_TILE_PTR.hooked()(map as *const u32, &vector) as u32 },
    }
}

/// The offset in a fresh buffer and in the buffer holding the position itself, with whether each call answered its
/// output pointer.
fn offset_in_tile(pole: Pole, map: u32, position: [i32; 3]) -> ([i32; 3], [i32; 3], bool) {
    if let Pole::Port = pole {
        let offset = bfmap::world_to_tile_offset(position);
        return (offset, offset, true);
    }
    let call = |out: *mut IVec3, input: *const IVec3| unsafe {
        match pole {
            Pole::Vanilla => WORLD_TO_TILE_OFFSET.vanilla()(map as *const u32, out, input),
            _ => WORLD_TO_TILE_OFFSET.hooked()(map as *const u32, out, input),
        }
    };
    let input = IVec3::from_array(position);
    let (mut fresh, mut aliased) = (IVec3::ZERO, input);
    let fresh_pointer = &raw mut fresh;
    let aliased_pointer = &raw mut aliased;
    let answered = std::ptr::eq(call(fresh_pointer, &input), fresh_pointer) && std::ptr::eq(call(aliased_pointer, aliased_pointer), aliased_pointer);
    (fresh.to_array(), aliased.to_array(), answered)
}

fn virtual_to_world(pole: Pole, map: u32, screen: [i32; 3]) -> ([i32; 3], bool) {
    let mut out = [-1i32; 3];
    match pole {
        Pole::Port => (bfmap::virtual_to_world(map, screen), true),
        Pole::Vanilla => {
            let returned = unsafe { VIRTUAL_TO_WORLD.vanilla()(map as *const u32, out.as_mut_ptr().cast(), screen.as_ptr().cast()) };
            (out, std::ptr::eq(returned, out.as_ptr().cast()))
        }
        Pole::Hooked => {
            let returned = unsafe { VIRTUAL_TO_WORLD.hooked()(map as *const u32, out.as_mut_ptr().cast(), screen.as_ptr().cast()) };
            (out, std::ptr::eq(returned, out.as_ptr().cast()))
        }
    }
}

fn check_all_position_neighbors(checks: &mut Checks, map: u32, position: [i32; 3], dz: i32) {
    let map_pointer = map as *const u32;
    check!(checks, format!("getAllNeighbors({position:?}, {dz})"), |pole| filled_vector(|out| {
        let out = out as *mut u32;
        match pole {
            Pole::Port => bfmap::write_all_position_neighbors(out as u32, position, dz),
            Pole::Vanilla => assert_eq!(unsafe { GET_ALL_NEIGHBORS_0X420E06.vanilla()(map_pointer, out.cast(), position.as_ptr().cast(), dz) }, out.cast()),
            Pole::Hooked => assert_eq!(unsafe { GET_ALL_NEIGHBORS_0X420E06.hooked()(map_pointer, out.cast(), position.as_ptr().cast(), dz) }, out.cast()),
        }
    }));
}

fn walking(checks: &mut Checks) {
    let mut fakes = Entities::new(4);
    let mut tile = FakeObject::<class::BfTile>::new();
    // Each slot empty, refusing, accepting, or refusing with a non-zero upper byte.
    let answers = [None, Some(0), Some(1), Some(0x100)];
    for combination in 0..256usize {
        for (slot, entity) in fakes.entities.iter_mut().enumerate() {
            let answer: Option<u32> = answers[(combination >> (slot * 2)) & 3];
            entity.write(ANSWER, answer.unwrap_or(0));
            tile.write(0x04 + slot * 4, answer.map_or(0, |_| entity.addr()));
        }
        check!(checks, format!("isClearForWalk(slots {combination:#x})"), |pole| recorded(|| clear_for_walk(pole, tile.addr())));
        check!(checks, format!("isClearForWalkBy(slots {combination:#x})"), |pole| recorded(|| clear_for_walk_by(pole, tile.addr(), 0x1234)));
    }
}

fn units_on_tiles(checks: &mut Checks) {
    let mut fakes = Entities::new(3);
    let rects = [[0, 0, 10, 10], [20, 20, 30, 30], [-50, -50, -40, -40]];
    for (index, (entity, rect)) in fakes.entities.iter_mut().zip(rects).enumerate() {
        entity.write(SCREEN_RECT, rect);
        entity.write(RECT_BY_BUFFER, (index % 2) as u32);
    }
    let queries = [
        [0, 0, 0, 0],
        [5, 5, 5, 9],
        [9, 9, 9, 9],
        [10, 10, 0, 0],
        [9, 9, 21, 21],
        [10, 0, 20, 10],
        [0, 10, 10, 20],
        [29, 29, 100, 100],
        [-45, -45, -44, -44],
        [100, 100, 200, 200],
        [i32::MIN, i32::MIN, i32::MAX, i32::MAX],
        [i32::MAX, i32::MAX, i32::MIN, i32::MIN],
    ];
    let mut tile = FakeObject::<class::BfTile>::new();
    for count in 0..=3usize {
        for first in 0..3usize {
            vanilla_list::construct(tile.addr(), WORD_NODE_SIZE);
            for index in 0..count {
                vanilla_list::push_back(get_from_memory(tile.addr()), fakes.entities[(first + index) % 3].addr());
            }
            for flags in [0u8, 0x8, 0xf7, 0xff] {
                tile.write(0x83, flags);
                for rect in queries {
                    check!(checks, format!("hasUnit({count} units from {first}, flags {flags:#x}, {rect:?})"), |pole| recorded(|| has_unit(pole, tile.addr(), rect)));
                }
            }
            vanilla_list::destroy(tile.addr(), WORD_NODE_SIZE);
        }
    }
}

fn changes(checks: &mut Checks) {
    let mut fakes = Entities::new(4);
    let footprints: [Option<[i32; 3]>; 4] = [None, Some([1, 1, 7]), Some([2, 1, 0]), Some([1, 2, 0])];
    let mut tile = FakeObject::<class::BfTile>::new();
    let (real_guard, real_dev_mode): (u32, u8) = (get_from_memory(APP_GUARD), get_from_memory(APP + 0x442));
    for dev_mode in [0u8, 1] {
        save_to_memory(APP + 0x442, dev_mode);
        for guard in [0, APP_GUARD_INIT] {
            for flags in [0u8, 0x40] {
                tile.write(0x83, flags);
                check!(checks, format!("canChangeElevation(flags {flags:#x}, dev {dev_mode}, guard {guard:#x})"), |pole| {
                    save_to_memory(APP_GUARD, guard);
                    (can_change_elevation(pole, tile.addr()), get_from_memory::<u32>(APP_GUARD))
                });
            }
        }
        save_to_memory(APP_GUARD, APP_GUARD_INIT);
        for flags in [0u8, 0x1, 0x2, 0x8, 0x40, 0x41, 0x48] {
            tile.write(0x83, flags);
            for changeable in [0u8, 1, 0xff] {
                tile.write(0x86, changeable);
                for combination in 0..256usize {
                    for (slot, entity) in fakes.entities.iter_mut().enumerate() {
                        let footprint = footprints[(combination >> (slot * 2)) & 3];
                        entity.write(FOOTPRINT, footprint.unwrap_or([0; 3]));
                        tile.write(0x04 + slot * 4, footprint.map_or(0, |_| entity.addr()));
                    }
                    check!(checks, format!("canChangeShape(flags {flags:#x}, changeable {changeable}, dev {dev_mode}, slots {combination:#x})"), |pole| recorded(|| can_change_shape(pole, tile.addr())));
                }
            }
        }
    }
    save_to_memory(APP_GUARD, real_guard);
    save_to_memory(APP + 0x442, real_dev_mode);
}

fn elevations(checks: &mut Checks) {
    let mut tile = FakeObject::<class::BfTile>::new();
    for slope in 0..=255u8 {
        tile.write(0x81, slope);
        for height in [i32::MIN, -5, 0, 7, i32::MAX] {
            tile.write(0x3c, height);
            check!(checks, format!("getMin/MaxElevation(slope {slope:#x}, height {height})"), |pole| elevation_range(pole, tile.addr()));
        }
    }
}

fn selections(checks: &mut Checks) {
    let mut map = Map::new(1, 1);
    let mut tile = FakeObject::<class::BfTile>::new();
    let rects = [[0, 0, 0, 0], [2, 3, 5, 9], [-4, -4, 4, 4], [5, 5, 2, 2], [i32::MIN, i32::MIN, i32::MAX, i32::MAX]];
    for [left, top, right, bottom] in rects {
        for (offset, value) in [(0x1c, left), (0x20, top), (0x24, right), (0x28, bottom)] {
            map.set(offset, value as u32);
        }
        let address = map.address();
        check!(checks, format!("getSelectionForDrawing({left}, {top}, {right}, {bottom})"), |pole| selection_for_drawing(pole, address));
        check!(checks, format!("tileInSelection(null, {left}, {top}, {right}, {bottom})"), |pole| tile_in_selection(pole, address, 0));
        let near = |edge: i32| [edge.wrapping_sub(1), edge, edge.wrapping_add(1)];
        for x in near(left).into_iter().chain(near(right)) {
            for y in near(top).into_iter().chain(near(bottom)) {
                tile.write(0x34, [x, y, 0]);
                check!(checks, format!("tileInSelection(({x}, {y}), {left}, {top}, {right}, {bottom})"), |pole| tile_in_selection(pole, address, tile.addr()));
            }
        }
    }
}

const COORDINATES: [i32; 22] = [i32::MIN, -1000, -129, -65, -64, -63, -33, -32, -16, -15, -1, 0, 1, 31, 32, 33, 63, 64, 65, 191, 1000, i32::MAX];

fn world_positions(checks: &mut Checks) {
    let map = Map::new(3, 2);
    let address = map.address();
    for x in COORDINATES {
        for y in COORDINATES {
            check!(checks, format!("getSubtileQuadrant({x}, {y})"), |pole| subtile_quadrant(pole, x, y));
            check!(checks, format!("worldToTilePtr({x}, {y})"), |pole| tile_under_position(pole, address, [x, y, 5]));
            for z in COORDINATES {
                check!(checks, format!("worldToTileOffset({x}, {y}, {z})"), |pole| offset_in_tile(pole, address, [x, y, z]));
            }
        }
    }
    stock_freelist(96);
    for position in [[0, 0, 0], [5, -5, 2], [-1, 1, -1], [i32::MAX, i32::MIN, i32::MAX]] {
        for dz in [-1, 0, 1, i32::MAX] {
            check_all_position_neighbors(checks, address, position, dz);
        }
    }
}

fn screen_positions(checks: &mut Checks) {
    let mut map = Map::new(8, 6);
    // Gentle terrain, then terrain with cliffs taller than the search steps over.
    for (roughness, spread) in [(0u32, 3), (1, 25)] {
        for (index, tile) in map.tiles.chunks_mut(TILE_WORDS).enumerate() {
            let seed = (index as u32 + roughness * 97).wrapping_mul(0x9e37_79b9);
            let slopes = [0x00u32, 0x41, 0x50, 0x14, 0x05, 0x01, 0x04, 0x10, 0x40, 0x11, 0x44, 0x54, 0x45, 0x15, 0x51, 0x46, 0x19, 0x64, 0x91];
            tile[0x3c / 4] = (((seed >> 8) % spread) as i32 - spread as i32 / 3) as u32;
            tile[0x81 / 4] = slopes[(seed >> 20) as usize % slopes.len()] << 8;
        }
        for rotation in [0, 1, 2, 3, 4, u32::MAX] {
            for zoom in [-4, -2, -1, 0, 1, 2, 4] {
                map.set(0x10, rotation);
                map.set(0xc, zoom as u32);
                let address = map.address();
                let mut screens = Vec::new();
                for x in (-40..560).step_by(47) {
                    for y in (-40..420).step_by(53) {
                        screens.push(bfmap::world_to_virtual(address, [x, y, (x + y) % 97 - 30]));
                    }
                }
                screens.extend([[0, 0, 9], [100_000, -100_000, 0], [i32::MAX, i32::MIN, 0], [i32::MIN, i32::MAX, 0], [123_456_789, 98_765_431, 0]]);
                for screen in screens {
                    check!(checks, format!("virtualToWorld({screen:?}, rotation {rotation}, zoom {zoom}, spread {spread})"), |pole| virtual_to_world(pole, address, screen));
                }
            }
        }
    }
}

pub(crate) fn run_map_queries_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    walking(&mut checks);
    units_on_tiles(&mut checks);
    changes(&mut checks);
    elevations(&mut checks);
    selections(&mut checks);
    world_positions(&mut checks);
    screen_positions(&mut checks);
    finish_test(&format!("MAP_QUERIES_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

pub(crate) fn run_map_queries_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_QUERIES_LIVE";
    let mut checks = Checks::default();
    let Some(map) = world_map() else {
        return finish_test(&format!("{test_name} (skipped: no map)"), checks.failures, failure_log);
    };
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));

    let world = globals().ztworldmgr();
    let mut entities = Vec::new();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity != 0 {
            entities.push(entity);
        }
    }
    let mut walkers = crate::reimplementation_tests::tests::bfmap::live_units(3, crate::zoostatus::globals::raw_globals::ANIMAL_TYPE_CHECK_RVA);
    walkers.extend(crate::reimplementation_tests::tests::bfmap::live_units(3, crate::zoostatus::globals::raw_globals::GUEST_TYPE_CHECK_RVA));

    check!(checks, "getSelectionForDrawing(live map)".to_string(), |pole| selection_for_drawing(pole, map));
    let (mut tiles, mut blocked, mut with_units) = (0, 0, 0);
    for y in 0..height {
        for x in 0..width {
            let tile = bfmap::get_tile_at(map, x, y);
            if tile == 0 {
                continue;
            }
            tiles += 1;
            blocked += usize::from(!bftile::is_clear_for_walk(tile));
            with_units += usize::from(bftile::has_unit(tile, [0; 4]));
            check!(checks, format!("isClearForWalk(tile {x}, {y})"), |pole| clear_for_walk(pole, tile));
            for &(unit, _, _) in &walkers {
                check!(checks, format!("isClearForWalkBy(tile {x}, {y}, unit {unit:#x})"), |pole| clear_for_walk_by(pole, tile, unit));
            }
            for rect in [[0; 4], [-100_000, -100_000, 100_000, 100_000], [0, 0, 400, 300]] {
                check!(checks, format!("hasUnit(tile {x}, {y}, {rect:?})"), |pole| has_unit(pole, tile, rect));
            }
            check!(checks, format!("canChangeElevation(tile {x}, {y})"), |pole| can_change_elevation(pole, tile));
            check!(checks, format!("canChangeShape(tile {x}, {y})"), |pole| can_change_shape(pole, tile));
            check!(checks, format!("getMin/MaxElevation(tile {x}, {y})"), |pole| elevation_range(pole, tile));
            check!(checks, format!("tileInSelection(tile {x}, {y})"), |pole| tile_in_selection(pole, map, tile));
            let centre = [x * 64 + 32, y * 64 + 32, get_from_memory::<i32>(tile + 0x3c) * 16];
            let screen = bfmap::world_to_virtual(map, centre);
            check!(checks, format!("virtualToWorld(over tile {x}, {y})"), |pole| virtual_to_world(pole, map, screen));
        }
    }

    for &entity in &entities {
        let position: [i32; 3] = get_from_memory(entity + 0x114);
        check!(checks, format!("worldToTilePtr(live {position:?})"), |pole| tile_under_position(pole, map, position));
        check!(checks, format!("worldToTileOffset(live {position:?})"), |pole| offset_in_tile(pole, map, position));
        check!(checks, format!("getSubtileQuadrant(live {position:?})"), |pole| subtile_quadrant(pole, position[0], position[1]));
        let screen = bfmap::world_to_virtual(map, position);
        check!(checks, format!("virtualToWorld(over {position:?})"), |pole| virtual_to_world(pole, map, screen));
    }
    if tiles == 0 || entities.is_empty() || walkers.is_empty() {
        checks.failures.push(format!("nothing to compare: {tiles} tiles, {} entities, {} walkers", entities.len(), walkers.len()));
    }

    finish_test(
        &format!("{test_name} ({tiles} tiles, {blocked} blocked, {with_units} with units, {} entities, {} cases)", entities.len(), checks.cases),
        checks.failures,
        failure_log,
    )
}
