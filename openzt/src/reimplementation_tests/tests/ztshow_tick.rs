//! Real-vs-port comparisons for the running of a show (`ztshow/tick.rs`) and the trick functions it calls
//! (`ztshow/show.rs`). Each case runs vanilla's body through `.vanilla()`, the Rust function and the hooked address over
//! the same stage: a `ZTShow` with a standalone `ZTShowInfo`, a registered script and fake units, whose vtables record
//! every virtual call made.
//!
//! - `ZTSHOW_TRICK_EVENT_REAL_VS_PORT`: `doTrickEvent`'s scores and events.
//! - `ZTSHOW_DO_CURRENT_ITEM_REAL_VS_PORT`: `doCurrentItem`.
//! - `ZTSHOW_VALIDATE_ITEM_REAL_VS_PORT`: `validateItem`.
//! - `ZTSHOW_CURRENT_ITEM_REAL_VS_PORT`: `prepareCurrentItem` and `runCurrentItem`.
//! - `ZTSHOW_RUN_REAL_VS_PORT`: `run`'s refusals, and a whole show ticked until every unit is through its script.
//! - `ZTSHOW_STOP_REAL_VS_PORT`: `stop`, with its sound, message and rescheduling.
//! - `ZTSHOW_UPDATE_REAL_VS_PORT`: each way a tick of `update` can go.
//! - `ZTSHOW_TICK_LIVE`: the loaded zoo's show started and run to its end by `update`.

use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};

use openzt_detour::generated::ztshow::{
    DO_CURRENT_ITEM, DO_TRICK_EVENT, PREPARE_CURRENT_ITEM, RUN, STOP_1, UPDATE, VALIDATE_ITEM,
};

use super::std_containers::Pole;
use super::ztshow::find_real_show_tank_habitat;
use super::ztshow_events::{
    compare, expect, fake_get_unit, fake_type_check, record, record_send, record_stop, sent, take_log, Log, Script, SHOW_ID,
    UNITS, UNIT_TYPE,
};
use crate::globals::globals;
use crate::reimplementation_tests::display_message_recorder::{self, RecordedMessage};
use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list;
use crate::zthabitatmgr::intercept::GET_GATE_TILE_IN;
use crate::ztmegatilemgr::entity_type_matches;
use crate::ztshow::{self, find_or_insert_pending_script_node, live_support as show_live_support, RUN_CURRENT_ITEM_WITH_RESULT};
use crate::ztshowscriptstate;

const UNIT_IDS: [u32; 2] = [10, 11];
const KEEPER_ID: u32 = 99;
const KEEPER_TYPE: u32 = 0x2550;
const NOW: u32 = 1000;
const GATE_TILE: u32 = 0x1234_0000;

static VALIDATE_RESULT: AtomicU32 = AtomicU32::new(0);
static PERFORM_RESULT: AtomicU32 = AtomicU32::new(0);
static START_RESULT: AtomicU32 = AtomicU32::new(0);
static SOUND_LOADED: AtomicU32 = AtomicU32::new(0);
static UNIT_KIND: AtomicU32 = AtomicU32::new(0);

extern "thiscall" fn record_start(this: u32) -> u32 {
    record("start", &[this]);
    START_RESULT.load(Ordering::Relaxed)
}

extern "thiscall" fn record_show_events(this: u32, state: u32, show_id: u32) {
    record("show_events", &[this, get_from_memory(state + 0x8), show_id & 0xffff]);
}

extern "thiscall" fn record_perform(this: u32, trick: u32, show_id: u32) -> u32 {
    record("perform", &[this, trick & 0xffff, show_id & 0xffff]);
    PERFORM_RESULT.load(Ordering::Relaxed)
}

extern "thiscall" fn record_validate(this: u32, trick: u32, show_info_id: u32) -> u32 {
    record("validate", &[this, trick & 0xffff, show_info_id & 0xffff]);
    VALIDATE_RESULT.load(Ordering::Relaxed)
}

extern "thiscall" fn record_clear_goal(this: u32) {
    record("clear_goal", &[this]);
}

extern "thiscall" fn fake_get_type(_world: u32, type_id: u32) -> u32 {
    record("get_type", &[type_id]);
    UNIT_KIND.load(Ordering::Relaxed)
}

extern "thiscall" fn fake_get_entity(_world: u32, unit_id: u32, check_units: u32) -> u32 {
    record("get_entity", &[unit_id, check_units & 0xff]);
    UNITS.lock().unwrap().iter().find(|(id, _)| *id == unit_id).map_or(0, |&(_, unit)| unit)
}

extern "thiscall" fn fake_is_exhibit(_habitat: u32) -> u32 {
    1
}

extern "thiscall" fn fake_sound_is_loaded(sound: u32) -> u32 {
    record("sound_loaded", &[sound]);
    SOUND_LOADED.load(Ordering::Relaxed)
}

extern "thiscall" fn fake_sound_play(sound: u32, position: u32) {
    record("sound_play", &[sound, position]);
}

struct Performer {
    object: FakeObject<class::AnyUnit>,
    entity_type: Box<[u32; 2]>,
    _vtable: Box<[u32; 0x90]>,
    _type_vtable: Box<[u32; 8]>,
}

impl Performer {
    fn new() -> Self {
        let mut vtable = Box::new([0u32; 0x90]);
        vtable[0x174 / 4] = record_clear_goal as *const () as u32;
        vtable[0x200 / 4] = record_show_events as *const () as u32;
        vtable[0x210 / 4] = record_perform as *const () as u32;
        vtable[0x218 / 4] = record_validate as *const () as u32;
        let mut type_vtable = Box::new([0u32; 8]);
        type_vtable[0x1c / 4] = fake_type_check as *const () as u32;
        let entity_type = Box::new([type_vtable.as_ptr() as u32, 1]);
        let mut object = FakeObject::<class::AnyUnit>::new();
        object[0] = vtable.as_ptr() as u32;
        object[0x128 / 4] = entity_type.as_ptr() as u32;
        object.write(0x254, SHOW_ID);
        Self { object, entity_type, _vtable: vtable, _type_vtable: type_vtable }
    }
}

/// What a call can change on the stage.
type Snapshot = (Vec<u32>, Vec<Option<(u16, [u8; 6])>>, u32);

