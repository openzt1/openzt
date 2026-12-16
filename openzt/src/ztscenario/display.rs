//! What the scenario objectives panel shows: the text and icon of each goal, `displayGoal`, and the three `ZTScenarioGoal`
//! statics that set the panel up and tear it down.
//!
//! `BFScenarioGoal`'s `getText` (slot `+0x14`) and `getIconName` (slot `+0x18`) answer `char*`s that live inside the goal (a
//! simple goal's text string, a timer's text and icon strings) or in the shared Rust-owned icon table: four interned
//! C-string pointers (`[desc] iconp`, `iconc`, `iconf`, and `iconc` again) that [`set_icons`] reads from the scenario's
//! config, indexed by a goal's state (`0..=3`, with out-of-range states answering null). Vanilla's 4-word table at
//! `0x63e3c0` is only referenced by `setIcons` and the simple/complex `getIconName` implementations (all detoured here),
//! so vanilla's copy is left unused. `displayGoal` (slot `+0x1c`) adds one listbox row per visible goal; a group forwards
//! the call to its children.
//!
//! | Class | `getText` | `getIconName` | `displayGoal` |
//! |---|---|---|---|
//! | `ZTScenarioSimpleGoal` | its text, or null when hidden | icon table, by state | one row when there is text |
//! | `ZTScenarioTimer` | its text (`0x4f0484`, 4 bytes) | its icon (`0x4f0488`, 4 bytes) | the simple goal's body (`0x4f042c`, shared) |
//! | `ZTScenarioComplexGoal`/`ChainGoal` | the first unfinished child's | icon table, by state | every child's |
//!
//! The timer's `getText` and `getIconName` are four bytes each with live code on both sides, too short for a detour, so they
//! stay vanilla; nothing here reads them except through the vtable.
//!
//! The statics:
//!
//! - [`set_icons`] (`0x58e0c0`) fills the icon table from `[desc]`.
//! - [`restore_ui`] (`0x592ea4`) undoes what the UI triggers recorded in the table at `0x63e360` (`map<elementId, flags>`, filled by
//!   the vanilla gray-out and hide helpers): every recorded element that was changed is re-enabled and unhidden, the table is
//!   emptied, the global trigger the scenario installed is removed and the persistent text and animal "can sell" flag are
//!   restored.
//! - [`multi_trigger`] (`0x591375`) fires the trigger of every goal section in a config list, each on a temporary goal.
//!
//! A group's child can be null (the factory could not build it); like the group's other methods these skip a null child where
//! vanilla would dereference it.

use std::{
    collections::HashSet,
    ffi::{c_char, c_void, CStr},
    sync::{LazyLock, Mutex},
};

use openzt_detour::generated::{
    bfconfigfile::{GET_STRING, GET_STRING_LIST},
    bfuimgr::{GET_ELEMENT_0, HIDE_PERSISTENT_TEXT},
    uicallbackmgr::REMOVE_GLOBAL_TRIGGER,
    uilistbox::ADD_STRING_2,
    ztscenariogoal::{MULTI_TRIGGER, RESTORE_UI, SET_ICONS},
    ztscenariosimplegoal::TRIGGER,
    ztui_animalinfo::SET_CAN_SELL,
};

use super::{
    goals::{construct_simple, destroy_simple, group_offsets, simple_offsets, SIMPLE_GOAL_SIZE},
    manager::{clear_tree, node_offsets, tree_next},
    state::{call_get_state, vector_entry, vector_len},
};
use crate::{
    globals::get_module_base,
    pool_vec::PoolVec,
    util::{get_from_memory, save_to_memory, virtual_method},
};

/// `GLOBAL_BFUIMgr`, an object, as an RVA.
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
/// The tree of element ids the UI triggers changed (`map<int, uint>`: head pointer, then count), as an RVA.
const CHANGED_ELEMENTS_RVA: u32 = 0x0063_e360 - 0x40_0000;
/// Whether the scenario installed a global UI trigger (a byte), as an RVA.
const GLOBAL_TRIGGER_INSTALLED_RVA: u32 = 0x0063_e370 - 0x40_0000;
/// `UICallbackMgr`, an object, as an RVA, and the trigger function the scenario installs.
const CALLBACK_MGR_RVA: u32 = 0x0063_9190 - 0x40_0000;
const GLOBAL_TRIGGER_FUNCTION: u32 = 0x005b_0f51;

