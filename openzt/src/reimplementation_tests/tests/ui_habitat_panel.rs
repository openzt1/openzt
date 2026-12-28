//! `UIListBox::clear`, `UIScrollBar::recalcThumbPosition`, `ZTUI::general::getInfoImageName` and the habitat panel
//! functions against vanilla, over stand-in elements.

use std::sync::Mutex;

use openzt_detour::generated::{
    standalone::{CHECK_NAME, UPDATE_INFO_8},
    uilistbox::CLEAR,
    uiscrollbar::RECALC_THUMB_POSITION,
    ztui_general::GET_INFO_IMAGE_NAME,
    ztui_habitatinfo::REMOVE_ALL_HABITATS,
};

use crate::{
    bfuimgr,
    globals::get_module_base,
    reimplementation_tests::harness::{finish_test, write_battery_marker},
    ui_leaves,
    util::{get_from_memory, save_to_memory},
    vanilla_list, vanilla_pool,
    vanilla_rbtree::{rb_int_map_insert, walk_nodes},
};

const ELEMENT_WORDS: usize = 0x500 / 4;
const ELEMENT_FLAGS: u32 = 0x7c;
const ELEMENT_CACHE: u32 = 0x38;
const INFO_IMAGES_RVA: u32 = 0x0024_20f8;
const SELECTED_HABITAT_RVA: u32 = 0x0023_915c;
const PANEL_HABITATS_RVA: u32 = 0x0023_9160;
/// The stand-in ids: the label, the panel and its three tabs, and the two list boxes.
const PANEL_IDS: [i32; 7] = [0x10d0, 0x2bc, 0x2bd, 0x2be, 0x2bf, 0x10ea, 0x10d1];

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(entry: String) {
    CALLS.lock().unwrap().push(entry);
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

/// The id a stand-in element carries at `+0x4`.
fn id_of(element: u32) -> u32 {
    get_from_memory(element + 4)
}

extern "thiscall" fn fake_hide(this: u32) {
    record(format!("hide {:#x}", id_of(this)));
}

extern "thiscall" fn fake_show(this: u32) {
    record(format!("show {:#x}", id_of(this)));
}

extern "thiscall" fn fake_enable(this: u32) {
    record(format!("enable {:#x}", id_of(this)));
}

extern "thiscall" fn fake_disable(this: u32) {
    record(format!("disable {:#x}", id_of(this)));
}

/// Takes the string over, as the label's `setText` does.
extern "thiscall" fn fake_set_text(this: u32, begin: u32, end: u32, capacity: u32, flag: u32) {
    let text = String::from_utf8_lossy(&(begin..end).map(get_from_memory::<u8>).collect::<Vec<u8>>()).into_owned();
    record(format!("setText {:#x} {text:?} capacity {} flag {flag}", id_of(this), capacity.wrapping_sub(begin)));
    vanilla_pool::free(begin, capacity.wrapping_sub(begin));
}

extern "thiscall" fn fake_delete(this: u32, flag: u32) {
    record(format!("delete {:#x} {flag}", id_of(this)));
}

fn leaked_words(words: usize) -> u32 {
    Box::leak(vec![0u32; words].into_boxed_slice()).as_ptr() as u32
}

/// A stand-in element with the id `id` whose virtual slots record their calls.
fn fake_element(id: u32) -> u32 {
    let vtable = leaked_words(0x100 / 4);
    save_to_memory(vtable, fake_delete as *const () as u32);
    save_to_memory(vtable + 0x48, fake_hide as *const () as u32);
    save_to_memory(vtable + 0x4c, fake_show as *const () as u32);
    save_to_memory(vtable + 0x68, fake_enable as *const () as u32);
    save_to_memory(vtable + 0x6c, fake_disable as *const () as u32);
    save_to_memory(vtable + 0xc4, fake_set_text as *const () as u32);
    let element = leaked_words(ELEMENT_WORDS);
    save_to_memory(element, vtable);
    save_to_memory(element + 4, id);
    element
}

/// Puts `elements` into the element cache under `PANEL_IDS`, returning what the cache held.
fn install(elements: &[u32]) -> Vec<(u32, u32)> {
    PANEL_IDS
        .into_iter()
        .zip(elements)
        .map(|(id, &element)| {
            let node = rb_int_map_insert(bfuimgr::ui_mgr() + ELEMENT_CACHE, id, 0);
            let saved = (node, get_from_memory(node + 0x14));
            save_to_memory(node + 0x14, element);
            saved
        })
        .collect()
}

fn restore(saved: Vec<(u32, u32)>) {
    for (node, element) in saved {
        save_to_memory(node + 0x14, element);
    }
}

/// A stand-in list box holding `items` rows and, with `scroll_bar`, a stand-in scroll bar.
fn fill_list_box(list_box: u32, items: &[u32], scroll_bar: u32) {
    for &item in items {
        vanilla_list::push_back(get_from_memory(list_box + 0x3c0), item);
    }
    for (index, offset) in [0x36cu32, 0x370, 0x374, 0x37c, 0x380, 0x384].into_iter().enumerate() {
        save_to_memory(list_box + offset, index as u32 + 1);
    }
    save_to_memory(list_box + 0x368, scroll_bar);
}

/// `UILISTBOX_CLEAR`: the deletions, the reset words, the scroll bar and the freed list against vanilla.
pub(crate) fn run_list_box_clear_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UILISTBOX_CLEAR";
    let mut failures: Vec<String> = Vec::new();
    let list_box = fake_element(0x1111);
    vanilla_list::construct(list_box + 0x3c0, 0xc);
    let scroll_bar = fake_element(0x2222);
    for (rows, with_scroll_bar) in [(0u32, false), (0, true), (3, true), (20, false)] {
        let items: Vec<u32> = (0..rows).map(|row| if row == 1 { 0 } else { fake_element(0x100 + row) }).collect();
        let run = |port: bool| {
            fill_list_box(list_box, &items, if with_scroll_bar { scroll_bar } else { 0 });
            save_to_memory(scroll_bar + 0x35c, 5u32);
            save_to_memory(scroll_bar + 0x360, 9u32);
            save_to_memory(scroll_bar + ELEMENT_FLAGS, 0u32);
            save_to_memory(list_box + ELEMENT_FLAGS, 0u32);
            take_calls();
            unsafe { if port { CLEAR.hooked()(list_box as *const u32) } else { CLEAR.vanilla()(list_box as *const u32) } };
            let sentinel: u32 = get_from_memory(list_box + 0x3c0);
            let words: Vec<u32> = [0x36cu32, 0x370, 0x374, 0x37c, 0x380, 0x384, ELEMENT_FLAGS].into_iter().map(|offset| get_from_memory(list_box + offset)).collect();
            let bar: Vec<u32> = [0x35cu32, 0x360, ELEMENT_FLAGS].into_iter().map(|offset| get_from_memory(scroll_bar + offset)).collect();
            (take_calls(), words, bar, get_from_memory::<[u32; 2]>(sentinel) == [sentinel, sentinel])
        };
        let (real, port) = (run(false), run(true));
        if real != port || !real.3 {
            failures.push(format!("rows {rows} scroll bar {with_scroll_bar}: real {real:x?}, port {port:x?}"));
        }
    }
    vanilla_list::destroy(list_box + 0x3c0, 0xc);
    finish_test(test_name, failures, failure_log)
}

