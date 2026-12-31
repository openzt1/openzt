//! Live comparison tests for `ztscenario::ztscenariomgr`: `ZTScenarioMgr`'s `setCash`, `addCash`, `beginScenario`,
//! `resumeScenario`, `prepareScenario`, `endScenario`, `commonSetup`'s read-only helpers and its destructor, run against real
//! vanilla.
//!
//! Managers are standalone blocks built by vanilla's own `BFScenarioMgr` constructor (the live `GLOBAL_ZTScenarioMgr` is never
//! touched), as in `bfscenariomgr.rs`. The vanilla pole switches the `ztscenario::ztscenariomgr` detours off; the port pole runs the
//! hooked addresses. A fixture's vtable can be a copy, so `ZTScenarioMgr::prepareScenario` builds real goals, or `loadScenario` and
//! `beginScenario` only record what `endScenario` asks of them.
//!
//! `beginScenario`'s success path is covered directly by `ZTSCENARIOMGR_BEGIN_SCENARIO_REAL_VS_PORT` (a synthetic `.scn`
//! loading a prepared fixture zoo across every `[start]` reset key and cash path); `commonSetup` is covered directly by
//! `ZTSCENARIOMGR_COMMON_SETUP_REAL_VS_PORT`, which reloads the test zoo between poles and restores global state that a reload
//! does not reset.
//! `endScenario`'s `[completion] unlock` loop and "yes" confirmation branch (`gameopts::stopGame` + follow-up panel `show`) are
//! covered via `unlock_entity_recorder`, `stop_game_recorder` and `alert_recorder`.

use std::{collections::HashSet, ffi::CString, sync::Mutex};

use openzt_detour::generated::{
    bfconfigfile::ATTEMPT_0,
    bfscenariomgr::{CONSTRUCTOR, GET_DEFAULT_EXPANSION_ID, GET_EXPANSION_LOCKED, GET_NAME_1, LOAD_SCENARIO_0},
    bfuimgr::GET_ELEMENT_0,
    standalone::{FCLOSE, FOPEN, OPERATOR_NEW},
    ztmarketingmgr::LOAD_CONFIGURATIONS,
    ztresearchmgr::{CLEAR_BRANCHES, LOAD_BRANCHES},
    ztscenariogoal::RESTORE_UI,
    ztscenariomgr::{ADD_CASH, BEGIN_SCENARIO, COMMON_SETUP, DESTRUCTOR, END_SCENARIO, PREPARE_SCENARIO, RESUME_SCENARIO, SET_CASH},
    ztui_expansionselect::{ENABLE_EXPANSION_ID, SET_EXPANSION_ID},
    ztworldmgr::{REMOVE_TRANSIENTS, RESTORE_ALL_TANK_OWNED_TRANSIENTS, SAVE as ZTWORLDMGR_SAVE},
};

use super::{
    bfscenariomgr::{build_goals, compare, freelist_growth, freelist_lengths, goal_state, goal_vector, manager_pair, module_address, new_manager, observe, poles, reset, set_path, tree_paths, vtable_copy, Vtable, BFMGR_VTABLE_RVA, GOAL_CONFIG, MANAGER_WORDS},
    ztscenariogoals::LoadedConfig,
};
use crate::{
    ztmarketing::live_support::CAPTURED_MARKETING_PATH,
    detour_toggles,
    globals::globals,
    owned_strings,
    reimplementation_tests::{
        alert_recorder,
        battery::detour_zoo_main::run_load_live_zoo,
        display_message_recorder,
        harness::finish_test,
        scenario_dialog_recorder,
        scenario_key_recorder,
        stop_game_recorder,
        synthetic_config::SyntheticConfig,
        ui_click_recorder,
        unlock_entity_recorder,
    },
    util::{get_from_memory, save_to_memory},
    vanilla_string::{c_string_bytes, object_bytes},
    ztanimal::ANIMAL_TYPE_TAG_RVA,
    ztbuilding::building_offsets,
    ztguest::{guest_offsets, GUEST_TYPE_TAG_RVA},
    zthabitat::support::write_raw_bytes,
    ztmegatilemgr::entity_type_matches,
    ztworld::mgr::stores::counter_map,
    ztscenario::{
        display::restore_ui,
        manager::{add_goal, mgr_offsets, slot, tree_next},
        ui_triggers::live_support as ui_triggers_support,
        ztscenariomgr::{free_extra_configs, live_support},
    },
};

const GAME_MGR_SIZE: usize = 0x11b0;
const GLOBAL_ZTGAMEMGR_RVA: u32 = 0x0063_8048 - 0x40_0000;
const RESULT_TEXT_ID_RVA: u32 = 0x0063_b944 - 0x40_0000;
const RESULT_CONTROL_ID_RVA: u32 = 0x0063_885a - 0x40_0000;
const RESULT_ELEMENT_BASE: i32 = 0xb090;
const SCENARIO_PATH_GLOBALS: [(&str, u32); 7] = [
    ("scn01a", 0x0064_60e8),
    ("scn01", 0x0064_60ec),
    ("scn02", 0x0064_610c),
    ("scn19", 0x0064_6188),
    ("scn27", 0x0064_61a8),
    ("scn28", 0x0064_612c),
    ("scn28b", 0x0064_614c),
];
const FREEFORM_PATHS: [&str; 3] = ["freeform/beach.scn", "freeform/med_kids.scn", "freeform/ancient.scn"];

fn is_zt_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::ztscenariomgr::")
}

/// Switches the `ZTScenarioMgr` detours off until dropped, so vanilla's methods run.
struct VanillaZtManager;

impl VanillaZtManager {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_zt_detour);
        VanillaZtManager
    }
}

impl Drop for VanillaZtManager {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_zt_detour);
    }
}

fn with_zt<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaZtManager::new);
    body()
}

fn snapshot(address: u32, length: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; length];
    unsafe { std::ptr::copy_nonoverlapping(address as *const u8, bytes.as_mut_ptr(), length) };
    bytes
}

fn restore(address: u32, bytes: &[u8]) {
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), address as *mut u8, bytes.len()) };
}

fn pointer_string(rva_address: u32) -> Vec<u8> {
    c_string_bytes(get_from_memory::<u32>(module_address(rva_address - 0x40_0000)))
}

fn load(mgr: u32, path: &[u8], port: bool) -> bool {
    let path = CString::new(path.to_vec()).expect("scenario path has no NUL");
    with_zt(port, || unsafe { LOAD_SCENARIO_0.hooked()(mgr as *const u32, path.as_ptr()) })
}

