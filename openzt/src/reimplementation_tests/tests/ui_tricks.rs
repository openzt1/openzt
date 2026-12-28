//! `ZTUnitType::getTrickList`, `ZTShowScriptMgr::getShowScriptItems` and the show panel's available tricks against
//! vanilla.

use std::sync::atomic::{AtomicU32, Ordering};

use openzt_detour::generated::{
    ztshowscriptmgr::GET_SHOW_SCRIPT_ITEMS,
    ztui_showpanel::UPDATE_AVAILABLE_TRICK_LIST,
    ztunittype::GET_TRICK_LIST,
};

use crate::{
    bfuimgr,
    globals::{get_module_base, globals},
    reimplementation_tests::harness::{finish_test, write_battery_marker},
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
    vanilla_list,
    vanilla_rbtree::rb_int_map_insert,
    vanilla_string,
    zthabitatmgr::ZTHabitat,
    ztui_panels::AVAIL_LIST_SELECT_CDECL,
    ztshow::script::{construct_item, list_construct, list_destroy, list_insert_item, SHOW_MGR_GET_SHOW_SCRIPT_ITEMS},
};

const ELEMENT_CACHE: u32 = 0x38;
const TRICKS: u32 = 0x1ac;
const PANEL_HABITAT_RVA: u32 = 0x0023_e44c;
const PANEL_TYPE_RVA: u32 = 0x0023_e450;
const ADD_BLOCKED_RVA: u32 = 0x0024_e808;
const SHOW_MGR_RVA: u32 = 0x0023_9008;

/// The loaded unit types with at least one trick.
fn trick_types() -> Vec<u32> {
    let cast_tag = get_module_base("zoo.exe") as u32 + 0x0023_86b0;
    let world = globals().ztworldmgr();
    let (mut slot, end) = (world.entity_type_array_start, world.entity_type_array_end);
    let mut types = Vec::new();
    while slot != end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 {
            continue;
        }
        let is_cast: unsafe extern "thiscall" fn(u32, u32) -> u8 = unsafe { virtual_method(entity_type, 0x1c) };
        if unsafe { is_cast(entity_type, cast_tag) } != 0 {
            let sentinel: u32 = get_from_memory(entity_type + TRICKS);
            if sentinel != 0 && get_from_memory::<u32>(sentinel) != sentinel {
                types.push(entity_type);
            }
        }
    }
    types
}

/// The fields and strings of every item of the list in the list object at `list`, and whether the links agree.
fn list_state(list: u32) -> Vec<(Vec<u32>, Vec<Vec<u8>>, bool)> {
    const STRINGS: [u32; 6] = [0x10, 0x1c, 0x28, 0x34, 0x64, 0x70];
    let sentinel: u32 = get_from_memory(list);
    vanilla_list::nodes(sentinel)
        .map(|node| {
            let item = node + 8;
            // `+0x48` is one byte; the three after it are padding no copy writes, so they hold the heap's leftovers.
            let word = |offset| if offset == 0x48 { u32::from(get_from_memory::<u8>(item + offset)) } else { get_from_memory(item + offset) };
            let words = (4..0x7cu32).step_by(4).filter(|&offset| !STRINGS.iter().any(|&string| (string..string + 12).contains(&offset))).map(word).collect();
            let strings = STRINGS.iter().map(|&string| (get_from_memory::<u32>(item + string)..get_from_memory::<u32>(item + string + 4)).map(get_from_memory::<u8>).collect()).collect();
            let next: u32 = get_from_memory(node);
            (words, strings, get_from_memory::<u32>(next + 4) == node)
        })
        .collect()
}

/// Appends `count` items with the trick ids from `first` to the list at `list`.
fn fill_list(list: u32, count: u32, first: u16) {
    let mut item = [0u32; 0x7c / 4];
    let at = item.as_mut_ptr() as u32;
    for index in 0..count {
        construct_item(at, index);
        save_to_memory(at + 6, first + index as u16);
        for (field, string) in [0x10u32, 0x34, 0x70].into_iter().enumerate() {
            let text = "trick".repeat((index as usize + field) % 7);
            vanilla_string::assign_range(at + string, text.as_ptr() as u32, text.as_ptr() as u32 + text.len() as u32);
        }
        list_insert_item(get_from_memory(list), at);
        crate::ztshow::script::release_item(at);
    }
}

