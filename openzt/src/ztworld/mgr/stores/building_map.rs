//! Rust-owned backing store for the global building lists map (`DAT_00639060`,
//! `std::map<std::string, std::list<ZTBuilding*>>`) and the grandstand key constant
//! (`DAT_00639070`, `"grandstand"`).
//!
//! Stage 9's whole-program survey confirmed that every non-init/teardown reader and writer of
//! `0x00639060` and `0x00639070` is ported in `ztworld::mgr`:
//! - `ZTWorldMgr::initBuildingMap` (`0x004c75ae`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::satisfies` (`0x0041239d`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::addToBuildingList` (`0x004516a9`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::removeFromBuildingList` (`0x00500339`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::getBuildingList` (`0x00413db8`, `registries_and_shows.rs`; also reached by
//!   `getAttractions`, `getNumSites`, and `removeFromMemberLists`)
//! - `ZTWorldMgr::setGrandstandPrice` (`0x004742ed`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::updateShowAssociations` (`0x005b3068`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::getGrandstandsUpkeep` (`0x0059e8f0`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::findNearestUnseenStartingShow` (`0x00440f0c`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::playShowSound` (`0x005a28fb`, `registries_and_shows.rs`)
//! - `ZTWorldMgr::listen` (`0x0056c2a0`, `update_and_events.rs`)
//!
//! Keys are kept in byte-wise lexicographical order (`BTreeMap<Vec<u8>, Vec<u32>>`), matching
//! vanilla's `std::map<std::string, std::list<ZTBuilding*>>` (the string comparator's disassembly is
//! read in `counter_map.rs`'s "Key order" section), and each value list preserves
//! insertion order (and duplicates on repeated `push`, removed together by `remove_all`). Raw
//! `ZTBuilding*` pointers are stored as `u32` without owning the pointees. Vanilla's static
//! `DAT_00639060` remains empty and inert so its `atexit` destructor tears down cleanly.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::util::get_from_memory;
use crate::vanilla_list;

/// Constant replacing vanilla's static `DAT_00639070` (`std::string("grandstand")`).
pub const GRANDSTAND_KEY: &[u8] = b"grandstand";

static BUILDING_MAP: LazyLock<Mutex<BTreeMap<Vec<u8>, Vec<u32>>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn store() -> MutexGuard<'static, BTreeMap<Vec<u8>, Vec<u32>>> {
    BUILDING_MAP.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Test-only switch routing all accessors to vanilla's `DAT_00639060` RB-tree map so live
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

/// Runs `f` with the vanilla-memory backend (`DAT_00639060`) active and restores the previous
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

/// Rebuilds the building map with an empty list for every need name in `needs` (called from
/// `ZTWorldMgr::initBuildingMap`).
pub fn init_from_needs(needs: &[Vec<u8>]) {
    if vanilla_backend() {
        return vanilla::init_from_needs(needs);
    }
    let mut map = store();
    map.clear();
    for need in needs {
        map.insert(need.clone(), Vec::new());
    }
}

/// Returns whether `building_ptr` is currently listed under `need`.
pub fn contains(need: &[u8], building_ptr: u32) -> bool {
    if vanilla_backend() {
        return vanilla::contains(need, building_ptr);
    }
    store().get(need).is_some_and(|list| list.contains(&building_ptr))
}

/// Appends `building_ptr` to `need`'s list if `need` exists in the map (preserving insertion order
/// and duplicates, matching vanilla's `rb_string_map_find` + `std::list::push_back`).
///
/// A `need` with no key is ignored. Vanilla's `addToBuildingList` (`0x004516a9`) does not check the
/// lookup and uses the map's header node as if it were a list node, which reads and writes garbage;
/// the same applies to `removeFromBuildingList` and `getBuildingList`. The port picks the defined
/// outcome (no change; an empty result) instead of reproducing that.
pub fn push(need: &[u8], building_ptr: u32) {
    if vanilla_backend() {
        return vanilla::push(need, building_ptr);
    }
    if let Some(list) = store().get_mut(need) {
        list.push(building_ptr);
    }
}

