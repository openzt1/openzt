//! Rust-owned backing store for the global named object lists map (`DAT_0063b0f0`,
//! `std::map<std::string, std::vector<u32>*>`).
//!
//! Whole-program xref verification confirmed that every non-init/teardown reader and writer of
//! `0x0063b0f0` and every caller of `ZTWorldMgr::getObjectListObjects` (`0x004a25b5`) is ported:
//! - `ZTWorldMgr::addToObjectList` (`0x004fdf04`, detoured in `registries_and_shows.rs`)
//! - `ZTWorldMgr::removeFromObjectList` (`0x004fe8f7`, detoured in `registries_and_shows.rs`)
//! - `ZTWorldMgr::getObjectListObjects` (`0x004a25b5`, detoured in `registries_and_shows.rs`)
//! - `ZTMaint::isMatchingEntityInWorld` (`0x004a2408`, detoured in `ztmaint.rs`)
//! - `ZTMaint::findClosestEntity` (`0x0060c2ca`, detoured in `ztmaint.rs`)
//!
//! Vanilla semantics preserved here:
//! - `add` creates the key if absent and appends `value`, keeping duplicates.
//! - `remove` deletes only the **first** matching value (not every occurrence), and when that
//!   empties the list the key is erased from the map.
//! - `ZTWorldMgr::clear` does **not** reset this store (vanilla's `clear` does not touch
//!   `0x0063b0f0`; entries leave through `ZTScenery::removeFromMap`'s `listableObject` path).
//!
//! Keys are kept in byte-wise lexicographical order (`BTreeMap<Vec<u8>, Vec<u32>>`), and values
//! are raw `BFEntity*` pointers stored as `u32` without owning the pointees. Vanilla's static
//! `DAT_0063b0f0` remains empty and inert so its `atexit` destructor tears down cleanly.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

static OBJECT_LISTS: LazyLock<Mutex<BTreeMap<Vec<u8>, Vec<u32>>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn store() -> MutexGuard<'static, BTreeMap<Vec<u8>, Vec<u32>>> {
    OBJECT_LISTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Compatibility shim buffer returned by `ZTWorldMgr::getObjectListObjects` (`0x004a25b5`) for
/// any caller still reaching the vanilla `std::vector<u32>*` ABI (e.g. `.vanilla()` tests or an
/// unforeseen vanilla caller). The boxed 3-word header `{begin, end, cap_end}` has a stable
/// address; `data` is replaced on each call so the returned pointer stays valid until the next
/// `get_vanilla_vector_ptr` call.
struct VanillaVectorShim {
    header: Box<[u32; 3]>,
    data: Vec<u32>,
}

static SHIM_VECTOR: LazyLock<Mutex<VanillaVectorShim>> = LazyLock::new(|| {
    Mutex::new(VanillaVectorShim {
        header: Box::new([0u32; 3]),
        data: Vec::new(),
    })
});

/// Test-only switch routing all accessors to vanilla's `DAT_0063b0f0` RB-tree map so live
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

/// Runs `f` with the vanilla-memory backend (`DAT_0063b0f0`) active and restores the previous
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

/// Appends `value` to the named object list, creating the key if absent and preserving duplicates.
pub fn add(name: &[u8], value: u32) {
    if vanilla_backend() {
        return vanilla::add(name, value);
    }
    store().entry(name.to_vec()).or_default().push(value);
}

/// Removes the **first** occurrence of `target` from the named object list. If that empties the
/// list, erases the key from the map. Removing an absent key or absent value is a no-op.
pub fn remove(name: &[u8], target: u32) {
    if vanilla_backend() {
        return vanilla::remove(name, target);
    }
    let mut map = store();
    if let Some(list) = map.get_mut(name)
        && let Some(pos) = list.iter().position(|&v| v == target)
    {
        list.remove(pos);
        if list.is_empty() {
            map.remove(name);
        }
    }
}

/// Returns a cloned snapshot of the named object list, or `None` if no list with `name` exists.
///
/// The lock is released before returning so callers may invoke game detours freely.
pub fn get(name: &[u8]) -> Option<Vec<u32>> {
    if vanilla_backend() {
        return vanilla::get(name);
    }
    store().get(name).cloned()
}

/// Compatibility shim for `ZTWorldMgr::getObjectListObjects` (`0x004a25b5`): returns a pointer to
/// a vanilla-shaped `std::vector<u32>` (`{begin, end, cap_end}`) rebuilt from the store on each
/// call, or `0` if `name` is absent. Valid until the next call to `get_vanilla_vector_ptr`.
pub fn get_vanilla_vector_ptr(name: &[u8]) -> u32 {
    if vanilla_backend() {
        return vanilla::get_vector_ptr(name);
    }
    let Some(items) = store().get(name).cloned() else {
        return 0;
    };
    let mut shim = SHIM_VECTOR.lock().unwrap_or_else(PoisonError::into_inner);
    shim.data = items;
    if shim.data.is_empty() {
        shim.header[0] = 0;
        shim.header[1] = 0;
        shim.header[2] = 0;
    } else {
        let begin = shim.data.as_ptr() as u32;
        let end = begin.wrapping_add((shim.data.len() * 4) as u32);
        let cap_end = begin.wrapping_add((shim.data.capacity() * 4) as u32);
        shim.header[0] = begin;
        shim.header[1] = end;
        shim.header[2] = cap_end;
    }
    shim.header.as_ref() as *const [u32; 3] as u32
}

