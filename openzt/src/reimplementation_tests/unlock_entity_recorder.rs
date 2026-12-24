//! Redirects `BFWorldMgr::unlockEntity` (which writes the player's ini file) into an in-memory record while a capture
//! window is open, so live tests for `ZTScenarioMgr::endScenario`'s `[completion] unlock` loop and `trigger04` kind 10
//! can run with real entity ids without modifying the player's settings.
//!
//! Intercepted from `openzt/src/ztworld/mgr/membership_and_lifecycle.rs`'s `UNLOCK_ENTITY` detour via [`try_record`],
//! avoiding a duplicate detour on `0x00598cdc`.

use std::cell::{Cell, RefCell};

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<(u32, i32)>> = const { RefCell::new(Vec::new()) };
}

/// Starts recording `BFWorldMgr::unlockEntity(this, id)` calls.
pub fn begin_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    ACTIVE.with(|a| a.set(true));
}

/// Stops recording and returns `(world_ptr, id)` for every call since `begin_capture`, in order.
pub fn end_capture() -> Vec<(u32, i32)> {
    ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Called from `BFWorldMgr::unlockEntity`'s detour. If a capture window is open, records `(world, id)` and returns
/// `true` so the caller skips touching the player's ini file.
pub(crate) fn try_record(world: u32, id: i32) -> bool {
    if ACTIVE.with(|a| a.get()) {
        RECORDED.with(|r| r.borrow_mut().push((world, id)));
        true
    } else {
        false
    }
}

pub fn init() {}
