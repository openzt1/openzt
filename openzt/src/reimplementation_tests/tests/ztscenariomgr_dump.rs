//! `ZTSCENARIO_LOAD_DUMP` and `ZTSCENARIO_LOAD_DUMP_REAL_VS_PORT`: load real campaign and freeform scenarios into the
//! live `GLOBAL_ZTScenarioMgr`, tick them, save, reload and produce a text dump of every goal's decoded fields and
//! states.
//!
//! - `ZTSCENARIO_LOAD_DUMP_REAL_VS_PORT` runs by default in the battery for a fixed set of scenarios covering group
//!   goals, chain goals, a timed timer, `extragoals` and a freeform map (`scn36`, `scn32`, `freeform/beach.scn`). For
//!   each scenario it runs both poles in one process (all `::ztscenario::` detours off vs all on, keeping the resource
//!   manager and recorders on), diffs the dumps in memory, and reloads the test zoo afterwards.
//! - `ZTSCENARIO_LOAD_DUMP` is the opt-in env-var mode for full `all` runs or custom scenario lists against an external
//!   baseline file:
//!   - `OPENZT_TEST_SCENARIO`: comma-separated scenario names (`scn36`, `scn19`, ...) or paths (`freeform/beach.scn`),
//!     `live` for the goals the loaded zoo already has, and `all` for `live` plus every scenario in the plan's coverage
//!     table and a set of freeform maps. Unset or empty: the test passes without doing anything.
//!   - `OPENZT_TEST_SCENARIO_DUMP`: where the dump goes (default `openzt_scenario_dump.txt` beside the test log).
//!   - `OPENZT_TEST_SCENARIO_BASELINE`: a dump to compare against line by line; any difference fails the test.
//!
//! The dump holds game-derived text (goal texts, section names), so it stays outside the repository.
//!
//! `BFScenarioMgr::update` calls `endScenario` when a goal is won or lost, and that opens the result dialog. While
//! ticking, the live manager's vtable is swapped for a copy whose `endScenario` slot only counts the call.

use std::ffi::CString;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, Ordering};

use openzt_detour::generated::standalone::{FCLOSE, FOPEN};
use openzt_detour::generated::ztscenariogoal::RESTORE_UI;
use openzt_detour::generated::ztscenariosimplegoal::EVAL;
use tracing::{error, info};

use super::ztscenariomgr::{restore_unit_counts, snapshot_unit_counts, CommonSetupWorldGuard, UnitCountsGuard};
use crate::bfscriptmgr::{construct_empty_string, RawString};
use crate::detour_toggles;
use crate::globals::get_module_base;
use crate::owned_strings::{string_release, StringSlot};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::{scenario_dialog_recorder, scenario_key_recorder, unlock_entity_recorder};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes};
use crate::ztscenario::display::restore_ui;
use crate::ztscenario::ztscenariomgr::free_extra_configs;

const GLOBAL_ZTSCENARIOMGR_RVA: u32 = 0x00638ff8 - 0x400000;

const VTABLE_SIMPLE_GOAL: u32 = 0x0063_5510;
const VTABLE_COMPLEX_GOAL: u32 = 0x0063_52f8;
const VTABLE_CHAIN_GOAL: u32 = 0x0063_52cc;
const VTABLE_TIMER: u32 = 0x0063_54e4;

const MGR_TICK_MS: u32 = 0x14;
const MGR_PATH: u32 = 0x24;
const MGR_STATE: u32 = 0x30;
const MGR_GOALS_BEGIN: u32 = 0x34;
const MGR_GOALS_END: u32 = 0x38;

const SLOT_LOAD_SCENARIO: u32 = 0x4;
const SLOT_BEGIN_SCENARIO: u32 = 0xc;
const SLOT_END_SCENARIO: u32 = 0x18;
const SLOT_ABORT_SCENARIO: u32 = 0x1c;
const SLOT_UPDATE: u32 = 0x20;
const SLOT_SAVE: u32 = 0x24;
const SLOT_LOAD: u32 = 0x28;
const MGR_VTABLE_SLOTS: usize = 12;

const GOAL_SLOT_UPDATE: u32 = 0x4;
const GOAL_SLOT_GET_STATE: u32 = 0x8;

