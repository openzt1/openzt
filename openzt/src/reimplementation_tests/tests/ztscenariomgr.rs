//! Live comparison tests for `ztscenario::ztscenariomgr`: `ZTScenarioMgr`'s `setCash`, `addCash`, `beginScenario`,
//! `resumeScenario`, `prepareScenario`, `endScenario`, `commonSetup`'s read-only helpers and its destructor, run against real
//! vanilla.
//!
//! Managers are standalone blocks built by vanilla's own `BFScenarioMgr` constructor (the live `GLOBAL_ZTScenarioMgr` is never
//! touched), as in `bfscenariomgr.rs`. The vanilla pole switches the `ztscenario::ztscenariomgr` detours off; the port pole runs the
//! hooked addresses. A fixture's vtable can be a copy, so `ZTScenarioMgr::prepareScenario` builds real goals, or `loadScenario` and
//! `beginScenario` only record what `endScenario` asks of them.
//!
//! `commonSetup` and the whole of `beginScenario` replace the live world (the scenario's own save, the research tree, the layouts), so
//! they are covered end to end by `ZTSCENARIO_LOAD_DUMP`, whose `world:` line records their effect, not by a test of their own here.
//! `endScenario`'s `[completion] unlock` loop and "yes" confirmation branch (`gameopts::stopGame` + follow-up panel `show`) are
//! covered via `unlock_entity_recorder`, `stop_game_recorder` and `alert_recorder`.

use std::{ffi::CString, sync::Mutex};

use openzt_detour::generated::{
    bfconfigfile::ATTEMPT_0,
    bfscenariomgr::{CONSTRUCTOR, GET_DEFAULT_EXPANSION_ID, GET_EXPANSION_LOCKED, GET_NAME, LOAD_SCENARIO_0},
    standalone::OPERATOR_NEW,
    ztscenariomgr::{ADD_CASH, BEGIN_SCENARIO, DESTRUCTOR, END_SCENARIO, PREPARE_SCENARIO, RESUME_SCENARIO, SET_CASH},
};

use super::{
    bfscenariomgr::{build_goals, compare, freelist_growth, freelist_lengths, goal_state, goal_vector, manager_pair, module_address, new_manager, observe, poles, reset, set_path, tree_paths, vtable_copy, Vtable, BFMGR_VTABLE_RVA, GOAL_CONFIG, MANAGER_WORDS},
    ztscenariogoals::LoadedConfig,
};
use crate::{
    detour_toggles,
    globals::globals,
    reimplementation_tests::{
        alert_recorder,
        harness::finish_test,
        scenario_key_recorder,
        stop_game_recorder,
        synthetic_config::SyntheticConfig,
        unlock_entity_recorder,
    },
    util::{get_from_memory, save_to_memory},
    vanilla_string::c_string_bytes,
    ztscenario::{
        manager::{add_goal, mgr_offsets, slot},
        ztscenariomgr::live_support,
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
    if status.len() != 11 {
        failures.push(format!("expected 11 detours, found {}", status.len()));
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
                    GET_NAME.hooked()(mgr as *const u32),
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
fn observe_extra_configs(mgr: u32) -> Vec<String> {
    let begin = get_from_memory::<u32>(mgr + 0x40);
    let end = get_from_memory::<u32>(mgr + 0x44);
    let capacity = get_from_memory::<u32>(mgr + 0x48);
    let count = end.wrapping_sub(begin) / 0xc;
    let mut lines = vec![format!("extra configs {count}, capacity {}", capacity.wrapping_sub(begin) / 0xc)];
    for index in 0..count {
        lines.push(format!("extra config {index}: key count {}", get_from_memory::<u32>(begin + index * 0xc + 4)));
    }
    lines
}

/// ZTSCENARIOMGR_PREPARE_REAL_VS_PORT: `prepareScenario` through `loadScenario` over every installed scenario and some freeform maps
/// (each pulls in `extragoals` files), comparing the goals built, the extra configs held and the return value; and on a running manager.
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
        }
        compare(&format!("prepare({})", String::from_utf8_lossy(path)), &outcomes[0], &outcomes[1], &mut failures);
        if outcomes[1].iter().any(|line| line.starts_with("extra configs") && !line.starts_with("extra configs 0")) {
            with_extras += 1;
        }
    }
    if with_extras < 3 {
        failures.push(format!("only {with_extras} scenarios built extragoals configs; the extragoals loop is untested"));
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
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOMGR_DESTRUCTOR_REAL_VS_PORT: `~ZTScenarioMgr` over managers vanilla prepared (so the `extragoals` configs are in the vector),
/// bare, and through the deleting form: the growth of every size-class freelist, the value returned and the vtable left behind.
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
            let before = freelist_lengths();
            let ret = with_zt(port, || unsafe { DESTRUCTOR.hooked()(mgr as *const u32, flags) });
            let after = freelist_lengths();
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
        if scenario.is_some_and(|name| name.contains("beach")) && extras == 0 {
            failures.push(format!("{label}: the scenario built no extragoals configs, so the vector release is untested"));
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
