//! The five functions around the scenario UI trigger table (`0x63e360`) and global click callback byte (`0x63e370`):
//!
//! - [`check_trigger_ele`] (`0x4f052c`, `checkTriggerEle`): lazily installs the global click callback, registers untracked
//!   element ids, and consumes clicked triggers (bit 1: `2 -> 0`, `3 -> 1`, matching vanilla's `(val != 2) as u32`).
//! - [`scenario_mgr_trigger`] (`0x5b0f51`, `ZTScenarioMgrTrigger`): the global UI click callback; sets bit 1 on any tracked id.
//! - [`gray_out_element`] (`0x5a0ddb`, `ZTUI::scenario::grayOutElement`): grays an element if bit `0x13` is clear, marks bit 0
//!   in the table, and calls [`handle_ele_disable`].
//! - [`hide_element`] (`0x61c1bf`, `ZTUI::scenario::hideElement`): hides an element if mask `0x10` is clear, sets mask `0x10`,
//!   marks bit 0 in the table, and calls [`handle_ele_disable`].
//! - [`handle_ele_disable`] (`0x5a0ec8`, `handleEleDisable`): if the disabled element is the currently selected button of a
//!   `UIRadioSet`, asks `validateSelectedButton` for a replacement and selects/activates it (or clears selection if none).
//!
//! In stage 12 these operate directly on vanilla's `map<int, uint>` at `0x63e360` (inserting nodes through vanilla's own
//! `msvc_std::map<int_float>::insert` at `0x40a01d` so `restoreUI` frees them back into vanilla's pool) and the byte at
//! `0x63e370`, so real-vs-port tests can compare the table itself. Moving the table into Rust is stage 13.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfuimgr::GET_ELEMENT_0,
        msvc_std_mapint_float::INSERT,
        standalone::CHECK_TRIGGER_ELE,
        uibutton::VALIDATE_SELECTED_BUTTON,
        uielement::SET_FLAG,
        uiradioset::SELECT_BUTTON,
        ztui_scenario::{GRAY_OUT_ELEMENT, HIDE_ELEMENT},
    },
    FunctionDef,
};

use super::manager::node_offsets;
use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory, virtual_method},
};

/// `GLOBAL_BFUIMgr`, an object, as an RVA.
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
/// The tree of element ids tracked by scenario UI triggers (`map<int, uint>`: head pointer, then count), as an RVA.
const CHANGED_ELEMENTS_RVA: u32 = 0x0063_e360 - 0x40_0000;
/// Whether the scenario installed `ZTScenarioMgrTrigger` as a global UI trigger (a byte), as an RVA.
const GLOBAL_TRIGGER_INSTALLED_RVA: u32 = 0x0063_e370 - 0x40_0000;
/// `UICallbackMgr`, an object, as an RVA.
const CALLBACK_MGR_RVA: u32 = 0x0063_9190 - 0x40_0000;
/// Address of `ZTScenarioMgrTrigger`, installed in `UICallbackMgr` and removed by `restoreUI` by address comparison.
const GLOBAL_TRIGGER_FUNCTION: u32 = 0x005b_0f51;

/// Node fields of the changed-elements tree (links as in `manager::node_offsets`, then key and value).
mod changed_offsets {
    pub const ELEMENT_ID: u32 = 0x10;
    pub const FLAGS: u32 = 0x14;
}

/// Element flags and radio-button/radio-set layout offsets.
const ELEMENT_FLAGS: u32 = 0x7c;
const ELEMENT_FLAG_HIDDEN: u8 = 0x01;
const ELEMENT_FLAG_SCENARIO_HIDDEN: u32 = 0x10;
const ELEMENT_FLAG_GLOBAL_GRAYED: u32 = 1 << 0x13;
const BUTTON_RADIO_SET_OFFSET: u32 = 0x374;
const RADIO_SET_SELECTED_OFFSET: u32 = 0xc0;

/// `UIElement` / `UIButton` vtable slots, as byte offsets.
mod element_slot {
    pub const IS_RADIO_BUTTON: u32 = 0x1c;
    pub const HIDE: u32 = 0x48;
    pub const ON_SELECT_A: u32 = 0x50;
    pub const SET_GLOBAL_GRAYED: u32 = 0x70;
    pub const ON_SELECT_B: u32 = 0xa4;
}

/// `handleEleDisable(UIElement*)` (`0x5a0ec8`, renamed in Ghidra; not yet in `generated.rs`).
pub(crate) const HANDLE_ELE_DISABLE: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef::new(0x005a_0ec8);

