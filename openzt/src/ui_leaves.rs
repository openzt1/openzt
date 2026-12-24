//! Small vanilla UI functions that only touch widget memory, the callback manager's list and one dirty flag:
//!
//! - `UIElement::setFlag` (`0x004014ac`), `dirty` (`0x00401802`), `enable` (`0x0041914b`) and `disable` (`0x00419191`)
//! - `UIListBox::getItem` (`0x0041ee59`), `clear` (`0x004188de`) and `UIListBoxItem::disable` (`0x0058f57c`)
//! - `UIScrollBar::recalcThumbPosition` (`0x0041755a`)
//! - `ZTUI::general::getInfoImageName` (`0x004f85d2`)
//! - `UICallbackMgr::addGlobalTrigger` (`0x0058ec81`) and `removeGlobalTrigger` (`0x00593025`)
//! - `UIRadioSet::validateSelectedButton` (`0x004179de`, a `uibutton` entry in `generated.rs`) and the list `std::find`
//!   it calls (`0x0041796a`)
//! - `ZTUI::multianimal::forceUpdate` (`0x00418c35`)
//! - `UIRadioSet::selectButton` (`0x004438fb`)
//! - `BFUIMgr::hidePersistentText` (`0x004b28df`)
//! - `UIListBox::getItemString` (`0x004f05b2`) and `UIListBoxItem::getString` (`0x004f0571`)
//! - `UICallbackMgr::doAction` (`0x0041ab24`)
//!
//! Every UI element class inherits `enable` and `disable` unchanged (vtable slots `+0x68` and `+0x6c`), so calling them
//! directly is what vanilla's virtual dispatch does.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfuimgr::HIDE_PERSISTENT_TEXT,
        uibutton::VALIDATE_SELECTED_BUTTON,
        uicallbackmgr::{ADD_GLOBAL_TRIGGER, DO_ACTION, REMOVE_GLOBAL_TRIGGER},
        uielement::{DIRTY, DISABLE, ENABLE, SET_FLAG},
        uilistbox::{CLEAR as LIST_BOX_CLEAR, GET_ITEM, GET_ITEM_STRING},
        uiradioset::SELECT_BUTTON,
        uiscrollbar::RECALC_THUMB_POSITION,
        uilistboxitem::{DISABLE as LIST_BOX_ITEM_DISABLE, GET_STRING},
        ztui_multianimal::FORCE_UPDATE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_list,
    vanilla_rbtree::{rb_increment, rb_int_map_find, rb_int_multimap_range},
    vanilla_string,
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
/// `UIListBox` fields `clear` resets: its scroll and selection words, and its scroll bar.
const LIST_BOX_RESET_WORDS: [u32; 5] = [0x36c, 0x370, 0x374, 0x380, 0x384];
const LIST_BOX_SELECTION: u32 = 0x37c;
const LIST_BOX_SCROLL_BAR: u32 = 0x368;
/// `UIScrollBar` range, position, thumb and track fields.
const SCROLL_MIN: u32 = 0x35c;
const SCROLL_MAX: u32 = 0x360;
const SCROLL_POSITION: u32 = 0x364;
const SCROLL_HORIZONTAL: u32 = 0x36c;
const SCROLL_THUMB_AXIS: u32 = 0x4c8;
const SCROLL_TRACK_START: u32 = 0x4cc;
const SCROLL_TRACK_END: u32 = 0x4d0;
const SCROLL_DRAGGING: u32 = 0x4e8;
/// The thumb's `vector` of 12-byte frames and the index of the one shown.
const SCROLL_FRAMES: u32 = 0x3f0;
const SCROLL_FRAME_INDEX: u32 = 0x448;
/// The thumb's centre: `x`, `y` and `0`.
const SCROLL_CENTRE: u32 = 0x430;
/// The slot that hides an element, and the flag set on a grayed one.
const ELEMENT_VT_HIDE: u32 = 0x48;
pub(crate) const ELEMENT_FLAG_GRAYED: u32 = 0x10;
/// `map<int, value>` of the info images by object id.
const INFO_IMAGES_RVA: u32 = 0x0024_20f8;
/// `UIRadioSet` list of button pointers.
const RADIO_SET_BUTTONS_OFFSET: u32 = 0xb8;
/// Set while the multi-animal panel has to redraw.
pub(crate) const MULTIANIMAL_DIRTY_RVA: u32 = 0x0023_9470;

