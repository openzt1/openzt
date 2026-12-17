//! Live reimplementation-comparison tests for `ztgoalguest.rs`
//! (`ZTGoalGuestHabitat`, `ZTGoalGuestVA`, `ZTGoalLeave`).
//!
//! Runs the real vanilla bodies (`live_support::real_*`) and the Rust port (`GuestHabitatGoal`, `GuestVAGoal`,
//! `LeaveGoal`) against identical standalone fixtures with recording vtables, fake map tiles, and test intercepts,
//! comparing return values, call logs, and memory state across all 19 entries.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::standalone::OPERATOR_NEW;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string,
    ztaimgr::live_support::intercept as ztaimgr_intercept,
    ztgoalguest::{
        goal_offsets, live_support, GuestHabitatGoal, GuestVAGoal, LeaveGoal, GUEST_GOAL_SIZE,
        GUEST_HABITAT_GOAL_TYPE, GUEST_HABITAT_VTABLE_RVA, GUEST_VA_GOAL_TYPE, GUEST_VA_VTABLE_RVA,
        GUIDE_DUTIES_GOAL_TYPE, LEAVE_GOAL_TYPE, LEAVE_VTABLE_RVA,
    },
    ztguest::live_support::intercept as ztguest_intercept,
    zthabitatmgr::hooks_zthabitatmgr::GET_ZOO_ENTRANCE_TILE_OVERRIDE,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_RNG_STATE: u32 = 0x0023_8060;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_TAG_ZTGUIDE: u32 = 0x0023_8770;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;
const RVA_RUN_DEFAULT: u32 = 0x0023_94b0;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const WORLDMGR_VTABLE_SLOTS: usize = 0x30 / 4;
const GUEST_VTABLE_SLOTS: usize = 0x250 / 4;

const ENTITY_POS: u32 = 0x114;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_REMOVED_132: u32 = 0x132;
const UNIT_GOAL_ID_170: u32 = 0x170;
const UNIT_GOAL_DONE_1A8: u32 = 0x1a8;
const UNIT_DEST_POS_1DC: u32 = 0x1dc;
const UNIT_FLAG_20D: u32 = 0x20d;
const UNIT_FIELD_230: u32 = 0x230;
const UNIT_FLAG_24C: u32 = 0x24c;
const UNIT_FLAG_25C: u32 = 0x25c;
const GUEST_HAPPY_2A8: u32 = 0x2a8;
const GUEST_GUIDE_ID_2E4: u32 = 0x2e4;
const GUEST_ARRIVED_AT_VA_338: u32 = 0x338;
const GUEST_FLAG_339: u32 = 0x339;
const GUEST_PANICKED_33A: u32 = 0x33a;
const GUEST_PANICKED_33B: u32 = 0x33b;

const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

