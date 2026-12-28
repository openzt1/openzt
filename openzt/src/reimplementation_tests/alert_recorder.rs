//! Redirects the UI calls `ZTAnimal::showEscapedAnimalAlert` makes (`BFUIMgr::getElement`, `UIControl::setAnimation`, the label element's
//! caption slot and `BFUIMgr::confirmDialog`) into an in-memory record while a capture window is open, so the live test can compare what
//! real vanilla and the port would show without opening a dialog. While capturing, `getElement` answers two fake elements: the first call
//! (the icon) and the second (the label). The label's vtable records the caption string it is handed and, like the real slot, takes
//! ownership of it (the test leaks it). Same thread-local capture-window shape as `display_message_recorder.rs`.

use std::cell::{Cell, RefCell};

use openzt_detour::generated::{
    bfuimgr::CONFIRM_DIALOG_0,
    uicontrol::SET_ANIMATION,
};
use openzt_detour_macro::detour_mod;

use crate::util::get_from_memory;

/// One recorded UI call.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AlertCall {
    GetElement(i32),
    SetAnimation { element: &'static str, path: String, flag: bool },
    Caption { text: String, flag: u32 },
    ConfirmDialog { id: i32, a: u32, b: i8, c: i8, entity: u32 },
    /// The panel's slot `+0xc8` (`ZTScenarioMgr::endScenario`'s result text id and flag).
    SetText { message: u32, flag: u32 },
    /// A follow-up panel's slot `+0x4c` (`UIElement::show`), with the element id returned by `getElement`.
    Show(i32),
    /// The edit element's slot `+0xcc` (`UIEditableText::getText`), recording whether the out string started empty.
    GetEditText { was_empty: bool },
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static ELEMENT_CALLS: Cell<u32> = const { Cell::new(0) };
    static RECORDED: RefCell<Vec<AlertCall>> = const { RefCell::new(Vec::new()) };
    static CONFIRM_ANSWER: Cell<u32> = const { Cell::new(0) };
    static NULL_FROM_CALL: Cell<u32> = const { Cell::new(u32::MAX) };
    static ID_MODE: RefCell<Option<IdMode>> = const { RefCell::new(None) };
    static EDIT_TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Answers by element id instead of by call order: `icon` and `label` get the fake elements, `show_ids` get fake elements
/// whose slot `+0x4c` (`show`) records `AlertCall::Show(id)`, `null_ids` get null and every other id goes to the real
/// `getElement` (so a function that also walks real UI, like `endScenario`, keeps working).
#[derive(Debug)]
struct IdMode {
    icon: i32,
    label: i32,
    null_ids: Vec<i32>,
    show_ids: Vec<(i32, Box<[u32; 4]>)>,
}

pub fn set_id_mode(icon: i32, label: i32, null_ids: &[i32]) {
    ID_MODE.with(|m| *m.borrow_mut() = Some(IdMode { icon, label, null_ids: null_ids.to_vec(), show_ids: Vec::new() }));
}

/// Configures fake elements for the given ids in `IdMode` whose vtable slot `+0x4c` (`UIElement::show`) records
/// `AlertCall::Show(id)`. Must be called after `set_id_mode`.
pub fn set_show_ids(ids: &[i32]) {
    let show_vtable = (&raw const SHOW_VTABLE) as *const u32 as u32;
    ID_MODE.with(|m| {
        if let Some(mode) = m.borrow_mut().as_mut() {
            mode.show_ids = ids.iter().map(|&id| (id, Box::new([show_vtable, id as u32, 0, 0]))).collect();
        }
    });
}

/// What `confirmDialog` answers while capturing (default 0; 7 is "yes").
pub fn set_confirm_answer(answer: u32) {
    CONFIRM_ANSWER.with(|a| a.set(answer));
}

/// What the edit element's slot `+0xcc` writes into the caller's empty `std::string`.
pub fn set_edit_text(text: &[u8]) {
    EDIT_TEXT.with(|t| *t.borrow_mut() = text.to_vec());
}

/// From the `call`th `getElement` on, answer null instead of a fake element (`u32::MAX`, the default, never does).
pub fn set_null_elements_from(call: u32) {
    NULL_FROM_CALL.with(|c| c.set(call));
}

static mut ICON_OBJECT: [u32; 4] = [0; 4];
static mut LABEL_OBJECT: [u32; 4] = [0; 4];
static mut SHOW_VTABLE: [u32; 64] = [0; 64];

fn record(call: AlertCall) {
    RECORDED.with(|r| r.borrow_mut().push(call));
}

extern "thiscall" fn fake_caption(_this: u32, begin: u32, end: u32, capacity: u32, flag: u32) {
    let text = String::from_utf8_lossy(&(begin..end).map(get_from_memory::<u8>).collect::<Vec<u8>>()).into_owned();
    record(AlertCall::Caption { text, flag });
    if begin != 0 {
        crate::vanilla_pool::free(begin, capacity.wrapping_sub(begin));
    }
}

extern "thiscall" fn fake_get_text(_this: u32, out_str: u32) {
    let begin: u32 = get_from_memory(out_str);
    let end: u32 = get_from_memory(out_str + 4);
    record(AlertCall::GetEditText { was_empty: begin == end });
    EDIT_TEXT.with(|t| {
        let bytes = t.borrow();
        if !bytes.is_empty() {
            let first = bytes.as_ptr() as u32;
            let last = first.wrapping_add(bytes.len() as u32);
            crate::vanilla_string::assign_range(out_str, first, last);
        }
    });
}

extern "thiscall" fn fake_set_text(_this: u32, message: u32, flag: u32) {
    record(AlertCall::SetText { message, flag });
}

extern "thiscall" fn fake_show(this: u32) {
    record(AlertCall::Show(get_from_memory::<i32>(this + 4)));
}

pub fn begin_capture() {
    let vtable: &'static mut [u32; 64] = Box::leak(Box::new([0u32; 64]));
    vtable[0xc4 / 4] = fake_caption as *const () as usize as u32;
    vtable[0xcc / 4] = fake_get_text as *const () as usize as u32;
    let icon_vtable: &'static mut [u32; 64] = Box::leak(Box::new([0u32; 64]));
    icon_vtable[0xc8 / 4] = fake_set_text as *const () as usize as u32;
    unsafe {
        let show_vtable = &raw mut SHOW_VTABLE;
        (*show_vtable)[0x4c / 4] = fake_show as *const () as usize as u32;
        let label = &raw mut LABEL_OBJECT;
        (*label)[0] = vtable.as_ptr() as u32;
        let icon = &raw mut ICON_OBJECT;
        (*icon)[0] = icon_vtable.as_ptr() as u32;
    }
    CONFIRM_ANSWER.with(|a| a.set(0));
    NULL_FROM_CALL.with(|c| c.set(u32::MAX));
    ID_MODE.with(|m| *m.borrow_mut() = None);
    EDIT_TEXT.with(|t| t.borrow_mut().clear());
    RECORDED.with(|r| r.borrow_mut().clear());
    ELEMENT_CALLS.with(|c| c.set(0));
    ACTIVE.with(|a| a.set(true));
}

pub fn end_capture() -> Vec<AlertCall> {
    ACTIVE.with(|a| a.set(false));
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn capturing() -> bool {
    ACTIVE.with(|a| a.get())
}

/// What `getElement` answers while capturing, or `None` to let the lookup run.
pub fn element_override(id: i32) -> Option<u32> {
    if !capturing() {
        return None;
    }
    enum IdLookup {
        NotInIdMode,
        Handled(*const u32),
        PassThrough,
    }
    let lookup = ID_MODE.with(|m| {
        let borrow = m.borrow();
        let Some(mode) = borrow.as_ref() else {
            return IdLookup::NotInIdMode;
        };
        if id == mode.icon {
            record(AlertCall::GetElement(id));
            IdLookup::Handled((&raw const ICON_OBJECT) as *const u32)
        } else if id == mode.label {
            record(AlertCall::GetElement(id));
            IdLookup::Handled((&raw const LABEL_OBJECT) as *const u32)
        } else if let Some((_, obj)) = mode.show_ids.iter().find(|(sid, _)| *sid == id) {
            record(AlertCall::GetElement(id));
            IdLookup::Handled(obj.as_ptr())
        } else if mode.null_ids.contains(&id) {
            record(AlertCall::GetElement(id));
            IdLookup::Handled(std::ptr::null())
        } else {
            IdLookup::PassThrough
        }
    });
    match lookup {
        IdLookup::Handled(ptr) => return Some(ptr as u32),
        IdLookup::PassThrough => return None,
        IdLookup::NotInIdMode => {}
    }
    record(AlertCall::GetElement(id));
    let call = ELEMENT_CALLS.with(|c| {
        let n = c.get();
        c.set(n + 1);
        n
    });
    if call >= NULL_FROM_CALL.with(|c| c.get()) {
        return Some(0);
    }
    Some(if call == 0 { (&raw const ICON_OBJECT) as u32 } else { (&raw const LABEL_OBJECT) as u32 })
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_ANIMATION)]
    unsafe extern "thiscall" fn set_animation(this: *const u32, path: *const i8, flag: bool) {
        if capturing() {
            let mut bytes = Vec::new();
            let mut at = path as u32;
            while get_from_memory::<u8>(at) != 0 {
                bytes.push(get_from_memory::<u8>(at));
                at += 1;
            }
            record(AlertCall::SetAnimation { element: "icon", path: String::from_utf8_lossy(&bytes).into_owned(), flag });
            return;
        }
        unsafe { SET_ANIMATION_DETOUR.call(this, path, flag) };
    }

    #[detour(CONFIRM_DIALOG_0)]
    unsafe extern "thiscall" fn confirm_dialog(this: *const u32, id: i32, a: u32, b: i8, c: i8, entity: i32) -> u32 {
        if capturing() {
            record(AlertCall::ConfirmDialog { id, a, b, c, entity: entity as u32 });
            return CONFIRM_ANSWER.with(|a| a.get());
        }
        if let Some(code) = super::super::sim_script::intercept_confirm_dialog(this, id, a, b, c, entity) {
            return code;
        }
        unsafe { CONFIRM_DIALOG_0_DETOUR.call(this, id, a, b, c, entity) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise alert_recorder detours: {e:?}");
    }
}
