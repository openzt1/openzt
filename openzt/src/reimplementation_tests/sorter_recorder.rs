//! Redirects `BF3DSorter::setMap` (`0x0044afe0`) into an in-memory record of `(sorter, map)` while a capture window is
//! open. The sorter is a global that keeps the map it is given, so a stand-in map must never reach it.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::sorter::SET_MAP;
use openzt_detour_macro::detour_mod;

thread_local! {
    static REDIRECT_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_MAP)]
    unsafe extern "thiscall" fn set_map(this: *const u32, map: *const i32) {
        if REDIRECT_ACTIVE.with(Cell::get) {
            RECORDED.with(|r| r.borrow_mut().push((this as u32, map as u32)));
            return;
        }
        unsafe { SET_MAP_DETOUR.call(this, map) }
    }
}

pub fn begin_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    REDIRECT_ACTIVE.with(|a| a.set(true));
}

pub fn end_capture() -> Vec<(u32, u32)> {
    REDIRECT_ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to install the sorter recorder detour: {e:?}");
    }
}
