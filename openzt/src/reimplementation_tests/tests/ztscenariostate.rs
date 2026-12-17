//! Live comparison tests for `ztscenario::state`: the update, state, save, load and size methods of the four scenario goal
//! classes, run against real vanilla.
//!
//! Goals are built from a config of this file's own (an in-memory `.cfg`, never a game file) by the ported constructors,
//! once for each pole. The rule of every goal is `rulea=99`, which evaluates to its `arga`, so each test picks the value a
//! goal compares and nothing depends on the zoo. The vanilla pole switches the state detours off (the goal lifecycle and
//! eval detours stay on for both), the port pole runs the hooked addresses. Every method is reached through the goal's
//! vtable, as vanilla's own callers reach it.
//!
//! Save bytes are captured through `io_redirect`. Load needs a real file (the goals ask the CRT where the file position
//! is), so those tests write the bytes to a temp file and open it with the game's own `fopen`.

use openzt_detour::generated::standalone::{FCLOSE, FOPEN};

use crate::{
    detour_toggles,
    owned_strings::{is_tracked, tracked_count},
    reimplementation_tests::{display_message_recorder, harness::finish_test, io_redirect},
    util::{get_from_memory, save_to_memory, virtual_method},
    ztscenario::{
        eval::{elapsed_months, scenario_mgr},
        goals::{group_offsets, simple_offsets, timer_offsets},
        state::live_support,
    },
};

use super::ztscenariogoals::{class_of, compare, config_with_children, construct, create, described, destroy, leak_name, Build, Class, LoadedConfig};

const SLOT_UPDATE: u32 = 0x4;
const SLOT_GET_STATE: u32 = 0x8;
const SLOT_SET_STATE: u32 = 0xc;
const SLOT_LOAD_STATE: u32 = 0x10;
const SLOT_SAVE: u32 = 0x20;
const SLOT_LOAD: u32 = 0x24;
const SLOT_SIZE: u32 = 0x28;

/// `ZTGameMgr`'s month and year counters, and the goal vector of `ZTScenarioMgr`.
const GAME_MONTHS: u32 = 0x15c;
const GAME_YEARS: u32 = 0x160;
const MANAGER_GOALS: u32 = 0x34;

const SAVE_VERSION: u32 = 0x62;

const GOAL_CONFIG: &str = "
[c_done]
rulea=99
type=0
value=1
arga=5

[c_pending]
rulea=99
type=0
value=10
arga=5

[c_fail]
rulea=99
type=3
value=1
arga=5

[c_optional]
rulea=99
type=0
value=10
arga=5
optional=1

[c_message]
rulea=99
type=0
value=1
arga=5
trulea=1
truleb=3
targa=9211
targb=0

[g_done]
rtype=1
{G_DONE}

[g_pending]
rtype=1
{G_PENDING}

[g_failed]
rtype=1
{G_FAILED}

[g_failed_first]
rtype=1
{G_FAILED_FIRST}

[g_optional]
rtype=1
optional=1
{G_OPTIONAL}

[ch_done]
rtype=2
{CH_DONE}

[ch_stops]
rtype=2
{CH_STOPS}

[ch_failed]
rtype=2
{CH_FAILED}

[nested]
rtype=1
{NESTED}

[empty_and]
rtype=1

[empty_chain]
rtype=2
";

const TIMER_CONFIG: &str = "
[duration]
nummonths=6
";

fn goal_config() -> Result<LoadedConfig, String> {
    config_with_children(
        GOAL_CONFIG,
        &[
            ("{G_DONE}", &["c_done", "c_optional"]),
            ("{G_PENDING}", &["c_done", "c_pending"]),
            ("{G_FAILED}", &["c_pending", "c_fail"]),
            ("{G_FAILED_FIRST}", &["c_fail", "c_pending"]),
            ("{G_OPTIONAL}", &["c_pending", "c_pending"]),
            ("{CH_DONE}", &["c_done", "c_done"]),
            ("{CH_STOPS}", &["c_done", "c_pending", "c_fail"]),
            ("{CH_FAILED}", &["c_done", "c_fail", "c_pending"]),
            ("{NESTED}", &["g_pending", "ch_done", "c_message"]),
        ],
    )
}

fn is_state_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::state::")
}