/// A version above every layout split in the scenario save format.
const SAVE_VERSION: u32 = 0x62;

const TICKS: u32 = 3;
const TICK_MS: u32 = 1600;

/// The scenarios the plan's coverage table names.
const COVERAGE_SCENARIOS: &[&str] = &["scn36", "scn19", "scn32", "scn27", "scn11", "scn44", "scn24", "scn31", "scn30", "scn34", "scn13", "scn20", "scn43"];

/// Freeform maps, which run the same engine from `freeform/<map>.scn` and pull in the donation, award and unlock goals.
const FREEFORM_SCENARIOS: &[&str] = &["freeform/beach.scn", "freeform/med_kids.scn", "freeform/dinolrg.scn", "freeform/under.scn", "freeform/ancient.scn"];

/// Default real-vs-port comparison set:
/// - `scn36`: timed timer (`months > 0`), chain goals, `[start]` resets, show/finance/animal/rating rules
/// - `scn32`: AND group goals, chain goals, research rule, dialog trigger on tick 1
/// - `freeform/beach.scn`: freeform map pulling in `extragoals` (`donation.scn`, `awards.scn`, `unlock*.scn`), group/chain goals, dialog trigger
const DEFAULT_COMPARISON_SCENARIOS: &[&str] = &["scn36", "scn32", "freeform/beach.scn"];

static END_SCENARIO_CALLS: AtomicU32 = AtomicU32::new(0);

extern "thiscall" fn counting_end_scenario(_this: u32) -> u32 {
    END_SCENARIO_CALLS.fetch_add(1, Ordering::SeqCst);
    0
}

/// Points the manager at a vtable copy whose `endScenario` only counts, and puts the real vtable back on drop.
struct EndScenarioStub {
    mgr: u32,
    real_vtable: u32,
}

impl EndScenarioStub {
    fn install(mgr: u32) -> Self {
        let real_vtable = get_from_memory::<u32>(mgr);
        let mut copy: Box<[u32; MGR_VTABLE_SLOTS]> = Box::new([0; MGR_VTABLE_SLOTS]);
        for (index, slot) in copy.iter_mut().enumerate() {
            *slot = get_from_memory::<u32>(real_vtable + index as u32 * 4);
        }
        copy[(SLOT_END_SCENARIO / 4) as usize] = counting_end_scenario as *const () as usize as u32;
        let copy = Box::leak(copy);
        save_to_memory(mgr, copy.as_ptr() as u32);
        END_SCENARIO_CALLS.store(0, Ordering::SeqCst);
        Self { mgr, real_vtable }
    }

    fn end_calls(&self) -> u32 {
        END_SCENARIO_CALLS.load(Ordering::SeqCst)
    }
}

impl Drop for EndScenarioStub {
    fn drop(&mut self) {
        save_to_memory(self.mgr, self.real_vtable);
    }
}

fn mgr_ptr() -> u32 {
    get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + GLOBAL_ZTSCENARIOMGR_RVA)
}

fn low_byte(value: u32) -> bool {
    value & 0xff != 0
}

fn load_scenario(mgr: u32, path: &CString) -> bool {
    let call: unsafe extern "thiscall" fn(u32, *const i8) -> u32 = unsafe { virtual_method(mgr, SLOT_LOAD_SCENARIO) };
    low_byte(unsafe { call(mgr, path.as_ptr()) })
}

fn begin_scenario(mgr: u32, cash: i32) -> bool {
    let call: unsafe extern "thiscall" fn(u32, i32) -> u32 = unsafe { virtual_method(mgr, SLOT_BEGIN_SCENARIO) };
    low_byte(unsafe { call(mgr, cash) })
}

fn abort_scenario(mgr: u32) {
    let call: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(mgr, SLOT_ABORT_SCENARIO) };
    unsafe { call(mgr) };
}

fn update_manager(mgr: u32, elapsed_ms: u32) {
    let call: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(mgr, SLOT_UPDATE) };
    unsafe { call(mgr, elapsed_ms) };
}

fn save_manager(mgr: u32, file: u32) -> bool {
    let call: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(mgr, SLOT_SAVE) };
    low_byte(unsafe { call(mgr, file) })
}

