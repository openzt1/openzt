//! Compares the UI functions in `openzt/src/ui_leaves.rs` against vanilla. Each case runs three poles from the same
//! starting memory: vanilla's own body through `.vanilla()`, the Rust function called directly, and the address through
//! `.hooked()` (the detour glue). `enable`, `disable`, `UIListBoxItem::disable` and `validateSelectedButton` reach
//! `dirty` and `std::find` through their detours on every pole, so those two also have cases of their own.
//!
//! - `UI_LEAVES_DETOURS_ENABLED`: every detour is installed.
//! - `UI_LEAVES_FIXTURE`: fake elements with parent chains, list boxes, list box items and their text parts, a callback
//!   manager, radio sets and a UI manager's persistent text.
//! - `UI_LEAVES_LIVE`: the live UI's elements (flag changes on each element and its ancestors), list boxes and their row
//!   texts, and radio sets (selecting the button already selected).
//!
//! Hiding and deselecting draw through vtable slots, so the fixture records those calls and the live test only asserts
//! control state.

use std::cell::UnsafeCell;
use std::collections::BTreeSet;
use std::ffi::c_void;
use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::{
    bfuimgr::HIDE_PERSISTENT_TEXT,
    uicallbackmgr::{ADD_GLOBAL_TRIGGER, REMOVE_GLOBAL_TRIGGER},
    uielement::{DIRTY, DISABLE, ENABLE, SET_FLAG},
    uilistbox::{GET_ITEM, GET_ITEM_STRING},
    uilistboxitem::{DISABLE as LIST_BOX_ITEM_DISABLE, GET_STRING},
    uiradioset::{SELECT_BUTTON, VALIDATE_SELECTED_BUTTON},
    ztui_multianimal::FORCE_UPDATE,
};

use super::std_containers::{prime, Allocator, Pole, Rng, POLES};
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::finish_test;
use crate::ui_leaves::{self, live_support, FIND_LIST4};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};
use crate::vanilla_string::{self, VanillaString};

const MAX_FAILURES: usize = 40;
const BFUIMGR_RVA: u32 = 0x0023_8de0;
/// `BFUIMgr` list of root elements, and `UILayout`'s list of children.
const BFUIMGR_ROOTS: u32 = 0x30;
const LAYOUT_CHILDREN: u32 = 0xb8;
/// `UILayout`'s override of the find-by-id slot, which marks an element as having children.
const LAYOUT_FIND: u32 = 0x0040_7625;
const FIND_SLOT: u32 = 0xb4;
const PARENT: u32 = 0x74;
const FLAGS: u32 = 0x7c;
const LIST_BOX_ITEMS: u32 = 0x3c0;
const ITEM_OWNER: u32 = 0x4;
const ITEM_DISABLED: u32 = 0x19;
const ITEM_PARTS: u32 = 0x20;
const PART_DISABLED: u32 = 0x29;
const MGR_TRIGGERS: u32 = 0x74;
const RADIO_SET_BUTTONS: u32 = 0xb8;
const BUTTON_RADIO_SET: u32 = 0x374;
const IS_RADIO_BUTTON_SLOT: u32 = 0x1c;
const ENABLE_SLOT: u32 = 0x68;
const LIST_BOX_VTABLE: u32 = 0x0063_0ea4;
const FLAG_PATTERNS: [u32; 9] = [0, 1, 2, 3, 0x10, 0x80, 0x8_0000, 0x8_0082, u32::MAX];

pub(crate) fn run_ui_leaves_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_LEAVES_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let failures = if disabled.is_empty() { Vec::new() } else { vec![format!("detours not enabled: {disabled:?}")] };
    finish_test(test_name, failures, failure_log)
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, outcomes: &[T; 3]) {
    if failures.len() >= MAX_FAILURES {
        return;
    }
    if outcomes[0] != outcomes[1] {
        failures.push(format!("{label}: vanilla={:?} port={:?}", outcomes[0], outcomes[1]));
    } else if outcomes[0] != outcomes[2] {
        failures.push(format!("{label}: vanilla={:?} hooked={:?}", outcomes[0], outcomes[2]));
    }
}

