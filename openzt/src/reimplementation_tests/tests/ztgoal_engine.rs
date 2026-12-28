//! The goal engine as a whole against vanilla.
//!
//! The per-class goal tests run each body alone, with every world-changing call replaced. These two run the engine as the
//! game does, with every goal detour (`bfgoal`, `ztgoal*`) either on or off.
//!
//! `ZTGOAL_ENGINE_TICK_LIVE` builds a keeper, maintenance worker, guide, guest and animal with their vanilla constructors,
//! gives each a goal and ticks `BFCogGoal::update` and `updateSub` with a pinned RNG, once with vanilla and once with the
//! ports. After every tick it compares the unit, the goal objects, the messages and thoughts that left the unit and the
//! RNG. What the run changed in the world (habitats, tiles, entities, the game manager, the maintenance task pool) is
//! compared too, and the zoo is reloaded before the next run when anything did. The units are never added to the map, so
//! the test moves them to their goal tile and ends their animation itself. They are leaked: a world change can keep a
//! pointer to one until the reload.
//!
//! `ZTGOAL_ENGINE_SAVE_LIVE` saves every unit of the loaded zoo with both and loads each stream into fresh units. It does
//! not load into, or otherwise write, a live unit.

use std::{collections::BTreeSet, io::Write, ops::Range, sync::Mutex};

use openzt_detour::generated::bfcoggoal::{LOAD, SAVE, SET, UPDATE, UPDATE_SUB};

use super::{
    real_unit::{build_kind, readable, Kind},
    ztguide::{base, pin_rng, rng},
};
use crate::{
    bfgoal::{goal_size, UNIT_COG_GOAL_OFFSET},
    detour_toggles,
    globals::globals,
    reimplementation_tests::{
        alloc_poison, battery::detour_zoo_main::run_load_live_zoo, display_message_recorder, harness::finish_test, io_redirect,
    },
    util::{get_from_memory, ref_from_memory, save_to_memory},
    vanilla_string::VanillaString,
    zthabitat::habitat::ZTHabitat,
    ztguest::{guest_offsets, live_support::goals_overrides},
    ztstaff::staff_offsets,
};

const TICKS: u32 = 40;
pub(super) const ENTITY_ARRAY: &str = "entity array";
/// The save version the streams are loaded as: the current layout.
const SAVE_VERSION: u32 = 0x60;

const ENTITY_BYTES: u32 = 0x150;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ID: u32 = 0x124;
const ENTITY_POS: u32 = 0x114;
const BS_NAME: u32 = 0x54;
const TARGET_LIST: u32 = 0x154;
/// The first unit field past the embedded cog goal.
const UNIT_STATE_START: u32 = 0x1bc;
// Words that hold bytes, flags or dates, never pointers. Their values can look like addresses (a unit's `+0x24c` starts
// as `0x00ffff00`), so they are copied, compared and restored as values.
const ENTITY_VALUES: Range<u32> = 0xd4..0xd8;
const UNIT_VALUES: Range<u32> = 0x24c..0x260;
const GUEST_VALUES: [Range<u32>; 3] = [0x284..0x288, 0x298..0x2a8, 0x334..0x348];
const ANIMAL_VALUES: [Range<u32>; 2] = [0x284..0x2a8, 0x390..0x3b8];
const TILE_VALUES: Range<u32> = 0x80..TILE_SIZE;
const STAFF_VECTORS: [u32; 2] = [0x270, 0x27c];

const COG_TARGET_NAME: u32 = 0x4;
const COG_GOAL_ID: u32 = 0x14;
const COG_SUB_GOAL_ID: u32 = 0x18;
const COG_TARGET_ID: u32 = 0x1c;
const COG_SUB_TARGET_ID: u32 = 0x20;
const COG_TARGET_TILE: u32 = 0x24;
const COG_SUB_TARGET_TILE: u32 = 0x28;
const COG_GOAL: u32 = 0x50;
const COG_SUB_GOAL: u32 = 0x54;
const GOAL_ID: u32 = 0xc;
const GOAL_ABORTED: u32 = 0x10;

const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const TILE_SIZE: u32 = 0x8c;
const MAP_OFFSET: u32 = 0x8;
const MAP_TILES: u32 = 0x38;

const HABITAT_BYTES: u32 = 0x178;
const TANK_BYTES: u32 = 0x1e8;
const GAME_MGR_BYTES: u32 = 0x11b0;
const MAINT_TASK_LIST_RVA: u32 = 0x0023_8fa4;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const HELICOPTER_TAG_RVA: u32 = 0x0023_8790;
const ANIMAL_TAG_RVA: u32 = 0x0023_8690;

/// Turns every goal detour off until dropped.
pub(super) struct VanillaGoals {
    switched: usize,
}

fn is_goal_module(module_path: &str, _name: &str) -> bool {
    module_path.contains("::bfgoal::") || module_path.contains("::ztgoal")
}

impl VanillaGoals {
    fn new() -> VanillaGoals {
        VanillaGoals { switched: detour_toggles::set_enabled_count(false, is_goal_module) }
    }
}

impl Drop for VanillaGoals {
    fn drop(&mut self) {
        detour_toggles::set_enabled_count(true, is_goal_module);
    }
}

/// Runs `body` with vanilla's goal engine when `port` is false.
pub(super) fn with_engine<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaGoals::new);
    body()
}

/// [`with_engine`], with every `operator new` block poisoned: the fields of a new goal object that nothing writes read
/// the same on both sides.
pub(super) fn with_poisoned_engine<R>(port: bool, body: impl FnOnce() -> R) -> R {
    alloc_poison::set_poison(true);
    let result = with_engine(port, body);
    alloc_poison::set_poison(false);
    result
}

// ---------------------------------------------------------------------------------------------------------------------
// Pointer-independent observations
// ---------------------------------------------------------------------------------------------------------------------

