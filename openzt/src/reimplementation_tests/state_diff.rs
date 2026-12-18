//! Opt-in leak finder (`OPENZT_TEST_STATE_DIFF=1`): after every test that runs against the live zoo, compares the zoo's tile
//! memory and every habitat object with what they held before the test, and writes what changed to the timings file as a
//! `STATE <test>: ...` line. A test that leaves the zoo changed makes every later test run on a different zoo, which is what
//! `isolation_audit.py` finds from the other side: some tests run far slower or check different things after earlier ones.
//!
//! Raw memory only: pointer fields that a reload moves show up as differences too, so a test that reloads the zoo reports a lot.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::{globals::globals, zthabitat::habitat::ZTHabitat};

/// Set once the battery has loaded the test zoo; the world's tile array is only valid afterwards.
pub(crate) static LIVE_ZOO_LOADED: AtomicBool = AtomicBool::new(false);

const TILE_BYTES: usize = 0x8c;
const HABITAT_BYTES: usize = 0x178;
const TANK_BYTES: usize = 0x1e8;

pub(crate) struct Snapshot {
    width: u32,
    /// Entities in the world's entity array, and how many of them have a vanilla vtable-bearing object.
    entities: usize,
    entity_set: std::collections::HashSet<u32>,
    tiles: Vec<u8>,
    habitats: Vec<(u32, Vec<u8>)>,
}

fn copy(address: u32, length: usize) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(address as *const u8, length) }.to_vec()
}

pub(crate) fn enabled() -> bool {
    std::env::var_os("OPENZT_TEST_STATE_DIFF").is_some() && LIVE_ZOO_LOADED.load(Ordering::SeqCst)
}

pub(crate) fn take() -> Snapshot {
    let world = globals().ztworldmgr();
    let (width, height) = (world.map_x_size, world.map_y_size);
    let mut tiles = Vec::with_capacity(width as usize * height as usize * TILE_BYTES);
    for y in 0..height {
        for x in 0..width {
            tiles.extend(copy(world.get_tile_ptr(x, y), TILE_BYTES));
        }
    }
    let mgr = globals().zthabitatmgr();
    let mut habitats = Vec::new();
    for i in 0..mgr.exhibit_array().len() {
        let pointer = mgr.exhibit_array().get_ptr(i);
        if pointer != 0 {
            let is_tank = unsafe { crate::util::ref_from_memory::<ZTHabitat>(pointer) }.is_tank();
            habitats.push((pointer, copy(pointer, if is_tank { TANK_BYTES } else { HABITAT_BYTES })));
        }
    }
    let entity_set: std::collections::HashSet<u32> = world.entity_array().filter(|&pointer| pointer != 0).collect();
    Snapshot { width, entities: entity_set.len(), entity_set, tiles, habitats }
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
}

/// Words that differ between two equally long byte runs, as (offset, before, after).
fn word_differences(before: &[u8], after: &[u8]) -> Vec<(usize, u32, u32)> {
    (0..before.len().min(after.len()) / 4)
        .map(|i| (i * 4, word(before, i * 4), word(after, i * 4)))
        .filter(|(_, a, b)| a != b)
        .collect()
}

/// What the test changed, or `None` if the zoo is as it was.
pub(crate) fn describe(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let mut parts = Vec::new();
    if before.entities != after.entities {
        let mut by_type: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
        for &entity in after.entity_set.difference(&before.entity_set) {
            *by_type.entry(crate::util::get_from_memory::<u32>(entity + 0x128)).or_default() += 1;
        }
        let tank = after.habitats.iter().find(|(_, bytes)| bytes.len() == TANK_BYTES);
        let mut groups: Vec<_> = by_type.into_iter().collect();
        groups.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let described: Vec<String> = groups
            .iter()
            .take(4)
            .map(|(entity_type, count)| {
                let field = tank.and_then(|(_, bytes)| (0..bytes.len() / 4).map(|i| i * 4).find(|&offset| word(bytes, offset) == *entity_type));
                format!("{count} of type {entity_type:#x}{}", field.map(|offset| format!(" (= tank +{offset:#x})")).unwrap_or_default())
            })
            .collect();
        parts.push(format!("entities {} -> {} [{} new, {} gone; {}]", before.entities, after.entities, after.entity_set.difference(&before.entity_set).count(), before.entity_set.difference(&after.entity_set).count(), described.join(", ")));
    }
    if before.width != after.width || before.tiles.len() != after.tiles.len() {
        return Some("the map was replaced".to_string());
    }
    let tile_words = word_differences(&before.tiles, &after.tiles);
    if !tile_words.is_empty() {
        let tiles: std::collections::BTreeSet<usize> = tile_words.iter().map(|(offset, ..)| offset / TILE_BYTES).collect();
        let first: Vec<String> = tile_words
            .iter()
            .take(4)
            .map(|(offset, a, b)| format!("tile ({},{}) +{:#x} {:#x}->{:#x}", (offset / TILE_BYTES) as u32 % before.width, (offset / TILE_BYTES) as u32 / before.width, offset % TILE_BYTES, a, b))
            .collect();
        parts.push(format!("{} tile word(s) in {} tile(s): {}", tile_words.len(), tiles.len(), first.join("; ")));
    }
    let before_set: Vec<u32> = before.habitats.iter().map(|(p, _)| *p).collect();
    let after_set: Vec<u32> = after.habitats.iter().map(|(p, _)| *p).collect();
    if before_set != after_set {
        parts.push(format!("habitat set changed ({} -> {})", before_set.len(), after_set.len()));
    } else {
        for ((pointer, a), (_, b)) in before.habitats.iter().zip(&after.habitats) {
            let words = word_differences(a, b);
            if !words.is_empty() {
                let first: Vec<String> = words.iter().take(5).map(|(offset, x, y)| format!("+{offset:#x} {x:#x}->{y:#x}")).collect();
                parts.push(format!("habitat {pointer:#x}{} {} word(s): {}", if a.len() == TANK_BYTES { " (tank)" } else { "" }, words.len(), first.join(", ")));
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join(" | "))
}
