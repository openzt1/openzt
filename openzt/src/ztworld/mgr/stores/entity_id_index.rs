//! Rust-owned side index for `BFWorldMgr::entity_array` (`+0x80`, `std::vector<BFEntity*>`).
//!
//! Stage 9's whole-program survey confirmed that vanilla has 29 read-only iterators over
//! `+0x80/+0x84` and zero writers outside the ported `BFWorldMgr` methods (`addEntity`,
//! `addTransient`, `removeEntity`, `removeTransient`, `removeAllEntities`, `clear`, `load`).
//! Stage 15's `perf-stats` measurement on `Zoomania 85e.zoo` (16,743 entities, 4,160 units)
//! measured `BFWorldMgr::getEntity` at `422.52 us/tick` (`2.54%` of a `16.67 ms` 60 FPS frame,
//! `5,402.8 ns/call` across 15,641 calls in 200 simulated gameplay ticks) — exceeding the `2%`
//! threshold. An audit of all `BFEntity::id` (`+0x124`) writers confirmed that entity IDs are
//! assigned only before insertion (`BFEntity::BFEntity`, `BFEntity::init`, `BFEntity::load`) and
//! never change after an entity enters `entity_array`.
//!
//! Therefore `entity_array` keeps its exact vanilla layout, while this module maintains a
//! `HashMap<u32, Vec<u32>>` mapping each entity ID to every live `BFEntity*` pointer with that ID
//! in vector order:
//! - `BFWorldMgr::getEntity` reads the **first** entry (matching forward linear scan).
//! - `BFWorldMgr::getEntityReverse` reads the **last** entry (matching reverse linear scan).
//!
//! Entries are keyed by `BFWorldMgr` address and tagged with `(entity_array_start,
//! entity_array_end)` so standalone test fixtures never interfere with `GLOBAL_ZTWorldMgr`, and
//! any vector mutated outside the ported writers cleanly falls back to a linear scan rather than
//! returning stale data.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::util::get_from_memory;

/// Offset of `BFEntity::id` (`u32` / `i32`).
const BFENTITY_ID_OFFSET: u32 = crate::bfentity::ID;

struct WorldEntityIndex {
    array_start: u32,
    array_end: u32,
    first_ptr: u32,
    last_ptr: u32,
    by_id: HashMap<u32, Vec<u32>>,
}

/// Reads `(first_ptr, last_ptr)` from `[array_start, array_end)` (returns `(0, 0)` when empty).
#[inline]
fn vector_endpoints(array_start: u32, array_end: u32) -> (u32, u32) {
    if array_start == array_end {
        (0, 0)
    } else {
        (
            get_from_memory::<u32>(array_start),
            get_from_memory::<u32>(array_end.wrapping_sub(4)),
        )
    }
}

impl WorldEntityIndex {
    #[inline]
    fn matches_vector(&self, array_start: u32, array_end: u32) -> bool {
        if self.array_start != array_start || self.array_end != array_end {
            return false;
        }
        let (first, last) = vector_endpoints(array_start, array_end);
        self.first_ptr == first && self.last_ptr == last
    }
}

static ENTITY_ID_INDICES: LazyLock<Mutex<HashMap<u32, WorldEntityIndex>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn store() -> MutexGuard<'static, HashMap<u32, WorldEntityIndex>> {
    ENTITY_ID_INDICES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Test-only switch bypassing the Rust side index so live comparison tests (and perf comparisons)
/// can run `BFWorldMgr::{getEntity, getEntityReverse}` on the vanilla linear-scan path.
#[cfg(feature = "reimplementation-tests")]
static VANILLA_BACKEND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn vanilla_backend() -> bool {
    VANILLA_BACKEND.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(not(feature = "reimplementation-tests"))]
pub(crate) const fn vanilla_backend() -> bool {
    false
}

/// Runs `f` with the side index bypassed (forcing linear scan) and restores the previous setting
/// on return or unwind.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn with_vanilla_backend<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            VANILLA_BACKEND.store(self.0, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let _restore = Restore(VANILLA_BACKEND.swap(true, std::sync::atomic::Ordering::Relaxed));
    f()
}

/// Looks up the **first** entity pointer with `id` in vector order for `world_addr` if an
/// up-to-date index matching `(array_start, array_end)` exists.
///
/// Returns:
/// - `Some(entity_ptr)` when indexed and found (`entity_ptr != 0`)
/// - `Some(0)` when indexed and absent (no linear scan needed)
/// - `None` when not indexed or the vector bounds changed outside the ported writers
pub fn lookup_first(world_addr: u32, array_start: u32, array_end: u32, id: u32) -> Option<u32> {
    if vanilla_backend() {
        return None;
    }
    let guard = store();
    let entry = guard.get(&world_addr)?;
    if !entry.matches_vector(array_start, array_end) {
        return None;
    }
    Some(entry.by_id.get(&id).and_then(|v| v.first().copied()).unwrap_or(0))
}

