//! Redirects `BFWorldMgr::unlockEntity` (which writes the player's ini file) into an in-memory record while a capture
//! window is open, so live tests for `ZTScenarioMgr::endScenario`'s `[completion] unlock` loop and `trigger04` kind 10
//! can run with real entity ids without modifying the player's settings.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::bfworldmgr::UNLOCK_ENTITY;
use openzt_detour_macro::detour_mod;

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

#[detour_mod]
mod detours {
    use super::*;

    #[detour(UNLOCK_ENTITY)]
    unsafe extern "thiscall" fn unlock_entity(this: *const u32, id: i32) {
        if ACTIVE.with(|a| a.get()) {
            RECORDED.with(|r| r.borrow_mut().push((this as u32, id)));
            return;
        }
        unsafe { UNLOCK_ENTITY_DETOUR.call(this, id) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise unlock_entity_recorder detours: {e:?}");
    }
}