fn poles<T>(mut run: impl FnMut(Pole) -> T) -> [T; 3] {
    POLES.map(&mut run)
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn set_flag(pole: Pole, element: u32, mask: u32, value: i8) {
    match pole {
        Pole::Vanilla => unsafe { SET_FLAG.vanilla()(element as *const u32, mask, value) },
        Pole::Port => ui_leaves::set_element_flag(element, mask, value),
        Pole::Hooked => unsafe { SET_FLAG.hooked()(element as *const u32, mask, value) },
    }
}

#[derive(Clone, Copy, Debug)]
enum Redraw {
    Dirty,
    Enable,
    Disable,
}

fn redraw(pole: Pole, operation: Redraw, element: u32) {
    let this = element as *const u32;
    unsafe {
        match (operation, pole) {
            (Redraw::Dirty, Pole::Vanilla) => DIRTY.vanilla()(this),
            (Redraw::Dirty, Pole::Port) => ui_leaves::dirty_element(element),
            (Redraw::Dirty, Pole::Hooked) => DIRTY.hooked()(this),
            (Redraw::Enable, Pole::Vanilla) => ENABLE.vanilla()(this),
            (Redraw::Enable, Pole::Port) => ui_leaves::enable_element(element),
            (Redraw::Enable, Pole::Hooked) => ENABLE.hooked()(this),
            (Redraw::Disable, Pole::Vanilla) => DISABLE.vanilla()(this),
            (Redraw::Disable, Pole::Port) => ui_leaves::disable_element(element),
            (Redraw::Disable, Pole::Hooked) => DISABLE.hooked()(this),
        }
    }
}

fn list_box_item(pole: Pole, list_box: u32, index: i32) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { GET_ITEM.vanilla()(list_box as *const u32, index) },
        Pole::Port => ui_leaves::list_box_item(list_box, index),
        Pole::Hooked => unsafe { GET_ITEM.hooked()(list_box as *const u32, index) },
    }
}

fn disable_item(pole: Pole, item: u32, disabled: bool) {
    match pole {
        Pole::Vanilla => unsafe { LIST_BOX_ITEM_DISABLE.vanilla()(item as *const u32, disabled) },
        Pole::Port => ui_leaves::disable_list_box_item(item, disabled),
        Pole::Hooked => unsafe { LIST_BOX_ITEM_DISABLE.hooked()(item as *const u32, disabled) },
    }
}

fn validate_button(pole: Pole, radio_set: u32, button: u32, allow_hidden: bool) -> u32 {
    let (this, button_ptr, hidden) = (radio_set as *const u32, button as *const i32, i8::from(allow_hidden));
    match pole {
        Pole::Vanilla => (unsafe { VALIDATE_SELECTED_BUTTON.vanilla()(this, button_ptr, hidden) }) as u32,
        Pole::Port => ui_leaves::validate_selected_button(radio_set, button, allow_hidden),
        Pole::Hooked => (unsafe { VALIDATE_SELECTED_BUTTON.hooked()(this, button_ptr, hidden) }) as u32,
    }
}

fn find(pole: Pole, first: u32, last: u32, value: u32) -> (u32, bool) {
    let mut out = 0u32;
    let out_ptr = std::ptr::from_mut(&mut out);
    let returned = match pole {
        Pole::Vanilla => unsafe { FIND_LIST4.vanilla()(out_ptr.cast(), first as *const i32, last as *const i32, (&raw const value).cast()) },
        Pole::Port => {
            out = ui_leaves::find_list_node(first, last, value);
            out_ptr.cast()
        }
        Pole::Hooked => unsafe { FIND_LIST4.hooked()(out_ptr.cast(), first as *const i32, last as *const i32, (&raw const value).cast()) },
    };
    (out, returned == out_ptr.cast())
}

/// A list laid out as vanilla's in Rust memory: a sentinel and `{next, previous, value}` nodes. Only for reads.
struct FakeList {
    // fake-size-ok: a list node is three dwords, which is all these functions read.
    nodes: Vec<[u32; 3]>,
}

impl FakeList {
    fn new(values: &[u32]) -> Self {
        let count = values.len() + 1;
        let mut nodes = vec![[0u32; 3]; count];
        let addresses: Vec<u32> = nodes.iter().map(|node| node.as_ptr() as u32).collect();
        for (index, node) in nodes.iter_mut().enumerate() {
            node[0] = addresses[(index + 1) % count];
            node[1] = addresses[(index + count - 1) % count];
            if index > 0 {
                node[2] = values[index - 1];
            }
        }
        FakeList { nodes }
    }