/// The selected button of a `UIRadioSet`, and the two slots `selectButton` runs on every other button.
const RADIO_SET_SELECTED_OFFSET: u32 = 0xc0;
const BUTTON_VT_DESELECT_A: u32 = 0x54;
const BUTTON_VT_DESELECT_B: u32 = 0xa8;

/// `BFUIMgr` persistent text: the element showing it, a word cleared with the text and the text (a `std::string`).
const PERSISTENT_TEXT_ELEMENT: u32 = 0x144;
const PERSISTENT_TEXT_WORD: u32 = 0x148;
const PERSISTENT_TEXT: u32 = 0x14c;
/// The NUL-terminated string the persistent text is reset to.
const EMPTY_TEXT_RVA: u32 = 0x0023_8084;

/// A part of a list box item: its id byte and its text (a `std::string`).
const ITEM_PART_ID: u32 = 0x8;
const ITEM_PART_TEXT: u32 = 0xc;
/// The part `getItemString` reads.
const ITEM_TEXT_PART: u32 = 1;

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

/// A list box row's value.
const ITEM_VALUE: u32 = 0x1c;

/// The row of the list box holding `value`, or `0` (`0x00622b8e`).
pub(crate) fn list_box_row(list_box: u32, value: u32) -> u32 {
    let sentinel: u32 = get_from_memory(list_box + LIST_BOX_ITEMS_OFFSET);
    vanilla_list::nodes(sentinel).map(vanilla_list::value).find(|&row| get_from_memory::<u32>(row + ITEM_VALUE) == value).unwrap_or(0)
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

/// `UIListBox::clear`: deletes every item and empties the list, resets the scroll and selection state, and hides and
/// grays the scroll bar.
pub(crate) fn clear_list_box(list_box: u32) {
    let sentinel: u32 = get_from_memory(list_box + LIST_BOX_ITEMS_OFFSET);
    for node in vanilla_list::nodes(sentinel) {
        let item = vanilla_list::value(node);
        if item != 0 {
            let delete: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(item, 0) };
            unsafe { delete(item, 1) };
        }
    }
    vanilla_list::clear(get_from_memory(list_box + LIST_BOX_ITEMS_OFFSET));
    for offset in LIST_BOX_RESET_WORDS {
        save_to_memory(list_box + offset, 0u32);
    }
    save_to_memory(list_box + LIST_BOX_SELECTION, -1i32);
    let scroll_bar: u32 = get_from_memory(list_box + LIST_BOX_SCROLL_BAR);
    if scroll_bar != 0 {
        save_to_memory(scroll_bar + SCROLL_MIN, 0u32);
        save_to_memory(scroll_bar + SCROLL_MAX, 0u32);
        recalc_thumb_position(scroll_bar);
        hide_element(scroll_bar);
        set_element_flag(scroll_bar, ELEMENT_FLAG_GRAYED, 1);
    }
    dirty_element(list_box);
}

/// Runs the element's hide slot.
pub(crate) fn hide_element(element: u32) {
    let hide: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(element, ELEMENT_VT_HIDE) };
    unsafe { hide(element) };
}

