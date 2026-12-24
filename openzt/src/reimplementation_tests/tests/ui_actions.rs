//! The `BFUIMgr` cursor and selection functions, the money text functions, the `ZTUI` message and panel actions and the
//! map view's undo buffer against vanilla. Each case runs three poles from the same starting memory: vanilla with this
//! file's detours switched off, the Rust function called directly, and the address through `.hooked()`.
//!
//! - `UI_ACTIONS_CURSOR`: a stand-in `BFUIMgr` whose cursor stack grows its block table and empties again, with the
//!   Windows cursor imports recorded.
//! - `UI_ACTIONS_MONEY`: `getMoneyText`, and `setMoneyText` in both overloads and `setControlForeColor` over a stand-in
//!   money label.
//! - `UI_ACTIONS_MESSAGE`: `formatDoubleArg`.
//! - `UI_ACTIONS_CALLBACKS`: `doAction` over stand-in callback maps, and `deselectElement`/`deselectBulldozer`.
//! - `UI_ACTIONS_UNDO`: `removeAction` and `checkUndoBuffer` over stand-in undo lists.
//! - `UI_ACTIONS_PANELS`: the panel-hiding functions and `setTempEntityRotation` over stand-in elements.

use std::ffi::{c_void, CString};
use std::sync::Mutex;

use openzt_detour::generated::{
    bfinternat::{GET_MONEY_TEXT_0, SET_MONEY_TEXT_0},
    bfuimgr::{DESELECT_ELEMENT, HIDE_BUSY_CURSOR, SET_CONTROL_FORE_COLOR, SET_CURSOR, SHOW_BUSY_CURSOR},
    uicallbackmgr::DO_ACTION,
    ztmapview::CHECK_UNDO_BUFFER,
    ztui_general::{DESELECT_BULLDOZER, FORMAT_DOUBLE_ARG, HIDE_MISC_PANELS, HIDE_MULTI_PANELS, HIDE_OBJECT_PANELS, HIDE_PLAQUES, SET_TEMP_ENTITY_ROTATION},
    ztui_infoplaque::HIDE as INFO_PLAQUE_HIDE,
    ztui_keeperinfo::HIDE as KEEPER_INFO_HIDE,
    ztui_main::SET_MONEY_TEXT,
    ztundobuffer::REMOVE_ACTION,
};

use super::std_containers::{base, prime, Allocator, Pole, Rng, POLES};
use crate::{
    bfinternat, bfuimgr,
    msvc_deque::MsvcDeque,
    reimplementation_tests::harness::finish_test,
    std_vectors, ui_leaves,
    util::{get_from_memory, low_byte_bool, save_to_memory, save_to_protected_memory},
    vanilla_list, vanilla_pool,
    vanilla_rbtree::rb_int_map_insert,
    vanilla_string,
    ztmapview::undo_buffer,
    ztui_panels,
};

const MAX_FAILURES: usize = 30;
const ELEMENT_WORDS: usize = 0x500 / 4;
const ELEMENT_FLAGS: u32 = 0x7c;
const ELEMENT_CACHE: u32 = 0x38;

/// This file's detours: switched off, vanilla runs its own bodies all the way down.
const DETOURS: [&str; 19] = [
    "set_cursor_detour",
    "show_busy_cursor_detour",
    "hide_busy_cursor_detour",
    "deselect_element_detour",
    "set_control_fore_color_detour",
    "do_action_detour",
    "get_money_text_detour",
    "set_money_text_detour",
    "format_double_arg_detour",
    "deselect_bulldozer_detour",
    "set_temp_entity_rotation_detour",
    "hide_info_plaque_detour",
    "hide_keeper_info_detour",
    "hide_plaques_detour",
    "hide_misc_panels_detour",
    "hide_multi_panels_detour",
    "hide_object_panels_detour",
    "check_undo_buffer_detour",
    "remove_action_detour",
];

fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
    let switched = crate::detour_toggles::set_enabled(false, |module, name| {
        DETOURS.contains(&name) && ["bfuimgr", "ui_leaves", "bfinternat", "ztui_panels", "ztmapview"].iter().any(|owner| module.contains(owner))
    });
    let result = body();
    crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
    result
}

/// Runs `run` under each pole and records where the port or the hooked address differs from vanilla.
fn each_pole<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, mut run: impl FnMut(Pole) -> T) -> T {
    let [vanilla, port, hooked] = POLES.map(|pole| match pole {
        Pole::Vanilla => with_vanilla(|| run(pole)),
        _ => run(pole),
    });
    if failures.len() < MAX_FAILURES {
        if vanilla != port {
            failures.push(format!("{label}: vanilla={vanilla:?} port={port:?}"));
        } else if vanilla != hooked {
            failures.push(format!("{label}: vanilla={vanilla:?} hooked={hooked:?}"));
        }
    }
    vanilla
}