/// Returns a copy of the active backend's object lists map (`name -> entities` in insertion order).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
    if vanilla_backend() {
        return vanilla::snapshot();
    }
    store().clone()
}

/// Returns a copy of the Rust store's object lists map regardless of the active backend.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn rust_snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
    store().clone()
}

/// Replaces the Rust store's contents (test helper for restoring state after isolated mutations).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_rust_store(map: BTreeMap<Vec<u8>, Vec<u32>>) {
    *store() = map;
}

/// Empties the Rust store directly (used by live tests after reloading the zoo while the vanilla
/// backend was active, since removals during that reload went to vanilla's map).
#[cfg(any(test, feature = "reimplementation-tests"))]
pub(crate) fn clear_rust_store() {
    store().clear();
}

/// Inserts an explicit empty list for `name` in the Rust store (test helper for exercising the
/// "key present with empty vector" branch).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn set_rust_entry(name: &[u8], values: Vec<u32>) {
    store().insert(name.to_vec(), values);
}

/// Reads vanilla's raw `DAT_0063b0f0` RB-tree map directly regardless of active backend (used by
/// live tests to confirm vanilla's static stays empty/inert when the Rust store owns the data).
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn vanilla_map_snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
    vanilla::snapshot()
}

/// Empties and frees vanilla's raw `DAT_0063b0f0` RB-tree map directly so it stays inert after
/// tests that exercise the vanilla backend or `.vanilla()` methods.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn clear_vanilla_map() {
    vanilla::clear();
}

/// Replaces vanilla's raw `DAT_0063b0f0` RB-tree map with `map` (used by live tests when comparing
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
        poolalloc::DEALLOCATE as POOLALLOC_DEALLOCATE,
        standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    };

    use crate::util::{get_from_memory, save_to_memory};
    use crate::vanilla_rbtree;
    use crate::vanilla_string::{object_bytes, VanillaString};
    use crate::vanilla_vector;
    use crate::ztworld::mgr::statics::{static_addr, OBJECT_LISTS_MAP_RVA};

    const STRING_MAP_KEY_OFFSET: u32 = 0x10;
    const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;

    fn read_vec(vec_ptr: u32) -> Vec<u32> {
        if vec_ptr == 0 {
            return Vec::new();
        }
        let mut cur: u32 = get_from_memory(vec_ptr);
        let end: u32 = get_from_memory(vec_ptr + 4);
        let mut out = Vec::new();
        while cur != end {
            out.push(get_from_memory::<u32>(cur));
            cur = cur.wrapping_add(4);
        }
        out
    }

    fn free_vec(vec_ptr: u32) {
        if vec_ptr == 0 {
            return;
        }
        let start: u32 = get_from_memory(vec_ptr);
        let cap_end: u32 = get_from_memory(vec_ptr + 8);
        if start != 0 {
            let cap_bytes = ((cap_end.wrapping_sub(start)) >> 2) << 2;
            unsafe { POOLALLOC_DEALLOCATE.original()(start as *const u32, cap_bytes) };
        }
        unsafe { OPERATOR_DELETE.original()(vec_ptr) };
    }

    pub(super) fn add(name: &[u8], value: u32) {
        let map_addr = static_addr(OBJECT_LISTS_MAP_RVA);
        let (node, inserted) =
            vanilla_rbtree::rb_string_map_find_or_insert(map_addr, name, &|b| VanillaString::from_bytes(b).release());
        if inserted {
            let vec_ptr = unsafe { OPERATOR_NEW.original()(0xc) } as u32;
            if vec_ptr != 0 {
                save_to_memory(vec_ptr, 0u32);
                save_to_memory(vec_ptr + 4, 0u32);
                save_to_memory(vec_ptr + 8, 0u32);
            }
            save_to_memory(node + STRING_MAP_VALUE_OFFSET, vec_ptr);
        }

        let vec_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        if vec_ptr != 0 {
            vanilla_vector::push_word(vec_ptr, value, |old_buf, byte_cap| unsafe {
                if old_buf != 0 {
                    POOLALLOC_DEALLOCATE.original()(old_buf as *const u32, byte_cap);
                }
            });
        }
    }

    pub(super) fn remove(name: &[u8], target: u32) {
        let map_addr = static_addr(OBJECT_LISTS_MAP_RVA);
        let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, name) else {
            return;
        };

        let vec_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        if vec_ptr == 0 {
            return;
        }

        let start: u32 = get_from_memory(vec_ptr);
        let end: u32 = get_from_memory(vec_ptr + 4);
        if start == end {
            return;
        }

        let mut cur = start;
        while cur != end && get_from_memory::<u32>(cur) != target {
            cur = cur.wrapping_add(4);
        }
        if cur == end {
            return;
        }

        let mut shift = cur;
        while shift.wrapping_add(4) != end {
            let next_val: u32 = get_from_memory(shift.wrapping_add(4));
            save_to_memory(shift, next_val);
            shift = shift.wrapping_add(4);
        }

        let new_end = end.wrapping_sub(4);
        save_to_memory(vec_ptr + 4, new_end);

        if new_end == start {
            free_vec(vec_ptr);
            vanilla_rbtree::rb_string_map_erase_node(map_addr, node, &|key_str_addr| unsafe {
                BASIC_STRING_0.original()(key_str_addr as *const c_void);
            });
        }
    }

    pub(super) fn get_vector_ptr(name: &[u8]) -> u32 {
        let map_addr = static_addr(OBJECT_LISTS_MAP_RVA);
        let Some(node) = vanilla_rbtree::rb_string_map_find(map_addr, name) else {
            return 0;
        };
        get_from_memory(node + STRING_MAP_VALUE_OFFSET)
    }

    pub(super) fn get(name: &[u8]) -> Option<Vec<u32>> {
        let map_addr = static_addr(OBJECT_LISTS_MAP_RVA);
        let node = vanilla_rbtree::rb_string_map_find(map_addr, name)?;
        let vec_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        Some(read_vec(vec_ptr))
    }

    pub(super) fn snapshot() -> BTreeMap<Vec<u8>, Vec<u32>> {
        let mut out = BTreeMap::new();
        let head: u32 = get_from_memory(static_addr(OBJECT_LISTS_MAP_RVA));
        if head != 0 {
            for node in vanilla_rbtree::walk_nodes(head) {
                let key = object_bytes(node + STRING_MAP_KEY_OFFSET);
                let vec_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
                out.insert(key, read_vec(vec_ptr));
            }
        }
        out
    }

    pub(super) fn clear() {
        let map_addr = static_addr(OBJECT_LISTS_MAP_RVA);
        let map_size: u32 = get_from_memory(map_addr + 4);
        if map_size != 0 {
            vanilla_rbtree::rb_string_map_clear(map_addr, &|node| {
                let vec_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
                free_vec(vec_ptr);
                unsafe { BASIC_STRING_0.original()((node + STRING_MAP_KEY_OFFSET) as *const c_void) };
            });
        }
    }

    pub(super) fn replace(map: &BTreeMap<Vec<u8>, Vec<u32>>) {
        clear();
        for (key, values) in map {
            for &v in values {
                add(key, v);
            }
        }
    }
}