/// `ZTUNITTYPE_GET_TRICK_LIST`: the list assignment for every pair of destination and source lengths, then
/// `getShowScriptItems` for every unit type with tricks, against vanilla.
pub(crate) fn run_get_trick_list_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUNITTYPE_GET_TRICK_LIST";
    let mut failures: Vec<String> = Vec::new();
    let unit_type = Box::leak(vec![0u32; 0x200 / 4].into_boxed_slice()).as_ptr() as u32;
    for source_count in [0u32, 1, 3] {
        for destination_count in [0u32, 1, 4] {
            list_construct(unit_type + TRICKS);
            fill_list(unit_type + TRICKS, source_count, 100);
            let run = |port: bool| {
                let mut list = 0u32;
                let out = &mut list as *mut u32 as u32;
                list_construct(out);
                fill_list(out, destination_count, 200);
                if port {
                    unsafe { GET_TRICK_LIST.hooked()(unit_type as *const u32, out as *const i32) };
                } else {
                    unsafe { GET_TRICK_LIST.vanilla()(unit_type as *const u32, out as *const i32) };
                }
                let state = list_state(out);
                list_destroy(out);
                state
            };
            let (real, port) = (run(false), run(true));
            if real != port || real.len() != source_count as usize {
                failures.push(format!("{source_count} over {destination_count}: real {real:?}, port {port:?}"));
            }
            list_destroy(unit_type + TRICKS);
        }
    }

    let types = trick_types();
    let mut copied = 0;
    for &entity_type in &types {
        let get_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, 0x20) };
        let id = unsafe { get_id(entity_type) };
        let run = |pole: u8| {
            let mut list = 0u32;
            let out = &mut list as *mut u32 as u32;
            list_construct(out);
            match pole {
                0 => unsafe { GET_SHOW_SCRIPT_ITEMS.vanilla()(out as *const u32, id) },
                1 => unsafe { GET_SHOW_SCRIPT_ITEMS.hooked()(out as *const u32, id) },
                _ => unsafe { SHOW_MGR_GET_SHOW_SCRIPT_ITEMS.hooked()(std::ptr::null(), out as *const u32, id) },
            }
            let state = list_state(out);
            list_destroy(out);
            state
        };
        let (real, port, through_mgr) = (run(0), run(1), run(2));
        copied += real.len();
        if real != port || real != through_mgr {
            failures.push(format!("type id {id:#x}: real {} items, port {} items, through the show manager {}", real.len(), port.len(), through_mgr.len()));
        }
    }
    failures.truncate(6);
    write_battery_marker(failure_log, &format!("{test_name} coverage: trick types={} tricks copied={copied}", types.len()));
    finish_test(test_name, failures, failure_log)
}

static STAND_IN_SHOW_INFO: AtomicU32 = AtomicU32::new(0);

fn stand_in_show_info(_show_mgr: u32, _id: u16) -> Option<u32> {
    Some(STAND_IN_SHOW_INFO.load(Ordering::SeqCst))
}

