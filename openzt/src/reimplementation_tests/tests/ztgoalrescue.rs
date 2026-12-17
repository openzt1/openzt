//! Live reimplementation-comparison tests for `ztgoalrescue.rs`
//! (`ZTGoalCaptureAnimal`, `ZTGoalTranqAnimal`, `ZTGoalRetrieveAnimal`).
//!
//! Each case runs the real vanilla body (`DETOUR.call`) and the Rust port (`.hooked()`) on identical freshly reset
//! standalone fixtures with recording vtables, a fake world/tile map, and RAII test intercepts, comparing return
//! values, call logs, and memory state across all 18 entries.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::{Mutex, MutexGuard};

use openzt_detour::generated::{
    standalone::OPERATOR_NEW,
    ztgoalcaptureanimal::{
        ABORT as CAPTURE_ANIMAL_ABORT, CHECK_DONE as CAPTURE_ANIMAL_CHECK_DONE, COMPLETE as CAPTURE_ANIMAL_COMPLETE,
        CONSTRUCTOR as CAPTURE_ANIMAL_CONSTRUCTOR, GET_TYPE as CAPTURE_ANIMAL_GET_TYPE, INIT as CAPTURE_ANIMAL_INIT,
    },
    ztgoalretrieveanimal::{
        CHECK_DONE as RETRIEVE_ANIMAL_CHECK_DONE, COMPLETE as RETRIEVE_ANIMAL_COMPLETE,
        CONSTRUCTOR as RETRIEVE_ANIMAL_CONSTRUCTOR, DECIDE as RETRIEVE_ANIMAL_DECIDE,
        GET_TYPE as RETRIEVE_ANIMAL_GET_TYPE,
    },
    ztgoaltranqanimal::{
        CHECK_DONE as TRANQ_ANIMAL_CHECK_DONE, COMPLETE as TRANQ_ANIMAL_COMPLETE,
        CONSTRUCTOR as TRANQ_ANIMAL_CONSTRUCTOR, GET_TYPE as TRANQ_ANIMAL_GET_TYPE,
    },
    ztunit::IS_TARGET_UNIT_IN_RANGE as ZTUNIT_IS_TARGET_UNIT_IN_RANGE,
};
use retour::GenericDetour;