#[cfg(not(feature = "reimplementation-tests"))]
mod vanilla {
    pub(super) fn add(_name: &[u8], _value: u32) {
        unreachable!("the vanilla object_lists backend is test-only")
    }
    pub(super) fn remove(_name: &[u8], _target: u32) {
        unreachable!("the vanilla object_lists backend is test-only")
    }
    pub(super) fn get(_name: &[u8]) -> Option<Vec<u32>> {
        unreachable!("the vanilla object_lists backend is test-only")
    }
    pub(super) fn get_vector_ptr(_name: &[u8]) -> u32 {
        unreachable!("the vanilla object_lists backend is test-only")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::get_from_memory;

    #[test]
    fn object_lists_store_add_duplicate_remove_first_erase_and_shim() {
        clear_rust_store();
        assert_eq!(get(b"poo"), None);
        assert_eq!(get_vanilla_vector_ptr(b"poo"), 0);

        add(b"poo", 0x1000);
        add(b"poo", 0x2000);
        add(b"poo", 0x1000);
        add(b"poo", 0x3000);
        assert_eq!(get(b"poo"), Some(vec![0x1000, 0x2000, 0x1000, 0x3000]));

        // Compatibility shim exposes a valid vanilla std::vector<u32> header.
        let vec_ptr = get_vanilla_vector_ptr(b"poo");
        assert_ne!(vec_ptr, 0);
        let begin: u32 = get_from_memory(vec_ptr);
        let end: u32 = get_from_memory(vec_ptr + 4);
        let cap_end: u32 = get_from_memory(vec_ptr + 8);
        assert_eq!((end - begin) / 4, 4);
        assert!(cap_end >= end);
        let shim_vals: Vec<u32> = (0..4).map(|i| get_from_memory::<u32>(begin + i * 4)).collect();
        assert_eq!(shim_vals, vec![0x1000, 0x2000, 0x1000, 0x3000]);

        // Removing deletes only the FIRST matching value (keeps the duplicate).
        remove(b"poo", 0x1000);
        assert_eq!(get(b"poo"), Some(vec![0x2000, 0x1000, 0x3000]));

        // Removing an absent value or absent key is a no-op.
        remove(b"poo", 0x9999);
        remove(b"absent", 0x1000);
        assert_eq!(get(b"poo"), Some(vec![0x2000, 0x1000, 0x3000]));

        // Removing the remaining items erases the key once empty.
        remove(b"poo", 0x2000);
        remove(b"poo", 0x1000);
        assert_eq!(get(b"poo"), Some(vec![0x3000]));
        remove(b"poo", 0x3000);
        assert_eq!(get(b"poo"), None);
        assert_eq!(get_vanilla_vector_ptr(b"poo"), 0);

        clear_rust_store();
    }
}