struct Stage {
    show: FakeObject<class::ZtShow>,
    info: u32,
    node: u32,
    script: Script,
    units: [Performer; 2],
    habitat: FakeObject<class::ZtTankExhibit>,
    ai_mgr: FakeObject<class::ZtAiMgr>,
    show_mgr: FakeObject<class::ZtShowMgr>,
    _world: FakeObject<class::ZtWorldMgr>,
    _globals: [GlobalOverride; 3],
    schedule: Box<[u32; 1]>,
    _show_vtable: Box<[u32; 6]>,
    _info_vtable: Box<[u32; 4]>,
    _world_vtable: Box<[u32; 16]>,
    _habitat_vtable: Box<[u32; 16]>,
}

impl Stage {
    /// A two-trick script performed by two units, with a keeper, in a filled tank.
    fn new() -> Self {
        let mut show_vtable = Box::new([0u32; 6]);
        show_vtable[0x10 / 4] = record_start as *const () as u32;
        show_vtable[0x14 / 4] = record_stop as *const () as u32;
        let mut info_vtable = Box::new([0u32; 4]);
        info_vtable[0] = record_send as *const () as u32;
        let mut world_vtable = Box::new([0u32; 16]);
        world_vtable[0xc / 4] = fake_get_type as *const () as u32;
        world_vtable[0x24 / 4] = fake_get_entity as *const () as u32;
        world_vtable[0x2c / 4] = fake_get_unit as *const () as u32;
        let mut habitat_vtable = Box::new([0u32; 16]);
        habitat_vtable[0x20 / 4] = fake_is_exhibit as *const () as u32;

        let script = Script::new(2);
        let units = [Performer::new(), Performer::new()];
        UNIT_KIND.store(units[0].entity_type.as_ptr() as u32, Ordering::Relaxed);

        let mut world = FakeObject::<class::ZtWorldMgr>::new();
        world[0] = world_vtable.as_ptr() as u32;
        let mut ai_mgr = FakeObject::<class::ZtAiMgr>::new();
        ai_mgr[0xec / 4] = NOW;
        let mut show_mgr = FakeObject::<class::ZtShowMgr>::new();
        // Trick score thresholds, then the ideal show lengths.
        for (offset, value) in [(0x8, 0), (0xc, 2), (0x10, 3), (0x20, 1), (0x24, 10)] {
            show_mgr[offset / 4] = value;
        }
        let globals = [
            GlobalOverride::install(global::ZT_WORLD_MGR, &world),
            GlobalOverride::install(global::ZT_AI_MGR, &ai_mgr),
            GlobalOverride::install(global::ZT_SHOW_MGR, &show_mgr),
        ];

        let info = show_live_support::build_standalone_show_info();
        save_to_memory(info, info_vtable.as_ptr() as u32);
        let schedule = Box::new([UNIT_TYPE]);
        save_to_memory(info + 0x50, schedule.as_ptr() as u32);
        save_to_memory(info + 0x54, schedule.as_ptr() as u32 + 4);
        save_to_memory(info + 0x70, 0x42u16);
        let node = find_or_insert_pending_script_node(info, UNIT_TYPE).0;
        let keepers = find_or_insert_pending_script_node(info, KEEPER_TYPE).0;
        for entry in [node, keepers] {
            save_to_memory(entry + 0x1e, 0xffffu16);
        }

        let mut habitat = FakeObject::<class::ZtTankExhibit>::new();
        habitat[0] = habitat_vtable.as_ptr() as u32;
        habitat[0x154 / 4] = c"Stage Tank".as_ptr() as u32;

        let mut show = FakeObject::<class::ZtShow>::new();
        ztshow::construct_show(show.addr());
        show[0] = show_vtable.as_ptr() as u32;

        let stage = Self {
            show,
            info,
            node,
            script,
            units,
            habitat,
            ai_mgr,
            show_mgr,
            _world: world,
            _globals: globals,
            schedule,
            _show_vtable: show_vtable,
            _info_vtable: info_vtable,
            _world_vtable: world_vtable,
            _habitat_vtable: habitat_vtable,
        };
        take_log();
        stage
    }

    fn this(&self) -> u32 {
        self.show.addr()
    }

    fn set_unit_list(&self, unit_type: u32, ids: &[u32]) {
        let node = find_or_insert_pending_script_node(self.info, unit_type).0;
        let sentinel: u32 = get_from_memory(node + 0x18);
        while get_from_memory::<u32>(sentinel) != sentinel {
            let first: u32 = get_from_memory(sentinel);
            let next: u32 = get_from_memory(first);
            save_to_memory(sentinel, next);
            save_to_memory(next + 4, sentinel);
            crate::vanilla_pool::free(first, vanilla_list::WORD_NODE_SIZE);
        }
        for &id in ids {
            vanilla_list::push_back(sentinel, id);
        }
    }

    /// Back to a running show whose units have not started their scripts.
    fn reset(&mut self) {
        VALIDATE_RESULT.store(0, Ordering::Relaxed);
        PERFORM_RESULT.store(0, Ordering::Relaxed);
        START_RESULT.store(0, Ordering::Relaxed);
        *UNITS.lock().unwrap() = UNIT_IDS.iter().zip(&self.units).map(|(&id, unit)| (id, unit.object.addr())).collect();
        for unit in &mut self.units {
            unit.object.write(0x254, SHOW_ID);
            unit.entity_type[1] = 1;
        }
        self.set_unit_list(UNIT_TYPE, &UNIT_IDS);
        self.set_unit_list(KEEPER_TYPE, &[KEEPER_ID]);
        save_to_memory(self.node + 0x1c, self.script.id);
        self.ai_mgr[0xec / 4] = NOW;

        let this = self.this();
        ztshow::clear_show_script_states(this);
        self.show.write(0x4, self.script.id);
        self.show.write(0x6, SHOW_ID);
        self.show[0x8 / 4] = UNIT_TYPE;
        self.show[0xc / 4] = KEEPER_TYPE;
        self.show[0x10 / 4] = self.info;
        for (offset, value) in [(0x1e, 0u8), (0x1f, 1), (0x20, 0)] {
            self.show.write(offset, value);
        }
        for offset in [0x28, 0x2c, 0x30] {
            self.show[offset / 4] = 0;
        }
        save_to_memory(self.info + 0x50, self.schedule.as_ptr() as u32);
        save_to_memory(self.info + 0x54, self.schedule.as_ptr() as u32 + 4);
        save_to_memory(self.info + 0x68, 100u32);
        save_to_memory(self.info + 0x6c, NOW + 500);
        save_to_memory(self.info + 0xa0, 0u32);
        save_to_memory(self.info + 0xa4, 0u32);
        self.habitat[0x164 / 4] = 0;
        self.habitat[0x188 / 4] = 1;
        for id in UNIT_IDS {
            ztshowscriptstate::create_show_script_state(this, id);
        }
        take_log();
    }

