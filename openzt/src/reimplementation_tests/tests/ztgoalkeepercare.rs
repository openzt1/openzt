//! Live reimplementation-comparison tests for `ztgoalkeepercare.rs`
//! (`ZTGoalHealAnimal`, `ZTGoalHealingAnimal`, `ZTGoalCleanDirt`, `ZTGoalCleaningDirt`).
//!
//! Each case runs the real vanilla body (`DETOUR.call`) and the Rust port (`.hooked()`) on identical freshly reset
//! standalone fixtures with recording vtables, fake world/game managers, pinned RNG seed, and RAII test intercepts,
//! comparing return values, call logs, and memory state across all 23 entries.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::{Mutex, MutexGuard};

use openzt_detour::{
    generated::{
        poolalloc::ALLOCATE as POOL_ALLOCATE,
        standalone::OPERATOR_NEW,
        ztgamemgr::REMOVED_ZOO_DOO as ZTGAMEMGR_REMOVED_ZOO_DOO,
        ztgoalcleandirt::{
            CHECK_DONE as CLEAN_DIRT_CHECK_DONE, COMPLETE as CLEAN_DIRT_COMPLETE, CONSTRUCTOR as CLEAN_DIRT_CONSTRUCTOR,
            DECIDE as CLEAN_DIRT_DECIDE, GET_TYPE as CLEAN_DIRT_GET_TYPE,
        },
        ztgoalcleaningdirt::{
            CHECK_DONE as CLEANING_DIRT_CHECK_DONE, COMPLETE as CLEANING_DIRT_COMPLETE,
            CONSTRUCTOR as CLEANING_DIRT_CONSTRUCTOR, GET_TYPE as CLEANING_DIRT_GET_TYPE,
            INIT as CLEANING_DIRT_INIT,
        },
        ztgoalhealanimal::{
            CHECK_DONE as HEAL_ANIMAL_CHECK_DONE, COMPLETE as HEAL_ANIMAL_COMPLETE,
            CONSTRUCTOR as HEAL_ANIMAL_CONSTRUCTOR, DECIDE as HEAL_ANIMAL_DECIDE,
        },
        ztgoalhealinganimal::{
            CHECK_DONE as HEALING_ANIMAL_CHECK_DONE, COMPLETE as HEALING_ANIMAL_COMPLETE,
            CONSTRUCTOR as HEALING_ANIMAL_CONSTRUCTOR, GET_TYPE as HEALING_ANIMAL_GET_TYPE,
            INIT as HEALING_ANIMAL_INIT,
        },
        ztstaff::ADD_INVALID_TILE as ZTSTAFF_ADD_INVALID_TILE,
    },
};
use retour::GenericDetour;

