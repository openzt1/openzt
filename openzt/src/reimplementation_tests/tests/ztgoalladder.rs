//! Live reimplementation-comparison tests for `ztgoalladder.rs` (`ZTGoalLadderBaseInside`,
//! `ZTGoalLadderBaseOutside`, `ZTGoalLadderDownInside`, `ZTGoalLadderDownOutside`,
//! `ZTGoalLadderUpInside`, `ZTGoalLadderUpOutside`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`LadderGoal::*`) against
//! identical standalone fixtures with recording vtables and compares return values, call logs, and memory state.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::object_bytes,
    ztgoalladder::{goal_offsets, live_support, LadderGoal, LadderGoalClass, LADDER_GOAL_SIZE},
};

const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
const GLOBAL_ZTHABITATMGR_RVA: u32 = 0x0023_805c;

const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x320 / 4;
const HABITAT_VTABLE_SLOTS: usize = 16;
const TYPE_VTABLE_SLOTS: usize = 16;

const ENTITY_POS: u32 = 0x114;
const ENTITY_POS_Z: u32 = 0x11c;
const ENTITY_TILE: u32 = 0x120;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_DIRECTION: u32 = 0x12c;
const UNIT_GOAL_ID: u32 = 0x170;
const UNIT_MOVEMENT_STATE: u32 = 0x1bc;
const UNIT_HABITAT_ID: u32 = 0x234;

const HABITAT_ENTRANCE_TILE: u32 = 0x8c;
const HABITAT_ENTRANCE_ROTATION: u32 = 0x90;
const HABITAT_TANK_HEIGHT: u32 = 0x184;
const HABITAT_WATER_LEVEL: u32 = 0x188;

const TILE_GRID_X: u32 = 0x34;
const TILE_GRID_Y: u32 = 0x38;
const TILE_GRID_Z: u32 = 0x3c;
const TILE_SIZE: usize = 0x8c;

const WORLD_MAP_WIDTH: u32 = 0x34;
const WORLD_MAP_HEIGHT: u32 = 0x38;
const WORLD_MAP_TILES: u32 = 0x40;
const HABITAT_MGR_COLUMNS: u32 = 0x28;

const MAP_W: usize = 6;
const MAP_H: usize = 6;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: LadderGoal) -> Vec<u32> {
    (0..LADDER_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Recording fake vtables -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    has_target: bool,
    reached_target: bool,
    goal_target_pos: [i32; 3],
    is_in_tank: bool,
    swim_state: i32,
    current_tank: u32,
    habitat_by_id: u32,
    is_tank: bool,
    unit_cast_tags: Vec<u32>,
    get_path_ret: bool,
    go_to_dest_sub_ret: bool,
    go_to_dest_sub_named_ret: bool,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    has_target: false,
    reached_target: false,
    goal_target_pos: [0; 3],
    is_in_tank: false,
    swim_state: 0,
    current_tank: 0,
    habitat_by_id: 0,
    is_tank: false,
    unit_cast_tags: Vec::new(),
    get_path_ret: false,
    go_to_dest_sub_ret: false,
    go_to_dest_sub_named_ret: false,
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

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: bool) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clear()".to_string());
}

unsafe extern "thiscall" fn fake_goal_clear_target(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clearTarget()".to_string());
}

unsafe extern "thiscall" fn fake_goal_get_target_pos(_this: u32, out_pos: u32) -> u32 {
    let pos = FAKE.lock().unwrap().goal_target_pos;
    save_to_memory(out_pos, pos);
    out_pos
}

unsafe extern "thiscall" fn fake_goal_has_target(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().has_target)
}

unsafe extern "thiscall" fn fake_goal_reached_target(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().reached_target)
}

unsafe extern "thiscall" fn fake_unit_add_to_map(_this: u32) -> u32 {
    FAKE.lock().unwrap().calls.push("unit.addToMap()".to_string());
    1
}

unsafe extern "thiscall" fn fake_unit_remove_from_map(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.removeFromMap({flag})"));
}

unsafe extern "thiscall" fn fake_unit_update_state(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.updateState({flag})"));
}

unsafe extern "thiscall" fn fake_unit_on_ladder_abort(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.onLadderAbort()".to_string());
}

unsafe extern "thiscall" fn fake_unit_set_dest_pos(_this: u32, pos_ptr: u32) {
    let pos: [i32; 3] = get_from_memory(pos_ptr);
    FAKE.lock().unwrap().calls.push(format!("unit.setDestPos({pos:?})"));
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

unsafe extern "thiscall" fn fake_unit_is_in_tank(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    g.calls.push("unit.isInTank()".to_string());
    u32::from(g.is_in_tank)
}

unsafe extern "thiscall" fn fake_unit_get_swim_state(_this: u32) -> i32 {
    let mut g = FAKE.lock().unwrap();
    g.calls.push("unit.getSwimState()".to_string());
    g.swim_state
}

unsafe extern "thiscall" fn fake_unit_on_ladder_path_failed(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.onLadderPathFailed()".to_string());
}

unsafe extern "thiscall" fn fake_habitat_is_tank(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().is_tank)
}