/// `ZTUI_AVAILABLE_TRICKS`: `availListSelect` and `updateAvailableTrickList` against vanilla, over a stand-in trick list
/// box and add button, over trick types and show habitats. A zoo with no show uses its first habitats, each behind a
/// stand-in show info: vanilla reads through the null show info of a habitat without one.
pub(crate) fn run_available_tricks_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUI_AVAILABLE_TRICKS";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    // The button's enable (`+0x68`) and disable (`+0x6c`) slots record into its own words.
    extern "thiscall" fn enable(this: u32) {
        save_to_memory(this + 0x10, get_from_memory::<u32>(this + 0x10) * 4 + 1);
    }
    extern "thiscall" fn disable(this: u32) {
        save_to_memory(this + 0x10, get_from_memory::<u32>(this + 0x10) * 4 + 2);
    }
    let leaked = |words: usize| Box::leak(vec![0u32; words].into_boxed_slice()).as_ptr() as u32;
    let vtable = leaked(0x100 / 4);
    save_to_memory(vtable + 0x68, enable as *const () as u32);
    save_to_memory(vtable + 0x6c, disable as *const () as u32);
    let button = leaked(0x80 / 4);
    save_to_memory(button, vtable);
    let list_box = leaked(0x400 / 4);
    vanilla_list::construct(list_box + 0x3c0, 0xc);
    let element = leaked(0x80 / 4);
    let parts: u32 = {
        let slot = leaked(1);
        vanilla_list::construct(slot, 0xc);
        get_from_memory(slot)
    };

    let saved: Vec<(u32, u32)> = [(0x2b67, list_box), (0x2b69, button)]
        .into_iter()
        .map(|(id, element)| {
            let node = rb_int_map_insert(bfuimgr::ui_mgr() + ELEMENT_CACHE, id, 0);
            let saved = (node, get_from_memory(node + 0x14));
            save_to_memory(node + 0x14, element);
            saved
        })
        .collect();
    let saved_globals: [u32; 3] = [PANEL_HABITAT_RVA, PANEL_TYPE_RVA, ADD_BLOCKED_RVA].map(|rva| get_from_memory(base + rva));

    let types = trick_types();
    let mgr = globals().zthabitatmgr();
    let all: Vec<u32> = (0..mgr.exhibit_array().len()).map(|index| mgr.exhibit_array().get_ptr(index)).filter(|&habitat| habitat != 0).collect();
    let mut habitats: Vec<u32> = all.iter().copied().filter(|&habitat| unsafe { ref_from_memory::<ZTHabitat>(habitat) }.zt_show_info_ptr != 0).collect();
    let shows = habitats.len();
    if habitats.is_empty() {
        habitats = all.into_iter().take(2).collect();
    }

    // Rows for the tricks of the type, plus one for no trick, each grayed every other time.
    let rows_for = |entity_type: u32| -> Vec<u32> {
        let sentinel: u32 = get_from_memory(entity_type + TRICKS);
        vanilla_list::nodes(sentinel)
            .map(|node| u32::from(get_from_memory::<u16>(node + 0xe)))
            .chain([0x7777])
            .map(|trick| {
                let row = leaked(0x40 / 4);
                save_to_memory(row + 4, element);
                save_to_memory(row + 0x1c, trick);
                save_to_memory(row + 0x20, parts);
                row
            })
            .collect()
    };

    let show_info = leaked(0x200 / 4);
    STAND_IN_SHOW_INFO.store(show_info, Ordering::SeqCst);
    if shows == 0 {
        *crate::ztshowmgr::intercept::GET_SHOW_INFO.lock().unwrap() = Some(stand_in_show_info);
    }
    let mut compared = 0;
    let mut grayed = 0;
    for &entity_type in types.iter().take(6) {
        let rows = rows_for(entity_type);
        for &row in &rows {
            vanilla_list::push_back(get_from_memory(list_box + 0x3c0), row);
        }
        save_to_memory(base + PANEL_TYPE_RVA, entity_type);
        let run = |port: bool, argument: u32, habitat: u32, selected: i32, blocked: u8| {
            save_to_memory(base + PANEL_HABITAT_RVA, habitat);
            save_to_memory(base + ADD_BLOCKED_RVA, blocked);
            save_to_memory(list_box + 0x37c, selected);
            save_to_memory(button + 0x10, 0u32);
            for (index, &row) in rows.iter().enumerate() {
                save_to_memory(row + 0x14, 0u32);
                save_to_memory(row + 0x19, (index % 2) as u8);
            }
            let argument = argument as *const i32;
            unsafe { if port { UPDATE_AVAILABLE_TRICK_LIST.hooked()(argument) } else { UPDATE_AVAILABLE_TRICK_LIST.vanilla()(argument) } };
            let states: Vec<(u32, u8)> = rows.iter().map(|&row| (get_from_memory(row + 0x14), get_from_memory(row + 0x19))).collect();
            let updated: u32 = get_from_memory(button + 0x10);
            save_to_memory(button + 0x10, 0u32);
            unsafe { if port { AVAIL_LIST_SELECT_CDECL.hooked()(selected) } else { AVAIL_LIST_SELECT_CDECL.vanilla()(selected) } };
            (states, updated, get_from_memory::<u32>(button + 0x10))
        };
        for &habitat in &habitats {
            save_to_memory(show_info + 0xa0, habitat);
            for argument in [0, entity_type, types[0]] {
                for selected in [-1, 0, 1, 500] {
                    for blocked in [0u8, 1] {
                        let real = run(false, argument, habitat, selected, blocked);
                        let port = run(true, argument, habitat, selected, blocked);
                        compared += 1;
                        grayed += u32::from(real.0.iter().any(|&(help, _)| help != 0));
                        if real != port {
                            failures.push(format!("type {entity_type:#x} habitat {habitat:#x} argument {argument:#x} row {selected} blocked {blocked}: real {real:x?}, port {port:x?}"));
                        }
                    }
                }
            }
        }
        vanilla_list::clear(get_from_memory(list_box + 0x3c0));
    }

    *crate::ztshowmgr::intercept::GET_SHOW_INFO.lock().unwrap() = None;
    for (node, element) in saved {
        save_to_memory(node + 0x14, element);
    }
    for (rva, value) in [PANEL_HABITAT_RVA, PANEL_TYPE_RVA].into_iter().zip(saved_globals) {
        save_to_memory(base + rva, value);
    }
    save_to_memory(base + ADD_BLOCKED_RVA, saved_globals[2] as u8);
    vanilla_list::destroy(list_box + 0x3c0, 0xc);
    failures.truncate(6);
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: types={} show habitats={shows} compared={compared} with help ids={grayed} show manager={:#x}", types.len(), get_from_memory::<u32>(base + SHOW_MGR_RVA)),
    );
    finish_test(test_name, failures, failure_log)
}
