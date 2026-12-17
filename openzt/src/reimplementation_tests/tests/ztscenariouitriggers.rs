//! Live comparison tests for `ztscenario::ui_triggers`: `checkTriggerEle` (`0x4f052c`), `ZTScenarioMgrTrigger`
//! (`0x5b0f51`), `ZTUI::scenario::grayOutElement` (`0x5a0ddb`), `ZTUI::scenario::hideElement` (`0x61c1bf`), and
//! `handleEleDisable` (`0x5a0ec8`) against real vanilla.
//!
//! Real vanilla operates on its `map<int, uint>` at `0x63e360` and byte at `0x63e370`, while the port operates on
//! the Rust-owned `BTreeMap` and `callback_installed` flag in `ztscenario::ui_triggers`. Each test switches all
//! `ui_triggers` detours together, seeds and snapshots the active side's storage, compares the results between poles,
//! and verifies vanilla's storage stays untouched during the port pole.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfuimgr::GET_ELEMENT_0,
    standalone::CHECK_TRIGGER_ELE,
    uicallbackmgr::REMOVE_GLOBAL_TRIGGER,
    ztui_scenario::{GRAY_OUT_ELEMENT, HIDE_ELEMENT},
};

use crate::{
    detour_toggles,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_list,
    ztscenario::{
        manager::{clear_tree, node_offsets, tree_next},
        ui_triggers::{live_support, HANDLE_ELE_DISABLE, ZT_SCENARIO_MGR_TRIGGER},
    },
};

const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
const CHANGED_ELEMENTS_RVA: u32 = 0x0063_e360 - 0x40_0000;
const GLOBAL_TRIGGER_INSTALLED_RVA: u32 = 0x0063_e370 - 0x40_0000;
const CALLBACK_MGR_RVA: u32 = 0x0063_9190 - 0x40_0000;
const CALLBACK_LIST_OFFSET: u32 = 0x74;
const GLOBAL_TRIGGER_FUNCTION: u32 = 0x005b_0f51;
const CHANGED_ELEMENTS_ERASE_SUBTREE: u32 = 0x0040_2561;

const NODE_ELEMENT_ID: u32 = 0x10;
const NODE_VALUE: u32 = 0x14;

const ELEMENT_FLAGS_OFFSET: u32 = 0x7c;
const ELEMENT_FLAG_SCENARIO_HIDDEN: u32 = 0x10;
const ELEMENT_FLAG_GLOBAL_GRAYED: u32 = 1 << 0x13;
const ELEMENT_IS_RADIO_SLOT: u32 = 0x1c;
const ELEMENT_SET_GLOBAL_GRAYED_SLOT: u32 = 0x70;
const BUTTON_RADIO_SET_OFFSET: u32 = 0x374;
const RADIO_SET_LIST_OFFSET: u32 = 0xb8;
const RADIO_SET_SELECTED_OFFSET: u32 = 0xc0;

const NO_MATCH: i32 = 987_654;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn lookup_ui_element(id: i32) -> u32 {
    unsafe { GET_ELEMENT_0.hooked()(module_address(GLOBAL_BFUIMGR_RVA) as *const u32, id) as u32 }
}

fn is_ui_triggers_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::ui_triggers")
}

fn with_ui_triggers_port<T>(enabled: bool, body: impl FnOnce() -> T) -> T {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            detour_toggles::set_enabled(true, is_ui_triggers_detour);
        }
    }
    let _restore = Restore;
    detour_toggles::set_enabled(enabled, is_ui_triggers_detour);
    body()
}

fn read_all_entries() -> Vec<(i32, u32)> {
    let tree = module_address(CHANGED_ELEMENTS_RVA);
    let head = get_from_memory::<u32>(tree);
    if head == 0 {
        return Vec::new();
    }
    let mut entries = Vec::new();
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    while node != head {
        entries.push((get_from_memory::<i32>(node + NODE_ELEMENT_ID), get_from_memory::<u32>(node + NODE_VALUE)));
        node = tree_next(node);
    }
    entries
}

fn table_size() -> u32 {
    get_from_memory::<u32>(module_address(CHANGED_ELEMENTS_RVA) + 4)
}

