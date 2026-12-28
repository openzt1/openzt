//! Live comparison tests for `ztscenario::eval`: `ZTScenarioSimpleGoal::eval` and its arm helpers against real
//! vanilla, over the loaded test zoo.
//!
//! A synthetic goal (a zeroed `0x50`-byte block, leaked) is given every `(rulea, ruleb)` pair, with `arga`/`argb`/
//! `value` drawn from what the live zoo holds (its animals' type fields, its entity type ids, its research ids) plus
//! values that match nothing. The vanilla pole runs with the eval detours switched off, so the real `eval` and the
//! helpers it tail-calls all execute; the port pole runs through the hooked addresses. The pairs no shipped scenario
//! uses (`rulea` 8, 12, most `ruleb` of 0, 4, 13, 15) are covered the same way.
//!
//! Not covered by `ZTSCENARIOEVAL_REAL_VS_PORT`: `rulea` 14 and 15 (the show arms, see `ztscenariosimplegoal.rs`), and the
//! triggered UI paths of `rulea` 10 and 11 (covered by `ZTSCENARIOEVAL_EVAL10_UI_REAL_VS_PORT` and
//! `ZTSCENARIOEVAL_EVAL11_LISTBOX_REAL_VS_PORT`).

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::{
    collections::BTreeSet,
    ffi::{c_void, CString},
    io::Write,
    mem::ManuallyDrop,
};

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfuimgr::GET_ELEMENT_0,
    standalone::CHECK_TRIGGER_ELE,
    uicallbackmgr::REMOVE_GLOBAL_TRIGGER,
    uilistbox::{ADD_STRING_2, CLEAR},
    ztawardmgr as gen_ztawardmgr,
    ztapp::GET_APP,
    ztscenariosimplegoal::{EVAL, EVAL03, EVAL04, EVAL08, EVAL11, EVAL12, EVAL13},
};
use tracing::info;

use super::ztawardmgr::reset_awardmgr_both_sides;