use crate::{
    bfgoal::{goal_slots, live_support::intercept as bfgoal_intercept, BFGOAL_VTABLE_RVA, UNIT_COG_GOAL_OFFSET},
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztanimal::live_support::intercept as ztanimal_intercept,
    ztgoalrescue::{
        goal_offsets, live_support, CAPTURE_ANIMAL_DESTRUCTOR, CAPTURE_ANIMAL_GOAL_SIZE, CAPTURE_ANIMAL_GOAL_TYPE,
        CAPTURE_ANIMAL_VTABLE_RVA, RETRIEVE_ANIMAL_DESTRUCTOR, RETRIEVE_ANIMAL_GOAL_SIZE, RETRIEVE_ANIMAL_GOAL_TYPE,
        RETRIEVE_ANIMAL_VTABLE_RVA, TRANQ_ANIMAL_DESTRUCTOR, TRANQ_ANIMAL_GOAL_SIZE, TRANQ_ANIMAL_GOAL_TYPE,
        TRANQ_ANIMAL_VTABLE_RVA,
    },
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTSTAFF: u32 = 0x0023_8710;

const MAP_W: usize = 4;
const MAP_H: usize = 4;
const TILE_STRIDE: usize = 0x8c;

const UNIT_WORDS: usize = 0x400 / 4;
const TYPE_WORDS: usize = 0x300 / 4;
const GOAL_WORDS: usize = 0x18 / 4;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

// ============================================================================
// Shared test state & recording stubs
// ============================================================================

#[derive(Default)]
struct State {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    goal_id: i32,
    goal_target_entity: u32,
    can_capture_ok: bool,
    in_range_ok: bool,
    get_path_tile_ok: bool,
    go_to_dest_sub_ok: bool,
    animal_addr: u32,
    staff_addr: u32,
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
    let mut guard = state();
    let mut s = State::default();
    init(&mut s);
    *guard = Some(s);
}

fn take_calls() -> Vec<String> {
    with_state(|s| std::mem::take(&mut s.calls))
}

// ---- EntityType vtable stubs ----

unsafe extern "thiscall" fn v_type_is_cast_class(this: u32, tag: u32) -> u32 {
    let tag_rva = tag.wrapping_sub(base());
    let matched = with_state(|s| s.cast_pairs.iter().any(|&(t, r)| t == this && r == tag_rva));
    if matched { 0xdead_0001 } else { 0xdead_0000 }
}

fn make_type_vtable() -> Box<[u32; 0x40 / 4]> {
    let mut vt = Box::new([0u32; 0x40 / 4]);
    vt[0x1c / 4] = v_type_is_cast_class as *const () as u32;
    vt
}

// ---- Goal vtable stubs ----

unsafe extern "thiscall" fn v_goal_reset_sub_target(_this: u32, sub_id: i32, target_id: i32, tile: u32) {
    log(format!("goal::resetSub({sub_id}, {target_id}, tile_nz={})", tile != 0));
}

unsafe extern "thiscall" fn v_goal_set_done(_this: u32, done: u8) {
    log(format!("goal::setDone({done})"));
}

unsafe extern "thiscall" fn v_goal_set_goal_tile(_this: u32, tile: u32) {
    log(format!("goal::setGoalTile(tile_nz={})", tile != 0));
}

unsafe extern "thiscall" fn v_goal_clear(_this: u32) {
    log("goal::clear()".to_string());
}

unsafe extern "thiscall" fn v_goal_get_goal_id(_this: u32) -> i32 {
    with_state(|s| s.goal_id)
}

unsafe extern "thiscall" fn v_goal_get_goal_tile(_this: u32) -> u32 {
    with_state(|s| s.goal_tile)
}

unsafe extern "thiscall" fn v_goal_get_target_entity(_this: u32) -> u32 {
    with_state(|s| s.goal_target_entity)
}

fn make_goal_vtable() -> Box<[u32; 0x90 / 4]> {
    let mut vt = Box::new([0u32; 0x90 / 4]);
    vt[goal_slots::RESET_SUB_TARGET as usize / 4] = v_goal_reset_sub_target as *const () as u32;
    vt[goal_slots::SET_DONE as usize / 4] = v_goal_set_done as *const () as u32;
    vt[goal_slots::SET_GOAL_TILE as usize / 4] = v_goal_set_goal_tile as *const () as u32;
    vt[goal_slots::CLEAR as usize / 4] = v_goal_clear as *const () as u32;
    vt[goal_slots::GET_GOAL_ID as usize / 4] = v_goal_get_goal_id as *const () as u32;
    vt[goal_slots::GET_GOAL_TILE as usize / 4] = v_goal_get_goal_tile as *const () as u32;
    vt[goal_slots::GET_TARGET_ENTITY as usize / 4] = v_goal_get_target_entity as *const () as u32;
    vt
}

// ---- Staff vtable stubs ----

unsafe extern "thiscall" fn v_staff_stop_174(this: u32) {
    let is_staff = with_state(|s| this == s.staff_addr);
    log(format!("staff::slot_174(is_staff={is_staff})"));
}

unsafe extern "thiscall" fn v_staff_end_capture_31c(this: u32) {
    let is_staff = with_state(|s| this == s.staff_addr);
    log(format!("staff::slot_31c(is_staff={is_staff})"));
}

unsafe extern "thiscall" fn v_staff_post_tranq_320(this: u32) {
    let is_staff = with_state(|s| this == s.staff_addr);
    log(format!("staff::slot_320(is_staff={is_staff})"));
}

fn make_staff_vtable() -> Box<[u32; 0x340 / 4]> {
    let mut vt = Box::new([0u32; 0x340 / 4]);
    vt[0x174 / 4] = v_staff_stop_174 as *const () as u32;
    vt[0x31c / 4] = v_staff_end_capture_31c as *const () as u32;
    vt[0x320 / 4] = v_staff_post_tranq_320 as *const () as u32;
    vt
}

// ---- Intercept hooks & temporary detours ----

fn hook_can_capture(animal: u32, other: u32) -> Option<bool> {
    let (is_animal, is_staff, ok) = with_state(|s| (animal == s.animal_addr, other == s.staff_addr, s.can_capture_ok));
    log(format!("animal::canCapture(is_animal={is_animal}, is_staff={is_staff})->{ok}"));
    Some(ok)
}

fn hook_stop_chase(animal: u32, force: bool) -> bool {
    let is_animal = with_state(|s| animal == s.animal_addr);
    log(format!("animal::stopChase(is_animal={is_animal}, force={force})"));
    true
}

fn hook_box_animal(animal: u32) -> Option<bool> {
    let is_animal = with_state(|s| animal == s.animal_addr);
    log(format!("animal::box(is_animal={is_animal})"));
    Some(true)
}

fn hook_cog_clear(cog: u32) -> bool {
    let is_animal_cog = with_state(|s| s.animal_addr != 0 && cog == s.animal_addr + UNIT_COG_GOAL_OFFSET);
    if is_animal_cog {
        log("animal_cog::clear()".to_string());
        return true;
    }
    false
}

fn hook_get_path_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let (is_staff, ok) = with_state(|s| (unit == s.staff_addr, s.get_path_tile_ok));
    log(format!("unit::getPathTile(is_staff={is_staff}, tile_nz={}, flag={flag})->{ok}", tile != 0));
    Some(ok)
}

