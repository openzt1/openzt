//! Live reimplementation-comparison tests for `ztgoalwater.rs`
//! (`ZTGoalSurfaceBreath`, `ZTGoalWaterDrown`, `ZTGoalWaterRecover`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`WaterGoal::*`) against
//! identical standalone fixtures with recording vtables, pinned RNG seeds, and scoped intercepts/stubs.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};

use openzt_detour::generated::{
    bfmap::CAN_ADD_ENTITY as BFMAP_CAN_ADD_ENTITY,
    standalone::OK_TO_TELEPORT_TO,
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
    ztaimgr::live_support::{intercept as ztaimgr_intercept, TargetList, VanillaPool},
    ztgoalwater::{goal_offsets, live_support, WaterGoal, WaterGoalClass},
    ztguest::live_support::intercept as ztguest_intercept,
    ztunit::live_support::intercept as ztunit_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GAME_RNG: u32 = 0x0023_8060;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x2b0 / 4;
const TYPE_VTABLE_SLOTS: usize = 0x40 / 4;

const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_POS: u32 = 0x114;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_TARGET_LIST: u32 = 0x154;
const UNIT_FIELD_22C: u32 = 0x22c;
const UNIT_FLAG_24C: u32 = 0x24c;
const GUEST_COMPANION_320: u32 = 0x320;
const GUEST_COMPANION_324: u32 = 0x324;
const ANIMAL_BREATH: u32 = 0x360;
const ANIMAL_FLAG_3A4: u32 = 0x3a4;
const ANIMAL_TYPE_MAX_BREATH: u32 = 0x208;

const TILE_GRID_POS: u32 = 0x34;
const TILE_WATER_FLAGS: u32 = 0x83;
const TILE_IN_ZOO_FLAG: u32 = 0x85;
const TILE_STRIDE: usize = 0x8c;

const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: WaterGoal, class: WaterGoalClass) -> Vec<u32> {
    (0..class.size() / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    has_target: bool,
    reached_target: bool,
    goal_tile: u32,
    needs_surface_breath: bool,
    current_tank: u32,
    find_surface_pos_ok: bool,
    surface_pos: [i32; 3],
    get_path_ok: bool,
    get_path_tile_ok: bool,
    go_to_dest_ok: bool,
    go_to_dest_named_ok: bool,
    set_bs_ok: bool,
    can_enter_tile_ok: bool,
    can_add_entity_ok: bool,
    random_walk_ok: bool,
    special_bs_ptr: u32,
    cast_tags: Vec<u32>,
}

static OK_TO_TELEPORT_TILE: AtomicU32 = AtomicU32::new(0);

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    has_target: false,
    reached_target: false,
    goal_tile: 0,
    needs_surface_breath: false,
    current_tank: 0,
    find_surface_pos_ok: false,
    surface_pos: [0; 3],
    get_path_ok: false,
    get_path_tile_ok: false,
    go_to_dest_ok: false,
    go_to_dest_named_ok: false,
    set_bs_ok: false,
    can_enter_tile_ok: false,
    can_add_entity_ok: false,
    random_walk_ok: false,
    special_bs_ptr: 0,
    cast_tags: Vec::new(),
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    OK_TO_TELEPORT_TILE.store(0, Ordering::Relaxed);
    let mut g = FAKE.lock().unwrap();
    *g = FakeState::default();
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Recording fake vtables -----------------------------------------------------------------------------------------

unsafe extern "thiscall" fn fake_goal_reset(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.reset({goal_id:#x}, {target_id}, {tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: bool) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_set_goal_tile(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.setGoalTile({tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clear()".to_string());
}

unsafe extern "thiscall" fn fake_goal_clear_target(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clearTarget()".to_string());
}

unsafe extern "thiscall" fn fake_goal_get_goal_tile(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn fake_goal_has_target(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().has_target)
}

unsafe extern "thiscall" fn fake_goal_reached_target(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().reached_target)
}

unsafe extern "thiscall" fn fake_unit_set_visible(_this: u32, vis: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setVisible({vis})"));
}

unsafe extern "thiscall" fn fake_unit_on_drown_teleport(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.onDrownTeleport()".to_string());
}

unsafe extern "thiscall" fn fake_unit_can_enter_tile(_this: u32, tile: u32, flag: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let ok = g.can_enter_tile_ok;
    g.calls.push(format!("unit.canEnterTile({tile:#x}, {flag})={ok}"));
    u32::from(ok)
}

unsafe extern "thiscall" fn fake_unit_clear_goal(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.clearGoal()".to_string());
}

unsafe extern "thiscall" fn fake_unit_on_water_exit(_this: u32, a: u32, b: u32, c: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.onWaterExit({a}, {b}, {c})"));
}

unsafe extern "thiscall" fn fake_unit_set_target_tile(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setTargetTile({tile:#x})"));
}

unsafe extern "thiscall" fn fake_unit_set_move_mode(_this: u32, str_ptr: u32) {
    let name = String::from_utf8_lossy(&vanilla_string::object_bytes(str_ptr)).into_owned();
    FAKE.lock().unwrap().calls.push(format!("unit.setMoveMode({name:?})"));
}

unsafe extern "thiscall" fn fake_unit_find_surface_pos(_this: u32, out_pos: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let pos = g.surface_pos;
    let ok = g.find_surface_pos_ok;
    save_to_memory(out_pos, pos[0]);
    save_to_memory(out_pos + 4, pos[1]);
    save_to_memory(out_pos + 8, pos[2]);
    g.calls.push(format!("unit.findSurfacePos()={ok}"));
    u32::from(ok)
}

unsafe extern "thiscall" fn fake_unit_get_current_tank(_this: u32, arg: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let tank = g.current_tank;
    g.calls.push(format!("unit.getCurrentTank({arg})={tank:#x}"));
    tank
}

unsafe extern "thiscall" fn fake_animal_reset_surface(_this: u32) {
    FAKE.lock().unwrap().calls.push("animal.resetSurface()".to_string());
}

unsafe extern "thiscall" fn fake_animal_needs_surface_breath(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let ok = g.needs_surface_breath;
    g.calls.push(format!("animal.needsSurfaceBreath()={ok}"));
    u32::from(ok)
}

unsafe extern "thiscall" fn fake_unit_set_entering(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setEntering({flag})"));
}

unsafe extern "thiscall" fn fake_unit_set_water_flag(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setWaterFlag({flag})"));
}

unsafe extern "thiscall" fn fake_unit_set_special_bs(_this: u32, str_ptr: u32) {
    let name = String::from_utf8_lossy(&vanilla_string::object_bytes(str_ptr)).into_owned();
    FAKE.lock().unwrap().calls.push(format!("unit.setSpecialBS({name:?})"));
}

unsafe extern "thiscall" fn fake_unit_get_special_bs(_this: u32) -> u32 {
    FAKE.lock().unwrap().special_bs_ptr
}

unsafe extern "thiscall" fn fake_type_is_cast_class(_this: u32, tag_ptr: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().cast_tags.contains(&tag_ptr))
}

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x2c / 4] = fake_goal_reset as *const () as u32;
    vt[0x48 / 4] = fake_goal_set_done as *const () as u32;
    vt[0x4c / 4] = fake_goal_set_goal_tile as *const () as u32;
    vt[0x5c / 4] = fake_goal_clear as *const () as u32;
    vt[0x60 / 4] = fake_goal_clear_target as *const () as u32;
    vt[0x6c / 4] = fake_goal_get_goal_tile as *const () as u32;
    vt[0x7c / 4] = fake_goal_has_target as *const () as u32;
    vt[0x84 / 4] = fake_goal_reached_target as *const () as u32;
    vt
}

fn make_unit_vtable() -> Box<[u32; UNIT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; UNIT_VTABLE_SLOTS]);
    vt[0xcc / 4] = fake_unit_set_visible as *const () as u32;
    vt[0x13c / 4] = fake_unit_on_drown_teleport as *const () as u32;
    vt[0x168 / 4] = fake_unit_can_enter_tile as *const () as u32;
    vt[0x174 / 4] = fake_unit_clear_goal as *const () as u32;
    vt[0x198 / 4] = fake_unit_on_water_exit as *const () as u32;
    vt[0x1a8 / 4] = fake_unit_set_target_tile as *const () as u32;
    vt[0x1b0 / 4] = fake_unit_set_move_mode as *const () as u32;
    vt[0x1f4 / 4] = fake_unit_find_surface_pos as *const () as u32;
    vt[0x250 / 4] = fake_unit_get_current_tank as *const () as u32;
    vt[0x258 / 4] = fake_animal_reset_surface as *const () as u32;
    vt[0x268 / 4] = fake_animal_needs_surface_breath as *const () as u32;
    vt[0x274 / 4] = fake_unit_set_entering as *const () as u32;
    vt[0x294 / 4] = fake_unit_set_water_flag as *const () as u32;
    vt[0x29c / 4] = fake_unit_set_special_bs as *const () as u32;
    vt[0x2a0 / 4] = fake_unit_get_special_bs as *const () as u32;
    vt
}

