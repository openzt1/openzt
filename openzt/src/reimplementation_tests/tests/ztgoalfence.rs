//! Live reimplementation-comparison tests for `ztgoalfence.rs` (`ZTGoalGoToFence`, `ZTGoalFixFence`).
//!
//! The real vanilla bodies (`.vanilla()`) and the Rust port (`.hooked()`) run against identical fixtures: goal buffers
//! with a recording vtable, a standalone `ZTMaint` worker (real constructor, real type, vtable copied with slot `0x2d8`
//! recording) and the live zoo's own fences, tiles and map. Pathing, task completion and `setBSNew` are intercepted so
//! each pole sees the same answers; fence wear is set per case and restored afterwards.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::{ffi::c_void, sync::Mutex};

use retour::GenericDetour;

use openzt_detour::generated::{
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    ztmaint::GET_FENCE_LIST,
    ztgoalfixfence::{
        CHECK_DONE as FIX_FENCE_CHECK_DONE, COMPLETE as FIX_FENCE_COMPLETE, CONSTRUCTOR as FIX_FENCE_CONSTRUCTOR,
        FIX_FENCE as FIX_FENCE_FIX_FENCE, GET_TYPE as FIX_FENCE_GET_TYPE, INIT as FIX_FENCE_INIT,
        IS_FENCE_TO_FIX as FIX_FENCE_IS_FENCE_TO_FIX,
    },
    ztgoalgotofence::{
        CHECK_DONE as GO_TO_FENCE_CHECK_DONE, COMPLETE as GO_TO_FENCE_COMPLETE, CONSTRUCTOR as GO_TO_FENCE_CONSTRUCTOR,
        DECIDE as GO_TO_FENCE_DECIDE, FIND_FENCE_TO_FIX as GO_TO_FENCE_FIND_FENCE_TO_FIX,
        GET_TYPE as GO_TO_FENCE_GET_TYPE,
    },
};

use crate::{
    bfentity::set_bs_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::{get_module_base, globals},
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::VanillaString,
    ztgoalfence::{
        live_support, FENCE_GOAL_SIZE, FIX_FENCE_GOAL_TYPE, FIX_FENCE_VTABLE_RVA, GO_TO_FENCE_GOAL_TYPE,
        GO_TO_FENCE_VTABLE_RVA,
    },
    ztgoalmaint::goal_offsets,
    ztmaint::{live_support as ztmaint_live_support, live_support::intercept as ztmaint_intercept, ZTMaint},
};

const RVA_TAG_ZTMAINT: u32 = 0x0023_8780;
const RVA_TAG_ZTFENCE: u32 = 0x0023_8660;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const WORKER_VTABLE_SLOTS: usize = 204;

const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_POS_X_114: u32 = 0x114;
const ENTITY_POS_Y_118: u32 = 0x118;
const ENTITY_TYPE_128: u32 = 0x128;
const MAINT_DIRECTION_12C: u32 = 0x12c;
const MAINT_TARGET_TILE_234: u32 = 0x234;
const STAFF_SKIP_TILES_BEGIN_27C: u32 = 0x27c;
const STAFF_SKIP_TILES_END_280: u32 = 0x280;
const MAINT_STATE_298: u32 = 0x298;
const MAINT_TASK_FAILED_2A4: u32 = 0x2a4;
const MAINT_TASK_2C0: u32 = 0x2c0;
const MAINT_TYPE_REPAIR_WIDE_1F8: u32 = 0x1f8;

