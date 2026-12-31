//! Live comparison tests for `ztscenario::manager`: `BFScenarioMgr`'s tick, goal list, scenario loading, save, load, the
//! scenario tree and its destructor, run against real vanilla.
//!
//! Every test builds standalone managers with vanilla's own `BFScenarioMgr` constructor on a block of its own (the live
//! `GLOBAL_ZTScenarioMgr` is never touched), so each has the real scenario tree of every scenario installed. The vanilla pole
//! switches the `ztscenario::manager` detours off; the port pole runs the hooked addresses. A fixture's vtable is replaced by a
//! copy when a test needs a different slot: `endScenario` that only counts calls (`update` would otherwise open the result
//! dialog), or `ZTScenarioMgr::prepareScenario` so loading a scenario builds the real goals.
//!
//! `sGetKey` and `sSetKey` (the player's scenario progress) are redirected by `scenario_key_recorder`, so ending a scenario
//! never writes the player's settings. Goals are built by the ported constructors from configs of this file's own.
//!
//! `ZTSCENARIO_LOAD_DUMP` over the live manager is the integration check: its output with every port on must match the stage 2
//! vanilla baseline.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::{
    ffi::CString,
    sync::atomic::{AtomicU32, Ordering},
};

use openzt_detour::generated::{
    bfscenariomgr::{
        ABORT_SCENARIO, ADD_GOAL, BEGIN_SCENARIO, CLEAR_GOALS, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, END_SCENARIO, GET_CROWD_AMBIENTS_NAME,
        GET_CROWD_CONFIG_NAME, GET_EXPANSION_ID, GET_NAME_0, GET_WORLD_AMBIENTS_NAME, GET_WORLD_CONFIG_NAME, HAS_COMPLETED, IS_UNLOCKED, LOAD,
        LOAD_SCENARIO_0, LOAD_SCENARIO_1, PREPARE_SCENARIO, RESUME_SCENARIO, SAVE, UNLOCK_ALL_SCENARIOS, UPDATE,
    },
    standalone::{FCLOSE, FOPEN, OPERATOR_DELETE, OPERATOR_NEW, S_IS_COMPLETED, S_IS_UNLOCKED},
};

use super::ztscenariogoals::{class_of, construct, described, destroy, leak_name, Build, Class, LoadedConfig};
use crate::{
    detour_toggles,
    globals::get_module_base,
    owned_strings::{self, string_assign, StringSlot},
    reimplementation_tests::{
        display_message_recorder, harness::{finish_test, with_ports_off}, io_redirect, scenario_dialog_recorder, scenario_key_recorder,
        synthetic_config::SyntheticConfig,
    },
    util::{get_from_memory, low_byte_bool, save_to_memory},
    vanilla_string::{c_string_bytes, object_bytes},
    ztscenario::{
        goals::{group_offsets, simple_offsets, timer_offsets},
        keys::{s_is_completed, s_is_unlocked},
        manager::{
            abort_scenario, add_goal, get_name_by_index, has_completed, is_unlocked, live_support, load_scenario_path, mgr_offsets, node_offsets,
            resume_scenario, slot, tree_nodes,
        },
    },
};

/// `BFScenarioMgr` is `0x4c` bytes.
pub(super) const MANAGER_WORDS: usize = 0x13;
const VTABLE_WORDS: usize = 12;
const BFSCENARIOMGR_VTABLE_RVA: u32 = 0x0063_0dac - 0x40_0000;
pub(super) const BFMGR_VTABLE_RVA: u32 = 0x0063_55c0 - 0x40_0000;
const ZTSCENARIOMGR_PREPARE: u32 = 0x0058_de8a;
const FREELIST_TABLE_RVA: u32 = 0x0063_8000 - 0x40_0000;
const LOAD_FAILED_FLAG_RVA: u32 = 0x0063_bbe0 - 0x40_0000;
const CONFIG_COUNT: u32 = mgr_offsets::CONFIG + 4;

const SAVE_VERSION: u32 = 0x62;
const OLD_SAVE_VERSION: u32 = 0x30;
const GLOBAL_ZTGAMEMGR_RVA: u32 = 0x0063_8048 - 0x40_0000;
const GAME_MGR_SIZE: usize = 0x11b0;
const GAME_MGR_CASH: u32 = 0x0c;
const SCENARIO_ICONS_RVA: u32 = 0x0063_e3c0 - 0x40_0000;

pub(super) const GOAL_CONFIG: &str = "
[done]
rulea=99
type=0
value=1
arga=5

[pending]
rulea=99
type=0
value=10
arga=5

[fail]
rulea=99
type=3
value=1
arga=5
";

static END_CALLS: AtomicU32 = AtomicU32::new(0);

extern "thiscall" fn counting_end_scenario(_this: u32) -> u32 {
    END_CALLS.fetch_add(1, Ordering::SeqCst);
    0
}

pub(super) fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn is_manager_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::manager::")
}

/// Switches the manager detours off until dropped, so vanilla's methods run.
struct VanillaManager;

impl VanillaManager {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_manager_detour);
        VanillaManager
    }
}

impl Drop for VanillaManager {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_manager_detour);
    }
}

fn with_manager<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaManager::new);
    body()
}

pub(super) fn poles() -> [(bool, &'static str); 2] {
    [(false, "real"), (true, "port")]
}

/// What a fixture's vtable looks like.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Vtable {
    /// `BFScenarioMgr`'s own.
    Base,
    /// `endScenario` only counts calls.
    CountingEnd,
    /// `prepareScenario` is `ZTScenarioMgr`'s, so loading a scenario builds its goals.
    RealPrepare,
}

pub(super) fn vtable_copy(overrides: &[(u32, u32)]) -> u32 {
    let base = module_address(BFSCENARIOMGR_VTABLE_RVA);
    let mut words = [0u32; VTABLE_WORDS];
    for (index, word) in words.iter_mut().enumerate() {
        *word = get_from_memory::<u32>(base + index as u32 * 4);
    }
    for (offset, address) in overrides {
        words[(*offset / 4) as usize] = *address;
    }
    Box::leak(Box::new(words)).as_ptr() as u32
}

/// A manager on a block of its own, built by vanilla's constructor (so it holds the real scenario tree). The block is leaked.
pub(super) fn new_manager(vtable: Vtable) -> u32 {
    let block = FakeObject::<class::ZtScenarioMgr>::new().leak_words();
    let this = block.as_ptr() as u32;
    unsafe { CONSTRUCTOR.vanilla()(this as *const u32) };
    match vtable {
        Vtable::Base => {}
        Vtable::CountingEnd => save_to_memory(this, vtable_copy(&[(slot::END, counting_end_scenario as *const () as usize as u32)])),
        Vtable::RealPrepare => save_to_memory(this, vtable_copy(&[(slot::PREPARE, ZTSCENARIOMGR_PREPARE)])),
    }
    this
}

pub(super) fn manager_pair(vtable: Vtable) -> [u32; 2] {
    [new_manager(vtable), new_manager(vtable)]
}

fn path_slot(mgr: u32) -> StringSlot {
    (mgr + mgr_offsets::PATH) as StringSlot
}

pub(super) fn set_path(mgr: u32, bytes: &[u8]) {
    unsafe { string_assign(path_slot(mgr), bytes) };
}

pub(super) fn goal_vector(mgr: u32) -> Vec<u32> {
    let begin = get_from_memory::<u32>(mgr + mgr_offsets::GOALS);
    let end = get_from_memory::<u32>(mgr + mgr_offsets::GOALS + 4);
    (0..end.wrapping_sub(begin) >> 2).map(|index| get_from_memory::<u32>(begin + index * 4)).collect()
}

fn goal_capacity(mgr: u32) -> u32 {
    get_from_memory::<u32>(mgr + mgr_offsets::GOALS + 8).wrapping_sub(get_from_memory::<u32>(mgr + mgr_offsets::GOALS)) >> 2
}

/// The goal's state word.
pub(super) fn goal_state(goal: u32) -> i32 {
    match class_of(goal) {
        Some(Class::Simple) => get_from_memory(goal + simple_offsets::STATE),
        Some(Class::Complex | Class::Chain) => get_from_memory(goal + group_offsets::STATE),
        Some(Class::Timer) => get_from_memory(goal + timer_offsets::STATE),
        _ => -1,
    }
}

fn set_goal_state(goal: u32, state: i32) {
    match class_of(goal) {
        Some(Class::Simple) => save_to_memory(goal + simple_offsets::STATE, state),
        Some(Class::Complex | Class::Chain) => save_to_memory(goal + group_offsets::STATE, state),
        Some(Class::Timer) => save_to_memory(goal + timer_offsets::STATE, state),
        _ => {}
    }
}

