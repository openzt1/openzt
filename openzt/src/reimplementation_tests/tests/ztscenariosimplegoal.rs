//! Compares the scenario goal overrides in `crate::ztscenario` against real vanilla: `ZTScenarioSimpleGoal::eval`'s
//! award-count and show-income arms, and `eval14`.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use openzt_detour::generated::ztawardmgr as gen_ztawardmgr;
use openzt_detour::generated::ztscenariosimplegoal::{EVAL, EVAL14, TRIGGER};
use openzt_detour::generated::ztshowmgr::{CONSTRUCTOR as ZTSHOWMGR_CONSTRUCTOR, REGISTER_SHOW};
use std::collections::BTreeMap;
use std::io::Write;
use tracing::{error, info};

use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::write_success_line;
use crate::reimplementation_tests::{display_message_recorder, io_redirect, scenario_dialog_recorder};
use crate::util::{get_from_memory, save_to_memory};
use crate::ztawardmgr::{self, live_support as award_live_support};
use crate::ztscenario::goals::simple_offsets;
use crate::ztscenario::live_support as scenario_live_support;
use crate::ztshow::script::live_support as script_live_support;
use crate::ztshow::{find_or_insert_pending_script_node, find_pending_script_node};
use crate::ztshowinfo::live_support as ztshow_live_support;
use crate::ztshowmgr::{live_support as showmgr_live_support, ztshowmgr::lock_show_store};
use crate::ztshowscriptmgr;

use super::ztawardmgr::reset_awardmgr_both_sides;

/// ZTSCENARIOSIMPLEGOAL_EVAL_AWARD_COUNT: `eval`'s award-count arm, on a synthetic, zeroed, leaked
/// `ZTScenarioSimpleGoal` (every case here only touches `+0xc`/`+0x10`/`+0x1c`). Seeds the same non-zero
/// award count in both representations (the real vector via `ADD_AWARD.original()`, the Rust store via
/// `ztawardmgr::add_award`) so a mismatch would be visible, then compares real vanilla with the hooked
/// `EVAL` for the gate-passing case at the exact threshold boundary, the gate-failing case just past it,
/// and two unrelated submetrics under the same goal kind.
pub(crate) fn run_ztscenariosimplegoal_eval_award_count_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOSIMPLEGOAL_EVAL_AWARD_COUNT";
    let game_mgr_ptr = globals().ztgamemgr_ptr();
    if game_mgr_ptr.is_null() {
        info!("Skipping {}: GLOBAL_ZTGameMgr not initialized at this injection point", test_name);
        write_success_line(failure_log, &format!("{} (skipped: ZTGameMgr not initialized)", test_name));
        return false;
    }

    let field_0x15c = get_from_memory::<i32>(game_mgr_ptr as u32 + 0x15c);
    let field_0x160 = get_from_memory::<i32>(game_mgr_ptr as u32 + 0x160);
    let threshold_boundary = field_0x15c + field_0x160 * 12;

    let real_ptr = award_live_support::real_ptr();
    reset_awardmgr_both_sides();
    for id in [9_100_001i32, 9_100_002, 9_100_003] {
        unsafe { gen_ztawardmgr::ADD_AWARD.original()(real_ptr, id) };
        ztawardmgr::add_award(id);
    }

    let goal = FakeObject::<class::ZtScenarioSimpleGoal>::new();
    let goal_ptr = goal.addr() as *const u32;

    let cases: [(&str, i32, i32, i32); 4] = [
        ("gate-passing at boundary", 1, 0xb, threshold_boundary),
        ("gate-failing just past boundary", 1, 0xb, threshold_boundary + 1),
        ("unrelated submetric 0", 1, 0, threshold_boundary),
        ("unrelated submetric 7", 1, 7, threshold_boundary),
    ];

    let mut fail_flag = false;
    for (label, kind, submetric, threshold) in cases {
        save_to_memory::<i32>(goal_ptr as u32 + 0xc, kind);
        save_to_memory::<i32>(goal_ptr as u32 + 0x10, submetric);
        save_to_memory::<i32>(goal_ptr as u32 + 0x1c, threshold);

        let expected = unsafe { EVAL.vanilla()(goal_ptr) };
        let actual = unsafe { EVAL.hooked()(goal_ptr) };

        if expected != actual {
            error!("{} mismatch for case '{}': expected={}, actual={}", test_name, label, expected, actual);
            if let Some(log_file) = failure_log {
                let _ = log_file
                    .write_all(format!("Test Failed {}: case '{}', expected={}, actual={}\n", test_name, label, expected, actual).as_bytes());
            }
            fail_flag = true;
        }
    }

    drop(goal);

    if !fail_flag {
        write_success_line(failure_log, test_name);
    }
    fail_flag
}