fn load_manager(mgr: u32, file: u32, version: u32) -> bool {
    let call: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = unsafe { virtual_method(mgr, SLOT_LOAD) };
    low_byte(unsafe { call(mgr, file, version) })
}

fn goal_state(goal: u32) -> u32 {
    let call: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(goal, GOAL_SLOT_GET_STATE) };
    unsafe { call(goal) }
}

fn update_goal(goal: u32, elapsed_ms: u32) {
    let call: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(goal, GOAL_SLOT_UPDATE) };
    unsafe { call(goal, elapsed_ms) };
}

fn goals(mgr: u32) -> Vec<u32> {
    let (begin, end) = (get_from_memory::<u32>(mgr + MGR_GOALS_BEGIN), get_from_memory::<u32>(mgr + MGR_GOALS_END));
    if begin == 0 || end < begin {
        return Vec::new();
    }
    (begin..end).step_by(4).map(get_from_memory::<u32>).collect()
}

fn children(complex_goal: u32) -> Vec<u32> {
    let (begin, end) = (get_from_memory::<u32>(complex_goal + 4), get_from_memory::<u32>(complex_goal + 8));
    if begin == 0 || end < begin {
        return Vec::new();
    }
    (begin..end).step_by(4).map(get_from_memory::<u32>).collect()
}

fn text(address: u32) -> String {
    format!("{:?}", String::from_utf8_lossy(&object_bytes(address)))
}

