//! Ownership registry for a class whose allocator has moved from vanilla `operator_new`/`operator_delete` to
//! Rust's global allocator.
//!
//! A flipped class's `create` detour registers every pointer it allocates through `Box`. Its destructor detours
//! free through `Box` only a pointer the registry owns; any other pointer (an object vanilla built before the
//! detour was installed, a fixture built through `.vanilla()`) is handed to the vanilla body instead. Without
//! the registry a pointer from the wrong allocator would be freed silently into the wrong heap.
//!
//! The registry also counts constructions and destructions so a play session can show that a class is built
//! and torn down as often as expected without putting a breakpoint on a detoured address.

use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
};

use tracing::info;

pub(crate) struct AllocRegistry {
    class_name: &'static str,
    owned: Mutex<BTreeSet<usize>>,
    constructed: AtomicU32,
    destroyed: AtomicU32,
}

impl AllocRegistry {
    pub(crate) const fn new(class_name: &'static str) -> Self {
        Self { class_name, owned: Mutex::new(BTreeSet::new()), constructed: AtomicU32::new(0), destroyed: AtomicU32::new(0) }
    }

    /// Records `ptr` as allocated by this class's Rust `create` detour.
    pub(crate) fn register(&self, ptr: *const u32) {
        self.owned.lock().unwrap().insert(ptr as usize);
        let n = self.constructed.fetch_add(1, Ordering::Relaxed) + 1;
        info!("{}: constructed {:p} (construct #{n})", self.class_name, ptr);
    }

    /// Whether `ptr` came from this class's Rust `create` detour and has not been released.
    pub(crate) fn owns(&self, ptr: *const u32) -> bool {
        self.owned.lock().unwrap().contains(&(ptr as usize))
    }

    /// Removes `ptr` from the registry; true if it was registered. Call immediately before freeing it through `Box`.
    pub(crate) fn release(&self, ptr: *const u32) -> bool {
        let was_owned = self.owned.lock().unwrap().remove(&(ptr as usize));
        if was_owned {
            let n = self.destroyed.fetch_add(1, Ordering::Relaxed) + 1;
            info!("{}: released {:p} (destroy #{n})", self.class_name, ptr);
        }
        was_owned
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn owned_count(&self) -> usize {
        self.owned.lock().unwrap().len()
    }
}