const GAMEMGR_ENDOWMENT_THRESHOLD_148: u32 = 0x148;
const GAMEMGR_ENDOWMENT_CHANCE_158: u32 = 0x158;
const GAMEMGR_MONTH_IDX_15C: u32 = 0x15c;
const GAMEMGR_YEAR_IDX_160: u32 = 0x160;
const GAMEMGR_MONTHLY_ENDOW_550: u32 = 0x550; // ZooStatus(+0x10) + 0x540
const GAMEMGR_MONTHLY_LEFT_670: u32 = 0x670;
const GAMEMGR_YEARLY_ENDOW_DC4: u32 = 0xdc4; // ZooStatus(+0x10) + 0xdb4
const GAMEMGR_YEARLY_LEFT_FA4: u32 = 0xfa4;
const GAMEMGR_TOTAL_ENDOW_1138: u32 = 0x1138; // ZooStatus(+0x10) + 0x1128
const GAMEMGR_TOTAL_LEFT_1150: u32 = 0x1150;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal_addr: u32) -> Vec<u32> {
    (0..GUEST_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal_addr + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    world_get_entity_result: u32,
    entrance_tile: u32,
    get_path_result: bool,
    go_to_dest_moving_result: bool,
    go_to_dest_named_result: bool,
    random_walk_result: bool,
    tour_guide_bonus: u32,
    active_guest: u32,
    active_hab_mgr: u32,
    active_ai_mgr: u32,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    goal_tile: 0,
    world_get_entity_result: 0,
    entrance_tile: 0,
    get_path_result: false,
    go_to_dest_moving_result: false,
    go_to_dest_named_result: false,
    random_walk_result: false,
    tour_guide_bonus: 0,
    active_guest: 0,
    active_hab_mgr: 0,
    active_ai_mgr: 0,
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.goal_tile = 0;
    g.world_get_entity_result = 0;
    g.entrance_tile = 0;
    g.get_path_result = false;
    g.go_to_dest_moving_result = false;
    g.go_to_dest_named_result = false;
    g.random_walk_result = false;
    g.tour_guide_bonus = 0;
    g.active_guest = 0;
    g.active_hab_mgr = 0;
    g.active_ai_mgr = 0;
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Recording vtable stubs -----------------------------------------------------------------------------------------

unsafe extern "thiscall" fn stub_type_is_cast_class(this: u32, tag: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let matched = g.cast_pairs.contains(&(this, tag));
    if tag == base() + RVA_TAG_ZTUNIT {
        g.calls.push(format!("isCastClass(UNIT)={matched}"));
    }
    u32::from(matched)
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

unsafe extern "thiscall" fn stub_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("clear".into());
}

unsafe extern "thiscall" fn stub_goal_get_goal_tile(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn stub_guest_clear_goal_178(_this: u32, arg: u32) {
    FAKE.lock().unwrap().calls.push(format!("guest_slot_178({arg})"));
}

unsafe extern "thiscall" fn stub_guest_mood_change(_this: u32, record_ptr: u32) {
    let first = get_from_memory::<u32>(record_ptr);
    let second = get_from_memory::<u32>(record_ptr + 4);
    FAKE.lock().unwrap().calls.push(format!("moodChange({first},{second})"));
}

unsafe extern "thiscall" fn stub_world_get_entity(_this: u32, id: i32, flag: u8) -> u32 {
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("getEntity({id},{flag})"));
    g.world_get_entity_result
}

// ---- Test intercepts ------------------------------------------------------------------------------------------------

fn intercept_face_toward_entity(unit: u32, entity: i32) -> bool {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guest {
        return false;
    }
    g.calls.push(format!("faceTowardEntity({:#x})", entity as u32));
    true
}

fn intercept_tour_guide_bonus(guest: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if guest != g.active_guest {
        return None;
    }
    let val = g.tour_guide_bonus;
    g.calls.push(format!("fTourGuideBonus->{val}"));
    Some(val)
}

fn intercept_f_guest_thought(guest: u32, thought: u32, subject: u32, habitat: u32) -> bool {
    let mut g = FAKE.lock().unwrap();
    if guest != g.active_guest {
        return false;
    }
    g.calls.push(format!("fGuestThought({thought:#x},{subject:#x},{habitat:#x})"));
    true
}

fn intercept_get_zoo_entrance_tile(hab_mgr: u32) -> Option<u32> {
    let g = FAKE.lock().unwrap();
    if hab_mgr != g.active_hab_mgr {
        return None;
    }
    Some(g.entrance_tile)
}

fn intercept_get_path_to_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guest {
        return None;
    }
    let res = g.get_path_result;
    let is_ent = tile == g.entrance_tile;
    g.calls.push(format!("getPath(ent={is_ent},{flag})->{res}"));
    Some(res)
}

fn intercept_go_to_dest_moving(unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guest {
        return None;
    }
    let res = g.go_to_dest_moving_result;
    g.calls.push(format!("goToDestMoving({run},{force})->{res}"));
    Some(res)
}

fn intercept_go_to_dest_named(unit: u32, name_ptr: u32, call_flag: u32, force: i8) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guest {
        return None;
    }
    let name = String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr)).into_owned();
    let res = g.go_to_dest_named_result;
    g.calls.push(format!("goToDestNamed({name},{call_flag},{force})->{res}"));
    Some(res)
}

fn intercept_f_random_walk(ai_mgr: u32, unit: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if ai_mgr != g.active_ai_mgr || unit != g.active_guest {
        return None;
    }
    let res = g.random_walk_result;
    g.calls.push(format!("fRandomWalk->{res}"));
    Some(res)
}

struct StubGuard;

impl StubGuard {
    fn install() -> Self {
        *bfunit_intercept::FACE_TOWARD_ENTITY.lock().unwrap() = Some(intercept_face_toward_entity);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(intercept_get_path_to_tile);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(intercept_go_to_dest_moving);
        bfunit_intercept::GO_TO_DEST.lock().unwrap().push(intercept_go_to_dest_named);
        *ztguest_intercept::F_TOUR_GUIDE_BONUS.lock().unwrap() = Some(intercept_tour_guide_bonus);
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = Some(intercept_f_guest_thought);
        *GET_ZOO_ENTRANCE_TILE_OVERRIDE.lock().unwrap() = Some(intercept_get_zoo_entrance_tile);
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = Some(intercept_f_random_walk);
        Self
    }
}

impl Drop for StubGuard {
    fn drop(&mut self) {
        *bfunit_intercept::FACE_TOWARD_ENTITY.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        bfunit_intercept::GO_TO_DEST
            .lock()
            .unwrap()
            .retain(|&h| !std::ptr::fn_addr_eq(h, intercept_go_to_dest_named as bfunit_intercept::GoToDestHook));
        *ztguest_intercept::F_TOUR_GUIDE_BONUS.lock().unwrap() = None;
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = None;
        *GET_ZOO_ENTRANCE_TILE_OVERRIDE.lock().unwrap() = None;
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = None;
    }
}

// ---- Fake World / GameMgr / HabitatMgr / AIMgr guards ---------------------------------------------------------------

struct WorldGuard {
    saved_world: u32,
    saved_hab: u32,
    saved_ai: u32,
    saved_game: u32,
    saved_rng: u32,
    _world_vtable: Box<[u32; WORLDMGR_VTABLE_SLOTS]>,
    _world_buf: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    tiles: Vec<u8>,
    width: usize,
    hab_buf: Box<[u32; vanilla::ZT_HABITAT_MGR / 4]>,
    ai_buf: Box<[u32; vanilla::ZT_AI_MGR / 4]>,
    game_buf: Box<[u32; 0x1200 / 4]>,
}

