//! Compares the per-tile unit lists and occupant slots (`openzt/src/bfmap/occupancy.rs`) against vanilla, with the three
//! poles of `map_writers`. The detours themselves are covered by `BFMAP_DETOURS_ENABLED`.
//!
//! - `MAP_OCCUPANCY_FIXTURE`: a standalone map and scripted entities that record the virtual calls made on them.
//! - `MAP_OCCUPANCY_LIVE`: every entity of the live map. Every tile touched is put back after each pole.

use std::sync::Mutex;

use openzt_detour::generated::bfmap::{ADD_ENTITY, ADD_UNIT, CAN_ADD_ENTITY, MOVE_ENTITY, MOVE_ENTITY_DELTA, REMOVE_ENTITY, REMOVE_UNIT};

use super::map_writers::{check, Checks, Map, Pole, TILE_WORDS};
use crate::bfentity::{geometry::world_map, APP, APP_GUARD, APP_GUARD_INIT};
use crate::bfmap::{self, occupancy};
use crate::globals::globals;
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory, virtual_method, world_to_tile};
use crate::vanilla_list::{self, WORD_NODE_SIZE};

const ENTITY_POS: u32 = 0x114;
const APP_SKIP_PLACEMENT_CHECK: u32 = 0x441;
const APP_DEV_MODE: u32 = 0x442;

/// Where a scripted entity keeps what its virtual methods answer.
const WALKABLE: usize = 0x200;
const SCREEN_RECT: usize = 0x204;
const FOOTPRINT: usize = 0x214;
const PLACEMENT: usize = 0x220;
const ALLOWS_WATER: usize = 0x22c;
const NEEDS_WATER: usize = 0x230;
/// What the mover's `isWalkableBy` answers about this unit.
const PASSABLE: usize = 0x234;
/// One bit for each successive `addToMap`, and how many were made.
const ADD_ANSWERS: usize = 0x238;
const ADD_CALLS: usize = 0x23c;

/// The virtual calls made on scripted entities, as `(slot, entity, argument)`.
static CALLS: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

fn record(slot: u32, entity: u32, argument: u32) {
    CALLS.lock().unwrap().push((slot, entity, argument));
}

fn field(entity: u32, offset: usize) -> u32 {
    get_from_memory(entity + offset as u32)
}

/// A move's calls also record where the entity was and its moving byte.
fn record_move(slot: u32, entity: u32, argument: u32) {
    let [x, y, z]: [u32; 3] = get_from_memory(entity + ENTITY_POS);
    record(slot, entity, argument);
    record(slot, x, y);
    record(slot, z, u32::from(get_from_memory::<u8>(entity + 0x142)));
}

unsafe extern "thiscall" fn get_screen_rect(this: u32, _out: *mut i32) -> *const i32 {
    record(0x24, this, 0);
    (this + SCREEN_RECT as u32) as *const i32
}

unsafe extern "thiscall" fn add_to_map(this: u32) -> u32 {
    record_move(0x74, this, 0);
    let calls = field(this, ADD_CALLS);
    save_to_memory(this + ADD_CALLS as u32, calls + 1);
    // A refusal leaves the upper bytes set, which only a low-byte test reads as false.
    if field(this, ADD_ANSWERS) >> calls & 1 != 0 {
        1
    } else {
        0x100
    }
}

unsafe extern "thiscall" fn remove_from_map(this: u32, keep: u32) {
    record_move(0x78, this, keep & 0xff);
}

unsafe extern "thiscall" fn validate_position(this: u32, snap: u32) {
    record_move(0x84, this, snap & 0xff);
}

unsafe extern "thiscall" fn get_footprint(this: u32, _out: *mut i32, flag: u32) -> *const i32 {
    record(0x94, this, flag & 0xff);
    (this + FOOTPRINT as u32) as *const i32
}

unsafe extern "thiscall" fn get_placement_footprint(this: u32, _out: *mut i32) -> *const i32 {
    record(0x98, this, 0);
    (this + PLACEMENT as u32) as *const i32
}