/// `ZTScenarioMgrTrigger(int)` (`0x5b0f51`, created and named in Ghidra; not yet in `generated.rs`).
pub(crate) const ZT_SCENARIO_MGR_TRIGGER: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef::new(GLOBAL_TRIGGER_FUNCTION);

/// `UICallbackMgr::addGlobalTrigger(void*)` (`0x58ec81`). `generated.rs` currently has a 1-byte `u8` second parameter
/// instead of `*const c_void`; fixed in Ghidra for the next regeneration.
const ADD_GLOBAL_TRIGGER_FIXED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef::new(0x0058_ec81);

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn ui_mgr() -> u32 {
    module_address(GLOBAL_BFUIMGR_RVA)
}

fn lower_bound(tree: u32, id: i32) -> u32 {
    let head = get_from_memory::<u32>(tree);
    let mut best = head;
    let mut current = get_from_memory::<u32>(head + node_offsets::PARENT);
    while current != 0 {
        if get_from_memory::<i32>(current + changed_offsets::ELEMENT_ID) < id {
            current = get_from_memory::<u32>(current + node_offsets::RIGHT);
        } else {
            best = current;
            current = get_from_memory::<u32>(current + node_offsets::LEFT);
        }
    }
    best
}

fn find_node(tree: u32, id: i32) -> Option<u32> {
    let head = get_from_memory::<u32>(tree);
    if head == 0 {
        return None;
    }
    let candidate = lower_bound(tree, id);
    if candidate != head && get_from_memory::<i32>(candidate + changed_offsets::ELEMENT_ID) == id {
        Some(candidate)
    } else {
        None
    }
}

unsafe fn find_or_insert_node(tree: u32, id: i32) -> u32 {
    let head = get_from_memory::<u32>(tree);
    let candidate = lower_bound(tree, id);
    if candidate != head && id >= get_from_memory::<i32>(candidate + changed_offsets::ELEMENT_ID) {
        return candidate;
    }
    let pair = [id, 0i32];
    let mut out_iter = 0u32;
    unsafe {
        INSERT.hooked()(
            tree as *const c_void,
            &mut out_iter as *mut u32 as *const u32,
            candidate as *const i8,
            pair.as_ptr(),
        );
    }
    out_iter
}

/// `checkTriggerEle(int id)` (`0x4f052c`): installs `ZTScenarioMgrTrigger` on first call (answering `false` without
/// inserting); otherwise registers unknown ids with `0`, or consumes bit 1 (setting `(val != 2) as u32`, so `2 -> 0`
/// and `3 -> 1`) and answers `true`.
pub(crate) unsafe fn check_trigger_ele(id: i32) -> bool {
    let installed_addr = module_address(GLOBAL_TRIGGER_INSTALLED_RVA);
    if get_from_memory::<u8>(installed_addr) == 0 {
        unsafe {
            ADD_GLOBAL_TRIGGER_FIXED.hooked()(
                module_address(CALLBACK_MGR_RVA) as *const u32,
                GLOBAL_TRIGGER_FUNCTION as *const c_void,
            );
        }
        save_to_memory(installed_addr, 1u8);
        return false;
    }

    let tree = module_address(CHANGED_ELEMENTS_RVA);
    let Some(node) = find_node(tree, id) else {
        let node = unsafe { find_or_insert_node(tree, id) };
        save_to_memory(node + changed_offsets::FLAGS, 0u32);
        return false;
    };

    let flags = get_from_memory::<u32>(node + changed_offsets::FLAGS);
    if (flags & 2) != 0 {
        save_to_memory(node + changed_offsets::FLAGS, u32::from(flags != 2));
        true
    } else {
        false
    }
}

/// `ZTScenarioMgrTrigger(int id)` (`0x5b0f51`): global UI click callback; sets bit 1 if `id` is already in the table.
pub(crate) fn scenario_mgr_trigger(id: i32) {
    let tree = module_address(CHANGED_ELEMENTS_RVA);
    if let Some(node) = find_node(tree, id) {
        let flags = get_from_memory::<u32>(node + changed_offsets::FLAGS);
        save_to_memory(node + changed_offsets::FLAGS, flags | 2);
    }
}

/// `ZTUI::scenario::grayOutElement(int id)` (`0x5a0ddb`): grays an element if bit `0x13` is clear, marks bit 0 in the
/// trigger table, and runs [`handle_ele_disable`].
pub(crate) unsafe fn gray_out_element(id: i32) -> bool {
    let element = unsafe { GET_ELEMENT_0.hooked()(ui_mgr() as *const u32, id) } as u32;
    if element == 0 {
        return false;
    }
    if (get_from_memory::<u32>(element + ELEMENT_FLAGS) & ELEMENT_FLAG_GLOBAL_GRAYED) != 0 {
        return false;
    }
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(element, element_slot::SET_GLOBAL_GRAYED)(element, 1) };
    let tree = module_address(CHANGED_ELEMENTS_RVA);
    let node = unsafe { find_or_insert_node(tree, id) };
    let flags = get_from_memory::<u32>(node + changed_offsets::FLAGS);
    save_to_memory(node + changed_offsets::FLAGS, flags | 1);
    unsafe { HANDLE_ELE_DISABLE.hooked()(element as *const u32) };
    true
}