/// `UISCROLLBAR_THUMB_POSITION`: random ranges, positions, tracks and frames against vanilla.
pub(crate) fn run_scroll_bar_thumb_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UISCROLLBAR_THUMB_POSITION";
    let mut failures: Vec<String> = Vec::new();
    let frame = leaked_words(4);
    let frames = leaked_words(3 * 3);
    save_to_memory(frames, frame);
    save_to_memory(frames + 12, 0u32);
    save_to_memory(frames + 24, frame);
    let bar = leaked_words(ELEMENT_WORDS);
    let mut state = 0x9e37_79b9u32;
    let mut next = |range: i32| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state % (2 * range as u32 + 1)) as i32 - range
    };
    let mut moved = 0;
    for case in 0..600 {
        let words = [(0x35cu32, next(40)), (0x360, next(40)), (0x364, next(80)), (0x4c8, next(500)), (0x4cc, next(300)), (0x4d0, next(600)), (0x448, next(4).abs())];
        let bytes = [(0x36cu32, (next(1) > 0) as u8), (0x4e8, (next(3) == 0) as u8)];
        save_to_memory(frame, [next(50), next(50), next(50), next(50)]);
        let run = |port: bool| {
            for offset in (0..ELEMENT_WORDS as u32 * 4).step_by(4) {
                save_to_memory(bar + offset, 0u32);
            }
            for (offset, value) in words {
                save_to_memory(bar + offset, value);
            }
            for (offset, value) in bytes {
                save_to_memory(bar + offset, value);
            }
            save_to_memory(bar + 0x3f0, [frames, frames + 36]);
            unsafe { if port { RECALC_THUMB_POSITION.hooked()(bar as *const u32) } else { RECALC_THUMB_POSITION.vanilla()(bar as *const u32) } };
            (0..ELEMENT_WORDS as u32).map(|index| get_from_memory::<u32>(bar + index * 4)).collect::<Vec<_>>()
        };
        let (real, port) = (run(false), run(true));
        moved += u32::from(real[0x430 / 4] != 0 || real[0x434 / 4] != 0);
        if real != port {
            let differing: Vec<usize> = (0..ELEMENT_WORDS).filter(|&index| real[index] != port[index]).map(|index| index * 4).collect();
            failures.push(format!("case {case} {words:?} {bytes:?}: differ at {differing:x?}"));
        }
    }
    failures.truncate(6);
    finish_test(&format!("{test_name} ({moved} thumbs centred)"), failures, failure_log)
}

