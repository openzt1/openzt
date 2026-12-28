//! Real changes to the live world, made once with vanilla and once with the ports and compared.
//!
//! [`measure`] snapshots the world, builds a fixture, runs one call and records what it did: every changed word of the
//! game manager, habitats, tiles, entities, maintenance task pool and the watched objects, the entities it added, the
//! messages and guest thoughts it sent and the RNG. It then removes what was added through the game's own removal, writes
//! the changed words back and compares the snapshot again.

use std::collections::BTreeSet;

use openzt_detour::generated::{bfentity::SET_WORLD_POS, bfmap::TILE_TO_WORLD};

use super::{
    real_unit::Kind,
    ztgoal_engine::{record_thought, Observation, Word, World, WorldSnapshot, ENTITY_ARRAY, THOUGHTS},
    ztguide::{pin_rng, rng},
};
use crate::{
    globals::globals,
    reimplementation_tests::{alloc_poison, display_message_recorder},
    util::{get_from_memory, low_byte_bool, virtual_method},
    ztguest::live_support::goals_overrides,
};

const ENTITY_BYTES: u32 = 0x150;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const WORLD_SLOT_ADD_ENTITY: u32 = 0x18;
const TYPE_SLOT_CREATE: u32 = 0x24;
const ENTITY_SLOT_VALIDATE_POSITION: u32 = 0x84;
const MAP_OFFSET: u32 = 0x8;
const PLACEMENT_EXTENT: [i32; 3] = [0x20, 0x20, 0];
const ENTITY_SLOT_SCALAR_DTOR: u32 = 0x18;

/// The bytes of an object a case changes past the words the world snapshot holds.
#[derive(Clone)]
pub(super) struct Region {
    pub(super) name: &'static str,
    pub(super) address: u32,
    pub(super) length: u32,
}

impl Region {
    pub(super) fn new(name: &'static str, address: u32, length: u32) -> Region {
        Region { name, address, length }
    }
}

/// What a case builds before its call.
#[derive(Default)]
pub(super) struct Fixture {
    /// The unit whose goal runs, compared word by word. `0` for none.
    pub(super) unit: u32,
    pub(super) kind: Option<Kind>,
    pub(super) goal: u32,
    /// Entities this fixture added to the world. They are removed afterwards, so nothing in them is written back.
    pub(super) spawned: Vec<u32>,
    /// Parts of the fixture's own objects to compare. Not written back either.
    pub(super) watched: Vec<Region>,
}

/// Whether both sides made the same changes. The constructor of a fixture's unit fills some bytes from the C runtime's
/// `rand`, which cannot be seeded: a number that started differently on the two sides is the same change when it moved
/// by the same amount.
fn same_changes(real: &[(String, Word, Word)], port: &[(String, Word, Word)]) -> bool {
    real.len() == port.len()
        && real.iter().zip(port).all(|(real, port)| {
            if real == port {
                return true;
            }
            match (real, port) {
                ((name, Word::Raw(before), Word::Raw(after)), (other, Word::Raw(port_before), Word::Raw(port_after))) => {
                    name == other && before != port_before && after.wrapping_sub(*before) == port_after.wrapping_sub(*port_before)
                }
                _ => false,
            }
        })
}

/// What one side of a case did.
pub(super) struct Effect {
    pub(super) answer: u32,
    pub(super) changes: Vec<(String, Word, Word)>,
    unit: Option<Observation>,
    /// The unit as the call found it.
    began: Option<Observation>,
    /// The type and words of every entity the call added.
    pub(super) added: Vec<(u32, Vec<Word>)>,
    removed: usize,
    pub(super) messages: Vec<(String, i32, Word, Word)>,
    thoughts: Vec<String>,
    rng: u32,
}

impl Effect {
    /// Whether any word of the region called `name` changed.
    pub(super) fn changed(&self, name: &str) -> bool {
        self.changes.iter().any(|(at, ..)| at.starts_with(name))
    }

    pub(super) fn summary(&self) -> String {
        let names: Vec<&str> = self.changes.iter().take(5).map(|(name, ..)| name.as_str()).collect();
        format!("{} word(s) {names:?}, {} added, {} message(s)", self.changes.len(), self.added.len(), self.messages.len())
    }

    /// Leaves the unit words neither call changed out of the comparison.
    pub(super) fn mask_untouched(&mut self, port: &mut Effect) {
        if let (Some(real), Some(began), Some(ported), Some(port_began)) = (&mut self.unit, &self.began, &mut port.unit, &port.began) {
            real.mask_untouched(began, ported, port_began);
        }
    }

