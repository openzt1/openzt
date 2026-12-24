//! `BFUIMgr::getElement` and the `ZTUI` panel functions built on it, against vanilla on the live UI.

use openzt_detour::generated::{
    bfuimgr::{DISABLE_ELEMENT, ENABLE_ELEMENT, GET_ELEMENT_0},
    ztui_animalinfo::{SET_ANIMAL_ESCAPED, SET_ANIMAL_VISIBLE, SET_CAN_SELL},
    ztui_expansionselect::{DISABLE_EXPANSION_ID, ENABLE_EXPANSION_ID, GET_ANY_EXPANSIONS_DISABLED, IS_EXPANSION_DISABLED},
    ztui_general::{GET_MAPVIEW, GET_SELECTED_ENTITY},
    ztui_guestinfo::SET_GUEST_VISIBLE,
    ztui_main::UNPAUSE_GAME,
};

use crate::{
    bfuimgr,
    globals::get_module_base,
    reimplementation_tests::harness::{finish_test, write_battery_marker},
    util::{get_from_memory, save_to_memory},
    vanilla_rbtree::{rb_int_map_insert, walk_nodes},
    ztmapview, ztui_panels,
};

const ELEMENT_CACHE: u32 = 0x38;
const ELEMENT_FLAGS: u32 = 0x7c;
const SELECTED_ENTITY: u32 = 0x438;
const CAN_SELL_RVA: u32 = 0x0023_8856;
const EXPANSIONS_RVA: u32 = 0x0023_9030;
const APP_SIM_HELD_RVA: u32 = 0x0023_8148 + 0x440;

fn cached_ids() -> Vec<i32> {
    let head: u32 = get_from_memory(bfuimgr::ui_mgr() + ELEMENT_CACHE);
    walk_nodes(head).map(|node| get_from_memory(node + 0x10)).collect()
}

pub(crate) fn run_ui_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUIMGR_ZTUI_PANELS_DETOURS_ENABLED";
    let status = bfuimgr::live_support::detour_status()
        .into_iter()
        .chain(ztui_panels::live_support::detour_status())
        .chain(ztmapview::tank_placement::detour_status())
        .chain(ztmapview::undo_buffer::live_support::detour_status())
        .chain(crate::bfinternat::live_support::detour_status());
    let failures: Vec<String> = status.filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    finish_test(test_name, failures, failure_log)
}

/// `BFUIMGR_GET_ELEMENT`: every cached id and some unknown ones, against vanilla, and the cache unchanged; then
/// enabling and disabling the found elements, and the map view and selected entity.
pub(crate) fn run_bfuimgr_get_element_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUIMGR_GET_ELEMENT";
    let mut failures: Vec<String> = Vec::new();
    let ui = bfuimgr::ui_mgr() as *const u32;

    let mut ids = cached_ids();
    ids.extend([1, 0x430, 0x42f, 0xc27, 0xc2b, 0xd58, 0x1b58, 0x5974, 0x7fff_0000, -1]);
    let size_before = ids.len();
    let mut elements = Vec::new();
    for &id in &ids {
        let real = unsafe { GET_ELEMENT_0.vanilla()(ui, id) } as u32;
        let port = bfuimgr::get_element(id);
        let hooked = unsafe { GET_ELEMENT_0.hooked()(ui, id) } as u32;
        if real != port || real != hooked {
            failures.push(format!("id {id:#x}: real {real:#x}, port {port:#x}, hooked {hooked:#x}"));
        }
        if real != 0 {
            elements.push((id, real));
        }
    }
    if cached_ids().len() + 10 != size_before {
        failures.push("looking up ids changed the element cache".to_string());
    }

    let mut toggled = 0;
    for &(id, element) in elements.iter().take(60) {
        let saved: u32 = get_from_memory(element + ELEMENT_FLAGS);
        for start in [saved | 2, saved & !2] {
            for (vanilla, hooked) in [
                (unsafe { ENABLE_ELEMENT.vanilla() }, unsafe { ENABLE_ELEMENT.hooked() }),
                (unsafe { DISABLE_ELEMENT.vanilla() }, unsafe { DISABLE_ELEMENT.hooked() }),
            ] {
                let results = [vanilla, hooked].map(|call| {
                    save_to_memory(element + ELEMENT_FLAGS, start);
                    unsafe { call(id) };
                    get_from_memory::<u32>(element + ELEMENT_FLAGS)
                });
                toggled += u32::from(results[0] != start);
                if results[0] != results[1] {
                    failures.push(format!("id {id:#x} from flags {start:#x}: real {:#x}, port {:#x}", results[0], results[1]));
                }
            }
        }
        save_to_memory(element + ELEMENT_FLAGS, saved);
    }

    let (real_view, port_view) = (unsafe { GET_MAPVIEW.vanilla()() } as u32, bfuimgr::map_view());
    let (real_selected, port_selected) = (unsafe { GET_SELECTED_ENTITY.vanilla()() }, bfuimgr::selected_entity());
    if real_view != port_view || real_selected != port_selected || real_view == 0 {
        failures.push(format!("map view real {real_view:#x} port {port_view:#x}, selected real {real_selected:#x} port {port_selected:#x}"));
    }
    failures.truncate(12);
    write_battery_marker(failure_log, &format!("{test_name} coverage: ids={} found={} toggled={toggled}", ids.len(), elements.len()));
    finish_test(test_name, failures, failure_log)
}

