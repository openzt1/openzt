//! Redirects `sGetKey` and `sSetKey` (the scenario progress keys `BFScenarioMgr::endScenario` and `unlockAllScenarios` read and
//! write in the player's settings) into an in-memory record while a capture window is open, so a live test can end scenarios
//! without touching the player's progress. While capturing, `sGetKey` answers the configured value.

use std::cell::{Cell, RefCell};

use std::ffi::c_void;

use openzt_detour::generated::standalone::S_SET_KEY;
use openzt_detour_macro::detour_mod;

use crate::vanilla_string::object_bytes;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static GET_RESULT: Cell<i32> = const { Cell::new(3) };
    static RECORDED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Starts recording; every `sGetKey` answers `get_result`.
pub fn begin_capture(get_result: i32) {
    RECORDED.with(|r| r.borrow_mut().clear());
    GET_RESULT.with(|g| g.set(get_result));
    ACTIVE.with(|a| a.set(true));
}

/// Stops recording and returns `get <key>` and `set <key> <value>` for every call since `begin_capture`, in order.
pub fn end_capture() -> Vec<String> {
    ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Called by [`crate::ztscenario::keys::s_get_key`]: when a capture window is open, records the read and returns the
/// configured value instead of touching `zoo.ini`.
pub(crate) fn intercept_get_key(key: u32) -> Option<i32> {
    if ACTIVE.with(|a| a.get()) {
        RECORDED.with(|r| r.borrow_mut().push(format!("get {}", String::from_utf8_lossy(&object_bytes(key)))));
        return Some(GET_RESULT.with(|g| g.get()));
    }
    None
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(S_SET_KEY)]
    unsafe extern "cdecl" fn s_set_key(key: *const c_void, value: i32) {
        if ACTIVE.with(|a| a.get()) {
            RECORDED.with(|r| r.borrow_mut().push(format!("set {} {value}", String::from_utf8_lossy(&object_bytes(key as u32)))));
            return;
        }
        unsafe { S_SET_KEY_DETOUR.call(key, value) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise scenario_key_recorder detours: {e:?}");
    }
}