/// What the stand-ins were called with.
static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(entry: String) {
    CALLS.lock().unwrap_or_else(|e| e.into_inner()).push(entry);
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut *CALLS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn leaked_words(words: usize) -> u32 {
    Box::leak(vec![0u32; words].into_boxed_slice()).as_ptr() as u32
}

/// The id a stand-in element carries at `+0x4`.
fn id_of(element: u32) -> u32 {
    get_from_memory(element + 4)
}

/// The answer the stand-ins' "has a text colour" slot gives.
static HAS_COLOR: Mutex<u32> = Mutex::new(1);

extern "thiscall" fn fake_has_color(_this: u32) -> u32 {
    *HAS_COLOR.lock().unwrap_or_else(|e| e.into_inner())
}

extern "thiscall" fn fake_hide(this: u32) {
    record(format!("hide {:#x}", id_of(this)));
}

extern "thiscall" fn fake_deselect(this: u32) {
    record(format!("deselect {:#x}", id_of(this)));
}

extern "thiscall" fn fake_disable(this: u32) {
    record(format!("disable {:#x}", id_of(this)));
}

/// Takes the string over, as a label's `setText` does.
extern "thiscall" fn fake_set_text(this: u32, begin: u32, end: u32, capacity: u32, flag: u32) {
    record(format!("setText {:#x} {:?} capacity {} flag {flag}", id_of(this), vanilla_string::range_bytes(begin, end), capacity.wrapping_sub(begin)));
    vanilla_pool::free(begin, capacity.wrapping_sub(begin));
}

fn fake_element(id: u32) -> u32 {
    let vtable = leaked_words(0x100 / 4);
    save_to_memory(vtable + 0x20, fake_has_color as *const () as u32);
    save_to_memory(vtable + 0x48, fake_hide as *const () as u32);
    save_to_memory(vtable + 0x54, fake_deselect as *const () as u32);
    save_to_memory(vtable + 0x6c, fake_disable as *const () as u32);
    save_to_memory(vtable + 0xc4, fake_set_text as *const () as u32);
    let element = leaked_words(ELEMENT_WORDS);
    save_to_memory(element, vtable);
    save_to_memory(element + 4, id);
    element
}

/// Stand-in elements in the UI manager's element cache, which is put back on drop.
struct Installed(Vec<(u32, u32)>);

impl Installed {
    fn new(elements: &[(i32, u32)]) -> Self {
        Installed(
            elements
                .iter()
                .map(|&(id, element)| {
                    let node = rb_int_map_insert(bfuimgr::ui_mgr() + ELEMENT_CACHE, id, 0);
                    let saved = (node, get_from_memory(node + 0x14));
                    save_to_memory(node + 0x14, element);
                    saved
                })
                .collect(),
        )
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        for &(node, element) in self.0.iter().rev() {
            save_to_memory(node + 0x14, element);
        }
    }
}

// Cursor.

const CURSOR: u32 = 0x50;
const BUSY_CURSOR: u32 = 0x54;
const DEFAULT_CURSOR: u32 = 0x58;
const STACK: u32 = 0x60;
const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
const SET_CURSOR_IAT_RVA: u32 = 0x0062_d248 - 0x40_0000;
const SET_CLASS_LONG_IAT_RVA: u32 = 0x0062_d200 - 0x40_0000;

extern "system" fn fake_set_cursor(cursor: u32) -> u32 {
    record(format!("SetCursor {cursor:#x}"));
    0
}

extern "system" fn fake_set_class_long(window: u32, index: i32, value: u32) -> u32 {
    record(format!("SetClassLong {window:#x} {index} {value:#x}"));
    0
}

#[derive(Clone, Copy, Debug)]
enum CursorOp {
    Set(u32, bool),
    ShowBusy,
    HideBusy,
}

fn cursor_op(pole: Pole, ui: u32, op: CursorOp) {
    let this = ui as *const u32;
    unsafe {
        match (op, pole) {
            (CursorOp::Set(cursor, apply), Pole::Vanilla) => SET_CURSOR.vanilla()(this, cursor as *const u32, apply),
            (CursorOp::Set(cursor, apply), Pole::Port) => bfuimgr::set_cursor(ui, cursor, apply),
            (CursorOp::Set(cursor, apply), Pole::Hooked) => SET_CURSOR.hooked()(this, cursor as *const u32, apply),
            (CursorOp::ShowBusy, Pole::Vanilla) => SHOW_BUSY_CURSOR.vanilla()(this),
            (CursorOp::ShowBusy, Pole::Port) => bfuimgr::show_busy_cursor(ui),
            (CursorOp::ShowBusy, Pole::Hooked) => SHOW_BUSY_CURSOR.hooked()(this),
            (CursorOp::HideBusy, Pole::Vanilla) => HIDE_BUSY_CURSOR.vanilla()(this),
            (CursorOp::HideBusy, Pole::Port) => bfuimgr::hide_busy_cursor(ui),
            (CursorOp::HideBusy, Pole::Hooked) => HIDE_BUSY_CURSOR.hooked()(this),
        }
    }
}

/// The current cursor, the block table's size, where its first and last blocks sit in it, and the stacked cursors.
fn stack_state(ui: u32) -> (u32, u32, u32, u32, Vec<u32>) {
    let word = |offset: u32| get_from_memory::<u32>(ui + STACK + offset);
    let (map, map_size) = (word(0x20), word(0x24));
    let (start_node, finish_node) = (word(0xc), word(0x1c));
    let mut values = Vec::new();
    let (mut cur, mut node, mut last) = (word(0), start_node, word(8));
    while cur != word(0x10) && values.len() < 4000 {
        values.push(get_from_memory(cur));
        cur += 4;
        if cur == last && node != finish_node {
            node += 4;
            cur = get_from_memory(node);
            last = cur + 0x200;
        }
    }
    (get_from_memory(ui + CURSOR), map_size, (start_node - map) / 4, (finish_node - map) / 4, values)
}

pub(crate) fn run_cursor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_ACTIONS_CURSOR";
    let mut failures = Vec::new();
    let graphics: u32 = get_from_memory(base() + GRAPHICS_MGR_RVA);
    let keeps_class_cursor: u8 = get_from_memory(graphics + 4);
    let imports = [(SET_CURSOR_IAT_RVA, fake_set_cursor as *const () as u32), (SET_CLASS_LONG_IAT_RVA, fake_set_class_long as *const () as u32)];
    let saved_imports = imports.map(|(rva, _)| get_from_memory::<u32>(base() + rva));
    for (rva, fake) in imports {
        if let Err(e) = save_to_protected_memory(base() + rva, fake) {
            failures.push(format!("could not patch the import table: {e}"));
        }
    }

    let mut rng = Rng(0x00c0_1d5e);
    let mut scripts: Vec<Vec<CursorOp>> = vec![
        vec![CursorOp::Set(0, false), CursorOp::Set(0, true), CursorOp::HideBusy, CursorOp::ShowBusy, CursorOp::ShowBusy, CursorOp::HideBusy, CursorOp::HideBusy],
        // Enough pushes to move to new blocks and grow the block table, then every pop and two past empty.
        (0..1500u32).map(|i| CursorOp::Set(0x1000 + i, false)).chain((0..1502).map(|_| CursorOp::Set(0, false))).collect(),
        // Pops and pushes across a block boundary.
        (0..130u32).map(|i| CursorOp::Set(0x2000 + i, false)).chain((0..40).flat_map(|i| [CursorOp::Set(0, false), CursorOp::Set(0, false), CursorOp::Set(0, false), CursorOp::Set(0x3000 + i, true)])).collect(),
    ];
    scripts.push(
        (0..400)
            .map(|_| match rng.next() % 6 {
                0 => CursorOp::ShowBusy,
                1 => CursorOp::HideBusy,
                2 => CursorOp::Set(0, rng.next() % 2 == 0),
                _ => CursorOp::Set(0x10 + rng.next() % 3, rng.next() % 2 == 0),
            })
            .collect(),
    );

    let ui = leaked_words(0x100 / 4);
    for keeps in [1u8, 0] {
        save_to_memory(graphics + 4, keeps);
        for (number, script) in scripts.iter().enumerate() {
            let (states, calls) = each_pole(&mut failures, &format!("cursor script {number}, keeps class cursor {keeps}"), |pole| {
                let stack = MsvcDeque::new(ui + STACK, 0x200);
                stack.init(0, 4);
                save_to_memory(ui + CURSOR, 0xdef0u32);
                save_to_memory(ui + BUSY_CURSOR, 0xb05u32);
                save_to_memory(ui + DEFAULT_CURSOR, 0xdef0u32);
                take_calls();
                let mut states = Vec::new();
                for (step, &op) in script.iter().enumerate() {
                    cursor_op(pole, ui, op);
                    // The whole stack is only worth reading now and then on the long scripts.
                    if step % 97 == 0 || step + 1 == script.len() || script.len() < 500 {
                        states.push(stack_state(ui));
                    } else {
                        states.push((get_from_memory(ui + CURSOR), 0, 0, 0, Vec::new()));
                    }
                }
                let calls = take_calls();
                stack.destroy();
                (states, calls)
            });
            // The long script has to outgrow the eight-entry block table, and both imports have to be reached.
            if number == 1 && !states.iter().any(|state| state.1 > 8) {
                failures.push("the cursor stack's block table never grew".to_string());
            }
            let reached = |import: &str| calls.iter().any(|call| call.starts_with(import));
            if number == 3 && (!reached("SetCursor") || reached("SetClassLong") != (keeps == 0)) {
                failures.push(format!("imports not reached as expected, keeps class cursor {keeps}"));
            }
        }
    }

    for ((rva, _), saved) in imports.into_iter().zip(saved_imports) {
        if let Err(e) = save_to_protected_memory(base() + rva, saved) {
            failures.push(format!("could not restore the import table: {e}"));
        }
    }
    save_to_memory(graphics + 4, keeps_class_cursor);
    finish_test(test_name, failures, failure_log)
}

