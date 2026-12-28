//! Live reimplementation-comparison tests for `ztgoaltankupkeep.rs` (`ZTGoalCleanTank`, `ZTGoalCleaningTank`,
//! `ZTGoalGoToFilter`, `ZTGoalFixFilter`, and `ZTStaff::addInvalidEntity`).
//!
//! The real vanilla bodies (the macro-generated `_DETOUR.call`) and the Rust port (`.hooked()`) run against identical
//! fixtures: goal buffers with a recording vtable, fake keepers/tanks/tiles for the two keeper goals, and a standalone
//! `ZTMaint` worker over the live world's own map for the two filter goals. Pathing, task completion, `setBSNew`,
//! `getRandomTile`, `cleanWaterAmount` and `ZTTankFilter::service` are intercepted so each pole sees the same answers.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::{Mutex, MutexGuard};

use openzt_detour::generated::{
    bfmap::GET_NEIGHBORS_0 as BFMAP_GET_NEIGHBORS,
    poolalloc::ALLOCATE as POOL_ALLOCATE,
    standalone::OPERATOR_NEW,
    ztgoalcleantank::{
        CHECK_DONE as CLEAN_TANK_CHECK_DONE, COMPLETE as CLEAN_TANK_COMPLETE, CONSTRUCTOR as CLEAN_TANK_CONSTRUCTOR,
        DECIDE as CLEAN_TANK_DECIDE, GET_TYPE as CLEAN_TANK_GET_TYPE,
    },
    ztgoalcleaningtank::{
        CHECK_DONE as CLEANING_TANK_CHECK_DONE, COMPLETE as CLEANING_TANK_COMPLETE,
        CONSTRUCTOR as CLEANING_TANK_CONSTRUCTOR, DECIDE as CLEANING_TANK_DECIDE, GET_TYPE as CLEANING_TANK_GET_TYPE,
    },
    ztgoalfixfilter::{
        COMPLETE as FIX_FILTER_COMPLETE, CONSTRUCTOR as FIX_FILTER_CONSTRUCTOR, FIX_FILTER as FIX_FILTER_FIX_FILTER,
        GET_TYPE as FIX_FILTER_GET_TYPE, INIT as FIX_FILTER_INIT,
    },
    ztgoalgotofilter::{
        CHECK_DONE as GO_TO_FILTER_CHECK_DONE, COMPLETE as GO_TO_FILTER_COMPLETE,
        CONSTRUCTOR as GO_TO_FILTER_CONSTRUCTOR, DECIDE as GO_TO_FILTER_DECIDE,
        FIND_TILE_NEAR_FILTER as GO_TO_FILTER_FIND_TILE_NEAR_FILTER, GET_TYPE as GO_TO_FILTER_GET_TYPE,
    },
};

use crate::{
    bfentity::set_bs_override,
    bfgoal::{goal_slots, BFGOAL_VTABLE_RVA},
    bfunit::live_support::intercept as bfunit_intercept,
    globals::{get_module_base, globals},
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string,
    zthabitat::support::free_event_vector_buffer,
    zthabitatmgr::intercept as habitat_intercept,
    ztgoalmaint::goal_offsets,
    ztgoaltankupkeep::{
        intercept as ztgoaltankupkeep_intercept, live_support, CLEANING_TANK_GOAL_TYPE, CLEANING_TANK_VTABLE_RVA,
        CLEAN_TANK_GOAL_TYPE, CLEAN_TANK_VTABLE_RVA, FIX_FILTER_GOAL_TYPE, FIX_FILTER_VTABLE_RVA,
        GO_TO_FILTER_GOAL_TYPE, GO_TO_FILTER_VTABLE_RVA, TANK_UPKEEP_GOAL_SIZE,
    },
    ztmaint::{live_support as ztmaint_live_support, live_support::intercept as ztmaint_intercept, ZTMaint},
    ztstaff::staff_offsets,
    zttankfilter::{intercept as zttankfilter_intercept, TANK_FILTER_TYPE_TAG_RVA},
};

const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_TAG_ZTMAINT: u32 = 0x0023_8780;

const GOAL_WORDS: usize = TANK_UPKEEP_GOAL_SIZE as usize / 4;
const UNIT_WORDS: usize = 0x400 / 4;
const TANK_WORDS: usize = 0x200 / 4;
const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const KEEPER_VTABLE_SLOTS: usize = 0x340 / 4;
const WORKER_VTABLE_SLOTS: usize = 204;
const TILE_BYTES: usize = 0x8c;

const ENTITY_TYPE_128: u32 = 0x128;
const ENTITY_POS_X_114: u32 = 0x114;
const ENTITY_POS_Y_118: u32 = 0x118;
const UNIT_VERTICAL_DIRECTION_208: u32 = 0x208;
const UNIT_TANK_SELECTOR_258: u32 = 0x258;
const MAINT_TARGET_TILE_234: u32 = 0x234;
const MAINT_TASK_FAILED_2A4: u32 = 0x2a4;
const MAINT_TASK_2C0: u32 = 0x2c0;
const TYPE_CLEAN_PCT_204: u32 = 0x204;
const TYPE_CLEAN_THRESHOLD_208: u32 = 0x208;
const TANK_WATER_LEVEL_188: u32 = 0x188;
const TANK_WATER_PURITY_1A8: u32 = 0x1a8;
const TILE_ENTITY_10: u32 = 0x10;
const TILE_POSITION_34: u32 = 0x34;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

#[derive(Default)]
struct State {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    tank: u32,
    goal_tile: u32,
    has_target: bool,
    reached_target: bool,
    random_tile: u32,
    random_tile_ahead: u32,
    get_path_ok: bool,
    path_ok_tiles: Vec<u32>,
    go_to_dest_sub_ok: bool,
    named_ok: bool,
    set_bs_ok: bool,
    active_unit: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap()
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(state().get_or_insert_with(State::default))
}

fn log(msg: String) {
    with_state(|s| s.calls.push(msg));
}

fn reset_state(init: impl FnOnce(&mut State)) {
    let mut s = State::default();
    init(&mut s);
    *state() = Some(s);
}

fn take_calls() -> Vec<String> {
    with_state(|s| std::mem::take(&mut s.calls))
}

// ---- Vtable stubs -----------------------------------------------------------------------------------------------------

unsafe extern "thiscall" fn v_type_is_cast_class(this: u32, tag: u32) -> u32 {
    let tag_rva = tag.wrapping_sub(base());
    let matched = with_state(|s| s.cast_pairs.iter().any(|&(t, r)| t == this && r == tag_rva));
    if matched { 0xdead_0001 } else { 0xdead_0000 }
}

unsafe extern "thiscall" fn v_goal_reset_sub_target(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    log(format!("goal::resetSub({goal_id:#x}, {target_id}, {tile:#x})"));
}

unsafe extern "thiscall" fn v_goal_set_done(_this: u32, done: u8) {
    log(format!("goal::setDone({done})"));
}

unsafe extern "thiscall" fn v_goal_set_goal_tile(_this: u32, tile: u32) {
    log(format!("goal::setGoalTile({tile:#x})"));
}

unsafe extern "thiscall" fn v_goal_clear(_this: u32) {
    log("goal::clear()".to_string());
}

