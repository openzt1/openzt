//! Redirects `UIElement::click` (a real UI button press) into an in-memory record while a capture window is open, so live
//! tests for `ZTScenarioSimpleGoal::trigger02` kinds 1 and 2 can target real UI elements without triggering live button
//! handlers.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::uielement::CLICK;
use openzt_detour_macro::detour_mod;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<(u32, i32)>> = const { RefCell::new(Vec::new()) };
}

/// Starts recording `UIElement::click(this, duration)` calls.
pub fn begin_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    ACTIVE.with(|a| a.set(true));
}

/// Stops recording and returns `(element_ptr, duration)` for every call since `begin_capture`, in order.
pub fn end_capture() -> Vec<(u32, i32)> {
    ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CLICK)]
    unsafe extern "thiscall" fn click(this: *const u32, duration: i32) {
        if ACTIVE.with(|a| a.get()) {
            RECORDED.with(|r| r.borrow_mut().push((this as u32, duration)));
            return;
        }
        unsafe { CLICK_DETOUR.call(this, duration) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise ui_click_recorder detours: {e:?}");
    }
}