// Money.

const GAME_MGR_RVA: u32 = 0x0023_8048;
const CURRENCY_GROUPING_RVA: u32 = 0x0023_b3b0;
const MONEY_ELEMENT: i32 = 0x3f8;
const FORE_COLOR: u32 = 0x345;

fn money_string(pole: Pole, value: i32, grouping: i8) -> (Vec<u8>, u32, u8, bool) {
    let mut out = [0xaaaa_aaaau32; 3];
    let at = out.as_mut_ptr() as u32;
    let returned = unsafe {
        match pole {
            Pole::Vanilla => GET_MONEY_TEXT_0.vanilla()(at as *const u32, value as u32, grouping) as u32,
            Pole::Port => {
                bfinternat::get_money_text(at, value, grouping != 0);
                at
            }
            Pole::Hooked => GET_MONEY_TEXT_0.hooked()(at as *const u32, value as u32, grouping) as u32,
        }
    };
    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(at);
    let result = (vanilla_string::range_bytes(begin, end), capacity_end.wrapping_sub(begin), get_from_memory(end), returned == at);
    vanilla_string::free_buffer(at);
    result
}

fn color_of(element: u32) -> [u8; 4] {
    [0, 1, 2, 3].map(|i| get_from_memory(element + FORE_COLOR + i))
}