unsafe extern "thiscall" fn v_goal_get_goal_tile(_this: u32) -> u32 {
    with_state(|s| s.goal_tile)
}

unsafe extern "thiscall" fn v_goal_has_target(_this: u32) -> u32 {
    if with_state(|s| s.has_target) { 0xbeef_0001 } else { 0xbeef_0000 }
}

unsafe extern "thiscall" fn v_goal_reached_target(_this: u32) -> u32 {
    if with_state(|s| s.reached_target) { 0xbeef_0001 } else { 0xbeef_0000 }
}

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[goal_slots::RESET_SUB_TARGET as usize / 4] = v_goal_reset_sub_target as *const () as u32;
    vt[goal_slots::SET_DONE as usize / 4] = v_goal_set_done as *const () as u32;
    vt[goal_slots::SET_GOAL_TILE as usize / 4] = v_goal_set_goal_tile as *const () as u32;
    vt[goal_slots::CLEAR as usize / 4] = v_goal_clear as *const () as u32;
    vt[goal_slots::GET_GOAL_TILE as usize / 4] = v_goal_get_goal_tile as *const () as u32;
    vt[goal_slots::HAS_TARGET as usize / 4] = v_goal_has_target as *const () as u32;
    vt[goal_slots::REACHED_TARGET as usize / 4] = v_goal_reached_target as *const () as u32;
    vt
}

fn make_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = v_type_is_cast_class as *const () as u32;
    vt
}

unsafe extern "thiscall" fn v_unit_reset_move_anim_138(_this: u32) {
    log("unit::resetMoveAnim()".to_string());
}

unsafe extern "thiscall" fn v_unit_set_move_target_1b0(_this: u32, name: u32) {
    let text = String::from_utf8_lossy(&vanilla_string::object_bytes(name)).into_owned();
    log(format!("unit::setMoveTarget({text:?})"));
}

unsafe extern "thiscall" fn v_unit_pick_z_dest_1f8(_this: u32, pos: u32) {
    let (x, y, z) = (get_from_memory::<i32>(pos), get_from_memory::<i32>(pos + 4), get_from_memory::<i32>(pos + 8));
    log(format!("unit::pickZDest(({x},{y},{z}))"));
    save_to_memory::<i32>(pos + 8, z + 5);
}

unsafe extern "thiscall" fn v_unit_get_tank_250(_this: u32, arg: u32) -> u32 {
    log(format!("unit::getTank({arg})"));
    with_state(|s| s.tank)
}

fn make_keeper_vtable() -> Box<[u32; KEEPER_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; KEEPER_VTABLE_SLOTS]);
    vt[0x138 / 4] = v_unit_reset_move_anim_138 as *const () as u32;
    vt[0x1b0 / 4] = v_unit_set_move_target_1b0 as *const () as u32;
    vt[0x1f8 / 4] = v_unit_pick_z_dest_1f8 as *const () as u32;
    vt[0x250 / 4] = v_unit_get_tank_250 as *const () as u32;
    vt
}

unsafe extern "thiscall" fn v_worker_set_target_tile_2d8(_this: u32, tile: u32, flag: u32) {
    log(format!("unit::setGoalTile({tile:#x}, {flag})"));
}

// ---- Intercepts -------------------------------------------------------------------------------------------------------

fn hook_habitat_call(entry: &str, args: &[u32]) -> Option<u32> {
    match entry {
        "getRandomClearTileAhead" => {
            let result = with_state(|s| s.random_tile_ahead);
            log(format!("hab::getRandomClearTileAhead(unit_nz={})->{result:#x}", args[1] != 0));
            Some(result)
        }
        "getRandomTile" => {
            let result = with_state(|s| s.random_tile);
            log(format!("hab::getRandomTile()->{result:#x}"));
            Some(result)
        }
        "cleanWaterAmount" => {
            log(format!("tank::cleanWaterAmount({})", args[1] as i32));
            Some(0)
        }
        _ => None,
    }
}

fn hook_get_path(_unit: u32, pos: u32, flag: u32) -> Option<bool> {
    let (x, y, z) = (get_from_memory::<i32>(pos), get_from_memory::<i32>(pos + 4), get_from_memory::<i32>(pos + 8));
    let ok = with_state(|s| s.get_path_ok);
    log(format!("unit::getPathPos(({x},{y},{z}), {flag})->{ok}"));
    Some(ok)
}

fn hook_get_path_to_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    with_state(|s| {
        if unit != s.active_unit {
            return None;
        }
        let ok = s.path_ok_tiles.contains(&tile);
        s.calls.push(format!("unit::getPathTile({tile:#x}, {flag})->{ok}"));
        Some(ok)
    })
}

fn hook_go_to_dest_sub(unit: u32, arg: bool) -> Option<bool> {
    let ok = with_state(|s| {
        if s.active_unit != 0 && unit != s.active_unit {
            return None;
        }
        Some(s.go_to_dest_sub_ok)
    })?;
    log(format!("unit::goToDestSub({arg})->{ok}"));
    Some(ok)
}

fn hook_go_to_dest_sub_named(_unit: u32, name: u32, call_flag: u8, force: u8) -> Option<bool> {
    let text = String::from_utf8_lossy(&vanilla_string::object_bytes(name)).into_owned();
    let ok = with_state(|s| s.named_ok);
    log(format!("unit::goToDestSubNamed({text:?}, {call_flag}, {force})->{ok}"));
    Some(ok)
}

fn hook_set_bs(this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let ok = with_state(|s| {
        if this != s.active_unit {
            return None;
        }
        Some(s.set_bs_ok)
    })?;
    let name = String::from_utf8_lossy(&vanilla_string::range_bytes(begin, end)).into_owned();
    log(format!("setBSNew({name},{call_flag},{force},{clear_mode})={ok}"));
    Some(ok)
}

fn hook_finish_task(maint: u32) -> bool {
    let active = with_state(|s| s.active_unit);
    if maint != active {
        return false;
    }
    log("finishTask".to_string());
    true
}

fn hook_service(filter: u32) {
    log(format!("filter::service({filter:#x})"));
}

fn hook_add_invalid_entity(_staff: u32, id: u32) -> bool {
    log(format!("staff::addInvalidEntity({id})"));
    true
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *habitat_intercept::HABITAT_CALL.lock().unwrap() = Some(hook_habitat_call);
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(hook_get_path);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(hook_get_path_to_tile);
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = Some(hook_go_to_dest_sub);
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = Some(hook_go_to_dest_sub_named);
        *set_bs_override::HOOK.lock().unwrap() = Some(hook_set_bs);
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = Some(hook_finish_task);
        *zttankfilter_intercept::SERVICE.lock().unwrap() = Some(hook_service);
        *ztgoaltankupkeep_intercept::ADD_INVALID_ENTITY.lock().unwrap() = Some(hook_add_invalid_entity);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *habitat_intercept::HABITAT_CALL.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = None;
        *zttankfilter_intercept::SERVICE.lock().unwrap() = None;
        *ztgoaltankupkeep_intercept::ADD_INVALID_ENTITY.lock().unwrap() = None;
        *state() = None;
    }
}