use crate::{
    bfunittype::ScratchConfig,
    detour_toggles,
    globals::{get_module_base, globals},
    reimplementation_tests::{harness::finish_test, synthetic_config::SyntheticConfig},
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_list,
    vanilla_string::{c_string_bytes, object_bytes},
    ztanimal::ZTAnimal,
    ztawardmgr::{self, live_support as award_live_support},
    ztscenario::{
        eval::*,
        goals::simple_offsets,
        live_support as scenario_live_support,
        manager::{clear_tree, node_offsets, tree_next},
        triggers::ANIMAL_NAMES,
        ztscenariomgr::scenario_paths,
    },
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
        assert!(detour_toggles::has_module("::ztscenario::scenario_goal_detours"), "no detour matched scenario_goal_detours");
        assert!(detour_toggles::has_detour("zthabitat", "EVAL06"), "no detour matched EVAL06");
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
        Self { goal: FakeObject::<class::ZtScenarioSimpleGoal>::new().leak() }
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
    if status.len() != 10 {
        failures.push(format!("expected 10 detours, found {}", status.len()));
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

/// Helper for seeding, reading, snapshotting and restoring both vanilla's scenario UI trigger table (`0x63e360`,
/// `0x63e370`) and Rust's `ztscenario::ui_triggers` table, plus the global click callback (`0x5b0f51` in
/// `UICallbackMgr` at `0x639190`).
mod ui_trigger_table {
    use super::*;
    use crate::ztscenario::ui_triggers::live_support as rust_ui_triggers;

    const CHANGED_ELEMENTS_RVA: u32 = 0x0063_e360 - 0x40_0000;
    const GLOBAL_TRIGGER_INSTALLED_RVA: u32 = 0x0063_e370 - 0x40_0000;
    const CALLBACK_MGR_RVA: u32 = 0x0063_9190 - 0x40_0000;
    const CALLBACK_LIST_OFFSET: u32 = 0x74;
    const GLOBAL_TRIGGER_FUNCTION: u32 = 0x005b_0f51;
    const CHANGED_ELEMENTS_ERASE_SUBTREE: u32 = 0x0040_2561;
    const NODE_ELEMENT_ID: u32 = 0x10;
    const NODE_VALUE: u32 = 0x14;

    fn is_ui_triggers_detour(module_path: &str, _name: &str) -> bool {
        module_path.contains("::ztscenario::ui_triggers")
    }

    /// Runs `body` with `ztscenario::ui_triggers` detours disabled so vanilla `eval10`/`eval11` calls
    /// vanilla `checkTriggerEle` against `0x63e360`.
    pub(super) fn with_ui_triggers_off<T>(body: impl FnOnce() -> T) -> T {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                detour_toggles::set_enabled(true, is_ui_triggers_detour);
            }
        }
        let _restore = Restore;
        detour_toggles::set_enabled(false, is_ui_triggers_detour);
        body()
    }

    fn module_address(rva: u32) -> u32 {
        get_module_base("zoo.exe") as u32 + rva
    }

    fn find_node(id: i32) -> Option<u32> {
        let tree = module_address(CHANGED_ELEMENTS_RVA);
        let head = get_from_memory::<u32>(tree);
        if head == 0 {
            return None;
        }
        let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
        while node != head {
            if get_from_memory::<i32>(node + NODE_ELEMENT_ID) == id {
                return Some(node);
            }
            node = tree_next(node);
        }
        None
    }

    fn read_all_entries() -> Vec<(i32, u32)> {
        let tree = module_address(CHANGED_ELEMENTS_RVA);
        let head = get_from_memory::<u32>(tree);
        if head == 0 {
            return Vec::new();
        }
        let mut entries = Vec::new();
        let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
        while node != head {
            entries.push((get_from_memory::<i32>(node + NODE_ELEMENT_ID), get_from_memory::<u32>(node + NODE_VALUE)));
            node = tree_next(node);
        }
        entries
    }

    fn callback_is_installed() -> bool {
        let sentinel = get_from_memory::<u32>(module_address(CALLBACK_MGR_RVA) + CALLBACK_LIST_OFFSET);
        sentinel != 0 && vanilla_list::nodes(sentinel).any(|node| vanilla_list::value(node) == GLOBAL_TRIGGER_FUNCTION)
    }

    /// Snapshots both vanilla's and Rust's UI trigger tables, installed flags and the click callback, restoring all on drop.
    pub(super) struct UiTriggerTableGuard {
        saved_vanilla_entries: Vec<(i32, u32)>,
        saved_vanilla_installed: u8,
        saved_rust_entries: Vec<(i32, u32)>,
        saved_rust_installed: bool,
        saved_callback_installed: bool,
    }

    impl UiTriggerTableGuard {
        pub(super) fn snapshot() -> Self {
            let (saved_rust_entries, saved_rust_installed) = rust_ui_triggers::snapshot();
            Self {
                saved_vanilla_entries: read_all_entries(),
                saved_vanilla_installed: get_from_memory::<u8>(module_address(GLOBAL_TRIGGER_INSTALLED_RVA)),
                saved_rust_entries,
                saved_rust_installed,
                saved_callback_installed: callback_is_installed(),
            }
        }

        /// Seeds `id` in vanilla's table (`0x63e360`) with `0x63e370 = 1`.
        pub(super) fn seed_vanilla(&self, id: i32, value: u32) {
            save_to_memory(module_address(GLOBAL_TRIGGER_INSTALLED_RVA), 1u8);
            if find_node(id).is_none() {
                unsafe { CHECK_TRIGGER_ELE.vanilla()(id) };
            }
            if let Some(node) = find_node(id) {
                save_to_memory(node + NODE_VALUE, value);
            }
        }

        /// Reads the current value for `id` in vanilla's table (`0x63e360`), or `None` if absent.
        pub(super) fn read_vanilla(&self, id: i32) -> Option<u32> {
            find_node(id).map(|node| get_from_memory::<u32>(node + NODE_VALUE))
        }

        /// Seeds `id` in Rust's UI trigger table with `callback_installed = true`.
        pub(super) fn seed_port(&self, id: i32, value: u32) {
            rust_ui_triggers::seed_entry(id, value);
        }

        /// Reads the current value for `id` in Rust's UI trigger table, or `None` if absent.
        pub(super) fn read_port(&self, id: i32) -> Option<u32> {
            rust_ui_triggers::read_entry(id)
        }
    }

    impl Drop for UiTriggerTableGuard {
        fn drop(&mut self) {
            let tree = module_address(CHANGED_ELEMENTS_RVA);
            unsafe { clear_tree(tree, 4, CHANGED_ELEMENTS_ERASE_SUBTREE) };
            for &(id, value) in &self.saved_vanilla_entries {
                self.seed_vanilla(id, value);
            }
            save_to_memory(module_address(GLOBAL_TRIGGER_INSTALLED_RVA), self.saved_vanilla_installed);
            rust_ui_triggers::restore(&self.saved_rust_entries, self.saved_rust_installed);
            if !self.saved_callback_installed && callback_is_installed() {
                unsafe {
                    REMOVE_GLOBAL_TRIGGER.hooked()(
                        module_address(CALLBACK_MGR_RVA) as *const u32,
                        GLOBAL_TRIGGER_FUNCTION as *const c_void,
                    );
                }
            }
        }
    }
}