pub(crate) fn run_money_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_ACTIONS_MONEY";
    let mut failures = Vec::new();
    let grouping: u32 = get_from_memory(base() + CURRENCY_GROUPING_RVA);
    let mut formatted = 0;
    for value in [0, 1, -1, 9, 999, 1000, -1000, 1_234_567, -1_234_567, i32::MIN, i32::MAX] {
        for grouped in [0i8, 1] {
            let outcome = each_pole(&mut failures, &format!("getMoneyText({value}, {grouped})"), |pole| {
                (money_string(pole, value, grouped), get_from_memory::<u32>(base() + CURRENCY_GROUPING_RVA))
            });
            formatted += usize::from(!outcome.0 .0.is_empty());
        }
    }
    if formatted == 0 {
        failures.push("no amount was formatted".to_string());
    }
    if get_from_memory::<u32>(base() + CURRENCY_GROUPING_RVA) != grouping {
        failures.push("the grouping was left changed".to_string());
    }

    let label = fake_element(MONEY_ELEMENT as u32);
    let installed = Installed::new(&[(MONEY_ELEMENT, label)]);
    for has_color in [1u32, 0, 0x1234_5600, 0xabcd_0001] {
        *HAS_COLOR.lock().unwrap_or_else(|e| e.into_inner()) = has_color;
        for (id, color) in [(MONEY_ELEMENT, 0x00_332211u32), (MONEY_ELEMENT, 0xff_010203), (0x7f00_0002, 0x445566)] {
            each_pole(&mut failures, &format!("setControlForeColor({id:#x}, {color:#x}, has {has_color:#x})"), |pole| {
                save_to_memory(label + FORE_COLOR, [0x5au8; 4]);
                let ui = bfuimgr::ui_mgr();
                match pole {
                    Pole::Vanilla => unsafe { SET_CONTROL_FORE_COLOR.vanilla()(ui as *const u32, id, color) },
                    Pole::Port => bfuimgr::set_control_fore_color(ui, id, color),
                    Pole::Hooked => unsafe { SET_CONTROL_FORE_COLOR.hooked()(ui as *const u32, id, color) },
                }
                color_of(label)
            });
        }
    }
    *HAS_COLOR.lock().unwrap_or_else(|e| e.into_inner()) = 1;

    for (id, value, grouped) in [(MONEY_ELEMENT, 1_234_567, 1i8), (MONEY_ELEMENT, -42, 0), (0x7f00_0002, 5, 1)] {
        let calls = each_pole(&mut failures, &format!("setMoneyText({id:#x}, {value}, {grouped})"), |pole| {
            take_calls();
            let bits = f32::from_bits(value as u32);
            match pole {
                Pole::Vanilla => unsafe { SET_MONEY_TEXT_0.vanilla()(id, bits, grouped) },
                Pole::Port => bfinternat::set_money_text(id, value, grouped != 0),
                Pole::Hooked => unsafe { SET_MONEY_TEXT_0.hooked()(id, bits, grouped) },
            }
            take_calls()
        });
        if calls.is_empty() != (id != MONEY_ELEMENT) {
            failures.push(format!("setMoneyText({id:#x}) made the calls {calls:?}"));
        }
    }

    let manager: u32 = get_from_memory(base() + GAME_MGR_RVA);
    let cash: f32 = get_from_memory(manager + 0xc);
    let mut colors = std::collections::BTreeSet::new();
    for value in [0.0f32, -0.0, 0.4, 0.9, 1.0, 1500.7, -0.4, -1.5, -250_000.0, 3.0e9, -3.0e9, 1.0e30, f32::NAN] {
        let outcome = each_pole(&mut failures, &format!("setMoneyText(cash {value})"), |pole| {
            save_to_memory(manager + 0xc, value);
            save_to_memory(label + FORE_COLOR, [0x5au8; 4]);
            take_calls();
            match pole {
                Pole::Vanilla => unsafe { SET_MONEY_TEXT.vanilla()() },
                Pole::Port => ztui_panels::set_money_text(),
                Pole::Hooked => unsafe { SET_MONEY_TEXT.hooked()() },
            }
            (color_of(label), take_calls())
        });
        colors.insert(outcome.0);
    }
    save_to_memory(manager + 0xc, cash);
    drop(installed);
    if colors.len() != 3 {
        failures.push(format!("expected the three money colours, got {colors:x?}"));
    }
    finish_test(test_name, failures, failure_log)
}