/// ZTSCENARIOMGR_DETOURS_ENABLED: the `ZTScenarioMgr` detours are installed.
pub(crate) fn run_ztscenariomgr_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures: Vec<String> = status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 12 {
        failures.push(format!("expected 12 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOMGR_CASH_REAL_VS_PORT: `setCash` and `addCash` over amounts that round differently as floats; the whole `ZTGameMgr` is
/// compared after each run and restored.
pub(crate) fn run_ztscenariomgr_cash_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_CASH_REAL_VS_PORT";
    let game_mgr = get_from_memory::<u32>(module_address(GLOBAL_ZTGAMEMGR_RVA));
    let saved = snapshot(game_mgr, GAME_MGR_SIZE);
    let mut failures = Vec::new();
    let mut changed = 0;
    for amount in [0.0f32, 1.0, -1.0, 500.5, -250.25, 0.1, 16_777_217.0, 1.0e9, -3.4e8, f32::MIN_POSITIVE, f32::MAX] {
        for operation in ["setCash", "addCash"] {
            let mut outcomes = Vec::new();
            for (port, _) in poles() {
                restore(game_mgr, &saved);
                with_zt(port, || unsafe {
                    if operation == "setCash" {
                        SET_CASH.hooked()(amount);
                    } else {
                        ADD_CASH.hooked()(amount);
                    }
                });
                outcomes.push(snapshot(game_mgr, GAME_MGR_SIZE));
            }
            restore(game_mgr, &saved);
            if outcomes[0] != saved {
                changed += 1;
            }
            if outcomes[0] != outcomes[1] {
                let differing = outcomes[0].iter().zip(&outcomes[1]).filter(|(a, b)| a != b).count();
                failures.push(format!("{operation}({amount}): {differing} game manager bytes differ between real and port"));
            }
        }
    }
    if changed == 0 {
        failures.push("no run changed the game manager".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOMGR_CONFIG_GETTERS_REAL_VS_PORT: `getName`, `getExpansionLocked` and `getDefaultExpansionID` over every installed
/// scenario, some freeform maps and a manager with no config.
pub(crate) fn run_ztscenariomgr_config_getters_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_CONFIG_GETTERS_REAL_VS_PORT";
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();
    let mut paths = tree_paths(mgrs[0]);
    paths.extend(FREEFORM_PATHS.iter().map(|path| path.as_bytes().to_vec()));
    paths.push(Vec::new());
    let (mut named, mut locked) = (0, 0);
    for path in &paths {
        let mut outcomes = Vec::new();
        for (index, (port, _)) in poles().into_iter().enumerate() {
            let mgr = mgrs[index];
            reset(mgr);
            if !path.is_empty() {
                load(mgr, path, false);
            }
            outcomes.push(with_zt(port, || unsafe {
                (
                    GET_NAME_1.hooked()(mgr as *const u32),
                    GET_EXPANSION_LOCKED.hooked()(mgr as *const u32),
                    GET_DEFAULT_EXPANSION_ID.hooked()(mgr as *const u32),
                )
            }));
        }
        if outcomes[0] != outcomes[1] {
            failures.push(format!("{}: real {:?} vs port {:?}", String::from_utf8_lossy(path), outcomes[0], outcomes[1]));
        }
        named += (outcomes[1].0 != 0) as u32;
        locked += outcomes[1].1 as u32;
    }
    if named == 0 || locked == 0 {
        failures.push(format!("{named} scenarios had a name and {locked} were expansion-locked; one arm is untested"));
    }
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}


fn temp_path(name: &str) -> String {
    std::env::temp_dir().join(name).to_string_lossy().replace('\\', "/")
}

/// ZTSCENARIOMGR_BEGIN_RESUME_REAL_VS_PORT: the paths of `beginScenario` that stop before the world is touched (a running manager,
/// no config, no `savegame` key, a save that does not exist, a save that is empty), and `resumeScenario` on a running manager.
pub(crate) fn run_ztscenariomgr_begin_resume_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_BEGIN_RESUME_REAL_VS_PORT";
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();
    let empty_save = temp_path("openzt_scenario_empty.sav");
    let _ = std::fs::write(&empty_save, b"");
    let configs = [
        ("none", None),
        ("no savegame key", Some(SyntheticConfig::at_path("scenario/openzt_begin/nokey.scn", "[start]\nreset=1\n"))),
        ("missing save", Some(SyntheticConfig::at_path("scenario/openzt_begin/missing.scn", "[start]\nsavegame=C:/openzt_does_not_exist/none.zoo\n"))),
        ("empty save", Some(SyntheticConfig::at_path("scenario/openzt_begin/empty.scn", &format!("[start]\nsavegame={empty_save}\n")))),
    ];
    for (label, config) in &configs {
        for state in [0u32, 4, 1, 0x105] {
            for cash in [-1i32, 0, 5000] {
                let mut outcomes = Vec::new();
                for (index, (port, _)) in poles().into_iter().enumerate() {
                    let mgr = mgrs[index];
                    reset(mgr);
                    if let Some(config) = config {
                        let loaded = unsafe { ATTEMPT_0.hooked()((mgr + mgr_offsets::CONFIG) as *const u32, config.path_cstr().as_ptr()) };
                        if !loaded {
                            failures.push(format!("{label}: the manager could not open the synthetic scenario"));
                        }
                    }
                    save_to_memory(mgr + mgr_offsets::STATE, state);
                    let begun = with_zt(port, || unsafe { BEGIN_SCENARIO.hooked()(mgr as *const u32, cash) });
                    let state_after_begin = get_from_memory::<u32>(mgr + mgr_offsets::STATE);
                    save_to_memory(mgr + mgr_offsets::STATE, state);
                    let resumed = if state == 0 { Some(with_zt(port, || unsafe { RESUME_SCENARIO.hooked()(mgr as *const u32) }) & 0xff) } else { None };
                    outcomes.push((begun & 0xff, state_after_begin, resumed, get_from_memory::<u32>(mgr + mgr_offsets::STATE)));
                }
                if outcomes[0] != outcomes[1] {
                    failures.push(format!("{label} (state {state:#x}, cash {cash}): real {:?} vs port {:?}", outcomes[0], outcomes[1]));
                }
            }
        }
    }
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}


/// What a manager that `prepareScenario` filled holds beyond `observe`: the `extragoals` configs.
/// Vector capacity is omitted because vanilla's `erase` keeps its old capacity while the port's Rust-owned buffer is
/// sized to the current scenario's count (and freed when empty).
fn observe_extra_configs(mgr: u32) -> Vec<String> {
    let begin = get_from_memory::<u32>(mgr + 0x40);
    let end = get_from_memory::<u32>(mgr + 0x44);
    let count = end.wrapping_sub(begin) / 0xc;
    let mut lines = vec![format!("extra configs {count}")];
    for index in 0..count {
        lines.push(format!("extra config {index}: key count {}", get_from_memory::<u32>(begin + index * 0xc + 4)));
    }
    lines
}

/// ZTSCENARIOMGR_PREPARE_REAL_VS_PORT: `prepareScenario` through `loadScenario` over every installed scenario and some freeform maps
/// (each pulls in `extragoals` files), comparing the goals built, the extra configs held and the return value; verifying the port's
/// `extragoals` buffer is Rust-tracked and released when replaced or emptied; and checking `prepareScenario` on a running manager.
pub(crate) fn run_ztscenariomgr_prepare_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_PREPARE_REAL_VS_PORT";
    let mgrs = manager_pair(Vtable::RealPrepare);
    let mut failures = Vec::new();
    let mut paths = tree_paths(mgrs[0]);
    paths.extend(FREEFORM_PATHS.iter().map(|path| path.as_bytes().to_vec()));
    paths.push(b"scenario/missing/missing.scn".to_vec());
    let mut with_extras = 0;
    for path in &paths {
        let mut outcomes = Vec::new();
        for (index, (port, _)) in poles().into_iter().enumerate() {
            let mgr = mgrs[index];
            reset(mgr);
            let loaded = load(mgr, path, port);
            let mut lines = vec![format!("loaded {loaded}")];
            lines.extend(observe(mgr));
            lines.extend(observe_extra_configs(mgr));
            outcomes.push(lines);
            if port && loaded {
                let begin = get_from_memory::<u32>(mgr + 0x40);
                let end = get_from_memory::<u32>(mgr + 0x44);
                let cap = get_from_memory::<u32>(mgr + 0x48);
                let count = end.wrapping_sub(begin) / 0xc;
                if count > 0 {
                    if begin == 0 || cap != end || !owned_strings::is_tracked(begin as usize) {
                        failures.push(format!(
                            "prepare({}): port extra configs buffer {begin:#x}..{end:#x} (cap {cap:#x}) not exact/Rust-tracked",
                            String::from_utf8_lossy(path)
                        ));
                    }
                } else if begin != 0 || end != 0 || cap != 0 {
                    failures.push(format!(
                        "prepare({}): port kept non-zero empty extra configs [{begin:#x}, {end:#x}, {cap:#x}]",
                        String::from_utf8_lossy(path)
                    ));
                }
            }
        }
        compare(&format!("prepare({})", String::from_utf8_lossy(path)), &outcomes[0], &outcomes[1], &mut failures);
        if outcomes[1].iter().any(|line| line.starts_with("extra configs") && !line.starts_with("extra configs 0")) {
            with_extras += 1;
        }
    }
    if with_extras < 3 {
        failures.push(format!("only {with_extras} scenarios built extragoals configs; the extragoals loop is untested"));
    }

    // Re-preparing a manager with no extragoals releases its previous Rust-owned extragoals buffer immediately.
    reset(mgrs[1]);
    if load(mgrs[1], b"freeform/beach.scn", true) {
        let extra_begin = get_from_memory::<u32>(mgrs[1] + 0x40);
        if extra_begin == 0 || !owned_strings::is_tracked(extra_begin as usize) {
            failures.push(format!("port beach prepare did not allocate a Rust-tracked extragoals buffer ({extra_begin:#x})"));
        } else {
            reset(mgrs[1]);
            let tracked_before = owned_strings::tracked_count();
            let ret = with_zt(true, || unsafe { PREPARE_SCENARIO.hooked()(mgrs[1] as *const u32) }) as usize & 0xff;
            // Clear the newly constructed ZTScenarioTimer (which owns 2 strings) so only the extragoals delta remains.
            reset(mgrs[1]);
            let tracked_after = owned_strings::tracked_count();
            let words = [get_from_memory::<u32>(mgrs[1] + 0x40), get_from_memory::<u32>(mgrs[1] + 0x44), get_from_memory::<u32>(mgrs[1] + 0x48)];
            if ret != 1 || words != [0, 0, 0] || owned_strings::is_tracked(extra_begin as usize) || tracked_after + 1 != tracked_before {
                failures.push(format!(
                    "re-preparing empty scenario did not release extragoals buffer {extra_begin:#x}: ret={ret}, words={words:x?}, tracked {tracked_before}->{tracked_after}"
                ));
            }
        }
    } else {
        failures.push("could not load freeform/beach.scn for extragoals release check".to_string());
    }

    // A running manager (state 0) is left alone, and an idle one becomes "none" (4).
    let mut states = Vec::new();
    for (index, (port, _)) in poles().into_iter().enumerate() {
        let mgr = mgrs[index];
        let mut seen = Vec::new();
        for state in [0u32, 1, 4] {
            reset(mgr);
            save_to_memory(mgr + mgr_offsets::STATE, state);
            let ret = with_zt(port, || unsafe { PREPARE_SCENARIO.hooked()(mgr as *const u32) }) as usize & 0xff;
            seen.push(format!("state {state}: returned {ret}, state {}, goals {}", get_from_memory::<u32>(mgr + mgr_offsets::STATE), goal_vector(mgr).len()));
        }
        states.push(seen);
    }
    compare("prepare on odd states", &states[0], &states[1], &mut failures);
    for mgr in mgrs {
        reset(mgr);
    }
    unsafe { free_extra_configs(mgrs[1]) };
    finish_test(test_name, failures, failure_log)
}


/// ZTSCENARIOMGR_DESTRUCTOR_REAL_VS_PORT: `~ZTScenarioMgr` over managers vanilla prepared (verifying vanilla-allocated
/// `extragoals` vectors still free through vanilla's freelists identically to real vanilla) and over managers the port
/// prepared (verifying the Rust-owned `extragoals` allocation is released without crossing allocators), bare and deleting.
pub(crate) fn run_ztscenariomgr_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_DESTRUCTOR_REAL_VS_PORT";
    let mut failures = Vec::new();
    for (label, scenario, flags) in [
        ("bare", None, 0u8),
        ("scn36", Some("scenario/scn36/scn36.scn"), 0),
        ("freeform beach", Some("freeform/beach.scn"), 0),
        ("freeform beach, deleting", Some("freeform/beach.scn"), 1),
        ("scn19, flag 0", Some("scenario/scn19/scn19.scn"), 0),
    ] {
        let mut growth = Vec::new();
        let mut returned = Vec::new();
        let mut extras = 0;
        let mut port_vanilla_frees = 0usize;
        for (port, _) in poles() {
            let mgr = if flags & 1 != 0 {
                let block = unsafe { OPERATOR_NEW.hooked()((MANAGER_WORDS * 4) as u32) } as u32;
                unsafe { std::ptr::write_bytes(block as *mut u8, 0, MANAGER_WORDS * 4) };
                unsafe { CONSTRUCTOR.vanilla()(block as *const u32) };
                save_to_memory(block, vtable_copy_with_zt_prepare());
                block
            } else {
                new_manager(Vtable::RealPrepare)
            };
            if let Some(scenario) = scenario {
                load(mgr, scenario.as_bytes(), false);
            }
            extras = (get_from_memory::<u32>(mgr + 0x44).wrapping_sub(get_from_memory::<u32>(mgr + 0x40))) / 0xc;
            let vanilla_frees_before = owned_strings::vanilla_free_count();
            let before = freelist_lengths();
            let ret = with_zt(port, || unsafe { DESTRUCTOR.hooked()(mgr as *const u32, flags) });
            let after = freelist_lengths();
            if port {
                port_vanilla_frees = owned_strings::vanilla_free_count().saturating_sub(vanilla_frees_before);
            }
            growth.push(freelist_growth(before, after));
            // A block that was just deleted may already hold the allocator's own words, so only a surviving manager is read back.
            let vtable = if flags & 1 != 0 { BFMGR_VTABLE_RVA } else { get_from_memory::<u32>(mgr).wrapping_sub(module_address(0)) };
            returned.push((ret as u32 == mgr, vtable));
        }
        if growth[0] != growth[1] {
            failures.push(format!("{label}: freelists grew by {:?} for real and {:?} for port", growth[0], growth[1]));
        }
        if returned[0] != returned[1] || !returned[1].0 {
            failures.push(format!("{label}: returned-this/vtable {:?} for real vs {:?} for port", returned[0], returned[1]));
        }
        if returned[1].1 != BFMGR_VTABLE_RVA {
            failures.push(format!("{label}: the port left vtable rva {:#x}, expected BFMgr's {BFMGR_VTABLE_RVA:#x}", returned[1].1));
        }
        if extras > 0 && port_vanilla_frees == 0 {
            failures.push(format!("{label}: port destructor did not use the vanilla free fallback for vanilla-prepared extragoals"));
        }
        if scenario.is_some_and(|name| name.contains("beach")) && extras == 0 {
            failures.push(format!("{label}: the scenario built no extragoals configs, so the vector release is untested"));
        }
    }

    // Port-prepared managers hold a Rust-owned extragoals buffer; destroying them releases it through Rust's allocator.
    for (label, scenario, flags) in [
        ("freeform beach, port-prepared", "freeform/beach.scn", 0u8),
        ("freeform beach, port-prepared deleting", "freeform/beach.scn", 1u8),
    ] {
        let mgr = if flags & 1 != 0 {
            let block = unsafe { OPERATOR_NEW.hooked()((MANAGER_WORDS * 4) as u32) } as u32;
            unsafe { std::ptr::write_bytes(block as *mut u8, 0, MANAGER_WORDS * 4) };
            unsafe { CONSTRUCTOR.vanilla()(block as *const u32) };
            save_to_memory(block, vtable_copy_with_zt_prepare());
            block
        } else {
            new_manager(Vtable::RealPrepare)
        };
        if !load(mgr, scenario.as_bytes(), true) {
            failures.push(format!("{label}: loadScenario failed"));
            continue;
        }
        let extra_begin = get_from_memory::<u32>(mgr + 0x40);
        let extra_end = get_from_memory::<u32>(mgr + 0x44);
        let extras = extra_end.wrapping_sub(extra_begin) / 0xc;
        if extras == 0 || extra_begin == 0 || !owned_strings::is_tracked(extra_begin as usize) {
            failures.push(format!("{label}: expected Rust-tracked extragoals buffer, got begin={extra_begin:#x} extras={extras}"));
        }
        let tracked_before = owned_strings::tracked_count();
        let vanilla_frees_before = owned_strings::vanilla_free_count();
        let ret = with_zt(true, || unsafe { DESTRUCTOR.hooked()(mgr as *const u32, flags) });
        let tracked_after = owned_strings::tracked_count();
        let vanilla_frees_after = owned_strings::vanilla_free_count();
        if owned_strings::is_tracked(extra_begin as usize) {
            failures.push(format!("{label}: Rust-owned extragoals buffer {extra_begin:#x} was not released by destructor"));
        }
        if tracked_after >= tracked_before {
            failures.push(format!("{label}: tracked count did not decrease ({tracked_before} -> {tracked_after})"));
        }
        if vanilla_frees_after != vanilla_frees_before {
            failures.push(format!("{label}: unexpected vanilla free during port-prepared destruction ({vanilla_frees_before} -> {vanilla_frees_after})"));
        }
        if ret as u32 != mgr {
            failures.push(format!("{label}: destructor returned {:#x}, expected {mgr:#x}", ret as u32));
        }
        if flags == 0 {
            let vtable = get_from_memory::<u32>(mgr).wrapping_sub(module_address(0));
            if vtable != BFMGR_VTABLE_RVA {
                failures.push(format!("{label}: left vtable rva {vtable:#x}, expected BFMgr's {BFMGR_VTABLE_RVA:#x}"));
            }
            let words = [get_from_memory::<u32>(mgr + 0x40), get_from_memory::<u32>(mgr + 0x44), get_from_memory::<u32>(mgr + 0x48)];
            if words != [0, 0, 0] {
                failures.push(format!("{label}: expected cleared extragoals words, got {words:#x?}"));
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}

fn vtable_copy_with_zt_prepare() -> u32 {
    vtable_copy(&[(slot::PREPARE, 0x0058_de8a)])
}

static END_FIXTURE_CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

extern "thiscall" fn recording_load_path(_this: u32, path: u32) -> u32 {
    END_FIXTURE_CALLS.lock().unwrap().push(format!("loadScenario {}", String::from_utf8_lossy(&c_string_bytes(path))));
    1
}

extern "thiscall" fn recording_begin(_this: u32, cash: i32) -> u32 {
    END_FIXTURE_CALLS.lock().unwrap().push(format!("beginScenario {cash}"));
    1
}

/// A fixture whose `loadScenario(path)` and `beginScenario` only record what `endScenario` asks of them.
fn end_fixture() -> u32 {
    let mgr = new_manager(Vtable::Base);
    save_to_memory(mgr, vtable_copy(&[(slot::LOAD_PATH, recording_load_path as *const () as usize as u32), (0x0c, recording_begin as *const () as usize as u32)]));
    mgr
}

/// ZTSCENARIOMGR_END_SCENARIO_REAL_VS_PORT: `endScenario` over each campaign scenario it recognises, an unknown one and an empty path;
/// a won and a lost run; the confirmation answered "no" (so the next scenario is loaded and begun, recorded by the fixture) and "yes"
/// (with the follow-up panels absent so the game is not stopped); and with the result panel missing. What is compared: the answer in
/// `AL`, the manager's state, the progress keys written, the UI calls and the next-scenario calls.
pub(crate) fn run_ztscenariomgr_end_scenario_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_END_SCENARIO_REAL_VS_PORT";
    let config = match LoadedConfig::new(GOAL_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mgrs = [end_fixture(), end_fixture()];
    let mut failures = Vec::new();
    let text_id = get_from_memory::<u16>(module_address(RESULT_TEXT_ID_RVA)) as i32 + RESULT_ELEMENT_BASE;
    let control_id = get_from_memory::<u16>(module_address(RESULT_CONTROL_ID_RVA)) as i32 + RESULT_ELEMENT_BASE;
    let mut paths: Vec<Vec<u8>> = SCENARIO_PATH_GLOBALS.iter().map(|(_, rva)| pointer_string(*rva)).collect();
    paths.push(b"scenario/scn36/scn36.scn".to_vec());
    paths.push(Vec::new());
    let mut saw_next = 0;
    let mut saw_panel = 0;
    for path in &paths {
        for goals in [&["done"][..], &["done", "fail"]] {
            for (state, panel, answer) in [(0u32, true, 0u32), (0, true, 7), (0, false, 0), (1, true, 0), (4, true, 0)] {
                let mut outcomes = Vec::new();
                for (index, (port, _)) in poles().into_iter().enumerate() {
                    let mgr = mgrs[index];
                    reset(mgr);
                    set_path(mgr, path);
                    for goal in build_goals(&config, goals) {
                        unsafe { add_goal(mgr, goal) };
                    }
                    save_to_memory(mgr + mgr_offsets::STATE, state);
                    END_FIXTURE_CALLS.lock().unwrap().clear();
                    scenario_key_recorder::begin_capture(3);
                    alert_recorder::begin_capture();
                    if panel {
                        alert_recorder::set_id_mode(text_id, control_id, &[0x1a, 0x20]);
                    } else {
                        alert_recorder::set_id_mode(-7, -8, &[text_id, control_id, 0x1a, 0x20]);
                    }
                    alert_recorder::set_confirm_answer(answer);
                    let ret = with_zt(port, || unsafe { END_SCENARIO.hooked()(mgr as *const u32) });
                    let ui = alert_recorder::end_capture();
                    let keys = scenario_key_recorder::end_capture();
                    let calls = END_FIXTURE_CALLS.lock().unwrap().clone();
                    let states: Vec<i32> = goal_vector(mgr).into_iter().map(goal_state).collect();
                    outcomes.push(format!(
                        "returned {} state {} goals {states:?}\nui {ui:?}\nkeys {keys:?}\ncalls {calls:?}",
                        ret & 0xff,
                        get_from_memory::<u32>(mgr + mgr_offsets::STATE)
                    ));
                    if port && calls.iter().any(|call| call.starts_with("loadScenario")) {
                        saw_next += 1;
                    }
                    if port && ui.iter().any(|call| matches!(call, alert_recorder::AlertCall::SetText { .. })) {
                        saw_panel += 1;
                    }
                }
                if outcomes[0] != outcomes[1] {
                    failures.push(format!(
                        "endScenario({}, goals {goals:?}, state {state}, panel {panel}, answer {answer}):\nreal {}\nport {}",
                        String::from_utf8_lossy(path),
                        outcomes[0],
                        outcomes[1]
                    ));
                }
            }
        }
    }
    if saw_next == 0 || saw_panel == 0 {
        failures.push(format!("{saw_panel} runs showed the result text and {saw_next} loaded a next scenario; one arm is untested"));
    }
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}


/// ZTSCENARIOMGR_END_SCENARIO_UNLOCK_REAL_VS_PORT: `endScenario`'s `[completion] unlock` loop over a won scenario with no ids,
/// one id and several ids, and a lost scenario with ids present (nothing unlocked). `BFWorldMgr::unlockEntity` is recorded and
/// swallowed so the player's ini is never written.
pub(crate) fn run_ztscenariomgr_end_scenario_unlock_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_END_SCENARIO_UNLOCK_REAL_VS_PORT";
    let goal_config = match LoadedConfig::new(GOAL_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mgrs = [end_fixture(), end_fixture()];
    let mut failures = Vec::new();
    let world = globals().ztworldmgr_ptr() as u32;
    let text_id = get_from_memory::<u16>(module_address(RESULT_TEXT_ID_RVA)) as i32 + RESULT_ELEMENT_BASE;
    let control_id = get_from_memory::<u16>(module_address(RESULT_CONTROL_ID_RVA)) as i32 + RESULT_ELEMENT_BASE;

    let cases: [(&str, SyntheticConfig, &[i32]); 3] = [
        ("no ids", SyntheticConfig::at_path("scenario/openzt_unlock/none.scn", "[completion]\nunused=1\n"), &[]),
        ("one id", SyntheticConfig::at_path("scenario/openzt_unlock/one.scn", "[completion]\nunlock=9500\n"), &[9500]),
        (
            "several ids",
            SyntheticConfig::at_path("scenario/openzt_unlock/many.scn", "[completion]\nunlock=9500\nunlock=9501\nunlock=9502\n"),
            &[9500, 9501, 9502],
        ),
    ];

    let mut total_unlocked = 0usize;
    for (label, scn_config, expected_won_ids) in &cases {
        for (won, goals) in [(true, &["done"][..]), (false, &["done", "fail"][..])] {
            let expected: Vec<(u32, i32)> = if won { expected_won_ids.iter().map(|&id| (world, id)).collect() } else { Vec::new() };
            let mut outcomes = Vec::new();
            for (index, (port, _)) in poles().into_iter().enumerate() {
                let mgr = mgrs[index];
                reset(mgr);
                let loaded = unsafe { ATTEMPT_0.hooked()((mgr + mgr_offsets::CONFIG) as *const u32, scn_config.path_cstr().as_ptr()) };
                if !loaded {
                    failures.push(format!("{label}: the manager could not open the synthetic scenario"));
                }
                set_path(mgr, b"scenario/scn36/scn36.scn");
                for goal in build_goals(&goal_config, goals) {
                    unsafe { add_goal(mgr, goal) };
                }
                save_to_memory(mgr + mgr_offsets::STATE, 0u32);
                END_FIXTURE_CALLS.lock().unwrap().clear();
                scenario_key_recorder::begin_capture(3);
                alert_recorder::begin_capture();
                alert_recorder::set_id_mode(text_id, control_id, &[0x1a, 0x20]);
                alert_recorder::set_confirm_answer(0);
                unlock_entity_recorder::begin_capture();
                let ret = with_zt(port, || unsafe { END_SCENARIO.hooked()(mgr as *const u32) });
                let unlocked = unlock_entity_recorder::end_capture();
                let ui = alert_recorder::end_capture();
                let keys = scenario_key_recorder::end_capture();
                let state = get_from_memory::<u32>(mgr + mgr_offsets::STATE);
                if unlocked != expected {
                    failures.push(format!("{label} (won {won}, port {port}): unlocked {unlocked:?}, expected {expected:?}"));
                }
                if port {
                    total_unlocked += unlocked.len();
                }
                outcomes.push((ret & 0xff, state, unlocked, ui, keys));
            }
            if outcomes[0] != outcomes[1] {
                failures.push(format!("{label} (won {won}): real {:?} vs port {:?}", outcomes[0], outcomes[1]));
            }
        }
    }
    if total_unlocked != 4 {
        failures.push(format!("expected 4 total unlockEntity calls across won cases, saw {total_unlocked}"));
    }
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}


/// ZTSCENARIOMGR_END_SCENARIO_STOP_GAME_REAL_VS_PORT: `endScenario` with the confirmation dialog answered "yes" (7), for
/// campaign paths (element `0x1a`) and non-campaign paths (element `0x20`), with the follow-up panel present and missing.
/// `gameopts::stopGame` is recorded and swallowed, and `alert_recorder` provides fake follow-up panels whose `show` slot
/// records `AlertCall::Show(id)`.
pub(crate) fn run_ztscenariomgr_end_scenario_stop_game_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_END_SCENARIO_STOP_GAME_REAL_VS_PORT";
    let goal_config = match LoadedConfig::new(GOAL_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mgrs = [end_fixture(), end_fixture()];
    let mut failures = Vec::new();
    let text_id = get_from_memory::<u16>(module_address(RESULT_TEXT_ID_RVA)) as i32 + RESULT_ELEMENT_BASE;
    let control_id = get_from_memory::<u16>(module_address(RESULT_CONTROL_ID_RVA)) as i32 + RESULT_ELEMENT_BASE;

    let mut path_cases: Vec<(Vec<u8>, i32)> = SCENARIO_PATH_GLOBALS.iter().map(|(_, rva)| (pointer_string(*rva), 0x1a)).collect();
    path_cases.push((b"scenario/scn36/scn36.scn".to_vec(), 0x20));
    path_cases.push((Vec::new(), 0x20));

    let mut shown_campaign = 0u32;
    let mut shown_non_campaign = 0u32;
    for (path, expected_element) in &path_cases {
        for panel_present in [true, false] {
            let mut outcomes = Vec::new();
            for (index, (port, _)) in poles().into_iter().enumerate() {
                let mgr = mgrs[index];
                reset(mgr);
                set_path(mgr, path);
                for goal in build_goals(&goal_config, &["done"]) {
                    unsafe { add_goal(mgr, goal) };
                }
                save_to_memory(mgr + mgr_offsets::STATE, 0u32);
                END_FIXTURE_CALLS.lock().unwrap().clear();
                scenario_key_recorder::begin_capture(3);
                alert_recorder::begin_capture();
                if panel_present {
                    alert_recorder::set_id_mode(text_id, control_id, &[]);
                    alert_recorder::set_show_ids(&[0x1a, 0x20]);
                } else {
                    alert_recorder::set_id_mode(text_id, control_id, &[0x1a, 0x20]);
                }
                alert_recorder::set_confirm_answer(7);
                stop_game_recorder::begin_capture();
                let ret = with_zt(port, || unsafe { END_SCENARIO.hooked()(mgr as *const u32) });
                let stop_calls = stop_game_recorder::end_capture();
                let ui = alert_recorder::end_capture();
                let keys = scenario_key_recorder::end_capture();
                let calls = END_FIXTURE_CALLS.lock().unwrap().clone();
                let shown: Vec<i32> = ui
                    .iter()
                    .filter_map(|call| match call {
                        alert_recorder::AlertCall::Show(id) => Some(*id),
                        _ => None,
                    })
                    .collect();
                if panel_present {
                    if stop_calls != 1 {
                        failures.push(format!(
                            "endScenario({}, present, port {port}): stopGame called {stop_calls} times, expected 1",
                            String::from_utf8_lossy(path)
                        ));
                    }
                    if shown != [*expected_element] {
                        failures.push(format!(
                            "endScenario({}, present, port {port}): shown elements {shown:?}, expected [{expected_element:#x}]",
                            String::from_utf8_lossy(path)
                        ));
                    }
                    if port {
                        if *expected_element == 0x1a {
                            shown_campaign += 1;
                        } else {
                            shown_non_campaign += 1;
                        }
                    }
                } else {
                    if stop_calls != 0 || !shown.is_empty() {
                        failures.push(format!(
                            "endScenario({}, missing, port {port}): expected no stopGame/show, got stop_calls={stop_calls}, shown={shown:?}",
                            String::from_utf8_lossy(path)
                        ));
                    }
                }
                outcomes.push((ret & 0xff, get_from_memory::<u32>(mgr + mgr_offsets::STATE), stop_calls, ui, keys, calls));
            }
            if outcomes[0] != outcomes[1] {
                failures.push(format!(
                    "endScenario({}, panel_present {panel_present}): real {:?} vs port {:?}",
                    String::from_utf8_lossy(path),
                    outcomes[0],
                    outcomes[1]
                ));
            }
        }
    }
    if shown_campaign == 0 || shown_non_campaign == 0 {
        failures.push(format!("shown_campaign={shown_campaign}, shown_non_campaign={shown_non_campaign}; one branch untested"));
    }
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}

const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0063_8040 - 0x40_0000;
const GLOBAL_ZTMARKETINGMGR_RVA: u32 = 0x0063_9000 - 0x40_0000;
const GLOBAL_ZTRESEARCHMGR_RVA: u32 = 0x0063_9010 - 0x40_0000;
const EXPANSION_LIST_RVA: u32 = 0x0063_9030 - 0x40_0000;
const EXPANSION_CURRENT_RVA: u32 = 0x0063_8d4c - 0x40_0000;
const EXPANSION_ENTRY_SIZE: u32 = 0x14;
const ADULT_ADMISSION_TABLE_RVA: u32 = 0x0063_92ac - 0x40_0000;
const CHEAT_START_BYTE_RVA: u32 = 0x0064_1ad0 - 0x40_0000;
const CHANGED_ELEMENTS_RVA: u32 = 0x0063_e360 - 0x40_0000;
const WORLD_AMBIENTS_OFFSET: u32 = 0x20c;
const MARKETING_PTR_OFFSET: u32 = 0x0c;

type ResearchTreeSnapshot = Vec<(i32, Vec<(i32, Vec<i32>)>)>;
type MarketingSnapshot = Option<(u32, Vec<(i32, i32, u32)>)>;
type ExpansionEntrySnapshot = (u32, i32, Vec<u8>, Option<u32>);

#[derive(Debug, PartialEq, Eq)]
struct EconomySnapshot {
    cash_bits: u32,
    adult_admission_table: [u32; 5],
    checks: [i32; 3],
    characteristics: Vec<u32>,
    pricing_and_admission: Vec<u32>,
}

#[derive(Debug, PartialEq, Eq)]
struct CommonSetupSnapshot {
    research: ResearchTreeSnapshot,
    marketing_tick_accumulator: u32,
    marketing: MarketingSnapshot,
    economy: EconomySnapshot,
    selected_expansion: i32,
    expansions: Vec<ExpansionEntrySnapshot>,
    ambients: Vec<(u32, u32)>,
    dialogs: Vec<String>,
    messages: Vec<display_message_recorder::RecordedMessage>,
    keys: Vec<String>,
    unlocks: Vec<(u32, i32)>,
    clicks: Vec<(u32, i32)>,
    ui_trigger_entries: Vec<(i32, u32)>,
}

fn snapshot_research_tree() -> ResearchTreeSnapshot {
    globals()
        .ztresearchmgr()
        .branches()
        .map(|branch| {
            let categories = branch
                .categories()
                .map(|cat| {
                    let programs = cat.programs().map(|prog| prog.id()).collect();
                    (cat.id(), programs)
                })
                .collect();
            (branch.id(), categories)
        })
        .collect()
}

fn snapshot_dwords(start: u32, count: usize) -> Vec<u32> {
    (0..count).map(|i| get_from_memory::<u32>(start + i as u32 * 4)).collect()
}

fn restore_dwords(start: u32, values: &[u32]) {
    for (i, &val) in values.iter().enumerate() {
        save_to_memory(start + i as u32 * 4, val);
    }
}

fn snapshot_economy() -> EconomySnapshot {
    let game = get_from_memory::<u32>(module_address(GLOBAL_ZTGAMEMGR_RVA));
    let mut adult_admission_table = [0u32; 5];
    let adm_addr = module_address(ADULT_ADMISSION_TABLE_RVA);
    for (i, slot) in adult_admission_table.iter_mut().enumerate() {
        *slot = get_from_memory::<u32>(adm_addr + i as u32 * 4);
    }
    let checks = [
        get_from_memory::<i32>(game + 0x10),
        get_from_memory::<i32>(game + 0x14),
        get_from_memory::<i32>(game + 0x18),
    ];
    EconomySnapshot {
        cash_bits: get_from_memory::<u32>(game + 0x0c),
        adult_admission_table,
        checks,
        characteristics: snapshot_dwords(game + 0x7c, 0xe0 / 4),
        pricing_and_admission: snapshot_dwords(game + 0x1160, 0x24 / 4),
    }
}

fn snapshot_expansions() -> (i32, Vec<ExpansionEntrySnapshot>) {
    let selected = get_from_memory::<i32>(module_address(EXPANSION_CURRENT_RVA));
    let list = module_address(EXPANSION_LIST_RVA);
    let begin = get_from_memory::<u32>(list);
    let end = get_from_memory::<u32>(list + 4);
    let ui = module_address(GLOBAL_BFUIMGR_RVA) as *const u32;
    let count = end.wrapping_sub(begin) / EXPANSION_ENTRY_SIZE;
    let entries = (0..count)
        .map(|index| {
            let entry = begin + index * EXPANSION_ENTRY_SIZE;
            let id = get_from_memory::<u32>(entry);
            let element_id = get_from_memory::<i32>(entry + 4);
            let name = object_bytes(entry + 8);
            let element = unsafe { GET_ELEMENT_0.hooked()(ui, element_id) } as u32;
            let flags = (element != 0).then(|| get_from_memory::<u32>(element + 0x7c));
            (id, element_id, name, flags)
        })
        .collect();
    (selected, entries)
}

fn snapshot_ambients() -> Vec<(u32, u32)> {
    let world = get_from_memory::<u32>(module_address(GLOBAL_ZTWORLDMGR_RVA));
    let begin = get_from_memory::<u32>(world + WORLD_AMBIENTS_OFFSET);
    let end = get_from_memory::<u32>(world + WORLD_AMBIENTS_OFFSET + 4);
    if begin == 0 || end < begin {
        return Vec::new();
    }
    (begin..end)
        .step_by(8)
        .map(|entry| (get_from_memory::<u32>(entry), get_from_memory::<u32>(entry + 4)))
        .collect()
}

fn is_zt_and_ui_trigger_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::ztscenariomgr::")
        || module_path.contains("::ztscenario::ui_triggers")
        || module_path.contains("::ztscenario::display::")
}

fn with_zt_and_ui_triggers<R>(port: bool, body: impl FnOnce() -> R) -> R {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            detour_toggles::set_enabled(true, is_zt_and_ui_trigger_detour);
        }
    }
    let _restore = (!port).then(|| {
        detour_toggles::set_enabled(false, is_zt_and_ui_trigger_detour);
        Restore
    });
    body()
}

fn snapshot_ui_trigger_table(port: bool) -> Vec<(i32, u32)> {
    if port {
        return ui_triggers_support::snapshot().0;
    }
    let table = module_address(CHANGED_ELEMENTS_RVA);
    let head = get_from_memory::<u32>(table);
    if head == 0 {
        return Vec::new();
    }
    let mut entries = Vec::new();
    let mut node = get_from_memory::<u32>(head + 8);
    while node != head && entries.len() < 4096 {
        entries.push((get_from_memory::<i32>(node + 0x10), get_from_memory::<u32>(node + 0x14)));
        node = tree_next(node);
    }
    entries
}

fn snapshot_marketing(expect_present: bool) -> (u32, MarketingSnapshot) {
    let mgr = globals().ztmarketingmgr();
    let tick_acc = mgr.tick_accumulator();
    if !expect_present {
        return (tick_acc, None);
    }
    let marketing = mgr.marketing().map(|m| {
        let levels = m.funding_levels().into_iter().map(|l| (l.name_id(), l.benefit(), l.cost().to_bits())).collect();
        (m.current_funding_level(), levels)
    });
    (tick_acc, marketing)
}

/// Snapshots global state that `commonSetup` mutates and `run_load_live_zoo` does not necessarily reset,
/// and restores both the test zoo and those globals between poles and on drop.
pub(super) struct CommonSetupWorldGuard {
    initial_economy: EconomySnapshot,
    initial_expansion_id: i32,
    initial_expansions: Vec<ExpansionEntrySnapshot>,
    initial_research: ResearchTreeSnapshot,
    initial_cheat_byte: u8,
    marketing_path: CString,
    marketing_dangling: bool,
}

impl CommonSetupWorldGuard {
    pub(super) fn capture() -> Self {
        let (initial_expansion_id, initial_expansions) = snapshot_expansions();
        let path_str = CAPTURED_MARKETING_PATH.get().map(|s| s.as_str()).unwrap_or("mktg.cfg");
        let marketing_path = CString::new(path_str).expect("marketing path has no NUL");
        Self {
            initial_economy: snapshot_economy(),
            initial_expansion_id,
            initial_expansions,
            initial_research: snapshot_research_tree(),
            initial_cheat_byte: get_from_memory::<u8>(module_address(CHEAT_START_BYTE_RVA)),
            marketing_path,
            marketing_dangling: false,
        }
    }

    pub(super) fn reload_clean(&mut self) -> bool {
        unsafe {
            RESTORE_UI.vanilla()();
            restore_ui();
        }
        if self.marketing_dangling {
            // `ZTMarketingMgr::clearConfigurations` frees `marketing_ptr` without nulling it; null it before
            // `run_load_live_zoo` so `ZTMarketingMgr::load` does not dereference freed memory.
            let mktg_mgr = get_from_memory::<u32>(module_address(GLOBAL_ZTMARKETINGMGR_RVA));
            save_to_memory(mktg_mgr + MARKETING_PTR_OFFSET, 0u32);
            self.marketing_dangling = false;
        }
        let reloaded = run_load_live_zoo(&mut None);
        self.restore_non_reloaded_globals();
        reloaded
    }

    pub(super) fn restore_non_reloaded_globals(&self) {
        // Restore `cAdultAdmission[5]` and `ZooStatus::override` economy fields in case the test zoo save
        // did not run `commonSetup` during reload.
        let adm_addr = module_address(ADULT_ADMISSION_TABLE_RVA);
        for (i, &bits) in self.initial_economy.adult_admission_table.iter().enumerate() {
            save_to_memory(adm_addr + i as u32 * 4, bits);
        }
        let game = get_from_memory::<u32>(module_address(GLOBAL_ZTGAMEMGR_RVA));
        save_to_memory(game + 0x10, self.initial_economy.checks[0]);
        save_to_memory(game + 0x14, self.initial_economy.checks[1]);
        save_to_memory(game + 0x18, self.initial_economy.checks[2]);
        restore_dwords(game + 0x7c, &self.initial_economy.characteristics);
        restore_dwords(game + 0x1160, &self.initial_economy.pricing_and_admission);

        // Re-enable all expansions and restore initial element flags and selected expansion.
        let ui = module_address(GLOBAL_BFUIMGR_RVA) as *const u32;
        for &(id, element_id, _, flags) in &self.initial_expansions {
            unsafe { ENABLE_EXPANSION_ID.hooked()(id as i32) };
            if let Some(saved_flags) = flags {
                let element = unsafe { GET_ELEMENT_0.hooked()(ui, element_id) } as u32;
                if element != 0 {
                    save_to_memory(element + 0x7c, saved_flags);
                }
            }
        }
        unsafe { SET_EXPANSION_ID.hooked()(self.initial_expansion_id) };

        // Restore research branches if `run_load_live_zoo` did not reload them.
        if snapshot_research_tree() != self.initial_research {
            let research = get_from_memory::<u32>(module_address(GLOBAL_ZTRESEARCHMGR_RVA));
            unsafe {
                CLEAR_BRANCHES.vanilla()(research as *const u32);
                for file in [c"research.cfg", c"researd.cfg", c"researe.cfg"] {
                    LOAD_BRANCHES.vanilla()(research as *const u32, file.as_ptr());
                }
            }
        }

        // Restore marketing configuration if it was cleared and not reloaded by the save.
        if globals().ztmarketingmgr().marketing_ptr_raw() == 0 {
            let mktg_mgr = get_from_memory::<u32>(module_address(GLOBAL_ZTMARKETINGMGR_RVA));
            // The port loads it, as at boot: the installed destructor frees only what Rust allocated.
            unsafe { LOAD_CONFIGURATIONS.hooked()(mktg_mgr as *const u32, self.marketing_path.as_ptr()) };
        }

        save_to_memory(module_address(CHEAT_START_BYTE_RVA), self.initial_cheat_byte);
    }
}

impl Drop for CommonSetupWorldGuard {
    fn drop(&mut self) {
        let _ = self.reload_clean();
    }
}

/// ZTSCENARIOMGR_COMMON_SETUP_REAL_VS_PORT: live real-vs-port comparison of `ZTScenarioMgr::commonSetup` (`0x58ed1f`)
/// across a campaign scenario (`getName` in `0x3e80..=0x3e8f`), an expansion-locked scenario, and a synthetic scenario
/// that is neither, covering `[start] economy` override, a multi-entry `research` list (including the 6-byte name
/// truncation), `marketing` present and absent, ambients, and trigger dialogs/messages. Reloads the test zoo between
/// poles and at the end, restoring globals that a zoo reload does not reset.
pub(crate) fn run_ztscenariomgr_common_setup_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_COMMON_SETUP_REAL_VS_PORT";
    let mut guard = CommonSetupWorldGuard::capture();
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();

    let synth_economy = SyntheticConfig::at_path(
        "scenario/openzt_common_setup/economy.cfg",
        "\
[checks]
rating=77
message=88
newguest=99

[characteristics]
cAdultAdmission=11.0
cAdultAdmission=22.0
cAdultAdmission=33.0
cAdultAdmission=44.0
cAdultAdmission=55.0
cLoanAvailable=0
cResearchCost=2.5
cPricingFactor=1.75
cMinAdultAdmissionPrice=5.0
cMaxAdultAdmissionPrice=75.0
",
    );
    let synth_scn = SyntheticConfig::at_path(
        "scenario/openzt_common_setup/test.scn",
        "\
[desc]
expansion=0
expansionLocked=0

[start]
economy=scenario/openzt_common_setup/economy.cfg
research=resmin.cfg
research=respanda.cfg
triggers=trig_dialog
triggers=trig_msg

[trig_dialog]
trulea=2
truleb=0
targa=100

[trig_msg]
trulea=3
truleb=2
targa=500
targb=16001

[ambients]
id=5050
id=5054
",
    );
    let _keep_alive = &synth_economy;

    struct Case<'a> {
        label: &'a str,
        path: &'a str,
        expect_marketing: bool,
    }
    let cases = [
        Case { label: "campaign_scn13", path: "scenario/scn13/scn13.scn", expect_marketing: true },
        Case { label: "expansion_locked_scn20", path: "scenario/scn20/scn20.scn", expect_marketing: true },
        Case { label: "synthetic_neither_multi_research_no_mktg", path: synth_scn.path(), expect_marketing: false },
    ];

    for case in &cases {
        let mut outcomes = Vec::new();
        for (index, (port, pole_name)) in poles().into_iter().enumerate() {
            if !guard.reload_clean() {
                failures.push(format!("{}/{pole_name}: test zoo reload failed", case.label));
                break;
            }
            let mgr = mgrs[index];
            reset(mgr);
            let loaded = if case.path == synth_scn.path() {
                unsafe { ATTEMPT_0.hooked()((mgr + mgr_offsets::CONFIG) as *const u32, synth_scn.path_cstr().as_ptr()) }
            } else {
                load(mgr, case.path.as_bytes(), false)
            };
            if !loaded {
                failures.push(format!("{}/{pole_name}: failed to load scenario '{}'", case.label, case.path));
                break;
            }

            // Seed marketing's tick_accumulator to a non-zero sentinel so both `loadConfigurations` and
            // `clearConfigurations` are proven to have run (both reset it to 0).
            globals().ztmarketingmgr().set_tick_accumulator(0x1234_5678);

            scenario_dialog_recorder::begin_capture();
            display_message_recorder::begin_capture();
            scenario_key_recorder::begin_capture(0);
            unlock_entity_recorder::begin_capture();
            ui_click_recorder::begin_capture();

            with_zt_and_ui_triggers(port, || unsafe {
                COMMON_SETUP.hooked()(mgr as *const u32, c"start".as_ptr(), c"triggers".as_ptr());
            });

            let clicks = ui_click_recorder::end_capture();
            let unlocks = unlock_entity_recorder::end_capture();
            let keys = scenario_key_recorder::end_capture();
            let messages = display_message_recorder::end_capture();
            let dialogs = scenario_dialog_recorder::end_capture();

            if !case.expect_marketing {
                guard.marketing_dangling = true;
            }

            let (marketing_tick_accumulator, marketing) = snapshot_marketing(case.expect_marketing);
            let (selected_expansion, expansions) = snapshot_expansions();
            outcomes.push(CommonSetupSnapshot {
                research: snapshot_research_tree(),
                marketing_tick_accumulator,
                marketing,
                economy: snapshot_economy(),
                selected_expansion,
                expansions,
                ambients: snapshot_ambients(),
                dialogs,
                messages,
                keys,
                unlocks,
                clicks,
                ui_trigger_entries: snapshot_ui_trigger_table(port),
            });
        }

        if outcomes.len() != 2 {
            continue;
        }
        let (real, port_snap) = (&outcomes[0], &outcomes[1]);

        // Verify vanilla actually exercised the intended branches so both poles cannot pass trivially.
        if real.marketing_tick_accumulator != 0 {
            failures.push(format!("{}: vanilla did not reset marketing tick_accumulator", case.label));
        }
        if real.research.is_empty() {
            failures.push(format!("{}: vanilla loaded 0 research branches", case.label));
        }
        if case.expect_marketing {
            if real.marketing.as_ref().map(|(_, lvls)| lvls.is_empty()).unwrap_or(true) {
                failures.push(format!("{}: vanilla did not load marketing funding levels", case.label));
            }
        }
        match case.label {
            "campaign_scn13" => {
                if real.selected_expansion != 1 {
                    failures.push(format!("{}: expected campaign selected_expansion=1, got {}", case.label, real.selected_expansion));
                }
                if real.ambients.len() < 3 {
                    failures.push(format!("{}: expected >=3 ambients, got {}", case.label, real.ambients.len()));
                }
            }
            "expansion_locked_scn20" => {
                if real.selected_expansion != 2 {
                    failures.push(format!("{}: expected expansion-locked selected_expansion=2, got {}", case.label, real.selected_expansion));
                }
                if real.ambients.len() < 4 {
                    failures.push(format!("{}: expected >=4 ambients, got {}", case.label, real.ambients.len()));
                }
            }
            "synthetic_neither_multi_research_no_mktg" => {
                if real.economy.checks != [77, 88, 99] {
                    failures.push(format!("{}: synthetic economy checks not applied: {:?}", case.label, real.economy.checks));
                }
                let expected_adm = [11.0f32, 22.0, 33.0, 44.0, 55.0].map(f32::to_bits);
                if real.economy.adult_admission_table != expected_adm {
                    failures.push(format!("{}: synthetic cAdultAdmission not applied: {:?}", case.label, real.economy.adult_admission_table));
                }
                if real.research.len() < 2 {
                    failures.push(format!("{}: multi-entry research expected >=2 branches, got {}", case.label, real.research.len()));
                }
                if real.dialogs != ["100"] {
                    failures.push(format!("{}: expected trigger dialog [\"100\"], got {:?}", case.label, real.dialogs));
                }
                if real.messages.is_empty() {
                    failures.push(format!("{}: expected trigger message from trig_msg, got none", case.label));
                }
                if real.ambients.len() != 2 {
                    failures.push(format!("{}: expected 2 ambients, got {}", case.label, real.ambients.len()));
                }
            }
            _ => {}
        }

        // Field-by-field comparison between real vanilla and port.
        if real.research != port_snap.research {
            failures.push(format!("{}: research tree differs (real {:?} vs port {:?})", case.label, real.research, port_snap.research));
        }
        if real.marketing_tick_accumulator != port_snap.marketing_tick_accumulator || real.marketing != port_snap.marketing {
            failures.push(format!(
                "{}: marketing differs (real ({}, {:?}) vs port ({}, {:?}))",
                case.label, real.marketing_tick_accumulator, real.marketing, port_snap.marketing_tick_accumulator, port_snap.marketing
            ));
        }
        if real.economy != port_snap.economy {
            failures.push(format!("{}: economy differs (real {:?} vs port {:?})", case.label, real.economy, port_snap.economy));
        }
        if real.selected_expansion != port_snap.selected_expansion || real.expansions != port_snap.expansions {
            failures.push(format!(
                "{}: expansions differ (real ({}, {:?}) vs port ({}, {:?}))",
                case.label, real.selected_expansion, real.expansions, port_snap.selected_expansion, port_snap.expansions
            ));
        }
        if real.ambients != port_snap.ambients {
            failures.push(format!("{}: ambients differ (real {:?} vs port {:?})", case.label, real.ambients, port_snap.ambients));
        }
        if real.dialogs != port_snap.dialogs {
            failures.push(format!("{}: dialogs differ (real {:?} vs port {:?})", case.label, real.dialogs, port_snap.dialogs));
        }
        if real.messages != port_snap.messages {
            failures.push(format!("{}: messages differ (real {:?} vs port {:?})", case.label, real.messages, port_snap.messages));
        }
        if real.keys != port_snap.keys {
            failures.push(format!("{}: progress keys differ (real {:?} vs port {:?})", case.label, real.keys, port_snap.keys));
        }
        if real.unlocks != port_snap.unlocks {
            failures.push(format!("{}: unlocked entities differ (real {:?} vs port {:?})", case.label, real.unlocks, port_snap.unlocks));
        }
        if real.clicks != port_snap.clicks {
            failures.push(format!("{}: ui clicks differ (real {:?} vs port {:?})", case.label, real.clicks, port_snap.clicks));
        }
        if real.ui_trigger_entries != port_snap.ui_trigger_entries {
            failures.push(format!(
                "{}: ui trigger table differs (real {:?} vs port {:?})",
                case.label, real.ui_trigger_entries, port_snap.ui_trigger_entries
            ));
        }
    }

    for mgr in mgrs {
        reset(mgr);
    }
    if !guard.reload_clean() {
        failures.push("final test zoo reload failed".to_string());
    }
    // Prevent Drop from doing a redundant second reload after we just reloaded cleanly.
    std::mem::forget(guard);
    finish_test(test_name, failures, failure_log)
}