impl WorldGuard {
    fn new(width: usize, height: usize) -> Self {
        let mut world_vtable = Box::new([0u32; WORLDMGR_VTABLE_SLOTS]);
        world_vtable[0x24 / 4] = stub_world_get_entity as *const () as u32;

        let mut tiles = vec![0u8; width * height * TILE_STRIDE];
        let tiles_ptr = tiles.as_mut_ptr() as u32;

        let mut world_buf = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let world_addr = world_buf.as_mut_ptr() as u32;
        save_to_memory(world_addr, world_vtable.as_ptr() as u32);
        let map_addr = world_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, width as i32);
        save_to_memory(map_addr + MAP_HEIGHT, height as i32);
        save_to_memory(map_addr + MAP_TILES, tiles_ptr);

        let hab_buf = Box::new([0u32; vanilla::ZT_HABITAT_MGR / 4]);
        let ai_buf = Box::new([0u32; vanilla::ZT_AI_MGR / 4]);
        let game_buf = Box::new([0u32; 0x1200 / 4]);

        let saved_world = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let saved_hab = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR);
        let saved_ai = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTAIMGR);
        let saved_game = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
        let saved_rng = get_from_memory::<u32>(base() + RVA_RNG_STATE);

        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, world_addr);
        save_to_memory(base() + RVA_GLOBAL_ZTHABITATMGR, hab_buf.as_ptr() as u32);
        save_to_memory(base() + RVA_GLOBAL_ZTAIMGR, ai_buf.as_ptr() as u32);
        save_to_memory(base() + RVA_GLOBAL_ZTGAMEMGR, game_buf.as_ptr() as u32);

        Self {
            saved_world,
            saved_hab,
            saved_ai,
            saved_game,
            saved_rng,
            _world_vtable: world_vtable,
            _world_buf: world_buf,
            tiles,
            width,
            hab_buf,
            ai_buf,
            game_buf,
        }
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((y * self.width + x) * TILE_STRIDE) as u32
    }

    fn hab_addr(&self) -> u32 {
        self.hab_buf.as_ptr() as u32
    }

    fn ai_addr(&self) -> u32 {
        self.ai_buf.as_ptr() as u32
    }

    fn game_addr(&self) -> u32 {
        self.game_buf.as_ptr() as u32
    }

    fn reset_game_mgr(&mut self, threshold: i32, chance: i32, month: i32, year: i32) {
        self.game_buf.fill(0);
        let g = self.game_addr();
        save_to_memory(g + GAMEMGR_ENDOWMENT_THRESHOLD_148, threshold);
        save_to_memory(g + GAMEMGR_ENDOWMENT_CHANCE_158, chance);
        save_to_memory(g + GAMEMGR_MONTH_IDX_15C, month);
        save_to_memory(g + GAMEMGR_YEAR_IDX_160, year);
    }
}

impl Drop for WorldGuard {
    fn drop(&mut self) {
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, self.saved_world);
        save_to_memory(base() + RVA_GLOBAL_ZTHABITATMGR, self.saved_hab);
        save_to_memory(base() + RVA_GLOBAL_ZTAIMGR, self.saved_ai);
        save_to_memory(base() + RVA_GLOBAL_ZTGAMEMGR, self.saved_game);
        save_to_memory(base() + RVA_RNG_STATE, self.saved_rng);
    }
}

// ---- Standalone Fixture ---------------------------------------------------------------------------------------------

struct Fixture {
    _goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    _type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    _guest_vtable: Box<[u32; GUEST_VTABLE_SLOTS]>,
    type_buf: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    guest_buf: Box<[u32; 0x360 / 4]>,
    goal_buf: Box<[u32; GUEST_GOAL_SIZE as usize / 4]>,
}

