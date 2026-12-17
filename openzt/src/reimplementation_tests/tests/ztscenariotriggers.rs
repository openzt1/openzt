//! Live comparison tests for `ztscenario::triggers`: `ZTScenarioSimpleGoal::trigger`, its ten kinds and `doDialog`, run against
//! real vanilla over the loaded test zoo.
//!
//! A trigger is fired through the hooked `trigger` address on a goal block of the test's own, whose `trulea`, `truleb`, `targa` and
//! `targb` the test sets. The vanilla pole switches the trigger detours off, so the real dispatcher and kinds run; the port pole runs
//! the detours. What each run does is captured and compared: the messages (`display_message_recorder`), the dialogs and
//! confirmation prompts (`scenario_dialog_recorder`, which keeps them from blocking the battery), and the state the kind changes
//! (cash, entity type availability bytes, UI element flags, the entities of the world, research progress), restored after each run so
//! the poles start from the same place.
//!
//! The config the goals read sections from is the test's own in-memory `.cfg` (never a game file), built with the ids the live zoo
//! offers.
//!
//! Paths with side effects that cannot run for real (`UIElement::click` in `trigger02` kinds 1/2, `BFWorldMgr::unlockEntity`
//! in `trigger04` kind 10) are tested with `ui_click_recorder` and `unlock_entity_recorder` in dedicated tests below.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    ztapp::GET_APP,
    ztscenariosimplegoal::{DO_DIALOG, TRIGGER, TRIGGER01, TRIGGER02, TRIGGER03, TRIGGER04, TRIGGER05, TRIGGER06, TRIGGER07, TRIGGER08, TRIGGER09, TRIGGER10},
    bfuimgr::GET_ELEMENT_0,
    ztmapview::PREPARE_TO_DELETE_ENTITY,
    ztui_general::GET_MAPVIEW,
};

use crate::{
    detour_toggles,
    globals::{get_module_base, globals},
    reimplementation_tests::{
        display_message_recorder::{self, RecordedMessage},
        harness::finish_test,
        scenario_dialog_recorder,
        ui_click_recorder,
        unlock_entity_recorder,
    },
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::object_bytes,
    ztawardmgr::live_support as award_live_support,
    ztresearch::research_save_reimplementation::live_support as research_live_support,
    ztscenario::{goals::simple_offsets, triggers::live_support},
};

use super::{ztawardmgr::reset_awardmgr_both_sides, ztscenariogoals::LoadedConfig};

const GOAL_SIZE: usize = 0x50;
const NO_MATCH: i32 = 987_654;
const GAME_MGR_SIZE: usize = 0x11b0;

const WORLD_ENTITIES: u32 = 0x80;
const WORLD_TYPES: u32 = 0x98;
const TYPE_AVAILABLE: u32 = 0xcc;
const TYPE_NAME: u32 = 0xa4;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_POSITION: u32 = 0x114;
const ELEMENT_FLAGS: u32 = 0x7c;
const CAN_SELL_RVA: u32 = 0x0063_8856 - 0x40_0000;
const CAN_SELL_ELEMENT: i32 = 0xc27;
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;

fn is_trigger_detour(module_path: &str, _name: &str) -> bool {
    module_path.contains("::ztscenario::triggers::")
}

/// Switches the trigger detours off until dropped, so vanilla's dispatcher and kinds run.
struct VanillaTriggers;

impl VanillaTriggers {
    fn new() -> Self {
        detour_toggles::set_enabled(false, is_trigger_detour);
        VanillaTriggers
    }
}

impl Drop for VanillaTriggers {
    fn drop(&mut self) {
        detour_toggles::set_enabled(true, is_trigger_detour);
    }
}

fn with_triggers<R>(port: bool, body: impl FnOnce() -> R) -> R {
    let _vanilla = (!port).then(VanillaTriggers::new);
    body()
}

fn poles() -> [(bool, &'static str); 2] {
    [(false, "real"), (true, "port")]
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Captured {
    messages: Vec<RecordedMessage>,
    dialogs: Vec<String>,
}

/// Runs `body` with the message and dialog recorders on, under the given pole.
fn capture(port: bool, body: impl FnOnce()) -> Captured {
    with_triggers(port, || {
        display_message_recorder::begin_capture();
        scenario_dialog_recorder::begin_capture();
        body();
        let dialogs = scenario_dialog_recorder::end_capture();
        let messages = display_message_recorder::end_capture();
        Captured { messages, dialogs }
    })
}

/// A goal block of the test's own (leaked) whose `config` is the test config.
fn new_goal(config: u32) -> u32 {
    let goal = FakeObject::<class::ZtScenarioSimpleGoal>::new().leak();
    save_to_memory(goal + simple_offsets::CONFIG, config);
    goal
}

fn set_trigger(goal: u32, kind: i32, truleb: i32, targa: i32, targb: i32) {
    save_to_memory(goal + simple_offsets::TRULEA, kind);
    save_to_memory(goal + simple_offsets::TRULEB, truleb);
    save_to_memory(goal + simple_offsets::TARGA, targa);
    save_to_memory(goal + simple_offsets::TARGB, targb);
}

fn fire(goal: u32, completing: bool) {
    unsafe { TRIGGER.hooked()(goal as *const u32, completing) };
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn bfuimgr() -> *const u32 {
    (base() + GLOBAL_BFUIMGR_RVA) as *const u32
}

fn element(id: i32) -> u32 {
    unsafe { GET_ELEMENT_0.hooked()(bfuimgr(), id) as u32 }
}

fn snapshot(address: u32, length: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; length];
    unsafe { std::ptr::copy_nonoverlapping(address as *const u8, bytes.as_mut_ptr(), length) };
    bytes
}

fn restore(address: u32, bytes: &[u8]) {
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), address as *mut u8, bytes.len()) };
}