    fn sentinel(&self) -> u32 {
        self.nodes[0].as_ptr() as u32
    }
}

/// A zeroed widget. UI classes have no size in `vanilla_sizes`; `0x400` bytes covers every offset these functions use.
struct Widget(Box<UnsafeCell<[u32; 0x100]>>);

impl Widget {
    fn new() -> Self {
        // fake-size-ok: only the fields these functions read and write are used.
        Widget(Box::new(UnsafeCell::new([0u32; 0x100])))
    }

    fn addr(&self) -> u32 {
        self.0.get() as u32
    }
}

/// Three elements, each the parent of the one before it.
fn element_chain() -> [Widget; 3] {
    let chain = [Widget::new(), Widget::new(), Widget::new()];
    save_to_memory(chain[0].addr() + PARENT, chain[1].addr());
    save_to_memory(chain[1].addr() + PARENT, chain[2].addr());
    chain
}

fn set_chain_flags(chain: &[Widget; 3], flags: [u32; 3]) {
    for (element, value) in chain.iter().zip(flags) {
        save_to_memory(element.addr() + FLAGS, value);
    }
}

fn chain_flags(chain: &[Widget; 3]) -> [u32; 3] {
    [0, 1, 2].map(|index| get_from_memory(chain[index].addr() + FLAGS))
}

fn check_force_update(failures: &mut Vec<String>) {
    let address = base() + ui_leaves::MULTIANIMAL_DIRTY_RVA;
    let saved: u8 = get_from_memory(address);
    for initial in [0u8, 1, 7] {
        let outcomes = poles(|pole| {
            save_to_memory(address, initial);
            match pole {
                Pole::Vanilla => unsafe { FORCE_UPDATE.vanilla()() },
                Pole::Port => ui_leaves::force_multianimal_update(),
                Pole::Hooked => unsafe { FORCE_UPDATE.hooked()() },
            }
            get_from_memory::<u32>(address & !3)
        });
        compare(failures, &format!("forceUpdate(from {initial})"), &outcomes);
    }
    save_to_memory(address, saved);
}

fn check_element_flags(failures: &mut Vec<String>, rng: &mut Rng) {
    let chain = element_chain();
    let mut patterns = FLAG_PATTERNS.to_vec();
    patterns.extend((0..8).map(|_| rng.next()));
    for &flags in &patterns {
        let start = [flags, flags.rotate_left(7), !flags];
        for &mask in &patterns {
            for value in [1i8, 0, 2, -1] {
                let outcomes = poles(|pole| {
                    set_chain_flags(&chain, start);
                    set_flag(pole, chain[0].addr(), mask, value);
                    chain_flags(&chain)
                });
                compare(failures, &format!("setFlag(flags {flags:#x}, mask {mask:#x}, value {value})"), &outcomes);
            }
        }
        for operation in [Redraw::Dirty, Redraw::Enable, Redraw::Disable] {
            for first in 0..chain.len() {
                let outcomes = poles(|pole| {
                    set_chain_flags(&chain, start);
                    redraw(pole, operation, chain[first].addr());
                    chain_flags(&chain)
                });
                compare(failures, &format!("{operation:?}(element {first}, flags {flags:#x})"), &outcomes);
            }
        }
    }
}

fn check_list_box_indices(failures: &mut Vec<String>, list_box: u32, label: &str, count: i32) {
    for index in (-3..count + 4).chain([i32::MIN, i32::MAX]) {
        let outcomes = poles(|pole| list_box_item(pole, list_box, index));
        compare(failures, &format!("getItem({label}, {index})"), &outcomes);
    }
}

fn check_list_box(failures: &mut Vec<String>) {
    let list_box = Widget::new();
    for count in 0..6u32 {
        let values: Vec<u32> = (0..count).map(|index| 0x1000 + index).collect();
        let list = FakeList::new(&values);
        save_to_memory(list_box.addr() + LIST_BOX_ITEMS, list.sentinel());
        check_list_box_indices(failures, list_box.addr(), &format!("{count} items"), count as i32);
    }
}

