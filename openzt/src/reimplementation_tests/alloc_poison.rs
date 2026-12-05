//! While poisoning is on, every `operator_new` result is filled with `0xA5` before it is returned, so bytes a constructor
//! or `load` never writes read the same in every run. Without it, stale bytes from whatever occupied the freed block
//! before show up as differences between two otherwise identical loads.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};

use openzt_detour::generated::standalone::OPERATOR_NEW;
use openzt_detour_macro::detour_mod;

const POISON_BYTE: u8 = 0xa5;

static POISON: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);

#[detour_mod]
mod detours {
    use super::*;

    #[detour(OPERATOR_NEW)]
    unsafe extern "cdecl" fn operator_new(size: u32) -> *const c_void {
        let memory = unsafe { OPERATOR_NEW_DETOUR.call(size) };
        if POISON.load(Ordering::Relaxed) && !memory.is_null() {
            unsafe { std::ptr::write_bytes(memory as *mut u8, POISON_BYTE, size as usize) };
        }
        memory
    }
}

/// Turns poisoning on or off, installing the detour on first use.
pub(crate) fn set_poison(on: bool) {
    if on && !INSTALLED.swap(true, Ordering::SeqCst) {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to install the operator_new poison detour: {e:?}");
        }
    }
    POISON.store(on, Ordering::SeqCst);
}
