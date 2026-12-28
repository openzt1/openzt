//! Live comparison tests for `ztscenario::display`: the goals' `getText`, `getIconName` and `displayGoal`, and the `ZTScenarioGoal`
//! statics `setIcons`, `restoreUI` and `multiTrigger`, run against real vanilla.
//!
//! The vanilla pole switches the `ztscenario::display` detours off; the port pole runs the hooked addresses. Goals are built by
//! the port from the file's own in-memory configs (never a game file), so group child vectors are Rust-owned, and destroyed on
//! drop. Both vanilla's icon table at `0x63e3c0` and
//! the port's Rust icon table are replaced with this file's own strings for the text/display tests and restored afterwards, and
//! icon outputs are compared by string content rather than pointer identity. `displayGoal` adds its rows to a fake list pointer,
//! with `UIListBox::addString` redirected into `listbox_recorder` so no real listbox is touched; `multiTrigger`'s messages are
//! caught by `display_message_recorder`.
//!
//! `restoreUI` is run over live UI elements that the scenario UI trigger (kind 2) grays out and hides first, which fills the table
//! `restoreUI` empties; each element's flags word is restored after every run.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::{ffi::CStr, mem::ManuallyDrop};

use openzt_detour::generated::{
    ztscenariogoal::{MULTI_TRIGGER, RESTORE_UI, SET_ICONS},
    ztscenariosimplegoal::TRIGGER,
};

use super::{
    bfscenariomgr::{module_address, poles},
    ztscenariogoals::{class_of, config_with_children, construct, create, destroy, leak_name, Build, Class, LoadedConfig},
};
use crate::{
    detour_toggles,
    owned_strings::{is_tracked, tracked_count},
    reimplementation_tests::{display_message_recorder, harness::finish_test, listbox_recorder},
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::c_string_bytes,
    ztscenario::{
        display::live_support,
        goals::{group_offsets, simple_offsets, timer_offsets},
        ui_triggers::live_support as ui_triggers_support,
    },
};

const ICON_TABLE_RVA: u32 = 0x0063_e3c0 - 0x40_0000;
const CHANGED_TREE_RVA: u32 = 0x0063_e360 - 0x40_0000;
const GLOBAL_TRIGGER_RVA: u32 = 0x0063_e370 - 0x40_0000;
const CAN_SELL_RVA: u32 = 0x0063_8856 - 0x40_0000;
const CAN_SELL_ELEMENT: i32 = 0xc27;
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
const UI_MGR_WINDOW: u32 = 0x140;
const UI_MGR_WINDOW_LENGTH: usize = 0x30;
const ELEMENT_FLAGS: u32 = 0x7c;
const FAKE_LIST: u32 = 0x00c0_ffee;
const SLOT_GET_TEXT: u32 = 0x14;
const SLOT_GET_ICON_NAME: u32 = 0x18;
const SLOT_DISPLAY_GOAL: u32 = 0x1c;
const NO_MATCH: i32 = 987_654;

const DISPLAY_CONFIG: &str = "
[shown]
rulea=6
type=3
value=40
text=9211

[shown_second]
rulea=6
type=3
value=2
text=9212

[hidden]
rulea=6
type=3
value=2
hidden=1
text=9211

[plain]
rulea=7
type=1
value=9

[and_group]
rtype=1
{AND_CHILDREN}

[chain_group]
rtype=2
{CHAIN_CHILDREN}

[nested_group]
rtype=1
{NESTED_CHILDREN}

[empty_group]
rtype=1
";

const TIMER_CONFIG: &str = "
[duration]
nummonths=6
display=1
text=9211
icon=testicon
";

const TIMER_NO_TEXT_CONFIG: &str = "
[duration]
nummonths=3
";

fn is_display_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::display::")
}

/// Switches the display detours off until dropped, so vanilla's methods run.
struct VanillaDisplay;

impl VanillaDisplay {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_display_detour);
        VanillaDisplay
    }
}

impl Drop for VanillaDisplay {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_display_detour);
    }
}

fn with_display<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaDisplay::new);
    body()
}

fn compare<T: PartialEq + std::fmt::Debug>(label: &str, outcomes: &[T], failures: &mut Vec<String>) {
    if outcomes[0] != outcomes[1] {
        failures.push(format!("{label}: real {:?} vs port {:?}", outcomes[0], outcomes[1]));
    }
}