/// Pointer variables holding the config section and key names `set_icons` reads.
mod names {
    pub const DESC: u32 = 0x0063_f708;
    pub const ICON_PENDING: u32 = 0x0063_f70c;
    pub const ICON_COMPLETE: u32 = 0x0063_f718;
    pub const ICON_FAILED: u32 = 0x0063_f724;
}

/// Node fields of the changed-elements tree (links as in every tree here, then the key and the value).
mod changed_offsets {
    pub const ELEMENT_ID: u32 = 0x10;
    pub const CHANGED: u32 = 0x14;
}

/// A UI element's flags word, and the mask `hideElement` (`0x61c1bf`) sets to mark an element as hidden by the scenario
/// (not the grayed flag, which is bit `0x13` and is cleared via `ELEMENT_ENABLE_SLOT`).
const ELEMENT_FLAGS: u32 = 0x7c;
const ELEMENT_FLAG_SCENARIO_HIDDEN: u32 = 0x10;
/// `UIElement`'s `setGlobalGrayed` vtable slot, which `restoreUI` calls with 0 on every changed element.
const ELEMENT_ENABLE_SLOT: u32 = 0x70;

/// `BFScenarioGoal`'s vtable slots, as byte offsets.
mod slot {
    pub const GET_TEXT: u32 = 0x14;
    pub const GET_ICON_NAME: u32 = 0x18;
}

/// The row colour (`0xff00ff`, magenta) every goal row is added with.
const ROW_COLOR: u32 = 0x00ff_00ff;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn pointer_global(address: u32) -> u32 {
    get_from_memory::<u32>(module_address(address - 0x40_0000))
}

fn ui_mgr() -> u32 {
    module_address(GLOBAL_BFUIMGR_RVA)
}

/// Rust-owned replacement for vanilla's 4-word icon table at `0x63e3c0`.
///
/// Strings are interned so raw `char*` pointers returned by `getIconName` remain valid even after a later `setIcons` call
/// replaces or clears the table.
struct IconTable {
    /// Pending (`0`), complete (`1`), failed (`2`), and timed out (`3`, repeating complete).
    slots: [Option<&'static CStr>; 4],
    interned: HashSet<&'static CStr>,
}

impl IconTable {
    fn new() -> Self {
        Self { slots: [None; 4], interned: HashSet::new() }
    }

    fn intern(&mut self, name: &CStr) -> &'static CStr {
        if let Some(&existing) = self.interned.get(name) {
            return existing;
        }
        let leaked: &'static CStr = Box::leak(name.to_owned().into_boxed_c_str());
        self.interned.insert(leaked);
        leaked
    }

    fn set_from_cstrs(&mut self, pending: Option<&CStr>, complete: Option<&CStr>, failed: Option<&CStr>) {
        let mut next = [None; 4];
        for (slot, name) in next.iter_mut().take(3).zip([pending, complete, failed]) {
            if let Some(c_str) = name {
                *slot = Some(self.intern(c_str));
            }
        }
        next[3] = next[1];
        self.slots = next;
    }

    fn pointer_for_state(&self, state: i32) -> u32 {
        let Ok(index) = usize::try_from(state) else {
            return 0;
        };
        self.slots
            .get(index)
            .and_then(|slot| *slot)
            .map_or(0, |name| name.as_ptr() as u32)
    }
}

static ICON_TABLE: LazyLock<Mutex<IconTable>> = LazyLock::new(|| Mutex::new(IconTable::new()));

/// The icon table's entry for `state` (`0..=3`), or null for a missing key or out-of-range state.
///
/// Vanilla indexes the 4-word table at `0x63e3c0` without a bounds check; the port safely returns null outside `0..=3`.
pub(crate) fn icon_for_state(state: i32) -> u32 {
    ICON_TABLE.lock().unwrap_or_else(|e| e.into_inner()).pointer_for_state(state)
}

unsafe fn call_get_text(goal: u32) -> u32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(goal, slot::GET_TEXT)(goal) }
}

unsafe fn call_get_icon_name(goal: u32) -> u32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(goal, slot::GET_ICON_NAME)(goal) }
}