const RVA_GLOBAL_ZTSHOWMGR: u32 = 0x0023_9008;

const PRESENT_UNIT_TYPE: u32 = 7;
const ABSENT_UNIT_TYPE: u32 = 999;

fn finish_test(test_name: &str, failures: Vec<String>, failure_log: &mut Option<std::fs::File>) -> bool {
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        return false;
    }
    for msg in &failures {
        error!("{}: {}", test_name, msg);
    }
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, failures.join("; ")).as_bytes());
    }
    true
}

/// Empties the Rust show store for a test's own fixtures and puts the live contents back on drop.
struct StoreSwap(BTreeMap<u16, u32>);

impl StoreSwap {
    fn new() -> Self {
        Self(std::mem::take(&mut lock_show_store().registered_shows))
    }
}

impl Drop for StoreSwap {
    fn drop(&mut self) {
        lock_show_store().registered_shows = std::mem::take(&mut self.0);
    }
}

/// Runs `body` with `GLOBAL_ZTShowMgr` pointing at `mgr`, so real vanilla walks `mgr`'s show tree.
fn with_show_mgr<T>(mgr: u32, body: impl FnOnce() -> T) -> T {
    struct Restore(u32, u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            save_to_memory(self.0, self.1);
        }
    }
    let global = get_module_base("zoo.exe") as u32 + RVA_GLOBAL_ZTSHOWMGR;
    let _restore = Restore(global, get_from_memory::<u32>(global));
    save_to_memory(global, mgr);
    body()
}

/// A standalone vanilla `ZTShowMgr`, leaked: its tree nodes are vanilla's to free.
fn build_vanilla_show_mgr() -> u32 {
    let mgr = showmgr_live_support::allocate_uninitialized() as u32;
    unsafe {
        std::ptr::write_bytes(mgr as *mut u8, 0, 0x44);
        ZTSHOWMGR_CONSTRUCTOR.vanilla()(mgr as *const u32);
    }
    mgr
}

/// A node of a show's `+0x44` map, coloured black so vanilla's own insert can rebalance around it.
fn show_map_node(show: u32, unit_type: u32, script_id: u16) -> u32 {
    let (node, _) = find_or_insert_pending_script_node(show, unit_type);
    save_to_memory::<u8>(node, 1);
    save_to_memory(node + 0x1c, script_id);
    node
}

/// A show with its own totals and four map entries, two of which carry a script.
fn build_income_show(id: u16, attendance: i32, totals: [f32; 4], per_type: (f32, f32, i32)) -> u32 {
    let show = ztshow_live_support::build_standalone_show_info_via_real_ctor();
    save_to_memory(show + 0x70, id);
    save_to_memory(show + 0x84, attendance);
    for (offset, value) in [0x8c, 0x90, 0x98, 0x9c].into_iter().zip(totals) {
        save_to_memory(show + offset, value);
    }
    let node = show_map_node(show, PRESENT_UNIT_TYPE, 1);
    save_to_memory(node + 0x2c, per_type.0);
    save_to_memory(node + 0x30, per_type.1);
    save_to_memory(node + 0x3c, per_type.2);
    show_map_node(show, 9, 0);
    show_map_node(show, 11, 0xffff);
    show_map_node(show, 12, 5);
    show
}

/// Puts `show` in the Rust store and in the standalone vanilla tree, under the id it already holds.
fn register_on_both_sides(mgr: u32, show: u32, failures: &mut Vec<String>) {
    let id = get_from_memory::<u16>(show + 0x70);
    lock_show_store().registered_shows.insert(id, show);
    if !unsafe { REGISTER_SHOW.vanilla()(mgr as *const u32, show as *const u32, false) } {
        failures.push(format!("vanilla registerShow failed for show {id}"));
    }
}

