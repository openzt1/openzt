//! The global `BFUIMgr`'s element lookup, its cursor and the calls built on them:
//!
//! - `BFUIMgr::getElement` (`0x0040157d`), `enableElement` (`0x00443e3e`), `disableElement` (`0x004df425`),
//!   `deselectElement` (`0x00443dd0`) and `setControlForeColor` (`0x0040ee08`)
//! - `BFUIMgr::setCursor` (`0x00418e81`), `showBusyCursor` (`0x00418f43`) and `hideBusyCursor` (`0x00418f2f`)
//! - `ZTUI::general::getMapview` (`0x004017e5`) and `getSelectedEntity` (`0x00410f84`)

use openzt_detour::generated::{
    bfuimgr::{DESELECT_ELEMENT, DISABLE_ELEMENT, ENABLE_ELEMENT, GET_ELEMENT_0, HIDE_BUSY_CURSOR, SET_CONTROL_FORE_COLOR, SET_CURSOR, SHOW_BUSY_CURSOR},
    ztui_general::{GET_MAPVIEW, GET_SELECTED_ENTITY},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    leaf_queries,
    msvc_deque::MsvcDeque,
    ui_leaves,
    util::{game_import, get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_list,
    vanilla_rbtree::{rb_int_map_find, rb_int_map_insert},
};

/// The game's `BFUIMgr`, a static object.
const BFUIMGR_RVA: u32 = 0x0023_8de0;
/// The list of root elements and the `map<int, UIElement*>` cache of looked up ones.
const ROOT_ELEMENTS: u32 = 0x30;
const ELEMENT_CACHE: u32 = 0x38;
/// A cache node's element.
const NODE_VALUE: u32 = 0x14;
/// `UIElement`'s `findElement(id)`, `enable` and `disable` vtable slots, and its flags.
const ELEMENT_VT_FIND: u32 = 0xb4;
const ELEMENT_VT_ENABLE: u32 = 0x68;
const ELEMENT_VT_DISABLE: u32 = 0x6c;
const ELEMENT_FLAGS: u32 = 0x7c;
const ELEMENT_FLAG_DISABLED: u32 = 0x2;
/// The pointer variable `getMapview` fills, and the map view's element id.
const MAPVIEW_RVA: u32 = 0x0023_8068;
const MAPVIEW_ELEMENT: i32 = 0x1b58;
const MAPVIEW_SELECTED_ENTITY: u32 = 0x438;
const MAPVIEW_LIST: u32 = 0x36c;
/// The cursor last set, the busy and default cursors, and the stack of set cursors (a `deque<HCURSOR>`).
const CURSOR: u32 = 0x50;
const BUSY_CURSOR: u32 = 0x54;
const DEFAULT_CURSOR: u32 = 0x58;
const CURSOR_STACK: u32 = 0x60;
const CURSOR_STACK_BLOCK_BYTES: u32 = 0x200;
/// The graphics manager pointer variable and its byte that leaves the window class cursor alone.
const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
const GRAPHICS_MGR_KEEPS_CLASS_CURSOR: u32 = 0x4;
/// The game window in the `ZTApp` object.
const APP_WINDOW: u32 = 0x4c4;
const GCL_HCURSOR: i32 = -12;
const SET_CURSOR_IAT_RVA: u32 = 0x0062_d248 - 0x40_0000;
const SET_CLASS_LONG_IAT_RVA: u32 = 0x0062_d200 - 0x40_0000;
/// `UIElement`'s "selected" flag and deselect slot.
const ELEMENT_FLAG_SELECTED: u32 = 0x8;
const ELEMENT_VT_DESELECT: u32 = 0x54;
/// The callback manager's `multimap` of action callbacks by element id.
const ACTION_CALLBACKS_RVA: u32 = 0x0023_91c8;
/// The slot that says whether an element has a text colour, and that colour (red, green, blue).
const ELEMENT_VT_HAS_FORE_COLOR: u32 = 0x20;
const ELEMENT_FORE_COLOR: u32 = 0x345;

type SetCursor = unsafe extern "system" fn(u32) -> u32;
type SetClassLong = unsafe extern "system" fn(u32, i32, u32) -> u32;

/// The address of the game's `BFUIMgr`.
pub(crate) fn ui_mgr() -> u32 {
    get_module_base("zoo.exe") as u32 + BFUIMGR_RVA
}

/// The element of the game's UI with the id `id`, or `0`.
pub(crate) fn get_element(id: i32) -> u32 {
    element_in(ui_mgr(), id)
}

/// `BFUIMgr::getElement`: the cached element for `id`, else the first one a root element finds. A found element is not
/// cached here, but looking up a cached id again adds nothing.
pub(crate) fn element_in(ui: u32, id: i32) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(element) = crate::reimplementation_tests::alert_recorder::element_override(id) {
        return element;
    }
    let cache = ui + ELEMENT_CACHE;
    if rb_int_map_find(cache, id).is_some() {
        let cached: u32 = get_from_memory(rb_int_map_insert(cache, id, 0) + NODE_VALUE);
        if cached != 0 {
            return cached;
        }
    }
    let roots: u32 = get_from_memory(ui + ROOT_ELEMENTS);
    for node in vanilla_list::nodes(roots) {
        let root = vanilla_list::value(node);
        let find: unsafe extern "thiscall" fn(u32, i32) -> u32 = unsafe { virtual_method(root, ELEMENT_VT_FIND) };
        let element = unsafe { find(root, id) };
        if element != 0 {
            return element;
        }
    }
    0
}

