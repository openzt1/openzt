//! Live reimplementation-comparison tests for `ztgoalshow.rs`
//! (`ZTGoalGoToShow`, `ZTGoalReturnFromShow`).
//!
//! Runs the real vanilla bodies (`live_support::real_*`) and the Rust port (`GoToShowGoal`, `ReturnFromShowGoal`)
//! against identical standalone fixtures with recording vtables, fake map/habitat grids, `display_message_recorder`,
//! and test intercepts, comparing return values, call logs, UI messages, and memory state across all 11 entries.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::{standalone::OPERATOR_NEW, ztshow::DO_KEEPER_EVENT_1 as ZTSHOW_DO_KEEPER_EVENT};
use retour::GenericDetour;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::{display_message_recorder, harness::finish_test},
    util::{get_from_memory, save_to_memory},
    vanilla_string,
    ztaimgr::{
        live_support::intercept as ztaimgr_intercept,
        target_list::{TargetList, VanillaPool},
    },
    ztanimal::live_support::intercept as ztanimal_intercept,
    ztgoalshow::{
        goal_offsets, live_support, ConductShowGoal, GoToShowGoal, ReturnFromShowGoal, TrickFoodGoal,
        CONDUCT_SHOW_GOAL_TYPE, CONDUCT_SHOW_VTABLE_RVA, GO_TO_SHOW_GOAL_TYPE, GO_TO_SHOW_VTABLE_RVA,
        RETURN_FROM_SHOW_GOAL_TYPE, RETURN_FROM_SHOW_VTABLE_RVA, SHOW_GOAL_SIZE, TRICK_FOOD_GOAL_TYPE,
        TRICK_FOOD_VTABLE_RVA,
    },
    zthabitatmgr::intercept as zthabitat_intercept,
    ztshowinfo::live_support::intercept as ztshowinfo_intercept,
    ztshowmgr::intercept as ztshowmgr_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_GLOBAL_ZTSHOWMGR: u32 = 0x0023_9008;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const ANIMAL_VTABLE_SLOTS: usize = 0x2e0 / 4;
const HABITAT_VTABLE_SLOTS: usize = 0x28 / 4;

const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

const ENTITY_NAME_108: u32 = 0x108;
const ENTITY_POS_114: u32 = 0x114;
const ENTITY_ID_124: u32 = 0x124;
const ENTITY_TYPE_128: u32 = 0x128;
const ENTITY_ROTATION_12C: u32 = 0x12c;
const UNIT_TARGET_LIST_154: u32 = 0x154;
const UNIT_FLAG_20D: u32 = 0x20d;
const UNIT_GOAL_TILE_234: u32 = 0x234;
const ANIMAL_GOING_TO_SHOW_24F: u32 = 0x24f;
const ANIMAL_RETURNING_FROM_SHOW_250: u32 = 0x250;
const ANIMAL_SHOW_ID_254: u32 = 0x254;

const HABITAT_IS_SHOW_04: u32 = 0x4;
const HABITAT_TILES_HEAD_40: u32 = 0x40;
const HABITAT_NAME_154: u32 = 0x154;
const HABITAT_TANK_DEPTH_188: u32 = 0x188;
const SHOW_INFO_TANK_A0: u32 = 0xa0;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal_addr: u32) -> Vec<u32> {
    (0..SHOW_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal_addr + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    reached_target: bool,
    cur_hab_first: u32,
    cur_hab_second: u32,
    get_hab_count: usize,
    home_hab: u32,
    show_info: u32,
    gate_tile_in: u32,
    show_portal: u32,
    is_show_neighbor: bool,
    habitat_is_tank: bool,
    get_path_result: bool,
    go_to_dest_result: bool,
    random_walk_result: bool,
    active_animal: u32,
    active_show_mgr: u32,
    active_ai_mgr: u32,
    active_habs: Vec<u32>,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    goal_tile: 0,
    reached_target: false,
    cur_hab_first: 0,
    cur_hab_second: 0,
    get_hab_count: 0,
    home_hab: 0,
    show_info: 0,
    gate_tile_in: 0,
    show_portal: 0,
    is_show_neighbor: false,
    habitat_is_tank: false,
    get_path_result: false,
    go_to_dest_result: false,
    random_walk_result: false,
    active_animal: 0,
    active_show_mgr: 0,
    active_ai_mgr: 0,
    active_habs: Vec::new(),
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.goal_tile = 0;
    g.reached_target = false;
    g.cur_hab_first = 0;
    g.cur_hab_second = 0;
    g.get_hab_count = 0;
    g.home_hab = 0;
    g.show_info = 0;
    g.gate_tile_in = 0;
    g.show_portal = 0;
    g.is_show_neighbor = false;
    g.habitat_is_tank = false;
    g.get_path_result = false;
    g.go_to_dest_result = false;
    g.random_walk_result = false;
    g.active_animal = 0;
    g.active_show_mgr = 0;
    g.active_ai_mgr = 0;
    g.active_habs.clear();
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

unsafe extern "thiscall" fn stub_goal_set_done(_this: u32, done: u8) {
    FAKE.lock().unwrap().calls.push(format!("setDone({done})"));
}

unsafe extern "thiscall" fn stub_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("clear".into());
}

unsafe extern "thiscall" fn stub_goal_get_goal_tile(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn stub_goal_reached_target(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().reached_target)
}

unsafe extern "thiscall" fn stub_animal_handle_msg(
    _this: u32,
    msg: u32,
    a: u32,
    b: u32,
    c: u32,
    d: u32,
    e: u32,
) {
    FAKE.lock()
        .unwrap()
        .calls
        .push(format!("handleMsg({msg:#x},{a},{b:#x},{c},{d},{e})"));
}

unsafe extern "thiscall" fn stub_animal_add_to_map_74(_this: u32) -> u32 {
    FAKE.lock().unwrap().calls.push("addToMap_74".into());
    1
}

unsafe extern "thiscall" fn stub_animal_remove_from_map_78(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("removeFromMap_78({flag})"));
}

unsafe extern "thiscall" fn stub_animal_slot_84(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("slot_84({flag})"));
}

unsafe extern "thiscall" fn stub_animal_set_anim_1b0(_this: u32, str_ptr: u32) {
    let bytes = vanilla_string::object_bytes(str_ptr);
    let s = String::from_utf8_lossy(&bytes).into_owned();
    FAKE.lock().unwrap().calls.push(format!("setAnim_1b0({s})"));
}

unsafe extern "thiscall" fn stub_animal_get_habitat(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let idx = g.get_hab_count;
    g.get_hab_count += 1;
    if idx == 0 { g.cur_hab_first } else { g.cur_hab_second }
}

unsafe extern "thiscall" fn stub_animal_show_failed_2c4(_this: u32) {
    FAKE.lock().unwrap().calls.push("showFailed_2c4".into());
}

unsafe extern "thiscall" fn stub_animal_set_goal_tile_2d8(_this: u32, tile: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("setGoalTile_2d8({tile:#x},{flag})"));
}

unsafe extern "thiscall" fn stub_habitat_is_tank(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().habitat_is_tank)
}

// ---- Test intercepts ------------------------------------------------------------------------------------------------

fn intercept_get_show_info(show_mgr: u32, id: u16) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if show_mgr != g.active_show_mgr {
        return None;
    }
    let res = g.show_info;
    g.calls.push(format!("getShowInfo({id})={res:#x}"));
    Some(res)
}

fn intercept_get_home_habitat(animal: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if animal != g.active_animal {
        return None;
    }
    let res = g.home_hab;
    g.calls.push(format!("getHomeHabitat()={res:#x}"));
    Some(res)
}

fn intercept_get_gate_tile_in(habitat: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if !g.active_habs.contains(&habitat) {
        return None;
    }
    let res = g.gate_tile_in;
    g.calls.push(format!("getGateTileIn({habitat:#x})={res:#x}"));
    Some(res)
}

fn intercept_get_show_portal(habitat: u32, other: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if !g.active_habs.contains(&habitat) {
        return None;
    }
    let res = g.show_portal;
    g.calls.push(format!("getShowPortal({habitat:#x},{other:#x})={res:#x}"));
    Some(res)
}

fn intercept_is_show_neighbor(habitat: u32, neighbor: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if !g.active_habs.contains(&habitat) {
        return None;
    }
    let res = g.is_show_neighbor;
    g.calls.push(format!("isShowNeighbor({habitat:#x},{neighbor:#x})={res}"));
    Some(res)
}

fn intercept_get_path(unit: u32, pos_ptr: u32, flag: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_animal {
        return None;
    }
    let x = get_from_memory::<i32>(pos_ptr);
    let y = get_from_memory::<i32>(pos_ptr + 4);
    let z = get_from_memory::<i32>(pos_ptr + 8);
    let res = g.get_path_result;
    g.calls.push(format!("getPathPos([{x},{y},{z}],{flag})={res}"));
    Some(res)
}

fn intercept_go_to_dest_moving(unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_animal {
        return None;
    }
    let res = g.go_to_dest_result;
    g.calls.push(format!("goToDest({run},{force})={res}"));
    Some(res)
}

