//! Rust-owned backing store for the global per-codename counter map (`DAT_0063e260`,
//! `std::map<std::string, i32>`).
//!
//! Whole-program xref verification confirmed that every non-init/teardown reader and writer of
//! `0x0063e260` is ported:
//! - `BFWorldMgr::save` (`0x00477b4e`) and `BFWorldMgr::load` (`0x0044f280`), `persistence_and_types.rs`
//! - `ZTWorldMgr::guesticide` and `ZTWorldMgr::resetAnimalCounts` (`0x004c9fd4`), `sweeps_and_placement.rs`
//! - `BFEntityType::getUnitCount` (`0x004f6cc5`), `bfentitytype/lookup.rs`
//! - `ZTUI::gameopts::startNewGame` (`0x004ca15d`), `ztgameopts.rs` (clears the map)
//!
//! The remaining references are the static constructor (`0x0057b9ee`) and the `atexit` destructor
//! (`0x00588546`). Vanilla's static stays an empty, inert map so that destructor tears it down cleanly.
//!
//! ## Key order
//!
//! Vanilla orders the keys with `string_less_0x404a9b` (`0x00404a9b`): it compares
//! `min(len_a, len_b)` bytes with `REPE CMPSB` (unsigned byte compare), and when those bytes are equal
//! the shorter string is less. That is the order of `[u8]::cmp`, so `BTreeMap<Vec<u8>, _>` iterates in
//! the same order as vanilla's in-order walk and `BFWorldMgr::save` writes the same bytes. The building
//! map store (`building_map.rs`) relies on the same comparator for its own `BTreeMap<Vec<u8>, _>`.
//!
//! ## Vanilla semantics kept
//!
//! - Reading a name creates its entry with count `0` (`getUnitCount`), and the entry then appears in
//!   the next save.
//! - `zero_entry` keeps the key (`guesticide`, `resetAnimalCounts`).
//! - `ZTWorldMgr::clear` does **not** reset this store (vanilla's `clear` does not touch `0x0063e260`);
//!   only `BFWorldMgr::load` and `startNewGame` clear it.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

static COUNTER_MAP: LazyLock<Mutex<BTreeMap<Vec<u8>, i32>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn store() -> MutexGuard<'static, BTreeMap<Vec<u8>, i32>> {
    COUNTER_MAP.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Test-only switch routing all accessors to vanilla's `DAT_0063e260` RB-tree map so live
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

/// Runs `f` with the vanilla-memory backend (`DAT_0063e260`) active and restores the previous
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

/// Returns `name`'s count, inserting `{name, 0}` first when there is no entry (`map::operator[]`).
pub fn get_or_insert_zero(name: &[u8]) -> i32 {
    if vanilla_backend() {
        return vanilla::get_or_insert_zero(name);
    }
    *store().entry(name.to_vec()).or_insert(0)
}

/// Adds `delta` (wrapping) to `name`'s count, inserting `{name, 0}` first when there is no entry, and
/// returns the new count.
pub fn add(name: &[u8], delta: i32) -> i32 {
    if vanilla_backend() {
        return vanilla::add(name, delta);
    }
    let mut map = store();
    let count = map.entry(name.to_vec()).or_insert(0);
    *count = count.wrapping_add(delta);
    *count
}

/// Sets `name`'s count to `value`, inserting the entry when absent.
pub fn set(name: &[u8], value: i32) {
    if vanilla_backend() {
        return vanilla::set(name, value);
    }
    store().insert(name.to_vec(), value);
}

/// Sets `name`'s count to `0`, inserting the entry when absent. The key stays in the map.
pub fn zero_entry(name: &[u8]) {
    set(name, 0);
}

/// Removes every entry.
pub fn clear() {
    if vanilla_backend() {
        return vanilla::clear();
    }
    store().clear();
}

/// Returns every `(name, count)` pair in key order, the order `BFWorldMgr::save` walks them in.
///
/// The lock is released before returning so callers may invoke game code per entry.
pub fn entries() -> Vec<(Vec<u8>, i32)> {
    if vanilla_backend() {
        return vanilla::entries();
    }
    store().iter().map(|(name, count)| (name.clone(), *count)).collect()
}

/// Returns a copy of the active backend's counter map.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn snapshot() -> BTreeMap<Vec<u8>, i32> {
    entries().into_iter().collect()
}

/// Returns a copy of the Rust store's counter map regardless of the active backend.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn rust_snapshot() -> BTreeMap<Vec<u8>, i32> {
    store().clone()
}

/// Replaces the Rust store's contents (test helper for restoring state after isolated mutations).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_rust_store(map: BTreeMap<Vec<u8>, i32>) {
    *store() = map;
}

/// Empties the Rust store directly (used by live tests after reloading the zoo while the vanilla
/// backend was active, since the reload's writes went to vanilla's map).
#[cfg(any(test, feature = "reimplementation-tests"))]
pub(crate) fn clear_rust_store() {
    store().clear();
}

/// Reads vanilla's raw `DAT_0063e260` RB-tree map directly regardless of active backend (used by
/// live tests to confirm vanilla's static stays empty/inert when the Rust store owns the data).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn vanilla_map_snapshot() -> BTreeMap<Vec<u8>, i32> {
    vanilla::entries().into_iter().collect()
}

/// Empties and frees vanilla's raw `DAT_0063e260` RB-tree map directly so it stays inert after
/// tests that exercise the vanilla backend or `.vanilla()` methods.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn clear_vanilla_map() {
    vanilla::clear();
}

