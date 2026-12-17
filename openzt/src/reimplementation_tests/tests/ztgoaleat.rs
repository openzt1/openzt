//! Live reimplementation-comparison tests for `ztgoaleat.rs` (`ZTGoalEat`, `ZTGoalEatStanding`,
//! `ZTGoalEatingStanding`, `ZTGoalDrinkWater`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`EatGoal::*`) against identical
//! standalone fixtures with recording vtables and temporary stubs, comparing return values, call logs, and memory
//! state.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::ztworldmgr::GET_NEED_INDEX as ZTWORLDMGR_GET_NEED_INDEX;
use retour::GenericDetour;

use crate::{
    bfentity::set_bs_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztaimgr::{
        live_support::intercept as ztaimgr_intercept,
        target_list::{TargetList, VanillaPool},
    },
    ztanimal::live_support::intercept as ztanimal_intercept,
    ztgoaleat::{goal_offsets, live_support, EatGoal, EatGoalClass},
    ztguest::live_support::intercept as ztguest_intercept,
    zthabitatmgr::intercept as zthabitat_intercept,
    ztitem::live_support::intercept as ztitem_intercept,
    ztunit::live_support::intercept as ztunit_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x300 / 4;
const TYPE_VTABLE_SLOTS: usize = 0x20 / 4;

const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_QUEUED_BS_NAME: u32 = 0xdc;
const ENTITY_X_COORD: u32 = 0x114;
const ENTITY_Y_COORD: u32 = 0x118;
const ENTITY_Z_COORD: u32 = 0x11c;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_TARGET_LIST: u32 = 0x154;
const UNIT_BUILDING_SUB_POS: u32 = 0x214;
const UNIT_NEED_INDEX: u32 = 0x24e;
const GUEST_FIELD_2AC: u32 = 0x2ac;
const GUEST_TYPE_FIELD_2AC: u32 = 0x2ac;
const GUEST_FLAG_33E: u32 = 0x33e;
const GUEST_FLAG_33F: u32 = 0x33f;
const ANIMAL_STATE_380: u32 = 0x380;
const ANIMAL_DRINK_TILE_38C: u32 = 0x38c;
const ANIMAL_FLAG_3A1: u32 = 0x3a1;
const ANIMAL_FLAG_3A2: u32 = 0x3a2;
const ANIMAL_FLAG_3A3: u32 = 0x3a3;

const TILE_GRID_POS: u32 = 0x34;
const TILE_WATER_FLAGS: u32 = 0x83;
const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(class: EatGoalClass, goal: EatGoal) -> Vec<u32> {
    (0..class.size() / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    cast_tags: Vec<u32>,
    goal_tile: u32,
    find_satisfier_result: bool,
    find_satisfier_entity: u32,
    update_building_tiles_result: bool,
    need_index: i8,
    random_walk_result: bool,
    go_to_dest_result: bool,
    get_item_id: i32,
    get_item_ptr: u32,
    set_bs_result: bool,
    habitat_ptr: u32,
    water_tile_ptr: u32,
    feeding_path_result: bool,
    animal_check_2c8: u32,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_tags: Vec::new(),
    goal_tile: 0,
    find_satisfier_result: false,
    find_satisfier_entity: 0,
    update_building_tiles_result: false,
    need_index: -1,
    random_walk_result: false,
    go_to_dest_result: false,
    get_item_id: 0,
    get_item_ptr: 0,
    set_bs_result: false,
    habitat_ptr: 0,
    water_tile_ptr: 0,
    feeding_path_result: false,
    animal_check_2c8: 0,
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    *g = FakeState::default();
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Recording fake vtable slots ------------------------------------------------------------------------------------

unsafe extern "thiscall" fn fake_goal_reset(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.reset({goal_id:#x}, {target_id}, {tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: bool) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clear()".to_string());
}

unsafe extern "thiscall" fn fake_goal_get_tile(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn fake_type_is_cast_class(_this: u32, tag_ptr: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().cast_tags.contains(&tag_ptr))
}

unsafe extern "thiscall" fn fake_unit_clear_goal(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.clearGoal()".to_string());
}

unsafe extern "thiscall" fn fake_unit_slot_198(_this: u32, a: u32, b: u32, c: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.slot198({a}, {b}, {c})"));
}

unsafe extern "thiscall" fn fake_animal_get_habitat(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let h = g.habitat_ptr;
    g.calls.push(format!("animal.getHabitat()={h:#x}"));
    h
}

unsafe extern "thiscall" fn fake_animal_check_2c8(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let v = g.animal_check_2c8;
    g.calls.push(format!("animal.check2c8()={v}"));
    v
}

unsafe extern "thiscall" fn fake_guest_set_target_building_tile(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("guest.setTargetBuildingTile({tile:#x})"));
}

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x2c / 4] = fake_goal_reset as *const () as u32;
    vt[0x48 / 4] = fake_goal_set_done as *const () as u32;
    vt[0x5c / 4] = fake_goal_clear as *const () as u32;
    vt[0x6c / 4] = fake_goal_get_tile as *const () as u32;
    vt
}

fn make_unit_vtable() -> Box<[u32; UNIT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; UNIT_VTABLE_SLOTS]);
    vt[0x174 / 4] = fake_unit_clear_goal as *const () as u32;
    vt[0x198 / 4] = fake_unit_slot_198 as *const () as u32;
    vt[0x24c / 4] = fake_animal_get_habitat as *const () as u32;
    vt[0x2c8 / 4] = fake_animal_check_2c8 as *const () as u32;
    vt[0x2e4 / 4] = fake_guest_set_target_building_tile as *const () as u32;
    vt
}