/// The flag words of the panel elements the animal and guest functions drive.
fn panel_flags() -> Vec<u32> {
    [0xc27, 0xc2b, 0xd58]
        .map(|id| match bfuimgr::get_element(id) {
            0 => 0,
            element => get_from_memory(element + ELEMENT_FLAGS),
        })
        .to_vec()
}

fn set_panel_flags(flags: &[u32]) {
    for (id, &word) in [0xc27, 0xc2b, 0xd58].into_iter().zip(flags) {
        let element = bfuimgr::get_element(id);
        if element != 0 {
            save_to_memory(element + ELEMENT_FLAGS, word);
        }
    }
}

/// `ZTUI_ENTITY_PANELS`: the guest and animal panel functions for the selected entity and another, against vanilla,
/// over enabled and disabled buttons and both selling states.
pub(crate) fn run_ztui_entity_panels_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUI_ENTITY_PANELS";
    let mut failures: Vec<String> = Vec::new();
    let view = bfuimgr::map_view();
    if view == 0 {
        return finish_test(test_name, vec!["no map view".to_string()], failure_log);
    }
    let can_sell_at = get_module_base("zoo.exe") as u32 + CAN_SELL_RVA;
    let saved = (get_from_memory::<u32>(view + SELECTED_ENTITY), get_from_memory::<u8>(can_sell_at), panel_flags());
    let entity = 0x1000u32 as *const u32;
    save_to_memory(view + SELECTED_ENTITY, entity as u32);
    let mut changed = 0;

    type Call = Box<dyn Fn(bool)>;
    for other in [false, true] {
        let target = if other { 0x2000u32 as *const u32 } else { entity };
        for argument in [false, true] {
            let calls: [(&str, [Call; 2]); 4] = [
                ("setGuestVisible", [false, true].map(|port| Box::new(move |v| unsafe { if port { SET_GUEST_VISIBLE.hooked()(target, i8::from(v)) } else { SET_GUEST_VISIBLE.vanilla()(target, i8::from(v)) } }) as Call)),
                ("setAnimalVisible", [false, true].map(|port| Box::new(move |v| unsafe { if port { SET_ANIMAL_VISIBLE.hooked()(target, i8::from(v)) } else { SET_ANIMAL_VISIBLE.vanilla()(target, i8::from(v)) } }) as Call)),
                ("setAnimalEscaped", [false, true].map(|port| Box::new(move |v| unsafe { if port { SET_ANIMAL_ESCAPED.hooked()(target, v) } else { SET_ANIMAL_ESCAPED.vanilla()(target, v) } }) as Call)),
                ("setCanSell", [false, true].map(|port| Box::new(move |v| unsafe { if port { SET_CAN_SELL.hooked()(i8::from(v)) } else { SET_CAN_SELL.vanilla()(i8::from(v)) } }) as Call)),
            ];
            for (name, [real, port]) in calls {
                for disabled in [0u32, 2] {
                    for can_sell in [0u8, 1] {
                        let start: Vec<u32> = saved.2.iter().map(|flags| (flags & !2) | disabled).collect();
                        let run = |call: &Call| {
                            set_panel_flags(&start);
                            save_to_memory(can_sell_at, can_sell);
                            call(argument);
                            (panel_flags(), get_from_memory::<u8>(can_sell_at))
                        };
                        let (real_state, port_state) = (run(&real), run(&port));
                        changed += u32::from(real_state.0 != start);
                        if real_state != port_state {
                            failures.push(format!("{name}({argument}) other {other} disabled {disabled} canSell {can_sell}: real {real_state:x?}, port {port_state:x?}"));
                        }
                    }
                }
            }
        }
    }

    set_panel_flags(&saved.2);
    save_to_memory(view + SELECTED_ENTITY, saved.0);
    save_to_memory(can_sell_at, saved.1);
    if changed == 0 {
        failures.push("no call changed a panel element".to_string());
    }
    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}

/// A vanilla-shaped list `{next, prev, value}` over `values`, leaked; returns its sentinel.
fn leaked_list(values: &[u32]) -> u32 {
    let nodes: &'static mut Vec<[u32; 3]> = Box::leak(Box::new(vec![[0u32; 3]; values.len() + 1]));
    let base = nodes.as_ptr() as u32;
    let address = |index: usize| base + (index % (values.len() + 1)) as u32 * 12;
    for index in 0..nodes.len() {
        nodes[index] = [address(index + 1), address(index + values.len()), if index == 0 { 0 } else { values[index - 1] }];
    }
    base
}