// Message.

const FORMAT_BUFFER_RVA: u32 = 0x0025_48d8;
const MESSAGE_BUFFER_RVA: u32 = 0x0025_46d8;

pub(crate) fn run_message_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_ACTIONS_MESSAGE";
    let mut failures = Vec::new();
    let mut messages = std::collections::BTreeSet::new();
    let arguments: [(&str, &str); 3] = [("Bob", "Nemo"), ("", "A much longer exhibit name than most, to need a larger buffer"), ("x", "")];
    // The last id has no string, so both poles format what the buffer already held.
    for id in [0x2afcu32, 0x2afd, 0x2920, 0x280b, 0x284a, 0x7fff] {
        for (first, second) in arguments {
            let (first, second) = (CString::new(first).unwrap(), CString::new(second).unwrap());
            let outcome = each_pole(&mut failures, &format!("formatDoubleArg({id:#x}, {first:?}, {second:?})"), |pole| {
                let held = b"held %s and %s\0";
                for (offset, &byte) in held.iter().enumerate() {
                    save_to_memory(base() + FORMAT_BUFFER_RVA + offset as u32, byte);
                }
                let mut out = [0xaaaa_aaaau32; 3];
                let at = out.as_mut_ptr() as u32;
                let (a, b) = (first.as_ptr() as u32, second.as_ptr() as u32);
                let returned = match pole {
                    Pole::Vanilla => unsafe { FORMAT_DOUBLE_ARG.vanilla()(at as *const c_void, id, a as *const i8, b as *const i8) as u32 },
                    Pole::Port => ztui_panels::format_double_arg(at, id, a, b),
                    Pole::Hooked => unsafe { FORMAT_DOUBLE_ARG.hooked()(at as *const c_void, id, a as *const i8, b as *const i8) as u32 },
                };
                let [begin, end, capacity_end]: [u32; 3] = get_from_memory(at);
                let result = (
                    vanilla_string::range_bytes(begin, end),
                    capacity_end.wrapping_sub(begin),
                    vanilla_string::c_string_bytes(base() + MESSAGE_BUFFER_RVA),
                    returned == at,
                );
                vanilla_string::free_buffer(at);
                result
            });
            messages.insert(outcome.0);
        }
    }
    if messages.len() < 6 {
        failures.push(format!("too few distinct messages: {}", messages.len()));
    }
    finish_test(test_name, failures, failure_log)
}

// Callbacks and deselection.

const ACTION_CALLBACKS_RVA: u32 = 0x0023_91c8;

extern "cdecl" fn first_callback(argument: i32) {
    record(format!("first {argument}"));
}

extern "cdecl" fn second_callback(argument: i32) {
    record(format!("second {argument}"));
}