/// Looks up the **last** entity pointer with `id` in vector order for `world_addr` if an
/// up-to-date index matching `(array_start, array_end)` exists.
///
/// Returns `Some(entity_ptr)`, `Some(0)` if indexed and absent, or `None` if unindexed/stale.
pub fn lookup_last(world_addr: u32, array_start: u32, array_end: u32, id: u32) -> Option<u32> {
    if vanilla_backend() {
        return None;
    }
    let guard = store();
    let entry = guard.get(&world_addr)?;
    if !entry.matches_vector(array_start, array_end) {
        return None;
    }
    Some(entry.by_id.get(&id).and_then(|v| v.last().copied()).unwrap_or(0))
}

/// Updates the side index after `addEntity` or `addTransient` appends `entity_ptr` (with
/// `entity_id`) to `entity_array`.
pub fn record_add(
    world_addr: u32,
    old_start: u32,
    old_end: u32,
    new_start: u32,
    new_end: u32,
    entity_ptr: u32,
    entity_id: u32,
) {
    if vanilla_backend() {
        return;
    }
    let mut guard = store();
    if old_start == old_end {
        let mut by_id = HashMap::new();
        if entity_ptr != 0 {
            by_id.insert(entity_id, vec![entity_ptr]);
        }
        guard.insert(
            world_addr,
            WorldEntityIndex {
                array_start: new_start,
                array_end: new_end,
                first_ptr: entity_ptr,
                last_ptr: entity_ptr,
                by_id,
            },
        );
        return;
    }

    if let Some(entry) = guard.get_mut(&world_addr)
        && entry.array_start == old_start
        && entry.array_end == old_end
    {
        entry.array_start = new_start;
        entry.array_end = new_end;
        entry.last_ptr = entity_ptr;
        if entity_ptr != 0 {
            entry.by_id.entry(entity_id).or_default().push(entity_ptr);
        }
        return;
    }

    // Vector already held unindexed entries (e.g. populated while detours were disabled); drop any
    // stale entry so subsequent lookups fall back safely to linear scan until the next rebuild.
    guard.remove(&world_addr);
}

/// Updates the side index after `removeEntity` or `removeTransient` erases the first matching slot
/// holding `entity_ptr` (with `entity_id`) from `entity_array`.
pub fn record_remove(
    world_addr: u32,
    old_start: u32,
    old_end: u32,
    new_start: u32,
    new_end: u32,
    entity_ptr: u32,
    entity_id: u32,
) {
    if vanilla_backend() {
        return;
    }
    let mut guard = store();
    if let Some(entry) = guard.get_mut(&world_addr)
        && entry.array_start == old_start
        && entry.array_end == old_end
    {
        let (first_ptr, last_ptr) = vector_endpoints(new_start, new_end);
        entry.array_start = new_start;
        entry.array_end = new_end;
        entry.first_ptr = first_ptr;
        entry.last_ptr = last_ptr;
        if entity_ptr != 0
            && let Some(ptrs) = entry.by_id.get_mut(&entity_id)
            && let Some(pos) = ptrs.iter().position(|&p| p == entity_ptr)
        {
            ptrs.remove(pos);
            if ptrs.is_empty() {
                entry.by_id.remove(&entity_id);
            }
        }
        return;
    }

    guard.remove(&world_addr);
}

/// Removes the side index for `world_addr` (called at the start/end of `removeAllEntities` and in
/// `clear`).
pub fn clear(world_addr: u32) {
    if vanilla_backend() {
        return;
    }
    store().remove(&world_addr);
}

/// Rebuilds the side index for `world_addr` directly from `entity_array`'s live `[array_start,
/// array_end)` slice in vector order.
///
/// Called when `BFWorldMgr::load` / `ZTWorldMgr::load` fails halfway through, or when
/// `BFWorldMgr::addEntity` rolls back its trailing slot after `entity->addToMap()` returns false.
pub fn rebuild_from_vector(world_addr: u32, array_start: u32, array_end: u32) {
    if vanilla_backend() {
        return;
    }
    let mut by_id: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut cursor = array_start;
    while cursor != array_end {
        let entity_ptr = get_from_memory::<u32>(cursor);
        if entity_ptr != 0 {
            let entity_id = get_from_memory::<u32>(entity_ptr + BFENTITY_ID_OFFSET);
            by_id.entry(entity_id).or_default().push(entity_ptr);
        }
        cursor = cursor.wrapping_add(4);
    }
    let (first_ptr, last_ptr) = vector_endpoints(array_start, array_end);
    store().insert(
        world_addr,
        WorldEntityIndex {
            array_start,
            array_end,
            first_ptr,
            last_ptr,
            by_id,
        },
    );
}

/// Overwrites (`Some`) or removes (`None`) the pointer list for one `id` in the live index,
/// returning the previous list, so a test can plant a stale hit or a false miss and check the
/// fallback. Does nothing if `world_addr` has no index.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn test_set_entry(world_addr: u32, id: u32, ptrs: Option<Vec<u32>>) -> Option<Vec<u32>> {
    let mut guard = store();
    let entry = guard.get_mut(&world_addr)?;
    match ptrs {
        Some(p) => entry.by_id.insert(id, p),
        None => entry.by_id.remove(&id),
    }
}