unsafe extern "thiscall" fn is_walkable(this: u32) -> u32 {
    record(0xb4, this, 0);
    field(this, WALKABLE)
}

unsafe extern "thiscall" fn is_walkable_by(this: u32, unit: u32) -> u32 {
    record(0xb8, this, unit);
    field(unit, PASSABLE)
}

unsafe extern "thiscall" fn allows_water(this: u32) -> u32 {
    record(0xbc, this, 0);
    field(this, ALLOWS_WATER)
}

unsafe extern "thiscall" fn needs_water(this: u32) -> u32 {
    record(0xc0, this, 0);
    field(this, NEEDS_WATER)
}

struct Entities {
    entities: Vec<FakeObject<class::AnyEntity>>,
    _vtable: Box<[u32; 0x200 / 4]>,
    _rect: Box<[i32; 4]>,
    _frames: Box<[u32; 3]>,
}

impl Entities {
    fn new(count: usize) -> Self {
        let mut vtable = Box::new([0u32; 0x200 / 4]);
        let slots = [
            (0x24, get_screen_rect as *const () as u32),
            (0x74, add_to_map as *const () as u32),
            (0x78, remove_from_map as *const () as u32),
            (0x84, validate_position as *const () as u32),
            (0x94, get_footprint as *const () as u32),
            (0x98, get_placement_footprint as *const () as u32),
            (0xb4, is_walkable as *const () as u32),
            (0xb8, is_walkable_by as *const () as u32),
            (0xbc, allows_water as *const () as u32),
            (0xc0, needs_water as *const () as u32),
        ];
        for (slot, function) in slots {
            vtable[slot / 4] = function;
        }
        // One image frame, so listing or holding an entity grows the tile's screen rectangle.
        let rect = Box::new([-20, -30, 25, 10]);
        let frames = Box::new([rect.as_ptr() as u32, 0, 0]);
        let entities = (0..count)
            .map(|_| {
                let mut entity = FakeObject::<class::AnyEntity>::new();
                entity.write(0, vtable.as_ptr() as u32);
                entity.write(0x74, frames.as_ptr() as u32);
                entity.write(0x78, frames.as_ptr() as u32 + 12);
                entity
            })
            .collect();
        Entities { entities, _vtable: vtable, _rect: rect, _frames: frames }
    }

    fn address(&self, index: usize) -> u32 {
        self.entities[index].addr()
    }
}

struct Rng(u32);

impl Rng {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 = self.0.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
        (self.0 >> 16) % bound
    }

    fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len() as u32) as usize]
    }

    fn between(&mut self, low: i32, high: i32) -> i32 {
        low + self.below((high - low + 1) as u32) as i32
    }
}

/// Every word of a tile after its unit list, and the list's values.
type TileState = (Vec<u32>, Vec<u32>);

fn tile_state(tile: u32) -> TileState {
    let words = (1..TILE_WORDS as u32).map(|word| get_from_memory(tile + word * 4)).collect();
    (words, vanilla_list::nodes(get_from_memory(tile)).map(vanilla_list::value).collect())
}

fn set_tile_state(tile: u32, (words, units): &TileState) {
    for (index, &word) in words.iter().enumerate() {
        save_to_memory(tile + 4 + index as u32 * 4, word);
    }
    let list: u32 = get_from_memory(tile);
    if tile_state(tile).1 != *units {
        vanilla_list::clear(list);
        for &unit in units {
            vanilla_list::push_back(list, unit);
        }
    }
}

const WIDTH: i32 = 6;
const HEIGHT: i32 = 5;

/// A standalone map whose tiles have constructed unit lists.
struct Field {
    map: Map,
}

impl Field {
    fn new() -> Self {
        let field = Field { map: Map::new(WIDTH, HEIGHT) };
        field.tiles().for_each(|tile| vanilla_list::construct(tile, WORD_NODE_SIZE));
        field
    }

    fn address(&self) -> u32 {
        self.map.address()
    }

    fn tiles(&self) -> impl Iterator<Item = u32> {
        let first = self.map.tiles.as_ptr() as u32;
        (0..(WIDTH * HEIGHT) as u32).map(move |index| first + index * TILE_WORDS as u32 * 4)
    }