const EDGE_SLOTS: u32 = 0x14;
/// Words of a fence entity compared and restored around a repair (covers `+0x150..+0x178`, up to the end of `ZTFence`,
/// including the wear dwords at `+0x15c`/`+0x160`, broken flag at `+0x164`, and deterioration interval/timer at `+0x168`/`+0x16c`).
const FENCE_STATE_FIRST: u32 = 0x150;
const FENCE_STATE_WORDS: u32 = 10;
const _: () = assert!((FENCE_STATE_FIRST + FENCE_STATE_WORDS * 4) as usize <= crate::reimplementation_tests::vanilla_sizes::ZT_FENCE);
const WEAR_DWORDS: [u32; 2] = [0x15c, 0x160];
const FENCE_URGENT_164: u32 = 0x164;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal_addr: u32) -> Vec<u32> {
    (0..FENCE_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal_addr + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    active_maint: u32,
    get_path_result: bool,
    go_to_dest_sub_result: bool,
    set_bs_result: bool,
    targeted: Vec<u32>,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    goal_tile: 0,
    active_maint: 0,
    get_path_result: true,
    go_to_dest_sub_result: true,
    set_bs_result: true,
    targeted: Vec::new(),
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.goal_tile = 0;
    g.active_maint = 0;
    g.get_path_result = true;
    g.go_to_dest_sub_result = true;
    g.set_bs_result = true;
    g.targeted.clear();
    g
}

/// The fences `ZTMaint::getFenceList` reports. The real function walks a global set of fences that need attention, which
/// is empty in a freshly loaded zoo.
static FENCE_LIST: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Stand-in for `ZTMaint::getFenceList`: a vector `{begin, end, capacity}` from vanilla's pool allocator, capacity
/// rounded to whole 8-byte pool blocks so the caller's pool deallocation returns it to the right size class.
unsafe extern "cdecl" fn stub_get_fence_list(out: *const c_void) -> *const c_void {
    let fences = FENCE_LIST.lock().unwrap().clone();
    let count = fences.len() as u32;
    let capacity_words = (count + 1) & !1;
    let begin = if capacity_words == 0 { 0 } else { (unsafe { POOLALLOC_ALLOCATE.original()(capacity_words * 4) }) as u32 };
    for (i, fence) in fences.iter().enumerate() {
        save_to_memory(begin + i as u32 * 4, *fence);
    }
    save_to_memory(out as u32, begin);
    save_to_memory(out as u32 + 4, begin + count * 4);
    save_to_memory(out as u32 + 8, begin + capacity_words * 4);
    out
}

struct FenceListStub {
    _detour: GenericDetour<unsafe extern "cdecl" fn(*const c_void) -> *const c_void>,
}

impl FenceListStub {
    fn install(fences: Vec<u32>) -> Self {
        *FENCE_LIST.lock().unwrap() = fences;
        let detour = unsafe {
            GenericDetour::new(
                GET_FENCE_LIST.hooked(),
                stub_get_fence_list as unsafe extern "cdecl" fn(*const c_void) -> *const c_void,
            )
        }
        .unwrap();
        unsafe { detour.enable().unwrap() };
        Self { _detour: detour }
    }
}

impl Drop for FenceListStub {
    fn drop(&mut self) {
        FENCE_LIST.lock().unwrap().clear();
    }
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Recording vtable stubs -----------------------------------------------------------------------------------------

unsafe extern "thiscall" fn stub_type_is_cast_class(this: u32, tag: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().cast_pairs.contains(&(this, tag)))
}

unsafe extern "thiscall" fn stub_goal_reset_sub_34(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("resetSub({goal_id:#x},{target_id},{tile:#x})"));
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

unsafe extern "thiscall" fn stub_unit_set_goal_tile_2d8(_this: u32, tile: u32, sub_goal: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit_setGoalTile({tile:#x},{sub_goal})"));
}

// ---- Intercepts ------------------------------------------------------------------------------------------------------

fn intercept_get_path_to_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_maint {
        return None;
    }
    let res = g.get_path_result;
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

fn intercept_is_targeted(maint: u32, tile: u32) -> Option<bool> {
    let g = FAKE.lock().unwrap();
    if maint != g.active_maint {
        return None;
    }
    Some(g.targeted.contains(&tile))
}

fn intercept_set_bs(this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if this != g.active_maint {
        return None;
    }
    let len = end.saturating_sub(begin) as usize;
    let name = if begin != 0 && len < 64 {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(begin as *const u8, len) }).into_owned()
    } else {
        String::new()
    };
    let res = g.set_bs_result;
    g.calls.push(format!("setBSNew({name},{call_flag},{force},{clear_mode})={res}"));
    Some(res)
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(intercept_get_path_to_tile);
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = Some(intercept_go_to_dest_sub);
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = Some(intercept_finish_task);
        *ztmaint_intercept::IS_TARGETED.lock().unwrap() = Some(intercept_is_targeted);
        *set_bs_override::HOOK.lock().unwrap() = Some(intercept_set_bs);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = None;
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = None;
        *ztmaint_intercept::IS_TARGETED.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

// ---- Fixtures ----------------------------------------------------------------------------------------------------------

struct FakeTables {
    goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
}

impl FakeTables {
    fn new() -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x34 / 4] = stub_goal_reset_sub_34 as *const () as u32;
        goal_vtable[0x48 / 4] = stub_goal_set_done_48 as *const () as u32;
        goal_vtable[0x5c / 4] = stub_goal_clear_5c as *const () as u32;
        goal_vtable[0x6c / 4] = stub_goal_get_goal_tile_6c as *const () as u32;
        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = stub_type_is_cast_class as *const () as u32;
        Self { goal_vtable, type_vtable }
    }

    fn goal_vt(&self) -> u32 {
        self.goal_vtable.as_ptr() as u32
    }

    fn type_vt(&self) -> u32 {
        self.type_vtable.as_ptr() as u32
    }
}

