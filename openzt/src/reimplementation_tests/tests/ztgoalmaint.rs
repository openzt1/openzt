//! Live reimplementation-comparison tests for `ztgoalmaint.rs`
//! (`ZTGoalMaintDuties`, `ZTGoalTrashPile`, `ZTGoalSweepTrash`, `ZTGoalEmptyTrash`).
//!
//! Runs the real vanilla bodies (`.vanilla()`) and the Rust port (`.hooked()`) against identical
//! standalone fixtures with recording vtables, fake map grids, fake task lists, and RAII test
//! intercepts, comparing return values, call logs, and memory state across all 25 entries.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::{ffi::c_void, sync::Mutex};

use openzt_detour::{
    generated::{
        standalone::OPERATOR_NEW,
        ztgoalemptytrash::{
            CHECK_DONE as EMPTY_TRASH_CHECK_DONE, COMPLETE as EMPTY_TRASH_COMPLETE,
            CONSTRUCTOR as EMPTY_TRASH_CONSTRUCTOR, GET_TYPE as EMPTY_TRASH_GET_TYPE, INIT as EMPTY_TRASH_INIT,
            REMOVE_TRASH_FROM_CAN as EMPTY_TRASH_REMOVE_TRASH_FROM_CAN,
        },
        ztgoalmaintduties::{
            CONSTRUCTOR as MAINT_DUTIES_CONSTRUCTOR, DECIDE as MAINT_DUTIES_DECIDE,
            GET_TYPE as MAINT_DUTIES_GET_TYPE, SET_GOAL_TO_RANDOM as MAINT_DUTIES_SET_GOAL_TO_RANDOM,
        },
        ztgoalsweeptrash::{
            CHECK_DONE as SWEEP_TRASH_CHECK_DONE, COMPLETE as SWEEP_TRASH_COMPLETE,
            CONSTRUCTOR as SWEEP_TRASH_CONSTRUCTOR, GET_TYPE as SWEEP_TRASH_GET_TYPE, INIT as SWEEP_TRASH_INIT,
            REMOVE_TRASH_FROM_GROUND as SWEEP_TRASH_REMOVE_TRASH_FROM_GROUND,
        },
        ztgoaltrashpile::{
            CHECK_DONE as TRASH_PILE_CHECK_DONE, COMPLETE as TRASH_PILE_COMPLETE,
            CONSTRUCTOR as TRASH_PILE_CONSTRUCTOR, DECIDE as TRASH_PILE_DECIDE, GET_TYPE as TRASH_PILE_GET_TYPE,
        },
        ztmaint::IS_MATCHING_ENTITY_IN_WORLD as ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD,
        ztunittype::GET_TRASH_TYPE as ZTUNITTYPE_GET_TRASH_TYPE,
    },
};
use retour::GenericDetour;

