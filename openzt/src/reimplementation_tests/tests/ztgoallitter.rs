//! Live reimplementation-comparison tests for `ztgoallitter.rs`
//! (`ZTGoalZooDoo`, `ZTGoalBagDoo`, `ZTGoalTrashCan`).
//!
//! Runs the real vanilla bodies (`.vanilla()`) and the Rust port (`.hooked()`) against identical
//! standalone fixtures with recording vtables, fake map/habitat grids, and RAII test intercepts,
//! comparing return values, call logs, and memory state across all 20 entries.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::{ffi::c_void, sync::Mutex};

use openzt_detour::{
    generated::{
        standalone::OPERATOR_NEW,
        ztgamemgr::REMOVED_ZOO_DOO as ZTGAMEMGR_REMOVED_ZOO_DOO,
        ztgoalbagdoo::{
            CHECK_DONE as BAGDOO_CHECK_DONE, COMPLETE as BAGDOO_COMPLETE, CONSTRUCTOR as BAGDOO_CONSTRUCTOR,
            GET_TYPE as BAGDOO_GET_TYPE, INIT as BAGDOO_INIT, REMOVE_ZOODOO as BAGDOO_REMOVE_ZOODOO,
        },
        ztgoaltrashcan::{
            CHECK_DONE as TRASHCAN_CHECK_DONE, COMPLETE as TRASHCAN_COMPLETE, CONSTRUCTOR as TRASHCAN_CONSTRUCTOR,
            DECIDE as TRASHCAN_DECIDE, FIND_NEAREST_TRASH_CAN as TRASHCAN_FIND_NEAREST_TRASH_CAN,
            GET_TYPE as TRASHCAN_GET_TYPE,
        },
        ztgoalzoodoo::{
            CHECK_DONE as ZOODOO_CHECK_DONE, COMPLETE as ZOODOO_COMPLETE, CONSTRUCTOR as ZOODOO_CONSTRUCTOR,
            DECIDE as ZOODOO_DECIDE, GET_TYPE as ZOODOO_GET_TYPE,
        },
        ztmaint::IS_MATCHING_ENTITY_IN_WORLD as ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD,
        ztunittype::GET_DINO_DIRT_TYPE as ZTUNITTYPE_GET_DINO_DIRT_TYPE,
        ztworldmgr::SATISFIES as ZTWORLDMGR_SATISFIES,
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
    ztgoallitter::{
        goal_offsets, live_support, BAGDOO_GOAL_TYPE, BAGDOO_VTABLE_RVA, LITTER_GOAL_SIZE, TRASHCAN_GOAL_TYPE,
        TRASHCAN_VTABLE_RVA, ZOODOO_GOAL_TYPE, ZOODOO_VTABLE_RVA,
    },
    zthabitatmgr::hooks_zthabitatmgr::GET_NUM_ANIMALS_OVERRIDE,
    ztmaint::live_support::intercept as ztmaint_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_MSVC_RNG_SEED: u32 = 0x0023_8060;
const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
const RVA_TAG_ZTFOOD: u32 = 0x0023_86c0;
const RVA_TAG_ZTMAINT: u32 = 0x0023_8780;

use openzt_detour::generated::ztmaint::FIND_CLOSEST_ENTITY as ZTMAINT_FIND_CLOSEST_ENTITY;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const ENTITY_VTABLE_SLOTS: usize = 0x300 / 4;

const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const WORLDMGR_ENTITIES_BEGIN_80: u32 = 0x80;
const WORLDMGR_ENTITIES_END_84: u32 = 0x84;

const HABITATMGR_GRID_28: u32 = 0x28;
const HABITAT_IS_OPEN_2C: u32 = 0x2c;

const TILE_SUBTILE_1_1_ENT_10: u32 = 0x10;
const TILE_X_34: u32 = 0x34;
const TILE_Y_38: u32 = 0x38;
const TILE_FLAGS_83: u32 = 0x83;

const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_POS_X_114: u32 = 0x114;
const ENTITY_POS_Y_118: u32 = 0x118;
const ENTITY_TYPE_128: u32 = 0x128;
const BUILDING_TRASH_19C: u32 = 0x19c;

const MAINT_TARGET_TILE_234: u32 = 0x234;
const MAINT_INVALID_TILES_BEGIN_27C: u32 = 0x27c;
const MAINT_INVALID_TILES_END_280: u32 = 0x280;
const MAINT_INVALID_TILES_CAP_284: u32 = 0x284;
const MAINT_TASK_FAILED_2A4: u32 = 0x2a4;
const MAINT_TASK_2C0: u32 = 0x2c0;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal_addr: u32) -> Vec<u32> {
    (0..LITTER_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal_addr + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    active_maint: u32,
    active_habitat: u32,
    active_game_mgr: u32,
    matching_entity_in_world: bool,
    closest_entity_result: u32,
    habitat_num_animals: i32,
    get_path_queue: Vec<bool>,
    go_to_dest_sub_result: bool,
    targeted_tiles: Vec<u32>,
    satisfying_entities: Vec<u32>,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    goal_tile: 0,
    active_maint: 0,
    active_habitat: 0,
    active_game_mgr: 0,
    matching_entity_in_world: false,
    closest_entity_result: 0,
    habitat_num_animals: 0,
    get_path_queue: Vec::new(),
    go_to_dest_sub_result: false,
    targeted_tiles: Vec::new(),
    satisfying_entities: Vec::new(),
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.goal_tile = 0;
    g.active_maint = 0;
    g.active_habitat = 0;
    g.active_game_mgr = 0;
    g.matching_entity_in_world = false;
    g.closest_entity_result = 0;
    g.habitat_num_animals = 0;
    g.get_path_queue.clear();
    g.go_to_dest_sub_result = false;
    g.targeted_tiles.clear();
    g.satisfying_entities.clear();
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

unsafe extern "thiscall" fn stub_entity_set_is_removed_a8(this: u32, removed: u8, flag: u8) {
    FAKE.lock().unwrap().calls.push(format!("setIsRemoved({this:#x},{removed},{flag})"));
}

unsafe extern "thiscall" fn stub_entity_set_visible_cc(this: u32, visible: u8) {
    FAKE.lock().unwrap().calls.push(format!("setVisible({this:#x},{visible})"));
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

fn intercept_is_targeted(maint: u32, tile: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if maint != g.active_maint {
        return None;
    }
    let res = g.targeted_tiles.contains(&tile);
    g.calls.push(format!("isTargeted({tile:#x})={res}"));
    Some(res)
}

fn intercept_get_num_animals(hab: u32, include_neighbors: bool) -> Option<i32> {
    let mut g = FAKE.lock().unwrap();
    if hab != g.active_habitat {
        return None;
    }
    let res = g.habitat_num_animals;
    g.calls.push(format!("getNumAnimals({include_neighbors})={res}"));
    Some(res)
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
    g.calls.push(format!("setBSNew({name},{call_flag},{force},{clear_mode})"));
    Some(true)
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

unsafe extern "thiscall" fn stub_removed_zoo_doo(this: *const u32, ent: *const u32) {
    let mut g = FAKE.lock().unwrap();
    if this as u32 == g.active_game_mgr {
        g.calls.push(format!("removedZooDoo({:#x})", ent as u32));
    }
}

unsafe extern "cdecl" fn stub_satisfies(ent: i32, need_ptr: *const i8, extra: *const u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let need = String::from_utf8_lossy(&vanilla_string::object_bytes(need_ptr as u32)).into_owned();
    let res = g.satisfying_entities.contains(&(ent as u32));
    g.calls.push(format!("satisfies({:#x},{need},{:#x})={res}", ent as u32, extra as u32));
    u32::from(res)
}

// ---- Fake world, habitat grid, and RAII guards ----------------------------------------------------------------------

const GRID_W: usize = 4;
const GRID_H: usize = 4;

struct FakeWorld {
    saved_world: u32,
    saved_game: u32,
    saved_hab_mgr: u32,
    saved_rng: u32,
    _world_buf: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    _game_buf: Box<[u32; 0x11b0 / 4]>,
    _hab_mgr_buf: Box<[u32; vanilla::ZT_HABITAT_MGR / 4]>,
    _hab_grid_cols: Box<[u32; GRID_W * 3]>,
    _hab_grid_cells: Box<[u32; GRID_W * GRID_H * 10]>,
    tiles: Box<[u8; GRID_W * GRID_H * TILE_STRIDE]>,
    world_ptr: u32,
    game_ptr: u32,
}

impl FakeWorld {
    fn new() -> Self {
        let mut world_buf = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let game_buf = Box::new([0u32; 0x11b0 / 4]);
        let mut hab_mgr_buf = Box::new([0u32; vanilla::ZT_HABITAT_MGR / 4]);
        let mut hab_grid_cols = Box::new([0u32; GRID_W * 3]);
        let hab_grid_cells = Box::new([0u32; GRID_W * GRID_H * 10]);
        let mut tiles = Box::new([0u8; GRID_W * GRID_H * TILE_STRIDE]);

        let tiles_base = tiles.as_mut_ptr() as u32;
        for x in 0..GRID_W {
            for y in 0..GRID_H {
                let idx = y * GRID_W + x;
                let tile_addr = tiles_base + (idx * TILE_STRIDE) as u32;
                save_to_memory(tile_addr + TILE_X_34, x as i32);
                save_to_memory(tile_addr + TILE_Y_38, y as i32);
                save_to_memory(tile_addr + TILE_FLAGS_83, 0x40u8); // in zoo by default
            }
        }

        let map_addr = world_buf.as_mut_ptr() as u32 + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, GRID_W as u32);
        save_to_memory(map_addr + MAP_HEIGHT, GRID_H as u32);
        save_to_memory(map_addr + MAP_TILES, tiles_base);

        // Habitat grid: col[x] at grid + x*12 points to cells[x*GRID_H*10], where cell[y] is at + y*0x28.
        let cells_base = hab_grid_cells.as_ptr() as u32;
        for x in 0..GRID_W {
            hab_grid_cols[x * 3] = cells_base + (x * GRID_H * 0x28) as u32;
        }
        let hab_mgr_ptr = hab_mgr_buf.as_mut_ptr() as u32;
        save_to_memory(hab_mgr_ptr + HABITATMGR_GRID_28, hab_grid_cols.as_ptr() as u32);

        let world_ptr = world_buf.as_mut_ptr() as u32;
        let game_ptr = game_buf.as_ptr() as u32;

        let saved_world = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let saved_game = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
        let saved_hab_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR);
        let saved_rng = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);

        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, world_ptr);
        save_to_memory(base() + RVA_GLOBAL_ZTGAMEMGR, game_ptr);
        save_to_memory(base() + RVA_GLOBAL_ZTHABITATMGR, hab_mgr_ptr);

        Self {
            saved_world,
            saved_game,
            saved_hab_mgr,
            saved_rng,
            _world_buf: world_buf,
            _game_buf: game_buf,
            _hab_mgr_buf: hab_mgr_buf,
            _hab_grid_cols: hab_grid_cols,
            _hab_grid_cells: hab_grid_cells,
            tiles,
            world_ptr,
            game_ptr,
        }
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((y * GRID_W + x) * TILE_STRIDE) as u32
    }

    fn set_habitat_at(&mut self, x: usize, y: usize, hab: u32) {
        let cell_offset = (x * GRID_H + y) * 10;
        self._hab_grid_cells[cell_offset] = hab;
    }

    fn set_entity_list(&self, list: &[u32]) {
        if list.is_empty() {
            save_to_memory(self.world_ptr + WORLDMGR_ENTITIES_BEGIN_80, 0u32);
            save_to_memory(self.world_ptr + WORLDMGR_ENTITIES_END_84, 0u32);
        } else {
            let begin = list.as_ptr() as u32;
            let end = begin + (list.len() * 4) as u32;
            save_to_memory(self.world_ptr + WORLDMGR_ENTITIES_BEGIN_80, begin);
            save_to_memory(self.world_ptr + WORLDMGR_ENTITIES_END_84, end);
        }
    }
}

impl Drop for FakeWorld {
    fn drop(&mut self) {
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, self.saved_world);
        save_to_memory(base() + RVA_GLOBAL_ZTGAMEMGR, self.saved_game);
        save_to_memory(base() + RVA_GLOBAL_ZTHABITATMGR, self.saved_hab_mgr);
        save_to_memory(base() + RVA_MSVC_RNG_SEED, self.saved_rng);
    }
}

