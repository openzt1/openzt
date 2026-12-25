//! Redirects two calls into in-memory records while a capture window is open:
//!
//! - `BF3DSorter::setMap` (`0x0044afe0`), as `(sorter, map)`. The sorter is a global that keeps the map it is given, so
//!   a stand-in map must never reach it.
//! - `BFMap::drawSorterEntity` (`0x004a7272`), as the entity handed to it, which it would draw through the live sorter.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::{bfmap::DRAW_SORTER_ENTITY, sorter::SET_MAP};
use openzt_detour_macro::detour_mod;

thread_local! {
    static REDIRECT_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
    static ENTITIES_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static ENTITIES: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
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

    #[detour(DRAW_SORTER_ENTITY)]
    unsafe extern "stdcall" fn draw_sorter_entity(entity: *const i32) {
        if ENTITIES_ACTIVE.with(Cell::get) {
            ENTITIES.with(|r| r.borrow_mut().push(entity as u32));
            return;
        }
        unsafe { DRAW_SORTER_ENTITY_DETOUR.call(entity) }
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

pub fn begin_entity_capture() {
    ENTITIES.with(|r| r.borrow_mut().clear());
    ENTITIES_ACTIVE.with(|a| a.set(true));
}

pub fn end_entity_capture() -> Vec<u32> {
    ENTITIES_ACTIVE.with(|a| a.set(false));
    ENTITIES.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to install the sorter recorder detours: {e:?}");
    }
}