    fn state(&self) -> Vec<TileState> {
        self.tiles().map(tile_state).collect()
    }

    fn restore(&self, state: &[TileState]) {
        self.tiles().zip(state).for_each(|(tile, state)| set_tile_state(tile, state));
    }

    /// Fills the tiles with terrain, fences, occupants and units drawn from `others`, mostly unobstructed.
    fn randomise(&self, rng: &mut Rng, others: &[u32]) {
        for tile in self.tiles() {
            let flags = if rng.chance(92) { 0x40u8 } else { 0 } | if rng.chance(10) { rng.between(1, 3) as u8 } else { 0 } | if rng.chance(30) { 0x8 } else { 0 };
            let slope = if rng.chance(92) { 0 } else { 0x41u8 };
            let drops = if rng.chance(85) { 0 } else { rng.below(256) as u8 };
            save_to_memory(tile + 0x80, [rng.below(256) as u8, slope, drops, flags]);
            save_to_memory(tile + 0x3c, i32::from(rng.chance(10)));
            for slot in 0..4 {
                let occupant = if rng.chance(8) { rng.pick(others) } else { 0 };
                save_to_memory(tile + 0x04 + slot * 4, occupant);
                let fence = if rng.chance(6) { 0x1234u32 } else { 0 };
                save_to_memory(tile + 0x14 + slot * 4, fence);
            }
            save_to_memory(tile + 0x24, [-4i32, -4, 4, 4]);
            save_to_memory(tile + 0x85, 0u8);
            let list: u32 = get_from_memory(tile);
            vanilla_list::clear(list);
            if rng.chance(20) {
                for _ in 0..rng.between(1, 3) {
                    vanilla_list::push_back(list, rng.pick(others));
                }
            }
        }
    }
}

impl Drop for Field {
    fn drop(&mut self) {
        self.tiles().for_each(|tile| vanilla_list::destroy(tile, WORD_NODE_SIZE));
    }
}

fn add_unit(pole: Pole, map: u32, unit: u32) -> u32 {
    let (this, unit_pointer) = (map as *const u32, unit as *const u32);
    match pole {
        Pole::Port => u32::from(occupancy::add_unit(map, unit)),
        Pole::Vanilla => u32::from(unsafe { ADD_UNIT.vanilla()(this, unit_pointer) }),
        Pole::Hooked => u32::from(unsafe { ADD_UNIT.hooked()(this, unit_pointer) }),
    }
}

fn remove_unit(pole: Pole, map: u32, unit: u32) {
    let (this, unit_pointer) = (map as *const u32, unit as *const u32);
    match pole {
        Pole::Port => occupancy::remove_unit(map, unit),
        Pole::Vanilla => unsafe { REMOVE_UNIT.vanilla()(this, unit_pointer) },
        Pole::Hooked => unsafe { REMOVE_UNIT.hooked()(this, unit_pointer) },
    }
}

fn add_entity(pole: Pole, map: u32, entity: u32) -> bool {
    let (this, entity_pointer) = (map as *const u32, entity as *const i32);
    match pole {
        Pole::Port => occupancy::add_entity(map, entity),
        Pole::Vanilla => unsafe { ADD_ENTITY.vanilla()(this, entity_pointer) },
        Pole::Hooked => unsafe { ADD_ENTITY.hooked()(this, entity_pointer) },
    }
}

fn remove_entity(pole: Pole, map: u32, entity: u32) {
    match pole {
        Pole::Port => occupancy::remove_entity(map, entity),
        Pole::Vanilla => unsafe { REMOVE_ENTITY.vanilla()(map as *const u32, entity) },
        Pole::Hooked => unsafe { REMOVE_ENTITY.hooked()(map as *const u32, entity) },
    }
}