/// `ZTScenarioSimpleGoal::getText` (`0x4f041e`): the goal's text, or null for a hidden goal.
pub(crate) fn simple_get_text(this: u32) -> u32 {
    if get_from_memory::<i32>(this + simple_offsets::HIDDEN) != 0 {
        0
    } else {
        get_from_memory::<u32>(this + simple_offsets::TEXT)
    }
}

/// `ZTScenarioSimpleGoal::getIconName` (`0x4f048c`): the icon table's entry for the goal's state.
pub(crate) fn simple_get_icon_name(this: u32) -> u32 {
    icon_for_state(get_from_memory::<i32>(this + simple_offsets::STATE))
}

/// `ZTScenarioComplexGoal::getText` (`0x61ba16`): the text of the first child that is still pending, or null.
pub(crate) unsafe fn group_get_text(this: u32) -> u32 {
    for index in 0..vector_len(this + group_offsets::CHILDREN) {
        let child = vector_entry(this + group_offsets::CHILDREN, index);
        if child != 0 && unsafe { call_get_state(child) } == 0 {
            return unsafe { call_get_text(child) };
        }
    }
    0
}

/// `ZTScenarioComplexGoal::getIconName` (`0x61ba57`): the icon table's entry for the group's state.
pub(crate) fn group_get_icon_name(this: u32) -> u32 {
    icon_for_state(get_from_memory::<i32>(this + group_offsets::STATE))
}

/// `ZTScenarioSimpleGoal::displayGoal` and `ZTScenarioTimer::displayGoal` (`0x4f042c`, one folded body): adds a row with the
/// goal's text and icon to `list` when there is a list and the goal has text.
pub(crate) unsafe fn leaf_display_goal(this: u32, list: u32) {
    if list == 0 || unsafe { call_get_text(this) } == 0 {
        return;
    }
    let icon = unsafe { call_get_icon_name(this) };
    let text = unsafe { call_get_text(this) };
    unsafe {
        ADD_STRING_2.hooked()(
            list as *const u32,
            text as *const i8,
            icon as *const i8,
            0,
            0,
            -1,
            0,
            1,
            ROW_COLOR,
            0,
        );
    }
}

/// `ZTScenarioComplexGoal::displayGoal` (`0x4f0016`): every child shows itself.
pub(crate) unsafe fn group_display_goal(this: u32, list: u32) {
    for index in 0..vector_len(this + group_offsets::CHILDREN) {
        let child = vector_entry(this + group_offsets::CHILDREN, index);
        if child != 0 {
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(child, 0x1c)(child, list) };
        }
    }
}

/// `ZTScenarioGoal::setIcons(config)` (`0x58e0c0`): the icon table is cleared, then `[desc] iconp`, `iconc` and `iconf` fill the
/// first three entries (a missing key leaves null) and the fourth repeats `iconc`.
pub(crate) unsafe fn set_icons(config: u32) {
    let mut raw = [0u32; 3];
    for (slot, key) in raw.iter_mut().zip([names::ICON_PENDING, names::ICON_COMPLETE, names::ICON_FAILED]) {
        unsafe {
            GET_STRING.hooked()(
                config as *const u32,
                pointer_global(names::DESC) as *const u32,
                pointer_global(key) as *const u32,
                slot as *mut u32 as *const u32,
            );
        }
    }
    let to_cstr = |ptr: u32| (ptr != 0).then(|| unsafe { CStr::from_ptr(ptr as *const c_char) });
    ICON_TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_from_cstrs(to_cstr(raw[0]), to_cstr(raw[1]), to_cstr(raw[2]));
}

