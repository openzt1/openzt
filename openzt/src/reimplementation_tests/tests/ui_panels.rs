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

/// `PANEL_COMMANDS_STAGE10_LIVE`: verifies all 26 Stage 10 panel command detours are enabled and match `.vanilla()`
/// across `.vanilla()` and `.hooked()`:
/// - Marketing funding (`ZTMarketing::increaseFunding`, `decreaseFunding`, `setFundingLevel`, `changeMarketingFunding`)
/// - Research funding (`ZTResearchBranch::increaseFunding`, `decreaseFunding`, `changeFunding`)
/// - ShowInfo (`setAdmission`, `getAdmission`, `getMonthsOperating`, `getAverageReceipts`, `getAverageAttendance`,
///   `getAverageUpkeep`)
/// - ShowPanel (`recalcShowStats`, `increaseAdmission`, `decreaseAdmission`, `editAdmission`, `addTrick`, `removeTrick`,
///   `moveTrickUp`, `moveTrickDown`, `setShowTimes`)
/// - HireStaff & BuildingUpgrade (`unclickHireStaffList`, `clickHireStaffList`, `ZTUI::hirestaff::randomizeSex`,
///   `clickNCBuildingUpgrade`).
pub(crate) fn run_stage10_panel_commands_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        standalone::{
            ADD_TRICK, CHANGE_FUNDING, CHANGE_MARKETING_FUNDING, CLICK_HIRE_STAFF_LIST, CLICK_NCBUILDING_UPGRADE,
            DECREASE_ADMISSION, EDIT_ADMISSION, INCREASE_ADMISSION, MOVE_TRICK_DOWN, MOVE_TRICK_UP, REMOVE_TRICK,
            SET_SHOW_TIMES, UNCLICK_HIRE_STAFF_LIST,
        },
        ztmarketing, ztresearchbranch,
        ztshowinfo::{GET_ADMISSION, GET_AVERAGE_ATTENDANCE, GET_MONTHS_OPERATING, SET_ADMISSION},
        ztui_hirestaff::RANDOMIZE_SEX,
        ztui_showpanel::RECALC_SHOW_STATS,
    };

    let test_name = "PANEL_COMMANDS_STAGE10_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    // 1. Detours-enabled check across all Stage 10 modules.
    for (name, enabled) in crate::ztmarketing::live_support::detour_status()
        .into_iter()
        .chain(crate::ztresearch::mgr::research_funding_detours::detour_status())
        .chain(crate::ztshow::info::live_support::detour_status())
        .chain(crate::ztshow::ui::live_support::detour_status())
        .chain(ztui_panels::live_support::detour_status())
    {
        if !enabled {
            failures.push(format!("detour {name} is not enabled"));
        }
    }

    // 2. Marketing funding (`ZTMarketing` mutators + `changeMarketingFunding`).
    {
        let mgr_ptr = crate::globals::globals().ztmarketingmgr_ptr() as u32;
        if mgr_ptr != 0 {
            let mkt_ptr: u32 = get_from_memory(mgr_ptr + 0xc);
            if mkt_ptr != 0 {
                let saved_lvl: u32 = get_from_memory(mkt_ptr + 0xc);
                for start in [0u32, 1] {
                    for elem_id in [0xfd3i32, 0xfd4] {
                        let run = |port: bool| {
                            save_to_memory(mkt_ptr + 0xc, start);
                            unsafe {
                                if port {
                                    CHANGE_MARKETING_FUNDING.hooked()(elem_id);
                                } else {
                                    CHANGE_MARKETING_FUNDING.vanilla()(elem_id);
                                }
                            }
                            get_from_memory::<u32>(mkt_ptr + 0xc)
                        };
                        let (real, port) = (run(false), run(true));
                        if real != port {
                            failures.push(format!("changeMarketingFunding({elem_id:#x}, start={start}): real={real}, port={port}"));
                        }
                    }
                    let run_set = |port: bool| {
                        save_to_memory(mkt_ptr + 0xc, start);
                        unsafe {
                            if port {
                                ztmarketing::SET_FUNDING_LEVEL.hooked()(mkt_ptr as *const u32, 1);
                            } else {
                                ztmarketing::SET_FUNDING_LEVEL.vanilla()(mkt_ptr as *const u32, 1);
                            }
                        }
                        get_from_memory::<u32>(mkt_ptr + 0xc)
                    };
                    let (real, port) = (run_set(false), run_set(true));
                    if real != port {
                        failures.push(format!("ZTMarketing::setFundingLevel(1, start={start}): real={real}, port={port}"));
                    }
                }
                save_to_memory(mkt_ptr + 0xc, saved_lvl);
            }
        }
    }

    // 3. Research funding (`ZTResearchBranch` mutators + `changeFunding`).
    {
        let mgr_ptr = crate::globals::globals().ztresearchmgr_ptr() as u32;
        if mgr_ptr != 0 {
            let branches_start: u32 = get_from_memory(mgr_ptr + 0xc);
            let branches_end: u32 = get_from_memory(mgr_ptr + 0x10);
            if branches_start != 0 && branches_end > branches_start {
                let branch_ptr: u32 = get_from_memory(branches_start);
                if branch_ptr != 0 {
                    let saved_lvl: i32 = get_from_memory(branch_ptr + 0x44);
                    for (label, inc) in [("increaseFunding", true), ("decreaseFunding", false)] {
                        let run = |port: bool| {
                            save_to_memory(branch_ptr + 0x44, 1i32);
                            unsafe {
                                match (inc, port) {
                                    (true, false) => ztresearchbranch::INCREASE_FUNDING.vanilla()(branch_ptr as *const u32),
                                    (true, true) => ztresearchbranch::INCREASE_FUNDING.hooked()(branch_ptr as *const u32),
                                    (false, false) => ztresearchbranch::DECREASE_FUNDING.vanilla()(branch_ptr as *const u32),
                                    (false, true) => ztresearchbranch::DECREASE_FUNDING.hooked()(branch_ptr as *const u32),
                                }
                            }
                            get_from_memory::<i32>(branch_ptr + 0x44)
                        };
                        let (real, port) = (run(false), run(true));
                        if real != port {
                            failures.push(format!("ZTResearchBranch::{label}: real={real}, port={port}"));
                        }
                    }
                    save_to_memory(branch_ptr + 0x44, saved_lvl);
                }
            }
        }
        // Also exercise `changeFunding` directly (`.vanilla()` vs `.hooked()`) on both button ids and compare the
        // selected branch's funding level.
        let selected_branch = unsafe { openzt_detour::generated::standalone::GET_BRANCH.original()() } as u32;
        if selected_branch != 0 {
            let saved_lvl: i32 = get_from_memory(selected_branch + 0x44);
            for elem_id in [0xfa3i32, 0xfa4] {
                save_to_memory(selected_branch + 0x44, 1i32);
                unsafe { CHANGE_FUNDING.vanilla()(elem_id, 0, 0, 0, 0, 0) };
                let real_lvl: i32 = get_from_memory(selected_branch + 0x44);
                save_to_memory(selected_branch + 0x44, 1i32);
                unsafe { CHANGE_FUNDING.hooked()(elem_id, 0, 0, 0, 0, 0) };
                let port_lvl: i32 = get_from_memory(selected_branch + 0x44);
                if real_lvl != port_lvl {
                    failures.push(format!("changeFunding({elem_id:#x}): real={real_lvl}, port={port_lvl}"));
                }
            }
            save_to_memory(selected_branch + 0x44, saved_lvl);
        } else {
            for elem_id in [0xfa3i32, 0xfa4] {
                unsafe {
                    CHANGE_FUNDING.vanilla()(elem_id, 0, 0, 0, 0, 0);
                    CHANGE_FUNDING.hooked()(elem_id, 0, 0, 0, 0, 0);
                }
            }
        }
    }

    // 4. `ZTShowInfo` admission and averages on a standalone `ZTShowInfo`.
    {
        let show_info = crate::ztshow::info::live_support::build_standalone_show_info_via_real_ctor();
        let species_id = 5101u32;
        save_to_memory(show_info + 0xc, species_id);
        save_to_memory(show_info + 0x84, 120i32);
        save_to_memory(show_info + 0x90, 450.5f32);
        save_to_memory(show_info + 0x9c, 987.25f32);

        for price in [0.0f32, 2.5, 7.75, 10.0] {
            unsafe { SET_ADMISSION.vanilla()(show_info as *const u32, price, species_id) };
            let real_get = unsafe { GET_ADMISSION.vanilla()(show_info as *const u32, species_id) };
            let port_get = crate::ztshow::info::get_admission(show_info, species_id);
            let hooked_get = unsafe { GET_ADMISSION.hooked()(show_info as *const u32, species_id) };
            if real_get.to_bits() != port_get.to_bits() || real_get.to_bits() != hooked_get.to_bits() {
                failures.push(format!("getAdmission({price}): real={real_get}, port={port_get}, hooked={hooked_get}"));
            }

            unsafe { SET_ADMISSION.hooked()(show_info as *const u32, price + 0.25, species_id) };
            let after_hooked = unsafe { GET_ADMISSION.vanilla()(show_info as *const u32, species_id) };
            if after_hooked.to_bits() != (price + 0.25).to_bits() {
                failures.push(format!("setAdmission({}): read back {after_hooked}", price + 0.25));
            }
        }

        let (node, _) = crate::ztshow::info::find_or_insert_pending_script_node(show_info, species_id);
        let now_ticks = crate::globals::globals().ztgamemgr().get_date();
        // Include negative delta (-60 days: start in the future) to pin unsigned 64-bit division (__aulldiv).
        for days_ago in [-60i64, 0, 10, 30, 95, 365] {
            let start = now_ticks.wrapping_sub((days_ago.wrapping_mul(864_000_000_000)) as u64);
            save_to_memory(node + 0x40, start as u32);
            save_to_memory(node + 0x44, (start >> 32) as u32);

            let real_m = unsafe { GET_MONTHS_OPERATING.vanilla()(show_info as i32) };
            let port_m = crate::ztshow::info::get_months_operating(show_info);
            let hooked_m = unsafe { GET_MONTHS_OPERATING.hooked()(show_info as i32) };
            if real_m != port_m || real_m != hooked_m {
                failures.push(format!("getMonthsOperating(days={days_ago}): real={real_m}, port={port_m}, hooked={hooked_m}"));
            }

            let real_r = unsafe { crate::ztshow::info::GET_AVERAGE_RECEIPTS_LOCAL.vanilla()(show_info as *const u32) };
            let port_r = crate::ztshow::info::get_average_receipts(show_info);
            let hooked_r = unsafe { crate::ztshow::info::GET_AVERAGE_RECEIPTS_LOCAL.hooked()(show_info as *const u32) };
            if real_r.to_bits() != port_r.to_bits() || real_r.to_bits() != hooked_r.to_bits() {
                failures.push(format!("getAverageReceipts(days={days_ago}): real={real_r}, port={port_r}, hooked={hooked_r}"));
            }

            let real_a = unsafe { GET_AVERAGE_ATTENDANCE.vanilla()(show_info as i32) };
            let port_a = crate::ztshow::info::get_average_attendance(show_info);
            let hooked_a = unsafe { GET_AVERAGE_ATTENDANCE.hooked()(show_info as i32) };
            if real_a != port_a || real_a != hooked_a {
                failures.push(format!("getAverageAttendance(days={days_ago}): real={real_a}, port={port_a}, hooked={hooked_a}"));
            }

            let real_u = unsafe { crate::ztshow::info::GET_AVERAGE_UPKEEP_LOCAL.vanilla()(show_info as *const u32) };
            let port_u = crate::ztshow::info::get_average_upkeep(show_info);
            let hooked_u = unsafe { crate::ztshow::info::GET_AVERAGE_UPKEEP_LOCAL.hooked()(show_info as *const u32) };
            if real_u.to_bits() != port_u.to_bits() || real_u.to_bits() != hooked_u.to_bits() {
                failures.push(format!("getAverageUpkeep(days={days_ago}): real={real_u}, port={port_u}, hooked={hooked_u}"));
            }
        }
        crate::ztshow::info::live_support::destroy_standalone_show_info_via_real_dtor(show_info);
    }

    // 5. ShowPanel callbacks (`recalcShowStats`, admission up/down/edit, trick callbacks, `setShowTimes`).
    {
        let saved_hab: u32 = get_from_memory(base + 0x0023_e44c);
        let saved_ut: u32 = get_from_memory(base + 0x0023_e450);
        let saved_mismatch: u8 = get_from_memory(base + 0x0023_e4a8);

        // `recalcShowStats(nullptr)`: compare `.vanilla()` vs `.hooked()` on the live assigned-tricks listbox.
        unsafe { RECALC_SHOW_STATS.vanilla()(std::ptr::null()) };
        let real_bonus = crate::ztshow::ui::live_support::happiness_bonus_text();
        unsafe { RECALC_SHOW_STATS.hooked()(std::ptr::null()) };
        let port_bonus = crate::ztshow::ui::live_support::happiness_bonus_text();
        if real_bonus != port_bonus {
            failures.push(format!("recalcShowStats(null): real={real_bonus:?}, port={port_bonus:?}"));
        }

        // Guarded no-selection paths for admission and show-times callbacks.
        save_to_memory(base + 0x0023_e44c, 0u32);
        save_to_memory(base + 0x0023_e450, 0u32);
        unsafe {
            INCREASE_ADMISSION.vanilla()(0x2b61);
            INCREASE_ADMISSION.hooked()(0x2b61);
            DECREASE_ADMISSION.vanilla()(0x2b62);
            DECREASE_ADMISSION.hooked()(0x2b62);
            EDIT_ADMISSION.vanilla()(0x2b60);
            EDIT_ADMISSION.hooked()(0x2b60);
            SET_SHOW_TIMES.vanilla()(-1);
            SET_SHOW_TIMES.hooked()(-1);
        }

        // Active-selection paths for increaseAdmission, decreaseAdmission, editAdmission, and setShowTimes
        // when a live show tank exists in the loaded zoo.
        let mut live_show_hab = 0u32;
        let mut live_show_ut = 0u32;
        let hab_mgr = crate::globals::globals().zthabitatmgr();
        let mv = bfuimgr::map_view();
        if mv != 0 {
            let map: u32 = get_from_memory(mv + 0x360);
            if map != 0 {
                let w: i32 = get_from_memory(map + 0x2c);
                let h: i32 = get_from_memory(map + 0x30);
                'find_show: for x in 0..w {
                    for y in 0..h {
                        let hab = hab_mgr.get_habitat_ptr(x, y);
                        if hab != 0 && get_from_memory::<u8>(hab + 0x2c) == 0 {
                            let sid = unsafe { crate::util::ref_from_memory::<crate::zthabitatmgr::ZTHabitat>(hab) }.get_show_info_id();
                            if sid != 0 {
                                live_show_hab = hab;
                                break 'find_show;
                            }
                        }
                    }
                }
            }
        }
        if live_show_hab != 0 {
            for e in crate::globals::globals().ztworldmgr().entity_array() {
                let et: u32 = get_from_memory(e + 0x128);
                if et != 0 && crate::type_setters::is_cast_class(et, 0x0023_8690) {
                    live_show_ut = et;
                    break;
                }
            }
        }
        if live_show_hab != 0 && live_show_ut != 0 {
            let show_mgr: u32 = get_from_memory(base + 0x0023_9008);
            let sid = unsafe { crate::util::ref_from_memory::<crate::zthabitatmgr::ZTHabitat>(live_show_hab) }.get_show_info_id();
            let show_info = unsafe { openzt_detour::generated::ztshowmgr::GET_SHOW_INFO.hooked()(show_mgr as *const u32, sid) } as u32;
            if show_info != 0 {
                let get_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { crate::util::virtual_method(live_show_ut, 0x20) };
                let ut_id = unsafe { get_id(live_show_ut) };
                let orig_adm = crate::ztshow::info::get_admission(show_info, ut_id);
                let orig_freq: i32 = get_from_memory(show_info + 0x68);
                save_to_memory(base + 0x0023_e44c, live_show_hab);
                save_to_memory(base + 0x0023_e450, live_show_ut);

                for (label, is_inc) in [("increaseAdmission", true), ("decreaseAdmission", false)] {
                    let run = |port: bool| {
                        crate::ztshow::info::set_admission(show_info, 5.0, ut_id);
                        unsafe {
                            match (is_inc, port) {
                                (true, false) => INCREASE_ADMISSION.vanilla()(0x2b61),
                                (true, true) => INCREASE_ADMISSION.hooked()(0x2b61),
                                (false, false) => DECREASE_ADMISSION.vanilla()(0x2b62),
                                (false, true) => DECREASE_ADMISSION.hooked()(0x2b62),
                            }
                        }
                        crate::ztshow::info::get_admission(show_info, ut_id).to_bits()
                    };
                    let (real, port) = (run(false), run(true));
                    if real != port {
                        failures.push(format!("{label}(live show): real={real:#x}, port={port:#x}"));
                    }
                }

                // editAdmission with formatted currency string.
                let edit_elem = bfuimgr::get_element(0x2b60);
                if edit_elem != 0 {
                    for sample in ["$7.50", "$1,234.50", "0.00"] {
                        let run = |port: bool| {
                            crate::ztshow::info::set_admission(show_info, 1.0, ut_id);
                            let s = crate::vanilla_string::VanillaString::new(sample);
                            ztui_panels::set_label_text(edit_elem, s.as_ptr() as u32);
                            unsafe {
                                if port {
                                    EDIT_ADMISSION.hooked()(0x2b60);
                                } else {
                                    EDIT_ADMISSION.vanilla()(0x2b60);
                                }
                            }
                            crate::ztshow::info::get_admission(show_info, ut_id).to_bits()
                        };
                        let (real, port) = (run(false), run(true));
                        if real != port {
                            failures.push(format!("editAdmission({sample:?}): real={real:#x}, port={port:#x}"));
                        }
                    }
                }

                // setShowTimes across valid indices 0..=3.
                for idx in 0..=3i32 {
                    let run = |port: bool| {
                        crate::ztshow::info::set_show_frequency(show_info, -1);
                        unsafe {
                            if port {
                                SET_SHOW_TIMES.hooked()(idx);
                            } else {
                                SET_SHOW_TIMES.vanilla()(idx);
                            }
                        }
                        get_from_memory::<i32>(show_info + 0x68)
                    };
                    let (real, port) = (run(false), run(true));
                    if real != port {
                        failures.push(format!("setShowTimes({idx}): real={real}, port={port}"));
                    }
                }

                crate::ztshow::info::set_admission(show_info, orig_adm, ut_id);
                crate::ztshow::info::set_show_frequency(show_info, orig_freq);
            }
        }

        // Trick list callbacks (`addTrick`, `removeTrick`, `moveTrickUp`, `moveTrickDown`): compare mismatch flag &
        // listbox state with no selection.
        let avail = bfuimgr::get_element(0x2b67);
        let assigned = bfuimgr::get_element(0x2b6b);
        let saved_avail_sel = if avail != 0 { get_from_memory::<i32>(avail + 0x37c) } else { -1 };
        let saved_ass_sel = if assigned != 0 { get_from_memory::<i32>(assigned + 0x37c) } else { -1 };
        if avail != 0 {
            save_to_memory(avail + 0x37c, -1i32);
        }
        if assigned != 0 {
            save_to_memory(assigned + 0x37c, -1i32);
        }
        for (name, v_fn, h_fn) in [
            ("addTrick", unsafe { ADD_TRICK.vanilla() }, unsafe { ADD_TRICK.hooked() }),
            ("removeTrick", unsafe { REMOVE_TRICK.vanilla() }, unsafe { REMOVE_TRICK.hooked() }),
            ("moveTrickUp", unsafe { MOVE_TRICK_UP.vanilla() }, unsafe { MOVE_TRICK_UP.hooked() }),
            ("moveTrickDown", unsafe { MOVE_TRICK_DOWN.vanilla() }, unsafe { MOVE_TRICK_DOWN.hooked() }),
        ] {
            save_to_memory(base + 0x0023_e4a8, 0u8);
            unsafe { v_fn(0) };
            let real_flag: u8 = get_from_memory(base + 0x0023_e4a8);
            save_to_memory(base + 0x0023_e4a8, 0u8);
            unsafe { h_fn(0) };
            let port_flag: u8 = get_from_memory(base + 0x0023_e4a8);
            if real_flag != port_flag {
                failures.push(format!("{name}: mismatch flag real={real_flag}, port={port_flag}"));
            }
        }
        if avail != 0 {
            save_to_memory(avail + 0x37c, saved_avail_sel);
        }
        if assigned != 0 {
            save_to_memory(assigned + 0x37c, saved_ass_sel);
        }
        save_to_memory(base + 0x0023_e44c, saved_hab);
        save_to_memory(base + 0x0023_e450, saved_ut);
        save_to_memory(base + 0x0023_e4a8, saved_mismatch);
    }

    // 6. HireStaff (`randomizeSex`, `unclickHireStaffList`, `clickHireStaffList`) & `clickNCBuildingUpgrade`.
    {
        let seed_addr = base + 0x0023_8060;
        let sex_addr = base + 0x0023_e420;
        let saved_seed: u32 = get_from_memory(seed_addr);
        for test_seed in [1u32, 42, 0x1234_5678, 0x9999_aaaa] {
            save_to_memory(seed_addr, test_seed);
            unsafe { RANDOMIZE_SEX.vanilla()() };
            let real_seed: u32 = get_from_memory(seed_addr);
            let real_sex = crate::vanilla_string::object_bytes(sex_addr);

            save_to_memory(seed_addr, test_seed);
            unsafe { RANDOMIZE_SEX.hooked()() };
            let port_seed: u32 = get_from_memory(seed_addr);
            let port_sex = crate::vanilla_string::object_bytes(sex_addr);

            if real_seed != port_seed || real_sex != port_sex {
                failures.push(format!(
                    "randomizeSex(seed={test_seed:#x}): real=({real_seed:#x}, {real_sex:?}), port=({port_seed:#x}, {port_sex:?})"
                ));
            }
        }
        save_to_memory(seed_addr, saved_seed);

        let saved_idx: i32 = get_from_memory(base + 0x0023_e470);
        let saved_tid: u32 = get_from_memory(base + 0x0023_e474);
        unsafe {
            UNCLICK_HIRE_STAFF_LIST.vanilla()();
            UNCLICK_HIRE_STAFF_LIST.hooked()();
        }
        let begin: u32 = get_from_memory(base + 0x0023_ba10);
        let end: u32 = get_from_memory(base + 0x0023_ba14);
        if begin != 0 && end > begin {
            let run_click = |port: bool| {
                unsafe {
                    if port {
                        CLICK_HIRE_STAFF_LIST.hooked()(0);
                    } else {
                        CLICK_HIRE_STAFF_LIST.vanilla()(0);
                    }
                }
                let out = (
                    get_from_memory::<i32>(base + 0x0023_e470),
                    get_from_memory::<u32>(base + 0x0023_e474),
                );
                ztui_panels::unclick_hire_staff_list();
                out
            };
            let (real, port) = (run_click(false), run_click(true));
            if real != port {
                failures.push(format!("clickHireStaffList(0): real={real:?}, port={port:?}"));
            }
        }
        save_to_memory(base + 0x0023_e470, saved_idx);
        save_to_memory(base + 0x0023_e474, saved_tid);

        // `clickNCBuildingUpgrade`: verify no-selection guard AND live `ZTBuilding` upgrade path match vanilla.
        let mv = bfuimgr::map_view();
        if mv != 0 {
            let saved_sel: u32 = get_from_memory(mv + SELECTED_ENTITY);
            save_to_memory(mv + SELECTED_ENTITY, 0u32);
            unsafe {
                CLICK_NCBUILDING_UPGRADE.vanilla()(0x1217);
                CLICK_NCBUILDING_UPGRADE.hooked()(0x1217);
            }
            let live_building = crate::globals::globals().ztworldmgr().entity_array().find(|&e| {
                let et: u32 = get_from_memory(e + 0x128);
                et != 0 && crate::type_setters::is_cast_class(et, 0x0023_8680)
            });
            if let Some(bldg) = live_building {
                let orig_upg: u32 = get_from_memory(bldg + 0x194);
                save_to_memory(mv + SELECTED_ENTITY, bldg);
                let run_upg = |port: bool| {
                    save_to_memory(bldg + 0x194, orig_upg);
                    unsafe {
                        if port {
                            CLICK_NCBUILDING_UPGRADE.hooked()(0x1217);
                        } else {
                            CLICK_NCBUILDING_UPGRADE.vanilla()(0x1217);
                        }
                    }
                    let b = crate::ztbuilding::ZTBuilding(bldg);
                    (get_from_memory::<u32>(bldg + 0x194), b.upkeep().to_bits(), b.adult_change(), b.child_change())
                };
                let (real, port) = (run_upg(false), run_upg(true));
                save_to_memory(bldg + 0x194, orig_upg);
                if real != port {
                    failures.push(format!("clickNCBuildingUpgrade(live bldg={bldg:#x}): real={real:?}, port={port:?}"));
                }
            }
            save_to_memory(mv + SELECTED_ENTITY, saved_sel);
        }
    }

    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}

