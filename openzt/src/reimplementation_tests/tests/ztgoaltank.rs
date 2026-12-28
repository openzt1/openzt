//! Live reimplementation-comparison tests for `ztgoaltank.rs` (`ZTGoalTankEnter`, `ZTGoalTankExit`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`TankGoal::*`) against
//! identical standalone fixtures with recording vtables and compares return values, call logs, and memory state.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::Mutex;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    ztgoaltank::{goal_offsets, live_support, TankGoal, TankGoalClass, TANK_GOAL_SIZE},
};

const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x2f0 / 4;
const HABITAT_VTABLE_SLOTS: usize = 16;
const TYPE_VTABLE_SLOTS: usize = 16;

const ENTITY_BS_NAME_BEGIN: u32 = 0x54;
const ENTITY_BS_NAME_END: u32 = 0x58;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_HABITAT_ID: u32 = 0x234;
const UNIT_TANK_EXIT_FLAG: u32 = 0x24c;

const HABITAT_ENTRANCE_TILE: u32 = 0x8c;
const HABITAT_ENTRANCE_ROTATION: u32 = 0x90;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: TankGoal) -> Vec<u32> {
    (0..TANK_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Recording fake vtables -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    sub_type: i32,
    current_tank: u32,
    habitat_by_id: u32,
    is_tank: bool,
    unit_cast_tags: Vec<u32>,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    sub_type: 0,
    current_tank: 0,
    habitat_by_id: 0,
    is_tank: false,
    unit_cast_tags: Vec::new(),
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    *g = FakeState::default();
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

unsafe extern "thiscall" fn fake_goal_reset(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.reset({goal_id:#x}, {target_id}, {tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_reset_sub(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.resetSub({goal_id:#x}, {target_id}, {tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_get_sub_type(_this: u32) -> i32 {
    let g = FAKE.lock().unwrap();
    g.sub_type
}

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: bool) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clear()".to_string());
}

unsafe extern "thiscall" fn fake_unit_set_default_bs(_this: u32, arg: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setDefaultBS({arg})"));
}

unsafe extern "thiscall" fn fake_unit_on_tank_exit_complete(_this: u32, a: u32, b: u32, c: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.onTankExitComplete({a}, {b}, {c})"));
}

unsafe extern "thiscall" fn fake_unit_get_habitat_by_id(_this: u32, hab_id: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("unit.getHabitatById({hab_id})"));
    g.habitat_by_id
}

unsafe extern "thiscall" fn fake_unit_get_current_tank(_this: u32, arg: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("unit.getCurrentTank({arg})"));
    g.current_tank
}

unsafe extern "thiscall" fn fake_unit_set_tank_exit_tile(_this: u32, tile: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setTankExitTile({tile:#x}, {flag})"));
}

unsafe extern "thiscall" fn fake_habitat_is_tank(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().is_tank)
}

unsafe extern "thiscall" fn fake_type_is_cast_class(_this: u32, tag_ptr: u32) -> u32 {
    let g = FAKE.lock().unwrap();
    u32::from(g.unit_cast_tags.contains(&tag_ptr))
}

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x2c / 4] = fake_goal_reset as *const () as u32;
    vt[0x34 / 4] = fake_goal_reset_sub as *const () as u32;
    vt[0x38 / 4] = fake_goal_get_sub_type as *const () as u32;
    vt[0x48 / 4] = fake_goal_set_done as *const () as u32;
    vt[0x5c / 4] = fake_goal_clear as *const () as u32;
    vt
}

fn make_unit_vtable() -> Box<[u32; UNIT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; UNIT_VTABLE_SLOTS]);
    vt[0x48 / 4] = fake_unit_set_default_bs as *const () as u32;
    vt[0x198 / 4] = fake_unit_on_tank_exit_complete as *const () as u32;
    vt[0x248 / 4] = fake_unit_get_habitat_by_id as *const () as u32;
    vt[0x250 / 4] = fake_unit_get_current_tank as *const () as u32;
    vt[0x2d8 / 4] = fake_unit_set_tank_exit_tile as *const () as u32;
    vt
}

fn make_habitat_vtable() -> Box<[u32; HABITAT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; HABITAT_VTABLE_SLOTS]);
    vt[0x20 / 4] = fake_habitat_is_tank as *const () as u32;
    vt
}

fn make_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = fake_type_is_cast_class as *const () as u32;
    vt
}

struct Fixture {
    goal: TankGoal,
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    unit: FakeObject<class::AnyUnit>,
    _unit_vt: Box<[u32; UNIT_VTABLE_SLOTS]>,
    _unit_type: FakeObject<class::AnyEntityType>,
    _unit_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    tank: FakeObject<class::ZtTankExhibit>,
    _tank_vt: Box<[u32; HABITAT_VTABLE_SLOTS]>,
}

