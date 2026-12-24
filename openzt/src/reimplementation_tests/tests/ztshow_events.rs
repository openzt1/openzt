//! Real-vs-port comparisons for `ZTShow`'s event sends, scores and goal clearing (`ztshow/events.rs`). Each case runs
//! vanilla's body through `.vanilla()`, the Rust function and the hooked address over the same fixture, whose vtables
//! record every virtual call the method makes.
//!
//! - `ZTSHOW_EVENT_SENDS_REAL_VS_PORT`: the event sends, `doKeeperEvent`, `abortShow` and `abortCurrentItem`.
//! - `ZTSHOW_SCORES_REAL_VS_PORT`: satisfaction, rest bonus and the show-ended event.
//! - `ZTSHOW_ABOUT_TO_START_REAL_VS_PORT`: the run-up warning.
//! - `ZTSHOW_CLEAR_UNIT_GOALS_REAL_VS_PORT`: `clearUnitGoals` and `reinit`.
//! - `ZTSHOW_NUM_ITEMS_REAL_VS_PORT`: `ZTShowScriptState::getNumItems`.

use std::fmt::Debug;
use std::sync::Mutex;

use openzt_detour::generated::{
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztshow::{
        ABORT_CURRENT_ITEM, ABORT_SHOW, ABOUT_TO_START, CALCULATE_REST_BONUS, CALCULATE_SATISFACTION_PERCENT, CLEAR_UNIT_GOALS,
        DO_KEEPER_EVENT_0, DO_KEEPER_EVENT_1, REINIT, SEND_EVENT_GENERIC, SEND_EVENT_TO_UNIT, SEND_SHOW_ENDED_EVENT,
    },
    ztshowscriptstate::GET_NUM_ITEMS,
};

use super::std_containers::{base, Pole, POLES};
use super::ztshowscriptmgr::add_matching_item;
use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, ref_from_memory, save_to_memory};
use crate::vanilla_list;
use crate::ztshow::{self, find_or_insert_pending_script_node, live_support as show_live_support};
use crate::ztshowscriptmgr;
use crate::ztshowscriptstate::ZTShowScriptState;
use crate::ztshowstate;