fn intercept_random_walk(ai_mgr: u32, unit: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if ai_mgr != g.active_ai_mgr && unit != g.active_animal {
        return None;
    }
    let res = g.random_walk_result;
    g.calls.push(format!("fRandomWalk()={res}"));
    Some(res)
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *ztshowmgr_intercept::GET_SHOW_INFO.lock().unwrap() = Some(intercept_get_show_info);
        *ztanimal_intercept::GET_HOME_HABITAT.lock().unwrap() = Some(intercept_get_home_habitat);
        *zthabitat_intercept::GET_GATE_TILE_IN.lock().unwrap() = Some(intercept_get_gate_tile_in);
        *zthabitat_intercept::GET_SHOW_PORTAL.lock().unwrap() = Some(intercept_get_show_portal);
        *zthabitat_intercept::IS_SHOW_NEIGHBOR.lock().unwrap() = Some(intercept_is_show_neighbor);
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(intercept_get_path);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(intercept_go_to_dest_moving);
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = Some(intercept_random_walk);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *ztshowmgr_intercept::GET_SHOW_INFO.lock().unwrap() = None;
        *ztanimal_intercept::GET_HOME_HABITAT.lock().unwrap() = None;
        *zthabitat_intercept::GET_GATE_TILE_IN.lock().unwrap() = None;
        *zthabitat_intercept::GET_SHOW_PORTAL.lock().unwrap() = None;
        *zthabitat_intercept::IS_SHOW_NEIGHBOR.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = None;
    }
}

// ---- Fake world, habitat grid, and habitats -------------------------------------------------------------------------

struct FakeEnv {
    world_buf: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    tiles: Box<[u8; 4 * 4 * TILE_STRIDE]>,
    hab_mgr_buf: Box<[u32; vanilla::ZT_HABITAT_MGR / 4]>,
    grid_cols: Box<[u32; 4 * 3]>,
    grid_cells: Box<[[u8; 4 * 0x28]; 4]>,
    show_mgr_buf: Box<[u32; vanilla::ZT_SHOW_MGR / 4]>,
    ai_mgr_buf: Box<[u32; vanilla::ZT_AI_MGR / 4]>,
    saved_world: u32,
    saved_hab_mgr: u32,
    saved_show_mgr: u32,
    saved_ai_mgr: u32,
}

impl FakeEnv {
    fn new() -> Self {
        let mut world_buf = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let mut tiles = Box::new([0u8; 4 * 4 * TILE_STRIDE]);
        for x in 0..4usize {
            for y in 0..4usize {
                let off = (x * 4 + y) * TILE_STRIDE;
                let addr = tiles.as_mut_ptr() as u32 + off as u32;
                save_to_memory(addr + 0x34, x as i32);
                save_to_memory(addr + 0x38, y as i32);
                save_to_memory(addr + 0x3c, 1i32); // tile z = 1
            }
        }
        let world_addr = world_buf.as_mut_ptr() as u32;
        let map_addr = world_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, 4u32);
        save_to_memory(map_addr + MAP_HEIGHT, 4u32);
        save_to_memory(map_addr + MAP_TILES, tiles.as_ptr() as u32);

        let mut grid_cells = Box::new([[0u8; 4 * 0x28]; 4]);
        let mut grid_cols = Box::new([0u32; 4 * 3]);
        for x in 0..4usize {
            grid_cols[x * 3] = grid_cells[x].as_mut_ptr() as u32;
        }
        let mut hab_mgr_buf = Box::new([0u32; vanilla::ZT_HABITAT_MGR / 4]);
        let hab_mgr_addr = hab_mgr_buf.as_mut_ptr() as u32;
        save_to_memory(hab_mgr_addr + 0x28, grid_cols.as_ptr() as u32);

        let show_mgr_buf = Box::new([0u32; vanilla::ZT_SHOW_MGR / 4]);
        let ai_mgr_buf = Box::new([0u32; vanilla::ZT_AI_MGR / 4]);

        let saved_world = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let saved_hab_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR);
        let saved_show_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTSHOWMGR);
        let saved_ai_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTAIMGR);

        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, world_addr);
        save_to_memory(base() + RVA_GLOBAL_ZTHABITATMGR, hab_mgr_addr);
        save_to_memory(base() + RVA_GLOBAL_ZTSHOWMGR, show_mgr_buf.as_ptr() as u32);
        save_to_memory(base() + RVA_GLOBAL_ZTAIMGR, ai_mgr_buf.as_ptr() as u32);

        Self {
            world_buf,
            tiles,
            hab_mgr_buf,
            grid_cols,
            grid_cells,
            show_mgr_buf,
            ai_mgr_buf,
            saved_world,
            saved_hab_mgr,
            saved_show_mgr,
            saved_ai_mgr,
        }
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((x * 4 + y) * TILE_STRIDE) as u32
    }

    fn set_habitat_at(&mut self, x: usize, y: usize, hab: u32) {
        let cell_addr = self.grid_cells[x].as_mut_ptr() as u32 + (y * 0x28) as u32;
        save_to_memory(cell_addr, hab);
    }

    fn show_mgr_addr(&self) -> u32 {
        self.show_mgr_buf.as_ptr() as u32
    }

    fn ai_mgr_addr(&self) -> u32 {
        self.ai_mgr_buf.as_ptr() as u32
    }
}

impl Drop for FakeEnv {
    fn drop(&mut self) {
        let _ = (&self.world_buf, &self.hab_mgr_buf, &self.grid_cols);
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, self.saved_world);
        save_to_memory(base() + RVA_GLOBAL_ZTHABITATMGR, self.saved_hab_mgr);
        save_to_memory(base() + RVA_GLOBAL_ZTSHOWMGR, self.saved_show_mgr);
        save_to_memory(base() + RVA_GLOBAL_ZTAIMGR, self.saved_ai_mgr);
    }
}

struct FakeHabitat {
    vtable: Box<[u32; HABITAT_VTABLE_SLOTS]>,
    buf: Box<[u32; vanilla::ZT_TANK_EXHIBIT / 4]>,
    tiles_head: Box<[u32; 3]>,
    tiles_node: Box<[u32; 3]>,
    name_cstr: Box<[u8]>,
}

impl FakeHabitat {
    fn new(name: &str, first_tile: u32, tank_depth: i32, is_show: u32) -> Self {
        let mut vtable = Box::new([0u32; HABITAT_VTABLE_SLOTS]);
        vtable[0x20 / 4] = stub_habitat_is_tank as *const () as usize as u32;

        let mut buf = Box::new([0u32; vanilla::ZT_TANK_EXHIBIT / 4]);
        let mut tiles_head = Box::new([0u32; 3]);
        let mut tiles_node = Box::new([0u32; 3]);
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        let name_cstr = bytes.into_boxed_slice();

        let head_addr = tiles_head.as_mut_ptr() as u32;
        let node_addr = tiles_node.as_mut_ptr() as u32;
        tiles_head[0] = node_addr;
        tiles_head[1] = node_addr;
        tiles_node[0] = head_addr;
        tiles_node[1] = head_addr;
        tiles_node[2] = first_tile;

        let addr = buf.as_mut_ptr() as u32;
        buf[0] = vtable.as_ptr() as u32;
        save_to_memory(addr + HABITAT_IS_SHOW_04, is_show);
        save_to_memory(addr + HABITAT_TILES_HEAD_40, head_addr);
        save_to_memory(addr + HABITAT_NAME_154, name_cstr.as_ptr() as u32);
        save_to_memory(addr + HABITAT_TANK_DEPTH_188, tank_depth);

        Self { vtable, buf, tiles_head, tiles_node, name_cstr }
    }

    fn addr(&self) -> u32 {
        let _ = (&self.vtable, &self.tiles_head, &self.tiles_node, &self.name_cstr);
        self.buf.as_ptr() as u32
    }
}

struct AnimalFixture {
    goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    animal_vtable: Box<[u32; ANIMAL_VTABLE_SLOTS]>,
    goal_buf: Box<[u32; SHOW_GOAL_SIZE as usize / 4]>,
    type_buf: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    animal_buf: Box<[u32; vanilla::ZT_ANIMAL / 4]>,
    target_list_head: Box<[u32; 5]>,
    name_cstr: Box<[u8]>,
}

