//! The five functions around the scenario UI trigger table and its Rust-owned replacement:
//!
//! - [`check_trigger_ele`] (`0x4f052c`, `checkTriggerEle`): lazily installs the global click callback, registers untracked
//!   element ids, and consumes clicked triggers (bit 1: `2 -> 0`, `3 -> 1`).
//! - [`scenario_mgr_trigger`] (`0x5b0f51`, `ZTScenarioMgrTrigger`): the global UI click callback; sets bit 1 on any tracked id.
//! - [`gray_out_element`] (`0x5a0ddb`, `ZTUI::scenario::grayOutElement`): grays an element if bit `0x13` is clear, marks bit 0
//!   in the table, and calls [`handle_ele_disable`].
//! - [`hide_element`] (`0x61c1bf`, `ZTUI::scenario::hideElement`): hides an element if mask `0x10` is clear, sets mask `0x10`,
//!   marks bit 0 in the table, and calls [`handle_ele_disable`].
//! - [`handle_ele_disable`] (`0x5a0ec8`, `handleEleDisable`): if the disabled element is the currently selected button of a
//!   `UIRadioSet`, asks `validateSelectedButton` for a replacement and selects/activates it (or clears selection if none).
//!
//! All five functions and [`super::display::restore_ui`] (`0x592ea4`) operate on the Rust-owned [`UI_TRIGGER_TABLE`]
//! (`BTreeMap<i32, UiTriggerFlags>` plus the `callback_installed` flag). Vanilla's `map<int, uint>` at `0x63e360` and byte at
//! `0x63e370` are only referenced by these functions plus their static initialiser (`0x53bd42`) and exit-time teardown
//! (`0x57ea31`), so vanilla's copy stays allocated and empty.
//!
//! The table lock is never held across any call into the game (`addGlobalTrigger`, `getElement`, `setGlobalGrayed`, `hide`,
//! `setFlag`, `handleEleDisable`, or `restoreUI`'s callbacks), so re-entrant UI callbacks cannot deadlock.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{LazyLock, Mutex},
};

use openzt_detour::{
    generated::{
        bfuimgr::GET_ELEMENT_0,
        standalone::CHECK_TRIGGER_ELE,
        uibutton::VALIDATE_SELECTED_BUTTON,
        uielement::SET_FLAG,
        uiradioset::SELECT_BUTTON,
        ztui_scenario::{GRAY_OUT_ELEMENT, HIDE_ELEMENT},
    },
    FunctionDef,
};

use crate::{
    globals::get_module_base,
    util::{get_from_memory, virtual_method},
};

/// `GLOBAL_BFUIMgr`, an object, as an RVA.
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
/// `UICallbackMgr`, an object, as an RVA.
pub(crate) const CALLBACK_MGR_RVA: u32 = 0x0063_9190 - 0x40_0000;
/// Address of `ZTScenarioMgrTrigger`, installed in `UICallbackMgr` and removed by `restoreUI` by address comparison.
pub(crate) const GLOBAL_TRIGGER_FUNCTION: u32 = 0x005b_0f51;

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

/// Per-element state tracked in the scenario UI trigger table.
///
/// Mirrors the two flag bits stored in vanilla's `map<int, uint>` at `0x63e360`:
/// - bit 0 (`changed`): the scenario grayed out or hid this element, so `restoreUI` must re-enable/unhide it.
/// - bit 1 (`clicked`): `ZTScenarioMgrTrigger` observed a click on this element; consumed on read by `checkTriggerEle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UiTriggerFlags {
    pub(crate) changed: bool,
    pub(crate) clicked: bool,
}

impl UiTriggerFlags {
    #[cfg(any(test, feature = "reimplementation-tests"))]
    pub(crate) const fn from_bits(bits: u32) -> Self {
        Self { changed: (bits & 1) != 0, clicked: (bits & 2) != 0 }
    }

    #[cfg(any(test, feature = "reimplementation-tests"))]
    pub(crate) const fn to_bits(self) -> u32 {
        (self.changed as u32) | ((self.clicked as u32) << 1)
    }