    /// Leaves out of `self` and `port` every word that a second vanilla run `again` set differently: numbering
    /// counters, timestamps and the like.
    pub(super) fn mask_unstable(&mut self, again: &Effect, port: &mut Effect) {
        let unstable: BTreeSet<String> = self
            .changes
            .iter()
            .filter(|change| !again.changes.contains(change))
            .chain(again.changes.iter().filter(|change| !self.changes.contains(change)))
            .map(|(name, ..)| name.clone())
            .collect();
        self.changes.retain(|(name, ..)| !unstable.contains(name));
        port.changes.retain(|(name, ..)| !unstable.contains(name));
        if let (Some(real), Some(again), Some(ported)) = (&mut self.unit, &again.unit, &mut port.unit) {
            real.mask_unstable(again, ported);
        }
        for (index, (_, words)) in self.added.iter_mut().enumerate() {
            let (Some((_, other)), Some((_, ported))) = (again.added.get(index), port.added.get_mut(index)) else {
                continue;
            };
            for ((word, other), ported) in words.iter_mut().zip(other).zip(ported) {
                if word != other {
                    (*word, *ported) = (Word::Raw(0), Word::Raw(0));
                }
            }
        }
    }

    /// Where `self` (vanilla) and `port` differ.
    pub(super) fn difference(&self, port: &Effect) -> Option<String> {
        let mut out = Vec::new();
        if self.answer != port.answer {
            out.push(format!("answer {:#x}, port {:#x}", self.answer, port.answer));
        }
        if !same_changes(&self.changes, &port.changes) {
            let only = |a: &[(String, Word, Word)], b: &[(String, Word, Word)]| {
                a.iter().filter(|change| !b.contains(change)).take(4).cloned().collect::<Vec<_>>()
            };
            out.push(format!(
                "world changes: {} words, port {}; only vanilla {:x?}; only port {:x?}",
                self.changes.len(),
                port.changes.len(),
                only(&self.changes, &port.changes),
                only(&port.changes, &self.changes)
            ));
        }
        match (&self.unit, &port.unit) {
            (Some(real), Some(port)) => out.extend(real.difference(port)),
            (None, None) => {}
            _ => out.push("only one side has a unit".to_string()),
        }
        if self.added != port.added {
            let types = |added: &[(u32, Vec<Word>)]| added.iter().map(|(entity_type, _)| *entity_type).collect::<Vec<_>>();
            if types(&self.added) != types(&port.added) {
                out.push(format!("added types {:x?}, port {:x?}", types(&self.added), types(&port.added)));
            }
            for ((_, real), (_, port)) in self.added.iter().zip(&port.added) {
                for (i, (r, p)) in real.iter().zip(port).enumerate().filter(|(_, (r, p))| r != p).take(6) {
                    out.push(format!("added +{:#x}: {r:x?}, port {p:x?}", i * 4));
                }
            }
        }
        if self.removed != port.removed {
            out.push(format!("removed {}, port {}", self.removed, port.removed));
        }
        if self.messages != port.messages {
            out.push(format!("messages {:x?}, port {:x?}", self.messages, port.messages));
        }
        if self.thoughts != port.thoughts {
            out.push(format!("thoughts {:?}, port {:?}", self.thoughts, port.thoughts));
        }
        if self.rng != port.rng {
            out.push(format!("rng {:#x}, port {:#x}", self.rng, port.rng));
        }
        (!out.is_empty()).then(|| out.join("; "))
    }
}

fn entity_list() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let mut entities = Vec::new();
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() {
        entities.push(get_from_memory(slot));
        slot += 4;
    }
    entities
}

/// Removes `entity` the way the game does: out of the world's lists and tiles, then destroyed.
pub(super) fn remove(entity: u32) {
    unsafe { crate::ztaimgr::remove_entity(entity) };
}

/// An entity of `entity_type` added to the world on `tile`, as the game places one.
pub(super) fn spawn(entity_type: u32, tile: u32) -> Result<u32, String> {
    let create = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, TYPE_SLOT_CREATE) };
    let entity = unsafe { create(entity_type, 0) };
    if entity == 0 {
        return Err(format!("type {entity_type:#x} created no entity"));
    }
    let world = globals().ztworldmgr_ptr() as u32;
    let mut position = [0i32; 3];
    unsafe {
        TILE_TO_WORLD.vanilla()(
            (world + MAP_OFFSET) as *const u32,
            position.as_mut_ptr(),
            (tile + TILE_X) as *const i32,
            PLACEMENT_EXTENT.as_ptr(),
        );
        SET_WORLD_POS.hooked()(entity as *const u32, position.as_ptr() as *const _);
    }
    let add = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(world, WORLD_SLOT_ADD_ENTITY) };
    let added = low_byte_bool(unsafe { add(world, entity) });
    let validate = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, ENTITY_SLOT_VALIDATE_POSITION) };
    unsafe { validate(entity, 1) };
    if !added {
        let destroy = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, ENTITY_SLOT_SCALAR_DTOR) };
        unsafe { destroy(entity, 1) };
        return Err(format!("the world refused an entity of type {entity_type:#x}"));
    }
    Ok(entity)
}

pub(super) fn tile_centre(tile: u32) -> [i32; 3] {
    [get_from_memory::<i32>(tile + TILE_X) * 64 + 32, get_from_memory::<i32>(tile + TILE_Y) * 64 + 32, 0]
}

