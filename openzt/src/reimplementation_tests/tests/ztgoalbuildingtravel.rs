//! Live reimplementation-comparison tests for `ztgoalbuildingtravel.rs` (`ZTGoalBuildingEntrance`,
//! `ZTGoalBuildingReturn`, `ZTGoalTargetBuilding`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`BuildingTravelGoal::*`) against
//! identical standalone fixtures with recording vtables and compares return values, call logs, RNG state, and memory
//! state.

use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use std::sync::Mutex;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::{finish_test, write_success_line},
    util::{get_from_memory, save_to_memory},
    vanilla_string::{object_bytes, VanillaString},
    ztbuilding::live_support::intercept as ztbuilding_intercept,
    ztguest::{guest_offsets, live_support::goals_overrides},
    ztgoalbuildingtravel::{goal_offsets, live_support, BuildingTravelGoal, BuildingTravelGoalClass},
    ztunit::live_support::intercept as ztunit_intercept,
};

const RVA_GAME_RNG: u32 = 0x0023_8060;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;

const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x300 / 4;
const TYPE_VTABLE_SLOTS: usize = 16;
const WORLD_VTABLE_SLOTS: usize = 16;

const ENTITY_POS: u32 = 0x114;
const ENTITY_TILE: u32 = 0x120;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_TARGET_SUBPOS: u32 = 0x214;
const UNIT_ENTRANCE_POS: u32 = 0x220;
const UNIT_SHOW_TIMER: u32 = 0x230;
const UNIT_TARGET_TILE: u32 = 0x244;

const BUILDING_PRICE: u32 = 0x1ac;
const BTYPE_BASE_PRICE: u32 = 0x178;
const BTYPE_NUM_RETURN_MOVES: u32 = 0x198;
const BTYPE_HAS_MEMBERS: u32 = 0x19b;
const BTYPE_HAS_IDLE_BEHAVIOR: u32 = 0x19c;
const BTYPE_VIEWS_EXHIBITS: u32 = 0x19d;
const BTYPE_CHARGES_ADMISSION: u32 = 0x23d;

const TILE_GRID_X: u32 = 0x34;
const TILE_GRID_Y: u32 = 0x38;
const TILE_GRID_Z: u32 = 0x3c;
const TILE_WATER_FLAGS_BYTE: u32 = 0x83;
const TILE_SIZE: usize = 0x8c;

const WORLD_MAP_WIDTH: u32 = 0x34;
const WORLD_MAP_HEIGHT: u32 = 0x38;
const WORLD_MAP_TILES: u32 = 0x40;
const GAMEMGR_MAX_PRICE_MULTIPLIER: u32 = 0x118;
const GUEST_TYPE_ANGRY_PRICE: u32 = 0x248;