/// The element `id` when it is disabled (`disabled`) or enabled (otherwise).
fn element_with_state(id: i32, disabled: bool) -> Option<u32> {
    let element = get_element(id);
    (element != 0 && (get_from_memory::<u32>(element + ELEMENT_FLAGS) & ELEMENT_FLAG_DISABLED != 0) == disabled).then_some(element)
}

fn call_element(element: u32, slot: u32) {
    let method: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(element, slot) };
    unsafe { method(element) };
}

/// `BFUIMgr::enableElement`: enables the element `id` if it is disabled.
pub(crate) fn enable_element(id: i32) {
    if let Some(element) = element_with_state(id, true) {
        call_element(element, ELEMENT_VT_ENABLE);
    }
}

/// `BFUIMgr::disableElement`: disables the element `id` if it is enabled.
pub(crate) fn disable_element(id: i32) {
    if let Some(element) = element_with_state(id, false) {
        call_element(element, ELEMENT_VT_DISABLE);
    }
}

/// Enables or disables the element `id`, whatever its state.
pub(crate) fn set_element_enabled(id: i32, enabled: bool) {
    let element = get_element(id);
    if element != 0 {
        call_element(element, if enabled { ELEMENT_VT_ENABLE } else { ELEMENT_VT_DISABLE });
    }
}

/// `ZTUI::general::getMapview`: the map view element, looked up once.
pub(crate) fn map_view() -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(view) = crate::reimplementation_tests::map_view_recorder::map_view_override() {
        return view;
    }
    let cell = get_module_base("zoo.exe") as u32 + MAPVIEW_RVA;
    let view: u32 = get_from_memory(cell);
    if view != 0 {
        return view;
    }
    let view = get_element(MAPVIEW_ELEMENT);
    save_to_memory(cell, view);
    view
}

/// The object of the first element of the map view's list, or `0` for an empty list. The draw methods keep that object
/// visible while the view hides its kind.
pub(crate) fn map_view_first_listed_object() -> u32 {
    let head: u32 = get_from_memory(map_view() + MAPVIEW_LIST);
    let first: u32 = get_from_memory(head);
    if first == head {
        0
    } else {
        get_from_memory(get_from_memory::<u32>(first + 8) + 0x10)
    }
}

/// `ZTUI::general::getSelectedEntity`: the entity the map view has selected, or `0`.
pub(crate) fn selected_entity() -> u32 {
    match map_view() {
        0 => 0,
        view => get_from_memory(view + MAPVIEW_SELECTED_ENTITY),
    }
}