impl AnimalFixture {
    fn new(name: &str) -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x48 / 4] = stub_goal_set_done as *const () as usize as u32;
        goal_vtable[0x5c / 4] = stub_goal_clear as *const () as usize as u32;
        goal_vtable[0x6c / 4] = stub_goal_get_goal_tile as *const () as usize as u32;
        goal_vtable[0x84 / 4] = stub_goal_reached_target as *const () as usize as u32;

        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = stub_type_is_cast_class as *const () as usize as u32;

        let mut animal_vtable = Box::new([0u32; ANIMAL_VTABLE_SLOTS]);
        animal_vtable[0] = stub_animal_handle_msg as *const () as usize as u32;
        animal_vtable[0x74 / 4] = stub_animal_add_to_map_74 as *const () as usize as u32;
        animal_vtable[0x78 / 4] = stub_animal_remove_from_map_78 as *const () as usize as u32;
        animal_vtable[0x84 / 4] = stub_animal_slot_84 as *const () as usize as u32;
        animal_vtable[0x1b0 / 4] = stub_animal_set_anim_1b0 as *const () as usize as u32;
        animal_vtable[0x24c / 4] = stub_animal_get_habitat as *const () as usize as u32;
        animal_vtable[0x2c4 / 4] = stub_animal_show_failed_2c4 as *const () as usize as u32;
        animal_vtable[0x2d8 / 4] = stub_animal_set_goal_tile_2d8 as *const () as usize as u32;

        let mut goal_buf = Box::new([0u32; SHOW_GOAL_SIZE as usize / 4]);
        let mut type_buf = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        let mut animal_buf = Box::new([0u32; vanilla::ZT_ANIMAL / 4]);
        let mut target_list_head = Box::new([0u32; 5]);

        let head_addr = target_list_head.as_mut_ptr() as u32;
        target_list_head[0] = head_addr;
        target_list_head[1] = head_addr;

        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        let name_cstr = bytes.into_boxed_slice();

        type_buf[0] = type_vtable.as_ptr() as u32;
        animal_buf[0] = animal_vtable.as_ptr() as u32;
        let animal_addr = animal_buf.as_mut_ptr() as u32;
        save_to_memory(animal_addr + ENTITY_NAME_108, name_cstr.as_ptr() as u32);
        save_to_memory(animal_addr + ENTITY_ID_124, 777u32);
        save_to_memory(animal_addr + ENTITY_TYPE_128, type_buf.as_ptr() as u32);
        save_to_memory(animal_addr + UNIT_TARGET_LIST_154, head_addr);
        save_to_memory(animal_addr + ANIMAL_SHOW_ID_254, 42u16);

        let goal_addr = goal_buf.as_mut_ptr() as u32;
        goal_buf[0] = goal_vtable.as_ptr() as u32;
        save_to_memory(goal_addr + goal_offsets::UNIT, animal_addr);
        save_to_memory(goal_addr + goal_offsets::ANIMAL, animal_addr);

        Self {
            goal_vtable,
            type_vtable,
            animal_vtable,
            goal_buf,
            type_buf,
            animal_buf,
            target_list_head,
            name_cstr,
        }
    }

    fn goal_addr(&self) -> u32 {
        self.goal_buf.as_ptr() as u32
    }

    fn animal_addr(&self) -> u32 {
        self.animal_buf.as_ptr() as u32
    }

    fn type_addr(&self) -> u32 {
        self.type_buf.as_ptr() as u32
    }

    fn set_pos(&mut self, x: i32, y: i32, z: i32) {
        save_to_memory(self.animal_addr() + ENTITY_POS_114, x);
        save_to_memory(self.animal_addr() + ENTITY_POS_114 + 4, y);
        save_to_memory(self.animal_addr() + ENTITY_POS_114 + 8, z);
    }

    fn pos(&self) -> [i32; 3] {
        [
            get_from_memory(self.animal_addr() + ENTITY_POS_114),
            get_from_memory(self.animal_addr() + ENTITY_POS_114 + 4),
            get_from_memory(self.animal_addr() + ENTITY_POS_114 + 8),
        ]
    }
}

impl Drop for AnimalFixture {
    fn drop(&mut self) {
        let _ = (&self.goal_vtable, &self.type_vtable, &self.animal_vtable, &self.name_cstr);
        unsafe { TargetList::of_unit(self.animal_addr()).clear(&mut VanillaPool) };
    }
}

// ---- Test 1: Detours enabled ----------------------------------------------------------------------------------------

