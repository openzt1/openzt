//! Rust-owned backing store for the global gawk scenery list (`DAT_00639098`,
//! `std::list<BFEntity*>`).
//!
//! Stage 9's whole-program survey confirmed that every non-init/teardown reader and writer of
//! `0x00639098` is ported in `ztworld::mgr`:
//! - `ZTWorldMgr::addToGawkSceneryList` (`0x00451785`, detoured in `registries_and_shows.rs`)
//! - `ZTWorldMgr::getGawkScenery` (`0x00427fd9`, detoured in `registries_and_shows.rs`)
//! - `ZTWorldMgr::removeFromGawkSceneryList` (`0x0050059c`, detoured in `registries_and_shows.rs`)
//! - `ZTWorldMgr::pruneGawkScenery` (`0x005941f2`, ported inline in `persistence_and_types.rs`)
//!
//! The store holds raw `BFEntity*` pointers as `u32` in insertion order (including duplicates,
//! matching vanilla's `std::list::push_back`) and does not own the pointees. Vanilla's static
//! `DAT_00639098` remains empty and inert so its `atexit` destructor tears down cleanly.

use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::util::get_from_memory;
use crate::vanilla_list;

static GAWK_SCENERY: LazyLock<Mutex<Vec<u32>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn store() -> MutexGuard<'static, Vec<u32>> {
    GAWK_SCENERY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Test-only switch routing all accessors to vanilla's `DAT_00639098` `std::list<u32>` so live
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

/// Runs `f` with the vanilla-memory backend (`DAT_00639098`) active and restores the previous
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

/// Appends `entity` to the end of the gawk scenery list, preserving insertion order and duplicates.
pub fn push(entity: u32) {
    if vanilla_backend() {
        return vanilla::push(entity);
    }
    store().push(entity);
}

/// Removes every occurrence of `entity` from the gawk scenery list while preserving the order of
/// remaining elements.
pub fn remove_all(entity: u32) {
    if vanilla_backend() {
        return vanilla::remove_all(entity);
    }
    store().retain(|&e| e != entity);
}

/// Retains only elements for which `keep(entity)` returns `true`, preserving insertion order.
///
/// The mutex is not held while `keep` runs so predicates may safely call game functions/detours.
pub fn retain<F: FnMut(u32) -> bool>(mut keep: F) {
    if vanilla_backend() {
        return vanilla::retain(keep);
    }
    let current = store().clone();
    let kept: Vec<u32> = current.into_iter().filter(|&e| keep(e)).collect();
    *store() = kept;
}

/// Fills a caller-owned vanilla `std::list<u32>` at `out_list_ptr` with the gawk scenery list's
/// elements in insertion order.
pub fn assign_to_vanilla_list(out_list_ptr: u32) {
    if vanilla_backend() {
        return vanilla::assign_to_vanilla_list(out_list_ptr);
    }
    // Snapshot before touching vanilla's PoolAlloc freelist inside `assign_slice`.
    let items = store().clone();
    let dst_sentinel: u32 = get_from_memory(out_list_ptr);
    vanilla_list::assign_slice(dst_sentinel, &items);
}

/// Resets the Rust-owned gawk scenery store (called from `ZTWorldMgr::clear`).
///
/// Under the test-only vanilla backend this is a no-op because vanilla `ZTWorldMgr::clear` does
/// not clear `DAT_00639098` directly (destroyed scenery entities remove themselves individually).
pub fn clear() {
    if vanilla_backend() {
        return;
    }
    store().clear();
}

/// Returns a copy of the active backend's gawk scenery pointers in insertion order.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn snapshot() -> Vec<u32> {
    if vanilla_backend() {
        return vanilla::snapshot();
    }
    store().clone()
}

/// Replaces the Rust store's contents (test helper for restoring state after isolated mutations).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_rust_store(items: Vec<u32>) {
    *store() = items;
}

/// Reads vanilla's raw `DAT_00639098` list directly regardless of the active backend (used by live
/// tests to confirm vanilla's list remains inert/empty when the Rust store owns the data).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn vanilla_list_snapshot() -> Vec<u32> {
    vanilla::snapshot()
}

/// Empties vanilla's raw `DAT_00639098` list directly (used by live tests after exercising the
/// vanilla backend so `DAT_00639098` stays inert).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn clear_vanilla_list() {
    vanilla::clear();
}