fn check_list_box_item(failures: &mut Vec<String>) {
    for part_count in 0..4 {
        let chain = element_chain();
        let item = Widget::new();
        let parts: Vec<Widget> = (0..part_count).map(|_| Widget::new()).collect();
        let part_list = FakeList::new(&parts.iter().map(Widget::addr).collect::<Vec<_>>());
        save_to_memory(item.addr() + ITEM_OWNER, chain[0].addr());
        save_to_memory(item.addr() + ITEM_PARTS, part_list.sentinel());
        for disabled in [false, true] {
            let outcomes = poles(|pole| {
                set_chain_flags(&chain, [2, 0x10, 0]);
                save_to_memory(item.addr() + ITEM_DISABLED, 0x55u8);
                for part in &parts {
                    save_to_memory(part.addr() + PART_DISABLED, 0x55u8);
                }
                disable_item(pole, item.addr(), disabled);
                let part_words: Vec<u32> = parts.iter().map(|part| get_from_memory(part.addr() + (PART_DISABLED & !3))).collect();
                (chain_flags(&chain), get_from_memory::<u32>(item.addr() + (ITEM_DISABLED & !3)), part_words)
            });
            compare(failures, &format!("UIListBoxItem::disable({part_count} parts, {disabled})"), &outcomes);
        }
    }
}

/// The list's sentinel and every node's address, links and value, plus the node freelist and arena.
fn dump_triggers(mgr: u32) -> Vec<u32> {
    let sentinel: u32 = get_from_memory(mgr + MGR_TRIGGERS);
    let mut out = vec![sentinel, get_from_memory(sentinel), get_from_memory(sentinel + 4)];
    for node in vanilla_list::nodes(sentinel).take(100) {
        out.extend([node, get_from_memory(node), get_from_memory(node + 4), vanilla_list::value(node)]);
    }
    out.extend(Allocator::dump(WORD_NODE_SIZE));
    out
}

fn check_global_triggers(failures: &mut Vec<String>, rng: &mut Rng) {
    let mgr = Widget::new();
    vanilla_list::construct(mgr.addr() + MGR_TRIGGERS, WORD_NODE_SIZE);
    prime(WORD_NODE_SIZE);
    for script_index in 0..40 {
        let script: Vec<(bool, u32)> = (0..16).map(|_| (rng.next() % 3 != 0, 0x100 + rng.next() % 4)).collect();
        let allocator = Allocator::capture(WORD_NODE_SIZE);
        let outcomes = poles(|pole| {
            let mut log = Vec::new();
            for &(add, function) in &script {
                let (this, function_ptr) = (mgr.addr(), function as *const c_void);
                match (add, pole) {
                    (true, Pole::Vanilla) => unsafe { ADD_GLOBAL_TRIGGER.vanilla()(this as *const c_void, function_ptr) },
                    (true, Pole::Port) => ui_leaves::add_global_trigger(this, function),
                    (true, Pole::Hooked) => unsafe { ADD_GLOBAL_TRIGGER.hooked()(this as *const c_void, function_ptr) },
                    (false, Pole::Vanilla) => unsafe { REMOVE_GLOBAL_TRIGGER.vanilla()(this as *const u32, function_ptr) },
                    (false, Pole::Port) => ui_leaves::remove_global_trigger(this, function),
                    (false, Pole::Hooked) => unsafe { REMOVE_GLOBAL_TRIGGER.hooked()(this as *const u32, function_ptr) },
                }
                log.push(dump_triggers(this));
            }
            // Emptying the list first leaves it as it started once the allocator is restored.
            for function in 0x100..0x104 {
                ui_leaves::remove_global_trigger(mgr.addr(), function);
            }
            allocator.restore();
            log
        });
        compare(failures, &format!("global triggers script {script_index}"), &outcomes);
    }
    vanilla_list::destroy(mgr.addr() + MGR_TRIGGERS, WORD_NODE_SIZE);
}

fn check_find(failures: &mut Vec<String>) {
    let list = FakeList::new(&[5, 7, 0, 7, 9]);
    let sentinel = list.sentinel();
    let nodes: Vec<u32> = std::iter::once(sentinel).chain(vanilla_list::nodes(sentinel)).collect();
    for first in 1..=nodes.len() {
        for last in first..=nodes.len() {
            let (first_node, last_node) = (nodes[first % nodes.len()], nodes[last % nodes.len()]);
            for value in [0, 5, 7, 9, 11] {
                let outcomes = poles(|pole| find(pole, first_node, last_node, value));
                compare(failures, &format!("find_list4({first}..{last}, {value})"), &outcomes);
            }
        }
    }
}

