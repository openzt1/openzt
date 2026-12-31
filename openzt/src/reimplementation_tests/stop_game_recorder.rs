//! Redirects `gameopts::stopGame` (which ends the active game) into an in-memory call counter while a capture window is
//! open, so live tests for `ZTScenarioMgr::endScenario`'s "yes" confirmation branch can run without ending the test zoo.

use std::cell::Cell;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
}

/// Starts recording `gameopts::stopGame()` calls.
pub fn begin_capture() {
    COUNT.with(|c| c.set(0));
    ACTIVE.with(|a| a.set(true));
}

/// Stops recording and returns how many times `gameopts::stopGame()` was called since `begin_capture`.
pub fn end_capture() -> u32 {
    ACTIVE.with(|a| a.set(false));
    COUNT.with(|c| c.replace(0))
}

fn intercept_stop_game() -> bool {
    if ACTIVE.with(|a| a.get()) {
        COUNT.with(|c| c.set(c.get() + 1));
        return true;
    }
    false
}

pub fn init() {
    *crate::ztui_panels::live_support::STOP_GAME.lock().unwrap() = Some(intercept_stop_game);
}