fn hook_go_to_dest_sub_named(unit: u32, name_ptr: u32, call_flag: u8, force: u8) -> Option<bool> {
    let is_staff = with_state(|s| unit == s.staff_addr);
    let bs = if name_ptr != 0 {
        String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr)).into_owned()
    } else {
        String::new()
    };
    let ok = with_state(|s| s.go_to_dest_sub_ok);
    log(format!(
        "unit::goToDestSubNamed(is_staff={is_staff}, bs=\"{bs}\", call_flag={call_flag}, force={force})->{ok}"
    ));
    Some(ok)
}

unsafe extern "thiscall" fn detour_is_target_unit_in_range(unit: *const u32, range: i32) -> bool {
    let (is_staff, ok) = with_state(|s| (unit as u32 == s.staff_addr, s.in_range_ok));
    log(format!("unit::isTargetUnitInRange(is_staff={is_staff}, range={range})->{ok}"));
    ok
}

// ============================================================================
// RAII Test Environment
// ============================================================================

struct TestEnv {
    world_mgr_saved: u32,
    _d_in_range: GenericDetour<unsafe extern "thiscall" fn(*const u32, i32) -> bool>,
    _world_mgr: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    tiles: Box<[u8; MAP_W * MAP_H * TILE_STRIDE]>,
}

impl TestEnv {
    fn new() -> Self {
        let mut tiles = Box::new([0u8; MAP_W * MAP_H * TILE_STRIDE]);
        for y in 0..MAP_H {
            for x in 0..MAP_W {
                let off = (y * MAP_W + x) * TILE_STRIDE;
                let ptr = unsafe { tiles.as_mut_ptr().add(off) } as u32;
                save_to_memory::<i32>(ptr + 0x34, x as i32 * 64);
                save_to_memory::<i32>(ptr + 0x38, y as i32 * 64);
                save_to_memory::<i32>(ptr + 0x3c, 16);
            }
        }

        let world_mgr = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let wm_addr = world_mgr.as_ptr() as u32;
        save_to_memory::<u32>(wm_addr + 0x8 + 0x2c, MAP_W as u32);
        save_to_memory::<u32>(wm_addr + 0x8 + 0x30, MAP_H as u32);
        save_to_memory::<u32>(wm_addr + 0x8 + 0x38, tiles.as_ptr() as u32);

        let world_mgr_saved = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        save_to_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR, wm_addr);

        *ztanimal_intercept::CAN_CAPTURE.lock().unwrap() = Some(hook_can_capture);
        *ztanimal_intercept::STOP_CHASE.lock().unwrap() = Some(hook_stop_chase);
        *ztanimal_intercept::BOX.lock().unwrap() = Some(hook_box_animal);
        bfgoal_intercept::CLEAR.lock().unwrap().push(hook_cog_clear);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(hook_get_path_tile);
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = Some(hook_go_to_dest_sub_named);

        let d_in_range = unsafe {
            let d = GenericDetour::new(ZTUNIT_IS_TARGET_UNIT_IN_RANGE.original(), detour_is_target_unit_in_range).unwrap();
            d.enable().unwrap();
            d
        };