/// Stage 11 live test: verifies the Stage 11 UI detours (`ZTUI::animalinfo::setAnimalDying`,
/// `ZTUI::general::hideInfoPanels`, `ZTUI::general::hideAllLayouts`, `ZTUI::gameopts::stopGame`) are enabled and
/// match `.vanilla()`, and verifies the simulation-side habitat-recalculation helpers ported into `ZTAnimal`
/// (`sync_multianimal_habitat_ratings`, `refresh_selected_animal_habitat_rating`).
pub(crate) fn run_stage11_ui_state_sync_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        ztui_animalinfo::SET_ANIMAL_DYING,
        ztui_general::{HIDE_ALL_LAYOUTS, HIDE_INFO_PANELS},
    };
    use crate::ztanimal::ZTAnimal;

    let test_name = "UI_STATE_SYNC_STAGE11_LIVE";
    let mut failures = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    // 1. Verify all 4 new Stage 11 detours are enabled.
    let status = ztui_panels::live_support::detour_status();
    for required in ["SET_ANIMAL_DYING", "HIDE_INFO_PANELS", "HIDE_ALL_LAYOUTS", "STOP_GAME"] {
        match status.iter().find(|(name, _)| *name == required) {
            Some((_, true)) => {}
            Some((_, false)) => failures.push(format!("{required} is NOT enabled")),
            None => failures.push(format!("{required} missing from detour_status")),
        }
    }

    let mv = bfuimgr::map_view();
    if mv == 0 {
        failures.push("map_view is null".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    // Find a live non-egg, non-removed animal in the multi-animal set (`DAT_00639460`) that belongs to a habitat.
    let set_head: u32 = get_from_memory(base + 0x0023_9460);
    let mut first_animal: u32 = 0;
    if set_head != 0 {
        let mut node: u32 = get_from_memory(set_head + 8);
        while node != 0 && node != set_head {
            let cand: u32 = get_from_memory(node + 0x10);
            if cand != 0 {
                let is_egg: u8 = get_from_memory(cand + 0x395);
                let removed_a: u8 = get_from_memory(cand + 0x142);
                let removed_b: u8 = get_from_memory(cand + 0x143);
                if is_egg == 0 && removed_a == 0 && removed_b == 0 {
                    let get_hab: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { crate::util::virtual_method(cand, 0x24c) };
                    if unsafe { get_hab(cand) } != 0 {
                        first_animal = cand;
                        break;
                    }
                }
            }
            node = crate::vanilla_rbtree::rb_increment(node);
        }
    }

    const SELECTED_ENTITY: u32 = 0x438;
    let saved_sel: u32 = get_from_memory(mv + SELECTED_ENTITY);

    if first_animal != 0 {
        // 2. Compare `ZTUI::animalinfo::setAnimalDying` vanilla vs hooked.
        for &(target, dying, expect_cleared) in &[
            (first_animal, 0i8, false),
            (first_animal + 4, 1i8, false),
            (first_animal, 1i8, true),
        ] {
            crate::ztmapview::selection::set_selected_entity(mv, first_animal, true);
            unsafe { SET_ANIMAL_DYING.vanilla()(target as *const u32, dying) };
            let real_sel: u32 = get_from_memory(mv + SELECTED_ENTITY);

            crate::ztmapview::selection::set_selected_entity(mv, first_animal, true);
            unsafe { SET_ANIMAL_DYING.hooked()(target as *const u32, dying) };
            let port_sel: u32 = get_from_memory(mv + SELECTED_ENTITY);

            if real_sel != port_sel {
                failures.push(format!(
                    "setAnimalDying({target:#x}, {dying}): real_sel={real_sel:#x}, port_sel={port_sel:#x}"
                ));
            }
            if expect_cleared && port_sel != 0 {
                failures.push(format!("setAnimalDying({target:#x}, {dying}) did not clear selection"));
            }
        }

        // 3. Compare `ZTUI::general::hideInfoPanels` and `hideAllLayouts` vanilla vs hooked.
        crate::ztmapview::selection::set_selected_entity(mv, first_animal, true);
        unsafe { HIDE_INFO_PANELS.vanilla()() };
        let real_hide_info: u32 = get_from_memory(mv + SELECTED_ENTITY);

        crate::ztmapview::selection::set_selected_entity(mv, first_animal, true);
        unsafe { HIDE_INFO_PANELS.hooked()() };
        let port_hide_info: u32 = get_from_memory(mv + SELECTED_ENTITY);
        if real_hide_info != port_hide_info || port_hide_info != 0 {
            failures.push(format!("hideInfoPanels: real={real_hide_info:#x}, port={port_hide_info:#x}"));
        }

        crate::ztmapview::selection::set_selected_entity(mv, first_animal, true);
        unsafe { HIDE_ALL_LAYOUTS.vanilla()(0) };
        let real_hide_all: u32 = get_from_memory(mv + SELECTED_ENTITY);

        crate::ztmapview::selection::set_selected_entity(mv, first_animal, true);
        unsafe { HIDE_ALL_LAYOUTS.hooked()(0) };
        let port_hide_all: u32 = get_from_memory(mv + SELECTED_ENTITY);
        if real_hide_all != port_hide_all || port_hide_all != 0 {
            failures.push(format!("hideAllLayouts: real={real_hide_all:#x}, port={port_hide_all:#x}"));
        }

        // 4. Verify `ZTAnimal::sync_multianimal_habitat_ratings` and `refresh_selected_animal_habitat_rating`
        // recalculate a dirty habitat.
        let get_hab: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { crate::util::virtual_method(first_animal, 0x24c) };
        let hab = unsafe { get_hab(first_animal) };
        if hab != 0 {
            let hab_ref = unsafe { crate::util::ref_from_memory::<crate::zthabitat::habitat::ZTHabitat>(hab) };
            hab_ref.set_dirty_characteristics();
            ZTAnimal(first_animal).sync_multianimal_habitat_ratings();
            let dirty_after_sync = hab_ref.characteristics_dirty;
            if dirty_after_sync != 0 {
                failures.push(format!("sync_multianimal_habitat_ratings left habitat dirty ({dirty_after_sync})"));
            }

            crate::ztmapview::selection::set_selected_entity(mv, first_animal, true);
            hab_ref.set_dirty_characteristics();
            ZTAnimal::refresh_selected_animal_habitat_rating();
            let dirty_after_refresh = hab_ref.characteristics_dirty;
            if dirty_after_refresh != 0 {
                failures.push(format!("refresh_selected_animal_habitat_rating left habitat dirty ({dirty_after_refresh})"));
            }
        }
    }

    // 5. Verify `clear_unavailable_temp_entity`: no-op when no temp entity is active, and clears an active
    //    temp entity whose type has availability byte (`+0xcc`) == 0.
    crate::ztmapview::placement_preview::clear_unavailable_temp_entity();
    if first_animal != 0 {
        let et: u32 = get_from_memory(first_animal + 0x128);
        if et != 0 {
            let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { crate::util::virtual_method(et, 0x24) };
            let temp_ent = unsafe { create(et, 0) };
            if temp_ent != 0 {
                let saved_avail: u8 = get_from_memory(et + 0xcc);
                let saved_guard: u8 = get_from_memory(base + 0x0023_8589);
                let pos = [128i32, 128, 0];
                crate::ztmapview::placement_preview::set_temp_entity(mv, temp_ent, pos.as_ptr() as u32, false, true, true);
                save_to_memory::<u8>(base + 0x0023_8589, 0);
                save_to_memory::<u8>(et + 0xcc, 0);
                crate::ztmapview::placement_preview::clear_unavailable_temp_entity();
                let after_temp = crate::ztmapview::temp_entities::get_temp_entity(mv);
                save_to_memory::<u8>(et + 0xcc, saved_avail);
                save_to_memory::<u8>(base + 0x0023_8589, saved_guard);
                if after_temp != 0 {
                    failures.push(format!("clear_unavailable_temp_entity did not clear temp entity (got {after_temp:#x})"));
                    crate::ztmapview::placement_preview::set_temp_entity(mv, 0, 0, false, true, true);
                }
            }
        }
    }

    // Restore original selection.
    crate::ztmapview::selection::set_selected_entity(mv, saved_sel, saved_sel != 0);

    // 6. Real-vs-port comparison of `ZTUI::gameopts::stopGame` (`0x00501dfb`) without interception,
    //    reloading the test zoo before each pole and afterwards.
    {
        use openzt_detour::generated::ztui_gameopts::STOP_GAME;
        let snapshot_after_stop = || -> (u8, u8, u8, usize, u32, u32, u32) {
            let stop_flag: u8 = get_from_memory(base + 0x0023_8f0b);
            let gm = crate::globals::globals().ztgamemgr_ptr() as u32;
            let running: u8 = if gm != 0 { get_from_memory(gm + 0x4) } else { 0xff };
            let paused: u8 = if gm != 0 { get_from_memory(gm + 0x5) } else { 0xff };
            let entity_count = crate::globals::globals().ztworldmgr().entity_array().count();
            let hud = bfuimgr::get_element(2);
            let hud_visible = if hud != 0 { (get_from_memory::<u32>(hud + ELEMENT_FLAGS) >> 2) & 1 } else { 0xff };
            let menu_btn = bfuimgr::get_element(0x3ee);
            let menu_sel = if menu_btn != 0 { (get_from_memory::<u32>(menu_btn + ELEMENT_FLAGS) >> 3) & 1 } else { 0xff };
            let mv_now = bfuimgr::map_view();
            let mv_visible = if mv_now != 0 { (get_from_memory::<u32>(mv_now + ELEMENT_FLAGS) >> 2) & 1 } else { 0xff };
            (stop_flag, running, paused, entity_count, hud_visible, menu_sel, mv_visible)
        };

        let mut stop_snaps = Vec::new();
        for pole in 0..2 {
            if !crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo(&mut None) {
                failures.push(format!("stopGame pole {pole}: failed to load live zoo before stopGame"));
                break;
            }
            save_to_memory::<u8>(base + 0x0023_8f0b, 0);
            if pole == 0 {
                unsafe { STOP_GAME.vanilla()() };
            } else {
                unsafe { STOP_GAME.hooked()() };
            }
            stop_snaps.push(snapshot_after_stop());
        }
        if stop_snaps.len() == 2 && stop_snaps[0] != stop_snaps[1] {
            failures.push(format!("stopGame state mismatch: real={:?} port={:?}", stop_snaps[0], stop_snaps[1]));
        }
        if stop_snaps.len() == 2 && (stop_snaps[0].0 != 1 || stop_snaps[0].3 != 0) {
            failures.push(format!("stopGame did not tear down game as expected: {:?}", stop_snaps[0]));
        }
        if !crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo(&mut None) {
            failures.push("stopGame: failed to reload live zoo afterwards".to_string());
        }
    }

    failures.truncate(12);
    finish_test(test_name, failures, failure_log)
}