unsafe extern "thiscall" fn fake_habitat_is_tank_true(_this: u32) -> u32 {
    1
}

unsafe extern "thiscall" fn fake_unit_type_is_cast_class(_this: u32, tag: u32) -> u32 {
    let g = FAKE.lock().unwrap();
    u32::from(g.unit_cast_tags.contains(&tag))
}

fn hook_get_path(_unit: u32, pos_ptr: u32, flag: u32) -> Option<bool> {
    let pos: [i32; 3] = get_from_memory(pos_ptr);
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("bfunit.getPath({pos:?}, {flag})"));
    Some(g.get_path_ret)
}

fn hook_go_to_dest_sub(_unit: u32, run: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("bfunit.goToDestSub({run})"));
    Some(g.go_to_dest_sub_ret)
}

fn hook_go_to_dest_sub_named(_unit: u32, name_ptr: u32, call_flag: u8, force: u8) -> Option<bool> {
    let name = String::from_utf8_lossy(&object_bytes(name_ptr)).into_owned();
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("bfunit.goToDestSubNamed({name:?}, {call_flag}, {force})"));
    Some(g.go_to_dest_sub_named_ret)
}

// ---- Fixture builders -----------------------------------------------------------------------------------------------

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x2c / 4] = fake_goal_reset as *const () as u32;
    vt[0x34 / 4] = fake_goal_reset_sub as *const () as u32;
    vt[0x48 / 4] = fake_goal_set_done as *const () as u32;
    vt[0x5c / 4] = fake_goal_clear as *const () as u32;
    vt[0x60 / 4] = fake_goal_clear_target as *const () as u32;
    vt[0x70 / 4] = fake_goal_get_target_pos as *const () as u32;
    vt[0x7c / 4] = fake_goal_has_target as *const () as u32;
    vt[0x84 / 4] = fake_goal_reached_target as *const () as u32;
    vt
}

fn make_unit_vtable() -> Box<[u32; UNIT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; UNIT_VTABLE_SLOTS]);
    vt[0x74 / 4] = fake_unit_add_to_map as *const () as u32;
    vt[0x78 / 4] = fake_unit_remove_from_map as *const () as u32;
    vt[0x84 / 4] = fake_unit_update_state as *const () as u32;
    vt[0x13c / 4] = fake_unit_on_ladder_abort as *const () as u32;
    vt[0x1a4 / 4] = fake_unit_set_dest_pos as *const () as u32;
    vt[0x248 / 4] = fake_unit_get_habitat_by_id as *const () as u32;
    vt[0x250 / 4] = fake_unit_get_current_tank as *const () as u32;
    vt[0x268 / 4] = fake_unit_is_in_tank as *const () as u32;
    vt[0x2c8 / 4] = fake_unit_get_swim_state as *const () as u32;
    vt[0x310 / 4] = fake_unit_on_ladder_path_failed as *const () as u32;
    vt
}

fn make_habitat_vtable(always_true: bool) -> Box<[u32; HABITAT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; HABITAT_VTABLE_SLOTS]);
    vt[0x20 / 4] = if always_true {
        fake_habitat_is_tank_true as *const () as u32
    } else {
        fake_habitat_is_tank as *const () as u32
    };
    vt
}

fn make_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = fake_unit_type_is_cast_class as *const () as u32;
    vt
}

struct FakeWorldAndHabitats {
    _world: Box<[u8; vanilla::ZT_WORLD_MGR]>,
    tiles: Box<[u8]>,
    _hab_mgr: Box<[u8; vanilla::ZT_HABITAT_MGR]>,
    _hab_cols: Box<[u32; MAP_W * 3]>,
    hab_rows: Vec<Box<[u8; MAP_H * 0x28]>>,
    saved_world: u32,
    saved_hab_mgr: u32,
}

