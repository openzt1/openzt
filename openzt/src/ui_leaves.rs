//! Small vanilla UI functions that only touch widget memory, the callback manager's list and one dirty flag:
//!
//! - `UIElement::setFlag` (`0x004014ac`), `dirty` (`0x00401802`), `enable` (`0x0041914b`) and `disable` (`0x00419191`)
//! - `UIListBox::getItem` (`0x0041ee59`) and `UIListBoxItem::disable` (`0x0058f57c`)
//! - `UICallbackMgr::addGlobalTrigger` (`0x0058ec81`) and `removeGlobalTrigger` (`0x00593025`)
//! - `UIRadioSet::validateSelectedButton` (`0x004179de`, a `uibutton` entry in `generated.rs`) and the list `std::find`
//!   it calls (`0x0041796a`)
//! - `ZTUI::multianimal::forceUpdate` (`0x00418c35`)
//!
//! Every UI element class inherits `enable` and `disable` unchanged (vtable slots `+0x68` and `+0x6c`), so calling them
//! directly is what vanilla's virtual dispatch does.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        uibutton::VALIDATE_SELECTED_BUTTON,
        uicallbackmgr::{ADD_GLOBAL_TRIGGER, REMOVE_GLOBAL_TRIGGER},
        uielement::{DIRTY, DISABLE, ENABLE, SET_FLAG},
        uilistbox::GET_ITEM,
        uilistboxitem::DISABLE as LIST_BOX_ITEM_DISABLE,
        ztui_multianimal::FORCE_UPDATE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_list,
};

/// `msvc_std::find_list4` (`0x0041796a`), `std::find` over a list of 4-byte values. It returns `out` in `EAX`, which the
/// `void` `generated.rs` entry does not say and every caller dereferences.
pub(crate) const FIND_LIST4_WITH_RESULT: FunctionDef<unsafe extern "cdecl" fn(*mut u32, u32, u32, *const u32) -> *mut u32> = FunctionDef::new(0x0041_796a);

const ELEMENT_PARENT_OFFSET: u32 = 0x74;
const ELEMENT_FLAGS_OFFSET: u32 = 0x7c;
const ELEMENT_FLAG_HIDDEN: u32 = 0x01;
const ELEMENT_FLAG_DISABLED: u32 = 0x02;
const ELEMENT_FLAG_DIRTY: u32 = 0x80;
const ELEMENT_FLAG_GLOBAL_GRAYED: u32 = 1 << 0x13;

/// `UIListBox` list of item pointers.
const LIST_BOX_ITEMS_OFFSET: u32 = 0x3c0;

/// `UIListBoxItem` fields: the element it redraws, its disabled byte and the list of parts that each keep a copy of it.
const ITEM_OWNER_OFFSET: u32 = 0x4;
const ITEM_DISABLED_OFFSET: u32 = 0x19;
const ITEM_PARTS_OFFSET: u32 = 0x20;
const ITEM_PART_DISABLED_OFFSET: u32 = 0x29;

const CALLBACK_MGR_GLOBAL_TRIGGERS_OFFSET: u32 = 0x74;
/// `UIRadioSet` list of button pointers.
const RADIO_SET_BUTTONS_OFFSET: u32 = 0xb8;
/// Set while the multi-animal panel has to redraw.
pub(crate) const MULTIANIMAL_DIRTY_RVA: u32 = 0x0023_9470;

/// `ZTUI::multianimal::forceUpdate`.
pub(crate) fn force_multianimal_update() {
    save_to_memory(get_module_base("zoo.exe") as u32 + MULTIANIMAL_DIRTY_RVA, 1u8);
}

/// `UIElement::setFlag`: sets the `mask` bits when `value` is exactly `1` and clears them for any other value.
pub(crate) fn set_element_flag(element: u32, mask: u32, value: i8) {
    let flags: u32 = get_from_memory(element + ELEMENT_FLAGS_OFFSET);
    save_to_memory(element + ELEMENT_FLAGS_OFFSET, if value == 1 { flags | mask } else { flags & !mask });
}

/// `UIElement::dirty`: marks the element and every ancestor for redraw.
pub(crate) fn dirty_element(element: u32) {
    let mut element = element;
    while element != 0 {
        set_element_flag(element, ELEMENT_FLAG_DIRTY, 1);
        element = get_from_memory(element + ELEMENT_PARENT_OFFSET);
    }
}

/// `UIElement::enable`: does nothing while the element is globally grayed.
pub(crate) fn enable_element(element: u32) {
    if get_from_memory::<u32>(element + ELEMENT_FLAGS_OFFSET) & ELEMENT_FLAG_GLOBAL_GRAYED != 0 {
        return;
    }
    set_element_flag(element, ELEMENT_FLAG_DISABLED, 0);
    dirty_element(element);
}

/// `UIElement::disable`.
pub(crate) fn disable_element(element: u32) {
    set_element_flag(element, ELEMENT_FLAG_DISABLED, 1);
    dirty_element(element);
}

/// `UIListBox::getItem`: the item at `index`, or `0` for an index outside the list.
pub(crate) fn list_box_item(list_box: u32, index: i32) -> u32 {
    let Ok(index) = usize::try_from(index) else { return 0 };
    let sentinel: u32 = get_from_memory(list_box + LIST_BOX_ITEMS_OFFSET);
    vanilla_list::nodes(sentinel).nth(index).map_or(0, vanilla_list::value)
}

