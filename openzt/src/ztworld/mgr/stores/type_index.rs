//! Rust-owned side index for `BFWorldMgr::entity_type_array` (`+0x98`, `std::vector<BFEntityType*>`).
//!
//! Stage 9's whole-program survey confirmed that vanilla has read-only iterators over `+0x98/+0x9c`
//! (`BFAIMgr::loadData`, `ZTCheat::youGet`, `forceResearch`, `repopulateObjList`, `setAvail`,
//! `setEffectDiscount`, `setFoodCharacteristic`, `setTrickAvailable`) and zero writers outside the
//! ported `BFWorldMgr` methods (`addType`, `sortTypes`, `removeAllTypes`, `loadTypes`).
//!
//! Therefore the vanilla `std::vector<BFEntityType*>` at `+0x98` keeps its exact layout, while this
//! module maintains a `HashMap<i32, u32>` from `BFEntityType::getNameId()` to the **first** matching
//! `BFEntityType*` pointer in vector order so `BFWorldMgr::getType` (and `getDefaultType`) runs in
//! O(1) instead of scanning all loaded types linearly.
//!
//! Entries are keyed by `BFWorldMgr` address and tagged with `(entity_type_array_start,
//! entity_type_array_end)` so standalone test fixtures never interfere with `GLOBAL_ZTWorldMgr`, and
//! any vector mutated outside `addType`/`sortTypes`/`removeAllTypes` cleanly falls back to a linear
//! scan rather than returning stale data.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

struct WorldTypeIndex {
    array_start: u32,
    array_end: u32,
    by_name_id: HashMap<i32, u32>,
}

static TYPE_INDICES: LazyLock<Mutex<HashMap<u32, WorldTypeIndex>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn store() -> MutexGuard<'static, HashMap<u32, WorldTypeIndex>> {
    TYPE_INDICES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Test-only switch bypassing the Rust side index so live comparison tests (and perf comparisons)
/// can run `BFWorldMgr::getType` on the vanilla linear-scan path.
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

/// Looks up `name_id` for the `BFWorldMgr` at `world_addr` if an up-to-date index matching
/// `(array_start, array_end)` exists.
///
/// Returns:
/// - `Some(type_ptr)` when indexed and found (`type_ptr != 0`)
/// - `Some(0)` when indexed and absent (no linear scan needed)
/// - `None` when not indexed or the vector bounds changed outside `addType`/`sortTypes`
pub fn lookup(world_addr: u32, array_start: u32, array_end: u32, name_id: i32) -> Option<u32> {
    if vanilla_backend() {
        return None;
    }
    let guard = store();
    let entry = guard.get(&world_addr)?;
    if entry.array_start != array_start || entry.array_end != array_end {
        return None;
    }
    Some(entry.by_name_id.get(&name_id).copied().unwrap_or(0))
}

/// Updates the side index after `BFWorldMgr::addType` appends `type_ptr` (with `name_id`) to
/// `entity_type_array`.
///
/// Duplicate `name_id`s keep the first match in vector order, matching vanilla's forward scan.
pub fn record_add(
    world_addr: u32,
    old_start: u32,
    old_end: u32,
    new_start: u32,
    new_end: u32,
    type_ptr: u32,
    name_id: i32,
) {
    if vanilla_backend() {
        return;
    }
    let mut guard = store();
    if old_start == old_end {
        let mut by_name_id = HashMap::new();
        by_name_id.insert(name_id, type_ptr);
        guard.insert(
            world_addr,
            WorldTypeIndex {
                array_start: new_start,
                array_end: new_end,
                by_name_id,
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
        entry.by_name_id.entry(name_id).or_insert(type_ptr);
        return;
    }

    // Vector already held unindexed entries (e.g. populated while detours were disabled); drop any
    // stale entry so subsequent lookups fall back safely to linear scan until the next rebuild.
    guard.remove(&world_addr);
}

/// Rebuilds the side index for `world_addr` from `(name_id, type_ptr)` pairs in vector order
/// (called by `BFWorldMgr::sortTypes` after sorting `entity_type_array` in place).
///
/// Duplicate `name_id`s keep the first match in the new vector order.
pub fn rebuild_from_pairs(world_addr: u32, array_start: u32, array_end: u32, pairs: impl IntoIterator<Item = (i32, u32)>) {
    if vanilla_backend() {
        return;
    }
    let mut by_name_id = HashMap::new();
    for (name_id, type_ptr) in pairs {
        if type_ptr != 0 {
            by_name_id.entry(name_id).or_insert(type_ptr);
        }
    }
    store().insert(
        world_addr,
        WorldTypeIndex {
            array_start,
            array_end,
            by_name_id,
        },
    );
}

/// Removes the side index for `world_addr` (called by `BFWorldMgr::removeAllTypes`).
pub fn clear(world_addr: u32) {
    if vanilla_backend() {
        return;
    }
    store().remove(&world_addr);
}

/// Returns whether `world_addr` currently has an active index matching `(array_start, array_end)`
/// and its unique `name_id` count (used by live tests to verify index hits rather than fallback).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn index_len(world_addr: u32, array_start: u32, array_end: u32) -> Option<usize> {
    let guard = store();
    let entry = guard.get(&world_addr)?;
    if entry.array_start == array_start && entry.array_end == array_end {
        Some(entry.by_name_id.len())
    } else {
        None
    }
}

/// Overwrites (`Some`) or removes (`None`) one `name_id` entry in the live index, returning the
/// previous entry, so a test can plant a stale hit or a false miss and check the fallback.
/// Does nothing if `world_addr` has no index.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn test_set_entry(world_addr: u32, name_id: i32, ptr: Option<u32>) -> Option<u32> {
    let mut guard = store();
    let entry = guard.get_mut(&world_addr)?;
    match ptr {
        Some(p) => entry.by_name_id.insert(name_id, p),
        None => entry.by_name_id.remove(&name_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_index_keeps_first_duplicate_and_rebuilds_on_sort_and_clears() {
        let world = 0xfeed_0001;
        clear(world);
        assert_eq!(lookup(world, 0x1000, 0x1004, 100), None);

        // First insert from empty vector.
        record_add(world, 0x1000, 0x1000, 0x1000, 0x1004, 0xaaaa, 100);
        assert_eq!(lookup(world, 0x1000, 0x1004, 100), Some(0xaaaa));
        assert_eq!(lookup(world, 0x1000, 0x1004, 999), Some(0));

        // Duplicate name_id keeps the first pointer.
        record_add(world, 0x1000, 0x1004, 0x1000, 0x1008, 0xbbbb, 100);
        record_add(world, 0x1000, 0x1008, 0x1000, 0x100c, 0xcccc, 200);
        assert_eq!(lookup(world, 0x1000, 0x100c, 100), Some(0xaaaa));
        assert_eq!(lookup(world, 0x1000, 0x100c, 200), Some(0xcccc));

        // Mismatched vector bounds return None (forces safe fallback).
        assert_eq!(lookup(world, 0x1000, 0x1010, 100), None);

        // Sort rebuild flips duplicate order: 0xbbbb is now first for name_id 100.
        rebuild_from_pairs(world, 0x1000, 0x100c, [(100, 0xbbbb), (100, 0xaaaa), (200, 0xcccc)]);
        assert_eq!(lookup(world, 0x1000, 0x100c, 100), Some(0xbbbb));
        assert_eq!(lookup(world, 0x1000, 0x100c, 200), Some(0xcccc));

        // Clear removes entry.
        clear(world);
        assert_eq!(lookup(world, 0x1000, 0x100c, 100), None);
    }
}