impl Fixture {
    fn new(class: TankGoalClass, gate_in: u32) -> Self {
        let goal_vt = make_goal_vtable();
        let unit_vt = make_unit_vtable();
        let unit_type_vt = make_type_vtable();
        let tank_vt = make_habitat_vtable();

        let mut unit_type = FakeObject::<class::AnyEntityType>::new();
        save_to_memory(unit_type.as_mut_ptr() as u32, unit_type_vt.as_ptr() as u32);

        let mut unit = FakeObject::<class::AnyUnit>::new();
        let unit_addr = unit.as_mut_ptr() as u32;
        save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
        save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);
        save_to_memory(unit_addr + UNIT_HABITAT_ID, 42u32);
        save_to_memory(unit_addr + UNIT_TANK_EXIT_FLAG, 1u8);

        let mut tank = FakeObject::<class::ZtTankExhibit>::new();
        let tank_addr = tank.as_mut_ptr() as u32;
        save_to_memory(tank_addr, tank_vt.as_ptr() as u32);
        save_to_memory(tank_addr + HABITAT_ENTRANCE_TILE, gate_in);
        // Rotation >= 8 makes `ZTHabitat::getGateTileIn` return `entrance_tile_ptr` directly after `owns_tile`.
        save_to_memory(tank_addr + HABITAT_ENTRANCE_ROTATION, 8u32);

        let goal = live_support::allocate_raw();
        save_to_memory(goal.0, goal_vt.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, unit_addr);
        save_to_memory(goal.0 + goal_offsets::COG_GOAL, unit_addr + 0x15c);
        save_to_memory(goal.0 + goal_offsets::ID, class.goal_type());
        save_to_memory(goal.0 + goal_offsets::ZT_UNIT, unit_addr);