    /// Sets bit 0 (element grayed out or hidden by the scenario).
    pub(crate) fn mark_changed(&mut self) {
        self.changed = true;
    }

    /// Sets bit 1 (element clicked while tracked).
    pub(crate) fn mark_clicked(&mut self) {
        self.clicked = true;
    }

    /// Consumes bit 1 if set (`2 -> 0`, `3 -> 1`), preserving bit 0, and returns whether it was set.
    pub(crate) fn consume_click(&mut self) -> bool {
        if self.clicked {
            self.clicked = false;
            true
        } else {
            false
        }
    }
}

/// Rust-owned replacement for vanilla's `map<int, uint>` at `0x63e360` and the `callback_installed` byte at `0x63e370`.
#[derive(Debug, Default, PartialEq, Eq)]
struct UiTriggerTable {
    entries: BTreeMap<i32, UiTriggerFlags>,
    callback_installed: bool,
}

impl UiTriggerTable {
    /// Registers an unknown `id` with empty flags and returns `false`, or consumes bit 1 on an existing entry
    /// (`2 -> 0`, `3 -> 1`) and returns whether bit 1 was set.
    fn check_or_register(&mut self, id: i32) -> bool {
        match self.entries.get_mut(&id) {
            Some(flags) => flags.consume_click(),
            None => {
                self.entries.insert(id, UiTriggerFlags::default());
                false
            }
        }
    }

    /// Sets bit 1 if `id` is already in the table; ignores untracked ids.
    fn record_click(&mut self, id: i32) {
        if let Some(flags) = self.entries.get_mut(&id) {
            flags.mark_clicked();
        }
    }

    /// Marks bit 0 on `id`, inserting it if not yet present.
    fn mark_changed(&mut self, id: i32) {
        self.entries.entry(id).or_default().mark_changed();
    }

    /// Empties the table and clears `callback_installed`, returning the entries in ascending element-id order
    /// along with the previous `callback_installed` state.
    fn take_all(&mut self) -> (Vec<(i32, UiTriggerFlags)>, bool) {
        let entries = std::mem::take(&mut self.entries).into_iter().collect();
        let was_installed = std::mem::replace(&mut self.callback_installed, false);
        (entries, was_installed)
    }
}

static UI_TRIGGER_TABLE: LazyLock<Mutex<UiTriggerTable>> = LazyLock::new(|| Mutex::new(UiTriggerTable::default()));

/// Takes all tracked UI trigger entries (in ascending element-id order) and the `callback_installed` flag,
/// leaving the table empty and `callback_installed` cleared.
///
/// Called by [`super::display::restore_ui`] so the lock is released before any UI or callback-manager calls run.
pub(crate) fn take_all_for_restore() -> (Vec<(i32, UiTriggerFlags)>, bool) {
    UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).take_all()
}

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn ui_mgr() -> u32 {
    module_address(GLOBAL_BFUIMGR_RVA)
}

/// `checkTriggerEle(int id)` (`0x4f052c`): installs `ZTScenarioMgrTrigger` on first call (answering `false` without
/// inserting); otherwise registers unknown ids with empty flags, or consumes bit 1 (`2 -> 0`, `3 -> 1`) and answers `true`.
pub(crate) unsafe fn check_trigger_ele(id: i32) -> bool {
    let need_install = {
        let mut table = UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner());
        if !table.callback_installed {
            true
        } else {
            return table.check_or_register(id);
        }
    };
    if need_install {
        unsafe {
            ADD_GLOBAL_TRIGGER_FIXED.hooked()(
                module_address(CALLBACK_MGR_RVA) as *const u32,
                GLOBAL_TRIGGER_FUNCTION as *const c_void,
            );
        }
        UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).callback_installed = true;
    }
    false
}