pub fn run_ztgoalshow_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 23 {
        failures.push(format!("expected 23 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test("ZTGOALSHOW_DETOURS_ENABLED", failures, failure_log)
}

// ---- Test 2: Lifecycle (constructors, destructors, getType) ---------------------------------------------------------

pub fn run_ztgoalshow_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let animal_tag = base() + RVA_TAG_ZTANIMAL;
    let bfgoal_vtable = base() + BFGOAL_VTABLE_RVA;

    for (label, is_return, vtable_rva, goal_id) in [
        ("GoToShow", false, GO_TO_SHOW_VTABLE_RVA, GO_TO_SHOW_GOAL_TYPE),
        ("ReturnFromShow", true, RETURN_FROM_SHOW_VTABLE_RVA, RETURN_FROM_SHOW_GOAL_TYPE),
    ] {
        for (case, use_unit, matches_tag) in [("matching", true, true), ("mismatch", true, false), ("null", false, false)] {
            let fx = AnimalFixture::new("Orca");
            {
                let mut g = reset_fake();
                if matches_tag {
                    g.cast_pairs.push((fx.type_addr(), animal_tag));
                }
            }
            let unit_arg = if use_unit { fx.animal_addr() } else { 0 };

            let mut real_buf = Box::new([0xaa55_aa55u32; SHOW_GOAL_SIZE as usize / 4]);
            let mut port_buf = Box::new([0xaa55_aa55u32; SHOW_GOAL_SIZE as usize / 4]);
            let r_addr = real_buf.as_mut_ptr() as u32;
            let p_addr = port_buf.as_mut_ptr() as u32;

            let (r_ret, p_ret, r_ty, p_ty, r_d0, p_d0) = if is_return {
                let r_ret = live_support::real_return_from_show_construct(r_addr, unit_arg, goal_id);
                let p_ret = ReturnFromShowGoal::construct(p_addr, unit_arg, goal_id);
                let r_ty = live_support::real_return_from_show_get_type(r_addr);
                let p_ty = ReturnFromShowGoal(p_addr).get_type();
                if goal_words(r_addr) != goal_words(p_addr) {
                    failures.push(format!("{label}::{case} ctor bytes mismatch"));
                }
                let r_d0 = live_support::real_return_from_show_destruct(r_addr, 0);
                let p_d0 = ReturnFromShowGoal::destruct(p_addr, 0);
                (r_ret, p_ret, r_ty, p_ty, r_d0, p_d0)
            } else {
                let r_ret = live_support::real_go_to_show_construct(r_addr, unit_arg, goal_id);
                let p_ret = GoToShowGoal::construct(p_addr, unit_arg, goal_id);
                let r_ty = live_support::real_go_to_show_get_type(r_addr);
                let p_ty = GoToShowGoal(p_addr).get_type();
                if goal_words(r_addr) != goal_words(p_addr) {
                    failures.push(format!("{label}::{case} ctor bytes mismatch"));
                }
                let r_d0 = live_support::real_go_to_show_destruct(r_addr, 0);
                let p_d0 = GoToShowGoal::destruct(p_addr, 0);
                (r_ret, p_ret, r_ty, p_ty, r_d0, p_d0)
            };

            if r_ret != r_addr || p_ret != p_addr {
                failures.push(format!("{label}::{case} ctor return mismatch"));
            }
            if r_ty != p_ty || p_ty != goal_id {
                failures.push(format!("{label}::{case} getType mismatch: {r_ty} vs {p_ty}"));
            }
            if r_d0 != r_addr || p_d0 != p_addr {
                failures.push(format!("{label}::{case} dtor(0) return mismatch"));
            }
            if get_from_memory::<u32>(r_addr) != bfgoal_vtable || get_from_memory::<u32>(p_addr) != bfgoal_vtable {
                failures.push(format!("{label}::{case} dtor(0) did not restore BFGoal vtable"));
            }
            let _ = vtable_rva;
        }

        // flags = 1 on vanilla operator_new memory
        let r_mem = unsafe { OPERATOR_NEW.original()(SHOW_GOAL_SIZE) } as u32;
        let p_mem = unsafe { OPERATOR_NEW.original()(SHOW_GOAL_SIZE) } as u32;
        drop(reset_fake());
        if is_return {
            live_support::real_return_from_show_construct(r_mem, 0, goal_id);
            ReturnFromShowGoal::construct(p_mem, 0, goal_id);
            if live_support::real_return_from_show_destruct(r_mem, 1) != r_mem
                || ReturnFromShowGoal::destruct(p_mem, 1) != p_mem
            {
                failures.push(format!("{label} dtor(1) return mismatch"));
            }
        } else {
            live_support::real_go_to_show_construct(r_mem, 0, goal_id);
            GoToShowGoal::construct(p_mem, 0, goal_id);
            if live_support::real_go_to_show_destruct(r_mem, 1) != r_mem
                || GoToShowGoal::destruct(p_mem, 1) != p_mem
            {
                failures.push(format!("{label} dtor(1) return mismatch"));
            }
        }
    }

    finish_test("ZTGOALSHOW_LIFECYCLE_LIVE", failures, failure_log)
}

// ---- Test 3: ZTGoalGoToShow::checkDone / decide / complete ----------------------------------------------------------

pub fn run_ztgoalgotoshow_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _guard = InterceptGuard::install();
    let mut env = FakeEnv::new();

    // 1) checkDone: reachedTarget false vs true
    for (case, reached) in [("not_reached", false), ("reached", true)] {
        let r = AnimalFixture::new("Orca");
        let p = AnimalFixture::new("Orca");
        {
            let mut g = reset_fake();
            g.reached_target = reached;
        }
        live_support::real_go_to_show_check_done(r.goal_addr());
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.reached_target = reached;
        }
        GoToShowGoal(p.goal_addr()).check_done();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("checkDone::{case} mismatch: {r_calls:?} vs {p_calls:?}"));
        }
    }

    // 2) decide across all branches
    let home_hab = FakeHabitat::new("HomeTank", env.tile_addr(1, 1), 6, 0);
    let show_hab = FakeHabitat::new("ShowTank", env.tile_addr(2, 1), 8, 1);
    env.set_habitat_at(1, 1, home_hab.addr());
    env.set_habitat_at(2, 1, show_hab.addr());

    let mut show_info_buf = Box::new([0u32; 0xb0 / 4]);
    save_to_memory(show_info_buf.as_mut_ptr() as u32 + SHOW_INFO_TANK_A0, show_hab.addr());
    let show_info_addr = show_info_buf.as_ptr() as u32;

    let mut portal_buf = Box::new([0u32; vanilla::ZT_TANK_WALL / 4]);
    let portal_addr = portal_buf.as_mut_ptr() as u32;
    save_to_memory(portal_addr + ENTITY_POS_114, 96i32); // tile (1, 1)
    save_to_memory(portal_addr + ENTITY_POS_114 + 4, 96i32);
    save_to_memory(portal_addr + ENTITY_ROTATION_12C, 2u32); // east -> (2, 1)

    for (case, goal_tile, show_info, cur_hab, portal, flag_20d, get_path, go_dest) in [
        ("already_has_tile", env.tile_addr(1, 1), 0, 0, 0, 0u8, false, false),
        ("no_show_info", 0, 0, home_hab.addr(), 0, 0u8, false, false),
        ("already_in_show_tank", 0, show_info_addr, show_hab.addr(), 0, 0u8, false, false),
        ("portal_success", 0, show_info_addr, home_hab.addr(), portal_addr, 0u8, true, true),
        ("portal_missing_2afc", 0, show_info_addr, home_hab.addr(), 0, 0u8, false, false),
        ("portal_path_fail_2afd", 0, show_info_addr, home_hab.addr(), portal_addr, 1u8, false, false),
    ] {
        let r = AnimalFixture::new("Orca");
        let p = AnimalFixture::new("Orca");
        save_to_memory(r.animal_addr() + ANIMAL_GOING_TO_SHOW_24F, 1u8);
        save_to_memory(p.animal_addr() + ANIMAL_GOING_TO_SHOW_24F, 1u8);
        save_to_memory(r.animal_addr() + UNIT_FLAG_20D, flag_20d);
        save_to_memory(p.animal_addr() + UNIT_FLAG_20D, flag_20d);

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.show_info = show_info;
            g.cur_hab_first = cur_hab;
            g.cur_hab_second = cur_hab;
            g.gate_tile_in = env.tile_addr(2, 1);
            g.show_portal = portal;
            g.habitat_is_tank = true;
            g.get_path_result = get_path;
            g.go_to_dest_result = go_dest;
            g.active_animal = r.animal_addr();
            g.active_show_mgr = env.show_mgr_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr()];
        }
        display_message_recorder::begin_capture();
        live_support::real_go_to_show_decide(r.goal_addr());
        let r_msgs = display_message_recorder::end_capture();
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.show_info = show_info;
            g.cur_hab_first = cur_hab;
            g.cur_hab_second = cur_hab;
            g.gate_tile_in = env.tile_addr(2, 1);
            g.show_portal = portal;
            g.habitat_is_tank = true;
            g.get_path_result = get_path;
            g.go_to_dest_result = go_dest;
            g.active_animal = p.animal_addr();
            g.active_show_mgr = env.show_mgr_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr()];
        }
        display_message_recorder::begin_capture();
        GoToShowGoal(p.goal_addr()).decide();
        let p_msgs = display_message_recorder::end_capture();
        let p_calls = take_calls();

        let r_24f = get_from_memory::<u8>(r.animal_addr() + ANIMAL_GOING_TO_SHOW_24F);
        let p_24f = get_from_memory::<u8>(p.animal_addr() + ANIMAL_GOING_TO_SHOW_24F);
        // Normalize entity pointer in captured messages (r vs p have different animal addresses)
        let r_msgs_norm: Vec<_> = r_msgs.iter().map(|(s, pr, t, e)| (s.clone(), *pr, *t, *e == r.animal_addr())).collect();
        let p_msgs_norm: Vec<_> = p_msgs.iter().map(|(s, pr, t, e)| (s.clone(), *pr, *t, *e == p.animal_addr())).collect();

        if r_calls != p_calls || r_24f != p_24f || r_msgs_norm != p_msgs_norm {
            failures.push(format!(
                "decide::{case} mismatch: calls {r_calls:?} vs {p_calls:?}, 24f {r_24f} vs {p_24f}, msgs {r_msgs_norm:?} vs {p_msgs_norm:?}"
            ));
        }
    }

    // 3) complete: cross portal + arrive + random walk, already in neighbor, non-neighbor
    for (case, cur_hab_1, cur_hab_2, is_neighbor, random_walk) in [
        ("cross_and_arrive_walk", home_hab.addr(), show_hab.addr(), true, true),
        ("already_in_show_no_walk", show_hab.addr(), show_hab.addr(), true, false),
        ("not_show_neighbor", home_hab.addr(), home_hab.addr(), false, true),
    ] {
        let mut r = AnimalFixture::new("Orca");
        let mut p = AnimalFixture::new("Orca");
        r.set_pos(96, 96, 32); // tile (1, 1)
        p.set_pos(96, 96, 32);
        save_to_memory(r.animal_addr() + UNIT_GOAL_TILE_234, env.tile_addr(2, 1));
        save_to_memory(p.animal_addr() + UNIT_GOAL_TILE_234, env.tile_addr(2, 1));
        save_to_memory(r.animal_addr() + ANIMAL_GOING_TO_SHOW_24F, 1u8);
        save_to_memory(p.animal_addr() + ANIMAL_GOING_TO_SHOW_24F, 1u8);
        save_to_memory(r.animal_addr() + ENTITY_ROTATION_12C, 0u32);
        save_to_memory(p.animal_addr() + ENTITY_ROTATION_12C, 0u32);

        {
            let mut g = reset_fake();
            g.cur_hab_first = cur_hab_1;
            g.cur_hab_second = cur_hab_2;
            g.is_show_neighbor = is_neighbor;
            g.random_walk_result = random_walk;
            g.go_to_dest_result = true;
            g.active_animal = r.animal_addr();
            g.active_ai_mgr = env.ai_mgr_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr()];
        }
        live_support::real_go_to_show_complete(r.goal_addr());
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.cur_hab_first = cur_hab_1;
            g.cur_hab_second = cur_hab_2;
            g.is_show_neighbor = is_neighbor;
            g.random_walk_result = random_walk;
            g.go_to_dest_result = true;
            g.active_animal = p.animal_addr();
            g.active_ai_mgr = env.ai_mgr_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr()];
        }
        GoToShowGoal(p.goal_addr()).complete();
        let p_calls = take_calls();

        let r_rot = get_from_memory::<u32>(r.animal_addr() + ENTITY_ROTATION_12C);
        let p_rot = get_from_memory::<u32>(p.animal_addr() + ENTITY_ROTATION_12C);
        let r_24f = get_from_memory::<u8>(r.animal_addr() + ANIMAL_GOING_TO_SHOW_24F);
        let p_24f = get_from_memory::<u8>(p.animal_addr() + ANIMAL_GOING_TO_SHOW_24F);
        if r_calls != p_calls || r.pos() != p.pos() || r_rot != p_rot || r_24f != p_24f {
            failures.push(format!(
                "complete::{case} mismatch: calls {r_calls:?} vs {p_calls:?}, pos {:?} vs {:?}, rot {r_rot} vs {p_rot}, 24f {r_24f} vs {p_24f}",
                r.pos(),
                p.pos()
            ));
        }
    }

    finish_test("ZTGOALGOTOSHOW_LIVE", failures, failure_log)
}

// ---- Test 4: ZTGoalReturnFromShow::decide / complete ----------------------------------------------------------------