/// Goals built by the ported constructors from [`GOAL_CONFIG`]. `sticky_timed_out` is a complete goal that stays at state 3.
pub(super) fn build_goals(config: &LoadedConfig, names: &[&str]) -> Vec<u32> {
    names
        .iter()
        .map(|name| {
            let section = if *name == "sticky_timed_out" { "done" } else { name };
            let goal = construct(true, Build::Simple { skip_rules: false }, config.address(), leak_name(section));
            if *name == "sticky_timed_out" {
                save_to_memory(goal + simple_offsets::STATE, 3i32);
                save_to_memory(goal + simple_offsets::STICKY, 1i32);
            }
            goal
        })
        .collect()
}

/// Puts the manager in a clean state: goals deleted, config released, path emptied, state "none".
pub(super) fn reset(mgr: u32) {
    unsafe { abort_scenario(mgr) };
    save_to_memory(mgr + mgr_offsets::TICK, 0u32);
}

/// Pointer-independent lines about a manager's own words and its goals.
pub(super) fn observe(mgr: u32) -> Vec<String> {
    use mgr_offsets::*;
    let mut lines = vec![
        format!("state {:#x}", get_from_memory::<u32>(mgr + STATE)),
        format!("tick {}", get_from_memory::<u32>(mgr + TICK)),
        format!("path {:?}", String::from_utf8_lossy(&object_bytes(mgr + PATH))),
        format!("tree count {}", get_from_memory::<u32>(mgr + TREE_COUNT)),
        format!("config count {}", get_from_memory::<u32>(mgr + CONFIG_COUNT)),
    ];
    let goals = goal_vector(mgr);
    lines.push(format!("goals {} capacity {}", goals.len(), goal_capacity(mgr)));
    for (index, goal) in goals.into_iter().enumerate() {
        if goal == 0 {
            lines.push(format!("goal {index}: null"));
            continue;
        }
        // A simple goal's config and section words point into the manager's own config, and a timer's display word is never written.
        let pointer_dependent = |line: &str| line.contains("+0x4 = ") || line.contains("+0x8 = ") || line.contains(".display word");
        lines.extend(described(goal).into_iter().filter(|line| !pointer_dependent(line)).map(|line| format!("goal {index} {line}")));
    }
    lines
}

fn text(pointer: *const u8) -> String {
    if pointer.is_null() { "(null)".to_string() } else { String::from_utf8_lossy(&c_string_bytes(pointer as u32)).into_owned() }
}

/// What the config-reading getters answer.
fn getters(mgr: u32) -> Vec<String> {
    unsafe {
        vec![
            format!("crowd ambients {}", text(GET_CROWD_AMBIENTS_NAME.hooked()(mgr as i32))),
            format!("world ambients {}", text(GET_WORLD_AMBIENTS_NAME.hooked()(mgr as i32))),
            format!("crowd config {}", text(GET_CROWD_CONFIG_NAME.hooked()(mgr as i32))),
            format!("world config {}", text(GET_WORLD_CONFIG_NAME.hooked()(mgr as i32))),
            format!("expansion {}", GET_EXPANSION_ID.hooked()(mgr as *const u32)),
        ]
    }
}

pub(super) fn compare(label: &str, real: &[String], port: &[String], failures: &mut Vec<String>) {
    super::ztscenariogoals::compare(label, real, port, failures);
}

pub(super) fn tree_paths(mgr: u32) -> Vec<Vec<u8>> {
    tree_nodes(mgr).into_iter().map(|node| object_bytes(node + node_offsets::PATH)).collect()
}

/// A string object as its text, capacity and terminator.
fn string_line(string: u32) -> String {
    let capacity = get_from_memory::<u32>(string + 8).wrapping_sub(get_from_memory(string));
    let terminator = get_from_memory::<u8>(get_from_memory::<u32>(string + 4));
    format!("{:?}/{capacity}/{terminator}", String::from_utf8_lossy(&object_bytes(string)))
}

/// The scenario tree under `node` in preorder, so both the shape and every node's content are compared.
fn scenario_subtree(node: u32, parent: u32, lines: &mut Vec<String>) {
    if node == 0 {
        lines.push("-".to_string());
        return;
    }
    let locks_begin = get_from_memory::<u32>(node + node_offsets::LOCKS);
    let locks_end = get_from_memory::<u32>(node + node_offsets::LOCKS + 4);
    let locks_capacity = get_from_memory::<u32>(node + node_offsets::LOCKS + 8).wrapping_sub(locks_begin) / 12;
    let locks: Vec<String> = (locks_begin..locks_end).step_by(12).map(string_line).collect();
    lines.push(format!(
        "{} colour {} parent {} id {} icon {} path {} key {} locks {locks:?} capacity {locks_capacity}",
        string_line(node + node_offsets::NAME),
        get_from_memory::<u8>(node),
        get_from_memory::<u32>(node + node_offsets::PARENT) == parent,
        get_from_memory::<i32>(node + node_offsets::ID),
        string_line(node + node_offsets::ICON),
        string_line(node + node_offsets::PATH),
        string_line(node + node_offsets::KEY),
    ));
    scenario_subtree(get_from_memory(node + node_offsets::LEFT), node, lines);
    scenario_subtree(get_from_memory(node + node_offsets::RIGHT), node, lines);
}

/// Every byte of a just-constructed manager, its pointers replaced by what they point at. The scenario tree's comparator
/// byte at `+0x10` is left out: vanilla copies uninitialised stack into it.
fn constructed_manager(mgr: u32) -> Vec<String> {
    use mgr_offsets::*;
    let bytes = |from: u32, to: u32| (from..to).map(|offset| get_from_memory::<u8>(mgr + offset)).collect::<Vec<_>>();
    let head = get_from_memory::<u32>(mgr + TREE_HEAD);
    let nodes = tree_nodes(mgr);
    let config_head = get_from_memory::<u32>(mgr + CONFIG);
    let mut lines = vec![
        format!("vtable {:#x}", get_from_memory::<u32>(mgr).wrapping_sub(module_address(0))),
        format!("bytes 4..8 {:x?}, 0x11..0x14 {:x?}, 0x21..0x24 {:x?}, 0x40.. {:x?}", bytes(4, 8), bytes(0x11, 0x14), bytes(0x21, 0x24), bytes(0x40, 0x4c)),
        format!(
            "tree head colour {} leftmost {} rightmost {} count {}",
            get_from_memory::<u8>(head),
            get_from_memory::<u32>(head + node_offsets::LEFT) == nodes.first().copied().unwrap_or(head),
            get_from_memory::<u32>(head + node_offsets::RIGHT) == nodes.last().copied().unwrap_or(head),
            get_from_memory::<u32>(mgr + TREE_COUNT)
        ),
        format!("tick {} state {}", get_from_memory::<u32>(mgr + TICK), get_from_memory::<u32>(mgr + STATE)),
        format!(
            "config head empty {} count {} comparator is top byte {}",
            get_from_memory::<u32>(config_head + 4) == 0 && get_from_memory::<u32>(config_head + 8) == config_head,
            get_from_memory::<u32>(mgr + CONFIG_COUNT),
            get_from_memory::<u8>(mgr + CONFIG + 8) == ((mgr + CONFIG) >> 24) as u8
        ),
        format!("path {}", string_line(mgr + PATH)),
        format!("goals {:x?}", bytes(GOALS, GOALS + 12)),
    ];
    scenario_subtree(get_from_memory(head + node_offsets::PARENT), head, &mut lines);
    lines
}