    fn state(&self, unit_id: u32) -> u32 {
        ztshow::get_show_script_state(self.this(), unit_id)
    }

    fn set_flag(&self, unit_id: u32, offset: u32, value: u8) {
        save_to_memory(self.state(unit_id) + offset, value);
    }

    fn set_trick(&self, unit_id: u32, trick: u16) {
        save_to_memory(self.state(unit_id) + 0xc, trick);
    }

    fn snapshot(&self) -> Snapshot {
        let this = self.this();
        let words = [0x4u32, 0x8, 0xc, 0x28, 0x2c, 0x30, 0x38]
            .iter()
            .map(|&offset| get_from_memory::<u32>(this + offset))
            .chain([0x1eu32, 0x1f, 0x20].iter().map(|&offset| u32::from(get_from_memory::<u8>(this + offset))))
            .chain([0x68u32, 0x6c, 0xa4].iter().map(|&offset| get_from_memory::<u32>(self.info + offset)))
            .collect();
        let states = UNIT_IDS
            .iter()
            .map(|&id| {
                let state = self.state(id);
                (state != 0).then(|| {
                    let flags = [0xeu32, 0xf, 0x10, 0x11, 0x12, 0x13].map(|offset| get_from_memory::<u8>(state + offset));
                    (get_from_memory(state + 0xc), flags)
                })
            })
            .collect();
        (words, states, get_from_memory(this + 0x38))
    }

    /// Between ticks, each unit acts on its state: a cued one gets into place, a performed trick finishes.
    fn units_act(&self) {
        for id in UNIT_IDS {
            let state = self.state(id);
            if state == 0 {
                continue;
            }
            if get_from_memory::<u8>(state + 0x12) != 0 {
                save_to_memory(state + 0xe, 1u8);
            } else if get_from_memory::<u8>(state + 0x10) != 0 {
                save_to_memory(state + 0x11, 1u8);
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        ztshow::clear_show_script_states(self.this());
        ztshow::destruct_show(self.this());
        // The fake schedule vector is not the show info's to free.
        save_to_memory(self.info + 0x50, 0u32);
        save_to_memory(self.info + 0x54, 0u32);
        UNITS.lock().unwrap().clear();
    }
}

fn kinds<'a>(log: &'a Log, kind: &'a str) -> impl Iterator<Item = &'a Vec<u32>> {
    log.iter().filter(move |(name, _)| *name == kind).map(|(_, values)| values)
}

/// The events sent, without the fake show info's address.
fn events(log: &Log) -> Vec<(u32, u32, u32)> {
    kinds(log, "send").map(|values| (values[1], values[2], values[3])).collect()
}

fn prepare(pole: Pole, show: u32, unit_id: u32, perform: u32) -> i32 {
    match pole {
        Pole::Vanilla => unsafe { PREPARE_CURRENT_ITEM.vanilla()(show as *const u32, unit_id, perform as *const bool) },
        Pole::Port => ztshow::prepare_current_item(show, unit_id, perform),
        Pole::Hooked => unsafe { PREPARE_CURRENT_ITEM.hooked()(show as *const u32, unit_id, perform as *const bool) },
    }
}

fn run_item(pole: Pole, show: u32, unit_id: u32) -> i32 {
    match pole {
        Pole::Vanilla => unsafe { RUN_CURRENT_ITEM_WITH_RESULT.vanilla()(show as *const u32, unit_id) },
        Pole::Port => ztshow::run_current_item(show, unit_id),
        Pole::Hooked => unsafe { RUN_CURRENT_ITEM_WITH_RESULT.hooked()(show as *const u32, unit_id) },
    }
}

fn run(pole: Pole, show: u32) -> i32 {
    match pole {
        Pole::Vanilla => unsafe { RUN.vanilla()(show as *const u32) },
        Pole::Port => ztshow::run_show(show),
        Pole::Hooked => unsafe { RUN.hooked()(show as *const u32) },
    }
}

fn stop(pole: Pole, show: u32) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { STOP_1.vanilla()(show as *const u32) },
        Pole::Port => ztshow::stop_show(show),
        Pole::Hooked => unsafe { STOP_1.hooked()(show as *const u32) },
    }
}

fn update(pole: Pole, show: u32) -> i32 {
    match pole {
        Pole::Vanilla => unsafe { UPDATE.vanilla()(show as *const u32) as i32 },
        Pole::Port => ztshow::update_show(show),
        Pole::Hooked => unsafe { UPDATE.hooked()(show as *const u32) as i32 },
    }
}

fn trick_event(pole: Pole, show: u32, state: u32) {
    match pole {
        Pole::Vanilla => unsafe { DO_TRICK_EVENT.vanilla()(show as *const u32, state as *const u32) },
        Pole::Port => ztshow::do_trick_event(show, state),
        Pole::Hooked => unsafe { DO_TRICK_EVENT.hooked()(show as *const u32, state as *const u32) },
    }
}

fn perform_item(pole: Pole, show: u32, unit_id: u32) -> i32 {
    match pole {
        Pole::Vanilla => unsafe { DO_CURRENT_ITEM.vanilla()(show as *const u32, unit_id) },
        Pole::Port => ztshow::do_current_item(show, unit_id),
        Pole::Hooked => unsafe { DO_CURRENT_ITEM.hooked()(show as *const u32, unit_id) },
    }
}

fn validate_trick(pole: Pole, show: u32, index: u16) -> i32 {
    match pole {
        Pole::Vanilla => unsafe { VALIDATE_ITEM.vanilla()(show as *const u32, index) as i32 },
        Pole::Port => ztshow::validate_item(show, index),
        Pole::Hooked => unsafe { VALIDATE_ITEM.hooked()(show as *const u32, index) as i32 },
    }
}

/// The tricks performed, and the satisfaction possible and earned, before `doTrickEvent`.
const SCORES: [u32; 3] = [5, 100, 200];
const SATISFACTION: u32 = 7;
/// A trick kind `doTrickEvent` scores, and the one it ignores.
const SCORED_KIND: u32 = 1;
const UNSCORED_KIND: u32 = 3;