const GLOBAL_ZTHABITATMGR_RVA: u32 = crate::ztworld::mgr::statics::GLOBAL_ZTHABITATMGR_RVA;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const FENCE_TAG_RVA: u32 = 0x0023_8660;
const FENCE_STRENGTH_OFFSET: u32 = 0x15c;
const FENCE_CONDITION_OFFSET: u32 = 0x160;
const HABITAT_MGR_NUM_OFFSET: u32 = 0x68;
const GAME_MGR_FINANCE_MONTH_OFFSET: u32 = 0x10 + 0x14c;
const GAME_MGR_FINANCE_YEAR_OFFSET: u32 = 0x10 + 0x150;
const GAME_MGR_FINANCE_HISTORY_START: u32 = 0x10 + 0x154;
const GAME_MGR_FINANCE_HISTORY_DWORDS: usize = (0x5d0 + 0x9b0 + 0x7c) / 4;
const DEFAULT_TEST_ZOO_PATH: &str = r"C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\Saved Games\reimplementation-test-zoo.zoo";

const FIXTURE_CASH: f32 = 10_000.0;
const FIXTURE_BUILDING_USERS: u32 = 42;
const FIXTURE_BUILDING_INCOME: f32 = 123.5;
const FIXTURE_BUILDING_UPKEEP: f32 = 55.0;
const FIXTURE_GUEST_DATE: (u32, u32) = (0x1234_5678, 0x01c0_0000);