fn make_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = fake_type_is_cast_class as *const () as u32;
    vt
}

// ---- Intercepts & temporary stubs -----------------------------------------------------------------------------------

fn intercept_find_nearest_satisfier(
    _unit: u32,
    tile: u32,
    _name: u32,
    out_ptr: u32,
    _range: i32,
    filter: i32,
) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let res = g.find_satisfier_result;
    let ent = g.find_satisfier_entity;
    save_to_memory(out_ptr, ent);
    g.calls.push(format!("unit.findNearestSatisfier(tile={tile:#x}, filter={filter})={res},ent={ent:#x}"));
    Some(res)
}

fn intercept_update_building_tiles(_unit: u32, abort: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let res = g.update_building_tiles_result;
    g.calls.push(format!("unit.updateBuildingTiles({abort})={res}"));
    Some(res)
}

fn intercept_f_random_walk(_ai_mgr: u32, _unit: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let res = g.random_walk_result;
    g.calls.push(format!("aiMgr.fRandomWalk()={res}"));
    Some(res)
}

fn intercept_go_to_dest_named(_unit: u32, name_ptr: u32, call_flag: u32, force: i8) -> Option<bool> {
    let name = String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr)).into_owned();
    let mut g = FAKE.lock().unwrap();
    let res = g.go_to_dest_result;
    g.calls.push(format!("unit.goToDest({name:?}, {call_flag}, {force})={res}"));
    Some(res)
}

fn intercept_go_to_dest_moving(_unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let res = g.go_to_dest_result;
    g.calls.push(format!("unit.goToDestMoving({run}, {force})={res}"));
    Some(res)
}

fn intercept_guest_get_item(_guest: u32, _name: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    let id = g.get_item_id;
    g.calls.push(format!("guest.getItem()={id}"));
    Some(id as u32)
}

fn intercept_guest_consume_item(_guest: u32, record: u32) -> Option<u32> {
    FAKE.lock().unwrap().calls.push(format!("guest.consumeItem({record:#x})"));
    Some(1)
}

fn intercept_get_item_by_id(id: i32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    let ptr = g.get_item_ptr;
    g.calls.push(format!("ZTItem::getItemByID({id})={ptr:#x}"));
    Some(ptr)
}

fn intercept_get_feeding_path(_animal: u32, dest_ptr: u32, shortcut: u8) -> Option<bool> {
    let x: i32 = get_from_memory(dest_ptr);
    let y: i32 = get_from_memory(dest_ptr + 4);
    let z: i32 = get_from_memory(dest_ptr + 8);
    let mut g = FAKE.lock().unwrap();
    let res = g.feeding_path_result;
    g.calls.push(format!("animal.getFeedingPath(({x},{y},{z}), {shortcut})={res}"));
    Some(res)
}

fn override_set_bs(_entity: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let name = String::from_utf8_lossy(&vanilla_string::range_bytes(begin, end)).into_owned();
    let mut g = FAKE.lock().unwrap();
    let res = g.set_bs_result;
    g.calls.push(format!("entity.setBS({name:?}, {call_flag}, {force}, {clear_mode})={res}"));
    Some(res)
}

fn intercept_get_nearest_clear_water_tile(_habitat: u32, tile: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    let res = g.water_tile_ptr;
    g.calls.push(format!("habitat.getNearestClearWaterTile({tile:#x})={res:#x}"));
    Some(res)
}

unsafe extern "cdecl" fn stub_get_need_index(_name: *const i8) -> i8 {
    let mut g = FAKE.lock().unwrap();
    let idx = g.need_index;
    g.calls.push(format!("ZTWorldMgr::getNeedIndex()={idx}"));
    idx
}

struct StubGuard {
    _need_index: GenericDetour<unsafe extern "cdecl" fn(*const i8) -> i8>,
}

