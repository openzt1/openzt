//! Live comparison tests for `ztscenario::goals`: the constructors, destructors and factory of the four scenario goal
//! classes, run against real vanilla.
//!
//! Every goal is built from a config of this file's own (registered as an in-memory `.cfg`, never a game file) twice: once
//! with the scenario goal detours switched off, so vanilla builds the whole tree (children included), and once through
//! the hooked addresses, so the port does. A tree is compared field by field, with its text strings by content (the
//! buffers behind them differ in allocator and capacity). Allocations are filled with `0xA5` first, so fields a constructor
//! leaves alone (the timer's `display` byte) read the same on both sides.
//!
//! The destructor tests keep to the one safe direction: the port may free what vanilla built, vanilla never frees what the
//! port built (the text and group child vector buffers are Rust-owned, so vanilla's free would corrupt the pool).

use std::{ffi::CString, mem::ManuallyDrop};

use openzt_detour::generated::{
    bfscenariogoal::DESTRUCTOR as BASE_DESTRUCTOR,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztscenariochaingoal::{CONSTRUCTOR as CHAIN_CONSTRUCTOR},
    ztscenariocomplexgoal::{CONSTRUCTOR as COMPLEX_CONSTRUCTOR},
    ztscenariogoal::CREATE,
    ztscenariosimplegoal::{CONSTRUCTOR as SIMPLE_CONSTRUCTOR},
    ztscenariotimer::{CONSTRUCTOR as TIMER_CONSTRUCTOR},
};

use crate::{
    bfunittype::ScratchConfig,
    detour_toggles,
    globals::get_module_base,
    owned_strings::{is_tracked, string_bytes, tracked_count, vanilla_free_count},
    reimplementation_tests::{harness::finish_test, synthetic_config::SyntheticConfig},
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::object_bytes,
    ztanimaltype_config::string_list,
    ztscenario::goals::{
        group_offsets, live_support, simple_offsets, timer_offsets, BFSCENARIOGOAL_VTABLE_RVA, CHAIN_GOAL_VTABLE_RVA, COMPLEX_GOAL_VTABLE_RVA, GROUP_GOAL_SIZE,
        SIMPLE_GOAL_SIZE, SIMPLE_GOAL_VTABLE_RVA, TIMER_SIZE, TIMER_VTABLE_RVA,
    },
};

const FILL: u8 = 0xa5;
const CHILD_KEY_RVA: u32 = 0x0063_f848 - 0x400000;

const GOAL_CONFIG: &str = "
[simple_full]
rulea=6
ruleb=2
type=3
value=40
arga=5
argb=6
sticky=1
hidden=0
optional=1
trulea=2
truleb=3
targa=4
targb=5
text=9211

[simple_notext]
rulea=7
type=1
value=9
trulea=1

[and_group]
rtype=1
optional=1
{AND_CHILDREN}

[chain_group]
rtype=2
{CHAIN_CHILDREN}

[empty_group]
rtype=1
";

const TIMER_FULL: &str = "
[duration]
nummonths=6
display=1
text=9211
icon=testicon
";

const TIMER_UNLIMITED: &str = "
[duration]
nummonths=0
text=9211
";

const TIMER_ICON_ONLY: &str = "
[duration]
icon=lonelyicon
";

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// A config registered as an in-memory file and parsed by vanilla. The parsed tree is left leaked.
pub(super) struct LoadedConfig {
    _file: SyntheticConfig,
    config: ManuallyDrop<ScratchConfig>,
}

impl LoadedConfig {
    pub(super) fn new(text: &str) -> Result<Self, String> {
        let file = SyntheticConfig::new(text);
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        if !unsafe { config.attempt(file.path_cstr().to_bytes_with_nul()) } {
            return Err(format!("vanilla could not parse the test config at {}", file.path()));
        }
        Ok(Self { _file: file, config: ManuallyDrop::new(config) })
    }

    pub(super) fn address(&self) -> u32 {
        self.config.address()
    }
}

/// A NUL-terminated section name that lives for the rest of the process, as vanilla's goals keep the pointer.
pub(super) fn leak_name(name: &str) -> u32 {
    Box::leak(CString::new(name).expect("section name").into_boxed_c_str()).as_ptr() as u32
}

/// The lines naming a group's children, in the list syntax this config reader takes.
fn child_lines(names: &[&str], list_syntax: bool) -> String {
    if list_syntax {
        format!("child={}", names.join(","))
    } else {
        names.iter().map(|name| format!("child={name}")).collect::<Vec<_>>().join("\n")
    }
}