use crate::{
    bfentity::set_bs_override,
    bfgoal::{goal_slots, BFGOAL_VTABLE_RVA},
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::{display_message_recorder, harness::finish_test},
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztanimal::live_support::intercept as ztanimal_intercept,
    ztgoalkeepercare::{
        goal_offsets, live_support, CLEANING_DIRT_DESTRUCTOR, CLEANING_DIRT_GOAL_SIZE, CLEANING_DIRT_GOAL_TYPE,
        CLEANING_DIRT_VTABLE_RVA, CLEAN_DIRT_DESTRUCTOR, CLEAN_DIRT_GOAL_SIZE, CLEAN_DIRT_GOAL_TYPE,
        CLEAN_DIRT_VTABLE_RVA, HEALING_ANIMAL_DESTRUCTOR, HEALING_ANIMAL_GOAL_SIZE, HEALING_ANIMAL_GOAL_TYPE,
        HEALING_ANIMAL_VTABLE_RVA, HEAL_ANIMAL_DESTRUCTOR, HEAL_ANIMAL_GOAL_SIZE, HEAL_ANIMAL_VTABLE_RVA,
    },
    zthabitatmgr::intercept as habitat_intercept,
    ztgoaltankupkeep::intercept as ztgoaltankupkeep_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_LCG_STATE: u32 = 0x0023_8060;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_HEAL_MORPH_EASTER_EGG: u32 = 0x0024_e83a;

use openzt_detour::generated::ztui_general::FORMAT_DOUBLE_ARG as UI_FORMAT_DOUBLE_ARG;

const MAP_W: usize = 4;
const MAP_H: usize = 4;
const TILE_STRIDE: usize = 0x8c;

const UNIT_WORDS: usize = 0x400 / 4;
const TYPE_WORDS: usize = vanilla::ZT_ANIMAL_TYPE / 4;
const HABITAT_WORDS: usize = 0x200 / 4;
const ENTITY_WORDS: usize = 0x180 / 4;
const GOAL_WORDS: usize = 0x18 / 4;
const GAME_MGR_WORDS: usize = 0x11b0 / 4;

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
    goal_reached_target: bool,
    unit_habitat: u32,
    animal_habitat: u32,
    animal_addr: u32,
    habitat_nearest_sick_animal: u32,
    habitat_nearest_dirt_pile: u32,
    get_path_ok: bool,
    get_path_tile_ok: bool,
    go_to_dest_sub_ok: bool,
    keeper_is_dirt_pile: bool,
    world_get_entity_result: u32,
    world_find_types_results: Vec<u32>,
    type_costs: Vec<(u32, f32)>,
    type_ids: Vec<(u32, i32)>,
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

unsafe extern "thiscall" fn v_type_get_id(this: u32) -> i32 {
    let id = with_state(|s| s.type_ids.iter().find(|&&(t, _)| t == this).map(|&(_, id)| id).unwrap_or(0));
    log(format!("type::getID({id})"));
    id
}

unsafe extern "thiscall" fn v_type_get_heal_base_cost(this: u32) -> f32 {
    let cost = with_state(|s| s.type_costs.iter().find(|&&(t, _)| t == this).map(|&(_, c)| c).unwrap_or(0.0));
    log(format!("type::getHealBaseCost({cost})"));
    cost
}

fn make_type_vtable() -> Box<[u32; 0x100 / 4]> {
    let mut vt = Box::new([0u32; 0x100 / 4]);
    vt[0x1c / 4] = v_type_is_cast_class as *const () as u32;
    vt[0x20 / 4] = v_type_get_id as *const () as u32;
    vt[0xbc / 4] = v_type_get_heal_base_cost as *const () as u32;
    vt
}

// ---- Goal vtable stubs ----

unsafe extern "thiscall" fn v_goal_reset_sub_target(_this: u32, sub_id: i32, target_id: i32, tile: u32) {
    log(format!("goal::resetSub({sub_id}, {target_id}, tile_nz={})", tile != 0));
}

unsafe extern "thiscall" fn v_goal_set_done(_this: u32, done: u8) {
    log(format!("goal::setDone({done})"));
}

unsafe extern "thiscall" fn v_goal_set_goal_id(_this: u32, id: u32) {
    log(format!("goal::setGoalID({id})"));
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

unsafe extern "thiscall" fn v_goal_reached_target(_this: u32) -> u32 {
    if with_state(|s| s.goal_reached_target) { 0xbeef_0001 } else { 0xbeef_0000 }
}

fn make_goal_vtable() -> Box<[u32; 0x90 / 4]> {
    let mut vt = Box::new([0u32; 0x90 / 4]);
    vt[goal_slots::RESET_SUB_TARGET as usize / 4] = v_goal_reset_sub_target as *const () as u32;
    vt[goal_slots::SET_DONE as usize / 4] = v_goal_set_done as *const () as u32;
    vt[goal_slots::SET_GOAL_ID as usize / 4] = v_goal_set_goal_id as *const () as u32;
    vt[goal_slots::CLEAR as usize / 4] = v_goal_clear as *const () as u32;
    vt[goal_slots::GET_GOAL_ID as usize / 4] = v_goal_get_goal_id as *const () as u32;
    vt[goal_slots::GET_GOAL_TILE as usize / 4] = v_goal_get_goal_tile as *const () as u32;
    vt[goal_slots::GET_TARGET_ENTITY as usize / 4] = v_goal_get_target_entity as *const () as u32;
    vt[goal_slots::REACHED_TARGET as usize / 4] = v_goal_reached_target as *const () as u32;
    vt
}

// ---- Unit / Keeper / Animal / Dirt entity vtable stubs ----

unsafe extern "thiscall" fn v_entity_morph(_this: u32, new_type: u32, flag: u8) {
    let new_id = with_state(|s| s.type_ids.iter().find(|&&(t, _)| t == new_type).map(|&(_, id)| id).unwrap_or(-1));
    log(format!("entity::morph(type_id={new_id}, {flag})"));
}

unsafe extern "thiscall" fn v_entity_set_is_removed(_this: u32, removed: u8, flag: u8) {
    log(format!("entity::setIsRemoved({removed}, {flag})"));
}

unsafe extern "thiscall" fn v_entity_set_visible(_this: u32, visible: u8) {
    log(format!("entity::setVisible({visible})"));
}

unsafe extern "thiscall" fn v_unit_stop_or_face(_this: u32, a: u32, b: u32, c: u32) {
    log(format!("unit::slot_0x198({a}, {b}, {c})"));
}

unsafe extern "thiscall" fn v_unit_get_habitat(this: u32) -> u32 {
    with_state(|s| if this == s.animal_addr && s.animal_habitat != 0 { s.animal_habitat } else { s.unit_habitat })
}

unsafe extern "thiscall" fn v_keeper_set_goal_tile(_this: u32, tile: u32, flag: u32) {
    log(format!("keeper::setGoalTile(tile_nz={}, {flag})", tile != 0));
}

unsafe extern "thiscall" fn v_keeper_is_dirt_pile(_this: u32, ent: u32) -> u32 {
    let ok = with_state(|s| s.keeper_is_dirt_pile);
    log(format!("keeper::isDirtPile(ent_nz={})->{ok}", ent != 0));
    if ok { 0xaa00_0001 } else { 0xaa00_0000 }
}

fn make_unit_vtable() -> Box<[u32; 0x340 / 4]> {
    let mut vt = Box::new([0u32; 0x340 / 4]);
    vt[0x7c / 4] = v_entity_morph as *const () as u32;
    vt[0xa8 / 4] = v_entity_set_is_removed as *const () as u32;
    vt[0xcc / 4] = v_entity_set_visible as *const () as u32;
    vt[0x198 / 4] = v_unit_stop_or_face as *const () as u32;
    vt[0x24c / 4] = v_unit_get_habitat as *const () as u32;
    vt[0x2d8 / 4] = v_keeper_set_goal_tile as *const () as u32;
    vt[0x324 / 4] = v_keeper_is_dirt_pile as *const () as u32;
    vt
}

// ---- WorldMgr vtable stubs ----

unsafe extern "thiscall" fn v_world_find_types(_this: u32, out_vec: *mut [u32; 3], class_str: u32, cat_str: u32, subtype_str: u32) -> *mut [u32; 3] {
    let cls = String::from_utf8_lossy(&vanilla_string::object_bytes(class_str)).into_owned();
    let sub = String::from_utf8_lossy(&vanilla_string::object_bytes(subtype_str)).into_owned();
    log(format!("world::findTypes({cls:?}, cat_nz={}, {sub:?})", cat_str != 0));
    let items = with_state(|s| s.world_find_types_results.clone());
    if items.is_empty() {
        unsafe { *out_vec = [0, 0, 0] };
    } else {
        let bytes = (items.len() * 4) as u32;
        let buf = unsafe { POOL_ALLOCATE.original()(bytes) } as u32;
        for (i, &val) in items.iter().enumerate() {
            save_to_memory::<u32>(buf + (i as u32) * 4, val);
        }
        let end = buf + bytes;
        unsafe { *out_vec = [buf, end, end] };
    }
    out_vec
}

unsafe extern "thiscall" fn v_world_get_entity(_this: u32, id: i32, flag: u8) -> u32 {
    let res = with_state(|s| s.world_get_entity_result);
    log(format!("world::getEntity({id}, {flag})->nz={}", res != 0));
    res
}

// ---- Intercept hooks & temporary detours ----

fn hook_habitat_call(entry: &str, args: &[u32]) -> Option<u32> {
    match entry {
        "getNearestSickAnimal" => {
            let res = with_state(|s| s.habitat_nearest_sick_animal);
            log(format!("hab::getNearestSickAnimal(check_can_see={})->nz={}", args[2], res != 0));
            Some(res)
        }
        "getNearestDirtPile" => {
            let res = with_state(|s| s.habitat_nearest_dirt_pile);
            log(format!("hab::getNearestDirtPile(check_can_see={})->nz={}", args[2], res != 0));
            Some(res)
        }
        "setDirtyCharacteristics" => {
            log("hab::setDirtyCharacteristics()".to_string());
            Some(0)
        }
        _ => None,
    }
}

fn hook_get_path(_unit: u32, pos_ptr: u32, flag: u32) -> Option<bool> {
    let x = get_from_memory::<i32>(pos_ptr);
    let y = get_from_memory::<i32>(pos_ptr + 4);
    let z = get_from_memory::<i32>(pos_ptr + 8);
    let ok = with_state(|s| s.get_path_ok);
    log(format!("unit::getPathPos(({x},{y},{z}), {flag})->{ok}"));
    Some(ok)
}

fn hook_get_path_tile(_unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let ok = with_state(|s| s.get_path_tile_ok);
    log(format!("unit::getPathTile(tile_nz={}, {flag})->{ok}", tile != 0));
    Some(ok)
}

fn hook_go_to_dest_sub(_unit: u32, flag: bool) -> Option<bool> {
    let ok = with_state(|s| s.go_to_dest_sub_ok);
    log(format!("unit::goToDestSub({flag})->{ok}"));
    Some(ok)
}

fn hook_face_toward_entity(_unit: u32, ent: i32) -> bool {
    log(format!("unit::faceTowardEntity(nz={})", ent != 0));
    true
}

fn hook_set_bs(entity: u32, begin: u32, end: u32, flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let name = String::from_utf8_lossy(&vanilla_string::range_bytes(begin, end)).into_owned();
    log(format!("entity::setBS(nz={}, {name:?}, {flag}, {force}, {clear_mode})", entity != 0));
    Some(true)
}

fn hook_set_max_health(animal: u32) -> bool {
    log(format!("animal::setMaxHealth(nz={})", animal != 0));
    true
}

unsafe extern "thiscall" fn detour_add_invalid_tile(_staff: *const u32, tile: *const u32) -> u32 {
    log(format!("staff::addInvalidTile(tile_nz={})", !tile.is_null()));
    1
}

fn hook_add_invalid_entity(_staff: u32, id: u32) -> bool {
    log(format!("staff::pushUnreachable({id})"));
    true
}

unsafe extern "thiscall" fn detour_removed_zoo_doo(_game_mgr: *const u32, ent: *const u32) {
    log(format!("gamemgr::removedZooDoo(ent_nz={})", !ent.is_null()));
}

unsafe extern "cdecl" fn detour_format_double_arg(out_str: *const std::ffi::c_void, msg_id: u32, arg1: *const i8, arg2: *const i8) -> *const std::ffi::c_void {
    let (out_str, arg1, arg2) = (out_str as *mut u32, arg1 as u32, arg2 as u32);
    let s1 = if arg1 != 0 { String::from_utf8_lossy(&vanilla_string::c_string_bytes(arg1)).into_owned() } else { String::new() };
    let s2 = if arg2 != 0 { String::from_utf8_lossy(&vanilla_string::c_string_bytes(arg2)).into_owned() } else { String::new() };
    log(format!("ui::formatDoubleArg(0x{msg_id:x}, {s1:?}, {s2:?})"));
    let built = VanillaString::new(&format!("msg_{msg_id:x}_{s1}_{s2}")).release();
    save_to_memory::<u32>(out_str as u32, built[0]);
    save_to_memory::<u32>(out_str as u32 + 4, built[1]);
    save_to_memory::<u32>(out_str as u32 + 8, built[2]);
    out_str.cast_const().cast()
}

// ---- RAII test environment ----

struct TestEnv {
    world_mgr_saved: u32,
    game_mgr_saved: u32,
    lcg_saved: u32,
    easter_egg_saved: u8,
    _d_add_invalid_tile: GenericDetour<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32>,
    _d_removed_zoo_doo: GenericDetour<unsafe extern "thiscall" fn(*const u32, *const u32)>,
    _d_format_double: GenericDetour<unsafe extern "cdecl" fn(*const std::ffi::c_void, u32, *const i8, *const i8) -> *const std::ffi::c_void>,
    world_mgr: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    _world_vt: Box<[u32; 16]>,
    tiles: Box<[u8; MAP_W * MAP_H * TILE_STRIDE]>,
    game_mgr: Box<[u32; GAME_MGR_WORDS]>,
}

impl TestEnv {
    fn new() -> Self {
        let mut world_vt = Box::new([0u32; 16]);
        world_vt[0x14 / 4] = v_world_find_types as *const () as u32;
        world_vt[0x24 / 4] = v_world_get_entity as *const () as u32;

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

        let mut world_mgr = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        world_mgr[0] = world_vt.as_ptr() as u32;
        let wm_addr = world_mgr.as_ptr() as u32;
        save_to_memory::<u32>(wm_addr + 0x8 + 0x2c, MAP_W as u32);
        save_to_memory::<u32>(wm_addr + 0x8 + 0x30, MAP_H as u32);
        save_to_memory::<u32>(wm_addr + 0x8 + 0x38, tiles.as_ptr() as u32);

        let game_mgr = Box::new([0u32; GAME_MGR_WORDS]);

        let world_mgr_saved = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let game_mgr_saved = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
        let lcg_saved = get_from_memory::<u32>(base() + RVA_LCG_STATE);
        let easter_egg_saved = get_from_memory::<u8>(base() + RVA_HEAL_MORPH_EASTER_EGG);

        save_to_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR, wm_addr);
        save_to_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR, game_mgr.as_ptr() as u32);

        *habitat_intercept::HABITAT_CALL.lock().unwrap() = Some(hook_habitat_call);
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(hook_get_path);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(hook_get_path_tile);
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = Some(hook_go_to_dest_sub);
        *bfunit_intercept::FACE_TOWARD_ENTITY.lock().unwrap() = Some(hook_face_toward_entity);
        *set_bs_override::HOOK.lock().unwrap() = Some(hook_set_bs);
        *ztanimal_intercept::SET_MAX_HEALTH.lock().unwrap() = Some(hook_set_max_health);
        *ztgoaltankupkeep_intercept::ADD_INVALID_ENTITY.lock().unwrap() = Some(hook_add_invalid_entity);

        let d_add_invalid_tile = unsafe {
            let d = GenericDetour::new(ZTSTAFF_ADD_INVALID_TILE.original(), detour_add_invalid_tile).unwrap();
            d.enable().unwrap();
            d
        };
        let d_removed_zoo_doo = unsafe {
            let d = GenericDetour::new(ZTGAMEMGR_REMOVED_ZOO_DOO.original(), detour_removed_zoo_doo).unwrap();
            d.enable().unwrap();
            d
        };
        let d_format_double = unsafe {
            let d = GenericDetour::new(UI_FORMAT_DOUBLE_ARG.original(), detour_format_double_arg).unwrap();
            d.enable().unwrap();
            d
        };

        Self {
            world_mgr_saved,
            game_mgr_saved,
            lcg_saved,
            easter_egg_saved,
            _d_add_invalid_tile: d_add_invalid_tile,
            _d_removed_zoo_doo: d_removed_zoo_doo,
            _d_format_double: d_format_double,
            world_mgr,
            _world_vt: world_vt,
            tiles,
            game_mgr,
        }
    }

    fn reset_game_mgr(&mut self) {
        self.game_mgr.fill(0);
        save_to_memory::<f32>(self.game_mgr.as_ptr() as u32 + 0x10 + 0x04, 10000.0);
        save_to_memory::<f32>(self.game_mgr.as_ptr() as u32 + 0x0c, 10000.0);
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        unsafe { self.tiles.as_ptr().add((y * MAP_W + x) * TILE_STRIDE) as u32 }
    }

    fn game_mgr_snapshot(&self) -> Vec<u32> {
        self.game_mgr.to_vec()
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        *habitat_intercept::HABITAT_CALL.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = None;
        *bfunit_intercept::FACE_TOWARD_ENTITY.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
        *ztanimal_intercept::SET_MAX_HEALTH.lock().unwrap() = None;
        *ztgoaltankupkeep_intercept::ADD_INVALID_ENTITY.lock().unwrap() = None;
        save_to_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR, self.world_mgr_saved);
        save_to_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR, self.game_mgr_saved);
        save_to_memory::<u32>(base() + RVA_LCG_STATE, self.lcg_saved);
        save_to_memory::<u8>(base() + RVA_HEAL_MORPH_EASTER_EGG, self.easter_egg_saved);
        *state() = None;
        let _ = &self.world_mgr;
    }
}