/// ZTSCENARIO_SHOW_INCOME_REAL_VS_PORT: `eval`'s `rulea` 15 arm (show income and attendance) for every
/// `ruleb`, over the show totals and over one unit type's map entries. Real vanilla walks a tree built by
/// vanilla's `registerShow`; the port walks `SHOW_STORE` holding the same shows.
pub(crate) fn run_ztscenario_show_income_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIO_SHOW_INCOME_REAL_VS_PORT";
    let _store = StoreSwap::new();
    let mut failures: Vec<String> = Vec::new();
    let mgr = build_vanilla_show_mgr();

    let mut goal = FakeObject::<class::ZtScenarioSimpleGoal>::new();
    let goal_addr = goal.as_mut_ptr() as u32;
    let goal_ptr = goal_addr as *const u32;
    save_to_memory(goal_addr + 0xc, 15i32);

    let mut nonzero = 0;
    let phases = [
        ("two shows", vec![
            build_income_show(0x101, 120, [35.5, 220.25, 400.75, 999.5], (80.5, 130.25, 17)),
            build_income_show(0x102, 45, [12.25, 7.5, 61.5, 33.75], (3.5, 4.25, 6)),
        ]),
        // A show with no scripted unit type at all, whose expenses are still shared over one.
        ("plus a show with no scripted entry", {
            let show = ztshow_live_support::build_standalone_show_info_via_real_ctor();
            save_to_memory(show + 0x70, 0x103u16);
            save_to_memory(show + 0x8c, 10.0f32);
            save_to_memory(show + 0x90, 20.0f32);
            let node = show_map_node(show, PRESENT_UNIT_TYPE, 0);
            save_to_memory(node + 0x2c, 5.0f32);
            vec![show]
        }),
    ];

    for (phase, shows) in phases {
        for show in shows {
            register_on_both_sides(mgr, show, &mut failures);
        }
        for ruleb in 0..=5i32 {
            for arga in [-1, 0, PRESENT_UNIT_TYPE as i32, ABSENT_UNIT_TYPE as i32] {
                save_to_memory(goal_addr + 0x10, ruleb);
                save_to_memory(goal_addr + 0x1c, arga);
                let real = with_show_mgr(mgr, || unsafe { EVAL.vanilla()(goal_ptr) });
                let port = unsafe { EVAL.hooked()(goal_ptr) };
                nonzero += (real != 0) as u32;
                if real != port {
                    failures.push(format!("{phase}, ruleb {ruleb}, arga {arga}: real={real}, port={port}"));
                }
            }
        }
    }
    if nonzero == 0 {
        failures.push("every vanilla result was 0, so nothing was compared".to_string());
    }

    finish_test(test_name, failures, failure_log)
}

/// Registers a script holding `tricks` items for `unit_type`, keyed by the fake script object `ctor_ptr`.
fn register_show_script(ctor_ptr: u32, unit_type: u32, tricks: u16) -> u16 {
    let id = ztshowscriptmgr::register_script(ctor_ptr, unit_type).expect("non-null script pointer");
    for trick in 0..tricks {
        ztshowscriptmgr::add_item(ctor_ptr, &script_live_support::raw_item_matching_type(unit_type, trick + 1));
    }
    id
}

/// Five shows covering `eval14`'s cases: a three-trick script, a one-trick script, an empty map, a map
/// without the unit type, and an entry whose script does not exist.
fn build_trick_shows(first_id: u16, three_tricks: u16, one_trick: u16) -> Vec<u32> {
    (0..5u16)
        .map(|index| {
            let show = ztshow_live_support::build_standalone_show_info_via_real_ctor();
            save_to_memory(show + 0x70, first_id + index);
            match index {
                0 => drop(show_map_node(show, PRESENT_UNIT_TYPE, three_tricks)),
                1 => drop(show_map_node(show, PRESENT_UNIT_TYPE, one_trick)),
                3 => {
                    show_map_node(show, 2, three_tricks);
                    show_map_node(show, 50, three_tricks);
                }
                4 => drop(show_map_node(show, PRESENT_UNIT_TYPE, 0xfffe)),
                _ => {}
            }
            show
        })
        .collect()
}

/// The fields vanilla initialises in a map node it inserts.
fn unit_type_node_fields(show: u32, unit_type: u32) -> Option<(u32, u8, [u32; 7], u32, u32)> {
    let node = find_pending_script_node(get_from_memory::<u32>(show + 0x44), unit_type)?;
    Some((
        get_from_memory(node + 0x1c),
        get_from_memory(node + 0x20),
        std::array::from_fn(|i| get_from_memory(node + 0x24 + i as u32 * 4)),
        get_from_memory(node + 0x40),
        get_from_memory(node + 0x44),
    ))
}