        Self {
            world_mgr_saved,
            _d_in_range: d_in_range,
            _world_mgr: world_mgr,
            tiles,
        }
    }

    fn tile_ptr(&self, x: usize, y: usize) -> u32 {
        unsafe { self.tiles.as_ptr().add((y * MAP_W + x) * TILE_STRIDE) as u32 }
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        *ztanimal_intercept::CAN_CAPTURE.lock().unwrap() = None;
        *ztanimal_intercept::STOP_CHASE.lock().unwrap() = None;
        *ztanimal_intercept::BOX.lock().unwrap() = None;
        bfgoal_intercept::CLEAR.lock().unwrap().retain(|h| *h as usize != hook_cog_clear as *const () as usize);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = None;
        save_to_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR, self.world_mgr_saved);
        *state() = None;
    }
}

fn make_goal_buf(goal_vt: u32, staff_addr: u32, goal_id: i32) -> Box<[u32; GOAL_WORDS]> {
    let mut g = Box::new([0u32; GOAL_WORDS]);
    g[0] = goal_vt;
    g[goal_offsets::UNIT as usize / 4] = staff_addr;
    g[goal_offsets::COG_GOAL as usize / 4] = staff_addr.wrapping_add(UNIT_COG_GOAL_OFFSET);
    g[goal_offsets::ID as usize / 4] = goal_id as u32;
    g[goal_offsets::TYPED_UNIT as usize / 4] = staff_addr;
    g
}

fn set_entity_tile_pos(entity_addr: u32, x: usize, y: usize) {
    save_to_memory::<i32>(entity_addr + 0x114, x as i32 * 64 + 32);
    save_to_memory::<i32>(entity_addr + 0x118, y as i32 * 64 + 32);
    save_to_memory::<i32>(entity_addr + 0x11c, 16);
}

// ============================================================================
// Test 1: ZTGOALRESCUE_DETOURS_ENABLED
// ============================================================================