use crate::{
    bfentity::set_bs_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztbuilding::live_support::intercept as ztbuilding_intercept,
    ztgoalmaint::{
        goal_offsets, live_support, EMPTY_TRASH_GOAL_TYPE, EMPTY_TRASH_VTABLE_RVA, MAINT_DUTIES_GOAL_TYPE,
        MAINT_DUTIES_VTABLE_RVA, MAINT_GOAL_SIZE, SWEEP_TRASH_GOAL_TYPE, SWEEP_TRASH_VTABLE_RVA,
        TRASH_PILE_GOAL_TYPE, TRASH_PILE_VTABLE_RVA,
    },
    ztmaint::live_support::intercept as ztmaint_intercept,
    ztunit::live_support::intercept as ztunit_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_MSVC_RNG_SEED: u32 = 0x0023_8060;
const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
const RVA_TAG_ZTMAINT: u32 = 0x0023_8780;
const RVA_MAINT_TASK_LIST: u32 = 0x0023_8fa4;

use openzt_detour::generated::ztmaint::FIND_CLOSEST_ENTITY as ZTMAINT_FIND_CLOSEST_ENTITY;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const ENTITY_VTABLE_SLOTS: usize = 0x300 / 4;

const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

const TILE_X_34: u32 = 0x34;
const TILE_Y_38: u32 = 0x38;

const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_POS_X_114: u32 = 0x114;
const ENTITY_POS_Y_118: u32 = 0x118;
const ENTITY_TYPE_128: u32 = 0x128;

const BUILDING_TRASH_19C: u32 = 0x19c;

const MAINT_TYPE_SWEEP_ALL_1F4: u32 = 0x1f4;
const MAINT_TYPE_BITS_BEGIN_200: u32 = 0x200;
const MAINT_TYPE_BITS_BEGIN_BIT_204: u32 = 0x204;
const MAINT_TYPE_BITS_END_208: u32 = 0x208;
const MAINT_TYPE_BITS_END_BIT_20C: u32 = 0x20c;

const UNIT_FLAG_20E: u32 = 0x20e;
const MAINT_TARGET_TILE_234: u32 = 0x234;
const STAFF_SKIP_TILES_BEGIN_27C: u32 = 0x27c;
const STAFF_SKIP_TILES_END_280: u32 = 0x280;
const STAFF_SKIP_TILES_CAP_284: u32 = 0x284;
const MAINT_CUR_TASK_BIT_294: u32 = 0x294;
const MAINT_PREV_TASK_BIT_298: u32 = 0x298;
const MAINT_TASK_FAILED_2A4: u32 = 0x2a4;
const MAINT_BITS_BEGIN_2A8: u32 = 0x2a8;
const MAINT_BITS_BEGIN_BIT_2AC: u32 = 0x2ac;
const MAINT_BITS_END_2B0: u32 = 0x2b0;
const MAINT_BITS_END_BIT_2B4: u32 = 0x2b4;
const MAINT_AVAILABLE_TASK_COUNT_2BC: u32 = 0x2bc;
const MAINT_TASK_2C0: u32 = 0x2c0;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal_addr: u32) -> Vec<u32> {
    (0..MAINT_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal_addr + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    sub_type: i32,
    goal_tile: u32,
    active_maint: u32,
    active_buildings: Vec<u32>,
    matching_entity_in_world: bool,
    closest_entity_result: u32,
    get_path_queue: Vec<bool>,
    go_to_dest_sub_result: bool,
    set_bs_result: bool,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    sub_type: 0,
    goal_tile: 0,
    active_maint: 0,
    active_buildings: Vec::new(),
    matching_entity_in_world: false,
    closest_entity_result: 0,
    get_path_queue: Vec::new(),
    go_to_dest_sub_result: false,
    set_bs_result: true,
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.sub_type = 0;
    g.goal_tile = 0;
    g.active_maint = 0;
    g.active_buildings.clear();
    g.matching_entity_in_world = false;
    g.closest_entity_result = 0;
    g.get_path_queue.clear();
    g.go_to_dest_sub_result = false;
    g.set_bs_result = true;
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Recording vtable stubs -----------------------------------------------------------------------------------------

unsafe extern "thiscall" fn stub_type_is_cast_class(this: u32, tag: u32) -> u32 {
    let g = FAKE.lock().unwrap();
    u32::from(g.cast_pairs.contains(&(this, tag)))
}

unsafe extern "thiscall" fn stub_goal_reset_2c(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("reset({goal_id:#x},{target_id},{tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_reset_sub_34(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("resetSub({goal_id:#x},{target_id},{tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_get_sub_type_38(_this: u32) -> i32 {
    FAKE.lock().unwrap().sub_type
}

unsafe extern "thiscall" fn stub_goal_set_done_48(_this: u32, done: u8) {
    FAKE.lock().unwrap().calls.push(format!("setDone({done})"));
}

unsafe extern "thiscall" fn stub_goal_clear_5c(_this: u32) {
    FAKE.lock().unwrap().calls.push("clear".into());
}

unsafe extern "thiscall" fn stub_goal_get_goal_tile_6c(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn stub_entity_set_is_removed_a8(this: u32, removed: u8, flag: u8) {
    FAKE.lock().unwrap().calls.push(format!("setIsRemoved({this:#x},{removed},{flag})"));
}

unsafe extern "thiscall" fn stub_entity_set_visible_cc(this: u32, visible: u8) {
    FAKE.lock().unwrap().calls.push(format!("setVisible({this:#x},{visible})"));
}

unsafe extern "thiscall" fn stub_unit_stop_174(this: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit_stop({this:#x})"));
}

unsafe extern "thiscall" fn stub_unit_set_goal_tile_2d8(_this: u32, tile: u32, sub_goal: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit_setGoalTile({tile:#x},{sub_goal})"));
}

// ---- Intercepts & temporary GenericDetour stubs ---------------------------------------------------------------------

fn intercept_get_path_to_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_maint {
        return None;
    }
    let res = if g.get_path_queue.is_empty() { false } else { g.get_path_queue.remove(0) };
    g.calls.push(format!("getPath({tile:#x},{flag})={res}"));
    Some(res)
}

fn intercept_go_to_dest_sub(unit: u32, arg: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_maint {
        return None;
    }
    let res = g.go_to_dest_sub_result;
    g.calls.push(format!("goToDestSub({arg})={res}"));
    Some(res)
}

fn intercept_finish_task(maint: u32) -> bool {
    let mut g = FAKE.lock().unwrap();
    if maint != g.active_maint {
        return false;
    }
    g.calls.push("finishTask".into());
    true
}

fn intercept_face_toward_target(unit: u32) -> bool {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_maint {
        return false;
    }
    g.calls.push("faceTowardTarget".into());
    true
}

fn intercept_user_data_changed(building: u32) -> bool {
    let mut g = FAKE.lock().unwrap();
    if !g.active_buildings.contains(&building) {
        return false;
    }
    g.calls.push(format!("userDataChanged({building:#x})"));
    true
}

fn intercept_set_bs(this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if this != g.active_maint {
        return None;
    }
    let len = end.saturating_sub(begin) as usize;
    let name = if begin != 0 && len < 64 {
        let bytes = unsafe { std::slice::from_raw_parts(begin as *const u8, len) };
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        String::new()
    };
    let res = g.set_bs_result;
    g.calls.push(format!("setBSNew({name},{call_flag},{force},{clear_mode})={res}"));
    Some(res)
}

unsafe extern "thiscall" fn stub_is_matching_entity_in_world(this: *const i32, name_ptr: *const u8, flag: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let name = String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr as u32)).into_owned();
    let res = g.matching_entity_in_world;
    g.calls.push(format!("isMatchingEntityInWorld({:#x},{name},{flag})={res}", this as u32));
    u32::from(res)
}

unsafe extern "thiscall" fn stub_find_closest_entity(
    this: *const i32,
    pos: *const c_void,
    name_ptr: *const c_void,
    in_exhibit: bool,
    hab: *const c_void,
) -> *const u32 {
    let (this, pos, name_ptr) = (this as *const u32, pos as *const u32, name_ptr as *const u8);
    let mut g = FAKE.lock().unwrap();
    let name = String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr as u32)).into_owned();
    let res = g.closest_entity_result;
    g.calls.push(format!(
        "findClosestEntity({:#x},pos_off={:#x},{name},{in_exhibit},{:#x})={res:#x}",
        this as u32,
        (pos as u32).wrapping_sub(this as u32),
        hab as u32
    ));
    res as *const u32
}

// ---- RAII fixture helpers -------------------------------------------------------------------------------------------

struct GlobalGuard {
    addr: u32,
    saved: u32,
}

impl GlobalGuard {
    fn replace(rva: u32, new_val: u32) -> Self {
        let addr = base() + rva;
        let saved = get_from_memory::<u32>(addr);
        save_to_memory(addr, new_val);
        Self { addr, saved }
    }
}

impl Drop for GlobalGuard {
    fn drop(&mut self) {
        save_to_memory(self.addr, self.saved);
    }
}

struct InterceptGuard {
    _detours: Vec<Box<dyn std::any::Any>>,
}

impl InterceptGuard {
    fn install(with_extra_detours: bool) -> Self {
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(intercept_get_path_to_tile);
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = Some(intercept_go_to_dest_sub);
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = Some(intercept_finish_task);
        *ztunit_intercept::FACE_TOWARD_TARGET.lock().unwrap() = Some(intercept_face_toward_target);
        *ztbuilding_intercept::USER_DATA_CHANGED.lock().unwrap() = Some(intercept_user_data_changed);
        *set_bs_override::HOOK.lock().unwrap() = Some(intercept_set_bs);

        let mut detours: Vec<Box<dyn std::any::Any>> = Vec::new();
        if with_extra_detours {
            unsafe {
                let d1 = GenericDetour::new(
                    ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD.hooked(),
                    stub_is_matching_entity_in_world as unsafe extern "thiscall" fn(*const i32, *const u8, u32) -> u32,
                )
                .unwrap();
                d1.enable().unwrap();
                detours.push(Box::new(d1));

                let d2 = GenericDetour::new(
                    ZTMAINT_FIND_CLOSEST_ENTITY.hooked(),
                    stub_find_closest_entity
                        as unsafe extern "thiscall" fn(*const i32, *const c_void, *const c_void, bool, *const c_void) -> *const u32,
                )
                .unwrap();
                d2.enable().unwrap();
                detours.push(Box::new(d2));
            }
        }
        Self { _detours: detours }
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        self._detours.clear();
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = None;
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = None;
        *ztunit_intercept::FACE_TOWARD_TARGET.lock().unwrap() = None;
        *ztbuilding_intercept::USER_DATA_CHANGED.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

struct FakeWorld {
    world_mgr: FakeObject<class::ZtWorldMgr>,
    tiles: Box<[u8]>,
    width: usize,
    height: usize,
}

impl FakeWorld {
    fn new(width: usize, height: usize) -> Self {
        let mut world_mgr = FakeObject::<class::ZtWorldMgr>::new();
        let mut tiles = vec![0u8; width * height * TILE_STRIDE].into_boxed_slice();
        let tiles_base = tiles.as_mut_ptr() as u32;
        for y in 0..height {
            for x in 0..width {
                let addr = tiles_base + ((y * width + x) * TILE_STRIDE) as u32;
                save_to_memory(addr + TILE_X_34, x as i32);
                save_to_memory(addr + TILE_Y_38, y as i32);
            }
        }
        let wm_addr = world_mgr.as_mut_ptr() as u32;
        let map_addr = wm_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, width as i32);
        save_to_memory(map_addr + MAP_HEIGHT, height as i32);
        save_to_memory(map_addr + MAP_TILES, tiles_base);
        Self { world_mgr, tiles, width, height }
    }

    fn world_mgr_addr(&self) -> u32 {
        self.world_mgr.as_ptr() as u32
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        assert!(x < self.width && y < self.height);
        self.tiles.as_ptr() as u32 + ((y * self.width + x) * TILE_STRIDE) as u32
    }
}

struct FakeTables {
    goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    entity_vtable: Box<[u32; ENTITY_VTABLE_SLOTS]>,
}

impl FakeTables {
    fn new() -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x2c / 4] = stub_goal_reset_2c as *const () as u32;
        goal_vtable[0x34 / 4] = stub_goal_reset_sub_34 as *const () as u32;
        goal_vtable[0x38 / 4] = stub_goal_get_sub_type_38 as *const () as u32;
        goal_vtable[0x48 / 4] = stub_goal_set_done_48 as *const () as u32;
        goal_vtable[0x5c / 4] = stub_goal_clear_5c as *const () as u32;
        goal_vtable[0x6c / 4] = stub_goal_get_goal_tile_6c as *const () as u32;

        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = stub_type_is_cast_class as *const () as u32;

        let mut entity_vtable = Box::new([0u32; ENTITY_VTABLE_SLOTS]);
        entity_vtable[0xa8 / 4] = stub_entity_set_is_removed_a8 as *const () as u32;
        entity_vtable[0xcc / 4] = stub_entity_set_visible_cc as *const () as u32;
        entity_vtable[0x174 / 4] = stub_unit_stop_174 as *const () as u32;
        entity_vtable[0x2d8 / 4] = stub_unit_set_goal_tile_2d8 as *const () as u32;

        Self { goal_vtable, type_vtable, entity_vtable }
    }

    fn goal_vt(&self) -> u32 {
        self.goal_vtable.as_ptr() as u32
    }

    fn type_vt(&self) -> u32 {
        self.type_vtable.as_ptr() as u32
    }

    fn entity_vt(&self) -> u32 {
        self.entity_vtable.as_ptr() as u32
    }
}

fn init_entity_pos(ent: u32, x_tile: i32, y_tile: i32) {
    save_to_memory(ent + ENTITY_POS_X_114, x_tile * 64 + 32);
    save_to_memory(ent + ENTITY_POS_Y_118, y_tile * 64 + 32);
}

fn make_goal_buf(vt: u32, unit: u32, maint: u32) -> Box<[u32; 6]> {
    let mut buf = Box::new([0u32; 6]);
    buf[0] = vt;
    buf[1] = unit;
    buf[5] = maint;
    buf
}

fn set_bs_string(ent: u32, s: &str) -> VanillaString {
    let vs = VanillaString::new(s);
    let ptr = vs.as_ptr() as u32;
    for i in 0..3 {
        save_to_memory(ent + ENTITY_BS_NAME_54 + i * 4, get_from_memory::<u32>(ptr + i * 4));
    }
    vs
}

fn clear_bs_string(ent: u32) {
    for i in 0..3 {
        save_to_memory(ent + ENTITY_BS_NAME_54 + i * 4, 0u32);
    }
}

fn init_bitvec(base_addr: u32, begin_off: u32, begin_bit_off: u32, end_off: u32, end_bit_off: u32, word_ptr: u32, nbits: u32) {
    save_to_memory(base_addr + begin_off, word_ptr);
    save_to_memory(base_addr + begin_bit_off, 0u32);
    save_to_memory(base_addr + end_off, word_ptr);
    save_to_memory(base_addr + end_bit_off, nbits);
}

// =====================================================================================================================
// 1. ZTGOALMAINT_DETOURS_ENABLED
// =====================================================================================================================

pub(crate) fn run_ztgoalmaint_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 25 {
        failures.push(format!("expected 25 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour {name} not enabled"));
        }
    }
    finish_test("ZTGOALMAINT_DETOURS_ENABLED", failures, failure_log)
}

// =====================================================================================================================
// 2. ZTGOALMAINT_LIFECYCLE_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalmaint_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tables = FakeTables::new();

    let mut maint_type = FakeObject::<class::AnyEntityType>::new();
    maint_type[0] = tables.type_vt();
    let mut other_type = FakeObject::<class::AnyEntityType>::new();
    other_type[0] = tables.type_vt();

    let mut maint_unit = FakeObject::<class::ZtMaint>::new();
    let mut other_unit = FakeObject::<class::AnyUnit>::new();
    let maint_u = maint_unit.as_mut_ptr() as u32;
    let other_u = other_unit.as_mut_ptr() as u32;
    save_to_memory(maint_u + ENTITY_TYPE_128, maint_type.as_ptr() as u32);
    save_to_memory(other_u + ENTITY_TYPE_128, other_type.as_ptr() as u32);

    {
        let mut g = reset_fake();
        g.cast_pairs.push((maint_type.as_ptr() as u32, base() + RVA_TAG_ZTMAINT));
    }

    type CtorFn = unsafe fn(u32, u32, i32) -> u32;
    type DtorFn = unsafe fn(u32, u8) -> u32;
    type GetTypeFn = unsafe fn(u32) -> i32;

    let classes: [(&str, u32, i32, CtorFn, CtorFn, DtorFn, DtorFn, GetTypeFn, GetTypeFn); 4] = [
        (
            "ZTGoalMaintDuties",
            MAINT_DUTIES_VTABLE_RVA,
            MAINT_DUTIES_GOAL_TYPE,
            |t, u, id| unsafe { MAINT_DUTIES_CONSTRUCTOR.vanilla()(t as *const i32, u as *const u32, id) as u32 },
            |t, u, id| unsafe { MAINT_DUTIES_CONSTRUCTOR.hooked()(t as *const i32, u as *const u32, id) as u32 },
            |t, f| unsafe { live_support::call_maint_duties_destructor_original(t, f) },
            |t, f| unsafe { live_support::call_maint_duties_destructor_hooked(t, f) },
            |t| unsafe { MAINT_DUTIES_GET_TYPE.vanilla()(t as *const i32) },
            |t| unsafe { MAINT_DUTIES_GET_TYPE.hooked()(t as *const i32) },
        ),
        (
            "ZTGoalTrashPile",
            TRASH_PILE_VTABLE_RVA,
            TRASH_PILE_GOAL_TYPE,
            |t, u, id| unsafe { TRASH_PILE_CONSTRUCTOR.vanilla()(t as *const u32, u as *const u32, id) as u32 },
            |t, u, id| unsafe { TRASH_PILE_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            |t, f| unsafe { live_support::call_trash_pile_destructor_original(t, f) },
            |t, f| unsafe { live_support::call_trash_pile_destructor_hooked(t, f) },
            |t| unsafe { TRASH_PILE_GET_TYPE.vanilla()(t as *const u32) },
            |t| unsafe { TRASH_PILE_GET_TYPE.hooked()(t as *const u32) },
        ),
        (
            "ZTGoalSweepTrash",
            SWEEP_TRASH_VTABLE_RVA,
            SWEEP_TRASH_GOAL_TYPE,
            |t, u, id| unsafe { SWEEP_TRASH_CONSTRUCTOR.vanilla()(t as *const u32, u as *const u32, id) as u32 },
            |t, u, id| unsafe { SWEEP_TRASH_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            |t, f| unsafe { live_support::call_sweep_trash_destructor_original(t, f) },
            |t, f| unsafe { live_support::call_sweep_trash_destructor_hooked(t, f) },
            |t| unsafe { SWEEP_TRASH_GET_TYPE.vanilla()(t as *const u32) },
            |t| unsafe { SWEEP_TRASH_GET_TYPE.hooked()(t as *const u32) },
        ),
        (
            "ZTGoalEmptyTrash",
            EMPTY_TRASH_VTABLE_RVA,
            EMPTY_TRASH_GOAL_TYPE,
            |t, u, id| unsafe { EMPTY_TRASH_CONSTRUCTOR.vanilla()(t as *const u32, u as *const u32, id) as u32 },
            |t, u, id| unsafe { EMPTY_TRASH_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            |t, f| unsafe { live_support::call_empty_trash_destructor_original(t, f) },
            |t, f| unsafe { live_support::call_empty_trash_destructor_hooked(t, f) },
            |t| unsafe { EMPTY_TRASH_GET_TYPE.vanilla()(t as *const u32) },
            |t| unsafe { EMPTY_TRASH_GET_TYPE.hooked()(t as *const u32) },
        ),
    ];

    for (name, vtable_rva, expected_type, ctor_orig, ctor_hook, dtor_orig, dtor_hook, gt_orig, gt_hook) in classes {
        for (case_name, unit_ptr, expected_maint) in [
            ("maint_unit", maint_u, maint_u),
            ("other_unit", other_u, 0u32),
            ("null_unit", 0u32, 0u32),
        ] {
            let mut buf_orig = Box::new([0xdead_beefu32; 6]);
            let mut buf_hook = Box::new([0xdead_beefu32; 6]);
            let a_orig = buf_orig.as_mut_ptr() as u32;
            let a_hook = buf_hook.as_mut_ptr() as u32;

            let r_orig = unsafe { ctor_orig(a_orig, unit_ptr, expected_type) };
            let r_hook = unsafe { ctor_hook(a_hook, unit_ptr, expected_type) };
            if r_orig != a_orig || r_hook != a_hook {
                failures.push(format!("{name}::{case_name} ctor ret mismatch"));
            }
            if goal_words(a_orig) != goal_words(a_hook) {
                failures.push(format!("{name}::{case_name} ctor words orig={:?} hook={:?}", goal_words(a_orig), goal_words(a_hook)));
            }
            if get_from_memory::<u32>(a_hook) != base() + vtable_rva {
                failures.push(format!("{name}::{case_name} vtable mismatch"));
            }
            if get_from_memory::<u32>(a_hook + goal_offsets::MAINT) != expected_maint {
                failures.push(format!("{name}::{case_name} maint cache mismatch"));
            }

            let t_orig = unsafe { gt_orig(a_orig) };
            let t_hook = unsafe { gt_hook(a_hook) };
            if t_orig != expected_type || t_hook != expected_type {
                failures.push(format!("{name}::{case_name} getType orig={t_orig} hook={t_hook} expected={expected_type}"));
            }

            let d_orig = unsafe { dtor_orig(a_orig, 0) };
            let d_hook = unsafe { dtor_hook(a_hook, 0) };
            if d_orig != a_orig || d_hook != a_hook {
                failures.push(format!("{name}::{case_name} dtor(0) ret mismatch"));
            }
            if get_from_memory::<u32>(a_orig) != base() + BFGOAL_VTABLE_RVA
                || get_from_memory::<u32>(a_hook) != base() + BFGOAL_VTABLE_RVA
            {
                failures.push(format!("{name}::{case_name} dtor(0) vtable restore mismatch"));
            }
        }

        // Deleting destructor (flags = 1) on vanilla operator_new memory.
        let p_orig = unsafe { OPERATOR_NEW.hooked()(MAINT_GOAL_SIZE) } as u32;
        let p_hook = unsafe { OPERATOR_NEW.hooked()(MAINT_GOAL_SIZE) } as u32;
        unsafe { ctor_orig(p_orig, maint_u, expected_type) };
        unsafe { ctor_hook(p_hook, maint_u, expected_type) };
        let r_orig = unsafe { dtor_orig(p_orig, 1) };
        let r_hook = unsafe { dtor_hook(p_hook, 1) };
        if r_orig != p_orig || r_hook != p_hook {
            failures.push(format!("{name} dtor(1) ret mismatch"));
        }
    }

    finish_test("ZTGOALMAINT_LIFECYCLE_LIVE", failures, failure_log)
}

// =====================================================================================================================
// 3. ZTGOALMAINTDUTIES_LIVE
// =====================================================================================================================

#[repr(C)]
struct FakeListNode {
    next: u32,
    prev: u32,
    task: u32,
}

#[repr(C)]
struct FakeMaintTask {
    kind: i32,
    tile: u32,
    assigned_worker: u32,
    priority: u8,
    _pad: [u8; 3],
}

pub(crate) fn run_ztgoalmaintduties_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tables = FakeTables::new();
    let world = FakeWorld::new(8, 8);
    let _wm_guard = GlobalGuard::replace(RVA_GLOBAL_ZTWORLDMGR, world.world_mgr_addr());

    // 3a. setGoalToRandom with pinned LCG seed.
    {
        let mut maint_a = FakeObject::<class::ZtMaint>::new();
        let mut maint_b = FakeObject::<class::ZtMaint>::new();
        let ma = maint_a.as_mut_ptr() as u32;
        let mb = maint_b.as_mut_ptr() as u32;
        save_to_memory(ma + UNIT_FLAG_20E, 1u8);
        save_to_memory(mb + UNIT_FLAG_20E, 1u8);
        save_to_memory(ma + MAINT_TASK_FAILED_2A4, 1u8);
        save_to_memory(mb + MAINT_TASK_FAILED_2A4, 1u8);
        let ga = make_goal_buf(tables.goal_vt(), ma, ma);
        let gb = make_goal_buf(tables.goal_vt(), mb, mb);

        let saved_seed = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);
        let test_seed = 0x1234_5678u32;

        drop(reset_fake());
        save_to_memory(base() + RVA_MSVC_RNG_SEED, test_seed);
        unsafe { MAINT_DUTIES_SET_GOAL_TO_RANDOM.vanilla()(ga.as_ptr() as *const i32) };
        let calls_orig = take_calls();
        let seed_orig = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);

        drop(reset_fake());
        save_to_memory(base() + RVA_MSVC_RNG_SEED, test_seed);
        unsafe { MAINT_DUTIES_SET_GOAL_TO_RANDOM.hooked()(gb.as_ptr() as *const i32) };
        let calls_hook = take_calls();
        let seed_hook = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);

        save_to_memory(base() + RVA_MSVC_RNG_SEED, saved_seed);

        if calls_orig != calls_hook {
            failures.push(format!("setGoalToRandom calls orig={calls_orig:?} hook={calls_hook:?}"));
        }
        if seed_orig != seed_hook {
            failures.push(format!("setGoalToRandom seed orig={seed_orig:#x} hook={seed_hook:#x}"));
        }
        if maint_a.as_ref() != maint_b.as_ref() {
            failures.push(format!(
                "setGoalToRandom maint state mismatch: 294=({},{}) 298=({},{})",
                get_from_memory::<u32>(ma + MAINT_CUR_TASK_BIT_294),
                get_from_memory::<u32>(mb + MAINT_CUR_TASK_BIT_294),
                get_from_memory::<u32>(ma + MAINT_PREV_TASK_BIT_298),
                get_from_memory::<u32>(mb + MAINT_PREV_TASK_BIT_298),
            ));
        }
    }

    // 3b. decide scenarios.
    #[derive(Clone, Copy)]
    enum DecideCase {
        SubTypeNonZero,
        ZeroAvailableTasks,
        EmptyTaskList,
        PriorityEarlyExit,
        StealFromFartherWorker,
        DoNotStealFromCloserWorker,
    }

    let cases = [
        ("sub_type_nonzero", DecideCase::SubTypeNonZero),
        ("zero_avail", DecideCase::ZeroAvailableTasks),
        ("empty_list", DecideCase::EmptyTaskList),
        ("priority_early_exit", DecideCase::PriorityEarlyExit),
        ("steal_from_farther", DecideCase::StealFromFartherWorker),
        ("no_steal_from_closer", DecideCase::DoNotStealFromCloserWorker),
    ];

    for (case_name, case) in cases {
        let run_pole = |hooked: bool| -> (Vec<String>, u32, u32, u8, u32, u32, u32, u32) {
            let mut maint_type = FakeObject::<class::AnyEntityType>::new();
            let mt_addr = maint_type.as_mut_ptr() as u32;
            save_to_memory(mt_addr, tables.type_vt());
            let mut type_bits_word = Box::new(0b1111u32);
            init_bitvec(
                mt_addr,
                MAINT_TYPE_BITS_BEGIN_200,
                MAINT_TYPE_BITS_BEGIN_BIT_204,
                MAINT_TYPE_BITS_END_208,
                MAINT_TYPE_BITS_END_BIT_20C,
                type_bits_word.as_mut() as *mut u32 as u32,
                4,
            );

            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            save_to_memory(m_addr, tables.entity_vt());
            save_to_memory(m_addr + ENTITY_TYPE_128, mt_addr);
            init_entity_pos(m_addr, 1, 1);
            save_to_memory(m_addr + MAINT_CUR_TASK_BIT_294, 77u32);
            save_to_memory(m_addr + MAINT_TASK_FAILED_2A4, 1u8);
            let mut worker_bits_word = Box::new(0b1111u32);
            init_bitvec(
                m_addr,
                MAINT_BITS_BEGIN_2A8,
                MAINT_BITS_BEGIN_BIT_2AC,
                MAINT_BITS_END_2B0,
                MAINT_BITS_END_BIT_2B4,
                worker_bits_word.as_mut() as *mut u32 as u32,
                4,
            );
            let avail: u16 = match case {
                DecideCase::ZeroAvailableTasks => 0,
                _ => 4,
            };
            save_to_memory(m_addr + MAINT_AVAILABLE_TASK_COUNT_2BC, avail);

            // Skip tile (tile (2, 1)) to exercise skip_tiles filtering.
            let skip_tiles = Box::new([world.tile_addr(2, 1)]);
            let st_begin = skip_tiles.as_ptr() as u32;
            save_to_memory(m_addr + STAFF_SKIP_TILES_BEGIN_27C, st_begin);
            save_to_memory(m_addr + STAFF_SKIP_TILES_END_280, st_begin + 4);
            save_to_memory(m_addr + STAFF_SKIP_TILES_CAP_284, st_begin + 4);

            // Other worker for stealing tests.
            let mut other = FakeObject::<class::AnyUnit>::new();
            let o_addr = other.as_mut_ptr() as u32;
            save_to_memory(o_addr, tables.entity_vt());
            save_to_memory(o_addr + ENTITY_TYPE_128, mt_addr);
            match case {
                DecideCase::StealFromFartherWorker => init_entity_pos(o_addr, 7, 7),
                _ => init_entity_pos(o_addr, 3, 2),
            }

            // Build tasks & circular list.
            let mut t_unknown = Box::new(FakeMaintTask { kind: 99, tile: world.tile_addr(1, 2), assigned_worker: 0, priority: 0, _pad: [0; 3] });
            let mut t_skipped = Box::new(FakeMaintTask { kind: 7, tile: world.tile_addr(2, 1), assigned_worker: 0, priority: 1, _pad: [0; 3] });
            let mut t_priority = Box::new(FakeMaintTask { kind: 16, tile: world.tile_addr(5, 5), assigned_worker: 0, priority: 1, _pad: [0; 3] });
            let mut t_closer = Box::new(FakeMaintTask { kind: 9, tile: world.tile_addr(1, 2), assigned_worker: 0, priority: 0, _pad: [0; 3] });
            let mut t_assigned = Box::new(FakeMaintTask {
                kind: 26,
                tile: world.tile_addr(3, 1),
                assigned_worker: o_addr,
                priority: 0,
                _pad: [0; 3],
            });
            save_to_memory(o_addr + MAINT_TASK_2C0, t_assigned.as_mut() as *mut FakeMaintTask as u32);

            let mut sentinel = Box::new(FakeListNode { next: 0, prev: 0, task: 0 });
            let s_addr = sentinel.as_mut() as *mut FakeListNode as u32;
            sentinel.next = s_addr;
            sentinel.prev = s_addr;

            let mut nodes: Vec<Box<FakeListNode>> = Vec::new();
            let task_ptrs: Vec<u32> = match case {
                DecideCase::EmptyTaskList => vec![],
                DecideCase::PriorityEarlyExit => vec![
                    t_unknown.as_mut() as *mut FakeMaintTask as u32,
                    t_skipped.as_mut() as *mut FakeMaintTask as u32,
                    t_priority.as_mut() as *mut FakeMaintTask as u32,
                    t_closer.as_mut() as *mut FakeMaintTask as u32,
                ],
                DecideCase::StealFromFartherWorker | DecideCase::DoNotStealFromCloserWorker => vec![
                    t_assigned.as_mut() as *mut FakeMaintTask as u32,
                ],
                _ => vec![t_closer.as_mut() as *mut FakeMaintTask as u32],
            };
            for tp in task_ptrs {
                let mut n = Box::new(FakeListNode { next: s_addr, prev: 0, task: tp });
                let n_addr = n.as_mut() as *mut FakeListNode as u32;
                let prev_tail = sentinel.prev;
                n.prev = prev_tail;
                save_to_memory(prev_tail, n_addr);
                sentinel.prev = n_addr;
                nodes.push(n);
            }

            let _list_guard = GlobalGuard::replace(RVA_MAINT_TASK_LIST, s_addr);
            let saved_seed = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);
            save_to_memory(base() + RVA_MSVC_RNG_SEED, 0x00ab_cdef);

            {
                let mut g = reset_fake();
                g.sub_type = if matches!(case, DecideCase::SubTypeNonZero) { 7 } else { 0 };
            }

            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);
            if hooked {
                unsafe { MAINT_DUTIES_DECIDE.hooked()(goal.as_ptr() as *const i32) };
            } else {
                unsafe { MAINT_DUTIES_DECIDE.vanilla()(goal.as_ptr() as *const i32) };
            }

            save_to_memory(base() + RVA_MSVC_RNG_SEED, saved_seed);

            // Normalize pointer-dependent fields to task index (1..=5 or 0).
            let tag_task = |ptr: u32| -> u32 {
                if ptr == 0 {
                    0
                } else if ptr == t_unknown.as_ref() as *const FakeMaintTask as u32 {
                    1
                } else if ptr == t_skipped.as_ref() as *const FakeMaintTask as u32 {
                    2
                } else if ptr == t_priority.as_ref() as *const FakeMaintTask as u32 {
                    3
                } else if ptr == t_closer.as_ref() as *const FakeMaintTask as u32 {
                    4
                } else if ptr == t_assigned.as_ref() as *const FakeMaintTask as u32 {
                    5
                } else {
                    0xff
                }
            };
            let tag_worker = |ptr: u32| -> u32 {
                if ptr == 0 {
                    0
                } else if ptr == m_addr {
                    1
                } else if ptr == o_addr {
                    2
                } else {
                    0xff
                }
            };

            let calls: Vec<String> = take_calls()
                .into_iter()
                .map(|c| c.replace(&format!("{o_addr:#x}"), "OTHER").replace(&format!("{m_addr:#x}"), "MAINT"))
                .collect();

            let res = (
                calls,
                get_from_memory::<u32>(m_addr + MAINT_CUR_TASK_BIT_294),
                get_from_memory::<u32>(m_addr + MAINT_PREV_TASK_BIT_298),
                get_from_memory::<u8>(m_addr + MAINT_TASK_FAILED_2A4),
                tag_task(get_from_memory::<u32>(m_addr + MAINT_TASK_2C0)),
                tag_task(get_from_memory::<u32>(o_addr + MAINT_TASK_2C0)),
                tag_worker(t_assigned.assigned_worker),
                tag_worker(t_priority.assigned_worker),
            );
            drop(nodes);
            res
        };

        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("decide::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    finish_test("ZTGOALMAINTDUTIES_LIVE", failures, failure_log)
}