fn make_goal_buf(vt: u32, unit: u32, maint: u32) -> Box<[u32; 6]> {
    let mut buf = Box::new([0u32; 6]);
    buf[0] = vt;
    buf[1] = unit;
    buf[5] = maint;
    buf
}

/// A standalone worker (real constructor) whose vtable copy records `setGoalTile` (slot `0x2d8`). The real vtable is put
/// back before the real destructor runs.
struct Worker {
    worker: ZTMaint,
    real_vtable: u32,
    _vtable_copy: Box<[u32; WORKER_VTABLE_SLOTS]>,
    maint_type: u32,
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
        copy[0x2d8 / 4] = stub_unit_set_goal_tile_2d8 as *const () as u32;
        save_to_memory(worker.0, copy.as_ptr() as u32);
        Self { worker, real_vtable, _vtable_copy: copy, maint_type, task: Box::new([0; 4]) }
    }

    fn addr(&self) -> u32 {
        self.worker.0
    }

    fn place(&self, tile_x: u32, tile_y: u32) {
        save_to_memory(self.addr() + ENTITY_POS_X_114, (tile_x * 64 + 32) as i32);
        save_to_memory(self.addr() + ENTITY_POS_Y_118, (tile_y * 64 + 32) as i32);
    }

    /// Gives the worker a task node whose `+0xc` byte is `priority`, assigned to the worker.
    fn assign_task(&mut self, priority: u8) {
        *self.task = [0; 4];
        save_to_memory(self.task.as_ptr() as u32 + 8, self.addr());
        save_to_memory(self.task.as_ptr() as u32 + 0xc, priority);
        save_to_memory(self.addr() + MAINT_TASK_2C0, self.task.as_ptr() as u32);
    }

    fn observe(&self) -> Vec<u32> {
        let skip_len = get_from_memory::<u32>(self.addr() + STAFF_SKIP_TILES_END_280)
            .wrapping_sub(get_from_memory::<u32>(self.addr() + STAFF_SKIP_TILES_BEGIN_27C));
        let task_ptr = get_from_memory::<u32>(self.addr() + MAINT_TASK_2C0);
        // Each pole has its own worker, so an assignment to the worker itself is recorded as 1, not as its address.
        let assigned = get_from_memory::<u32>(self.task.as_ptr() as u32 + 8);
        let assigned = if assigned == self.addr() { 1 } else { assigned };
        vec![
            get_from_memory::<u32>(self.addr() + MAINT_DIRECTION_12C),
            get_from_memory::<u32>(self.addr() + MAINT_TARGET_TILE_234),
            u32::from(get_from_memory::<u8>(self.addr() + MAINT_TASK_FAILED_2A4)),
            skip_len,
            u32::from(task_ptr != 0),
            assigned,
        ]
    }

    fn goal(&self, tables: &FakeTables) -> Box<[u32; 6]> {
        make_goal_buf(tables.goal_vt(), self.addr(), self.addr())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        save_to_memory(self.addr() + MAINT_TASK_2C0, 0u32);
        save_to_memory(self.addr(), self.real_vtable);
        let _ = self.maint_type;
        ztmaint_live_support::destroy_standalone_maint(self.worker);
    }
}

fn is_fence(entity: u32) -> bool {
    entity != 0 && unsafe { crate::ztmegatilemgr::entity_type_matches(entity, RVA_TAG_ZTFENCE) }
}

/// Up to `limit` distinct live fences spread apart, with the tile each was found on.
fn live_fences(limit: usize) -> Vec<(u32, (u32, u32))> {
    let world = globals().ztworldmgr();
    let mut fences: Vec<(u32, (u32, u32))> = Vec::new();
    'search: for y in 3..world.map_y_size.min(200).saturating_sub(3) {
        for x in 3..world.map_x_size.min(200).saturating_sub(3) {
            let tile = world.get_tile_ptr(x, y);
            for slot in 0..4 {
                let fence: u32 = get_from_memory(tile + EDGE_SLOTS + slot * 4);
                if is_fence(fence)
                    && !fences.iter().any(|&(f, _)| f == fence)
                    && fences.iter().all(|&(_, (fx, fy))| fx.abs_diff(x) > 4 || fy.abs_diff(y) > 4)
                {
                    fences.push((fence, (x, y)));
                    if fences.len() >= limit {
                        break 'search;
                    }
                }
            }
        }
    }
    fences
}