/// `ZTUI::scenario::hideElement(int id)` (`0x61c1bf`): hides an element if mask `0x10` is clear, sets mask `0x10`, marks
/// bit 0 in the trigger table, and runs [`handle_ele_disable`].
pub(crate) unsafe fn hide_element(id: i32) -> bool {
    let element = unsafe { GET_ELEMENT_0.hooked()(ui_mgr() as *const u32, id) } as u32;
    if element == 0 {
        return false;
    }
    if (get_from_memory::<u32>(element + ELEMENT_FLAGS) & ELEMENT_FLAG_SCENARIO_HIDDEN) != 0 {
        return false;
    }
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(element, element_slot::HIDE)(element) };
    unsafe { SET_FLAG.hooked()(element as *const u32, ELEMENT_FLAG_SCENARIO_HIDDEN, 1) };
    let tree = module_address(CHANGED_ELEMENTS_RVA);
    let node = unsafe { find_or_insert_node(tree, id) };
    let flags = get_from_memory::<u32>(node + changed_offsets::FLAGS);
    save_to_memory(node + changed_offsets::FLAGS, flags | 1);
    unsafe { HANDLE_ELE_DISABLE.hooked()(element as *const u32) };
    true
}

/// `handleEleDisable(UIElement* element)` (`0x5a0ec8`): if `element` is the currently selected visible button in a
/// `UIRadioSet`, asks `validateSelectedButton` for a replacement and selects/activates it (or clears selection if none).
///
/// Vanilla dereferences `element` unchecked; the port safely returns early on null.
pub(crate) unsafe fn handle_ele_disable(element: u32) {
    if element == 0 {
        return;
    }
    let is_radio = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u8>(element, element_slot::IS_RADIO_BUTTON)(element) };
    if is_radio == 0 {
        return;
    }
    if (get_from_memory::<u8>(element + ELEMENT_FLAGS) & ELEMENT_FLAG_HIDDEN) != 0 {
        return;
    }
    let radio_set = get_from_memory::<u32>(element + BUTTON_RADIO_SET_OFFSET);
    if radio_set == 0 {
        return;
    }
    if get_from_memory::<u32>(radio_set + RADIO_SET_SELECTED_OFFSET) != element {
        return;
    }
    let replacement = unsafe { VALIDATE_SELECTED_BUTTON.hooked()(radio_set as *const u32, element as *const i32, 1) } as u32;
    if replacement != 0 {
        unsafe {
            SELECT_BUTTON.hooked()(radio_set as *const u32, replacement as *const i32);
            virtual_method::<unsafe extern "thiscall" fn(u32)>(replacement, element_slot::ON_SELECT_A)(replacement);
            virtual_method::<unsafe extern "thiscall" fn(u32)>(replacement, element_slot::ON_SELECT_B)(replacement);
        }
    } else {
        unsafe { SELECT_BUTTON.hooked()(radio_set as *const u32, std::ptr::null()) };
    }
}

mod ui_trigger_detours {
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(CHECK_TRIGGER_ELE)]
        unsafe extern "cdecl" fn check_trigger_ele_detour(id: i32) -> u32 {
            u32::from(unsafe { check_trigger_ele(id) })
        }

        #[detour(ZT_SCENARIO_MGR_TRIGGER)]
        unsafe extern "cdecl" fn scenario_mgr_trigger_detour(id: i32) {
            scenario_mgr_trigger(id);
        }

        #[detour(GRAY_OUT_ELEMENT)]
        unsafe extern "cdecl" fn gray_out_element_detour(id: i32) -> bool {
            unsafe { gray_out_element(id) }
        }

        #[detour(HIDE_ELEMENT)]
        unsafe extern "cdecl" fn hide_element_detour(id: i32) -> bool {
            unsafe { hide_element(id) }
        }

        #[detour(HANDLE_ELE_DISABLE)]
        unsafe extern "cdecl" fn handle_ele_disable_detour(element: *const u32) {
            unsafe { handle_ele_disable(element as u32) };
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise scenario UI trigger detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    ui_trigger_detours::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::ui_trigger_detours::detour_status()
    }
}