fn make_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = fake_type_is_cast_class as *const () as u32;
    vt
}

// ---- Intercepts & temporary stubs -----------------------------------------------------------------------------------

fn intercept_get_path(_unit: u32, pos: u32, flag: u32) -> Option<bool> {
    let p = [get_from_memory::<i32>(pos), get_from_memory::<i32>(pos + 4), get_from_memory::<i32>(pos + 8)];
    let mut g = FAKE.lock().unwrap();
    let ok = g.get_path_ok;
    g.calls.push(format!("unit.getPath({p:?}, {flag})={ok}"));
    Some(ok)
}

fn intercept_get_path_tile(_unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let ok = g.get_path_tile_ok;
    g.calls.push(format!("unit.getPathTile({tile:#x}, {flag})={ok}"));
    Some(ok)
}

fn intercept_go_to_dest_named(_unit: u32, name_ptr: u32, call_flag: u32, force: i8) -> Option<bool> {
    let name = String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr)).into_owned();
    let mut g = FAKE.lock().unwrap();
    let ok = g.go_to_dest_named_ok;
    g.calls.push(format!("unit.goToDestNamed({name:?}, {call_flag}, {force})={ok}"));
    Some(ok)
}

fn intercept_go_to_dest_moving(_unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let ok = g.go_to_dest_ok;
    g.calls.push(format!("unit.goToDest({run}, {force})={ok}"));
    Some(ok)
}