struct TempFileGuard(String);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn world_entities() -> Vec<u32> {
    let world = get_from_memory::<u32>(module_address(GLOBAL_ZTWORLDMGR_RVA));
    let begin = get_from_memory::<u32>(world + 0x80);
    let end = get_from_memory::<u32>(world + 0x84);
    if begin == 0 || end < begin {
        return Vec::new();
    }
    (begin..end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0)
        .collect()
}

unsafe fn type_is_cast_class(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let vtable = get_from_memory::<u32>(entity_type);
    let func: unsafe extern "thiscall" fn(u32, u32) -> u8 = unsafe { std::mem::transmute(get_from_memory::<u32>(vtable + 0x1c)) };
    unsafe { func(entity_type, module_address(tag_rva)) != 0 }
}

fn animal_type_names() -> HashSet<Vec<u8>> {
    let world = get_from_memory::<u32>(module_address(GLOBAL_ZTWORLDMGR_RVA));
    let begin = get_from_memory::<u32>(world + 0x98);
    let end = get_from_memory::<u32>(world + 0x9c);
    let mut names = HashSet::new();
    if begin == 0 || end < begin {
        return names;
    }
    for slot_addr in (begin..end).step_by(4) {
        let et = get_from_memory::<u32>(slot_addr);
        if et != 0 && unsafe { type_is_cast_class(et, ANIMAL_TYPE_TAG_RVA) } {
            let name = object_bytes(et + 0x98);
            if !name.is_empty() {
                names.insert(name);
            }
        }
    }
    names
}