struct TrickEventCase {
    label: &'static str,
    /// `ZTShowMgr`'s three score thresholds, `None` without a show manager.
    thresholds: Option<[i32; 3]>,
    mirror: i32,
    aborted: bool,
    /// The score event and its margin.
    event: Option<(u32, u32)>,
}

pub(crate) fn run_ztshow_trick_event_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_TRICK_EVENT_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut stage = Stage::new();

    const ORDERED: Option<[i32; 3]> = Some([10, 20, 30]);
    let band = |label, mirror, event, margin| TrickEventCase {
        label,
        thresholds: ORDERED,
        mirror,
        aborted: false,
        event: Some((event, margin)),
    };
    let cases = [
        band("negative score", -5, 0x272a, 15),
        band("under the low threshold", 9, 0x272a, 1),
        band("on the low threshold", 10, 0x272a, 0),
        band("over the low threshold", 11, 0x272b, 0),
        band("under the middle threshold", 19, 0x272b, 0),
        band("on the middle threshold", 20, 0x272c, 0),
        band("over the middle threshold", 21, 0x272c, 1),
        band("under the high threshold", 29, 0x272c, 9),
        band("on the high threshold", 30, 0x272d, 0),
        band("over the high threshold", 33, 0x272d, 3),
        // The low threshold is tested first, then the high one.
        TrickEventCase { thresholds: Some([25, 20, 15]), ..band("low before the others", 22, 0x272a, 3) },
        TrickEventCase { thresholds: Some([10, 35, 30]), ..band("high before middle", 32, 0x272d, 2) },
        TrickEventCase { label: "aborted", thresholds: ORDERED, mirror: 33, aborted: true, event: Some((0x272a, 0)) },
        TrickEventCase { label: "no show manager", thresholds: None, mirror: 33, aborted: false, event: None },
    ];

    let script = Script::new(0);
    for case in &cases {
        script.add_scored_item(SCORED_KIND, SATISFACTION, case.mirror);
    }
    let unscored = cases.len() as u16;
    script.add_scored_item(UNSCORED_KIND, SATISFACTION, 33);

    let mut run_case = |stage: &mut Stage, what: &str, script_id: u16, trick: u16, aborted: bool, has_state: bool, mgr: bool| {
        compare(&mut failures, what, |pole| {
            stage.reset();
            stage.show.write(0x4, script_id);
            stage.set_trick(10, trick);
            stage.set_flag(10, 0xf, u8::from(aborted));
            for (index, value) in SCORES.into_iter().enumerate() {
                stage.show[0x28 / 4 + index] = value;
            }
            let state = if has_state { stage.state(10) } else { 0 };
            let _no_mgr = (!mgr).then(|| GlobalOverride::install_addr(global::ZT_SHOW_MGR, 0));
            trick_event(pole, stage.this(), state);
            (stage.snapshot().0[3..6].to_vec(), take_log())
        })
    };

    let mut outcomes = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        if let Some(thresholds) = case.thresholds {
            for (slot, value) in thresholds.into_iter().enumerate() {
                stage.show_mgr[0x8 / 4 + slot] = value as u32;
            }
        }
        let outcome =
            run_case(&mut stage, case.label, script.id, index as u16, case.aborted, true, case.thresholds.is_some());
        outcomes.push((index as u16, case, outcome));
    }

    // (label, script, trick index, has a script state)
    let ignored = [
        ("null state", script.id, 0, false),
        ("missing script", 0xfffe, 0, true),
        ("missing item", script.id, unscored + 1, true),
        ("no trick", script.id, 0xffff, true),
        ("unscored kind", script.id, unscored, true),
    ];
    let ignored: Vec<_> = ignored
        .into_iter()
        .map(|(label, script_id, trick, has_state)| (label, run_case(&mut stage, label, script_id, trick, false, has_state, true)))
        .collect();

    for (label, outcome) in ignored {
        expect(&mut failures, label, outcome, (SCORES.to_vec(), vec![]));
    }
    for (trick, case, outcome) in outcomes {
        let [count, possible, earned] = SCORES;
        let scores = if case.aborted {
            vec![count, possible + SATISFACTION, earned]
        } else {
            vec![count + 1, possible + SATISFACTION, earned.wrapping_add(case.mirror as u32)]
        };
        let value = if case.aborted { 0 } else { case.mirror as u32 };
        let mut log: Log = case.event.iter().map(|&(event, margin)| sent(stage.info, event, 0, 0x57, value, margin)).collect();
        if !case.aborted {
            log.push(sent(stage.info, 0x271f, 0, 0x4b, 0, trick.into()));
        }
        expect(&mut failures, case.label, outcome, (scores, log));
    }

    drop(stage);
    drop(script);
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_do_current_item_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_DO_CURRENT_ITEM_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut stage = Stage::new();

    // (label, unit, trick index, trick over, already performed, perform result, expected status, asked to perform)
    let cases: [(&str, u32, u16, u8, u8, u32, i32, bool); 10] = [
        ("unknown unit", 12, 1, 0, 0, 0, 5, false),
        ("trick over", 10, 1, 1, 0, 0, 0, false),
        ("already performed", 10, 1, 0, 1, 0, 0, false),
        ("unit missing", 10, 1, 0, 0, 0, -1, false),
        ("unit ineligible", 10, 1, 0, 0, 0, -1, false),
        ("past the script", 10, 2, 0, 0, 0, -1, false),
        // `0xffff` is past any script, so it never reaches the no-trick return.
        ("no trick", 10, 0xffff, 0, 0, 0, -1, false),
        ("performance succeeds", 10, 1, 0, 0, 0, 0, true),
        ("first trick succeeds", 10, 0, 0, 0, 0, 0, true),
        ("performance fails", 10, 1, 0, 0, 3, 3, true),
    ];
    for (label, unit, trick, over, performed, result, status, asked) in cases {
        let outcome = compare(&mut failures, label, |pole| {
            stage.reset();
            stage.set_trick(10, trick);
            stage.set_flag(10, 0xe, over);
            stage.set_flag(10, 0x12, performed);
            match label {
                "unit missing" => UNITS.lock().unwrap().retain(|&(id, _)| id != 10),
                "unit ineligible" => stage.units[0].entity_type[1] = 0,
                _ => {}
            }
            PERFORM_RESULT.store(result, Ordering::Relaxed);
            (perform_item(pole, stage.this(), unit), stage.snapshot(), take_log())
        });
        expect(&mut failures, &format!("{label}: status"), outcome.0, status);
        let marked = outcome.1.1[0].map(|(_, flags)| flags[4]);
        let expected_mark = u8::from(performed != 0 || (asked && result == 0));
        expect(&mut failures, &format!("{label}: performed flag"), marked, Some(expected_mark));
        let performances: Vec<Vec<u32>> = kinds(&outcome.2, "perform").cloned().collect();
        let expected = if asked {
            vec![vec![stage.units[0].object.addr(), 100 + u32::from(trick), SHOW_ID.into()]]
        } else {
            vec![]
        };
        expect(&mut failures, &format!("{label}: performances"), performances, expected);
    }

    drop(stage);
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_validate_item_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_VALIDATE_ITEM_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut stage = Stage::new();

    // (label, trick index, unit list, first unit eligible, unit's answer, expected, unit asked)
    let cases: [(&str, u16, [u32; 2], bool, u32, i32, Option<usize>); 9] = [
        ("no trick", 0xffff, [10, 11], true, 7, 0, None),
        ("can perform", 1, [10, 11], true, 0, 0, Some(0)),
        ("cannot perform", 1, [10, 11], true, 7, 7, Some(0)),
        ("negative answer", 0, [10, 11], true, 0xffff_fffe, -2, Some(0)),
        ("the list's first unit", 1, [11, 10], true, 7, 7, Some(1)),
        ("missing unit", 1, [12, 11], true, 0, 4, None),
        ("ineligible unit", 1, [10, 11], false, 0, 4, None),
        ("missing item", 2, [10, 11], true, 7, -1, None),
        ("far past the script", 0x8000, [10, 11], true, 7, -1, None),
    ];
    for (label, index, list, eligible, answer, expected, asked) in cases {
        let outcome = compare(&mut failures, label, |pole| {
            stage.reset();
            stage.set_unit_list(UNIT_TYPE, &list);
            stage.units[0].entity_type[1] = u32::from(eligible);
            VALIDATE_RESULT.store(answer, Ordering::Relaxed);
            (validate_trick(pole, stage.this(), index), stage.snapshot(), take_log())
        });
        expect(&mut failures, label, outcome.0, expected);
        let validations: Vec<Vec<u32>> = kinds(&outcome.2, "validate").cloned().collect();
        let expected_calls: Vec<Vec<u32>> =
            asked.iter().map(|&unit| vec![stage.units[unit].object.addr(), 100 + u32::from(index), 0x42]).collect();
        expect(&mut failures, &format!("{label}: unit asked"), validations, expected_calls);
    }

    drop(stage);
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_current_item_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_CURRENT_ITEM_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut stage = Stage::new();

    // (label, unit, trick index, flags at +0xe/+0x10/+0x11, validate result, perform result)
    let cases: [(&str, u32, u16, [u8; 3], u32, u32); 13] = [
        ("unknown unit", 12, 0, [0, 0, 0], 0, 0),
        // `validateItem` asks the first unit of the show's list.
        ("first performer missing", 10, 1, [0, 0, 0], 0, 0),
        ("first performer ineligible", 10, 1, [0, 0, 0], 0, 0),
        ("trick over", 10, 1, [1, 0, 0], 0, 0),
        ("cued, not ready", 10, 1, [0, 1, 0], 0, 0),
        ("cued and ready", 10, 1, [0, 1, 1], 0, 0),
        ("cannot perform", 10, 1, [0, 0, 0], 7, 0),
        ("new trick", 10, 1, [0, 0, 0], 0, 0),
        ("new trick, ready", 10, 1, [0, 0, 1], 0, 0),
        ("no trick", 10, 0xffff, [0, 0, 0], 0, 0),
        ("no trick, ready", 10, 0xffff, [0, 0, 1], 0, 0),
        ("performance fails", 10, 0, [0, 1, 1], 0, 3),
        ("past the script", 10, 2, [0, 1, 1], 0, 0),
    ];
    for (label, unit, trick, [over, cued, ready], validate, perform) in cases {
        for whole_item in [false, true] {
            let what = format!("{}, {label}", if whole_item { "runCurrentItem" } else { "prepareCurrentItem" });
            let outcome = compare(&mut failures, &what, |pole| {
                stage.reset();
                stage.set_trick(10, trick);
                stage.set_flag(10, 0xe, over);
                stage.set_flag(10, 0x10, cued);
                stage.set_flag(10, 0x11, ready);
                match label {
                    "first performer missing" => stage.set_unit_list(UNIT_TYPE, &[12, 11]),
                    "first performer ineligible" => stage.units[0].entity_type[1] = 0,
                    _ => {}
                }
                VALIDATE_RESULT.store(validate, Ordering::Relaxed);
                PERFORM_RESULT.store(perform, Ordering::Relaxed);
                let mut out = 0xaau8;
                let status = if whole_item {
                    run_item(pole, stage.this(), unit)
                } else {
                    prepare(pole, stage.this(), unit, &mut out as *mut u8 as u32)
                };
                (status, get_from_memory::<u8>(&out as *const u8 as u32), stage.snapshot(), take_log())
            });
            if label == "unknown unit" {
                expect(&mut failures, &what, (outcome.0, outcome.1), (5, if whole_item { 0xaa } else { outcome.1 }));
            }
            if label.starts_with("first performer") {
                expect(&mut failures, &what, outcome.0, 4);
            }
            if label == "new trick" {
                expect(
                    &mut failures,
                    &what,
                    events(&outcome.3),
                    vec![(0x2724, 10, 0x55), (0x2725, 0, 0x57), (0x2725, 10, 0x55), (0x2725, SHOW_ID.into(), 0x53)],
                );
            }
            if whole_item && label == "cued and ready" {
                expect(&mut failures, &what, kinds(&outcome.3, "perform").count(), 1);
            }
            if whole_item && label == "performance fails" {
                expect(&mut failures, &what, outcome.0, 3);
            }
        }
    }

    drop(stage);
    finish_test(test_name, failures, failure_log)
}