// ---- Real/port dispatch -----------------------------------------------------------------------------------------------

/// Which pole of a comparison a closure runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pole {
    Real,
    Port,
}

macro_rules! call_pole {
    ($pole:expr, $real:expr, $port:expr) => {
        match $pole {
            Pole::Real => unsafe { $real },
            Pole::Port => unsafe { $port },
        }
    };
}

/// Runs `f` for both poles and returns `(real, port)`.
fn both<R>(mut f: impl FnMut(Pole) -> R) -> (R, R) {
    let real = f(Pole::Real);
    let port = f(Pole::Port);
    (real, port)
}

// =====================================================================================================================
// ZTGOALTANKUPKEEP_DETOURS_ENABLED
// =====================================================================================================================

pub(crate) fn run_ztgoaltankupkeep_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 26 {
        failures.push(format!("expected 26 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour {name} not enabled"));
        }
    }
    finish_test("ZTGOALTANKUPKEEP_DETOURS_ENABLED", failures, failure_log)
}

// =====================================================================================================================
// ZTGOALTANKUPKEEP_LIFECYCLE_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoaltankupkeep_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _intercepts = InterceptGuard::install();

    let type_vt = make_type_vtable();
    let mut keeper_type = FakeObject::<class::AnyEntityType>::new();
    keeper_type[0] = type_vt.as_ptr() as u32;
    let mut maint_type = FakeObject::<class::AnyEntityType>::new();
    maint_type[0] = type_vt.as_ptr() as u32;
    let mut other_type = FakeObject::<class::AnyEntityType>::new();
    other_type[0] = type_vt.as_ptr() as u32;

    let mut keeper_unit = FakeObject::<class::AnyUnit>::new();
    keeper_unit[ENTITY_TYPE_128 as usize / 4] = keeper_type.as_ptr() as u32;
    let mut maint_unit = FakeObject::<class::AnyUnit>::new();
    maint_unit[ENTITY_TYPE_128 as usize / 4] = maint_type.as_ptr() as u32;
    let mut other_unit = FakeObject::<class::AnyUnit>::new();
    other_unit[ENTITY_TYPE_128 as usize / 4] = other_type.as_ptr() as u32;
    let keeper_u = keeper_unit.as_ptr() as u32;
    let maint_u = maint_unit.as_ptr() as u32;
    let other_u = other_unit.as_ptr() as u32;

    reset_state(|s| {
        s.cast_pairs.push((keeper_type.as_ptr() as u32, RVA_TAG_ZTKEEPER));
        s.cast_pairs.push((maint_type.as_ptr() as u32, RVA_TAG_ZTMAINT));
    });

    type Ctor = unsafe fn(u32, u32, i32) -> u32;
    type Dtor = unsafe fn(u32, u8) -> u32;
    type GetType = unsafe fn(u32) -> i32;
    struct Class {
        name: &'static str,
        vtable_rva: u32,
        goal_type: i32,
        typed_unit: u32,
        real_ctor: Ctor,
        port_ctor: Ctor,
        real_dtor: Dtor,
        port_dtor: Dtor,
        real_get_type: GetType,
        port_get_type: GetType,
    }
    let classes = [
        Class {
            name: "ZTGoalCleanTank",
            vtable_rva: CLEAN_TANK_VTABLE_RVA,
            goal_type: CLEAN_TANK_GOAL_TYPE,
            typed_unit: keeper_u,
            real_ctor: live_support::real_clean_construct,
            port_ctor: |t, u, id| unsafe { CLEAN_TANK_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            real_dtor: live_support::real_clean_destruct,
            port_dtor: |t, f| unsafe { crate::ztgoaltankupkeep::CLEAN_TANK_DESTRUCTOR.hooked()(t as *const u32, f) as u32 },
            real_get_type: live_support::real_clean_get_type,
            port_get_type: |t| unsafe { CLEAN_TANK_GET_TYPE.hooked()(t as *const u32) },
        },
        Class {
            name: "ZTGoalCleaningTank",
            vtable_rva: CLEANING_TANK_VTABLE_RVA,
            goal_type: CLEANING_TANK_GOAL_TYPE,
            typed_unit: keeper_u,
            real_ctor: live_support::real_cleaning_construct,
            port_ctor: |t, u, id| unsafe { CLEANING_TANK_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            real_dtor: live_support::real_cleaning_destruct,
            port_dtor: |t, f| unsafe { crate::ztgoaltankupkeep::CLEANING_TANK_DESTRUCTOR.hooked()(t as *const u32, f) as u32 },
            real_get_type: live_support::real_cleaning_get_type,
            port_get_type: |t| unsafe { CLEANING_TANK_GET_TYPE.hooked()(t as *const u32) },
        },
        Class {
            name: "ZTGoalGoToFilter",
            vtable_rva: GO_TO_FILTER_VTABLE_RVA,
            goal_type: GO_TO_FILTER_GOAL_TYPE,
            typed_unit: maint_u,
            real_ctor: live_support::real_go_to_construct,
            port_ctor: |t, u, id| unsafe { GO_TO_FILTER_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            real_dtor: live_support::real_go_to_destruct,
            port_dtor: |t, f| unsafe { crate::ztgoaltankupkeep::GO_TO_FILTER_DESTRUCTOR.hooked()(t as *const u32, f) as u32 },
            real_get_type: live_support::real_go_to_get_type,
            port_get_type: |t| unsafe { GO_TO_FILTER_GET_TYPE.hooked()(t as *const u32) },
        },
        Class {
            name: "ZTGoalFixFilter",
            vtable_rva: FIX_FILTER_VTABLE_RVA,
            goal_type: FIX_FILTER_GOAL_TYPE,
            typed_unit: maint_u,
            real_ctor: live_support::real_fix_construct,
            port_ctor: |t, u, id| unsafe { FIX_FILTER_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            real_dtor: live_support::real_fix_destruct,
            port_dtor: |t, f| unsafe { crate::ztgoaltankupkeep::FIX_FILTER_DESTRUCTOR.hooked()(t as *const u32, f) as u32 },
            real_get_type: live_support::real_fix_get_type,
            port_get_type: |t| unsafe { FIX_FILTER_GET_TYPE.hooked()(t as *const u32) },
        },
    ];

    for class in &classes {
        let name = class.name;
        for (case, unit, expected_typed) in [
            ("typed_unit", class.typed_unit, class.typed_unit),
            ("wrong_unit", if class.typed_unit == keeper_u { maint_u } else { keeper_u }, 0),
            ("other_unit", other_u, 0),
            ("null_unit", 0, 0),
        ] {
            let mut real_buf = FakeObject::<class::AnyGoal>::new();
real_buf.fill(0x5a5a_5a5a);
            let mut port_buf = FakeObject::<class::AnyGoal>::new();
port_buf.fill(0x5a5a_5a5a);
            let real_addr = real_buf.as_mut_ptr() as u32;
            let port_addr = port_buf.as_mut_ptr() as u32;

            let real_ret = unsafe { (class.real_ctor)(real_addr, unit, class.goal_type) };
            let port_ret = unsafe { (class.port_ctor)(port_addr, unit, class.goal_type) };
            if real_ret != real_addr || port_ret != port_addr {
                failures.push(format!("{name}::{case} ctor return mismatch"));
            }
            if *real_buf != *port_buf {
                failures.push(format!("{name}::{case} ctor memory real={real_buf:x?} port={port_buf:x?}"));
            }
            if port_buf[0] != base() + class.vtable_rva {
                failures.push(format!("{name}::{case} vtable {:#x}", port_buf[0]));
            }
            if port_buf[5] != expected_typed {
                failures.push(format!("{name}::{case} typed unit {:#x}, expected {expected_typed:#x}", port_buf[5]));
            }

            let real_type = unsafe { (class.real_get_type)(real_addr) };
            let port_type = unsafe { (class.port_get_type)(port_addr) };
            if real_type != class.goal_type || port_type != class.goal_type {
                failures.push(format!("{name}::{case} getType real={real_type} port={port_type} expected={}", class.goal_type));
            }

            let real_d = unsafe { (class.real_dtor)(real_addr, 0) };
            let port_d = unsafe { (class.port_dtor)(port_addr, 0) };
            if real_d != real_addr || port_d != port_addr {
                failures.push(format!("{name}::{case} dtor(0) return mismatch"));
            }
            if *real_buf != *port_buf {
                failures.push(format!("{name}::{case} dtor(0) memory real={real_buf:x?} port={port_buf:x?}"));
            }
            if real_buf[0] != base() + BFGOAL_VTABLE_RVA || port_buf[0] != base() + BFGOAL_VTABLE_RVA {
                failures.push(format!("{name}::{case} dtor(0) did not restore the BFGoal vtable"));
            }
        }

        let real_heap = unsafe { OPERATOR_NEW.hooked()(TANK_UPKEEP_GOAL_SIZE) } as u32;
        let port_heap = unsafe { OPERATOR_NEW.hooked()(TANK_UPKEEP_GOAL_SIZE) } as u32;
        unsafe {
            (class.real_ctor)(real_heap, class.typed_unit, class.goal_type);
            (class.port_ctor)(port_heap, class.typed_unit, class.goal_type);
        }
        let real_d = unsafe { (class.real_dtor)(real_heap, 1) };
        let port_d = unsafe { (class.port_dtor)(port_heap, 1) };
        if real_d != real_heap || port_d != port_heap {
            failures.push(format!("{name} dtor(1) return mismatch"));
        }
    }

    finish_test("ZTGOALTANKUPKEEP_LIFECYCLE_LIVE", failures, failure_log)
}

// =====================================================================================================================
// Keeper fixture (CleanTank, CleaningTank)
// =====================================================================================================================

struct KeeperFixture {
    goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    keeper_vt: Box<[u32; KEEPER_VTABLE_SLOTS]>,
    type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    keeper_type: FakeObject<class::AnyEntityType>,
    other_type: FakeObject<class::AnyEntityType>,
    tank: FakeObject<class::ZtTankExhibit>,
    tiles: Box<[u8; TILE_BYTES * 2]>,
}

impl KeeperFixture {
    fn new() -> Self {
        let type_vt = make_type_vtable();
        let mut keeper_type = FakeObject::<class::AnyEntityType>::new();
        keeper_type[0] = type_vt.as_ptr() as u32;
        let mut other_type = FakeObject::<class::AnyEntityType>::new();
        other_type[0] = type_vt.as_ptr() as u32;
        let tiles = Box::new([0u8; TILE_BYTES * 2]);
        let fixture = Self {
            goal_vt: make_goal_vtable(),
            keeper_vt: make_keeper_vtable(),
            type_vt,
            keeper_type,
            other_type,
            tank: FakeObject::<class::ZtTankExhibit>::new(),
            tiles,
        };
        for (i, pos) in [[640, 128, 16], [-64, 192, -3]].into_iter().enumerate() {
            for (j, value) in pos.into_iter().enumerate() {
                save_to_memory::<i32>(fixture.tile(i) + TILE_POSITION_34 + j as u32 * 4, value);
            }
        }
        fixture
    }

    fn tile(&self, index: usize) -> u32 {
        self.tiles.as_ptr() as u32 + (index * TILE_BYTES) as u32
    }

    fn tank_addr(&self) -> u32 {
        self.tank.as_ptr() as u32
    }

    fn keeper_type_addr(&self, castable: bool) -> u32 {
        if castable { self.keeper_type.as_ptr() as u32 } else { self.other_type.as_ptr() as u32 }
    }

    /// A fresh keeper buffer with the given type, vertical direction and tank selector.
    fn keeper(&self, castable: bool, vertical: u32, selector: u32) -> FakeObject<class::AnyUnit> {
        let mut unit = FakeObject::<class::AnyUnit>::new();
        unit[0] = self.keeper_vt.as_ptr() as u32;
        unit[ENTITY_TYPE_128 as usize / 4] = self.keeper_type_addr(castable);
        unit[UNIT_VERTICAL_DIRECTION_208 as usize / 4] = vertical;
        unit[UNIT_TANK_SELECTOR_258 as usize / 4] = selector;
        unit
    }

    fn goal(&self, keeper: &FakeObject<class::AnyUnit>) -> FakeObject<class::AnyGoal> {
        let mut goal = FakeObject::<class::AnyGoal>::new();
        goal[0] = self.goal_vt.as_ptr() as u32;
        goal[goal_offsets::MAINT as usize / 4] = keeper.as_ptr() as u32;
        goal
    }

    fn set_tank(&mut self, water_level: i32, purity: i32) {
        self.tank[TANK_WATER_LEVEL_188 as usize / 4] = water_level as u32;
        self.tank[TANK_WATER_PURITY_1A8 as usize / 4] = purity as u32;
    }

    fn set_type_fields(&mut self, pct: i32, threshold: i32) {
        self.keeper_type[TYPE_CLEAN_PCT_204 as usize / 4] = pct as u32;
        self.keeper_type[TYPE_CLEAN_THRESHOLD_208 as usize / 4] = threshold as u32;
    }
}

fn keeper_goal_tests(
    test_name: &str,
    failure_log: &mut Option<std::fs::File>,
    body: impl FnOnce(&mut KeeperFixture, &mut Vec<String>),
) -> bool {
    let mut failures = Vec::new();
    let _intercepts = InterceptGuard::install();
    let mut fixture = KeeperFixture::new();
    let castable_pair = (fixture.keeper_type_addr(true), RVA_TAG_ZTKEEPER);
    reset_state(|s| s.cast_pairs.push(castable_pair));
    body(&mut fixture, &mut failures);
    finish_test(test_name, failures, failure_log)
}

// =====================================================================================================================
// ZTGOALCLEANTANK_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalcleantank_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    keeper_goal_tests("ZTGOALCLEANTANK_LIVE", failure_log, |fixture, failures| {
        let cast = (fixture.keeper_type_addr(true), RVA_TAG_ZTKEEPER);

        // checkDone: tank absent / empty / filled, target reached or not.
        for (case, tank_present, water_level, reached) in [
            ("no_tank", false, 5, true),
            ("empty", true, 0, true),
            ("negative", true, -4, true),
            ("full_reached", true, 1, true),
            ("full_not_reached", true, 40, false),
        ] {
            fixture.set_tank(water_level, 0);
            let tank = if tank_present { fixture.tank_addr() } else { 0 };
            let (real, port) = both(|pole| {
                let keeper = fixture.keeper(true, 0, 0);
                let goal = fixture.goal(&keeper);
                reset_state(|s| {
                    s.cast_pairs.push(cast);
                    s.tank = tank;
                    s.reached_target = reached;
                });
                call_pole!(pole, live_support::real_clean_check_done(goal.as_ptr() as u32), CLEAN_TANK_CHECK_DONE.hooked()(goal.as_ptr()));
                (take_calls(), keeper.to_vec())
            });
            if real != port {
                failures.push(format!("checkDone::{case} real={real:?} port={port:?}"));
            }
        }

        // complete.
        let (real, port) = both(|pole| {
            let keeper = fixture.keeper(true, 0, 0);
            let goal = fixture.goal(&keeper);
            reset_state(|_| {});
            call_pole!(pole, live_support::real_clean_complete(goal.as_ptr() as u32), CLEAN_TANK_COMPLETE.hooked()(goal.as_ptr()));
            take_calls()
        });
        if real != port || !real.iter().any(|c| c == "goal::resetSub(0x19, 0, 0x0)") {
            failures.push(format!("complete real={real:?} port={port:?}"));
        }

        // decide.
        let mut went_to_tank = false;
        let mut cleared = false;
        for has_target in [false, true] {
            for tank_present in [false, true] {
                for tile_index in [None, Some(0usize), Some(1)] {
                    for path_ok in [false, true] {
                        for dest_ok in [false, true] {
                            let case =
                                format!("target={has_target} tank={tank_present} tile={tile_index:?} path={path_ok} dest={dest_ok}");
                            let tile = tile_index.map_or(0, |i| fixture.tile(i));
                            let tank = if tank_present { fixture.tank_addr() } else { 0 };
                            let (real, port) = both(|pole| {
                                let keeper = fixture.keeper(true, 0, 0);
                                let goal = fixture.goal(&keeper);
                                reset_state(|s| {
                                    s.cast_pairs.push(cast);
                                    s.tank = tank;
                                    s.has_target = has_target;
                                    s.random_tile_ahead = tile;
                                    s.get_path_ok = path_ok;
                                    s.go_to_dest_sub_ok = dest_ok;
                                });
                                call_pole!(pole, live_support::real_clean_decide(goal.as_ptr() as u32), CLEAN_TANK_DECIDE.hooked()(goal.as_ptr()));
                                (take_calls(), keeper.to_vec())
                            });
                            if real != port {
                                failures.push(format!("decide {case}: real={real:?} port={port:?}"));
                            }
                            went_to_tank |= real.0.iter().any(|c| c.starts_with("unit::goToDestSub"));
                            cleared |= real.0.iter().any(|c| c == "goal::clear()");
                        }
                    }
                }
            }
        }
        if !went_to_tank || !cleared {
            failures.push(format!("decide did not cover both outcomes (went={went_to_tank}, cleared={cleared})"));
        }

        // ZTStaff::addInvalidEntity: pushes grow the vector the way vanilla's do (the stub other tests use is lifted).
        *ztgoaltankupkeep_intercept::ADD_INVALID_ENTITY.lock().unwrap() = None;
        let (real, port) = both(|pole| {
            let mut staff = FakeObject::<class::AnyUnit>::new();
            let addr = staff.as_mut_ptr() as u32;
            let mut growth = Vec::new();
            for id in 0..70u32 {
                let ret = call_pole!(
                    pole,
                    live_support::real_add_invalid_entity(addr, 1000 + id),
                    crate::ztgoaltankupkeep::ZTSTAFF_ADD_INVALID_ENTITY.hooked()(addr as *const u32, 1000 + id)
                );
                let begin = staff[staff_offsets::SKIP_ENTITIES_BEGIN as usize / 4];
                let end = staff[staff_offsets::SKIP_ENTITIES_END as usize / 4];
                let cap = staff[staff_offsets::SKIP_ENTITIES_CAPACITY as usize / 4];
                growth.push((ret, (end - begin) / 4, (cap - begin) / 4));
            }
            let begin = staff[staff_offsets::SKIP_ENTITIES_BEGIN as usize / 4];
            let end = staff[staff_offsets::SKIP_ENTITIES_END as usize / 4];
            let cap = staff[staff_offsets::SKIP_ENTITIES_CAPACITY as usize / 4];
            let values: Vec<u32> = (0..(end - begin) / 4).map(|i| get_from_memory::<u32>(begin + i * 4)).collect();
            free_event_vector_buffer(begin, cap - begin);
            (growth, values)
        });
        if real != port {
            let first = real.0.iter().zip(&port.0).position(|(a, b)| a != b);
            failures.push(format!(
                "addInvalidEntity first growth mismatch at push {first:?}: real={:?} port={:?}; values equal: {}",
                first.map(|i| real.0[i]),
                first.map(|i| port.0[i]),
                real.1 == port.1
            ));
        }
        if port.1.len() != 70 || port.1.iter().enumerate().any(|(i, &v)| v != 1000 + i as u32) {
            failures.push(format!("addInvalidEntity stored {:?}", port.1));
        }
    })
}