impl StubGuard {
    fn install() -> Self {
        *ztunit_intercept::FIND_NEAREST_SATISFIER.lock().unwrap() = Some(intercept_find_nearest_satisfier);
        *ztunit_intercept::UPDATE_BUILDING_TILES.lock().unwrap() = Some(intercept_update_building_tiles);
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = Some(intercept_f_random_walk);
        bfunit_intercept::GO_TO_DEST.lock().unwrap().push(intercept_go_to_dest_named);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(intercept_go_to_dest_moving);
        *ztguest_intercept::GET_ITEM.lock().unwrap() = Some(intercept_guest_get_item);
        *ztguest_intercept::CONSUME_ITEM.lock().unwrap() = Some(intercept_guest_consume_item);
        *ztitem_intercept::GET_ITEM_BY_ID.lock().unwrap() = Some(intercept_get_item_by_id);
        *ztanimal_intercept::GET_FEEDING_PATH.lock().unwrap() = Some(intercept_get_feeding_path);
        *zthabitat_intercept::GET_NEAREST_CLEAR_WATER_TILE.lock().unwrap() = Some(intercept_get_nearest_clear_water_tile);
        *set_bs_override::HOOK.lock().unwrap() = Some(override_set_bs);
        unsafe {
            let need_index = GenericDetour::new(ZTWORLDMGR_GET_NEED_INDEX.original(), stub_get_need_index).unwrap();
            need_index.enable().unwrap();
            Self { _need_index: need_index }
        }
    }
}

impl Drop for StubGuard {
    fn drop(&mut self) {
        *ztunit_intercept::FIND_NEAREST_SATISFIER.lock().unwrap() = None;
        *ztunit_intercept::UPDATE_BUILDING_TILES.lock().unwrap() = None;
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = None;
        bfunit_intercept::GO_TO_DEST.lock().unwrap().pop();
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        *ztguest_intercept::GET_ITEM.lock().unwrap() = None;
        *ztguest_intercept::CONSUME_ITEM.lock().unwrap() = None;
        *ztitem_intercept::GET_ITEM_BY_ID.lock().unwrap() = None;
        *ztanimal_intercept::GET_FEEDING_PATH.lock().unwrap() = None;
        *zthabitat_intercept::GET_NEAREST_CLEAR_WATER_TILE.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

// ---- Minimal world map for BFEntity::getTile ------------------------------------------------------------------------

struct WorldGuard {
    saved_world: u32,
    _world: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    tiles: Vec<u32>,
}

impl WorldGuard {
    fn new() -> Self {
        let mut tiles = vec![0u32; 4 * 4 * (TILE_STRIDE / 4)];
        for y in 0..4u32 {
            for x in 0..4u32 {
                let t = tiles.as_mut_ptr() as u32 + ((y * 4 + x) as usize * TILE_STRIDE) as u32;
                save_to_memory(t + TILE_GRID_POS, x);
                save_to_memory(t + TILE_GRID_POS + 4, y);
                save_to_memory(t + TILE_GRID_POS + 8, 0u32);
            }
        }
        let mut world = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let world_addr = world.as_mut_ptr() as u32;
        let map_addr = world_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, 4i32);
        save_to_memory(map_addr + MAP_HEIGHT, 4i32);
        save_to_memory(map_addr + MAP_TILES, tiles.as_ptr() as u32);

        let saved_world: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, world_addr);
        Self { saved_world, _world: world, tiles }
    }

    fn tile_at(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((y * 4 + x) * TILE_STRIDE) as u32
    }
}

impl Drop for WorldGuard {
    fn drop(&mut self) {
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, self.saved_world);
    }
}

// ---- Fixture --------------------------------------------------------------------------------------------------------

struct Fixture {
    goal: EatGoal,
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    unit: Box<[u32; 0x400 / 4]>,
    _unit_vt: Box<[u32; UNIT_VTABLE_SLOTS]>,
    unit_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    _unit_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    bs_buf: Vec<u8>,
    _target_sentinel: Box<[u32; 5]>,
    has_target_list: bool,
}

impl Fixture {
    fn new(class: EatGoalClass, init_target_list: bool) -> Self {
        let goal_vt = make_goal_vtable();
        let unit_vt = make_unit_vtable();
        let unit_type_vt = make_type_vtable();

        let mut unit_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        save_to_memory(unit_type.as_mut_ptr() as u32, unit_type_vt.as_ptr() as u32);

        let mut unit = Box::new([0u32; 0x400 / 4]);
        let unit_addr = unit.as_mut_ptr() as u32;
        save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
        save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);
        // Place at tile (1, 1) by default.
        save_to_memory(unit_addr + ENTITY_X_COORD, 64 + 32i32);
        save_to_memory(unit_addr + ENTITY_Y_COORD, 64 + 32i32);
        save_to_memory(unit_addr + ENTITY_ID, 42i32);