pub(super) fn snapshot_unit_counts() -> Vec<(Vec<u8>, u32)> {
    counter_map::entries().into_iter().map(|(key, count)| (key, count as u32)).collect()
}

pub(super) fn restore_unit_counts(saved: &[(Vec<u8>, u32)]) {
    for (key, _) in counter_map::entries() {
        if let Some((_, count)) = saved.iter().find(|(k, _)| *k == key) {
            counter_map::set(&key, *count as i32);
        }
    }
}

pub(super) struct UnitCountsGuard(pub(super) Vec<(Vec<u8>, u32)>);

impl Drop for UnitCountsGuard {
    fn drop(&mut self) {
        restore_unit_counts(&self.0);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct BeginScenarioSnapshot {
    ret_al: u32,
    mgr_state: u32,
    cash_bits: u32,
    game_mgr_bytes: Vec<u8>,
    finance_month_year: (i32, i32),
    finance_nonzero_dwords: usize,
    building_stats: Vec<(u32, u32, u32)>,
    guest_count: usize,
    guest_dates: Vec<(u32, u32)>,
    animal_counts: Vec<(Vec<u8>, u32)>,
    guest_unit_count: Option<u32>,
    habitat_num: u32,
    fence_health: Vec<(i32, i32)>,
    selected_expansion: i32,
}

fn snapshot_begin_scenario(mgr: u32, ret_al: u32, animal_names: &HashSet<Vec<u8>>) -> BeginScenarioSnapshot {
    let game = get_from_memory::<u32>(module_address(GLOBAL_ZTGAMEMGR_RVA));
    let habitat_mgr = get_from_memory::<u32>(module_address(GLOBAL_ZTHABITATMGR_RVA));

    let finance_month_year = (
        get_from_memory::<i32>(game + GAME_MGR_FINANCE_MONTH_OFFSET),
        get_from_memory::<i32>(game + GAME_MGR_FINANCE_YEAR_OFFSET),
    );
    let finance_nonzero_dwords = snapshot_dwords(game + GAME_MGR_FINANCE_HISTORY_START, GAME_MGR_FINANCE_HISTORY_DWORDS)
        .into_iter()
        .filter(|&word| word != 0)
        .count();

    let mut building_stats = Vec::new();
    let mut guest_dates = Vec::new();
    let mut fence_health = Vec::new();
    for entity in world_entities() {
        if unsafe { entity_type_matches(entity, BUILDING_TAG_RVA) } {
            building_stats.push((
                get_from_memory::<u32>(entity + building_offsets::TOTAL_USERS),
                get_from_memory::<u32>(entity + building_offsets::TOTAL_INCOME),
                get_from_memory::<u32>(entity + building_offsets::TOTAL_UPKEEP),
            ));
        } else if unsafe { entity_type_matches(entity, GUEST_TYPE_TAG_RVA) } {
            guest_dates.push((
                get_from_memory::<u32>(entity + guest_offsets::DATE),
                get_from_memory::<u32>(entity + guest_offsets::DATE + 4),
            ));
        } else if unsafe { entity_type_matches(entity, FENCE_TAG_RVA) } {
            fence_health.push((
                get_from_memory::<i32>(entity + FENCE_STRENGTH_OFFSET),
                get_from_memory::<i32>(entity + FENCE_CONDITION_OFFSET),
            ));
        }
    }

    let unit_counts = snapshot_unit_counts();
    let guest_tag = object_bytes(module_address(GUEST_TYPE_TAG_RVA));
    let guest_unit_count = unit_counts.iter().find(|(k, _)| *k == guest_tag).map(|(_, c)| *c);
    let animal_counts: Vec<(Vec<u8>, u32)> = unit_counts
        .into_iter()
        .filter(|(k, _)| animal_names.contains(k))
        .collect();

    BeginScenarioSnapshot {
        ret_al,
        mgr_state: get_from_memory::<u32>(mgr + mgr_offsets::STATE),
        cash_bits: get_from_memory::<u32>(game + 0x0c),
        game_mgr_bytes: snapshot(game, GAME_MGR_SIZE),
        finance_month_year,
        finance_nonzero_dwords,
        building_stats,
        guest_count: guest_dates.len(),
        guest_dates,
        animal_counts,
        guest_unit_count,
        habitat_num: get_from_memory::<u32>(habitat_mgr + HABITAT_MGR_NUM_OFFSET),
        fence_health,
        selected_expansion: get_from_memory::<i32>(module_address(EXPANSION_CURRENT_RVA)),
    }
}

/// ZTSCENARIOMGR_BEGIN_SCENARIO_REAL_VS_PORT: live real-vs-port comparison of `ZTScenarioMgr::beginScenario` (`0x4c998b`)'s
/// success path over a prepared fixture zoo, covering every `[start]` reset key (`reset`, `resetdate`, `resetanimals`,
/// `resetguests`, `resethabitats`, `resetfences`, and none) and every cash path (`cash = -1` with `setcash`, `addcash`,
/// both, and neither; plus `cash > 0` and `cash = 0`).
pub(crate) fn run_ztscenariomgr_begin_scenario_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOMGR_BEGIN_SCENARIO_REAL_VS_PORT";
    let mut guard = CommonSetupWorldGuard::capture();
    let _unit_counts_guard = UnitCountsGuard(snapshot_unit_counts());
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();

    let source_zoo = std::env::var("OPENZT_TEST_ZOO").unwrap_or_else(|_| DEFAULT_TEST_ZOO_PATH.to_string());
    let header: Vec<u8> = std::fs::read(&source_zoo).map(|bytes| bytes.into_iter().take(16).collect()).unwrap_or_default();
    if header.len() != 16 {
        failures.push(format!("could not read 16-byte header from {source_zoo}"));
        return finish_test(test_name, failures, failure_log);
    }

    // Mutate the live test zoo so every reset key has observable state to reset, then save it as a temporary fixture zoo.
    let mut building_count = 0usize;
    let mut guest_count = 0usize;
    let mut damaged_fence_indices = Vec::new();
    let mut fence_index = 0usize;
    for entity in world_entities() {
        if unsafe { entity_type_matches(entity, BUILDING_TAG_RVA) } {
            save_to_memory(entity + building_offsets::TOTAL_USERS, FIXTURE_BUILDING_USERS);
            save_to_memory(entity + building_offsets::TOTAL_INCOME, FIXTURE_BUILDING_INCOME);
            save_to_memory(entity + building_offsets::TOTAL_UPKEEP, FIXTURE_BUILDING_UPKEEP);
            building_count += 1;
        } else if unsafe { entity_type_matches(entity, GUEST_TYPE_TAG_RVA) } {
            save_to_memory(entity + guest_offsets::DATE, FIXTURE_GUEST_DATE.0);
            save_to_memory(entity + guest_offsets::DATE + 4, FIXTURE_GUEST_DATE.1);
            guest_count += 1;
        } else if unsafe { entity_type_matches(entity, FENCE_TAG_RVA) } {
            let strength = get_from_memory::<i32>(entity + FENCE_STRENGTH_OFFSET);
            let condition = get_from_memory::<i32>(entity + FENCE_CONDITION_OFFSET);
            if strength > 5 && condition > 1 {
                save_to_memory(entity + FENCE_STRENGTH_OFFSET, 1i32);
                save_to_memory(entity + FENCE_CONDITION_OFFSET, 1i32);
                damaged_fence_indices.push(fence_index);
            }
            fence_index += 1;
        }
    }

    let animal_names = animal_type_names();
    // Ensure existing animal entries in the counter map have non-zero counts so `resetanimals` has work to do.
    for (key, count) in counter_map::entries() {
        if animal_names.contains(&key) && count == 0 {
            counter_map::set(&key, 5);
        }
    }
    let fixture_unit_counts = snapshot_unit_counts();
    let fixture_nonzero_animals = fixture_unit_counts
        .iter()
        .filter(|(k, c)| animal_names.contains(k) && *c > 0)
        .count();

    if building_count == 0 {
        failures.push("fixture zoo has no buildings for resetScenery".to_string());
    }
    if guest_count == 0 {
        failures.push("fixture zoo has no guests for resetdate/resetguests".to_string());
    }
    if damaged_fence_indices.is_empty() {
        failures.push("fixture zoo has no repairable fences for resetfences".to_string());
    }
    if fixture_nonzero_animals == 0 {
        failures.push("fixture zoo has no non-zero animal counts in DAT_0063e260".to_string());
    }
    if !failures.is_empty() {
        return finish_test(test_name, failures, failure_log);
    }

    let fixture_zoo_path = temp_path("openzt_begin_scenario_fixture.zoo");
    let _temp_guard = TempFileGuard(fixture_zoo_path.clone());
    let fixture_cstr = CString::new(fixture_zoo_path.as_bytes()).expect("fixture path has no NUL");
    {
        let world = globals().ztworldmgr_ptr() as *const u32;
        let file = unsafe { FOPEN.original()(fixture_cstr.as_ptr() as u32, c"wb".as_ptr()) };
        if file.is_null() {
            failures.push(format!("fopen(wb) failed for {fixture_zoo_path}"));
            return finish_test(test_name, failures, failure_log);
        }
        let header_ok = write_raw_bytes(header.as_ptr() as u32, 16, file as *const i8);
        unsafe { REMOVE_TRANSIENTS.hooked()(world as i32) };
        let saved_ok = unsafe { ZTWORLDMGR_SAVE.hooked()(world, file) };
        unsafe { RESTORE_ALL_TANK_OWNED_TRANSIENTS.hooked()(world as i32) };
        unsafe { FCLOSE.original()(file) };
        if !header_ok || !saved_ok {
            failures.push(format!("failed to write fixture zoo {fixture_zoo_path} (header_ok={header_ok}, saved_ok={saved_ok})"));
            return finish_test(test_name, failures, failure_log);
        }
    }

    let mktg_path = CAPTURED_MARKETING_PATH.get().map(|s| s.as_str()).unwrap_or("mktg.cfg");

    struct Case<'a> {
        label: &'a str,
        extra_start: &'a str,
        cash_arg: i32,
        expected_cash: f32,
        expect_date_reset: bool,
        expect_animals_reset: bool,
        expect_guests_removed: bool,
        expect_habitats_reset: bool,
        expect_fences_healed: bool,
    }