pub fn run_ztgoalreturnfromshow_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _guard = InterceptGuard::install();
    let mut env = FakeEnv::new();

    let home_hab = FakeHabitat::new("HomeTank", env.tile_addr(1, 1), 6, 0);
    let show_hab = FakeHabitat::new("ShowTank", env.tile_addr(2, 1), 8, 1);
    let non_show_hab = FakeHabitat::new("OtherTank", env.tile_addr(2, 2), 6, 0);
    env.set_habitat_at(1, 1, home_hab.addr());
    env.set_habitat_at(2, 1, show_hab.addr());

    let mut portal_buf = Box::new([0u32; vanilla::ZT_TANK_WALL / 4]);
    let portal_addr = portal_buf.as_mut_ptr() as u32;
    save_to_memory(portal_addr + ENTITY_POS_114, 160i32); // tile (2, 1)
    save_to_memory(portal_addr + ENTITY_POS_114 + 4, 96i32);
    save_to_memory(portal_addr + ENTITY_ROTATION_12C, 6u32); // west -> (1, 1)

    // 1) decide across all branches
    for (case, goal_tile, home, cur, is_tank, portal, get_path, go_dest) in [
        ("already_has_tile", env.tile_addr(1, 1), 0, 0, true, 0, false, false),
        ("no_home_has_cur", 0, 0, show_hab.addr(), true, 0, false, false),
        ("no_home_no_cur", 0, 0, 0, true, 0, false, false),
        ("already_in_home", 0, home_hab.addr(), home_hab.addr(), true, 0, false, false),
        ("cur_not_show_flag", 0, home_hab.addr(), non_show_hab.addr(), true, 0, false, false),
        ("cur_not_tank", 0, home_hab.addr(), show_hab.addr(), false, 0, false, false),
        ("portal_success", 0, home_hab.addr(), show_hab.addr(), true, portal_addr, true, true),
        ("portal_missing", 0, home_hab.addr(), show_hab.addr(), true, 0, false, false),
    ] {
        let r = AnimalFixture::new("Orca");
        let p = AnimalFixture::new("Orca");
        save_to_memory(r.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250, 1u8);
        save_to_memory(p.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250, 1u8);

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.home_hab = home;
            g.cur_hab_first = cur;
            g.cur_hab_second = cur;
            g.habitat_is_tank = is_tank;
            g.gate_tile_in = env.tile_addr(1, 1);
            g.show_portal = portal;
            g.get_path_result = get_path;
            g.go_to_dest_result = go_dest;
            g.active_animal = r.animal_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr(), non_show_hab.addr()];
        }
        display_message_recorder::begin_capture();
        live_support::real_return_from_show_decide(r.goal_addr());
        let r_msgs = display_message_recorder::end_capture();
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.goal_tile = goal_tile;
            g.home_hab = home;
            g.cur_hab_first = cur;
            g.cur_hab_second = cur;
            g.habitat_is_tank = is_tank;
            g.gate_tile_in = env.tile_addr(1, 1);
            g.show_portal = portal;
            g.get_path_result = get_path;
            g.go_to_dest_result = go_dest;
            g.active_animal = p.animal_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr(), non_show_hab.addr()];
        }
        display_message_recorder::begin_capture();
        ReturnFromShowGoal(p.goal_addr()).decide();
        let p_msgs = display_message_recorder::end_capture();
        let p_calls = take_calls();

        let r_250 = get_from_memory::<u8>(r.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250);
        let p_250 = get_from_memory::<u8>(p.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250);
        let r_msgs_norm: Vec<_> = r_msgs.iter().map(|(s, pr, t, e)| (s.clone(), *pr, *t, *e == r.animal_addr())).collect();
        let p_msgs_norm: Vec<_> = p_msgs.iter().map(|(s, pr, t, e)| (s.clone(), *pr, *t, *e == p.animal_addr())).collect();

        if r_calls != p_calls || r_250 != p_250 || r_msgs_norm != p_msgs_norm {
            failures.push(format!(
                "decide::{case} mismatch: calls {r_calls:?} vs {p_calls:?}, 250 {r_250} vs {p_250}, msgs {r_msgs_norm:?} vs {p_msgs_norm:?}"
            ));
        }
    }

    // 2) complete: cross portal vs already in home vs not show neighbor
    for (case, cur_hab, is_neighbor) in [
        ("cross_back_home", show_hab.addr(), true),
        ("already_home", home_hab.addr(), true),
        ("not_neighbor", show_hab.addr(), false),
    ] {
        let mut r = AnimalFixture::new("Orca");
        let mut p = AnimalFixture::new("Orca");
        r.set_pos(160, 96, 32); // tile (2, 1)
        p.set_pos(160, 96, 32);
        save_to_memory(r.animal_addr() + UNIT_GOAL_TILE_234, env.tile_addr(1, 1));
        save_to_memory(p.animal_addr() + UNIT_GOAL_TILE_234, env.tile_addr(1, 1));
        save_to_memory(r.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250, 1u8);
        save_to_memory(p.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250, 1u8);
        save_to_memory(r.animal_addr() + ENTITY_ROTATION_12C, 0u32);
        save_to_memory(p.animal_addr() + ENTITY_ROTATION_12C, 0u32);

        {
            let mut g = reset_fake();
            g.cur_hab_first = cur_hab;
            g.cur_hab_second = cur_hab;
            g.is_show_neighbor = is_neighbor;
            g.active_animal = r.animal_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr()];
        }
        live_support::real_return_from_show_complete(r.goal_addr());
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.cur_hab_first = cur_hab;
            g.cur_hab_second = cur_hab;
            g.is_show_neighbor = is_neighbor;
            g.active_animal = p.animal_addr();
            g.active_habs = vec![home_hab.addr(), show_hab.addr()];
        }
        ReturnFromShowGoal(p.goal_addr()).complete();
        let p_calls = take_calls();

        let r_rot = get_from_memory::<u32>(r.animal_addr() + ENTITY_ROTATION_12C);
        let p_rot = get_from_memory::<u32>(p.animal_addr() + ENTITY_ROTATION_12C);
        let r_250 = get_from_memory::<u8>(r.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250);
        let p_250 = get_from_memory::<u8>(p.animal_addr() + ANIMAL_RETURNING_FROM_SHOW_250);
        if r_calls != p_calls || r.pos() != p.pos() || r_rot != p_rot || r_250 != p_250 {
            failures.push(format!(
                "complete::{case} mismatch: calls {r_calls:?} vs {p_calls:?}, pos {:?} vs {:?}, rot {r_rot} vs {p_rot}, 250 {r_250} vs {p_250}",
                r.pos(),
                p.pos()
            ));
        }
    }

    finish_test("ZTGOALRETURNFROMSHOW_LIVE", failures, failure_log)
}

// ---- Test 5 & 6: ZTGoalConductShow & ZTGoalTrickFood ----------------------------------------------------------------

struct ConductTrickState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    cur_hab: u32,
    is_tank: bool,
    platform_pos: [i32; 3],
    gate_out: u32,
    gate_pass_in: u32,
    show_stopped: bool,
    keeper_state: i32,
    type_id: u32,
    show_info: u32,
    get_path_result: bool,
    go_to_dest_result: bool,
    active_unit: u32,
    active_hab: u32,
    active_show_mgr: u32,
    active_show_info: u32,
}

static CT_FAKE: Mutex<ConductTrickState> = Mutex::new(ConductTrickState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    goal_tile: 0,
    cur_hab: 0,
    is_tank: false,
    platform_pos: [0, 0, 0],
    gate_out: 0,
    gate_pass_in: 0,
    show_stopped: false,
    keeper_state: 0,
    type_id: 0,
    show_info: 0,
    get_path_result: false,
    go_to_dest_result: false,
    active_unit: 0,
    active_hab: 0,
    active_show_mgr: 0,
    active_show_info: 0,
});

fn reset_ct() -> std::sync::MutexGuard<'static, ConductTrickState> {
    let mut g = CT_FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.goal_tile = 0;
    g.cur_hab = 0;
    g.is_tank = false;
    g.platform_pos = [0, 0, 0];
    g.gate_out = 0;
    g.gate_pass_in = 0;
    g.show_stopped = false;
    g.keeper_state = 0;
    g.type_id = 0;
    g.show_info = 0;
    g.get_path_result = false;
    g.go_to_dest_result = false;
    g.active_unit = 0;
    g.active_hab = 0;
    g.active_show_mgr = 0;
    g.active_show_info = 0;
    g
}

fn take_ct_calls() -> Vec<String> {
    std::mem::take(&mut CT_FAKE.lock().unwrap().calls)
}

unsafe extern "thiscall" fn ct_type_is_cast_class(this: u32, tag: u32) -> u32 {
    let g = CT_FAKE.lock().unwrap();
    u32::from(g.cast_pairs.contains(&(this, tag)))
}

unsafe extern "thiscall" fn ct_type_get_type_id(_this: u32) -> u32 {
    let mut g = CT_FAKE.lock().unwrap();
    let id = g.type_id;
    g.calls.push(format!("getTypeId->{id}"));
    id
}

unsafe extern "thiscall" fn ct_goal_set_done(_this: u32, done: u8) {
    CT_FAKE.lock().unwrap().calls.push(format!("setDone({done})"));
}

unsafe extern "thiscall" fn ct_goal_clear(_this: u32) {
    CT_FAKE.lock().unwrap().calls.push("clear".to_string());
}