/// Replaces vanilla's raw `DAT_00639098` list directly (used by live tests when comparing against
/// `.vanilla()` methods).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_vanilla_list(items: &[u32]) {
    vanilla::replace(items);
}

#[cfg(feature = "reimplementation-tests")]
mod vanilla {
    use openzt_detour::generated::poolalloc::DEALLOCATE as POOL_DEALLOCATE;

    use crate::util::{get_from_memory, save_to_memory};
    use crate::vanilla_list;
    use crate::ztworld::mgr::statics::{static_addr, GAWK_SCENERY_LIST_RVA};

    const LIST_NODE_SIZE: u32 = 12;

    pub(super) fn push(entity: u32) {
        let sentinel: u32 = get_from_memory(static_addr(GAWK_SCENERY_LIST_RVA));
        vanilla_list::push_back(sentinel, entity);
    }

    pub(super) fn remove_all(entity: u32) {
        let sentinel: u32 = get_from_memory(static_addr(GAWK_SCENERY_LIST_RVA));
        vanilla_list::remove_matching(sentinel, entity);
    }

    pub(super) fn retain<F: FnMut(u32) -> bool>(mut keep: F) {
        let head: u32 = get_from_memory(static_addr(GAWK_SCENERY_LIST_RVA));
        if head == 0 {
            return;
        }
        let mut node: u32 = get_from_memory(head);
        while node != head && node != 0 {
            let next: u32 = get_from_memory(node);
            let entity: u32 = get_from_memory(node + 8);
            if !keep(entity) {
                let prev: u32 = get_from_memory(node + 4);
                save_to_memory(prev, next);
                save_to_memory(next + 4, prev);
                unsafe { POOL_DEALLOCATE.original()(node as *const u32, LIST_NODE_SIZE) };
            }
            node = next;
        }
    }

    pub(super) fn assign_to_vanilla_list(out_list_ptr: u32) {
        let gawk_list_addr = static_addr(GAWK_SCENERY_LIST_RVA);
        if out_list_ptr == gawk_list_addr {
            return;
        }
        let src_sentinel: u32 = get_from_memory(gawk_list_addr);
        let dst_sentinel: u32 = get_from_memory(out_list_ptr);
        vanilla_list::assign(dst_sentinel, src_sentinel);
    }

    pub(super) fn snapshot() -> Vec<u32> {
        let head: u32 = get_from_memory(static_addr(GAWK_SCENERY_LIST_RVA));
        if head == 0 {
            return Vec::new();
        }
        vanilla_list::nodes(head).map(vanilla_list::value).collect()
    }

    pub(super) fn clear() {
        let head: u32 = get_from_memory(static_addr(GAWK_SCENERY_LIST_RVA));
        if head != 0 {
            vanilla_list::clear(head);
        }
    }

    pub(super) fn replace(items: &[u32]) {
        let head: u32 = get_from_memory(static_addr(GAWK_SCENERY_LIST_RVA));
        if head != 0 {
            vanilla_list::assign_slice(head, items);
        }
    }
}

#[cfg(not(feature = "reimplementation-tests"))]
mod vanilla {
    pub(super) fn push(_entity: u32) {
        unreachable!("the vanilla gawk scenery backend is test-only")
    }
    pub(super) fn remove_all(_entity: u32) {
        unreachable!("the vanilla gawk scenery backend is test-only")
    }
    pub(super) fn retain<F: FnMut(u32) -> bool>(_keep: F) {
        unreachable!("the vanilla gawk scenery backend is test-only")
    }
    pub(super) fn assign_to_vanilla_list(_out_list_ptr: u32) {
        unreachable!("the vanilla gawk scenery backend is test-only")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gawk_scenery_store_push_duplicate_remove_retain_and_clear() {
        clear();
        assert!(store().is_empty());

        push(0x1000);
        push(0x2000);
        push(0x1000);
        push(0x3000);
        assert_eq!(*store(), vec![0x1000, 0x2000, 0x1000, 0x3000]);

        remove_all(0x1000);
        assert_eq!(*store(), vec![0x2000, 0x3000]);

        // Removing an absent element is a no-op.
        remove_all(0x9999);
        assert_eq!(*store(), vec![0x2000, 0x3000]);

        retain(|e| e != 0x2000);
        assert_eq!(*store(), vec![0x3000]);

        clear();
        assert!(store().is_empty());
    }
}