fn can_add_entity(pole: Pole, map: u32, entity: u32, position: u32, ignore_occupants: bool, other: u32) -> bool {
    let (this, entity_pointer, position_pointer, other_pointer) = (map as *const u32, entity as *const u32, position as *const i32, other as *const u32);
    match pole {
        Pole::Port => occupancy::can_add_entity(map, entity, position, ignore_occupants, other),
        Pole::Vanilla => unsafe { CAN_ADD_ENTITY.vanilla()(this, entity_pointer, position_pointer, ignore_occupants, other_pointer) },
        Pole::Hooked => unsafe { CAN_ADD_ENTITY.hooked()(this, entity_pointer, position_pointer, ignore_occupants, other_pointer) },
    }
}

fn move_entity(pole: Pole, entity: u32, position: u32) {
    let (entity_pointer, position_pointer) = (entity as *const u32, position as *const glam::IVec3);
    match pole {
        Pole::Port => occupancy::move_entity(entity, position),
        Pole::Vanilla => unsafe { MOVE_ENTITY.vanilla()(entity_pointer, position_pointer) },
        Pole::Hooked => unsafe { MOVE_ENTITY.hooked()(entity_pointer, position_pointer) },
    }
}

fn move_entity_delta(pole: Pole, map: u32, entity: u32, delta: u32) {
    let (this, entity_pointer, delta_pointer) = (map as *const u32, entity as *const u32, delta as *const i32);
    match pole {
        Pole::Port => occupancy::move_entity_delta(entity, delta),
        Pole::Vanilla => unsafe { MOVE_ENTITY_DELTA.vanilla()(this, entity_pointer, delta_pointer) },
        Pole::Hooked => unsafe { MOVE_ENTITY_DELTA.hooked()(this, entity_pointer, delta_pointer) },
    }
}

/// Runs `call` and returns its answer with the virtual calls it made.
fn recorded<T>(call: impl FnOnce() -> T) -> (T, Vec<(u32, u32, u32)>) {
    CALLS.lock().unwrap().clear();
    let answer = call();
    (answer, std::mem::take(&mut *CALLS.lock().unwrap()))
}

/// The entity placed, and three units that stand in its way or not.
fn scripted(rng: &mut Rng, fakes: &mut Entities) -> [u32; 3] {
    let mover = &mut fakes.entities[0];
    mover.write(SCREEN_RECT, [0i32, 0, 50, 50]);
    mover.write(WALKABLE, u32::from(rng.chance(30)));
    mover.write(FOOTPRINT, [rng.pick(&[0, 1, 1, 1, 2, 2, 3, 4]), rng.pick(&[0, 1, 1, 1, 2, 2, 3, 4]), 0]);
    mover.write(PLACEMENT, [rng.pick(&[0, 1, 1, 2, 2, 3, 4, 5]), rng.pick(&[0, 1, 1, 2, 2, 3, 4, 5]), 0]);
    mover.write(ALLOWS_WATER, u32::from(rng.chance(40)));
    mover.write(NEEDS_WATER, u32::from(rng.chance(10)));
    mover.write(0x74 + 0x40, rng.between(-200, 200));
    mover.write(0x74 + 0x44, rng.between(-200, 200));
    for unit in &mut fakes.entities[1..4] {
        let (left, top) = (rng.between(-60, 90), rng.between(-60, 90));
        unit.write(SCREEN_RECT, [left, top, left + rng.between(0, 40), top + rng.between(0, 40)]);
        unit.write(PASSABLE, u32::from(rng.chance(50)));
    }
    [fakes.address(1), fakes.address(2), fakes.address(3)]
}