/// `ZTUI_EXPANSION_SELECT`: the expansion rows enabled, disabled and queried against vanilla, over a stand-in list box
/// of three rows (the last expansion has none) and a stand-in expansion list; and `unpauseGame`.
pub(crate) fn run_ztui_expansion_select_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTUI_EXPANSION_SELECT";
    let mut failures: Vec<String> = Vec::new();

    // Each row: owner element at +4, disabled byte at +0x19, a list of parts at +0x20.
    let owner = Box::leak(Box::new([0u32; 0x40])).as_ptr() as u32;
    let parts = leaked_list(&[]);
    let rows: Vec<u32> = (0..3)
        .map(|_| {
            let row = Box::leak(Box::new([0u32; 0x20])).as_ptr() as u32;
            save_to_memory(row + 4, owner);
            save_to_memory(row + 0x20, parts);
            row
        })
        .collect();
    let list_box = Box::leak(Box::new([0u32; 0x400 / 4])).as_ptr() as u32;
    save_to_memory(list_box + 0x3c0, leaked_list(&rows));

    let ids = [11u32, 22, 33, 44];
    let expansions: &'static mut [[u32; 5]; 4] = Box::leak(Box::new(ids.map(|id| [id, 0, 0, 0, 0])));
    let begin = expansions.as_ptr() as u32;
    let vector = get_module_base("zoo.exe") as u32 + EXPANSIONS_RVA;
    let saved_vector: [u32; 3] = get_from_memory(vector);
    let node = rb_int_map_insert(bfuimgr::ui_mgr() + ELEMENT_CACHE, 0x5974, 0);
    let saved_element: u32 = get_from_memory(node + 0x14);

    for (count, present) in [(4u32, true), (0, true), (4, false)] {
        save_to_memory(vector, [begin, begin + count * 0x14, begin + 4 * 0x14]);
        save_to_memory(node + 0x14, if present { list_box } else { saved_element });
        if !present && saved_element != 0 {
            continue;
        }
        for initial in [0u32, 0b010, 0b100, 0b111] {
            for id in [11, 33, 44, 99] {
                for (name, real, port) in [
                    ("enable", unsafe { ENABLE_EXPANSION_ID.vanilla() }, unsafe { ENABLE_EXPANSION_ID.hooked() }),
                    ("disable", unsafe { DISABLE_EXPANSION_ID.vanilla() }, unsafe { DISABLE_EXPANSION_ID.hooked() }),
                ] {
                    let run = |call: unsafe extern "cdecl" fn(i32)| {
                        for (index, &row) in rows.iter().enumerate() {
                            save_to_memory(row + 0x19, u8::from(initial & (1 << index) != 0));
                        }
                        unsafe { call(id) };
                        rows.iter().map(|&row| get_from_memory::<u8>(row + 0x19)).collect::<Vec<_>>()
                    };
                    let (real_rows, port_rows) = (run(real), run(port));
                    if real_rows != port_rows {
                        failures.push(format!("{name}({id}) count {count} rows {initial:#b}: real {real_rows:?}, port {port_rows:?}"));
                    }
                }
                let real = unsafe { IS_EXPANSION_DISABLED.vanilla()(id) };
                let port = unsafe { IS_EXPANSION_DISABLED.hooked()(id) };
                if real != port {
                    failures.push(format!("isDisabled({id}) count {count} present {present}: real {real}, port {port}"));
                }
            }
            let real = unsafe { GET_ANY_EXPANSIONS_DISABLED.vanilla()() };
            let port = unsafe { GET_ANY_EXPANSIONS_DISABLED.hooked()() };
            if real != port {
                failures.push(format!("anyDisabled count {count} present {present}: real {real}, port {port}"));
            }
        }
    }
    save_to_memory(vector, saved_vector);
    save_to_memory(node + 0x14, saved_element);

    let held_at = get_module_base("zoo.exe") as u32 + APP_SIM_HELD_RVA;
    let held: u8 = get_from_memory(held_at);
    let elements: Vec<u32> = [0x430, 0x42f].into_iter().map(bfuimgr::get_element).filter(|&element| element != 0).collect();
    let saved_flags: Vec<u32> = elements.iter().map(|&element| get_from_memory(element + ELEMENT_FLAGS)).collect();
    let run = |port: bool| {
        for (&element, &flags) in elements.iter().zip(&saved_flags) {
            save_to_memory(element + ELEMENT_FLAGS, flags ^ 0x10);
        }
        save_to_memory(held_at, 1u8);
        unsafe { if port { UNPAUSE_GAME.hooked()() } else { UNPAUSE_GAME.vanilla()() } };
        (elements.iter().map(|&element| get_from_memory::<u32>(element + ELEMENT_FLAGS)).collect::<Vec<_>>(), get_from_memory::<u8>(held_at))
    };
    let (real_state, port_state) = (run(false), run(true));
    if real_state != port_state || real_state.1 != 0 {
        failures.push(format!("unpauseGame: real {real_state:x?}, port {port_state:x?}"));
    }
    for (&element, &flags) in elements.iter().zip(&saved_flags) {
        save_to_memory(element + ELEMENT_FLAGS, flags);
    }
    save_to_memory(held_at, held);

    failures.truncate(12);
    finish_test(&format!("{test_name} ({} pause elements)", elements.len()), failures, failure_log)
}
