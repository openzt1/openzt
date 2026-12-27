//! While poisoning is on, every `operator_new` result is filled with `0xA5` before it is returned, so bytes a constructor
//! or `load` never writes read the same in every run. Without it, stale bytes from whatever occupied the freed block
//! before show up as differences between two otherwise identical loads.
//!
//! The hook is a plain `GenericDetour`, outside the hook registry, so that `OPERATOR_NEW.original()` in a port runs it
//! too: vanilla and port allocations read the same.

use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        OnceLock,
    },
};

use openzt_detour::generated::standalone::OPERATOR_NEW;
use retour::GenericDetour;

const POISON_BYTE: u8 = 0xa5;

static POISON: AtomicBool = AtomicBool::new(false);
static HOOK: OnceLock<Option<GenericDetour<OperatorNew>>> = OnceLock::new();
/// The size of the first `operator_new` call since [`take_first_size`], `0` for none.
static FIRST_SIZE: AtomicU32 = AtomicU32::new(0);

type OperatorNew = unsafe extern "cdecl" fn(u32) -> *const c_void;

unsafe extern "cdecl" fn operator_new(size: u32) -> *const c_void {
    let _ = FIRST_SIZE.compare_exchange(0, size, Ordering::SeqCst, Ordering::SeqCst);
    let hook = HOOK.get().and_then(Option::as_ref).expect("set before it is enabled");
    let memory = unsafe { hook.call(size) };
    if POISON.load(Ordering::Relaxed) && !memory.is_null() {
        unsafe { std::ptr::write_bytes(memory as *mut u8, POISON_BYTE, size as usize) };
    }
    memory
}

fn install() -> Option<GenericDetour<OperatorNew>> {
    let target: OperatorNew = unsafe { std::mem::transmute(OPERATOR_NEW.address as usize) };
    unsafe { GenericDetour::new(target, operator_new) }.map_err(|e| tracing::error!("Failed to create the operator_new poison detour: {e:?}")).ok()
}

/// Turns poisoning on or off, installing the detour on first use.
pub(crate) fn set_poison(on: bool) {
    if on {
        let mut created = false;
        let hook = HOOK.get_or_init(|| {
            created = true;
            install()
        });
        if let (true, Some(hook)) = (created, hook) {
            if let Err(e) = unsafe { hook.enable() } {
                tracing::error!("Failed to enable the operator_new poison detour: {e:?}");
            }
        }
    }
    POISON.store(on, Ordering::SeqCst);
}

/// The size of the first `operator_new` call since the last call here (the detour must be installed by [`set_poison`]), and
/// clears it. A test calls this once before the code under test to drop earlier allocations.
pub(crate) fn take_first_size() -> u32 {
    FIRST_SIZE.swap(0, Ordering::SeqCst)
}

const SIZE_PROBE_ATTEMPTS: u32 = 3;

/// Runs `make` and answers its object with the size of the first allocation it made, which the caller compares against
/// `size`. Another thread allocating in the same window can take the size slot, so a mismatch is destroyed and retried.
pub(crate) fn make_with_first_size(size: u32, make: impl Fn() -> u32, destroy: impl Fn(u32)) -> (u32, u32) {
    let mut result = (0, 0);
    for attempt in 1..=SIZE_PROBE_ATTEMPTS {
        take_first_size();
        let object = make();
        result = (object, take_first_size());
        if object == 0 || result.1 == size || attempt == SIZE_PROBE_ATTEMPTS {
            break;
        }
        destroy(object);
    }
    result
}