fn placement(checks: &mut Checks) {
    let field = Field::new();
    let mut fakes = Entities::new(4);
    let mut rng = Rng(0x5eed);
    let map = field.address();
    let (mut allowed, mut refused) = (0usize, 0usize);
    for case in 0..12_000 {
        let others = scripted(&mut rng, &mut fakes);
        field.randomise(&mut rng, &others);
        let mover = fakes.address(0);
        let position = [rng.between(-100, WIDTH * 64 + 100), rng.between(-100, HEIGHT * 64 + 100), rng.between(-20, 40)];
        fakes.entities[0].write(ENTITY_POS as usize, position);
        let own_position = rng.chance(50);
        let pointer = if own_position { mover + ENTITY_POS } else { position.as_ptr() as u32 };
        let other = if rng.chance(50) { 0 } else { rng.pick(&others) };
        let ignore_occupants = rng.chance(20);
        save_to_memory(APP + APP_DEV_MODE, u8::from(rng.chance(5)));
        let answer = occupancy::can_add_entity(map, mover, pointer, ignore_occupants, other);
        allowed += usize::from(answer);
        refused += usize::from(!answer);
        check!(checks, format!("canAddEntity(case {case}, {position:?}, ignore {ignore_occupants})"), |pole| recorded(|| can_add_entity(pole, map, mover, pointer, ignore_occupants, other)));
    }
    if allowed < 200 || refused < 200 {
        checks.failures.push(format!("canAddEntity allowed {allowed} and refused {refused}"));
    }
    save_to_memory(APP + APP_DEV_MODE, 0u8);
}

/// Positions whose every footprint cell is on the map: vanilla reads through a null tile under the others.
fn interior_position(rng: &mut Rng) -> [i32; 3] {
    [rng.between(64, WIDTH * 64 - 65), rng.between(64, HEIGHT * 64 - 65), rng.between(-20, 40)]
}

fn occupant_slots(checks: &mut Checks) {
    let field = Field::new();
    let mut fakes = Entities::new(4);
    let mut rng = Rng(0xfeed);
    let map = field.address();
    let (mut added, mut taken_back) = (0usize, 0usize);
    for case in 0..2_000 {
        let others = scripted(&mut rng, &mut fakes);
        field.randomise(&mut rng, &others);
        let mover = fakes.address(0);
        let position = interior_position(&mut rng);
        fakes.entities[0].write(ENTITY_POS as usize, position);
        let skip_check = u8::from(rng.chance(60));
        save_to_memory(APP + APP_SKIP_PLACEMENT_CHECK, skip_check);
        // The mover already holds some slots, as when it is added twice or taken off.
        for tile in field.tiles() {
            for slot in 0..4 {
                if rng.chance(if case % 2 == 0 { 2 } else { 40 }) {
                    save_to_memory(tile + 0x04 + slot * 4, mover);
                }
            }
        }
        let before = field.state();
        let answer = occupancy::add_entity(map, mover);
        added += usize::from(answer);
        taken_back += usize::from(!answer && skip_check != 0);
        check!(checks, format!("addEntity(case {case}, {position:?}, skip {skip_check})"), |pole| {
            field.restore(&before);
            let (answer, calls) = recorded(|| add_entity(pole, map, mover));
            (answer, calls, field.state())
        });
        check!(checks, format!("removeEntity(case {case}, {position:?})"), |pole| {
            field.restore(&before);
            let ((), calls) = recorded(|| remove_entity(pole, map, mover));
            (calls, field.state())
        });
    }
    if added < 100 || taken_back < 100 {
        checks.failures.push(format!("addEntity added {added} and took back {taken_back}"));
    }
    check!(checks, "addEntity(null)".to_string(), |pole| recorded(|| add_entity(pole, map, 0)));
    check!(checks, "removeEntity(null)".to_string(), |pole| recorded(|| remove_entity(pole, map, 0)));
}

fn unit_lists(checks: &mut Checks) {
    let field = Field::new();
    let mut fakes = Entities::new(4);
    let mut rng = Rng(0xbead);
    let map = field.address();
    let (mut listed, mut partly) = (0usize, 0usize);
    for case in 0..2_000 {
        let others = scripted(&mut rng, &mut fakes);
        field.randomise(&mut rng, &others);
        let mover = fakes.address(0);
        fakes.entities[0].write(FOOTPRINT, [rng.between(-3, 8), rng.between(-3, 8), 0]);
        let position = [rng.between(-200, WIDTH * 64 + 200), rng.between(-200, HEIGHT * 64 + 200), 0];
        fakes.entities[0].write(ENTITY_POS as usize, position);
        let before = field.state();
        let answer = occupancy::add_unit(map, mover);
        listed += usize::from(answer);
        partly += usize::from(!answer);
        let with_unit = field.state();
        check!(checks, format!("addUnit(case {case}, {position:?})"), |pole| {
            field.restore(&before);
            let (answer, calls) = recorded(|| add_unit(pole, map, mover));
            (answer, calls, field.state())
        });
        check!(checks, format!("removeUnit(case {case}, {position:?})"), |pole| {
            field.restore(&with_unit);
            let ((), calls) = recorded(|| remove_unit(pole, map, mover));
            (calls, field.state())
        });
        field.restore(&before);
    }
    if listed < 100 || partly < 100 {
        checks.failures.push(format!("addUnit listed {listed} whole and {partly} in part"));
    }
    check!(checks, "addUnit(null)".to_string(), |pole| recorded(|| add_unit(pole, map, 0)));
    check!(checks, "removeUnit(null)".to_string(), |pole| recorded(|| remove_unit(pole, map, 0)));
}