fn text_at(address: u32) -> Option<Vec<u8>> {
    (address != 0).then(|| (address..address + 240).map(get_from_memory::<u8>).take_while(|&byte| byte != 0).collect())
}

/// Both vanilla's four icon table entries at `0x63e3c0` and the port's Rust icon table, replaced for the life of the value
/// and restored on drop.
struct IconTable {
    saved_vanilla: [u32; 4],
    saved_rust: [Option<&'static CStr>; 4],
}

impl IconTable {
    fn replace(names: [&'static CStr; 4]) -> Self {
        let saved_vanilla = Self::vanilla_words();
        let saved_rust = live_support::snapshot_icons();
        Self::fill(names);
        IconTable { saved_vanilla, saved_rust }
    }

    fn fill(names: [&'static CStr; 4]) {
        let table = module_address(ICON_TABLE_RVA);
        for (index, name) in names.into_iter().enumerate() {
            save_to_memory(table + index as u32 * 4, name.as_ptr() as u32);
        }
        live_support::set_test_icons(names.map(Some));
    }

    fn vanilla_words() -> [u32; 4] {
        let table = module_address(ICON_TABLE_RVA);
        std::array::from_fn(|index| get_from_memory::<u32>(table + index as u32 * 4))
    }

    fn rust_words() -> [u32; 4] {
        live_support::icon_table_pointers()
    }
}

impl Drop for IconTable {
    fn drop(&mut self) {
        let table = module_address(ICON_TABLE_RVA);
        for (index, entry) in self.saved_vanilla.into_iter().enumerate() {
            save_to_memory(table + index as u32 * 4, entry);
        }
        live_support::restore_icons(self.saved_rust);
    }
}

fn children_of(goal: u32) -> Vec<u32> {
    if !matches!(class_of(goal), Some(Class::Complex | Class::Chain)) {
        return Vec::new();
    }
    let begin = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
    let end = get_from_memory::<u32>(goal + group_offsets::CHILDREN + 4);
    if begin == 0 {
        return Vec::new();
    }
    (0..(end - begin) >> 2).map(|index| get_from_memory::<u32>(begin + index * 4)).collect()
}

fn set_state(goal: u32, state: i32) {
    match class_of(goal) {
        Some(Class::Simple) => save_to_memory(goal + simple_offsets::STATE, state),
        Some(Class::Complex | Class::Chain) => save_to_memory(goal + group_offsets::STATE, state),
        Some(Class::Timer) => save_to_memory(goal + timer_offsets::STATE, state),
        _ => {}
    }
}

/// Every goal of the fixture, by label. Built by the port so group child vectors are Rust-owned, and destroyed on drop.
struct Goals {
    all: Vec<(&'static str, u32)>,
    _configs: Vec<LoadedConfig>,
}

impl Drop for Goals {
    fn drop(&mut self) {
        for &(_, goal) in &self.all {
            destroy(true, goal, 1);
        }
    }
}

fn build_goals() -> Result<Goals, String> {
    let config = config_with_children(
        DISPLAY_CONFIG,
        &[
            ("{AND_CHILDREN}", &["shown", "shown_second", "hidden"]),
            ("{CHAIN_CHILDREN}", &["plain", "shown", "shown_second"]),
            ("{NESTED_CHILDREN}", &["and_group", "hidden", "shown"]),
        ],
    )?;
    let timer_config = LoadedConfig::new(TIMER_CONFIG)?;
    let bare_timer_config = LoadedConfig::new(TIMER_NO_TEXT_CONFIG)?;
    let mut all = Vec::new();
    for section in ["shown", "hidden", "plain", "and_group", "chain_group", "nested_group", "empty_group"] {
        let label: &'static str = Box::leak(section.to_string().into_boxed_str());
        let goal = create(true, config.address(), leak_name(section));
        if goal == 0 {
            return Err(format!("port built no goal for section {section}"));
        }
        all.push((label, goal));
    }
    all.push(("timer", construct(true, Build::Timer, timer_config.address(), 0)));
    all.push(("timer_no_text", construct(true, Build::Timer, bare_timer_config.address(), 0)));
    Ok(Goals { all, _configs: vec![config, timer_config, bare_timer_config] })
}

/// Sets the state of every direct child of `goal` from the two-bit fields of `code`.
fn assign_child_states(goal: u32, code: u32) {
    for (index, child) in children_of(goal).into_iter().enumerate() {
        if child != 0 {
            set_state(child, ((code >> (2 * index)) & 3) as i32);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Probe {
    text_pointer: u32,
    text: Option<Vec<u8>>,
    icon: Option<Vec<u8>>,
}

fn probe(goal: u32) -> Probe {
    let text_pointer = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(goal, SLOT_GET_TEXT)(goal) };
    let icon_pointer = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(goal, SLOT_GET_ICON_NAME)(goal) };
    Probe { text_pointer, text: text_at(text_pointer), icon: text_at(icon_pointer) }
}

fn display(goal: u32, list: u32) -> Vec<listbox_recorder::AddedRow> {
    listbox_recorder::begin_capture();
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(goal, SLOT_DISPLAY_GOAL)(goal, list) };
    listbox_recorder::end_capture()
}

fn test_icons() -> IconTable {
    IconTable::replace([c"icon_pending", c"icon_complete", c"icon_failed", c"icon_timeout"])
}

/// ZTSCENARIODISPLAY_DETOURS_ENABLED: the nine display detours are installed.
pub(crate) fn run_ztscenariodisplay_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIODISPLAY_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures: Vec<String> = status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 9 {
        failures.push(format!("expected 9 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIODISPLAY_TEXT_REAL_VS_PORT: `getText` and `getIconName` of every goal class, over every state of the goal and, for the
/// groups, every state of the first three children. Text pointers/strings and icon strings are compared; out-of-range states are
/// checked port-only to confirm null is returned safely.
pub(crate) fn run_ztscenariodisplay_text_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIODISPLAY_TEXT_REAL_VS_PORT";
    let tracked_before = tracked_count();
    let goals = match build_goals() {
        Ok(goals) => goals,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let _icons = test_icons();
    let mut failures = Vec::new();
    let (mut with_text, mut without_text, mut icon_names) = (0, 0, 0);

    for &(label, goal) in &goals.all {
        if matches!(class_of(goal), Some(Class::Complex | Class::Chain)) {
            let begin = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
            if begin != 0 && !is_tracked(begin as usize) {
                failures.push(format!("{label}: group child buffer {begin:#x} is not Rust-tracked"));
            }
        }
        for state in 0..=3 {
            for code in 0..64u32 {
                if code != 0 && children_of(goal).is_empty() {
                    break;
                }
                set_state(goal, state);
                assign_child_states(goal, code);
                let outcomes: Vec<Probe> = poles().iter().map(|&(port, _)| with_display(port, || probe(goal))).collect();
                compare(&format!("{label} (state {state}, children {code:#x})"), &outcomes, &mut failures);
                if outcomes[1].text.is_some() {
                    with_text += 1;
                } else {
                    without_text += 1;
                }
                if outcomes[1].icon.is_some() {
                    icon_names += 1;
                }
            }
        }
    }
    if with_text == 0 || without_text == 0 || icon_names == 0 {
        failures.push(format!("the probes were vacuous: {with_text} with text, {without_text} without, {icon_names} icons"));
    }

    // Port-only bounds check: vanilla indexes `0x63e3c0` unchecked and may read garbage or fault outside `0..=3`,
    // whereas the port answers null.
    for &(label, goal) in &goals.all {
        if !matches!(class_of(goal), Some(Class::Simple | Class::Complex | Class::Chain)) {
            continue;
        }
        for state in [-1, 4, i32::MIN, i32::MAX] {
            set_state(goal, state);
            let icon_pointer = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(goal, SLOT_GET_ICON_NAME)(goal) };
            if icon_pointer != 0 {
                failures.push(format!("{label} (port OOB state {state}): expected null icon, got {icon_pointer:#x}"));
            }
        }
    }
    drop(goals);
    if tracked_count() != tracked_before {
        failures.push(format!("{} Rust buffers leaked by display text test", tracked_count().saturating_sub(tracked_before)));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIODISPLAY_DISPLAY_GOAL_REAL_VS_PORT: `displayGoal` of every goal class into a fake list (the rows `UIListBox::addString`
/// would get, with their icon names and colours) and into a null list (no rows).
pub(crate) fn run_ztscenariodisplay_display_goal_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIODISPLAY_DISPLAY_GOAL_REAL_VS_PORT";
    let tracked_before = tracked_count();
    let goals = match build_goals() {
        Ok(goals) => goals,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let _icons = test_icons();
    let mut failures = Vec::new();
    let mut row_counts = Vec::new();

    for &(label, goal) in &goals.all {
        if matches!(class_of(goal), Some(Class::Complex | Class::Chain)) {
            let begin = get_from_memory::<u32>(goal + group_offsets::CHILDREN);
            if begin != 0 && !is_tracked(begin as usize) {
                failures.push(format!("{label}: group child buffer {begin:#x} is not Rust-tracked"));
            }
        }
        for list in [FAKE_LIST, 0] {
            for state in 0..=3 {
                for code in [0u32, 1, 0x15, 0x2a, 0x3f] {
                    set_state(goal, state);
                    assign_child_states(goal, code);
                    let outcomes: Vec<Vec<listbox_recorder::AddedRow>> = poles().iter().map(|&(port, _)| with_display(port, || display(goal, list))).collect();
                    compare(&format!("{label} (list {list:#x}, state {state}, children {code:#x})"), &outcomes, &mut failures);
                    if list == 0 && !outcomes[1].is_empty() {
                        failures.push(format!("{label}: a null list still got {} rows", outcomes[1].len()));
                    }
                    if list != 0 {
                        row_counts.push(outcomes[1].len());
                    }
                }
            }
        }
    }
    if row_counts.iter().max().copied().unwrap_or(0) < 3 || row_counts.iter().min().copied().unwrap_or(1) > 0 {
        failures.push(format!("the row counts did not span 0 to 3 or more: max {:?}, min {:?}", row_counts.iter().max(), row_counts.iter().min()));
    }
    drop(goals);
    if tracked_count() != tracked_before {
        failures.push(format!("{} Rust buffers leaked by displayGoal test", tracked_count().saturating_sub(tracked_before)));
    }
    finish_test(test_name, failures, failure_log)
}

const ICON_CONFIGS: [&str; 6] = [
    "[desc]\niconp=pend\niconc=comp\niconf=fail\n",
    "[desc]\niconp=only_pending\n",
    "[desc]\niconc=only_complete\niconf=fail_too\n",
    "[desc]\nname=3\n",
    "[other]\niconp=wrong_section\n",
    "[desc]\niconp=\niconc=\niconf=\n",
];

/// ZTSCENARIODISPLAY_SET_ICONS_REAL_VS_PORT: `setIcons` over configs with all, some and none of the three icon keys, from a table
/// that starts full of stale entries; `setIcons` and `getIconName` are switched together per pole so each reads its own storage
/// (vanilla `0x63e3c0` vs Rust's interned icon table). The four entries are compared by string content, the fourth must repeat
/// the second, vanilla's table must stay untouched in the port pole, and previously returned port pointers must stay valid across
/// later `setIcons` calls.
pub(crate) fn run_ztscenariodisplay_set_icons_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIODISPLAY_SET_ICONS_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut configs = Vec::new();
    for text in ICON_CONFIGS {
        match LoadedConfig::new(text) {
            Ok(config) => configs.push(config),
            Err(e) => return finish_test(test_name, vec![e], failure_log),
        }
    }
    let probe_config = match LoadedConfig::new("[g]\nrulea=6\ntype=3\nvalue=1\n") {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let probe_goal = create(false, probe_config.address(), leak_name("g"));
    if probe_goal == 0 {
        return finish_test(test_name, vec!["vanilla built no probe goal".to_string()], failure_log);
    }

    let stale = [c"stale0", c"stale1", c"stale2", c"stale3"];
    let stale_vanilla = stale.map(|s| s.as_ptr() as u32);
    let _restore = IconTable::replace(stale);
    let mut set_entries = 0;

    for (index, config) in configs.iter().enumerate() {
        let mut outcomes = Vec::new();
        for (port, _) in poles() {
            IconTable::fill(stale);
            let (words, via_getter) = with_display(port, || {
                unsafe { SET_ICONS.hooked()(config.address() as *const std::ffi::c_void) };
                let words = if port { IconTable::rust_words() } else { IconTable::vanilla_words() };
                let via_getter: [u32; 4] = std::array::from_fn(|state| {
                    set_state(probe_goal, state as i32);
                    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(probe_goal, SLOT_GET_ICON_NAME)(probe_goal) }
                });
                (words, via_getter)
            });
            if words != via_getter {
                failures.push(format!(
                    "config {index} ({}): table words {words:#x?} disagreed with getIconName {via_getter:#x?}",
                    if port { "port" } else { "real" }
                ));
            }
            if port && IconTable::vanilla_words() != stale_vanilla {
                failures.push(format!("config {index} (port): setIcons modified vanilla's 0x63e3c0 table"));
            }
            let contents: Vec<Option<Vec<u8>>> = words.iter().map(|&word| text_at(word)).collect();
            if words[3] != words[1] {
                failures.push(format!("config {index} ({}): entry 3 is {:#x}, not entry 1's {:#x}", if port { "port" } else { "real" }, words[3], words[1]));
            }
            outcomes.push(contents);
        }
        set_entries += outcomes[1].iter().filter(|entry| entry.is_some()).count();
        compare(&format!("setIcons config {index}"), &outcomes, &mut failures);
    }
    if set_entries < 8 {
        failures.push(format!("only {set_entries} icon entries were set over all configs"));
    }

    // Port pointer lifetime check: pointers returned before later `setIcons` calls stay valid.
    unsafe { SET_ICONS.hooked()(configs[0].address() as *const std::ffi::c_void) };
    let first_ptrs = IconTable::rust_words();
    unsafe { SET_ICONS.hooked()(configs[1].address() as *const std::ffi::c_void) };
    unsafe { SET_ICONS.hooked()(configs[3].address() as *const std::ffi::c_void) };
    let expected_first = [Some(b"pend".to_vec()), Some(b"comp".to_vec()), Some(b"fail".to_vec()), Some(b"comp".to_vec())];
    let after_overwrite: Vec<Option<Vec<u8>>> = first_ptrs.iter().map(|&ptr| text_at(ptr)).collect();
    if after_overwrite != expected_first {
        failures.push(format!("prior port icon pointers changed after later setIcons: got {after_overwrite:?}, expected {expected_first:?}"));
    }

    finish_test(test_name, failures, failure_log)
}

const TRIGGER_CONFIG: &str = "
[list]
{LIST}

[empty_list]
other=1

[msg_a]
trulea=1
truleb=2
targa=9211
targb=5

[msg_b]
trulea=1
truleb=3
targa=9212
targb=6

[msg_c]
trulea=1
truleb=4
targa=9211
targb=7
";

/// ZTSCENARIODISPLAY_MULTI_TRIGGER_REAL_VS_PORT: `multiTrigger` over lists of message goals, a list naming a missing section, an empty
/// list and a missing list; the messages shown are compared.
pub(crate) fn run_ztscenariodisplay_multi_trigger_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIODISPLAY_MULTI_TRIGGER_REAL_VS_PORT";
    let mut failures = Vec::new();
    let lists: [(&str, &[&str]); 4] =
        [("two", &["msg_a", "msg_b"]), ("three", &["msg_c", "msg_a", "msg_b"]), ("missing section", &["msg_a", "no_such_section", "msg_b"]), ("single", &["msg_b"])];
    let mut shown = 0;
    for (label, names) in lists {
        let config = match config_with_children(TRIGGER_CONFIG, &[("{LIST}", names)]) {
            Ok(config) => config,
            Err(e) => return finish_test(test_name, vec![e], failure_log),
        };
        for (section, key) in [("list", "child"), ("empty_list", "child"), ("no_such_list", "child"), ("list", "no_such_key")] {
            let (section, key) = (leak_name(section), leak_name(key));
            let outcomes: Vec<Vec<display_message_recorder::RecordedMessage>> = poles()
                .iter()
                .map(|&(port, _)| {
                    display_message_recorder::begin_capture();
                    with_display(port, || unsafe { MULTI_TRIGGER.hooked()(config.address() as *const std::ffi::c_void, section as *const i8, key as *const i8) });
                    display_message_recorder::end_capture()
                })
                .collect();
            shown += outcomes[1].len();
            compare(&format!("multiTrigger({label}, section {}, key {})", c_string_text(section), c_string_text(key)), &outcomes, &mut failures);
        }
    }
    if shown < 6 {
        failures.push(format!("only {shown} messages were shown over all runs"));
    }
    finish_test(test_name, failures, failure_log)
}

fn c_string_text(address: u32) -> String {
    String::from_utf8_lossy(&c_string_bytes(address)).into_owned()
}

fn element(id: i32) -> u32 {
    use openzt_detour::generated::bfuimgr::GET_ELEMENT_0;
    unsafe { GET_ELEMENT_0.hooked()(module_address(GLOBAL_BFUIMGR_RVA) as *const u32, id) as u32 }
}

fn is_ui_trigger_system_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::display::") || module_path.contains("::ztscenario::ui_triggers")
}

/// Switches `display` and `ui_triggers` detours together so `grayOutElement`/`hideElement` and `restoreUI` always
/// talk to the same backing table (vanilla `0x63e360` when `!port`, Rust `BTreeMap` when `port`).
fn with_ui_trigger_system<R>(port: bool, body: impl FnOnce() -> R) -> R {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            detour_toggles::set_enabled(true, is_ui_trigger_system_detour);
        }
    }
    let _restore = (!port).then(|| {
        detour_toggles::set_enabled(false, is_ui_trigger_system_detour);
        Restore
    });
    body()
}

/// What `restoreUI` leaves behind.
#[derive(Clone, Debug, PartialEq, Eq)]
struct UiOutcome {
    flags: Vec<u32>,
    table_count: u32,
    global_trigger: u8,
    can_sell: u8,
    can_sell_flags: Option<u32>,
    ui_window: Vec<u8>,
}

fn read_ui_outcome(elements: &[u32], port: bool) -> UiOutcome {
    let (table_count, global_trigger) = if port {
        let (entries, installed) = ui_triggers_support::snapshot();
        (entries.len() as u32, u8::from(installed))
    } else {
        let tree = module_address(CHANGED_TREE_RVA);
        (get_from_memory::<u32>(tree + 4), get_from_memory::<u8>(module_address(GLOBAL_TRIGGER_RVA)))
    };
    let sell_element = element(CAN_SELL_ELEMENT);
    let window = module_address(GLOBAL_BFUIMGR_RVA) + UI_MGR_WINDOW;
    UiOutcome {
        flags: elements.iter().map(|&address| get_from_memory::<u32>(address + ELEMENT_FLAGS)).collect(),
        table_count,
        global_trigger,
        can_sell: get_from_memory::<u8>(module_address(CAN_SELL_RVA)),
        can_sell_flags: (sell_element != 0).then(|| get_from_memory::<u32>(sell_element + ELEMENT_FLAGS)),
        ui_window: (0..UI_MGR_WINDOW_LENGTH as u32).map(|offset| get_from_memory::<u8>(window + offset)).collect(),
    }
}

/// ZTSCENARIODISPLAY_RESTORE_UI_REAL_VS_PORT: `restoreUI` over a table filled by the UI trigger (gray out and hide on live elements),
/// an empty table, and a set "global trigger installed" flag: switches `display` and `ui_triggers` detours together per pole and
/// compares every element's flags word, the emptied table count, the cleared global-trigger flag, the can-sell flag and its element.
pub(crate) fn run_ztscenariodisplay_restore_ui_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIODISPLAY_RESTORE_UI_REAL_VS_PORT";
    let elements: Vec<i32> = (1000..0x10000).filter(|&id| element(id) != 0).take(4).collect();
    if elements.len() < 4 {
        return finish_test(test_name, vec![format!("the live UI holds only {} elements", elements.len())], failure_log);
    }
    let config = match LoadedConfig::new("[unused]\nkey=1\n") {
        Ok(config) => ManuallyDrop::new(config),
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = FakeObject::<class::ZtScenarioSimpleGoal>::new().leak();
    save_to_memory(goal + simple_offsets::CONFIG, config.address());
    let element_addresses: Vec<u32> = elements.iter().map(|&id| element(id)).collect();
    let originals: Vec<u32> = element_addresses.iter().map(|&address| get_from_memory::<u32>(address + ELEMENT_FLAGS)).collect();
    let can_sell = module_address(CAN_SELL_RVA);
    let saved_can_sell = get_from_memory::<u8>(can_sell);
    let sell_element = element(CAN_SELL_ELEMENT);
    let saved_sell_flags = (sell_element != 0).then(|| get_from_memory::<u32>(sell_element + ELEMENT_FLAGS));
    let global_trigger = module_address(GLOBAL_TRIGGER_RVA);
    let saved_global_trigger = get_from_memory::<u8>(global_trigger);
    let (saved_rust_entries, saved_rust_installed) = ui_triggers_support::snapshot();
    let mut failures = Vec::new();
    let mut changed_runs = 0;

    let fire = |kind: i32, id: i32| {
        save_to_memory(goal + simple_offsets::TRULEA, 2i32);
        save_to_memory(goal + simple_offsets::TRULEB, kind);
        save_to_memory(goal + simple_offsets::TARGA, id);
        save_to_memory(goal + simple_offsets::TARGB, 0i32);
        unsafe { TRIGGER.hooked()(goal as *const u32, true) };
    };

    for (label, actions) in [
        ("gray out two", vec![(3, 0), (3, 1)]),
        ("gray out all, hide one", vec![(3, 0), (3, 1), (3, 2), (3, 3), (7, 2)]),
        ("hide two", vec![(7, 1), (7, 3)]),
        ("nothing recorded", vec![]),
        ("missing element", vec![(3, usize::MAX)]),
    ] {
        for global_trigger_set in [false, true] {
            for can_sell_start in [0u8, 1] {
                let mut outcomes = Vec::new();
                for round in 0..3 {
                    let pole = round == 2;
                    for (&address, &original) in element_addresses.iter().zip(&originals) {
                        save_to_memory(address + ELEMENT_FLAGS, original & !0x8_0011);
                    }
                    // Clear both tables and let the UI's own bookkeeping settle (hiding acts on children too).
                    unsafe { RESTORE_UI.vanilla()() };
                    ui_triggers_support::clear();
                    with_ui_trigger_system(pole, || {
                        for &(kind, index) in &actions {
                            fire(kind, elements.get(index).copied().unwrap_or(NO_MATCH));
                        }
                    });
                    save_to_memory(can_sell, can_sell_start);
                    if pole {
                        save_to_memory(global_trigger, 0u8);
                        ui_triggers_support::set_callback_installed(global_trigger_set);
                    } else {
                        save_to_memory(global_trigger, global_trigger_set as u8);
                    }
                    let triggered: Vec<u32> = element_addresses.iter().map(|&address| get_from_memory::<u32>(address + ELEMENT_FLAGS)).collect();
                    with_ui_trigger_system(pole, || unsafe { RESTORE_UI.hooked()() });
                    if pole {
                        let vanilla_count = get_from_memory::<u32>(module_address(CHANGED_TREE_RVA) + 4);
                        let vanilla_installed = get_from_memory::<u8>(global_trigger);
                        if vanilla_count != 0 || vanilla_installed != 0 {
                            failures.push(format!("{label}: port pole touched vanilla table (count={vanilla_count}, installed={vanilla_installed})"));
                        }
                    }
                    if round > 0 {
                        outcomes.push(read_ui_outcome(&element_addresses, pole));
                        if triggered != outcomes.last().expect("outcome").flags {
                            changed_runs += 1;
                        }
                    }
                }
                compare(&format!("restoreUI({label}, global trigger {global_trigger_set}, can-sell {can_sell_start})"), &outcomes, &mut failures);
                if outcomes[1].table_count != 0 {
                    failures.push(format!("{label}: the changed-element table kept {} entries", outcomes[1].table_count));
                }
                if outcomes[1].global_trigger != 0 || outcomes[1].can_sell != 1 {
                    failures.push(format!("{label}: global trigger {}, can-sell {} afterwards", outcomes[1].global_trigger, outcomes[1].can_sell));
                }
            }
        }
    }
    if changed_runs < 10 {
        failures.push(format!("only {changed_runs} runs had restoreUI change an element's flags"));
    }

    for (&address, &original) in element_addresses.iter().zip(&originals) {
        save_to_memory(address + ELEMENT_FLAGS, original);
    }
    save_to_memory(can_sell, saved_can_sell);
    save_to_memory(global_trigger, saved_global_trigger);
    ui_triggers_support::restore(&saved_rust_entries, saved_rust_installed);
    if let Some(flags) = saved_sell_flags {
        save_to_memory(sell_element + ELEMENT_FLAGS, flags);
    }
    finish_test(test_name, failures, failure_log)
}