/// `BFUIMgr::setCursor`: makes `cursor` the current one and stacks it, or with `0` drops the last stacked cursor and
/// returns to the one below (the default with none). `apply` also sets it as the mouse cursor now.
pub(crate) fn set_cursor(ui: u32, cursor: u32, apply: bool) {
    if get_from_memory::<u32>(ui + CURSOR) != cursor {
        let stack = MsvcDeque::new(ui + CURSOR_STACK, CURSOR_STACK_BLOCK_BYTES);
        if cursor == 0 {
            if stack.back_word().is_some() {
                stack.pop_back_word();
            }
            let below = stack.back_word().unwrap_or_else(|| get_from_memory(ui + DEFAULT_CURSOR));
            save_to_memory(ui + CURSOR, below);
        } else {
            save_to_memory(ui + CURSOR, cursor);
            stack.push_back_word(cursor);
        }
        let graphics: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + GRAPHICS_MGR_RVA);
        if get_from_memory::<u8>(graphics + GRAPHICS_MGR_KEEPS_CLASS_CURSOR) == 0 {
            let window: u32 = get_from_memory(leaf_queries::app() + APP_WINDOW);
            unsafe { game_import::<SetClassLong>(SET_CLASS_LONG_IAT_RVA)(window, GCL_HCURSOR, get_from_memory(ui + CURSOR)) };
        }
    }
    if apply {
        unsafe { game_import::<SetCursor>(SET_CURSOR_IAT_RVA)(get_from_memory(ui + CURSOR)) };
    }
}

/// `BFUIMgr::showBusyCursor`.
pub(crate) fn show_busy_cursor(ui: u32) {
    set_cursor(ui, get_from_memory(ui + BUSY_CURSOR), true);
}

/// `BFUIMgr::hideBusyCursor`: drops the busy cursor if it is the current one.
pub(crate) fn hide_busy_cursor(ui: u32) {
    if get_from_memory::<u32>(ui + CURSOR) == get_from_memory::<u32>(ui + BUSY_CURSOR) {
        set_cursor(ui, 0, true);
    }
}

/// `BFUIMgr::deselectElement`: deselects the element `id` if it is selected, and runs its action callbacks.
pub(crate) fn deselect_element(id: i32) {
    let element = get_element(id);
    if element != 0 && get_from_memory::<u32>(element + ELEMENT_FLAGS) & ELEMENT_FLAG_SELECTED != 0 {
        call_element(element, ELEMENT_VT_DESELECT);
        ui_leaves::do_action(get_module_base("zoo.exe") as u32 + ACTION_CALLBACKS_RVA, id, id);
    }
}

/// `BFUIMgr::setControlForeColor`: sets the text colour of the element `id`, if it has one, to the low three bytes of
/// `color`.
pub(crate) fn set_control_fore_color(ui: u32, id: i32, color: u32) {
    let element = element_in(ui, id);
    if element == 0 {
        return;
    }
    let has_color: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(element, ELEMENT_VT_HAS_FORE_COLOR) };
    if low_byte_bool(unsafe { has_color(element) }) {
        for (index, byte) in color.to_le_bytes().into_iter().take(3).enumerate() {
            save_to_memory(element + ELEMENT_FORE_COLOR + index as u32, byte);
        }
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_ELEMENT_0)]
    unsafe extern "thiscall" fn get_element_detour(this: *const u32, id: i32) -> *const u32 {
        element_in(this as u32, id) as *const u32
    }

    #[detour(ENABLE_ELEMENT)]
    unsafe extern "stdcall" fn enable_element_detour(id: i32) {
        enable_element(id);
    }

    #[detour(DISABLE_ELEMENT)]
    unsafe extern "stdcall" fn disable_element_detour(id: i32) {
        disable_element(id);
    }

    #[detour(SET_CURSOR)]
    unsafe extern "thiscall" fn set_cursor_detour(this: *const u32, cursor: *const u32, apply: bool) {
        set_cursor(this as u32, cursor as u32, apply);
    }

    #[detour(SHOW_BUSY_CURSOR)]
    unsafe extern "thiscall" fn show_busy_cursor_detour(this: *const u32) {
        show_busy_cursor(this as u32);
    }

    #[detour(HIDE_BUSY_CURSOR)]
    unsafe extern "thiscall" fn hide_busy_cursor_detour(this: *const u32) {
        hide_busy_cursor(this as u32);
    }

    #[detour(DESELECT_ELEMENT)]
    unsafe extern "stdcall" fn deselect_element_detour(id: i32) {
        deselect_element(id);
    }

    #[detour(SET_CONTROL_FORE_COLOR)]
    unsafe extern "thiscall" fn set_control_fore_color_detour(this: *const u32, id: i32, color: u32) {
        set_control_fore_color(this as u32, id, color);
    }

    #[detour(GET_MAPVIEW)]
    unsafe extern "stdcall" fn get_mapview_detour() -> *const u32 {
        map_view() as *const u32
    }

    #[detour(GET_SELECTED_ENTITY)]
    unsafe extern "stdcall" fn get_selected_entity_detour() -> u32 {
        selected_entity()
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise BFUIMgr detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