fn moves(checks: &mut Checks) {
    let mut fakes = Entities::new(1);
    let entity = fakes.address(0);
    let map = world_map().unwrap_or(0);
    let positions = [[0, 0, 0], [130, 200, 16], [-1, 1000, -40], [i32::MAX, i32::MIN, 7]];
    for answers in 0..4u32 {
        for from in positions {
            for to in positions {
                let state = |fakes: &Entities| {
                    let entity = &fakes.entities[0];
                    (entity.read::<[i32; 3]>(ENTITY_POS as usize), entity.read::<i32>(0x120), entity.read::<u8>(0x142))
                };
                let reset = |fakes: &mut Entities| {
                    let entity = &mut fakes.entities[0];
                    entity.write(ENTITY_POS as usize, from);
                    entity.write(0x120, -1i32);
                    entity.write(0x142, 0u8);
                    entity.write(ADD_ANSWERS, answers);
                    entity.write(ADD_CALLS, 0u32);
                };
                check!(checks, format!("moveEntity({from:?} to {to:?}, answers {answers:#b})"), |pole| {
                    reset(&mut fakes);
                    let ((), calls) = recorded(|| move_entity(pole, entity, to.as_ptr() as u32));
                    (calls, state(&fakes))
                });
                check!(checks, format!("moveEntity({from:?} to itself, answers {answers:#b})"), |pole| {
                    reset(&mut fakes);
                    let ((), calls) = recorded(|| move_entity(pole, entity, entity + ENTITY_POS));
                    (calls, state(&fakes))
                });
                check!(checks, format!("moveEntityDelta({from:?} by {to:?}, answers {answers:#b})"), |pole| {
                    reset(&mut fakes);
                    let ((), calls) = recorded(|| move_entity_delta(pole, map, entity, to.as_ptr() as u32));
                    (calls, state(&fakes))
                });
                check!(checks, format!("moveEntityDelta({from:?} by its own position, answers {answers:#b})"), |pole| {
                    reset(&mut fakes);
                    let ((), calls) = recorded(|| move_entity_delta(pole, map, entity, entity + ENTITY_POS));
                    (calls, state(&fakes))
                });
            }
        }
    }
    check!(checks, "moveEntity(null)".to_string(), |pole| recorded(|| move_entity(pole, 0, positions[0].as_ptr() as u32)));
}

pub(crate) fn run_map_occupancy_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut checks = Checks::default();
    let (guard, skip_check, dev_mode): (u32, u8, u8) = (get_from_memory(APP_GUARD), get_from_memory(APP + APP_SKIP_PLACEMENT_CHECK), get_from_memory(APP + APP_DEV_MODE));
    save_to_memory(APP_GUARD, APP_GUARD_INIT);
    save_to_memory(APP + APP_SKIP_PLACEMENT_CHECK, 0u8);
    save_to_memory(APP + APP_DEV_MODE, 0u8);
    placement(&mut checks);
    occupant_slots(&mut checks);
    save_to_memory(APP + APP_SKIP_PLACEMENT_CHECK, 0u8);
    unit_lists(&mut checks);
    moves(&mut checks);
    save_to_memory(APP_GUARD, guard);
    save_to_memory(APP + APP_SKIP_PLACEMENT_CHECK, skip_check);
    save_to_memory(APP + APP_DEV_MODE, dev_mode);
    finish_test(&format!("MAP_OCCUPANCY_FIXTURE ({} cases)", checks.cases), checks.failures, failure_log)
}