struct InterceptGuard {
    d_matching: GenericDetour<unsafe extern "thiscall" fn(*const i32, *const u8, u32) -> u32>,
    d_closest: GenericDetour<unsafe extern "thiscall" fn(*const i32, *const c_void, *const c_void, bool, *const c_void) -> *const u32>,
    d_removed_doo: GenericDetour<unsafe extern "thiscall" fn(*const u32, *const u32)>,
    d_satisfies: GenericDetour<unsafe extern "cdecl" fn(i32, *const i8, *const u32) -> u32>,
}

impl InterceptGuard {
    fn install() -> Self {
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(intercept_get_path_to_tile);
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = Some(intercept_go_to_dest_sub);
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = Some(intercept_finish_task);
        *ztmaint_intercept::IS_TARGETED.lock().unwrap() = Some(intercept_is_targeted);
        *GET_NUM_ANIMALS_OVERRIDE.lock().unwrap() = Some(intercept_get_num_animals);
        *set_bs_override::HOOK.lock().unwrap() = Some(intercept_set_bs);

        let d_matching = unsafe {
            let d = GenericDetour::new(
                ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD.original(),
                stub_is_matching_entity_in_world,
            )
            .unwrap();
            d.enable().unwrap();
            d
        };
        let d_closest = unsafe {
            let d = GenericDetour::new(ZTMAINT_FIND_CLOSEST_ENTITY.original(), stub_find_closest_entity).unwrap();
            d.enable().unwrap();
            d
        };
        let d_removed_doo = unsafe {
            let d = GenericDetour::new(ZTGAMEMGR_REMOVED_ZOO_DOO.original(), stub_removed_zoo_doo).unwrap();
            d.enable().unwrap();
            d
        };
        let d_satisfies = unsafe {
            let d = GenericDetour::new(ZTWORLDMGR_SATISFIES.original(), stub_satisfies).unwrap();
            d.enable().unwrap();
            d
        };

        Self {
            d_matching,
            d_closest,
            d_removed_doo,
            d_satisfies,
        }
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        let _ = unsafe { self.d_satisfies.disable() };
        let _ = unsafe { self.d_removed_doo.disable() };
        let _ = unsafe { self.d_closest.disable() };
        let _ = unsafe { self.d_matching.disable() };
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = None;
        *ztmaint_intercept::FINISH_TASK.lock().unwrap() = None;
        *ztmaint_intercept::IS_TARGETED.lock().unwrap() = None;
        *GET_NUM_ANIMALS_OVERRIDE.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x34 / 4] = stub_goal_reset_sub_34 as *const () as u32;
    vt[0x48 / 4] = stub_goal_set_done_48 as *const () as u32;
    vt[0x5c / 4] = stub_goal_clear_5c as *const () as u32;
    vt[0x6c / 4] = stub_goal_get_goal_tile_6c as *const () as u32;
    vt
}