/// `UIScrollBar::recalcThumbPosition`: clamps the position to the range, moves the thumb along the track unless it is
/// being dragged, and centres the thumb's frame there. A bar with an empty range is left alone.
pub(crate) fn recalc_thumb_position(bar: u32) {
    let min: i32 = get_from_memory(bar + SCROLL_MIN);
    let max: i32 = get_from_memory(bar + SCROLL_MAX);
    if min == max {
        return;
    }
    let mut position: i32 = get_from_memory(bar + SCROLL_POSITION);
    if position < min {
        position = min;
        save_to_memory(bar + SCROLL_POSITION, position);
    }
    if position > max {
        position = max;
        save_to_memory(bar + SCROLL_POSITION, position);
    }
    if get_from_memory::<u8>(bar + SCROLL_DRAGGING) == 0 {
        let start: i32 = get_from_memory(bar + SCROLL_TRACK_START);
        let end: i32 = get_from_memory(bar + SCROLL_TRACK_END);
        let along = end.wrapping_sub(start).wrapping_mul(position.wrapping_sub(min)).wrapping_div(max.wrapping_sub(min));
        save_to_memory(bar + SCROLL_THUMB_AXIS, along.wrapping_add(start));
    }

    let frames: u32 = get_from_memory(bar + SCROLL_FRAMES);
    let count = (get_from_memory::<u32>(bar + SCROLL_FRAMES + 4).wrapping_sub(frames) as i32 / 12) as u32;
    let index: u32 = get_from_memory(bar + SCROLL_FRAME_INDEX);
    let frame: u32 = if index < count { get_from_memory(frames + index * 12) } else { 0 };
    if frame != 0 {
        let [left, top, right, bottom]: [i32; 4] = get_from_memory(frame);
        let (mut x, mut y) = (right.wrapping_sub(left) / 2, bottom.wrapping_sub(top) / 2);
        let along: i32 = get_from_memory(bar + SCROLL_THUMB_AXIS);
        if get_from_memory::<u8>(bar + SCROLL_HORIZONTAL) != 0 {
            x = x.wrapping_add(along);
        } else {
            y = y.wrapping_add(along);
        }
        save_to_memory(bar + SCROLL_CENTRE, [x, y, 0]);
    }
    dirty_element(bar);
}

/// `ZTUI::general::getInfoImageName`: the info image of the object `id`, or `0`.
pub(crate) fn info_image_name(id: i32) -> u32 {
    let images = get_module_base("zoo.exe") as u32 + INFO_IMAGES_RVA;
    rb_int_map_find(images, id).map_or(0, |node| get_from_memory(node + 0x14))
}

/// `UICallbackMgr::addGlobalTrigger`: appends the callback to the list every UI click runs.
pub(crate) fn add_global_trigger(callback_mgr: u32, function: u32) {
    vanilla_list::push_back(get_from_memory(callback_mgr + CALLBACK_MGR_GLOBAL_TRIGGERS_OFFSET), function);
}

/// `UICallbackMgr::removeGlobalTrigger`: removes every entry for the callback.
pub(crate) fn remove_global_trigger(callback_mgr: u32, function: u32) {
    vanilla_list::remove_matching(get_from_memory(callback_mgr + CALLBACK_MGR_GLOBAL_TRIGGERS_OFFSET), function);
}

/// An action callback node's value: whether the callback takes the id rather than the argument, and the callback.
const ACTION_TAKES_ID: u32 = 0x14;
const ACTION_FUNCTION: u32 = 0x18;

/// `UICallbackMgr::doAction`: runs every callback registered for `id` in the `multimap` at `callbacks`, in order. Each gets
/// `id` or `argument`, as its registration says.
pub(crate) fn do_action(callbacks: u32, id: i32, argument: i32) {
    // Like vanilla, the range's end is taken before any callback runs and each successor after its callback has.
    let (mut node, end) = rb_int_multimap_range(callbacks, id);
    while node != end {
        let function: u32 = get_from_memory(node + ACTION_FUNCTION);
        if function != 0 {
            let value = if get_from_memory::<u8>(node + ACTION_TAKES_ID) == 0 { argument } else { id };
            let callback: unsafe extern "cdecl" fn(i32) = unsafe { std::mem::transmute(function as usize) };
            unsafe { callback(value) };
        }
        node = rb_increment(node);
    }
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

/// `UIRadioSet::selectButton`: records `button` as the selection and deselects every other button of the set.
///
/// Vanilla dereferences a null list entry; the port skips it.
pub(crate) fn select_radio_button(radio_set: u32, button: u32) {
    save_to_memory(radio_set + RADIO_SET_SELECTED_OFFSET, button);
    let mut node: u32 = get_from_memory(get_from_memory::<u32>(radio_set + RADIO_SET_BUTTONS_OFFSET));
    while node != get_from_memory::<u32>(radio_set + RADIO_SET_BUTTONS_OFFSET) {
        let other = vanilla_list::value(node);
        if other != button && other != 0 {
            for slot in [BUTTON_VT_DESELECT_A, BUTTON_VT_DESELECT_B] {
                let deselect: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(other, slot) };
                unsafe { deselect(other) };
            }
        }
        node = get_from_memory(node);
    }
}