fn intercept_random_walk(_ai_mgr: u32, _unit: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let ok = g.random_walk_ok;
    g.calls.push(format!("aiMgr.fRandomWalk()={ok}"));
    Some(ok)
}

fn override_set_bs(_entity: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let name = String::from_utf8_lossy(&vanilla_string::range_bytes(begin, end)).into_owned();
    let mut g = FAKE.lock().unwrap();
    let ok = g.set_bs_ok;
    g.calls.push(format!("entity.setBS({name:?}, {call_flag}, {force}, {clear_mode})={ok}"));
    Some(ok)
}

fn intercept_zoo_msg(_unit: u32, id: u32, kind: i32, tile: u32, a: u32, b: u8) -> bool {
    FAKE.lock().unwrap().calls.push(format!("unit.fZooMessageTile({id:#x}, {kind}, {tile:#x}, {a}, {b})"));
    true
}

fn intercept_guest_thought(_guest: u32, id: u32, a: u32, b: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("guest.fGuestThought({id:#x}, {a:#x}, {b:#x})"));
    true
}

fn intercept_teleport(_unit: u32, tile: u32) -> Option<bool> {
    FAKE.lock().unwrap().calls.push(format!("unit.teleport({tile:#x})"));
    Some(true)
}

unsafe extern "cdecl" fn stub_ok_to_teleport_to(tile: *const u32) -> bool {
    let target = OK_TO_TELEPORT_TILE.load(Ordering::Relaxed);
    target != 0 && (tile as u32) == target
}

unsafe extern "thiscall" fn stub_can_add_entity(_map: *const u32, _unit: *const u32, pos: *const i32, a: bool, b: *const u32) -> bool {
    let p = [get_from_memory::<i32>(pos as u32), get_from_memory::<i32>(pos as u32 + 4), get_from_memory::<i32>(pos as u32 + 8)];
    let mut g = FAKE.lock().unwrap();
    let ok = g.can_add_entity_ok;
    g.calls.push(format!("map.canAddEntity({p:?}, {a}, {b:?})={ok}"));
    ok
}

struct StubGuard {
    _ok_tp: GenericDetour<unsafe extern "cdecl" fn(*const u32) -> bool>,
    _can_add: GenericDetour<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, bool, *const u32) -> bool>,
}

impl StubGuard {
    fn install() -> Self {
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(intercept_get_path);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(intercept_get_path_tile);
        bfunit_intercept::GO_TO_DEST.lock().unwrap().push(intercept_go_to_dest_named);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(intercept_go_to_dest_moving);
        *bfunit_intercept::TELEPORT.lock().unwrap() = Some(intercept_teleport);
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = Some(intercept_random_walk);
        *ztunit_intercept::F_ZOO_MESSAGE_TILE.lock().unwrap() = Some(intercept_zoo_msg);
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = Some(intercept_guest_thought);
        *set_bs_override::HOOK.lock().unwrap() = Some(override_set_bs);
        unsafe {
            let ok_tp = GenericDetour::new(OK_TO_TELEPORT_TO.original(), stub_ok_to_teleport_to).unwrap();
            ok_tp.enable().unwrap();
            let can_add = GenericDetour::new(BFMAP_CAN_ADD_ENTITY.original(), stub_can_add_entity).unwrap();
            can_add.enable().unwrap();
            Self { _ok_tp: ok_tp, _can_add: can_add }
        }
    }
}

impl Drop for StubGuard {
    fn drop(&mut self) {
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        bfunit_intercept::GO_TO_DEST.lock().unwrap().clear();
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        *bfunit_intercept::TELEPORT.lock().unwrap() = None;
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = None;
        *ztunit_intercept::F_ZOO_MESSAGE_TILE.lock().unwrap() = None;
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

// ---- Scoped fake world/map + RNG guard ------------------------------------------------------------------------------

struct WorldGuard {
    saved_world: u32,
    saved_ai: u32,
    saved_rng: u32,
    _world: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    _ai: Box<[u32; vanilla::ZT_AI_MGR / 4]>,
    tiles: Vec<u32>,
    width: i32,
    height: i32,
}

impl WorldGuard {
    fn new(width: i32, height: i32) -> Self {
        let count = (width * height) as usize;
        let mut tiles = vec![0u32; count * (TILE_STRIDE / 4)];
        for ty in 0..height {
            for tx in 0..width {
                let addr = tiles.as_mut_ptr() as u32 + ((ty * width + tx) as usize * TILE_STRIDE) as u32;
                save_to_memory(addr + TILE_GRID_POS, tx);
                save_to_memory(addr + TILE_GRID_POS + 4, ty);
                save_to_memory(addr + TILE_GRID_POS + 8, 0i32);
                // Bit 0x10 of +0x85 marks tile as in-zoo (checked by BFTile::isInZoo).
                save_to_memory(addr + TILE_IN_ZOO_FLAG, 0x10u8);
            }
        }
        let mut world = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let world_addr = world.as_mut_ptr() as u32;
        let map_addr = world_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, width);
        save_to_memory(map_addr + MAP_HEIGHT, height);
        save_to_memory(map_addr + MAP_TILES, tiles.as_ptr() as u32);

        let ai = Box::new([0u32; vanilla::ZT_AI_MGR / 4]);
        let saved_world: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
        let saved_ai: u32 = get_from_memory(base() + RVA_GLOBAL_ZTAIMGR);
        let saved_rng: u32 = get_from_memory(base() + RVA_GAME_RNG);
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, world_addr);
        save_to_memory(base() + RVA_GLOBAL_ZTAIMGR, ai.as_ptr() as u32);

        Self {
            saved_world,
            saved_ai,
            saved_rng,
            _world: world,
            _ai: ai,
            tiles,
            width,
            height,
        }
    }