/// Switches the goal state detours off until dropped, so vanilla's methods run.
struct VanillaState;

impl VanillaState {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_state_detour);
        VanillaState
    }
}

impl Drop for VanillaState {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_state_detour);
    }
}

fn with_state<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaState::new);
    body()
}

fn poles() -> [(bool, &'static str); 2] {
    [(false, "real"), (true, "port")]
}

unsafe fn vcall_update(goal: u32, delta: u32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(goal, SLOT_UPDATE)(goal, delta) }
}

unsafe fn vcall_get_state(goal: u32) -> i32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(goal, SLOT_GET_STATE)(goal) }
}

unsafe fn vcall_set_state(goal: u32, state: i32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32)>(goal, SLOT_SET_STATE)(goal, state) }
}

unsafe fn vcall_load_state(goal: u32, state: i32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32)>(goal, SLOT_LOAD_STATE)(goal, state) }
}

unsafe fn vcall_save(goal: u32, file: u32) -> bool {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(goal, SLOT_SAVE)(goal, file) & 0xff != 0 }
}

unsafe fn vcall_load(goal: u32, file: u32, version: u32, end: i32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, i32) -> u32>(goal, SLOT_LOAD)(goal, file, version, end) };
}

unsafe fn vcall_size(goal: u32) -> i32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(goal, SLOT_SIZE)(goal) }
}