// =====================================================================================================================
// ZTGOALCLEANINGTANK_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalcleaningtank_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    keeper_goal_tests("ZTGOALCLEANINGTANK_LIVE", failure_log, |fixture, failures| {
        let cast = (fixture.keeper_type_addr(true), RVA_TAG_ZTKEEPER);
        fixture.set_type_fields(35, 60);

        // checkDone.
        let mut cleaned = false;
        for (case, tank_present, water_level, reached) in [
            ("no_tank", false, 5, true),
            ("empty", true, 0, true),
            ("negative", true, -1, true),
            ("full_reached", true, 3, true),
            ("full_not_reached", true, 3, false),
        ] {
            fixture.set_tank(water_level, 10);
            let tank = if tank_present { fixture.tank_addr() } else { 0 };
            let (real, port) = both(|pole| {
                let keeper = fixture.keeper(true, 0, 0);
                let goal = fixture.goal(&keeper);
                reset_state(|s| {
                    s.cast_pairs.push(cast);
                    s.tank = tank;
                    s.reached_target = reached;
                });
                call_pole!(pole, live_support::real_cleaning_check_done(goal.as_ptr() as u32), CLEANING_TANK_CHECK_DONE.hooked()(goal.as_ptr()));
                (take_calls(), keeper.to_vec())
            });
            if real != port {
                failures.push(format!("checkDone::{case} real={real:?} port={port:?}"));
            }
            cleaned |= real.0.iter().any(|c| c == "tank::cleanWaterAmount(35)");
        }
        if !cleaned {
            failures.push("checkDone never cleaned the water by the keeper type's percentage".to_string());
        }

        // Vanilla reads the keeper type's fields through null when the type fails the cast; the port reads 0.
        fixture.set_tank(3, 10);
        reset_state(|s| {
            s.cast_pairs.push(cast);
            s.tank = fixture.tank_addr();
            s.reached_target = true;
        });
        {
            let keeper = fixture.keeper(false, 0, 0);
            let goal = fixture.goal(&keeper);
            unsafe { CLEANING_TANK_CHECK_DONE.hooked()(goal.as_ptr()) };
            let calls = take_calls();
            if !calls.iter().any(|c| c == "tank::cleanWaterAmount(0)") {
                failures.push(format!("checkDone with an uncastable keeper type: {calls:?}"));
            }
        }

        // complete: purity below / at / above the threshold, no tank.
        let mut continued = false;
        let mut stopped = false;
        for (case, tank_present, purity) in [
            ("no_tank", false, 0),
            ("below", true, 59),
            ("equal", true, 60),
            ("above", true, 61),
            ("negative_purity", true, -100),
        ] {
            fixture.set_tank(3, purity);
            let tank = if tank_present { fixture.tank_addr() } else { 0 };
            let (real, port) = both(|pole| {
                let keeper = fixture.keeper(true, 0, 0);
                let goal = fixture.goal(&keeper);
                reset_state(|s| {
                    s.cast_pairs.push(cast);
                    s.tank = tank;
                });
                call_pole!(pole, live_support::real_cleaning_complete(goal.as_ptr() as u32), CLEANING_TANK_COMPLETE.hooked()(goal.as_ptr()));
                take_calls()
            });
            if real != port {
                failures.push(format!("complete::{case} real={real:?} port={port:?}"));
            }
            continued |= real.iter().any(|c| c == "goal::resetSub(0x18, 0, 0x0)");
            stopped |= real.iter().any(|c| c == "goal::clear()");
        }
        if !continued || !stopped {
            failures.push(format!("complete did not cover both outcomes (continued={continued}, stopped={stopped})"));
        }
        for (purity, expected) in [(10, "goal::clear()"), (-5, "goal::resetSub(0x18, 0, 0x0)")] {
            fixture.set_tank(3, purity);
            reset_state(|s| {
                s.cast_pairs.push(cast);
                s.tank = fixture.tank_addr();
            });
            let keeper = fixture.keeper(false, 0, 0);
            let goal = fixture.goal(&keeper);
            unsafe { CLEANING_TANK_COMPLETE.hooked()(goal.as_ptr()) };
            let calls = take_calls();
            if !calls.iter().any(|c| c == expected) {
                failures.push(format!("complete with an uncastable keeper type (purity {purity}): {calls:?}"));
            }
        }

        // decide.
        let mut walked = [false; 2];
        let mut cleared = false;
        for has_target in [false, true] {
            for tank_present in [false, true] {
                for tile_index in [None, Some(0usize), Some(1)] {
                    for vertical in [0u32, 7] {
                        for path_ok in [false, true] {
                            for selector in [0u32, 3, 4, 9] {
                                for named_ok in [false, true] {
                                    let case = format!(
                                        "target={has_target} tank={tank_present} tile={tile_index:?} vertical={vertical} path={path_ok} selector={selector} named={named_ok}"
                                    );
                                    let tile = tile_index.map_or(0, |i| fixture.tile(i));
                                    let tank = if tank_present { fixture.tank_addr() } else { 0 };
                                    let (real, port) = both(|pole| {
                                        let keeper = fixture.keeper(true, vertical, selector);
                                        let goal = fixture.goal(&keeper);
                                        reset_state(|s| {
                                            s.cast_pairs.push(cast);
                                            s.tank = tank;
                                            s.has_target = has_target;
                                            s.random_tile = tile;
                                            s.get_path_ok = path_ok;
                                            s.named_ok = named_ok;
                                        });
                                        call_pole!(pole, live_support::real_cleaning_decide(goal.as_ptr() as u32), CLEANING_TANK_DECIDE.hooked()(goal.as_ptr()));
                                        (take_calls(), keeper.to_vec())
                                    });
                                    if real != port {
                                        failures.push(format!("decide {case}: real={real:?} port={port:?}"));
                                    }
                                    walked[0] |= real.0.iter().any(|c| c.starts_with("unit::goToDestSubNamed(\"bCleanTankSurf\"") && c.ends_with("true"));
                                    walked[1] |= real.0.iter().any(|c| c.starts_with("unit::goToDestSubNamed(\"bCleanTankSub\"") && c.ends_with("true"));
                                    cleared |= real.0.iter().any(|c| c == "goal::clear()");
                                }
                            }
                        }
                    }
                }
            }
        }
        if walked != [true, true] || !cleared {
            failures.push(format!("decide did not cover every outcome (walked={walked:?}, cleared={cleared})"));
        }
    })
}