pub(super) type Log = Vec<(&'static str, Vec<u32>)>;

pub(super) static LOG: Mutex<Log> = Mutex::new(Vec::new());
/// `(unit id, unit address)` pairs the fake world resolves.
pub(super) static UNITS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

pub(super) const UNIT_TYPE: u32 = 0x1234;
pub(super) const SHOW_ID: u16 = 0x51;

pub(super) fn record(kind: &'static str, values: &[u32]) {
    LOG.lock().unwrap().push((kind, values.to_vec()));
}

pub(super) fn take_log() -> Log {
    std::mem::take(&mut *LOG.lock().unwrap())
}

/// The words are cut to the widths `ZTShowInfo::sendEvent` reads.
pub(super) extern "thiscall" fn record_send(this: u32, event: u32, target: u32, category: u32, value: u32, value2: u32, flag: u32) {
    record("send", &[this, event & 0xffff, target, category & 0xff, value, value2 & 0xffff, flag & 0xffff]);
}

pub(super) extern "thiscall" fn record_stop(this: u32) -> u32 {
    record("stop", &[this]);
    0
}

extern "thiscall" fn record_state_init(this: u32) -> u32 {
    record("init", &[this]);
    1
}

pub(super) extern "thiscall" fn fake_get_unit(_world: u32, unit_id: u32) -> u32 {
    record("get_unit", &[unit_id]);
    UNITS.lock().unwrap().iter().find(|(id, _)| *id == unit_id).map_or(0, |&(_, unit)| unit)
}

/// The fake entity type's second word says whether it passes the check.
pub(super) extern "thiscall" fn fake_type_check(this: u32, tag: u32) -> bool {
    record("type_check", &[this, tag]);
    get_from_memory::<u32>(this + 4) != 0
}

extern "thiscall" fn record_clear_goal(this: u32) {
    record("clear_goal", &[this]);
}

/// A `ZTShow` over a standalone `ZTShowInfo`, with one script state filed under `STATE_UNIT`.
struct Fixture {
    show: FakeObject<class::ZtShow>,
    info: u32,
    state: Box<[u32; 5]>,
    _node: Box<[u32; 6]>,
    _header: Box<[u32; 6]>,
    _show_vtable: Box<[u32; 6]>,
    _info_vtable: Box<[u32; 4]>,
}

const STATE_UNIT: u32 = 0x777;

impl Fixture {
    fn new() -> Self {
        let mut show_vtable = Box::new([0u32; 6]);
        show_vtable[0x14 / 4] = record_stop as *const () as u32;
        let mut info_vtable = Box::new([0u32; 4]);
        info_vtable[0] = record_send as *const () as u32;

        let info = show_live_support::build_standalone_show_info();
        save_to_memory(info, info_vtable.as_ptr() as u32);

        let state = Box::new([0u32; 5]);
        let mut node = Box::new([0u32; 6]);
        node[4] = STATE_UNIT;
        node[5] = state.as_ptr() as u32;
        let mut header = Box::new([0u32; 6]);
        header[1] = node.as_ptr() as u32;

        let mut show = FakeObject::<class::ZtShow>::new();
        show[0] = show_vtable.as_ptr() as u32;
        show[0x10 / 4] = info;
        show[0x34 / 4] = header.as_ptr() as u32;
        Self { show, info, state, _node: node, _header: header, _show_vtable: show_vtable, _info_vtable: info_vtable }
    }

    fn this(&self) -> u32 {
        self.show.addr()
    }

    fn state_address(&self) -> u32 {
        self.state.as_ptr() as u32
    }

    fn set_state(&self, trick_index: u16, flag_e: u8, finished: u8) {
        save_to_memory(self.state_address() + 0xc, trick_index);
        save_to_memory(self.state_address() + 0xe, flag_e);
        save_to_memory(self.state_address() + 0xf, finished);
    }

    fn state_flags(&self) -> (u8, u8) {
        (get_from_memory(self.state_address() + 0xe), get_from_memory(self.state_address() + 0xf))
    }
}

/// Runs `body` with every detour of `ztshow`'s `show`, `events`, `tick`, `persistence` and `script_state` modules off,
/// so a vanilla body's calls into them reach vanilla too. The script, info, manager and state detours stay on. Do not
/// nest.
pub(super) fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
    const MODULES: [&str; 5] =
        ["ztshow::show::", "ztshow::events::", "ztshow::tick::", "ztshow::persistence::", "ztshow::script_state::"];
    let switched = crate::detour_toggles::set_enabled(false, |module, _| MODULES.iter().any(|part| module.contains(part)));
    let result = body();
    crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
    result
}

/// Runs `run` once per pole, reporting any pole that differs from vanilla, and returns vanilla's outcome.
pub(super) fn compare<T: PartialEq + Debug>(failures: &mut Vec<String>, what: &str, mut run: impl FnMut(Pole) -> T) -> T {
    let vanilla = with_vanilla(|| run(POLES[0]));
    for &pole in &POLES[1..] {
        let result = run(pole);
        if result != vanilla {
            failures.push(format!("{what}: vanilla {vanilla:x?}, {pole:?} {result:x?}"));
        }
    }
    vanilla
}

pub(super) fn expect<T: PartialEq + Debug>(failures: &mut Vec<String>, what: &str, actual: T, expected: T) {
    if actual != expected {
        failures.push(format!("{what}: got {actual:x?}, expected {expected:x?}"));
    }
}

pub(super) fn sent(info: u32, event: u32, target: u32, category: u32, value: u32, value2: u32) -> (&'static str, Vec<u32>) {
    ("send", vec![info, event, target, category, value, value2, 1])
}