const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
const UILISTBOX_VTABLE_RVA: u32 = 0x0063_0ea4 - 0x40_0000;
const ELEMENT_FLAGS_OFFSET: u32 = 0x7c;
const LIST_BOX_SCROLLBAR_OFFSET: u32 = 0x368;
const LIST_BOX_SELECTION_OFFSET: u32 = 0x37c;
const LIST_BOX_ITEMS_SENTINEL_OFFSET: u32 = 0x3c0;

fn lookup_ui_element(id: i32) -> u32 {
    let ui_mgr = get_module_base("zoo.exe") as u32 + GLOBAL_BFUIMGR_RVA;
    unsafe { GET_ELEMENT_0.hooked()(ui_mgr as *const u32, id) as u32 }
}

/// Saves and restores a `UIElement`'s flags word (`+0x7c`).
struct ElementFlagsGuard {
    element: u32,
    saved_flags: u32,
}

impl ElementFlagsGuard {
    fn new(element: u32) -> Self {
        Self { element, saved_flags: get_from_memory::<u32>(element + ELEMENT_FLAGS_OFFSET) }
    }

    fn set_hidden(&self, hidden: bool) {
        let flags = if hidden { self.saved_flags | 1 } else { self.saved_flags & !1 };
        save_to_memory(self.element + ELEMENT_FLAGS_OFFSET, flags);
    }
}

impl Drop for ElementFlagsGuard {
    fn drop(&mut self) {
        save_to_memory(self.element + ELEMENT_FLAGS_OFFSET, self.saved_flags);
    }
}

/// Finds an empty real `UIListBox` (`id >= 1000`), populates it with test items, and restores it cleanly on drop.
struct ListBoxFixture {
    id: i32,
    element: u32,
    saved_flags: u32,
    saved_selection: i32,
    saved_scrollbar: Option<(u32, u32, u32, u32)>,
}

impl ListBoxFixture {
    fn acquire_empty(items: &[&str]) -> Result<Self, String> {
        let listbox_vtable = get_module_base("zoo.exe") as u32 + UILISTBOX_VTABLE_RVA;
        let found = (1000..0x10000).find_map(|id| {
            let element = lookup_ui_element(id);
            if element == 0 || get_from_memory::<u32>(element) != listbox_vtable {
                return None;
            }
            let sentinel = get_from_memory::<u32>(element + LIST_BOX_ITEMS_SENTINEL_OFFSET);
            if sentinel == 0 || get_from_memory::<u32>(sentinel) != sentinel {
                return None;
            }
            Some((id, element))
        });
        let Some((id, element)) = found else {
            return Err("no empty UIListBox found in live UI (ids 1000..0x10000)".to_string());
        };
        let scrollbar = get_from_memory::<u32>(element + LIST_BOX_SCROLLBAR_OFFSET);
        let saved_scrollbar = (scrollbar != 0).then(|| {
            (
                scrollbar,
                get_from_memory::<u32>(scrollbar + ELEMENT_FLAGS_OFFSET),
                get_from_memory::<u32>(scrollbar + 0x35c),
                get_from_memory::<u32>(scrollbar + 0x360),
            )
        });
        let fixture = Self {
            id,
            element,
            saved_flags: get_from_memory::<u32>(element + ELEMENT_FLAGS_OFFSET),
            saved_selection: get_from_memory::<i32>(element + LIST_BOX_SELECTION_OFFSET),
            saved_scrollbar,
        };
        for &text in items {
            let cstr = CString::new(text).expect("listbox item text");
            unsafe {
                ADD_STRING_2.vanilla()(
                    element as *const u32,
                    cstr.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    -1,
                    0,
                    1,
                    0x00ff_00ff,
                    0,
                );
            }
        }
        Ok(fixture)
    }