/// One tick of a whole show: its status, the stage after it and the calls it made.
type Tick = (i32, Snapshot, Log);

/// Ticks a fresh show until it asks to be stopped, the units acting between ticks. On `abort_tick` the second unit's
/// trick is aborted, and on `fail_tick` every performance fails.
fn play(stage: &mut Stage, pole: Pole, abort_tick: usize, fail_tick: usize) -> Vec<Tick> {
    stage.reset();
    let mut ticks = Vec::new();
    for tick in 0..20 {
        if tick == abort_tick {
            stage.set_flag(11, 0xf, 1);
        }
        PERFORM_RESULT.store(if tick == fail_tick { 2 } else { 0 }, Ordering::Relaxed);
        let status = run(pole, stage.this());
        let log = take_log();
        let stopped = kinds(&log, "stop").next().is_some();
        ticks.push((status, stage.snapshot(), log));
        if stopped {
            break;
        }
        stage.units_act();
    }
    ticks
}

pub(crate) fn run_ztshow_run_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_RUN_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut stage = Stage::new();

    type Setup = fn(&mut Stage);
    let refusals: [(&str, i32, Setup); 8] = [
        ("empty tank", 10, |stage| {
            save_to_memory(stage.info + 0xa0, stage.habitat.addr());
            stage.habitat[0x188 / 4] = 0;
        }),
        ("no units", 1, |stage| stage.set_unit_list(UNIT_TYPE, &[])),
        ("no keeper", 9, |stage| stage.set_unit_list(KEEPER_TYPE, &[])),
        ("no script", 6, |stage| stage.show.write(0x4, 0u16)),
        ("missing unit", 4, |stage| stage.set_unit_list(UNIT_TYPE, &[10, 12])),
        ("state without items", 6, |stage| save_to_memory(stage.state(11) + 0x4, 0u16)),
        ("no unit of this show", 4, |stage| {
            for unit in &mut stage.units {
                unit.object.write(0x254, SHOW_ID + 1);
            }
        }),
        ("every script over", 0, |stage| {
            for id in UNIT_IDS {
                stage.set_flag(id, 0x13, 1);
            }
        }),
    ];
    for (label, status, setup) in refusals {
        let outcome = compare(&mut failures, label, |pole| {
            stage.reset();
            setup(&mut stage);
            (run(pole, stage.this()), stage.snapshot(), take_log())
        });
        expect(&mut failures, label, outcome.0, status);
        if label == "every script over" {
            expect(&mut failures, label, kinds(&outcome.2, "stop").count(), 1);
        }
    }

    for (label, abort_tick, fail_tick) in [("clean", usize::MAX, usize::MAX), ("aborted trick", 4, usize::MAX), ("failed performance", usize::MAX, 2)] {
        let what = format!("whole show, {label}");
        let ticks = compare(&mut failures, &what, |pole| play(&mut stage, pole, abort_tick, fail_tick));
        let performed: usize = ticks.iter().map(|(_, _, log)| kinds(log, "perform").count()).sum();
        let stopped = ticks.last().is_some_and(|(_, _, log)| kinds(log, "stop").next().is_some());
        expect(&mut failures, &format!("{what}: ran to its end"), stopped, true);
        if label == "clean" {
            // Two units, two tricks each.
            expect(&mut failures, &format!("{what}: performances"), performed, 4);
            expect(&mut failures, &format!("{what}: tricks scored"), ticks.last().map(|(_, snapshot, _)| snapshot.0[3]), Some(4));
        }
        write_checkpoint(failure_log, &format!("{test_name} {what}: {} ticks, {performed} performances", ticks.len()));
    }

    let unit_without_the_trick_check = compare(&mut failures, "ineligible unit", |pole| {
        stage.reset();
        stage.units[1].entity_type[1] = 0;
        (run(pole, stage.this()), stage.snapshot(), take_log())
    });
    expect(&mut failures, "ineligible unit is not sent events", kinds(&unit_without_the_trick_check.2, "show_events").count(), 1);

    drop(stage);
    finish_test(test_name, failures, failure_log)
}