/// Every fence within `radius` tiles of `(x, y)` with the words `fixFence` can change.
fn fence_region(x: u32, y: u32, radius: u32) -> Vec<(u32, Vec<u32>)> {
    let world = globals().ztworldmgr();
    let mut out: Vec<(u32, Vec<u32>)> = Vec::new();
    for ty in y.saturating_sub(radius)..=(y + radius).min(world.map_y_size - 1) {
        for tx in x.saturating_sub(radius)..=(x + radius).min(world.map_x_size - 1) {
            let tile = world.get_tile_ptr(tx, ty);
            for slot in 0..4 {
                let fence: u32 = get_from_memory(tile + EDGE_SLOTS + slot * 4);
                if is_fence(fence) && !out.iter().any(|(f, _)| *f == fence) {
                    let words = (0..FENCE_STATE_WORDS).map(|i| get_from_memory::<u32>(fence + FENCE_STATE_FIRST + i * 4)).collect();
                    out.push((fence, words));
                }
            }
        }
    }
    out
}

fn restore_region(region: &[(u32, Vec<u32>)]) {
    for (fence, words) in region {
        for (i, word) in words.iter().enumerate() {
            save_to_memory(*fence + FENCE_STATE_FIRST + i as u32 * 4, *word);
        }
    }
}

fn current_region(region: &[(u32, Vec<u32>)]) -> Vec<(u32, Vec<u32>)> {
    region
        .iter()
        .map(|(fence, _)| {
            (*fence, (0..FENCE_STATE_WORDS).map(|i| get_from_memory::<u32>(*fence + FENCE_STATE_FIRST + i * 4)).collect())
        })
        .collect()
}

/// `region` with the two dwords `setHealthy` fills from the game's random number generator zeroed.
fn masked(region: &[(u32, Vec<u32>)]) -> Vec<(u32, Vec<u32>)> {
    region
        .iter()
        .map(|(fence, words)| {
            let mut words = words.clone();
            for offset in [0x168u32, 0x16c] {
                words[((offset - FENCE_STATE_FIRST) / 4) as usize] = 0;
            }
            (*fence, words)
        })
        .collect()
}

fn set_wear(fence: u32, wear: i32) {
    for offset in WEAR_DWORDS {
        save_to_memory(fence + offset, wear);
    }
}

/// Wear/urgency settings applied to one fence for a case.
const FENCE_SETTINGS: [(i32, u8); 4] = [(-1000, 0), (0, 1), (150, 0), (5000, 1)];

fn run_logged<R>(worker: &Worker, goal_tile: u32, f: impl FnOnce() -> R) -> (R, Vec<String>) {
    {
        let mut g = reset_fake();
        g.active_maint = worker.addr();
        g.goal_tile = goal_tile;
    }
    let result = f();
    (result, take_calls())
}

// =====================================================================================================================
// ZTGOALFENCE_DETOURS_ENABLED
// =====================================================================================================================

pub(crate) fn run_ztgoalfence_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 15 {
        failures.push(format!("expected 15 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour {name} not enabled"));
        }
    }
    finish_test("ZTGOALFENCE_DETOURS_ENABLED", failures, failure_log)
}