fn watched(snapshot: &mut WorldSnapshot, regions: &[Region]) {
    for region in regions {
        snapshot.watch(region.name, region.address, region.length);
    }
}

/// What becomes of the world after a side has been measured.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum After {
    /// Removed, written back and compared with the snapshot.
    Restore,
    /// Left as it is, for a call whose changes cannot be taken back: the caller reloads the zoo.
    Reload,
}

/// Runs one side of a case. `live` names the parts of existing objects the call may change.
pub(super) fn measure(
    after: After,
    seed: u32,
    live: &[Region],
    setup: &mut dyn FnMut() -> Result<Fixture, String>,
    act: &mut dyn FnMut(&Fixture) -> u32,
) -> Result<Effect, String> {
    pin_rng(seed);
    let outer_world = World::new();
    let outer_entities = entity_list();
    let mut outer = WorldSnapshot::take(&outer_world);
    watched(&mut outer, live);

    // Fields of the fixture that nothing writes read the same on both sides.
    alloc_poison::set_poison(true);
    let fixture = setup();
    alloc_poison::set_poison(false);
    let fixture = fixture?;
    let world = World::new();
    let mut before = WorldSnapshot::take(&world);
    watched(&mut before, live);
    watched(&mut before, &fixture.watched);
    let entities = entity_list();
    let span = (fixture.unit, fixture.kind.map_or(0, Kind::size));

    let saved_thought = goals_overrides::THOUGHT.lock().unwrap().replace(record_thought);
    THOUGHTS.lock().unwrap().clear();
    pin_rng(seed);
    let began = (fixture.unit != 0).then(|| Observation::take(&world, fixture.kind, fixture.unit, span.1));
    display_message_recorder::begin_capture();
    let answer = act(&fixture);
    let messages = display_message_recorder::end_capture();
    let rng = rng();
    *goals_overrides::THOUGHT.lock().unwrap() = saved_thought;

    let now = entity_list();
    let present: BTreeSet<u32> = now.iter().copied().collect();
    // A removed entity's block is freed: what it holds afterwards means nothing.
    let gone: Vec<String> = world
        .entities
        .iter()
        .enumerate()
        .filter(|(_, entity)| !present.contains(entity))
        .map(|(index, _)| format!("entity {index} +"))
        .collect();
    let changes = before
        .changes(&world, span)
        .into_iter()
        .filter(|(name, ..)| !name.starts_with(ENTITY_ARRAY) && !gone.iter().any(|entity| name.starts_with(entity)))
        .collect();
    let old: BTreeSet<u32> = entities.iter().copied().collect();
    let new: Vec<u32> = now.iter().copied().filter(|entity| !old.contains(entity)).collect();
    let removed = entities.iter().filter(|entity| !present.contains(entity)).count();
    let added = new
        .iter()
        .map(|&entity| {
            let span = (entity, ENTITY_BYTES);
            let mut words: Vec<Word> = (0..ENTITY_BYTES).step_by(4).map(|offset| world.unit_word(None, entity, offset, span, (0, 0))).collect();
            // Every entity takes the next id.
            words[ENTITY_ID as usize / 4] = Word::Raw(0);
            (get_from_memory(entity + ENTITY_TYPE), words)
        })
        .collect();
    let messages = messages
        .into_iter()
        .map(|(text, priority, tile, entity)| (text.replace(|c: char| c.is_ascii_digit(), "#"), priority, world.word(tile, span, (0, 0)), world.word(entity, span, (0, 0))))
        .collect();
    let unit = (fixture.unit != 0).then(|| Observation::take(&world, fixture.kind, fixture.unit, span.1));
    let effect = Effect {
        answer,
        changes,
        unit,
        began,
        added,
        removed,
        messages,
        thoughts: std::mem::take(&mut *THOUGHTS.lock().unwrap()),
        rng,
    };

    if after == After::Reload {
        return Ok(effect);
    }

    // What the call added goes first, then the words it changed, then what the fixture added.
    for &entity in new.iter().rev() {
        remove(entity);
    }
    let mut own: Vec<u32> = fixture.spawned.clone();
    own.extend(fixture.watched.iter().map(|region| region.address));
    let mut left = before.restore(&world, &own);
    for &entity in fixture.spawned.iter().rev() {
        remove(entity);
    }
    left.extend(outer.restore(&outer_world, &[]));
    left.extend(
        outer
            .changes(&outer_world, (0, 0))
            .into_iter()
            .filter(|(name, before, after)| {
                !name.starts_with(ENTITY_ARRAY) && !(before.is_allocation() && after.is_allocation())
            })
            .map(|(name, before, after)| format!("{name}: {before:x?} -> {after:x?}")),
    );
    if entity_list() != outer_entities {
        left.push(format!("the world holds {} entities, expected {}", entity_list().len(), outer_entities.len()));
    }
    if !left.is_empty() {
        left.truncate(6);
        return Err(format!("the world was not restored: {}", left.join(", ")));
    }
    Ok(effect)
}