/// `ZTScenarioMgrTrigger(int id)` (`0x5b0f51`): global UI click callback; sets bit 1 if `id` is already in the table.
pub(crate) fn scenario_mgr_trigger(id: i32) {
    UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).record_click(id);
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
    UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).mark_changed(id);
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
    UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).mark_changed(id);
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
    use super::{UiTriggerFlags, UI_TRIGGER_TABLE};

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::ui_trigger_detours::detour_status()
    }

    pub(crate) fn snapshot() -> (Vec<(i32, u32)>, bool) {
        let table = UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner());
        let entries = table.entries.iter().map(|(&id, &flags)| (id, flags.to_bits())).collect();
        (entries, table.callback_installed)
    }

    pub(crate) fn restore(entries: &[(i32, u32)], callback_installed: bool) {
        let mut table = UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner());
        table.entries.clear();
        for &(id, bits) in entries {
            table.entries.insert(id, UiTriggerFlags::from_bits(bits));
        }
        table.callback_installed = callback_installed;
    }

    pub(crate) fn clear() {
        let mut table = UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner());
        table.entries.clear();
        table.callback_installed = false;
    }

    pub(crate) fn seed_entry(id: i32, bits: u32) {
        let mut table = UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner());
        table.callback_installed = true;
        table.entries.insert(id, UiTriggerFlags::from_bits(bits));
    }

    pub(crate) fn read_entry(id: i32) -> Option<u32> {
        UI_TRIGGER_TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entries
            .get(&id)
            .map(|flags| flags.to_bits())
    }

    pub(crate) fn set_callback_installed(installed: bool) {
        UI_TRIGGER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).callback_installed = installed;
    }
}

#[cfg(test)]
mod tests {
    use super::{UiTriggerFlags, UiTriggerTable};

    #[test]
    fn flags_consume_click_matches_vanilla_bit_rules() {
        for (initial, expected_consumed, expected_after) in [
            (0u32, false, 0u32),
            (1, false, 1),
            (2, true, 0),
            (3, true, 1),
        ] {
            let mut flags = UiTriggerFlags::from_bits(initial);
            assert_eq!(flags.consume_click(), expected_consumed, "initial={initial}");
            assert_eq!(flags.to_bits(), expected_after, "initial={initial}");
        }
    }

    #[test]
    fn table_check_register_click_consume_cycle() {
        let mut table = UiTriggerTable::default();
        // Unknown id inserts with empty flags and returns false.
        assert!(!table.check_or_register(100));
        assert_eq!(table.entries.get(&100).map(|f| f.to_bits()), Some(0));

        // Click on untracked id is ignored.
        table.record_click(999);
        assert!(!table.entries.contains_key(&999));

        // Click on tracked id sets bit 1 (0 -> 2).
        table.record_click(100);
        assert_eq!(table.entries.get(&100).map(|f| f.to_bits()), Some(2));

        // Consume on read clears bit 1 (2 -> 0) and returns true, then false on re-check.
        assert!(table.check_or_register(100));
        assert_eq!(table.entries.get(&100).map(|f| f.to_bits()), Some(0));
        assert!(!table.check_or_register(100));
        assert_eq!(table.entries.get(&100).map(|f| f.to_bits()), Some(0));

        // Changed + clicked (3 -> 1) preserves bit 0 on consume.
        table.mark_changed(100);
        table.record_click(100);
        assert_eq!(table.entries.get(&100).map(|f| f.to_bits()), Some(3));
        assert!(table.check_or_register(100));
        assert_eq!(table.entries.get(&100).map(|f| f.to_bits()), Some(1));
        assert!(!table.check_or_register(100));
        assert_eq!(table.entries.get(&100).map(|f| f.to_bits()), Some(1));
    }

    #[test]
    fn table_take_all_yields_ascending_order_and_clears() {
        let mut table = UiTriggerTable::default();
        table.callback_installed = true;
        table.mark_changed(300);
        table.check_or_register(100);
        table.mark_changed(200);
        table.record_click(200);

        let (entries, was_installed) = table.take_all();
        assert!(was_installed);
        assert_eq!(
            entries.into_iter().map(|(id, f)| (id, f.to_bits())).collect::<Vec<_>>(),
            vec![(100, 0), (200, 3), (300, 1)]
        );
        assert!(table.entries.is_empty());
        assert!(!table.callback_installed);
    }
}
