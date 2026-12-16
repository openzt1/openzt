//! Live comparison tests for `ztscenario::eval`: `ZTScenarioSimpleGoal::eval` and its arm helpers against real
//! vanilla, over the loaded test zoo.
//!
//! A synthetic goal (a zeroed `0x50`-byte block, leaked) is given every `(rulea, ruleb)` pair, with `arga`/`argb`/
//! `value` drawn from what the live zoo holds (its animals' type fields, its entity type ids, its research ids) plus
//! values that match nothing. The vanilla pole runs with the eval detours switched off, so the real `eval` and the
//! helpers it tail-calls all execute; the port pole runs through the hooked addresses. The pairs no shipped scenario
//! uses (`rulea` 8, 12, most `ruleb` of 0, 4, 13, 15) are covered the same way.
//!
//! Not covered: `rulea` 14 and 15 (the show arms, see `ztscenariosimplegoal.rs`), and the part of `rulea` 11 behind a
//! triggered list box (no element is registered as triggered, so both poles answer `-2`).

use std::{collections::BTreeSet, ffi::CString, io::Write, mem::ManuallyDrop};

use openzt_detour::generated::ztawardmgr as gen_ztawardmgr;
use openzt_detour::generated::ztscenariosimplegoal::{EVAL, EVAL03, EVAL04, EVAL08, EVAL11, EVAL12, EVAL13};
use tracing::info;

use super::ztawardmgr::reset_awardmgr_both_sides;

use crate::{
    bfunittype::ScratchConfig,
    detour_toggles,
    globals::{get_module_base, globals},
    reimplementation_tests::{harness::finish_test, synthetic_config::SyntheticConfig},
    util::{get_from_memory, save_to_memory, virtual_method},
    ztanimal::ZTAnimal,
    ztawardmgr::{self, live_support as award_live_support},
    ztscenario::{eval::*, goals::simple_offsets, live_support as scenario_live_support},
};

const GOAL_SIZE: usize = 0x50;
const NO_MATCH: i32 = 987_654;

fn is_eval_detour(module_path: &str, name: &str) -> bool {
    module_path.contains("::ztscenario::scenario_goal_detours") || name == "EVAL06"
}

/// Switches the eval detours off until dropped, so the real `eval` and every helper it calls run vanilla code.
struct VanillaEval;

impl VanillaEval {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_eval_detour);
        VanillaEval
    }
}

impl Drop for VanillaEval {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_eval_detour);
    }
}

#[derive(Clone, Copy, Debug)]
struct Case {
    rulea: i32,
    ruleb: i32,
    arga: i32,
    argb: i32,
    value: i32,
}

struct GoalFixture {
    goal: u32,
}

impl GoalFixture {
    fn new() -> Self {
        let block = Box::leak(Box::new([0u8; GOAL_SIZE]));
        Self { goal: block.as_mut_ptr() as u32 }
    }

    fn set(&self, case: Case, config: u32, section: u32) {
        use simple_offsets::*;
        save_to_memory(self.goal + CONFIG, config);
        save_to_memory(self.goal + SECTION, section);
        save_to_memory(self.goal + RULEA, case.rulea);
        save_to_memory(self.goal + RULEB, case.ruleb);
        save_to_memory(self.goal + VALUE, case.value);
        save_to_memory(self.goal + ARGA, case.arga);
        save_to_memory(self.goal + ARGB, case.argb);
    }
}

/// What the live zoo offers the sweep as `arga`/`argb` values.
#[derive(Default)]
struct WorldValues {
    entity_type_ids: BTreeSet<i32>,
    animal_fields: BTreeSet<i32>,
    animal_bytes: BTreeSet<i32>,
}