fn find_table_node(id: i32) -> Option<u32> {
    let tree = module_address(CHANGED_ELEMENTS_RVA);
    let head = get_from_memory::<u32>(tree);
    if head == 0 {
        return None;
    }
    let mut node = get_from_memory::<u32>(head + node_offsets::PARENT);
    while node != 0 {
        let key = get_from_memory::<i32>(node + NODE_ELEMENT_ID);
        if id == key {
            return Some(node);
        }
        node = get_from_memory::<u32>(node + if id < key { node_offsets::LEFT } else { node_offsets::RIGHT });
    }
    None
}

fn callback_is_installed() -> bool {
    let sentinel = get_from_memory::<u32>(module_address(CALLBACK_MGR_RVA) + CALLBACK_LIST_OFFSET);
    sentinel != 0 && vanilla_list::nodes(sentinel).any(|node| vanilla_list::value(node) == GLOBAL_TRIGGER_FUNCTION)
}

fn remove_callback_if_present() {
    while callback_is_installed() {
        unsafe {
            REMOVE_GLOBAL_TRIGGER.hooked()(
                module_address(CALLBACK_MGR_RVA) as *const u32,
                GLOBAL_TRIGGER_FUNCTION as *const c_void,
            );
        }
    }
}

fn clear_trigger_table() {
    unsafe { clear_tree(module_address(CHANGED_ELEMENTS_RVA), 4, CHANGED_ELEMENTS_ERASE_SUBTREE) };
}