/// ZTSCENARIO_SHOW_TRICKS_REAL_VS_PORT: `eval14` (shows with at least `argb` tricks), with one set of shows
/// in the vanilla tree and an identical set in `SHOW_STORE`. Compares the counts, then the map entry each
/// side inserted into the shows that had none.
pub(crate) fn run_ztscenario_show_tricks_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIO_SHOW_TRICKS_REAL_VS_PORT";
    if globals().ztgamemgr_ptr().is_null() {
        return finish_test(test_name, vec!["GLOBAL_ZTGameMgr is null".to_string()], failure_log);
    }
    let _store = StoreSwap::new();
    let mut failures: Vec<String> = Vec::new();
    let mgr = build_vanilla_show_mgr();

    let saved_counter = ztshowscriptmgr::STATE.lock().unwrap().next_id_counter;
    let mut fake_scripts = [0u32; 2];
    let three_tricks = register_show_script(&raw mut fake_scripts[0] as u32, PRESENT_UNIT_TYPE, 3);
    let one_trick = register_show_script(&raw mut fake_scripts[1] as u32, PRESENT_UNIT_TYPE, 1);

    let real_shows = build_trick_shows(0x201, three_tricks, one_trick);
    let port_shows = build_trick_shows(0x201, three_tricks, one_trick);
    for &show in &real_shows {
        if !unsafe { REGISTER_SHOW.vanilla()(mgr as *const u32, show as *const u32, false) } {
            failures.push(format!("vanilla registerShow failed for show {show:#x}"));
        }
    }
    for &show in &port_shows {
        lock_show_store().registered_shows.insert(get_from_memory::<u16>(show + 0x70), show);
    }

    let mut goal = FakeObject::<class::ZtScenarioSimpleGoal>::new();
    let goal_addr = goal.as_mut_ptr() as u32;
    let goal_ptr = goal_addr as *const u32;
    save_to_memory(goal_addr + 0xc, 14i32);

    let mut nonzero = 0;
    for arga in [PRESENT_UNIT_TYPE, ABSENT_UNIT_TYPE] {
        for argb in [-1i32, 0, 1, 2, 3, 4] {
            save_to_memory(goal_addr + 0x1c, arga);
            save_to_memory(goal_addr + 0x20, argb);
            let real = with_show_mgr(mgr, || unsafe { EVAL14.vanilla()(goal_ptr) });
            let port = unsafe { EVAL14.hooked()(goal_ptr) };
            nonzero += (real != 0) as u32;
            if real != port {
                failures.push(format!("arga {arga}, argb {argb}: real={real}, port={port}"));
            }
        }
        for (index, (&real_show, &port_show)) in real_shows.iter().zip(&port_shows).enumerate() {
            let real = unit_type_node_fields(real_show, arga);
            let port = unit_type_node_fields(port_show, arga);
            if real.is_none() || real != port {
                failures.push(format!("arga {arga}, show {index}: map entry real={real:?}, port={port:?}"));
            }
        }
    }
    if nonzero == 0 {
        failures.push("every vanilla count was 0, so nothing was compared".to_string());
    }

    for id in [three_tricks, one_trick] {
        ztshowscriptmgr::unregister_script_by_id(id);
    }
    ztshowscriptmgr::STATE.lock().unwrap().next_id_counter = saved_counter;

    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIO_DETOURS_ENABLED: `reimplementation_tests::init` installed the scenario goal detours.