/// How many entries the config reader makes of the text's `child` key in section `probe`.
fn child_entry_count(text: &str) -> Result<u32, String> {
    let loaded = LoadedConfig::new(text)?;
    let list = unsafe { string_list(loaded.address(), b"probe\0", module_address(CHILD_KEY_RVA)) };
    Ok((list.end() - list.begin()) >> 2)
}

/// Builds `template` with each `{PLACEHOLDER}` replaced by the `child` lines naming the given sections, finding out first
/// whether `child` entries repeat the key or are comma separated.
pub(super) fn config_with_children(template: &str, children: &[(&str, &[&str])]) -> Result<LoadedConfig, String> {
    let list_syntax = if child_entry_count("[probe]
child=a
child=b
")? == 2 {
        false
    } else if child_entry_count("[probe]
child=a,b
")? == 2 {
        true
    } else {
        return Err("the config reader gave neither list syntax two entries".to_string());
    };
    let mut text = template.to_string();
    for (placeholder, names) in children {
        text = text.replace(placeholder, &child_lines(names, list_syntax));
    }
    LoadedConfig::new(&text)
}

fn goal_config() -> Result<LoadedConfig, String> {
    config_with_children(GOAL_CONFIG, &[("{AND_CHILDREN}", &["simple_full", "chain_group"]), ("{CHAIN_CHILDREN}", &["simple_full", "simple_notext", "no_such_section"])])
}

/// A new `size`-byte block from vanilla's `operator new`, filled with [`FILL`].
pub(super) fn alloc_fixture(size: u32) -> u32 {
    let block = unsafe { OPERATOR_NEW.hooked()(size) } as u32;
    unsafe { std::ptr::write_bytes(block as *mut u8, FILL, size as usize) };
    block
}

fn is_goal_lifecycle(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::goals::")
}

/// Switches the goal lifecycle detours off until dropped, so vanilla builds and frees whole trees.
struct VanillaGoals;

impl VanillaGoals {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_goal_lifecycle);
        VanillaGoals
    }
}

impl Drop for VanillaGoals {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_goal_lifecycle);
    }
}

/// Runs `body` with vanilla's goals when `port` is false, the ported ones when it is true.
fn with_goals<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaGoals::new);
    body()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Class {
    Simple,
    Complex,
    Chain,
    Timer,
    Base,
}

pub(super) fn class_of(goal: u32) -> Option<Class> {
    let vtable = get_from_memory::<u32>(goal).wrapping_sub(module_address(0));
    [
        (SIMPLE_GOAL_VTABLE_RVA, Class::Simple),
        (COMPLEX_GOAL_VTABLE_RVA, Class::Complex),
        (CHAIN_GOAL_VTABLE_RVA, Class::Chain),
        (TIMER_VTABLE_RVA, Class::Timer),
        (BFSCENARIOGOAL_VTABLE_RVA, Class::Base),
    ]
    .into_iter()
    .find(|(rva, _)| *rva == vtable)
    .map(|(_, class)| class)
}

fn text_of(slot: u32) -> String {
    String::from_utf8_lossy(&object_bytes(slot)).into_owned()
}

/// Pointer-independent lines describing a goal and everything below it.
fn describe(goal: u32, path: &str, out: &mut Vec<String>) {
    let class = class_of(goal);
    out.push(format!("{path}: class {class:?}"));
    match class {
        Some(Class::Simple) => {
            for offset in (4..=simple_offsets::STATE).step_by(4) {
                out.push(format!("{path}+{offset:#x} = {:#x}", get_from_memory::<u32>(goal + offset)));
            }
            out.push(format!("{path}.text = {:?}", text_of(goal + simple_offsets::TEXT)));
        }
        Some(Class::Complex | Class::Chain) => {
            out.push(format!("{path}.state = {:#x}", get_from_memory::<u32>(goal + group_offsets::STATE)));
            out.push(format!("{path}.optional = {:#x}", get_from_memory::<u32>(goal + group_offsets::OPTIONAL)));
            let begin = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
            let end = get_from_memory::<u32>(goal + group_offsets::CHILDREN + 4);
            let count = if begin == 0 { 0 } else { (end - begin) >> 2 };
            out.push(format!("{path}.children = {count}"));
            for index in 0..count {
                let child = get_from_memory::<u32>(begin + index * 4);
                if child == 0 {
                    out.push(format!("{path}[{index}] = null"));
                } else {
                    describe(child, &format!("{path}[{index}]"), out);
                }
            }
        }
        Some(Class::Timer) => {
            out.push(format!("{path}.state = {:#x}", get_from_memory::<u32>(goal + timer_offsets::STATE)));
            out.push(format!("{path}.months = {:#x}", get_from_memory::<u32>(goal + timer_offsets::MONTHS)));
            out.push(format!("{path}.display word = {:#x}", get_from_memory::<u32>(goal + timer_offsets::DISPLAY)));
            out.push(format!("{path}.text = {:?}", text_of(goal + timer_offsets::TEXT)));
            out.push(format!("{path}.icon = {:?}", text_of(goal + timer_offsets::ICON)));
        }
        Some(Class::Base) | None => out.push(format!("{path}: vtable {:#x}", get_from_memory::<u32>(goal))),
    }
}