pub(crate) fn run_ztgoalrescue_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 18 {
        failures.push(format!("expected 18 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test("ZTGOALRESCUE_DETOURS_ENABLED", failures, failure_log)
}

// ============================================================================
// Test 2: ZTGOALRESCUE_LIFECYCLE_LIVE
// ============================================================================

pub(crate) fn run_ztgoalrescue_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _env = TestEnv::new();

    let type_vt = make_type_vtable();
    let mut staff_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    let mut other_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    staff_type[0] = type_vt.as_ptr() as u32;
    other_type[0] = type_vt.as_ptr() as u32;

    let staff_unit = Box::new([0u32; UNIT_WORDS]);
    let other_unit = Box::new([0u32; UNIT_WORDS]);
    save_to_memory::<u32>(staff_unit.as_ptr() as u32 + 0x128, staff_type.as_ptr() as u32);
    save_to_memory::<u32>(other_unit.as_ptr() as u32 + 0x128, other_type.as_ptr() as u32);

    let staff_type_addr = staff_type.as_ptr() as u32;
    reset_state(|s| {
        s.cast_pairs.push((staff_type_addr, RVA_TAG_ZTSTAFF));
    });

    type CtorFn = unsafe fn(u32, u32, i32) -> u32;
    type DtorFn = unsafe fn(u32, u8) -> u32;
    type GetTypeFn = unsafe fn(u32) -> i32;

    let classes: [(&str, u32, u32, i32, CtorFn, CtorFn, DtorFn, DtorFn, GetTypeFn, GetTypeFn); 3] = [
        (
            "CaptureAnimal",
            CAPTURE_ANIMAL_VTABLE_RVA,
            CAPTURE_ANIMAL_GOAL_SIZE,
            CAPTURE_ANIMAL_GOAL_TYPE,
            |this, unit, id| unsafe { live_support::real_capture_construct(this, unit, id) },
            |this, unit, id| unsafe { CAPTURE_ANIMAL_CONSTRUCTOR.hooked()(this as *const u32, unit as *const u32, id) as u32 },
            |this, f| unsafe { live_support::real_capture_destruct(this, f) },
            |this, f| unsafe { CAPTURE_ANIMAL_DESTRUCTOR.hooked()(this as *const u32, f) as u32 },
            |this| unsafe { live_support::real_capture_get_type(this) },
            |this| unsafe { CAPTURE_ANIMAL_GET_TYPE.hooked()(this as *const u32) },
        ),
        (
            "TranqAnimal",
            TRANQ_ANIMAL_VTABLE_RVA,
            TRANQ_ANIMAL_GOAL_SIZE,
            TRANQ_ANIMAL_GOAL_TYPE,
            |this, unit, id| unsafe { live_support::real_tranq_construct(this, unit, id) },
            |this, unit, id| unsafe { TRANQ_ANIMAL_CONSTRUCTOR.hooked()(this as *const u32, unit as *const u32, id) as u32 },
            |this, f| unsafe { live_support::real_tranq_destruct(this, f) },
            |this, f| unsafe { TRANQ_ANIMAL_DESTRUCTOR.hooked()(this as *const u32, f) as u32 },
            |this| unsafe { live_support::real_tranq_get_type(this) },
            |this| unsafe { TRANQ_ANIMAL_GET_TYPE.hooked()(this as *const u32) },
        ),
        (
            "RetrieveAnimal",
            RETRIEVE_ANIMAL_VTABLE_RVA,
            RETRIEVE_ANIMAL_GOAL_SIZE,
            RETRIEVE_ANIMAL_GOAL_TYPE,
            |this, unit, id| unsafe { live_support::real_retrieve_construct(this, unit, id) },
            |this, unit, id| unsafe { RETRIEVE_ANIMAL_CONSTRUCTOR.hooked()(this as *const u32, unit as *const u32, id) as u32 },
            |this, f| unsafe { live_support::real_retrieve_destruct(this, f) },
            |this, f| unsafe { RETRIEVE_ANIMAL_DESTRUCTOR.hooked()(this as *const u32, f) as u32 },
            |this| unsafe { live_support::real_retrieve_get_type(this) },
            |this| unsafe { RETRIEVE_ANIMAL_GET_TYPE.hooked()(this as *const u32) },
        ),
    ];

    let units: [(&str, u32); 3] = [
        ("staff", staff_unit.as_ptr() as u32),
        ("non_staff", other_unit.as_ptr() as u32),
        ("null", 0),
    ];

    for (name, vtable_rva, alloc_size, expected_type, r_ctor, p_ctor, r_dtor, p_dtor, r_type, p_type) in classes {
        for (u_label, u_addr) in units {
            let mut buf_r = Box::new([0xaa55_aa55u32; GOAL_WORDS]);
            let mut buf_p = Box::new([0xaa55_aa55u32; GOAL_WORDS]);
            let addr_r = buf_r.as_mut_ptr() as u32;
            let addr_p = buf_p.as_mut_ptr() as u32;
            let ret_r = unsafe { r_ctor(addr_r, u_addr, 77) };
            let ret_p = unsafe { p_ctor(addr_p, u_addr, 77) };
            if ret_r != addr_r || ret_p != addr_p {
                failures.push(format!("{name}({u_label}) ctor return mismatch: real={ret_r:#x} port={ret_p:#x}"));
            }
            if *buf_r != *buf_p {
                failures.push(format!("{name}({u_label}) ctor bytes mismatch: real={:x?} port={:x?}", *buf_r, *buf_p));
            }
            if buf_p[0] != base() + vtable_rva {
                failures.push(format!("{name}({u_label}) vtable mismatch: got {:#x}", buf_p[0]));
            }
            let tr = unsafe { r_type(addr_r) };
            let tp = unsafe { p_type(addr_p) };
            if tr != expected_type || tp != expected_type {
                failures.push(format!("{name}({u_label}) getType mismatch: real={tr} port={tp} expected={expected_type}"));
            }
            let dr = unsafe { r_dtor(addr_r, 0) };
            let dp = unsafe { p_dtor(addr_p, 0) };
            if dr != addr_r || dp != addr_p {
                failures.push(format!("{name}({u_label}) dtor(0) return mismatch: real={dr:#x} port={dp:#x}"));
            }
            if *buf_r != *buf_p || buf_p[0] != base() + BFGOAL_VTABLE_RVA {
                failures.push(format!("{name}({u_label}) dtor(0) state mismatch: real={:x?} port={:x?}", *buf_r, *buf_p));
            }
        }

        // Scalar-deleting destructor (flags = 1) on vanilla operator_new blocks.
        let heap_r = unsafe { OPERATOR_NEW.hooked()(alloc_size) as u32 };
        let heap_p = unsafe { OPERATOR_NEW.hooked()(alloc_size) as u32 };
        unsafe {
            r_ctor(heap_r, staff_unit.as_ptr() as u32, 88);
            p_ctor(heap_p, staff_unit.as_ptr() as u32, 88);
        }
        let dr1 = unsafe { r_dtor(heap_r, 1) };
        let dp1 = unsafe { p_dtor(heap_p, 1) };
        if dr1 != heap_r || dp1 != heap_p {
            failures.push(format!("{name} dtor(1) return mismatch: real={dr1:#x} port={dp1:#x}"));
        }
    }

    finish_test("ZTGOALRESCUE_LIFECYCLE_LIVE", failures, failure_log)
}

// ============================================================================
// Test 3: ZTGOALCAPTUREANIMAL_LIVE
// ============================================================================

pub(crate) fn run_ztgoalcaptureanimal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _env = TestEnv::new();

    let type_vt = make_type_vtable();
    let goal_vt = make_goal_vtable();
    let staff_vt = make_staff_vtable();

    let mut animal_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    let mut other_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    animal_type[0] = type_vt.as_ptr() as u32;
    other_type[0] = type_vt.as_ptr() as u32;

    let mut staff = Box::new([0u32; UNIT_WORDS]);
    let animal = Box::new([0u32; UNIT_WORDS]);
    let non_animal = Box::new([0u32; UNIT_WORDS]);
    staff[0] = staff_vt.as_ptr() as u32;
    save_to_memory::<u32>(animal.as_ptr() as u32 + 0x128, animal_type.as_ptr() as u32);
    save_to_memory::<u32>(non_animal.as_ptr() as u32 + 0x128, other_type.as_ptr() as u32);

    let staff_addr = staff.as_ptr() as u32;
    let animal_addr = animal.as_ptr() as u32;
    let non_animal_addr = non_animal.as_ptr() as u32;
    let animal_type_addr = animal_type.as_ptr() as u32;
    let goal_vt_addr = goal_vt.as_ptr() as u32;

    // init cases
    let init_cases: [(&str, u32, u8); 4] = [
        ("init_null_target", 0, 0),
        ("init_non_animal", non_animal_addr, 0),
        ("init_untranqed_animal", animal_addr, 0),
        ("init_tranqed_animal", animal_addr, 1),
    ];
    for (label, target, is_tranqed) in init_cases {
        let mut results = Vec::new();
        for is_port in [false, true] {
            save_to_memory::<u8>(animal_addr + 0x393, is_tranqed);
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 42);
            reset_state(|s| {
                s.cast_pairs.push((animal_type_addr, RVA_TAG_ZTANIMAL));
                s.goal_target_entity = target;
                s.goal_id = 505;
                s.animal_addr = animal_addr;
                s.staff_addr = staff_addr;
            });
            let ret = if is_port {
                unsafe { CAPTURE_ANIMAL_INIT.hooked()(goal.as_ptr()) }
            } else {
                unsafe { live_support::real_capture_init(goal.as_ptr() as u32) }
            };
            results.push((ret, take_calls()));
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // checkDone cases
    let check_cases: [(&str, u32, bool); 4] = [
        ("checkDone_null_target", 0, true),
        ("checkDone_non_animal", non_animal_addr, true),
        ("checkDone_cannot_capture", animal_addr, false),
        ("checkDone_can_capture", animal_addr, true),
    ];
    for (label, target, can_capture) in check_cases {
        let mut results = Vec::new();
        for is_port in [false, true] {
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 42);
            reset_state(|s| {
                s.cast_pairs.push((animal_type_addr, RVA_TAG_ZTANIMAL));
                s.goal_target_entity = target;
                s.can_capture_ok = can_capture;
                s.animal_addr = animal_addr;
                s.staff_addr = staff_addr;
            });
            if is_port {
                unsafe { CAPTURE_ANIMAL_CHECK_DONE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_capture_check_done(goal.as_ptr() as u32) };
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // abort & complete
    for (label, is_complete) in [("abort", false), ("complete", true)] {
        let mut results = Vec::new();
        for is_port in [false, true] {
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 42);
            reset_state(|s| {
                s.staff_addr = staff_addr;
            });
            if is_complete {
                if is_port {
                    unsafe { CAPTURE_ANIMAL_COMPLETE.hooked()(goal.as_ptr()) };
                } else {
                    unsafe { live_support::real_capture_complete(goal.as_ptr() as u32) };
                }
            } else if is_port {
                unsafe { CAPTURE_ANIMAL_ABORT.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_capture_abort(goal.as_ptr() as u32) };
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    finish_test("ZTGOALCAPTUREANIMAL_LIVE", failures, failure_log)
}

// ============================================================================
// Test 4: ZTGOALTRANQANIMAL_LIVE
// ============================================================================

pub(crate) fn run_ztgoaltranqanimal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _env = TestEnv::new();

    let type_vt = make_type_vtable();
    let goal_vt = make_goal_vtable();
    let staff_vt = make_staff_vtable();

    let mut animal_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    let mut other_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    animal_type[0] = type_vt.as_ptr() as u32;
    other_type[0] = type_vt.as_ptr() as u32;
    save_to_memory::<u32>(animal_type.as_ptr() as u32 + 0x248, 1234);

    let mut staff = Box::new([0u32; UNIT_WORDS]);
    let animal = Box::new([0u32; UNIT_WORDS]);
    let non_animal = Box::new([0u32; UNIT_WORDS]);
    staff[0] = staff_vt.as_ptr() as u32;
    save_to_memory::<u32>(animal.as_ptr() as u32 + 0x128, animal_type.as_ptr() as u32);
    save_to_memory::<u32>(non_animal.as_ptr() as u32 + 0x128, other_type.as_ptr() as u32);

    let staff_addr = staff.as_ptr() as u32;
    let animal_addr = animal.as_ptr() as u32;
    let non_animal_addr = non_animal.as_ptr() as u32;
    let animal_type_addr = animal_type.as_ptr() as u32;
    let goal_vt_addr = goal_vt.as_ptr() as u32;

    // checkDone cases
    for (label, bs_text) in [
        ("checkDone_bFireWeapon", "bFireWeapon"),
        ("checkDone_bWalk", "bWalk"),
        ("checkDone_empty", ""),
    ] {
        let mut results = Vec::new();
        for is_port in [false, true] {
            let bs = VanillaString::new(bs_text);
            let bs_raw = unsafe { std::ptr::read(bs.as_ptr() as *const [u32; 3]) };
            save_to_memory::<[u32; 3]>(staff_addr + 0x54, bs_raw);
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 14);
            reset_state(|s| {
                s.staff_addr = staff_addr;
            });
            if is_port {
                unsafe { TRANQ_ANIMAL_CHECK_DONE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_tranq_check_done(goal.as_ptr() as u32) };
            }
            save_to_memory::<[u32; 3]>(staff_addr + 0x54, [0, 0, 0]);
            drop(bs);
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // complete cases
    let complete_cases: [(&str, u32, u8, bool); 5] = [
        ("complete_null_target", 0, 0, true),
        ("complete_non_animal", non_animal_addr, 0, true),
        ("complete_flag0_can_capture", animal_addr, 0, true),
        ("complete_flag1_can_capture", animal_addr, 1, true),
        ("complete_flag0_cannot_capture", animal_addr, 0, false),
    ];
    for (label, target, flag_3a5, can_capture) in complete_cases {
        let mut results = Vec::new();
        for is_port in [false, true] {
            save_to_memory::<u8>(animal_addr + 0x393, 0);
            save_to_memory::<u8>(animal_addr + 0x3a5, flag_3a5);
            save_to_memory::<u32>(animal_addr + 0x2c0, 0xaaaa_bbbb);
            save_to_memory::<u32>(animal_addr + 0x300, 0xcccc_dddd);
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 14);
            reset_state(|s| {
                s.cast_pairs.push((animal_type_addr, RVA_TAG_ZTANIMAL));
                s.goal_target_entity = target;
                s.goal_id = 606;
                s.can_capture_ok = can_capture;
                s.animal_addr = animal_addr;
                s.staff_addr = staff_addr;
            });
            if is_port {
                unsafe { TRANQ_ANIMAL_COMPLETE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_tranq_complete(goal.as_ptr() as u32) };
            }
            let snap = (
                get_from_memory::<u8>(animal_addr + 0x393),
                get_from_memory::<u32>(animal_addr + 0x2c0),
                get_from_memory::<u32>(animal_addr + 0x300),
                take_calls(),
            );
            results.push(snap);
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    finish_test("ZTGOALTRANQANIMAL_LIVE", failures, failure_log)
}

// ============================================================================
// Test 5: ZTGOALRETRIEVEANIMAL_LIVE
// ============================================================================

pub(crate) fn run_ztgoalretrieveanimal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let env = TestEnv::new();

    let type_vt = make_type_vtable();
    let goal_vt = make_goal_vtable();
    let staff_vt = make_staff_vtable();

    let mut animal_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    let mut other_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    animal_type[0] = type_vt.as_ptr() as u32;
    other_type[0] = type_vt.as_ptr() as u32;

    let mut staff = Box::new([0u32; UNIT_WORDS]);
    let animal = Box::new([0u32; UNIT_WORDS]);
    let non_animal = Box::new([0u32; UNIT_WORDS]);
    staff[0] = staff_vt.as_ptr() as u32;
    save_to_memory::<u32>(animal.as_ptr() as u32 + 0x128, animal_type.as_ptr() as u32);
    save_to_memory::<u32>(non_animal.as_ptr() as u32 + 0x128, other_type.as_ptr() as u32);

    let staff_addr = staff.as_ptr() as u32;
    let animal_addr = animal.as_ptr() as u32;
    let non_animal_addr = non_animal.as_ptr() as u32;
    let animal_type_addr = animal_type.as_ptr() as u32;
    let goal_vt_addr = goal_vt.as_ptr() as u32;

    set_entity_tile_pos(staff_addr, 1, 1);
    set_entity_tile_pos(animal_addr, 2, 2);
    let staff_tile = env.tile_ptr(1, 1);
    let other_tile = env.tile_ptr(2, 2);

    // checkDone cases
    let check_cases: [(&str, u32, u8, bool, u32); 6] = [
        ("checkDone_null_target", 0, 1, false, staff_tile),
        ("checkDone_non_animal", non_animal_addr, 1, false, staff_tile),
        ("checkDone_untranqed", animal_addr, 0, false, staff_tile),
        ("checkDone_in_range", animal_addr, 1, true, staff_tile),
        ("checkDone_at_goal_tile", animal_addr, 1, false, staff_tile),
        ("checkDone_not_at_goal_tile", animal_addr, 1, false, other_tile),
    ];
    for (label, target, is_tranqed, in_range, goal_tile) in check_cases {
        let mut results = Vec::new();
        for is_port in [false, true] {
            save_to_memory::<u8>(animal_addr + 0x393, is_tranqed);
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 15);
            reset_state(|s| {
                s.cast_pairs.push((animal_type_addr, RVA_TAG_ZTANIMAL));
                s.goal_target_entity = target;
                s.goal_id = 707;
                s.goal_tile = goal_tile;
                s.in_range_ok = in_range;
                s.animal_addr = animal_addr;
                s.staff_addr = staff_addr;
            });
            if is_port {
                unsafe { RETRIEVE_ANIMAL_CHECK_DONE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_retrieve_check_done(goal.as_ptr() as u32) };
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // decide cases
    let decide_cases: [(&str, u32, u32, bool); 5] = [
        ("decide_has_goal_tile", other_tile, animal_addr, true),
        ("decide_null_target", 0, 0, true),
        ("decide_non_animal", 0, non_animal_addr, true),
        ("decide_no_path", 0, animal_addr, false),
        ("decide_path_ok", 0, animal_addr, true),
    ];
    for (label, goal_tile, target, path_ok) in decide_cases {
        let mut results = Vec::new();
        for is_port in [false, true] {
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 15);
            reset_state(|s| {
                s.cast_pairs.push((animal_type_addr, RVA_TAG_ZTANIMAL));
                s.goal_tile = goal_tile;
                s.goal_target_entity = target;
                s.get_path_tile_ok = path_ok;
                s.go_to_dest_sub_ok = true;
                s.animal_addr = animal_addr;
                s.staff_addr = staff_addr;
            });
            if is_port {
                unsafe { RETRIEVE_ANIMAL_DECIDE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_retrieve_decide(goal.as_ptr() as u32) };
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // complete cases
    let complete_cases: [(&str, u32); 3] = [
        ("complete_null_target", 0),
        ("complete_non_animal", non_animal_addr),
        ("complete_animal", animal_addr),
    ];
    for (label, target) in complete_cases {
        let mut results = Vec::new();
        for is_port in [false, true] {
            let goal = make_goal_buf(goal_vt_addr, staff_addr, 15);
            reset_state(|s| {
                s.cast_pairs.push((animal_type_addr, RVA_TAG_ZTANIMAL));
                s.goal_target_entity = target;
                s.animal_addr = animal_addr;
                s.staff_addr = staff_addr;
            });
            if is_port {
                unsafe { RETRIEVE_ANIMAL_COMPLETE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_retrieve_complete(goal.as_ptr() as u32) };
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("{label}: real={:?} port={:?}", results[0], results[1]));
        }
    }

    finish_test("ZTGOALRETRIEVEANIMAL_LIVE", failures, failure_log)
}