impl FakeWorldAndHabitats {
    fn install() -> Self {
        let mut tiles = vec![0u8; MAP_W * MAP_H * TILE_SIZE].into_boxed_slice();
        for x in 0..MAP_W {
            for y in 0..MAP_H {
                let off = (x * MAP_H + y) * TILE_SIZE;
                tiles[off + TILE_GRID_X as usize..off + TILE_GRID_X as usize + 4].copy_from_slice(&(x as i32).to_le_bytes());
                tiles[off + TILE_GRID_Y as usize..off + TILE_GRID_Y as usize + 4].copy_from_slice(&(y as i32).to_le_bytes());
                tiles[off + TILE_GRID_Z as usize..off + TILE_GRID_Z as usize + 4].copy_from_slice(&2i32.to_le_bytes());
            }
        }
        let mut world = Box::new([0u8; vanilla::ZT_WORLD_MGR]);
        let world_addr = world.as_mut_ptr() as u32;
        save_to_memory(world_addr + WORLD_MAP_WIDTH, MAP_W as i32);
        save_to_memory(world_addr + WORLD_MAP_HEIGHT, MAP_H as i32);
        save_to_memory(world_addr + WORLD_MAP_TILES, tiles.as_ptr() as u32);

        let mut hab_rows: Vec<Box<[u8; MAP_H * 0x28]>> = (0..MAP_W).map(|_| Box::new([0u8; MAP_H * 0x28])).collect();
        let mut hab_cols = Box::new([0u32; MAP_W * 3]);
        for (x, row) in hab_rows.iter_mut().enumerate() {
            let ptr = row.as_mut_ptr() as u32;
            hab_cols[x * 3] = ptr;
            hab_cols[x * 3 + 1] = ptr + (MAP_H * 0x28) as u32;
            hab_cols[x * 3 + 2] = ptr + (MAP_H * 0x28) as u32;
        }
        let mut hab_mgr = Box::new([0u8; vanilla::ZT_HABITAT_MGR]);
        let hab_mgr_addr = hab_mgr.as_mut_ptr() as u32;
        save_to_memory(hab_mgr_addr + HABITAT_MGR_COLUMNS, hab_cols.as_ptr() as u32);

        let world_slot = base() + GLOBAL_ZTWORLDMGR_RVA;
        let hab_slot = base() + GLOBAL_ZTHABITATMGR_RVA;
        let saved_world: u32 = get_from_memory(world_slot);
        let saved_hab_mgr: u32 = get_from_memory(hab_slot);
        save_to_memory(world_slot, world_addr);
        save_to_memory(hab_slot, hab_mgr_addr);

        Self {
            _world: world,
            tiles,
            _hab_mgr: hab_mgr,
            _hab_cols: hab_cols,
            hab_rows,
            saved_world,
            saved_hab_mgr,
        }
    }

    fn tile_ptr(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((x * MAP_H + y) * TILE_SIZE) as u32
    }

    fn set_habitat_at(&mut self, x: usize, y: usize, hab_ptr: u32) {
        let cell_addr = self.hab_rows[x].as_mut_ptr() as u32 + (y * 0x28) as u32;
        save_to_memory(cell_addr, hab_ptr);
    }
}

impl Drop for FakeWorldAndHabitats {
    fn drop(&mut self) {
        save_to_memory(base() + GLOBAL_ZTWORLDMGR_RVA, self.saved_world);
        save_to_memory(base() + GLOBAL_ZTHABITATMGR_RVA, self.saved_hab_mgr);
    }
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(hook_get_path);
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = Some(hook_go_to_dest_sub);
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = Some(hook_go_to_dest_sub_named);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = None;
    }
}

struct Fixture {
    goal: LadderGoal,
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    unit: Box<[u8; 0x280]>,
    _unit_vt: Box<[u32; UNIT_VTABLE_SLOTS]>,
    _unit_type: Box<[u8; vanilla::ZT_ANIMAL_TYPE]>,
    _unit_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    tank: Box<[u8; 0x1f0]>,
    _tank_vt: Box<[u32; HABITAT_VTABLE_SLOTS]>,
}

impl Fixture {
    fn new(class: LadderGoalClass, gate_in: u32, water_level: i32, tank_height: i32) -> Self {
        let unit_vt = make_unit_vtable();
        let unit_type_vt = make_type_vtable();
        let mut unit_type = Box::new([0u8; vanilla::ZT_ANIMAL_TYPE]);
        save_to_memory(unit_type.as_mut_ptr() as u32, unit_type_vt.as_ptr() as u32);

        let mut unit = Box::new([0u8; 0x280]);
        let unit_addr = unit.as_mut_ptr() as u32;
        save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
        save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);
        save_to_memory(unit_addr + ENTITY_TILE, gate_in);
        save_to_memory(unit_addr + ENTITY_POS, [160i32, 160, 48]);
        save_to_memory(unit_addr + UNIT_HABITAT_ID, 77u32);

        let tank_vt = make_habitat_vtable(false);
        let mut tank = Box::new([0u8; 0x1f0]);
        let tank_addr = tank.as_mut_ptr() as u32;
        save_to_memory(tank_addr, tank_vt.as_ptr() as u32);
        save_to_memory(tank_addr + HABITAT_ENTRANCE_TILE, gate_in);
        save_to_memory(tank_addr + HABITAT_ENTRANCE_ROTATION, 0u32);
        save_to_memory(tank_addr + HABITAT_TANK_HEIGHT, tank_height);
        save_to_memory(tank_addr + HABITAT_WATER_LEVEL, water_level);

        let goal = live_support::allocate_raw();
        let goal_vt = make_goal_vtable();
        save_to_memory(goal.0, goal_vt.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, unit_addr);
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