pub(super) fn described(goal: u32) -> Vec<String> {
    let mut lines = Vec::new();
    describe(goal, "goal", &mut lines);
    lines
}

/// Adds a failure naming the first lines on which two descriptions differ.
pub(super) fn compare(label: &str, real: &[String], port: &[String], failures: &mut Vec<String>) {
    if real == port {
        return;
    }
    let differing: Vec<String> =
        real.iter().zip(port).filter(|(a, b)| a != b).take(4).map(|(a, b)| format!("`{a}` vs `{b}`")).collect();
    failures.push(format!("{label}: real has {} lines, port {}; first differences: {}", real.len(), port.len(), differing.join(", ")));
}

/// Which constructor to run on a fixture.
#[derive(Clone, Copy)]
pub(super) enum Build {
    Simple { skip_rules: bool },
    Complex,
    Chain,
    Timer,
}

impl Build {
    fn size(self) -> u32 {
        match self {
            Build::Simple { .. } => SIMPLE_GOAL_SIZE,
            Build::Complex | Build::Chain => GROUP_GOAL_SIZE,
            Build::Timer => TIMER_SIZE,
        }
    }
}

/// Builds one goal on a fresh fixture with the pole's own constructor.
pub(super) fn construct(port: bool, build: Build, config: u32, section: u32) -> u32 {
    let this = alloc_fixture(build.size());
    let (config_ptr, section_ptr) = (config as *const u32, section as *const i8);
    with_goals(port, || unsafe {
        match (build, port) {
            (Build::Simple { skip_rules }, true) => SIMPLE_CONSTRUCTOR.hooked()(this as *const u32, config_ptr, section_ptr, skip_rules),
            (Build::Simple { skip_rules }, false) => SIMPLE_CONSTRUCTOR.vanilla()(this as *const u32, config_ptr, section_ptr, skip_rules),
            (Build::Complex, true) => COMPLEX_CONSTRUCTOR.hooked()(this as *const u32, config_ptr, section_ptr),
            (Build::Complex, false) => COMPLEX_CONSTRUCTOR.vanilla()(this as *const u32, config_ptr, section_ptr),
            (Build::Chain, true) => CHAIN_CONSTRUCTOR.hooked()(this as *const u32, config_ptr, section_ptr),
            (Build::Chain, false) => CHAIN_CONSTRUCTOR.vanilla()(this as *const u32, config_ptr, section_ptr),
            (Build::Timer, true) => TIMER_CONSTRUCTOR.hooked()(this as *const u32, config as *const std::ffi::c_void),
            (Build::Timer, false) => TIMER_CONSTRUCTOR.vanilla()(this as *const u32, config as *const std::ffi::c_void),
        }
    });
    this
}

/// The goal `ZTScenarioGoal::create` builds for `section`.
pub(super) fn create(port: bool, config: u32, section: u32) -> u32 {
    with_goals(port, || unsafe {
        if port {
            CREATE.hooked()(config as *const u32, section)
        } else {
            CREATE.vanilla()(config as *const u32, section)
        }
    }) as u32
}

/// Destroys `goal` through its own vtable's destructor slot with `flags`, under the pole's detours.
pub(super) fn destroy(port: bool, goal: u32, flags: u8) -> u32 {
    with_goals(port, || unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(goal, 0)(goal, flags as u32) })
}

fn delete(goal: u32) {
    unsafe { OPERATOR_DELETE.original()(goal) };
}