impl Fixture {
    fn new() -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x2c / 4] = stub_goal_reset as *const () as u32;
        goal_vtable[0x48 / 4] = stub_goal_set_done as *const () as u32;
        goal_vtable[0x4c / 4] = stub_goal_set_goal_tile as *const () as u32;
        goal_vtable[0x5c / 4] = stub_goal_clear as *const () as u32;
        goal_vtable[0x6c / 4] = stub_goal_get_goal_tile as *const () as u32;

        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = stub_type_is_cast_class as *const () as u32;

        let mut guest_vtable = Box::new([0u32; GUEST_VTABLE_SLOTS]);
        guest_vtable[0x178 / 4] = stub_guest_clear_goal_178 as *const () as u32;
        guest_vtable[0x1fc / 4] = stub_guest_mood_change as *const () as u32;

        let mut type_buf = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        let type_addr = type_buf.as_mut_ptr() as u32;
        save_to_memory(type_addr, type_vtable.as_ptr() as u32);

        let mut guest_buf = Box::new([0u32; 0x360 / 4]);
        let guest_addr = guest_buf.as_mut_ptr() as u32;
        save_to_memory(guest_addr, guest_vtable.as_ptr() as u32);
        save_to_memory(guest_addr + ENTITY_TYPE, type_addr);

        let mut goal_buf = Box::new([0u32; GUEST_GOAL_SIZE as usize / 4]);
        let goal_addr = goal_buf.as_mut_ptr() as u32;
        save_to_memory(goal_addr, goal_vtable.as_ptr() as u32);
        save_to_memory(goal_addr + goal_offsets::UNIT, guest_addr);
        save_to_memory(goal_addr + goal_offsets::COG_GOAL, guest_addr + 0x15c);
        save_to_memory(goal_addr + goal_offsets::GUEST, guest_addr);

        Self {
            _goal_vtable: goal_vtable,
            _type_vtable: type_vtable,
            _guest_vtable: guest_vtable,
            type_buf,
            guest_buf,
            goal_buf,
        }
    }

    fn goal_addr(&self) -> u32 {
        self.goal_buf.as_ptr() as u32
    }

    fn guest_addr(&self) -> u32 {
        self.guest_buf.as_ptr() as u32
    }

    fn type_addr(&self) -> u32 {
        self.type_buf.as_ptr() as u32
    }

    fn set_guest_tile_pos(&self, x: i32, y: i32) {
        save_to_memory(self.guest_addr() + ENTITY_POS, x * 64 + 32);
        save_to_memory(self.guest_addr() + ENTITY_POS + 4, y * 64 + 32);
    }

    fn set_guest_dest_tile(&self, x: i32, y: i32) {
        save_to_memory(self.guest_addr() + UNIT_DEST_POS_1DC, x * 64 + 32);
        save_to_memory(self.guest_addr() + UNIT_DEST_POS_1DC + 4, y * 64 + 32);
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalguest_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALGUEST_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 19 {
        failures.push(format!("expected 19 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalguest_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALGUEST_LIFECYCLE_LIVE";
    let mut failures = Vec::new();
    let guest_tag = base() + RVA_TAG_ZTGUEST;

    type CtorFn = fn(u32, u32, i32) -> u32;
    type DtorFn = fn(u32, u8) -> u32;
    type GetTypeFn = fn(u32) -> i32;

    let classes: [(&str, u32, i32, CtorFn, CtorFn, DtorFn, DtorFn, GetTypeFn, GetTypeFn); 3] = [
        (
            "GuestHabitat",
            GUEST_HABITAT_VTABLE_RVA,
            GUEST_HABITAT_GOAL_TYPE,
            live_support::real_guest_habitat_construct,
            GuestHabitatGoal::construct,
            live_support::real_guest_habitat_destruct,
            GuestHabitatGoal::destruct,
            live_support::real_guest_habitat_get_type,
            |g| GuestHabitatGoal(g).get_type(),
        ),
        (
            "GuestVA",
            GUEST_VA_VTABLE_RVA,
            GUEST_VA_GOAL_TYPE,
            live_support::real_guest_va_construct,
            GuestVAGoal::construct,
            live_support::real_guest_va_destruct,
            GuestVAGoal::destruct,
            live_support::real_guest_va_get_type,
            |g| GuestVAGoal(g).get_type(),
        ),
        (
            "Leave",
            LEAVE_VTABLE_RVA,
            LEAVE_GOAL_TYPE,
            live_support::real_leave_construct,
            LeaveGoal::construct,
            live_support::real_leave_destruct,
            LeaveGoal::destruct,
            live_support::real_leave_get_type,
            |g| LeaveGoal(g).get_type(),
        ),
    ];

    for (name, vtable_rva, expected_type, real_ctor, port_ctor, real_dtor, port_dtor, real_gt, port_gt) in classes {
        // Constructor: guest, non-guest, null unit
        for (case, is_guest, is_null) in [("guest", true, false), ("non_guest", false, false), ("null", false, true)] {
            let r = Fixture::new();
            let p = Fixture::new();
            let r_unit = if is_null { 0 } else { r.guest_addr() };
            let p_unit = if is_null { 0 } else { p.guest_addr() };

            {
                let mut g = reset_fake();
                if is_guest {
                    g.cast_pairs.push((r.type_addr(), guest_tag));
                    g.cast_pairs.push((p.type_addr(), guest_tag));
                }
            }

            let r_ret = real_ctor(r.goal_addr(), r_unit, expected_type);
            let p_ret = port_ctor(p.goal_addr(), p_unit, expected_type);
            let rw = goal_words(r.goal_addr());
            let pw = goal_words(p.goal_addr());
            let expected_vtable = base() + vtable_rva;

            let expected_r_guest = if is_guest && !is_null { r_unit } else { 0 };
            let expected_p_guest = if is_guest && !is_null { p_unit } else { 0 };

            if r_ret != r.goal_addr()
                || p_ret != p.goal_addr()
                || rw[0] != expected_vtable
                || pw[0] != expected_vtable
                || rw[1] != r_unit
                || pw[1] != p_unit
                || rw[2] != r_unit.wrapping_add(0x15c)
                || pw[2] != p_unit.wrapping_add(0x15c)
                || rw[3] != expected_type as u32
                || pw[3] != expected_type as u32
                || (rw[4] & 0xff) != 0
                || (pw[4] & 0xff) != 0
                || rw[5] != expected_r_guest
                || pw[5] != expected_p_guest
            {
                failures.push(format!("{name}::ctor({case}): real={rw:#x?} port={pw:#x?}"));
            }

            // getType
            let r_ty = real_gt(r.goal_addr());
            let p_ty = port_gt(p.goal_addr());
            if r_ty != expected_type || p_ty != expected_type {
                failures.push(format!("{name}::getType({case}): real={r_ty} port={p_ty} expected={expected_type}"));
            }

            // Destructor (flags = 0: no operator delete, restores BFGoal vtable and returns this)
            let r_dret = real_dtor(r.goal_addr(), 0);
            let p_dret = port_dtor(p.goal_addr(), 0);
            let bfgoal_vtable = base() + BFGOAL_VTABLE_RVA;
            if r_dret != r.goal_addr()
                || p_dret != p.goal_addr()
                || get_from_memory::<u32>(r.goal_addr()) != bfgoal_vtable
                || get_from_memory::<u32>(p.goal_addr()) != bfgoal_vtable
            {
                failures.push(format!("{name}::dtor(0,{case}) mismatch"));
            }
        }

        // Destructor (flags = 1 on vanilla operator new heap allocation)
        let r_heap = unsafe { OPERATOR_NEW.hooked()(GUEST_GOAL_SIZE) } as u32;
        let p_heap = unsafe { OPERATOR_NEW.hooked()(GUEST_GOAL_SIZE) } as u32;
        real_ctor(r_heap, 0, expected_type);
        port_ctor(p_heap, 0, expected_type);
        let r_dret = real_dtor(r_heap, 1);
        let p_dret = port_dtor(p_heap, 1);
        if r_dret != r_heap || p_dret != p_heap {
            failures.push(format!("{name}::dtor(1): real={r_dret:#x} port={p_dret:#x}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalguesthabitat_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALGUESTHABITAT_LIVE";
    let mut failures = Vec::new();
    let world = WorldGuard::new(6, 6);
    let tile_a = world.tile_addr(2, 2);
    let tile_b = world.tile_addr(3, 2);
    let show_default = get_from_memory::<u32>(base() + RVA_SHOW_DEFAULT);

    // checkDone: mismatch, match with type, match with null type
    for (label, goal_tile, null_type) in [
        ("mismatch", tile_b, false),
        ("match_with_type", tile_a, false),
        ("match_null_type", tile_a, true),
    ] {
        let r = Fixture::new();
        let p = Fixture::new();
        r.set_guest_tile_pos(2, 2);
        p.set_guest_tile_pos(2, 2);
        save_to_memory(r.guest_addr() + UNIT_FIELD_230, 0xdead_beefu32);
        save_to_memory(p.guest_addr() + UNIT_FIELD_230, 0xdead_beefu32);
        if null_type {
            save_to_memory(r.guest_addr() + ENTITY_TYPE, 0u32);
            save_to_memory(p.guest_addr() + ENTITY_TYPE, 0u32);
        }

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.cast_pairs.push((r.type_addr(), base() + RVA_TAG_ZTUNIT));
            g.cast_pairs.push((p.type_addr(), base() + RVA_TAG_ZTUNIT));
        }
        live_support::real_guest_habitat_check_done(r.goal_addr());
        let rc = take_calls();

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.cast_pairs.push((r.type_addr(), base() + RVA_TAG_ZTUNIT));
            g.cast_pairs.push((p.type_addr(), base() + RVA_TAG_ZTUNIT));
        }
        GuestHabitatGoal(p.goal_addr()).check_done();
        let pc = take_calls();

        let r230 = get_from_memory::<u32>(r.guest_addr() + UNIT_FIELD_230);
        let p230 = get_from_memory::<u32>(p.guest_addr() + UNIT_FIELD_230);
        let expected_230 = if goal_tile == tile_a { show_default } else { 0xdead_beef };
        if rc != pc || r230 != p230 || r230 != expected_230 {
            failures.push(format!("checkDone({label}): real=({rc:?},{r230:#x}) port=({pc:?},{p230:#x})"));
        }
    }

    // decide: goal_tile != 0 vs goal_tile == 0
    for (label, goal_tile) in [("has_tile", tile_a), ("no_tile", 0)] {
        let r = Fixture::new();
        let p = Fixture::new();
        reset_fake().goal_tile = goal_tile;
        live_support::real_guest_habitat_decide(r.goal_addr());
        let rc = take_calls();

        reset_fake().goal_tile = goal_tile;
        GuestHabitatGoal(p.goal_addr()).decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete
    {
        let r = Fixture::new();
        let p = Fixture::new();
        drop(reset_fake());
        live_support::real_guest_habitat_complete(r.goal_addr());
        let rc = take_calls();

        drop(reset_fake());
        GuestHabitatGoal(p.goal_addr()).complete();
        let pc = take_calls();

        if rc != pc || rc != vec!["reset(0x70,0,0x0)".to_string()] {
            failures.push(format!("complete: real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalguestva_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALGUESTVA_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();
    let world = WorldGuard::new(6, 6);
    let tile_a = world.tile_addr(2, 2);
    let guide_tag = base() + RVA_TAG_ZTGUIDE;

    // decide: goal_tile != 0 vs goal_tile == 0
    for (label, goal_tile) in [("has_tile", tile_a), ("no_tile", 0)] {
        let r = Fixture::new();
        let p = Fixture::new();
        reset_fake().goal_tile = goal_tile;
        live_support::real_guest_va_decide(r.goal_addr());
        let rc = take_calls();

        reset_fake().goal_tile = goal_tile;
        GuestVAGoal(p.goal_addr()).decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: all guard branches + full happy path
    let guide_fixture = Fixture::new();
    let guide_addr = guide_fixture.guest_addr();
    let guide_type = guide_fixture.type_addr();

    let cases: [(&str, u8, i32, u32, bool, i32, u8); 7] = [
        ("already_arrived", 1, 42, guide_addr, true, GUIDE_DUTIES_GOAL_TYPE, 0),
        ("no_guide_id", 0, 0, guide_addr, true, GUIDE_DUTIES_GOAL_TYPE, 0),
        ("entity_null", 0, 42, 0, true, GUIDE_DUTIES_GOAL_TYPE, 0),
        ("not_a_guide", 0, 42, guide_addr, false, GUIDE_DUTIES_GOAL_TYPE, 0),
        ("wrong_goal_id", 0, 42, guide_addr, true, 0x65, 0),
        ("guide_done", 0, 42, guide_addr, true, GUIDE_DUTIES_GOAL_TYPE, 1),
        ("active_guide", 0, 42, guide_addr, true, GUIDE_DUTIES_GOAL_TYPE, 0),
    ];

    for (label, arrived_in, guide_id, entity_ptr, is_guide, guide_goal_id, guide_done) in cases {
        let r = Fixture::new();
        let p = Fixture::new();
        save_to_memory(r.guest_addr() + GUEST_ARRIVED_AT_VA_338, arrived_in);
        save_to_memory(p.guest_addr() + GUEST_ARRIVED_AT_VA_338, arrived_in);
        save_to_memory(r.guest_addr() + GUEST_GUIDE_ID_2E4, guide_id);
        save_to_memory(p.guest_addr() + GUEST_GUIDE_ID_2E4, guide_id);
        save_to_memory(guide_addr + UNIT_GOAL_ID_170, guide_goal_id);
        save_to_memory(guide_addr + UNIT_GOAL_DONE_1A8, guide_done);

        {
            let mut g = reset_fake();
            g.active_guest = r.guest_addr();
            g.world_get_entity_result = entity_ptr;
            g.tour_guide_bonus = 7;
            if is_guide {
                g.cast_pairs.push((guide_type, guide_tag));
            }
        }
        live_support::real_guest_va_complete(r.goal_addr());
        let rc = take_calls();

        {
            let mut g = reset_fake();
            g.active_guest = p.guest_addr();
            g.world_get_entity_result = entity_ptr;
            g.tour_guide_bonus = 7;
            if is_guide {
                g.cast_pairs.push((guide_type, guide_tag));
            }
        }
        GuestVAGoal(p.goal_addr()).complete();
        let pc = take_calls();

        let r338 = get_from_memory::<u8>(r.guest_addr() + GUEST_ARRIVED_AT_VA_338);
        let p338 = get_from_memory::<u8>(p.guest_addr() + GUEST_ARRIVED_AT_VA_338);
        if rc != pc || r338 != p338 {
            failures.push(format!("complete({label}): real=({rc:?},{r338}) port=({pc:?},{p338})"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalleave_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLEAVE_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();
    let mut world = WorldGuard::new(6, 6);
    let tile_a = world.tile_addr(2, 2);
    let tile_b = world.tile_addr(3, 2);
    let show_default = get_from_memory::<u32>(base() + RVA_SHOW_DEFAULT);
    let run_default = get_from_memory::<u32>(base() + RVA_RUN_DEFAULT);

    // init: calm vs panicked
    for (label, panicked) in [("calm", 0u8), ("panicked", 1u8)] {
        let r = Fixture::new();
        let p = Fixture::new();
        save_to_memory(r.guest_addr() + GUEST_PANICKED_33A, panicked);
        save_to_memory(p.guest_addr() + GUEST_PANICKED_33A, panicked);
        save_to_memory(r.guest_addr() + UNIT_FLAG_20D, 1u8);
        save_to_memory(p.guest_addr() + UNIT_FLAG_20D, 1u8);

        reset_fake().active_guest = r.guest_addr();
        let rr = live_support::real_leave_init(r.goal_addr());
        let rc = take_calls();

        reset_fake().active_guest = p.guest_addr();
        let pr = LeaveGoal(p.goal_addr()).init();
        let pc = take_calls();

        let r20d = get_from_memory::<u8>(r.guest_addr() + UNIT_FLAG_20D);
        let p20d = get_from_memory::<u8>(p.guest_addr() + UNIT_FLAG_20D);
        if rr != pr || rc != pc || r20d != p20d || r20d != 0 {
            failures.push(format!("init({label}): real=({rr},{rc:?},{r20d}) port=({pr},{pc:?},{p20d})"));
        }
    }

    // checkDone: tile != goal, tile == goal != entrance, tile == goal == entrance
    for (label, goal_tile, ent_tile) in [
        ("not_at_goal", tile_b, tile_a),
        ("at_goal_not_entrance", tile_a, tile_b),
        ("at_entrance", tile_a, tile_a),
    ] {
        let r = Fixture::new();
        let p = Fixture::new();
        r.set_guest_tile_pos(2, 2);
        p.set_guest_tile_pos(2, 2);

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.active_hab_mgr = world.hab_addr();
            g.entrance_tile = ent_tile;
        }
        live_support::real_leave_check_done(r.goal_addr());
        let rc = take_calls();

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.active_hab_mgr = world.hab_addr();
            g.entrance_tile = ent_tile;
        }
        LeaveGoal(p.goal_addr()).check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // findExit: 7 scenarios
    let find_exit_cases: [(&str, u32, bool, u8, u8, bool, bool, (i32, i32)); 7] = [
        ("no_entrance", 0, true, 0, 0, true, true, (2, 2)),
        ("no_path", tile_a, false, 0, 0, true, true, (2, 2)),
        ("calm_ok_at_ent", tile_a, true, 0, 0, true, false, (2, 2)),
        ("calm_ok_other_dest", tile_a, true, 0, 0, true, false, (3, 2)),
        ("calm_fail_at_ent", tile_a, true, 0, 0, false, false, (2, 2)),
        ("panic_a_ok_at_ent", tile_a, true, 1, 0, false, true, (2, 2)),
        ("panic_b_fail", tile_a, true, 0, 1, false, false, (2, 2)),
    ];

    for (label, ent_tile, got_path, p33a, p33b, mov_ok, named_ok, (dx, dy)) in find_exit_cases {
        let r = Fixture::new();
        let p = Fixture::new();
        for f in [&r, &p] {
            f.set_guest_dest_tile(dx, dy);
            save_to_memory(f.guest_addr() + UNIT_FIELD_230, 0x1111_2222u32);
            save_to_memory(f.guest_addr() + GUEST_FLAG_339, 1u8);
            save_to_memory(f.guest_addr() + GUEST_PANICKED_33A, p33a);
            save_to_memory(f.guest_addr() + GUEST_PANICKED_33B, p33b);
        }

        {
            let mut g = reset_fake();
            g.active_guest = r.guest_addr();
            g.active_hab_mgr = world.hab_addr();
            g.entrance_tile = ent_tile;
            g.get_path_result = got_path;
            g.go_to_dest_moving_result = mov_ok;
            g.go_to_dest_named_result = named_ok;
        }
        let rr = live_support::real_leave_find_exit(r.goal_addr());
        let rc = take_calls();

        {
            let mut g = reset_fake();
            g.active_guest = p.guest_addr();
            g.active_hab_mgr = world.hab_addr();
            g.entrance_tile = ent_tile;
            g.get_path_result = got_path;
            g.go_to_dest_moving_result = mov_ok;
            g.go_to_dest_named_result = named_ok;
        }
        let pr = LeaveGoal(p.goal_addr()).find_exit();
        let pc = take_calls();

        let r230 = get_from_memory::<u32>(r.guest_addr() + UNIT_FIELD_230);
        let p230 = get_from_memory::<u32>(p.guest_addr() + UNIT_FIELD_230);
        let r339 = get_from_memory::<u8>(r.guest_addr() + GUEST_FLAG_339);
        let p339 = get_from_memory::<u8>(p.guest_addr() + GUEST_FLAG_339);
        let expected_230 = if (p33a != 0 || p33b != 0) && rr { run_default } else { show_default };
        if rr != pr || rc != pc || r230 != p230 || r339 != p339 || r230 != expected_230 {
            failures.push(format!(
                "findExit({label}): real=({rr},{rc:?},{r230:#x},{r339}) port=({pr},{pc:?},{p230:#x},{p339})"
            ));
        }
    }

    // decide: 5 scenarios
    let decide_cases: [(&str, u8, u32, u32, bool, bool); 5] = [
        ("flag25c_zero_has_tile", 0, tile_a, tile_a, true, true),
        ("flag25c_set_has_tile", 1, tile_a, tile_a, true, true),
        ("no_tile_exit_ok", 0, 0, tile_a, true, true),
        ("no_tile_exit_fail_walk_fail", 0, 0, 0, false, false),
        ("no_tile_exit_fail_walk_ok", 0, 0, 0, false, true),
    ];

    for (label, flag25c, goal_tile, ent_tile, got_path, walk_res) in decide_cases {
        let r = Fixture::new();
        let p = Fixture::new();
        for f in [&r, &p] {
            f.set_guest_dest_tile(2, 2);
            save_to_memory(f.guest_addr() + UNIT_FLAG_25C, flag25c);
            save_to_memory(f.guest_addr() + UNIT_FLAG_24C, 1u8);
            save_to_memory(f.guest_addr() + UNIT_FLAG_20D, 1u8);
        }

        {
            let mut g = reset_fake();
            g.active_guest = r.guest_addr();
            g.active_hab_mgr = world.hab_addr();
            g.active_ai_mgr = world.ai_addr();
            g.goal_tile = goal_tile;
            g.entrance_tile = ent_tile;
            g.get_path_result = got_path;
            g.go_to_dest_moving_result = true;
            g.random_walk_result = walk_res;
        }
        live_support::real_leave_decide(r.goal_addr());
        let rc = take_calls();

        {
            let mut g = reset_fake();
            g.active_guest = p.guest_addr();
            g.active_hab_mgr = world.hab_addr();
            g.active_ai_mgr = world.ai_addr();
            g.goal_tile = goal_tile;
            g.entrance_tile = ent_tile;
            g.get_path_result = got_path;
            g.go_to_dest_moving_result = true;
            g.random_walk_result = walk_res;
        }
        LeaveGoal(p.goal_addr()).decide();
        let pc = take_calls();

        let r_flags = (
            get_from_memory::<u8>(r.guest_addr() + UNIT_FLAG_24C),
            get_from_memory::<u8>(r.guest_addr() + UNIT_FLAG_20D),
        );
        let p_flags = (
            get_from_memory::<u8>(p.guest_addr() + UNIT_FLAG_24C),
            get_from_memory::<u8>(p.guest_addr() + UNIT_FLAG_20D),
        );
        if rc != pc || r_flags != p_flags {
            failures.push(format!("decide({label}): real=({rc:?},{r_flags:?}) port=({pc:?},{p_flags:?})"));
        }
    }

    // complete: below threshold, above threshold (roll >= chance), above threshold (roll < chance)
    let complete_cases: [(&str, i32, i32, i32, u32); 3] = [
        ("below_threshold", 50, 50, 100, 0x1234_5678),
        ("above_miss", 90, 50, 0, 0x1234_5678),
        ("above_hit", 90, 50, 100, 0x1234_5678),
    ];

    for (label, happy, threshold, chance, seed) in complete_cases {
        let r = Fixture::new();
        let p = Fixture::new();
        let month = 3i32;
        let year = 2i32;
        for f in [&r, &p] {
            save_to_memory(f.guest_addr() + GUEST_HAPPY_2A8, happy);
            save_to_memory(f.guest_addr() + GUEST_FLAG_339, 1u8);
            save_to_memory(f.guest_addr() + ENTITY_REMOVED_132, 0u8);
        }

        world.reset_game_mgr(threshold, chance, month, year);
        save_to_memory(base() + RVA_RNG_STATE, seed);
        drop(reset_fake());
        live_support::real_leave_complete(r.goal_addr());
        let rc = take_calls();
        let r_rng = get_from_memory::<u32>(base() + RVA_RNG_STATE);
        let g = world.game_addr();
        let r_counters = (
            get_from_memory::<f32>(g + GAMEMGR_MONTHLY_LEFT_670 + (month as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_YEARLY_LEFT_FA4 + (year as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_TOTAL_LEFT_1150),
            get_from_memory::<f32>(g + GAMEMGR_MONTHLY_ENDOW_550 + (month as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_YEARLY_ENDOW_DC4 + (year as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_TOTAL_ENDOW_1138),
        );

        world.reset_game_mgr(threshold, chance, month, year);
        save_to_memory(base() + RVA_RNG_STATE, seed);
        drop(reset_fake());
        LeaveGoal(p.goal_addr()).complete();
        let pc = take_calls();
        let p_rng = get_from_memory::<u32>(base() + RVA_RNG_STATE);
        let p_counters = (
            get_from_memory::<f32>(g + GAMEMGR_MONTHLY_LEFT_670 + (month as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_YEARLY_LEFT_FA4 + (year as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_TOTAL_LEFT_1150),
            get_from_memory::<f32>(g + GAMEMGR_MONTHLY_ENDOW_550 + (month as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_YEARLY_ENDOW_DC4 + (year as u32) * 4),
            get_from_memory::<f32>(g + GAMEMGR_TOTAL_ENDOW_1138),
        );

        let r_rem = get_from_memory::<u8>(r.guest_addr() + ENTITY_REMOVED_132);
        let p_rem = get_from_memory::<u8>(p.guest_addr() + ENTITY_REMOVED_132);
        let r339 = get_from_memory::<u8>(r.guest_addr() + GUEST_FLAG_339);
        let p339 = get_from_memory::<u8>(p.guest_addr() + GUEST_FLAG_339);

        if rc != pc || r_rng != p_rng || r_counters != p_counters || r_rem != p_rem || r339 != p339 {
            failures.push(format!(
                "complete({label}): real=({rc:?},{r_rng:#x},{r_counters:?},{r_rem},{r339}) port=({pc:?},{p_rng:#x},{p_counters:?},{p_rem},{p339})"
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}
