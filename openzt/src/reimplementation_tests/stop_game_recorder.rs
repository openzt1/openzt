//! Redirects `gameopts::stopGame` (which ends the active game) into an in-memory call counter while a capture window is
//! open, so live tests for `ZTScenarioMgr::endScenario`'s "yes" confirmation branch can run without ending the test zoo.

use std::cell::Cell;

use openzt_detour::generated::ztui_gameopts::STOP_GAME;
use openzt_detour_macro::detour_mod;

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

#[detour_mod]
mod detours {
    use super::*;

    #[detour(STOP_GAME)]
    unsafe extern "stdcall" fn stop_game() {
        if ACTIVE.with(|a| a.get()) {
            COUNT.with(|c| c.set(c.get() + 1));
            return;
        }
        unsafe { STOP_GAME_DETOUR.call() }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise stop_game_recorder detours: {e:?}");
    }
}