/// Removes every occurrence of `building_ptr` from `need`'s list if `need` exists in the map.
pub fn remove_all(need: &[u8], building_ptr: u32) {
    if vanilla_backend() {
        return vanilla::remove_all(need, building_ptr);
    }
    if let Some(list) = store().get_mut(need) {
        list.retain(|&b| b != building_ptr);
    }
}

/// Fills a caller-owned vanilla `std::list<u32>` at `out_list_ptr` with the building list for
/// `need`, or clears `out_list_ptr` if `need` is absent.
pub fn assign_to_vanilla_list(need: &[u8], out_list_ptr: u32) {
    if vanilla_backend() {
        return vanilla::assign_to_vanilla_list(need, out_list_ptr);
    }
    // Snapshot before touching vanilla's PoolAlloc freelist inside `assign_slice`/`clear`.
    let items: Option<Vec<u32>> = store().get(need).cloned();
    if out_list_ptr == 0 {
        return;
    }
    let dst_sentinel: u32 = get_from_memory(out_list_ptr);
    if dst_sentinel == 0 {
        return;
    }
    match items {
        Some(list) => vanilla_list::assign_slice(dst_sentinel, &list),
        None => vanilla_list::clear(dst_sentinel),
    }
}

/// Returns a cloned snapshot of the building list for `need` (or an empty `Vec` if absent).
///
/// Releasing the lock before returning ensures callers can invoke game detours per building
/// without holding the store mutex.
pub fn get_list(need: &[u8]) -> Vec<u32> {
    if vanilla_backend() {
        return vanilla::get_list(need);
    }
    store().get(need).cloned().unwrap_or_default()
}

/// Returns every distinct `ZTBuilding*` across all need lists in ascending pointer order,
/// matching the `std::set<ZTBuilding*>` collection built by `ZTWorldMgr::rubbleAllBuildings`
/// (`0x0060d694`). Releases the lock before returning so callers can invoke virtuals safely.
pub fn all_unique_buildings_sorted() -> Vec<u32> {
    if vanilla_backend() {
        return vanilla::all_unique_buildings_sorted();
    }
    let set: std::collections::BTreeSet<u32> = store().values().flatten().copied().collect();
    set.into_iter().collect()
}

/// Returns a copy of the active backend's building map (`need -> buildings` in insertion order).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
    if vanilla_backend() {
        return vanilla::snapshot();
    }
    store().clone()
}

/// Returns a copy of the Rust store's building map regardless of active backend.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn rust_snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
    store().clone()
}

/// Replaces the Rust store's contents (test helper for restoring state after isolated mutations).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_rust_store(map: BTreeMap<Vec<u8>, Vec<u32>>) {
    *store() = map;
}

/// Reads vanilla's raw `DAT_00639060` RB-tree map directly regardless of active backend (used by
/// live tests to confirm vanilla's static stays empty/inert when the Rust store owns the data).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn vanilla_map_snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
    vanilla::snapshot()
}

/// Empties and frees vanilla's raw `DAT_00639060` RB-tree map directly so it stays inert after
/// tests that exercise the vanilla backend or `.vanilla()` methods.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn clear_vanilla_map() {
    vanilla::clear();
}

/// Replaces vanilla's raw `DAT_00639060` RB-tree map with `map` (used by live tests when comparing
/// against `.vanilla()` methods).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_vanilla_map(map: &BTreeMap<Vec<u8>, Vec<u32>>) {
    vanilla::replace(map);
}

#[cfg(feature = "reimplementation-tests")]
mod vanilla {
    use std::collections::BTreeMap;
    use std::ffi::c_void;

    use openzt_detour::generated::{
        msvc_std_basic_string::BASIC_STRING_0,
        poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    };

    use crate::util::{get_from_memory, save_to_memory};
    use crate::vanilla_list;
    use crate::vanilla_rbtree;
    use crate::vanilla_string::{object_bytes, VanillaString};
    use crate::ztworld::mgr::statics::{static_addr, BUILDING_MAP_RVA};