pub(crate) fn run_ztscenario_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIO_DETOURS_ENABLED";
    let status = scenario_live_support::detour_status();
    let mut failures: Vec<String> =
        status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 8 {
        failures.push(format!("expected 8 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// Restores both the Rust `ZTAwardMgr` store (catalogue + earned ids) and real vanilla's earned-id
/// vector on drop, using `.vanilla()` so restoration is safe regardless of detour state.
struct AwardStateGuard {
    vanilla_earned: Vec<i32>,
    rust_earned: Vec<i32>,
    rust_had_catalogue: bool,
}

impl AwardStateGuard {
    fn capture() -> Self {
        Self {
            vanilla_earned: award_live_support::read_vanilla_earned_ids(),
            rust_earned: ztawardmgr::earned_ids(),
            rust_had_catalogue: !award_live_support::reimplemented_award_triples().is_empty(),
        }
    }
}

fn clear_vanilla_earned_ids() {
    let real_ptr = award_live_support::real_ptr();
    let file_buffer = [0u32; 4];
    io_redirect::begin_replay(0u32.to_le_bytes().to_vec());
    unsafe { gen_ztawardmgr::LOAD.vanilla()(real_ptr, file_buffer.as_ptr(), 0) };
    io_redirect::end_replay();
}

impl Drop for AwardStateGuard {
    fn drop(&mut self) {
        clear_vanilla_earned_ids();
        let real_ptr = award_live_support::real_ptr();
        for &id in &self.vanilla_earned {
            unsafe { gen_ztawardmgr::ADD_AWARD.vanilla()(real_ptr, id) };
        }
        award_live_support::reset_reimplemented_store();
        if self.rust_had_catalogue {
            ztawardmgr::start();
        }
        for &id in &self.rust_earned {
            ztawardmgr::add_award(id);
        }
    }
}

/// ZTSCENARIO_AWARD_TRIGGER_TO_EVAL: enables `ztawardmgr`'s own-method detours for this test only,
/// fires `trigger06` (`ZTAwardMgr::addAward`), and asserts `ZTScenarioSimpleGoal::eval` (`rulea=1,
/// ruleb=11`) sees the updated Rust award count while vanilla's earned list stays untouched. Then
/// disables those detours again and verifies `.original()` still reaches real vanilla for the
/// existing `ZTAWARDMGR_*` tests.
pub(crate) fn run_ztscenario_award_trigger_eval_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIO_AWARD_TRIGGER_TO_EVAL";
    let game_mgr_ptr = globals().ztgamemgr_ptr();
    if game_mgr_ptr.is_null() {
        return finish_test(test_name, vec!["GLOBAL_ZTGameMgr is null".to_string()], failure_log);
    }

    let _restore_guard = AwardStateGuard::capture();
    let mut failures = Vec::new();

    // Start from empty earned sets on both sides, with the Rust catalogue populated from award*.cfg.
    clear_vanilla_earned_ids();
    award_live_support::reset_reimplemented_store();
    ztawardmgr::start();
    let catalogue = award_live_support::reimplemented_award_triples();
    if catalogue.len() < 2 {
        return finish_test(test_name, vec![format!("expected at least 2 awards in catalogue, found {}", catalogue.len())], failure_log);
    }
    let award_a = catalogue[0].0;
    let award_b = catalogue[1].0;

    let elapsed_months = get_from_memory::<i32>(game_mgr_ptr as u32 + 0x15c) + get_from_memory::<i32>(game_mgr_ptr as u32 + 0x160) * 12;

    let mut trigger_goal = FakeObject::<class::ZtScenarioSimpleGoal>::new();
    let trigger_addr = trigger_goal.as_mut_ptr() as u32;
    let trigger_ptr = trigger_addr as *const u32;

    let mut eval_goal = FakeObject::<class::ZtScenarioSimpleGoal>::new();
    let eval_addr = eval_goal.as_mut_ptr() as u32;
    let eval_ptr = eval_addr as *const u32;
    save_to_memory(eval_addr + simple_offsets::RULEA, 1i32);
    save_to_memory(eval_addr + simple_offsets::RULEB, 0xbi32);
    save_to_memory(eval_addr + simple_offsets::ARGA, 0i32);

    {
        let _detours_guard = match award_live_support::AwardMgrDetoursGuard::new() {
            Ok(guard) => guard,
            Err(e) => return finish_test(test_name, vec![format!("failed to enable ztawardmgr detours: {e:?}")], failure_log),
        };

        let enabled_status = award_live_support::award_mgr_detour_status();
        if enabled_status.len() != 5 || enabled_status.iter().any(|(_, on)| !on) {
            failures.push(format!("expected all 5 ztawardmgr detours enabled, got {enabled_status:?}"));
        }

        let initial_eval = unsafe { EVAL.hooked()(eval_ptr) };
        if initial_eval != 0 {
            failures.push(format!("expected initial eval award count 0, got {initial_eval}"));
        }

        let fire_trigger6 = |truleb: i32, targa: i32, targb: i32| {
            save_to_memory(trigger_addr + simple_offsets::TRULEA, 6i32);
            save_to_memory(trigger_addr + simple_offsets::TRULEB, truleb);
            save_to_memory(trigger_addr + simple_offsets::TARGA, targa);
            save_to_memory(trigger_addr + simple_offsets::TARGB, targb);
            scenario_dialog_recorder::begin_capture();
            display_message_recorder::begin_capture();
            unsafe { TRIGGER.hooked()(trigger_ptr, false) };
            let messages = display_message_recorder::end_capture();
            let dialogs = scenario_dialog_recorder::end_capture();
            (messages, dialogs)
        };

        // 1. Add award_a via trigger06 -> eval must see 1, Rust store has [award_a], vanilla stays empty.
        let (_, dialogs1) = fire_trigger6(0, award_a, 0);
        let count1 = unsafe { EVAL.hooked()(eval_ptr) };
        let vanilla1 = award_live_support::read_vanilla_earned_ids();
        if count1 != 1 || ztawardmgr::earned_ids() != vec![award_a] || !vanilla1.is_empty() || !dialogs1.is_empty() {
            failures.push(format!(
                "after first trigger06({award_a}): eval={count1}, rust={:?}, vanilla={vanilla1:?}, dialogs={dialogs1:?}",
                ztawardmgr::earned_ids()
            ));
        }

        // 2. Duplicate award_a -> eval must stay 1.
        let _ = fire_trigger6(0, award_a, 0);
        let count_dup = unsafe { EVAL.hooked()(eval_ptr) };
        if count_dup != 1 {
            failures.push(format!("after duplicate trigger06({award_a}): expected eval 1, got {count_dup}"));
        }

        // 3. Add award_b with a positive message id (exercises detoured GET_AWARD as well) -> eval must see 2.
        let _ = fire_trigger6(0, award_b, 9211);
        let count2 = unsafe { EVAL.hooked()(eval_ptr) };
        let vanilla2 = award_live_support::read_vanilla_earned_ids();
        if count2 != 2 || ztawardmgr::earned_count() != 2 || !vanilla2.is_empty() {
            failures.push(format!(
                "after second trigger06({award_b}): eval={count2}, rust_count={}, vanilla={vanilla2:?}",
                ztawardmgr::earned_count()
            ));
        }

        // 4. truleb != 0 does not add an award -> eval must stay 2.
        let _ = fire_trigger6(1, 9_100_077, 0);
        let count_noop = unsafe { EVAL.hooked()(eval_ptr) };
        if count_noop != 2 {
            failures.push(format!("after trigger06(truleb=1): expected eval 2, got {count_noop}"));
        }

        // 5. Month threshold gate on eval01 still applies.
        save_to_memory(eval_addr + simple_offsets::ARGA, elapsed_months + 1);
        let gated_out = unsafe { EVAL.hooked()(eval_ptr) };
        save_to_memory(eval_addr + simple_offsets::ARGA, elapsed_months);
        let gated_in = unsafe { EVAL.hooked()(eval_ptr) };
        if gated_out != 0 || gated_in != 2 {
            failures.push(format!("month gate mismatch: gated_out={gated_out} (expected 0), gated_in={gated_in} (expected 2)"));
        }
    }

    // After guard drop: all 5 detours must be disabled and `.original()` must reach real vanilla again.
    let disabled_status = award_live_support::award_mgr_detour_status();
    if disabled_status.len() != 5 || disabled_status.iter().any(|(_, on)| *on) {
        failures.push(format!("expected all 5 ztawardmgr detours disabled after guard drop, got {disabled_status:?}"));
    }

    clear_vanilla_earned_ids();
    award_live_support::reset_reimplemented_store();
    let probe_id = 9_100_099i32;
    unsafe { gen_ztawardmgr::ADD_AWARD.original()(award_live_support::real_ptr(), probe_id) };
    let vanilla_after = award_live_support::read_vanilla_earned_ids();
    let rust_after = ztawardmgr::earned_ids();
    if vanilla_after != vec![probe_id] || !rust_after.is_empty() {
        failures.push(format!(
            "after guard drop, ADD_AWARD.original() did not reach real vanilla: vanilla={vanilla_after:?}, rust={rust_after:?}"
        ));
    }

    finish_test(test_name, failures, failure_log)
}
