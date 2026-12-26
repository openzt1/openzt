//! Redirects `sGetKey` and `sSetKey` (the scenario progress keys `BFScenarioMgr::endScenario` and `unlockAllScenarios` read and
//! write in the player's settings) into an in-memory record while a capture window is open, so a live test can end scenarios
//! without touching the player's progress. While capturing, `sGetKey` answers the configured value.

use std::cell::{Cell, RefCell};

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

/// Returns `true` while a capture window is open (`ztscenario::keys` must stay enabled so vanilla calls cannot write
/// the real `zoo.ini`).
pub(crate) fn is_capturing() -> bool {
    ACTIVE.with(|a| a.get())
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

/// Called by [`crate::ztscenario::keys::s_set_key`]: when a capture window is open, records the write instead of
/// touching `zoo.ini`.
pub(crate) fn intercept_set_key(key: u32, value: i32) -> bool {
    if ACTIVE.with(|a| a.get()) {
        RECORDED.with(|r| r.borrow_mut().push(format!("set {} {value}", String::from_utf8_lossy(&object_bytes(key)))));
        return true;
    }
    false
}