// =====================================================================================================================
// ZTGOALFENCE_LIFECYCLE_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalfence_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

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
    let classes: [(&str, u32, i32, CtorFn, CtorFn, DtorFn, DtorFn, GetTypeFn, GetTypeFn); 2] = [
        (
            "ZTGoalGoToFence",
            GO_TO_FENCE_VTABLE_RVA,
            GO_TO_FENCE_GOAL_TYPE,
            |t, u, id| unsafe { GO_TO_FENCE_CONSTRUCTOR.vanilla()(t as *const u32, u as *const u32, id) as u32 },
            |t, u, id| unsafe { GO_TO_FENCE_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            |t, f| unsafe { live_support::call_go_to_fence_destructor_original(t, f) },
            |t, f| unsafe { live_support::call_go_to_fence_destructor_hooked(t, f) },
            |t| unsafe { GO_TO_FENCE_GET_TYPE.vanilla()(t as *const u32) },
            |t| unsafe { GO_TO_FENCE_GET_TYPE.hooked()(t as *const u32) },
        ),
        (
            "ZTGoalFixFence",
            FIX_FENCE_VTABLE_RVA,
            FIX_FENCE_GOAL_TYPE,
            |t, u, id| unsafe { FIX_FENCE_CONSTRUCTOR.vanilla()(t as *const u32, u as *const u32, id) as u32 },
            |t, u, id| unsafe { FIX_FENCE_CONSTRUCTOR.hooked()(t as *const u32, u as *const u32, id) as u32 },
            |t, f| unsafe { live_support::call_fix_fence_destructor_original(t, f) },
            |t, f| unsafe { live_support::call_fix_fence_destructor_hooked(t, f) },
            |t| unsafe { FIX_FENCE_GET_TYPE.vanilla()(t as *const u32) },
            |t| unsafe { FIX_FENCE_GET_TYPE.hooked()(t as *const u32) },
        ),
    ];

    for (name, vtable_rva, expected_type, ctor_orig, ctor_hook, dtor_orig, dtor_hook, gt_orig, gt_hook) in classes {
        for (case_name, unit_ptr, expected_maint) in
            [("maint_unit", maint_u, maint_u), ("other_unit", other_u, 0u32), ("null_unit", 0u32, 0u32)]
        {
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

        let p_orig = unsafe { OPERATOR_NEW.hooked()(FENCE_GOAL_SIZE) } as u32;
        let p_hook = unsafe { OPERATOR_NEW.hooked()(FENCE_GOAL_SIZE) } as u32;
        unsafe { ctor_orig(p_orig, maint_u, expected_type) };
        unsafe { ctor_hook(p_hook, maint_u, expected_type) };
        let r_orig = unsafe { dtor_orig(p_orig, 1) };
        let r_hook = unsafe { dtor_hook(p_hook, 1) };
        if r_orig != p_orig || r_hook != p_hook {
            failures.push(format!("{name} dtor(1) ret mismatch"));
        }
    }

    finish_test("ZTGOALFENCE_LIFECYCLE_LIVE", failures, failure_log)
}

// =====================================================================================================================
// ZTGOALGOTOFENCE_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalgotofence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALGOTOFENCE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = ztmaint_live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let fences = live_fences(5);
    if fences.is_empty() {
        failures.push("the live zoo holds no fence".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let world = globals().ztworldmgr();
    let tables = FakeTables::new();
    let _intercepts = InterceptGuard::install();
    let saved_fences: Vec<(u32, Vec<u32>)> =
        fences.iter().flat_map(|&(_, (x, y))| fence_region(x, y, 1)).collect();
    let _fence_list = FenceListStub::install(fences.iter().map(|&(fence, _)| fence).collect());

    // checkDone / complete over a recording goal.
    for (case_name, worker_xy, goal_tile) in [
        ("at_goal", (5u32, 5u32), world.get_tile_ptr(5, 5)),
        ("away_from_goal", (5, 5), world.get_tile_ptr(6, 5)),
        ("null_goal", (5, 5), 0),
    ] {
        let run_pole = |hooked: bool| -> Vec<String> {
            let worker = Worker::new(maint_type);
            worker.place(worker_xy.0, worker_xy.1);
            save_to_memory(worker.addr() + MAINT_TARGET_TILE_234, world.get_tile_ptr(7, 7));
            let goal = worker.goal(&tables);
            let (_, calls) = run_logged(&worker, goal_tile, || unsafe {
                if hooked {
                    GO_TO_FENCE_CHECK_DONE.hooked()(goal.as_ptr());
                    GO_TO_FENCE_COMPLETE.hooked()(goal.as_ptr());
                } else {
                    GO_TO_FENCE_CHECK_DONE.vanilla()(goal.as_ptr());
                    GO_TO_FENCE_COMPLETE.vanilla()(goal.as_ptr());
                }
            });
            calls
        };
        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("checkDone+complete::{case_name} orig={orig:?} hook={hook:?}"));
        }
        if !orig.iter().any(|c| c.starts_with("resetSub(0x11,0,")) {
            failures.push(format!("checkDone+complete::{case_name} did not hand over to FixFence: {orig:?}"));
        }
    }

    // findFenceToFix over fence tiles and map corners, every worker state, path answer, targeting, and fence wear.
    let mut found_any = false;
    let mut sample = String::new();
    let mut urgent_seen = [false, false];
    let corner = (world.map_x_size - 2, world.map_y_size - 2);
    for (index, &(fence, (fx, fy))) in fences.iter().enumerate() {
        for (wear, urgent_flag) in FENCE_SETTINGS {
            let saved: Vec<u32> = WEAR_DWORDS.iter().map(|&o| get_from_memory::<u32>(fence + o)).collect();
            let saved_urgent = get_from_memory::<u8>(fence + FENCE_URGENT_164);
            set_wear(fence, wear);
            save_to_memory(fence + FENCE_URGENT_164, urgent_flag);
            for from in [(fx, fy), (fx + 1, fy), corner, (1, 1)] {
                for state in [0i32, 2, 3] {
                    for path_ok in [true, false] {
                        for target_nearest in [false, true] {
                            let own_tile = unsafe {
                                openzt_detour::generated::bfentity::GET_TILE.hooked()(fence as *const u32)
                            } as u32;
                            let run_pole = |hooked: bool| {
                                let worker = Worker::new(maint_type);
                                worker.place(5, 5);
                                save_to_memory(worker.addr() + MAINT_STATE_298, state);
                                let from_tile = world.get_tile_ptr(from.0, from.1);
                                let mut urgent: u8 = 0x5a;
                                let (result, calls) = run_logged(&worker, 0, || {
                                    {
                                        let mut g = FAKE.lock().unwrap();
                                        g.get_path_result = path_ok;
                                        if target_nearest {
                                            g.targeted.push(own_tile);
                                        }
                                    }
                                    unsafe {
                                        if hooked {
                                            GO_TO_FENCE_FIND_FENCE_TO_FIX.hooked()(
                                                worker.goal(&tables).as_ptr(),
                                                from_tile as *const u32,
                                                &mut urgent as *mut u8 as *const bool,
                                            )
                                        } else {
                                            GO_TO_FENCE_FIND_FENCE_TO_FIX.vanilla()(
                                                worker.goal(&tables).as_ptr(),
                                                from_tile as *const u32,
                                                &mut urgent as *mut u8 as *const bool,
                                            )
                                        }
                                    }
                                });
                                (result as u32, urgent, calls, worker.observe())
                            };
                            let orig = run_pole(false);
                            let hook = run_pole(true);
                            if orig != hook {
                                failures.push(format!(
                                    "findFenceToFix fence#{index} wear {wear} urgent {urgent_flag} from {from:?} state {state} path {path_ok} targeted {target_nearest}: orig={orig:?} hook={hook:?}"
                                ));
                            }
                            found_any |= orig.0 != 0;
                            if index == 0 && wear == -1000 && state == 0 && path_ok && !target_nearest && from == (fx, fy) {
                                sample = format!("{orig:?}");
                            }
                            if orig.0 != 0 && orig.1 <= 1 {
                                urgent_seen[orig.1 as usize] = true;
                            }
                        }
                    }
                }
            }
            for (&o, &v) in WEAR_DWORDS.iter().zip(&saved) {
                save_to_memory(fence + o, v);
            }
            save_to_memory(fence + FENCE_URGENT_164, saved_urgent);
        }
    }
    if !found_any {
        failures.push(format!("findFenceToFix never found a tile (sample {sample})"));
    }
    if !(urgent_seen[0] && urgent_seen[1]) {
        failures.push(format!("findFenceToFix did not report both urgent values: {urgent_seen:?}"));
    }

    // decide: a worker with no target searching on its own, and a worker with the target tile set to a fence tile, a
    // neighbour of one, and a tile with no fence.
    let empty_tile = world.get_tile_ptr(world.map_x_size - 3, world.map_y_size - 3);
    for &(fence, (fx, fy)) in &fences {
        let fence_tile = unsafe { openzt_detour::generated::bfentity::GET_TILE.hooked()(fence as *const u32) } as u32;
        let targets = [
            ("no_target", 0u32),
            ("fence_tile", fence_tile),
            ("neighbour_tile", world.get_tile_ptr(fx + 1, fy)),
            ("empty_tile", empty_tile),
        ];
        for (target_name, target) in targets {
            for (path_ok, go_ok, priority) in [(true, true, 0u8), (true, false, 1), (false, true, 1)] {
                for goal_tile in [0u32, fence_tile] {
                    for task in [false, true] {
                        let run_pole = |hooked: bool| {
                            let mut worker = Worker::new(maint_type);
                            worker.place(fx, fy);
                            save_to_memory(worker.addr() + MAINT_TARGET_TILE_234, target);
                            if task {
                                worker.assign_task(priority);
                            }
                            let goal = worker.goal(&tables);
                            let (_, calls) = run_logged(&worker, goal_tile, || {
                                {
                                    let mut g = FAKE.lock().unwrap();
                                    g.get_path_result = path_ok;
                                    g.go_to_dest_sub_result = go_ok;
                                }
                                unsafe {
                                    if hooked {
                                        GO_TO_FENCE_DECIDE.hooked()(goal.as_ptr());
                                    } else {
                                        GO_TO_FENCE_DECIDE.vanilla()(goal.as_ptr());
                                    }
                                }
                            });
                            (calls, worker.observe())
                        };
                        let orig = run_pole(false);
                        let hook = run_pole(true);
                        if orig != hook {
                            failures.push(format!(
                                "decide target {target_name} path {path_ok} goToDest {go_ok} task {task} goal_tile {goal_tile:#x}: orig={orig:?} hook={hook:?}"
                            ));
                        }
                    }
                }
            }
        }
    }

    restore_region(&saved_fences);
    finish_test(test_name, failures, failure_log)
}