// =====================================================================================================================
// 4. ZTGOALTRASHPILE_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoaltrashpile_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tables = FakeTables::new();
    let world = FakeWorld::new(6, 6);
    let _wm_guard = GlobalGuard::replace(RVA_GLOBAL_ZTWORLDMGR, world.world_mgr_addr());
    let _intercepts = InterceptGuard::install(true);

    // 4a. checkDone: reached, not reached + matching exists, not reached + no matching.
    for (case_name, goal_tile, matching) in [
        ("reached", world.tile_addr(2, 2), false),
        ("still_exists", world.tile_addr(4, 4), true),
        ("no_more_trash", world.tile_addr(4, 4), false),
    ] {
        let run_pole = |hooked: bool| -> Vec<String> {
            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            save_to_memory(m_addr, tables.entity_vt());
            init_entity_pos(m_addr, 2, 2);
            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            {
                let mut g = reset_fake();
                g.active_maint = m_addr;
                g.goal_tile = goal_tile;
                g.matching_entity_in_world = matching;
            }
            if hooked {
                unsafe { TRASH_PILE_CHECK_DONE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { TRASH_PILE_CHECK_DONE.vanilla()(goal.as_ptr()) };
            }
            take_calls()
                .into_iter()
                .map(|c| c.replace(&format!("{m_addr:#x}"), "MAINT"))
                .collect()
        };

        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("checkDone::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    // 4b. decide: already has tile, cached target tile + path ok, findClosestEntity + path ok, path fail, closest null.
    let mut fake_trash_ent = FakeObject::<class::BfEntity>::new();
    let trash_ent_addr = fake_trash_ent.as_mut_ptr() as u32;
    init_entity_pos(trash_ent_addr, 3, 4);

    for (case_name, goal_tile, target_tile, closest, path_ok, go_ok) in [
        ("already_has_tile", world.tile_addr(1, 1), 0, 0, false, false),
        ("cached_tile_ok", 0, world.tile_addr(3, 3), 0, true, true),
        ("find_closest_ok", 0, 0, trash_ent_addr, true, true),
        ("path_fail", 0, world.tile_addr(3, 3), 0, false, false),
        ("go_fail", 0, world.tile_addr(3, 3), 0, true, false),
        ("closest_none", 0, 0, 0, false, false),
    ] {
        let run_pole = |hooked: bool| -> (Vec<String>, u8, u32, u32) {
            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            save_to_memory(m_addr, tables.entity_vt());
            init_entity_pos(m_addr, 1, 1);
            save_to_memory(m_addr + MAINT_TARGET_TILE_234, target_tile);

            let mut task = Box::new(FakeMaintTask { kind: 7, tile: target_tile, assigned_worker: m_addr, priority: 0, _pad: [0; 3] });
            let t_addr = task.as_mut() as *mut FakeMaintTask as u32;
            save_to_memory(m_addr + MAINT_TASK_2C0, t_addr);

            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            {
                let mut g = reset_fake();
                g.active_maint = m_addr;
                g.goal_tile = goal_tile;
                g.closest_entity_result = closest;
                g.get_path_queue.push(path_ok);
                g.go_to_dest_sub_result = go_ok;
            }
            if hooked {
                unsafe { TRASH_PILE_DECIDE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { TRASH_PILE_DECIDE.vanilla()(goal.as_ptr()) };
            }

            let calls = take_calls()
                .into_iter()
                .map(|c| c.replace(&format!("{m_addr:#x}"), "MAINT"))
                .collect();
            let failed = get_from_memory::<u8>(m_addr + MAINT_TASK_FAILED_2A4);
            let task_cleared = u32::from(get_from_memory::<u32>(m_addr + MAINT_TASK_2C0) == 0);
            let assigned_cleared = u32::from(task.assigned_worker == 0);
            (calls, failed, task_cleared, assigned_cleared)
        };

        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("decide::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    // 4c. complete.
    {
        let mut maint = FakeObject::<class::ZtMaint>::new();
        let m_addr = maint.as_mut_ptr() as u32;
        save_to_memory(m_addr + MAINT_TARGET_TILE_234, world.tile_addr(2, 3));
        let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

        drop(reset_fake());
        unsafe { TRASH_PILE_COMPLETE.vanilla()(goal.as_ptr()) };
        let orig = take_calls();

        drop(reset_fake());
        unsafe { TRASH_PILE_COMPLETE.hooked()(goal.as_ptr()) };
        let hook = take_calls();

        if orig != hook {
            failures.push(format!("complete orig={orig:?} hook={hook:?}"));
        }
    }

    finish_test("ZTGOALTRASHPILE_LIVE", failures, failure_log)
}

// =====================================================================================================================
// 5. ZTGOALSWEEPTRASH_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalsweeptrash_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tables = FakeTables::new();
    let world = FakeWorld::new(5, 5);
    let _wm_guard = GlobalGuard::replace(RVA_GLOBAL_ZTWORLDMGR, world.world_mgr_addr());
    let _intercepts = InterceptGuard::install(false);

    // 5a. init: null goal tile, valid tile + setBS true, valid tile + setBS false.
    for (case_name, goal_tile, set_bs_ok) in [
        ("null_tile", 0, true),
        ("bs_ok", world.tile_addr(2, 2), true),
        ("bs_fail", world.tile_addr(2, 2), false),
    ] {
        let run_pole = |hooked: bool| -> (bool, Vec<String>, u8) {
            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            {
                let mut g = reset_fake();
                g.active_maint = m_addr;
                g.goal_tile = goal_tile;
                g.set_bs_result = set_bs_ok;
            }
            let r = if hooked {
                unsafe { SWEEP_TRASH_INIT.hooked()(goal.as_ptr()) }
            } else {
                unsafe { SWEEP_TRASH_INIT.vanilla()(goal.as_ptr()) }
            };
            (r, take_calls(), get_from_memory::<u8>(m_addr + MAINT_TASK_FAILED_2A4))
        };

        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("init::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    // 5b. checkDone: "bSweep" vs "bIdle".
    for (case_name, bs_name) in [("sweeping", "bSweep"), ("done", "bIdle")] {
        let run_pole = |hooked: bool| -> Vec<String> {
            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            let _bs = set_bs_string(m_addr, bs_name);
            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            drop(reset_fake());
            if hooked {
                unsafe { SWEEP_TRASH_CHECK_DONE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { SWEEP_TRASH_CHECK_DONE.vanilla()(goal.as_ptr()) };
            }
            clear_bs_string(m_addr);
            take_calls()
        };

        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("checkDone::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    // 5c. removeTrashFromGround + complete: null tile, 4-neighbor sweep, 8-neighbor sweep (type+0x1f4 > 0), no trash.
    let trash_type = unsafe { ZTUNITTYPE_GET_TRASH_TYPE.hooked()() } as u32;
    let other_type = trash_type.wrapping_add(0x100);

    for (case_name, goal_tile, sweep_all, place_trash) in [
        ("null_tile", 0, 0, false),
        ("four_neighbors", world.tile_addr(2, 2), 0, true),
        ("all_neighbors", world.tile_addr(2, 2), 1, true),
        ("no_trash", world.tile_addr(2, 2), 0, false),
    ] {
        let run_pole = |hooked: bool, call_complete: bool| -> (bool, Vec<String>, u8) {
            let mut maint_type = FakeObject::<class::AnyEntityType>::new();
            let mt_addr = maint_type.as_mut_ptr() as u32;
            save_to_memory(mt_addr, tables.type_vt());
            save_to_memory(mt_addr + MAINT_TYPE_SWEEP_ALL_1F4, sweep_all);

            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            save_to_memory(m_addr, tables.entity_vt());
            save_to_memory(m_addr + ENTITY_TYPE_128, mt_addr);

            let mut e_center = FakeObject::<class::BfEntity>::new();
            let mut e_ortho = FakeObject::<class::BfEntity>::new();
            let mut e_diag = FakeObject::<class::BfEntity>::new();
            let mut e_non_trash = FakeObject::<class::BfEntity>::new();
            let ec = e_center.as_mut_ptr() as u32;
            let eo = e_ortho.as_mut_ptr() as u32;
            let ed = e_diag.as_mut_ptr() as u32;
            let en = e_non_trash.as_mut_ptr() as u32;
            for (e, ty) in [(ec, trash_type), (eo, trash_type), (ed, trash_type), (en, other_type)] {
                save_to_memory(e, tables.entity_vt());
                save_to_memory(e + ENTITY_TYPE_128, ty);
            }

            // Clear all 4 entity slots on center/ortho/diag tiles first.
            for (tx, ty) in [(2, 2), (2, 1), (1, 1)] {
                let ta = world.tile_addr(tx, ty);
                for off in [0x4u32, 0x8, 0xc, 0x10] {
                    save_to_memory(ta + off, 0u32);
                }
            }
            if place_trash {
                save_to_memory(world.tile_addr(2, 2) + 0x4, ec);
                save_to_memory(world.tile_addr(2, 2) + 0x8, en);
                save_to_memory(world.tile_addr(2, 1) + 0xc, eo);
                save_to_memory(world.tile_addr(1, 1) + 0x10, ed);
            } else {
                save_to_memory(world.tile_addr(2, 2) + 0x8, en);
            }

            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            {
                let mut g = reset_fake();
                g.active_maint = m_addr;
                g.goal_tile = goal_tile;
                g.cast_pairs.push((mt_addr, base() + RVA_TAG_ZTMAINT));
            }

            let ret = if call_complete {
                if hooked {
                    unsafe { SWEEP_TRASH_COMPLETE.hooked()(goal.as_ptr()) };
                } else {
                    unsafe { SWEEP_TRASH_COMPLETE.vanilla()(goal.as_ptr()) };
                }
                true
            } else if hooked {
                unsafe { SWEEP_TRASH_REMOVE_TRASH_FROM_GROUND.hooked()(goal.as_ptr()) }
            } else {
                unsafe { SWEEP_TRASH_REMOVE_TRASH_FROM_GROUND.vanilla()(goal.as_ptr()) }
            };

            let calls = take_calls()
                .into_iter()
                .map(|c| {
                    c.replace(&format!("{ec:#x}"), "CENTER")
                        .replace(&format!("{eo:#x}"), "ORTHO")
                        .replace(&format!("{ed:#x}"), "DIAG")
                        .replace(&format!("{en:#x}"), "OTHER")
                })
                .collect();
            (ret, calls, get_from_memory::<u8>(m_addr + MAINT_TASK_FAILED_2A4))
        };

        let orig = run_pole(false, false);
        let hook = run_pole(true, false);
        if orig != hook {
            failures.push(format!("removeTrashFromGround::{case_name} orig={orig:?} hook={hook:?}"));
        }

        let c_orig = run_pole(false, true);
        let c_hook = run_pole(true, true);
        if c_orig != c_hook {
            failures.push(format!("complete::{case_name} orig={c_orig:?} hook={c_hook:?}"));
        }
    }

    finish_test("ZTGOALSWEEPTRASH_LIVE", failures, failure_log)
}

// =====================================================================================================================
// 6. ZTGOALEMPTYTRASH_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalemptytrash_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tables = FakeTables::new();
    let world = FakeWorld::new(5, 5);
    let _wm_guard = GlobalGuard::replace(RVA_GLOBAL_ZTWORLDMGR, world.world_mgr_addr());
    let _intercepts = InterceptGuard::install(false);

    // 6a. init: null tile, empty can (trashInTile == 0), same tile (no faceTowardTarget), adjacent tile (calls faceTowardTarget).
    for (case_name, goal_tile, maint_xy, can_trash) in [
        ("null_tile", 0, (2, 2), 0u32),
        ("no_trash_in_tile", world.tile_addr(2, 2), (2, 2), 0u32),
        ("same_tile_has_trash", world.tile_addr(2, 2), (2, 2), 5u32),
        ("diff_tile_has_trash", world.tile_addr(2, 2), (2, 1), 5u32),
    ] {
        let run_pole = |hooked: bool| -> (bool, Vec<String>, u8) {
            let mut bld_type = FakeObject::<class::AnyEntityType>::new();
            bld_type[0] = tables.type_vt();
            let mut bld = FakeObject::<class::ZtBuilding>::new();
            let b_addr = bld.as_mut_ptr() as u32;
            save_to_memory(b_addr, tables.entity_vt());
            save_to_memory(b_addr + ENTITY_TYPE_128, bld_type.as_ptr() as u32);
            save_to_memory(b_addr + BUILDING_TRASH_19C, can_trash);

            let ta = world.tile_addr(2, 2);
            for off in [0x4u32, 0x8, 0xc, 0x10] {
                save_to_memory(ta + off, 0u32);
            }
            save_to_memory(ta + 0x4, b_addr);

            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            save_to_memory(m_addr, tables.entity_vt());
            init_entity_pos(m_addr, maint_xy.0, maint_xy.1);

            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            {
                let mut g = reset_fake();
                g.active_maint = m_addr;
                g.goal_tile = goal_tile;
                g.cast_pairs.push((bld_type.as_ptr() as u32, base() + RVA_TAG_ZTBUILDING));
            }
            let r = if hooked {
                unsafe { EMPTY_TRASH_INIT.hooked()(goal.as_ptr()) }
            } else {
                unsafe { EMPTY_TRASH_INIT.vanilla()(goal.as_ptr()) }
            };
            (r, take_calls(), get_from_memory::<u8>(m_addr + MAINT_TASK_FAILED_2A4))
        };

        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("init::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    // 6b. checkDone: "bEmpty" vs "bIdle".
    for (case_name, bs_name) in [("emptying", "bEmpty"), ("done", "bIdle")] {
        let run_pole = |hooked: bool| -> Vec<String> {
            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            let _bs = set_bs_string(m_addr, bs_name);
            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            drop(reset_fake());
            if hooked {
                unsafe { EMPTY_TRASH_CHECK_DONE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { EMPTY_TRASH_CHECK_DONE.vanilla()(goal.as_ptr()) };
            }
            clear_bs_string(m_addr);
            take_calls()
        };

        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("checkDone::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    // 6c. removeTrashFromCan + complete.
    for (case_name, goal_tile, b1_trash, b2_trash) in [
        ("null_tile", 0, 0u32, 0u32),
        ("mixed_cans", world.tile_addr(2, 2), 12u32, 0u32),
        ("two_full_cans", world.tile_addr(2, 2), 4u32, 9u32),
        ("empty_cans", world.tile_addr(2, 2), 0u32, 0u32),
    ] {
        let run_pole = |hooked: bool, call_complete: bool| -> (bool, Vec<String>, u32, u32, u8) {
            let mut bld_type = FakeObject::<class::AnyEntityType>::new();
            bld_type[0] = tables.type_vt();
            let mut non_bld_type = FakeObject::<class::AnyEntityType>::new();
            non_bld_type[0] = tables.type_vt();

            let mut b1 = FakeObject::<class::ZtBuilding>::new();
            let mut b2 = FakeObject::<class::ZtBuilding>::new();
            let mut nb = FakeObject::<class::BfEntity>::new();
            let b1_addr = b1.as_mut_ptr() as u32;
            let b2_addr = b2.as_mut_ptr() as u32;
            let nb_addr = nb.as_mut_ptr() as u32;
            save_to_memory(b1_addr + ENTITY_TYPE_128, bld_type.as_ptr() as u32);
            save_to_memory(b2_addr + ENTITY_TYPE_128, bld_type.as_ptr() as u32);
            save_to_memory(nb_addr + ENTITY_TYPE_128, non_bld_type.as_ptr() as u32);
            save_to_memory(b1_addr + BUILDING_TRASH_19C, b1_trash);
            save_to_memory(b2_addr + BUILDING_TRASH_19C, b2_trash);
            save_to_memory(nb_addr + BUILDING_TRASH_19C, 77u32);

            let ta = world.tile_addr(2, 2);
            save_to_memory(ta + 0x4, b1_addr);
            save_to_memory(ta + 0x8, nb_addr);
            save_to_memory(ta + 0xc, b2_addr);
            save_to_memory(ta + 0x10, 0u32);

            let mut maint = FakeObject::<class::ZtMaint>::new();
            let m_addr = maint.as_mut_ptr() as u32;
            let goal = make_goal_buf(tables.goal_vt(), m_addr, m_addr);

            {
                let mut g = reset_fake();
                g.active_maint = m_addr;
                g.goal_tile = goal_tile;
                g.active_buildings.push(b1_addr);
                g.active_buildings.push(b2_addr);
                g.cast_pairs.push((bld_type.as_ptr() as u32, base() + RVA_TAG_ZTBUILDING));
            }

            let ret = if call_complete {
                if hooked {
                    unsafe { EMPTY_TRASH_COMPLETE.hooked()(goal.as_ptr()) };
                } else {
                    unsafe { EMPTY_TRASH_COMPLETE.vanilla()(goal.as_ptr()) };
                }
                true
            } else if hooked {
                unsafe { EMPTY_TRASH_REMOVE_TRASH_FROM_CAN.hooked()(goal.as_ptr()) }
            } else {
                unsafe { EMPTY_TRASH_REMOVE_TRASH_FROM_CAN.vanilla()(goal.as_ptr()) }
            };

            let calls = take_calls()
                .into_iter()
                .map(|c| {
                    c.replace(&format!("{b1_addr:#x}"), "B1")
                        .replace(&format!("{b2_addr:#x}"), "B2")
                })
                .collect();
            (
                ret,
                calls,
                get_from_memory::<u32>(b1_addr + BUILDING_TRASH_19C),
                get_from_memory::<u32>(b2_addr + BUILDING_TRASH_19C),
                get_from_memory::<u8>(m_addr + MAINT_TASK_FAILED_2A4),
            )
        };

        let orig = run_pole(false, false);
        let hook = run_pole(true, false);
        if orig != hook {
            failures.push(format!("removeTrashFromCan::{case_name} orig={orig:?} hook={hook:?}"));
        }

        // Vanilla `complete` calls `trashInTile(null)` and faults; the port defines that case as "no trash left".
        if goal_tile == 0 {
            continue;
        }
        let c_orig = run_pole(false, true);
        let c_hook = run_pole(true, true);
        if c_orig != c_hook {
            failures.push(format!("complete::{case_name} orig={c_orig:?} hook={c_hook:?}"));
        }
    }

    finish_test("ZTGOALEMPTYTRASH_LIVE", failures, failure_log)
}
