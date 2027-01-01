//! Redirects `BFUIMgr::configureAndShowDialog` (what `ZTScenarioSimpleGoal::doDialog` calls) into an in-memory
//! record of the dialog text (and `confirmDialog` prompts) while a capture window is open, so a live scenario run can tick goals whose triggers
//! open a popup without the battery stopping on it. Same thread-local capture-window shape as
//! `display_message_recorder.rs`.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;

use openzt_detour::generated::bfuimgr::{CONFIGURE_AND_SHOW_DIALOG, CONFIRM_DIALOG_1};
use openzt_detour_macro::detour_mod;

use crate::vanilla_string::c_string_bytes;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static CONFIRM_ANSWER: Cell<u32> = const { Cell::new(0) };
}

pub fn begin_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    CONFIRM_ANSWER.with(|a| a.set(0));
    ACTIVE.with(|a| a.set(true));
}

/// Sets the return value `BFUIMgr::confirmDialog` returns while capturing (e.g. `6` for yes, `7` for no).
pub fn set_confirm_answer(answer: u32) {
    CONFIRM_ANSWER.with(|a| a.set(answer));
}

/// Stops capturing and returns the text of every dialog requested since `begin_capture`.
pub fn end_capture() -> Vec<String> {
    ACTIVE.with(|a| a.set(false));
    CONFIRM_ANSWER.with(|a| a.set(0));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Returns what has been recorded so far and keeps capturing.
pub fn take_recorded() -> Vec<String> {
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONFIGURE_AND_SHOW_DIALOG)]
    unsafe extern "thiscall" fn configure_and_show_dialog(this: *const u32, config: *const c_void, text: *const i8, flag: bool) -> *const i16 {
        if ACTIVE.with(|a| a.get()) {
            let bytes: Vec<u8> = c_string_bytes(text as u32).into_iter().take(160).collect();
            RECORDED.with(|r| r.borrow_mut().push(String::from_utf8_lossy(&bytes).into_owned()));
            return std::ptr::null();
        }
        unsafe { CONFIGURE_AND_SHOW_DIALOG_DETOUR.call(this, config, text, flag) }
    }

    /// A confirmation prompt (`ZTScenarioSimpleGoal::trigger02` kind 11) is recorded as `confirm <string id> <flag>`.
    #[detour(CONFIRM_DIALOG_1)]
    unsafe extern "thiscall" fn confirm_dialog(this: *const u32, string_id: i32, a: *const u32, b: u32, c: *const i8, flag: i8, d: i8, e: i32, f: i32) -> u32 {
        if ACTIVE.with(|active| active.get()) {
            RECORDED.with(|r| r.borrow_mut().push(format!("confirm {string_id} {flag}")));
            return CONFIRM_ANSWER.with(|a| a.get());
        }
        unsafe { CONFIRM_DIALOG_1_DETOUR.call(this, string_id, a, b, c, flag, d, e, f) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise scenario_dialog_recorder detours: {e:?}");
    }
}