    fn unit_snapshot(&self) -> ([i32; 3], i32, u32) {
        let addr = self.unit_addr();
        (
            get_from_memory(addr + ENTITY_POS),
            get_from_memory(addr + ENTITY_DIRECTION),
            get_from_memory(addr + UNIT_MOVEMENT_STATE),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        live_support::free_raw(self.goal);
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalladder_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDER_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 45 {
        failures.push(format!("expected 45 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} is not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalladder_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDER_LIFECYCLE_LIVE";
    let mut failures = Vec::new();

    let unit_type_vt = make_type_vtable();
    let mut unit_type = Box::new([0u8; vanilla::ZT_ANIMAL_TYPE]);
    save_to_memory(unit_type.as_mut_ptr() as u32, unit_type_vt.as_ptr() as u32);
    let mut unit = Box::new([0u8; vanilla::ZT_ANIMAL]);
    let unit_addr = unit.as_mut_ptr() as u32;
    save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);

    let zt_unit_tag = base() + RVA_TAG_ZTUNIT;

    for class in LadderGoalClass::ALL {
        for (label, unit_arg, tags) in [
            ("null_unit", 0u32, vec![]),
            ("non_ztunit", unit_addr, vec![]),
            ("ztunit", unit_addr, vec![zt_unit_tag]),
        ] {
            {
                let mut g = reset_fake();
                g.unit_cast_tags = tags;
            }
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

pub(crate) fn run_ztgoalladderbaseinside_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDERBASEINSIDE_LIVE";
    let mut failures = Vec::new();
    let mut world = FakeWorldAndHabitats::install();
    let _intercepts = InterceptGuard::install();
    let gate_in = world.tile_ptr(2, 2);
    let other_tile = world.tile_ptr(3, 3);

    // init: false and true
    for in_tank in [false, true] {
        let r = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        reset_fake().is_in_tank = in_tank;
        let rr = live_support::real_base_inside_init(r.goal);
        let rc = take_calls();
        reset_fake().is_in_tank = in_tank;
        let pr = p.goal.base_inside_init();
        let pc = take_calls();
        if rr != pr || rc != pc {
            failures.push(format!("init({in_tank}): real=({rr},{rc:?}) port=({pr},{pc:?})"));
        }
    }

    // checkDone: null hab, not reached, reached on gate_in, reached off gate_in
    for (label, has_hab, reached, unit_tile) in [
        ("null_hab", false, true, gate_in),
        ("not_reached", true, false, gate_in),
        ("reached_on_gate", true, true, gate_in),
        ("reached_off_gate", true, true, other_tile),
    ] {
        let r = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        save_to_memory(r.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(p.unit_addr() + ENTITY_TILE, unit_tile);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.current_tank = if has_hab { r.tank_addr() } else { 0 };
            g.reached_target = reached;
        }
        live_support::real_base_inside_check_done(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.current_tank = if has_hab { p.tank_addr() } else { 0 };
            g.reached_target = reached;
        }
        p.goal.base_inside_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // decide: hasTarget, null hab, on gate_in success, off gate_in success, fail non-guest, fail guest
    let guest_tag = base() + RVA_TAG_ZTGUEST;
    for (label, has_target, has_hab, unit_tile, path_ok, dest_ok, is_guest) in [
        ("has_target", true, true, gate_in, true, true, false),
        ("null_hab", false, false, gate_in, true, true, false),
        ("on_gate_ok", false, true, gate_in, true, true, false),
        ("off_gate_ok", false, true, other_tile, true, true, false),
        ("fail_non_guest", false, true, other_tile, false, false, false),
        ("fail_guest", false, true, other_tile, true, false, true),
    ] {
        let r = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        save_to_memory(r.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(p.unit_addr() + ENTITY_TILE, unit_tile);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.current_tank = if has_hab { r.tank_addr() } else { 0 };
            g.get_path_ret = path_ok;
            g.go_to_dest_sub_ret = dest_ok;
            if is_guest {
                g.unit_cast_tags.push(guest_tag);
            }
        }
        live_support::real_base_inside_decide(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.current_tank = if has_hab { p.tank_addr() } else { 0 };
            g.get_path_ret = path_ok;
            g.go_to_dest_sub_ret = dest_ok;
            if is_guest {
                g.unit_cast_tags.push(guest_tag);
            }
        }
        p.goal.base_inside_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: swim_state != 2, swim_state == 2 + goal 0x7f, swim_state == 2 + other goal
    for (label, swim_state, goal_id) in [("swim_1", 1, 0x7f), ("swim_2_tank_exit", 2, 0x7f), ("swim_2_other", 2, 0x64)] {
        let r = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseInside, gate_in, 4, 6);
        save_to_memory(r.unit_addr() + UNIT_GOAL_ID, goal_id);
        save_to_memory(p.unit_addr() + UNIT_GOAL_ID, goal_id);

        reset_fake().swim_state = swim_state;
        live_support::real_base_inside_complete(r.goal);
        let rc = take_calls();

        reset_fake().swim_state = swim_state;
        p.goal.base_inside_complete();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("complete({label}): real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalladderbaseoutside_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDERBASEOUTSIDE_LIVE";
    let mut failures = Vec::new();
    let mut world = FakeWorldAndHabitats::install();
    let _intercepts = InterceptGuard::install();
    let gate_in = world.tile_ptr(2, 2);
    // Rotation 0 steps to neighbour (2, 1) or similar; resolve dynamically via getGateTileOut once tank is placed.
    let other_tile = world.tile_ptr(4, 4);

    // init: null hab, non-tank hab, tank hab
    for (label, has_hab, is_tank) in [("null_hab", false, false), ("not_tank", true, false), ("is_tank", true, true)] {
        let r = Fixture::new(LadderGoalClass::BaseOutside, gate_in, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseOutside, gate_in, 4, 6);
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        let rr = live_support::real_base_outside_init(r.goal);
        let rc = take_calls();
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        let pr = p.goal.base_outside_init();
        let pc = take_calls();
        if rr != pr || rc != pc {
            failures.push(format!("init({label}): real=({rr},{rc:?}) port=({pr},{pc:?})"));
        }
    }

    // Resolve gate_out for (2, 2) rotation 0.
    let probe = Fixture::new(LadderGoalClass::BaseOutside, gate_in, 4, 6);
    world.set_habitat_at(2, 2, probe.tank_addr());
    let gate_out = unsafe { openzt_detour::generated::zthabitat::GET_GATE_TILE_OUT.hooked()(probe.tank_addr() as *const u32) as u32 };
    let gate_out_x = get_from_memory::<i32>(gate_out + TILE_GRID_X) as usize;
    let gate_out_y = get_from_memory::<i32>(gate_out + TILE_GRID_Y) as usize;

    // checkDone
    for (label, reached, has_hab, unit_tile) in [
        ("not_reached", false, true, gate_out),
        ("null_hab", true, false, gate_out),
        ("on_gate_out", true, true, gate_out),
        ("off_gate_out", true, true, other_tile),
    ] {
        let r = Fixture::new(LadderGoalClass::BaseOutside, gate_in, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseOutside, gate_in, 4, 6);
        save_to_memory(r.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(p.unit_addr() + ENTITY_TILE, unit_tile);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.reached_target = reached;
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
        }
        live_support::real_base_outside_check_done(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.reached_target = reached;
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
        }
        p.goal.base_outside_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // Secondary tank placed at gate_out to exercise the water-level addition in decide.
    let out_tank_vt = make_habitat_vtable(true);
    let mut out_tank = Box::new([0u8; 0x1f0]);
    save_to_memory(out_tank.as_mut_ptr() as u32, out_tank_vt.as_ptr() as u32);
    save_to_memory(out_tank.as_mut_ptr() as u32 + HABITAT_WATER_LEVEL, 5i32);

    // decide
    for (label, has_target, has_hab, has_gate, out_is_tank, path_ok, dest_ok) in [
        ("has_target", true, true, true, false, true, true),
        ("null_hab", false, false, true, false, true, true),
        ("null_gate", false, true, false, false, true, true),
        ("dry_out_ok", false, true, true, false, true, true),
        ("tank_out_ok", false, true, true, true, true, true),
        ("path_fail", false, true, true, false, false, true),
        ("dest_fail", false, true, true, false, true, false),
    ] {
        let r = Fixture::new(LadderGoalClass::BaseOutside, if has_gate { gate_in } else { 0 }, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseOutside, if has_gate { gate_in } else { 0 }, 4, 6);
        world.set_habitat_at(gate_out_x, gate_out_y, if out_is_tank { out_tank.as_ptr() as u32 } else { 0 });

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.get_path_ret = path_ok;
            g.go_to_dest_sub_ret = dest_ok;
        }
        live_support::real_base_outside_decide(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.get_path_ret = path_ok;
            g.go_to_dest_sub_ret = dest_ok;
        }
        p.goal.base_outside_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }
    world.set_habitat_at(gate_out_x, gate_out_y, 0);

    // complete
    {
        let r = Fixture::new(LadderGoalClass::BaseOutside, gate_in, 4, 6);
        let p = Fixture::new(LadderGoalClass::BaseOutside, gate_in, 4, 6);
        drop(reset_fake());
        live_support::real_base_outside_complete(r.goal);
        let rc = take_calls();
        drop(reset_fake());
        p.goal.base_outside_complete();
        let pc = take_calls();
        if rc != pc {
            failures.push(format!("complete: real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalladderdowninside_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDERDOWNINSIDE_LIVE";
    let mut failures = Vec::new();
    let mut world = FakeWorldAndHabitats::install();
    let _intercepts = InterceptGuard::install();
    let gate_in = world.tile_ptr(2, 2);
    let other_tile = world.tile_ptr(4, 4);

    // init: null hab and valid hab
    for (label, has_hab) in [("null_hab", false), ("valid_hab", true)] {
        let r = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        reset_fake().current_tank = if has_hab { r.tank_addr() } else { 0 };
        let rr = live_support::real_down_inside_init(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        reset_fake().current_tank = if has_hab { p.tank_addr() } else { 0 };
        let pr = p.goal.down_inside_init();
        let pc = take_calls();

        if rr != pr || rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "init({label}): real=({rr},{rc:?},{:?}) port=({pr},{pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    // abort
    {
        let r = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        live_support::real_down_inside_abort(r.goal);
        p.goal.down_inside_abort();
        if r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!("abort: real={:?} port={:?}", r.unit_snapshot(), p.unit_snapshot()));
        }
    }

    // checkDone: null hab, not reached on/off gate_in, reached above/at target_z
    for (label, has_hab, reached, unit_tile, unit_z) in [
        ("null_hab", false, true, gate_in, 0),
        ("not_reached_on_gate", true, false, gate_in, 0),
        ("not_reached_off_gate", true, false, other_tile, 0),
        ("reached_above_z", true, true, gate_in, 500),
        ("reached_at_z", true, true, gate_in, 10),
    ] {
        let r = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        save_to_memory(r.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(p.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(r.unit_addr() + ENTITY_POS_Z, unit_z);
        save_to_memory(p.unit_addr() + ENTITY_POS_Z, unit_z);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.current_tank = if has_hab { r.tank_addr() } else { 0 };
            g.reached_target = reached;
        }
        live_support::real_down_inside_check_done(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.current_tank = if has_hab { p.tank_addr() } else { 0 };
            g.reached_target = reached;
        }
        p.goal.down_inside_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // decide: hasTarget, null hab, valid hab
    for (label, has_target, has_hab) in [("has_target", true, true), ("null_hab", false, false), ("valid_hab", false, true)] {
        let r = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.current_tank = if has_hab { r.tank_addr() } else { 0 };
            g.go_to_dest_sub_named_ret = true;
        }
        live_support::real_down_inside_decide(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.current_tank = if has_hab { p.tank_addr() } else { 0 };
            g.go_to_dest_sub_named_ret = true;
        }
        p.goal.down_inside_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete
    {
        let r = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownInside, gate_in, 3, 6);
        drop(reset_fake());
        live_support::real_down_inside_complete(r.goal);
        let rc = take_calls();
        drop(reset_fake());
        p.goal.down_inside_complete();
        let pc = take_calls();
        if rc != pc {
            failures.push(format!("complete: real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalladderdownoutside_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDERDOWNOUTSIDE_LIVE";
    let mut failures = Vec::new();
    let mut world = FakeWorldAndHabitats::install();
    let _intercepts = InterceptGuard::install();
    let gate_in = world.tile_ptr(2, 2);
    let other_tile = world.tile_ptr(4, 4);

    let probe = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
    world.set_habitat_at(2, 2, probe.tank_addr());
    let gate_out = unsafe { openzt_detour::generated::zthabitat::GET_GATE_TILE_OUT.hooked()(probe.tank_addr() as *const u32) as u32 };
    let mut expected_base_out = [0i32; 3];
    unsafe {
        openzt_detour::generated::zttankexhibit::GET_LADDER_BASE_OUTSIDE_POS.hooked()(
            probe.tank_addr() as *const u32,
            expected_base_out.as_mut_ptr(),
        );
    }

    // init: null hab and valid hab
    for (label, has_hab) in [("null_hab", false), ("valid_hab", true)] {
        let r = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        reset_fake().current_tank = if has_hab { r.tank_addr() } else { 0 };
        let rr = live_support::real_down_outside_init(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        reset_fake().current_tank = if has_hab { p.tank_addr() } else { 0 };
        let pr = p.goal.down_outside_init();
        let pc = take_calls();

        if rr != pr || rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "init({label}): real=({rr},{rc:?},{:?}) port=({pr},{pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    // abort
    {
        let r = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        drop(reset_fake());
        live_support::real_down_outside_abort(r.goal);
        let rc = take_calls();
        drop(reset_fake());
        p.goal.down_outside_abort();
        let pc = take_calls();
        if rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "abort: real=({rc:?},{:?}) port=({pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    // checkDone
    for (label, has_hab, is_tank, reached, unit_tile, target_pos) in [
        ("null_hab", false, true, true, gate_out, expected_base_out),
        ("not_tank", true, false, true, gate_out, expected_base_out),
        ("not_reached_on_gate", true, true, false, gate_out, expected_base_out),
        ("not_reached_off_gate", true, true, false, other_tile, expected_base_out),
        ("reached_match", true, true, true, gate_out, expected_base_out),
        ("reached_mismatch", true, true, true, gate_out, [999, 999, 999]),
    ] {
        let r = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        save_to_memory(r.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(p.unit_addr() + ENTITY_TILE, unit_tile);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.reached_target = reached;
            g.goal_target_pos = target_pos;
        }
        live_support::real_down_outside_check_done(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.reached_target = reached;
            g.goal_target_pos = target_pos;
        }
        p.goal.down_outside_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // decide
    for (label, has_target, has_hab, is_tank) in [
        ("has_target", true, true, true),
        ("null_hab", false, false, true),
        ("not_tank", false, true, false),
        ("valid_tank", false, true, true),
    ] {
        let r = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.go_to_dest_sub_named_ret = true;
        }
        live_support::real_down_outside_decide(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.go_to_dest_sub_named_ret = true;
        }
        p.goal.down_outside_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: null hab, z already >= min_z, z < min_z (raises z via moveEntity)
    // tile.z = 2, water_level = 3 -> min_z = (3 + 2) * 16 = 80
    for (label, has_hab, unit_z) in [("null_hab", false, 40), ("z_high", true, 96), ("z_low_raises", true, 40)] {
        let r = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::DownOutside, gate_in, 3, 6);
        save_to_memory(r.unit_addr() + ENTITY_POS_Z, unit_z);
        save_to_memory(p.unit_addr() + ENTITY_POS_Z, unit_z);

        world.set_habitat_at(2, 2, r.tank_addr());
        reset_fake().current_tank = if has_hab { r.tank_addr() } else { 0 };
        live_support::real_down_outside_complete(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        reset_fake().current_tank = if has_hab { p.tank_addr() } else { 0 };
        p.goal.down_outside_complete();
        let pc = take_calls();

        if rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "complete({label}): real=({rc:?},{:?}) port=({pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalladderupinside_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDERUPINSIDE_LIVE";
    let mut failures = Vec::new();
    let mut world = FakeWorldAndHabitats::install();
    let _intercepts = InterceptGuard::install();
    let gate_in = world.tile_ptr(2, 2);
    let other_tile = world.tile_ptr(4, 4);

    let probe = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
    world.set_habitat_at(2, 2, probe.tank_addr());
    let mut expected_top_in = [0i32; 3];
    unsafe {
        openzt_detour::generated::zttankexhibit::GET_LADDER_TOP_INSIDE_POS.hooked()(
            probe.tank_addr() as *const u32,
            expected_top_in.as_mut_ptr(),
        );
    }

    // init: null hab and valid hab (with distinct unit pos.z to verify z-preservation)
    for (label, has_hab, unit_z) in [("null_hab", false, 77), ("valid_hab", true, 77)] {
        let r = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
        save_to_memory(r.unit_addr() + ENTITY_POS_Z, unit_z);
        save_to_memory(p.unit_addr() + ENTITY_POS_Z, unit_z);

        world.set_habitat_at(2, 2, r.tank_addr());
        reset_fake().current_tank = if has_hab { r.tank_addr() } else { 0 };
        let rr = live_support::real_up_inside_init(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        reset_fake().current_tank = if has_hab { p.tank_addr() } else { 0 };
        let pr = p.goal.up_inside_init();
        let pc = take_calls();

        if rr != pr || rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "init({label}): real=({rr},{rc:?},{:?}) port=({pr},{pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    // checkDone: null hab, not reached on/off gate_in, reached match/mismatch
    for (label, has_hab, reached, unit_tile, target_pos) in [
        ("null_hab", false, true, gate_in, expected_top_in),
        ("not_reached_on_gate", true, false, gate_in, expected_top_in),
        ("not_reached_off_gate", true, false, other_tile, expected_top_in),
        ("reached_match", true, true, gate_in, expected_top_in),
        ("reached_mismatch", true, true, gate_in, [999, 999, 999]),
    ] {
        let r = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
        save_to_memory(r.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(p.unit_addr() + ENTITY_TILE, unit_tile);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.current_tank = if has_hab { r.tank_addr() } else { 0 };
            g.reached_target = reached;
            g.goal_target_pos = target_pos;
        }
        live_support::real_up_inside_check_done(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.current_tank = if has_hab { p.tank_addr() } else { 0 };
            g.reached_target = reached;
            g.goal_target_pos = target_pos;
        }
        p.goal.up_inside_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // decide: hasTarget, null hab, valid hab
    for (label, has_target, has_hab) in [("has_target", true, true), ("null_hab", false, false), ("valid_hab", false, true)] {
        let r = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.current_tank = if has_hab { r.tank_addr() } else { 0 };
            g.go_to_dest_sub_named_ret = true;
        }
        live_support::real_up_inside_decide(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.current_tank = if has_hab { p.tank_addr() } else { 0 };
            g.go_to_dest_sub_named_ret = true;
        }
        p.goal.up_inside_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: null hab, goal == 0x7f (TankExit -> DownOutside), other goal (clearBS + clear)
    for (label, has_hab, goal_id) in [("null_hab", false, 0x7fi32), ("tank_exit", true, 0x7f), ("other_goal", true, 0x6e)] {
        let r = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpInside, gate_in, 3, 6);
        save_to_memory(r.unit_addr() + UNIT_GOAL_ID, goal_id);
        save_to_memory(p.unit_addr() + UNIT_GOAL_ID, goal_id);

        world.set_habitat_at(2, 2, r.tank_addr());
        reset_fake().current_tank = if has_hab { r.tank_addr() } else { 0 };
        live_support::real_up_inside_complete(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        reset_fake().current_tank = if has_hab { p.tank_addr() } else { 0 };
        p.goal.up_inside_complete();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("complete({label}): real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalladderupoutside_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLADDERUPOUTSIDE_LIVE";
    let mut failures = Vec::new();
    let mut world = FakeWorldAndHabitats::install();
    let _intercepts = InterceptGuard::install();
    let gate_in = world.tile_ptr(2, 2);
    let other_tile = world.tile_ptr(4, 4);

    let probe = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);
    world.set_habitat_at(2, 2, probe.tank_addr());
    let gate_out = unsafe { openzt_detour::generated::zthabitat::GET_GATE_TILE_OUT.hooked()(probe.tank_addr() as *const u32) as u32 };
    let mut expected_top_out = [0i32; 3];
    unsafe {
        openzt_detour::generated::zttankexhibit::GET_LADDER_TOP_OUTSIDE_POS.hooked()(
            probe.tank_addr() as *const u32,
            expected_top_out.as_mut_ptr(),
        );
    }

    // init: null hab, not tank, valid tank
    for (label, has_hab, is_tank) in [("null_hab", false, true), ("not_tank", true, false), ("valid_tank", true, true)] {
        let r = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        let rr = live_support::real_up_outside_init(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        let pr = p.goal.up_outside_init();
        let pc = take_calls();

        if rr != pr || rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "init({label}): real=({rr},{rc:?},{:?}) port=({pr},{pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    // abort: in tank vs not in tank
    for (label, in_tank) in [("not_in_tank", false), ("in_tank", true)] {
        let r = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);

        reset_fake().is_in_tank = in_tank;
        live_support::real_up_outside_abort(r.goal);
        let rc = take_calls();

        reset_fake().is_in_tank = in_tank;
        p.goal.up_outside_abort();
        let pc = take_calls();

        if rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "abort({label}): real=({rc:?},{:?}) port=({pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    // checkDone: null hab, not tank, not reached on/off gate_out, reached match/mismatch
    for (label, has_hab, is_tank, reached, unit_tile, target_pos) in [
        ("null_hab", false, true, true, gate_out, expected_top_out),
        ("not_tank", true, false, true, gate_out, expected_top_out),
        ("not_reached_on_gate", true, true, false, gate_out, expected_top_out),
        ("not_reached_off_gate", true, true, false, other_tile, expected_top_out),
        ("reached_match", true, true, true, gate_out, expected_top_out),
        ("reached_mismatch", true, true, true, gate_out, [999, 999, 999]),
    ] {
        let r = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);
        save_to_memory(r.unit_addr() + ENTITY_TILE, unit_tile);
        save_to_memory(p.unit_addr() + ENTITY_TILE, unit_tile);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.reached_target = reached;
            g.goal_target_pos = target_pos;
        }
        live_support::real_up_outside_check_done(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.reached_target = reached;
            g.goal_target_pos = target_pos;
        }
        p.goal.up_outside_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // decide: hasTarget, null hab, not tank, valid tank
    for (label, has_target, has_hab, is_tank) in [
        ("has_target", true, true, true),
        ("null_hab", false, false, true),
        ("not_tank", false, true, false),
        ("valid_tank", false, true, true),
    ] {
        let r = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.go_to_dest_sub_named_ret = true;
        }
        live_support::real_up_outside_decide(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
            g.go_to_dest_sub_named_ret = true;
        }
        p.goal.up_outside_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: null hab, not tank, valid tank (moves to platform pos, clearBS, clear)
    for (label, has_hab, is_tank) in [("null_hab", false, true), ("not_tank", true, false), ("valid_tank", true, true)] {
        let r = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);
        let p = Fixture::new(LadderGoalClass::UpOutside, gate_in, 3, 6);

        world.set_habitat_at(2, 2, r.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { r.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        live_support::real_up_outside_complete(r.goal);
        let rc = take_calls();

        world.set_habitat_at(2, 2, p.tank_addr());
        {
            let mut g = reset_fake();
            g.habitat_by_id = if has_hab { p.tank_addr() } else { 0 };
            g.is_tank = is_tank;
        }
        p.goal.up_outside_complete();
        let pc = take_calls();

        if rc != pc || r.unit_snapshot() != p.unit_snapshot() {
            failures.push(format!(
                "complete({label}): real=({rc:?},{:?}) port=({pc:?},{:?})",
                r.unit_snapshot(),
                p.unit_snapshot()
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}