    fn tile_addr(&self, tx: i32, ty: i32) -> u32 {
        assert!(tx >= 0 && ty >= 0 && tx < self.width && ty < self.height);
        self.tiles.as_ptr() as u32 + ((ty * self.width + tx) as usize * TILE_STRIDE) as u32
    }

    fn set_water(&mut self, tx: i32, ty: i32, in_water: bool) {
        let addr = self.tile_addr(tx, ty);
        save_to_memory(addr + TILE_WATER_FLAGS, u8::from(in_water));
    }

    fn set_in_zoo(&mut self, tx: i32, ty: i32, in_zoo: bool) {
        let addr = self.tile_addr(tx, ty);
        let cur: u8 = get_from_memory(addr + TILE_IN_ZOO_FLAG);
        let next = if in_zoo { cur | 0x10 } else { cur & !0x10 };
        save_to_memory(addr + TILE_IN_ZOO_FLAG, next);
    }
}

impl Drop for WorldGuard {
    fn drop(&mut self) {
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, self.saved_world);
        save_to_memory(base() + RVA_GLOBAL_ZTAIMGR, self.saved_ai);
        save_to_memory(base() + RVA_GAME_RNG, self.saved_rng);
    }
}

// ---- Fixture --------------------------------------------------------------------------------------------------------

struct Fixture {
    goal: WaterGoal,
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    unit: Box<[u32; 0x3c0 / 4]>,
    _unit_vt: Box<[u32; UNIT_VTABLE_SLOTS]>,
    unit_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    _unit_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    sentinel: Box<[u32; 5]>,
    bs_buf: Vec<u8>,
}

impl Fixture {
    fn new(class: WaterGoalClass) -> Self {
        let goal_vt = make_goal_vtable();
        let unit_vt = make_unit_vtable();
        let unit_type_vt = make_type_vtable();

        let mut unit_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        save_to_memory(unit_type.as_mut_ptr() as u32, unit_type_vt.as_ptr() as u32);
        save_to_memory(unit_type.as_mut_ptr() as u32 + ANIMAL_TYPE_MAX_BREATH, 0x42C8_0000u32); // 100.0f

        let mut sentinel = Box::new([0u32; 5]);
        let sentinel_addr = sentinel.as_mut_ptr() as u32;
        sentinel[0] = sentinel_addr;
        sentinel[1] = sentinel_addr;

        let mut unit = Box::new([0u32; 0x3c0 / 4]);
        let unit_addr = unit.as_mut_ptr() as u32;
        save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
        save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);
        save_to_memory(unit_addr + UNIT_TARGET_LIST, sentinel_addr);
        save_to_memory(unit_addr + UNIT_FLAG_24C, 1u8);
        save_to_memory(unit_addr + ANIMAL_FLAG_3A4, 1u8);
        save_to_memory(unit_addr + UNIT_FIELD_22C, 99u32);
        save_to_memory(unit_addr + ANIMAL_BREATH, 0x3F80_0000u32); // 1.0f

        let goal = live_support::allocate_raw(class);
        save_to_memory(goal.0, goal_vt.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, unit_addr);
        save_to_memory(goal.0 + goal_offsets::COG_GOAL, unit_addr + 0x15c);
        save_to_memory(goal.0 + goal_offsets::ID, class.goal_type());
        save_to_memory(goal.0 + goal_offsets::ZT_UNIT, unit_addr);
        if class == WaterGoalClass::WaterRecover {
            save_to_memory(goal.0 + goal_offsets::RECOVER_ATTEMPTS, 3i32);
        }

