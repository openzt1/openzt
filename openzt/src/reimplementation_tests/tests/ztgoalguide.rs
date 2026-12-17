//! Live reimplementation-comparison tests for `ztgoalguide.rs`
//! (`ZTGoalGuideVA`, `ZTGoalGuideDuties`).
//!
//! Runs the real vanilla bodies (`live_support::real_*`) and the Rust port (`GuideVAGoal`, `GuideDutiesGoal`)
//! against identical standalone fixtures with recording vtables, fake map tiles, and test intercepts,
//! comparing return values, call logs, and memory state across all 10 entries.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::standalone::OPERATOR_NEW;

use crate::{
    bfentity::set_bs_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztgoalguide::{
        goal_offsets, live_support, GuideDutiesGoal, GuideVAGoal, GUIDE_DUTIES_GOAL_TYPE, GUIDE_DUTIES_VTABLE_RVA,
        GUIDE_GOAL_SIZE, GUIDE_VA_VTABLE_RVA,
    },
    ztguide::live_support::intercept as ztguide_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_RNG_STATE: u32 = 0x0023_8060;
const RVA_TAG_ZTGUIDE: u32 = 0x0023_8770;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const GUIDE_VTABLE_SLOTS: usize = 0x314 / 4;

const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_POS: u32 = 0x114;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_FLAG_20C: u32 = 0x20c;
const GUIDE_GUEST_LIST_HEAD_294: u32 = 0x294;
const GUIDE_RELEASED_NEARBY_2A0: u32 = 0x2a0;

const VA_TILES_BEGIN_40: u32 = 0x40;
const VA_TILES_END_44: u32 = 0x44;
const HABITAT_NAME_154: u32 = 0x154;

const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal_addr: u32) -> Vec<u32> {
    (0..GUIDE_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal_addr + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    neediest_va_result: u32,
    neediest_va_habitat_out: u32,
    get_path_result: bool,
    go_to_dest_moving_result: bool,
    set_bs_result: bool,
    active_guide: u32,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    goal_tile: 0,
    neediest_va_result: 0,
    neediest_va_habitat_out: 0,
    get_path_result: false,
    go_to_dest_moving_result: false,
    set_bs_result: false,
    active_guide: 0,
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.goal_tile = 0;
    g.neediest_va_result = 0;
    g.neediest_va_habitat_out = 0;
    g.get_path_result = false;
    g.go_to_dest_moving_result = false;
    g.set_bs_result = false;
    g.active_guide = 0;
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

unsafe extern "thiscall" fn stub_goal_reset(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("reset({goal_id:#x},{target_id},{tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_set_done(_this: u32, done: u8) {
    FAKE.lock().unwrap().calls.push(format!("setDone({done})"));
}

unsafe extern "thiscall" fn stub_goal_set_goal_tile(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("setGoalTile({tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_clear_target(_this: u32) {
    FAKE.lock().unwrap().calls.push("clearTarget".into());
}

unsafe extern "thiscall" fn stub_goal_get_goal_tile(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn stub_guide_clear_goal_174(_this: u32) {
    FAKE.lock().unwrap().calls.push("clearGoal_174".into());
}

unsafe extern "thiscall" fn stub_guide_set_goal_tile_2d8(_this: u32, tile: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit_setGoalTile({tile:#x},{flag})"));
}

unsafe extern "thiscall" fn stub_guide_fallback_310(_this: u32) {
    FAKE.lock().unwrap().calls.push("guide_fallback_310".into());
}

// ---- Test intercepts ------------------------------------------------------------------------------------------------

fn intercept_release_guests(guide: u32, percent: i32) -> bool {
    let mut g = FAKE.lock().unwrap();
    if guide != g.active_guide {
        return false;
    }
    g.calls.push(format!("releaseGuests({percent})"));
    true
}

fn intercept_trigger_nearby_guests(guide: u32) -> bool {
    let mut g = FAKE.lock().unwrap();
    if guide != g.active_guide {
        return false;
    }
    g.calls.push("triggerNearbyGuests".into());
    true
}

fn intercept_get_neediest_va(guide: u32, out_hab_ptr: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if guide != g.active_guide {
        return None;
    }
    let hab = g.neediest_va_habitat_out;
    let va = g.neediest_va_result;
    if out_hab_ptr != 0 {
        save_to_memory(out_hab_ptr, hab);
    }
    g.calls.push(format!("getNeediestVA()->({va:#x},hab={hab:#x})"));
    Some(va)
}

fn intercept_get_path_to_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guide {
        return None;
    }
    let res = g.get_path_result;
    g.calls.push(format!("getPathTile({tile:#x},{flag})={res}"));
    Some(res)
}

fn intercept_go_to_dest_moving(unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guide {
        return None;
    }
    let res = g.go_to_dest_moving_result;
    g.calls.push(format!("goToDest({run},{force})={res}"));
    Some(res)
}

fn intercept_set_bs(this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if this != g.active_guide {
        return None;
    }
    let bytes = vanilla_string::range_bytes(begin, end);
    let name = String::from_utf8_lossy(&bytes).into_owned();
    let res = g.set_bs_result;
    g.calls.push(format!("setBSNew({name},{call_flag},{force},{clear_mode})={res}"));
    Some(res)
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *ztguide_intercept::RELEASE_GUESTS.lock().unwrap() = Some(intercept_release_guests);
        *ztguide_intercept::TRIGGER_NEARBY_GUESTS.lock().unwrap() = Some(intercept_trigger_nearby_guests);
        *ztguide_intercept::GET_NEEDIEST_VA.lock().unwrap() = Some(intercept_get_neediest_va);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(intercept_get_path_to_tile);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(intercept_go_to_dest_moving);
        *set_bs_override::HOOK.lock().unwrap() = Some(intercept_set_bs);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *ztguide_intercept::RELEASE_GUESTS.lock().unwrap() = None;
        *ztguide_intercept::TRIGGER_NEARBY_GUESTS.lock().unwrap() = None;
        *ztguide_intercept::GET_NEEDIEST_VA.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

// ---- Standalone fixtures --------------------------------------------------------------------------------------------

struct FakeWorldMap {
    world_buf: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    tiles: Box<[u8; 4 * 4 * TILE_STRIDE]>,
    saved_world_ptr: u32,
}

impl FakeWorldMap {
    fn new() -> Self {
        let mut world_buf = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let mut tiles = Box::new([0u8; 4 * 4 * TILE_STRIDE]);
        for x in 0..4usize {
            for y in 0..4usize {
                let off = (x * 4 + y) * TILE_STRIDE;
                let tile_addr = tiles.as_mut_ptr() as u32 + off as u32;
                save_to_memory(tile_addr + 0x34, x as i32);
                save_to_memory(tile_addr + 0x38, y as i32);
                save_to_memory(tile_addr + 0x3c, 0i32);
            }
        }
        let world_addr = world_buf.as_mut_ptr() as u32;
        let map_addr = world_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, 4u32);
        save_to_memory(map_addr + MAP_HEIGHT, 4u32);
        save_to_memory(map_addr + MAP_TILES, tiles.as_ptr() as u32);
        let cell = base() + RVA_GLOBAL_ZTWORLDMGR;
        let saved_world_ptr = get_from_memory::<u32>(cell);
        save_to_memory(cell, world_addr);
        Self { world_buf, tiles, saved_world_ptr }
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((x * 4 + y) * TILE_STRIDE) as u32
    }
}

impl Drop for FakeWorldMap {
    fn drop(&mut self) {
        let _ = &self.world_buf;
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, self.saved_world_ptr);
    }
}

struct GuideFixture {
    goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    guide_vtable: Box<[u32; GUIDE_VTABLE_SLOTS]>,
    goal_buf: Box<[u32; GUIDE_GOAL_SIZE as usize / 4]>,
    type_buf: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    guide_buf: Box<[u32; 0x2c0 / 4]>,
    list_head: Box<[u32; 3]>,
    list_nodes: Vec<Box<[u32; 3]>>,
}

impl GuideFixture {
    fn new() -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x2c / 4] = stub_goal_reset as *const () as usize as u32;
        goal_vtable[0x48 / 4] = stub_goal_set_done as *const () as usize as u32;
        goal_vtable[0x4c / 4] = stub_goal_set_goal_tile as *const () as usize as u32;
        goal_vtable[0x60 / 4] = stub_goal_clear_target as *const () as usize as u32;
        goal_vtable[0x6c / 4] = stub_goal_get_goal_tile as *const () as usize as u32;

        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = stub_type_is_cast_class as *const () as usize as u32;

        let mut guide_vtable = Box::new([0u32; GUIDE_VTABLE_SLOTS]);
        guide_vtable[0x174 / 4] = stub_guide_clear_goal_174 as *const () as usize as u32;
        guide_vtable[0x2d8 / 4] = stub_guide_set_goal_tile_2d8 as *const () as usize as u32;
        guide_vtable[0x310 / 4] = stub_guide_fallback_310 as *const () as usize as u32;

        let mut goal_buf = Box::new([0u32; GUIDE_GOAL_SIZE as usize / 4]);
        let mut type_buf = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        let mut guide_buf = Box::new([0u32; 0x2c0 / 4]);
        let mut list_head = Box::new([0u32; 3]);

        let head_addr = list_head.as_mut_ptr() as u32;
        list_head[0] = head_addr;
        list_head[1] = head_addr;

        type_buf[0] = type_vtable.as_ptr() as u32;
        guide_buf[0] = guide_vtable.as_ptr() as u32;
        let guide_addr = guide_buf.as_mut_ptr() as u32;
        save_to_memory(guide_addr + ENTITY_TYPE, type_buf.as_ptr() as u32);
        save_to_memory(guide_addr + GUIDE_GUEST_LIST_HEAD_294, head_addr);

        let goal_addr = goal_buf.as_mut_ptr() as u32;
        goal_buf[0] = goal_vtable.as_ptr() as u32;
        save_to_memory(goal_addr + goal_offsets::UNIT, guide_addr);
        save_to_memory(goal_addr + goal_offsets::GUIDE, guide_addr);

        Self {
            goal_vtable,
            type_vtable,
            guide_vtable,
            goal_buf,
            type_buf,
            guide_buf,
            list_head,
            list_nodes: Vec::new(),
        }
    }

    fn goal_addr(&self) -> u32 {
        self.goal_buf.as_ptr() as u32
    }

    fn guide_addr(&self) -> u32 {
        self.guide_buf.as_ptr() as u32
    }

    fn type_addr(&self) -> u32 {
        self.type_buf.as_ptr() as u32
    }

    fn set_pos(&mut self, x: i32, y: i32) {
        save_to_memory(self.guide_addr() + ENTITY_POS, x);
        save_to_memory(self.guide_addr() + ENTITY_POS + 4, y);
        save_to_memory(self.guide_addr() + ENTITY_POS + 8, 0i32);
    }

    fn set_guest_list_len(&mut self, count: usize) {
        self.list_nodes.clear();
        let head = self.list_head.as_mut_ptr() as u32;
        if count == 0 {
            self.list_head[0] = head;
            self.list_head[1] = head;
            return;
        }
        for i in 0..count {
            let mut node = Box::new([0u32; 3]);
            node[2] = (i + 1) as u32;
            self.list_nodes.push(node);
        }
        for i in 0..count {
            let prev = if i == 0 { head } else { self.list_nodes[i - 1].as_ptr() as u32 };
            let next = if i + 1 == count { head } else { self.list_nodes[i + 1].as_ptr() as u32 };
            self.list_nodes[i][0] = next;
            self.list_nodes[i][1] = prev;
        }
        self.list_head[0] = self.list_nodes[0].as_ptr() as u32;
        self.list_head[1] = self.list_nodes[count - 1].as_ptr() as u32;
    }

    fn set_bs_name(&mut self, name: &VanillaString) {
        let words = name.words();
        save_to_memory(self.guide_addr() + ENTITY_BS_NAME, words[0]);
        save_to_memory(self.guide_addr() + ENTITY_BS_NAME + 4, words[1]);
        save_to_memory(self.guide_addr() + ENTITY_BS_NAME + 8, words[2]);
    }
}

struct RngRestore(u32);

impl RngRestore {
    fn save_and_pin(seed: u32) -> Self {
        let addr = base() + RVA_RNG_STATE;
        let saved = get_from_memory::<u32>(addr);
        save_to_memory(addr, seed);
        Self(saved)
    }

    fn pin(seed: u32) {
        save_to_memory(base() + RVA_RNG_STATE, seed);
    }

    fn current() -> u32 {
        get_from_memory::<u32>(base() + RVA_RNG_STATE)
    }
}

impl Drop for RngRestore {
    fn drop(&mut self) {
        save_to_memory(base() + RVA_RNG_STATE, self.0);
    }
}

// ---- Test 1: Detours enabled ----------------------------------------------------------------------------------------

pub fn run_ztgoalguide_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 10 {
        failures.push(format!("expected 10 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test("ZTGOALGUIDE_DETOURS_ENABLED", failures, failure_log)
}

// ---- Test 2: Lifecycle (constructors, destructors, getType) ---------------------------------------------------------

pub fn run_ztgoalguide_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let guide_tag = base() + RVA_TAG_ZTGUIDE;
    let bfgoal_vtable = base() + BFGOAL_VTABLE_RVA;

    for (label, is_duties, vtable_rva, goal_id) in [
        ("GuideVA", false, GUIDE_VA_VTABLE_RVA, 0x76),
        ("GuideDuties", true, GUIDE_DUTIES_VTABLE_RVA, GUIDE_DUTIES_GOAL_TYPE),
    ] {
        for (case, use_unit, matches_tag) in [("matching", true, true), ("mismatch", true, false), ("null", false, false)] {
            let fx = GuideFixture::new();
            {
                let mut g = reset_fake();
                if matches_tag {
                    g.cast_pairs.push((fx.type_addr(), guide_tag));
                }
            }
            let unit_arg = if use_unit { fx.guide_addr() } else { 0 };

            let mut real_buf = Box::new([0xaa55_aa55u32; GUIDE_GOAL_SIZE as usize / 4]);
            let mut port_buf = Box::new([0xaa55_aa55u32; GUIDE_GOAL_SIZE as usize / 4]);
            let r_addr = real_buf.as_mut_ptr() as u32;
            let p_addr = port_buf.as_mut_ptr() as u32;

            let (r_ret, p_ret) = if is_duties {
                (
                    live_support::real_guide_duties_construct(r_addr, unit_arg, goal_id),
                    GuideDutiesGoal::construct(p_addr, unit_arg, goal_id),
                )
            } else {
                (
                    live_support::real_guide_va_construct(r_addr, unit_arg, goal_id),
                    GuideVAGoal::construct(p_addr, unit_arg, goal_id),
                )
            };
            if r_ret != r_addr || p_ret != p_addr {
                failures.push(format!("{label}::{case} ctor return mismatch"));
            }
            if goal_words(r_addr) != goal_words(p_addr) {
                failures.push(format!("{label}::{case} ctor bytes mismatch: {:?} vs {:?}", goal_words(r_addr), goal_words(p_addr)));
            }
            if get_from_memory::<u32>(p_addr) != base() + vtable_rva {
                failures.push(format!("{label}::{case} vtable mismatch"));
            }

            if is_duties {
                let r_ty = live_support::real_guide_duties_get_type(r_addr);
                let p_ty = GuideDutiesGoal(p_addr).get_type();
                if r_ty != p_ty || p_ty != GUIDE_DUTIES_GOAL_TYPE {
                    failures.push(format!("{label}::{case} getType mismatch: {r_ty} vs {p_ty}"));
                }
            }

            // flags = 0 (in-place destructor)
            let (r_d0, p_d0) = if is_duties {
                (live_support::real_guide_duties_destruct(r_addr, 0), GuideDutiesGoal::destruct(p_addr, 0))
            } else {
                (live_support::real_guide_va_destruct(r_addr, 0), GuideVAGoal::destruct(p_addr, 0))
            };
            if r_d0 != r_addr || p_d0 != p_addr {
                failures.push(format!("{label}::{case} dtor(0) return mismatch"));
            }
            if get_from_memory::<u32>(r_addr) != bfgoal_vtable || get_from_memory::<u32>(p_addr) != bfgoal_vtable {
                failures.push(format!("{label}::{case} dtor(0) did not restore BFGoal vtable"));
            }
        }

        // flags = 1 (scalar-deleting destructor on vanilla operator_new memory)
        let r_mem = unsafe { OPERATOR_NEW.original()(GUIDE_GOAL_SIZE) } as u32;
        let p_mem = unsafe { OPERATOR_NEW.original()(GUIDE_GOAL_SIZE) } as u32;
        drop(reset_fake());
        if is_duties {
            live_support::real_guide_duties_construct(r_mem, 0, goal_id);
            GuideDutiesGoal::construct(p_mem, 0, goal_id);
            let r_d1 = live_support::real_guide_duties_destruct(r_mem, 1);
            let p_d1 = GuideDutiesGoal::destruct(p_mem, 1);
            if r_d1 != r_mem || p_d1 != p_mem {
                failures.push(format!("{label} dtor(1) return mismatch"));
            }
        } else {
            live_support::real_guide_va_construct(r_mem, 0, goal_id);
            GuideVAGoal::construct(p_mem, 0, goal_id);
            let r_d1 = live_support::real_guide_va_destruct(r_mem, 1);
            let p_d1 = GuideVAGoal::destruct(p_mem, 1);
            if r_d1 != r_mem || p_d1 != p_mem {
                failures.push(format!("{label} dtor(1) return mismatch"));
            }
        }
    }

    finish_test("ZTGOALGUIDE_LIFECYCLE_LIVE", failures, failure_log)
}

// ---- Test 3: ZTGoalGuideVA::checkDone / decide / complete -----------------------------------------------------------

pub fn run_ztgoalguideva_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _guard = InterceptGuard::install();
    let map = FakeWorldMap::new();
    let _rng = RngRestore::save_and_pin(0x1234_5678);

    // 1) checkDone across (flag_2a0, flag_20c, tile_match)
    for (case, flag_2a0, flag_20c, match_tile) in [
        ("trigger_and_done", 0u8, 1u8, true),
        ("already_released_not_done", 1u8, 1u8, false),
        ("flag_20c_zero_done", 0u8, 0u8, true),
    ] {
        let mut r = GuideFixture::new();
        let mut p = GuideFixture::new();
        r.set_pos(96, 96); // tile (1, 1)
        p.set_pos(96, 96);
        save_to_memory(r.guide_addr() + GUIDE_RELEASED_NEARBY_2A0, flag_2a0);
        save_to_memory(p.guide_addr() + GUIDE_RELEASED_NEARBY_2A0, flag_2a0);
        save_to_memory(r.guide_addr() + UNIT_FLAG_20C, flag_20c);
        save_to_memory(p.guide_addr() + UNIT_FLAG_20C, flag_20c);
        let goal_tile = if match_tile { map.tile_addr(1, 1) } else { map.tile_addr(2, 2) };

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.active_guide = r.guide_addr();
        }
        live_support::real_guide_va_check_done(r.goal_addr());
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.active_guide = p.guide_addr();
        }
        GuideVAGoal(p.goal_addr()).check_done();
        let p_calls = take_calls();

        let r_2a0 = get_from_memory::<u8>(r.guide_addr() + GUIDE_RELEASED_NEARBY_2A0);
        let p_2a0 = get_from_memory::<u8>(p.guide_addr() + GUIDE_RELEASED_NEARBY_2A0);
        if r_calls != p_calls || r_2a0 != p_2a0 {
            failures.push(format!("checkDone::{case} mismatch: calls {r_calls:?} vs {p_calls:?}, 2a0 {r_2a0} vs {p_2a0}"));
        }
    }

    // 2) decide across all branches
    let va_tiles = Box::new([map.tile_addr(0, 1), map.tile_addr(1, 2), map.tile_addr(2, 3)]);
    let mut va_buf = Box::new([0u32; vanilla::ZT_VIEWING_AREA / 4]);
    let va_addr = va_buf.as_mut_ptr() as u32;
    save_to_memory(va_addr + VA_TILES_BEGIN_40, va_tiles.as_ptr() as u32);
    save_to_memory(va_addr + VA_TILES_END_44, va_tiles.as_ptr() as u32 + 12);

    let hab_name = VanillaString::new("Savannah");
    let mut hab_buf = Box::new([0u32; vanilla::ZT_HABITAT / 4]);
    let hab_addr = hab_buf.as_mut_ptr() as u32;
    let hab_words = hab_name.words();
    save_to_memory(hab_addr + HABITAT_NAME_154, hab_words[0]);
    save_to_memory(hab_addr + HABITAT_NAME_154 + 4, hab_words[1]);
    save_to_memory(hab_addr + HABITAT_NAME_154 + 8, hab_words[2]);

    for (case, goal_tile, va_ptr, out_hab, get_path, go_dest) in [
        ("already_has_tile", map.tile_addr(1, 1), 0, 0, false, false),
        ("no_va", 0, 0, 0, false, false),
        ("path_fail", 0, va_addr, 0, false, false),
        ("go_dest_fail", 0, va_addr, 0, true, false),
        ("success_no_hab", 0, va_addr, 0, true, true),
        ("success_with_hab", 0, va_addr, hab_addr, true, true),
    ] {
        let r = GuideFixture::new();
        let p = GuideFixture::new();

        RngRestore::pin(0x0bad_f00d);
        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.neediest_va_result = va_ptr;
            g.neediest_va_habitat_out = out_hab;
            g.get_path_result = get_path;
            g.go_to_dest_moving_result = go_dest;
            g.active_guide = r.guide_addr();
        }
        live_support::real_guide_va_decide(r.goal_addr());
        let r_calls = take_calls();
        let r_rng = RngRestore::current();

        RngRestore::pin(0x0bad_f00d);
        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.neediest_va_result = va_ptr;
            g.neediest_va_habitat_out = out_hab;
            g.get_path_result = get_path;
            g.go_to_dest_moving_result = go_dest;
            g.active_guide = p.guide_addr();
        }
        GuideVAGoal(p.goal_addr()).decide();
        let p_calls = take_calls();
        let p_rng = RngRestore::current();

        if r_calls != p_calls || r_rng != p_rng {
            failures.push(format!("decide::{case} mismatch: calls {r_calls:?} vs {p_calls:?}, rng {r_rng:#x} vs {p_rng:#x}"));
        }
    }

    // 3) complete: empty guest list vs non-empty guest list
    for (case, guest_count) in [("empty_list", 0usize), ("two_guests", 2usize)] {
        let mut r = GuideFixture::new();
        let mut p = GuideFixture::new();
        r.set_guest_list_len(guest_count);
        p.set_guest_list_len(guest_count);

        {
            let mut g = reset_fake();
            g.active_guide = r.guide_addr();
        }
        live_support::real_guide_va_complete(r.goal_addr());
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.active_guide = p.guide_addr();
        }
        GuideVAGoal(p.goal_addr()).complete();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("complete::{case} mismatch: {r_calls:?} vs {p_calls:?}"));
        }
    }

    finish_test("ZTGOALGUIDEVA_LIVE", failures, failure_log)
}