const MAP_W: usize = 12;
const MAP_H: usize = 12;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: BuildingTravelGoal, size: u32) -> Vec<u32> {
    (0..size / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Recording fake vtables -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    goal_tile: u32,
    target_entity: u32,
    reached_target: bool,
    check_building_ret: u32,
    check_building_found: u8,
    has_special_enter_bs: bool,
    special_enter_bs_ptr: u32,
    return_building_type_id: i32,
    world_get_type_ret: u32,
    on_return_complete: bool,
    can_walk_tile: bool,
    unit_cast_tags: Vec<u32>,
    building_cast_tags: Vec<u32>,
    get_path_ret: bool,
    get_path_to_tile_ret: bool,
    get_path_to_tile_fail_count: usize,
    go_to_dest_ret: bool,
    go_to_dest_moving_ret: bool,
    is_fun_satisfier_ret: bool,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    goal_tile: 0,
    target_entity: 0,
    reached_target: false,
    check_building_ret: 0,
    check_building_found: 0,
    has_special_enter_bs: false,
    special_enter_bs_ptr: 0,
    return_building_type_id: 0,
    world_get_type_ret: 0,
    on_return_complete: false,
    can_walk_tile: false,
    unit_cast_tags: Vec::new(),
    building_cast_tags: Vec::new(),
    get_path_ret: false,
    get_path_to_tile_ret: false,
    get_path_to_tile_fail_count: 0,
    go_to_dest_ret: false,
    go_to_dest_moving_ret: false,
    is_fun_satisfier_ret: false,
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

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: bool) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_set_tile(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.setGoalTile({:#x})", u32::from(tile != 0)));
}

unsafe extern "thiscall" fn fake_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clear()".to_string());
}

unsafe extern "thiscall" fn fake_goal_get_tile(_this: u32) -> u32 {
    let tile = FAKE.lock().unwrap().goal_tile;
    FAKE.lock().unwrap().calls.push(format!("goal.getGoalTile()->{}", u32::from(tile != 0)));
    tile
}

unsafe extern "thiscall" fn fake_goal_get_target_entity(_this: u32) -> u32 {
    let target = FAKE.lock().unwrap().target_entity;
    FAKE.lock().unwrap().calls.push(format!("goal.getTargetEntity()->{}", u32::from(target != 0)));
    target
}

unsafe extern "thiscall" fn fake_goal_reached_target(_this: u32) -> u32 {
    let reached = FAKE.lock().unwrap().reached_target;
    FAKE.lock().unwrap().calls.push(format!("goal.reachedTarget()->{reached}"));
    u32::from(reached)
}

unsafe extern "thiscall" fn fake_unit_can_walk_tile(_this: u32, tile: u32, flag: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let ok = g.can_walk_tile;
    g.calls.push(format!("unit.canWalkTile(nonnull={}, flag={flag})->{ok}", tile != 0));
    u32::from(ok)
}

unsafe extern "thiscall" fn fake_unit_mood_change(_this: u32, record: *const [u32; 6]) {
    let record = unsafe { *record };
    FAKE.lock().unwrap().calls.push(format!("unit.moodChange({record:x?})"));
}

fn record_thought(_guest: u32, thought: u32, subject: u32, habitat: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("guest.thought({thought:#x}, subject={}, habitat={habitat})", subject != 0));
    true
}

unsafe extern "thiscall" fn fake_unit_clear_goal_flag(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.clearGoalFlag({flag})"));
}

unsafe extern "thiscall" fn fake_unit_has_special_enter_bs(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let v = g.has_special_enter_bs;
    g.calls.push(format!("unit.hasSpecialEnterBS()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_unit_get_return_building_type(_this: u32) -> i32 {
    let mut g = FAKE.lock().unwrap();
    let id = g.return_building_type_id;
    g.calls.push(format!("unit.getReturnBuildingType()->{id}"));
    id
}

unsafe extern "thiscall" fn fake_unit_get_special_enter_bs(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let ptr = g.special_enter_bs_ptr;
    g.calls.push("unit.getSpecialEnterBS()".to_string());
    ptr
}

unsafe extern "thiscall" fn fake_unit_on_return_complete(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let v = g.on_return_complete;
    g.calls.push(format!("unit.onReturnComplete()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_unit_check_building(_this: u32, out_flag: *mut u8, check_flag: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let ret = g.check_building_ret;
    let found = g.check_building_found;
    if !out_flag.is_null() {
        unsafe { *out_flag = found };
    }
    g.calls.push(format!("unit.checkBuilding(check={check_flag})->(nonnull={}, found={found})", ret != 0));
    ret
}

unsafe extern "thiscall" fn fake_unit_type_is_cast_class(_this: u32, tag: u32) -> u32 {
    let rva = tag.wrapping_sub(base());
    let g = FAKE.lock().unwrap();
    u32::from(g.unit_cast_tags.contains(&rva))
}

unsafe extern "thiscall" fn fake_building_type_is_cast_class(_this: u32, tag: u32) -> u32 {
    let rva = tag.wrapping_sub(base());
    let g = FAKE.lock().unwrap();
    u32::from(g.building_cast_tags.contains(&rva))
}

unsafe extern "thiscall" fn fake_world_get_type(_this: u32, type_id: i32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let ret = g.world_get_type_ret;
    g.calls.push(format!("world.getType({type_id})->{}", u32::from(ret != 0)));
    ret
}

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x2c / 4] = fake_goal_reset as *const () as usize as u32;
    vt[0x48 / 4] = fake_goal_set_done as *const () as usize as u32;
    vt[0x4c / 4] = fake_goal_set_tile as *const () as usize as u32;
    vt[0x5c / 4] = fake_goal_clear as *const () as usize as u32;
    vt[0x6c / 4] = fake_goal_get_tile as *const () as usize as u32;
    vt[0x78 / 4] = fake_goal_get_target_entity as *const () as usize as u32;
    vt[0x84 / 4] = fake_goal_reached_target as *const () as usize as u32;
    vt
}

fn make_unit_vtable() -> Box<[u32; UNIT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; UNIT_VTABLE_SLOTS]);
    vt[0x168 / 4] = fake_unit_can_walk_tile as *const () as usize as u32;
    vt[0x178 / 4] = fake_unit_clear_goal_flag as *const () as usize as u32;
    vt[0x1fc / 4] = fake_unit_mood_change as *const () as usize as u32;
    vt[0x264 / 4] = fake_unit_has_special_enter_bs as *const () as usize as u32;
    vt[0x298 / 4] = fake_unit_get_return_building_type as *const () as usize as u32;
    vt[0x2a0 / 4] = fake_unit_get_special_enter_bs as *const () as usize as u32;
    vt[0x2b0 / 4] = fake_unit_on_return_complete as *const () as usize as u32;
    vt[0x2e8 / 4] = fake_unit_check_building as *const () as usize as u32;
    vt
}

fn make_type_vtable(is_cast_fn: usize) -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = is_cast_fn as u32;
    vt
}

fn make_world_vtable() -> Box<[u32; WORLD_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; WORLD_VTABLE_SLOTS]);
    vt[0x0c / 4] = fake_world_get_type as *const () as usize as u32;
    vt
}

// ---- Intercepts for BFUnit / ZTUnit / ZTBuilding --------------------------------------------------------------------

fn intercept_get_path(_unit: u32, pos: u32, flag: u32) -> Option<bool> {
    let x: i32 = get_from_memory(pos);
    let y: i32 = get_from_memory(pos + 4);
    let z: i32 = get_from_memory(pos + 8);
    let mut g = FAKE.lock().unwrap();
    let ret = g.get_path_ret;
    g.calls.push(format!("unit.getPath(({x},{y},{z}), {flag})->{ret}"));
    Some(ret)
}

fn intercept_get_path_to_tile(_unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let ret = if g.get_path_to_tile_fail_count > 0 {
        g.get_path_to_tile_fail_count -= 1;
        false
    } else {
        g.get_path_to_tile_ret
    };
    let coords = if tile != 0 {
        let gx: i32 = get_from_memory(tile + TILE_GRID_X);
        let gy: i32 = get_from_memory(tile + TILE_GRID_Y);
        format!("({gx},{gy})")
    } else {
        "null".to_string()
    };
    g.calls.push(format!("unit.getPathToTile({coords}, {flag})->{ret}"));
    Some(ret)
}

