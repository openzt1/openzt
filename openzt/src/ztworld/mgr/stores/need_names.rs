//! Rust-owned backing store for global building need/satisfier names (`DAT_00639080`,
//! `std::vector<std::string>`).
//!
//! Stage 9's whole-program survey confirmed that every non-init/teardown reader and writer of
//! `0x00639080` is ported:
//! - Writer: `ZTBuildingType::pushSatisfier` (`0x00460f66`, detoured in `ztscenerytype_config.rs`)
//! - Readers: `ZTWorldMgr::getNeedIndex` (`0x0043aa46`), `ZTWorldMgr::getNeedFromIndex`
//!   (`0x0042aeaf`), `ZTWorldMgr::initBuildingMap` (`0x004c75ae`),
//!   `ZTWorldMgr::addToAllBuildingLists` (`0x00451650`), and
//!   `ZTWorldMgr::removeFromAllBuildingLists` (`0x005002ac`), all detoured in
//!   `ztworld/mgr/registries_and_shows.rs`.
//!
//! `SATISFIERS` is populated once during startup (`ZTBuildingType::loadGlobalCharacteristics`) and
//! is intentionally NOT cleared by `ZTWorldMgr::clear`, because `ZTWorldMgr::load` calls
//! `initBuildingMap()` to rebuild the building map keys from it. Vanilla's static `DAT_00639080`
//! remains empty and inert so its `atexit` destructor tears down cleanly.

use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

static NEED_NAMES: LazyLock<Mutex<Vec<Vec<u8>>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn store() -> MutexGuard<'static, Vec<Vec<u8>>> {
    NEED_NAMES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Test-only switch routing all accessors to vanilla's `DAT_00639080` `std::vector<std::string>`
/// so live comparison tests can exercise the exact same scenario against both backends.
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

/// Runs `f` with the vanilla-memory backend (`DAT_00639080`) active and restores the previous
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

/// Appends a need name to the global satisfiers list, preserving insertion order.
pub fn push(name: Vec<u8>) {
    if vanilla_backend() {
        return vanilla::push(&name);
    }
    store().push(name);
}

/// Pure helper matching `ZTWorldMgr::getNeedIndex` (`0x0043aa46`): returns the matching index,
/// `-1` if empty, or `(len - 1) as i8` if non-empty and not found (exact vanilla `.asm` quirk).
fn find_index_in_slice(needs: &[Vec<u8>], target: &[u8]) -> i8 {
    let mut idx: i8 = -1;
    for need in needs {
        idx = idx.wrapping_add(1);
        if need.as_slice() == target {
            return idx;
        }
    }
    idx
}

/// Scans the satisfiers list for `target`, preserving vanilla `ZTWorldMgr::getNeedIndex`'s
/// not-found quirk (`-1` when empty, `(len - 1) as i8` when non-empty and absent).
pub fn find_index(target: &[u8]) -> i8 {
    if vanilla_backend() {
        return vanilla::find_index(target);
    }
    find_index_in_slice(&store(), target)
}

/// Returns the need name at `index`, or an empty `Vec` if `index` is out of range.
pub fn get_from_index(index: u8) -> Vec<u8> {
    if vanilla_backend() {
        return vanilla::get_from_index(index);
    }
    store().get(index as usize).cloned().unwrap_or_default()
}

/// Returns a cloned snapshot of all need names in insertion order.
///
/// Releasing the lock before returning ensures callers can invoke game detours per need without
/// holding the store mutex.
pub fn all() -> Vec<Vec<u8>> {
    if vanilla_backend() {
        return vanilla::snapshot();
    }
    store().clone()
}

/// Returns a copy of the active backend's need names in insertion order.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn snapshot() -> Vec<Vec<u8>> {
    all()
}

/// Returns a copy of the Rust store's need names regardless of active backend.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn rust_snapshot() -> Vec<Vec<u8>> {
    store().clone()
}

/// Replaces the Rust store's contents (test helper for restoring state after isolated mutations).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_rust_store(items: Vec<Vec<u8>>) {
    *store() = items;
}

/// Empties the Rust store (test helper for isolated `pushSatisfier` / `loadGlobalCharacteristics`
/// tests).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn clear_rust_store() {
    store().clear();
}

/// Reads vanilla's raw `DAT_00639080` vector directly regardless of active backend (used by live
/// tests to confirm vanilla's static stays empty/inert when the Rust store owns the data).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn vanilla_snapshot() -> Vec<Vec<u8>> {
    vanilla::snapshot()
}

/// Empties and frees vanilla's raw `DAT_00639080` vector directly so it stays inert after tests
/// that exercise the vanilla backend or `.vanilla()` methods.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn clear_vanilla_vector() {
    vanilla::clear();
}

/// Replaces vanilla's raw `DAT_00639080` vector with `items` (used by live tests when comparing
/// against `.vanilla()` methods).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_vanilla_vector(items: &[Vec<u8>]) {
    vanilla::clear();
    for item in items {
        vanilla::push(item);
    }
}

#[cfg(feature = "reimplementation-tests")]
mod vanilla {
    use std::ffi::c_void;