pub(crate) fn run_ztshow_event_sends_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_EVENT_SENDS_REAL_VS_PORT";
    let mut failures = Vec::new();
    let fixture = Fixture::new();
    let (this, info) = (fixture.this(), fixture.info);
    take_log();

    for event in [0x2717u32, 0x1_2345] {
        let what = format!("sendEventGeneric({event:#x})");
        let log = compare(&mut failures, &what, |pole| {
            match pole {
                Pole::Vanilla => unsafe { SEND_EVENT_GENERIC.vanilla()(this as *const u32, event) },
                Pole::Port => ztshow::send_event_generic(this, event),
                Pole::Hooked => unsafe { SEND_EVENT_GENERIC.hooked()(this as *const u32, event) },
            }
            take_log()
        });
        expect(&mut failures, &what, log, vec![sent(info, event & 0xffff, 0, 0x57, 0, 0)]);
    }

    for (event, unit) in [(0x2723u16, 77u32), (0xffff, 0xffff_ffff)] {
        let what = format!("sendEventToUnit({event:#x}, {unit:#x})");
        let log = compare(&mut failures, &what, |pole| {
            match pole {
                Pole::Vanilla => unsafe { SEND_EVENT_TO_UNIT.vanilla()(this as *const u32, event, unit) },
                Pole::Port => ztshow::send_event_to_unit(this, event.into(), unit),
                Pole::Hooked => unsafe { SEND_EVENT_TO_UNIT.hooked()(this as *const u32, event, unit) },
            }
            take_log()
        });
        expect(&mut failures, &what, log, vec![sent(info, event.into(), unit, 0x55, 0, 0)]);
    }

    for (label, has_state, trick_index, finished) in
        [("null state", false, 3u16, 0u8), ("finished", true, 3, 1), ("running", true, 3, 0), ("no trick", true, 0xffff, 0)]
    {
        fixture.set_state(trick_index, 0, finished);
        let state = if has_state { fixture.state_address() } else { 0 };
        let what = format!("doKeeperEvent, {label}");
        let log = compare(&mut failures, &what, |pole| {
            match pole {
                Pole::Vanilla => unsafe { DO_KEEPER_EVENT_0.vanilla()(this as *const u32, 0x271f, state as *const u32) },
                Pole::Port => ztshow::do_keeper_event(this, 0x271f, state),
                Pole::Hooked => unsafe { DO_KEEPER_EVENT_0.hooked()(this as *const u32, 0x271f, state as *const u32) },
            }
            take_log()
        });
        let expected = if has_state && finished == 0 { vec![sent(info, 0x271f, 0, 0x4b, 0, trick_index.into())] } else { vec![] };
        expect(&mut failures, &what, log, expected);
    }

    for (label, unit, finished) in [("unknown unit", STATE_UNIT + 1, 0u8), ("finished", STATE_UNIT, 1), ("running", STATE_UNIT, 0)] {
        fixture.set_state(5, 0, finished);
        let what = format!("doKeeperEvent by unit, {label}");
        let log = compare(&mut failures, &what, |pole| {
            match pole {
                Pole::Vanilla => unsafe { DO_KEEPER_EVENT_1.vanilla()(this as *const u32, 0x2720, unit) },
                Pole::Port => ztshow::do_keeper_event_for_unit(this, 0x2720, unit),
                Pole::Hooked => unsafe { DO_KEEPER_EVENT_1.hooked()(this as *const u32, 0x2720, unit) },
            }
            take_log()
        });
        let expected = if unit == STATE_UNIT && finished == 0 { vec![sent(info, 0x2720, 0, 0x4b, 0, 5)] } else { vec![] };
        expect(&mut failures, &what, log, expected);
    }

    let outcome = compare(&mut failures, "abortShow", |pole| {
        let result = match pole {
            Pole::Vanilla => unsafe { ABORT_SHOW.vanilla()(this as *const u32) },
            Pole::Port => ztshow::abort_show(this),
            Pole::Hooked => unsafe { ABORT_SHOW.hooked()(this as *const u32) },
        };
        (result, take_log())
    });
    expect(&mut failures, "abortShow", outcome, (true, vec![sent(info, 0x2717, 0, 0x57, 0, 0), ("stop", vec![this])]));

    for (label, unit, reason) in [("unknown unit", STATE_UNIT + 1, 8u32), ("reason 1", STATE_UNIT, 1), ("reason 8", STATE_UNIT, 8)] {
        let what = format!("abortCurrentItem, {label}");
        let outcome = compare(&mut failures, &what, |pole| {
            fixture.set_state(2, 0, 0);
            let result = match pole {
                Pole::Vanilla => unsafe { ABORT_CURRENT_ITEM.vanilla()(this as *const u32, unit, reason) },
                Pole::Port => ztshow::abort_current_item(this, unit, reason).into(),
                Pole::Hooked => unsafe { ABORT_CURRENT_ITEM.hooked()(this as *const u32, unit, reason) },
            };
            (result & 0xff, fixture.state_flags(), take_log())
        });
        let expected = if unit == STATE_UNIT {
            (1, (1, 1), vec![sent(info, 0x2723, 0, 0x57, 0, 0), sent(info, 0x2723, unit, 0x55, 0, 0)])
        } else {
            (0, (0, 0), vec![])
        };
        expect(&mut failures, &what, outcome, expected);
    }

    finish_test(test_name, failures, failure_log)
}