// =====================================================================================================================
// ZTGOALFIXFENCE_LIVE
// =====================================================================================================================

pub(crate) fn run_ztgoalfixfence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALFIXFENCE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = ztmaint_live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let fences = live_fences(6);
    if fences.is_empty() {
        failures.push("the live zoo holds no fence".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let world = globals().ztworldmgr();
    let tables = FakeTables::new();
    let _intercepts = InterceptGuard::install();

    // checkDone: "bFix" vs anything else.
    for (case_name, bs_name) in [("fixing", "bFix"), ("done", "bIdle"), ("prefix", "bFixing"), ("empty", "")] {
        let run_pole = |hooked: bool| -> Vec<String> {
            let worker = Worker::new(maint_type);
            let bs = VanillaString::new(bs_name);
            let ptr = bs.as_ptr() as u32;
            let saved: Vec<u32> = (0..3).map(|i| get_from_memory::<u32>(worker.addr() + ENTITY_BS_NAME_54 + i * 4)).collect();
            for i in 0..3 {
                save_to_memory(worker.addr() + ENTITY_BS_NAME_54 + i * 4, get_from_memory::<u32>(ptr + i * 4));
            }
            let goal = worker.goal(&tables);
            let (_, calls) = run_logged(&worker, 0, || unsafe {
                if hooked {
                    FIX_FENCE_CHECK_DONE.hooked()(goal.as_ptr())
                } else {
                    FIX_FENCE_CHECK_DONE.vanilla()(goal.as_ptr())
                }
            });
            for (i, word) in saved.into_iter().enumerate() {
                save_to_memory(worker.addr() + ENTITY_BS_NAME_54 + i as u32 * 4, word);
            }
            calls
        };
        let orig = run_pole(false);
        let hook = run_pole(true);
        if orig != hook {
            failures.push(format!("checkDone::{case_name} orig={orig:?} hook={hook:?}"));
        }
    }

    let saved_wide: i32 = get_from_memory(maint_type + MAINT_TYPE_REPAIR_WIDE_1F8);
    let mut fixed_any = false;
    let mut found_direction = false;
    for (index, &(fence, (fx, fy))) in fences.iter().enumerate() {
        let region = fence_region(fx, fy, 3);
        let saved_region = region.clone();
        let fence_tile = world.get_tile_ptr(fx, fy);
        let tiles = [
            ("fence_tile", fence_tile),
            ("east", world.get_tile_ptr(fx + 1, fy)),
            ("south", world.get_tile_ptr(fx, fy + 1)),
            ("west", world.get_tile_ptr(fx - 1, fy)),
            ("north", world.get_tile_ptr(fx, fy - 1)),
            ("diagonal", world.get_tile_ptr(fx + 1, fy + 1)),
            ("far", world.get_tile_ptr(world.map_x_size - 3, world.map_y_size - 3)),
            ("null", 0u32),
        ];
        for (wear, urgent_flag) in [FENCE_SETTINGS[0], FENCE_SETTINGS[2]] {
            for (tile_name, tile) in tiles {
                let case = format!("fence#{index} wear {wear} tile {tile_name}");
                set_wear(fence, wear);
                save_to_memory(fence + FENCE_URGENT_164, urgent_flag);
                let prepared = current_region(&region);

                // isFenceToFix
                let run_pole = |hooked: bool| {
                    let worker = Worker::new(maint_type);
                    let goal = worker.goal(&tables);
                    let (direction, calls) = run_logged(&worker, tile, || unsafe {
                        if tile == 0 {
                            return 0xffff_ffffu32;
                        }
                        if hooked {
                            FIX_FENCE_IS_FENCE_TO_FIX.hooked()(goal.as_ptr(), tile as *const u32)
                        } else {
                            FIX_FENCE_IS_FENCE_TO_FIX.vanilla()(goal.as_ptr(), tile as *const u32)
                        }
                    });
                    (direction, calls)
                };
                let orig = run_pole(false);
                let hook = run_pole(true);
                if orig != hook {
                    failures.push(format!("isFenceToFix {case}: orig={orig:?} hook={hook:?}"));
                }
                found_direction |= orig.0 != 0xffff_ffff;

                // init
                for set_bs in [true, false] {
                    for task in [false, true] {
                        let run_pole = |hooked: bool| {
                            let mut worker = Worker::new(maint_type);
                            if task {
                                worker.assign_task(0);
                            }
                            let goal = worker.goal(&tables);
                            let (result, calls) = run_logged(&worker, tile, || {
                                FAKE.lock().unwrap().set_bs_result = set_bs;
                                unsafe {
                                    if hooked {
                                        FIX_FENCE_INIT.hooked()(goal.as_ptr())
                                    } else {
                                        FIX_FENCE_INIT.vanilla()(goal.as_ptr())
                                    }
                                }
                            });
                            (result, calls, worker.observe())
                        };
                        let orig = run_pole(false);
                        let hook = run_pole(true);
                        if orig != hook {
                            failures.push(format!("init {case} setBS {set_bs} task {task}: orig={orig:?} hook={hook:?}"));
                        }
                    }
                }

                // fixFence and complete, with and without the wide repair.
                for wide in [0i32, 1] {
                    save_to_memory(maint_type + MAINT_TYPE_REPAIR_WIDE_1F8, wide);
                    for (what, hooked_run) in [("fixFence", 0u8), ("complete", 1u8)] {
                        let run_pole = |hooked: bool| {
                            restore_region(&prepared);
                            let worker = Worker::new(maint_type);
                            let goal = worker.goal(&tables);
                            let (result, calls) = run_logged(&worker, tile, || unsafe {
                                match (hooked_run, hooked) {
                                    (0, true) => u32::from(FIX_FENCE_FIX_FENCE.hooked()(goal.as_ptr())),
                                    (0, false) => u32::from(FIX_FENCE_FIX_FENCE.vanilla()(goal.as_ptr())),
                                    (_, true) => {
                                        FIX_FENCE_COMPLETE.hooked()(goal.as_ptr());
                                        2
                                    }
                                    (_, false) => {
                                        FIX_FENCE_COMPLETE.vanilla()(goal.as_ptr());
                                        2
                                    }
                                }
                            });
                            (result, calls, masked(&current_region(&region)))
                        };
                        if tile == 0 && hooked_run == 1 {
                            continue;
                        }
                        let orig = run_pole(false);
                        let hook = run_pole(true);
                        if orig != hook {
                            let mut diff = String::new();
                            for ((fa, wa), (_, wb)) in orig.2.iter().zip(&hook.2) {
                                for (i, (x, y)) in wa.iter().zip(wb).enumerate() {
                                    if x != y {
                                        diff.push_str(&format!("[{fa:#x}+{:#x}: {x:#x} vs {y:#x}] ", FENCE_STATE_FIRST + i as u32 * 4));
                                    }
                                }
                            }
                            failures.push(format!("{what} {case} wide {wide}: ret {}/{} calls {}  diff {diff}", orig.0, hook.0, orig.1 == hook.1));
                        }
                        fixed_any |= orig.2 != masked(&prepared);
                    }
                }
                save_to_memory(maint_type + MAINT_TYPE_REPAIR_WIDE_1F8, saved_wide);
                restore_region(&saved_region);
            }
        }
    }
    save_to_memory(maint_type + MAINT_TYPE_REPAIR_WIDE_1F8, saved_wide);
    if !found_direction {
        failures.push("isFenceToFix never found a direction".to_string());
    }
    if !fixed_any {
        failures.push("fixFence never changed a fence".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