fn intercept_go_to_dest(_unit: u32, name_ptr: u32, call_flag: u32, force: i8) -> Option<bool> {
    let text = String::from_utf8_lossy(&object_bytes(name_ptr)).into_owned();
    let mut g = FAKE.lock().unwrap();
    let ret = g.go_to_dest_ret;
    g.calls.push(format!("unit.goToDest(\"{text}\", {call_flag}, {force})->{ret}"));
    Some(ret)
}

fn intercept_go_to_dest_moving(_unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let ret = g.go_to_dest_moving_ret;
    g.calls.push(format!("unit.goToDestMoving({run}, {force})->{ret}"));
    Some(ret)
}

fn intercept_is_fun_satisfier(_tile: u32, _pos: *const i32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let ret = g.is_fun_satisfier_ret;
    g.calls.push(format!("ZTUnit::isFunSatisfier()->{ret}"));
    Some(ret)
}

fn intercept_remove_member(building: u32, unit: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("building.removeMember(bldg_nonnull={}, unit_nonnull={})", building != 0, unit != 0));
    true
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(intercept_get_path);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(intercept_get_path_to_tile);
        bfunit_intercept::GO_TO_DEST.lock().unwrap().push(intercept_go_to_dest);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(intercept_go_to_dest_moving);
        *ztunit_intercept::IS_FUN_SATISFIER.lock().unwrap() = Some(intercept_is_fun_satisfier);
        *ztbuilding_intercept::REMOVE_MEMBER.lock().unwrap() = Some(intercept_remove_member);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        bfunit_intercept::GO_TO_DEST.lock().unwrap().clear();
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        *ztunit_intercept::IS_FUN_SATISFIER.lock().unwrap() = None;
        *ztbuilding_intercept::REMOVE_MEMBER.lock().unwrap() = None;
    }
}

// ---- Scoped global manager overrides --------------------------------------------------------------------------------

struct FakeManagers {
    _installed: [GlobalOverride; 3],
    _world_vt: Box<[u32; WORLD_VTABLE_SLOTS]>,
    world: FakeObject<class::ZtWorldMgr>,
    game: FakeObject<class::ZtGameMgr>,
    ai: FakeObject<class::ZtAiMgr>,
    tiles: Vec<u8>,
}

impl FakeManagers {
    fn install() -> Self {
        let mut world_vt = make_world_vtable();
        let mut world = FakeObject::<class::ZtWorldMgr>::new();
        let game = FakeObject::<class::ZtGameMgr>::new();
        let ai = FakeObject::<class::ZtAiMgr>::new();
        let mut tiles = vec![0u8; MAP_W * MAP_H * TILE_SIZE];
        let tiles_base = tiles.as_mut_ptr() as u32;
        for y in 0..MAP_H {
            for x in 0..MAP_W {
                let addr = tiles_base + ((y * MAP_W + x) * TILE_SIZE) as u32;
                save_to_memory(addr + TILE_GRID_X, x as i32);
                save_to_memory(addr + TILE_GRID_Y, y as i32);
                save_to_memory(addr + TILE_GRID_Z, 0i32);
            }
        }
        world[0] = world_vt.as_mut_ptr() as u32;
        world[(WORLD_MAP_WIDTH / 4) as usize] = MAP_W as u32;
        world[(WORLD_MAP_HEIGHT / 4) as usize] = MAP_H as u32;
        world[(WORLD_MAP_TILES / 4) as usize] = tiles_base;

        let installed = [
            GlobalOverride::install(global::ZT_WORLD_MGR, &world),
            GlobalOverride::install(global::ZT_GAME_MGR, &game),
            GlobalOverride::install(global::ZT_AI_MGR, &ai),
        ];

        Self {
            _installed: installed,
            _world_vt: world_vt,
            world,
            game,
            ai,
            tiles,
        }
    }

    fn set_clock(&mut self, clock: u32) {
        save_to_memory(self.ai.as_ptr() as u32 + crate::ztaimgr::manager::aimgr_offsets::CLOCK, clock);
    }

    fn set_price_mult(&mut self, mult: f32) {
        save_to_memory(self.game.as_ptr() as u32 + GAMEMGR_MAX_PRICE_MULTIPLIER, mult);
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((y * MAP_W + x) * TILE_SIZE) as u32
    }

    fn set_all_water_flags(&mut self, flags: u8) {
        for y in 0..MAP_H {
            for x in 0..MAP_W {
                save_to_memory(self.tile_addr(x, y) + TILE_WATER_FLAGS_BYTE, flags);
            }
        }
    }
}

// ---- Standalone per-pole fixture ------------------------------------------------------------------------------------

struct Fixture {
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    _unit_vt: Box<[u32; UNIT_VTABLE_SLOTS]>,
    _unit_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    _building_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    unit_type: FakeObject<class::AnyEntityType>,
    building_type: FakeObject<class::AnyEntityType>,
    unit: FakeObject<class::AnyUnit>,
    building: FakeObject<class::ZtBuilding>,
    tile: FakeObject<class::BfTile>,
    special_bs: VanillaString,
    goal: BuildingTravelGoal,
}