fn world() -> u32 {
    globals().ztworldmgr_ptr() as u32
}

fn world_types() -> Vec<u32> {
    let world = world();
    let (begin, end) = (get_from_memory::<u32>(world + WORLD_TYPES), get_from_memory::<u32>(world + WORLD_TYPES + 4));
    (0..end.wrapping_sub(begin) >> 2).map(|index| get_from_memory::<u32>(begin + index * 4)).filter(|&entity_type| entity_type != 0).collect()
}

fn world_entities() -> Vec<u32> {
    let world = world();
    let (begin, end) = (get_from_memory::<u32>(world + WORLD_ENTITIES), get_from_memory::<u32>(world + WORLD_ENTITIES + 4));
    (0..end.wrapping_sub(begin) >> 2).map(|index| get_from_memory::<u32>(begin + index * 4)).collect()
}

fn type_id(entity_type: u32) -> i32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, 0x20)(entity_type) as i32 }
}

fn is_animal_type(entity_type: u32) -> bool {
    let class_tag = crate::ztanimaltype::class_tag();
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, 0x1c)(entity_type, class_tag) & 0xff != 0 }
}

fn availability() -> Vec<u8> {
    world_types().into_iter().map(|entity_type| get_from_memory::<u8>(entity_type + TYPE_AVAILABLE)).collect()
}

