//! Rust-owned backing store replacing `BFWorldMgr::unlocked_map` (`+0xa4`, `std::map<i32, i32>`).
//!
//! Stage 9's whole-program survey (`FindHabitatContainerReaders.py fields=worldmgr`) confirmed zero
//! non-detoured readers or writers of `+0xa4` outside vanilla's constructor (`0x0046285b`) and
//! destructor (`0x005fe9b2`). All runtime accesses are ported in `ztworld::mgr`:
//! - `BFWorldMgr::initUnlockedEntities` (`0x004533bc`, detoured in `membership_and_lifecycle.rs`)
//! - `BFWorldMgr::unlockEntity` (`0x00598cdc`, detoured in `membership_and_lifecycle.rs`)
//! - `ZTWorldMgr::clear` (`0x004c6a77`, detoured in `persistence_and_types.rs`)
//!
//! Vanilla's RB-tree at `BFWorldMgr + 0xa4` stays empty and inert so vanilla's constructor and
//! destructor tear it down cleanly without ever touching Rust-owned memory.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

static UNLOCKED_IDS: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn store() -> MutexGuard<'static, HashSet<i32>> {
    UNLOCKED_IDS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Test-only switch routing all accessors to vanilla's `BFWorldMgr + 0xa4` RB-tree so live
/// comparison tests can exercise the exact same scenario against both backends.
#[cfg(feature = "reimplementation-tests")]
static VANILLA_BACKEND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "reimplementation-tests")]
fn vanilla_backend() -> bool {
    VANILLA_BACKEND.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(not(feature = "reimplementation-tests"))]
const fn vanilla_backend() -> bool {
    false
}

/// Runs `f` with the vanilla-memory backend (`BFWorldMgr + 0xa4`) active and restores the previous
/// backend on return or unwind.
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

/// Returns whether `id` is already marked unlocked.
pub fn contains(world_addr: u32, id: i32) -> bool {
    if vanilla_backend() {
        return vanilla::contains(world_addr, id);
    }
    store().contains(&id)
}

/// Marks `id` as unlocked.
pub fn insert(world_addr: u32, id: i32) {
    if vanilla_backend() {
        return vanilla::insert(world_addr, id);
    }
    store().insert(id);
}

/// Clears all unlocked IDs (called from `BFWorldMgr::initUnlockedEntities`).
pub fn clear(world_addr: u32) {
    if vanilla_backend() {
        return vanilla::clear(world_addr);
    }
    store().clear();
}

/// Resets the Rust-owned unlock store on `ZTWorldMgr::clear`.
///
/// Under the test-only vanilla backend this is a no-op because vanilla `ZTWorldMgr::clear` leaves
/// `+0xa4` untouched until the next `initUnlockedEntities`.
pub fn clear_on_world_clear() {
    if vanilla_backend() {
        return;
    }
    store().clear();
}

/// Returns the active backend's unlocked IDs as a `BTreeMap<i32, i32>` (`id -> 1`), matching the
/// shape `WorldDigest` uses.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn snapshot(world_addr: u32) -> std::collections::BTreeMap<i32, i32> {
    if vanilla_backend() {
        return vanilla::snapshot(world_addr);
    }
    store().iter().map(|&id| (id, 1)).collect()
}

/// Replaces the Rust store's contents (test helper for restoring state after isolated mutations).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_rust_store(ids: impl IntoIterator<Item = i32>) {
    *store() = ids.into_iter().collect();
}

/// Reads vanilla's raw `BFWorldMgr + 0xa4` RB-tree directly regardless of the active backend (used
/// by live tests to confirm `+0xa4` stays empty/inert when the Rust store owns the data).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn vanilla_map_snapshot(world_addr: u32) -> std::collections::BTreeMap<i32, i32> {
    vanilla::snapshot(world_addr)
}

/// Empties vanilla's raw `BFWorldMgr + 0xa4` RB-tree directly (used by live tests after exercising
/// the vanilla backend so `+0xa4` stays inert).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn clear_vanilla_map(world_addr: u32) {
    vanilla::clear(world_addr);
}

#[cfg(feature = "reimplementation-tests")]
mod vanilla {
    use std::collections::BTreeMap;

    use crate::util::{get_from_memory, save_to_memory};
    use crate::vanilla_rbtree;

    const UNLOCKED_MAP_OFFSET: u32 = 0xa4;

    pub(super) fn contains(world_addr: u32, id: i32) -> bool {
        vanilla_rbtree::rb_int_map_find(world_addr + UNLOCKED_MAP_OFFSET, id).is_some()
    }

    pub(super) fn insert(world_addr: u32, id: i32) {
        let node = vanilla_rbtree::rb_int_map_find_or_insert(world_addr + UNLOCKED_MAP_OFFSET, id);
        save_to_memory(node + 0x14, 1i32);
    }

    pub(super) fn clear(world_addr: u32) {
        vanilla_rbtree::rb_tree_clear(world_addr + UNLOCKED_MAP_OFFSET, vanilla_rbtree::MAP_NODE_SIZE);
    }

    pub(super) fn snapshot(world_addr: u32) -> BTreeMap<i32, i32> {
        let mut out = BTreeMap::new();
        let head: u32 = get_from_memory(world_addr + UNLOCKED_MAP_OFFSET);
        if head != 0 {
            for node in vanilla_rbtree::walk_nodes(head) {
                let k: i32 = get_from_memory(node + 0x10);
                let v: i32 = get_from_memory(node + 0x14);
                out.insert(k, v);
            }
        }
        out
    }
}

#[cfg(not(feature = "reimplementation-tests"))]
mod vanilla {
    pub(super) fn contains(_world_addr: u32, _id: i32) -> bool {
        unreachable!("the vanilla unlock_map backend is test-only")
    }
    pub(super) fn insert(_world_addr: u32, _id: i32) {
        unreachable!("the vanilla unlock_map backend is test-only")
    }
    pub(super) fn clear(_world_addr: u32) {
        unreachable!("the vanilla unlock_map backend is test-only")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlock_map_store_insert_contains_clear_and_world_clear() {
        clear(0);
        assert!(!contains(0, 5001));

        insert(0, 5001);
        insert(0, 5002);
        insert(0, 5001); // idempotent duplicate
        assert!(contains(0, 5001));
        assert!(contains(0, 5002));
        assert!(!contains(0, 5003));
        assert_eq!(store().len(), 2);

        clear_on_world_clear();
        assert!(!contains(0, 5001));
        assert!(store().is_empty());

        insert(0, 6001);
        assert!(contains(0, 6001));
        clear(0);
        assert!(store().is_empty());
    }
}