unsafe extern "thiscall" fn ct_goal_get_goal_tile(_this: u32) -> u32 {
    CT_FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn ct_hab_is_tank(_this: u32) -> u32 {
    let mut g = CT_FAKE.lock().unwrap();
    let v = g.is_tank;
    g.calls.push(format!("isTank->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn ct_unit_update_anim_13c(_this: u32) {
    CT_FAKE.lock().unwrap().calls.push("updateAnim13c".to_string());
}

unsafe extern "thiscall" fn ct_unit_clear_goal_174(_this: u32) {
    CT_FAKE.lock().unwrap().calls.push("clearGoal174".to_string());
}

unsafe extern "thiscall" fn ct_unit_adjust_needs_1fc(_this: u32, deltas: *const i32) {
    let slice = unsafe { std::slice::from_raw_parts(deltas, 6) };
    CT_FAKE.lock().unwrap().calls.push(format!("adjustNeeds({slice:?})"));
}

unsafe extern "thiscall" fn ct_unit_set_show_state_20c(_this: u32, a: u32, b: u32) {
    CT_FAKE
        .lock()
        .unwrap()
        .calls
        .push(format!("setShowState({},{})", a & 0xffff, b & 0xffff));
}

unsafe extern "thiscall" fn ct_unit_get_habitat(_this: u32) -> u32 {
    let g = CT_FAKE.lock().unwrap();
    g.cur_hab
}

unsafe extern "thiscall" fn ct_unit_trick_food_failed_2c0(_this: u32) {
    CT_FAKE.lock().unwrap().calls.push("trickFoodFailed2c0".to_string());
}

unsafe extern "thiscall" fn ct_keeper_get_show_state_2c8(_this: u32) -> i32 {
    let mut g = CT_FAKE.lock().unwrap();
    let s = g.keeper_state;
    g.calls.push(format!("getShowState2c8->{s}"));
    s
}

unsafe extern "thiscall" fn ct_do_keeper_event_stub(show: *const u32, event_id: u32, entity_id: u32) {
    let mut g = CT_FAKE.lock().unwrap();
    let off = (show as u32).wrapping_sub(g.active_show_info);
    g.calls
        .push(format!("doKeeperEvent(off={off},id={event_id:#x},ent={entity_id})"));
}

fn ct_hook_platform_pos(hab: u32) -> Option<[i32; 3]> {
    let mut g = CT_FAKE.lock().unwrap();
    if hab != g.active_hab {
        return None;
    }
    let pos = g.platform_pos;
    g.calls.push(format!("getPlatformPos({pos:?})"));
    Some(pos)
}

fn ct_hook_gate_out(hab: u32) -> Option<u32> {
    let mut g = CT_FAKE.lock().unwrap();
    if hab != g.active_hab {
        return None;
    }
    let tile = g.gate_out;
    g.calls.push("getGateTileOut".to_string());
    Some(tile)
}

fn ct_hook_gate_pass_in(hab: u32, unit: u32) -> Option<u32> {
    let mut g = CT_FAKE.lock().unwrap();
    if hab != g.active_hab || unit != g.active_unit {
        return None;
    }
    let tile = g.gate_pass_in;
    g.calls.push(format!("getGateTilePassIn->{}", tile != 0));
    Some(tile)
}

fn ct_hook_add_show_unit(hab: u32, unit: u32) -> Option<u32> {
    let mut g = CT_FAKE.lock().unwrap();
    if hab != g.active_hab || unit != g.active_unit {
        return None;
    }
    g.calls.push("addShowUnit".to_string());
    Some(1)
}

fn ct_hook_is_show_stopped(hab: u32) -> Option<bool> {
    let mut g = CT_FAKE.lock().unwrap();
    if hab != g.active_hab {
        return None;
    }
    let s = g.show_stopped;
    g.calls.push(format!("isShowStopped->{s}"));
    Some(s)
}

fn ct_hook_face_away(unit: u32, tile: u32) -> bool {
    let mut g = CT_FAKE.lock().unwrap();
    if unit != g.active_unit {
        return false;
    }
    let matched = tile == g.gate_out;
    g.calls.push(format!("faceAwayFromTile(match={matched})"));
    true
}

fn ct_hook_get_show_info(mgr: u32, show_id: u16) -> Option<u32> {
    let mut g = CT_FAKE.lock().unwrap();
    if mgr != g.active_show_mgr {
        return None;
    }
    g.calls.push(format!("getShowInfo({show_id})"));
    Some(g.show_info)
}

fn ct_hook_remove_unit(show_info: u32, type_id: u32, entity_id: u32) -> bool {
    let mut g = CT_FAKE.lock().unwrap();
    if show_info != g.active_show_info {
        return false;
    }
    g.calls.push(format!("removeUnit({type_id},{entity_id})"));
    true
}

fn ct_hook_get_path(unit: u32, pos_ptr: u32, flag: u32) -> Option<bool> {
    let mut g = CT_FAKE.lock().unwrap();
    if unit != g.active_unit {
        return None;
    }
    let x = get_from_memory::<i32>(pos_ptr);
    let y = get_from_memory::<i32>(pos_ptr + 4);
    let z = get_from_memory::<i32>(pos_ptr + 8);
    let res = g.get_path_result;
    g.calls.push(format!("getPath(({x},{y},{z}),{flag})->{res}"));
    Some(res)
}

fn ct_hook_go_to_dest(unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = CT_FAKE.lock().unwrap();
    if unit != g.active_unit {
        return None;
    }
    let res = g.go_to_dest_result;
    g.calls.push(format!("goToDest({run},{force})->{res}"));
    Some(res)
}

struct CtInterceptGuard;
impl CtInterceptGuard {
    fn install() -> Self {
        *zthabitat_intercept::GET_PLATFORM_POS.lock().unwrap() = Some(ct_hook_platform_pos);
        *zthabitat_intercept::GET_GATE_TILE_OUT.lock().unwrap() = Some(ct_hook_gate_out);
        *zthabitat_intercept::GET_GATE_TILE_PASS_IN.lock().unwrap() = Some(ct_hook_gate_pass_in);
        *zthabitat_intercept::ADD_SHOW_UNIT.lock().unwrap() = Some(ct_hook_add_show_unit);
        *zthabitat_intercept::IS_SHOW_STOPPED.lock().unwrap() = Some(ct_hook_is_show_stopped);
        *bfunit_intercept::FACE_AWAY_FROM_TILE.lock().unwrap() = Some(ct_hook_face_away);
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(ct_hook_get_path);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(ct_hook_go_to_dest);
        *ztshowmgr_intercept::GET_SHOW_INFO.lock().unwrap() = Some(ct_hook_get_show_info);
        *ztshowinfo_intercept::REMOVE_UNIT.lock().unwrap() = Some(ct_hook_remove_unit);
        Self
    }
}
impl Drop for CtInterceptGuard {
    fn drop(&mut self) {
        *zthabitat_intercept::GET_PLATFORM_POS.lock().unwrap() = None;
        *zthabitat_intercept::GET_GATE_TILE_OUT.lock().unwrap() = None;
        *zthabitat_intercept::GET_GATE_TILE_PASS_IN.lock().unwrap() = None;
        *zthabitat_intercept::ADD_SHOW_UNIT.lock().unwrap() = None;
        *zthabitat_intercept::IS_SHOW_STOPPED.lock().unwrap() = None;
        *bfunit_intercept::FACE_AWAY_FROM_TILE.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        *ztshowmgr_intercept::GET_SHOW_INFO.lock().unwrap() = None;
        *ztshowinfo_intercept::REMOVE_UNIT.lock().unwrap() = None;
    }
}

struct CtUnitFixture {
    goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    unit_vtable: Box<[u32; ANIMAL_VTABLE_SLOTS]>,
    goal: Box<[u32; SHOW_GOAL_SIZE as usize / 4]>,
    entity_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    unit: Box<[u32; 0x3b0 / 4]>,
}

impl CtUnitFixture {
    fn new() -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x48 / 4] = ct_goal_set_done as *const () as u32;
        goal_vtable[0x5c / 4] = ct_goal_clear as *const () as u32;
        goal_vtable[0x6c / 4] = ct_goal_get_goal_tile as *const () as u32;

        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = ct_type_is_cast_class as *const () as u32;
        type_vtable[0x20 / 4] = ct_type_get_type_id as *const () as u32;

        let mut unit_vtable = Box::new([0u32; ANIMAL_VTABLE_SLOTS]);
        unit_vtable[0x74 / 4] = stub_animal_add_to_map_74 as *const () as u32;
        unit_vtable[0x78 / 4] = stub_animal_remove_from_map_78 as *const () as u32;
        unit_vtable[0x84 / 4] = stub_animal_slot_84 as *const () as u32;
        unit_vtable[0x13c / 4] = ct_unit_update_anim_13c as *const () as u32;
        unit_vtable[0x174 / 4] = ct_unit_clear_goal_174 as *const () as u32;
        unit_vtable[0x1fc / 4] = ct_unit_adjust_needs_1fc as *const () as u32;
        unit_vtable[0x20c / 4] = ct_unit_set_show_state_20c as *const () as u32;
        unit_vtable[0x24c / 4] = ct_unit_get_habitat as *const () as u32;
        unit_vtable[0x2c0 / 4] = ct_unit_trick_food_failed_2c0 as *const () as u32;
        unit_vtable[0x2c8 / 4] = ct_keeper_get_show_state_2c8 as *const () as u32;

        let mut entity_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        entity_type[0] = type_vtable.as_ptr() as u32;

        let mut unit = Box::new([0u32; 0x3b0 / 4]);
        unit[0] = unit_vtable.as_ptr() as u32;
        let u_addr = unit.as_mut_ptr() as u32;
        save_to_memory(u_addr + ENTITY_ID_124, 99u32);
        save_to_memory(u_addr + ENTITY_TYPE_128, entity_type.as_ptr() as u32);

        let mut goal = Box::new([0u32; SHOW_GOAL_SIZE as usize / 4]);
        goal[0] = goal_vtable.as_ptr() as u32;
        let g_addr = goal.as_mut_ptr() as u32;
        save_to_memory(g_addr + goal_offsets::UNIT, u_addr);
        save_to_memory(g_addr + goal_offsets::COG_GOAL, u_addr + 0x15c);
        save_to_memory(g_addr + goal_offsets::ANIMAL, u_addr);

        Self {
            goal_vtable,
            type_vtable,
            unit_vtable,
            goal,
            entity_type,
            unit,
        }
    }

    fn goal_addr(&self) -> u32 {
        self.goal.as_ptr() as u32
    }

    fn unit_addr(&self) -> u32 {
        self.unit.as_ptr() as u32
    }

    fn type_addr(&self) -> u32 {
        self.entity_type.as_ptr() as u32
    }
}

pub fn run_ztgoalconductshow_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let keeper_tag = base() + RVA_TAG_ZTKEEPER;
    let bfgoal_vtable = base() + BFGOAL_VTABLE_RVA;

    // 1) Lifecycle: construct / getType / destruct (flags 0 and 1)
    for (case, use_unit, matches_tag) in [("matching", true, true), ("mismatch", true, false), ("null", false, false)] {
        let fx = CtUnitFixture::new();
        {
            let mut g = reset_ct();
            if matches_tag {
                g.cast_pairs.push((fx.type_addr(), keeper_tag));
            }
        }
        let unit_arg = if use_unit { fx.unit_addr() } else { 0 };
        let mut real_buf = Box::new([0xaa55_aa55u32; SHOW_GOAL_SIZE as usize / 4]);
        let mut port_buf = Box::new([0xaa55_aa55u32; SHOW_GOAL_SIZE as usize / 4]);
        let r_addr = real_buf.as_mut_ptr() as u32;
        let p_addr = port_buf.as_mut_ptr() as u32;

        let r_ret = live_support::real_conduct_show_construct(r_addr, unit_arg, CONDUCT_SHOW_GOAL_TYPE);
        let p_ret = ConductShowGoal::construct(p_addr, unit_arg, CONDUCT_SHOW_GOAL_TYPE);
        let r_ty = live_support::real_conduct_show_get_type(r_addr);
        let p_ty = ConductShowGoal(p_addr).get_type();
        if goal_words(r_addr) != goal_words(p_addr)
            || get_from_memory::<u32>(p_addr) != base() + CONDUCT_SHOW_VTABLE_RVA
        {
            failures.push(format!("ctor::{case} bytes mismatch"));
        }
        let r_d0 = live_support::real_conduct_show_destruct(r_addr, 0);
        let p_d0 = ConductShowGoal::destruct(p_addr, 0);
        if r_ret != r_addr
            || p_ret != p_addr
            || r_ty != p_ty
            || p_ty != CONDUCT_SHOW_GOAL_TYPE
            || r_d0 != r_addr
            || p_d0 != p_addr
            || get_from_memory::<u32>(r_addr) != bfgoal_vtable
            || get_from_memory::<u32>(p_addr) != bfgoal_vtable
        {
            failures.push(format!("lifecycle::{case} mismatch"));
        }
    }
    {
        let r_mem = unsafe { OPERATOR_NEW.original()(SHOW_GOAL_SIZE) } as u32;
        let p_mem = unsafe { OPERATOR_NEW.original()(SHOW_GOAL_SIZE) } as u32;
        drop(reset_ct());
        live_support::real_conduct_show_construct(r_mem, 0, CONDUCT_SHOW_GOAL_TYPE);
        ConductShowGoal::construct(p_mem, 0, CONDUCT_SHOW_GOAL_TYPE);
        if live_support::real_conduct_show_destruct(r_mem, 1) != r_mem || ConductShowGoal::destruct(p_mem, 1) != p_mem {
            failures.push("dtor(1) return mismatch".to_string());
        }
    }

    let _guard = CtInterceptGuard::install();
    let env = FakeEnv::new();
    let mut hab_vtable = Box::new([0u32; HABITAT_VTABLE_SLOTS]);
    hab_vtable[0x20 / 4] = ct_hab_is_tank as *const () as u32;
    let mut hab = Box::new([0u32; vanilla::ZT_TANK_EXHIBIT / 4]);
    hab[0] = hab_vtable.as_ptr() as u32;
    let hab_addr = hab.as_mut_ptr() as u32;
    let mut show_info = Box::new([0u32; 0xa8 / 4]);
    let show_info_addr = show_info.as_mut_ptr() as u32;
    save_to_memory(show_info_addr + 0x70, 42u16);

    // 2) init: no hab, non-tank (null/non-null show_info), tank
    for (case, has_hab, is_tank, has_show_info) in [
        ("no_hab", false, false, false),
        ("non_tank_no_show", true, false, false),
        ("non_tank_with_show", true, false, true),
        ("tank_with_show", true, true, true),
    ] {
        save_to_memory(hab_addr + HABITAT_IS_SHOW_04, if has_show_info { show_info_addr } else { 0u32 });
        let r = CtUnitFixture::new();
        let p = CtUnitFixture::new();
        save_to_memory(r.unit_addr() + ANIMAL_SHOW_ID_254, 0xbeefu16);
        save_to_memory(p.unit_addr() + ANIMAL_SHOW_ID_254, 0xbeefu16);

        let setup = |unit_addr: u32| {
            let mut g = reset_ct();
            g.cur_hab = if has_hab { hab_addr } else { 0 };
            g.is_tank = is_tank;
            g.platform_pos = [96, 96, 32];
            g.gate_out = env.tile_addr(1, 2);
            g.active_unit = unit_addr;
            g.active_hab = hab_addr;
        };

        setup(r.unit_addr());
        let r_ok = live_support::real_conduct_show_init(r.goal_addr());
        let r_calls = take_ct_calls();

        setup(p.unit_addr());
        let p_ok = ConductShowGoal(p.goal_addr()).init();
        let p_calls = take_ct_calls();

        let r_sid = get_from_memory::<u16>(r.unit_addr() + ANIMAL_SHOW_ID_254);
        let p_sid = get_from_memory::<u16>(p.unit_addr() + ANIMAL_SHOW_ID_254);
        let r_pos = [
            get_from_memory::<i32>(r.unit_addr() + ENTITY_POS_114),
            get_from_memory::<i32>(r.unit_addr() + ENTITY_POS_114 + 4),
            get_from_memory::<i32>(r.unit_addr() + ENTITY_POS_114 + 8),
        ];
        let p_pos = [
            get_from_memory::<i32>(p.unit_addr() + ENTITY_POS_114),
            get_from_memory::<i32>(p.unit_addr() + ENTITY_POS_114 + 4),
            get_from_memory::<i32>(p.unit_addr() + ENTITY_POS_114 + 8),
        ];
        if r_ok != p_ok || r_calls != p_calls || r_sid != p_sid || r_pos != p_pos {
            failures.push(format!(
                "init::{case} mismatch: ok {r_ok} vs {p_ok}, sid {r_sid} vs {p_sid}, pos {r_pos:?} vs {p_pos:?}, calls {r_calls:?} vs {p_calls:?}"
            ));
        }
    }

    // 3) abort: show_info == 0 vs show_info != 0
    for (case, has_info) in [("no_show_info", false), ("with_show_info", true)] {
        let r = CtUnitFixture::new();
        let p = CtUnitFixture::new();
        save_to_memory(r.unit_addr() + ANIMAL_SHOW_ID_254, 42u16);
        save_to_memory(p.unit_addr() + ANIMAL_SHOW_ID_254, 42u16);

        let setup = |unit_addr: u32| {
            let mut g = reset_ct();
            g.show_info = if has_info { show_info_addr } else { 0 };
            g.type_id = 777;
            g.active_unit = unit_addr;
            g.active_show_mgr = env.show_mgr_addr();
            g.active_show_info = show_info_addr;
        };

        setup(r.unit_addr());
        live_support::real_conduct_show_abort(r.goal_addr());
        let r_calls = take_ct_calls();

        setup(p.unit_addr());
        ConductShowGoal(p.goal_addr()).abort();
        let p_calls = take_ct_calls();

        let r_sid = get_from_memory::<u16>(r.unit_addr() + ANIMAL_SHOW_ID_254);
        let p_sid = get_from_memory::<u16>(p.unit_addr() + ANIMAL_SHOW_ID_254);
        if r_calls != p_calls || r_sid != 0 || p_sid != 0 {
            failures.push(format!(
                "abort::{case} mismatch: sid {r_sid} vs {p_sid}, calls {r_calls:?} vs {p_calls:?}"
            ));
        }
    }

    // 4) checkDone: no hab, show_id mismatch, show stopped, keeper_state != 2, active (no setDone)
    for (case, has_hab, hab_sid, keeper_sid, stopped, state) in [
        ("no_hab", false, 0u16, 42u16, false, 2),
        ("id_mismatch", true, 42, 7, false, 2),
        ("show_stopped", true, 42, 42, true, 2),
        ("state_not_2", true, 42, 42, false, 1),
        ("still_conducting", true, 42, 42, false, 2),
    ] {
        save_to_memory(hab_addr + HABITAT_IS_SHOW_04, show_info_addr);
        save_to_memory(show_info_addr + 0x70, hab_sid);
        let r = CtUnitFixture::new();
        let p = CtUnitFixture::new();
        save_to_memory(r.unit_addr() + ANIMAL_SHOW_ID_254, keeper_sid);
        save_to_memory(p.unit_addr() + ANIMAL_SHOW_ID_254, keeper_sid);

        let setup = |unit_addr: u32| {
            let mut g = reset_ct();
            g.cur_hab = if has_hab { hab_addr } else { 0 };
            g.show_stopped = stopped;
            g.keeper_state = state;
            g.active_unit = unit_addr;
            g.active_hab = hab_addr;
        };

        setup(r.unit_addr());
        live_support::real_conduct_show_check_done(r.goal_addr());
        let r_calls = take_ct_calls();

        setup(p.unit_addr());
        ConductShowGoal(p.goal_addr()).check_done();
        let p_calls = take_ct_calls();

        if r_calls != p_calls {
            failures.push(format!("checkDone::{case} mismatch: {r_calls:?} vs {p_calls:?}"));
        }
    }

    // 5) complete: calls virtual_clear
    {
        let r = CtUnitFixture::new();
        let p = CtUnitFixture::new();
        drop(reset_ct());
        live_support::real_conduct_show_complete(r.goal_addr());
        let r_calls = take_ct_calls();
        drop(reset_ct());
        ConductShowGoal(p.goal_addr()).complete();
        let p_calls = take_ct_calls();
        if r_calls != p_calls || p_calls != vec!["clear".to_string()] {
            failures.push(format!("complete mismatch: {r_calls:?} vs {p_calls:?}"));
        }
    }

    finish_test("ZTGOALCONDUCTSHOW_LIVE", failures, failure_log)
}