impl Fixture {
    fn new(class: BuildingTravelGoalClass) -> Self {
        let goal_vt = make_goal_vtable();
        let unit_vt = make_unit_vtable();
        let unit_type_vt = make_type_vtable(fake_unit_type_is_cast_class as *const () as usize);
        let building_type_vt = make_type_vtable(fake_building_type_is_cast_class as *const () as usize);

        let mut unit_type = FakeObject::<class::AnyEntityType>::new();
        let mut building_type = FakeObject::<class::AnyEntityType>::new();
        let mut unit = FakeObject::<class::AnyUnit>::new();
        let mut building = FakeObject::<class::ZtBuilding>::new();
        let mut tile = FakeObject::<class::BfTile>::new();

        unit_type[0] = unit_type_vt.as_ptr() as u32;
        building_type[0] = building_type_vt.as_ptr() as u32;
        unit[0] = unit_vt.as_ptr() as u32;
        unit[(ENTITY_TYPE / 4) as usize] = unit_type.as_ptr() as u32;
        building[(ENTITY_TYPE / 4) as usize] = building_type.as_ptr() as u32;
        // Put building in quadrant 0 of `tile`, and point `unit.target_tile` to `tile`.
        tile[1] = building.as_ptr() as u32;
        tile[(TILE_GRID_X / 4) as usize] = 4;
        tile[(TILE_GRID_Y / 4) as usize] = 5;
        tile[(TILE_GRID_Z / 4) as usize] = 0;
        unit[(UNIT_TARGET_TILE / 4) as usize] = tile.as_ptr() as u32;

        let special_bs = VanillaString::from_bytes(b"bSwimEnter");

        let goal = live_support::allocate_raw(class.size());
        save_to_memory(goal.0, goal_vt.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, unit.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::COG_GOAL, unit.as_ptr() as u32 + 0x15c);
        save_to_memory(goal.0 + goal_offsets::ID, class.goal_type());
        save_to_memory(goal.0 + goal_offsets::TYPED_UNIT, unit.as_ptr() as u32);

        Self {
            _goal_vt: goal_vt,
            _unit_vt: unit_vt,
            _unit_type_vt: unit_type_vt,
            _building_type_vt: building_type_vt,
            unit_type,
            building_type,
            unit,
            building,
            tile,
            special_bs,
            goal,
        }
    }

    fn unit_addr(&self) -> u32 {
        self.unit.as_ptr() as u32
    }

    fn building_addr(&self) -> u32 {
        self.building.as_ptr() as u32
    }

    fn building_type_addr(&self) -> u32 {
        self.building_type.as_ptr() as u32
    }

    fn tile_addr(&self) -> u32 {
        self.tile.as_ptr() as u32
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = &self.unit_type;
        live_support::free_raw(self.goal);
    }
}