/// ZTSCENARIOGOALS_DETOURS_ENABLED: the goal lifecycle detours are installed.
pub(crate) fn run_ztscenariogoals_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOGOALS_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures: Vec<String> = status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 10 {
        failures.push(format!("expected 10 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOGOALS_SIMPLE_CTOR_REAL_VS_PORT: a simple goal read from a full section, one with no `text` key (hidden), a missing
/// section, and the saved-goal path that reads only the trigger keys.
pub(crate) fn run_ztscenariogoals_simple_ctor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOGOALS_SIMPLE_CTOR_REAL_VS_PORT";
    let config = match goal_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mut failures = Vec::new();
    let tracked_before = tracked_count();
    let mut port_goals = Vec::new();
    for (section, skip_rules) in [("simple_full", false), ("simple_notext", false), ("no_such_section", false), ("simple_full", true)] {
        let name = leak_name(section);
        let real = construct(false, Build::Simple { skip_rules }, config.address(), name);
        let port = construct(true, Build::Simple { skip_rules }, config.address(), name);
        let (real_lines, port_lines) = (described(real), described(port));
        compare(&format!("{section} (skip_rules {skip_rules})"), &real_lines, &port_lines, &mut failures);
        if !skip_rules && section == "simple_full" {
            let words: Vec<u32> = (0..9).map(|i| get_from_memory::<u32>(port + simple_offsets::RULEA + i * 4)).collect();
            if words != [6, 2, 3, 40, 5, 6, 1, 0, 1] {
                failures.push(format!("simple_full rules read as {words:?}, expected [6, 2, 3, 40, 5, 6, 1, 0, 1]"));
            }
            if text_of(port + simple_offsets::TEXT).is_empty() {
                failures.push("simple_full has an empty text".to_string());
            }
        }
        if section == "simple_notext" && get_from_memory::<u32>(port + simple_offsets::HIDDEN) != 1 {
            failures.push("a goal with no text key is not hidden".to_string());
        }
        port_goals.push(port);
        destroy(false, real, 1);
    }
    for goal in port_goals {
        destroy(true, goal, 1);
    }
    if tracked_count() != tracked_before {
        failures.push(format!("{} text buffers leaked by the port's simple goals", tracked_count().saturating_sub(tracked_before)));
    }
    finish_test(test_name, failures, failure_log)
}

/// Verifies that every group goal in a port-built tree uses an exact-sized Rust-tracked child buffer (or `[0, 0, 0]` when empty).
fn check_port_group_storage(label: &str, goal: u32, failures: &mut Vec<String>) {
    if !matches!(class_of(goal), Some(Class::Complex | Class::Chain)) {
        return;
    }
    let begin = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
    let end = get_from_memory::<u32>(goal + group_offsets::CHILDREN + 4);
    let cap = get_from_memory::<u32>(goal + group_offsets::CHILDREN + 8);
    if begin == 0 {
        if end != 0 || cap != 0 {
            failures.push(format!("{label}: empty group has non-zero words [{begin:#x}, {end:#x}, {cap:#x}]"));
        }
        return;
    }
    if !is_tracked(begin as usize) {
        failures.push(format!("{label}: group child buffer {begin:#x} is not tracked by owned_strings"));
    }
    if end <= begin || end != cap || (end - begin) % 4 != 0 {
        failures.push(format!("{label}: group child buffer not exact-sized: [{begin:#x}, {end:#x}, {cap:#x}]"));
        return;
    }
    for index in 0..((end - begin) >> 2) {
        let child = get_from_memory::<u32>(begin + index * 4);
        if child != 0 {
            check_port_group_storage(&format!("{label}[{index}]"), child, failures);
        }
    }
}

/// ZTSCENARIOGOALS_GROUP_CTOR_REAL_VS_PORT: AND and chain groups through their own constructors and through the factory,
/// including a nested group, a child whose section does not exist, and a group with no children.
pub(crate) fn run_ztscenariogoals_group_ctor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOGOALS_GROUP_CTOR_REAL_VS_PORT";
    let config = match goal_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mut failures = Vec::new();
    let tracked_before = tracked_count();
    let mut port_goals = Vec::new();

    for (section, build) in [("and_group", Build::Complex), ("chain_group", Build::Chain), ("empty_group", Build::Complex), ("simple_full", Build::Chain)] {
        let name = leak_name(section);
        let real = construct(false, build, config.address(), name);
        let port = construct(true, build, config.address(), name);
        compare(&format!("{section} constructor"), &described(real), &described(port), &mut failures);
        check_port_group_storage(&format!("{section} constructor"), port, &mut failures);
        port_goals.push(port);
        destroy(false, real, 1);
    }

    for (section, expected) in [("and_group", Class::Complex), ("chain_group", Class::Chain), ("simple_full", Class::Simple), ("no_such_section", Class::Simple)] {
        let name = leak_name(section);
        let real = create(false, config.address(), name);
        let port = create(true, config.address(), name);
        if real == 0 || port == 0 {
            failures.push(format!("create({section}) returned null (real {real:#x}, port {port:#x})"));
            continue;
        }
        compare(&format!("create({section})"), &described(real), &described(port), &mut failures);
        check_port_group_storage(&format!("create({section})"), port, &mut failures);
        if class_of(port) != Some(expected) {
            failures.push(format!("create({section}) built {:?}, expected {expected:?}", class_of(port)));
        }
        port_goals.push(port);
        destroy(false, real, 1);
    }

    let and_group = leak_name("and_group");
    let sample = create(true, config.address(), and_group);
    let count = get_from_memory::<u32>(sample + group_offsets::CHILDREN + 4).wrapping_sub(get_from_memory::<u32>(sample + group_offsets::CHILDREN)) >> 2;
    if count != 2 {
        failures.push(format!("and_group holds {count} children, expected 2"));
    }
    check_port_group_storage("sample and_group", sample, &mut failures);
    port_goals.push(sample);

    for goal in port_goals {
        destroy(true, goal, 1);
    }
    if tracked_count() != tracked_before {
        failures.push(format!("{} text/child buffers leaked by the port's group trees", tracked_count().saturating_sub(tracked_before)));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOGOALS_TIMER_CTOR_REAL_VS_PORT: the timer's `[duration]` section with every key, with `nummonths=0` (starts complete,
/// no `display`), and with only an icon.
pub(crate) fn run_ztscenariogoals_timer_ctor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOGOALS_TIMER_CTOR_REAL_VS_PORT";
    let mut failures = Vec::new();
    let tracked_before = tracked_count();
    for (label, text, state, months) in [("full", TIMER_FULL, 0u32, 6u32), ("unlimited", TIMER_UNLIMITED, 1, 0), ("icon only", TIMER_ICON_ONLY, 1, 0)] {
        let config = match LoadedConfig::new(text) {
            Ok(config) => config,
            Err(e) => {
                failures.push(e);
                continue;
            }
        };
        let real = construct(false, Build::Timer, config.address(), 0);
        let port = construct(true, Build::Timer, config.address(), 0);
        compare(&format!("timer {label}"), &described(real), &described(port), &mut failures);
        let (got_state, got_months) = (get_from_memory::<u32>(port + timer_offsets::STATE), get_from_memory::<u32>(port + timer_offsets::MONTHS));
        if (got_state, got_months) != (state, months) {
            failures.push(format!("timer {label}: state/months {got_state}/{got_months}, expected {state}/{months}"));
        }
        if label == "full" {
            if get_from_memory::<u8>(port + timer_offsets::DISPLAY) != 1 {
                failures.push("the full timer's display flag is not 1".to_string());
            }
            if unsafe { string_bytes((port + timer_offsets::ICON) as *const [*mut u8; 3]) } != b"testicon" {
                failures.push("the full timer's icon is not `testicon`".to_string());
            }
        }
        destroy(false, real, 1);
        destroy(true, port, 1);
    }
    if tracked_count() != tracked_before {
        failures.push(format!("{} text buffers leaked by the port's timers", tracked_count().saturating_sub(tracked_before)));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOGOALS_DESTRUCTORS: every destructor with the delete bit clear (returns `this`, resets the vtable to the base's,
/// leaves the block), the base destructor, a port-built tree freed by the port (its Rust text and group child buffers all come
/// back), and a vanilla-built tree freed by the port (its text and group child buffers go to vanilla's pool).
pub(crate) fn run_ztscenariogoals_destructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOGOALS_DESTRUCTORS";
    let config = match goal_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let timer_config = match LoadedConfig::new(TIMER_FULL) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let mut failures = Vec::new();
    let base_vtable = module_address(BFSCENARIOGOAL_VTABLE_RVA);

    for (label, build, section) in [
        ("simple", Build::Simple { skip_rules: false }, "simple_full"),
        ("complex", Build::Complex, "and_group"),
        ("chain", Build::Chain, "chain_group"),
        ("timer", Build::Timer, "duration"),
    ] {
        let source = if matches!(build, Build::Timer) { timer_config.address() } else { config.address() };
        for port in [false, true] {
            let goal = construct(port, build, source, leak_name(section));
            let child_buf = if port && matches!(build, Build::Complex | Build::Chain) {
                let buf = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
                if buf == 0 || !is_tracked(buf as usize) {
                    failures.push(format!("{label} destructor (port): child buffer {buf:#x} not tracked before destroy"));
                }
                buf
            } else {
                0
            };
            let returned = destroy(port, goal, 0);
            let vtable = get_from_memory::<u32>(goal);
            if returned != goal || vtable != base_vtable {
                failures.push(format!("{label} destructor ({}): returned {returned:#x} for {goal:#x}, vtable {vtable:#x}", if port { "port" } else { "real" }));
            }
            if child_buf != 0 {
                if is_tracked(child_buf as usize) {
                    failures.push(format!("{label} destructor (port): child buffer {child_buf:#x} still tracked after non-deleting destroy"));
                }
                let words = [0, 4, 8].map(|off| get_from_memory::<u32>(goal + group_offsets::CHILDREN + off));
                if words != [0, 0, 0] {
                    failures.push(format!("{label} destructor (port): children triple not zeroed after destroy: {words:#x?}"));
                }
            }
            delete(goal);
        }
    }

    for port in [false, true] {
        let goal = alloc_fixture(SIMPLE_GOAL_SIZE);
        save_to_memory(goal, module_address(SIMPLE_GOAL_VTABLE_RVA));
        let returned = with_goals(port, || unsafe {
            if port {
                BASE_DESTRUCTOR.hooked()(goal as *const u32, false)
            } else {
                BASE_DESTRUCTOR.vanilla()(goal as *const u32, false)
            }
        }) as u32;
        if returned != goal || get_from_memory::<u32>(goal) != base_vtable {
            failures.push(format!("base destructor ({}): returned {returned:#x} for {goal:#x}, vtable {:#x}", if port { "port" } else { "real" }, get_from_memory::<u32>(goal)));
        }
        let goal = alloc_fixture(SIMPLE_GOAL_SIZE);
        with_goals(port, || unsafe {
            if port {
                BASE_DESTRUCTOR.hooked()(goal as *const u32, true)
            } else {
                BASE_DESTRUCTOR.vanilla()(goal as *const u32, true)
            }
        });
    }

    let tracked_before = tracked_count();
    let tree = create(true, config.address(), leak_name("and_group"));
    let timer = construct(true, Build::Timer, timer_config.address(), 0);
    let outer_buf = get_from_memory::<u32>(tree + group_offsets::CHILDREN);
    let nested_chain = get_from_memory::<u32>(outer_buf + 4);
    let inner_buf = get_from_memory::<u32>(nested_chain + group_offsets::CHILDREN);
    if !is_tracked(outer_buf as usize) || !is_tracked(inner_buf as usize) {
        failures.push(format!("the port's group buffers ({outer_buf:#x}, {inner_buf:#x}) are not tracked"));
    }
    if tracked_count() <= tracked_before {
        failures.push("the port's tree holds no Rust-owned buffers".to_string());
    }
    destroy(true, tree, 1);
    destroy(true, timer, 1);
    if is_tracked(outer_buf as usize) || is_tracked(inner_buf as usize) {
        failures.push(format!("port group buffers ({outer_buf:#x}, {inner_buf:#x}) survived destroy"));
    }
    if tracked_count() != tracked_before {
        failures.push(format!("{} Rust text/child buffers survive the port's destructors", tracked_count().saturating_sub(tracked_before)));
    }

    let frees_before = vanilla_free_count();
    let tree = create(false, config.address(), leak_name("and_group"));
    let timer = construct(false, Build::Timer, timer_config.address(), 0);
    let vanilla_outer = get_from_memory::<u32>(tree + group_offsets::CHILDREN);
    let vanilla_inner = get_from_memory::<u32>(get_from_memory::<u32>(vanilla_outer + 4) + group_offsets::CHILDREN);
    if is_tracked(vanilla_outer as usize) || is_tracked(vanilla_inner as usize) {
        failures.push("vanilla-built group child buffers were unexpectedly tracked as Rust-owned".to_string());
    }
    destroy(true, tree, 1);
    destroy(true, timer, 1);
    let vanilla_frees = vanilla_free_count().saturating_sub(frees_before);
    // 4 simple goals (1 text each) + 2 group child vectors + 1 timer (text + icon) = 8 vanilla buffers.
    if vanilla_frees < 8 {
        failures.push(format!("the port freed a vanilla-built tree with only {vanilla_frees} vanilla frees (expected >= 8 including both group child vectors)"));
    }
    finish_test(test_name, failures, failure_log)
}