// =====================================================================================================================
// Maintenance worker fixture (GoToFilter, FixFilter)
// =====================================================================================================================

/// A standalone worker (real constructor) whose vtable copy records `setGoalTile` (slot `0x2d8`). The real vtable is put
/// back before the real destructor runs.
struct Worker {
    worker: ZTMaint,
    real_vtable: u32,
    _vtable_copy: Box<[u32; WORKER_VTABLE_SLOTS]>,
    task: Box<[u32; 4]>,
}

impl Worker {
    fn new(maint_type: u32) -> Self {
        let worker = ztmaint_live_support::build_standalone_maint(maint_type);
        let real_vtable = get_from_memory::<u32>(worker.0);
        let mut copy = Box::new([0u32; WORKER_VTABLE_SLOTS]);
        for (i, slot) in copy.iter_mut().enumerate() {
            *slot = get_from_memory::<u32>(real_vtable + i as u32 * 4);
        }
        copy[0x2d8 / 4] = v_worker_set_target_tile_2d8 as *const () as u32;
        save_to_memory(worker.0, copy.as_ptr() as u32);
        Self { worker, real_vtable, _vtable_copy: copy, task: Box::new([0; 4]) }
    }

    fn addr(&self) -> u32 {
        self.worker.0
    }

    fn place(&self, tile_x: u32, tile_y: u32) {
        save_to_memory(self.addr() + ENTITY_POS_X_114, (tile_x * 64 + 32) as i32);
        save_to_memory(self.addr() + ENTITY_POS_Y_118, (tile_y * 64 + 32) as i32);
    }