/// A `multimap<int, {bool, fn}>` head over `entries` (sorted by key), as a balanced tree.
fn callback_map(entries: &[(i32, u8, u32)]) -> u32 {
    fn build(entries: &[(i32, u8, u32)], parent: u32) -> u32 {
        if entries.is_empty() {
            return 0;
        }
        let middle = entries.len() / 2;
        let (key, takes_id, function) = entries[middle];
        let node = leaked_words(7);
        save_to_memory(node + 4, parent);
        save_to_memory(node + 8, build(&entries[..middle], node));
        save_to_memory(node + 0xc, build(&entries[middle + 1..], node));
        save_to_memory(node + 0x10, key);
        save_to_memory(node + 0x14, u32::from(takes_id) | 0x5a5a_5a00);
        save_to_memory(node + 0x18, function);
        node
    }
    let head = leaked_words(7);
    let root = build(entries, head);
    let extreme = |side: u32| {
        let mut node = root;
        while node != 0 && get_from_memory::<u32>(node + side) != 0 {
            node = get_from_memory(node + side);
        }
        if node == 0 {
            head
        } else {
            node
        }
    };
    save_to_memory(head + 4, root);
    save_to_memory(head + 8, extreme(8));
    save_to_memory(head + 0xc, extreme(0xc));
    let map = leaked_words(2);
    save_to_memory(map, head);
    save_to_memory(map + 4, entries.len() as u32);
    map
}