/// BFSCENARIOMGR_CONSTRUCTOR_REAL_VS_PORT: the constructor over a poisoned block, with every installed scenario plus
/// synthetic files that reach each branch: blocks listed twice and three times (the `locks` vector is reallocated, shrunk in
/// place and grown in place), a block with no `name`, installed and missing expansions, and a file name over the limit.
pub(crate) fn run_bfscenariomgr_constructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_CONSTRUCTOR_REAL_VS_PORT";
    let _files = [
        SyntheticConfig::at_path(
            "scenar_a.cfg",
            "[openzt_dup]\nname=501\nicon=ui/openzt/a_long_icon_path\nscenario=scenario/openzt/first.scn\nunlocks=openzt_first_key\n\
             locks=one\nlocks=a_lock_name_well_over_eight\nlocks=three\n\
             [openzt_noname]\nscenario=s.scn\n\
             [openzt_nothing]\nother=1\n\
             [openzt_skipped]\nname=502\nexpansion=65536\nlocks=never\n\
             [openzt_vanilla]\nname=503\nexpansion=0\n",
        ),
        SyntheticConfig::at_path("scenar_b.cfg", "[openzt_dup]\nname=504\nicon=b\nunlocks=a_much_longer_key_than_the_first_one_had\nlocks=only\n"),
        SyntheticConfig::at_path("scenar_c.cfg", "[openzt_dup]\nname=505\nscenario=c.scn\nlocks=four\nlocks=five\n"),
        SyntheticConfig::at_path("scenar_long.cfg", "[openzt_long_file_name]\nname=506\n"),
    ];

    let block_bytes = (MANAGER_WORDS * 4) as u32;
    let construct = |port: bool| {
        let mgr = unsafe { OPERATOR_NEW.original()(block_bytes) } as u32;
        unsafe { std::ptr::write_bytes(mgr as *mut u8, 0xa5, block_bytes as usize) };
        let before = freelist_lengths();
        let returned = if port {
            unsafe { CONSTRUCTOR.hooked()(mgr as *const u32) as u32 }
        } else {
            with_ports_off(&["ztscenario::manager", "::bfconfigfile", "::std_trees", "::std_vectors", "::std_containers"], || unsafe {
                CONSTRUCTOR.vanilla()(mgr as *const u32) as u32
            })
        };
        let growth = freelist_growth(before, freelist_lengths());
        let lines = constructed_manager(mgr);
        unsafe { DESTRUCTOR_0.hooked()(mgr as *const u32) };
        unsafe { OPERATOR_DELETE.original()(mgr) };
        (returned == mgr, growth, lines)
    };

    // A first construction fills the freelists, so that none is refilled while the compared runs allocate.
    construct(false);
    let (real, port) = (construct(false), construct(true));

    let mut failures = Vec::new();
    if !real.0 || !port.0 {
        failures.push(format!("returned this: real {}, port {}", real.0, port.0));
    }
    if real.1 != port.1 {
        failures.push(format!("freelists grew by {:?} for real and {:?} for port", real.1, port.1));
    }
    compare("constructed manager", &real.2, &port.2, &mut failures);
    // The synthetic entries, so that the comparison cannot pass with them unread.
    for expected in ["\"openzt_dup\"/", "\"openzt_noname\"/", "\"openzt_nothing\"/", "\"openzt_vanilla\"/", "id 505", "four", "capacity 3"] {
        if !real.2.iter().any(|line| line.contains(expected)) {
            failures.push(format!("vanilla's tree has no {expected}"));
        }
    }
    for unexpected in ["openzt_skipped", "openzt_long_file_name"] {
        if real.2.iter().any(|line| line.contains(unexpected)) {
            failures.push(format!("vanilla's tree lists {unexpected}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// BFSCENARIOMGR_DETOURS_ENABLED: the manager detours are installed.
pub(crate) fn run_bfscenariomgr_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures: Vec<String> = status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 24 {
        failures.push(format!("expected 24 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// BFSCENARIOMGR_STATE_REAL_VS_PORT: `begin`/`prepare`/`resume` over odd state words (the `EAX` they leave is compared in
/// full), `addGoal` growth and null handling, `abortScenario`, which deletes the goals and empties the path.
pub(crate) fn run_bfscenariomgr_state_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_STATE_REAL_VS_PORT";
    let config = match LoadedConfig::new(GOAL_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();

    for state in [0u32, 1, 2, 3, 4, 0x105, 0x8000_0000] {
        for which in ["begin", "prepare", "resume"] {
            let mut outcomes = Vec::new();
            for (index, (port, _)) in poles().into_iter().enumerate() {
                let mgr = mgrs[index];
                save_to_memory(mgr + mgr_offsets::STATE, state);
                let ret = with_manager(port, || unsafe {
                    match which {
                        "begin" => BEGIN_SCENARIO.hooked()(mgr as *const u32, -1) as i32,
                        "prepare" => PREPARE_SCENARIO.hooked()(mgr as *const u32),
                        _ => RESUME_SCENARIO.hooked()(mgr as *const u32),
                    }
                });
                outcomes.push((ret, get_from_memory::<u32>(mgr + mgr_offsets::STATE)));
            }
            if outcomes[0] != outcomes[1] {
                failures.push(format!("{which}(state {state:#x}): real {:?} vs port {:?}", outcomes[0], outcomes[1]));
            }
        }
    }

    // addGoal: nine goals with a null in the middle, so the vector grows past 1, 2, 4 and 8.
    let mut growth = Vec::new();
    for (index, (port, _)) in poles().into_iter().enumerate() {
        let mgr = mgrs[index];
        reset(mgr);
        let goals = build_goals(&config, &["done"; 9]);
        let mut trace = Vec::new();
        for (position, goal) in goals.iter().enumerate() {
            let goal = if position == 4 { 0 } else { *goal };
            with_manager(port, || unsafe { ADD_GOAL.hooked()(mgr as *const u32, goal as *const std::ffi::c_void) });
            trace.push(format!("after {position}: {} goals, capacity {}", goal_vector(mgr).len(), goal_capacity(mgr)));
        }
        let kept: Vec<usize> = goal_vector(mgr).into_iter().map(|goal| goals.iter().position(|candidate| *candidate == goal).unwrap_or(usize::MAX)).collect();
        trace.push(format!("entries {kept:?}"));
        growth.push(trace);
        // The goal that was never added is still ours to free.
        destroy(true, goals[4], 1);
        reset(mgr);
    }
    compare("addGoal", &growth[0], &growth[1], &mut failures);
    if growth[1].len() < 9 || !growth[1].iter().any(|line| line.contains("capacity 8")) {
        failures.push(format!("addGoal never grew to capacity 8: {:?}", growth[1]));
    }

    // abortScenario: goals deleted through their destructors, config released, path emptied.
    let mut aborts = Vec::new();
    for (index, (port, _)) in poles().into_iter().enumerate() {
        let mgr = mgrs[index];
        for (state, path) in [(0u32, &b"scenario/x/x.scn"[..]), (1, b""), (4, b"abc"), (0x105, b"a longer path than the first eight bytes")] {
            reset(mgr);
            set_path(mgr, path);
            save_to_memory(mgr + mgr_offsets::STATE, state);
            for goal in build_goals(&config, &["done", "pending", "fail"]) {
                unsafe { add_goal(mgr, goal) };
            }
            with_manager(port, || unsafe { ABORT_SCENARIO.hooked()(mgr as *const u32) });
            aborts.push((index, state, observe(mgr)));
        }
    }
    let (real, port): (Vec<_>, Vec<_>) = aborts.into_iter().partition(|(index, ..)| *index == 0);
    for (real, port) in real.iter().zip(&port) {
        compare(&format!("abortScenario(state {})", real.1), &real.2, &port.2, &mut failures);
        if real.2.iter().any(|line| line.starts_with("goals") && !line.starts_with("goals 0")) {
            failures.push(format!("abortScenario(state {}) left goals behind: {:?}", real.1, real.2));
        }
    }

    // clearGoals on its own, over a vector with a null entry.
    let mut cleared = Vec::new();
    for (index, (port, _)) in poles().into_iter().enumerate() {
        let mgr = mgrs[index];
        reset(mgr);
        let goals = build_goals(&config, &["done", "pending", "fail"]);
        for goal in &goals {
            unsafe { add_goal(mgr, *goal) };
        }
        destroy(true, goals[1], 1);
        save_to_memory(get_from_memory::<u32>(mgr + mgr_offsets::GOALS) + 4, 0u32);
        with_manager(port, || unsafe { CLEAR_GOALS.hooked()(mgr as *const u32) });
        cleared.push(observe(mgr));
    }
    compare("clearGoals", &cleared[0], &cleared[1], &mut failures);
    finish_test(test_name, failures, failure_log)
}

/// BFSCENARIOMGR_UPDATE_REAL_VS_PORT: the tick over states, accumulated times either side of 1500 ms and goal outcomes (all
/// complete, pending, failed, timed out), comparing the tick word, the state, every goal's state and how often `endScenario`
/// was called.
pub(crate) fn run_bfscenariomgr_update_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_UPDATE_REAL_VS_PORT";
    let config = match LoadedConfig::new(GOAL_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mgrs = manager_pair(Vtable::CountingEnd);
    let mut failures = Vec::new();
    let kinds: [&[&str]; 7] =
        [&[], &["done"], &["done", "done"], &["done", "pending"], &["pending", "fail", "done"], &["fail", "pending"], &["sticky_timed_out", "done"]];
    let (mut ended, mut not_ended) = (0, 0);
    for names in kinds {
        for state in [0u32, 1, 4] {
            for tick in [0u32, 1000, 1499] {
                for delta in [0u32, 1, 500, 1500, 1600] {
                    let mut outcomes = Vec::new();
                    for (index, (port, _)) in poles().into_iter().enumerate() {
                        let mgr = mgrs[index];
                        reset(mgr);
                        for goal in build_goals(&config, names) {
                            unsafe { add_goal(mgr, goal) };
                        }
                        save_to_memory(mgr + mgr_offsets::STATE, state);
                        save_to_memory(mgr + mgr_offsets::TICK, tick);
                        END_CALLS.store(0, Ordering::SeqCst);
                        with_manager(port, || unsafe { UPDATE.hooked()(mgr as *const u32, delta) });
                        let states: Vec<i32> = goal_vector(mgr).into_iter().map(goal_state).collect();
                        outcomes.push((get_from_memory::<u32>(mgr + mgr_offsets::TICK), get_from_memory::<u32>(mgr + mgr_offsets::STATE), END_CALLS.load(Ordering::SeqCst), states));
                    }
                    if outcomes[0] != outcomes[1] {
                        failures.push(format!("update({names:?}, state {state}, tick {tick}, delta {delta}): real {:?} vs port {:?}", outcomes[0], outcomes[1]));
                    } else if outcomes[1].2 > 0 {
                        ended += 1;
                    } else {
                        not_ended += 1;
                    }
                }
            }
        }
    }
    if ended < 20 || not_ended < 20 {
        failures.push(format!("update reached endScenario {ended} times and not {not_ended} times; one arm is untested"));
    }
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}

/// BFSCENARIOMGR_END_SCENARIO_REAL_VS_PORT: `endScenario` over every scenario path in the tree (so each tree entry is the match
/// once), goal outcomes, stored progress and the running state; the `sGetKey`/`sSetKey` calls are recorded.
pub(crate) fn run_bfscenariomgr_end_scenario_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_END_SCENARIO_REAL_VS_PORT";
    let config = match LoadedConfig::new(GOAL_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();
    let mut paths = tree_paths(mgrs[0]);
    if paths.is_empty() {
        return finish_test(test_name, vec!["the scenario tree is empty".to_string()], failure_log);
    }
    paths.push(Vec::new());
    paths.push(b"scenario/none/none.scn".to_vec());
    let (mut sets, mut gets_only) = (0, 0);
    for (path_index, path) in paths.iter().enumerate() {
        let results: &[i32] = if path_index < 3 { &[0, 1, 2, 3, 4] } else { &[0, 3] };
        for names in [&["done"][..], &["pending"], &["done", "fail"], &["done", "sticky_timed_out"]] {
            for &get_result in results {
                let states: &[u32] = if path_index == 0 { &[0, 1, 2, 4, 0x105] } else { &[0] };
                for &state in states {
                    let mut outcomes = Vec::new();
                    for (index, (port, _)) in poles().into_iter().enumerate() {
                        let mgr = mgrs[index];
                        reset(mgr);
                        set_path(mgr, path);
                        for goal in build_goals(&config, names) {
                            unsafe { add_goal(mgr, goal) };
                        }
                        save_to_memory(mgr + mgr_offsets::STATE, state);
                        scenario_key_recorder::begin_capture(get_result);
                        let ret = with_manager(port, || unsafe { END_SCENARIO.hooked()(mgr as *const u32) });
                        let events = scenario_key_recorder::end_capture();
                        let expected_ret = state == 0;
                        if ret != expected_ret {
                            failures.push(format!("endScenario({} pole, state {state}) returned {ret}, expected {expected_ret}", poles()[index].1));
                        }
                        let states: Vec<i32> = goal_vector(mgr).into_iter().map(goal_state).collect();
                        outcomes.push((get_from_memory::<u32>(mgr + mgr_offsets::STATE), states, events));
                    }
                    if outcomes[0] != outcomes[1] {
                        failures.push(format!(
                            "endScenario(path #{path_index}, goals {names:?}, sGetKey {get_result}, state {state}): real {:?} vs port {:?}",
                            outcomes[0], outcomes[1]
                        ));
                    } else if outcomes[1].2.iter().any(|event| event.starts_with("set")) {
                        sets += 1;
                    } else if !outcomes[1].2.is_empty() {
                        gets_only += 1;
                    }
                }
            }
        }
    }
    if sets == 0 || gets_only == 0 {
        failures.push(format!("endScenario recorded {sets} progress writes and {gets_only} reads without a write; one arm is untested"));
    }
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}

/// BFSCENARIOMGR_UNLOCK_ALL_REAL_VS_PORT: `unlockAllScenarios` writes key 0 for every scenario in the tree, in tree order.
pub(crate) fn run_bfscenariomgr_unlock_all_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_UNLOCK_ALL_REAL_VS_PORT";
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();
    let mut recorded = Vec::new();
    for (index, (port, _)) in poles().into_iter().enumerate() {
        scenario_key_recorder::begin_capture(3);
        with_manager(port, || unsafe { UNLOCK_ALL_SCENARIOS.hooked()(mgrs[index] as i32) });
        recorded.push(scenario_key_recorder::end_capture());
    }
    compare("unlockAllScenarios", &recorded[0], &recorded[1], &mut failures);
    let nodes = tree_nodes(mgrs[0]).len();
    if recorded[1].len() != nodes || nodes == 0 || recorded[1].iter().any(|event| !event.ends_with(" 0")) {
        failures.push(format!("unlockAllScenarios recorded {} events for {nodes} tree nodes: {:?}", recorded[1].len(), recorded[1]));
    }
    finish_test(test_name, failures, failure_log)
}

/// BFSCENARIOMGR_LOAD_SCENARIO_REAL_VS_PORT: `loadScenario(path)` over every scenario in the tree, a missing file and an empty
/// path; `loadScenario(index)` over every index and past the end; and the config getters after each load and on a released config.
pub(crate) fn run_bfscenariomgr_load_scenario_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_LOAD_SCENARIO_REAL_VS_PORT";
    let mgrs = manager_pair(Vtable::Base);
    let mut failures = Vec::new();
    let mut paths = tree_paths(mgrs[0]);
    let scenarios = paths.len();
    if scenarios == 0 {
        return finish_test(test_name, vec!["the scenario tree is empty".to_string()], failure_log);
    }
    paths.push(b"scenario/nonexistent/none.scn".to_vec());
    paths.push(Vec::new());
    let flag = module_address(LOAD_FAILED_FLAG_RVA);

    let mut loaded = 0;
    for (case, path) in paths.iter().enumerate() {
        let cpath = CString::new(path.clone()).expect("scenario paths hold no NUL");
        let mut outcomes = Vec::new();
        for (index, (port, _)) in poles().into_iter().enumerate() {
            let mgr = mgrs[index];
            reset(mgr);
            save_to_memory(flag, 0u32);
            let ret = with_manager(port, || unsafe { LOAD_SCENARIO_0.hooked()(mgr as *const u32, cpath.as_ptr()) });
            let mut lines = vec![format!("returned {ret}"), format!("failure flag {}", get_from_memory::<u32>(flag))];
            lines.extend(observe(mgr));
            lines.extend(with_manager(port, || getters(mgr)));
            outcomes.push(lines);
        }
        if outcomes[1][0] == "returned true" {
            loaded += 1;
        }
        compare(&format!("loadScenario(path #{case} {:?})", String::from_utf8_lossy(path)), &outcomes[0], &outcomes[1], &mut failures);
    }
    if loaded < 5 {
        failures.push(format!("only {loaded} of {scenarios} scenarios loaded"));
    }

    for index_arg in (0..=scenarios as u32 + 1).chain([u32::MAX]) {
        let mut outcomes = Vec::new();
        for (index, (port, _)) in poles().into_iter().enumerate() {
            let mgr = mgrs[index];
            reset(mgr);
            let ret = with_manager(port, || unsafe { LOAD_SCENARIO_1.hooked()(mgr as *const u32, index_arg) });
            let mut lines = vec![format!("returned {ret}")];
            lines.extend(observe(mgr));
            outcomes.push(lines);
        }
        compare(&format!("loadScenario(index {index_arg})"), &outcomes[0], &outcomes[1], &mut failures);
    }

    // A manager whose config has been released answers the defaults.
    let mut defaults = Vec::new();
    for (index, (port, _)) in poles().into_iter().enumerate() {
        reset(mgrs[index]);
        defaults.push(with_manager(port, || getters(mgrs[index])));
    }
    compare("getters on a released config", &defaults[0], &defaults[1], &mut failures);
    for mgr in mgrs {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}

fn temp_path() -> std::path::PathBuf {
    std::env::temp_dir().join("openzt_scenario_manager_test.bin")
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|chunk| u32::from_le_bytes(chunk.try_into().expect("four bytes"))).collect()
}

/// Loads `mgr` from a real file holding `bytes` (the goals ask the CRT where the file position is, which `io_redirect` cannot
/// answer), and returns `load`'s result.
fn load_from_bytes(mgr: u32, bytes: &[u8], version: u32, port: bool) -> Result<bool, String> {
    std::fs::write(temp_path(), bytes).map_err(|e| e.to_string())?;
    let path = CString::new(temp_path().to_string_lossy().into_owned()).map_err(|e| e.to_string())?;
    let file = unsafe { FOPEN.original()(path.as_ptr() as u32, c"rb".as_ptr()) };
    if file.is_null() {
        return Err("fopen failed".to_string());
    }
    scenario_dialog_recorder::begin_capture();
    display_message_recorder::begin_capture();
    let result = with_manager(port, || unsafe { LOAD.hooked()(mgr as *const u32, file, version) });
    let messages = display_message_recorder::end_capture();
    let dialogs = scenario_dialog_recorder::end_capture();
    unsafe { FCLOSE.original()(file) };
    if !messages.is_empty() || !dialogs.is_empty() {
        return Err(format!("loading showed {} messages and {} dialogs", messages.len(), dialogs.len()));
    }
    Ok(result)
}

/// Saves `mgr` through `io_redirect`.
fn capture_save(mgr: u32, port: bool) -> (Vec<u8>, bool) {
    io_redirect::begin_capture();
    let ok = with_manager(port, || unsafe { SAVE.hooked()(mgr as *const u32, std::ptr::null()) });
    (io_redirect::end_capture(), ok)
}

/// BFSCENARIOMGR_SAVE_LOAD_REAL_VS_PORT: for real scenarios loaded with `ZTScenarioMgr`'s own `prepareScenario` (so the manager
/// holds the scenario's goals), the bytes `save` writes in both poles, then `load` of those bytes and of variations (old layout,
/// empty, truncated, a saved goal more or fewer than the manager has, a bad path, a running manager) into fresh managers.
pub(crate) fn run_bfscenariomgr_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_SAVE_LOAD_REAL_VS_PORT";
    let source = new_manager(Vtable::RealPrepare);
    let targets = manager_pair(Vtable::RealPrepare);
    let mut failures = Vec::new();

    // A manager with no scenario saves one zero word.
    reset(source);
    let (empty_real, _) = capture_save(source, false);
    let (empty_port, _) = capture_save(source, true);
    if empty_real != empty_port || empty_port != vec![0u8; 4] {
        failures.push(format!("save of an empty manager: real {empty_real:?} vs port {empty_port:?}, expected one zero word"));
    }

    for scenario in ["scenario/scn36/scn36.scn", "scenario/scn19/scn19.scn", "freeform/beach.scn"] {
        let cpath = CString::new(scenario).expect("path");
        reset(source);
        if !unsafe { load_scenario_path(source, cpath.as_ptr() as u32) } {
            failures.push(format!("{scenario}: could not be loaded into the source manager"));
            continue;
        }
        resume_scenario(source);
        let goals = goal_vector(source);
        if goals.len() < 2 {
            failures.push(format!("{scenario}: loading built only {} goals", goals.len()));
            continue;
        }
        for (position, goal) in goals.iter().enumerate() {
            set_goal_state(*goal, (position % 4) as i32);
        }

        let (real_bytes, real_ok) = capture_save(source, false);
        let (port_bytes, port_ok) = capture_save(source, true);
        if real_bytes != port_bytes || real_ok != port_ok {
            failures.push(format!("{scenario}: save wrote {} bytes (ok {real_ok}) for real and {} (ok {port_ok}) for port; first words {:?} vs {:?}", real_bytes.len(), port_bytes.len(), &words(&real_bytes)[..real_bytes.len().min(16) / 4], &words(&port_bytes)[..port_bytes.len().min(16) / 4]));
            continue;
        }
        let saved = words(&port_bytes);
        if saved.len() < 3 || port_bytes.len() < 12 + saved[1] as usize {
            failures.push(format!("{scenario}: save wrote only {} bytes", port_bytes.len()));
            continue;
        }
        if saved.first().copied() != Some(port_bytes.len() as u32 - 4) {
            failures.push(format!("{scenario}: the first word {:?} is not the byte count after it ({})", saved.first(), port_bytes.len() - 4));
        }
        let path_length = saved[1] as usize;
        let path_bytes = port_bytes[8..8 + path_length].to_vec();
        // The path is not a whole number of words, so the goal byte count is found by offset.
        let goal_word_offset = 8 + path_length;
        let goal_bytes = u32::from_le_bytes(port_bytes[goal_word_offset..goal_word_offset + 4].try_into().expect("word"));
        if goal_word_offset + 4 + goal_bytes as usize != port_bytes.len() {
            failures.push(format!("{scenario}: goal bytes {goal_bytes} do not end the save"));
        }

        let mut extra = port_bytes.clone();
        extra[0..4].copy_from_slice(&(port_bytes.len() as u32 - 4 + 8).to_le_bytes());
        extra[goal_word_offset..goal_word_offset + 4].copy_from_slice(&(goal_bytes + 8).to_le_bytes());
        extra.extend_from_slice(&[2, 0, 0, 0, 3, 0, 0, 0]);
        let mut fewer = port_bytes[..port_bytes.len() - 8].to_vec();
        fewer[0..4].copy_from_slice(&(port_bytes.len() as u32 - 4 - 8).to_le_bytes());
        fewer[goal_word_offset..goal_word_offset + 4].copy_from_slice(&(goal_bytes - 8).to_le_bytes());
        let mut bad_path = port_bytes.clone();
        bad_path[8..8 + path_length.min(4)].copy_from_slice(&b"nope"[..path_length.min(4)]);
        let mut old_layout = (path_bytes.len() as u32).to_le_bytes().to_vec();
        old_layout.extend_from_slice(&path_bytes);

        let variants: Vec<(&str, Vec<u8>, u32, Option<u32>)> = vec![
            ("whole", port_bytes.clone(), SAVE_VERSION, None),
            ("version 0x33", port_bytes.clone(), 0x33, None),
            ("old layout", old_layout, OLD_SAVE_VERSION, None),
            ("empty save", vec![0, 0, 0, 0], SAVE_VERSION, None),
            ("truncated", port_bytes[..port_bytes.len() - 6].to_vec(), SAVE_VERSION, None),
            ("cut inside the path", port_bytes[..8 + path_length / 2].to_vec(), SAVE_VERSION, None),
            ("cut after the size", port_bytes[..4].to_vec(), SAVE_VERSION, None),
            ("an extra saved goal", extra, SAVE_VERSION, None),
            ("a missing saved goal", fewer, SAVE_VERSION, None),
            ("a bad path", bad_path, SAVE_VERSION, None),
            ("no bytes", Vec::new(), SAVE_VERSION, None),
            ("a running manager", port_bytes.clone(), SAVE_VERSION, Some(0)),
            ("a running manager and an empty save", vec![0, 0, 0, 0], SAVE_VERSION, Some(0)),
        ];
        for (label, bytes, version, forced_state) in variants {
            let mut outcomes = Vec::new();
            for (index, (port, _)) in poles().into_iter().enumerate() {
                let target = targets[index];
                reset(target);
                if let Some(state) = forced_state {
                    save_to_memory(target + mgr_offsets::STATE, state);
                }
                let result = match load_from_bytes(target, &bytes, version, port) {
                    Ok(result) => result,
                    Err(e) => {
                        failures.push(format!("{scenario} load {label}: {e}"));
                        false
                    }
                };
                let mut lines = vec![format!("returned {result}")];
                lines.extend(observe(target));
                outcomes.push(lines);
            }
            compare(&format!("{scenario} load {label}"), &outcomes[0], &outcomes[1], &mut failures);
        }

        // A round trip through the port's own save and load comes back unchanged.
        reset(targets[1]);
        if !matches!(load_from_bytes(targets[1], &port_bytes, SAVE_VERSION, true), Ok(true)) {
            failures.push(format!("{scenario}: the port could not load its own save"));
        } else {
            let (again, _) = capture_save(targets[1], true);
            if again != port_bytes {
                failures.push(format!("{scenario}: save after load differs from the saved bytes ({} vs {} bytes)", again.len(), port_bytes.len()));
            }
        }
    }
    for mgr in [source, targets[0], targets[1]] {
        reset(mgr);
    }
    finish_test(test_name, failures, failure_log)
}

/// The length of each of vanilla's small-object freelists (sizes up to `0x80`, one list per 8 bytes).
pub(super) fn freelist_lengths() -> [usize; 16] {
    let table = module_address(FREELIST_TABLE_RVA);
    let mut lengths = [0usize; 16];
    for (bucket, length) in lengths.iter_mut().enumerate() {
        let mut node = get_from_memory::<u32>(table + bucket as u32 * 4);
        while node != 0 && *length < 2_000_000 {
            *length += 1;
            node = get_from_memory::<u32>(node);
        }
    }
    lengths
}

pub(super) fn freelist_growth(before: [usize; 16], after: [usize; 16]) -> Vec<i64> {
    before.iter().zip(after.iter()).map(|(b, a)| *a as i64 - *b as i64).collect()
}

/// BFSCENARIOMGR_DESTRUCTOR_REAL_VS_PORT: both destructors on managers holding the real scenario tree, with and without a loaded
/// scenario and goals. The tree, the config and the goal vector are freed through vanilla's pool, so what each pole leaves in every size
/// class's freelist is compared; then a manager the port loaded (a Rust-owned path buffer) is destroyed and the buffer comes back.
pub(crate) fn run_bfscenariomgr_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_DESTRUCTOR_REAL_VS_PORT";
    let config = match LoadedConfig::new(GOAL_CONFIG) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mut failures = Vec::new();
    let scenario = CString::new("scenario/scn36/scn36.scn").expect("path");

    // (label, load a scenario with vanilla, add goals, flags for the deleting destructor)
    for (label, load, goals, flags) in [("bare", false, false, None), ("loaded", true, false, None), ("loaded with goals", true, true, None), ("deleting, flag 0", true, true, Some(0u8)), ("deleting, flag 1", false, true, Some(1u8))] {
        let mut growth = Vec::new();
        let mut returned = Vec::new();
        for (port, _) in poles() {
            let mgr = if flags == Some(1) {
                let block = unsafe { OPERATOR_NEW.hooked()((MANAGER_WORDS * 4) as u32) } as u32;
                unsafe { std::ptr::write_bytes(block as *mut u8, 0, MANAGER_WORDS * 4) };
                unsafe { CONSTRUCTOR.vanilla()(block as *const u32) };
                block
            } else {
                new_manager(Vtable::Base)
            };
            if load {
                // Both poles load with vanilla, so both paths are vanilla-owned buffers.
                with_manager(false, || unsafe { LOAD_SCENARIO_0.hooked()(mgr as *const u32, scenario.as_ptr()) });
            }
            if goals {
                for goal in build_goals(&config, &["done", "pending"]) {
                    unsafe { add_goal(mgr, goal) };
                }
            }
            let head = get_from_memory::<u32>(mgr + mgr_offsets::TREE_HEAD);
            let before = freelist_lengths();
            let ret = with_manager(port, || unsafe {
                match flags {
                    Some(flags) => DESTRUCTOR_1.hooked()(mgr as *const u32, flags),
                    None => DESTRUCTOR_0.hooked()(mgr as *const u32),
                }
            });
            let after = freelist_lengths();
            growth.push(freelist_growth(before, after));
            // A block that was just deleted may already hold the allocator's own words, so only a surviving manager is read back.
            let deleted = flags == Some(1);
            let vtable = if deleted { BFMGR_VTABLE_RVA } else { get_from_memory::<u32>(mgr).wrapping_sub(module_address(0)) };
            let expected_ret = if flags.is_some() { mgr } else { head };
            returned.push((ret as u32 == expected_ret, vtable, if deleted { 0 } else { get_from_memory::<u32>(mgr + mgr_offsets::STATE) }));
        }
        if growth[0] != growth[1] {
            failures.push(format!("{label}: freelists grew by {:?} for real and {:?} for port", growth[0], growth[1]));
        }
        if returned[0] != returned[1] || !returned[1].0 {
            failures.push(format!("{label}: returned/vtable/state {:?} for real vs {:?} for port", returned[0], returned[1]));
        }
        if returned[1].1 != BFMGR_VTABLE_RVA {
            failures.push(format!("{label}: the port left vtable rva {:#x}, expected BFMgr's {BFMGR_VTABLE_RVA:#x}", returned[1].1));
        }
        if growth[1].iter().all(|growth| *growth == 0) {
            failures.push(format!("{label}: nothing reached the freelists"));
        }
    }

    // A manager loaded by the port holds a Rust-owned path buffer; destroying it releases that buffer.
    let baseline = owned_strings::tracked_count();
    let mgr = new_manager(Vtable::Base);
    let loaded = with_manager(true, || unsafe { LOAD_SCENARIO_0.hooked()(mgr as *const u32, scenario.as_ptr()) });
    let holds_buffer = owned_strings::tracked_count() > baseline;
    for goal in build_goals(&config, &["done"]) {
        unsafe { add_goal(mgr, goal) };
    }
    with_manager(true, || unsafe { DESTRUCTOR_0.hooked()(mgr as *const u32) });
    if !loaded || !holds_buffer || owned_strings::tracked_count() != baseline {
        failures.push(format!("port-loaded manager: loaded {loaded}, held a buffer {holds_buffer}, tracked {} vs baseline {baseline} afterwards", owned_strings::tracked_count()));
    }
    finish_test(test_name, failures, failure_log)
}

fn is_any_ztscenario_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario")
}

/// Switches every `ztscenario` detour off until dropped, so the full vanilla scenario engine runs end to end.
struct VanillaScenario;

impl VanillaScenario {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_any_ztscenario_detour);
        VanillaScenario
    }
}