    fn assign_task(&mut self, priority: u8) {
        *self.task = [0; 4];
        save_to_memory(self.task.as_ptr() as u32 + 8, self.addr());
        save_to_memory(self.task.as_ptr() as u32 + 0xc, priority);
        save_to_memory(self.addr() + MAINT_TASK_2C0, self.task.as_ptr() as u32);
    }

    fn observe(&self) -> Vec<u32> {
        let skip_len = get_from_memory::<u32>(self.addr() + staff_offsets::SKIP_TILES_END)
            .wrapping_sub(get_from_memory::<u32>(self.addr() + staff_offsets::SKIP_TILES_BEGIN));
        let task_ptr = get_from_memory::<u32>(self.addr() + MAINT_TASK_2C0);
        vec![
            get_from_memory::<u32>(self.addr() + MAINT_TARGET_TILE_234),
            u32::from(get_from_memory::<u8>(self.addr() + MAINT_TASK_FAILED_2A4)),
            skip_len,
            u32::from(task_ptr != 0),
            get_from_memory::<u32>(self.task.as_ptr() as u32 + 8),
        ]
    }

    fn goal(&self, fixture: &FilterTables) -> FakeObject<class::AnyGoal> {
        let mut goal = FakeObject::<class::AnyGoal>::new();
        goal[0] = fixture.goal_vt.as_ptr() as u32;
        goal[1] = self.addr();
        goal[goal_offsets::MAINT as usize / 4] = self.addr();
        goal
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        save_to_memory(self.addr() + MAINT_TASK_2C0, 0u32);
        save_to_memory(self.addr(), self.real_vtable);
        ztmaint_live_support::destroy_standalone_maint(self.worker);
    }
}