fn make_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = stub_type_is_cast_class as *const () as u32;
    vt
}

fn make_entity_vtable() -> Box<[u32; ENTITY_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; ENTITY_VTABLE_SLOTS]);
    vt[0xa8 / 4] = stub_entity_set_is_removed_a8 as *const () as u32;
    vt[0xcc / 4] = stub_entity_set_visible_cc as *const () as u32;
    vt[0x2d8 / 4] = stub_unit_set_goal_tile_2d8 as *const () as u32;
    vt
}

fn set_entity_tile_pos(ent: u32, tile_x: i32, tile_y: i32) {
    save_to_memory(ent + ENTITY_POS_X_114, tile_x * 64 + 32);
    save_to_memory(ent + ENTITY_POS_Y_118, tile_y * 64 + 32);
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub fn run_ztgoallitter_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLITTER_DETOURS_ENABLED";
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 20 {
        failures.push(format!("expected 20 detour entries, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub fn run_ztgoallitter_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALLITTER_LIFECYCLE_LIVE";
    let mut failures = Vec::new();

    let type_vt = make_type_vtable();
    let maint_type = Box::new([type_vt.as_ptr() as u32; 4]);
    let other_type = Box::new([type_vt.as_ptr() as u32; 4]);

    let mut maint_unit = Box::new([0u32; 0x300 / 4]);
    save_to_memory(maint_unit.as_mut_ptr() as u32 + ENTITY_TYPE_128, maint_type.as_ptr() as u32);
    let mut other_unit = Box::new([0u32; 0x300 / 4]);
    save_to_memory(other_unit.as_mut_ptr() as u32 + ENTITY_TYPE_128, other_type.as_ptr() as u32);

    {
        let mut g = reset_fake();
        g.cast_pairs.push((maint_type.as_ptr() as u32, base() + RVA_TAG_ZTMAINT));
    }

    type CtorFn = unsafe fn(u32, u32, i32) -> u32;
    type GetTypeFn = unsafe fn(u32) -> i32;
    type DtorFn = unsafe fn(u32, u8) -> u32;

    let classes: [(&str, u32, i32, CtorFn, CtorFn, GetTypeFn, GetTypeFn, DtorFn, DtorFn); 3] = [
        (
            "ZTGoalZooDoo",
            ZOODOO_VTABLE_RVA,
            ZOODOO_GOAL_TYPE,
            |g, u, id| unsafe { ZOODOO_CONSTRUCTOR.vanilla()(g as *const u32, u as *const u32, id) as u32 },
            |g, u, id| unsafe { ZOODOO_CONSTRUCTOR.hooked()(g as *const u32, u as *const u32, id) as u32 },
            |g| unsafe { ZOODOO_GET_TYPE.vanilla()(g as *const u32) },
            |g| unsafe { ZOODOO_GET_TYPE.hooked()(g as *const u32) },
            |g, f| unsafe { live_support::call_zoodoo_destructor_original(g, f) },
            |g, f| unsafe { live_support::call_zoodoo_destructor_hooked(g, f) },
        ),
        (
            "ZTGoalBagDoo",
            BAGDOO_VTABLE_RVA,
            BAGDOO_GOAL_TYPE,
            |g, u, id| unsafe { BAGDOO_CONSTRUCTOR.vanilla()(g as *const u32, u as *const u32, id) as u32 },
            |g, u, id| unsafe { BAGDOO_CONSTRUCTOR.hooked()(g as *const u32, u as *const u32, id) as u32 },
            |g| unsafe { BAGDOO_GET_TYPE.vanilla()(g as *const u32) },
            |g| unsafe { BAGDOO_GET_TYPE.hooked()(g as *const u32) },
            |g, f| unsafe { live_support::call_bagdoo_destructor_original(g, f) },
            |g, f| unsafe { live_support::call_bagdoo_destructor_hooked(g, f) },
        ),
        (
            "ZTGoalTrashCan",
            TRASHCAN_VTABLE_RVA,
            TRASHCAN_GOAL_TYPE,
            |g, u, id| unsafe { TRASHCAN_CONSTRUCTOR.vanilla()(g as *const u32, u as *const u32, id) as u32 },
            |g, u, id| unsafe { TRASHCAN_CONSTRUCTOR.hooked()(g as *const u32, u as *const u32, id) as u32 },
            |g| unsafe { TRASHCAN_GET_TYPE.vanilla()(g as *const u32) },
            |g| unsafe { TRASHCAN_GET_TYPE.hooked()(g as *const u32) },
            |g, f| unsafe { live_support::call_trashcan_destructor_original(g, f) },
            |g, f| unsafe { live_support::call_trashcan_destructor_hooked(g, f) },
        ),
    ];

    let units: [(&str, u32, u32); 3] = [
        ("maint", maint_unit.as_ptr() as u32, maint_unit.as_ptr() as u32),
        ("other", other_unit.as_ptr() as u32, 0),
        ("null", 0, 0),
    ];

    for (name, vtable_rva, expected_type, ctor_real, ctor_port, gt_real, gt_port, dtor_real, dtor_port) in classes {
        for (uname, unit_ptr, expected_maint) in units {
            let mut real_buf = [0xcccc_ccccu32; (LITTER_GOAL_SIZE / 4) as usize];
            let mut port_buf = [0xcccc_ccccu32; (LITTER_GOAL_SIZE / 4) as usize];
            let r_addr = real_buf.as_mut_ptr() as u32;
            let p_addr = port_buf.as_mut_ptr() as u32;

            let r_ret = unsafe { ctor_real(r_addr, unit_ptr, expected_type) };
            let p_ret = unsafe { ctor_port(p_addr, unit_ptr, expected_type) };
            if r_ret != r_addr || p_ret != p_addr {
                failures.push(format!("{name}({uname}) ctor return mismatch"));
            }
            if goal_words(r_addr) != goal_words(p_addr) {
                failures.push(format!(
                    "{name}({uname}) ctor words mismatch: real={:?} port={:?}",
                    goal_words(r_addr),
                    goal_words(p_addr)
                ));
            }
            if get_from_memory::<u32>(p_addr) != base() + vtable_rva
                || get_from_memory::<u32>(p_addr + goal_offsets::MAINT) != expected_maint
            {
                failures.push(format!("{name}({uname}) unexpected vtable or maint field"));
            }

            let gt_r = unsafe { gt_real(r_addr) };
            let gt_p = unsafe { gt_port(p_addr) };
            if gt_r != expected_type || gt_p != expected_type {
                failures.push(format!("{name}({uname}) getType mismatch: real={gt_r} port={gt_p}"));
            }

            // In-place destructor (flags = 0).
            let dr_ret = unsafe { dtor_real(r_addr, 0) };
            let dp_ret = unsafe { dtor_port(p_addr, 0) };
            if dr_ret != r_addr || dp_ret != p_addr {
                failures.push(format!("{name}({uname}) dtor(0) return mismatch"));
            }
            if get_from_memory::<u32>(r_addr) != base() + BFGOAL_VTABLE_RVA
                || goal_words(r_addr) != goal_words(p_addr)
            {
                failures.push(format!("{name}({uname}) dtor(0) state mismatch"));
            }
        }

        // Heap-deleting destructor (flags = 1) via vanilla operator new.
        let r_heap = unsafe { OPERATOR_NEW.hooked()(LITTER_GOAL_SIZE) } as u32;
        let p_heap = unsafe { OPERATOR_NEW.hooked()(LITTER_GOAL_SIZE) } as u32;
        unsafe {
            ctor_real(r_heap, maint_unit.as_ptr() as u32, expected_type);
            ctor_port(p_heap, maint_unit.as_ptr() as u32, expected_type);
        }
        let dr_ret = unsafe { dtor_real(r_heap, 1) };
        let dp_ret = unsafe { dtor_port(p_heap, 1) };
        if dr_ret != r_heap || dp_ret != p_heap {
            failures.push(format!("{name} dtor(1) return mismatch"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub fn run_ztgoalzoodoo_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALZOODOO_LIVE";
    let mut failures = Vec::new();

    let mut world = FakeWorld::new();
    let _guard = InterceptGuard::install();
    let goal_vt = make_goal_vtable();
    let ent_vt = make_entity_vtable();

    let mut maint = Box::new([0u32; 0x300 / 4]);
    let maint_ptr = maint.as_mut_ptr() as u32;
    save_to_memory(maint_ptr, ent_vt.as_ptr() as u32);

    let mut invalid_buf = [0u32; 8];
    let mut task_buf = [0u32; 8];
    let mut hab_buf = [0u32; vanilla::ZT_HABITAT / 4];
    let hab_ptr = hab_buf.as_mut_ptr() as u32;
    let mut poo_ent = [0u32; vanilla::BF_ENTITY / 4];
    let poo_ptr = poo_ent.as_mut_ptr() as u32;
    set_entity_tile_pos(poo_ptr, 2, 1);

    let mut goal = [0u32; (LITTER_GOAL_SIZE / 4) as usize];
    let goal_ptr = goal.as_mut_ptr() as u32;
    save_to_memory(goal_ptr, goal_vt.as_ptr() as u32);
    save_to_memory(goal_ptr + goal_offsets::UNIT, maint_ptr);
    save_to_memory(goal_ptr + goal_offsets::MAINT, maint_ptr);

    let tile_0_0 = world.tile_addr(0, 0);
    let tile_1_1 = world.tile_addr(1, 1);
    let tile_2_1 = world.tile_addr(2, 1);

    // 1. checkDone: 3 cases
    let cd_cases: [(&str, bool, u32, (i32, i32)); 3] = [
        ("not_in_world", false, tile_1_1, (1, 1)),
        ("in_world_not_at_tile", true, tile_1_1, (0, 0)),
        ("in_world_at_tile", true, tile_1_1, (1, 1)),
    ];
    for (cname, in_world, gtile, (mx, my)) in cd_cases {
        let run_side = |is_port: bool| -> Vec<String> {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.goal_tile = gtile;
                g.matching_entity_in_world = in_world;
            }
            set_entity_tile_pos(maint_ptr, mx, my);
            unsafe {
                if is_port {
                    ZOODOO_CHECK_DONE.hooked()(goal_ptr as *const u32);
                } else {
                    ZOODOO_CHECK_DONE.vanilla()(goal_ptr as *const u32);
                }
            }
            take_calls()
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("checkDone/{cname}: real={r:?} port={p:?}"));
        }
    }

    // 2. decide: 8 cases
    struct DecideCase {
        name: &'static str,
        goal_tile: u32,
        target_tile: u32,
        hab_at_tile: u32,
        hab_open: u8,
        hab_animals: i32,
        closest_ent: u32,
        get_path: bool,
        go_to_dest_sub: bool,
    }
    let decide_cases = [
        DecideCase {
            name: "already_has_goal_tile",
            goal_tile: tile_0_0,
            target_tile: 0,
            hab_at_tile: 0,
            hab_open: 0,
            hab_animals: 0,
            closest_ent: 0,
            get_path: false,
            go_to_dest_sub: false,
        },
        DecideCase {
            name: "no_target_tile_no_closest",
            goal_tile: 0,
            target_tile: 0,
            hab_at_tile: 0,
            hab_open: 0,
            hab_animals: 0,
            closest_ent: 0,
            get_path: false,
            go_to_dest_sub: false,
        },
        DecideCase {
            name: "no_target_tile_found_success",
            goal_tile: 0,
            target_tile: 0,
            hab_at_tile: 0,
            hab_open: 0,
            hab_animals: 0,
            closest_ent: poo_ptr,
            get_path: true,
            go_to_dest_sub: true,
        },
        DecideCase {
            name: "target_tile_null_hab",
            goal_tile: 0,
            target_tile: tile_1_1,
            hab_at_tile: 0,
            hab_open: 0,
            hab_animals: 0,
            closest_ent: 0,
            get_path: true,
            go_to_dest_sub: true,
        },
        DecideCase {
            name: "target_tile_closed_hab_with_animals",
            goal_tile: 0,
            target_tile: tile_1_1,
            hab_at_tile: hab_ptr,
            hab_open: 0,
            hab_animals: 2,
            closest_ent: 0,
            get_path: true,
            go_to_dest_sub: true,
        },
        DecideCase {
            name: "target_tile_closed_hab_no_animals_path_fail",
            goal_tile: 0,
            target_tile: tile_1_1,
            hab_at_tile: hab_ptr,
            hab_open: 0,
            hab_animals: 0,
            closest_ent: 0,
            get_path: false,
            go_to_dest_sub: false,
        },
        DecideCase {
            name: "target_tile_open_hab_go_fail",
            goal_tile: 0,
            target_tile: tile_1_1,
            hab_at_tile: hab_ptr,
            hab_open: 1,
            hab_animals: 3,
            closest_ent: 0,
            get_path: true,
            go_to_dest_sub: false,
        },
        DecideCase {
            name: "target_tile_open_hab_success",
            goal_tile: 0,
            target_tile: tile_1_1,
            hab_at_tile: hab_ptr,
            hab_open: 1,
            hab_animals: 3,
            closest_ent: 0,
            get_path: true,
            go_to_dest_sub: true,
        },
    ];

    for c in decide_cases {
        let mut run_side = |is_port: bool| -> (Vec<String>, u8, u32, u32, Vec<u32>) {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.active_habitat = hab_ptr;
                g.goal_tile = c.goal_tile;
                g.closest_entity_result = c.closest_ent;
                g.habitat_num_animals = c.hab_animals;
                g.get_path_queue.push(c.get_path);
                g.go_to_dest_sub_result = c.go_to_dest_sub;
            }
            world.set_habitat_at(1, 1, c.hab_at_tile);
            save_to_memory(hab_ptr + HABITAT_IS_OPEN_2C, c.hab_open);
            invalid_buf.fill(0);
            let inv_base = invalid_buf.as_mut_ptr() as u32;
            save_to_memory(maint_ptr + MAINT_INVALID_TILES_BEGIN_27C, inv_base);
            save_to_memory(maint_ptr + MAINT_INVALID_TILES_END_280, inv_base);
            save_to_memory(maint_ptr + MAINT_INVALID_TILES_CAP_284, inv_base + (invalid_buf.len() * 4) as u32);
            save_to_memory(maint_ptr + MAINT_TARGET_TILE_234, c.target_tile);
            save_to_memory(maint_ptr + MAINT_TASK_FAILED_2A4, 0u8);
            task_buf.fill(0);
            task_buf[2] = maint_ptr;
            save_to_memory(maint_ptr + MAINT_TASK_2C0, task_buf.as_mut_ptr() as u32);

            unsafe {
                if is_port {
                    ZOODOO_DECIDE.hooked()(goal_ptr as *const u32);
                } else {
                    ZOODOO_DECIDE.vanilla()(goal_ptr as *const u32);
                }
            }
            let failed_flag = get_from_memory::<u8>(maint_ptr + MAINT_TASK_FAILED_2A4);
            let cur_task = get_from_memory::<u32>(maint_ptr + MAINT_TASK_2C0);
            let task_owner = task_buf[2];
            let inv_end = get_from_memory::<u32>(maint_ptr + MAINT_INVALID_TILES_END_280);
            let inv_count = ((inv_end - inv_base) / 4) as usize;
            let inv_tiles = invalid_buf[..inv_count].to_vec();
            (take_calls(), failed_flag, cur_task, task_owner, inv_tiles)
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("decide/{}: real={r:?} port={p:?}", c.name));
        }
    }

    // 3. complete
    {
        let run_side = |is_port: bool| -> Vec<String> {
            reset_fake().active_maint = maint_ptr;
            save_to_memory(maint_ptr + MAINT_TARGET_TILE_234, tile_2_1);
            unsafe {
                if is_port {
                    ZOODOO_COMPLETE.hooked()(goal_ptr as *const u32);
                } else {
                    ZOODOO_COMPLETE.vanilla()(goal_ptr as *const u32);
                }
            }
            take_calls()
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("complete: real={r:?} port={p:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub fn run_ztgoalbagdoo_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBAGDOO_LIVE";
    let mut failures = Vec::new();

    let world = FakeWorld::new();
    let _guard = InterceptGuard::install();
    let goal_vt = make_goal_vtable();
    let type_vt = make_type_vtable();
    let ent_vt = make_entity_vtable();

    let mut maint = Box::new([0u32; 0x300 / 4]);
    let maint_ptr = maint.as_mut_ptr() as u32;
    save_to_memory(maint_ptr, ent_vt.as_ptr() as u32);

    let food_type = Box::new([type_vt.as_ptr() as u32; 4]);
    let poo_type = Box::new([type_vt.as_ptr() as u32; 4]);

    let mut target_ent = Box::new([0u32; vanilla::BF_ENTITY / 4]);
    let target_ent_ptr = target_ent.as_mut_ptr() as u32;
    save_to_memory(target_ent_ptr, ent_vt.as_ptr() as u32);

    let mut goal = [0u32; (LITTER_GOAL_SIZE / 4) as usize];
    let goal_ptr = goal.as_mut_ptr() as u32;
    save_to_memory(goal_ptr, goal_vt.as_ptr() as u32);
    save_to_memory(goal_ptr + goal_offsets::UNIT, maint_ptr);
    save_to_memory(goal_ptr + goal_offsets::MAINT, maint_ptr);

    let tile_1_1 = world.tile_addr(1, 1);
    let dino_dirt_type = unsafe { ZTUNITTYPE_GET_DINO_DIRT_TYPE.hooked()() } as u32;
    let non_dino_type = dino_dirt_type.wrapping_add(0x100);

    // 1. init: 4 cases
    let init_cases: [(&str, u32, u32, u32); 4] = [
        ("null_tile", 0, 0, 0),
        ("empty_subtile", tile_1_1, 0, 0),
        ("normal_poo", tile_1_1, target_ent_ptr, non_dino_type),
        ("dino_poo", tile_1_1, target_ent_ptr, dino_dirt_type),
    ];
    for (cname, gtile, ent, etype) in init_cases {
        let run_side = |is_port: bool| -> (bool, Vec<String>) {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.goal_tile = gtile;
            }
            if gtile != 0 {
                save_to_memory(gtile + TILE_SUBTILE_1_1_ENT_10, ent);
            }
            if ent != 0 {
                save_to_memory(ent + ENTITY_TYPE_128, etype);
            }
            let ret = unsafe {
                if is_port {
                    BAGDOO_INIT.hooked()(goal_ptr as *const u32)
                } else {
                    BAGDOO_INIT.vanilla()(goal_ptr as *const u32)
                }
            };
            (ret, take_calls())
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("init/{cname}: real={r:?} port={p:?}"));
        }
    }

    // 2. checkDone: 3 cases
    for bs in ["bBagDino", "bBag", "bIdle"] {
        let s = VanillaString::new(bs);
        let run_side = |is_port: bool| -> Vec<String> {
            reset_fake().active_maint = maint_ptr;
            let raw = s.words();
            save_to_memory(maint_ptr + ENTITY_BS_NAME_54, raw[0]);
            save_to_memory(maint_ptr + ENTITY_BS_NAME_54 + 4, raw[1]);
            save_to_memory(maint_ptr + ENTITY_BS_NAME_54 + 8, raw[2]);
            unsafe {
                if is_port {
                    BAGDOO_CHECK_DONE.hooked()(goal_ptr as *const u32);
                } else {
                    BAGDOO_CHECK_DONE.vanilla()(goal_ptr as *const u32);
                }
            }
            take_calls()
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("checkDone/{bs}: real={r:?} port={p:?}"));
        }
    }

    // 3. removeZoodoo: 4 cases
    let rem_cases: [(&str, u32, u32, u32); 4] = [
        ("null_tile", 0, 0, 0),
        ("empty_subtile", tile_1_1, 0, 0),
        ("non_food_poo", tile_1_1, target_ent_ptr, poo_type.as_ptr() as u32),
        ("food_entity", tile_1_1, target_ent_ptr, food_type.as_ptr() as u32),
    ];
    for (cname, gtile, ent, etype) in rem_cases {
        let run_side = |is_port: bool| -> (bool, Vec<String>) {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.active_game_mgr = world.game_ptr;
                g.goal_tile = gtile;
                g.cast_pairs.push((food_type.as_ptr() as u32, base() + RVA_TAG_ZTFOOD));
            }
            if gtile != 0 {
                save_to_memory(gtile + TILE_SUBTILE_1_1_ENT_10, ent);
            }
            if ent != 0 {
                save_to_memory(ent + ENTITY_TYPE_128, etype);
            }
            let ret = unsafe {
                if is_port {
                    BAGDOO_REMOVE_ZOODOO.hooked()(goal_ptr as *const u32)
                } else {
                    BAGDOO_REMOVE_ZOODOO.vanilla()(goal_ptr as *const u32)
                }
            };
            (ret, take_calls())
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("removeZoodoo/{cname}: real={r:?} port={p:?}"));
        }
    }

    // 4. complete
    {
        let run_side = |is_port: bool| -> Vec<String> {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.active_game_mgr = world.game_ptr;
                g.goal_tile = tile_1_1;
            }
            save_to_memory(tile_1_1 + TILE_SUBTILE_1_1_ENT_10, target_ent_ptr);
            save_to_memory(target_ent_ptr + ENTITY_TYPE_128, poo_type.as_ptr() as u32);
            unsafe {
                if is_port {
                    BAGDOO_COMPLETE.hooked()(goal_ptr as *const u32);
                } else {
                    BAGDOO_COMPLETE.vanilla()(goal_ptr as *const u32);
                }
            }
            take_calls()
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("complete: real={r:?} port={p:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub fn run_ztgoaltrashcan_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALTRASHCAN_LIVE";
    let mut failures = Vec::new();

    let world = FakeWorld::new();
    let _guard = InterceptGuard::install();
    let goal_vt = make_goal_vtable();
    let type_vt = make_type_vtable();
    let ent_vt = make_entity_vtable();

    let bldg_type = Box::new([type_vt.as_ptr() as u32; 4]);
    let other_type = Box::new([type_vt.as_ptr() as u32; 4]);

    let mut maint = Box::new([0u32; 0x300 / 4]);
    let maint_ptr = maint.as_mut_ptr() as u32;
    save_to_memory(maint_ptr, ent_vt.as_ptr() as u32);

    let mut invalid_buf = [0u32; 8];
    let mut task_buf = [0u32; 8];

    // Helper to build a fake building entity at (x, y) with trash level.
    let make_bldg = |etype: u32, x: i32, y: i32, trash: i32| -> Box<[u32; 0x200 / 4]> {
        let mut b = Box::new([0u32; 0x200 / 4]);
        let p = b.as_mut_ptr() as u32;
        save_to_memory(p + ENTITY_TYPE_128, etype);
        set_entity_tile_pos(p, x, y);
        save_to_memory(p + BUILDING_TRASH_19C, trash);
        b
    };

    let b_non_bldg = make_bldg(other_type.as_ptr() as u32, 1, 0, 50);
    let b_out_zoo = make_bldg(bldg_type.as_ptr() as u32, 3, 3, 50);
    let b_no_sat = make_bldg(bldg_type.as_ptr() as u32, 1, 0, 50);
    let b_low_trash = make_bldg(bldg_type.as_ptr() as u32, 1, 0, 12);
    let b_targeted = make_bldg(bldg_type.as_ptr() as u32, 1, 0, 50);
    let b_good_far = make_bldg(bldg_type.as_ptr() as u32, 3, 2, 20);
    let b_good_near = make_bldg(bldg_type.as_ptr() as u32, 1, 1, 30);

    // Mark tile (3, 3) out of zoo.
    let tile_0_0 = world.tile_addr(0, 0);
    let tile_1_0 = world.tile_addr(1, 0);
    let tile_1_1 = world.tile_addr(1, 1);
    let tile_3_2 = world.tile_addr(3, 2);
    let tile_3_3 = world.tile_addr(3, 3);
    save_to_memory(tile_3_3 + TILE_FLAGS_83, 0u8);

    let mut goal = [0u32; (LITTER_GOAL_SIZE / 4) as usize];
    let goal_ptr = goal.as_mut_ptr() as u32;
    save_to_memory(goal_ptr, goal_vt.as_ptr() as u32);
    save_to_memory(goal_ptr + goal_offsets::UNIT, maint_ptr);
    save_to_memory(goal_ptr + goal_offsets::MAINT, maint_ptr);

    // 1. checkDone: 5 cases
    let cd_cases: [(&str, (i32, i32), u32, u32, u32); 5] = [
        ("not_at_goal_tile", (0, 0), tile_1_1, tile_1_0, b_good_near.as_ptr() as u32),
        ("at_goal_null_target", (1, 1), tile_1_1, 0, b_good_near.as_ptr() as u32),
        ("at_goal_not_neighbors", (0, 0), tile_0_0, tile_3_2, b_good_near.as_ptr() as u32),
        ("at_goal_neighbors_no_trash", (1, 1), tile_1_1, tile_1_0, 0),
        ("at_goal_neighbors_has_trash", (1, 1), tile_1_1, tile_1_0, b_good_near.as_ptr() as u32),
    ];
    for (cname, (mx, my), gtile, target_tile, trash_ent) in cd_cases {
        let run_side = |is_port: bool| -> Vec<String> {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.goal_tile = gtile;
                g.cast_pairs.push((bldg_type.as_ptr() as u32, base() + RVA_TAG_ZTBUILDING));
            }
            set_entity_tile_pos(maint_ptr, mx, my);
            save_to_memory(maint_ptr + MAINT_TARGET_TILE_234, target_tile);
            save_to_memory(gtile + 0x4, trash_ent);
            unsafe {
                if is_port {
                    TRASHCAN_CHECK_DONE.hooked()(goal_ptr as *const u32);
                } else {
                    TRASHCAN_CHECK_DONE.vanilla()(goal_ptr as *const u32);
                }
            }
            save_to_memory(gtile + 0x4, 0u32);
            take_calls()
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("checkDone/{cname}: real={r:?} port={p:?}"));
        }
    }

    // 2. findNearestTrashCan: empty & mixed list with pinned RNG seed
    let trash_str = VanillaString::new("trash");
    let ent_lists: [(&str, Vec<u32>); 2] = [
        ("empty", vec![]),
        (
            "mixed",
            vec![
                0,
                b_non_bldg.as_ptr() as u32,
                b_out_zoo.as_ptr() as u32,
                b_no_sat.as_ptr() as u32,
                b_low_trash.as_ptr() as u32,
                b_targeted.as_ptr() as u32,
                b_good_far.as_ptr() as u32,
                b_good_near.as_ptr() as u32,
            ],
        ),
    ];
    for (lname, list) in ent_lists {
        let run_side = |is_port: bool| -> (bool, i32, u32, Vec<String>) {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.cast_pairs.push((bldg_type.as_ptr() as u32, base() + RVA_TAG_ZTBUILDING));
                g.targeted_tiles.push(tile_1_0);
                for &e in &[
                    b_out_zoo.as_ptr() as u32,
                    b_low_trash.as_ptr() as u32,
                    b_targeted.as_ptr() as u32,
                    b_good_far.as_ptr() as u32,
                    b_good_near.as_ptr() as u32,
                ] {
                    g.satisfying_entities.push(e);
                }
            }
            world.set_entity_list(&list);
            save_to_memory(base() + RVA_MSVC_RNG_SEED, 0x1234_5678u32);
            let mut out_ent: i32 = -1;
            let ret = unsafe {
                if is_port {
                    TRASHCAN_FIND_NEAREST_TRASH_CAN.hooked()(
                        goal_ptr as *const u32,
                        tile_0_0 as i32,
                        trash_str.as_ptr() as *const i8,
                        &mut out_ent as *mut i32,
                    )
                } else {
                    TRASHCAN_FIND_NEAREST_TRASH_CAN.vanilla()(
                        goal_ptr as *const u32,
                        tile_0_0 as i32,
                        trash_str.as_ptr() as *const i8,
                        &mut out_ent as *mut i32,
                    )
                }
            };
            let rng_after = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);
            (ret, out_ent, rng_after, take_calls())
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("findNearestTrashCan/{lname}: real={r:?} port={p:?}"));
        }
    }

    // 3. decide: 5 cases (including neighbor fallback with pinned RNG seed)
    struct TrashDecideCase {
        name: &'static str,
        goal_tile: u32,
        target_tile: u32,
        ent_list: Vec<u32>,
        tile_1_1_ent: u32,
        get_path_queue: Vec<bool>,
        go_to_dest_sub: bool,
    }
    let td_cases = [
        TrashDecideCase {
            name: "already_has_goal_tile",
            goal_tile: tile_0_0,
            target_tile: 0,
            ent_list: vec![],
            tile_1_1_ent: 0,
            get_path_queue: vec![],
            go_to_dest_sub: false,
        },
        TrashDecideCase {
            name: "no_target_none_found",
            goal_tile: 0,
            target_tile: 0,
            ent_list: vec![],
            tile_1_1_ent: 0,
            get_path_queue: vec![],
            go_to_dest_sub: false,
        },
        TrashDecideCase {
            name: "no_target_found_success",
            goal_tile: 0,
            target_tile: 0,
            ent_list: vec![b_good_near.as_ptr() as u32],
            tile_1_1_ent: b_good_near.as_ptr() as u32,
            get_path_queue: vec![true],
            go_to_dest_sub: true,
        },
        TrashDecideCase {
            name: "target_path_fail_neighbor_success",
            goal_tile: 0,
            target_tile: tile_1_1,
            ent_list: vec![],
            tile_1_1_ent: 0,
            get_path_queue: vec![false, true],
            go_to_dest_sub: true,
        },
        TrashDecideCase {
            name: "target_path_fail_neighbor_fail",
            goal_tile: 0,
            target_tile: tile_1_1,
            ent_list: vec![],
            tile_1_1_ent: 0,
            get_path_queue: vec![false, false],
            go_to_dest_sub: false,
        },
    ];

    for c in td_cases {
        let mut run_side = |is_port: bool| -> (Vec<String>, u8, u32, u32, u32, Vec<u32>) {
            {
                let mut g = reset_fake();
                g.active_maint = maint_ptr;
                g.goal_tile = c.goal_tile;
                g.cast_pairs.push((bldg_type.as_ptr() as u32, base() + RVA_TAG_ZTBUILDING));
                g.satisfying_entities.push(b_good_near.as_ptr() as u32);
                g.get_path_queue = c.get_path_queue.clone();
                g.go_to_dest_sub_result = c.go_to_dest_sub;
            }
            world.set_entity_list(&c.ent_list);
            save_to_memory(tile_1_1 + 0x4, c.tile_1_1_ent);
            set_entity_tile_pos(maint_ptr, 0, 0);
            invalid_buf.fill(0);
            let inv_base = invalid_buf.as_mut_ptr() as u32;
            save_to_memory(maint_ptr + MAINT_INVALID_TILES_BEGIN_27C, inv_base);
            save_to_memory(maint_ptr + MAINT_INVALID_TILES_END_280, inv_base);
            save_to_memory(maint_ptr + MAINT_INVALID_TILES_CAP_284, inv_base + (invalid_buf.len() * 4) as u32);
            save_to_memory(maint_ptr + MAINT_TARGET_TILE_234, c.target_tile);
            save_to_memory(maint_ptr + MAINT_TASK_FAILED_2A4, 0u8);
            task_buf.fill(0);
            task_buf[2] = maint_ptr;
            save_to_memory(maint_ptr + MAINT_TASK_2C0, task_buf.as_mut_ptr() as u32);
            save_to_memory(base() + RVA_MSVC_RNG_SEED, 0x0bad_f00du32);

            unsafe {
                if is_port {
                    TRASHCAN_DECIDE.hooked()(goal_ptr as *const u32);
                } else {
                    TRASHCAN_DECIDE.vanilla()(goal_ptr as *const u32);
                }
            }
            save_to_memory(tile_1_1 + 0x4, 0u32);
            let failed_flag = get_from_memory::<u8>(maint_ptr + MAINT_TASK_FAILED_2A4);
            let cur_task = get_from_memory::<u32>(maint_ptr + MAINT_TASK_2C0);
            let task_owner = task_buf[2];
            let rng_after = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);
            let inv_end = get_from_memory::<u32>(maint_ptr + MAINT_INVALID_TILES_END_280);
            let inv_count = ((inv_end - inv_base) / 4) as usize;
            let inv_tiles = invalid_buf[..inv_count].to_vec();
            (take_calls(), failed_flag, cur_task, task_owner, rng_after, inv_tiles)
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("decide/{}: real={r:?} port={p:?}", c.name));
        }
    }

    // 4. complete
    {
        let run_side = |is_port: bool| -> Vec<String> {
            reset_fake().active_maint = maint_ptr;
            save_to_memory(maint_ptr + MAINT_TARGET_TILE_234, tile_1_1);
            unsafe {
                if is_port {
                    TRASHCAN_COMPLETE.hooked()(goal_ptr as *const u32);
                } else {
                    TRASHCAN_COMPLETE.vanilla()(goal_ptr as *const u32);
                }
            }
            take_calls()
        };
        let r = run_side(false);
        let p = run_side(true);
        if r != p {
            failures.push(format!("complete: real={r:?} port={p:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