    use openzt_detour::generated::{
        msvc_std_basic_string::BASIC_STRING_0,
        poolalloc::DEALLOCATE as POOL_DEALLOCATE,
    };

    use crate::util::{get_from_memory, save_to_memory};
    use crate::vanilla_string::{object_bytes, VanillaString};
    use crate::ztworld::mgr::statics::{static_addr, SATISFIERS_RVA};

    pub(super) fn push(bytes: &[u8]) {
        let satisfiers = static_addr(SATISFIERS_RVA);
        let copy = VanillaString::from_bytes(bytes).release();
        let (vector_end, vector_capacity) = (get_from_memory::<u32>(satisfiers + 4), get_from_memory::<u32>(satisfiers + 8));
        if vector_end == vector_capacity {
            crate::vanilla_vector::push_words(satisfiers, copy, |old_begin, old_capacity_bytes| {
                if old_begin != 0 {
                    unsafe { POOL_DEALLOCATE.original()(old_begin as *const u32, old_capacity_bytes / 12 * 12) };
                }
            });
        } else {
            for (index, word) in copy.into_iter().enumerate() {
                save_to_memory::<u32>(vector_end + index as u32 * 4, word);
            }
            save_to_memory::<u32>(satisfiers + 4, vector_end + 12);
        }
    }

    pub(super) fn find_index(target: &[u8]) -> i8 {
        let satisfiers = static_addr(SATISFIERS_RVA);
        let mut cur: u32 = get_from_memory(satisfiers);
        let end: u32 = get_from_memory(satisfiers + 4);
        let mut idx: i8 = -1;
        while cur != end {
            idx = idx.wrapping_add(1);
            if object_bytes(cur).as_slice() == target {
                return idx;
            }
            cur = cur.wrapping_add(0xc);
        }
        idx
    }

    pub(super) fn get_from_index(index: u8) -> Vec<u8> {
        let satisfiers = static_addr(SATISFIERS_RVA);
        let start: u32 = get_from_memory(satisfiers);
        let end: u32 = get_from_memory(satisfiers + 4);
        let count = (end as i32).wrapping_sub(start as i32) / 0xc;
        if (index as i32) < count {
            object_bytes(start.wrapping_add((index as u32) * 0xc))
        } else {
            Vec::new()
        }
    }

    pub(super) fn snapshot() -> Vec<Vec<u8>> {
        let satisfiers = static_addr(SATISFIERS_RVA);
        let start: u32 = get_from_memory(satisfiers);
        let end: u32 = get_from_memory(satisfiers + 4);
        if start == 0 || end < start {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut cur = start;
        while cur < end {
            out.push(object_bytes(cur));
            cur = cur.wrapping_add(0xc);
        }
        out
    }

    pub(super) fn clear() {
        let satisfiers = static_addr(SATISFIERS_RVA);
        let start: u32 = get_from_memory(satisfiers);
        let end: u32 = get_from_memory(satisfiers + 4);
        let cap: u32 = get_from_memory(satisfiers + 8);
        if start != 0 {
            let mut cur = start;
            while cur < end {
                unsafe { BASIC_STRING_0.original()(cur as *const c_void) };
                cur = cur.wrapping_add(0xc);
            }
            if cap > start {
                unsafe { POOL_DEALLOCATE.original()(start as *const u32, (cap - start) / 12 * 12) };
            }
        }
        save_to_memory::<u32>(satisfiers, 0);
        save_to_memory::<u32>(satisfiers + 4, 0);
        save_to_memory::<u32>(satisfiers + 8, 0);
    }
}

#[cfg(not(feature = "reimplementation-tests"))]
mod vanilla {
    pub(super) fn push(_bytes: &[u8]) {
        unreachable!("the vanilla need_names backend is test-only")
    }
    pub(super) fn find_index(_target: &[u8]) -> i8 {
        unreachable!("the vanilla need_names backend is test-only")
    }
    pub(super) fn get_from_index(_index: u8) -> Vec<u8> {
        unreachable!("the vanilla need_names backend is test-only")
    }
    pub(super) fn snapshot() -> Vec<Vec<u8>> {
        unreachable!("the vanilla need_names backend is test-only")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn need_names_store_push_find_index_quirk_and_get_from_index() {
        store().clear();
        assert_eq!(find_index(b"hunger"), -1);
        assert_eq!(get_from_index(0), Vec::<u8>::new());

        push(b"hunger".to_vec());
        push(b"thirst".to_vec());
        push(b"fun".to_vec());

        assert_eq!(all(), vec![b"hunger".to_vec(), b"thirst".to_vec(), b"fun".to_vec()]);
        assert_eq!(find_index(b"hunger"), 0);
        assert_eq!(find_index(b"thirst"), 1);
        assert_eq!(find_index(b"fun"), 2);
        // Vanilla not-found quirk: returns (len - 1) as i8 when non-empty.
        assert_eq!(find_index(b"missing"), 2);

        assert_eq!(get_from_index(0), b"hunger".to_vec());
        assert_eq!(get_from_index(2), b"fun".to_vec());
        assert_eq!(get_from_index(3), Vec::<u8>::new());
        assert_eq!(get_from_index(255), Vec::<u8>::new());

        store().clear();
    }
}