fn set_bs_name(entity_addr: u32, s: Option<&VanillaString>) {
    let words = match s {
        Some(vs) => vs.words(),
        None => [0, 0, 0],
    };
    save_to_memory::<u32>(entity_addr + 0x54, words[0]);
    save_to_memory::<u32>(entity_addr + 0x58, words[1]);
    save_to_memory::<u32>(entity_addr + 0x5c, words[2]);
}

// ============================================================================
// 1. ZTGOALKEEPERCARE_DETOURS_ENABLED
// ============================================================================

pub fn run_ztgoalkeepercare_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALKEEPERCARE_DETOURS_ENABLED";
    let mut failures = Vec::new();
    let statuses = live_support::detour_status();
    if statuses.len() != 23 {
        failures.push(format!("expected 23 detours, got {}", statuses.len()));
    }
    for (name, enabled) in statuses {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

// ============================================================================
// 2. ZTGOALKEEPERCARE_LIFECYCLE_LIVE
// ============================================================================

pub fn run_ztgoalkeepercare_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALKEEPERCARE_LIFECYCLE_LIVE";
    let mut failures = Vec::new();
    let _env = TestEnv::new();

    let type_vt = make_type_vtable();
    let mut keeper_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    keeper_type[0] = type_vt.as_ptr() as u32;
    let mut other_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    other_type[0] = type_vt.as_ptr() as u32;

    let mut keeper_unit = Box::new([0u32; UNIT_WORDS]);
    keeper_unit[0x128 / 4] = keeper_type.as_ptr() as u32;
    let mut other_unit = Box::new([0u32; UNIT_WORDS]);
    other_unit[0x128 / 4] = other_type.as_ptr() as u32;

    let kt_addr = keeper_type.as_ptr() as u32;
    reset_state(|s| {
        s.cast_pairs.push((kt_addr, RVA_TAG_ZTKEEPER));
    });

    type RealCtor = unsafe fn(u32, u32, i32) -> u32;
    type PortCtor = unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32;
    type RealDtor = unsafe fn(u32, u8) -> u32;
    type PortDtor = unsafe extern "thiscall" fn(*const u32, u8) -> *const u32;

    let classes: &[(&str, u32, u32, i32, RealCtor, PortCtor, RealDtor, PortDtor, Option<(unsafe fn(u32) -> i32, unsafe extern "thiscall" fn(*const u32) -> i32, i32)>)] = &unsafe {
        [
            (
                "HealAnimal",
                HEAL_ANIMAL_VTABLE_RVA,
                HEAL_ANIMAL_GOAL_SIZE,
                3,
                live_support::real_heal_construct as RealCtor,
                HEAL_ANIMAL_CONSTRUCTOR.hooked(),
                live_support::real_heal_destruct as RealDtor,
                HEAL_ANIMAL_DESTRUCTOR.hooked(),
                None,
            ),
            (
                "HealingAnimal",
                HEALING_ANIMAL_VTABLE_RVA,
                HEALING_ANIMAL_GOAL_SIZE,
                4,
                live_support::real_healing_construct as RealCtor,
                HEALING_ANIMAL_CONSTRUCTOR.hooked(),
                live_support::real_healing_destruct as RealDtor,
                HEALING_ANIMAL_DESTRUCTOR.hooked(),
                Some((live_support::real_healing_get_type as unsafe fn(u32) -> i32, HEALING_ANIMAL_GET_TYPE.hooked(), HEALING_ANIMAL_GOAL_TYPE)),
            ),
            (
                "CleanDirt",
                CLEAN_DIRT_VTABLE_RVA,
                CLEAN_DIRT_GOAL_SIZE,
                5,
                live_support::real_clean_construct as RealCtor,
                CLEAN_DIRT_CONSTRUCTOR.hooked(),
                live_support::real_clean_destruct as RealDtor,
                CLEAN_DIRT_DESTRUCTOR.hooked(),
                Some((live_support::real_clean_get_type as unsafe fn(u32) -> i32, CLEAN_DIRT_GET_TYPE.hooked(), CLEAN_DIRT_GOAL_TYPE)),
            ),
            (
                "CleaningDirt",
                CLEANING_DIRT_VTABLE_RVA,
                CLEANING_DIRT_GOAL_SIZE,
                6,
                live_support::real_cleaning_construct as RealCtor,
                CLEANING_DIRT_CONSTRUCTOR.hooked(),
                live_support::real_cleaning_destruct as RealDtor,
                CLEANING_DIRT_DESTRUCTOR.hooked(),
                Some((live_support::real_cleaning_get_type as unsafe fn(u32) -> i32, CLEANING_DIRT_GET_TYPE.hooked(), CLEANING_DIRT_GOAL_TYPE)),
            ),
        ]
    };

    for &(name, vtable_rva, size, goal_id, real_ctor, port_ctor, real_dtor, port_dtor, get_type_opt) in classes {
        for &(unit_label, unit_ptr) in &[
            ("keeper", keeper_unit.as_ptr() as u32),
            ("other", other_unit.as_ptr() as u32),
            ("null", 0u32),
        ] {
            let mut real_buf = Box::new([0x5a5a_5a5au32; GOAL_WORDS]);
            let mut port_buf = Box::new([0x5a5a_5a5au32; GOAL_WORDS]);
            let r_addr = real_buf.as_mut_ptr() as u32;
            let p_addr = port_buf.as_mut_ptr() as u32;

            let r_ret = unsafe { real_ctor(r_addr, unit_ptr, goal_id) };
            let p_ret = unsafe { port_ctor(p_addr as *const u32, unit_ptr as *const u32, goal_id) } as u32;
            if r_ret != r_addr || p_ret != p_addr {
                failures.push(format!("{name}/{unit_label} ctor return mismatch"));
            }
            if *real_buf != *port_buf {
                failures.push(format!("{name}/{unit_label} ctor memory mismatch: real={real_buf:x?} port={port_buf:x?}"));
            }
            if port_buf[0] != base() + vtable_rva {
                failures.push(format!("{name}/{unit_label} unexpected vtable 0x{:x}", port_buf[0]));
            }

            if let Some((real_gt, port_gt, expected_type)) = get_type_opt {
                let r_gt = unsafe { real_gt(r_addr) };
                let p_gt = unsafe { port_gt(p_addr as *const u32) };
                if r_gt != p_gt || p_gt != expected_type {
                    failures.push(format!("{name} getType mismatch: real={r_gt} port={p_gt} expected={expected_type}"));
                }
            }

            // flags = 0 (in-place destructor)
            let r_d0 = unsafe { real_dtor(r_addr, 0) };
            let p_d0 = unsafe { port_dtor(p_addr as *const u32, 0) } as u32;
            if r_d0 != r_addr || p_d0 != p_addr {
                failures.push(format!("{name}/{unit_label} dtor(0) return mismatch"));
            }
            if *real_buf != *port_buf {
                failures.push(format!("{name}/{unit_label} dtor(0) memory mismatch: real={real_buf:x?} port={port_buf:x?}"));
            }
            if port_buf[0] != base() + BFGOAL_VTABLE_RVA {
                failures.push(format!("{name}/{unit_label} dtor(0) did not restore BFGoal vtable"));
            }
        }

        // flags = 1 (deleting destructor over vanilla operator new)
        let r_heap = unsafe { OPERATOR_NEW.hooked()(size) } as u32;
        let p_heap = unsafe { OPERATOR_NEW.hooked()(size) } as u32;
        unsafe {
            real_ctor(r_heap, keeper_unit.as_ptr() as u32, goal_id);
            port_ctor(p_heap as *const u32, keeper_unit.as_ptr() as *const u32, goal_id);
            let r_d1 = real_dtor(r_heap, 1);
            let p_d1 = port_dtor(p_heap as *const u32, 1) as u32;
            if r_d1 != r_heap || p_d1 != p_heap {
                failures.push(format!("{name} dtor(1) return mismatch"));
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

// ============================================================================
// 3. ZTGOALHEALANIMAL_LIVE
// ============================================================================

pub fn run_ztgoalhealanimal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHEALANIMAL_LIVE";
    let mut failures = Vec::new();
    let env = TestEnv::new();

    let goal_vt = make_goal_vtable();
    let unit_vt = make_unit_vtable();
    let type_vt = make_type_vtable();

    let mut animal_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    animal_type[0] = type_vt.as_ptr() as u32;

    let mut habitat = Box::new([0u32; HABITAT_WORDS]);
    let mut keeper = Box::new([0u32; UNIT_WORDS]);
    let mut animal = Box::new([0u32; UNIT_WORDS]);
    let mut goal = Box::new([0u32; GOAL_WORDS]);

    let keeper_name = b"KeeperBob\0";
    let animal_name = b"SickLion\0";
    let bs_sick = VanillaString::new("bSick");
    let bs_idle = VanillaString::new("bIdle");

    let at_addr = animal_type.as_ptr() as u32;
    let hab_addr = habitat.as_ptr() as u32;
    let keeper_addr = keeper.as_ptr() as u32;
    let animal_addr = animal.as_ptr() as u32;
    let goal_addr = goal.as_ptr() as u32;
    let tile_11 = env.tile_addr(1, 1);

    // 1. checkDone
    for reached in [false, true] {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            goal.fill(0);
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|s| {
                s.goal_reached_target = reached;
            });
            unsafe {
                if pole == "real" {
                    live_support::real_heal_check_done(goal_addr);
                } else {
                    HEAL_ANIMAL_CHECK_DONE.hooked()(goal_addr as *const u32);
                }
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("checkDone(reached={reached}) mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // 2. complete
    {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            keeper.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(keeper_addr + 0x234, tile_11);
            goal.fill(0);
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|s| {
                s.goal_id = 77;
            });
            unsafe {
                if pole == "real" {
                    live_support::real_heal_complete(goal_addr);
                } else {
                    HEAL_ANIMAL_COMPLETE.hooked()(goal_addr as *const u32);
                }
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("complete mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // 3. decide scenarios
    struct DecideCase {
        label: &'static str,
        initial_goal_tile: u32,
        has_sick_animal: bool,
        animal_on_tile: bool,
        get_path_ok: bool,
        go_to_dest_sub_ok: bool,
        has_sick_bs: bool,
        already_bs_sick: bool,
    }
    let cases = [
        DecideCase { label: "has_goal_tile", initial_goal_tile: tile_11, has_sick_animal: true, animal_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true, has_sick_bs: false, already_bs_sick: false },
        DecideCase { label: "no_sick_animal", initial_goal_tile: 0, has_sick_animal: false, animal_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true, has_sick_bs: false, already_bs_sick: false },
        DecideCase { label: "animal_no_tile", initial_goal_tile: 0, has_sick_animal: true, animal_on_tile: false, get_path_ok: true, go_to_dest_sub_ok: true, has_sick_bs: false, already_bs_sick: false },
        DecideCase { label: "path_fail", initial_goal_tile: 0, has_sick_animal: true, animal_on_tile: true, get_path_ok: false, go_to_dest_sub_ok: true, has_sick_bs: false, already_bs_sick: false },
        DecideCase { label: "ok_no_sick_bs", initial_goal_tile: 0, has_sick_animal: true, animal_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true, has_sick_bs: false, already_bs_sick: false },
        DecideCase { label: "ok_set_bs_sick", initial_goal_tile: 0, has_sick_animal: true, animal_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true, has_sick_bs: true, already_bs_sick: false },
        DecideCase { label: "ok_already_bs_sick", initial_goal_tile: 0, has_sick_animal: true, animal_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true, has_sick_bs: true, already_bs_sick: true },
        DecideCase { label: "move_fail_fallthrough", initial_goal_tile: 0, has_sick_animal: true, animal_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: false, has_sick_bs: false, already_bs_sick: false },
    ];

    for c in cases {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            habitat.fill(0);
            keeper.fill(0);
            animal.fill(0);
            goal.fill(0);

            keeper[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(keeper_addr + 0x108, keeper_name.as_ptr() as u32);

            animal[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(animal_addr + 0x108, animal_name.as_ptr() as u32);
            save_to_memory::<u32>(animal_addr + 0x124, 555);
            save_to_memory::<u32>(animal_addr + 0x128, at_addr);
            if c.animal_on_tile {
                // World pos (96, 96, 16) -> tile (1, 1) on 4x4 map.
                save_to_memory::<i32>(animal_addr + 0x114, 96);
                save_to_memory::<i32>(animal_addr + 0x118, 96);
                save_to_memory::<i32>(animal_addr + 0x11c, 16);
            } else {
                // Out-of-bounds world pos -> BFEntity::getTile returns 0.
                save_to_memory::<i32>(animal_addr + 0x114, -64);
                save_to_memory::<i32>(animal_addr + 0x118, -64);
                save_to_memory::<i32>(animal_addr + 0x11c, 0);
            }
            save_to_memory::<u8>(at_addr + 0x44d, u8::from(c.has_sick_bs));
            set_bs_name(animal_addr, Some(if c.already_bs_sick { &bs_sick } else { &bs_idle }));

            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;

            reset_state(|s| {
                s.cast_pairs.push((at_addr, RVA_TAG_ZTANIMAL));
                s.goal_tile = c.initial_goal_tile;
                s.unit_habitat = hab_addr;
                s.habitat_nearest_sick_animal = if c.has_sick_animal { animal_addr } else { 0 };
                s.get_path_ok = c.get_path_ok;
                s.go_to_dest_sub_ok = c.go_to_dest_sub_ok;
            });

            display_message_recorder::begin_capture();
            unsafe {
                if pole == "real" {
                    live_support::real_heal_decide(goal_addr);
                } else {
                    HEAL_ANIMAL_DECIDE.hooked()(goal_addr as *const u32);
                }
            }
            let msgs = display_message_recorder::end_capture();
            let lock_byte = get_from_memory::<u8>(animal_addr + 0x20d);
            results.push((take_calls(), msgs, lock_byte));
        }
        if results[0] != results[1] {
            failures.push(format!("decide({}) mismatch: real={:?} port={:?}", c.label, results[0], results[1]));
        }
    }

    finish_test(test_name, failures, failure_log)
}

// ============================================================================
// 4. ZTGOALHEALINGANIMAL_LIVE
// ============================================================================

pub fn run_ztgoalhealinganimal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHEALINGANIMAL_LIVE";
    let mut failures = Vec::new();
    let mut env = TestEnv::new();

    let goal_vt = make_goal_vtable();
    let unit_vt = make_unit_vtable();
    let type_vt = make_type_vtable();

    let mut animal_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    let mut alt_type_ok = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    let mut alt_type_no_flag = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    let mut alt_type_same_id = Box::new([0u32; TYPE_WORDS]);
    let mut other_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    for t in [&mut animal_type, &mut alt_type_ok, &mut alt_type_no_flag, &mut alt_type_same_id, &mut other_type] {
        t[0] = type_vt.as_ptr() as u32;
    }

    let subtype_str = VanillaString::new("lion");
    let st_words = subtype_str.words();
    save_to_memory::<u32>(animal_type.as_ptr() as u32 + 0xa4, st_words[0]);
    save_to_memory::<u32>(animal_type.as_ptr() as u32 + 0xa8, st_words[1]);
    save_to_memory::<u32>(animal_type.as_ptr() as u32 + 0xac, st_words[2]);

    save_to_memory::<u8>(alt_type_ok.as_ptr() as u32 + 0x404, 1);
    save_to_memory::<u8>(alt_type_no_flag.as_ptr() as u32 + 0x404, 0);
    save_to_memory::<u8>(alt_type_same_id.as_ptr() as u32 + 0x404, 1);

    let mut habitat = Box::new([0u32; HABITAT_WORDS]);
    let mut animal_hab = Box::new([0u32; HABITAT_WORDS]);
    let mut keeper = Box::new([0u32; UNIT_WORDS]);
    let mut animal = Box::new([0u32; UNIT_WORDS]);
    let mut goal = Box::new([0u32; GOAL_WORDS]);

    let at_addr = animal_type.as_ptr() as u32;
    let alt_ok_addr = alt_type_ok.as_ptr() as u32;
    let alt_no_flag_addr = alt_type_no_flag.as_ptr() as u32;
    let alt_same_id_addr = alt_type_same_id.as_ptr() as u32;
    let other_type_addr = other_type.as_ptr() as u32;
    let hab_addr = habitat.as_ptr() as u32;
    let animal_hab_addr = animal_hab.as_ptr() as u32;
    let keeper_addr = keeper.as_ptr() as u32;
    let animal_addr = animal.as_ptr() as u32;
    let goal_addr = goal.as_ptr() as u32;

    let bs_heal = VanillaString::new("bHeal");
    let bs_heal_egg = VanillaString::new("bHealEgg");
    let bs_idle = VanillaString::new("bIdle");

    // 1. init
    for &(label, target_kind, is_egg) in &[
        ("null_target", 0u8, false),
        ("non_animal", 1u8, false),
        ("animal", 2u8, false),
        ("egg", 2u8, true),
    ] {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            keeper.fill(0);
            animal.fill(0);
            goal.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            animal[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(animal_addr + 0x128, if target_kind == 2 { at_addr } else { other_type_addr });
            save_to_memory::<u8>(animal_addr + 0x395, u8::from(is_egg));
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|s| {
                s.cast_pairs.push((at_addr, RVA_TAG_ZTANIMAL));
                s.goal_target_entity = if target_kind == 0 { 0 } else { animal_addr };
            });
            let ret = unsafe {
                if pole == "real" {
                    live_support::real_healing_init(goal_addr)
                } else {
                    HEALING_ANIMAL_INIT.hooked()(goal_addr as *const u32)
                }
            };
            results.push((ret, take_calls()));
        }
        if results[0] != results[1] {
            failures.push(format!("init({label}) mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // 2. checkDone
    for &(label, target_kind, is_egg, bs_kind) in &[
        ("null_target", 0u8, false, 0u8),
        ("non_animal", 1u8, false, 0u8),
        ("animal_healing", 2u8, false, 1u8),
        ("animal_done", 2u8, false, 0u8),
        ("egg_healing", 2u8, true, 2u8),
        ("egg_done", 2u8, true, 1u8),
    ] {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            keeper.fill(0);
            animal.fill(0);
            goal.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            animal[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(animal_addr + 0x128, if target_kind == 2 { at_addr } else { other_type_addr });
            save_to_memory::<u8>(animal_addr + 0x395, u8::from(is_egg));
            let bs = match bs_kind {
                1 => &bs_heal,
                2 => &bs_heal_egg,
                _ => &bs_idle,
            };
            set_bs_name(keeper_addr, Some(bs));
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|s| {
                s.cast_pairs.push((at_addr, RVA_TAG_ZTANIMAL));
                s.goal_target_entity = if target_kind == 0 { 0 } else { animal_addr };
            });
            unsafe {
                if pole == "real" {
                    live_support::real_healing_check_done(goal_addr);
                } else {
                    HEALING_ANIMAL_CHECK_DONE.hooked()(goal_addr as *const u32);
                }
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("checkDone({label}) mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // Find two LCG seeds: one where first rand() % 10 == 0, and one where first rand() % 10 != 0.
    let mut seed_hit = 1u32;
    let mut seed_miss = 1u32;
    for candidate in 1u32..500 {
        let next = candidate.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        let draw = ((next >> 16) & 0x7fff) as i32;
        if draw % 10 == 0 {
            seed_hit = candidate;
            break;
        }
    }
    for candidate in 1u32..500 {
        let next = candidate.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        let draw = ((next >> 16) & 0x7fff) as i32;
        if draw % 10 != 0 {
            seed_miss = candidate;
            break;
        }
    }

    // 3. complete scenarios
    struct CompleteCase {
        label: &'static str,
        target_kind: u8, // 0=null, 1=non-animal, 2=animal
        has_habitat: bool,
        has_sick_bs: bool,
        easter_egg: u8,
        seed: u32,
    }
    let complete_cases = [
        CompleteCase { label: "null_animal_with_hab", target_kind: 0, has_habitat: true, has_sick_bs: false, easter_egg: 0, seed: seed_miss },
        CompleteCase { label: "non_animal_no_hab", target_kind: 1, has_habitat: false, has_sick_bs: false, easter_egg: 0, seed: seed_miss },
        CompleteCase { label: "heal_no_sick_bs", target_kind: 2, has_habitat: true, has_sick_bs: false, easter_egg: 0, seed: seed_miss },
        CompleteCase { label: "heal_with_sick_bs", target_kind: 2, has_habitat: true, has_sick_bs: true, easter_egg: 0, seed: seed_miss },
        CompleteCase { label: "easter_egg_miss", target_kind: 2, has_habitat: true, has_sick_bs: false, easter_egg: 1, seed: seed_miss },
        CompleteCase { label: "easter_egg_morph", target_kind: 2, has_habitat: true, has_sick_bs: false, easter_egg: 1, seed: seed_hit },
    ];

    for c in complete_cases {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            env.reset_game_mgr();
            habitat.fill(0);
            animal_hab.fill(0);
            keeper.fill(0);
            animal.fill(0);
            goal.fill(0);

            save_to_memory::<f32>(hab_addr + 0x108, 12.5);
            save_to_memory::<f32>(hab_addr + 0x110, 40.0);

            keeper[0] = unit_vt.as_ptr() as u32;
            animal[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(animal_addr + 0x128, if c.target_kind == 2 { at_addr } else { other_type_addr });
            save_to_memory::<u8>(animal_addr + 0x20d, 1);
            save_to_memory::<u8>(at_addr + 0x44d, u8::from(c.has_sick_bs));

            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;

            save_to_memory::<u32>(base() + RVA_LCG_STATE, c.seed);
            save_to_memory::<u8>(base() + RVA_HEAL_MORPH_EASTER_EGG, c.easter_egg);

            reset_state(|s| {
                s.cast_pairs.push((at_addr, RVA_TAG_ZTANIMAL));
                s.cast_pairs.push((alt_ok_addr, RVA_TAG_ZTANIMAL));
                s.cast_pairs.push((alt_no_flag_addr, RVA_TAG_ZTANIMAL));
                s.cast_pairs.push((alt_same_id_addr, RVA_TAG_ZTANIMAL));
                s.type_costs.push((at_addr, 500.0));
                s.type_ids.push((at_addr, 100));
                s.type_ids.push((alt_ok_addr, 200));
                s.type_ids.push((alt_no_flag_addr, 300));
                s.type_ids.push((alt_same_id_addr, 100));
                s.goal_id = 42;
                s.world_get_entity_result = if c.target_kind == 0 { 0 } else { animal_addr };
                s.world_find_types_results = vec![other_type_addr, alt_no_flag_addr, alt_same_id_addr, alt_ok_addr];
                s.unit_habitat = if c.has_habitat { hab_addr } else { 0 };
                s.animal_addr = animal_addr;
                s.animal_habitat = animal_hab_addr;
            });

            unsafe {
                if pole == "real" {
                    live_support::real_healing_complete(goal_addr);
                } else {
                    HEALING_ANIMAL_COMPLETE.hooked()(goal_addr as *const u32);
                }
            }

            let lock = get_from_memory::<u8>(animal_addr + 0x20d);
            let hab_cur = get_from_memory::<f32>(hab_addr + 0x108).to_bits();
            let hab_tot = get_from_memory::<f32>(hab_addr + 0x110).to_bits();
            let hab_dirty = get_from_memory::<u8>(hab_addr + 0x31);
            let ahab_dirty = get_from_memory::<u8>(animal_hab_addr + 0x31);
            let rng_after = get_from_memory::<u32>(base() + RVA_LCG_STATE);
            results.push((take_calls(), lock, hab_cur, hab_tot, hab_dirty, ahab_dirty, rng_after, env.game_mgr_snapshot()));
        }
        if results[0] != results[1] {
            failures.push(format!("complete({}) mismatch:\n  real={:?}\n  port={:?}", c.label, results[0].0, results[1].0));
            if results[0].1 != results[1].1 || results[0].2 != results[1].2 || results[0].3 != results[1].3
                || results[0].4 != results[1].4 || results[0].5 != results[1].5 || results[0].6 != results[1].6
            {
                failures.push(format!(
                    "complete({}) state mismatch: real=({}, {:x}, {:x}, {}, {}, {:x}) port=({}, {:x}, {:x}, {}, {}, {:x})",
                    c.label,
                    results[0].1, results[0].2, results[0].3, results[0].4, results[0].5, results[0].6,
                    results[1].1, results[1].2, results[1].3, results[1].4, results[1].5, results[1].6,
                ));
            }
            if results[0].7 != results[1].7 {
                let first_diff = results[0].7.iter().zip(results[1].7.iter()).enumerate().find(|(_, (a, b))| a != b);
                failures.push(format!("complete({}) game_mgr mismatch: first_diff={first_diff:?}", c.label));
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

// ============================================================================
// 5. ZTGOALCLEANDIRT_LIVE
// ============================================================================

pub fn run_ztgoalcleandirt_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALCLEANDIRT_LIVE";
    let mut failures = Vec::new();
    let env = TestEnv::new();

    let goal_vt = make_goal_vtable();
    let unit_vt = make_unit_vtable();

    let mut habitat = Box::new([0u32; HABITAT_WORDS]);
    let mut keeper = Box::new([0u32; UNIT_WORDS]);
    let mut dirt = Box::new([0u32; ENTITY_WORDS]);
    let mut goal = Box::new([0u32; GOAL_WORDS]);

    let keeper_name = b"KeeperSue\0";
    let dirt_name = b"PooPile\0";

    let hab_addr = habitat.as_ptr() as u32;
    let keeper_addr = keeper.as_ptr() as u32;
    let dirt_addr = dirt.as_ptr() as u32;
    let goal_addr = goal.as_ptr() as u32;
    let tile_11 = env.tile_addr(1, 1);
    let tile_22 = env.tile_addr(2, 2);

    // 1. checkDone
    for &(label, goal_tile) in &[("same_tile", tile_11), ("diff_tile", tile_22)] {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            keeper.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<i32>(keeper_addr + 0x114, 96);
            save_to_memory::<i32>(keeper_addr + 0x118, 96);
            save_to_memory::<i32>(keeper_addr + 0x11c, 16);
            goal.fill(0);
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|s| {
                s.goal_tile = goal_tile;
            });
            unsafe {
                if pole == "real" {
                    live_support::real_clean_check_done(goal_addr);
                } else {
                    CLEAN_DIRT_CHECK_DONE.hooked()(goal_addr as *const u32);
                }
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("checkDone({label}) mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // 2. complete
    {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            keeper.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(keeper_addr + 0x234, tile_11);
            goal.fill(0);
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|_| {});
            unsafe {
                if pole == "real" {
                    live_support::real_clean_complete(goal_addr);
                } else {
                    CLEAN_DIRT_COMPLETE.hooked()(goal_addr as *const u32);
                }
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("complete mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // 3. decide
    struct DecideCase {
        label: &'static str,
        initial_goal_tile: u32,
        has_dirt: bool,
        dirt_on_tile: bool,
        get_path_ok: bool,
        go_to_dest_sub_ok: bool,
    }
    let cases = [
        DecideCase { label: "has_goal_tile", initial_goal_tile: tile_11, has_dirt: true, dirt_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true },
        DecideCase { label: "no_dirt", initial_goal_tile: 0, has_dirt: false, dirt_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true },
        DecideCase { label: "dirt_no_tile", initial_goal_tile: 0, has_dirt: true, dirt_on_tile: false, get_path_ok: true, go_to_dest_sub_ok: true },
        DecideCase { label: "path_fail", initial_goal_tile: 0, has_dirt: true, dirt_on_tile: true, get_path_ok: false, go_to_dest_sub_ok: true },
        DecideCase { label: "ok", initial_goal_tile: 0, has_dirt: true, dirt_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: true },
        DecideCase { label: "move_fail_fallthrough", initial_goal_tile: 0, has_dirt: true, dirt_on_tile: true, get_path_ok: true, go_to_dest_sub_ok: false },
    ];

    for c in cases {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            habitat.fill(0);
            keeper.fill(0);
            dirt.fill(0);
            goal.fill(0);

            keeper[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(keeper_addr + 0x108, keeper_name.as_ptr() as u32);

            dirt[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(dirt_addr + 0x108, dirt_name.as_ptr() as u32);
            if c.dirt_on_tile {
                save_to_memory::<i32>(dirt_addr + 0x114, 96);
                save_to_memory::<i32>(dirt_addr + 0x118, 96);
                save_to_memory::<i32>(dirt_addr + 0x11c, 16);
            } else {
                save_to_memory::<i32>(dirt_addr + 0x114, -64);
                save_to_memory::<i32>(dirt_addr + 0x118, -64);
                save_to_memory::<i32>(dirt_addr + 0x11c, 0);
            }

            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;

            reset_state(|s| {
                s.goal_tile = c.initial_goal_tile;
                s.unit_habitat = hab_addr;
                s.habitat_nearest_dirt_pile = if c.has_dirt { dirt_addr } else { 0 };
                s.get_path_tile_ok = c.get_path_ok;
                s.go_to_dest_sub_ok = c.go_to_dest_sub_ok;
            });

            display_message_recorder::begin_capture();
            unsafe {
                if pole == "real" {
                    live_support::real_clean_decide(goal_addr);
                } else {
                    CLEAN_DIRT_DECIDE.hooked()(goal_addr as *const u32);
                }
            }
            let msgs = display_message_recorder::end_capture();
            results.push((take_calls(), msgs));
        }
        if results[0] != results[1] {
            failures.push(format!("decide({}) mismatch: real={:?} port={:?}", c.label, results[0], results[1]));
        }
    }

    finish_test(test_name, failures, failure_log)
}

// ============================================================================
// 6. ZTGOALCLEANINGDIRT_LIVE
// ============================================================================

pub fn run_ztgoalcleaningdirt_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALCLEANINGDIRT_LIVE";
    let mut failures = Vec::new();
    let env = TestEnv::new();

    let goal_vt = make_goal_vtable();
    let unit_vt = make_unit_vtable();

    let mut habitat = Box::new([0u32; HABITAT_WORDS]);
    let mut keeper = Box::new([0u32; UNIT_WORDS]);
    let mut dirt = Box::new([0u32; ENTITY_WORDS]);
    let mut goal = Box::new([0u32; GOAL_WORDS]);

    let hab_addr = habitat.as_ptr() as u32;
    let keeper_addr = keeper.as_ptr() as u32;
    let dirt_addr = dirt.as_ptr() as u32;
    let goal_addr = goal.as_ptr() as u32;
    let tile_11 = env.tile_addr(1, 1);

    let bs_clean = VanillaString::new("bClean");
    let bs_idle = VanillaString::new("bIdle");

    // 1. init
    for &(label, has_tile, has_ent, is_dirt) in &[
        ("no_tile", false, false, false),
        ("no_ent", true, false, false),
        ("not_dirt", true, true, false),
        ("valid_dirt", true, true, true),
    ] {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            keeper.fill(0);
            dirt.fill(0);
            goal.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            dirt[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(tile_11 + 0x10, if has_ent { dirt_addr } else { 0 });
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|s| {
                s.goal_tile = if has_tile { tile_11 } else { 0 };
                s.keeper_is_dirt_pile = is_dirt;
            });
            let ret = unsafe {
                if pole == "real" {
                    live_support::real_cleaning_init(goal_addr)
                } else {
                    CLEANING_DIRT_INIT.hooked()(goal_addr as *const u32)
                }
            };
            results.push((ret, take_calls()));
        }
        if results[0] != results[1] {
            failures.push(format!("init({label}) mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // 2. checkDone
    for &(label, is_clean) in &[("still_cleaning", true), ("finished_cleaning", false)] {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            keeper.fill(0);
            goal.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            set_bs_name(keeper_addr, Some(if is_clean { &bs_clean } else { &bs_idle }));
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|_| {});
            unsafe {
                if pole == "real" {
                    live_support::real_cleaning_check_done(goal_addr);
                } else {
                    CLEANING_DIRT_CHECK_DONE.hooked()(goal_addr as *const u32);
                }
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("checkDone({label}) mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    // 3. complete
    for &(label, has_dirt, has_hab) in &[
        ("no_dirt_no_hab", false, false),
        ("no_dirt_with_hab", false, true),
        ("valid_dirt_with_hab", true, true),
    ] {
        let mut results = Vec::new();
        for pole in ["real", "port"] {
            habitat.fill(0);
            keeper.fill(0);
            dirt.fill(0);
            goal.fill(0);
            keeper[0] = unit_vt.as_ptr() as u32;
            dirt[0] = unit_vt.as_ptr() as u32;
            save_to_memory::<u32>(tile_11 + 0x10, if has_dirt { dirt_addr } else { 0 });
            goal[0] = goal_vt.as_ptr() as u32;
            goal[goal_offsets::TYPED_UNIT as usize / 4] = keeper_addr;
            reset_state(|s| {
                s.goal_tile = tile_11;
                s.keeper_is_dirt_pile = has_dirt;
                s.unit_habitat = if has_hab { hab_addr } else { 0 };
            });
            unsafe {
                if pole == "real" {
                    live_support::real_cleaning_complete(goal_addr);
                } else {
                    CLEANING_DIRT_COMPLETE.hooked()(goal_addr as *const u32);
                }
            }
            results.push(take_calls());
        }
        if results[0] != results[1] {
            failures.push(format!("complete({label}) mismatch: real={:?} port={:?}", results[0], results[1]));
        }
    }

    finish_test(test_name, failures, failure_log)
}