fn collect_world_values() -> WorldValues {
    let mut values = WorldValues::default();
    for entity in globals().ztworldmgr().entity_array().take(4000) {
        if entity == 0 {
            continue;
        }
        let entity_type = get_from_memory::<u32>(entity + 0x128);
        if entity_type == 0 {
            continue;
        }
        if values.entity_type_ids.len() < 24 {
            let id = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, 0x20)(entity_type) };
            values.entity_type_ids.insert(id as i32);
        }
        if let Some(animal_type) = ZTAnimal(entity).animal_type() {
            for offset in [0x1e4u32, 0x1e8, 0x1ec, 0x1f0, 0x1f4] {
                values.animal_fields.insert(get_from_memory::<i32>(animal_type + offset));
            }
            values.animal_bytes.insert(get_from_memory::<u8>(animal_type + 0x54) as i32);
        }
    }
    values
}

fn run_real(goal: u32) -> i32 {
    let _vanilla = VanillaEval::new();
    unsafe { EVAL.hooked()(goal as *const u32) }
}

fn run_port(goal: u32) -> i32 {
    unsafe { EVAL.hooked()(goal as *const u32) }
}

/// The helper for `rulea`, called through its own hooked address (its own ABI), or `None` when `eval` runs the arm inline.
fn run_arm(rulea: i32, goal: u32) -> Option<i64> {
    unsafe {
        Some(match rulea {
            RULEA_HABITATS => EVAL03.hooked()(goal as *const u32) as i64,
            RULEA_ANIMALS => EVAL04.hooked()(goal as i32) as i64,
            RULEA_AVAILABLE => EVAL08.hooked()(goal as *const u32) as i64,
            RULEA_LIST_BOX => EVAL11.hooked()(goal as i32) as i64,
            RULEA_BUILDINGS => EVAL12.hooked()(goal as i32) as u32 as i64,
            RULEA_RESEARCH => EVAL13.hooked()(goal as i32) as i64,
            _ => return None,
        })
    }
}

fn run_arm_real(rulea: i32, goal: u32) -> Option<i64> {
    let _vanilla = VanillaEval::new();
    run_arm(rulea, goal)
}

/// A `Test Note` line in the battery log, which nothing parses; it records how much of the live zoo a sweep reached.
fn write_note(failure_log: &mut Option<std::fs::File>, test_name: &str, note: &str) {
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("Test Note {test_name}: {note}
").as_bytes());
    }
}