        Self {
            goal,
            _goal_vt: goal_vt,
            unit,
            _unit_vt: unit_vt,
            unit_type,
            _unit_type_vt: unit_type_vt,
            sentinel,
            bs_buf: Vec::new(),
        }
    }

    fn unit_addr(&self) -> u32 {
        self.unit.as_ptr() as u32
    }

    fn set_unit_tile_pos(&mut self, tx: i32, ty: i32) {
        save_to_memory(self.unit_addr() + ENTITY_POS, tx * 64 + 32);
        save_to_memory(self.unit_addr() + ENTITY_POS + 4, ty * 64 + 32);
        save_to_memory(self.unit_addr() + ENTITY_POS + 8, 0i32);
    }

    fn set_unit_bs(&mut self, name: &[u8]) {
        self.bs_buf = name.to_vec();
        let begin = if self.bs_buf.is_empty() { 0 } else { self.bs_buf.as_ptr() as u32 };
        let end = begin + self.bs_buf.len() as u32;
        save_to_memory(self.unit_addr() + ENTITY_BS_NAME, begin);
        save_to_memory(self.unit_addr() + ENTITY_BS_NAME + 4, end);
        save_to_memory(self.unit_addr() + ENTITY_BS_NAME + 8, end);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe { TargetList::of_unit(self.unit_addr()).clear(&mut VanillaPool) };
        live_support::free_raw(self.goal);
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalwater_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALWATER_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 19 {
        failures.push(format!("expected 19 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} is not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalwater_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALWATER_LIFECYCLE_LIVE";
    let mut failures = Vec::new();
    let saved_rng: u32 = get_from_memory(base() + RVA_GAME_RNG);

    let unit_vt = make_unit_vtable();
    let unit_type_vt = make_type_vtable();
    let mut unit_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    save_to_memory(unit_type.as_mut_ptr() as u32, unit_type_vt.as_ptr() as u32);
    let mut unit = Box::new([0u32; vanilla::ZT_ANIMAL / 4]);
    let unit_addr = unit.as_mut_ptr() as u32;
    save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
    save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);

    let animal_tag = base() + RVA_TAG_ZTANIMAL;
    let unit_tag = base() + RVA_TAG_ZTUNIT;

    for class in WaterGoalClass::ALL {
        let cases: Vec<(&str, u32, Vec<u32>)> = match class {
            WaterGoalClass::SurfaceBreath => vec![
                ("null_unit", 0, vec![]),
                ("non_animal", unit_addr, vec![]),
                ("animal", unit_addr, vec![animal_tag]),
            ],
            WaterGoalClass::WaterDrown => vec![
                ("null_unit", 0, vec![]),
                ("non_ztunit", unit_addr, vec![]),
                ("ztunit", unit_addr, vec![unit_tag]),
            ],
            // Vanilla ZTGoalWaterRecover ctor dereferences zt_unit unconditionally when calling slot +0x274.
            WaterGoalClass::WaterRecover => vec![("ztunit", unit_addr, vec![unit_tag])],
        };
        for (label, unit_arg, tags) in cases {
            reset_fake().cast_tags = tags.clone();
            save_to_memory(base() + RVA_GAME_RNG, 0x1234_5678u32);
            let real = live_support::build_real(class, unit_arg, 99);
            let real_rng: u32 = get_from_memory(base() + RVA_GAME_RNG);
            let rc = take_calls();

            reset_fake().cast_tags = tags;
            save_to_memory(base() + RVA_GAME_RNG, 0x1234_5678u32);
            let port = live_support::build_port(class, unit_arg, 99);
            let port_rng: u32 = get_from_memory(base() + RVA_GAME_RNG);
            let pc = take_calls();

            if goal_words(real, class) != goal_words(port, class) || rc != pc || real_rng != port_rng {
                failures.push(format!(
                    "{class:?} ctor {label}: real=({:x?},{rc:?},{real_rng:#x}) port=({:x?},{pc:?},{port_rng:#x})",
                    goal_words(real, class),
                    goal_words(port, class)
                ));
            }
            if live_support::real_get_type(class, real) != class.goal_type() {
                failures.push(format!("{class:?} getType mismatch"));
            }

            let rr = live_support::real_destruct(class, real, 0);
            let pr = live_support::hooked_destruct(class, port, 0);
            if rr != real.0 || pr != port.0 {
                failures.push(format!("{class:?} dtor(0) ret mismatch"));
            }
            let expected_vt = base() + BFGOAL_VTABLE_RVA;
            if get_from_memory::<u32>(real.0) != expected_vt || get_from_memory::<u32>(port.0) != expected_vt {
                failures.push(format!("{class:?} dtor(0) vtable mismatch"));
            }

            let _ = live_support::real_destruct(class, real, 1);
            let _ = live_support::hooked_destruct(class, port, 1);
        }
    }

    save_to_memory(base() + RVA_GAME_RNG, saved_rng);
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalsurfacebreath_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALSURFACEBREATH_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();
    let animal_tag = base() + RVA_TAG_ZTANIMAL;

    // init: false vs true
    for (label, needs_breath) in [("no_need", false), ("needs_breath", true)] {
        let r = Fixture::new(WaterGoalClass::SurfaceBreath);
        let p = Fixture::new(WaterGoalClass::SurfaceBreath);

        reset_fake().needs_surface_breath = needs_breath;
        let rr = live_support::real_surface_breath_init(r.goal);
        let rc = take_calls();

        reset_fake().needs_surface_breath = needs_breath;
        let pr = p.goal.surface_breath_init();
        let pc = take_calls();

        let state = |f: &Fixture| -> (u8, u8, u32) {
            (
                get_from_memory(f.unit_addr() + UNIT_FLAG_24C),
                get_from_memory(f.unit_addr() + ANIMAL_FLAG_3A4),
                get_from_memory(f.unit_addr() + UNIT_FIELD_22C),
            )
        };
        if rr != pr || rc != pc || state(&r) != state(&p) {
            failures.push(format!("init({label}): real=({rr},{rc:?},{:?}) port=({pr},{pc:?},{:?})", state(&r), state(&p)));
        }
    }

    // decide cases
    let decide_cases = [
        ("has_target", true, 0x1000, true, true, true),
        ("no_tank", false, 0, true, true, true),
        ("no_surface_pos", false, 0x1000, false, true, true),
        ("no_path", false, 0x1000, true, false, true),
        ("go_to_dest_fail", false, 0x1000, true, true, false),
        ("success", false, 0x1000, true, true, true),
    ];
    for (label, has_target, tank, find_ok, path_ok, go_ok) in decide_cases {
        let r = Fixture::new(WaterGoalClass::SurfaceBreath);
        let p = Fixture::new(WaterGoalClass::SurfaceBreath);
        let setup = || {
            let mut g = reset_fake();
            g.has_target = has_target;
            g.current_tank = tank;
            g.find_surface_pos_ok = find_ok;
            g.surface_pos = [128, 256, 32];
            g.get_path_ok = path_ok;
            g.go_to_dest_ok = go_ok;
        };

        setup();
        live_support::real_surface_breath_decide(r.goal);
        let rc = take_calls();

        setup();
        p.goal.surface_breath_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete: setBS fails vs setBS succeeds
    for (label, set_bs_ok) in [("set_bs_fail", false), ("set_bs_ok", true)] {
        let r = Fixture::new(WaterGoalClass::SurfaceBreath);
        let p = Fixture::new(WaterGoalClass::SurfaceBreath);

        let setup = || {
            let mut g = reset_fake();
            g.cast_tags = vec![animal_tag];
            g.set_bs_ok = set_bs_ok;
        };

        setup();
        live_support::real_surface_breath_complete(r.goal);
        let rc = take_calls();

        setup();
        p.goal.surface_breath_complete();
        let pc = take_calls();

        let rb: u32 = get_from_memory(r.unit_addr() + ANIMAL_BREATH);
        let pb: u32 = get_from_memory(p.unit_addr() + ANIMAL_BREATH);
        if rc != pc || rb != pb {
            failures.push(format!("complete({label}): real=({rc:?},{rb:#x}) port=({pc:?},{pb:#x})"));
        }
    }

    // invalidateTarget
    {
        let r = Fixture::new(WaterGoalClass::SurfaceBreath);
        let p = Fixture::new(WaterGoalClass::SurfaceBreath);

        drop(reset_fake());
        live_support::real_surface_breath_invalidate_target(r.goal);
        let rc = take_calls();

        drop(reset_fake());
        p.goal.surface_breath_invalidate_target();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("invalidateTarget: real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalwaterdrown_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALWATERDROWN_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();
    let mut world = WorldGuard::new(6, 6);
    world.set_water(2, 2, true);
    let guest_tag = base() + RVA_TAG_ZTGUEST;

    // init: non-guest returns false
    {
        let r = Fixture::new(WaterGoalClass::WaterDrown);
        let p = Fixture::new(WaterGoalClass::WaterDrown);
        drop(reset_fake());
        let rr = live_support::real_water_drown_init(r.goal);
        drop(reset_fake());
        let pr = p.goal.water_drown_init();
        if rr != pr || pr {
            failures.push(format!("init(non_guest): real={rr} port={pr}"));
        }
    }

    // init: normal guest drowning with swimsuit vs regular
    for (label, suit_bs) in [("suit_drown", "bReturnchroom0"), ("surf_drown", "bSwim")] {
        let mut r = Fixture::new(WaterGoalClass::WaterDrown);
        let mut p = Fixture::new(WaterGoalClass::WaterDrown);
        r.set_unit_tile_pos(2, 2);
        p.set_unit_tile_pos(2, 2);
        let special = VanillaString::new(suit_bs);

        let setup = || {
            let mut g = reset_fake();
            g.cast_tags = vec![guest_tag];
            g.special_bs_ptr = special.as_ptr() as u32;
            g.set_bs_ok = true;
        };

        setup();
        let rr = live_support::real_water_drown_init(r.goal);
        let rc = take_calls();

        setup();
        let pr = p.goal.water_drown_init();
        let pc = take_calls();

        if rr != pr || rc != pc {
            failures.push(format!("init({label}): real=({rr},{rc:?}) port=({pr},{pc:?})"));
        }
    }

    // init: companion guest teleport branch (found vs not found)
    for (label, found_tile) in [("teleport_found", world.tile_addr(1, 1)), ("teleport_none", 0)] {
        let mut r = Fixture::new(WaterGoalClass::WaterDrown);
        let mut p = Fixture::new(WaterGoalClass::WaterDrown);
        r.set_unit_tile_pos(2, 2);
        p.set_unit_tile_pos(2, 2);
        save_to_memory(r.unit_addr() + GUEST_COMPANION_320, 1u32);
        save_to_memory(p.unit_addr() + GUEST_COMPANION_324, 1u32);

        let setup = || {
            let mut g = reset_fake();
            g.cast_tags = vec![guest_tag];
            OK_TO_TELEPORT_TILE.store(found_tile, Ordering::Relaxed);
            g.can_add_entity_ok = true;
        };

        setup();
        let rr = live_support::real_water_drown_init(r.goal);
        let rc = take_calls();

        setup();
        let pr = p.goal.water_drown_init();
        let pc = take_calls();

        if rr != pr || rc != pc {
            failures.push(format!("init({label}): real=({rr},{rc:?}) port=({pr},{pc:?})"));
        }
    }

    // checkDone: bSurfDrown, bSuitDrown, other
    for &(label, cur_bs) in &[("surf_drown", &b"bSurfDrown"[..]), ("suit_drown", b"bSuitDrown"), ("other", b"bIdle")] {
        let mut r = Fixture::new(WaterGoalClass::WaterDrown);
        let mut p = Fixture::new(WaterGoalClass::WaterDrown);
        r.set_unit_bs(cur_bs);
        p.set_unit_bs(cur_bs);

        drop(reset_fake());
        live_support::real_water_drown_check_done(r.goal);
        let rc = take_calls();

        drop(reset_fake());
        p.goal.water_drown_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // complete
    {
        let mut r = Fixture::new(WaterGoalClass::WaterDrown);
        let mut p = Fixture::new(WaterGoalClass::WaterDrown);
        r.set_unit_tile_pos(2, 2);
        p.set_unit_tile_pos(2, 2);

        drop(reset_fake());
        live_support::real_water_drown_complete(r.goal);
        let rc = take_calls();

        drop(reset_fake());
        p.goal.water_drown_complete();
        let pc = take_calls();

        let r_rem: u8 = get_from_memory(r.unit_addr() + 0x132);
        let p_rem: u8 = get_from_memory(p.unit_addr() + 0x132);
        if rc != pc || r_rem != p_rem {
            failures.push(format!("complete: real=({rc:?},{r_rem}) port=({pc:?},{p_rem})"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalwaterrecover_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALWATERRECOVER_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();
    let mut world = WorldGuard::new(12, 12);

    // checkDone: dry tile, water+attempts<=0, water+reached, water+not_reached
    for (label, in_water, attempts, reached) in [
        ("dry_tile", false, 3, false),
        ("no_attempts", true, 0, false),
        ("water_reached", true, 2, true),
        ("water_not_reached", true, 2, false),
    ] {
        world.set_water(5, 5, in_water);
        let mut r = Fixture::new(WaterGoalClass::WaterRecover);
        let mut p = Fixture::new(WaterGoalClass::WaterRecover);
        r.set_unit_tile_pos(5, 5);
        p.set_unit_tile_pos(5, 5);
        save_to_memory(r.goal.0 + goal_offsets::RECOVER_ATTEMPTS, attempts);
        save_to_memory(p.goal.0 + goal_offsets::RECOVER_ATTEMPTS, attempts);

        reset_fake().reached_target = reached;
        live_support::real_water_recover_check_done(r.goal);
        let rc = take_calls();

        reset_fake().reached_target = reached;
        p.goal.water_recover_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    // decide: already has goal tile -> no-op
    {
        let r = Fixture::new(WaterGoalClass::WaterRecover);
        let p = Fixture::new(WaterGoalClass::WaterRecover);
        reset_fake().goal_tile = world.tile_addr(1, 1);
        live_support::real_water_recover_decide(r.goal);
        let rc = take_calls();
        reset_fake().goal_tile = world.tile_addr(1, 1);
        p.goal.water_recover_decide();
        let pc = take_calls();
        if rc != pc || !pc.is_empty() {
            failures.push(format!("decide(has_goal_tile): real={rc:?} port={pc:?}"));
        }
    }

    // decide: random search finds dry tile (empty special BS -> "bInWater" vs non-empty special BS)
    for (label, special_name) in [("random_hit_empty_bs", ""), ("random_hit_custom_bs", "bSuitSwim")] {
        for ty in 0..12 {
            for tx in 0..12 {
                world.set_water(tx, ty, false);
            }
        }
        world.set_water(5, 5, true);
        let mut r = Fixture::new(WaterGoalClass::WaterRecover);
        let mut p = Fixture::new(WaterGoalClass::WaterRecover);
        r.set_unit_tile_pos(5, 5);
        p.set_unit_tile_pos(5, 5);
        let special = VanillaString::new(special_name);

        let setup = || {
            let mut g = reset_fake();
            g.can_enter_tile_ok = true;
            g.get_path_tile_ok = true;
            g.go_to_dest_named_ok = true;
            g.special_bs_ptr = special.as_ptr() as u32;
            save_to_memory(base() + RVA_GAME_RNG, 0xABCD_1234u32);
        };

        setup();
        live_support::real_water_recover_decide(r.goal);
        let rc = take_calls();
        let r_rng: u32 = get_from_memory(base() + RVA_GAME_RNG);

        setup();
        p.goal.water_recover_decide();
        let pc = take_calls();
        let p_rng: u32 = get_from_memory(base() + RVA_GAME_RNG);

        if rc != pc || r_rng != p_rng {
            failures.push(format!("decide({label}): real=({rc:?},{r_rng:#x}) port=({pc:?},{p_rng:#x})"));
        }
    }

    // decide: random search fails (canEnterTile=false), east scan finds dry tile at (8, 5)
    {
        for ty in 0..12 {
            for tx in 0..12 {
                world.set_water(tx, ty, true);
                world.set_in_zoo(tx, ty, true);
            }
        }
        world.set_water(8, 5, false);
        let mut r = Fixture::new(WaterGoalClass::WaterRecover);
        let mut p = Fixture::new(WaterGoalClass::WaterRecover);
        r.set_unit_tile_pos(5, 5);
        p.set_unit_tile_pos(5, 5);
        let special = VanillaString::new("");

        let setup = || {
            let mut g = reset_fake();
            g.can_enter_tile_ok = false;
            g.get_path_tile_ok = true;
            g.go_to_dest_named_ok = true;
            g.special_bs_ptr = special.as_ptr() as u32;
            save_to_memory(base() + RVA_GAME_RNG, 0x5555_1111u32);
        };

        setup();
        live_support::real_water_recover_decide(r.goal);
        let rc = take_calls();

        setup();
        p.goal.water_recover_decide();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("decide(east_scan): real={rc:?} port={pc:?}"));
        }
    }

    // decide: all searches fail -> attempts decrements; test attempts=1 (->0, early return) and attempts=2 (->1, clear TargetList + fRandomWalk)
    for (label, init_attempts, rw_ok) in [
        ("fallback_to_zero", 1, true),
        ("fallback_rw_false", 2, false),
        ("fallback_rw_true", 2, true),
    ] {
        for ty in 0..12 {
            for tx in 0..12 {
                world.set_water(tx, ty, true);
                world.set_in_zoo(tx, ty, true);
            }
        }
        let mut r = Fixture::new(WaterGoalClass::WaterRecover);
        let mut p = Fixture::new(WaterGoalClass::WaterRecover);
        r.set_unit_tile_pos(5, 5);
        p.set_unit_tile_pos(5, 5);
        save_to_memory(r.goal.0 + goal_offsets::RECOVER_ATTEMPTS, init_attempts);
        save_to_memory(p.goal.0 + goal_offsets::RECOVER_ATTEMPTS, init_attempts);
        unsafe {
            TargetList::of_unit(r.unit_addr()).push_back(&mut VanillaPool, [1, 2, 0]);
            TargetList::of_unit(p.unit_addr()).push_back(&mut VanillaPool, [1, 2, 0]);
        }

        let setup = || {
            let mut g = reset_fake();
            g.can_enter_tile_ok = false;
            g.get_path_tile_ok = false;
            g.random_walk_ok = rw_ok;
            g.go_to_dest_ok = true;
            save_to_memory(base() + RVA_GAME_RNG, 0x9999_0001u32);
        };

        setup();
        live_support::real_water_recover_decide(r.goal);
        let rc = take_calls();
        let r_att: i32 = get_from_memory(r.goal.0 + goal_offsets::RECOVER_ATTEMPTS);
        let r_len = TargetList::of_unit(r.unit_addr()).len();

        setup();
        p.goal.water_recover_decide();
        let pc = take_calls();
        let p_att: i32 = get_from_memory(p.goal.0 + goal_offsets::RECOVER_ATTEMPTS);
        let p_len = TargetList::of_unit(p.unit_addr()).len();

        if rc != pc || r_att != p_att || r_len != p_len {
            failures.push(format!(
                "decide({label}): real=({rc:?},att={r_att},len={r_len}) port=({pc:?},att={p_att},len={p_len})"
            ));
        }
    }

    // complete: attempts <= 0 -> reset(0x84, 0, 0) vs attempts > 0 -> clear + setWaterFlag(0) + setEntering(0)
    for (label, attempts) in [("drown", 0), ("recovered", 2)] {
        let r = Fixture::new(WaterGoalClass::WaterRecover);
        let p = Fixture::new(WaterGoalClass::WaterRecover);
        save_to_memory(r.goal.0 + goal_offsets::RECOVER_ATTEMPTS, attempts);
        save_to_memory(p.goal.0 + goal_offsets::RECOVER_ATTEMPTS, attempts);

        drop(reset_fake());
        live_support::real_water_recover_complete(r.goal);
        let rc = take_calls();

        drop(reset_fake());
        p.goal.water_recover_complete();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("complete({label}): real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