fn check_radio_set(failures: &mut Vec<String>) {
    let radio_set = Widget::new();
    let outsider = Widget::new();
    for count in 0..=4usize {
        let buttons: Vec<Widget> = (0..count).map(|_| Widget::new()).collect();
        for null_at in (0..count).map(Some).chain([None]) {
            let values: Vec<u32> = buttons.iter().enumerate().map(|(index, button)| if null_at == Some(index) { 0 } else { button.addr() }).collect();
            let list = FakeList::new(&values);
            save_to_memory(radio_set.addr() + RADIO_SET_BUTTONS, list.sentinel());
            // Every combination of the disabled and hidden bits over the buttons.
            for combination in 0..4u32.pow(count as u32) {
                for (index, button) in buttons.iter().enumerate() {
                    save_to_memory(button.addr() + FLAGS, (combination >> (index * 2)) & 3);
                }
                for &selected in values.iter().chain([outsider.addr()].iter()) {
                    for allow_hidden in [false, true] {
                        let outcomes = poles(|pole| validate_button(pole, radio_set.addr(), selected, allow_hidden));
                        compare(failures, &format!("validateSelectedButton({count} buttons, null {null_at:?}, flags {combination:#x}, {allow_hidden})"), &outcomes);
                    }
                }
            }
        }
    }
}

const RADIO_SET_SELECTED: u32 = 0xc0;
const HIDE_SLOT: u32 = 0x48;
const DESELECT_SLOTS: [u32; 2] = [0x54, 0xa8];
const PERSISTENT_ELEMENT: u32 = 0x144;
const PERSISTENT_WORD: u32 = 0x148;
const PERSISTENT_TEXT: u32 = 0x14c;
const PART_ID: u32 = 0x8;
const PART_TEXT: u32 = 0xc;

/// The `(slot, object)` of every virtual call the fake vtable received.
static SLOT_CALLS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

fn record(slot: u32, this: u32) {
    SLOT_CALLS.lock().unwrap_or_else(|e| e.into_inner()).push((slot, this));
}

fn take_slot_calls() -> Vec<(u32, u32)> {
    std::mem::take(&mut *SLOT_CALLS.lock().unwrap_or_else(|e| e.into_inner()))
}

unsafe extern "thiscall" fn fake_hide(this: u32) {
    record(HIDE_SLOT, this);
}

unsafe extern "thiscall" fn fake_deselect_a(this: u32) {
    record(DESELECT_SLOTS[0], this);
}

unsafe extern "thiscall" fn fake_deselect_b(this: u32) {
    record(DESELECT_SLOTS[1], this);
}

fn recording_vtable() -> Widget {
    let vtable = Widget::new();
    save_to_memory(vtable.addr() + HIDE_SLOT, fake_hide as *const () as usize as u32);
    save_to_memory(vtable.addr() + DESELECT_SLOTS[0], fake_deselect_a as *const () as usize as u32);
    save_to_memory(vtable.addr() + DESELECT_SLOTS[1], fake_deselect_b as *const () as usize as u32);
    vtable
}

fn select_button(pole: Pole, radio_set: u32, button: u32) {
    let (this, button_ptr) = (radio_set as *const u32, button as *const i32);
    match pole {
        Pole::Vanilla => unsafe { SELECT_BUTTON.vanilla()(this, button_ptr) },
        Pole::Port => ui_leaves::select_radio_button(radio_set, button),
        Pole::Hooked => unsafe { SELECT_BUTTON.hooked()(this, button_ptr) },
    }
}

fn check_select_button(failures: &mut Vec<String>) {
    let vtable = recording_vtable();
    let radio_set = Widget::new();
    let outsider = Widget::new();
    for count in 0..=4usize {
        let buttons: Vec<Widget> = (0..count).map(|_| Widget::new()).collect();
        for button in &buttons {
            save_to_memory(button.addr(), vtable.addr());
        }
        let mut values: Vec<u32> = buttons.iter().map(Widget::addr).collect();
        for repeat_first in [false, true] {
            if repeat_first {
                values.extend(values.first().copied());
            }
            let list = FakeList::new(&values);
            save_to_memory(radio_set.addr() + RADIO_SET_BUTTONS, list.sentinel());
            for &selected in values.iter().chain([outsider.addr(), 0].iter()) {
                let outcomes = poles(|pole| {
                    save_to_memory(radio_set.addr() + RADIO_SET_SELECTED, 0x1234u32);
                    take_slot_calls();
                    select_button(pole, radio_set.addr(), selected);
                    (get_from_memory::<u32>(radio_set.addr() + RADIO_SET_SELECTED), take_slot_calls())
                });
                compare(failures, &format!("selectButton({} entries, {selected:#x})", values.len()), &outcomes);
            }
        }
    }
}