        Self {
            goal,
            _goal_vt: goal_vt,
            unit,
            _unit_vt: unit_vt,
            _unit_type: unit_type,
            _unit_type_vt: unit_type_vt,
            tank,
            _tank_vt: tank_vt,
        }
    }

    fn unit_addr(&self) -> u32 {
        self.unit.as_ptr() as u32
    }

    fn tank_addr(&self) -> u32 {
        self.tank.as_ptr() as u32
    }

    fn exit_flag(&self) -> u8 {
        get_from_memory(self.unit_addr() + UNIT_TANK_EXIT_FLAG)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        live_support::free_raw(self.goal);
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoaltank_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALTANK_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 12 {
        failures.push(format!("expected 12 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} is not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaltank_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALTANK_LIFECYCLE_LIVE";
    let mut failures = Vec::new();

    let unit_type_vt = make_type_vtable();
    let mut unit_type = FakeObject::<class::AnyEntityType>::new();
    save_to_memory(unit_type.as_mut_ptr() as u32, unit_type_vt.as_ptr() as u32);
    let mut unit = FakeObject::<class::ZtAnimal>::new();
    let unit_addr = unit.as_mut_ptr() as u32;
    save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);

    let zt_unit_tag = base() + RVA_TAG_ZTUNIT;

    for class in TankGoalClass::ALL {
        for (label, unit_arg, tags) in [
            ("null_unit", 0u32, vec![]),
            ("non_ztunit", unit_addr, vec![]),
            ("ztunit", unit_addr, vec![zt_unit_tag]),
        ] {
            reset_fake().unit_cast_tags = tags;
            let real = live_support::build_real(class, unit_arg, 123);
            let port = live_support::build_port(class, unit_arg, 123);

            if goal_words(real) != goal_words(port) {
                failures.push(format!(
                    "{class:?} ctor {label}: real={:x?} port={:x?}",
                    goal_words(real),
                    goal_words(port)
                ));
            }
            let real_type = live_support::real_get_type(class, real);
            let port_type = class.goal_type();
            if real_type != port_type {
                failures.push(format!("{class:?} getType: real={real_type} port={port_type}"));
            }

            let real_ret = live_support::real_destruct(class, real, 0);
            let port_ret = live_support::hooked_destruct(class, port, 0);
            if real_ret != real.0 || port_ret != port.0 {
                failures.push(format!("{class:?} dtor(0) ret mismatch"));
            }
            let expected_vt = base() + BFGOAL_VTABLE_RVA;
            if get_from_memory::<u32>(real.0) != expected_vt || get_from_memory::<u32>(port.0) != expected_vt {
                failures.push(format!("{class:?} dtor(0) vtable mismatch"));
            }

            // Test deleting destructor (flags = 1).
            let _ = live_support::real_destruct(class, real, 1);
            let _ = live_support::hooked_destruct(class, port, 1);
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaltankenter_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALTANKENTER_LIVE";
    let mut failures = Vec::new();
    let keeper_tag = base() + RVA_TAG_ZTKEEPER;

    // init: null hab, not tank, valid tank
    for (label, has_hab, is_tank) in [("null_hab", false, true), ("not_tank", true, false), ("valid_tank", true, true)] {
        let r = Fixture::new(TankGoalClass::Enter, 0x1000);
        let p = Fixture::new(TankGoalClass::Enter, 0x1000);

        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        let rr = live_support::real_enter_init(r.goal);
        let rc = take_calls();

        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        let pr = p.goal.enter_init();
        let pc = take_calls();

        if rr != pr || rc != pc {
            failures.push(format!("init({label}): real=({rr},{rc:?}) port=({pr},{pc:?})"));
        }
    }

    // checkDone: sub_type == 0 vs != 0
    for (label, sub_type) in [("sub_zero", 0), ("sub_active", 0x16)] {
        let r = Fixture::new(TankGoalClass::Enter, 0x1000);
        let p = Fixture::new(TankGoalClass::Enter, 0x1000);

        reset_fake().sub_type = sub_type;
        live_support::real_enter_check_done(r.goal);
        let rc = take_calls();

        reset_fake().sub_type = sub_type;
        p.goal.enter_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: null zt_unit, non-keeper, keeper
    for (label, null_unit, is_keeper) in [("null_unit", true, false), ("non_keeper", false, false), ("keeper", false, true)] {
        let r = Fixture::new(TankGoalClass::Enter, 0x1000);
        let p = Fixture::new(TankGoalClass::Enter, 0x1000);
        if null_unit {
            save_to_memory(r.goal.0 + goal_offsets::ZT_UNIT, 0u32);
            save_to_memory(p.goal.0 + goal_offsets::ZT_UNIT, 0u32);
        }
        let tags = if is_keeper { vec![keeper_tag] } else { vec![] };

        reset_fake().unit_cast_tags = tags.clone();
        live_support::real_enter_complete(r.goal);
        let rc = take_calls();

        reset_fake().unit_cast_tags = tags;
        p.goal.enter_complete();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("complete({label}): real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaltankexit_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALTANKEXIT_LIVE";
    let mut failures = Vec::new();
    let keeper_tag = base() + RVA_TAG_ZTKEEPER;
    // Must be a real readable tile buffer: `ZTHabitat::getGateTileIn` dereferences `entrance_tile_ptr + 0x34/+0x38`.
    let gate_tile = FakeObject::<class::BfTile>::new();
    let fake_gate_in = gate_tile.as_ptr() as u32;

    // init: null hab and valid hab
    for (label, has_hab) in [("null_hab", false), ("valid_hab", true)] {
        let r = Fixture::new(TankGoalClass::Exit, fake_gate_in);
        let p = Fixture::new(TankGoalClass::Exit, fake_gate_in);

        reset_fake().current_tank = if has_hab { r.tank_addr() } else { 0 };
        let rr = live_support::real_exit_init(r.goal);
        let rc = take_calls();

        reset_fake().current_tank = if has_hab { p.tank_addr() } else { 0 };
        let pr = p.goal.exit_init();
        let pc = take_calls();

        if rr != pr || rc != pc {
            failures.push(format!("init({label}): real=({rr},{rc:?}) port=({pr},{pc:?})"));
        }
    }

    // decide: empty BS name vs non-empty BS name
    let bs_bytes = b"bSwim\0";
    let bs_begin = bs_bytes.as_ptr() as u32;
    let bs_end = bs_begin + 5;
    for (label, begin, end) in [("empty_bs", 0u32, 0u32), ("non_empty_bs", bs_begin, bs_end)] {
        let r = Fixture::new(TankGoalClass::Exit, fake_gate_in);
        let p = Fixture::new(TankGoalClass::Exit, fake_gate_in);
        save_to_memory(r.unit_addr() + ENTITY_BS_NAME_BEGIN, begin);
        save_to_memory(r.unit_addr() + ENTITY_BS_NAME_END, end);
        save_to_memory(p.unit_addr() + ENTITY_BS_NAME_BEGIN, begin);
        save_to_memory(p.unit_addr() + ENTITY_BS_NAME_END, end);

        drop(reset_fake());
        live_support::real_exit_decide(r.goal);
        let rc = take_calls();

        drop(reset_fake());
        p.goal.exit_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: non-keeper (clear + slot 0x198(1,1,1) + zero 0x24c) and keeper (reset(0x6e))
    for (label, is_keeper) in [("non_keeper", false), ("keeper", true)] {
        let r = Fixture::new(TankGoalClass::Exit, fake_gate_in);
        let p = Fixture::new(TankGoalClass::Exit, fake_gate_in);
        let tags = if is_keeper { vec![keeper_tag] } else { vec![] };

        reset_fake().unit_cast_tags = tags.clone();
        live_support::real_exit_complete(r.goal);
        let rc = take_calls();

        reset_fake().unit_cast_tags = tags;
        p.goal.exit_complete();
        let pc = take_calls();

        if rc != pc || r.exit_flag() != p.exit_flag() {
            failures.push(format!(
                "complete({label}): real=({rc:?}, flag={}) port=({pc:?}, flag={})",
                r.exit_flag(),
                p.exit_flag()
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}
