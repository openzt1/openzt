//! The global `BFUIMgr`'s element lookup and the calls built on it:
//!
//! - `BFUIMgr::getElement` (`0x0040157d`), `enableElement` (`0x00443e3e`) and `disableElement` (`0x004df425`)
//! - `ZTUI::general::getMapview` (`0x004017e5`) and `getSelectedEntity` (`0x00410f84`)

use openzt_detour::generated::{
    bfuimgr::{DISABLE_ELEMENT, ENABLE_ELEMENT, GET_ELEMENT_0},
    ztui_general::{GET_MAPVIEW, GET_SELECTED_ENTITY},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory, virtual_method},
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

/// `ZTUI::general::getSelectedEntity`: the entity the map view has selected, or `0`.
pub(crate) fn selected_entity() -> u32 {
    match map_view() {
        0 => 0,
        view => get_from_memory(view + MAPVIEW_SELECTED_ENTITY),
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