fn hide_persistent_text(pole: Pole, ui_mgr: u32, clear_text: i32) {
    match pole {
        Pole::Vanilla => unsafe { HIDE_PERSISTENT_TEXT.vanilla()(ui_mgr as *const u32, clear_text) },
        Pole::Port => ui_leaves::hide_persistent_text(ui_mgr, clear_text as u8 != 0),
        Pole::Hooked => unsafe { HIDE_PERSISTENT_TEXT.hooked()(ui_mgr as *const u32, clear_text) },
    }
}

fn check_persistent_text(failures: &mut Vec<String>) {
    let vtable = recording_vtable();
    let ui_mgr = Widget::new();
    let element = Widget::new();
    save_to_memory(element.addr(), vtable.addr());
    let string = ui_mgr.addr() + PERSISTENT_TEXT;
    for text in [&b""[..], b"a", b"a longer persistent text"] {
        for clear_text in [0, 1, 0x100, 0x101, -1] {
            for shown in [0, element.addr()] {
                let outcomes = poles(|pole| {
                    let first = text.as_ptr() as u32;
                    vanilla_string::construct_range(string, first, first + text.len() as u32);
                    let buffer: u32 = get_from_memory(string);
                    save_to_memory(ui_mgr.addr() + PERSISTENT_ELEMENT, shown);
                    save_to_memory(ui_mgr.addr() + PERSISTENT_WORD, 0x55u32);
                    take_slot_calls();
                    hide_persistent_text(pole, ui_mgr.addr(), clear_text);
                    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(string);
                    let outcome = (
                        (begin == buffer, end.wrapping_sub(begin), capacity_end.wrapping_sub(begin)),
                        vanilla_string::object_bytes(string),
                        get_from_memory::<u8>(end),
                        get_from_memory::<u32>(ui_mgr.addr() + PERSISTENT_ELEMENT),
                        get_from_memory::<u32>(ui_mgr.addr() + PERSISTENT_WORD),
                        take_slot_calls(),
                    );
                    vanilla_string::free_buffer(string);
                    outcome
                });
                compare(failures, &format!("hidePersistentText({} bytes, {clear_text:#x}, shown {shown:#x})", text.len()), &outcomes);
            }
        }
    }
}

fn part_text(pole: Pole, item: u32, part: u32) -> u32 {
    match pole {
        Pole::Vanilla => (unsafe { GET_STRING.vanilla()(item as *const u32, part) }) as u32,
        Pole::Port => ui_leaves::list_box_item_part_text(item, part),
        Pole::Hooked => (unsafe { GET_STRING.hooked()(item as *const u32, part) }) as u32,
    }
}

/// The result of reading the row at `index` into a string holding `initial`: the answer, the text, the buffer size and the
/// byte after the text.
fn item_string(pole: Pole, list_box: u32, index: i32, initial: &[u8]) -> (bool, Vec<u8>, u32, u8) {
    let mut out = VanillaString::from_bytes(initial);
    let address = std::ptr::from_mut(&mut out) as u32;
    let found = match pole {
        Pole::Vanilla => unsafe { GET_ITEM_STRING.vanilla()(list_box as *const u32, index, address as *const u32) },
        Pole::Port => ui_leaves::list_box_item_string(list_box, index, address),
        Pole::Hooked => unsafe { GET_ITEM_STRING.hooked()(list_box as *const u32, index, address as *const u32) },
    };
    let [begin, end, capacity_end] = out.words();
    (found, out.bytes(), capacity_end.wrapping_sub(begin), get_from_memory(end))
}