    // Orthogonal combinations covering all 7 reset key cases (none + 6 keys) and all 5 cash paths (+ cash=0 boundary)
    // in 7 cases instead of 12, keeping the number of full zoo loads down.
    let cases = [
        Case {
            label: "none_cash_neither",
            extra_start: "",
            cash_arg: -1,
            expected_cash: FIXTURE_CASH,
            expect_date_reset: false,
            expect_animals_reset: false,
            expect_guests_removed: false,
            expect_habitats_reset: false,
            expect_fences_healed: false,
        },
        Case {
            label: "reset_cash_set",
            extra_start: "reset=1\nsetcash=77777\n",
            cash_arg: -1,
            expected_cash: 77_777.0,
            expect_date_reset: true,
            expect_animals_reset: true,
            expect_guests_removed: true,
            expect_habitats_reset: true,
            expect_fences_healed: false,
        },
        Case {
            label: "resetdate_cash_add",
            extra_start: "resetdate=1\naddcash=2500\n",
            cash_arg: -1,
            expected_cash: FIXTURE_CASH + 2500.0,
            expect_date_reset: true,
            expect_animals_reset: false,
            expect_guests_removed: false,
            expect_habitats_reset: false,
            expect_fences_healed: false,
        },
        Case {
            label: "resetanimals_cash_both",
            extra_start: "resetanimals=1\nsetcash=50000\naddcash=4321\n",
            cash_arg: -1,
            expected_cash: 54_321.0,
            expect_date_reset: false,
            expect_animals_reset: true,
            expect_guests_removed: false,
            expect_habitats_reset: false,
            expect_fences_healed: false,
        },
        Case {
            label: "resetguests_cash_arg",
            extra_start: "resetguests=1\nsetcash=99999\naddcash=1111\n",
            cash_arg: 12_345,
            expected_cash: 12_345.0,
            expect_date_reset: false,
            expect_animals_reset: false,
            expect_guests_removed: true,
            expect_habitats_reset: false,
            expect_fences_healed: false,
        },
        Case {
            label: "resethabitats_cash_zero",
            extra_start: "resethabitats=1\nsetcash=99999\n",
            cash_arg: 0,
            expected_cash: 0.0,
            expect_date_reset: false,
            expect_animals_reset: false,
            expect_guests_removed: false,
            expect_habitats_reset: true,
            expect_fences_healed: false,
        },
        Case {
            label: "resetfences_cash_neither",
            extra_start: "resetfences=1\n",
            cash_arg: -1,
            expected_cash: FIXTURE_CASH,
            expect_date_reset: false,
            expect_animals_reset: false,
            expect_guests_removed: false,
            expect_habitats_reset: false,
            expect_fences_healed: true,
        },
    ];