    const STRING_MAP_KEY_OFFSET: u32 = 0x10;
    const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;

    unsafe fn allocate_list_sentinel() -> u32 {
        let sentinel = unsafe { POOLALLOC_ALLOCATE.original()(0xc) } as u32;
        save_to_memory(sentinel, sentinel);
        save_to_memory(sentinel + 4, sentinel);
        sentinel
    }

    fn free_list_with_sentinel(sentinel: u32) {
        if sentinel != 0 {
            vanilla_list::clear(sentinel);
            vanilla_list::free_node(sentinel);
        }
    }

    pub(super) fn clear() {
        let map_addr = static_addr(BUILDING_MAP_RVA);
        let map_size: u32 = get_from_memory(map_addr + 4);
        if map_size != 0 {
            vanilla_rbtree::rb_string_map_clear(map_addr, &|node| {
                let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
                free_list_with_sentinel(sentinel);
                unsafe { BASIC_STRING_0.vanilla()((node + STRING_MAP_KEY_OFFSET) as *const c_void) };
            });
        }
    }

    pub(super) fn init_from_needs(needs: &[Vec<u8>]) {
        clear();
        let map_addr = static_addr(BUILDING_MAP_RVA);
        for key_bytes in needs {
            let (node, inserted) =
                vanilla_rbtree::rb_string_map_find_or_insert(map_addr, key_bytes, &|b| VanillaString::from_bytes(b).release());
            if inserted {
                let sentinel = unsafe { allocate_list_sentinel() };
                save_to_memory(node + STRING_MAP_VALUE_OFFSET, sentinel);
            } else {
                let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
                vanilla_list::clear(sentinel);
            }
        }
    }

    pub(super) fn replace(map: &BTreeMap<Vec<u8>, Vec<u32>>) {
        clear();
        let map_addr = static_addr(BUILDING_MAP_RVA);
        for (key_bytes, buildings) in map {
            let (node, inserted) =
                vanilla_rbtree::rb_string_map_find_or_insert(map_addr, key_bytes, &|b| VanillaString::from_bytes(b).release());
            let sentinel = if inserted {
                let s = unsafe { allocate_list_sentinel() };
                save_to_memory(node + STRING_MAP_VALUE_OFFSET, s);
                s
            } else {
                let s: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
                vanilla_list::clear(s);
                s
            };
            for &b in buildings {
                vanilla_list::push_back(sentinel, b);
            }
        }
    }

    pub(super) fn contains(need: &[u8], building_ptr: u32) -> bool {
        let map_addr = static_addr(BUILDING_MAP_RVA);
        if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, need) {
            let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            for list_node in vanilla_list::nodes(sentinel) {
                if vanilla_list::value(list_node) == building_ptr {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn push(need: &[u8], building_ptr: u32) {
        let map_addr = static_addr(BUILDING_MAP_RVA);
        if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, need) {
            let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            vanilla_list::push_back(sentinel, building_ptr);
        }
    }

    pub(super) fn remove_all(need: &[u8], building_ptr: u32) {
        let map_addr = static_addr(BUILDING_MAP_RVA);
        if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, need) {
            let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            vanilla_list::remove_matching(sentinel, building_ptr);
        }
    }

    pub(super) fn assign_to_vanilla_list(need: &[u8], out_list_ptr: u32) {
        let map_addr = static_addr(BUILDING_MAP_RVA);
        if let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, need) {
            let src_field_addr = node + STRING_MAP_VALUE_OFFSET;
            if out_list_ptr == src_field_addr {
                return;
            }
            let src_sentinel: u32 = get_from_memory(src_field_addr);
            let dst_sentinel: u32 = get_from_memory(out_list_ptr);
            vanilla_list::assign(dst_sentinel, src_sentinel);
        } else if out_list_ptr != 0 {
            let dst_sentinel: u32 = get_from_memory(out_list_ptr);
            if dst_sentinel != 0 {
                vanilla_list::clear(dst_sentinel);
            }
        }
    }