    fn set_selection(&self, index: i32) {
        save_to_memory(self.element + LIST_BOX_SELECTION_OFFSET, index);
    }
}

impl Drop for ListBoxFixture {
    fn drop(&mut self) {
        unsafe { CLEAR.vanilla()(self.element as *const u32) };
        save_to_memory(self.element + ELEMENT_FLAGS_OFFSET, self.saved_flags);
        save_to_memory(self.element + LIST_BOX_SELECTION_OFFSET, self.saved_selection);
        if let Some((scrollbar, flags, pos, max)) = self.saved_scrollbar {
            save_to_memory(scrollbar + ELEMENT_FLAGS_OFFSET, flags);
            save_to_memory(scrollbar + 0x35c, pos);
            save_to_memory(scrollbar + 0x360, max);
        }
    }
}

fn load_game_string(id: i32) -> Option<String> {
    let mut buffer = [0u8; 512];
    let app = unsafe { GET_APP.vanilla()() };
    let len = unsafe { LOAD_STRING.vanilla()(app, id as u32 as *const u32, buffer.as_mut_ptr()) } as i32;
    if len <= 0 {
        return None;
    }
    let nul = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    Some(String::from_utf8_lossy(&buffer[..nul]).into_owned())
}

/// `ZTSCENARIOEVAL_EVAL10_UI_REAL_VS_PORT`: `eval10` (`rulea` 10) on a real leaf UI element (`id >= 1000`),
/// exercising `ruleb` 0 with the hidden flag (bit 0) clear and set, and `ruleb` != 0 with the element triggered
/// (values 2 and 3, checking consume-on-read table state after each pole) and not triggered (values 0 and 1).
pub(crate) fn run_ztscenarioeval_eval10_ui_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOEVAL_EVAL10_UI_REAL_VS_PORT";
    let Some((element_id, element_addr)) = (1000..0x10000).find_map(|id| {
        let addr = lookup_ui_element(id);
        (addr != 0).then_some((id, addr))
    }) else {
        return finish_test(test_name, vec!["no UI element found in ids 1000..0x10000".to_string()], failure_log);
    };
    write_note(failure_log, test_name, &format!("leaf UI element id {element_id:#x} ({element_addr:#x})"));

    let flags_guard = ElementFlagsGuard::new(element_addr);
    let table_guard = ui_trigger_table::UiTriggerTableGuard::snapshot();
    let fixture = GoalFixture::new();
    let mut failures = Vec::new();
    let mut active_hits = 0usize;

    // ruleb == 0: visibility (bit 0 clear = visible -> returns value; bit 0 set = hidden -> returns 0).
    for (hidden, value, expected) in [(false, 7, 7), (true, 7, 0), (false, 0, 0), (true, 0, 0)] {
        flags_guard.set_hidden(hidden);
        let case = Case { rulea: RULEA_UI_ELEMENT, ruleb: 0, arga: element_id, argb: 0, value };
        fixture.set(case, 0, 0);
        let real = run_real(fixture.goal);
        let port = run_port(fixture.goal);
        if real != port || real != expected {
            failures.push(format!("eval10 ruleb=0 hidden={hidden} value={value}: real {real}, port {port}, expected {expected}"));
        }
        if real != 0 {
            active_hits += 1;
        }
    }

    // ruleb != 0: trigger table check (2 -> triggered & consumed to 0; 3 -> triggered & consumed to 1; 0/1 -> not triggered).
    for ruleb in [1, 2] {
        for (seed_value, expected_result, expected_after) in [(2u32, 9i32, 0u32), (3, 9, 1), (0, 0, 0), (1, 0, 1)] {
            let case = Case { rulea: RULEA_UI_ELEMENT, ruleb, arga: element_id, argb: 0, value: 9 };
            fixture.set(case, 0, 0);

            table_guard.seed_vanilla(element_id, seed_value);
            let real = ui_trigger_table::with_ui_triggers_off(|| run_real(fixture.goal));
            let real_after = table_guard.read_vanilla(element_id);

            table_guard.seed_port(element_id, seed_value);
            let port = run_port(fixture.goal);
            let port_after = table_guard.read_port(element_id);

            if real != port || real != expected_result {
                failures.push(format!(
                    "eval10 ruleb={ruleb} seed={seed_value}: real {real}, port {port}, expected {expected_result}"
                ));
            }
            if real_after != port_after || real_after != Some(expected_after) {
                failures.push(format!(
                    "eval10 ruleb={ruleb} seed={seed_value}: table after real {real_after:?}, port {port_after:?}, expected Some({expected_after})"
                ));
            }
            if real != 0 {
                active_hits += 1;
            }
        }
    }

    if active_hits < 5 {
        failures.push(format!("expected at least 5 non-zero active results, got {active_hits}"));
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENARIOEVAL_EVAL11_LISTBOX_REAL_VS_PORT`: `eval11` (`rulea` 11) on a triggered real `UIListBox` (`id >= 1000`),
/// covering `ruleb` 0 (multiple selection indices at `+0x37c`) and `ruleb` != 0 (matching item text, same-length
/// differing content, shorter and longer length-only mismatches, unloadable string id, out-of-range selection index,
/// and untriggered early return). Both `EVAL` and `EVAL11` are compared and table state after each pole is asserted.
pub(crate) fn run_ztscenarioeval_eval11_listbox_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOEVAL_EVAL11_LISTBOX_REAL_VS_PORT";
    let Some((match_string_id, match_text)) = [9211, 9212, 1000, 1001, 1002]
        .into_iter()
        .find_map(|id| load_game_string(id).filter(|s| s.len() >= 2).map(|s| (id, s)))
    else {
        return finish_test(test_name, vec!["could not load a game string of length >= 2".to_string()], failure_log);
    };
    if load_game_string(NO_MATCH).is_some() {
        return finish_test(test_name, vec![format!("expected string id {NO_MATCH} to be unloadable")], failure_log);
    }

    let mut diff_content_bytes = match_text.as_bytes().to_vec();
    if let Some(last) = diff_content_bytes.last_mut() {
        *last = if *last == b'X' { b'Y' } else { b'X' };
    }
    let diff_content = String::from_utf8(diff_content_bytes).expect("utf8");
    let shorter = match_text[..match_text.len() - 1].to_string();
    let longer = format!("{match_text}!");

    let items = [match_text.as_str(), diff_content.as_str(), shorter.as_str(), longer.as_str()];
    let listbox = match ListBoxFixture::acquire_empty(&items) {
        Ok(lb) => lb,
        Err(msg) => return finish_test(test_name, vec![msg], failure_log),
    };
    write_note(
        failure_log,
        test_name,
        &format!("UIListBox id {:#x} ({:#x}), match string id {match_string_id} ({} bytes)", listbox.id, listbox.element, match_text.len()),
    );

    let table_guard = ui_trigger_table::UiTriggerTableGuard::snapshot();
    let fixture = GoalFixture::new();
    let mut failures = Vec::new();
    let mut matched_hits = 0usize;
    let mut index_hits = 0usize;

    let mut compare_eval11 = |label: &str, case: Case, seed_value: u32, expected_result: i32, expected_after: u32| {
        fixture.set(case, 0, 0);

        table_guard.seed_vanilla(listbox.id, seed_value);
        let real = ui_trigger_table::with_ui_triggers_off(|| run_real(fixture.goal));
        let real_after = table_guard.read_vanilla(listbox.id);

        table_guard.seed_port(listbox.id, seed_value);
        let port = run_port(fixture.goal);
        let port_after = table_guard.read_port(listbox.id);

        if real != port || real != expected_result {
            failures.push(format!("{label} (EVAL): real {real}, port {port}, expected {expected_result}"));
        }
        if real_after != port_after || real_after != Some(expected_after) {
            failures.push(format!(
                "{label} (EVAL): table after real {real_after:?}, port {port_after:?}, expected Some({expected_after})"
            ));
        }

        table_guard.seed_vanilla(listbox.id, seed_value);
        let real_arm = ui_trigger_table::with_ui_triggers_off(|| run_arm_real(RULEA_LIST_BOX, fixture.goal));
        let real_arm_after = table_guard.read_vanilla(listbox.id);

        table_guard.seed_port(listbox.id, seed_value);
        let port_arm = run_arm(RULEA_LIST_BOX, fixture.goal);
        let port_arm_after = table_guard.read_port(listbox.id);

        if real_arm != port_arm || real_arm != Some(expected_result as u32 as i64) {
            failures.push(format!(
                "{label} (EVAL11): real {real_arm:?}, port {port_arm:?}, expected Some({})",
                expected_result as u32 as i64
            ));
        }
        if real_arm_after != port_arm_after || real_arm_after != Some(expected_after) {
            failures.push(format!(
                "{label} (EVAL11): table after real {real_arm_after:?}, port {port_arm_after:?}, expected Some({expected_after})"
            ));
        }
    };

    // ruleb == 0: triggered, returns the raw selection index at listbox +0x37c.
    for selection in [0, 1, 2, 3, -1, 42] {
        listbox.set_selection(selection);
        let case = Case { rulea: RULEA_LIST_BOX, ruleb: 0, arga: listbox.id, argb: 0, value: 0 };
        compare_eval11(&format!("ruleb=0 sel={selection} seed=2"), case, 2, selection, 0);
        if selection >= 0 {
            index_hits += 1;
        }
    }
    // ruleb == 0: seeded with 3 (bit 0 preserved after consume) and 0 (untriggered -> -2).
    listbox.set_selection(2);
    compare_eval11(
        "ruleb=0 sel=2 seed=3",
        Case { rulea: RULEA_LIST_BOX, ruleb: 0, arga: listbox.id, argb: 0, value: 0 },
        3,
        2,
        1,
    );
    compare_eval11(
        "ruleb=0 sel=2 seed=0 (untriggered)",
        Case { rulea: RULEA_LIST_BOX, ruleb: 0, arga: listbox.id, argb: 0, value: 0 },
        0,
        -2,
        0,
    );

    // ruleb != 0: string-compare body of eval11.
    let string_cases: [(&str, i32, i32, i32, u32, i32, u32); 9] = [
        ("exact match (ruleb=1)", 1, 0, match_string_id, 2, 1, 0),
        ("exact match (ruleb=2)", 2, 0, match_string_id, 2, 1, 0),
        ("exact match (seed=3)", 1, 0, match_string_id, 3, 1, 1),
        ("same length, differing content", 1, 1, match_string_id, 2, -2, 0),
        ("shorter length mismatch", 1, 2, match_string_id, 2, -2, 0),
        ("longer length mismatch", 1, 3, match_string_id, 2, -2, 0),
        ("unloadable argb string id", 1, 0, NO_MATCH, 2, -2, 0),
        ("selection past end of list", 1, 4, match_string_id, 2, -2, 0),
        ("untriggered on matching item", 1, 0, match_string_id, 0, -2, 0),
    ];
    for (label, ruleb, selection, argb, seed_value, expected_result, expected_after) in string_cases {
        listbox.set_selection(selection);
        let case = Case { rulea: RULEA_LIST_BOX, ruleb, arga: listbox.id, argb, value: 0 };
        compare_eval11(label, case, seed_value, expected_result, expected_after);
        if expected_result == 1 {
            matched_hits += 1;
        }
    }
    // Also test negative selection (-1) with ruleb=1.
    listbox.set_selection(-1);
    compare_eval11(
        "negative selection (-1)",
        Case { rulea: RULEA_LIST_BOX, ruleb: 1, arga: listbox.id, argb: match_string_id, value: 0 },
        2,
        -2,
        0,
    );

    if index_hits < 4 || matched_hits < 3 {
        failures.push(format!("insufficient branch coverage: index_hits={index_hits}, matched_hits={matched_hits}"));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIO_LOOKUP_TABLES_MATCH_VANILLA: compares every Rust constant lookup table that replaced a vanilla
/// `zoo.exe` address table (`eval::ENTITY_NAMES`, `triggers::ANIMAL_NAMES`, `ztscenariomgr::scenario_paths`,
/// `eval::BUILDING_NAMES`) byte-for-byte (exact, case-sensitive) against the live values in the running game.
pub(crate) fn run_ztscenario_lookup_tables_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIO_LOOKUP_TABLES_MATCH_VANILLA";
    let base = get_module_base("zoo.exe") as u32;
    let mut failures = Vec::new();

    // 1. eval02 entity names at 0x0063_9280 (four `const char*` pointers).
    const ENTITY_NAME_TABLE_RVA: u32 = 0x0063_9280 - 0x40_0000;
    for (index, &expected) in ENTITY_NAMES.iter().enumerate() {
        let ptr = get_from_memory::<u32>(base + ENTITY_NAME_TABLE_RVA + (index as u32) * 4);
        if ptr == 0 {
            failures.push(format!("ENTITY_NAMES[{index}]: vanilla pointer at 0x{:08x} is null", 0x0063_9280 + index * 4));
            continue;
        }
        let vanilla = c_string_bytes(ptr);
        if vanilla != expected {
            failures.push(format!(
                "ENTITY_NAMES[{index}]: rust={:?} != vanilla={:?}",
                String::from_utf8_lossy(expected),
                String::from_utf8_lossy(&vanilla),
            ));
        }
    }

    // 2. trigger05 animal names at 0x0063_cf68 (three `const char*` pointers).
    const ANIMAL_NAME_TABLE_RVA: u32 = 0x0063_cf68 - 0x40_0000;
    for (index, &expected) in ANIMAL_NAMES.iter().enumerate() {
        let ptr = get_from_memory::<u32>(base + ANIMAL_NAME_TABLE_RVA + (index as u32) * 4);
        if ptr == 0 {
            failures.push(format!("ANIMAL_NAMES[{index}]: vanilla pointer at 0x{:08x} is null", 0x0063_cf68 + index * 4));
            continue;
        }
        let vanilla = c_string_bytes(ptr);
        if vanilla != expected {
            failures.push(format!(
                "ANIMAL_NAMES[{index}]: rust={:?} != vanilla={:?}",
                String::from_utf8_lossy(expected),
                String::from_utf8_lossy(&vanilla),
            ));
        }
    }

    // 3. endScenario campaign paths (seven pointer globals holding `const char*`).
    let campaign_paths = [
        ("SCN01A", scenario_paths::SCN01A, 0x0064_60e8u32),
        ("SCN01", scenario_paths::SCN01, 0x0064_60ecu32),
        ("SCN02", scenario_paths::SCN02, 0x0064_610cu32),
        ("SCN19", scenario_paths::SCN19, 0x0064_6188u32),
        ("SCN27", scenario_paths::SCN27, 0x0064_61a8u32),
        ("SCN28", scenario_paths::SCN28, 0x0064_612cu32),
        ("SCN28B", scenario_paths::SCN28B, 0x0064_614cu32),
    ];
    for (label, expected, address) in campaign_paths {
        let ptr = get_from_memory::<u32>(base + (address - 0x40_0000));
        if ptr == 0 {
            failures.push(format!("scenario_paths::{label}: vanilla pointer at 0x{address:08x} is null"));
            continue;
        }
        let vanilla = c_string_bytes(ptr);
        if vanilla != expected.to_bytes() {
            failures.push(format!(
                "scenario_paths::{label}: rust={:?} != vanilla={:?}",
                String::from_utf8_lossy(expected.to_bytes()),
                String::from_utf8_lossy(&vanilla),
            ));
        }
    }

    // 4. eval12 building class names (ten runtime-constructed `std::string` globals).
    const BUILDING_NAME_ADDRESSES: [u32; 10] = [
        0x0064_66a0,
        0x0064_6700,
        0x0064_66e0,
        0x0064_66c0,
        0x0064_6670,
        0x0064_66f0,
        0x0064_66b0,
        0x0064_6690,
        0x0064_6680,
        0x0064_6650,
    ];
    for (index, (&expected, &address)) in BUILDING_NAMES.iter().zip(BUILDING_NAME_ADDRESSES.iter()).enumerate() {
        let vanilla = object_bytes(base + (address - 0x40_0000));
        if vanilla != expected {
            failures.push(format!(
                "BUILDING_NAMES[{index}] (0x{address:08x}): rust={:?} != vanilla={:?}",
                String::from_utf8_lossy(expected),
                String::from_utf8_lossy(&vanilla),
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}