/// Runs `call` with messages captured and the habitat's inner gate tile answered as [`GATE_TILE`].
fn with_messages<T>(call: impl FnOnce() -> T) -> (T, Vec<RecordedMessage>) {
    let previous = GET_GATE_TILE_IN.lock().unwrap().replace(|_| Some(GATE_TILE));
    display_message_recorder::begin_capture();
    let result = call();
    let messages = display_message_recorder::end_capture();
    *GET_GATE_TILE_IN.lock().unwrap() = previous;
    (result, messages)
}

pub(crate) fn run_ztshow_stop_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_STOP_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut stage = Stage::new();

    let mut sound_vtable = Box::new([0u32; 16]);
    sound_vtable[0x14 / 4] = fake_sound_is_loaded as *const () as u32;
    sound_vtable[0x24 / 4] = fake_sound_play as *const () as u32;
    let sound = Box::new([sound_vtable.as_ptr() as u32]);
    // A gate is the fence on the entrance tile's side given by the entrance rotation.
    let mut gate = Performer::new();
    gate.entity_type[1] = 1;
    let mut tile = Box::new([0u32; 0x40]);
    tile[0x14 / 4] = gate.object.addr();

    // (label, running, habitat, sound, loaded, gate)
    let cases: [(&str, u8, bool, bool, u32, bool); 6] = [
        ("not running", 0, true, true, 1, true),
        // Vanilla dereferences a running show's habitat unchecked.
        ("no habitat", 0, false, false, 0, false),
        ("no sound", 1, true, false, 0, true),
        ("sound not loaded", 1, true, true, 0, true),
        ("no gate", 1, true, true, 1, false),
        ("sound at the gate", 1, true, true, 1, true),
    ];
    for (label, running, has_habitat, has_sound, loaded, has_gate) in cases {
        let outcome = compare(&mut failures, label, |pole| {
            stage.reset();
            stage.show.write(0x1f, running);
            stage.show[0x2c / 4] = 4;
            stage.show[0x30 / 4] = 2;
            save_to_memory(stage.info + 0xa0, if has_habitat { stage.habitat.addr() } else { 0 });
            stage.habitat[0x8c / 4] = if has_gate { tile.as_ptr() as u32 } else { 0 };
            stage.habitat[0x90 / 4] = 0;
            stage.habitat[0x164 / 4] = if has_sound { sound.as_ptr() as u32 } else { 0 };
            SOUND_LOADED.store(loaded, Ordering::Relaxed);
            let (status, messages) = with_messages(|| stop(pole, stage.this()));
            (status, messages, stage.snapshot(), take_log())
        });
        let heard = running != 0 && has_habitat;
        expect(&mut failures, &format!("{label}: messages"), outcome.1.len(), usize::from(heard));
        if let Some((text, priority, tile_ptr, _)) = outcome.1.first() {
            expect(&mut failures, &format!("{label}: message"), (text.contains("Stage Tank"), *priority, *tile_ptr), (true, 4, GATE_TILE));
        }
        let played: Vec<Vec<u32>> = kinds(&outcome.3, "sound_play").cloned().collect();
        let expected = if label == "sound at the gate" {
            vec![vec![sound.as_ptr() as u32, gate.object.addr() + 0xb4]]
        } else {
            vec![]
        };
        expect(&mut failures, &format!("{label}: sound"), played, expected);
        // Rescheduled a frequency ahead of now, with the show-ended event sent.
        expect(&mut failures, &format!("{label}: next start"), outcome.2.0[11], NOW + 100);
        expect(&mut failures, &format!("{label}: ended event"), events(&outcome.3).first().map(|event| event.0), Some(0x2715));
    }

    stage.reset();
    let (_, messages) = with_messages(|| stop(Pole::Port, stage.this()));
    let log = take_log();
    expect(&mut failures, "running without a habitat", (messages.len(), events(&log).first().map(|event| event.0)), (0, Some(0x2715)));

    drop(stage);
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_update_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_UPDATE_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut stage = Stage::new();
    let empty_script = Script::new(0);
    let empty_script_id = empty_script.id;

    fn idle(stage: &mut Stage) {
        stage.show.write(0x1f, 0u8);
    }
    fn due(stage: &mut Stage) {
        idle(stage);
        save_to_memory(stage.info + 0x6c, NOW);
    }
    fn warning(stage: &mut Stage) {
        idle(stage);
        save_to_memory(stage.info + 0x6c, NOW + 10);
        stage.show[0x8 / 4] = 0;
        stage.show[0xc / 4] = 0;
        save_to_memory(stage.info + 0xa0, stage.habitat.addr());
    }
    fn blocked(stage: &mut Stage) {
        save_to_memory(stage.info + 0xa0, stage.habitat.addr());
        stage.habitat[0x188 / 4] = 0;
    }

    type Setup = Box<dyn Fn(&mut Stage)>;
    let cases: Vec<(&str, i32, Setup)> = vec![
        ("nothing scheduled", 6, Box::new(|stage| save_to_memory(stage.node + 0x1c, 0u16))),
        ("nothing scheduled, idle", 6, Box::new(|stage| {
            idle(stage);
            save_to_memory(stage.node + 0x1c, 0u16);
        })),
        ("running", 0, Box::new(|_| ())),
        ("running, to end", 0, Box::new(|stage| stage.show.write(0x20, 1u8))),
        ("running, refused", 10, Box::new(blocked)),
        ("idle, empty tank", 10, Box::new(|stage| {
            idle(stage);
            blocked(stage);
        })),
        ("announced, no units", 1, Box::new(|stage| {
            idle(stage);
            stage.show.write(0x1e, 1u8);
            stage.set_unit_list(UNIT_TYPE, &[]);
        })),
        ("due, no keeper", 9, Box::new(|stage| {
            due(stage);
            stage.set_unit_list(KEEPER_TYPE, &[]);
        })),
        ("due, empty script", 6, Box::new(move |stage| {
            due(stage);
            save_to_memory(stage.node + 0x1c, empty_script_id);
        })),
        ("due, starts", 0, Box::new(due)),
        ("due, fails to start", 2, Box::new(|stage| {
            due(stage);
            START_RESULT.store(2, Ordering::Relaxed);
        })),
        ("overdue", 0, Box::new(|stage| {
            idle(stage);
            save_to_memory(stage.info + 0x6c, NOW - 50);
        })),
        ("never scheduled", 0, Box::new(|stage| {
            idle(stage);
            save_to_memory(stage.info + 0x68, u32::MAX);
            save_to_memory(stage.info + 0x6c, NOW);
        })),
        ("waiting", 0, Box::new(idle)),
        ("warning", 0, Box::new(warning)),
        ("warning, no keeper", 0, Box::new(|stage| {
            warning(stage);
            stage.set_unit_list(KEEPER_TYPE, &[]);
        })),
        ("warning, no units", 1, Box::new(|stage| {
            warning(stage);
            stage.set_unit_list(UNIT_TYPE, &[]);
        })),
    ];
    for (label, status, setup) in &cases {
        let outcome = compare(&mut failures, label, |pole| {
            stage.reset();
            setup(&mut stage);
            let (status, messages) = with_messages(|| update(pole, stage.this()));
            (status, messages, stage.snapshot(), take_log())
        });
        expect(&mut failures, label, outcome.0, *status);
        match *label {
            "due, starts" | "due, fails to start" => {
                expect(&mut failures, &format!("{label}: started"), kinds(&outcome.3, "start").count(), 1);
                expect(&mut failures, &format!("{label}: stopped"), kinds(&outcome.3, "stop").count(), usize::from(*status != 0));
            }
            "running, to end" => expect(&mut failures, label, kinds(&outcome.3, "stop").count(), 1),
            "warning" => {
                // Announced, with the unit and keeper types of the show to come.
                expect(&mut failures, label, (outcome.2.0[1], outcome.2.0[2], outcome.2.0[7]), (UNIT_TYPE, 0x2550, 1));
                expect(&mut failures, label, events(&outcome.3), vec![(0x2711, 0, 0x57)]);
                expect(&mut failures, label, outcome.1.iter().map(|message| message.1).collect::<Vec<_>>(), vec![1]);
            }
            "warning, no keeper" => expect(&mut failures, label, outcome.1.len(), 0),
            _ => {}
        }
    }

    drop(stage);
    drop(empty_script);
    finish_test(test_name, failures, failure_log)
}