/// A memory word with what it points at named, so that two units (and two loads of one zoo) can be compared.
#[derive(Clone, Copy, Debug)]
pub(super) enum Word {
    Unit(u32),
    Goal(u32),
    SubGoal(u32),
    Tile(u32),
    Habitat(usize),
    Entity(usize),
    /// Some other heap allocation, holding its address; its contents are compared separately where they matter.
    Heap(u32),
    Raw(u32),
}

impl Word {
    /// Whether the word can be a pointer to a heap block. Entity ids are large enough to fall in mapped memory, so only
    /// an aligned address past them counts.
    pub(super) fn is_allocation(self) -> bool {
        matches!(self, Word::Heap(address) if address % 4 == 0 && address >= 0x10_0000)
    }
}

/// Allocations compare equal wherever they are. A word of garbage can look like an address in one run and not in the
/// next, as memory is mapped, so the same value also compares equal.
impl PartialEq for Word {
    fn eq(&self, other: &Word) -> bool {
        use Word::*;
        match (*self, *other) {
            (Unit(a), Unit(b)) | (Goal(a), Goal(b)) | (SubGoal(a), SubGoal(b)) | (Tile(a), Tile(b)) | (Raw(a), Raw(b)) => a == b,
            (Habitat(a), Habitat(b)) | (Entity(a), Entity(b)) => a == b,
            (Heap(_), Heap(_)) => true,
            (Heap(a), Raw(b)) | (Raw(a), Heap(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Word {}

/// The world objects of the loaded zoo. Rebuilt after every load.
pub(super) struct World {
    pub(super) tiles: (u32, u32),
    pub(super) habitats: Vec<u32>,
    pub(super) entities: Vec<u32>,
}

impl World {
    pub(super) fn new() -> World {
        let world = globals().ztworldmgr();
        let map = globals().ztworldmgr_ptr() as u32 + MAP_OFFSET;
        let tiles: u32 = get_from_memory(map + MAP_TILES);
        let count = world.map_x_size * world.map_y_size;
        let mut habitats = Vec::new();
        for y in 0..world.map_y_size {
            for x in 0..world.map_x_size {
                let habitat = globals().zthabitatmgr().get_habitat_ptr(x as i32, y as i32) as u32;
                if habitat != 0 && !habitats.contains(&habitat) {
                    habitats.push(habitat);
                }
            }
        }
        let mut entities = Vec::new();
        let mut slot = world.entity_array_start();
        while slot != world.entity_array_end() {
            entities.push(get_from_memory(slot));
            slot += 4;
        }
        World { tiles: (tiles, tiles + count * TILE_SIZE), habitats, entities }
    }

    /// The first entity whose type passes the cast to `tag_rva`.
    pub(super) fn entity_of_kind(&self, tag_rva: u32) -> Option<u32> {
        self.entities.iter().copied().find(|entity| *entity != 0 && casts_to(*entity, tag_rva))
    }

    pub(super) fn word(&self, value: u32, unit: (u32, u32), goals: (u32, u32)) -> Word {
        let within = |start: u32, size: u32| start != 0 && value >= start && value < start + size;
        if within(unit.0, unit.1) {
            Word::Unit(value - unit.0)
        } else if within(goals.0, goal_length(goals.0, false)) {
            Word::Goal(value - goals.0)
        } else if within(goals.1, goal_length(goals.1, true)) {
            Word::SubGoal(value - goals.1)
        } else if value >= self.tiles.0 && value < self.tiles.1 {
            Word::Tile(value - self.tiles.0)
        } else if let Some(index) = self.habitats.iter().position(|habitat| *habitat == value) {
            Word::Habitat(index)
        } else if let Some(index) = self.entities.iter().position(|entity| *entity == value && value != 0) {
            Word::Entity(index)
        } else if value >= 0x10000 && !(base()..base() + image_size()).contains(&value) && (readable(value, 4) || readable(value - 4, 4)) {
            // The second test is for a vector's end or capacity pointer at the end of a block.
            Word::Heap(value)
        } else {
            Word::Raw(value)
        }
    }

    pub(super) fn words(&self, address: u32, length: u32, unit: (u32, u32), goals: (u32, u32)) -> Vec<Word> {
        (0..length / 4).map(|i| self.word(get_from_memory(address + i * 4), unit, goals)).collect()
    }

    /// The word at `offset` of the entity at `address`, a unit of `kind`.
    pub(super) fn unit_word(&self, kind: Option<Kind>, address: u32, offset: u32, unit: (u32, u32), goals: (u32, u32)) -> Word {
        let value = get_from_memory(address + offset);
        if unit_holds_value(kind, offset) {
            Word::Raw(value)
        } else {
            self.word(value, unit, goals)
        }
    }
}

fn unit_holds_value(kind: Option<Kind>, offset: u32) -> bool {
    let own: &[Range<u32>] = match kind {
        Some(Kind::Guest) => &GUEST_VALUES,
        Some(Kind::Animal) => &ANIMAL_VALUES,
        _ => &[],
    };
    ENTITY_VALUES.contains(&offset) || UNIT_VALUES.contains(&offset) || own.iter().any(|values| values.contains(&offset))
}

/// Whether the word at `offset` of the snapshot region `name`, `length` bytes long, holds values.
fn region_holds_value(name: &str, length: u32, offset: u32) -> bool {
    match name {
        "tiles" => TILE_VALUES.contains(&(offset % TILE_SIZE)),
        // A whole unit, whose class its size tells.
        "patient" | "quarry" | "neighbour" | "mover" | "leaver" => {
            unit_holds_value([Kind::Guest, Kind::Animal].into_iter().find(|kind| kind.size() == length), offset)
        }
        _ => name.starts_with("entity ") && ENTITY_VALUES.contains(&offset),
    }
}

/// The allocation of the goal object at `address`, `0` for none.
fn goal_length(address: u32, sub: bool) -> u32 {
    if address == 0 {
        return 0;
    }
    let id: i32 = get_from_memory(address + GOAL_ID);
    match sub {
        false => goal_size(id) as u32,
        true if (1..=29).contains(&id) => 0x18,
        true => 0x14,
    }
}

/// `SizeOfImage` from `zoo.exe`'s PE header. The heap starts soon after the image.
fn image_size() -> u32 {
    let header = base() + get_from_memory::<u32>(base() + 0x3c);
    get_from_memory(header + 0x50)
}

pub(super) fn casts_to(entity: u32, tag_rva: u32) -> bool {
    type_casts(get_from_memory(entity + ENTITY_TYPE), tag_rva)
}

pub(super) fn type_casts(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let vtable: u32 = get_from_memory(entity_type);
    let check = unsafe { crate::util::function_at::<extern "thiscall" fn(u32, u32) -> bool>(get_from_memory::<u32>(vtable + 0x1c)) };
    check(entity_type, base() + tag_rva)
}

/// The bytes of the `{begin, end}` range stored at `address`.
fn range_at(address: u32) -> Vec<u8> {
    let (begin, end): (u32, u32) = (get_from_memory(address), get_from_memory(address + 4));
    if begin == 0 || end < begin || end - begin > 0x1000 || !readable(begin, end - begin) {
        return Vec::new();
    }
    (begin..end).map(get_from_memory::<u8>).collect()
}

/// A unit's state, in terms that do not depend on where the unit or its allocations are.
#[derive(PartialEq, Eq)]
pub(super) struct Observation {
    unit: Vec<Word>,
    goal: Vec<Word>,
    sub_goal: Vec<Word>,
    /// Behaviour set and goal target names.
    strings: [Vec<u8>; 2],
    /// Per-class vectors: a staff member's skip lists, a guest's visited sites, items and saved ids.
    vectors: Vec<Vec<Word>>,
    targets: Vec<Word>,
}

impl Observation {
    pub(super) fn take(world: &World, kind: Option<Kind>, unit: u32, size: u32) -> Observation {
        let cog = unit + UNIT_COG_GOAL_OFFSET;
        let (goal, sub_goal): (u32, u32) = (get_from_memory(cog + COG_GOAL), get_from_memory(cog + COG_SUB_GOAL));
        let span = (unit, size);
        let goals = (goal, sub_goal);
        let goal_words = |address: u32, sub: bool| {
            let mut words = world.words(address, goal_length(address, sub), span, goals);
            if !words.is_empty() {
                // The words that hold only bytes: the rest of each is uninitialised padding.
                let mut mask = |offset: u32, bytes: u32| {
                    words[offset as usize / 4] = Word::Raw(get_from_memory::<u32>(address + offset) & (u32::MAX >> (32 - 8 * bytes)));
                };
                mask(GOAL_ABORTED, 1);
                match (sub, get_from_memory::<i32>(address + GOAL_ID)) {
                    // Eat's `found_satisfier` and HabitatDuties' give-up byte.
                    (false, 107 | 110) => mask(0x18, 1),
                    // Chase's and Avoid's two pre-attack bytes.
                    (false, 116 | 117) => mask(0x18, 2),
                    _ => {}
                }
            }
            words
        };
        let vector_offsets: &[u32] = match kind {
            Some(Kind::Keeper | Kind::Maint | Kind::Guide) => &STAFF_VECTORS,
            Some(Kind::Guest) => &[guest_offsets::VISITED_SITES, guest_offsets::ITEMS, guest_offsets::SAVED_IDS],
            _ => &[],
        };
        let vectors = vector_offsets
            .iter()
            .map(|offset| {
                let (begin, end): (u32, u32) = (get_from_memory(unit + offset), get_from_memory(unit + offset + 4));
                let length = end.wrapping_sub(begin).min(0x400);
                if begin == 0 || end < begin || !readable(begin, length) {
                    return Vec::new();
                }
                world.words(begin, length, span, goals)
            })
            .collect();
        let mut targets = Vec::new();
        let sentinel: u32 = get_from_memory(unit + TARGET_LIST);
        if sentinel != 0 && readable(sentinel, 8) {
            let mut node: u32 = get_from_memory(sentinel);
            while node != sentinel && targets.len() < 96 && readable(node, 0x14) {
                targets.extend(world.words(node + 8, 0xc, span, goals));
                node = get_from_memory(node);
            }
        }
        Observation {
            unit: (0..size).step_by(4).map(|offset| world.unit_word(kind, unit, offset, span, goals)).collect(),
            goal: goal_words(goal, false),
            sub_goal: goal_words(sub_goal, true),
            strings: [range_at(unit + BS_NAME), range_at(cog + COG_TARGET_NAME)],
            vectors,
            targets,
        }
    }

    /// Blanks, in `self` and `port`, every unit word that neither side changed from how its own run `began`: what
    /// each constructor chose for itself.
    pub(super) fn mask_untouched(&mut self, began: &Observation, port: &mut Observation, port_began: &Observation) {
        for (i, (word, ported)) in self.unit.iter_mut().zip(port.unit.iter_mut()).enumerate() {
            if began.unit.get(i) == Some(word) && port_began.unit.get(i) == Some(ported) {
                (*word, *ported) = (Word::Raw(0), Word::Raw(0));
            }
        }
    }

    /// Blanks, in `self` and `port`, every unit and target word that a second vanilla run `again` set differently.
    pub(super) fn mask_unstable(&mut self, again: &Observation, port: &mut Observation) {
        let mask = |words: &mut Vec<Word>, other: &[Word], ported: &mut Vec<Word>| {
            for ((word, other), ported) in words.iter_mut().zip(other).zip(ported.iter_mut()) {
                if word != other {
                    (*word, *ported) = (Word::Raw(0), Word::Raw(0));
                }
            }
        };
        mask(&mut self.unit, &again.unit, &mut port.unit);
        mask(&mut self.targets, &again.targets, &mut port.targets);
    }

    /// Where `self` (vanilla) and `port` differ, `None` when they agree.
    pub(super) fn difference(&self, port: &Observation) -> Option<String> {
        let mut out = Vec::new();
        for (name, real, port) in [("unit", &self.unit, &port.unit), ("goal", &self.goal, &port.goal), ("sub goal", &self.sub_goal, &port.sub_goal), ("targets", &self.targets, &port.targets)] {
            if real.len() != port.len() {
                out.push(format!("{name} is {} words, port {}", real.len(), port.len()));
                continue;
            }
            for (i, (r, p)) in real.iter().zip(port).enumerate().filter(|(_, (r, p))| r != p).take(4) {
                out.push(format!("{name} +{:#x}: {r:x?}, port {p:x?}", i * 4));
            }
        }
        if self.strings != port.strings {
            let text = |strings: &[Vec<u8>; 2]| strings.iter().map(|s| String::from_utf8_lossy(s).into_owned()).collect::<Vec<_>>();
            out.push(format!("strings {:?}, port {:?}", text(&self.strings), text(&port.strings)));
        }
        if self.vectors != port.vectors {
            out.push(format!("vectors {:x?}, port {:x?}", self.vectors, port.vectors));
        }
        (!out.is_empty()).then(|| out.join("; "))
    }
}

/// Whether the word at `offset` of the region `name` is a number whatever it looks like: a money `f32` or a timestamp can
/// fall in mapped memory. The game manager holds nothing a goal reallocates, and a habitat's donations, upkeep and
/// times are at `+0xfc..+0x130`, and its `+0x30` word is two flag bytes and two bytes of uninitialised padding;
/// `filter` is the service date of a tank filter. `+0x34c` of a `neighbour` animal is its death timer.
fn is_number(name: &str, offset: u32) -> bool {
    name == "game manager"
        || name == "filter"
        || (name.starts_with("habitat ") && (offset == 0x30 || (0xfc..0x130).contains(&offset)))
        || (name == "neighbour" && offset == 0x34c)
}

/// The world memory a goal could write.
pub(super) struct WorldSnapshot {
    regions: Vec<(String, u32, Vec<u32>)>,
}

impl WorldSnapshot {
    pub(super) fn take(world: &World) -> WorldSnapshot {
        let mut regions = Vec::new();
        let mut add = |name: String, address: u32, length: u32| {
            regions.push((name, address, (0..length / 4).map(|i| get_from_memory::<u32>(address + i * 4)).collect()));
        };
        add("game manager".to_string(), globals().ztgamemgr_ptr() as u32, GAME_MGR_BYTES);
        add("tiles".to_string(), world.tiles.0, world.tiles.1 - world.tiles.0);
        for (index, habitat) in world.habitats.iter().enumerate() {
            let tank = unsafe { ref_from_memory::<ZTHabitat>(*habitat) }.is_tank();
            add(format!("habitat {index}"), *habitat, if tank { TANK_BYTES } else { HABITAT_BYTES });
        }
        for (index, entity) in world.entities.iter().enumerate().filter(|(_, entity)| **entity != 0) {
            add(format!("entity {index}"), *entity, ENTITY_BYTES);
        }
        let sentinel: u32 = get_from_memory(base() + MAINT_TASK_LIST_RVA);
        if sentinel != 0 {
            add("maintenance task list".to_string(), sentinel, 8);
            let mut node: u32 = get_from_memory(sentinel);
            let mut index = 0;
            while node != sentinel && index < 256 {
                let task: u32 = get_from_memory(node + 8);
                add(format!("maintenance task {index}"), task, 0x10);
                node = get_from_memory(node);
                index += 1;
            }
        }
        add(ENTITY_ARRAY.to_string(), globals().ztworldmgr_ptr() as u32 + 0x80, 8);
        WorldSnapshot { regions }
    }

    /// Adds `length` bytes at `address` to the snapshot.
    pub(super) fn watch(&mut self, name: &str, address: u32, length: u32) {
        let words = (0..length / 4).map(|i| get_from_memory::<u32>(address + i * 4)).collect();
        self.regions.push((name.to_string(), address, words));
    }

    /// Writes back every word that changed, except in the regions starting at an address in `skip` and in the entity
    /// array, which only the game's own add and remove may change. A pointer to an allocation replaced by another is
    /// left alone: the old block is gone. Returns the words it could not write back: an allocation that was freed.
    pub(super) fn restore(&self, world: &World, skip: &[u32]) -> Vec<String> {
        let mut kept = Vec::new();
        for (name, address, before) in &self.regions {
            if name == ENTITY_ARRAY || skip.contains(address) {
                continue;
            }
            let length = before.len() as u32 * 4;
            for (i, old) in before.iter().enumerate() {
                let at = address + i as u32 * 4;
                let new: u32 = get_from_memory(at);
                if new == *old {
                    continue;
                }
                if is_number(name, i as u32 * 4) || region_holds_value(name, length, i as u32 * 4) {
                    save_to_memory(at, *old);
                    continue;
                }
                match (world.word(*old, (0, 0), (0, 0)), world.word(new, (0, 0), (0, 0))) {
                    (from, to) if from.is_allocation() && to.is_allocation() => {}
                    (from, _) if from.is_allocation() => kept.push(format!("{name} +{:#x}: {old:#x} -> {new:#x} is not restorable", i * 4)),
                    _ => save_to_memory(at, *old),
                }
            }
        }
        kept
    }

    /// Every word that changed since the snapshot, as `region +offset: before -> after`. A byte flag shares its word with
    /// padding, so unless a word holds a pointer only the bytes that changed are kept.
    pub(super) fn changes(&self, world: &World, unit: (u32, u32)) -> Vec<(String, Word, Word)> {
        let mut changes = Vec::new();
        for (name, address, before) in &self.regions {
            let length = before.len() as u32 * 4;
            for (i, old) in before.iter().enumerate() {
                let new: u32 = get_from_memory(address + i as u32 * 4);
                if new != *old {
                    if is_number(name, i as u32 * 4) {
                        changes.push((format!("{name} +{:#x}", i * 4), Word::Raw(*old), Word::Raw(new)));
                        continue;
                    }
                    let (before, after) = (world.word(*old, unit, (0, 0)), world.word(new, unit, (0, 0)));
                    let pointer = !region_holds_value(name, length, i as u32 * 4) && *old % 4 == 0 && new % 4 == 0 && !matches!(after, Word::Raw(_));
                    let (before, after) = if pointer {
                        (before, after)
                    } else {
                        let mask = (0..4).map(|byte| 0xffu32 << (8 * byte)).filter(|lane| (*old ^ new) & lane != 0).fold(0, |mask, lane| mask | lane);
                        (Word::Raw(*old & mask), Word::Raw(new & mask))
                    };
                    changes.push((format!("{name} +{:#x}", i * 4), before, after));
                }
            }
        }
        changes
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Ticking
// ---------------------------------------------------------------------------------------------------------------------

/// `guest thought` calls, which leave the guest for the thought manager.
pub(super) static THOUGHTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(super) fn record_thought(_this: u32, id: u32, subject: u32, habitat: u32) -> bool {
    THOUGHTS.lock().unwrap().push(format!("{id:#x} {} {}", subject != 0, habitat != 0));
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// A tile inside an exhibit.
    Exhibit,
    /// A dry tile outside every exhibit.
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    None,
    Building,
    Animal,
}

#[derive(Clone, Copy, Debug)]
enum Start {
    /// A goal set on a unit standing at `place`.
    Set { goal: i32, place: Place, target: Target },
    /// What a live unit is doing: its goal and sub goal ids, targets and position.
    Live { goal: i32, sub_goal: i32 },
}

#[derive(Clone, Copy, Debug)]
struct Case {
    kind: Kind,
    start: Start,
}

/// Each class with main goal ids its own `updateGoals` sets (a goal reads fields only its class has), then everything
/// the live units of the zoo are doing.
fn cases(world: &World) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut add = |kind: Kind, goals: &[i32], places: &[Place]| {
        for &goal in goals {
            for &place in places {
                let target = match goal {
                    102 | 103 | 123 => Target::Building,
                    116 => Target::Animal,
                    _ => Target::None,
                };
                cases.push(Case { kind, start: Start::Set { goal, place, target } });
            }
        }
    };
    add(Kind::Keeper, &[1, 101, 110], &[Place::Outside, Place::Exhibit]);
    add(Kind::Maint, &[1, 120], &[Place::Outside, Place::Exhibit]);
    add(Kind::Guide, &[1, 118, 119], &[Place::Outside]);
    add(Kind::Guest, &[1, 100, 101, 102, 103, 107, 108, 112, 113, 117, 118, 121], &[Place::Outside]);
    add(Kind::Animal, &[1, 114, 115, 116, 117, 122, 123, 124, 128], &[Place::Exhibit]);
    for kind in [Kind::Keeper, Kind::Maint, Kind::Guide, Kind::Guest, Kind::Animal] {
        let doing: BTreeSet<(i32, i32)> = units_of(world, kind).map(goal_ids).filter(|(goal, _)| *goal > 1).collect();
        cases.extend(doing.into_iter().map(|(goal, sub_goal)| Case { kind, start: Start::Live { goal, sub_goal } }));
    }
    cases
}

fn units_of(world: &World, kind: Kind) -> impl Iterator<Item = u32> + '_ {
    world.entities.iter().copied().filter(move |entity| *entity != 0 && casts_to(*entity, kind.type_tag_rva()))
}

fn goal_ids(unit: u32) -> (i32, i32) {
    let cog = unit + UNIT_COG_GOAL_OFFSET;
    (get_from_memory(cog + COG_GOAL_ID), get_from_memory(cog + COG_SUB_GOAL_ID))
}

/// The entity type of `kind`: a live unit's, else the first such type the zoo has loaded.
fn type_of(source: Option<u32>, kind: Kind) -> Option<u32> {
    if let Some(source) = source {
        return Some(get_from_memory(source + ENTITY_TYPE));
    }
    let world = globals().ztworldmgr();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type != 0 && type_casts(entity_type, kind.type_tag_rva()) {
            return Some(entity_type);
        }
    }
    None
}

/// What a case takes from a live unit. It is read once: every run of the case starts from the same values, and a reload
/// leaves different garbage in the padding of the unit it was read from. World pointers are kept as [`Word`]s, which a
/// reloaded zoo turns back into addresses.
#[derive(Default)]
struct Seed {
    entity_type: u32,
    /// Fields past the cog goal: needs, flags, ids, counters and pointers into the world (tiles, habitats, entities).
    /// Pointers to the unit's own allocations are left out.
    fields: Vec<(u32, Word)>,
    position: [u32; 3],
    target_id: i32,
    target_tile: Option<Word>,
    sub_target_id: u32,
    sub_target_tile: Option<Word>,
}

impl World {
    fn address(&self, word: Word) -> Option<u32> {
        match word {
            Word::Raw(value) => Some(value),
            Word::Tile(offset) => Some(self.tiles.0 + offset),
            Word::Habitat(index) => self.habitats.get(index).copied(),
            Word::Entity(index) => self.entities.get(index).copied(),
            Word::Unit(_) | Word::Goal(_) | Word::SubGoal(_) | Word::Heap(_) => None,
        }
    }
}

fn seed_for(world: &World, case: &Case) -> Result<Seed, String> {
    let source = units_of(world, case.kind)
        .find(|unit| matches!(case.start, Start::Live { goal, sub_goal } if goal_ids(*unit) == (goal, sub_goal)))
        .or_else(|| units_of(world, case.kind).next());
    let entity_type = type_of(source, case.kind).ok_or("the zoo has no such unit type")?;
    let mut seed = Seed { entity_type, ..Seed::default() };
    let Some(source) = source else {
        return Ok(seed);
    };
    let word = |address: u32| world.word(get_from_memory(address), (0, 0), (0, 0));
    for offset in (UNIT_STATE_START..case.kind.size()).step_by(4) {
        seed.fields.push((offset, world.unit_word(Some(case.kind), source, offset, (0, 0), (0, 0))));
    }
    let cog = source + UNIT_COG_GOAL_OFFSET;
    for i in 0..3 {
        seed.position[i] = get_from_memory(source + ENTITY_POS + i as u32 * 4);
    }
    seed.target_id = get_from_memory(cog + COG_TARGET_ID);
    seed.target_tile = Some(word(cog + COG_TARGET_TILE));
    seed.sub_target_id = get_from_memory(cog + COG_SUB_TARGET_ID);
    seed.sub_target_tile = Some(word(cog + COG_SUB_TARGET_TILE));
    Ok(seed)
}

/// Writes the seed's fields over `unit`, except where the fixture holds an allocation of its own.
fn apply_seed(world: &World, seed: &Seed, kind: Kind, unit: u32) {
    for &(offset, word) in &seed.fields {
        if let (Some(value), false) = (world.address(word), matches!(world.unit_word(Some(kind), unit, offset, (0, 0), (0, 0)), Word::Heap(_))) {
            save_to_memory(unit + offset, value);
        }
    }
}

fn find_tile(world: &World, place: Place) -> Option<u32> {
    let map = globals().ztworldmgr();
    for y in 1..map.map_y_size.saturating_sub(1) {
        for x in 1..map.map_x_size.saturating_sub(1) {
            let tile = map.get_tile_ptr(x, y);
            let habitat = globals().zthabitatmgr().get_habitat_ptr(x as i32, y as i32) as u32;
            let dry = get_from_memory::<u8>(tile + 0x83) & 3 == 0;
            // The largest habitat of a zoo is the grounds outside the exhibits.
            let inside = habitat != 0 && world.habitats.first() != Some(&habitat);
            if dry && inside == (place == Place::Exhibit) {
                return Some(tile);
            }
        }
    }
    None
}

pub(super) fn put_on_tile(unit: u32, tile: u32) {
    save_to_memory(unit + ENTITY_POS, get_from_memory::<i32>(tile + TILE_X) * 64 + 32);
    save_to_memory(unit + ENTITY_POS + 4, get_from_memory::<i32>(tile + TILE_Y) * 64 + 32);
}

/// Stands in for the movement and animation ticks, which the test does not run: every fifth tick the unit arrives at its
/// goal tile, and every seventh its behaviour set ends.
fn drive(world: &World, unit: u32, tick: u32) {
    let cog = unit + UNIT_COG_GOAL_OFFSET;
    if tick % 5 == 4 {
        let sub: u32 = get_from_memory(cog + COG_SUB_TARGET_TILE);
        let target: u32 = if sub != 0 { sub } else { get_from_memory(cog + COG_TARGET_TILE) };
        if target >= world.tiles.0 && target < world.tiles.1 {
            put_on_tile(unit, target);
        }
    }
    if tick % 7 == 6 {
        let begin: u32 = get_from_memory(unit + BS_NAME);
        if begin != 0 {
            save_to_memory(begin, 0u8);
            save_to_memory(unit + BS_NAME + 4, begin);
        }
    }
}

struct TickTrace {
    state: Observation,
    rng: u32,
    messages: Vec<(String, i32, Word, Word)>,
    thoughts: Vec<String>,
    ids: (i32, i32),
}

struct Trace {
    ticks: Vec<TickTrace>,
    changes: Vec<(String, Word, Word)>,
}

/// The assigned-habitat list of the first live staff member of `kind` that has one.
fn assigned_habitats(world: &World, kind: Kind) -> Option<u32> {
    if !matches!(kind, Kind::Keeper | Kind::Maint | Kind::Guide) {
        return None;
    }
    world.entities.iter().filter(|entity| **entity != 0 && casts_to(**entity, kind.type_tag_rva())).find_map(|&entity| {
        let sentinel: u32 = get_from_memory(entity + staff_offsets::ASSIGNED_HABITATS);
        (sentinel != 0 && get_from_memory::<u32>(sentinel) != sentinel).then_some(sentinel)
    })
}

fn run_case(world: &World, case: &Case, start: &Seed, seed: u32, port: bool) -> Result<Trace, String> {
    pin_rng(seed);
    let unit = build_kind(case.kind, start.entity_type);
    let size = case.kind.size();
    apply_seed(world, start, case.kind, unit);
    let cog = unit + UNIT_COG_GOAL_OFFSET;
    let address = |word: Option<Word>| word.and_then(|word| world.address(word)).unwrap_or(0);
    let (goal, sub_goal, target_id, target_tile) = match case.start {
        Start::Set { goal, place, target } => {
            put_on_tile(unit, find_tile(world, place).ok_or("the live map has no such tile")?);
            let target_id: i32 = match target {
                Target::None => 0,
                Target::Building => world.entity_of_kind(BUILDING_TAG_RVA).map_or(0, |entity| get_from_memory(entity + ENTITY_ID)),
                Target::Animal => world.entity_of_kind(ANIMAL_TAG_RVA).map_or(0, |entity| get_from_memory(entity + ENTITY_ID)),
            };
            (goal, 0, target_id, 0u32)
        }
        Start::Live { goal, sub_goal } => {
            for i in 0..3 {
                save_to_memory(unit + ENTITY_POS + i as u32 * 4, start.position[i]);
            }
            (goal, sub_goal, start.target_id, address(start.target_tile))
        }
    };
    if let Some(habitats) = assigned_habitats(world, case.kind) {
        // Borrowed from a live colleague, so the duty goals have exhibits to work on. The goals only read the list.
        save_to_memory(unit + staff_offsets::ASSIGNED_HABITATS, habitats);
    }
    let span = (unit, size);
    let before = WorldSnapshot::take(world);
    let ticks = with_poisoned_engine(port, || {
        let name = VanillaString::new("");
        unsafe { SET.hooked()(cog as *const u32, goal, 0, target_id, name.as_ptr() as *const u32, target_tile as *const u32) };
        if sub_goal != 0 {
            save_to_memory(cog + COG_SUB_GOAL_ID, sub_goal);
            save_to_memory(cog + COG_SUB_TARGET_ID, start.sub_target_id);
            save_to_memory(cog + COG_SUB_TARGET_TILE, address(start.sub_target_tile));
        }
        let mut ticks = Vec::new();
        for tick in 0..TICKS {
            pin_rng(seed.wrapping_add(tick.wrapping_mul(7919)));
            THOUGHTS.lock().unwrap().clear();
            display_message_recorder::begin_capture();
            unsafe {
                UPDATE.hooked()(cog as *const u32);
                UPDATE_SUB.hooked()(cog as *const u32);
            }
            let messages = display_message_recorder::end_capture();
            ticks.push(TickTrace {
                state: Observation::take(world, Some(case.kind), unit, size),
                rng: rng(),
                messages: messages
                    .into_iter()
                    .map(|(text, priority, tile, entity)| (text, priority, world.word(tile, span, (0, 0)), world.word(entity, span, (0, 0))))
                    .collect(),
                thoughts: std::mem::take(&mut *THOUGHTS.lock().unwrap()),
                ids: goal_ids(unit),
            });
            drive(world, unit, tick);
        }
        ticks
    });
    Ok(Trace { ticks, changes: before.changes(world, span) })
}

fn trace_difference(real: &Trace, port: &Trace) -> Option<String> {
    for (tick, (r, p)) in real.ticks.iter().zip(&port.ticks).enumerate() {
        let mut out = Vec::new();
        if r.ids != p.ids {
            out.push(format!("goal ids {:?}, port {:?}", r.ids, p.ids));
        }
        out.extend(r.state.difference(&p.state));
        if r.rng != p.rng {
            out.push(format!("rng {:#x}, port {:#x}", r.rng, p.rng));
        }
        if r.messages != p.messages {
            out.push(format!("messages {:x?}, port {:x?}", r.messages, p.messages));
        }
        if r.thoughts != p.thoughts {
            out.push(format!("thoughts {:?}, port {:?}", r.thoughts, p.thoughts));
        }
        if !out.is_empty() {
            return Some(format!("tick {tick}: {}", out.join("; ")));
        }
    }
    (real.changes != port.changes).then(|| {
        let first = |changes: &[(String, Word, Word)]| format!("{} words, first {:x?}", changes.len(), changes.iter().take(4).collect::<Vec<_>>());
        format!("world changes: {}; port {}", first(&real.changes), first(&port.changes))
    })
}

pub(super) fn note(log: &mut Option<std::fs::File>, line: &str) {
    if let Some(file) = log {
        let _ = file.write_all(format!("{line}\n").as_bytes());
        let _ = file.flush();
    }
}

/// `ZTGOAL_ENGINE_TICK_LIVE`: see the module documentation.
pub(crate) fn run_ztgoal_engine_tick_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_ENGINE_TICK_LIVE";
    let mut failures: Vec<String> = Vec::new();
    {
        let off = VanillaGoals::new();
        if off.switched < 400 {
            failures.push(format!("only {} goal detours could be switched off", off.switched));
            drop(off);
            return finish_test(test_name, failures, failure_log);
        }
    }
    let saved_rng = rng();
    let saved_thought = goals_overrides::THOUGHT.lock().unwrap().replace(record_thought);
    // Earlier tests leave the loaded zoo changed, and the cases are chosen from its entities, so they come from a fresh
    // load.
    if !run_load_live_zoo(failure_log) {
        failures.push("the live zoo did not reload before the test".to_string());
    }
    let mut world = World::new();
    let mut dirty = false;
    let mut goal_ids = BTreeSet::new();
    let mut sub_goal_ids = BTreeSet::new();

    for (index, case) in cases(&world).iter().enumerate() {
        let label = format!("{:?} {:?}", case.kind, case.start);
        let seed = 0x2468_ace1 ^ (index as u32).wrapping_mul(0x9e37_79b9);
        // One run of the case, from a freshly loaded zoo if the previous run changed it. A live unit's duties can also
        // change state the snapshot does not cover (a show, for one), so those runs always start from a fresh load.
        let mut start: Option<Seed> = None;
        let mut run = |port: bool, log: &mut Option<std::fs::File>| {
            if std::mem::take(&mut dirty) || matches!(case.start, Start::Live { .. }) {
                if !run_load_live_zoo(log) {
                    return Err("the live zoo did not reload".to_string());
                }
                world = World::new();
            }
            note(log, &format!("{test_name}: running {label} {}", if port { "port" } else { "vanilla" }));
            if start.is_none() {
                start = Some(seed_for(&world, case)?);
            }
            let trace = run_case(&world, case, start.as_ref().ok_or("no seed")?, seed, port)?;
            dirty = !trace.changes.is_empty() || matches!(case.start, Start::Live { .. });
            Ok(trace)
        };
        let traces = run(false, failure_log).and_then(|real| Ok((real, run(true, failure_log)?)));
        let (real, port) = match traces {
            Ok(traces) => traces,
            Err(message) => {
                failures.push(format!("{label}: {message}"));
                continue;
            }
        };
        if let Some(difference) = trace_difference(&real, &port) {
            // A second vanilla run tells a port difference from a case that does not repeat.
            let stable = run(false, failure_log).is_ok_and(|again| trace_difference(&real, &again).is_none());
            let cause = if stable { "" } else { " (vanilla does not repeat itself)" };
            failures.push(format!("{label}{cause}: {difference}"));
        }
        let ids: BTreeSet<(i32, i32)> = real.ticks.iter().map(|tick| tick.ids).collect();
        let messages: usize = real.ticks.iter().map(|tick| tick.messages.len()).sum();
        let changed: Vec<&str> = real.changes.iter().take(6).map(|(name, ..)| name.as_str()).collect();
        note(failure_log, &format!("{test_name}: {label}: (goal, sub goal) {ids:?}, {messages} message(s), {} world word(s) changed {changed:?}", real.changes.len()));
        goal_ids.extend(ids.iter().map(|(goal, _)| *goal));
        sub_goal_ids.extend(ids.iter().map(|(_, sub)| *sub).filter(|sub| *sub != 0));
    }

    if sub_goal_ids.is_empty() {
        failures.push(format!("no case started a sub goal (goals seen: {goal_ids:?})"));
    }
    note(failure_log, &format!("{test_name}: goals seen {goal_ids:?}, sub goals seen {sub_goal_ids:?}"));
    *goals_overrides::THOUGHT.lock().unwrap() = saved_thought;
    // The fixtures may still be referenced by the world.
    if !run_load_live_zoo(failure_log) {
        failures.push("the live zoo did not reload after the test".to_string());
    }
    pin_rng(saved_rng);
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------------------------------
// Live save
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum UnitClass {
    Unit(Kind),
    Helicopter,
}

/// The live units that have a cog goal.
fn live_units(world: &World) -> Vec<(u32, UnitClass)> {
    let kinds = [Kind::Animal, Kind::Guest, Kind::Keeper, Kind::Maint, Kind::Guide];
    world
        .entities
        .iter()
        .filter(|entity| **entity != 0)
        .filter_map(|&entity| {
            if casts_to(entity, HELICOPTER_TAG_RVA) {
                return Some((entity, UnitClass::Helicopter));
            }
            kinds.into_iter().find(|kind| casts_to(entity, kind.type_tag_rva())).map(|kind| (entity, UnitClass::Unit(kind)))
        })
        .collect()
}

fn save_unit(unit: u32, port: bool) -> (bool, Vec<u8>) {
    with_engine(port, || {
        io_redirect::begin_capture();
        let result = unsafe { SAVE.hooked()((unit + UNIT_COG_GOAL_OFFSET) as *const u32, std::ptr::null()) };
        (result & 0xff != 0, io_redirect::end_capture())
    })
}

/// A fresh unit of `source`'s class and type, where `source` stands.
fn fixture_for(source: u32, class: UnitClass) -> (u32, u32) {
    let entity_type: u32 = get_from_memory(source + ENTITY_TYPE);
    let (fixture, size) = match class {
        UnitClass::Unit(kind) => (build_kind(kind, entity_type), kind.size()),
        UnitClass::Helicopter => (crate::zthelicopter::live_support::build_standalone_helicopter(entity_type).0, 0x2ac),
    };
    for word in 0..3 {
        save_to_memory(fixture + ENTITY_POS + word * 4, get_from_memory::<u32>(source + ENTITY_POS + word * 4));
    }
    (fixture, size)
}

/// Loads `bytes` into a fresh twin of `source`. Returns the result, the bytes consumed, the loaded state and the stream the
/// same engine saves from it.
fn load_twin(world: &World, source: u32, class: UnitClass, bytes: &[u8], port: bool) -> (bool, usize, Observation, Vec<u8>) {
    let (fixture, size) = fixture_for(source, class);
    let (result, consumed) = with_poisoned_engine(port, || {
        io_redirect::begin_replay(bytes.to_vec());
        let result = unsafe { LOAD.hooked()((fixture + UNIT_COG_GOAL_OFFSET) as *const u32, std::ptr::null(), SAVE_VERSION) };
        let consumed = io_redirect::replay_position();
        io_redirect::end_replay();
        (result, consumed)
    });
    let kind = match class {
        UnitClass::Unit(kind) => Some(kind),
        UnitClass::Helicopter => None,
    };
    let state = Observation::take(world, kind, fixture, size);
    let (_, saved) = save_unit(fixture, port);
    (result, consumed, state, saved)
}

/// `ZTGOAL_ENGINE_SAVE_LIVE`: see the module documentation.
pub(crate) fn run_ztgoal_engine_save_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOAL_ENGINE_SAVE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world = World::new();
    let units = live_units(&world);
    let memory = |unit: u32, class: UnitClass| -> Vec<u32> {
        let size = match class {
            UnitClass::Unit(kind) => kind.size(),
            UnitClass::Helicopter => 0x2ac,
        };
        (0..size / 4).map(|i| get_from_memory(unit + i * 4)).collect()
    };
    let mut goals = BTreeSet::new();
    let mut saved_bytes = 0;
    for &(unit, class) in &units {
        let label = format!("{class:?} {}", get_from_memory::<u32>(unit + ENTITY_ID));
        let cog = unit + UNIT_COG_GOAL_OFFSET;
        goals.insert((get_from_memory::<i32>(cog + COG_GOAL_ID), get_from_memory::<i32>(cog + COG_SUB_GOAL_ID)));
        let before = memory(unit, class);
        let (real_ok, real) = save_unit(unit, false);
        let (port_ok, port) = save_unit(unit, true);
        saved_bytes += real.len();
        if real_ok != port_ok || real != port {
            failures.push(format!("{label}: save real ({real_ok}, {} bytes {real:x?}), port ({port_ok}, {} bytes {port:x?})", real.len(), port.len()));
        }
        let streams = if real == port { vec![&real] } else { vec![&real, &port] };
        for stream in streams {
            let (r_ok, r_consumed, r_state, r_saved) = load_twin(&world, unit, class, stream, false);
            let (p_ok, p_consumed, p_state, p_saved) = load_twin(&world, unit, class, stream, true);
            if (r_ok, r_consumed) != (p_ok, p_consumed) {
                failures.push(format!("{label}: load real ({r_ok}, {r_consumed}), port ({p_ok}, {p_consumed})"));
            }
            if let Some(difference) = r_state.difference(&p_state) {
                failures.push(format!("{label}: loaded state: {difference}"));
            }
            if r_saved != p_saved {
                failures.push(format!("{label}: saved again, real {r_saved:x?}, port {p_saved:x?}"));
            }
        }
        if memory(unit, class) != before {
            failures.push(format!("{label}: the live unit changed"));
        }
        failures.truncate(24);
    }
    note(failure_log, &format!("{test_name}: {} live units, {saved_bytes} bytes, (goal, sub goal) {goals:?}", units.len()));
    if units.is_empty() {
        failures.push("the live zoo has no units".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