fn check_item_strings(failures: &mut Vec<String>) {
    let id_sets: [&[u8]; 7] = [&[], &[1], &[0], &[0, 1], &[1, 0, 1, 2], &[2, 0], &[0, 2, 1]];
    let texts: [&str; 4] = ["", "row", "a row with a much longer text than the others", "x"];
    let mut items = Vec::new();
    let mut fixtures = Vec::new();
    for (row, ids) in id_sets.iter().enumerate() {
        let parts: Vec<Widget> = ids.iter().map(|_| Widget::new()).collect();
        for (n, (part, &id)) in parts.iter().zip(ids.iter()).enumerate() {
            save_to_memory(part.addr() + PART_ID, id);
            let text = texts[(row + n) % texts.len()].as_bytes();
            let first = text.as_ptr() as u32;
            vanilla_string::construct_range(part.addr() + PART_TEXT, first, first + text.len() as u32);
        }
        let list = FakeList::new(&parts.iter().map(Widget::addr).collect::<Vec<_>>());
        let item = Widget::new();
        save_to_memory(item.addr() + ITEM_PARTS, list.sentinel());
        for part in [0, 1, 2, 3, 0x101, u32::MAX] {
            let outcomes = poles(|pole| part_text(pole, item.addr(), part));
            compare(failures, &format!("UIListBoxItem::getString(ids {ids:?}, {part:#x})"), &outcomes);
        }
        // A row with no parts has no text to assign.
        if !ids.is_empty() {
            items.push(item.addr());
        }
        fixtures.push((item, parts, list));
    }

    let list_box = Widget::new();
    for count in [0, 1, items.len()] {
        let list = FakeList::new(&items[..count]);
        save_to_memory(list_box.addr() + LIST_BOX_ITEMS, list.sentinel());
        for index in (-2..count as i32 + 2).chain([i32::MIN, i32::MAX]) {
            for initial in [&b""[..], b"ab", b"an initial string longer than every row's text, to be cut short"] {
                let outcomes = poles(|pole| item_string(pole, list_box.addr(), index, initial));
                compare(failures, &format!("getItemString({count} rows, {index}, {} bytes)", initial.len()), &outcomes);
            }
        }
    }
    for (_, parts, _) in &fixtures {
        for part in parts {
            vanilla_string::free_buffer(part.addr() + PART_TEXT);
        }
    }
}

pub(crate) fn run_ui_leaves_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_LEAVES_FIXTURE";
    let mut failures = Vec::new();
    let mut rng = Rng(0x5eed_u32);
    check_force_update(&mut failures);
    check_element_flags(&mut failures, &mut rng);
    check_list_box(&mut failures);
    check_list_box_item(&mut failures);
    check_global_triggers(&mut failures, &mut rng);
    check_find(&mut failures);
    check_radio_set(&mut failures);
    check_select_button(&mut failures);
    check_persistent_text(&mut failures);
    check_item_strings(&mut failures);
    finish_test(test_name, failures, failure_log)
}

/// Every element reachable from the UI manager's root elements.
fn live_elements() -> Vec<u32> {
    let mut seen = BTreeSet::new();
    let mut pending: Vec<u32> = vanilla_list::nodes(get_from_memory(base() + BFUIMGR_RVA + BFUIMGR_ROOTS)).map(vanilla_list::value).collect();
    while let Some(element) = pending.pop() {
        if element == 0 || !seen.insert(element) {
            continue;
        }
        if get_from_memory::<u32>(get_from_memory::<u32>(element) + FIND_SLOT) == LAYOUT_FIND {
            pending.extend(vanilla_list::nodes(get_from_memory(element + LAYOUT_CHILDREN)).map(vanilla_list::value));
        }
    }
    // Only elements that inherit `UIElement::enable`, which every UI element class does.
    seen.into_iter().filter(|&element| get_from_memory::<u32>(get_from_memory::<u32>(element) + ENABLE_SLOT) == ENABLE.address).collect()
}

/// The element and its ancestors.
fn ancestry(element: u32) -> Vec<u32> {
    std::iter::successors(Some(element), |&element| Some(get_from_memory::<u32>(element + PARENT)).filter(|&parent| parent != 0))
        .take(64)
        .collect()
}

fn is_radio_button(element: u32) -> bool {
    let slot: u32 = get_from_memory(get_from_memory::<u32>(element) + IS_RADIO_BUTTON_SLOT);
    let is_radio: unsafe extern "thiscall" fn(u32) -> u8 = unsafe { std::mem::transmute(slot as usize) };
    unsafe { is_radio(element) != 0 }
}