fn write_checkpoint(failure_log: &mut Option<std::fs::File>, line: &str) {
    if let Some(file) = failure_log {
        let _ = writeln!(file, "CHECKPOINT {line}");
    }
}

/// `(entity, id, type id)` of every entity in the loaded zoo that may perform tricks, then of every show keeper.
fn show_staff_in_zoo() -> (Vec<(u32, u32, u32)>, Vec<(u32, u32, u32)>) {
    let world = globals().ztworldmgr();
    let (mut performers, mut keepers) = (Vec::new(), Vec::new());
    let mut cursor = world.entity_array_start();
    while cursor < world.entity_array_end() {
        let entity: u32 = get_from_memory(cursor);
        cursor += 4;
        if entity == 0 || get_from_memory::<u32>(entity + 0x128) == 0 {
            continue;
        }
        let entity_type: u32 = get_from_memory(entity + 0x128);
        let type_id = unsafe { ztshow::call_entity_vtable_u32_noargs(entity_type, 0x20) };
        let found = (entity, get_from_memory(entity + 0x124), type_id);
        if type_id == KEEPER_TYPE {
            keepers.push(found);
        } else if unsafe { entity_type_matches(entity, ztshow::RVA_SHOW_TRICK_TYPE_CHECK) } {
            performers.push(found);
        }
    }
    (performers, keepers)
}

