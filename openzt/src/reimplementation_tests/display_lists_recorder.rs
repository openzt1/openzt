//! Redirects `ZTUI::general::updateDisplayLists` (`0x0040d37f`) into an in-memory record of the type it was given while a
//! capture window is open, so live tests of `setAvailable` see the call without rebuilding the game's object lists.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::ztui_general::UPDATE_DISPLAY_LISTS;
use openzt_detour_macro::detour_mod;

thread_local! {
    static REDIRECT_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(UPDATE_DISPLAY_LISTS)]
    unsafe extern "cdecl" fn update_display_lists(entity_type: *const u32) {
        if REDIRECT_ACTIVE.with(Cell::get) {
            RECORDED.with(|r| r.borrow_mut().push(entity_type as u32));
            return;
        }
        unsafe { UPDATE_DISPLAY_LISTS_DETOUR.call(entity_type) }
    }
}

pub fn begin_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    REDIRECT_ACTIVE.with(|a| a.set(true));
}

pub fn end_capture() -> Vec<u32> {
    REDIRECT_ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to install the display lists recorder detour: {e:?}");
    }
}