/// `ZTScenarioGoal::restoreUI()` (`0x592ea4`): see the module doc.
pub(crate) unsafe fn restore_ui() {
    let tree = module_address(CHANGED_ELEMENTS_RVA);
    let ui = ui_mgr();
    let mut node = get_from_memory::<u32>(get_from_memory::<u32>(tree) + node_offsets::LEFT);
    while node != get_from_memory::<u32>(tree) {
        let element = unsafe { GET_ELEMENT_0.hooked()(ui as *const u32, get_from_memory::<i32>(node + changed_offsets::ELEMENT_ID)) } as u32;
        if element != 0 && get_from_memory::<u32>(node + changed_offsets::CHANGED) & 1 != 0 {
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(element, ELEMENT_ENABLE_SLOT)(element, 0) };
            save_to_memory(element + ELEMENT_FLAGS, get_from_memory::<u32>(element + ELEMENT_FLAGS) & !ELEMENT_FLAG_SCENARIO_HIDDEN);
        }
        node = tree_next(node);
    }
    unsafe { clear_tree(tree, 4, CHANGED_ELEMENTS_ERASE_SUBTREE) };

    let installed = module_address(GLOBAL_TRIGGER_INSTALLED_RVA);
    if get_from_memory::<u8>(installed) != 0 {
        unsafe { REMOVE_GLOBAL_TRIGGER.hooked()(module_address(CALLBACK_MGR_RVA) as *const u32, GLOBAL_TRIGGER_FUNCTION as *const c_void) };
        save_to_memory(installed, 0u8);
    }
    unsafe {
        HIDE_PERSISTENT_TEXT.hooked()(ui as *const u32, 1);
        SET_CAN_SELL.hooked()(1);
    }
}

/// The recursive node free of the changed-elements tree (`msvc_std::tree24::_Erase`, `thiscall(tree, root)`).
const CHANGED_ELEMENTS_ERASE_SUBTREE: u32 = 0x0040_2561;

/// `ZTScenarioGoal::multiTrigger(config, section, key)` (`0x591375`): for every entry of the `key` list in `section`, builds a goal
/// that reads only its trigger keys from that entry's section and fires it as a live change.
pub(crate) unsafe fn multi_trigger(config: u32, section: u32, key: u32) {
    let mut entries = PoolVec::sized(4);
    unsafe { GET_STRING_LIST.hooked()(config as *const u32, entries.out_pointer() as *mut u32, section as *const i8, key as *const i8) };
    let [begin, end, _] = entries.words();
    for index in 0..(end.wrapping_sub(begin) as i32 >> 2).max(0) as u32 {
        let mut goal = [0u32; SIMPLE_GOAL_SIZE as usize / 4];
        let this = goal.as_mut_ptr() as u32;
        unsafe {
            construct_simple(this, config, get_from_memory::<u32>(begin + index * 4), true);
            TRIGGER.hooked()(this as *const u32, false);
            destroy_simple(this, 0);
        }
    }
}

mod display_detours {
    use openzt_detour::generated::{
        ztscenariocomplexgoal::{DISPLAY_GOAL as COMPLEX_DISPLAY_GOAL, GET_ICON_NAME as COMPLEX_GET_ICON_NAME, GET_TEXT as COMPLEX_GET_TEXT},
        ztscenariosimplegoal::{GET_ICON_NAME as SIMPLE_GET_ICON_NAME, GET_TEXT as SIMPLE_GET_TEXT},
        ztscenariotimer::DISPLAY_GOAL as LEAF_DISPLAY_GOAL,
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(SIMPLE_GET_TEXT)]
        unsafe extern "thiscall" fn simple_get_text_detour(this: *const u32) -> u32 {
            simple_get_text(this as u32)
        }

        #[detour(SIMPLE_GET_ICON_NAME)]
        unsafe extern "thiscall" fn simple_get_icon_name_detour(this: *const u32) -> u32 {
            simple_get_icon_name(this as u32)
        }

        #[detour(COMPLEX_GET_TEXT)]
        unsafe extern "thiscall" fn complex_get_text_detour(this: *const u32) -> u32 {
            unsafe { group_get_text(this as u32) }
        }

        #[detour(COMPLEX_GET_ICON_NAME)]
        unsafe extern "thiscall" fn complex_get_icon_name_detour(this: *const u32) -> u32 {
            group_get_icon_name(this as u32)
        }

        #[detour(COMPLEX_DISPLAY_GOAL)]
        unsafe extern "thiscall" fn complex_display_goal_detour(this: *const u32, list: *const u32) {
            unsafe { group_display_goal(this as u32, list as u32) }
        }

        #[detour(LEAF_DISPLAY_GOAL)]
        unsafe extern "thiscall" fn leaf_display_goal_detour(this: *const u32, list: *const u32) {
            unsafe { leaf_display_goal(this as u32, list as u32) }
        }