/// `BFUIMgr::hidePersistentText`: empties the text when `clear_text`, then hides and forgets the element showing it.
pub(crate) fn hide_persistent_text(ui_mgr: u32, clear_text: bool) {
    if clear_text {
        save_to_memory(ui_mgr + PERSISTENT_TEXT_WORD, 0u32);
        let empty = get_module_base("zoo.exe") as u32 + EMPTY_TEXT_RVA;
        let length = vanilla_string::c_string_bytes(empty).len() as u32;
        vanilla_string::assign_range(ui_mgr + PERSISTENT_TEXT, empty, empty + length);
    }
    let element: u32 = get_from_memory(ui_mgr + PERSISTENT_TEXT_ELEMENT);
    if element != 0 {
        hide_element(element);
        save_to_memory(ui_mgr + PERSISTENT_TEXT_ELEMENT, 0u32);
    }
}

/// `UIListBoxItem::getString`: the address of the text of the item's last part with id `part`, else of its first part.
///
/// An item with no parts answers from the list's sentinel, as vanilla does.
pub(crate) fn list_box_item_part_text(item: u32, part: u32) -> u32 {
    let parts: u32 = get_from_memory(item + ITEM_PARTS_OFFSET);
    let mut found = vanilla_list::value(get_from_memory(parts));
    for candidate in vanilla_list::nodes(parts).map(vanilla_list::value) {
        if u32::from(get_from_memory::<u8>(candidate + ITEM_PART_ID)) == part {
            found = candidate;
        }
    }
    found.wrapping_add(ITEM_PART_TEXT)
}

/// `UIListBox::getItemString`: assigns the text of the row at `index` to the `std::string` at `out`. Answers `false`,
/// leaving `out` alone, for an index outside the list.
///
/// Vanilla dereferences a null row; the port answers `false`.
pub(crate) fn list_box_item_string(list_box: u32, index: i32, out: u32) -> bool {
    let item = list_box_item(list_box, index);
    if item == 0 {
        return false;
    }
    vanilla_string::assign(out, list_box_item_part_text(item, ITEM_TEXT_PART));
    true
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

    #[detour(LIST_BOX_CLEAR)]
    unsafe extern "thiscall" fn list_box_clear_detour(this: *const u32) {
        clear_list_box(this as u32);
    }

    #[detour(RECALC_THUMB_POSITION)]
    unsafe extern "thiscall" fn recalc_thumb_position_detour(this: *const u32) {
        recalc_thumb_position(this as u32);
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

    #[detour(SELECT_BUTTON)]
    unsafe extern "thiscall" fn select_button_detour(this: *const u32, button: *const i32) {
        select_radio_button(this as u32, button as u32);
    }

    #[detour(HIDE_PERSISTENT_TEXT)]
    unsafe extern "thiscall" fn hide_persistent_text_detour(this: *const u32, clear_text: i32) {
        hide_persistent_text(this as u32, low_byte_bool(clear_text as u32));
    }

    #[detour(GET_STRING)]
    unsafe extern "thiscall" fn get_string_detour(this: *const u32, part: u32) -> *const i32 {
        list_box_item_part_text(this as u32, part) as *const i32
    }

    #[detour(GET_ITEM_STRING)]
    unsafe extern "thiscall" fn get_item_string_detour(this: *const u32, index: i32, out: *const u32) -> bool {
        list_box_item_string(this as u32, index, out as u32)
    }

    #[detour(DO_ACTION)]
    unsafe extern "stdcall" fn do_action_detour(callbacks: *const i32, id: i32, argument: i32) {
        do_action(callbacks as u32, id, argument);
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