pub fn run_ztgoaltrickfood_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let animal_tag = base() + RVA_TAG_ZTANIMAL;
    let bfgoal_vtable = base() + BFGOAL_VTABLE_RVA;

    // 1) Lifecycle: construct / getType / destruct (flags 0 and 1)
    for (case, use_unit, matches_tag) in [("matching", true, true), ("mismatch", true, false), ("null", false, false)] {
        let fx = CtUnitFixture::new();
        {
            let mut g = reset_ct();
            if matches_tag {
                g.cast_pairs.push((fx.type_addr(), animal_tag));
            }
        }
        let unit_arg = if use_unit { fx.unit_addr() } else { 0 };
        let mut real_buf = Box::new([0xaa55_aa55u32; SHOW_GOAL_SIZE as usize / 4]);
        let mut port_buf = Box::new([0xaa55_aa55u32; SHOW_GOAL_SIZE as usize / 4]);
        let r_addr = real_buf.as_mut_ptr() as u32;
        let p_addr = port_buf.as_mut_ptr() as u32;

        let r_ret = live_support::real_trick_food_construct(r_addr, unit_arg, TRICK_FOOD_GOAL_TYPE);
        let p_ret = TrickFoodGoal::construct(p_addr, unit_arg, TRICK_FOOD_GOAL_TYPE);
        let r_ty = live_support::real_trick_food_get_type(r_addr);
        let p_ty = TrickFoodGoal(p_addr).get_type();
        if goal_words(r_addr) != goal_words(p_addr)
            || get_from_memory::<u32>(p_addr) != base() + TRICK_FOOD_VTABLE_RVA
        {
            failures.push(format!("ctor::{case} bytes mismatch"));
        }
        let r_d0 = live_support::real_trick_food_destruct(r_addr, 0);
        let p_d0 = TrickFoodGoal::destruct(p_addr, 0);
        if r_ret != r_addr
            || p_ret != p_addr
            || r_ty != p_ty
            || p_ty != TRICK_FOOD_GOAL_TYPE
            || r_d0 != r_addr
            || p_d0 != p_addr
            || get_from_memory::<u32>(r_addr) != bfgoal_vtable
            || get_from_memory::<u32>(p_addr) != bfgoal_vtable
        {
            failures.push(format!("lifecycle::{case} mismatch"));
        }
    }
    {
        let r_mem = unsafe { OPERATOR_NEW.original()(SHOW_GOAL_SIZE) } as u32;
        let p_mem = unsafe { OPERATOR_NEW.original()(SHOW_GOAL_SIZE) } as u32;
        drop(reset_ct());
        live_support::real_trick_food_construct(r_mem, 0, TRICK_FOOD_GOAL_TYPE);
        TrickFoodGoal::construct(p_mem, 0, TRICK_FOOD_GOAL_TYPE);
        if live_support::real_trick_food_destruct(r_mem, 1) != r_mem || TrickFoodGoal::destruct(p_mem, 1) != p_mem {
            failures.push("dtor(1) return mismatch".to_string());
        }
    }

    let _guard = CtInterceptGuard::install();
    let env = FakeEnv::new();
    let mut hab_vtable = Box::new([0u32; HABITAT_VTABLE_SLOTS]);
    hab_vtable[0x20 / 4] = ct_hab_is_tank as *const () as u32;
    let mut hab = Box::new([0u32; vanilla::ZT_TANK_EXHIBIT / 4]);
    hab[0] = hab_vtable.as_ptr() as u32;
    let hab_addr = hab.as_mut_ptr() as u32;
    save_to_memory(hab_addr + HABITAT_TANK_DEPTH_188, 5i32);
    let gate_tile = env.tile_addr(2, 1);
    save_to_memory(gate_tile + 0x3c, 3i32);

    // 2) decide: already has goal tile, no hab, no gate tile, getPath fail, goToDest fail, success
    for (case, has_tile, has_hab, has_gate, path_ok, dest_ok) in [
        ("has_goal_tile", true, true, true, true, true),
        ("no_hab", false, false, true, true, true),
        ("no_gate", false, true, false, true, true),
        ("path_fail", false, true, true, false, true),
        ("dest_fail", false, true, true, true, false),
        ("success", false, true, true, true, true),
    ] {
        let r = CtUnitFixture::new();
        let p = CtUnitFixture::new();
        let setup = |unit_addr: u32| {
            let mut g = reset_ct();
            g.goal_tile = if has_tile { gate_tile } else { 0 };
            g.cur_hab = if has_hab { hab_addr } else { 0 };
            g.is_tank = true;
            g.gate_pass_in = if has_gate { gate_tile } else { 0 };
            g.get_path_result = path_ok;
            g.go_to_dest_result = dest_ok;
            g.active_unit = unit_addr;
            g.active_hab = hab_addr;
        };

        setup(r.unit_addr());
        live_support::real_trick_food_decide(r.goal_addr());
        let r_calls = take_ct_calls();

        setup(p.unit_addr());
        TrickFoodGoal(p.goal_addr()).decide();
        let p_calls = take_ct_calls();

        let r_38c = get_from_memory::<u32>(r.unit_addr() + 0x38c);
        let p_38c = get_from_memory::<u32>(p.unit_addr() + 0x38c);
        if r_calls != p_calls || r_38c != p_38c {
            failures.push(format!(
                "decide::{case} mismatch: 38c {r_38c:#x} vs {p_38c:#x}, calls {r_calls:?} vs {p_calls:?}"
            ));
        }
    }

    // 3) complete: show_info == 0 vs show_info != 0
    let mut show_info = Box::new([0u32; 0xa8 / 4]);
    let show_info_addr = show_info.as_mut_ptr() as u32;
    let keeper_event_detour = unsafe {
        let d = GenericDetour::new(ZTSHOW_DO_KEEPER_EVENT.original(), ct_do_keeper_event_stub)
            .expect("hook ZTShow::doKeeperEvent");
        d.enable().expect("enable ZTShow::doKeeperEvent");
        d
    };

    for (case, has_info) in [("no_show_info", false), ("with_show_info", true)] {
        let r = CtUnitFixture::new();
        let p = CtUnitFixture::new();
        save_to_memory(r.unit_addr() + 0x252, 3u16);
        save_to_memory(p.unit_addr() + 0x252, 3u16);
        save_to_memory(r.unit_addr() + ANIMAL_SHOW_ID_254, 17u16);
        save_to_memory(p.unit_addr() + ANIMAL_SHOW_ID_254, 17u16);

        let setup = |unit_addr: u32| {
            let mut g = reset_ct();
            g.show_info = if has_info { show_info_addr } else { 0 };
            g.active_unit = unit_addr;
            g.active_show_mgr = env.show_mgr_addr();
            g.active_show_info = show_info_addr;
        };

        setup(r.unit_addr());
        live_support::real_trick_food_complete(r.goal_addr());
        let r_calls = take_ct_calls();

        setup(p.unit_addr());
        TrickFoodGoal(p.goal_addr()).complete();
        let p_calls = take_ct_calls();

        if r_calls != p_calls {
            failures.push(format!("complete::{case} mismatch: {r_calls:?} vs {p_calls:?}"));
        }
    }
    let _ = unsafe { keeper_event_detour.disable() };

    finish_test("ZTGOALTRICKFOOD_LIVE", failures, failure_log)
}