struct FilterTables {
    goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
}

impl FilterTables {
    fn new() -> Self {
        Self { goal_vt: make_goal_vtable(), type_vt: make_type_vtable() }
    }
}

/// The neighbours `BFMap::getNeighbors` reports for `tile`, in order.
fn neighbors_of(tile: u32) -> Vec<u32> {
    let map = get_from_memory::<u32>(base() + 0x0023_8040) + 8;
    let mut out = [0u32; 3];
    unsafe { BFMAP_GET_NEIGHBORS.hooked()(map as *const u32, out.as_mut_ptr(), tile as i32) };
    let count = ((out[1].wrapping_sub(out[0])) as i32 >> 2).max(0) as u32;
    let tiles = (0..count).map(|i| get_from_memory::<u32>(out[0] + i * 4)).collect();
    if out[0] != 0 {
        free_event_vector_buffer(out[0], out[2] - out[0]);
    }
    tiles
}

/// Whether `getNeighbors` reports an edge off the map for `tile` (vanilla's `findTileNearFilter` faults on it).
fn touches_map_edge(tile: u32) -> bool {
    neighbors_of(tile).contains(&0)
}

/// Tiles spread over the live map: the corners, the edges' middles and a coarse grid.
fn sample_tiles() -> Vec<(u32, u32)> {
    let world = globals().ztworldmgr();
    let (w, h) = (world.map_x_size, world.map_y_size);
    let mut spots = vec![(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1), (w / 2, 0), (0, h / 2), (w - 1, h / 2), (w / 2, h - 1)];
    for y in (3..h).step_by(29) {
        for x in (3..w).step_by(31) {
            spots.push((x, y));
        }
    }
    spots
}

// =====================================================================================================================
// ZTGOALGOTOFILTER_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalgotofilter_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALGOTOFILTER_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = ztmaint_live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let world = globals().ztworldmgr();
    let tables = FilterTables::new();
    let _intercepts = InterceptGuard::install();
    let spots = sample_tiles();

    // checkDone / complete over a recording goal.
    for (case, worker_xy, goal_tile) in [
        ("at_goal", (5u32, 5u32), world.get_tile_ptr(5, 5)),
        ("away_from_goal", (5, 5), world.get_tile_ptr(6, 5)),
        ("null_goal", (5, 5), 0),
    ] {
        let (real, port) = both(|pole| {
            let worker = Worker::new(maint_type);
            worker.place(worker_xy.0, worker_xy.1);
            save_to_memory(worker.addr() + MAINT_TARGET_TILE_234, world.get_tile_ptr(7, 7));
            let goal = worker.goal(&tables);
            reset_state(|s| {
                s.goal_tile = goal_tile;
                s.active_unit = worker.addr();
            });
            call_pole!(pole, live_support::real_go_to_check_done(goal.as_ptr() as u32), GO_TO_FILTER_CHECK_DONE.hooked()(goal.as_ptr()));
            call_pole!(pole, live_support::real_go_to_complete(goal.as_ptr() as u32), GO_TO_FILTER_COMPLETE.hooked()(goal.as_ptr()));
            take_calls()
        });
        if real != port {
            failures.push(format!("checkDone+complete::{case} real={real:?} port={port:?}"));
        }
        if !real.iter().any(|c| c.starts_with("goal::resetSub(0x1b, 0,")) {
            failures.push(format!("checkDone+complete::{case} did not hand over to FixFilter: {real:?}"));
        }
    }

    // findTileNearFilter over the live map, with every neighbour reachable, none reachable and each one alone.
    let mut found = false;
    let mut missed = false;
    for &(x, y) in &spots {
        let tile = world.get_tile_ptr(x, y);
        let neighbors = neighbors_of(tile);
        let mut scripts: Vec<(String, Vec<u32>)> = vec![("none".into(), vec![]), ("all".into(), neighbors.clone())];
        for (i, &neighbor) in neighbors.iter().enumerate().take(8) {
            scripts.push((format!("only#{i}"), vec![neighbor]));
        }
        if neighbors.len() >= 2 {
            scripts.push(("last_two".into(), neighbors[neighbors.len() - 2..].to_vec()));
        }
        let edge = neighbors.contains(&0);
        for (script_name, ok_tiles) in scripts {
            let run = |pole: Pole| {
                let worker = Worker::new(maint_type);
                worker.place(x.min(world.map_x_size - 2), y.min(world.map_y_size - 2));
                let goal = worker.goal(&tables);
                reset_state(|s| {
                    s.active_unit = worker.addr();
                    s.path_ok_tiles = ok_tiles.clone();
                });
                let result = call_pole!(
                    pole,
                    live_support::real_find_tile_near_filter(goal.as_ptr() as u32, tile),
                    GO_TO_FILTER_FIND_TILE_NEAR_FILTER.hooked()(goal.as_ptr(), tile as *const u32) as u32
                );
                (result, take_calls(), worker.observe())
            };
            if edge {
                // Vanilla faults on the off-map neighbour; the port skips it and answers one of the real neighbours.
                let port = run(Pole::Port);
                if port.0 != 0 && !(neighbors.contains(&port.0) && ok_tiles.contains(&port.0)) {
                    failures.push(format!("findTileNearFilter edge ({x},{y}) {script_name}: port answered {:#x}", port.0));
                }
                continue;
            }
            let real = run(Pole::Real);
            let port = run(Pole::Port);
            if real != port {
                failures.push(format!("findTileNearFilter ({x},{y}) {script_name}: real={real:?} port={port:?}"));
            }
            if real.0 != 0 { found = true } else { missed = true }
        }
    }
    if !found || !missed {
        failures.push(format!("findTileNearFilter did not cover both outcomes (found={found}, missed={missed})"));
    }

    // decide.
    let mut walked = false;
    let mut failed_path = false;
    let mut skipped = false;
    let filter_spots: Vec<(u32, u32)> = spots
        .iter()
        .copied()
        .filter(|&(x, y)| !touches_map_edge(world.get_tile_ptr(x, y)))
        .step_by(2)
        .take(6)
        .collect();
    for goal_tile in [0u32, world.get_tile_ptr(2, 2)] {
        for &(fx, fy) in &filter_spots {
            let filter_tile = world.get_tile_ptr(fx, fy);
            let neighbors = neighbors_of(filter_tile);
            for target in [0u32, filter_tile] {
                for in_skip in [false, true] {
                    for task_priority in [None, Some(0u8), Some(1)] {
                        for (script_name, ok_tiles) in [("none", vec![]), ("all", neighbors.clone())] {
                            for dest_ok in [false, true] {
                                let case = format!(
                                    "goal_tile={goal_tile:#x} filter=({fx},{fy}) target={target:#x} skip={in_skip} task={task_priority:?} paths={script_name} dest={dest_ok}"
                                );
                                let (real, port) = both(|pole| {
                                    let mut worker = Worker::new(maint_type);
                                    worker.place(5, 5);
                                    save_to_memory(worker.addr() + MAINT_TARGET_TILE_234, target);
                                    if let Some(priority) = task_priority {
                                        worker.assign_task(priority);
                                    }
                                    let goal = worker.goal(&tables);
                                    reset_state(|s| {
                                        s.goal_tile = goal_tile;
                                        s.active_unit = worker.addr();
                                        s.path_ok_tiles = ok_tiles.clone();
                                        s.go_to_dest_sub_ok = dest_ok;
                                    });
                                    let saved_skip: Vec<u32> = (0..3)
                                        .map(|i| get_from_memory::<u32>(worker.addr() + staff_offsets::SKIP_TILES_BEGIN + i * 4))
                                        .collect();
                                    let skip_buffer = if in_skip {
                                        let buffer = unsafe { POOL_ALLOCATE.original()(16) } as u32;
                                        save_to_memory(buffer, 0xdead_0000u32);
                                        save_to_memory(buffer + 4, target);
                                        for (i, word) in [buffer, buffer + 8, buffer + 16].into_iter().enumerate() {
                                            save_to_memory(worker.addr() + staff_offsets::SKIP_TILES_BEGIN + i as u32 * 4, word);
                                        }
                                        buffer
                                    } else {
                                        0
                                    };
                                    call_pole!(pole, live_support::real_go_to_decide(goal.as_ptr() as u32), GO_TO_FILTER_DECIDE.hooked()(goal.as_ptr()));
                                    let observed = worker.observe();
                                    if in_skip {
                                        for (i, word) in saved_skip.iter().enumerate() {
                                            save_to_memory(worker.addr() + staff_offsets::SKIP_TILES_BEGIN + i as u32 * 4, *word);
                                        }
                                        free_event_vector_buffer(skip_buffer, 16);
                                    }
                                    (take_calls(), observed)
                                });
                                if real != port {
                                    failures.push(format!("decide {case}: real={real:?} port={port:?}"));
                                }
                                walked |= real.0.iter().any(|c| c.starts_with("goal::setGoalTile("));
                                failed_path |= real.0.iter().any(|c| c == "goal::clear()") && target != 0 && !in_skip && goal_tile == 0;
                                skipped |= in_skip && target != 0 && goal_tile == 0 && real.0.iter().any(|c| c == "goal::clear()");
                            }
                        }
                    }
                }
            }
        }
    }
    if !walked || !failed_path || !skipped {
        failures.push(format!("decide did not cover every outcome (walked={walked}, failed_path={failed_path}, skipped={skipped})"));
    }

    finish_test(test_name, failures, failure_log)
}