// ---- Test 1: Detours enabled ----------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalbuildingtravel_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDINGTRAVEL_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 19 {
        failures.push(format!("expected 19 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

// ---- Test 2: Constructors, getType, and scalar-deleting destructors -------------------------------------------------

pub(crate) fn run_ztgoalbuildingtravel_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDINGTRAVEL_LIFECYCLE_LIVE";
    let mut failures = Vec::new();
    let mut mgrs = FakeManagers::install();
    mgrs.set_clock(0x1234_5678);

    // Entrance & TargetBuilding: null unit, non-matching unit, matching unit.
    for class in [BuildingTravelGoalClass::Entrance, BuildingTravelGoalClass::TargetBuilding] {
        let match_tag = match class {
            BuildingTravelGoalClass::Entrance => RVA_TAG_ZTUNIT,
            BuildingTravelGoalClass::TargetBuilding => RVA_TAG_ZTANIMAL,
            BuildingTravelGoalClass::Return => unreachable!(),
        };
        let fx = Fixture::new(class);
        for (label, unit_arg, tags) in [
            ("null_unit", 0u32, vec![]),
            ("non_matching", fx.unit_addr(), vec![]),
            ("matching", fx.unit_addr(), vec![match_tag]),
        ] {
            {
                let mut g = reset_fake();
                g.unit_cast_tags = tags.clone();
            }
            let real = live_support::build_real(class, unit_arg, 42);
            let r_words = goal_words(real, class.size());
            let r_type = live_support::real_get_type(class, real);

            {
                let mut g = reset_fake();
                g.unit_cast_tags = tags;
            }
            let port = live_support::build_port(class, unit_arg, 42);
            let p_words = goal_words(port, class.size());
            let p_type = class.goal_type();

            if r_words != p_words || r_type != p_type {
                failures.push(format!("{class:?} ctor ({label}): real ({r_type:#x}, {r_words:#x?}), port ({p_type:#x}, {p_words:#x?})"));
            }

            // In-place destructor (flags = 0).
            let r_ret = live_support::real_destruct(class, real, 0);
            let p_ret = live_support::hooked_destruct(class, port, 0);
            let r_vt: u32 = get_from_memory(real.0);
            let p_vt: u32 = get_from_memory(port.0);
            let expected_vt = base() + BFGOAL_VTABLE_RVA;
            if r_ret != real.0 || p_ret != port.0 || r_vt != expected_vt || p_vt != expected_vt {
                failures.push(format!("{class:?} dtor(0) ({label}): vtables real={r_vt:#x} port={p_vt:#x} expected={expected_vt:#x}"));
            }

            // Deleting destructor (flags = 1).
            let r_del = live_support::real_destruct(class, real, 1);
            let p_del = live_support::hooked_destruct(class, port, 1);
            if r_del != real.0 || p_del != port.0 {
                failures.push(format!("{class:?} dtor(1) ({label}): returns real={r_del:#x} port={p_del:#x}"));
            }
        }
    }

    // Return constructor: all combinations of world.getType return, ZTBuilding cast, has_idle_behavior, views_exhibits.
    let fx = Fixture::new(BuildingTravelGoalClass::Return);
    for (label, has_btype, is_bldg_type, has_idle, views_ex) in [
        ("null_btype", false, false, 0u8, 0u8),
        ("non_bldg_btype", true, false, 1u8, 1u8),
        ("flags_00", true, true, 0u8, 0u8),
        ("flags_10", true, true, 1u8, 0u8),
        ("flags_01", true, true, 0u8, 1u8),
        ("flags_11", true, true, 1u8, 1u8),
    ] {
        save_to_memory(fx.building_type_addr() + BTYPE_HAS_IDLE_BEHAVIOR, has_idle);
        save_to_memory(fx.building_type_addr() + BTYPE_VIEWS_EXHIBITS, views_ex);

        let setup = || {
            let mut g = reset_fake();
            g.unit_cast_tags = vec![RVA_TAG_ZTUNIT];
            g.return_building_type_id = 77;
            g.world_get_type_ret = if has_btype { fx.building_type_addr() } else { 0 };
            if is_bldg_type {
                g.building_cast_tags = vec![RVA_TAG_ZTBUILDING];
            }
        };

        setup();
        let real = live_support::build_real(BuildingTravelGoalClass::Return, fx.unit_addr(), 0x82);
        let r_words = goal_words(real, BuildingTravelGoalClass::Return.size());
        let r_type = live_support::real_get_type(BuildingTravelGoalClass::Return, real);
        let r_calls = take_calls();

        setup();
        let port = live_support::build_port(BuildingTravelGoalClass::Return, fx.unit_addr(), 0x82);
        let p_words = goal_words(port, BuildingTravelGoalClass::Return.size());
        let p_type = BuildingTravelGoalClass::Return.goal_type();
        let p_calls = take_calls();

        if r_words != p_words || r_type != p_type || r_calls != p_calls {
            failures.push(format!(
                "Return ctor ({label}): real ({r_type:#x}, {r_words:#x?}, {r_calls:?}), port ({p_type:#x}, {p_words:#x?}, {p_calls:?})"
            ));
        }

        let r_del = live_support::real_destruct(BuildingTravelGoalClass::Return, real, 1);
        let p_del = live_support::hooked_destruct(BuildingTravelGoalClass::Return, port, 1);
        if r_del != real.0 || p_del != port.0 {
            failures.push(format!("Return dtor(1) ({label}): returns real={r_del:#x} port={p_del:#x}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

// ---- Test 3: ZTGoalBuildingEntrance (checkDone, decide, complete) ---------------------------------------------------

pub(crate) fn run_ztgoalbuildingentrance_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDINGENTRANCE_LIVE";
    let mut failures = Vec::new();
    let _intercepts = InterceptGuard::install();
    let mut mgrs = FakeManagers::install();

    // 1. checkDone
    for (label, reached) in [("not_reached", false), ("reached", true)] {
        let real_fx = Fixture::new(BuildingTravelGoalClass::Entrance);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Entrance);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.unit_addr() + UNIT_SHOW_TIMER, 0xdead_beefu32);
        }

        {
            let mut g = reset_fake();
            g.reached_target = reached;
            g.unit_cast_tags = vec![RVA_TAG_ZTUNIT];
        }
        live_support::real_entrance_check_done(real_fx.goal);
        let r_calls = take_calls();
        let r_timer: u32 = get_from_memory(real_fx.unit_addr() + UNIT_SHOW_TIMER);

        {
            let mut g = reset_fake();
            g.reached_target = reached;
            g.unit_cast_tags = vec![RVA_TAG_ZTUNIT];
        }
        port_fx.goal.entrance_check_done();
        let p_calls = take_calls();
        let p_timer: u32 = get_from_memory(port_fx.unit_addr() + UNIT_SHOW_TIMER);

        let expected_timer = if reached { get_from_memory(base() + RVA_SHOW_DEFAULT) } else { 0xdead_beef };
        if r_calls != p_calls || r_timer != p_timer || p_timer != expected_timer {
            failures.push(format!(
                "Entrance::checkDone ({label}): real ({r_timer:#x}, {r_calls:?}), port ({p_timer:#x}, {p_calls:?})"
            ));
        }
    }

    // 2. decide
    for (label, has_goal_tile, pos, is_bldg, get_path, special_bs, go_ok) in [
        ("has_tile", true, [128, 128, 0], true, true, false, true),
        ("oob_pos", false, [-64, 128, -1], true, true, false, true),
        ("no_bldg", false, [128, 128, -17], false, true, false, true),
        ("path_fail", false, [128, 192, -16], true, false, false, true),
        ("normal_go_fail", false, [128, 192, 0], true, true, false, false),
        ("normal_go_ok", false, [128, 192, 16], true, true, false, true),
        ("special_bs_fail", false, [128, 192, -1], true, true, true, false),
        ("special_bs_ok", false, [128, 192, 32], true, true, true, true),
    ] {
        let real_fx = Fixture::new(BuildingTravelGoalClass::Entrance);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Entrance);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.unit_addr() + UNIT_ENTRANCE_POS, pos[0]);
            save_to_memory(fx.unit_addr() + UNIT_ENTRANCE_POS + 4, pos[1]);
            save_to_memory(fx.unit_addr() + UNIT_ENTRANCE_POS + 8, pos[2]);
            save_to_memory(fx.unit_addr() + UNIT_SHOW_TIMER, 0x1111_2222u32);
        }

        let setup = |fx: &Fixture| {
            let mut g = reset_fake();
            g.goal_tile = if has_goal_tile { fx.tile_addr() } else { 0 };
            g.unit_cast_tags = vec![RVA_TAG_ZTUNIT];
            if is_bldg {
                g.building_cast_tags = vec![RVA_TAG_ZTBUILDING];
            }
            g.get_path_ret = get_path;
            g.has_special_enter_bs = special_bs;
            g.special_enter_bs_ptr = fx.special_bs.as_ptr() as u32;
            g.go_to_dest_ret = go_ok;
            g.go_to_dest_moving_ret = go_ok;
        };

        setup(&real_fx);
        live_support::real_entrance_decide(real_fx.goal);
        let r_calls = take_calls();
        let r_timer: u32 = get_from_memory(real_fx.unit_addr() + UNIT_SHOW_TIMER);

        setup(&port_fx);
        port_fx.goal.entrance_decide();
        let p_calls = take_calls();
        let p_timer: u32 = get_from_memory(port_fx.unit_addr() + UNIT_SHOW_TIMER);

        if r_calls != p_calls || r_timer != p_timer {
            failures.push(format!("Entrance::decide ({label}): real ({r_timer:#x}, {r_calls:?}), port ({p_timer:#x}, {p_calls:?})"));
        }
    }

    // 3. complete (covers null building, found=0 non-guest, found=1 free/fun/affordable/exact-price/overpriced)
    let saved_thought = goals_overrides::THOUGHT.lock().unwrap().replace(record_thought);
    // `one_up * one_up` is just above `two_up`, and rounds down to it in single precision: the game's x87 calls it dear,
    // wider arithmetic calls it affordable.
    let (one_up, two_up) = (f32::from_bits(0x3f80_0001), f32::from_bits(0x3f80_0002));
    for (label, has_bldg, found, charges, fun, is_guest, price_mult, base_price, actual_price, special_bs, dear) in [
        ("no_bldg", false, 0u8, 0u8, false, false, 2.0f32, 10.0f32, 10.0f32, false, false),
        ("full_non_guest", true, 0u8, 0u8, false, false, 2.0, 10.0, 10.0, false, false),
        ("found_no_charge", true, 1u8, 0u8, true, true, 2.0, 10.0, 50.0, false, false),
        ("found_charge_not_fun", true, 1u8, 1u8, false, true, 2.0, 10.0, 50.0, false, false),
        ("found_charge_non_guest", true, 1u8, 1u8, true, false, 2.0, 10.0, 50.0, false, false),
        ("found_affordable", true, 1u8, 1u8, true, true, 2.0, 10.0, 19.5, false, false),
        ("found_exact_price", true, 1u8, 1u8, true, true, 2.0, 10.0, 20.0, false, true),
        ("found_overpriced", true, 1u8, 1u8, true, true, 2.0, 10.0, 50.0, false, true),
        ("found_overpriced_enter_bs", true, 1u8, 1u8, true, true, 2.0, 10.0, 50.0, true, true),
        ("found_price_rounds_to_dear", true, 1u8, 1u8, true, true, one_up, one_up, two_up, false, true),
    ] {
        mgrs.set_price_mult(price_mult);
        let real_fx = Fixture::new(BuildingTravelGoalClass::Entrance);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Entrance);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.building_type_addr() + BTYPE_CHARGES_ADMISSION, charges);
            save_to_memory(fx.building_type_addr() + BTYPE_BASE_PRICE, base_price);
            save_to_memory(fx.building_addr() + BUILDING_PRICE, actual_price);
            save_to_memory(fx.unit_type.as_ptr() as u32 + GUEST_TYPE_ANGRY_PRICE, 0x1234_5678u32);
        }

        let setup = |fx: &Fixture| {
            let mut g = reset_fake();
            g.check_building_ret = if has_bldg { fx.building_addr() } else { 0 };
            g.check_building_found = found;
            g.building_cast_tags = vec![RVA_TAG_ZTBUILDING];
            g.is_fun_satisfier_ret = fun;
            g.has_special_enter_bs = special_bs;
            if is_guest {
                g.unit_cast_tags = vec![RVA_TAG_ZTUNIT, RVA_TAG_ZTGUEST];
            } else {
                g.unit_cast_tags = vec![RVA_TAG_ZTUNIT];
            }
        };

        setup(&real_fx);
        live_support::real_entrance_complete(real_fx.goal);
        let r_calls = take_calls();
        let r_sites = visited_sites(real_fx.unit_addr());

        setup(&port_fx);
        port_fx.goal.entrance_complete();
        let p_calls = take_calls();
        let p_sites = visited_sites(port_fx.unit_addr());

        if r_calls != p_calls || r_sites != p_sites {
            failures.push(format!("Entrance::complete ({label}): real {r_calls:?} {r_sites:?}, port {p_calls:?} {p_sites:?}"));
        }
        if r_calls.iter().any(|call| call.starts_with("unit.moodChange")) != dear {
            failures.push(format!("Entrance::complete ({label}): vanilla was expected to find the price dear: {dear}"));
        }
    }
    *goals_overrides::THOUGHT.lock().unwrap() = saved_thought;

    finish_test(test_name, failures, failure_log)
}