pub(crate) fn run_callbacks_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_ACTIONS_CALLBACKS";
    let mut failures = Vec::new();
    let (first, second) = (first_callback as *const () as u32, second_callback as *const () as u32);
    let mut rng = Rng(0xca11_bac5);
    let mut maps = vec![callback_map(&[])];
    for size in [1usize, 2, 5, 12, 30] {
        let mut entries: Vec<(i32, u8, u32)> =
            (0..size).map(|_| ((rng.next() % 7) as i32 - 3, (rng.next() % 2) as u8, [first, second, 0][(rng.next() % 3) as usize])).collect();
        entries.sort_by_key(|entry| entry.0);
        maps.push(callback_map(&entries));
    }
    let mut called = 0;
    for (number, &map) in maps.iter().enumerate() {
        for id in -5..=5 {
            let outcome = each_pole(&mut failures, &format!("doAction(map {number}, {id})"), |pole| {
                take_calls();
                match pole {
                    Pole::Vanilla => unsafe { DO_ACTION.vanilla()(map as *const i32, id, 1000 + id) },
                    Pole::Port => ui_leaves::do_action(map, id, 1000 + id),
                    Pole::Hooked => unsafe { DO_ACTION.hooked()(map as *const i32, id, 1000 + id) },
                }
                take_calls()
            });
            called += outcome.len();
        }
    }
    if called == 0 {
        failures.push("no callback ran".to_string());
    }

    // The game's own action map is swapped for a stand-in while deselecting.
    const STAND_IN: i32 = 0x7f00_0001;
    const BULLDOZER: i32 = 0x404;
    let live_head: u32 = get_from_memory(base() + ACTION_CALLBACKS_RVA);
    let map = callback_map(&[(BULLDOZER, 0, first), (STAND_IN, 1, second), (STAND_IN, 0, first)]);
    save_to_memory(base() + ACTION_CALLBACKS_RVA, get_from_memory::<u32>(map));
    let (stand_in, bulldozer) = (fake_element(STAND_IN as u32), fake_element(BULLDOZER as u32));
    let installed = Installed::new(&[(STAND_IN, stand_in), (BULLDOZER, bulldozer)]);
    let mut deselected = 0;
    for flags in [0u32, 0x8, 0xf7, 0xffff_ffff] {
        save_to_memory(stand_in + ELEMENT_FLAGS, flags);
        save_to_memory(bulldozer + ELEMENT_FLAGS, flags);
        let outcome = each_pole(&mut failures, &format!("deselectElement(flags {flags:#x})"), |pole| {
            take_calls();
            match pole {
                Pole::Vanilla => unsafe { DESELECT_ELEMENT.vanilla()(STAND_IN) },
                Pole::Port => bfuimgr::deselect_element(STAND_IN),
                Pole::Hooked => unsafe { DESELECT_ELEMENT.hooked()(STAND_IN) },
            }
            take_calls()
        });
        deselected += outcome.len();
        each_pole(&mut failures, &format!("deselectBulldozer(flags {flags:#x})"), |pole| {
            take_calls();
            match pole {
                Pole::Vanilla => unsafe { DESELECT_BULLDOZER.vanilla()() },
                Pole::Port => ztui_panels::deselect_bulldozer(),
                Pole::Hooked => unsafe { DESELECT_BULLDOZER.hooked()() },
            }
            take_calls()
        });
    }
    drop(installed);
    save_to_memory(base() + ACTION_CALLBACKS_RVA, live_head);
    if deselected == 0 {
        failures.push("nothing was deselected".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

// Undo buffer.

const MAPVIEW_UNDO_BUFFER: u32 = 0x374;
const ACTIONS: u32 = 0x37c;
const ACTION_NODE_BYTES: u32 = 0x48;
const UNDO_BUTTON: i32 = 0x433;

/// Appends an action of `kind` on `entity` with a vector of `vector_bytes` to the list at `sentinel`.
fn push_action(sentinel: u32, kind: u32, entity: u32, vector_bytes: u32) {
    let node = std_vectors::allocate(ACTION_NODE_BYTES);
    let previous: u32 = get_from_memory(sentinel + 4);
    save_to_memory(node, sentinel);
    save_to_memory(node + 4, previous);
    save_to_memory(previous, node);
    save_to_memory(sentinel + 4, node);
    save_to_memory(node + 8, kind);
    save_to_memory(node + 0xc, entity);
    let vector = if vector_bytes == 0 { 0 } else { std_vectors::allocate(vector_bytes) };
    save_to_memory(node + 0x38, vector);
    save_to_memory(node + 0x3c, vector);
    save_to_memory(node + 0x40, vector + vector_bytes);
}

/// Each action's address, links, kind and entity, and the allocator's freelists for nodes and small vectors.
fn actions_state(sentinel: u32) -> Vec<u32> {
    let mut out = vec![get_from_memory(sentinel), get_from_memory(sentinel + 4)];
    for node in vanilla_list::nodes(sentinel).take(100) {
        out.extend([node, get_from_memory(node), get_from_memory(node + 4), get_from_memory(node + 8), get_from_memory(node + 0xc)]);
    }
    out.extend(Allocator::dump(ACTION_NODE_BYTES));
    out.extend(Allocator::dump(8));
    out
}

pub(crate) fn run_undo_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_ACTIONS_UNDO";
    let mut failures = Vec::new();
    let view = leaked_words(0x400 / 4);
    let button = fake_element(UNDO_BUTTON as u32);
    let installed = Installed::new(&[(UNDO_BUTTON, button)]);
    prime(ACTION_NODE_BYTES);
    prime(8);
    // `(kind, entity, vector bytes)` of each list's actions.
    let lists: [&[(u32, u32, u32)]; 6] = [
        &[],
        &[(1, 0x100, 8)],
        &[(1, 0x100, 0), (1, 0x100, 8), (1, 0x100, 8)],
        &[(2, 0x100, 8), (1, 0x200, 8)],
        &[(1, 0x200, 8), (1, 0x100, 8), (0xb, 0x100, 0), (1, 0x300, 8), (1, 0x100, 0)],
        &[(2, 0x200, 0)],
    ];
    let mut disables = 0;
    for (number, list) in lists.into_iter().enumerate() {
        for entity in [0x100u32, 0x200, 0x999] {
            for check in [false, true] {
                let label = format!("{} (list {number}, entity {entity:#x})", if check { "checkUndoBuffer" } else { "removeAction" });
                let outcome = each_pole(&mut failures, &label, |pole| {
                    let allocators = [Allocator::capture(ACTION_NODE_BYTES), Allocator::capture(8)];
                    vanilla_list::construct(view + ACTIONS, ACTION_NODE_BYTES);
                    let sentinel: u32 = get_from_memory(view + ACTIONS);
                    for &(kind, on, vector_bytes) in list {
                        push_action(sentinel, kind, on, vector_bytes);
                    }
                    let text = b"Undo the last thing";
                    let first = text.as_ptr() as u32;
                    vanilla_string::construct_range(button + 0xc, first, first + text.len() as u32);
                    let text_buffer: u32 = get_from_memory(button + 0xc);
                    save_to_memory(button + 0x54, 5u32);
                    take_calls();
                    let buffer = view + MAPVIEW_UNDO_BUFFER;
                    let removed = if check {
                        match pole {
                            Pole::Vanilla => unsafe { CHECK_UNDO_BUFFER.vanilla()(view as *const u32, entity as *const i32) },
                            Pole::Port => undo_buffer::check_undo_buffer(view, entity),
                            Pole::Hooked => unsafe { CHECK_UNDO_BUFFER.hooked()(view as *const u32, entity as *const i32) },
                        }
                        false
                    } else {
                        match pole {
                            Pole::Vanilla => low_byte_bool(unsafe { REMOVE_ACTION.vanilla()(buffer as *const u32, std::ptr::without_provenance(1), entity as *const i32) }),
                            Pole::Port => undo_buffer::remove_action(buffer, 1, entity),
                            Pole::Hooked => low_byte_bool(unsafe { REMOVE_ACTION.hooked()(buffer as *const u32, std::ptr::without_provenance(1), entity as *const i32) }),
                        }
                    };
                    let [begin, end, _]: [u32; 3] = get_from_memory(button + 0xc);
                    let result = (
                        removed,
                        actions_state(sentinel),
                        (begin == text_buffer, vanilla_string::range_bytes(begin, end), get_from_memory::<u32>(button + 0x54)),
                        take_calls(),
                    );
                    vanilla_string::free_buffer(button + 0xc);
                    for allocator in &allocators {
                        allocator.restore();
                    }
                    result
                });
                disables += outcome.3.len();
            }
        }
    }
    drop(installed);
    if disables == 0 {
        failures.push("the undo button was never disabled".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

// Panels.

/// Every element the panel functions hide.
const PANELS: [i32; 16] = [0x1b, 0x1c, 0xe, 0x323, 0x29, 0x10, 0xc, 0x1f, 0x1e, 8, 3, 4, 0xa, 0xf, 5, 0x22];
const MAPVIEW_RVA: u32 = 0x0023_8068;

pub(crate) fn run_panels_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UI_ACTIONS_PANELS";
    let mut failures = Vec::new();
    let elements: Vec<(i32, u32)> = PANELS.iter().map(|&id| (id, fake_element(id as u32))).collect();
    let installed = Installed::new(&elements);
    type Hide = (&'static str, unsafe extern "cdecl" fn(i32), fn(i32), unsafe extern "cdecl" fn(i32));
    let hides: [Hide; 4] = unsafe {
        [
            ("hidePlaques", HIDE_PLAQUES.vanilla(), ztui_panels::hide_plaques, HIDE_PLAQUES.hooked()),
            ("hideMiscPanels", HIDE_MISC_PANELS.vanilla(), ztui_panels::hide_misc_panels, HIDE_MISC_PANELS.hooked()),
            ("hideMultiPanels", HIDE_MULTI_PANELS.vanilla(), ztui_panels::hide_multi_panels, HIDE_MULTI_PANELS.hooked()),
            ("hideObjectPanels", HIDE_OBJECT_PANELS.vanilla(), ztui_panels::hide_object_panels, HIDE_OBJECT_PANELS.hooked()),
        ]
    };
    let mut hidden = 0;
    for (name, vanilla, port, hooked) in hides {
        for keep in PANELS.into_iter().chain([-1, 0, 0x1234]) {
            let outcome = each_pole(&mut failures, &format!("{name}({keep:#x})"), |pole| {
                take_calls();
                match pole {
                    Pole::Vanilla => unsafe { vanilla(keep) },
                    Pole::Port => port(keep),
                    Pole::Hooked => unsafe { hooked(keep) },
                }
                take_calls()
            });
            hidden += outcome.len();
        }
    }
    for (name, hide, port) in [
        ("infoplaque::hide", INFO_PLAQUE_HIDE, ztui_panels::hide_info_plaque as fn()),
        ("keeperinfo::hide", KEEPER_INFO_HIDE, ztui_panels::hide_keeper_info as fn()),
    ] {
        each_pole(&mut failures, name, |pole| {
            take_calls();
            match pole {
                Pole::Vanilla => unsafe { hide.vanilla()() },
                Pole::Port => port(),
                Pole::Hooked => unsafe { hide.hooked()() },
            }
            take_calls()
        });
    }
    drop(installed);
    if hidden == 0 {
        failures.push("nothing was hidden".to_string());
    }

    let cell = base() + MAPVIEW_RVA;
    let live_view: u32 = get_from_memory(cell);
    let view = leaked_words(0x600 / 4);
    save_to_memory(cell, view);
    for rotation in [0u32, 1, 6, u32::MAX] {
        let outcome = each_pole(&mut failures, &format!("setTempEntityRotation({rotation:#x})"), |pole| {
            save_to_memory(view + 0x370, 0x55u32);
            match pole {
                Pole::Vanilla => unsafe { SET_TEMP_ENTITY_ROTATION.vanilla()(rotation) },
                Pole::Port => ztui_panels::set_temp_entity_rotation(rotation),
                Pole::Hooked => unsafe { SET_TEMP_ENTITY_ROTATION.hooked()(rotation) },
            }
            get_from_memory::<u32>(view + 0x370)
        });
        if outcome != rotation {
            failures.push(format!("setTempEntityRotation({rotation:#x}) stored {outcome:#x}"));
        }
    }
    save_to_memory(cell, live_view);
    finish_test(test_name, failures, failure_log)
}
