//! Redirects the map view calls a self-removing `ZTTankFilter` makes (`general::getMapview`, `prepareToDeleteEntity` and
//! `addUndoAction`) into an in-memory record while a capture window is open. The real undo buffer keeps the removed
//! entity and deletes it when the buffer is cleared, which a standalone test entity must never reach. While capturing,
//! `getMapview` answers a fake map view. Same thread-local capture-window shape as `alert_recorder.rs`.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::{
    ztmapview::{ADD_UNDO_ACTION, PREPARE_TO_DELETE_ENTITY},
    ztui_general::GET_MAPVIEW,
};
use openzt_detour_macro::detour_mod;

use crate::util::get_from_memory;

/// One recorded call.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MapViewCall {
    GetMapView,
    PrepareToDelete { entity: u32 },
    /// The arguments, the label's bytes, and its capacity less its length.
    Undo { args: Vec<u32>, label: Vec<u8>, spare: u32 },
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<MapViewCall>> = const { RefCell::new(Vec::new()) };
}

static mut FAKE_MAP_VIEW: [u32; 4] = [0; 4];

fn record(call: MapViewCall) {
    RECORDED.with(|r| r.borrow_mut().push(call));
}

pub fn begin_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    ACTIVE.with(|a| a.set(true));
}

pub fn end_capture() -> Vec<MapViewCall> {
    ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn capturing() -> bool {
    ACTIVE.with(|a| a.get())
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_MAPVIEW)]
    unsafe extern "stdcall" fn get_mapview() -> *const u32 {
        if capturing() {
            record(MapViewCall::GetMapView);
            return (&raw const FAKE_MAP_VIEW) as *const u32;
        }
        unsafe { GET_MAPVIEW_DETOUR.call() }
    }

    #[detour(PREPARE_TO_DELETE_ENTITY)]
    unsafe extern "thiscall" fn prepare_to_delete_entity(this: *const u32, entity: *const u32) {
        if capturing() {
            record(MapViewCall::PrepareToDelete { entity: entity as u32 });
            return;
        }
        unsafe { PREPARE_TO_DELETE_ENTITY_DETOUR.call(this, entity) }
    }

    #[detour(ADD_UNDO_ACTION)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "thiscall" fn add_undo_action(
        this: *const u32,
        action: i32,
        entity: i32,
        a: u32,
        b: *const u32,
        c: u32,
        d: u32,
        e: u32,
        f: u32,
        g: u32,
        h: *const i32,
        begin: *const u32,
        end: i32,
        capacity: i32,
    ) {
        if capturing() {
            let label = (begin as u32..end as u32).map(get_from_memory::<u8>).collect();
            record(MapViewCall::Undo {
                args: vec![action as u32, entity as u32, a, b as u32, c, d, e, f, g, h as u32],
                label,
                spare: (capacity as u32).wrapping_sub(end as u32),
            });
            return;
        }
        unsafe { ADD_UNDO_ACTION_DETOUR.call(this, action, entity, a, b, c, d, e, f, g, h, begin, end, capacity) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise map_view_recorder detours: {e:?}");
    }
}