fn set_availability(value: Option<u8>, saved: &[u8]) {
    for (index, entity_type) in world_types().into_iter().enumerate() {
        save_to_memory(entity_type + TYPE_AVAILABLE, value.unwrap_or(saved[index]));
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(label: &str, outcomes: &[T], failures: &mut Vec<String>) {
    if outcomes[0] != outcomes[1] {
        failures.push(format!("{label}: real {:?} vs port {:?}", outcomes[0], outcomes[1]));
    }
}

/// ZTSCENARIOTRIGGERS_DETOURS_ENABLED: the twelve trigger detours are installed.
pub(crate) fn run_ztscenariotriggers_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures: Vec<String> = status.iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();
    if status.len() != 12 {
        failures.push(format!("expected 12 detours, found {}", status.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// Up to `count` string ids whose text formats an integer (`%d`, no `%s`), or a string (`%s`, no `%d`): what the message triggers
/// pass their argument to, so a swapped or wrong argument shows in the text.
fn format_string_ids(wants_string: bool, count: usize) -> Vec<i32> {
    let app = unsafe { GET_APP.original()() };
    let mut buffer = [0u8; 512];
    let mut found = Vec::new();
    for id in 1u32..40_000 {
        let length = unsafe { LOAD_STRING.original()(app, id as *const u32, buffer.as_mut_ptr()) };
        let text = &buffer[..(length.max(0) as usize).min(buffer.len())];
        let has = |needle: &[u8]| text.windows(needle.len()).any(|window| window == needle);
        let (wanted, other): (&[u8], &[u8]) = if wants_string { (b"%s", b"%d") } else { (b"%d", b"%s") };
        if has(wanted) && !has(other) && text.iter().filter(|&&byte| byte == b'%').count() == 1 {
            found.push(id as i32);
            if found.len() == count {
                break;
            }
        }
    }
    found
}

fn empty_config() -> Result<LoadedConfig, String> {
    LoadedConfig::new("[unused]\nkey=1\n")
}

/// ZTSCENARIOTRIGGERS_MESSAGES_REAL_VS_PORT: the message trigger (kind 1), `doDialog`, the dispatcher's range and `trigger01` through
/// its own address.
pub(crate) fn run_ztscenariotriggers_messages_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_MESSAGES_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let mut failures = Vec::new();
    let mut shown = 0;
    let int_strings = format_string_ids(false, 3);
    if int_strings.is_empty() {
        failures.push("no string takes an integer argument".to_string());
    }

    for completing in [false, true] {
        for priority in [0, 2, 5] {
            for string_id in [9211, 1, 0].into_iter().chain(int_strings.iter().copied()) {
                for argument in [0, 3, 9211, 40_000] {
                    set_trigger(goal, 1, priority, string_id, argument);
                    let outcomes = poles().map(|(port, _)| capture(port, || fire(goal, completing)));
                    shown += outcomes[1].messages.len();
                    compare(&format!("trigger01(completing {completing}, priority {priority}, string {string_id}, argument {argument})"), &outcomes, &mut failures);
                    let direct = poles().map(|(port, _)| capture(port, || unsafe { TRIGGER01.hooked()(goal as *const u32, completing) }));
                    compare(&format!("TRIGGER01 direct(completing {completing}, priority {priority}, string {string_id}, argument {argument})"), &direct, &mut failures);
                }
            }
        }
    }
    if shown == 0 {
        failures.push("no message was ever shown, so nothing was compared".to_string());
    }

    for completing in [false, true] {
        for id in [i32::MIN, -5, 0, 1, 15, 77, i32::MAX] {
            let outcomes = poles().map(|(port, _)| capture(port, || unsafe { DO_DIALOG.hooked()(goal as *const u32, id, completing) }));
            if !completing && id > 0 && outcomes[1].dialogs != [id.to_string()] {
                failures.push(format!("doDialog({id}) recorded {:?}", outcomes[1].dialogs));
            }
            compare(&format!("doDialog({id}, completing {completing})"), &outcomes, &mut failures);
        }
    }

    for kind in [0, 11, 255, -1, i32::MIN] {
        set_trigger(goal, kind, 0, 77, 77);
        let outcomes = poles().map(|(port, _)| capture(port, || fire(goal, false)));
        compare(&format!("trigger kind {kind}"), &outcomes, &mut failures);
        if outcomes[1] != Captured::default() {
            failures.push(format!("trigger kind {kind} did something: {:?}", outcomes[1]));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOTRIGGERS_CASH_REAL_VS_PORT: the cash trigger (kind 3) over every `truleb`, amounts that round differently as floats,
/// and the message. Compares the whole `ZTGameMgr` (cash, donations and every statistic) after each run, then restores it.
pub(crate) fn run_ztscenariotriggers_cash_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_CASH_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let game_mgr = globals().ztgamemgr_ptr() as u32;
    let saved = snapshot(game_mgr, GAME_MGR_SIZE);
    let mut failures = Vec::new();
    let mut changed = 0;
    let money_strings = format_string_ids(true, 2);
    if money_strings.is_empty() {
        failures.push("no string takes a string argument".to_string());
    }

    for completing in [false, true] {
        for truleb in [0, 1, 2, 3, -1] {
            for amount in [0, 500, -250, 16_777_217, -2_000_000_000, 123_456_789] {
                for message in [0, 9211, -4].into_iter().chain(money_strings.iter().copied()) {
                    set_trigger(goal, 3, truleb, amount, message);
                    let mut outcomes = Vec::new();
                    for (port, _) in poles() {
                        restore(game_mgr, &saved);
                        let captured = capture(port, || fire(goal, completing));
                        outcomes.push((captured, snapshot(game_mgr, GAME_MGR_SIZE)));
                    }
                    restore(game_mgr, &saved);
                    if outcomes[0].1 != saved {
                        changed += 1;
                    }
                    if outcomes[0] != outcomes[1] {
                        let differing = outcomes[0].1.iter().zip(&outcomes[1].1).filter(|(a, b)| a != b).count();
                        failures.push(format!(
                            "trigger03(completing {completing}, truleb {truleb}, amount {amount}, message {message}): real {:?} vs port {:?}, {differing} game manager bytes differ",
                            outcomes[0].0, outcomes[1].0
                        ));
                    }
                }
            }
        }
    }
    if changed == 0 {
        failures.push("no run changed the game manager".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOTRIGGERS_AWARD_REAL_VS_PORT: the award trigger (kind 6): the earned set and the message, for an award that exists and
/// one that does not.
pub(crate) fn run_ztscenariotriggers_award_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_AWARD_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let earned_before = award_live_support::read_vanilla_earned_ids();
    let catalogue = award_live_support::read_vanilla_award_tree();
    let mut failures = Vec::new();
    let known: Vec<i32> = catalogue.iter().map(|&(id, _, _)| id).take(2).collect();
    if known.is_empty() {
        failures.push("the live zoo has no award catalogue to trigger".to_string());
    }
    let mut messaged = 0;
    let int_strings = format_string_ids(false, 2);

    for completing in [false, true] {
        for truleb in [0, 1, 7] {
            for award in known.iter().copied().chain([NO_MATCH, -3]) {
                for message in [0, 9211, -1].into_iter().chain(int_strings.iter().copied()) {
                    set_trigger(goal, 6, truleb, award, message);
                    let mut outcomes = Vec::new();
                    for (port, _) in poles() {
                        reset_awardmgr_both_sides();
                        let captured = capture(port, || fire(goal, completing));
                        outcomes.push((captured, award_live_support::read_vanilla_earned_ids()));
                    }
                    messaged += outcomes[1].0.messages.len();
                    if outcomes[0] != outcomes[1] {
                        failures.push(format!("trigger06(completing {completing}, truleb {truleb}, award {award}, message {message}): real {:?} vs port {:?}", outcomes[0], outcomes[1]));
                    }
                }
            }
        }
    }
    if messaged == 0 && !known.is_empty() {
        failures.push("no award message was ever shown".to_string());
    }

    reset_awardmgr_both_sides();
    for id in earned_before {
        unsafe { openzt_detour::generated::ztawardmgr::ADD_AWARD.original()(award_live_support::real_ptr(), id) };
    }
    finish_test(test_name, failures, failure_log)
}

/// A config of the test's own holding id-list sections (`[7001]`, `[7003]`, an empty `[7002]`) over the given type ids.
fn availability_config(ids: &[i32]) -> Result<LoadedConfig, String> {
    let list = |ids: &[i32]| ids.iter().map(|id| format!("id={id}\n")).collect::<String>();
    LoadedConfig::new(&format!("[7001]\n{}id={NO_MATCH}\n\n[7002]\nunused=1\n\n[7003]\n{}\n", list(ids), list(&ids[..1.min(ids.len())])))
}

/// ZTSCENARIOTRIGGERS_AVAILABILITY_REAL_VS_PORT: the availability triggers, kind 4 (one type id, every animal type, every type) and
/// kind 7 (a list of ids), from an all-locked and an all-unlocked start. Compares the availability byte of every type and the
/// messages and dialogs, then restores the bytes.
pub(crate) fn run_ztscenariotriggers_availability_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_AVAILABILITY_REAL_VS_PORT";
    let types = world_types();
    let animal = types.iter().copied().find(|&entity_type| is_animal_type(entity_type));
    let other = types.iter().copied().find(|&entity_type| !is_animal_type(entity_type));
    let (Some(animal), Some(other)) = (animal, other) else {
        return finish_test(test_name, vec!["the world has no animal type and a non-animal type".to_string()], failure_log);
    };
    let (animal_id, other_id) = (type_id(animal), type_id(other));
    let config = match availability_config(&[animal_id, other_id]) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let saved = availability();
    let mut failures = Vec::new();
    let mut changed_runs = 0;
    let message_strings: Vec<i32> = [77, 9211].into_iter().chain(format_string_ids(false, 1)).collect();

    let mut run = |kind: i32, truleb: i32, targa: i32, targb: i32, completing: bool, start: u8, failures: &mut Vec<String>| {
        set_trigger(goal, kind, truleb, targa, targb);
        let mut outcomes = Vec::new();
        for (port, _) in poles() {
            set_availability(Some(start), &saved);
            let captured = capture(port, || fire(goal, completing));
            outcomes.push((captured, availability()));
        }
        set_availability(None, &saved);
        if outcomes[0].1.iter().any(|&byte| byte != start) {
            changed_runs += 1;
        }
        if outcomes[0] != outcomes[1] {
            failures.push(format!(
                "trigger{kind:02}(truleb {truleb}, targa {targa}, targb {targb}, completing {completing}, start {start}): messages {:?} vs {:?}, availability differs: {}",
                outcomes[0].0, outcomes[1].0, outcomes[0].1 != outcomes[1].1
            ));
        }
    };

    for start in [0u8, 1] {
        for completing in [false, true] {
            for targb in message_strings.iter().copied() {
                for truleb in 0..=9 {
                    for targa in [animal_id, other_id, NO_MATCH] {
                        run(4, truleb, targa, targb, completing, start, &mut failures);
                    }
                }
                run(4, 10, 0, targb, completing, start, &mut failures);
                run(4, 10, -7, targb, completing, start, &mut failures);
                run(4, 11, animal_id, targb, completing, start, &mut failures);
                for truleb in [-1, 0, 1, 2, 3, 4, 5, 6] {
                    for section in [7001, 7002, 7003, 7999] {
                        run(7, truleb, section, targb, completing, start, &mut failures);
                    }
                }
            }
        }
    }
    if changed_runs < 100 {
        failures.push(format!("only {changed_runs} runs changed an availability byte"));
    }
    finish_test(test_name, failures, failure_log)
}

/// The first `count` element ids from 1000 up that the UI manager holds. Ids below that are the top-level containers and the
/// map view, whose show and hide re-lays out the whole UI and re-runs vanilla's placement over the map's tiles.
fn live_elements(count: usize) -> Vec<i32> {
    (1000..0x10000).filter(|&id| element(id) != 0).take(count).collect()
}

/// ZTSCENARIOTRIGGERS_UI_REAL_VS_PORT: the UI trigger (kind 2) over live UI elements: gray out, restore, hide, show, the same over an
/// id list, and the key-driven kind. Each element's flags word starts in each combination of the hidden and grayed bits and is
/// restored after every run. A click, and a missing element, only reach their dialog.
pub(crate) fn run_ztscenariotriggers_ui_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_UI_REAL_VS_PORT";
    let elements = live_elements(4);
    if elements.len() < 4 {
        return finish_test(test_name, vec![format!("the live UI holds only {} elements", elements.len())], failure_log);
    }
    let list = elements.iter().map(|id| format!("id={id}\n")).collect::<String>();
    let keys: String = elements.iter().zip(["d", "e", "h", "s"]).map(|(id, action)| format!("{id}={action}\n")).collect::<String>() + &format!("{NO_MATCH}=d\n{}=x\n", NO_MATCH + 1);
    let config = match LoadedConfig::new(&format!("[7101]\n{list}id={NO_MATCH}\n\n[7100]\n{keys}\n")) {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let element_addresses: Vec<u32> = elements.iter().map(|&id| element(id)).collect();
    let originals: Vec<u32> = element_addresses.iter().map(|&address| get_from_memory::<u32>(address + ELEMENT_FLAGS)).collect();
    let mut failures = Vec::new();
    let mut changed_runs = 0;

    let mut run = |label: &str, kind_args: (i32, i32, i32), completing: bool, variant: u32, failures: &mut Vec<String>| {
        let (truleb, targa, targb) = kind_args;
        set_trigger(goal, 2, truleb, targa, targb);
        let start: Vec<u32> = originals.iter().map(|&original| (original & !0x8_0001) | variant).collect();
        let measure = |port: bool| {
            for (&address, &flags) in element_addresses.iter().zip(&start) {
                save_to_memory(address + ELEMENT_FLAGS, flags);
            }
            let captured = capture(port, || fire(goal, completing));
            let flags: Vec<u32> = element_addresses.iter().map(|&address| get_from_memory::<u32>(address + ELEMENT_FLAGS)).collect();
            (captured, flags)
        };
        // Hiding an element also acts on its children, whose own state the flag restore below does not undo, so the first run
        // after a restore can differ from every later one whichever pole it is. One vanilla run first puts both poles on the
        // same footing.
        measure(false);
        let outcomes = [measure(false), measure(true)];
        let repeat = (outcomes[0] != outcomes[1]).then(|| [measure(false), measure(true)]);
        for (&address, &original) in element_addresses.iter().zip(&originals) {
            save_to_memory(address + ELEMENT_FLAGS, original);
        }
        if outcomes[0].1 != start {
            changed_runs += 1;
        }
        if outcomes[0] != outcomes[1] {
            failures.push(format!(
                "trigger02 {label}(truleb {truleb}, targa {targa}, targb {targb}, completing {completing}, flags {variant:#x}, start {start:x?}): real {:?} vs port {:?}; again: {:?}",
                outcomes[0], outcomes[1], repeat
            ));
        }
    };

    for completing in [false, true] {
        for variant in [0u32, 1, 0x8_0000, 0x8_0001] {
            for truleb in 3..=10 {
                for (index, id) in elements.iter().copied().chain([NO_MATCH]).enumerate() {
                    run(&format!("element {index}: "), (truleb, id, 77), completing, variant, &mut failures);
                }
            }
            for truleb in 12..=15 {
                for section in [7101, 7999] {
                    run("list: ", (truleb, section, 77), completing, variant, &mut failures);
                }
            }
            run("keys: ", (16, 7100, 77), completing, variant, &mut failures);
            run("keys, no section: ", (16, 7999, 77), completing, variant, &mut failures);
            for dialog in [0, 77] {
                run("dialog only: ", (0, 15, dialog), completing, variant, &mut failures);
                run("click, no element: ", (1, NO_MATCH, dialog), completing, variant, &mut failures);
                run("click, no element: ", (2, NO_MATCH, dialog), completing, variant, &mut failures);
                run("confirm: ", (0xb, 1234, dialog), completing, variant, &mut failures);
            }
            run("unknown kind: ", (17, 1, 77), completing, variant, &mut failures);
        }
    }
    if changed_runs < 50 {
        failures.push(format!("only {changed_runs} runs changed an element's flags"));
    }
    finish_test(test_name, failures, failure_log)
}

/// An entity added since `before`, if there is exactly one.
fn new_entity(before: &[u32]) -> Option<u32> {
    let after = world_entities();
    let added: Vec<u32> = after.into_iter().filter(|entity| !before.contains(entity)).collect();
    (added.len() == 1).then(|| added[0])
}

fn remove_world_entity(entity: u32) {
    let world = world();
    unsafe {
        PREPARE_TO_DELETE_ENTITY.hooked()(GET_MAPVIEW.hooked()(), entity as *const u32);
        virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(world, 0x1c)(world, entity, 1);
    }
}

/// An animal type whose subtype name is the `kind`th of trigger 5's three (`m`, `f`, `y`), skipping the first `skip` matches.
fn animal_type_for_kind(kind: i32, skip: usize) -> Option<u32> {
    let name: &[u8] = [b"m", b"f", b"y"][kind as usize];
    world_types().into_iter().filter(|&entity_type| is_animal_type(entity_type) && object_bytes(entity_type + TYPE_NAME) == name).nth(skip)
}

/// What a placed animal looks like to compare between poles.
#[derive(Debug, PartialEq)]
struct Placed {
    position: [i32; 3],
    entity_type: u32,
}

fn describe_new_animal(entity: u32) -> Placed {
    Placed {
        position: [get_from_memory(entity + ENTITY_POSITION), get_from_memory(entity + ENTITY_POSITION + 4), get_from_memory(entity + ENTITY_POSITION + 8)],
        entity_type: get_from_memory(entity + ENTITY_TYPE),
    }
}

/// Fires an animal trigger and removes whatever it added, returning what it did.
fn run_animal_trigger(port: bool, goal: u32, completing: bool) -> (Captured, usize, Option<Placed>) {
    let before = world_entities();
    let captured = capture(port, || fire(goal, completing));
    let after = world_entities();
    let placed = new_entity(&before).map(|entity| {
        let placed = describe_new_animal(entity);
        remove_world_entity(entity);
        placed
    });
    (captured, after.len() - before.len(), placed)
}

/// ZTSCENARIOTRIGGERS_ANIMAL_REAL_VS_PORT: the animal trigger (kind 5): for each of the three names and two species, the tile the animal
/// is placed on and the dialog; plus the cases that place nothing (restoring, `truleb` out of range, no matching type, and an
/// entrance whose surroundings hold no free tile, where the animal is destroyed). Added animals are removed afterwards.
pub(crate) fn run_ztscenariotriggers_animal_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_ANIMAL_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let mut failures = Vec::new();
    let mut placed_count = 0;

    for kind in 0..=2 {
        for skip in 0..2 {
            let Some(entity_type) = animal_type_for_kind(kind, skip) else {
                continue;
            };
            let id = type_id(entity_type);
            for dialog in [0, 77] {
                set_trigger(goal, 5, kind, id, dialog);
                let outcomes = poles().map(|(port, _)| run_animal_trigger(port, goal, false));
                if outcomes[1].2.is_some() {
                    placed_count += 1;
                }
                compare(&format!("trigger05(kind {kind}, type {id}, dialog {dialog})"), &outcomes, &mut failures);
            }
            set_trigger(goal, 5, kind, id, 77);
            let restoring = poles().map(|(port, _)| run_animal_trigger(port, goal, true));
            compare(&format!("trigger05 restoring (kind {kind}, type {id})"), &restoring, &mut failures);
            if restoring[1].1 != 0 {
                failures.push(format!("trigger05 restoring added entities for type {id}"));
            }
        }
    }
    if placed_count == 0 {
        failures.push("no animal was ever placed, so nothing was compared".to_string());
    }

    if let Some(entity_type) = animal_type_for_kind(0, 0) {
        let id = type_id(entity_type);
        for (truleb, targa) in [(3, id), (-1, id), (0, NO_MATCH), (0, 0), (1, NO_MATCH)] {
            set_trigger(goal, 5, truleb, targa, 77);
            let outcomes = poles().map(|(port, _)| run_animal_trigger(port, goal, false));
            compare(&format!("trigger05(kind {truleb}, type {targa})"), &outcomes, &mut failures);
            if outcomes[1].2.is_some() || outcomes[1].1 != 0 {
                failures.push(format!("trigger05(kind {truleb}, type {targa}) added an entity"));
            }
        }

        // Moving the entrance changes which rings the search walks, so the winning tile and the ties between tiles vary.
        let habitat_mgr = globals().zthabitatmgr_ptr() as u32;
        let (saved_x, saved_y) = (get_from_memory::<u32>(habitat_mgr + 0x10), get_from_memory::<u32>(habitat_mgr + 0x14));
        let (map_x, map_y) = (get_from_memory::<u32>(world() + 0x34), get_from_memory::<u32>(world() + 0x38));
        let mut distinct_tiles = std::collections::BTreeSet::new();
        set_trigger(goal, 5, 0, id, 77);
        for (x, y) in (-6i32..=6).step_by(2).flat_map(|dx| (-6i32..=6).step_by(2).map(move |dy| (dx, dy))).map(|(dx, dy)| (saved_x as i32 + dx, saved_y as i32 + dy)).chain([(0, 0), (1, 1)]) {
            if x < 0 || y < 0 || x >= map_x as i32 || y >= map_y as i32 {
                continue;
            }
            save_to_memory(habitat_mgr + 0x10, x as u32);
            save_to_memory(habitat_mgr + 0x14, y as u32);
            let outcomes = poles().map(|(port, _)| run_animal_trigger(port, goal, false));
            if let Some(placed) = &outcomes[1].2 {
                distinct_tiles.insert(placed.position);
            }
            compare(&format!("trigger05 with the entrance at ({x}, {y})"), &outcomes, &mut failures);
        }
        save_to_memory(habitat_mgr + 0x10, saved_x);
        save_to_memory(habitat_mgr + 0x14, saved_y);
        if distinct_tiles.len() < 3 {
            failures.push(format!("the moved entrances only ever placed the animal on {} distinct positions", distinct_tiles.len()));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOTRIGGERS_REMOVE_REAL_VS_PORT: the removal trigger (kind 8): an animal is placed (by real vanilla) for an animal type whose
/// type id, family, genus and species no other live entity shares, then removed by each of the four `truleb` and by values that
/// match nothing. Compares how many entities are left, the entity the trigger removed, and the dialog.
pub(crate) fn run_ztscenariotriggers_remove_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_REMOVE_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let mut failures = Vec::new();

    let live_values: Vec<[i32; 4]> = world_entities()
        .into_iter()
        .filter(|&entity| entity != 0)
        .filter_map(|entity| {
            let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
            (entity_type != 0).then(|| {
                let animal = is_animal_type(entity_type);
                let field = |offset| if animal { get_from_memory::<i32>(entity_type + offset) } else { i32::MIN };
                [type_id(entity_type), field(0x1e4), field(0x1e8), field(0x1ec)]
            })
        })
        .collect();
    let unique = |values: [i32; 4]| -> [bool; 4] { std::array::from_fn(|slot| live_values.iter().all(|live| live[slot] != values[slot])) };
    let candidates = (0..3).flat_map(|kind| (0..4).filter_map(move |skip| animal_type_for_kind(kind, skip).map(|entity_type| (kind, entity_type))));
    let fixture = candidates
        .map(|(kind, entity_type)| {
            let values = [type_id(entity_type), get_from_memory::<i32>(entity_type + 0x1e4), get_from_memory::<i32>(entity_type + 0x1e8), get_from_memory::<i32>(entity_type + 0x1ec)];
            (kind, values, unique(values))
        })
        .filter(|(_, _, unique)| unique[0])
        .max_by_key(|(_, _, unique)| unique.iter().filter(|&&unique| unique).count());
    let Some((kind, values, unique_slots)) = fixture else {
        return finish_test(test_name, vec!["no animal type has a type id no live entity shares".to_string()], failure_log);
    };
    let creator = new_goal(config.address());
    set_trigger(creator, 5, kind, values[0], 0);

    let mut removed_count = 0;
    let mut run = |truleb: i32, targa: i32, completing: bool, failures: &mut Vec<String>| {
        set_trigger(goal, 8, truleb, targa, 77);
        let mut outcomes = Vec::new();
        for (port, _) in poles() {
            let before = world_entities();
            let creation = capture(false, || fire(creator, false));
            let created = new_entity(&before);
            let Some(created) = created else {
                failures.push(format!("the fixture animal (type {}) was not placed ({creation:?})", values[0]));
                return;
            };
            let captured = capture(port, || fire(goal, completing));
            let still_there = world_entities().contains(&created);
            if still_there {
                remove_world_entity(created);
            }
            if world_entities().len() != before.len() {
                failures.push("the world's entity count did not return to its start".to_string());
            }
            outcomes.push((captured, still_there));
        }
        if !outcomes[1].1 {
            removed_count += 1;
        }
        if outcomes[0] != outcomes[1] {
            failures.push(format!("trigger08(truleb {truleb}, targa {targa}, completing {completing}): real {:?} vs port {:?}", outcomes[0], outcomes[1]));
        }
    };

    for completing in [false, true] {
        for (truleb, &value) in values.iter().enumerate() {
            if unique_slots[truleb] {
                run(truleb as i32, value, completing, &mut failures);
            }
            run(truleb as i32, NO_MATCH, completing, &mut failures);
        }
        run(4, values[0], completing, &mut failures);
        run(-1, values[0], completing, &mut failures);
    }
    if removed_count < 2 {
        failures.push(format!("only {removed_count} runs removed the fixture animal"));
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOTRIGGERS_SELL_RESEARCH_REAL_VS_PORT: the sell trigger (kind 9: the can-sell flag and its UI element, restored afterwards) and
/// the research trigger (kind 10, over a standalone manager made the global one for the call), each through the dispatcher and through
/// its own address.
pub(crate) fn run_ztscenariotriggers_sell_research_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_SELL_RESEARCH_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let goal = new_goal(config.address());
    let mut failures = Vec::new();

    let can_sell = base() + CAN_SELL_RVA;
    let sell_element = element(CAN_SELL_ELEMENT);
    let saved_flag = get_from_memory::<u8>(can_sell);
    let saved_flags = (sell_element != 0).then(|| get_from_memory::<u32>(sell_element + ELEMENT_FLAGS));
    for completing in [false, true] {
        for targa in [5, 1, 0, -1] {
            for dialog in [0, 77] {
                set_trigger(goal, 9, 0, targa, dialog);
                let mut outcomes = Vec::new();
                for (port, _) in poles() {
                    save_to_memory(can_sell, 9u8);
                    let captured = capture(port, || fire(goal, completing));
                    let flags = (sell_element != 0).then(|| get_from_memory::<u32>(sell_element + ELEMENT_FLAGS));
                    outcomes.push((captured, get_from_memory::<u8>(can_sell), flags));
                }
                if outcomes[1].1 != (targa > 0) as u8 {
                    failures.push(format!("trigger09(targa {targa}) left the can-sell flag at {}", outcomes[1].1));
                }
                compare(&format!("trigger09(targa {targa}, dialog {dialog}, completing {completing})"), &outcomes, &mut failures);
                let direct = poles().map(|(port, _)| capture(port, || unsafe { TRIGGER09.hooked()(goal as *const u32, completing) }));
                compare(&format!("TRIGGER09 direct(targa {targa}, dialog {dialog}, completing {completing})"), &direct, &mut failures);
            }
        }
    }
    save_to_memory(can_sell, saved_flag);
    if let (Some(flags), true) = (saved_flags, sell_element != 0) {
        save_to_memory(sell_element + ELEMENT_FLAGS, flags);
    }

    let branches = [research_live_support::GeneratedBranch {
        id: 1,
        current_funding_level: 0,
        funding_level_count: 0,
        categories: vec![research_live_support::GeneratedCategory {
            id: 1,
            enabled: 1,
            programs: vec![research_live_support::GeneratedProgram { id: 1, target_cost: 80.0, current_progress: 5.0, effect_kind_raw: -1 }],
        }],
    }];
    for targa in [5, 1, 0, -3] {
        for direct in [false, true] {
            set_trigger(goal, 10, 0, targa, 0);
            let mut progress = Vec::new();
            for (port, _) in poles() {
                let bits = research_live_support::with_standalone_mgr(&branches, |mgr| {
                    research_live_support::with_global_ztresearchmgr_ptr(mgr, |mgr| {
                        with_triggers(port, || unsafe {
                            if direct {
                                TRIGGER10.hooked()(goal as *const u32, false);
                            } else {
                                fire(goal, false);
                            }
                        });
                        mgr.branches().flat_map(|branch| branch.categories()).flat_map(|category| category.programs()).map(|program| program.current_progress().to_bits()).collect::<Vec<_>>()
                    })
                });
                progress.push(bits);
            }
            if progress[0] != progress[1] {
                failures.push(format!("trigger10(targa {targa}, direct {direct}): real {:?} vs port {:?}", progress[0], progress[1]));
            }
            if progress[1] != [(if targa > 0 { 80.0f32 } else { 5.0 }).to_bits()] {
                failures.push(format!("trigger10(targa {targa}) left progress {:?}", progress[1]));
            }
        }
    }

    // Every other kind through its own address, with a goal that matches nothing and is being restored.
    for (name, call) in [
        ("TRIGGER02", unsafe { TRIGGER02.hooked() }),
        ("TRIGGER03", unsafe { TRIGGER03.hooked() }),
        ("TRIGGER04", unsafe { TRIGGER04.hooked() }),
        ("TRIGGER05", unsafe { TRIGGER05.hooked() }),
        ("TRIGGER06", unsafe { TRIGGER06.hooked() }),
        ("TRIGGER07", unsafe { TRIGGER07.hooked() }),
        ("TRIGGER08", unsafe { TRIGGER08.hooked() }),
    ] {
        set_trigger(goal, 0, 100, NO_MATCH, 0);
        let entities = world_entities().len();
        let types = availability();
        let outcomes = poles().map(|(port, _)| capture(port, || unsafe { call(goal as *const u32, true) }));
        compare(&format!("{name} direct"), &outcomes, &mut failures);
        if world_entities().len() != entities || availability() != types {
            failures.push(format!("{name} direct changed the world"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOTRIGGERS_UNLOCK_ENTITY_REAL_VS_PORT: `trigger04` kind 10 (`BFWorldMgr::unlockEntity`) over valid live entity type
/// ids (and invalid ones) with `completing` false and true. `unlock_entity_recorder` records and swallows the call so the
/// player's ini is never modified.
pub(crate) fn run_ztscenariotriggers_unlock_entity_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_UNLOCK_ENTITY_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let types = world_types();
    let animal = types.iter().copied().find(|&entity_type| is_animal_type(entity_type));
    let other = types.iter().copied().find(|&entity_type| !is_animal_type(entity_type));
    let (Some(animal), Some(other)) = (animal, other) else {
        return finish_test(test_name, vec!["the world has no animal type and a non-animal type".to_string()], failure_log);
    };
    let valid_ids = [type_id(animal), type_id(other)];
    let goal = new_goal(config.address());
    let world_ptr = world();
    let mut failures = Vec::new();
    let mut total_recorded = 0usize;

    for &id in valid_ids.iter().chain(&[0, -7, NO_MATCH]) {
        for completing in [false, true] {
            for targb in [0, 77] {
                set_trigger(goal, 4, 10, id, targb);
                let mut outcomes = Vec::new();
                for (port, _) in poles() {
                    unlock_entity_recorder::begin_capture();
                    let captured = capture(port, || fire(goal, completing));
                    let unlocked = unlock_entity_recorder::end_capture();
                    if unlocked != [(world_ptr, id)] {
                        failures.push(format!(
                            "trigger04(kind 10, id {id}, targb {targb}, completing {completing}, port {port}): unlocked {unlocked:?}, expected [({world_ptr:#x}, {id})]"
                        ));
                    }
                    if port && valid_ids.contains(&id) {
                        total_recorded += unlocked.len();
                    }
                    outcomes.push((captured, unlocked));
                }
                compare(&format!("trigger04(kind 10, id {id}, targb {targb}, completing {completing})"), &outcomes, &mut failures);
            }
        }
    }
    if total_recorded == 0 {
        failures.push("no valid unlockEntity call was recorded".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTSCENARIOTRIGGERS_CLICK_REAL_VS_PORT: `trigger02` kinds 1 and 2 (`UIElement::click`) against real live UI elements and a
/// missing element, with `completing` false and true and dialogs enabled and disabled. Compares the element pointer and
/// duration passed to `UIElement::click` and the dialog that follows.
pub(crate) fn run_ztscenariotriggers_click_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENARIOTRIGGERS_CLICK_REAL_VS_PORT";
    let config = match empty_config() {
        Ok(config) => config,
        Err(e) => return finish_test(test_name, vec![e], failure_log),
    };
    let elements = live_elements(2);
    if elements.len() < 2 {
        return finish_test(test_name, vec![format!("the live UI holds only {} elements", elements.len())], failure_log);
    }
    let goal = new_goal(config.address());
    let mut failures = Vec::new();
    let mut total_clicks = 0usize;

    for truleb in [1, 2] {
        for completing in [false, true] {
            for dialog in [0, 77] {
                for id in elements.iter().copied().chain([NO_MATCH]) {
                    let elem_ptr = element(id);
                    set_trigger(goal, 2, truleb, id, dialog);
                    let mut outcomes = Vec::new();
                    for (port, _) in poles() {
                        ui_click_recorder::begin_capture();
                        let captured = capture(port, || fire(goal, completing));
                        let clicks = ui_click_recorder::end_capture();
                        let expected_clicks = if !completing && elem_ptr != 0 { vec![(elem_ptr, 0)] } else { Vec::new() };
                        let expected_dialogs = if !completing && dialog > 0 { vec![dialog.to_string()] } else { Vec::new() };
                        if clicks != expected_clicks {
                            failures.push(format!(
                                "trigger02(kind {truleb}, id {id}, dialog {dialog}, completing {completing}, port {port}): clicks {clicks:?}, expected {expected_clicks:?}"
                            ));
                        }
                        if captured.dialogs != expected_dialogs {
                            failures.push(format!(
                                "trigger02(kind {truleb}, id {id}, dialog {dialog}, completing {completing}, port {port}): dialogs {:?}, expected {expected_dialogs:?}",
                                captured.dialogs
                            ));
                        }
                        if port {
                            total_clicks += clicks.len();
                        }
                        outcomes.push((captured, clicks));
                    }
                    compare(&format!("trigger02(kind {truleb}, id {id}, dialog {dialog}, completing {completing})"), &outcomes, &mut failures);
                }
            }
        }
    }
    if total_clicks == 0 {
        failures.push("no UIElement::click call was recorded".to_string());
    }
    finish_test(test_name, failures, failure_log)
}