/// A registered show script of `items` items, with a vanilla-layout object for `getScript` to return: its item list
/// at `+0x10` has a node per item, while the items themselves are in the script store. Unregisters and frees itself
/// on drop.
pub(super) struct Script {
    alloc: u32,
    pub(super) id: u16,
}

impl Script {
    pub(super) fn new(items: u16) -> Self {
        let alloc = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
        let id = ztshowscriptmgr::register_script(alloc, UNIT_TYPE).expect("a non-null script is registered");
        vanilla_list::construct(alloc + 0x10, vanilla_list::WORD_NODE_SIZE);
        for trick_id in 0..items {
            add_matching_item(alloc, UNIT_TYPE, 100 + trick_id);
            vanilla_list::push_back(get_from_memory(alloc + 0x10), 0);
        }
        ztshowscriptmgr::live_support::SCRIPT_OBJECTS.lock().unwrap().push((id, alloc));
        Self { alloc, id }
    }

    /// Appends an item of trick kind `kind` with its two scores.
    pub(super) fn add_scored_item(&self, kind: u32, satisfaction: u32, mirror: i32) {
        let mut item = ztshowscriptmgr::live_support::raw_item_with_mirror(UNIT_TYPE, 100, satisfaction, mirror as u32);
        item.sentinel = kind;
        ztshowscriptmgr::add_item(self.alloc, &item);
        vanilla_list::push_back(get_from_memory(self.alloc + 0x10), 0);
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        ztshowscriptmgr::live_support::SCRIPT_OBJECTS.lock().unwrap().retain(|&(id, _)| id != self.id);
        ztshowscriptmgr::unregister_script(self.alloc);
        vanilla_list::destroy(self.alloc + 0x10, vanilla_list::WORD_NODE_SIZE);
        unsafe { OPERATOR_DELETE.original()(self.alloc) };
    }
}