/// The visited-site counter and records of the guest at `unit`.
fn visited_sites(unit: u32) -> (u16, Vec<u32>) {
    let (begin, end): (u32, u32) = (get_from_memory(unit + guest_offsets::VISITED_SITES), get_from_memory(unit + guest_offsets::VISITED_SITES + 4));
    (get_from_memory(unit + crate::ztguest::guest_offsets::SITES_VISITED), (begin..end).step_by(4).map(get_from_memory::<u32>).collect())
}

// ---- Test 4: ZTGoalBuildingReturn (init, invalidateTarget, checkDone, decide, complete) -----------------------------

pub(crate) fn run_ztgoalbuildingreturn_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDINGRETURN_LIVE";
    let mut failures = Vec::new();
    let _intercepts = InterceptGuard::install();
    let mut mgrs = FakeManagers::install();
    let rng_addr = base() + RVA_GAME_RNG;
    let saved_rng: u32 = get_from_memory(rng_addr);

    // 1. init
    for (label, has_target, is_bldg) in [("null", false, false), ("non_bldg", true, false), ("bldg", true, true)] {
        let real_fx = Fixture::new(BuildingTravelGoalClass::Return);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Return);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.building_type_addr() + BTYPE_NUM_RETURN_MOVES, 5i32);
        }

        let setup = |fx: &Fixture| {
            let mut g = reset_fake();
            g.target_entity = if has_target { fx.building_addr() } else { 0 };
            if is_bldg {
                g.building_cast_tags = vec![RVA_TAG_ZTBUILDING];
            }
        };

        setup(&real_fx);
        let r_ret = live_support::real_return_init(real_fx.goal);
        let r_moves: i32 = get_from_memory(real_fx.goal.0 + goal_offsets::RETURN_MOVES_REMAINING);

        setup(&port_fx);
        let p_ret = port_fx.goal.return_init();
        let p_moves: i32 = get_from_memory(port_fx.goal.0 + goal_offsets::RETURN_MOVES_REMAINING);

        if r_ret != p_ret || r_moves != p_moves {
            failures.push(format!("Return::init ({label}): real ({r_ret}, {r_moves}), port ({p_ret}, {p_moves})"));
        }
    }

    // 2. invalidateTarget
    for (label, has_target, is_bldg, has_members) in [
        ("null", false, false, 0u8),
        ("non_bldg", true, false, 1u8),
        ("bldg_no_members", true, true, 0u8),
        ("bldg_has_members", true, true, 1u8),
    ] {
        let real_fx = Fixture::new(BuildingTravelGoalClass::Return);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Return);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.building_type_addr() + BTYPE_HAS_MEMBERS, has_members);
        }

        let setup = |fx: &Fixture| {
            let mut g = reset_fake();
            g.target_entity = if has_target { fx.building_addr() } else { 0 };
            if is_bldg {
                g.building_cast_tags = vec![RVA_TAG_ZTBUILDING];
            }
        };

        setup(&real_fx);
        live_support::real_return_invalidate_target(real_fx.goal);
        let r_calls = take_calls();

        setup(&port_fx);
        port_fx.goal.return_invalidate_target();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("Return::invalidateTarget ({label}): real {r_calls:?}, port {p_calls:?}"));
        }
    }

    // 3. checkDone
    for (label, has_idle, is_idling, clock, end_time, reached, moves) in [
        ("idle_expired_moves_neg", 1u8, 1u8, 100u32, 100u32, false, -1i32),
        ("idle_expired_moves_pos", 1u8, 1u8, 105u32, 100u32, false, 2i32),
        ("idle_not_expired_reached", 1u8, 1u8, 99u32, 100u32, true, -1i32),
        ("idle_not_expired_not_reached", 1u8, 1u8, 99u32, 100u32, false, -1i32),
        ("not_idling_reached_neg", 1u8, 0u8, 50u32, 100u32, true, -1i32),
        ("not_idling_reached_zero", 0u8, 0u8, 50u32, 100u32, true, 0i32),
        ("not_idling_not_reached", 0u8, 0u8, 50u32, 100u32, false, -1i32),
    ] {
        mgrs.set_clock(clock);
        let real_fx = Fixture::new(BuildingTravelGoalClass::Return);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Return);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_HAS_IDLE_BEHAVIOR, has_idle);
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_IS_IDLING, is_idling);
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_IDLE_END_TIME, end_time);
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_MOVES_REMAINING, moves);
        }

        {
            let mut g = reset_fake();
            g.reached_target = reached;
        }
        live_support::real_return_check_done(real_fx.goal);
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.reached_target = reached;
        }
        port_fx.goal.return_check_done();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("Return::checkDone ({label}): real {r_calls:?}, port {p_calls:?}"));
        }
    }

    // 4. decide
    mgrs.set_clock(500);
    mgrs.set_all_water_flags(0x1);
    for (label, has_goal_tile, has_idle, is_idling, moves, views_ex, can_walk, path_ok, fail_count) in [
        ("already_has_tile", true, 0u8, 0u8, 3i32, 0u8, true, true, 0usize),
        ("enter_idle", false, 1u8, 0u8, 3i32, 1u8, true, true, 0usize),
        ("idle_last_move_walks", false, 1u8, 0u8, 1i32, 0u8, true, true, 0usize),
        ("random_walk_range10", false, 0u8, 0u8, 2i32, 0u8, true, true, 0usize),
        ("random_walk_range6", false, 1u8, 1u8, 3i32, 0u8, true, true, 0usize),
        ("fallback_succeeds", false, 0u8, 0u8, 2i32, 0u8, true, true, 20usize),
        ("fallback_fails_done", false, 0u8, 0u8, 2i32, 0u8, false, false, 0usize),
    ] {
        let real_fx = Fixture::new(BuildingTravelGoalClass::Return);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Return);
        let center_tile = mgrs.tile_addr(5, 5);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.unit_addr() + ENTITY_POS, 5 * 64 + 32);
            save_to_memory(fx.unit_addr() + ENTITY_POS + 4, 5 * 64 + 32);
            save_to_memory(fx.unit_addr() + ENTITY_POS + 8, 0i32);
            save_to_memory(fx.unit_addr() + ENTITY_TILE, center_tile);
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_HAS_IDLE_BEHAVIOR, has_idle);
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_IS_IDLING, is_idling);
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_MOVES_REMAINING, moves);
            save_to_memory(fx.goal.0 + goal_offsets::RETURN_VIEWS_EXHIBITS, views_ex);
        }

        let seed = 0x1357_9bdfu32;
        let setup = |fx: &Fixture| {
            save_to_memory(rng_addr, seed);
            let mut g = reset_fake();
            g.goal_tile = if has_goal_tile { center_tile } else { 0 };
            g.can_walk_tile = can_walk;
            g.get_path_to_tile_ret = path_ok;
            g.get_path_to_tile_fail_count = fail_count;
            g.special_enter_bs_ptr = fx.special_bs.as_ptr() as u32;
            g.go_to_dest_ret = true;
            g.unit_cast_tags = vec![RVA_TAG_ZTUNIT];
        };

        setup(&real_fx);
        live_support::real_return_decide(real_fx.goal);
        let r_calls = take_calls();
        let r_rng: u32 = get_from_memory(rng_addr);
        let r_words = goal_words(real_fx.goal, BuildingTravelGoalClass::Return.size());

        setup(&port_fx);
        port_fx.goal.return_decide();
        let p_calls = take_calls();
        let p_rng: u32 = get_from_memory(rng_addr);
        let p_words = goal_words(port_fx.goal, BuildingTravelGoalClass::Return.size());

        // Compare Return-specific fields (`+0x18..+0x24`, words 6..9), RNG state, and call trace.
        if r_calls != p_calls || r_rng != p_rng || r_words[6..9] != p_words[6..9] {
            failures.push(format!(
                "Return::decide ({label}): real (rng={r_rng:#x}, fields={:#x?}, calls={r_calls:?}), port (rng={p_rng:#x}, fields={:#x?}, calls={p_calls:?})",
                &r_words[6..9],
                &p_words[6..9],
            ));
        }
    }

    // 5. complete
    for (label, returned) in [("returned_true", true), ("returned_false", false)] {
        let real_fx = Fixture::new(BuildingTravelGoalClass::Return);
        let port_fx = Fixture::new(BuildingTravelGoalClass::Return);

        {
            let mut g = reset_fake();
            g.on_return_complete = returned;
        }
        live_support::real_return_complete(real_fx.goal);
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.on_return_complete = returned;
        }
        port_fx.goal.return_complete();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("Return::complete ({label}): real {r_calls:?}, port {p_calls:?}"));
        }
    }

    save_to_memory(rng_addr, saved_rng);
    finish_test(test_name, failures, failure_log)
}