thread_local! {
    static SECTION_NAMES: std::cell::RefCell<std::collections::HashMap<String, u32>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The one NUL-terminated copy of a section name, so goals built from the same section hold the same name pointer.
fn section_name(section: &str) -> u32 {
    SECTION_NAMES.with(|names| *names.borrow_mut().entry(section.to_string()).or_insert_with(|| leak_name(section)))
}

/// A goal built from `section` by the ported factory.
fn goal(config: &LoadedConfig, section: &str) -> u32 {
    create(true, config.address(), section_name(section))
}

/// Every simple goal below `goal`, in order.
fn leaves(goal: u32, out: &mut Vec<u32>) {
    match class_of(goal) {
        Some(Class::Simple) => out.push(goal),
        Some(Class::Complex | Class::Chain) => {
            let begin = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
            let end = get_from_memory::<u32>(goal + group_offsets::CHILDREN + 4);
            for index in 0..(end - begin) >> 2 {
                let child = get_from_memory::<u32>(begin + index * 4);
                if child != 0 {
                    leaves(child, out);
                }
            }
        }
        _ => {}
    }
}

/// Every group goal below and including `goal`.
fn groups(goal: u32, out: &mut Vec<u32>) {
    if matches!(class_of(goal), Some(Class::Complex | Class::Chain)) {
        out.push(goal);
        let begin = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
        let end = get_from_memory::<u32>(goal + group_offsets::CHILDREN + 4);
        for index in 0..(end - begin) >> 2 {
            let child = get_from_memory::<u32>(begin + index * 4);
            if child != 0 {
                groups(child, out);
            }
        }
    }
}

/// Gives every simple leaf a state, sticky flag and evaluated value that depend on its position and `pattern`, and every group
/// the state `pattern`, so one tree is run through many starting situations.
fn apply_pattern(root: u32, pattern: i32) {
    let mut simple = Vec::new();
    leaves(root, &mut simple);
    for (index, leaf) in simple.into_iter().enumerate() {
        let index = index as i32;
        save_to_memory(leaf + simple_offsets::STATE, (index + pattern) % 4);
        save_to_memory(leaf + simple_offsets::STICKY, index % 2);
        save_to_memory(leaf + simple_offsets::ARGA, [1, 5, 9][((index + pattern) % 3) as usize]);
    }
    let mut group_goals = Vec::new();
    groups(root, &mut group_goals);
    for group in group_goals {
        save_to_memory(group + group_offsets::STATE, pattern);
    }
}

fn config_or_fail(test_name: &str, failure_log: &mut Option<std::fs::File>) -> Result<LoadedConfig, bool> {
    goal_config().map_err(|e| finish_test(test_name, vec![e], failure_log))
}

/// ZTSCENARIOSTATE_DETOURS_ENABLED: the goal state detours are installed.
pub(crate) fn run_ztscenariostate_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOSTATE_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures: Vec<String> = status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 17 {
        failures.push(format!("expected 17 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// What a simple goal looks like after one method call: its state word, what `getState` says, and the messages a trigger showed.
type SimpleOutcome = (i32, i32, Vec<(String, i32, u32, u32)>);

fn simple_outcome(goal: u32) -> (i32, i32) {
    (get_from_memory::<i32>(goal + simple_offsets::STATE), unsafe { vcall_get_state(goal) })
}

/// ZTSCENARIOSTATE_SIMPLE_REAL_VS_PORT: `update` over every compare type, evaluated value, sticky flag, optional flag and
/// starting state; `setState` and `loadState` over every state from a message-trigger goal (a trigger that changes
/// state-dependent output); `getState` over optional and odd state words.
pub(crate) fn run_ztscenariostate_simple_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOSTATE_SIMPLE_REAL_VS_PORT";
    let config = match config_or_fail(test_name, failure_log) {
        Ok(config) => config,
        Err(failed) => return failed,
    };
    let mut failures = Vec::new();
    let mut nonzero_updates = 0;

    let plain = [goal(&config, "c_done"), goal(&config, "c_done")];
    for compare_type in [-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 100] {
        for evaluated in [4, 5, 6] {
            for (sticky, initial) in [(0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (1, 1), (1, 3)] {
                for optional in [0, 1] {
                    let mut outcomes = Vec::new();
                    for (index, (port, _)) in poles().into_iter().enumerate() {
                        let target = plain[index];
                        save_to_memory(target + simple_offsets::COMPARE_TYPE, compare_type);
                        save_to_memory(target + simple_offsets::VALUE, 5i32);
                        save_to_memory(target + simple_offsets::ARGA, evaluated);
                        save_to_memory(target + simple_offsets::STICKY, sticky);
                        save_to_memory(target + simple_offsets::OPTIONAL, optional);
                        save_to_memory(target + simple_offsets::STATE, initial);
                        with_state(port, || unsafe { vcall_update(target, 1600) });
                        outcomes.push(simple_outcome(target));
                    }
                    if outcomes[0] != outcomes[1] {
                        failures.push(format!(
                            "update(type {compare_type}, eval {evaluated}, sticky {sticky}, state {initial}, optional {optional}): real {:?} vs port {:?}",
                            outcomes[0], outcomes[1]
                        ));
                    } else if outcomes[1].0 != 0 {
                        nonzero_updates += 1;
                    }
                }
            }
        }
    }
    if nonzero_updates < 100 {
        failures.push(format!("only {nonzero_updates} update cases ended in a non-zero state; the comparison is nearly vacuous"));
    }

    let triggered = [goal(&config, "c_message"), goal(&config, "c_message")];
    let mut messages_seen = 0;
    for (method, label) in [(0, "setState"), (1, "loadState")] {
        for initial in 0..=3 {
            for requested in -2..=5 {
                let mut outcomes: Vec<SimpleOutcome> = Vec::new();
                for (index, (port, _)) in poles().into_iter().enumerate() {
                    let target = triggered[index];
                    save_to_memory(target + simple_offsets::STATE, initial);
                    display_message_recorder::begin_capture();
                    with_state(port, || unsafe {
                        if method == 0 {
                            vcall_set_state(target, requested)
                        } else {
                            vcall_load_state(target, requested)
                        }
                    });
                    let messages = display_message_recorder::end_capture();
                    let (state, reported) = simple_outcome(target);
                    outcomes.push((state, reported, messages));
                }
                if outcomes[0] != outcomes[1] {
                    failures.push(format!("{label}(from {initial}, to {requested}): real {:?} vs port {:?}", outcomes[0], outcomes[1]));
                }
                messages_seen += outcomes[1].2.len();
            }
        }
    }
    if messages_seen == 0 {
        failures.push("no state change showed a trigger message; the trigger path was never reached".to_string());
    }

    for (optional, state) in [(0, 0), (0, 1), (0, 2), (0, 3), (0, -1), (0, 99), (1, 0), (1, 2), (1, -1)] {
        let mut reported = Vec::new();
        for (index, (port, _)) in poles().into_iter().enumerate() {
            let target = plain[index];
            save_to_memory(target + simple_offsets::OPTIONAL, optional);
            save_to_memory(target + simple_offsets::STATE, state);
            reported.push(with_state(port, || unsafe { vcall_get_state(target) }));
        }
        if reported[0] != reported[1] {
            failures.push(format!("getState(optional {optional}, state {state}): real {} vs port {}", reported[0], reported[1]));
        }
    }

    for target in plain.into_iter().chain(triggered) {
        destroy(true, target, 1);
    }
    finish_test(test_name, failures, failure_log)
}

const TREES: [&str; 12] = ["g_done", "g_pending", "g_failed", "g_failed_first", "g_optional", "ch_done", "ch_stops", "ch_failed", "nested", "empty_and", "empty_chain", "c_message"];

/// ZTSCENARIOSTATE_GROUP_REAL_VS_PORT: `update` of AND groups and chains (nested, empty, with optional children) from many
/// starting states, `setState`/`loadState`/`getState` of a group, and `size`.
pub(crate) fn run_ztscenariostate_group_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOSTATE_GROUP_REAL_VS_PORT";
    let config = match config_or_fail(test_name, failure_log) {
        Ok(config) => config,
        Err(failed) => return failed,
    };
    let mut failures = Vec::new();
    let mut seen_states = [0u32; 4];
    let tracked_before = tracked_count();

    for section in TREES {
        let trees = [goal(&config, section), goal(&config, section)];
        if matches!(class_of(trees[1]), Some(Class::Complex | Class::Chain)) {
            let begin = get_from_memory::<u32>(trees[1] + group_offsets::CHILDREN);
            if begin != 0 && !is_tracked(begin as usize) {
                failures.push(format!("{section}: port-built group child buffer {begin:#x} is not Rust-tracked"));
            }
        }
        for pattern in 0..4 {
            let mut outcomes = Vec::new();
            for (index, (port, _)) in poles().into_iter().enumerate() {
                let root = trees[index];
                apply_pattern(root, pattern);
                display_message_recorder::begin_capture();
                with_state(port, || unsafe { vcall_update(root, 1600) });
                let messages = display_message_recorder::end_capture();
                outcomes.push((described(root), unsafe { vcall_get_state(root) }, messages));
            }
            compare(&format!("{section} update (pattern {pattern})"), &outcomes[0].0, &outcomes[1].0, &mut failures);
            if outcomes[0].1 != outcomes[1].1 || outcomes[0].2 != outcomes[1].2 {
                failures.push(format!(
                    "{section} update (pattern {pattern}): getState/messages real {:?} vs port {:?}",
                    (outcomes[0].1, &outcomes[0].2),
                    (outcomes[1].1, &outcomes[1].2)
                ));
            }
            if let Some(slot) = seen_states.get_mut(outcomes[1].1 as usize) {
                *slot += 1;
            }
        }

        let sizes: Vec<i32> = poles().into_iter().enumerate().map(|(index, (port, _))| with_state(port, || unsafe { vcall_size(trees[index]) })).collect();
        if sizes[0] != sizes[1] {
            failures.push(format!("{section} size: real {} vs port {}", sizes[0], sizes[1]));
        }
        let mut count = Vec::new();
        leaves(trees[1], &mut count);
        let mut group_goals = Vec::new();
        groups(trees[1], &mut group_goals);
        let expected = (count.len() + group_goals.len()) as i32;
        if class_of(trees[1]) != Some(Class::Simple) && sizes[1] != expected {
            failures.push(format!("{section}: size {} but the tree holds {expected} goals", sizes[1]));
        }

        if matches!(class_of(trees[1]), Some(Class::Complex | Class::Chain)) {
            for optional in [0, 1] {
                for requested in -2..=5 {
                    for method in [SLOT_SET_STATE, SLOT_LOAD_STATE] {
                        let mut results = Vec::new();
                        for (index, (port, _)) in poles().into_iter().enumerate() {
                            let target = trees[index];
                            save_to_memory(target + group_offsets::OPTIONAL, optional);
                            save_to_memory(target + group_offsets::STATE, 3i32);
                            with_state(port, || unsafe {
                                if method == SLOT_SET_STATE {
                                    vcall_set_state(target, requested)
                                } else {
                                    vcall_load_state(target, requested)
                                }
                            });
                            results.push((get_from_memory::<i32>(target + group_offsets::STATE), with_state(port, || unsafe { vcall_get_state(target) })));
                        }
                        if results[0] != results[1] {
                            failures.push(format!("{section} slot {method:#x}(optional {optional}, state {requested}): real {:?} vs port {:?}", results[0], results[1]));
                        }
                    }
                }
            }
        }
        for tree in trees {
            destroy(true, tree, 1);
        }
    }
    if seen_states[0] == 0 || seen_states[1] == 0 || seen_states[2] == 0 {
        failures.push(format!("group updates only reached states {seen_states:?} (pending, complete, failed, timed out); some arms are untested"));
    }
    if tracked_count() != tracked_before {
        failures.push(format!("{} Rust buffers leaked in group state test", tracked_count().saturating_sub(tracked_before)));
    }
    finish_test(test_name, failures, failure_log)
}

/// Replaces the scenario manager's goal vector for its own lifetime, then puts the real one back.
struct SwappedGoals {
    saved: [u32; 3],
    _storage: Vec<u32>,
}

impl SwappedGoals {
    fn new(goals: &[u32]) -> Self {
        let manager = scenario_mgr();
        let saved = [0, 4, 8].map(|offset| get_from_memory::<u32>(manager + MANAGER_GOALS + offset));
        let storage = goals.to_vec();
        let begin = storage.as_ptr() as u32;
        let end = begin + (storage.len() * 4) as u32;
        for (offset, word) in [(0, begin), (4, end), (8, end)] {
            save_to_memory(manager + MANAGER_GOALS + offset, word);
        }
        Self { saved, _storage: storage }
    }
}

impl Drop for SwappedGoals {
    fn drop(&mut self) {
        let manager = scenario_mgr();
        for (offset, word) in [0, 4, 8].into_iter().zip(self.saved) {
            save_to_memory(manager + MANAGER_GOALS + offset, word);
        }
    }
}

/// Sets the game clock to a fixed date for its own lifetime.
struct FixedClock {
    saved: (i32, i32),
}

impl FixedClock {
    fn new(months: i32, years: i32) -> Self {
        let game_mgr = crate::globals::globals().ztgamemgr_ptr() as u32;
        let saved = (get_from_memory::<i32>(game_mgr + GAME_MONTHS), get_from_memory::<i32>(game_mgr + GAME_YEARS));
        save_to_memory(game_mgr + GAME_MONTHS, months);
        save_to_memory(game_mgr + GAME_YEARS, years);
        Self { saved }
    }
}

impl Drop for FixedClock {
    fn drop(&mut self) {
        let game_mgr = crate::globals::globals().ztgamemgr_ptr() as u32;
        save_to_memory(game_mgr + GAME_MONTHS, self.saved.0);
        save_to_memory(game_mgr + GAME_YEARS, self.saved.1);
    }
}

/// ZTSCENARIOSTATE_TIMER_REAL_VS_PORT: the timer's `update` (which updates every other goal in the manager's vector) with the
/// limit before, at and after the game clock, with other goals that are all complete, pending or failed, and from every
/// starting state; plus its folded `setState`/`loadState`.
pub(crate) fn run_ztscenariostate_timer_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOSTATE_TIMER_REAL_VS_PORT";
    let config = match config_or_fail(test_name, failure_log) {
        Ok(config) => config,
        Err(failed) => return failed,
    };
    let timer_config = match LoadedConfig::new(TIMER_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mut failures = Vec::new();
    let _clock = FixedClock::new(10, 2);
    let elapsed = elapsed_months();
    if elapsed != 34 {
        failures.push(format!("the fixed clock reads {elapsed} months, expected 34"));
    }
    let mut states_reached = [0u32; 4];

    let others: [&[&str]; 6] = [&[], &["c_done"], &["c_pending"], &["c_fail"], &["c_done", "c_optional"], &["g_pending", "ch_done"]];
    for months in [-1, 0, elapsed - 1, elapsed, elapsed + 1, 1000] {
        for initial in [0, 1, 2, 3] {
            for sections in others {
                for timer_position in [0, sections.len()] {
                    let mut results = Vec::new();
                    for (port, _) in poles() {
                        let timer = construct(true, Build::Timer, timer_config.address(), 0);
                        save_to_memory(timer + timer_offsets::MONTHS, months);
                        save_to_memory(timer + timer_offsets::STATE, initial);
                        let built: Vec<u32> = sections.iter().map(|section| goal(&config, section)).collect();
                        let mut order = built.clone();
                        order.insert(timer_position, timer);
                        {
                            let _goals = SwappedGoals::new(&order);
                            with_state(port, || unsafe { vcall_update(timer, 1600) });
                        }
                        let mut lines = vec![format!("timer state {}", get_from_memory::<i32>(timer + timer_offsets::STATE))];
                        for other in &built {
                            lines.extend(described(*other));
                        }
                        results.push(lines);
                        for other in built {
                            destroy(true, other, 1);
                        }
                        destroy(true, timer, 1);
                    }
                    let label = format!("timer update (months {months}, state {initial}, others {sections:?}, timer at {timer_position})");
                    compare(&label, &results[0], &results[1], &mut failures);
                    if let Some(state) = results[1][0].strip_prefix("timer state ").and_then(|s| s.parse::<usize>().ok()) {
                        if let Some(slot) = states_reached.get_mut(state) {
                            *slot += 1;
                        }
                    }
                }
            }
        }
    }
    if states_reached[2] == 0 || states_reached[3] == 0 {
        failures.push(format!("timer updates only reached states {states_reached:?}; the failed and timed-out arms are untested"));
    }

    for requested in [-3, -1, 0, 1, 2, 3, 4, 77] {
        for slot in [SLOT_SET_STATE, SLOT_LOAD_STATE] {
            let mut results = Vec::new();
            for (port, _) in poles() {
                let timer = construct(true, Build::Timer, timer_config.address(), 0);
                with_state(port, || unsafe {
                    if slot == SLOT_SET_STATE {
                        vcall_set_state(timer, requested)
                    } else {
                        vcall_load_state(timer, requested)
                    }
                });
                results.push(get_from_memory::<i32>(timer + timer_offsets::STATE));
                destroy(true, timer, 1);
            }
            if results[0] != results[1] {
                failures.push(format!("timer slot {slot:#x}({requested}): real {} vs port {}", results[0], results[1]));
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// Saves `goal` through `io_redirect` and returns what it wrote and whether it reported success.
fn capture_save(goal: u32) -> (Vec<u8>, bool) {
    io_redirect::begin_capture();
    let ok = unsafe { vcall_save(goal, 0) };
    (io_redirect::end_capture(), ok)
}

fn words(bytes: &[u8]) -> Vec<i32> {
    bytes.chunks(4).map(|chunk| i32::from_le_bytes(chunk.try_into().expect("whole words"))).collect()
}

fn temp_path() -> std::path::PathBuf {
    std::env::temp_dir().join("openzt_scenario_state_test.bin")
}

/// Loads `goal` from a real file holding `bytes`, with the file ending at `end` as the goals see it.
fn load_from_bytes(goal: u32, bytes: &[u8], version: u32, end: i32) -> Result<(), String> {
    std::fs::write(temp_path(), bytes).map_err(|e| e.to_string())?;
    let path = std::ffi::CString::new(temp_path().to_string_lossy().into_owned()).map_err(|e| e.to_string())?;
    let file = unsafe { FOPEN.original()(path.as_ptr() as u32, c"rb".as_ptr()) };
    if file.is_null() {
        return Err("fopen failed".to_string());
    }
    unsafe { vcall_load(goal, file as u32, version, end) };
    unsafe { FCLOSE.original()(file) };
    Ok(())
}

/// ZTSCENARIOSTATE_SAVE_LOAD_REAL_VS_PORT: the bytes `save` writes (compared through `io_redirect`, and against `size`), then
/// `load` from a real file in whole, with invalid state words, truncated, past its end position and below the group version
/// that reads children.
pub(crate) fn run_ztscenariostate_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOSTATE_SAVE_LOAD_REAL_VS_PORT";
    let config = match config_or_fail(test_name, failure_log) {
        Ok(config) => config,
        Err(failed) => return failed,
    };
    let timer_config = match LoadedConfig::new(TIMER_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mut failures = Vec::new();
    let tracked_before = tracked_count();

    let mut subjects: Vec<(String, Build, &str)> = TREES.iter().map(|section| (section.to_string(), Build::Simple { skip_rules: false }, *section)).collect();
    subjects.push(("timer".to_string(), Build::Timer, "duration"));
    let build = |kind: Build, section: &str| -> u32 {
        match kind {
            Build::Timer => construct(true, Build::Timer, timer_config.address(), 0),
            _ => goal(&config, section),
        }
    };

    for (label, kind, section) in &subjects {
        let pair = [build(*kind, section), build(*kind, section)];
        for pattern in 0..4 {
            let mut saved = Vec::new();
            for (index, (port, _)) in poles().into_iter().enumerate() {
                let root = pair[index];
                if matches!(kind, Build::Timer) {
                    save_to_memory(root + timer_offsets::STATE, pattern);
                } else {
                    apply_pattern(root, pattern);
                }
                saved.push(with_state(port, || capture_save(root)));
            }
            if saved[0] != saved[1] {
                failures.push(format!("{label} save (pattern {pattern}): real {:?} vs port {:?}", saved[0], saved[1]));
                continue;
            }
            let bytes = &saved[1].0;
            if !saved[1].1 {
                failures.push(format!("{label} save (pattern {pattern}) reported failure"));
            }
            let size = if matches!(kind, Build::Timer) { 1 } else { unsafe { vcall_size(pair[1]) } };
            if bytes.len() as i32 != size * 4 {
                failures.push(format!("{label}: save wrote {} bytes but size() is {size} words", bytes.len()));
            }

            let whole = bytes.clone();
            let mut invalid = bytes.clone();
            for (index, chunk) in invalid.chunks_mut(4).enumerate() {
                chunk.copy_from_slice(&[7i32, -1, 4, 3][index % 4].to_le_bytes());
            }
            let truncated = bytes[..bytes.len().saturating_sub(4)].to_vec();
            let len = bytes.len() as i32;
            for (case, data, version, end) in [
                ("whole", &whole, SAVE_VERSION, len),
                ("invalid words", &invalid, SAVE_VERSION, len),
                ("truncated", &truncated, SAVE_VERSION, len),
                ("end at 0", &whole, SAVE_VERSION, 0),
                ("end after first word", &whole, SAVE_VERSION, 4),
                ("old version", &whole, 0x55, len),
                ("version 0x56", &whole, 0x56, len),
            ] {
                let mut results = Vec::new();
                for (index, (port, _)) in poles().into_iter().enumerate() {
                    let root = pair[index];
                    if matches!(kind, Build::Timer) {
                        save_to_memory(root + timer_offsets::STATE, (pattern + 2) % 4);
                    } else {
                        apply_pattern(root, (pattern + 2) % 4);
                    }
                    display_message_recorder::begin_capture();
                    let loaded = with_state(port, || load_from_bytes(root, data, version, end));
                    let messages = display_message_recorder::end_capture();
                    if let Err(e) = loaded {
                        failures.push(format!("{label} load {case}: {e}"));
                    }
                    let mut lines = if matches!(kind, Build::Timer) { vec![format!("timer state {}", get_from_memory::<i32>(root + timer_offsets::STATE))] } else { described(root) };
                    lines.push(format!("messages {messages:?}"));
                    results.push(lines);
                }
                compare(&format!("{label} load {case} (pattern {pattern})"), &results[0], &results[1], &mut failures);
            }
        }
        for root in pair {
            destroy(true, root, 1);
        }
    }

    let tree = goal(&config, "nested");
    apply_pattern(tree, 1);
    let (bytes, _) = capture_save(tree);
    let expected = words(&bytes);
    apply_pattern(tree, 3);
    if let Err(e) = load_from_bytes(tree, &bytes, SAVE_VERSION, bytes.len() as i32) {
        failures.push(e);
    }
    let (reloaded, _) = capture_save(tree);
    if words(&reloaded) != expected {
        failures.push(format!("the port's load of its own save gave {:?}, expected {expected:?}", words(&reloaded)));
    }
    destroy(true, tree, 1);
    if tracked_count() != tracked_before {
        failures.push(format!("{} Rust buffers leaked in save/load test", tracked_count().saturating_sub(tracked_before)));
    }
    finish_test(test_name, failures, failure_log)
}