/// Replaces vanilla's raw `DAT_0063e260` RB-tree map with `map` (used by live tests when comparing
/// against `.vanilla()` methods).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_vanilla_map(map: &BTreeMap<Vec<u8>, i32>) {
    vanilla::clear();
    for (name, count) in map {
        vanilla::set(name, *count);
    }
}

/// Runs `f`, a `.vanilla()` call that reads or writes `DAT_0063e260` itself, against a copy of the
/// Rust store: vanilla's map is filled from the store first, the vanilla backend is active while `f`
/// runs (so a hooked accessor `f` reaches, such as `getUnitCount`, sees the same map), and afterwards
/// whatever `f` left in vanilla's map becomes the store's contents and vanilla's map is emptied again
/// so it stays inert.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn run_vanilla_on_store<R>(f: impl FnOnce() -> R) -> R {
    replace_vanilla_map(&rust_snapshot());
    let result = with_vanilla_backend(f);
    replace_rust_store(vanilla_map_snapshot());
    clear_vanilla_map();
    result
}

#[cfg(feature = "reimplementation-tests")]
mod vanilla {
    use std::ffi::c_void;

    use openzt_detour::generated::msvc_std_basic_string::BASIC_STRING_0;

    use crate::util::{get_from_memory, save_to_memory};
    use crate::vanilla_rbtree;
    use crate::vanilla_string::{object_bytes, VanillaString};
    use crate::ztworld::mgr::statics::{static_addr, COUNTER_MAP_RVA};

    const STRING_MAP_KEY_OFFSET: u32 = 0x10;
    const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;

    fn node_for(name: &[u8]) -> u32 {
        let map_addr = static_addr(COUNTER_MAP_RVA);
        vanilla_rbtree::rb_string_map_find_or_insert(map_addr, name, &|b| VanillaString::from_bytes(b).release()).0
    }

    pub(super) fn get_or_insert_zero(name: &[u8]) -> i32 {
        get_from_memory(node_for(name) + STRING_MAP_VALUE_OFFSET)
    }

    pub(super) fn add(name: &[u8], delta: i32) -> i32 {
        let node = node_for(name);
        let next = get_from_memory::<i32>(node + STRING_MAP_VALUE_OFFSET).wrapping_add(delta);
        save_to_memory(node + STRING_MAP_VALUE_OFFSET, next);
        next
    }

    pub(super) fn set(name: &[u8], value: i32) {
        save_to_memory(node_for(name) + STRING_MAP_VALUE_OFFSET, value);
    }

    pub(super) fn clear() {
        let map_addr = static_addr(COUNTER_MAP_RVA);
        vanilla_rbtree::rb_string_map_clear(map_addr, &|node| unsafe {
            BASIC_STRING_0.original()((node + STRING_MAP_KEY_OFFSET) as *const c_void);
        });
    }

    pub(super) fn entries() -> Vec<(Vec<u8>, i32)> {
        let head: u32 = get_from_memory(static_addr(COUNTER_MAP_RVA));
        if head == 0 {
            return Vec::new();
        }
        vanilla_rbtree::walk_nodes(head)
            .map(|node| (object_bytes(node + STRING_MAP_KEY_OFFSET), get_from_memory(node + STRING_MAP_VALUE_OFFSET)))
            .collect()
    }
}

#[cfg(not(feature = "reimplementation-tests"))]
mod vanilla {
    pub(super) fn get_or_insert_zero(_name: &[u8]) -> i32 {
        unreachable!("the vanilla counter_map backend is test-only")
    }
    pub(super) fn add(_name: &[u8], _delta: i32) -> i32 {
        unreachable!("the vanilla counter_map backend is test-only")
    }
    pub(super) fn set(_name: &[u8], _value: i32) {
        unreachable!("the vanilla counter_map backend is test-only")
    }
    pub(super) fn clear() {
        unreachable!("the vanilla counter_map backend is test-only")
    }
    pub(super) fn entries() -> Vec<(Vec<u8>, i32)> {
        unreachable!("the vanilla counter_map backend is test-only")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_map_store_reads_create_increments_zero_clear_and_key_order() {
        clear_rust_store();
        assert!(entries().is_empty());

        // Reading a name creates its entry with a zero count.
        assert_eq!(get_or_insert_zero(b"elephant"), 0);
        assert_eq!(entries(), vec![(b"elephant".to_vec(), 0)]);

        // `add` creates absent entries and wraps.
        assert_eq!(add(b"elephant", 1), 1);
        assert_eq!(add(b"elephant", 1), 2);
        assert_eq!(add(b"lion", 1), 1);
        set(b"wrap", i32::MAX);
        assert_eq!(add(b"wrap", 1), i32::MIN);
        set(b"wrap", 0);

        // `zero_entry` keeps the key; it also creates an absent one.
        zero_entry(b"elephant");
        zero_entry(b"zebra");
        assert_eq!(get_or_insert_zero(b"elephant"), 0);
        assert_eq!(get_or_insert_zero(b"lion"), 1);

        // Unsigned-byte order with a length tie-break, as `string_less_0x404a9b` orders them.
        set(b"ab", 1);
        set(b"b", 2);
        set(b"", 3);
        set(&[0xff], 4);
        set(&[0x01], 5);
        let keys: Vec<Vec<u8>> = entries().into_iter().map(|(key, _)| key).collect();
        assert_eq!(
            keys,
            vec![
                b"".to_vec(),
                vec![0x01],
                b"ab".to_vec(),
                b"b".to_vec(),
                b"elephant".to_vec(),
                b"lion".to_vec(),
                b"wrap".to_vec(),
                b"zebra".to_vec(),
                vec![0xff],
            ]
        );

        clear();
        assert!(entries().is_empty());
    }
}