// ---- Test 5: ZTGoalTargetBuilding (checkDone, complete) -------------------------------------------------------------

pub(crate) fn run_ztgoaltargetbuilding_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALTARGETBUILDING_LIVE";
    let mut failures = Vec::new();

    // 1. checkDone
    for (label, same_tile) in [("different_tile", false), ("same_tile", true)] {
        let real_fx = Fixture::new(BuildingTravelGoalClass::TargetBuilding);
        let port_fx = Fixture::new(BuildingTravelGoalClass::TargetBuilding);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.unit_addr() + ENTITY_TILE, fx.tile_addr());
        }

        {
            let mut g = reset_fake();
            g.goal_tile = if same_tile { real_fx.tile_addr() } else { 0 };
        }
        live_support::real_target_building_check_done(real_fx.goal);
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.goal_tile = if same_tile { port_fx.tile_addr() } else { 0 };
        }
        port_fx.goal.target_building_check_done();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("TargetBuilding::checkDone ({label}): real {r_calls:?}, port {p_calls:?}"));
        }
    }

    // 2. complete
    let real_fx = Fixture::new(BuildingTravelGoalClass::TargetBuilding);
    let port_fx = Fixture::new(BuildingTravelGoalClass::TargetBuilding);
    for fx in [&real_fx, &port_fx] {
        save_to_memory::<u8>(fx.unit_addr() + crate::ztanimal::animal_offsets::TARGETING_BUILDING, 1);
    }

    drop(reset_fake());
    live_support::real_target_building_complete(real_fx.goal);
    let r_calls = take_calls();
    let r_flag: u8 = get_from_memory(real_fx.unit_addr() + crate::ztanimal::animal_offsets::TARGETING_BUILDING);

    drop(reset_fake());
    port_fx.goal.target_building_complete();
    let p_calls = take_calls();
    let p_flag: u8 = get_from_memory(port_fx.unit_addr() + crate::ztanimal::animal_offsets::TARGETING_BUILDING);

    if r_calls != p_calls || r_flag != 0 || p_flag != 0 {
        failures.push(format!(
            "TargetBuilding::complete: real (flag={r_flag}, {r_calls:?}), port (flag={p_flag}, {p_calls:?})"
        ));
    }

    finish_test(test_name, failures, failure_log)
}
