//! Records the pointers this thread hands to vanilla's `operator_delete` while a capture runs. The small-block freelists
//! show what a destructor returns to the pool, but not what it gives back to the CRT heap.

use std::{cell::RefCell, sync::OnceLock};

use openzt_detour::generated::standalone::OPERATOR_DELETE;
use retour::GenericDetour;

type Delete = unsafe extern "cdecl" fn(u32);

static DETOUR: OnceLock<Option<GenericDetour<Delete>>> = OnceLock::new();

thread_local! {
    static RECORDED: RefCell<Option<Vec<u32>>> = const { RefCell::new(None) };
}

unsafe extern "cdecl" fn record(pointer: u32) {
    RECORDED.with(|recorded| {
        if let Some(pointers) = recorded.borrow_mut().as_mut() {
            pointers.push(pointer);
        }
    });
    if let Some(Some(detour)) = DETOUR.get() {
        unsafe { detour.call(pointer) };
    }
}

fn installed() -> bool {
    DETOUR
        .get_or_init(|| {
            let detour = unsafe { GenericDetour::new(OPERATOR_DELETE.hooked(), record as Delete) }
                .and_then(|detour| unsafe { detour.enable() }.map(|()| detour));
            detour.inspect_err(|e| tracing::error!("Failed to install the operator_delete recorder: {e}")).ok()
        })
        .is_some()
}

/// Runs `body` and answers what it returned with the pointers it deleted, in order. `None` when the recorder could not be
/// installed.
pub(crate) fn capture<R>(body: impl FnOnce() -> R) -> Option<(R, Vec<u32>)> {
    if !installed() {
        return None;
    }
    RECORDED.with(|recorded| *recorded.borrow_mut() = Some(Vec::new()));
    let result = body();
    let pointers = RECORDED.with(|recorded| recorded.borrow_mut().take()).unwrap_or_default();
    Some((result, pointers))
}
