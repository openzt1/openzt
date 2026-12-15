//! Redirects `UIListBox::addString` (`uilistbox::ADD_STRING_2`, the overload the scenario objectives panel adds its rows with)
//! into an in-memory record while a capture window is open, so the live scenario display comparison can tell what rows real
//! vanilla and the port would add without a real listbox. The call answers null (no list item). Same thread-local
//! capture-window shape as `scenario_dialog_recorder.rs`.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::uilistbox::ADD_STRING_2;
use openzt_detour_macro::detour_mod;

use crate::util::get_from_memory;

/// Up to `limit` bytes of the string at `address`, stopping at a NUL: a goal's text is a `{begin, end, cap}` string that need not
/// be terminated, so the read must not run on until it finds a zero.
fn bounded_c_string(address: u32, limit: u32) -> Vec<u8> {
    (address..address + limit).map(get_from_memory::<u8>).take_while(|&byte| byte != 0).collect()
}

/// One `addString` call: the listbox, the text, the icon name (as a pointer and, when set, its text), the other arguments
/// as pushed, and the three colour bytes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AddedRow {
    pub list: u32,
    pub text: Vec<u8>,
    pub icon: u32,
    pub icon_text: Option<Vec<u8>>,
    pub others: [u32; 5],
    pub color: [u8; 3],
    pub last: u32,
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RECORDED: RefCell<Vec<AddedRow>> = const { RefCell::new(Vec::new()) };
}

pub fn begin_capture() {
    RECORDED.with(|r| r.borrow_mut().clear());
    ACTIVE.with(|a| a.set(true));
}

pub fn end_capture() -> Vec<AddedRow> {
    ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ADD_STRING_2)]
    unsafe extern "thiscall" fn add_string(
        this: *const u32,
        text: *const u32,
        icon: *const i32,
        p3: *const i32,
        p4: *const i32,
        p5: *const i32,
        p6: u8,
        p7: *const i32,
        color: u32,
        p9: *const i32,
    ) -> u32 {
        if ACTIVE.with(|a| a.get()) {
            let icon_text = (!icon.is_null()).then(|| bounded_c_string(icon as u32, 160));
            RECORDED.with(|r| {
                r.borrow_mut().push(AddedRow {
                    list: this as u32,
                    text: bounded_c_string(text as u32, 240),
                    icon: icon as u32,
                    icon_text,
                    others: [p3 as u32, p4 as u32, p5 as u32, p6 as u32, p7 as u32],
                    color: [color as u8, (color >> 8) as u8, (color >> 16) as u8],
                    last: p9 as u32,
                })
            });
            return 0;
        }
        unsafe { ADD_STRING_2_DETOUR.call(this, text, icon, p3, p4, p5, p6, p7, color, p9) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise listbox_recorder detours: {e:?}");
    }
}