// ---- Test 4: ZTGoalGuideDuties::init / checkDone --------------------------------------------------------------------

pub fn run_ztgoalguideduties_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _guard = InterceptGuard::install();
    let _map = FakeWorldMap::new();

    // 1) init: setBSNew false vs true
    for (case, bs_ok) in [("bs_fail", false), ("bs_ok", true)] {
        let mut r = GuideFixture::new();
        let mut p = GuideFixture::new();
        r.set_pos(96, 160); // tile (1, 2)
        p.set_pos(96, 160);

        {
            let mut g = reset_fake();
            g.set_bs_result = bs_ok;
            g.active_guide = r.guide_addr();
        }
        let r_ret = live_support::real_guide_duties_init(r.goal_addr());
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.set_bs_result = bs_ok;
            g.active_guide = p.guide_addr();
        }
        let p_ret = GuideDutiesGoal(p.goal_addr()).init();
        let p_calls = take_calls();

        if r_ret != p_ret || r_calls != p_calls {
            failures.push(format!("init::{case} mismatch: ret {r_ret} vs {p_ret}, calls {r_calls:?} vs {p_calls:?}"));
        }
    }

    // 2) checkDone: bSpeak vs bIdle vs empty
    for (case, bs_str) in [("speaking", "bSpeak"), ("idle", "bIdle"), ("empty", "")] {
        let mut r = GuideFixture::new();
        let mut p = GuideFixture::new();
        let s = VanillaString::new(bs_str);
        r.set_bs_name(&s);
        p.set_bs_name(&s);

        drop(reset_fake());
        live_support::real_guide_duties_check_done(r.goal_addr());
        let r_calls = take_calls();

        drop(reset_fake());
        GuideDutiesGoal(p.goal_addr()).check_done();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("checkDone::{case} mismatch: {r_calls:?} vs {p_calls:?}"));
        }
    }

    finish_test("ZTGOALGUIDEDUTIES_LIVE", failures, failure_log)
}