pub(crate) fn run_ztshow_scores_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_SCORES_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut fixture = Fixture::new();
    let (this, info) = (fixture.this(), fixture.info);
    let script = Script::new(5);
    save_to_memory(this + 0x4, script.id);
    let mut show_mgr = FakeObject::<class::ZtShowMgr>::new();
    let _show_mgr_global = GlobalOverride::install(global::ZT_SHOW_MGR, &show_mgr);
    take_log();

    // (tricks performed, ideal length bounds)
    let lengths: [(i32, u32, u32); 6] = [(3, 1, 10), (1, 3, 10), (5, 1, 2), (6, 1, 2), (1, 100, 200), (1, 500, 600)];
    // (satisfaction possible, satisfaction earned), with quotients that sit on a truncation boundary
    let sums: [(u32, u32); 14] = [
        (0, 0),
        (10, 0),
        (0, 5),
        (3, 1),
        (3, 2),
        (7, 7),
        (7, 9),
        (200, 100),
        (100, 29),
        (200, 58),
        (1000, 999),
        (0x0100_0001, 0x0100_0000),
        (0x7fff_ffff, 0x0123_4567),
        (0x8000_0001, 5),
    ];
    for (tricks, shortest, longest) in lengths {
        show_mgr[0x20 / 4] = shortest;
        show_mgr[0x24 / 4] = longest;
        fixture.show[0x28 / 4] = tricks as u32;
        for (possible, earned) in sums {
            fixture.show[0x2c / 4] = possible;
            fixture.show[0x30 / 4] = earned;
            let case = format!("{tricks} tricks in {shortest}..{longest}, {earned}/{possible}");

            let satisfaction = compare(&mut failures, &format!("calculateSatisfactionPercent, {case}"), |pole| match pole {
                Pole::Vanilla => unsafe { CALCULATE_SATISFACTION_PERCENT.vanilla()(this as *const u32) },
                Pole::Port => ztshow::calculate_satisfaction_percent(this),
                Pole::Hooked => unsafe { CALCULATE_SATISFACTION_PERCENT.hooked()(this as *const u32) },
            });
            let rest_bonus = compare(&mut failures, &format!("calculateRestBonus, {case}"), |pole| match pole {
                Pole::Vanilla => unsafe { CALCULATE_REST_BONUS.vanilla()(this as *const u32) },
                Pole::Port => ztshow::calculate_rest_bonus(this),
                Pole::Hooked => unsafe { CALCULATE_REST_BONUS.hooked()(this as *const u32) },
            });
            let log = compare(&mut failures, &format!("sendShowEndedEvent, {case}"), |pole| {
                match pole {
                    Pole::Vanilla => unsafe { SEND_SHOW_ENDED_EVENT.vanilla()(this as *const u32) },
                    Pole::Port => ztshow::send_show_ended_event(this),
                    Pole::Hooked => unsafe { SEND_SHOW_ENDED_EVENT.hooked()(this as *const u32) },
                }
                take_log()
            });
            let value2 = rest_bonus as u32 & 0xffff;
            expect(&mut failures, &format!("sendShowEndedEvent, {case}"), log, vec![sent(info, 0x2715, 0, 0x57, satisfaction, value2)]);

            // Lengths within the bounds, or beyond the script, carry no penalty.
            if tricks == 3 {
                let expected = match (possible, earned) {
                    (3, 1) => Some(33),
                    (7, 7) | (7, 9) => Some(100),
                    (200, 100) => Some(50),
                    (10, 0) | (0, 5) => Some(0),
                    _ => None,
                };
                if let Some(expected) = expected {
                    expect(&mut failures, &case, (satisfaction, rest_bonus), (expected, 100));
                }
            }
            if (tricks, shortest, possible, earned) == (1, 3, 200, 100) {
                expect(&mut failures, &case, (satisfaction, rest_bonus), (48, 98));
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_about_to_start_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_ABOUT_TO_START_REAL_VS_PORT";
    let mut failures = Vec::new();
    let fixture = Fixture::new();
    let (this, info) = (fixture.this(), fixture.info);

    let unit_types = Box::new([UNIT_TYPE]);
    save_to_memory(info + 0x50, unit_types.as_ptr() as u32);
    save_to_memory(info + 0x54, unit_types.as_ptr() as u32 + 4);
    let node = find_or_insert_pending_script_node(info, UNIT_TYPE).0;
    let script = Script::new(1);

    let mut ai_mgr = FakeObject::<class::ZtAiMgr>::new();
    let _ai_mgr_global = GlobalOverride::install(global::ZT_AI_MGR, &ai_mgr);
    let show_mgr = FakeObject::<class::ZtShowMgr>::new();

    const NOW: u32 = 1000;
    ai_mgr[0xec / 4] = NOW;
    // (label, scripted, frequency, start, show manager present, expected result, expected warning)
    let cases: [(&str, bool, u32, u32, bool, u32, u8); 11] = [
        ("no script", false, 100, NOW + 5, true, 6, 0),
        ("never scheduled", true, u32::MAX, NOW + 5, true, 0, 0),
        ("at the limit", true, 100, NOW + 60, true, 0, 1),
        ("past the limit", true, 100, NOW + 65, true, 0, 0),
        ("off the beat", true, 100, NOW + 7, true, 0, 0),
        ("starting now", true, 100, NOW, true, 0, 0),
        ("overdue", true, 100, NOW - 5, true, 0, 0),
        ("short frequency, inside", true, 10, NOW + 10, true, 0, 1),
        ("short frequency, outside", true, 10, NOW + 15, true, 0, 0),
        ("huge frequency", true, 0x8000_0000, NOW + 55, true, 0, 1),
        ("no show manager", true, 100, NOW + 5, false, 0, 0),
    ];
    for (label, scripted, frequency, start, has_show_mgr, result, warning) in cases {
        save_to_memory(node + 0x1c, if scripted { script.id } else { 0 });
        save_to_memory(info + 0x68, frequency);
        save_to_memory(info + 0x6c, start);
        let _show_mgr_global = GlobalOverride::install_addr(global::ZT_SHOW_MGR, if has_show_mgr { show_mgr.addr() } else { 0 });
        let outcome = compare(&mut failures, label, |pole| {
            let mut warn = 0xaau8;
            let out = &mut warn as *mut u8 as u32;
            let result = match pole {
                Pole::Vanilla => unsafe { ABOUT_TO_START.vanilla()(this as *const u32, out as *const bool) },
                Pole::Port => ztshow::about_to_start(this, out),
                Pole::Hooked => unsafe { ABOUT_TO_START.hooked()(this as *const u32, out as *const bool) },
            };
            (result, get_from_memory::<u8>(out))
        });
        expect(&mut failures, label, outcome, (result, warning));
    }

    // The fake vector is not the show info's to free.
    save_to_memory(info + 0x50, 0u32);
    save_to_memory(info + 0x54, 0u32);
    finish_test(test_name, failures, failure_log)
}

/// A unit whose vtable records `clearGoal` and whose type answers the trick-unit check with `eligible`.
struct Unit {
    object: FakeObject<class::AnyUnit>,
    entity_type: Box<[u32; 2]>,
    _vtable: Box<[u32; 0x60]>,
    _type_vtable: Box<[u32; 8]>,
}

impl Unit {
    fn new(eligible: bool, show_id: u16) -> Self {
        let mut vtable = Box::new([0u32; 0x60]);
        vtable[0x174 / 4] = record_clear_goal as *const () as u32;
        let mut type_vtable = Box::new([0u32; 8]);
        type_vtable[0x1c / 4] = fake_type_check as *const () as u32;
        let entity_type = Box::new([type_vtable.as_ptr() as u32, eligible as u32]);
        let mut object = FakeObject::<class::AnyUnit>::new();
        object[0] = vtable.as_ptr() as u32;
        object[0x128 / 4] = entity_type.as_ptr() as u32;
        object.write(0x254, show_id);
        Self { object, entity_type, _vtable: vtable, _type_vtable: type_vtable }
    }

    fn bytes(&self) -> (u8, u8) {
        (self.object.read(0x24f), self.object.read(0x250))
    }
}

pub(crate) fn run_ztshow_clear_unit_goals_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_CLEAR_UNIT_GOALS_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut fixture = Fixture::new();
    let (this, info) = (fixture.this(), fixture.info);
    fixture.show.write(0x6, SHOW_ID);

    let mut world_vtable = Box::new([0u32; 16]);
    world_vtable[0x2c / 4] = fake_get_unit as *const () as u32;
    let mut world = FakeObject::<class::ZtWorldMgr>::new();
    world[0] = world_vtable.as_ptr() as u32;
    let _world_global = GlobalOverride::install(global::ZT_WORLD_MGR, &world);

    let mut units = [Unit::new(true, SHOW_ID), Unit::new(true, SHOW_ID + 1), Unit::new(false, SHOW_ID), Unit::new(true, SHOW_ID)];
    *UNITS.lock().unwrap() = units.iter().enumerate().map(|(index, unit)| (10 + index as u32, unit.object.addr())).collect();
    let node = find_or_insert_pending_script_node(info, UNIT_TYPE).0;
    let sentinel: u32 = get_from_memory(node + 0x18);
    // Id 14 resolves to no unit.
    for id in [10u32, 11, 12, 14, 13] {
        vanilla_list::push_back(sentinel, id);
    }

    let reset_units = |units: &mut [Unit; 4]| {
        for (index, unit) in units.iter_mut().enumerate() {
            unit.object.write(0x24f, u8::from(index != 3));
            unit.object.write(0x250, 0u8);
        }
    };
    let expected_bytes = vec![(0u8, 1u8), (1, 0), (1, 0), (0, 1)];
    let calls = |log: &Log| log.iter().filter(|(kind, _)| *kind == "clear_goal" || *kind == "init").cloned().collect::<Log>();
    let cleared = vec![("clear_goal", vec![units[0].object.addr()]), ("clear_goal", vec![units[3].object.addr()])];
    let checked = vec![
        ("type_check", vec![units[0].entity_type.as_ptr() as u32, base() + ztshow::RVA_SHOW_TRICK_TYPE_CHECK]),
    ];
    take_log();

    let outcome = compare(&mut failures, "clearUnitGoals", |pole| {
        reset_units(&mut units);
        fixture.show[0x8 / 4] = UNIT_TYPE;
        match pole {
            Pole::Vanilla => unsafe { CLEAR_UNIT_GOALS.vanilla()(this as *const u32) },
            Pole::Port => ztshow::clear_unit_goals(this),
            Pole::Hooked => unsafe { CLEAR_UNIT_GOALS.hooked()(this as *const u32) },
        }
        (units.iter().map(Unit::bytes).collect::<Vec<_>>(), fixture.show[0x8 / 4], take_log())
    });
    expect(&mut failures, "clearUnitGoals units", outcome.0, expected_bytes.clone());
    expect(&mut failures, "clearUnitGoals unit type", outcome.1, 0);
    expect(&mut failures, "clearUnitGoals calls", calls(&outcome.2), cleared.clone());
    let first_check: Log = outcome.2.iter().filter(|(kind, _)| *kind == "type_check").take(1).cloned().collect();
    expect(&mut failures, "clearUnitGoals type check", first_check, checked);

    // `reinit` also empties the script-state map and re-initialises the embedded `ZTShowState`.
    let state = this + 0x18;
    ztshowstate::construct_show_state(state);
    let header: u32 = get_from_memory(this + 0x34);
    let mut state_vtable = Box::new([0u32; 1]);
    state_vtable[0] = record_state_init as *const () as u32;
    save_to_memory(state, state_vtable.as_ptr() as u32);

    let outcome = compare(&mut failures, "reinit", |pole| {
        reset_units(&mut units);
        fixture.show[0x8 / 4] = UNIT_TYPE;
        for key in [20u32, 10, 30] {
            let value = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
            unsafe { std::ptr::write_bytes(value as *mut u8, 0, 0x14) };
            let state_node = ztshowstate::find_or_insert_state_node(this + 0x34, key);
            save_to_memory(state_node + 0x14, value);
        }
        match pole {
            Pole::Vanilla => unsafe { REINIT.vanilla()(this as *const u32) },
            Pole::Port => ztshow::reinit(this),
            Pole::Hooked => unsafe { REINIT.hooked()(this as *const u32) },
        }
        let map = [
            get_from_memory::<u32>(this + 0x38),
            get_from_memory::<u32>(header + 0x4),
            get_from_memory::<u32>(header + 0x8).wrapping_sub(header),
            get_from_memory::<u32>(header + 0xc).wrapping_sub(header),
        ];
        (units.iter().map(Unit::bytes).collect::<Vec<_>>(), fixture.show[0x8 / 4], map, take_log())
    });
    expect(&mut failures, "reinit units", outcome.0, expected_bytes);
    expect(&mut failures, "reinit unit type and map", (outcome.1, outcome.2), (0, [0, 0, 0, 0]));
    let mut reinit_calls = cleared;
    reinit_calls.push(("init", vec![state]));
    expect(&mut failures, "reinit calls", calls(&outcome.3), reinit_calls);

    crate::vanilla_pool::free(header, 0x18);
    UNITS.lock().unwrap().clear();
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_num_items_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_NUM_ITEMS_REAL_VS_PORT";
    let mut failures = Vec::new();
    let scripts = [Script::new(0), Script::new(1), Script::new(3)];
    let cases = [
        ("no items", scripts[0].id, 0),
        ("one item", scripts[1].id, 1),
        ("three items", scripts[2].id, 3),
        ("missing script", 0xfffe, 0),
    ];
    for (label, script_id, expected) in cases {
        // `getNumItems` reads only the script id at `+0x4`.
        let mut state = [0u32; 5];
        state[1] = script_id.into();
        let this = state.as_mut_ptr() as u32;
        let count = compare(&mut failures, label, |pole| match pole {
            Pole::Vanilla => unsafe { GET_NUM_ITEMS.vanilla()(this as *const u32) },
            Pole::Port => unsafe { ref_from_memory::<ZTShowScriptState>(this as *const u32) }.get_num_items(),
            Pole::Hooked => unsafe { GET_NUM_ITEMS.hooked()(this as *const u32) },
        });
        expect(&mut failures, label, count, expected);
    }
    drop(scripts);
    finish_test(test_name, failures, failure_log)
}