/// `ZTUI_INFO_IMAGE_NAME`: every object id in the image map and some absent ones, against vanilla.
pub(crate) fn run_info_image_name_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUI_INFO_IMAGE_NAME";
    let mut failures: Vec<String> = Vec::new();
    let head: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + INFO_IMAGES_RVA);
    let mut ids: Vec<i32> = walk_nodes(head).map(|node| get_from_memory(node + 0x10)).collect();
    let mapped = ids.len();
    let near: Vec<i32> = ids.iter().flat_map(|&id| [id.wrapping_sub(1), id.wrapping_add(1)]).collect();
    ids.extend(near);
    ids.extend([0, -1, i32::MIN, i32::MAX]);
    for &id in &ids {
        let real = unsafe { GET_INFO_IMAGE_NAME.vanilla()(id) };
        let port = ui_leaves::info_image_name(id);
        if real != port {
            failures.push(format!("id {id}: real {real:#x}, port {port:#x}"));
        }
    }
    failures.truncate(12);
    write_battery_marker(failure_log, &format!("{test_name} coverage: mapped={mapped}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTUI_HABITAT_PANEL`: `updateInfo`, `checkName` and `removeAllHabitats` against vanilla, over no selection and
/// stand-in habitats, and every combination of missing and grayed tabs.
pub(crate) fn run_habitat_panel_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUI_HABITAT_PANEL";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let elements: Vec<u32> = PANEL_IDS.into_iter().map(|id| fake_element(id as u32)).collect();
    for &list_box in &elements[5..] {
        vanilla_list::construct(list_box + 0x3c0, 0xc);
    }

    // A nameable habitat and one that is not; each has its name string at `+0x154`.
    let name = b"Stand-in Habitat";
    let habitats: Vec<u32> = [0u8, 1]
        .into_iter()
        .map(|unnamed| {
            let habitat = leaked_words(0x200 / 4);
            save_to_memory(habitat + 0x2c, unnamed);
            let begin = name.as_ptr() as u32;
            save_to_memory(habitat + 0x154, [begin, begin + name.len() as u32, begin + name.len() as u32 + 1]);
            habitat
        })
        .collect();

    let selected_at = base + SELECTED_HABITAT_RVA;
    let saved_selected: u32 = get_from_memory(selected_at);
    let panel_list: u32 = get_from_memory(base + PANEL_HABITATS_RVA);
    let saved_habitats: Vec<u32> = vanilla_list::nodes(panel_list).map(vanilla_list::value).collect();

    for selected in [0, habitats[0], habitats[1]] {
        // Each tab is absent, grayed or not, and the label is present or absent.
        for tabs in 0..27u32 {
            for label_present in [true, false] {
                let mut present = elements.clone();
                if !label_present {
                    present[0] = 0;
                }
                let states = [tabs % 3, tabs / 3 % 3, tabs / 9 % 3];
                for (index, state) in states.into_iter().enumerate() {
                    if state == 0 {
                        present[2 + index] = 0;
                    }
                }
                let saved = install(&present);
                for (name, port, vanilla) in [
                    ("updateInfo", unsafe { UPDATE_INFO_8.hooked() }, unsafe { UPDATE_INFO_8.vanilla() }),
                    ("checkName", unsafe { CHECK_NAME.hooked() }, unsafe { CHECK_NAME.vanilla() }),
                    ("removeAllHabitats", unsafe { REMOVE_ALL_HABITATS.hooked() }, unsafe { REMOVE_ALL_HABITATS.vanilla() }),
                ] {
                    // Without an element for an id the lookup would search the real UI, so only present ids are used
                    // by the list box step.
                    let run = |call: unsafe extern "stdcall" fn()| {
                        save_to_memory(selected_at, selected);
                        for (index, state) in states.into_iter().enumerate() {
                            save_to_memory(elements[2 + index] + ELEMENT_FLAGS, if state == 1 { 0x10u32 } else { 0 });
                        }
                        save_to_memory(elements[1] + ELEMENT_FLAGS, 0x10u32);
                        for &list_box in &elements[5..] {
                            vanilla_list::clear(get_from_memory(list_box + 0x3c0));
                            fill_list_box(list_box, &[fake_element(0x300)], 0);
                        }
                        vanilla_list::clear(panel_list);
                        vanilla_list::push_back(panel_list, 0x1234);
                        take_calls();
                        unsafe { call() };
                        let flags: Vec<u32> = elements[1..5].iter().map(|&element| get_from_memory(element + ELEMENT_FLAGS)).collect();
                        (take_calls(), flags, get_from_memory::<u32>(selected_at), vanilla_list::nodes(panel_list).count())
                    };
                    let (real, port) = (run(vanilla), run(port));
                    if real != port {
                        failures.push(format!("{name} selected {selected:#x} tabs {states:?} label {label_present}: real {real:x?}, port {port:x?}"));
                    }
                }
                restore(saved);
            }
        }
    }

    vanilla_list::clear(panel_list);
    for value in saved_habitats {
        vanilla_list::push_back(panel_list, value);
    }
    save_to_memory(selected_at, saved_selected);
    for &list_box in &elements[5..] {
        vanilla_list::clear(get_from_memory(list_box + 0x3c0));
        vanilla_list::destroy(list_box + 0x3c0, 0xc);
    }
    failures.truncate(8);
    finish_test(test_name, failures, failure_log)
}