/// With `OPENZT_TEST_EVAL_TRACE` set to a path, writes each case there before it runs, so a crash names the case.
fn trace_case(case: &Case, stage: &str) {
    if let Some(path) = std::env::var_os("OPENZT_TEST_EVAL_TRACE") {
        let _ = std::fs::write(path, format!("{case:?} {stage}
"));
    }
}

/// Compares one case, `eval` and (where the rule has its own helper) the helper too. Returns the vanilla value.
fn compare_case(fixture: &GoalFixture, case: Case, config: u32, section: u32, failures: &mut Vec<String>, nonzero: &mut usize) -> i32 {
    fixture.set(case, config, section);
    trace_case(&case, "real");
    let real = run_real(fixture.goal);
    trace_case(&case, "port");
    let port = run_port(fixture.goal);
    trace_case(&case, "arms");
    if real != port {
        failures.push(format!("{case:?}: eval real {real}, port {port}"));
    }
    if real != 0 {
        *nonzero += 1;
    }
    let real_arm = run_arm_real(case.rulea, fixture.goal);
    let port_arm = run_arm(case.rulea, fixture.goal);
    if real_arm != port_arm {
        failures.push(format!("{case:?}: arm helper real {real_arm:?}, port {port_arm:?}"));
    }
    real
}

fn pairs(rulea: i32, rulebs: std::ops::RangeInclusive<i32>, args: &[(i32, i32)], values: &[i32]) -> Vec<Case> {
    let mut cases = Vec::new();
    for ruleb in rulebs {
        for &(arga, argb) in args {
            for &value in values {
                cases.push(Case { rulea, ruleb, arga, argb, value });
            }
        }
    }
    cases
}

/// A NUL-terminated name that lives for the rest of the process, as vanilla's goals keep the pointer.
fn leak_name(name: &str) -> u32 {
    Box::leak(CString::new(name).expect("name").into_boxed_c_str()).as_ptr() as u32
}

struct LoadedConfig {
    _file: SyntheticConfig,
    config: ManuallyDrop<ScratchConfig>,
}

impl LoadedConfig {
    fn new(text: &str) -> Result<Self, String> {
        let file = SyntheticConfig::new(text);
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        if !unsafe { config.attempt(file.path_cstr().to_bytes_with_nul()) } {
            return Err(format!("vanilla could not parse the test config at {}", file.path()));
        }
        Ok(Self { _file: file, config: ManuallyDrop::new(config) })
    }

    fn address(&self) -> u32 {
        self.config.address()
    }
}

/// Research ids of the live tree: two branches, three categories and several programs.
fn research_ids() -> Vec<i32> {
    let research = globals().ztresearchmgr();
    let mut ids = Vec::new();
    for branch in research.branches().take(2) {
        ids.push(branch.id);
        for category in branch.categories().take(2) {
            ids.push(category.id);
            ids.extend(category.programs().take(3).map(|program| program.id));
        }
    }
    ids
}

/// Marks the first program complete and the second incomplete for the closure's duration, so both outcomes (and a category
/// holding each) exist whatever the loaded zoo had researched.
fn with_research_fixture<R>(body: impl FnOnce() -> R) -> R {
    const PROGRESS: u32 = 0x38;
    const COST: u32 = 0x34;
    let research = globals().ztresearchmgr();
    let programs: Vec<u32> =
        research.branches().flat_map(|branch| branch.categories()).flat_map(|category| category.programs()).take(2).map(|program| program as *const _ as u32).collect();
    let saved: Vec<(u32, f32)> = programs.iter().map(|&program| (program, get_from_memory::<f32>(program + PROGRESS))).collect();
    if let Some(&first) = programs.first() {
        save_to_memory(first + PROGRESS, get_from_memory::<f32>(first + COST));
    }
    if let Some(&second) = programs.get(1) {
        save_to_memory(second + PROGRESS, -1.0f32);
    }
    let result = body();
    for (program, progress) in saved {
        save_to_memory(program + PROGRESS, progress);
    }
    result
}

pub(crate) fn run_ztscenarioeval_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOEVAL_DETOURS_ENABLED";
    let status = scenario_live_support::detour_status();
    let mut failures: Vec<String> = status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 8 {
        failures.push(format!("expected 8 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENARIOEVAL_REAL_VS_PORT`: every `(rulea, ruleb)` pair, with arguments from the live zoo and ones that match nothing.
pub(crate) fn run_ztscenarioeval_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOEVAL_REAL_VS_PORT";
    let world = collect_world_values();
    let fields: Vec<i32> = world.animal_fields.iter().copied().take(6).chain([NO_MATCH]).collect();
    let type_ids: Vec<i32> = world.entity_type_ids.iter().copied().take(8).chain([0, NO_MATCH]).collect();
    let field_pairs: Vec<(i32, i32)> = fields.iter().flat_map(|&a| fields.iter().take(4).map(move |&b| (a, b))).collect();
    let scenario_manager = get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + 0x0023_8ff8);
    let world_note = format!(
        "{} entity type ids, {} animal field values, {} animal bytes, scenario manager {}",
        world.entity_type_ids.len(),
        world.animal_fields.len(),
        world.animal_bytes.len(),
        if scenario_manager != 0 { "present" } else { "missing" }
    );
    write_note(failure_log, test_name, &world_note);

    let ratings = [i32::MIN, -1000, 0, 1, 40, 100, 100_000];
    let mut cases: Vec<Case> = Vec::new();
    cases.extend(pairs(RULEA_STATUS, 0..=20, &[(0, 0), (1, 0), (2, 0), (3, 0), (9, 0)], &[0]));
    cases.extend(pairs(RULEA_GAME_STATS, 0..=13, &[(0, 0), (1, 0), (i32::MAX, 0)], &[0]));
    cases.extend(pairs(RULEA_ENTITY_COUNT, 0..=4, &type_ids.iter().flat_map(|&id| (0..=3).map(move |name| (id, name))).collect::<Vec<_>>(), &[0]));
    cases.extend(pairs(RULEA_HABITATS, 0..=6, &[(0, 0)], &[0]));
    cases.extend(pairs(RULEA_ANIMALS, 0..=21, &field_pairs, &[0]));
    cases.extend(pairs(RULEA_HABITAT_RATING, 0..=7, &fields.iter().map(|&a| (a, 0)).collect::<Vec<_>>(), &ratings));
    cases.extend(pairs(RULEA_NEIGHBOUR_RATING, 0..=7, &fields.iter().map(|&a| (a, a)).take(3).collect::<Vec<_>>(), &[0, 50]));
    cases.extend(pairs(RULEA_TIME, 0..=3, &[(0, 0)], &[0]));
    cases.extend(pairs(RULEA_AVAILABLE, 0..=0, &type_ids.iter().map(|&id| (id, 0)).collect::<Vec<_>>(), &[0, 7]));
    if scenario_manager != 0 {
        cases.extend(pairs(RULEA_GOAL_CLASS, 0..=6, &[(0, 0)], &[0]));
    }
    cases.extend(pairs(RULEA_UI_ELEMENT, 0..=1, &[(0, 0), (0x1015, 0), (0x101c, 0), (NO_MATCH, 0)], &[0, 5]));
    cases.extend(pairs(RULEA_LIST_BOX, 0..=1, &[(0, 0), (0x101c, 3), (NO_MATCH, 0)], &[0]));
    cases.extend(pairs(RULEA_BUILDINGS, 0..=12, &(0..=9).flat_map(|name| type_ids.iter().map(move |&id| (name, id))).collect::<Vec<_>>(), &[0]));
    cases.extend(pairs(RULEA_TANK_HEIGHT, 0..=3, &(0..=12).map(|height| (height, 0)).collect::<Vec<_>>(), &[0]));
    cases.extend(pairs(RULEA_CONSTANT, 0..=0, &[(-5, 0), (0, 0), (NO_MATCH, 0)], &[0]));
    cases.extend(pairs(-1, 0..=1, &[(1, 1)], &[0]));
    cases.extend(pairs(17, 0..=1, &[(1, 1)], &[0]));

    // `eval01`'s award count reads vanilla's raw vector on one side and the Rust store on the other.
    let award_ptr = award_live_support::real_ptr();
    reset_awardmgr_both_sides();
    for id in [9_100_001i32, 9_100_002, 9_100_003] {
        unsafe { gen_ztawardmgr::ADD_AWARD.original()(award_ptr, id) };
        ztawardmgr::add_award(id);
    }

    let fixture = GoalFixture::new();
    let mut failures: Vec<String> = Vec::new();
    let mut nonzero_by_rule = [0usize; 20];
    for case in &cases {
        let mut nonzero = 0usize;
        compare_case(&fixture, *case, 0, 0, &mut failures, &mut nonzero);
        if let Some(slot) = usize::try_from(case.rulea).ok().filter(|&rule| rule < 17).or(Some(19)) {
            nonzero_by_rule[slot] += nonzero;
        }
        if failures.len() > 40 {
            failures.push("too many mismatches, stopping".to_string());
            break;
        }
    }
    reset_awardmgr_both_sides();
    let coverage = format!("{} cases, non-zero results per rulea 0..=16: {:?}", cases.len(), &nonzero_by_rule[..17]);
    info!("{test_name}: {coverage}");
    write_note(failure_log, test_name, &coverage);
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENARIOEVAL_RESEARCH_REAL_VS_PORT`: `eval13` over a config's own `arga` list, with one program forced complete.
pub(crate) fn run_ztscenarioeval_research_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOEVAL_RESEARCH_REAL_VS_PORT";
    let ids = research_ids();
    if ids.is_empty() {
        return finish_test(test_name, vec!["the live zoo has no research tree".to_string()], failure_log);
    }
    let comma_list = ids.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    let repeated = ids.iter().map(|id| format!("arga={id}")).collect::<Vec<_>>().join("\n");
    let text = format!("[comma]\narga={comma_list}\n\n[repeated]\n{repeated}\n\n[single]\narga={}\n\n[none]\nname=1\n", ids[0]);
    let loaded = match LoadedConfig::new(&text) {
        Ok(loaded) => loaded,
        Err(message) => return finish_test(test_name, vec![message], failure_log),
    };

    let fixture = GoalFixture::new();
    let mut failures: Vec<String> = Vec::new();
    let mut nonzero = 0usize;
    with_research_fixture(|| {
        for section in ["comma", "repeated", "single", "none"] {
            let case = Case { rulea: RULEA_RESEARCH, ruleb: 0, arga: 0, argb: 0, value: 0 };
            let value = compare_case(&fixture, case, loaded.address(), leak_name(section), &mut failures, &mut nonzero);
            write_note(failure_log, test_name, &format!("section {section} completed {value} of {}", ids.len()));
        }
    });
    finish_test(test_name, failures, failure_log)
}

/// `ZTRESEARCHMGR_IS_COMPLETED_REAL_VS_PORT`: the port of `0x0060ab1c` against the real function over every research id,
/// with one program forced complete and one category fully complete.
pub(crate) fn run_ztresearchmgr_is_completed_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTRESEARCHMGR_IS_COMPLETED_REAL_VS_PORT";
    let research = globals().ztresearchmgr();
    let real_function = unsafe { openzt_detour::generated::ztresearchmgr::IS_COMPLETED.vanilla() };
    let mut ids: Vec<i32> = vec![0, -1, NO_MATCH];
    for branch in research.branches() {
        ids.push(branch.id);
        for category in branch.categories() {
            ids.push(category.id);
            ids.extend(category.programs().map(|program| program.id));
        }
    }
    let mut failures: Vec<String> = Vec::new();
    let mut completed = 0usize;
    with_research_fixture(|| {
        for &id in &ids {
            let real = unsafe { real_function(research as *const _ as *const u32, id as u32) };
            let port = research.is_completed(id);
            completed += real as usize;
            if real != port {
                failures.push(format!("id {id}: real {real}, port {port}"));
            }
        }
    });
    write_note(failure_log, test_name, &format!("{} ids, {completed} completed", ids.len()));
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENARIOEVAL_EVAL02_OOB_ARGB`: port-only test of `eval02` when `argb` is outside `0..=3` (`-1`, `4`, `i32::MAX`).
/// Vanilla indexes past the four-entry table at `0x639280` and may crash, so it is not called here. The port treats an
/// out-of-range `argb` as a name that matches nothing (`ruleb` 0 and 3 still count by id; 1 and 2 count nothing).
pub(crate) fn run_ztscenarioeval_eval02_oob_argb_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOEVAL_EVAL02_OOB_ARGB";
    let world = collect_world_values();
    let Some(&live_type_id) = world.entity_type_ids.iter().next() else {
        return finish_test(test_name, vec!["the live zoo has no entity types".to_string()], failure_log);
    };

    let fixture = GoalFixture::new();
    let mut failures: Vec<String> = Vec::new();
    let mut nonzero = 0usize;

    for arga in [live_type_id, NO_MATCH] {
        // Baseline id-only count using an in-range argb.
        fixture.set(Case { rulea: RULEA_ENTITY_COUNT, ruleb: 0, arga, argb: 0, value: 0 }, 0, 0);
        let expected_id_count = run_port(fixture.goal);
        if arga == live_type_id && expected_id_count <= 0 {
            failures.push(format!("expected positive id count for live entity type {live_type_id}, got {expected_id_count}"));
        }

        for argb in [-1, 4, i32::MAX] {
            let expected_by_ruleb = [
                (0, expected_id_count),
                (1, 0),
                (2, 0),
                (3, expected_id_count),
                (4, 0),
            ];
            for (ruleb, expected) in expected_by_ruleb {
                let case = Case { rulea: RULEA_ENTITY_COUNT, ruleb, arga, argb, value: 0 };
                fixture.set(case, 0, 0);
                let actual = run_port(fixture.goal);
                if actual != 0 {
                    nonzero += 1;
                }
                if actual != expected {
                    failures.push(format!("{case:?}: expected {expected}, got {actual}"));
                }
            }
        }
    }

    if nonzero == 0 {
        failures.push("every out-of-range argb case returned 0; id-matching branches were not exercised".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
