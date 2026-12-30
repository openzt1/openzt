//! Redirects the map view calls a self-removing `ZTTankFilter` makes (`general::getMapview`, `prepareToDeleteEntity` and
//! `addUndoAction`) into an in-memory record while a capture window is open. The real undo buffer keeps the removed
//! entity and deletes it when the buffer is cleared, which a standalone test entity must never reach. While capturing,
//! `getMapview` answers a fake map view. Same thread-local capture-window shape as `alert_recorder.rs`.

use std::cell::{Cell, RefCell};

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

/// The fake map view `getMapview` answers while capturing.
pub fn map_view_override() -> Option<u32> {
    capturing().then(|| {
        record(MapViewCall::GetMapView);
        (&raw const FAKE_MAP_VIEW) as u32
    })
}

/// Intercepts `ZTMapView::prepareToDeleteEntity` while capturing.
pub fn intercept_prepare_to_delete(entity: u32) -> bool {
    if !capturing() {
        return false;
    }
    record(MapViewCall::PrepareToDelete { entity });
    true
}

/// Intercepts `ZTMapView::addUndoAction` while capturing.
#[allow(clippy::too_many_arguments)]
pub fn intercept_add_undo_action(
    action: i32,
    entity: i32,
    a: u32,
    b: u32,
    c: u32,
    d: u32,
    e: u32,
    f: u32,
    g: u32,
    h: u32,
    begin: u32,
    end: u32,
    capacity: u32,
) -> bool {
    if !capturing() {
        return false;
    }
    let label = (begin..end).map(get_from_memory::<u8>).collect();
    record(MapViewCall::Undo {
        args: vec![action as u32, entity as u32, a, b, c, d, e, f, g, h],
        label,
        spare: capacity.wrapping_sub(end),
    });
    true
}

pub fn init() {}