    // Baseline values captured from the first (`none_cash_neither`) case so later cases can assert exact changes
    // relative to what `LOAD_FILE` + `commonSetup` leaves behind.
    let mut baseline_finance_nonzero: Option<usize> = None;
    let mut baseline_habitat_num: Option<u32> = None;

    for case in &cases {
        let scn_path = format!("scenario/openzt_begin_success/{}.scn", case.label);
        // `commonSetup` calls `ZTGameMgr::setNewGameDefaults` (which zeroes cash), then runs `[start] triggers`.
        // Seeding `FIXTURE_CASH` via a start trigger ensures `cash = -1` (neither), `addcash`, `setcash`, and `cash = 0`
        // all produce distinct, observable final cash values.
        let scn_body = format!(
            "[desc]\nexpansion=0\nexpansionLocked=0\n\n\
             [start]\nsavegame={fixture_zoo_path}\nmarketing={mktg_path}\ntriggers=seed_cash\n{}\n\
             [seed_cash]\ntrulea=3\ntruleb=1\ntarga={}\n",
            case.extra_start,
            FIXTURE_CASH as i32
        );
        let synth_scn = SyntheticConfig::at_path(&scn_path, &scn_body);

        let mut outcomes = Vec::new();
        for (index, (port, pole_name)) in poles().into_iter().enumerate() {
            let mgr = mgrs[index];
            reset(mgr);
            let loaded = unsafe { ATTEMPT_0.hooked()((mgr + mgr_offsets::CONFIG) as *const u32, synth_scn.path_cstr().as_ptr()) };
            if !loaded {
                failures.push(format!("{}/{pole_name}: failed to load synthetic scenario", case.label));
                break;
            }
            save_to_memory(mgr + mgr_offsets::STATE, 4u32);
            guard.restore_non_reloaded_globals();
            restore_unit_counts(&fixture_unit_counts);

            scenario_dialog_recorder::begin_capture();
            display_message_recorder::begin_capture();
            scenario_key_recorder::begin_capture(0);
            unlock_entity_recorder::begin_capture();
            ui_click_recorder::begin_capture();

            let ret = with_zt(port, || unsafe { BEGIN_SCENARIO.hooked()(mgr as *const u32, case.cash_arg) });

            let _clicks = ui_click_recorder::end_capture();
            let _unlocks = unlock_entity_recorder::end_capture();
            let _keys = scenario_key_recorder::end_capture();
            let _messages = display_message_recorder::end_capture();
            let _dialogs = scenario_dialog_recorder::end_capture();

            outcomes.push(snapshot_begin_scenario(mgr, ret & 0xff, &animal_names));
        }

        if outcomes.len() != 2 {
            continue;
        }
        let (real, port_snap) = (&outcomes[0], &outcomes[1]);

        // Record the `none_cash_neither` baseline for fields that `LOAD_FILE` / `commonSetup` populate.
        if case.label == "none_cash_neither" {
            baseline_finance_nonzero = Some(real.finance_nonzero_dwords);
            baseline_habitat_num = Some(real.habitat_num);
            if real.habitat_num <= 1 {
                failures.push(format!("none_cash_neither: expected baseline habitat_num > 1, got {}", real.habitat_num));
            }
        }

        // Assert vanilla actually performed (or skipped) every expected effect so both poles cannot pass trivially.
        if real.ret_al != 1 || real.mgr_state != 0 {
            failures.push(format!("{}: vanilla returned {} with state {}, expected 1/0", case.label, real.ret_al, real.mgr_state));
        }
        if real.cash_bits != case.expected_cash.to_bits() {
            failures.push(format!(
                "{}: vanilla cash {} ({:#x}), expected {}",
                case.label,
                f32::from_bits(real.cash_bits),
                real.cash_bits,
                case.expected_cash
            ));
        }
        if case.expect_date_reset {
            // `ZooStatus::resetFinanceInfo` zeroes the history regions (clearing the slots `commonSetup`'s
            // `ratingChecks` populated) and calls `calculateSums`, strictly lowering the non-zero dword count.
            if real.finance_month_year != (1, 0)
                || baseline_finance_nonzero.is_some_and(|base| real.finance_nonzero_dwords >= base)
            {
                failures.push(format!(
                    "{}: vanilla did not reset finance info: month/year {:?}, nonzero_dwords {} (baseline {:?})",
                    case.label, real.finance_month_year, real.finance_nonzero_dwords, baseline_finance_nonzero
                ));
            }
            if !real.building_stats.iter().all(|&(u, i, up)| u == 0 && i == 0 && up == 0) {
                failures.push(format!("{}: vanilla did not reset building stats", case.label));
            }
            if !case.expect_guests_removed {
                if real.guest_count != guest_count {
                    failures.push(format!(
                        "{}: vanilla resetdate changed guest count {} -> {}",
                        case.label, guest_count, real.guest_count
                    ));
                }
                if real.guest_dates.iter().any(|&d| d == FIXTURE_GUEST_DATE) {
                    failures.push(format!("{}: vanilla resetGuestsWithoutRemoving did not update guest dates", case.label));
                }
            }
        } else {
            if !case.expect_guests_removed
                && baseline_finance_nonzero.is_some_and(|base| real.finance_nonzero_dwords != base)
            {
                failures.push(format!(
                    "{}: vanilla unexpectedly changed finance info: nonzero_dwords {} (baseline {:?})",
                    case.label, real.finance_nonzero_dwords, baseline_finance_nonzero
                ));
            }
            // Note: `guesticide` calls `ZTBuilding::removeUserIfPresent`, which collects payment for guests inside
            // commerce buildings and adds to `TOTAL_INCOME`, so only `TOTAL_USERS` and `TOTAL_UPKEEP` stay untouched
            // when `resetguests` runs; when neither `resetdate` nor `resetguests` runs, all three stay untouched.
            if case.expect_guests_removed {
                if !real
                    .building_stats
                    .iter()
                    .all(|&(u, _, up)| u == FIXTURE_BUILDING_USERS && up == FIXTURE_BUILDING_UPKEEP.to_bits())
                {
                    failures.push(format!("{}: vanilla unexpectedly changed building users/upkeep", case.label));
                }
            } else {
                let expected_bldg = (FIXTURE_BUILDING_USERS, FIXTURE_BUILDING_INCOME.to_bits(), FIXTURE_BUILDING_UPKEEP.to_bits());
                if !real.building_stats.iter().all(|&s| s == expected_bldg) {
                    failures.push(format!("{}: vanilla unexpectedly changed building stats", case.label));
                }
            }
            if !case.expect_guests_removed && !real.guest_dates.iter().all(|&d| d == FIXTURE_GUEST_DATE) {
                failures.push(format!("{}: vanilla unexpectedly changed guest dates", case.label));
            }
        }

        if case.expect_animals_reset {
            if real.animal_counts.is_empty() || !real.animal_counts.iter().all(|(_, c)| *c == 0) {
                failures.push(format!("{}: vanilla did not zero animal counts", case.label));
            }
        } else if !real.animal_counts.iter().any(|(_, c)| *c > 0) {
            failures.push(format!("{}: vanilla unexpectedly zeroed animal counts", case.label));
        }

        if case.expect_guests_removed {
            if real.guest_count != 0 || real.guest_unit_count != Some(0) {
                failures.push(format!(
                    "{}: vanilla guesticide left guest_count={}, guest_unit_count={:?}",
                    case.label, real.guest_count, real.guest_unit_count
                ));
            }
        } else if real.guest_count != guest_count {
            failures.push(format!(
                "{}: vanilla unexpectedly changed guest_count {} -> {}",
                case.label, guest_count, real.guest_count
            ));
        }

        let expected_hab = if case.expect_habitats_reset {
            1
        } else {
            baseline_habitat_num.unwrap_or(real.habitat_num)
        };
        if real.habitat_num != expected_hab {
            failures.push(format!("{}: vanilla habitat_num {}, expected {}", case.label, real.habitat_num, expected_hab));
        }

        if case.expect_fences_healed {
            let unhealed = damaged_fence_indices
                .iter()
                .filter(|&&idx| {
                    let &(s, c) = &real.fence_health[idx];
                    s <= 1 || c <= 1
                })
                .count();
            if unhealed != 0 {
                failures.push(format!("{}: vanilla resetfences left {unhealed} damaged fences unhealed", case.label));
            }
        } else {
            let changed = damaged_fence_indices
                .iter()
                .filter(|&&idx| real.fence_health[idx] != (1, 1))
                .count();
            if changed != 0 {
                failures.push(format!("{}: vanilla unexpectedly healed {changed} damaged fences", case.label));
            }
        }

        // Field-by-field real-vs-port comparison.
        if real.ret_al != port_snap.ret_al || real.mgr_state != port_snap.mgr_state {
            failures.push(format!(
                "{}: ret/state differ (real ({}, {}) vs port ({}, {}))",
                case.label, real.ret_al, real.mgr_state, port_snap.ret_al, port_snap.mgr_state
            ));
        }
        if real.cash_bits != port_snap.cash_bits {
            failures.push(format!(
                "{}: cash differs (real {} vs port {})",
                case.label,
                f32::from_bits(real.cash_bits),
                f32::from_bits(port_snap.cash_bits)
            ));
        }
        if real.game_mgr_bytes != port_snap.game_mgr_bytes {
            let diffs: Vec<(usize, u8, u8)> = real
                .game_mgr_bytes
                .iter()
                .zip(&port_snap.game_mgr_bytes)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(off, (&a, &b))| (off, a, b))
                .collect();
            let preview: Vec<String> = diffs.iter().take(12).map(|(off, a, b)| format!("{off:#x}:{a:#02x}!={b:#02x}")).collect();
            failures.push(format!(
                "{}: {} ZTGameMgr bytes differ between real and port ({})",
                case.label,
                diffs.len(),
                preview.join(", ")
            ));
        }
        if real.building_stats != port_snap.building_stats {
            failures.push(format!("{}: building_stats differ between real and port", case.label));
        }
        if real.guest_count != port_snap.guest_count || real.guest_dates != port_snap.guest_dates {
            failures.push(format!(
                "{}: guests differ (real count {} vs port count {})",
                case.label, real.guest_count, port_snap.guest_count
            ));
        }
        if real.animal_counts != port_snap.animal_counts || real.guest_unit_count != port_snap.guest_unit_count {
            failures.push(format!(
                "{}: unit counts differ (real guest {:?} vs port guest {:?})",
                case.label, real.guest_unit_count, port_snap.guest_unit_count
            ));
        }
        if real.habitat_num != port_snap.habitat_num {
            failures.push(format!(
                "{}: habitat_num differs (real {} vs port {})",
                case.label, real.habitat_num, port_snap.habitat_num
            ));
        }
        if real.fence_health != port_snap.fence_health {
            failures.push(format!("{}: fence_health differs between real and port", case.label));
        }
        if real.selected_expansion != port_snap.selected_expansion {
            failures.push(format!(
                "{}: selected_expansion differs (real {} vs port {})",
                case.label, real.selected_expansion, port_snap.selected_expansion
            ));
        }
    }

    for mgr in mgrs {
        reset(mgr);
    }
    if !guard.reload_clean() {
        failures.push("final test zoo reload failed".to_string());
    }
    std::mem::forget(guard);
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENARIOMGR_RUST_ALLOCATION_LIFECYCLE`: builds one manager through the real `CreateZTScenarioMgr` (`.vanilla()`) and one
/// through the installed create detour (`.hooked()`, a `Box` block with the ported constructors run on it), and
/// compares what both constructors write by value: the vtable, the flag at `+4`, the scenario count at `+0xc`, the zeroed
/// word at `+0x14`, the unlock state words at `+0x30`/`+0x34`..`+0x3c`, and the empty extra-config vector at `+0x40`. Then
/// checks the registry (the detour-built manager is owned, the vanilla one is not), destroys the vanilla one through the real
/// destructor (`.vanilla()`) and the detour-built one through the installed destructor (`.hooked()`, which frees through `Box`),
/// and checks the port's manager ended released.
pub(crate) fn run_ztscenariomgr_rust_allocation_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::ztscenario::ztscenariomgr::SCENARIO_MGR_ALLOCATIONS;

    let test_name = "ZTSCENARIOMGR_RUST_ALLOCATION_LIFECYCLE";
    let mut failures: Vec<String> = Vec::new();

    let real_ptr = crate::reimplementation_tests::harness::with_ports_off(&["ztscenario::manager"], || unsafe {
        openzt_detour::generated::standalone::CREATE_ZTSCENARIO_MGR.vanilla()()
    });
    let rust_ptr = unsafe { openzt_detour::generated::standalone::CREATE_ZTSCENARIO_MGR.hooked()() };
    if real_ptr.is_null() || rust_ptr.is_null() {
        failures.push(format!("a create returned null (real {real_ptr:?}, port {rust_ptr:?})"));
        return finish_test(test_name, failures, failure_log);
    }

    if !SCENARIO_MGR_ALLOCATIONS.owns(rust_ptr) {
        failures.push("the create detour did not register its manager".to_string());
    }
    if SCENARIO_MGR_ALLOCATIONS.owns(real_ptr) {
        failures.push("the vanilla manager is registered as Rust-owned".to_string());
    }

    let (real, rust) = unsafe { (std::slice::from_raw_parts(real_ptr as *const u8, 0x4c), std::slice::from_raw_parts(rust_ptr as *const u8, 0x4c)) };
    for (label, range) in [
        ("vtable", 0x00..0x04),
        ("flag at +4", 0x04..0x05),
        ("scenario count", 0x0c..0x10),
        ("word at +0x14", 0x14..0x18),
        ("word at +0x30", 0x30..0x34),
        ("vector at +0x34", 0x34..0x40),
        ("extra configs", 0x40..0x4c),
    ] {
        if real[range.clone()] != rust[range.clone()] {
            failures.push(format!("{label}: real {:02x?}, port {:02x?}", &real[range.clone()], &rust[range]));
        }
    }

    unsafe { DESTRUCTOR.vanilla()(real_ptr, 1) };
    unsafe { DESTRUCTOR.hooked()(rust_ptr, 1) };
    if SCENARIO_MGR_ALLOCATIONS.owns(rust_ptr) {
        failures.push("the destructor left the port's manager registered".to_string());
    }

    finish_test(test_name, failures, failure_log)
}