/// Rebuilds the side index from `(entity_id, entity_ptr)` pairs in vector order (for unit tests).
#[cfg(test)]
fn rebuild_from_pairs(world_addr: u32, array_start: u32, array_end: u32, pairs: impl IntoIterator<Item = (u32, u32)>) {
    let mut by_id: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut first_ptr = 0u32;
    let mut last_ptr = 0u32;
    let mut seen = false;
    for (id, ptr) in pairs {
        if !seen {
            first_ptr = ptr;
            seen = true;
        }
        last_ptr = ptr;
        if ptr != 0 {
            by_id.entry(id).or_default().push(ptr);
        }
    }
    store().insert(
        world_addr,
        WorldEntityIndex {
            array_start,
            array_end,
            first_ptr,
            last_ptr,
            by_id,
        },
    );
}

/// Returns `(unique_ids, total_pointers)` when `world_addr` has an active index matching
/// `(array_start, array_end)` (used by live tests to verify index hits rather than fallback).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn index_stats(world_addr: u32, array_start: u32, array_end: u32) -> Option<(usize, usize)> {
    let guard = store();
    let entry = guard.get(&world_addr)?;
    if entry.matches_vector(array_start, array_end) {
        let total = entry.by_id.values().map(Vec::len).sum();
        Some((entry.by_id.len(), total))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_id_index_preserves_vector_order_for_duplicates_and_removals() {
        let world = 0xfeed_0002;
        let mut backing = vec![0u32; 8];
        let base = backing.as_ptr() as u32;
        let end_of = |n: u32| base + n * 4;

        clear(world);
        assert_eq!(lookup_first(world, base, end_of(1), 10), None);
        assert_eq!(lookup_last(world, base, end_of(1), 10), None);

        // First insert from empty vector.
        backing[0] = 0x1111;
        record_add(world, base, end_of(0), base, end_of(1), 0x1111, 10);
        assert_eq!(lookup_first(world, base, end_of(1), 10), Some(0x1111));
        assert_eq!(lookup_last(world, base, end_of(1), 10), Some(0x1111));
        assert_eq!(lookup_first(world, base, end_of(1), 999), Some(0));

        // Duplicate IDs keep insertion (vector) order: first for getEntity, last for getEntityReverse.
        backing[1] = 0x2222;
        record_add(world, base, end_of(1), base, end_of(2), 0x2222, 20);
        backing[2] = 0x3333;
        record_add(world, base, end_of(2), base, end_of(3), 0x3333, 10);
        backing[3] = 0x4444;
        record_add(world, base, end_of(3), base, end_of(4), 0x4444, 10);
        assert_eq!(lookup_first(world, base, end_of(4), 10), Some(0x1111));
        assert_eq!(lookup_last(world, base, end_of(4), 10), Some(0x4444));
        assert_eq!(lookup_first(world, base, end_of(4), 20), Some(0x2222));

        // Mismatched vector bounds return None (forces safe linear-scan fallback).
        assert_eq!(lookup_first(world, base, end_of(5), 10), None);
        assert_eq!(lookup_last(world, base, end_of(5), 10), None);

        // In-place external mutation (same bounds, different endpoint pointer) also falls back safely.
        backing[0] = 0x9999;
        assert_eq!(lookup_first(world, base, end_of(4), 10), None);
        backing[0] = 0x1111;

        // Removing the first duplicate advances lookup_first to the next in vector order.
        backing.remove(0);
        backing.push(0);
        record_remove(world, base, end_of(4), base, end_of(3), 0x1111, 10);
        assert_eq!(lookup_first(world, base, end_of(3), 10), Some(0x3333));
        assert_eq!(lookup_last(world, base, end_of(3), 10), Some(0x4444));

        // Removing the last duplicate moves lookup_last back.
        backing.remove(2);
        backing.push(0);
        record_remove(world, base, end_of(3), base, end_of(2), 0x4444, 10);
        assert_eq!(lookup_first(world, base, end_of(2), 10), Some(0x3333));
        assert_eq!(lookup_last(world, base, end_of(2), 10), Some(0x3333));

        // Removing the final entry for ID 10 returns Some(0).
        backing.remove(1);
        backing.push(0);
        record_remove(world, base, end_of(2), base, end_of(1), 0x3333, 10);
        assert_eq!(lookup_first(world, base, end_of(1), 10), Some(0));
        assert_eq!(lookup_last(world, base, end_of(1), 10), Some(0));

        // Rebuild replaces state completely.
        let backing2 = [0xaaaau32, 0xbbbbu32];
        let base2 = backing2.as_ptr() as u32;
        rebuild_from_pairs(world, base2, base2 + 8, [(50, 0xaaaa), (50, 0xbbbb)]);
        assert_eq!(lookup_first(world, base2, base2 + 8, 50), Some(0xaaaa));
        assert_eq!(lookup_last(world, base2, base2 + 8, 50), Some(0xbbbb));
        assert_eq!(lookup_first(world, base2, base2 + 8, 20), Some(0));

        // Clear removes the world's index.
        clear(world);
        assert_eq!(lookup_first(world, base2, base2 + 8, 50), None);
    }
}