fn section_name(goal: u32) -> String {
    let name = get_from_memory::<u32>(goal + 8);
    if name == 0 {
        return "<none>".to_string();
    }
    let bytes: Vec<u8> = c_string_bytes(name).into_iter().take(64).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Appends one goal, and for a group or chain its children, with every decoded field. `eval` is the goal's current
/// rule value for a simple goal.
fn dump_goal(out: &mut String, goal: u32, label: &str, depth: usize) {
    let indent = "  ".repeat(depth);
    let vtable = get_from_memory::<u32>(goal);
    let state = goal_state(goal);
    match vtable {
        VTABLE_SIMPLE_GOAL => {
            let field = |offset: u32| get_from_memory::<i32>(goal + offset);
            let eval = unsafe { EVAL.hooked()(goal as *const u32) };
            let _ = writeln!(
                out,
                "{indent}goal {label} simple section={} rulea={} ruleb={} type={} value={} arga={} argb={} sticky={} hidden={} optional={} \
                 trulea={} truleb={} targa={} targb={} state={} getState={state} eval={eval} text={}",
                section_name(goal),
                field(0xc),
                field(0x10),
                field(0x14),
                field(0x18),
                field(0x1c),
                field(0x20),
                field(0x24),
                field(0x28),
                field(0x2c),
                field(0x30),
                field(0x34),
                field(0x38),
                field(0x3c),
                field(0x40),
                text(goal + 0x44),
            );
        }
        VTABLE_COMPLEX_GOAL | VTABLE_CHAIN_GOAL => {
            let kind = if vtable == VTABLE_CHAIN_GOAL { "chain" } else { "group" };
            let kids = children(goal);
            let _ = writeln!(
                out,
                "{indent}goal {label} {kind} children={} state={} getState={state} optional={}",
                kids.len(),
                get_from_memory::<i32>(goal + 0x10),
                get_from_memory::<i32>(goal + 0x14),
            );
            for (index, child) in kids.into_iter().enumerate() {
                dump_goal(out, child, &format!("{label}.{index}"), depth + 1);
            }
        }
        VTABLE_TIMER => {
            let _ = writeln!(
                out,
                "{indent}goal {label} timer state={} getState={state} months={} display={} text={} icon={}",
                get_from_memory::<i32>(goal + 4),
                get_from_memory::<i32>(goal + 8),
                timer_display(goal),
                text(goal + 0x10),
                text(goal + 0x1c),
            );
        }
        other => {
            let _ = writeln!(out, "{indent}goal {label} unknown vtable {other:#010x} getState={state}");
        }
    }
}

/// The timer's display flag. Vanilla's constructor never writes it, so a timer without a `display` key holds whatever
/// the allocator left there; a timer with no duration is never shown, so only a timed one reports it.
fn timer_display(goal: u32) -> String {
    if get_from_memory::<i32>(goal + 8) <= 0 {
        return "n/a".to_string();
    }
    get_from_memory::<u8>(goal + 0xc).to_string()
}

/// What `beginScenario` and `commonSetup` leave in the live managers: the cash and admission price, how many research
/// branches and programs are loaded, whether marketing is configured, the expansion list's raw words and the
/// economy defaults' effect on the zoo status.
fn dump_world_state(out: &mut String) {
    let base = get_module_base("zoo.exe") as u32;
    let game = get_from_memory::<u32>(base + 0x238048);
    let marketing = get_from_memory::<u32>(base + 0x239000);
    let research = crate::globals::globals().ztresearchmgr();
    let branches = research.branches().count();
    let programs = research.branches().flat_map(|branch| branch.categories()).flat_map(|category| category.programs()).count();
    let list = base + 0x239030;
    let (begin, end) = (get_from_memory::<u32>(list), get_from_memory::<u32>(list + 4));
    let ui = (base + 0x238de0) as *const u32;
    let entries: Vec<String> = (0..(end.wrapping_sub(begin) / 0x14))
        .map(|index| {
            let entry = begin + index * 0x14;
            let element = unsafe { openzt_detour::generated::bfuimgr::GET_ELEMENT_0.hooked()(ui, get_from_memory::<i32>(entry + 4)) } as u32;
            let flags = if element == 0 { "-".to_string() } else { format!("{:x}", get_from_memory::<u32>(element + 0x7c)) };
            format!("{:x}:{:x}:{}:{flags}", get_from_memory::<u32>(entry), get_from_memory::<u32>(entry + 4), String::from_utf8_lossy(&object_bytes(entry + 8)))
        })
        .collect();
    let _ = writeln!(
        out,
        "world: cash={:08x} admission={:08x} research branches={branches} programs={programs} marketing={} expansions=[{}]",
        get_from_memory::<u32>(game + 0xc),
        get_from_memory::<u32>(game + 0x10 + 0x1150),
        get_from_memory::<u32>(marketing + 0xc) != 0,
        entries.join(" ")
    );
}

fn dump_manager(out: &mut String, mgr: u32) {
    let goals = goals(mgr);
    let _ = writeln!(
        out,
        "manager state={} tick_ms={} path={} goals={}",
        get_from_memory::<i32>(mgr + MGR_STATE),
        get_from_memory::<u32>(mgr + MGR_TICK_MS),
        text(mgr + MGR_PATH),
        goals.len()
    );
    for (index, goal) in goals.into_iter().enumerate() {
        dump_goal(out, goal, &index.to_string(), 1);
    }
}

/// The dump without `eval=` values, which follow the live world and so legitimately change when a scenario is reloaded.
fn without_eval(dump: &str) -> String {
    dump.lines()
        .map(|line| line.split(' ').filter(|token| !token.starts_with("eval=")).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("
")
}

/// Captures dialog requests for as long as it lives.
struct DialogCapture;

impl DialogCapture {
    fn start() -> Self {
        scenario_dialog_recorder::begin_capture();
        Self
    }
}

impl Drop for DialogCapture {
    fn drop(&mut self) {
        scenario_dialog_recorder::end_capture();
    }
}

/// Writes the dialogs requested since the last call, if any, as a line for the step just run.
fn note_dialogs(out: &mut String, step: &str) {
    let dialogs = scenario_dialog_recorder::take_recorded();
    if !dialogs.is_empty() {
        let _ = writeln!(out, "dialogs during {step}: {dialogs:?}");
    }
}

fn collect_states(goal: u32, states: &mut Vec<u32>) {
    states.push(goal_state(goal));
    if matches!(get_from_memory::<u32>(goal), VTABLE_COMPLEX_GOAL | VTABLE_CHAIN_GOAL) {
        for child in children(goal) {
            collect_states(child, states);
        }
    }
}

fn state_line(mgr: u32) -> String {
    let mut states = Vec::new();
    for goal in goals(mgr) {
        collect_states(goal, &mut states);
    }
    format!("{states:?}")
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

fn save_file_path() -> std::path::PathBuf {
    std::env::temp_dir().join("openzt_scenario_save.bin")
}

/// Saves the manager to a real file and returns what it wrote.
fn save_to_file(mgr: u32) -> Result<Vec<u8>, String> {
    let path = CString::new(save_file_path().to_string_lossy().into_owned()).map_err(|e| e.to_string())?;
    let file = unsafe { FOPEN.original()(path.as_ptr() as u32, c"wb".as_ptr()) };
    if file.is_null() {
        return Err("fopen for writing failed".to_string());
    }
    let saved = save_manager(mgr, file as u32);
    unsafe { FCLOSE.original()(file) };
    if !saved {
        return Err("save reported failure".to_string());
    }
    std::fs::read(save_file_path()).map_err(|e| e.to_string())
}

fn load_from_file(mgr: u32) -> Result<(), String> {
    let path = CString::new(save_file_path().to_string_lossy().into_owned()).map_err(|e| e.to_string())?;
    let file = unsafe { FOPEN.original()(path.as_ptr() as u32, c"rb".as_ptr()) };
    if file.is_null() {
        return Err("fopen for reading failed".to_string());
    }
    let loaded = load_manager(mgr, file as u32, SAVE_VERSION);
    unsafe { FCLOSE.original()(file) };
    if loaded { Ok(()) } else { Err("load reported failure".to_string()) }
}

/// Loads, begins, ticks, saves and reloads one scenario, appending everything observed to `out`. Returns the
/// problems that make the run unusable as a baseline.
fn run_scenario(out: &mut String, mgr: u32, name: &str, flush: bool) -> Vec<String> {
    let mut problems = Vec::new();
    let _ = writeln!(out, "== {name} ==");
    let path = if name.contains('/') { name.to_string() } else { format!("scenario/{name}/{name}.scn") };
    let c_path = CString::new(path.clone()).expect("scenario path has no NUL");
    let _capture = DialogCapture::start();

    if flush {
        flush_progress(out, &format!("{name} abortScenario + loadScenario"));
    }
    abort_scenario(mgr);
    if !load_scenario(mgr, &c_path) {
        let _ = writeln!(out, "loadScenario({path}) failed");
        problems.push(format!("{name}: loadScenario failed"));
        return problems;
    }
    let _ = writeln!(out, "loadScenario({path}) ok");
    note_dialogs(out, "loadScenario");
    if flush {
        flush_progress(out, &format!("{name} beginScenario"));
    }
    if !begin_scenario(mgr, -1) {
        let _ = writeln!(out, "beginScenario(-1) failed");
        problems.push(format!("{name}: beginScenario failed"));
        return problems;
    }
    let _ = writeln!(out, "beginScenario(-1) ok");
    note_dialogs(out, "beginScenario");
    if flush {
        flush_progress(out, &format!("{name} dump after begin"));
    }
    dump_world_state(out);

    let mut before_save = String::new();
    dump_manager(&mut before_save, mgr);
    out.push_str(&before_save);

    {
        let stub = EndScenarioStub::install(mgr);
        for tick in 1..=TICKS {
            if flush {
                flush_progress(out, &format!("{name} tick {tick}"));
            }
            update_manager(mgr, TICK_MS);
            note_dialogs(out, &format!("tick {tick}"));
            let _ = writeln!(
                out,
                "tick {tick}: update({TICK_MS}) manager state={} endScenario calls={} states={}",
                get_from_memory::<i32>(mgr + MGR_STATE),
                stub.end_calls(),
                state_line(mgr)
            );
        }
        let goals = goals(mgr);
        for goal in &goals {
            update_goal(*goal, TICK_MS);
        }
        note_dialogs(out, "direct goal update");
        let _ = writeln!(out, "direct goal update({TICK_MS}) states={}", state_line(mgr));
    }

    let mut ticked = String::new();
    dump_manager(&mut ticked, mgr);
    let _ = writeln!(out, "after ticks:");
    out.push_str(&ticked);

    if flush {
        flush_progress(out, &format!("{name} save"));
    }
    match save_to_file(mgr) {
        Ok(bytes) => {
            let _ = writeln!(out, "save: {} bytes, fnv1a={:016x}", bytes.len(), fnv1a(&bytes));
        }
        Err(message) => {
            let _ = writeln!(out, "save failed: {message}");
            problems.push(format!("{name}: {message}"));
            return problems;
        }
    }

    if flush {
        flush_progress(out, &format!("{name} abort + reload"));
    }
    abort_scenario(mgr);
    let _ = writeln!(out, "abortScenario: manager state={} goals={}", get_from_memory::<i32>(mgr + MGR_STATE), goals(mgr).len());
    if let Err(message) = load_from_file(mgr) {
        let _ = writeln!(out, "reload failed: {message}");
        problems.push(format!("{name}: reload {message}"));
        return problems;
    }
    note_dialogs(out, "reload");
    let mut reloaded = String::new();
    dump_manager(&mut reloaded, mgr);
    if without_eval(&reloaded) == without_eval(&ticked) {
        let _ = writeln!(out, "reload: identical to the dump after ticks (ignoring eval)");
    } else {
        let _ = writeln!(out, "reload: differs from the dump after ticks (ignoring eval):");
        out.push_str(&reloaded);
    }
    problems
}

/// Rewrites the dump file with everything so far plus a marker for the step about to run, so a hang leaves the
/// last step behind.
fn flush_progress(out: &str, next_step: &str) {
    let _ = std::fs::write(dump_path(), format!("{out}-- next: {next_step}
"));
}

fn requested_scenarios(spec: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        if part == "all" {
            names.push("live".to_string());
            names.extend(COVERAGE_SCENARIOS.iter().map(|name| name.to_string()));
            names.extend(FREEFORM_SCENARIOS.iter().map(|name| name.to_string()));
        } else {
            names.push(part.to_string());
        }
    }
    names
}

fn dump_path() -> std::path::PathBuf {
    if let Ok(path) = std::env::var("OPENZT_TEST_SCENARIO_DUMP") {
        return path.into();
    }
    match std::env::var("OPENZT_TEST_LOG") {
        Ok(log) => std::path::PathBuf::from(log).with_file_name("openzt_scenario_dump.txt"),
        Err(_) => r"C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\openzt_scenario_dump.txt".into(),
    }
}

/// The first line where `actual` and `baseline` differ, for a failure message.
fn first_difference(actual: &str, baseline: &str) -> Option<String> {
    let (mut actual_lines, mut baseline_lines) = (actual.lines(), baseline.lines());
    for number in 1.. {
        match (actual_lines.next(), baseline_lines.next()) {
            (None, None) => return None,
            (a, b) if a == b => {}
            (a, b) => return Some(format!("line {number}: got {:?}, baseline {:?}", a.unwrap_or("<end>"), b.unwrap_or("<end>"))),
        }
    }
    None
}

pub(crate) fn run_ztscenario_load_dump_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIO_LOAD_DUMP";
    let spec = std::env::var("OPENZT_TEST_SCENARIO").unwrap_or_default();
    let names = requested_scenarios(&spec);
    if names.is_empty() {
        write_success_line(failure_log, test_name);
        return false;
    }
    let mgr = mgr_ptr();
    if mgr == 0 {
        return finish_test(test_name, vec!["GLOBAL_ZTScenarioMgr is null".to_string()], failure_log);
    }

    let mut failures: Vec<String> = Vec::new();
    let mut out = String::new();
    for name in &names {
        if name == "live" {
            let _ = writeln!(out, "== live ==");
            dump_manager(&mut out, mgr);
        } else {
            failures.extend(run_scenario(&mut out, mgr, name, true));
        }
        info!("{test_name}: finished {name}");
    }

    let path = dump_path();
    if let Err(e) = std::fs::write(&path, &out) {
        failures.push(format!("could not write {}: {e}", path.display()));
    } else {
        info!("{test_name}: dump written to {}", path.display());
    }
    if let Ok(baseline_path) = std::env::var("OPENZT_TEST_SCENARIO_BASELINE") {
        match std::fs::read_to_string(&baseline_path) {
            Ok(baseline) => {
                if let Some(difference) = first_difference(&out, &baseline) {
                    error!("{test_name}: differs from {baseline_path}: {difference}");
                    failures.push(format!("differs from {baseline_path}, {difference}"));
                }
            }
            Err(e) => failures.push(format!("could not read baseline {baseline_path}: {e}")),
        }
    }
    finish_test(test_name, failures, failure_log)
}

fn is_ztscenario_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::")
}

/// Switches every `ztscenario` detour off until dropped, keeping the resource manager and recorders on.
struct VanillaScenarioGuard {
    disabled: usize,
}

impl VanillaScenarioGuard {
    fn new() -> Self {
        let disabled = detour_toggles::set_enabled_count(false, is_ztscenario_detour);
        Self { disabled }
    }
}

impl Drop for VanillaScenarioGuard {
    fn drop(&mut self) {
        detour_toggles::set_enabled_count(true, is_ztscenario_detour);
    }
}

struct SaveFileGuard(std::path::PathBuf);

impl Drop for SaveFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The first line where `port` and `vanilla` differ, with up to two preceding lines of context for debugging.
fn first_difference_with_context(port: &str, vanilla: &str) -> Option<String> {
    let port_lines: Vec<&str> = port.lines().collect();
    let vanilla_lines: Vec<&str> = vanilla.lines().collect();
    let max_len = port_lines.len().max(vanilla_lines.len());
    for idx in 0..max_len {
        let p = port_lines.get(idx).copied();
        let v = vanilla_lines.get(idx).copied();
        if p != v {
            let line_no = idx + 1;
            let ctx_start = idx.saturating_sub(2);
            let context = port_lines[ctx_start..idx.min(port_lines.len())].join(" | ");
            return Some(format!(
                "line {line_no} (after {context:?}): port {:?}, vanilla {:?}",
                p.unwrap_or("<end>"),
                v.unwrap_or("<end>"),
            ));
        }
    }
    None
}

/// Releases any Rust-owned path buffer on `mgr` and replaces it with an empty vanilla-owned string so vanilla's
/// `loadScenario` never tries to free a Rust-allocated buffer through vanilla's pool allocator.
unsafe fn reset_path_to_vanilla_empty(mgr: u32) {
    unsafe {
        string_release((mgr + MGR_PATH) as StringSlot);
        construct_empty_string((mgr + MGR_PATH) as *mut RawString);
    }
}

/// Goals count earned awards, which the port keeps in its own store while this build leaves the award detours off, so
/// each pole starts with none on either side. The zoo reload at the end restores the zoo's.
fn clear_earned_awards() {
    super::ztawardmgr::reset_awardmgr_both_sides();
    crate::ztawardmgr::start();
}

/// Runs `ZTSCENARIO_LOAD_DUMP_REAL_VS_PORT`: for each scenario in `DEFAULT_COMPARISON_SCENARIOS`, runs the full
/// load/begin/tick/save/abort/reload dump with all `::ztscenario::` detours off (vanilla) and again with them on
/// (port), diffs the two dumps in memory, and reloads the test zoo cleanly afterwards.
pub(crate) fn run_ztscenario_load_dump_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIO_LOAD_DUMP_REAL_VS_PORT";
    let mgr = mgr_ptr();
    if mgr == 0 {
        return finish_test(test_name, vec!["GLOBAL_ZTScenarioMgr is null".to_string()], failure_log);
    }

    let mut world_guard = CommonSetupWorldGuard::capture();
    let initial_unit_counts = snapshot_unit_counts();
    let _unit_counts_guard = UnitCountsGuard(initial_unit_counts.clone());
    let _save_file_guard = SaveFileGuard(save_file_path());

    let mut failures: Vec<String> = Vec::new();
    let mut saw_group = false;
    let mut saw_chain = false;
    let mut saw_timed_timer = false;
    let mut saw_freeform_extragoals = false;

    for &name in DEFAULT_COMPARISON_SCENARIOS {
        // 1. Vanilla pole: abort any port-owned goals and release any Rust-owned path or extragoals buffers BEFORE
        //    disabling `::ztscenario::` detours, so vanilla never frees Rust-allocated memory through its own allocator.
        abort_scenario(mgr);
        unsafe {
            free_extra_configs(mgr);
            reset_path_to_vanilla_empty(mgr);
            RESTORE_UI.vanilla()();
            restore_ui();
        }
        world_guard.restore_non_reloaded_globals();
        restore_unit_counts(&initial_unit_counts);
        clear_earned_awards();

        let mut vanilla_out = String::new();
        let (vanilla_problems, vanilla_unlocks, vanilla_keys) = {
            let toggle = VanillaScenarioGuard::new();
            if toggle.disabled == 0 {
                failures.push(format!("{name}: disabling ::ztscenario:: detours affected 0 detours"));
            }
            scenario_key_recorder::begin_capture(0);
            unlock_entity_recorder::begin_capture();
            let problems = run_scenario(&mut vanilla_out, mgr, name, false);
            let unlocks = unlock_entity_recorder::end_capture();
            let keys = scenario_key_recorder::end_capture();
            // Abort while vanilla detours are still off so vanilla frees its own goals cleanly.
            abort_scenario(mgr);
            (problems, unlocks, keys)
        };

        // 2. Port pole: all `::ztscenario::` detours are back on; restore non-reloaded globals to match the vanilla
        //    pole's starting state.
        unsafe {
            RESTORE_UI.vanilla()();
            restore_ui();
        }
        world_guard.restore_non_reloaded_globals();
        restore_unit_counts(&initial_unit_counts);
        clear_earned_awards();

        let mut port_out = String::new();
        scenario_key_recorder::begin_capture(0);
        unlock_entity_recorder::begin_capture();
        let port_problems = run_scenario(&mut port_out, mgr, name, false);
        let port_unlocks = unlock_entity_recorder::end_capture();
        let port_keys = scenario_key_recorder::end_capture();
        abort_scenario(mgr);

        for msg in vanilla_problems {
            failures.push(format!("{name} (vanilla): {msg}"));
        }
        for msg in port_problems {
            failures.push(format!("{name} (port): {msg}"));
        }

        // Assert both poles actually ran the scenario and reached the expected goal shapes.
        if !vanilla_out.contains("beginScenario(-1) ok") || !vanilla_out.contains("save: ") {
            failures.push(format!("{name}: vanilla dump did not complete begin/save"));
        }
        if !vanilla_out.contains("reload: identical to the dump after ticks (ignoring eval)") {
            failures.push(format!("{name}: vanilla reload did not match post-tick dump"));
        }
        if vanilla_out.contains(" group ") {
            saw_group = true;
        }
        if vanilla_out.contains(" chain ") {
            saw_chain = true;
        }
        if vanilla_out.lines().any(|line| {
            line.contains(" timer ")
                && line
                    .split_whitespace()
                    .find_map(|tok| tok.strip_prefix("months="))
                    .and_then(|m| m.parse::<i32>().ok())
                    .is_some_and(|m| m > 0)
        }) {
            saw_timed_timer = true;
        }
        if name.starts_with("freeform/") && vanilla_out.lines().filter(|l| l.contains(" simple ")).count() > 100 {
            saw_freeform_extragoals = true;
        }

        if let Some(diff) = first_difference_with_context(&port_out, &vanilla_out) {
            error!("{test_name}: {name} differs: {diff}");
            failures.push(format!("{name}: {diff}"));
        }
        if port_unlocks != vanilla_unlocks {
            failures.push(format!("{name}: unlockEntity calls differ (port {port_unlocks:?} vs vanilla {vanilla_unlocks:?})"));
        }
        if port_keys != vanilla_keys {
            failures.push(format!("{name}: progress key calls differ (port {port_keys:?} vs vanilla {vanilla_keys:?})"));
        }

        info!("{test_name}: matched {name} ({} lines)", vanilla_out.lines().count());
    }

    if !saw_group {
        failures.push("coverage check failed: no group goal seen in vanilla dumps".to_string());
    }
    if !saw_chain {
        failures.push("coverage check failed: no chain goal seen in vanilla dumps".to_string());
    }
    if !saw_timed_timer {
        failures.push("coverage check failed: no timed timer (months > 0) seen in vanilla dumps".to_string());
    }
    if !saw_freeform_extragoals {
        failures.push("coverage check failed: freeform extragoals not seen in vanilla dumps".to_string());
    }

    if !world_guard.reload_clean() {
        failures.push("final test zoo reload failed".to_string());
    }
    // Prevent Drop from doing a redundant second reload after we just reloaded cleanly.
    std::mem::forget(world_guard);
    finish_test(test_name, failures, failure_log)
}