/// The live tiles within `radius` of a tile.
fn window(map: u32, x: i32, y: i32, radius: i32) -> Vec<u32> {
    (x - radius..=x + radius).flat_map(|x| (y - radius..=y + radius).map(move |y| bfmap::get_tile_at(map, x, y))).filter(|&tile| tile != 0).collect()
}

/// The footprint and placement footprint of a live entity, in half tiles.
fn footprints(entity: u32) -> [[i32; 3]; 2] {
    let mut buffers = [[0i32; 3]; 2];
    let footprint = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32, u32) -> *const i32>(entity, 0x94)(entity, buffers[0].as_mut_ptr(), 0) };
    let placement = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32) -> *const i32>(entity, 0x98)(entity, buffers[1].as_mut_ptr()) };
    [get_from_memory(footprint as u32), get_from_memory(placement as u32)]
}

pub(crate) fn run_map_occupancy_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MAP_OCCUPANCY_LIVE";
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

    let (mut placeable, mut held, mut listed) = (0usize, 0usize, 0usize);
    for &entity in &entities {
        let position: [i32; 3] = get_from_memory(entity + ENTITY_POS);
        let [footprint, placement] = footprints(entity);
        for offset in [[0, 0], [64, 0], [0, -64], [32, 32]] {
            let moved = [position[0] + offset[0], position[1] + offset[1], position[2]];
            for ignore_occupants in [false, true] {
                for other in [0, entity] {
                    placeable += usize::from(occupancy::can_add_entity(map, entity, moved.as_ptr() as u32, ignore_occupants, other));
                    check!(checks, format!("canAddEntity({entity:#x} at {moved:?}, ignore {ignore_occupants}, other {other:#x})"), |pole| can_add_entity(
                        pole,
                        map,
                        entity,
                        moved.as_ptr() as u32,
                        ignore_occupants,
                        other
                    ));
                }
            }
        }

        let (x, y) = (world_to_tile(position[0]), world_to_tile(position[1]));
        let reach = footprint[0].max(footprint[1]).max(placement[0]).max(placement[1]) / 2 + 2;
        // Vanilla reads through a null tile under a footprint that leaves the map.
        if x < reach || y < reach || x >= width - reach || y >= height - reach {
            continue;
        }
        let tiles = window(map, x, y, reach);
        let before: Vec<TileState> = tiles.iter().map(|&tile| tile_state(tile)).collect();
        let state = || tiles.iter().map(|&tile| tile_state(tile)).collect::<Vec<_>>();
        let restore = || tiles.iter().zip(&before).for_each(|(&tile, state)| set_tile_state(tile, state));

        held += usize::from(tiles.iter().any(|&tile| (0..4).any(|slot| get_from_memory::<u32>(tile + 0x04 + slot * 4) == entity)));
        check!(checks, format!("removeEntity then addEntity({entity:#x} at {position:?})"), |pole| {
            remove_entity(pole, map, entity);
            let removed = state();
            let added = add_entity(pole, map, entity);
            let after = state();
            restore();
            (removed, added, after)
        });
        if before.iter().any(|(_, units)| units.contains(&entity)) {
            listed += 1;
            check!(checks, format!("removeUnit then addUnit({entity:#x} at {position:?})"), |pole| {
                remove_unit(pole, map, entity);
                let removed = state();
                let added = add_unit(pole, map, entity);
                let after = state();
                restore();
                (removed, added, after)
            });
        }
    }
    if entities.is_empty() || placeable == 0 || held == 0 || listed == 0 {
        checks.failures.push(format!("nothing to compare: {} entities, {placeable} placements, {held} in slots, {listed} listed", entities.len()));
    }

    finish_test(&format!("{test_name} ({} entities, {placeable} placements allowed, {held} in slots, {listed} listed, {} cases)", entities.len(), checks.cases), checks.failures, failure_log)
}