fn check_live_flags(failures: &mut Vec<String>, element: u32) {
    let chain = ancestry(element);
    let saved: Vec<u32> = chain.iter().map(|&element| get_from_memory(element + FLAGS)).collect();
    let restore = || {
        for (&element, &flags) in chain.iter().zip(&saved) {
            save_to_memory(element + FLAGS, flags);
        }
    };
    let flags = || chain.iter().map(|&element| get_from_memory::<u32>(element + FLAGS)).collect::<Vec<_>>();
    for operation in [Redraw::Dirty, Redraw::Enable, Redraw::Disable] {
        let outcomes = poles(|pole| {
            restore();
            redraw(pole, operation, element);
            flags()
        });
        compare(failures, &format!("{operation:?}(live {element:#x})"), &outcomes);
    }
    for (mask, value) in [(0x10, 1i8), (0x10, 0), (1, 1), (2, 0)] {
        let outcomes = poles(|pole| {
            restore();
            set_flag(pole, element, mask, value);
            flags()
        });
        compare(failures, &format!("setFlag(live {element:#x}, {mask:#x}, {value})"), &outcomes);
    }
    restore();
}

/// Selects the button the set already has selected and compares every button's flags, which are put back afterwards.
fn check_live_selection(failures: &mut Vec<String>, radio_set: u32) {
    let selected: u32 = get_from_memory(radio_set + RADIO_SET_SELECTED);
    let buttons: Vec<u32> = vanilla_list::nodes(get_from_memory(radio_set + RADIO_SET_BUTTONS)).map(vanilla_list::value).filter(|&button| button != 0).collect();
    let saved: Vec<u32> = buttons.iter().map(|&button| get_from_memory(button + FLAGS)).collect();
    let outcomes = poles(|pole| {
        for (&button, &flags) in buttons.iter().zip(&saved) {
            save_to_memory(button + FLAGS, flags);
        }
        select_button(pole, radio_set, selected);
        let flags: Vec<u32> = buttons.iter().map(|&button| get_from_memory(button + FLAGS)).collect();
        (get_from_memory::<u32>(radio_set + RADIO_SET_SELECTED), flags)
    });
    compare(failures, &format!("selectButton(live {radio_set:#x}, {selected:#x})"), &outcomes);
    for (&button, &flags) in buttons.iter().zip(&saved) {
        save_to_memory(button + FLAGS, flags);
    }
}

pub(crate) fn run_ui_leaves_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_LEAVES_LIVE";
    let mut failures = Vec::new();
    let elements = live_elements();
    if elements.is_empty() {
        failures.push("no live UI elements".to_string());
    }
    for &element in &elements {
        check_live_flags(&mut failures, element);
    }

    let list_boxes: Vec<u32> = elements.iter().copied().filter(|&element| get_from_memory::<u32>(element) == LIST_BOX_VTABLE).collect();
    if list_boxes.is_empty() {
        failures.push("no live list boxes".to_string());
    }
    let mut items = 0;
    for &list_box in &list_boxes {
        let count = vanilla_list::nodes(get_from_memory(list_box + LIST_BOX_ITEMS)).count() as i32;
        items += count;
        check_list_box_indices(&mut failures, list_box, &format!("live {list_box:#x}"), count);
        for index in -1..=count {
            let outcomes = poles(|pole| item_string(pole, list_box, index, b"initial"));
            compare(&mut failures, &format!("getItemString(live {list_box:#x}, {index})"), &outcomes);
        }
    }

    let mut radio_sets = 0;
    for &button in elements.iter().filter(|&&element| is_radio_button(element)) {
        let radio_set: u32 = get_from_memory(button + BUTTON_RADIO_SET);
        if radio_set == 0 {
            continue;
        }
        radio_sets += 1;
        for allow_hidden in [false, true] {
            let outcomes = poles(|pole| validate_button(pole, radio_set, button, allow_hidden));
            compare(&mut failures, &format!("validateSelectedButton(live {radio_set:#x}, {button:#x}, {allow_hidden})"), &outcomes);
        }
        check_live_selection(&mut failures, radio_set);
    }
    if radio_sets == 0 {
        failures.push("no live radio buttons".to_string());
    }

    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(
            format!("{test_name}: {} elements, {} list boxes with {items} items, {radio_sets} radio buttons\n", elements.len(), list_boxes.len()).as_bytes(),
        );
    }
    finish_test(test_name, failures, failure_log)
}