fn seed_table_entry(id: i32, value: u32) {
    save_to_memory(module_address(GLOBAL_TRIGGER_INSTALLED_RVA), 1u8);
    if find_table_node(id).is_none() {
        unsafe { CHECK_TRIGGER_ELE.vanilla()(id) };
    }
    if let Some(node) = find_table_node(id) {
        save_to_memory(node + NODE_VALUE, value);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct TableSnapshot {
    entries: Vec<(i32, u32)>,
    size: u32,
    installed_byte: u8,
    callback_installed: bool,
}

fn snapshot_table(port: bool) -> TableSnapshot {
    if port {
        let (entries, installed) = live_support::snapshot();
        TableSnapshot {
            size: entries.len() as u32,
            entries,
            installed_byte: u8::from(installed),
            callback_installed: callback_is_installed(),
        }
    } else {
        TableSnapshot {
            entries: read_all_entries(),
            size: table_size(),
            installed_byte: get_from_memory::<u8>(module_address(GLOBAL_TRIGGER_INSTALLED_RVA)),
            callback_installed: callback_is_installed(),
        }
    }
}

fn vanilla_table_is_untouched() -> bool {
    table_size() == 0 && get_from_memory::<u8>(module_address(GLOBAL_TRIGGER_INSTALLED_RVA)) == 0
}

/// Snapshots both vanilla's and Rust's UI trigger tables, installed flags and click callback, restoring all on drop.
struct UiTriggerStateGuard {
    saved_vanilla_entries: Vec<(i32, u32)>,
    saved_vanilla_installed: u8,
    saved_rust_entries: Vec<(i32, u32)>,
    saved_rust_installed: bool,
    saved_callback_installed: bool,
}

impl UiTriggerStateGuard {
    fn snapshot() -> Self {
        let (saved_rust_entries, saved_rust_installed) = live_support::snapshot();
        Self {
            saved_vanilla_entries: read_all_entries(),
            saved_vanilla_installed: get_from_memory::<u8>(module_address(GLOBAL_TRIGGER_INSTALLED_RVA)),
            saved_rust_entries,
            saved_rust_installed,
            saved_callback_installed: callback_is_installed(),
        }
    }

    fn reset(&self, port: bool, entries: &[(i32, u32)], installed_byte: u8, keep_callback: bool) {
        clear_trigger_table();
        save_to_memory(module_address(GLOBAL_TRIGGER_INSTALLED_RVA), 0u8);
        live_support::clear();
        if !keep_callback {
            remove_callback_if_present();
        }
        if port {
            live_support::restore(entries, installed_byte != 0);
        } else {
            for &(id, value) in entries {
                seed_table_entry(id, value);
            }
            save_to_memory(module_address(GLOBAL_TRIGGER_INSTALLED_RVA), installed_byte);
        }
    }
}

impl Drop for UiTriggerStateGuard {
    fn drop(&mut self) {
        clear_trigger_table();
        for &(id, value) in &self.saved_vanilla_entries {
            seed_table_entry(id, value);
        }
        save_to_memory(module_address(GLOBAL_TRIGGER_INSTALLED_RVA), self.saved_vanilla_installed);
        live_support::restore(&self.saved_rust_entries, self.saved_rust_installed);
        if !self.saved_callback_installed {
            remove_callback_if_present();
        }
    }
}

/// Restores a slice of live UI elements' flags on drop.
struct ElementsFlagsGuard {
    saved: Vec<(u32, u32)>,
}

impl ElementsFlagsGuard {
    fn new(elements: &[u32]) -> Self {
        Self {
            saved: elements
                .iter()
                .map(|&element| (element, get_from_memory::<u32>(element + ELEMENT_FLAGS_OFFSET)))
                .collect(),
        }
    }

    fn restore_now(&self) {
        for &(element, flags) in &self.saved {
            if (flags & ELEMENT_FLAG_GLOBAL_GRAYED) == 0 {
                unsafe {
                    virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(element, ELEMENT_SET_GLOBAL_GRAYED_SLOT)(element, 0);
                }
            }
            save_to_memory(element + ELEMENT_FLAGS_OFFSET, flags);
        }
    }
}

impl Drop for ElementsFlagsGuard {
    fn drop(&mut self) {
        self.restore_now();
    }
}

/// ZTSCENARIOUITRIGGERS_DETOURS_ENABLED: verifies all five `ztscenario::ui_triggers` detours are installed and enabled.
pub(crate) fn run_ztscenariouitriggers_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOUITRIGGERS_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 5 {
        failures.push(format!("expected 5 ui_triggers detours, got {}: {:?}", status.len(), status));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour {name} is not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOUITRIGGERS_CHECK_AND_CLICK_REAL_VS_PORT: compares `checkTriggerEle` (`0x4f052c`) and
/// `ZTScenarioMgrTrigger` (`0x5b0f51`) between real vanilla and port across: callback not installed, unknown id,
/// values 0/1/2/3/6, clicks on tracked and untracked ids, and a full register -> click -> consume cycle.
pub(crate) fn run_ztscenariouitriggers_check_and_click_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOUITRIGGERS_CHECK_AND_CLICK_REAL_VS_PORT";
    let guard = UiTriggerStateGuard::snapshot();
    let mut failures = Vec::new();

    // 1. Callback not installed (byte = 0): installs callback, sets byte = 1, inserts nothing, returns false.
    {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[], 0, false);
            let ret = with_ui_triggers_port(port, || (unsafe { CHECK_TRIGGER_ELE.hooked()(5001) } & 0xff) != 0);
            if port && !vanilla_table_is_untouched() {
                failures.push("callback-not-installed: port modified vanilla table or installed byte".to_string());
            }
            results.push((ret, snapshot_table(port)));
        }
        if results[0] != results[1] {
            failures.push(format!("callback-not-installed mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if results[0].0 || results[0].1.installed_byte != 1 || !results[0].1.callback_installed || !results[0].1.entries.is_empty() {
            failures.push(format!("callback-not-installed did not reach expected branch: {:?}", results[0]));
        }
    }

    // 2. Unknown id with callback installed (byte = 1): inserts (id, 0), returns false.
    {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[(4000, 1)], 1, true);
            let ret = with_ui_triggers_port(port, || (unsafe { CHECK_TRIGGER_ELE.hooked()(5002) } & 0xff) != 0);
            if port && !vanilla_table_is_untouched() {
                failures.push("unknown-id: port modified vanilla table or installed byte".to_string());
            }
            results.push((ret, snapshot_table(port)));
        }
        if results[0] != results[1] {
            failures.push(format!("unknown-id mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if results[0].0 || results[0].1.entries != vec![(4000, 1), (5002, 0)] {
            failures.push(format!("unknown-id did not insert (5002, 0): {:?}", results[0]));
        }
    }

    // 3. Existing 2-bit flag values 0, 1, 2, 3 (verifying bit-1 consume: 2 -> 0, 3 -> 1).
    for (initial, expected_ret, expected_after) in [
        (0u32, false, 0u32),
        (1, false, 1),
        (2, true, 0),
        (3, true, 1),
    ] {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[(5010, initial), (5020, 1)], 1, true);
            let ret = with_ui_triggers_port(port, || (unsafe { CHECK_TRIGGER_ELE.hooked()(5010) } & 0xff) != 0);
            if port && !vanilla_table_is_untouched() {
                failures.push(format!("checkTriggerEle(val={initial}): port modified vanilla table or installed byte"));
            }
            results.push((ret, snapshot_table(port)));
        }
        if results[0] != results[1] {
            failures.push(format!("checkTriggerEle(val={initial}) mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if results[0].0 != expected_ret || results[0].1.entries != vec![(5010, expected_after), (5020, 1)] {
            failures.push(format!("checkTriggerEle(val={initial}) unexpected outcome: {:?}", results[0]));
        }
    }

    // 4. Click callback (`ZTScenarioMgrTrigger`) on untracked id and tracked ids with values 0, 1, 2, 3.
    {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[(6000, 0), (6001, 1), (6002, 2), (6003, 3)], 1, true);
            with_ui_triggers_port(port, || unsafe {
                ZT_SCENARIO_MGR_TRIGGER.hooked()(6999); // untracked -> ignored
                ZT_SCENARIO_MGR_TRIGGER.hooked()(6000); // 0 -> 2
                ZT_SCENARIO_MGR_TRIGGER.hooked()(6001); // 1 -> 3
                ZT_SCENARIO_MGR_TRIGGER.hooked()(6002); // 2 -> 2
                ZT_SCENARIO_MGR_TRIGGER.hooked()(6003); // 3 -> 3
            });
            if port && !vanilla_table_is_untouched() {
                failures.push("ZTScenarioMgrTrigger: port modified vanilla table or installed byte".to_string());
            }
            results.push(snapshot_table(port));
        }
        if results[0] != results[1] {
            failures.push(format!("ZTScenarioMgrTrigger mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if results[0].entries != vec![(6000, 2), (6001, 3), (6002, 2), (6003, 3)] {
            failures.push(format!("ZTScenarioMgrTrigger unexpected table: {:?}", results[0]));
        }
    }

    // 5. Full cycle: register -> click -> consume -> re-check.
    {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[], 1, true);
            let seq = with_ui_triggers_port(port, || unsafe {
                let r0 = (CHECK_TRIGGER_ELE.hooked()(7001) & 0xff) != 0;
                ZT_SCENARIO_MGR_TRIGGER.hooked()(7001);
                let mid = snapshot_table(port);
                let r1 = (CHECK_TRIGGER_ELE.hooked()(7001) & 0xff) != 0;
                let r2 = (CHECK_TRIGGER_ELE.hooked()(7001) & 0xff) != 0;
                (r0, r1, r2, mid, snapshot_table(port))
            });
            if port && !vanilla_table_is_untouched() {
                failures.push("register-click-consume: port modified vanilla table or installed byte".to_string());
            }
            results.push(seq);
        }
        if results[0] != results[1] {
            failures.push(format!("register-click-consume cycle mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if results[0].0 || !results[0].1 || results[0].2 || results[0].3.entries != vec![(7001, 2)] || results[0].4.entries != vec![(7001, 0)] {
            failures.push(format!("register-click-consume cycle unexpected: {:?}", results[0]));
        }
    }

    drop(guard);
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOUITRIGGERS_GRAY_HIDE_REAL_VS_PORT: compares `ZTUI::scenario::grayOutElement` (`0x5a0ddb`) and
/// `ZTUI::scenario::hideElement` (`0x61c1bf`) between real vanilla and port across: missing id, fresh leaf
/// element, already grayed element, already hidden element, and an element already tracked with click bit 1.
pub(crate) fn run_ztscenariouitriggers_gray_hide_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOUITRIGGERS_GRAY_HIDE_REAL_VS_PORT";
    // Pick two live non-radio leaf elements (id >= 1000) so toggling them is safe and never triggers tab switches.
    let candidates: Vec<(i32, u32)> = (1000..0x10000)
        .filter_map(|id| {
            let elem = lookup_ui_element(id);
            if elem == 0 {
                return None;
            }
            let is_radio = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u8>(elem, ELEMENT_IS_RADIO_SLOT)(elem) };
            (is_radio == 0).then_some((id, elem))
        })
        .take(2)
        .collect();
    if candidates.len() < 2 {
        return finish_test(test_name, vec![format!("found only {} non-radio UI elements >= 1000", candidates.len())], failure_log);
    }

    let (id_a, elem_a) = candidates[0];
    let (id_b, elem_b) = candidates[1];
    let guard = UiTriggerStateGuard::snapshot();
    let flags_guard = ElementsFlagsGuard::new(&[elem_a, elem_b]);
    let base_flags_a = get_from_memory::<u32>(elem_a + ELEMENT_FLAGS_OFFSET) & !(ELEMENT_FLAG_GLOBAL_GRAYED | ELEMENT_FLAG_SCENARIO_HIDDEN | 1);
    let base_flags_b = get_from_memory::<u32>(elem_b + ELEMENT_FLAGS_OFFSET) & !(ELEMENT_FLAG_GLOBAL_GRAYED | ELEMENT_FLAG_SCENARIO_HIDDEN | 1);
    let mut failures = Vec::new();

    // 1. Missing element id: both return false, table unchanged.
    {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[], 1, true);
            let (g, h) = with_ui_triggers_port(port, || unsafe {
                (GRAY_OUT_ELEMENT.hooked()(NO_MATCH), HIDE_ELEMENT.hooked()(NO_MATCH))
            });
            if port && !vanilla_table_is_untouched() {
                failures.push("missing-id: port modified vanilla table or installed byte".to_string());
            }
            results.push((g, h, snapshot_table(port)));
        }
        if results[0] != results[1] {
            failures.push(format!("missing-id mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if results[0].0 || results[0].1 || !results[0].2.entries.is_empty() {
            failures.push(format!("missing-id unexpected outcome: {:?}", results[0]));
        }
    }

    // 2. grayOutElement on fresh element, then again when already grayed, plus already-tracked with bit 1 (2 -> 3).
    {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[(id_b, 2)], 1, true);
            save_to_memory(elem_a + ELEMENT_FLAGS_OFFSET, base_flags_a);
            save_to_memory(elem_b + ELEMENT_FLAGS_OFFSET, base_flags_b);
            let out = with_ui_triggers_port(port, || unsafe {
                let first = GRAY_OUT_ELEMENT.hooked()(id_a);
                let flags_after_first = get_from_memory::<u32>(elem_a + ELEMENT_FLAGS_OFFSET);
                let second = GRAY_OUT_ELEMENT.hooked()(id_a); // already grayed -> false
                let flags_after_second = get_from_memory::<u32>(elem_a + ELEMENT_FLAGS_OFFSET);
                let with_click = GRAY_OUT_ELEMENT.hooked()(id_b); // table entry 2 -> 3
                let flags_b = get_from_memory::<u32>(elem_b + ELEMENT_FLAGS_OFFSET);
                (first, second, with_click, flags_after_first, flags_after_second, flags_b, snapshot_table(port))
            });
            if port && !vanilla_table_is_untouched() {
                failures.push("grayOutElement: port modified vanilla table or installed byte".to_string());
            }
            results.push(out);
            flags_guard.restore_now();
        }
        if results[0] != results[1] {
            failures.push(format!("grayOutElement mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if !results[0].0 || results[0].1 || !results[0].2 {
            failures.push(format!("grayOutElement return values unexpected: {:?}", results[0]));
        }
        if (results[0].3 & ELEMENT_FLAG_GLOBAL_GRAYED) == 0 || (results[0].5 & ELEMENT_FLAG_GLOBAL_GRAYED) == 0 {
            failures.push(format!("grayOutElement did not set bit 0x13: flags_a={:#x}, flags_b={:#x}", results[0].3, results[0].5));
        }
        let mut expected_entries = vec![(id_a, 1), (id_b, 3)];
        expected_entries.sort_by_key(|&(id, _)| id);
        if results[0].6.entries != expected_entries {
            failures.push(format!("grayOutElement table mismatch: got {:?}, expected {:?}", results[0].6.entries, expected_entries));
        }
    }

    // 3. hideElement on fresh element, then again when already hidden, plus already-tracked with bit 1 (2 -> 3).
    {
        let mut results = Vec::new();
        for port in [false, true] {
            guard.reset(port, &[(id_b, 2)], 1, true);
            save_to_memory(elem_a + ELEMENT_FLAGS_OFFSET, base_flags_a);
            save_to_memory(elem_b + ELEMENT_FLAGS_OFFSET, base_flags_b);
            let out = with_ui_triggers_port(port, || unsafe {
                let first = HIDE_ELEMENT.hooked()(id_a);
                let flags_after_first = get_from_memory::<u32>(elem_a + ELEMENT_FLAGS_OFFSET);
                let second = HIDE_ELEMENT.hooked()(id_a); // already scenario-hidden (mask 0x10) -> false
                let flags_after_second = get_from_memory::<u32>(elem_a + ELEMENT_FLAGS_OFFSET);
                let with_click = HIDE_ELEMENT.hooked()(id_b); // table entry 2 -> 3
                let flags_b = get_from_memory::<u32>(elem_b + ELEMENT_FLAGS_OFFSET);
                (first, second, with_click, flags_after_first, flags_after_second, flags_b, snapshot_table(port))
            });
            if port && !vanilla_table_is_untouched() {
                failures.push("hideElement: port modified vanilla table or installed byte".to_string());
            }
            results.push(out);
            flags_guard.restore_now();
        }
        if results[0] != results[1] {
            failures.push(format!("hideElement mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if !results[0].0 || results[0].1 || !results[0].2 {
            failures.push(format!("hideElement return values unexpected: {:?}", results[0]));
        }
        if (results[0].3 & ELEMENT_FLAG_SCENARIO_HIDDEN) == 0 || (results[0].5 & ELEMENT_FLAG_SCENARIO_HIDDEN) == 0 {
            failures.push(format!("hideElement did not set mask 0x10: flags_a={:#x}, flags_b={:#x}", results[0].3, results[0].5));
        }
        let mut expected_entries = vec![(id_a, 1), (id_b, 3)];
        expected_entries.sort_by_key(|&(id, _)| id);
        if results[0].6.entries != expected_entries {
            failures.push(format!("hideElement table mismatch: got {:?}, expected {:?}", results[0].6.entries, expected_entries));
        }
    }

    drop(flags_guard);
    drop(guard);
    finish_test(test_name, failures, failure_log)
}

/// Self-contained fake `UIButton` + `UIRadioSet` harness for `handleEleDisable` (`0x5a0ec8`).
mod radio_fixture {
    use std::cell::RefCell;

    use super::{BUTTON_RADIO_SET_OFFSET, ELEMENT_FLAGS_OFFSET, RADIO_SET_LIST_OFFSET, RADIO_SET_SELECTED_OFFSET};
    use crate::util::{get_from_memory, save_to_memory};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum CallbackEvent {
        SelectA(u32),
        DeselectA(u32),
        SelectB(u32),
        DeselectB(u32),
    }

    thread_local! {
        static EVENTS: RefCell<Vec<CallbackEvent>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn clear_events() {
        EVENTS.with(|e| e.borrow_mut().clear());
    }

    pub(super) fn take_events() -> Vec<CallbackEvent> {
        EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
    }

    unsafe extern "thiscall" fn is_radio_true(_this: u32) -> u8 {
        1
    }

    unsafe extern "thiscall" fn is_radio_false(_this: u32) -> u8 {
        0
    }

    unsafe extern "thiscall" fn on_select_a(this: u32) {
        EVENTS.with(|e| e.borrow_mut().push(CallbackEvent::SelectA(this)));
    }

    unsafe extern "thiscall" fn on_deselect_a(this: u32) {
        EVENTS.with(|e| e.borrow_mut().push(CallbackEvent::DeselectA(this)));
    }

    unsafe extern "thiscall" fn on_select_b(this: u32) {
        EVENTS.with(|e| e.borrow_mut().push(CallbackEvent::SelectB(this)));
    }

    unsafe extern "thiscall" fn on_deselect_b(this: u32) {
        EVENTS.with(|e| e.borrow_mut().push(CallbackEvent::DeselectB(this)));
    }

    fn build_vtable(is_radio: bool) -> Box<[u32; 0x30]> {
        let mut vt = Box::new([0u32; 0x30]);
        vt[0x1c / 4] = if is_radio {
            is_radio_true as *const () as usize as u32
        } else {
            is_radio_false as *const () as usize as u32
        };
        vt[0x50 / 4] = on_select_a as *const () as usize as u32;
        vt[0x54 / 4] = on_deselect_a as *const () as usize as u32;
        vt[0xa4 / 4] = on_select_b as *const () as usize as u32;
        vt[0xa8 / 4] = on_deselect_b as *const () as usize as u32;
        vt
    }

    #[repr(C)]
    pub(super) struct ListNode {
        pub next: u32,
        pub prev: u32,
        pub value: u32,
    }

    pub(super) struct RadioHarness {
        _vt_radio: Box<[u32; 0x30]>,
        _vt_non_radio: Box<[u32; 0x30]>,
        radio_set: Box<[u32; 0x40]>,
        sentinel: Box<ListNode>,
        node_a: Box<ListNode>,
        node_b: Box<ListNode>,
        btn_a: Box<[u32; 0x100]>,
        btn_b: Box<[u32; 0x100]>,
    }

    impl RadioHarness {
        pub(super) fn new() -> Self {
            let vt_radio = build_vtable(true);
            let vt_non_radio = build_vtable(false);
            let mut radio_set = Box::new([0u32; 0x40]);
            let mut sentinel = Box::new(ListNode { next: 0, prev: 0, value: 0 });
            let mut node_a = Box::new(ListNode { next: 0, prev: 0, value: 0 });
            let mut node_b = Box::new(ListNode { next: 0, prev: 0, value: 0 });
            let btn_a = Box::new([0u32; 0x100]);
            let btn_b = Box::new([0u32; 0x100]);

            let s_ptr = &mut *sentinel as *mut ListNode as u32;
            let na_ptr = &mut *node_a as *mut ListNode as u32;
            let nb_ptr = &mut *node_b as *mut ListNode as u32;
            let ba_ptr = btn_a.as_ptr() as u32;
            let bb_ptr = btn_b.as_ptr() as u32;

            // Circular doubly-linked list: sentinel <-> node_a(btn_a) <-> node_b(btn_b) <-> sentinel
            sentinel.next = na_ptr;
            sentinel.prev = nb_ptr;
            node_a.next = nb_ptr;
            node_a.prev = s_ptr;
            node_a.value = ba_ptr;
            node_b.next = s_ptr;
            node_b.prev = na_ptr;
            node_b.value = bb_ptr;

            radio_set[RADIO_SET_LIST_OFFSET as usize / 4] = s_ptr;

            Self {
                _vt_radio: vt_radio,
                _vt_non_radio: vt_non_radio,
                radio_set,
                sentinel,
                node_a,
                node_b,
                btn_a,
                btn_b,
            }
        }

        pub(super) fn btn_a(&self) -> u32 {
            self.btn_a.as_ptr() as u32
        }

        pub(super) fn btn_b(&self) -> u32 {
            self.btn_b.as_ptr() as u32
        }

        pub(super) fn radio_set(&self) -> u32 {
            self.radio_set.as_ptr() as u32
        }

        pub(super) fn configure(
            &mut self,
            a_is_radio: bool,
            a_flags: u32,
            a_has_set: bool,
            b_flags: u32,
            selected: u32,
        ) {
            let vt_a = if a_is_radio { self._vt_radio.as_ptr() as u32 } else { self._vt_non_radio.as_ptr() as u32 };
            let vt_b = self._vt_radio.as_ptr() as u32;
            let set_ptr = self.radio_set();
            let a_ptr = self.btn_a();
            let b_ptr = self.btn_b();

            save_to_memory(a_ptr, vt_a);
            save_to_memory(a_ptr + ELEMENT_FLAGS_OFFSET, a_flags);
            save_to_memory(a_ptr + BUTTON_RADIO_SET_OFFSET, if a_has_set { set_ptr } else { 0 });

            save_to_memory(b_ptr, vt_b);
            save_to_memory(b_ptr + ELEMENT_FLAGS_OFFSET, b_flags);
            save_to_memory(b_ptr + BUTTON_RADIO_SET_OFFSET, set_ptr);

            save_to_memory(set_ptr + RADIO_SET_SELECTED_OFFSET, selected);
            // Keep sentinel / nodes live and linked.
            let _ = (&self.sentinel, &self.node_a, &self.node_b);
        }

        pub(super) fn selected(&self) -> u32 {
            get_from_memory::<u32>(self.radio_set() + RADIO_SET_SELECTED_OFFSET)
        }
    }
}

/// ZTSCENARIOUITRIGGERS_HANDLE_ELE_DISABLE_REAL_VS_PORT: compares `handleEleDisable` (`0x5a0ec8`) between real
/// vanilla and port over every branch: non-radio element, hidden radio button (bit 0 set), null radio set,
/// unselected radio button, selected radio button with valid replacement sibling (invoking `selectButton`,
/// `+0x50` and `+0xa4`), selected radio button with no valid replacement (clearing selection to null), and a
/// port-only null-pointer safety check.
pub(crate) fn run_ztscenariouitriggers_handle_ele_disable_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOUITRIGGERS_HANDLE_ELE_DISABLE_REAL_VS_PORT";
    let mut harness = radio_fixture::RadioHarness::new();
    let btn_a = harness.btn_a();
    let btn_b = harness.btn_b();
    let mut failures = Vec::new();

    // Cases: (label, a_is_radio, a_flags, a_has_set, b_flags, initial_selected, expected_selected, expect_events_nonempty)
    // Note: validateSelectedButton checks bit 1 (0x02) = disabled; when btn_a has 0x02 set and btn_b has 0,
    // btn_b is chosen as the replacement. When both have 0x02 set, no replacement exists -> selection cleared to 0.
    let cases = [
        ("non-radio", false, 0x02, true, 0x00, btn_a, btn_a, false),
        ("hidden-bit0-set", true, 0x03, true, 0x00, btn_a, btn_a, false),
        ("no-radio-set", true, 0x02, false, 0x00, btn_a, btn_a, false),
        ("not-selected", true, 0x02, true, 0x00, btn_b, btn_b, false),
        ("selected-with-replacement", true, 0x02, true, 0x00, btn_a, btn_b, true),
        ("selected-no-replacement", true, 0x02, true, 0x02, btn_a, 0, true),
    ];

    for (label, a_is_radio, a_flags, a_has_set, b_flags, initial_sel, expected_sel, expect_events) in cases {
        let mut results = Vec::new();
        for port in [false, true] {
            harness.configure(a_is_radio, a_flags, a_has_set, b_flags, initial_sel);
            radio_fixture::clear_events();
            with_ui_triggers_port(port, || unsafe {
                HANDLE_ELE_DISABLE.hooked()(btn_a as *const u32);
            });
            results.push((harness.selected(), radio_fixture::take_events()));
        }
        if results[0] != results[1] {
            failures.push(format!("handleEleDisable({label}) mismatch: vanilla={:?}, port={:?}", results[0], results[1]));
        }
        if results[0].0 != expected_sel {
            failures.push(format!("handleEleDisable({label}): expected selected {expected_sel:#x}, got {:#x}", results[0].0));
        }
        if expect_events && results[0].1.is_empty() {
            failures.push(format!("handleEleDisable({label}): expected vtable callbacks to fire, got none"));
        }
        if !expect_events && !results[0].1.is_empty() {
            failures.push(format!("handleEleDisable({label}): expected no callbacks, got {:?}", results[0].1));
        }
    }

    // Port-only null safety check (vanilla dereferences null unchecked, so never call vanilla with null).
    with_ui_triggers_port(true, || unsafe {
        HANDLE_ELE_DISABLE.hooked()(std::ptr::null());
    });

    finish_test(test_name, failures, failure_log)
}