/// `UIListBoxItem::disable`: stores the flag on the item and each of its parts, then redraws the owning element.
pub(crate) fn disable_list_box_item(item: u32, disabled: bool) {
    save_to_memory(item + ITEM_DISABLED_OFFSET, u8::from(disabled));
    let parts: u32 = get_from_memory(item + ITEM_PARTS_OFFSET);
    for node in vanilla_list::nodes(parts) {
        save_to_memory(vanilla_list::value(node) + ITEM_PART_DISABLED_OFFSET, get_from_memory::<u8>(item + ITEM_DISABLED_OFFSET));
    }
    dirty_element(get_from_memory(item + ITEM_OWNER_OFFSET));
}

/// `UICallbackMgr::addGlobalTrigger`: appends the callback to the list every UI click runs.
pub(crate) fn add_global_trigger(callback_mgr: u32, function: u32) {
    vanilla_list::push_back(get_from_memory(callback_mgr + CALLBACK_MGR_GLOBAL_TRIGGERS_OFFSET), function);
}

/// `UICallbackMgr::removeGlobalTrigger`: removes every entry for the callback.
pub(crate) fn remove_global_trigger(callback_mgr: u32, function: u32) {
    vanilla_list::remove_matching(get_from_memory(callback_mgr + CALLBACK_MGR_GLOBAL_TRIGGERS_OFFSET), function);
}

/// The first node from `first` holding `value`, or `last`.
pub(crate) fn find_list_node(first: u32, last: u32, value: u32) -> u32 {
    let mut node = first;
    while node != last && vanilla_list::value(node) != value {
        node = get_from_memory(node);
    }
    node
}

/// `UIRadioSet::validateSelectedButton`: the first selectable button at or after `button`, wrapping round the set. A
/// disabled button is never selectable and a hidden one only with `allow_hidden`. Answers `0` when `button` is not in the
/// set or no button is selectable.
pub(crate) fn validate_selected_button(radio_set: u32, button: u32, allow_hidden: bool) -> u32 {
    let head: u32 = get_from_memory(radio_set + RADIO_SET_BUTTONS_OFFSET);
    let mut node = find_list_node(get_from_memory(head), head, button);
    if node == head {
        return 0;
    }
    let mut candidate = vanilla_list::value(node);
    while candidate != 0 {
        let flags: u32 = get_from_memory(candidate + ELEMENT_FLAGS_OFFSET);
        if flags & ELEMENT_FLAG_DISABLED == 0 && (flags & ELEMENT_FLAG_HIDDEN == 0 || allow_hidden) {
            break;
        }
        node = get_from_memory(node);
        if node == head {
            node = get_from_memory(head);
        }
        candidate = vanilla_list::value(node);
        if candidate == button {
            return 0;
        }
    }
    candidate
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(FORCE_UPDATE)]
    unsafe extern "stdcall" fn force_update_detour() {
        force_multianimal_update();
    }

    #[detour(SET_FLAG)]
    unsafe extern "thiscall" fn set_flag_detour(this: *const u32, mask: u32, value: i8) {
        set_element_flag(this as u32, mask, value);
    }

    #[detour(DIRTY)]
    unsafe extern "thiscall" fn dirty_detour(this: *const u32) {
        dirty_element(this as u32);
    }

    #[detour(ENABLE)]
    unsafe extern "thiscall" fn enable_detour(this: *const u32) {
        enable_element(this as u32);
    }

    #[detour(DISABLE)]
    unsafe extern "thiscall" fn disable_detour(this: *const u32) {
        disable_element(this as u32);
    }

    #[detour(GET_ITEM)]
    unsafe extern "thiscall" fn get_item_detour(this: *const u32, index: i32) -> u32 {
        list_box_item(this as u32, index)
    }

    #[detour(LIST_BOX_ITEM_DISABLE)]
    unsafe extern "thiscall" fn list_box_item_disable_detour(this: *const u32, disabled: bool) {
        disable_list_box_item(this as u32, disabled);
    }

    #[detour(ADD_GLOBAL_TRIGGER)]
    unsafe extern "thiscall" fn add_global_trigger_detour(this: *const c_void, function: *const c_void) {
        add_global_trigger(this as u32, function as u32);
    }

    #[detour(REMOVE_GLOBAL_TRIGGER)]
    unsafe extern "thiscall" fn remove_global_trigger_detour(this: *const u32, function: *const c_void) {
        remove_global_trigger(this as u32, function as u32);
    }

    #[detour(VALIDATE_SELECTED_BUTTON)]
    unsafe extern "thiscall" fn validate_selected_button_detour(this: *const u32, button: *const i32, allow_hidden: i8) -> *const i32 {
        validate_selected_button(this as u32, button as u32, allow_hidden != 0) as *const i32
    }

    #[detour(FIND_LIST4_WITH_RESULT)]
    unsafe extern "cdecl" fn find_list4_detour(out: *mut u32, first: u32, last: u32, value: *const u32) -> *mut u32 {
        unsafe { *out = find_list_node(first, last, *value) };
        out
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise UI leaf detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