        let mut target_sentinel = Box::new([0u32; 5]);
        if init_target_list {
            let s_addr = target_sentinel.as_mut_ptr() as u32;
            save_to_memory(s_addr, s_addr);
            save_to_memory(s_addr + 4, s_addr);
            save_to_memory(unit_addr + UNIT_TARGET_LIST, s_addr);
        }

        let goal = live_support::allocate_raw(class);
        save_to_memory(goal.0, goal_vt.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, unit_addr);
        save_to_memory(goal.0 + goal_offsets::COG_GOAL, unit_addr + 0x15c);
        save_to_memory(goal.0 + goal_offsets::ID, class.goal_type());
        save_to_memory(goal.0 + goal_offsets::SUBJECT, unit_addr);

        Self {
            goal,
            _goal_vt: goal_vt,
            unit,
            _unit_vt: unit_vt,
            unit_type,
            _unit_type_vt: unit_type_vt,
            bs_buf: Vec::new(),
            _target_sentinel: target_sentinel,
            has_target_list: init_target_list,
        }
    }

    fn unit_addr(&self) -> u32 {
        self.unit.as_ptr() as u32
    }

    fn unit_type_addr(&self) -> u32 {
        self.unit_type.as_ptr() as u32
    }

    fn set_bs(&mut self, name: &[u8]) {
        self.bs_buf = name.to_vec();
        let begin = if self.bs_buf.is_empty() { 0 } else { self.bs_buf.as_ptr() as u32 };
        let end = begin + self.bs_buf.len() as u32;
        save_to_memory(self.unit_addr() + ENTITY_BS_NAME, begin);
        save_to_memory(self.unit_addr() + ENTITY_BS_NAME + 4, end);
        save_to_memory(self.unit_addr() + ENTITY_BS_NAME + 8, end);
    }

    fn set_queued_bs(&mut self, name: &[u8]) {
        self.free_queued_bs();
        if !name.is_empty() {
            let words = VanillaString::from_bytes(name).release();
            save_to_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME, words[0]);
            save_to_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME + 4, words[1]);
            save_to_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME + 8, words[2]);
        }
    }

    fn free_queued_bs(&mut self) {
        let q_begin: u32 = get_from_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME);
        let q_cap: u32 = get_from_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME + 8);
        if q_begin != 0 && q_cap > q_begin {
            unsafe {
                openzt_detour::generated::poolalloc::DEALLOCATE.original()(
                    q_begin as *const u32,
                    q_cap.wrapping_sub(q_begin),
                );
            }
        }
        save_to_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME, 0u32);
        save_to_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME + 4, 0u32);
        save_to_memory(self.unit_addr() + ENTITY_QUEUED_BS_NAME + 8, 0u32);
    }

    fn queued_bs_bytes(&self) -> Vec<u8> {
        vanilla_string::object_bytes(self.unit_addr() + ENTITY_QUEUED_BS_NAME)
    }

    fn push_dummy_target_list_nodes(&self, count: usize) {
        let list = TargetList::of_unit(self.unit_addr());
        for i in 0..count {
            unsafe { list.push_back(&mut VanillaPool, [i as i32 + 1, 0, 0]) };
        }
    }

    fn target_list_len(&self) -> u32 {
        TargetList::of_unit(self.unit_addr()).len()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.has_target_list {
            let list = TargetList::of_unit(self.unit_addr());
            unsafe { list.clear(&mut VanillaPool) };
        }
        self.free_queued_bs();
        live_support::free_raw(self.goal);
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoaleat_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALEAT_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 23 {
        failures.push(format!("expected 23 detours, got {}", status.len()));
    }
    for (name, enabled) in &status {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaleat_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALEAT_LIFECYCLE_LIVE";
    let mut failures = Vec::new();

    let type_vt = make_type_vtable();
    let mut unit_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    save_to_memory(unit_type.as_mut_ptr() as u32, type_vt.as_ptr() as u32);
    let mut unit = Box::new([0u32; vanilla::ZT_ANIMAL / 4]);
    let unit_addr = unit.as_mut_ptr() as u32;
    save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);

    for class in EatGoalClass::ALL {
        let matching_tag = match class {
            EatGoalClass::DrinkWater => base() + RVA_TAG_ZTANIMAL,
            _ => base() + RVA_TAG_ZTGUEST,
        };
        let wrong_tag = match class {
            EatGoalClass::DrinkWater => base() + RVA_TAG_ZTGUEST,
            _ => base() + RVA_TAG_ZTANIMAL,
        };

        for (label, u, tags) in [
            ("matching_unit", unit_addr, vec![matching_tag]),
            ("wrong_unit", unit_addr, vec![wrong_tag]),
            ("null_unit", 0u32, vec![matching_tag]),
        ] {
            {
                let mut g = reset_fake();
                g.cast_tags = tags;
            }
            let real = live_support::build_real(class, u, class.goal_type());
            let port = live_support::build_port(class, u, class.goal_type());
            if goal_words(class, real) != goal_words(class, port) {
                failures.push(format!("{class:?} ctor {label}: real {:?} != port {:?}", goal_words(class, real), goal_words(class, port)));
            }
            let rt = live_support::real_get_type(class, real);
            let pt = class.goal_type();
            if rt != pt {
                failures.push(format!("{class:?} getType: real {rt:#x} != port {pt:#x}"));
            }
            let r_ret = live_support::real_destruct(class, real, 0);
            let p_ret = live_support::hooked_destruct(class, port, 0);
            if r_ret != real.0 || p_ret != port.0 {
                failures.push(format!("{class:?} dtor(0) {label}: real ret {r_ret:#x}, port ret {p_ret:#x}"));
            }
            if get_from_memory::<u32>(real.0) != base() + BFGOAL_VTABLE_RVA
                || get_from_memory::<u32>(port.0) != base() + BFGOAL_VTABLE_RVA
            {
                failures.push(format!("{class:?} dtor(0) {label}: did not restore BFGoal vtable"));
            }
            live_support::free_raw(real);
            live_support::free_raw(port);
        }

        // Scalar-deleting destructor (flags = 1).
        {
            let mut g = reset_fake();
            g.cast_tags = vec![matching_tag];
        }
        let real = live_support::build_real(class, unit_addr, class.goal_type());
        let port = live_support::build_port(class, unit_addr, class.goal_type());
        let r_ret = live_support::real_destruct(class, real, 1);
        let p_ret = live_support::hooked_destruct(class, port, 1);
        if r_ret != real.0 || p_ret != port.0 {
            failures.push(format!("{class:?} dtor(1): real ret {r_ret:#x}, port ret {p_ret:#x}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaleat_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALEAT_LIVE";
    let mut failures = Vec::new();
    let _world = WorldGuard::new();
    let _stubs = StubGuard::install();

    // init(): clears +0x18 and returns true.
    {
        let real_f = Fixture::new(EatGoalClass::Eat, false);
        let port_f = Fixture::new(EatGoalClass::Eat, false);
        save_to_memory(real_f.goal.0 + goal_offsets::EAT_FOUND, 1u8);
        save_to_memory(port_f.goal.0 + goal_offsets::EAT_FOUND, 1u8);
        let r = live_support::real_eat_init(real_f.goal);
        let p = port_f.goal.eat_init();
        let rf: u8 = get_from_memory(real_f.goal.0 + goal_offsets::EAT_FOUND);
        let pf: u8 = get_from_memory(port_f.goal.0 + goal_offsets::EAT_FOUND);
        if r != p || rf != pf || !p || pf != 0 {
            failures.push(format!("init: real=({r},{rf}) port=({p},{pf})"));
        }
    }

    // checkDone(): all branches including negative coords (-16, -64, -5).
    let mut building = Box::new([0u32; vanilla::ZT_BUILDING / 4]);
    let b_addr = building.as_mut_ptr() as u32;
    let cases: [(&str, bool, bool, (i32, i32, i32), bool, i8); 6] = [
        ("not_found", false, false, (0, 0, 0), false, 3),
        ("found_null_ent", true, false, (0, 0, 0), false, 3),
        ("found_pos_ok", true, true, (130, 195, 25), true, 4),
        ("found_neg_ok", true, true, (-64, -5, -16), true, 2),
        ("found_need_neg1", true, true, (65, 65, -3), true, -1),
        ("found_update_fail", true, true, (70, 70, 7), false, 4),
    ];

    for (label, find_ok, has_ent, (bx, by, bz), update_ok, need_idx) in cases {
        save_to_memory(b_addr + ENTITY_X_COORD, bx);
        save_to_memory(b_addr + ENTITY_Y_COORD, by);
        save_to_memory(b_addr + ENTITY_Z_COORD, bz);
        let ent = if has_ent { b_addr } else { 0 };

        let real_f = Fixture::new(EatGoalClass::Eat, false);
        let port_f = Fixture::new(EatGoalClass::Eat, false);
        save_to_memory(real_f.unit_addr() + UNIT_NEED_INDEX, 0xAAu8);
        save_to_memory(port_f.unit_addr() + UNIT_NEED_INDEX, 0xAAu8);

        let setup = || {
            let mut g = reset_fake();
            g.cast_tags = vec![base() + RVA_TAG_ZTGUEST];
            g.find_satisfier_result = find_ok;
            g.find_satisfier_entity = ent;
            g.update_building_tiles_result = update_ok;
            g.need_index = need_idx;
        };

        setup();
        live_support::real_eat_check_done(real_f.goal);
        let rc = take_calls();

        setup();
        port_f.goal.eat_check_done();
        let pc = take_calls();

        let snap = |f: &Fixture| {
            (
                get_from_memory::<u8>(f.goal.0 + goal_offsets::EAT_FOUND),
                get_from_memory::<i32>(f.unit_addr() + UNIT_BUILDING_SUB_POS),
                get_from_memory::<i32>(f.unit_addr() + UNIT_BUILDING_SUB_POS + 4),
                get_from_memory::<i32>(f.unit_addr() + UNIT_BUILDING_SUB_POS + 8),
                get_from_memory::<u8>(f.unit_addr() + UNIT_NEED_INDEX),
            )
        };
        if rc != pc || snap(&real_f) != snap(&port_f) {
            failures.push(format!(
                "checkDone {label}: calls real={rc:?} port={pc:?}; state real={:?} port={:?}",
                snap(&real_f),
                snap(&port_f)
            ));
        }
    }

    // complete(): found=1 vs found=0 (need_idx=5 and need_idx=-1).
    for (label, found, need_idx) in [("found", 1u8, 5i8), ("not_found_valid_need", 0, 5), ("not_found_neg1", 0, -1)] {
        let real_f = Fixture::new(EatGoalClass::Eat, false);
        let port_f = Fixture::new(EatGoalClass::Eat, false);
        save_to_memory(real_f.goal.0 + goal_offsets::EAT_FOUND, found);
        save_to_memory(port_f.goal.0 + goal_offsets::EAT_FOUND, found);
        save_to_memory(real_f.unit_addr() + UNIT_NEED_INDEX, 0xBBu8);
        save_to_memory(port_f.unit_addr() + UNIT_NEED_INDEX, 0xBBu8);

        let setup = || {
            let mut g = reset_fake();
            g.need_index = need_idx;
        };
        setup();
        live_support::real_eat_complete(real_f.goal);
        let rc = take_calls();

        setup();
        port_f.goal.eat_complete();
        let pc = take_calls();

        let snap = |f: &Fixture| {
            (
                get_from_memory::<u8>(f.unit_addr() + UNIT_NEED_INDEX),
                get_from_memory::<u8>(f.unit_addr() + GUEST_FLAG_33F),
            )
        };
        if rc != pc || snap(&real_f) != snap(&port_f) {
            failures.push(format!(
                "complete {label}: calls real={rc:?} port={pc:?}; state real={:?} port={:?}",
                snap(&real_f),
                snap(&port_f)
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaleatstanding_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALEATSTANDING_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();

    for (label, goal_tile, rw_ok) in [
        ("has_goal_tile", 0x1234u32, true),
        ("no_tile_rw_false", 0, false),
        ("no_tile_rw_true", 0, true),
    ] {
        let real_f = Fixture::new(EatGoalClass::EatStanding, true);
        let port_f = Fixture::new(EatGoalClass::EatStanding, true);
        real_f.push_dummy_target_list_nodes(2);
        port_f.push_dummy_target_list_nodes(2);

        let setup = || {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.random_walk_result = rw_ok;
            g.go_to_dest_result = true;
        };
        setup();
        live_support::real_eat_standing_decide(real_f.goal);
        let rc = take_calls();

        setup();
        port_f.goal.eat_standing_decide();
        let pc = take_calls();

        if rc != pc || real_f.target_list_len() != port_f.target_list_len() {
            failures.push(format!(
                "decide {label}: calls real={rc:?} port={pc:?}; list len real={} port={}",
                real_f.target_list_len(),
                port_f.target_list_len()
            ));
        }
    }

    // complete()
    {
        let real_f = Fixture::new(EatGoalClass::EatStanding, false);
        let port_f = Fixture::new(EatGoalClass::EatStanding, false);
        drop(reset_fake());
        live_support::real_eat_standing_complete(real_f.goal);
        let rc = take_calls();
        drop(reset_fake());
        port_f.goal.eat_standing_complete();
        let pc = take_calls();
        if rc != pc {
            failures.push(format!("complete: real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaleatingstanding_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALEATINGSTANDING_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();

    // init()
    for (label, item_id, item_ptr, set_bs_ok) in [
        ("no_item_zero", 0i32, 0u32, true),
        ("no_item_neg", -1, 0, true),
        ("null_item_record", 7, 0, true),
        ("ok_set_bs_true", 7, 0xCAFE_BABEu32, true),
        ("ok_set_bs_false", 7, 0xCAFE_BABEu32, false),
    ] {
        let real_f = Fixture::new(EatGoalClass::EatingStanding, false);
        let port_f = Fixture::new(EatGoalClass::EatingStanding, false);
        save_to_memory(real_f.unit_addr() + GUEST_FIELD_2AC, 100i32);
        save_to_memory(port_f.unit_addr() + GUEST_FIELD_2AC, 100i32);
        save_to_memory(real_f.unit_type_addr() + GUEST_TYPE_FIELD_2AC, 25i32);
        save_to_memory(port_f.unit_type_addr() + GUEST_TYPE_FIELD_2AC, 25i32);

        let setup = || {
            let mut g = reset_fake();
            g.cast_tags = vec![base() + RVA_TAG_ZTGUEST];
            g.get_item_id = item_id;
            g.get_item_ptr = item_ptr;
            g.set_bs_result = set_bs_ok;
        };
        setup();
        let rr = live_support::real_eating_standing_init(real_f.goal);
        let rc = take_calls();

        setup();
        let pr = port_f.goal.eating_standing_init();
        let pc = take_calls();

        let rv: i32 = get_from_memory(real_f.unit_addr() + GUEST_FIELD_2AC);
        let pv: i32 = get_from_memory(port_f.unit_addr() + GUEST_FIELD_2AC);
        if rr != pr || rc != pc || rv != pv {
            failures.push(format!(
                "init {label}: ret real={rr} port={pr}; calls real={rc:?} port={pc:?}; +0x2ac real={rv} port={pv}"
            ));
        }
    }

    // checkDone()
    for (label, bs) in [
        ("exact_match", b"bEatStanding".as_slice()),
        ("prefix_only", b"bEatStanding2".as_slice()),
        ("other_bs", b"bWalk".as_slice()),
        ("empty", b"".as_slice()),
    ] {
        let mut real_f = Fixture::new(EatGoalClass::EatingStanding, false);
        let mut port_f = Fixture::new(EatGoalClass::EatingStanding, false);
        real_f.set_bs(bs);
        port_f.set_bs(bs);

        drop(reset_fake());
        live_support::real_eating_standing_check_done(real_f.goal);
        let rc = take_calls();

        drop(reset_fake());
        port_f.goal.eating_standing_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone {label}: real={rc:?} port={pc:?}"));
        }
    }

    // complete()
    {
        let real_f = Fixture::new(EatGoalClass::EatingStanding, false);
        let port_f = Fixture::new(EatGoalClass::EatingStanding, false);
        drop(reset_fake());
        live_support::real_eating_standing_complete(real_f.goal);
        let rc = take_calls();
        drop(reset_fake());
        port_f.goal.eating_standing_complete();
        let pc = take_calls();
        let rf: u8 = get_from_memory(real_f.unit_addr() + GUEST_FLAG_33E);
        let pf: u8 = get_from_memory(port_f.unit_addr() + GUEST_FLAG_33E);
        if rc != pc || rf != pf || pf != 1 {
            failures.push(format!("complete: calls real={rc:?} port={pc:?}; +0x33e real={rf} port={pf}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoaldrinkwater_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALDRINKWATER_LIVE";
    let mut failures = Vec::new();
    let world = WorldGuard::new();
    let _stubs = StubGuard::install();

    let animal_tile = world.tile_at(1, 1);
    let other_tile = world.tile_at(2, 1);
    let water_tile = world.tile_at(2, 2);

    // checkDone(): mismatch vs match.
    for (label, goal_tile) in [("mismatch", other_tile), ("match", animal_tile)] {
        let real_f = Fixture::new(EatGoalClass::DrinkWater, false);
        let port_f = Fixture::new(EatGoalClass::DrinkWater, false);
        let setup = || {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
        };
        setup();
        live_support::real_drink_water_check_done(real_f.goal);
        let rc = take_calls();
        setup();
        port_f.goal.drink_water_check_done();
        let pc = take_calls();
        if rc != pc {
            failures.push(format!("checkDone {label}: real={rc:?} port={pc:?}"));
        }
    }

    // decide(): all branches.
    for (label, goal_tile, habitat, wtile, path_ok, go_ok) in [
        ("already_has_tile", animal_tile, 0x5000u32, water_tile, true, true),
        ("no_habitat", 0, 0, water_tile, true, true),
        ("no_water_tile", 0, 0x5000, 0, true, true),
        ("no_path", 0, 0x5000, water_tile, false, true),
        ("go_to_dest_fail", 0, 0x5000, water_tile, true, false),
        ("success", 0, 0x5000, water_tile, true, true),
    ] {
        let real_f = Fixture::new(EatGoalClass::DrinkWater, false);
        let port_f = Fixture::new(EatGoalClass::DrinkWater, false);
        save_to_memory(real_f.unit_addr() + ANIMAL_FLAG_3A1, 1u8);
        save_to_memory(port_f.unit_addr() + ANIMAL_FLAG_3A1, 1u8);

        let setup = || {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.habitat_ptr = habitat;
            g.water_tile_ptr = wtile;
            g.feeding_path_result = path_ok;
            g.go_to_dest_result = go_ok;
        };
        setup();
        live_support::real_drink_water_decide(real_f.goal);
        let rc = take_calls();

        setup();
        port_f.goal.drink_water_decide();
        let pc = take_calls();

        let snap = |f: &Fixture| {
            (
                get_from_memory::<u32>(f.unit_addr() + ANIMAL_DRINK_TILE_38C),
                get_from_memory::<u8>(f.unit_addr() + ANIMAL_FLAG_3A1),
            )
        };
        if rc != pc || snap(&real_f) != snap(&port_f) {
            failures.push(format!(
                "decide {label}: calls real={rc:?} port={pc:?}; state real={:?} port={:?}",
                snap(&real_f),
                snap(&port_f)
            ));
        }
    }

    // complete(): all branches.
    struct CompleteCase {
        label: &'static str,
        flag_3a2: u8,
        flag_3a3: u8,
        tile_flags: u8,
        bs: &'static [u8],
        queued_bs: &'static [u8],
        state_380: i32,
        check_2c8: u32,
        set_bs_ok: bool,
    }
    let cases = [
        CompleteCase {
            label: "start_set_bs_fail",
            flag_3a2: 0,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bIdle",
            queued_bs: b"",
            state_380: 0,
            check_2c8: 0,
            set_bs_ok: false,
        },
        CompleteCase {
            label: "start_and_queue",
            flag_3a2: 0,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bIdle",
            queued_bs: b"bWalk",
            state_380: 0,
            check_2c8: 0,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "start_already_queued_beat",
            flag_3a2: 0,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bIdle",
            queued_bs: b"bEat",
            state_380: 0,
            check_2c8: 0,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "start_state_1",
            flag_3a2: 0,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bIdle",
            queued_bs: b"",
            state_380: 1,
            check_2c8: 0,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "start_state_2",
            flag_3a2: 0,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bIdle",
            queued_bs: b"",
            state_380: 2,
            check_2c8: 0,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "start_check_2c8_nonzero",
            flag_3a2: 0,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bIdle",
            queued_bs: b"",
            state_380: 0,
            check_2c8: 1,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "already_drinking_continue",
            flag_3a2: 1,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bEat",
            queued_bs: b"",
            state_380: 0,
            check_2c8: 0,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "already_drinking_bs_changed_stop",
            flag_3a2: 1,
            flag_3a3: 0,
            tile_flags: 0,
            bs: b"bIdle",
            queued_bs: b"",
            state_380: 0,
            check_2c8: 0,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "already_drinking_flag_3a3_stop",
            flag_3a2: 1,
            flag_3a3: 1,
            tile_flags: 0,
            bs: b"bEat",
            queued_bs: b"",
            state_380: 0,
            check_2c8: 0,
            set_bs_ok: true,
        },
        CompleteCase {
            label: "water_tile_flags_stop",
            flag_3a2: 0,
            flag_3a3: 0,
            tile_flags: 1,
            bs: b"bIdle",
            queued_bs: b"",
            state_380: 0,
            check_2c8: 0,
            set_bs_ok: true,
        },
    ];

    for c in cases {
        save_to_memory(animal_tile + TILE_WATER_FLAGS, c.tile_flags);
        let mut real_f = Fixture::new(EatGoalClass::DrinkWater, false);
        let mut port_f = Fixture::new(EatGoalClass::DrinkWater, false);
        for f in [&mut real_f, &mut port_f] {
            save_to_memory(f.unit_addr() + ANIMAL_FLAG_3A2, c.flag_3a2);
            save_to_memory(f.unit_addr() + ANIMAL_FLAG_3A3, c.flag_3a3);
            save_to_memory(f.unit_addr() + ANIMAL_STATE_380, c.state_380);
            f.set_bs(c.bs);
            f.set_queued_bs(c.queued_bs);
        }

        let setup = || {
            let mut g = reset_fake();
            g.set_bs_result = c.set_bs_ok;
            g.animal_check_2c8 = c.check_2c8;
        };
        setup();
        live_support::real_drink_water_complete(real_f.goal);
        let rc = take_calls();

        setup();
        port_f.goal.drink_water_complete();
        let pc = take_calls();

        let snap = |f: &Fixture| (get_from_memory::<u8>(f.unit_addr() + ANIMAL_FLAG_3A2), f.queued_bs_bytes());
        if rc != pc || snap(&real_f) != snap(&port_f) {
            failures.push(format!(
                "complete {}: calls real={rc:?} port={pc:?}; state real={:?} port={:?}",
                c.label,
                snap(&real_f),
                snap(&port_f)
            ));
        }
    }
    save_to_memory(animal_tile + TILE_WATER_FLAGS, 0u8);

    finish_test(test_name, failures, failure_log)
}