impl Drop for VanillaScenario {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_any_ztscenario_detour);
    }
}

fn with_all_ztscenario<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaScenario::new);
    body()
}

struct MemoryGuard {
    address: u32,
    saved: Vec<u8>,
}

impl MemoryGuard {
    fn new(address: u32, length: usize) -> Self {
        let mut saved = vec![0u8; length];
        unsafe { std::ptr::copy_nonoverlapping(address as *const u8, saved.as_mut_ptr(), length) };
        Self { address, saved }
    }

    fn snapshot(&self) -> Vec<u8> {
        let mut bytes = vec![0u8; self.saved.len()];
        unsafe { std::ptr::copy_nonoverlapping(self.address as *const u8, bytes.as_mut_ptr(), bytes.len()) };
        bytes
    }

    fn restore(&self) {
        unsafe { std::ptr::copy_nonoverlapping(self.saved.as_ptr(), self.address as *mut u8, self.saved.len()) };
    }
}

impl Drop for MemoryGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

struct TempFileGuard(std::path::PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn new_manager_with_vtable(vtable: u32) -> u32 {
    let block = FakeObject::<class::ZtScenarioMgr>::new().leak_words();
    let this = block.as_ptr() as u32;
    unsafe { CONSTRUCTOR.vanilla()(this as *const u32) };
    save_to_memory(this, vtable);
    this
}

/// BFSCENARIOMGR_LIFECYCLE_REAL_VS_PORT: end-to-end scenario lifecycle running manager, goal construction, rule evaluation,
/// cash trigger, save and load together across both poles (all `ztscenario` detours off vs all on).
///
/// Builds a goal from a synthetic `.scn` whose rule is constant (`rulea=99`) and whose trigger adds `$5000` cash
/// (`trulea=3, truleb=1, targa=5000`):
/// 1. Ticks below the 1500 ms threshold (1000 ms) and asserts nothing happened.
/// 2. Ticks past it (+600 ms) and asserts the goal completed and cash was paid once.
/// 3. Ticks again (+1500 ms) and asserts cash was not paid a second time.
/// 4. Saves, loads into a fresh manager, and asserts the goal state is restored and cash was not paid again (`loadState`
///    runs the trigger with `completing=true`), then ticks the fresh manager once more.
pub(crate) fn run_bfscenariomgr_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const LIFECYCLE_SCN: &str = "\
[goals]
goal=paycash

[paycash]
rulea=99
type=0
value=1
arga=5
trulea=3
truleb=1
targa=5000
";
    const CASH_REWARD: f32 = 5000.0;

    let test_name = "BFSCENARIOMGR_LIFECYCLE_REAL_VS_PORT";
    let game_mgr = get_from_memory::<u32>(module_address(GLOBAL_ZTGAMEMGR_RVA));
    if game_mgr == 0 {
        return finish_test(test_name, vec!["GLOBAL_ZTGameMgr is null".to_string()], failure_log);
    }

    let game_mgr_guard = MemoryGuard::new(game_mgr, GAME_MGR_SIZE);
    let _icons_guard = MemoryGuard::new(module_address(SCENARIO_ICONS_RVA), 16);
    let _rust_icons_guard = crate::ztscenario::display::live_support::IconTableGuard::new();
    let config = SyntheticConfig::at_path("scenario/openzt_lifecycle/lifecycle.scn", LIFECYCLE_SCN);
    let temp_file = TempFileGuard(std::env::temp_dir().join(format!("openzt_scenario_lifecycle_{}.bin", std::process::id())));
    let temp_cpath = match CString::new(temp_file.0.to_string_lossy().into_owned()) {
        Ok(path) => path,
        Err(e) => return finish_test(test_name, vec![format!("temp path error: {e}")], failure_log),
    };
    let lifecycle_vtable = vtable_copy(&[
        (slot::PREPARE, ZTSCENARIOMGR_PREPARE),
        (slot::END, counting_end_scenario as *const () as usize as u32),
    ]);

    #[derive(PartialEq)]
    struct PoleOutcome {
        loaded: bool,
        resumed: u32,
        goals_initial: Vec<i32>,
        tick1: u32,
        states1: Vec<i32>,
        end1: u32,
        cash1: f32,
        tick2: u32,
        states2: Vec<i32>,
        end2: u32,
        cash2: f32,
        gm_after_tick2: Vec<u8>,
        tick3: u32,
        states3: Vec<i32>,
        end3: u32,
        cash3: f32,
        gm_after_tick3: Vec<u8>,
        save_ok: bool,
        saved_bytes: Vec<u8>,
        load_ok: bool,
        fresh_states: Vec<i32>,
        fresh_observed: Vec<String>,
        cash_after_load: f32,
        gm_after_load: Vec<u8>,
        cash_after_fresh_tick: f32,
        gm_after_fresh_tick: Vec<u8>,
        keys: Vec<String>,
        dialogs: Vec<String>,
        messages: Vec<(String, i32, u32, u32)>,
    }

    let mut failures = Vec::new();
    let mut outcomes = Vec::new();
    let initial_cash = get_from_memory::<f32>(game_mgr + GAME_MGR_CASH);

    for (port, label) in poles() {
        game_mgr_guard.restore();
        let mgr = new_manager_with_vtable(lifecycle_vtable);
        let fresh = new_manager_with_vtable(lifecycle_vtable);

        scenario_key_recorder::begin_capture(3);
        scenario_dialog_recorder::begin_capture();
        display_message_recorder::begin_capture();

        let run_result: Result<PoleOutcome, String> = with_all_ztscenario(port, || {
            let loaded = unsafe { LOAD_SCENARIO_0.hooked()(mgr as *const u32, config.path_cstr().as_ptr()) };
            let resumed = unsafe { RESUME_SCENARIO.hooked()(mgr as *const u32) } as u32 & 0xff;
            let goals_initial: Vec<i32> = goal_vector(mgr).into_iter().map(goal_state).collect();

            // 1. Tick below the 1500 ms threshold: nothing should happen.
            END_CALLS.store(0, Ordering::SeqCst);
            unsafe { UPDATE.hooked()(mgr as *const u32, 1000) };
            let tick1 = get_from_memory::<u32>(mgr + mgr_offsets::TICK);
            let states1: Vec<i32> = goal_vector(mgr).into_iter().map(goal_state).collect();
            let end1 = END_CALLS.load(Ordering::SeqCst);
            let cash1 = get_from_memory::<f32>(game_mgr + GAME_MGR_CASH);

            // 2. Tick past 1500 ms (1000 + 600 = 1600): goal completes and cash is paid once.
            unsafe { UPDATE.hooked()(mgr as *const u32, 600) };
            let tick2 = get_from_memory::<u32>(mgr + mgr_offsets::TICK);
            let states2: Vec<i32> = goal_vector(mgr).into_iter().map(goal_state).collect();
            let end2 = END_CALLS.load(Ordering::SeqCst);
            let cash2 = get_from_memory::<f32>(game_mgr + GAME_MGR_CASH);
            let gm_after_tick2 = game_mgr_guard.snapshot();

            // 3. Tick again past 1500 ms: goal is already complete so cash is not paid again.
            unsafe { UPDATE.hooked()(mgr as *const u32, 1500) };
            let tick3 = get_from_memory::<u32>(mgr + mgr_offsets::TICK);
            let states3: Vec<i32> = goal_vector(mgr).into_iter().map(goal_state).collect();
            let end3 = END_CALLS.load(Ordering::SeqCst);
            let cash3 = get_from_memory::<f32>(game_mgr + GAME_MGR_CASH);
            let gm_after_tick3 = game_mgr_guard.snapshot();

            // 4. Save, then load into a fresh manager: state is restored and cash is not paid a second time.
            io_redirect::begin_capture();
            let save_ok = unsafe { SAVE.hooked()(mgr as *const u32, std::ptr::null()) };
            let saved_bytes = io_redirect::end_capture();

            std::fs::write(&temp_file.0, &saved_bytes).map_err(|e| format!("{label}: failed to write temp save: {e}"))?;
            let file = unsafe { FOPEN.original()(temp_cpath.as_ptr() as u32, c"rb".as_ptr()) };
            if file.is_null() {
                return Err(format!("{label}: fopen failed"));
            }
            let load_ok = unsafe { LOAD.hooked()(fresh as *const u32, file, SAVE_VERSION) };
            unsafe { FCLOSE.original()(file) };

            let fresh_states: Vec<i32> = goal_vector(fresh).into_iter().map(goal_state).collect();
            let fresh_observed = observe(fresh);
            let cash_after_load = get_from_memory::<f32>(game_mgr + GAME_MGR_CASH);
            let gm_after_load = game_mgr_guard.snapshot();

            // Tick the loaded manager once more to confirm restored state does not re-pay cash either.
            unsafe { UPDATE.hooked()(fresh as *const u32, 1500) };
            let cash_after_fresh_tick = get_from_memory::<f32>(game_mgr + GAME_MGR_CASH);
            let gm_after_fresh_tick = game_mgr_guard.snapshot();

            Ok(PoleOutcome {
                loaded,
                resumed,
                goals_initial,
                tick1,
                states1,
                end1,
                cash1,
                tick2,
                states2,
                end2,
                cash2,
                gm_after_tick2,
                tick3,
                states3,
                end3,
                cash3,
                gm_after_tick3,
                save_ok,
                saved_bytes,
                load_ok,
                fresh_states,
                fresh_observed,
                cash_after_load,
                gm_after_load,
                cash_after_fresh_tick,
                gm_after_fresh_tick,
                keys: Vec::new(),
                dialogs: Vec::new(),
                messages: Vec::new(),
            })
        });

        let messages = display_message_recorder::end_capture();
        let dialogs = scenario_dialog_recorder::end_capture();
        let keys = scenario_key_recorder::end_capture();
        reset(mgr);
        reset(fresh);

        match run_result {
            Ok(mut outcome) => {
                outcome.messages = messages;
                outcome.dialogs = dialogs;
                outcome.keys = keys;
                outcomes.push((label, outcome));
            }
            Err(e) => failures.push(e),
        }
    }

    if outcomes.len() == 2 {
        let (real, port) = (&outcomes[0].1, &outcomes[1].1);

        // Positive invariants on both poles so the test cannot pass by both sides returning early.
        for &(label, ref out) in &outcomes {
            if !out.loaded || out.resumed != 1 {
                failures.push(format!("{label}: load/resume failed (loaded={}, resumed={})", out.loaded, out.resumed));
            }
            if out.goals_initial != [1, 0] {
                failures.push(format!("{label}: expected initial goal states [1, 0] (timer, paycash), got {:?}", out.goals_initial));
            }
            if out.tick1 != 1000 || out.states1 != [1, 0] || out.end1 != 0 || out.cash1 != initial_cash {
                failures.push(format!(
                    "{label}: sub-threshold tick changed state (tick={}, states={:?}, end={}, cash={} vs initial={})",
                    out.tick1, out.states1, out.end1, out.cash1, initial_cash
                ));
            }
            let expected_paid = initial_cash + CASH_REWARD;
            if out.tick2 != 0 || out.states2 != [1, 1] || out.end2 != 1 || out.cash2 != expected_paid {
                failures.push(format!(
                    "{label}: completion tick mismatch (tick={}, states={:?}, end={}, cash={} vs expected={})",
                    out.tick2, out.states2, out.end2, out.cash2, expected_paid
                ));
            }
            if out.tick3 != 0 || out.states3 != [1, 1] || out.end3 != 2 || out.cash3 != expected_paid || out.gm_after_tick3 != out.gm_after_tick2 {
                failures.push(format!(
                    "{label}: repeat tick paid again or mutated state (tick={}, states={:?}, end={}, cash={} vs expected={})",
                    out.tick3, out.states3, out.end3, out.cash3, expected_paid
                ));
            }
            if !out.save_ok || out.saved_bytes.is_empty() || !out.load_ok {
                failures.push(format!(
                    "{label}: save/load failed (save_ok={}, bytes={}, load_ok={})",
                    out.save_ok, out.saved_bytes.len(), out.load_ok
                ));
            }
            if out.fresh_states != [1, 1] || out.cash_after_load != expected_paid || out.gm_after_load != out.gm_after_tick3 {
                failures.push(format!(
                    "{label}: load did not restore state cleanly or re-paid cash (fresh_states={:?}, cash={} vs expected={})",
                    out.fresh_states, out.cash_after_load, expected_paid
                ));
            }
            if out.cash_after_fresh_tick != expected_paid || out.gm_after_fresh_tick != out.gm_after_load {
                failures.push(format!(
                    "{label}: ticking loaded manager re-paid cash (cash={} vs expected={})",
                    out.cash_after_fresh_tick, expected_paid
                ));
            }
            if !out.keys.is_empty() || !out.dialogs.is_empty() || !out.messages.is_empty() {
                failures.push(format!(
                    "{label}: unexpected side effects (keys={:?}, dialogs={:?}, messages={:?})",
                    out.keys, out.dialogs, out.messages
                ));
            }
        }

        // Real-vs-port equality across every step.
        if real.saved_bytes != port.saved_bytes {
            failures.push(format!("saved bytes differ: real {} bytes vs port {} bytes", real.saved_bytes.len(), port.saved_bytes.len()));
        }
        compare("fresh manager after load", &real.fresh_observed, &port.fresh_observed, &mut failures);
        if real.gm_after_tick2 != port.gm_after_tick2 {
            let diff = real.gm_after_tick2.iter().zip(&port.gm_after_tick2).filter(|(a, b)| a != b).count();
            failures.push(format!("ZTGameMgr after completion tick differs in {diff} bytes"));
        }
        if real.gm_after_tick3 != port.gm_after_tick3 {
            let diff = real.gm_after_tick3.iter().zip(&port.gm_after_tick3).filter(|(a, b)| a != b).count();
            failures.push(format!("ZTGameMgr after repeat tick differs in {diff} bytes"));
        }
        if real.gm_after_load != port.gm_after_load {
            let diff = real.gm_after_load.iter().zip(&port.gm_after_load).filter(|(a, b)| a != b).count();
            failures.push(format!("ZTGameMgr after load differs in {diff} bytes"));
        }
        if real != port && failures.is_empty() {
            failures.push("real and port lifecycle outcomes differed".to_string());
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// BFSCENARIOMGR_STAGE14_QUERIES_LIVE: live real-vs-port comparison for Stage 14's scenario query functions:
/// `BFScenarioMgr::getName(int)` (`0x004cae17`), `sIsCompleted` (`0x004cae52`), `BFScenarioMgr::hasCompleted`
/// (`0x004cae6a`), `sIsUnlocked` (`0x0058eafa`), and `BFScenarioMgr::isUnlocked` (`0x0058eb28`).
pub(crate) fn run_bfscenariomgr_stage14_queries_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSCENARIOMGR_STAGE14_QUERIES_LIVE";
    let mut failures = Vec::new();

    // Build a standalone BFScenarioMgr with real installed scenarios so we exercise empty, single, and multi-lock trees.
    let mgr = new_manager(Vtable::Base);
    let tree_count = get_from_memory::<u32>(mgr + mgr_offsets::TREE_COUNT);
    if tree_count == 0 {
        failures.push("scenario tree is empty".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    // 1. BFScenarioMgr::getName(int) across every valid index.
    let mut non_zero_names = 0usize;
    for index in 0..tree_count {
        let real = unsafe { GET_NAME_0.vanilla()(mgr as *const u32, index as i32) };
        let port = unsafe { get_name_by_index(mgr, index as i32) };
        let hooked = unsafe { GET_NAME_0.hooked()(mgr as *const u32, index as i32) };
        if real != port || real != hooked {
            failures.push(format!("getName({index}): vanilla={real:#x}, port={port:#x}, hooked={hooked:#x}"));
        }
        if real != 0 {
            non_zero_names += 1;
        }
    }
    if non_zero_names == 0 {
        failures.push("expected at least one non-zero scenario name id".to_string());
    }

    // 2. sIsCompleted, BFScenarioMgr::hasCompleted, sIsUnlocked, and BFScenarioMgr::isUnlocked across sGetKey values.
    let nodes = tree_nodes(mgr);
    let mut saw_empty_locks = false;
    let mut saw_nonempty_locks = false;

    for key_val in [0i32, 1, 2, 3] {
        // Direct sIsCompleted / sIsUnlocked on every tree node's key and locks vector.
        for (i, &node) in nodes.iter().enumerate() {
            let key_addr = node + node_offsets::KEY;
            let locks_addr = node + node_offsets::LOCKS;
            let locks_begin: u32 = get_from_memory(locks_addr);
            let locks_end: u32 = get_from_memory(locks_addr + 4);
            if locks_begin == locks_end {
                saw_empty_locks = true;
            } else {
                saw_nonempty_locks = true;
            }

            scenario_key_recorder::begin_capture(key_val);
            let real_c = low_byte_bool(unsafe { S_IS_COMPLETED.vanilla()(key_addr as *const u32) });
            let real_c_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let port_c = s_is_completed(key_addr);
            let port_c_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let hooked_c = low_byte_bool(unsafe { S_IS_COMPLETED.hooked()(key_addr as *const u32) });
            let hooked_c_log = scenario_key_recorder::end_capture();

            if real_c != port_c || real_c != hooked_c || real_c_log != port_c_log || real_c_log != hooked_c_log {
                failures.push(format!(
                    "sIsCompleted(node {i}, key_val={key_val}): vanilla={real_c}/{real_c_log:?}, port={port_c}/{port_c_log:?}, hooked={hooked_c}/{hooked_c_log:?}"
                ));
            }

            scenario_key_recorder::begin_capture(key_val);
            let real_u = low_byte_bool(unsafe { S_IS_UNLOCKED.vanilla()(locks_addr as *const i32) });
            let real_u_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let port_u = s_is_unlocked(locks_addr);
            let port_u_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let hooked_u = low_byte_bool(unsafe { S_IS_UNLOCKED.hooked()(locks_addr as *const i32) });
            let hooked_u_log = scenario_key_recorder::end_capture();

            if real_u != port_u || real_u != hooked_u || real_u_log != port_u_log || real_u_log != hooked_u_log {
                failures.push(format!(
                    "sIsUnlocked(node {i}, key_val={key_val}): vanilla={real_u}/{real_u_log:?}, port={port_u}/{port_u_log:?}, hooked={hooked_u}/{hooked_u_log:?}"
                ));
            }
        }

        // BFScenarioMgr::hasCompleted / isUnlocked across every valid index + out-of-bounds indices.
        for index in (0..tree_count).chain([tree_count, tree_count + 5]) {
            scenario_key_recorder::begin_capture(key_val);
            let real_hc = low_byte_bool(unsafe { HAS_COMPLETED.vanilla()(mgr as *const u32, index) });
            let real_hc_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let port_hc = unsafe { has_completed(mgr, index) };
            let port_hc_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let hooked_hc = low_byte_bool(unsafe { HAS_COMPLETED.hooked()(mgr as *const u32, index) });
            let hooked_hc_log = scenario_key_recorder::end_capture();

            if real_hc != port_hc || real_hc != hooked_hc || real_hc_log != port_hc_log || real_hc_log != hooked_hc_log {
                failures.push(format!(
                    "hasCompleted({index}, key_val={key_val}): vanilla={real_hc}/{real_hc_log:?}, port={port_hc}/{port_hc_log:?}, hooked={hooked_hc}/{hooked_hc_log:?}"
                ));
            }

            scenario_key_recorder::begin_capture(key_val);
            let real_iu = low_byte_bool(unsafe { IS_UNLOCKED.vanilla()(mgr as *const u32, index) });
            let real_iu_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let port_iu = unsafe { is_unlocked(mgr, index) };
            let port_iu_log = scenario_key_recorder::end_capture();

            scenario_key_recorder::begin_capture(key_val);
            let hooked_iu = low_byte_bool(unsafe { IS_UNLOCKED.hooked()(mgr as *const u32, index) });
            let hooked_iu_log = scenario_key_recorder::end_capture();

            if real_iu != port_iu || real_iu != hooked_iu || real_iu_log != port_iu_log || real_iu_log != hooked_iu_log {
                failures.push(format!(
                    "isUnlocked({index}, key_val={key_val}): vanilla={real_iu}/{real_iu_log:?}, port={port_iu}/{port_iu_log:?}, hooked={hooked_iu}/{hooked_iu_log:?}"
                ));
            }
        }
    }

    if !saw_empty_locks || !saw_nonempty_locks {
        failures.push(format!(
            "expected both empty and non-empty locks vectors in scenario tree (empty={saw_empty_locks}, nonempty={saw_nonempty_locks})"
        ));
    }

    finish_test(test_name, failures, failure_log)
}