        #[detour(SET_ICONS)]
        unsafe extern "cdecl" fn set_icons_detour(config: *const c_void) {
            unsafe { set_icons(config as u32) }
        }

        #[detour(RESTORE_UI)]
        unsafe extern "stdcall" fn restore_ui_detour() {
            unsafe { restore_ui() }
        }

        #[detour(MULTI_TRIGGER)]
        unsafe extern "cdecl" fn multi_trigger_detour(config: *const c_void, section: *const i8, key: *const i8) {
            unsafe { multi_trigger(config as u32, section as u32, key as u32) }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise scenario display detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    display_detours::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::ffi::CStr;

    use super::ICON_TABLE;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::display_detours::detour_status()
    }

    pub(crate) fn snapshot_icons() -> [Option<&'static CStr>; 4] {
        ICON_TABLE.lock().unwrap_or_else(|e| e.into_inner()).slots
    }

    pub(crate) fn restore_icons(slots: [Option<&'static CStr>; 4]) {
        ICON_TABLE.lock().unwrap_or_else(|e| e.into_inner()).slots = slots;
    }

    pub(crate) fn set_test_icons(names: [Option<&CStr>; 4]) {
        let mut table = ICON_TABLE.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = [None; 4];
        for (slot, name) in next.iter_mut().zip(names) {
            if let Some(c_str) = name {
                *slot = Some(table.intern(c_str));
            }
        }
        table.slots = next;
    }

    pub(crate) fn icon_table_pointers() -> [u32; 4] {
        snapshot_icons().map(|slot| slot.map_or(0, |name| name.as_ptr() as u32))
    }

    pub(crate) struct IconTableGuard {
        saved: [Option<&'static CStr>; 4],
    }

    impl IconTableGuard {
        pub(crate) fn new() -> Self {
            Self { saved: snapshot_icons() }
        }
    }

    impl Drop for IconTableGuard {
        fn drop(&mut self) {
            restore_icons(self.saved);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::{c_char, CStr};

    use super::IconTable;

    #[test]
    fn icon_table_defaults_and_bounds() {
        let table = IconTable::new();
        for state in [-100, -1, 0, 1, 2, 3, 4, 100, i32::MIN, i32::MAX] {
            assert_eq!(table.pointer_for_state(state), 0);
        }
    }

    #[test]
    fn icon_table_repeats_complete_and_preserves_pointers_across_updates() {
        let mut table = IconTable::new();
        table.set_from_cstrs(Some(c"pend"), Some(c"comp"), Some(c"fail"));

        let p0 = table.pointer_for_state(0);
        let p1 = table.pointer_for_state(1);
        let p2 = table.pointer_for_state(2);
        let p3 = table.pointer_for_state(3);
        assert_ne!(p0, 0);
        assert_ne!(p1, 0);
        assert_ne!(p2, 0);
        assert_eq!(p3, p1);
        assert_eq!(table.pointer_for_state(-1), 0);
        assert_eq!(table.pointer_for_state(4), 0);

        // Overwrite with empty/missing keys and verify prior pointers stay valid.
        table.set_from_cstrs(Some(c""), None, None);
        assert_ne!(table.pointer_for_state(0), 0);
        assert_eq!(unsafe { CStr::from_ptr(table.pointer_for_state(0) as *const c_char) }, c"");
        assert_eq!(table.pointer_for_state(1), 0);
        assert_eq!(table.pointer_for_state(2), 0);
        assert_eq!(table.pointer_for_state(3), 0);

        assert_eq!(unsafe { CStr::from_ptr(p0 as *const c_char) }, c"pend");
        assert_eq!(unsafe { CStr::from_ptr(p1 as *const c_char) }, c"comp");
        assert_eq!(unsafe { CStr::from_ptr(p2 as *const c_char) }, c"fail");

        // Re-interning the same string reuses the exact same pointer.
        table.set_from_cstrs(Some(c"pend"), Some(c"comp"), Some(c"fail"));
        assert_eq!(table.pointer_for_state(0), p0);
        assert_eq!(table.pointer_for_state(1), p1);
        assert_eq!(table.pointer_for_state(2), p2);
        assert_eq!(table.pointer_for_state(3), p1);
    }
}