    pub(super) fn get_list(need: &[u8]) -> Vec<u32> {
        let map_addr = static_addr(BUILDING_MAP_RVA);
        let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, need) else {
            return Vec::new();
        };
        let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        if sentinel == 0 {
            return Vec::new();
        }
        vanilla_list::nodes(sentinel).map(vanilla_list::value).collect()
    }

    pub(super) fn snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
        let mut out = BTreeMap::new();
        let head: u32 = get_from_memory(static_addr(BUILDING_MAP_RVA));
        if head != 0 {
            for node in vanilla_rbtree::walk_nodes(head) {
                let need = object_bytes(node + STRING_MAP_KEY_OFFSET);
                let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
                let list = if sentinel != 0 {
                    vanilla_list::nodes(sentinel).map(vanilla_list::value).collect()
                } else {
                    Vec::new()
                };
                out.insert(need, list);
            }
        }
        out
    }
    pub(super) fn all_unique_buildings_sorted() -> Vec<u32> {
        let set: std::collections::BTreeSet<u32> = snapshot().values().flatten().copied().collect();
        set.into_iter().collect()
    }
}

#[cfg(not(feature = "reimplementation-tests"))]
mod vanilla {
    pub(super) fn init_from_needs(_needs: &[Vec<u8>]) {
        unreachable!("the vanilla building_map backend is test-only")
    }
    pub(super) fn contains(_need: &[u8], _building_ptr: u32) -> bool {
        unreachable!("the vanilla building_map backend is test-only")
    }
    pub(super) fn push(_need: &[u8], _building_ptr: u32) {
        unreachable!("the vanilla building_map backend is test-only")
    }
    pub(super) fn remove_all(_need: &[u8], _building_ptr: u32) {
        unreachable!("the vanilla building_map backend is test-only")
    }
    pub(super) fn assign_to_vanilla_list(_need: &[u8], _out_list_ptr: u32) {
        unreachable!("the vanilla building_map backend is test-only")
    }
    pub(super) fn get_list(_need: &[u8]) -> Vec<u32> {
        unreachable!("the vanilla building_map backend is test-only")
    }
    pub(super) fn all_unique_buildings_sorted() -> Vec<u32> {
        unreachable!("the vanilla building_map backend is test-only")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn building_map_store_init_push_contains_remove_and_clear_lists() {
        init_from_needs(&[b"thirst".to_vec(), b"fun".to_vec(), b"thirst".to_vec(), b"grandstand".to_vec()]);
        let keys: Vec<Vec<u8>> = store().keys().cloned().collect();
        assert_eq!(keys, vec![b"fun".to_vec(), b"grandstand".to_vec(), b"thirst".to_vec()]);

        // Missing key is ignored.
        push(b"absent", 0x1000);
        assert!(!contains(b"absent", 0x1000));
        assert!(get_list(b"absent").is_empty());

        // Insertion order and duplicates preserved.
        push(b"fun", 0x1000);
        push(b"fun", 0x2000);
        push(b"fun", 0x1000);
        assert!(contains(b"fun", 0x1000));
        assert!(contains(b"fun", 0x2000));
        assert_eq!(get_list(b"fun"), vec![0x1000, 0x2000, 0x1000]);

        remove_all(b"fun", 0x1000);
        assert!(!contains(b"fun", 0x1000));
        assert_eq!(get_list(b"fun"), vec![0x2000]);

        push(GRANDSTAND_KEY, 0x3000);
        assert_eq!(get_list(GRANDSTAND_KEY), vec![0x3000]);

        // Removing every listed building leaves the keys in place.
        remove_all(b"fun", 0x2000);
        remove_all(GRANDSTAND_KEY, 0x3000);
        assert!(get_list(b"fun").is_empty());
        assert!(get_list(GRANDSTAND_KEY).is_empty());
        assert_eq!(store().len(), 3);

        // Clean up global store.
        store().clear();
    }
}