/// The `(unit id, trick index, flags)` of every script state the show holds for its scheduled units.
fn live_states(show: u32, units: &[u32]) -> Vec<(u32, u16, [u8; 6])> {
    units
        .iter()
        .filter_map(|&id| {
            let state = ztshow::get_show_script_state(show, id);
            (state != 0).then(|| {
                let flags = [0xeu32, 0xf, 0x10, 0x11, 0x12, 0x13].map(|offset| get_from_memory::<u8>(state + offset));
                (id, get_from_memory(state + 0xc), flags)
            })
        })
        .collect()
}

pub(crate) fn run_ztshow_tick_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_TICK_LIVE";
    let Some((_, info_ptr)) = find_real_show_tank_habitat() else {
        return finish_test(test_name, vec!["no show tank in the test zoo".to_string()], failure_log);
    };
    if globals().ztshowmgr_ptr().is_null() || globals().ztaimgr_ptr().is_null() {
        write_success_line(failure_log, &format!("{test_name} (skipped: no show or AI manager)"));
        return false;
    }
    let show = info_ptr + 0x4;
    let mut failures = Vec::new();

    let unit_type = ztshow::scheduled_unit_type_id(info_ptr);
    let (performers, keepers) = show_staff_in_zoo();
    let performers_of_type: Vec<_> = performers.iter().filter(|(_, _, type_id)| *type_id == unit_type).take(2).copied().collect();
    write_checkpoint(
        failure_log,
        &format!(
            "{test_name} scheduled unit type {unit_type:#x}, performers (id, type) {:x?}, keepers {:x?}",
            performers.iter().map(|&(_, id, type_id)| (id, type_id)).collect::<Vec<_>>(),
            keepers.iter().map(|&(_, id, _)| id).collect::<Vec<_>>()
        ),
    );

    let schedule_fields = [0x68u32, 0x6c, 0xa4].map(|offset| (offset, get_from_memory::<u32>(info_ptr + offset)));
    let show_words: Vec<u32> = (0x4..0x34u32).step_by(4).map(|offset| get_from_memory(show + offset)).collect();
    let now: u32 = get_from_memory(globals().ztaimgr_ptr() as u32 + 0xec);
    save_to_memory(info_ptr + 0x68, 1000u32);
    save_to_memory(info_ptr + 0x6c, now);

    let script = ztshow::get_scheduled_show_script(info_ptr);
    let units: Vec<u32> = performers_of_type.iter().map(|&(_, id, _)| id).collect();
    let unit_show_ids: Vec<(u32, u16)> =
        performers_of_type.iter().map(|&(entity, _, _)| (entity, get_from_memory(entity + 0x254))).collect();
    // Only the size of the keeper list matters to the show, so a zoo without a keeper lends it a performer.
    let keeper = keepers.first().or(performers_of_type.first()).map(|&(_, id, _)| id);
    let staffed: Vec<(u32, u32)> =
        units.iter().map(|&id| (unit_type, id)).chain(keeper.map(|id| (KEEPER_TYPE, id))).collect();
    for &(list_type, id) in &staffed {
        let list = ztshow::get_show_unit_list(info_ptr, list_type);
        vanilla_list::push_back(get_from_memory(list), id);
    }
    let shape = format!(
        "unit type {unit_type:#x}, script {script:#x} of {} items, units {units:x?}, keeper {}",
        crate::ztshowscriptmgr::script_item_count_by_id(script),
        ztshow::has_keeper(info_ptr)
    );

    let (status, announced) = with_messages(|| update(Pole::Hooked, show));
    if status != 0 || get_from_memory::<u8>(show + 0x1f) == 0 {
        failures.push(format!("the show did not start (status {status}): {shape}"));
    } else {
        let mut ticks = 0;
        let mut performed = Vec::new();
        let mut ending = Vec::new();
        while get_from_memory::<u8>(show + 0x1f) != 0 && ticks < 500 {
            for &(id, _, flags) in &live_states(show, &units) {
                let state = ztshow::get_show_script_state(show, id);
                if flags[4] != 0 {
                    save_to_memory(state + 0xe, 1u8);
                } else if flags[2] != 0 {
                    save_to_memory(state + 0x11, 1u8);
                }
            }
            let (status, messages) = with_messages(|| update(Pole::Hooked, show));
            ending.extend(messages);
            if status != 0 {
                failures.push(format!("tick {ticks} returned {status}"));
                break;
            }
            for (id, trick, flags) in live_states(show, &units) {
                if flags[4] != 0 && !performed.contains(&(id, trick)) {
                    performed.push((id, trick));
                }
            }
            ticks += 1;
        }
        if get_from_memory::<u8>(show + 0x1f) != 0 {
            failures.push(format!("still running after {ticks} ticks: {:x?}", live_states(show, &units)));
            with_messages(|| stop(Pole::Hooked, show));
        } else {
            if performed.is_empty() {
                failures.push(format!("no trick was performed in {ticks} ticks"));
            }
            if ending.len() != 1 {
                failures.push(format!("expected one message when the show ended, got {ending:?}"));
            }
            write_checkpoint(
                failure_log,
                &format!("{test_name} {shape}: ended after {ticks} ticks, {} performances; messages {announced:?} {ending:?}", performed.len()),
            );
        }
    }

    for &(list_type, id) in &staffed {
        ztshow::remove_unit(info_ptr, list_type, id);
    }
    for (entity, unit_show_id) in unit_show_ids {
        save_to_memory(entity + 0x254, unit_show_id);
    }
    for (index, value) in show_words.iter().enumerate() {
        save_to_memory(show + 0x4 + index as u32 * 4, *value);
    }
    for (offset, value) in schedule_fields {
        save_to_memory(info_ptr + offset, value);
    }
    take_log();
    finish_test(test_name, failures, failure_log)
}