// =====================================================================================================================
// ZTGOALFIXFILTER_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalfixfilter_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALFIXFILTER_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = ztmaint_live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let tables = FilterTables::new();
    let _intercepts = InterceptGuard::install();

    // A filter entity (type casts to `ZTTankFilter`), a plain entity and a typeless entity, each on its own fake tile.
    let filter_type = {
        let mut ty = FakeObject::<class::AnyEntityType>::new();
        ty[0] = tables.type_vt.as_ptr() as u32;
        ty
    };
    let plain_type = {
        let mut ty = FakeObject::<class::AnyEntityType>::new();
        ty[0] = tables.type_vt.as_ptr() as u32;
        ty
    };
    let filter_entity = {
        let mut entity = FakeObject::<class::ZtTankExhibit>::new();
        entity[ENTITY_TYPE_128 as usize / 4] = filter_type.as_ptr() as u32;
        entity
    };
    let plain_entity = {
        let mut entity = FakeObject::<class::ZtTankExhibit>::new();
        entity[ENTITY_TYPE_128 as usize / 4] = plain_type.as_ptr() as u32;
        entity
    };
    let make_tile = |entity: u32| {
        let mut tile = FakeObject::<class::BfTile>::new();
        save_to_memory(tile.as_mut_ptr() as u32 + TILE_ENTITY_10, entity);
        tile
    };
    let filter_tile = make_tile(filter_entity.as_ptr() as u32);
    let plain_tile = make_tile(plain_entity.as_ptr() as u32);
    let empty_tile = make_tile(0);
    let tiles = [
        ("filter", filter_tile.as_ptr() as u32),
        ("plain_entity", plain_tile.as_ptr() as u32),
        ("no_entity", empty_tile.as_ptr() as u32),
        ("no_tile", 0),
    ];
    let cast_pair = (filter_type.as_ptr() as u32, TANK_FILTER_TYPE_TAG_RVA);

    // fixFilter and complete.
    let mut serviced = false;
    for (case, tile) in tiles {
        for what in ["fixFilter", "complete"] {
            let (real, port) = both(|pole| {
                let worker = Worker::new(maint_type);
                let goal = worker.goal(&tables);
                reset_state(|s| {
                    s.cast_pairs.push(cast_pair);
                    s.goal_tile = tile;
                    s.active_unit = worker.addr();
                });
                let result = match what {
                    "fixFilter" => u32::from(call_pole!(
                        pole,
                        live_support::real_fix_filter(goal.as_ptr() as u32),
                        FIX_FILTER_FIX_FILTER.hooked()(goal.as_ptr())
                    )),
                    _ => {
                        call_pole!(pole, live_support::real_fix_complete(goal.as_ptr() as u32), FIX_FILTER_COMPLETE.hooked()(goal.as_ptr()));
                        2
                    }
                };
                (result, take_calls(), worker.observe())
            });
            if real != port {
                failures.push(format!("{what} {case}: real={real:?} port={port:?}"));
            }
            serviced |= real.1.iter().any(|c| c.starts_with("filter::service("));
        }
    }
    if !serviced {
        failures.push("fixFilter never serviced a filter".to_string());
    }

    // init: goal tile present or not, setBSNew accepting or refusing, task held or not.
    let mut started = false;
    for (case, tile) in [("tile", filter_tile.as_ptr() as u32), ("no_tile", 0)] {
        for set_bs_ok in [false, true] {
            for task in [false, true] {
                let (real, port) = both(|pole| {
                    let mut worker = Worker::new(maint_type);
                    if task {
                        worker.assign_task(0);
                    }
                    let goal = worker.goal(&tables);
                    reset_state(|s| {
                        s.goal_tile = tile;
                        s.active_unit = worker.addr();
                        s.set_bs_ok = set_bs_ok;
                    });
                    let result = call_pole!(pole, live_support::real_fix_init(goal.as_ptr() as u32), FIX_FILTER_INIT.hooked()(goal.as_ptr()));
                    (result, take_calls(), worker.observe())
                });
                if real != port {
                    failures.push(format!("init {case} setBS={set_bs_ok} task={task}: real={real:?} port={port:?}"));
                }
                started |= real.0;
            }
        }
    }
    if !started {
        failures.push("init never started the fix animation".to_string());
    }

    finish_test(test_name, failures, failure_log)
}
