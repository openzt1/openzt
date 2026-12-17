//! Live reimplementation-comparison tests for `ztgoalkeeperfood.rs`
//! (`ZTGoalKeeperFood`, `ZTGoalPutFood`, `ZTGoalPuttingFood`).
//!
//! Each case runs the real vanilla body (`DETOUR.call`) and the Rust port (`.hooked()`) on identical freshly reset
//! standalone fixtures with recording vtables, fake map/habitat/world/game managers, and RAII test intercepts,
//! comparing return values, call logs, and memory state across all 16 entries.

use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use std::sync::{Mutex, MutexGuard};

use openzt_detour::{
    generated::{
        msvc_std_vectorbyte::VECTORBYTE,
        standalone::OPERATOR_NEW,
        ztfoodtype::{CREATE as ZTFOODTYPE_CREATE, GET_FOOD_TYPE as ZTFOODTYPE_GET_FOOD_TYPE},
        ztgoalkeeperfood::{
            COMPLETE as KEEPER_FOOD_COMPLETE, CONSTRUCTOR as KEEPER_FOOD_CONSTRUCTOR, DECIDE as KEEPER_FOOD_DECIDE,
            GET_TYPE as KEEPER_FOOD_GET_TYPE, INIT as KEEPER_FOOD_INIT,
        },
        ztgoalputfood::{COMPLETE as PUT_FOOD_COMPLETE, CONSTRUCTOR as PUT_FOOD_CONSTRUCTOR, DECIDE as PUT_FOOD_DECIDE},
        ztgoalputtingfood::{
            CHECK_DONE as PUTTING_FOOD_CHECK_DONE, COMPLETE as PUTTING_FOOD_COMPLETE,
            CONSTRUCTOR as PUTTING_FOOD_CONSTRUCTOR, GET_TYPE as PUTTING_FOOD_GET_TYPE, INIT as PUTTING_FOOD_INIT,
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
    ztfood::live_support::CHANGED_FOOD_VALUE_OVERRIDE,
    ztgoalkeeperfood::{
        goal_offsets, live_support, KEEPER_FOOD_DESTRUCTOR, KEEPER_FOOD_GOAL_SIZE, KEEPER_FOOD_GOAL_TYPE,
        KEEPER_FOOD_VTABLE_RVA, PUTTING_FOOD_DESTRUCTOR, PUTTING_FOOD_GOAL_SIZE, PUTTING_FOOD_GOAL_TYPE,
        PUTTING_FOOD_VTABLE_RVA, PUT_FOOD_DESTRUCTOR, PUT_FOOD_GOAL_SIZE, PUT_FOOD_VTABLE_RVA,
    },
    zthabitatmgr::intercept as habitat_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_LCG_STATE: u32 = 0x0023_8060;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTFOOD: u32 = 0x0023_86c0;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;

use openzt_detour::generated::ztui_general::FORMAT_DOUBLE_ARG as UI_FORMAT_DOUBLE_ARG;

const MAP_W: usize = 4;
const MAP_H: usize = 4;
const TILE_STRIDE: usize = 0x8c;

const UNIT_WORDS: usize = 0x400 / 4;
const TYPE_WORDS: usize = 0x400 / 4;
const HABITAT_WORDS: usize = 0x200 / 4;
const FOOD_WORDS: usize = 0x180 / 4;
const GOAL_WORDS: usize = 0x18 / 4;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

// ============================================================================
// Shared test state & recording stubs
// ============================================================================

#[derive(Default)]
struct State {
    calls: Vec<String>,
    /// `(entity_type_addr, tag_rva)` pairs that return `true` for `isCastClass`.
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    goal_target_entity: u32,
    goal_target_pos: [i32; 3],
    unit_habitat: u32,
    unit_is_swimming: bool,
    unit_in_tank: bool,
    animal_type_include_subhabs: bool,
    habitat_is_tank: bool,
    habitat_nearest_food: u32,
    habitat_smallest_food: u32,
    habitat_random_food: u32,
    habitat_random_clear_tile: u32,
    habitat_near_clear_tile: u32,
    habitat_food_to_leave: i32,
    feeding_path_ok: bool,
    go_to_dest_ok: bool,
    get_path_ok: bool,
    go_to_dest_sub_ok: bool,
    food_type_lookup: u32,
    food_create_result: u32,
    food_purchase_cost: f32,
    world_add_entity_ok: bool,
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

// ---- Recording vtable thunks ----------------------------------------------------------------------------------------

unsafe extern "thiscall" fn v_goal_reset_sub_pos(_this: u32, id: i32, pos: u32) {
    let x = get_from_memory::<i32>(pos);
    let y = get_from_memory::<i32>(pos + 4);
    let z = get_from_memory::<i32>(pos + 8);
    log(format!("goal::resetSub({id},[{x},{y},{z}])"));
}

unsafe extern "thiscall" fn v_goal_set_done(_this: u32, done: bool) {
    log(format!("goal::setDone({done})"));
}

unsafe extern "thiscall" fn v_goal_clear(_this: u32) {
    log("goal::clear()".to_string());
}

unsafe extern "thiscall" fn v_goal_get_tile(_this: u32) -> u32 {
    with_state(|s| s.goal_tile)
}

unsafe extern "thiscall" fn v_goal_get_target_pos(_this: u32, out: u32) -> u32 {
    let pos = with_state(|s| s.goal_target_pos);
    save_to_memory::<i32>(out, pos[0]);
    save_to_memory::<i32>(out + 4, pos[1]);
    save_to_memory::<i32>(out + 8, pos[2]);
    log(format!("goal::getGoalTargetPos([{}, {}, {}])", pos[0], pos[1], pos[2]));
    out
}

unsafe extern "thiscall" fn v_goal_get_target_entity(_this: u32) -> u32 {
    with_state(|s| s.goal_target_entity)
}

unsafe extern "thiscall" fn v_type_is_cast_class(this: u32, tag_ptr: u32) -> u32 {
    let tag_rva = tag_ptr.wrapping_sub(base());
    let matched = with_state(|s| s.cast_pairs.contains(&(this, tag_rva)));
    u32::from(matched)
}

unsafe extern "thiscall" fn v_type_get_purchase_cost(_this: u32) -> f32 {
    let cost = with_state(|s| s.food_purchase_cost);
    log(format!("foodType::getPurchaseCost()->{cost}"));
    cost
}

unsafe extern "thiscall" fn v_animal_type_include_subhabs(_this: u32) -> u32 {
    u32::from(with_state(|s| s.animal_type_include_subhabs))
}

unsafe extern "thiscall" fn v_unit_food_gone(_this: u32) {
    log("unit::foodGone_174()".to_string());
}

unsafe extern "thiscall" fn v_unit_is_swimming(_this: u32) -> u32 {
    u32::from(with_state(|s| s.unit_is_swimming))
}

unsafe extern "thiscall" fn v_unit_stop_or_face(_this: u32, a: u32, b: u32, c: u32) {
    log(format!("unit::stopOrFace_198({a},{b},{c})"));
}

unsafe extern "thiscall" fn v_unit_set_path_target(_this: u32, pos_ptr: u32) {
    let x = get_from_memory::<i32>(pos_ptr);
    let y = get_from_memory::<i32>(pos_ptr + 4);
    let z = get_from_memory::<i32>(pos_ptr + 8);
    log(format!("unit::setPathTarget_1a0([{x},{y},{z}])"));
}

unsafe extern "thiscall" fn v_unit_set_swim_mode(_this: u32, str_ptr: u32) {
    let bytes = vanilla_string::object_bytes(str_ptr);
    log(format!("unit::setSwimMode_1b0({})", String::from_utf8_lossy(&bytes)));
}

unsafe extern "thiscall" fn v_unit_get_habitat(_this: u32) -> u32 {
    with_state(|s| s.unit_habitat)
}

unsafe extern "thiscall" fn v_animal_on_start_feed(_this: u32) {
    log("animal::onStartFeed_258()".to_string());
}

unsafe extern "thiscall" fn v_keeper_in_tank(_this: u32) -> u32 {
    u32::from(with_state(|s| s.unit_in_tank))
}

unsafe extern "thiscall" fn v_keeper_set_goal_tile(_this: u32, tile: u32, flag: u32) {
    log(format!("keeper::setGoalTile_2d8({tile:#x},{flag})"));
}

unsafe extern "thiscall" fn v_keeper_set_food_pos(_this: u32, pos_ptr: u32) {
    let x = get_from_memory::<i32>(pos_ptr);
    let y = get_from_memory::<i32>(pos_ptr + 4);
    let z = get_from_memory::<i32>(pos_ptr + 8);
    log(format!("keeper::setFoodPos_2e0([{x},{y},{z}])"));
}

unsafe extern "thiscall" fn v_habitat_is_tank(_this: u32) -> u32 {
    u32::from(with_state(|s| s.habitat_is_tank))
}

unsafe extern "thiscall" fn v_world_add_entity(_this: u32, ent: u32) -> u32 {
    let ok = with_state(|s| s.world_add_entity_ok);
    log(format!("world::addEntity(non_null={})->{ok}", ent != 0));
    u32::from(ok)
}

unsafe extern "thiscall" fn v_food_scalar_dtor(_this: u32, flags: u32) {
    log(format!("food::~BFEntity({flags})"));
}

unsafe extern "thiscall" fn v_food_validate_position(_this: u32, flag: bool) {
    log(format!("food::validatePosition({flag})"));
}

// ---- Intercept hooks ------------------------------------------------------------------------------------------------

fn hook_habitat_call(entry: &str, args: &[u32]) -> Option<u32> {
    match entry {
        "getNearestKeeperFood" => {
            log(format!("habitat::getNearestKeeperFood(cat={},sub={})", args[2], args[3]));
            Some(with_state(|s| s.habitat_nearest_food))
        }
        "getSmallestKeeperFood" => {
            log(format!("habitat::getSmallestKeeperFood(cat={},sub={})", args[2], args[3]));
            Some(with_state(|s| s.habitat_smallest_food))
        }
        "getRandomKeeperFood" => {
            log(format!("habitat::getRandomKeeperFood(cat={},sub={})", args[2], args[3]));
            Some(with_state(|s| s.habitat_random_food))
        }
        "getRandomClearTile" => {
            log(format!("habitat::getRandomClearTile({},{})", args[1], args[2]));
            Some(with_state(|s| s.habitat_random_clear_tile))
        }
        "getNearClearTile" => {
            log(format!("habitat::getNearClearTile(non_null={},{})", args[1] != 0, args[2] != 0));
            Some(with_state(|s| s.habitat_near_clear_tile))
        }
        "getFoodToLeave" => {
            log(format!("habitat::getFoodToLeave(cat={},sub={})", args[1], args[2]));
            Some(with_state(|s| s.habitat_food_to_leave as u32))
        }
        "setDirtyCharacteristics" => {
            log("habitat::setDirtyCharacteristics()".to_string());
            Some(1)
        }
        _ => None,
    }
}

fn hook_get_feeding_path(_animal: u32, dest_ptr: u32, shortcut: u8) -> Option<bool> {
    let x = get_from_memory::<i32>(dest_ptr);
    let y = get_from_memory::<i32>(dest_ptr + 4);
    let z = get_from_memory::<i32>(dest_ptr + 8);
    let ok = with_state(|s| s.feeding_path_ok);
    log(format!("animal::getFeedingPath([{x},{y},{z}],{shortcut})->{ok}"));
    Some(ok)
}

fn hook_set_food(_animal: u32, food: u32) -> bool {
    log(format!("animal::setFood(non_null={})", food != 0));
    true
}

fn hook_f_eat(_animal: u32) -> Option<u32> {
    log("animal::fEat()".to_string());
    Some(0)
}

fn hook_go_to_dest(_unit: u32, name_ptr: u32, call_flag: u32, force: i8) -> Option<bool> {
    let bytes = vanilla_string::object_bytes(name_ptr);
    let ok = with_state(|s| s.go_to_dest_ok);
    log(format!("unit::goToDest({},{call_flag},{force})->{ok}", String::from_utf8_lossy(&bytes)));
    Some(ok)
}

fn hook_get_path(_unit: u32, pos_ptr: u32, flag: u32) -> Option<bool> {
    let x = get_from_memory::<i32>(pos_ptr);
    let y = get_from_memory::<i32>(pos_ptr + 4);
    let z = get_from_memory::<i32>(pos_ptr + 8);
    let ok = with_state(|s| s.get_path_ok);
    log(format!("unit::getPath([{x},{y},{z}],{flag})->{ok}"));
    Some(ok)
}

fn hook_go_to_dest_sub(_unit: u32, run: bool) -> Option<bool> {
    let ok = with_state(|s| s.go_to_dest_sub_ok);
    log(format!("unit::goToDestSub({run})->{ok}"));
    Some(ok)
}

fn hook_face_toward_tile(_unit: u32, tile: i32) -> bool {
    log(format!("unit::faceTowardTile({tile:#x})"));
    true
}

fn hook_set_bs_new(_entity: u32, begin: u32, end: u32, a: i8, b: i8, c: i32) -> Option<bool> {
    let bytes = vanilla_string::range_bytes(begin, end);
    log(format!("entity::setBSNew({},{a},{b},{c})", String::from_utf8_lossy(&bytes)));
    Some(true)
}

fn hook_changed_food_value(_food: u32) -> bool {
    log("food::changedFoodValue()".to_string());
    true
}

unsafe extern "cdecl" fn detour_get_food_type(cat: i32) -> *const u32 {
    let res = with_state(|s| s.food_type_lookup);
    log(format!("foodType::getFoodType({cat})->non_null={}", res != 0));
    res as *const u32
}

unsafe extern "cdecl" fn detour_food_create(cat: i32) -> *const u32 {
    let res = with_state(|s| s.food_create_result);
    log(format!("foodType::create({cat})->non_null={}", res != 0));
    res as *const u32
}

unsafe extern "thiscall" fn detour_add_invalid_tile(_staff: *const u32, tile: *const u32) -> u32 {
    log(format!("staff::addInvalidTile(non_null={})", !tile.is_null()));
    0
}

unsafe extern "cdecl" fn detour_format_double_arg(out: *const std::ffi::c_void, id: u32, a: *const i8, b: *const i8) -> *const std::ffi::c_void {
    let (out, a, b) = (out as *mut u32, a as u32, b as u32);
    log(format!("formatDoubleArg({id:#x},{a:#x},{b:#x})"));
    // Place an empty valid vanilla string so Drop/PoolAlloc is happy.
    let s = VanillaString::new("fmt");
    let words = s.release();
    save_to_memory::<u32>(out as u32, words[0]);
    save_to_memory::<u32>(out as u32 + 4, words[1]);
    save_to_memory::<u32>(out as u32 + 8, words[2]);
    out.cast_const().cast()
}

// ============================================================================
// RAII fixture & detour guards
// ============================================================================

struct TestEnv {
    _world_installed: GlobalOverride,
    _game_installed: GlobalOverride,
    _lcg_saved: u32,
    _d_get_food_type: GenericDetour<unsafe extern "cdecl" fn(i32) -> *const u32>,
    _d_food_create: GenericDetour<unsafe extern "cdecl" fn(i32) -> *const u32>,
    _d_add_invalid_tile: GenericDetour<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32>,
    _d_format_double: GenericDetour<unsafe extern "cdecl" fn(*const std::ffi::c_void, u32, *const i8, *const i8) -> *const std::ffi::c_void>,
    world_mgr: FakeObject<class::ZtWorldMgr>,
    world_vt: Box<[u32; 16]>,
    _tiles: Box<[u8; MAP_W * MAP_H * TILE_STRIDE]>,
    game_mgr: FakeObject<class::ZtGameMgr>,
}

impl TestEnv {
    fn new() -> Self {
        let mut world_vt = Box::new([0u32; 16]);
        world_vt[0x18 / 4] = v_world_add_entity as *const () as u32;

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

        let mut world_mgr = FakeObject::<class::ZtWorldMgr>::new();
        world_mgr[0] = world_vt.as_ptr() as u32;
        // Map embedded at world_mgr + 0x8: width at +0x2c, height at +0x30, tiles at +0x38.
        let wm_addr = world_mgr.as_ptr() as u32;
        save_to_memory::<u32>(wm_addr + 0x8 + 0x2c, MAP_W as u32);
        save_to_memory::<u32>(wm_addr + 0x8 + 0x30, MAP_H as u32);
        save_to_memory::<u32>(wm_addr + 0x8 + 0x38, tiles.as_ptr() as u32);

        let game_mgr = FakeObject::<class::ZtGameMgr>::new();

        let lcg_saved = get_from_memory::<u32>(base() + RVA_LCG_STATE);

        let world_installed = GlobalOverride::install(global::ZT_WORLD_MGR, &world_mgr);
        let game_installed = GlobalOverride::install(global::ZT_GAME_MGR, &game_mgr);

        *habitat_intercept::HABITAT_CALL.lock().unwrap() = Some(hook_habitat_call);
        *ztanimal_intercept::GET_FEEDING_PATH.lock().unwrap() = Some(hook_get_feeding_path);
        *ztanimal_intercept::SET_FOOD.lock().unwrap() = Some(hook_set_food);
        *ztanimal_intercept::F_EAT.lock().unwrap() = Some(hook_f_eat);
        bfunit_intercept::GO_TO_DEST.lock().unwrap().push(hook_go_to_dest);
        *bfunit_intercept::GET_PATH.lock().unwrap() = Some(hook_get_path);
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = Some(hook_go_to_dest_sub);
        *bfunit_intercept::FACE_TOWARD_TILE.lock().unwrap() = Some(hook_face_toward_tile);
        *set_bs_override::HOOK.lock().unwrap() = Some(hook_set_bs_new);
        *CHANGED_FOOD_VALUE_OVERRIDE.lock().unwrap() = Some(hook_changed_food_value);

        let d_get_food_type = unsafe {
            let d = GenericDetour::new(ZTFOODTYPE_GET_FOOD_TYPE.original(), detour_get_food_type).unwrap();
            d.enable().unwrap();
            d
        };
        let d_food_create = unsafe {
            let d = GenericDetour::new(ZTFOODTYPE_CREATE.original(), detour_food_create).unwrap();
            d.enable().unwrap();
            d
        };
        let d_add_invalid_tile = unsafe {
            let d = GenericDetour::new(ZTSTAFF_ADD_INVALID_TILE.original(), detour_add_invalid_tile).unwrap();
            d.enable().unwrap();
            d
        };
        let d_format_double = unsafe {
            let d = GenericDetour::new(UI_FORMAT_DOUBLE_ARG.original(), detour_format_double_arg).unwrap();
            d.enable().unwrap();
            d
        };

        Self {
            _world_installed: world_installed,
            _game_installed: game_installed,
            _lcg_saved: lcg_saved,
            _d_get_food_type: d_get_food_type,
            _d_food_create: d_food_create,
            _d_add_invalid_tile: d_add_invalid_tile,
            _d_format_double: d_format_double,
            world_mgr,
            world_vt,
            _tiles: tiles,
            game_mgr,
        }
    }

    fn reset_game_mgr(&mut self) {
        self.game_mgr.fill(0);
        // Give the zoo $10,000.0 so subtractCash is deterministic.
        save_to_memory::<f32>(self.game_mgr.as_ptr() as u32 + 0x10 + 0x04, 10000.0);
        save_to_memory::<f32>(self.game_mgr.as_ptr() as u32 + 0x0c, 10000.0);
    }

    fn world_mgr_addr(&self) -> u32 {
        self.world_mgr.as_ptr() as u32
    }

    fn game_mgr_addr(&self) -> u32 {
        self.game_mgr.as_ptr() as u32
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = unsafe { self._d_get_food_type.disable() };
        let _ = unsafe { self._d_food_create.disable() };
        let _ = unsafe { self._d_add_invalid_tile.disable() };
        let _ = unsafe { self._d_format_double.disable() };
        *CHANGED_FOOD_VALUE_OVERRIDE.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
        *bfunit_intercept::FACE_TOWARD_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_SUB.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH.lock().unwrap() = None;
        bfunit_intercept::GO_TO_DEST.lock().unwrap().retain(|&h| h as usize != hook_go_to_dest as *const () as usize);
        *ztanimal_intercept::F_EAT.lock().unwrap() = None;
        *ztanimal_intercept::SET_FOOD.lock().unwrap() = None;
        *ztanimal_intercept::GET_FEEDING_PATH.lock().unwrap() = None;
        *habitat_intercept::HABITAT_CALL.lock().unwrap() = None;
        save_to_memory::<u32>(base() + RVA_LCG_STATE, self._lcg_saved);
        *state() = None;
    }
}

struct VTables {
    goal: Box<[u32; 34]>,
    unit: FakeObject<class::AnyUnit>,
    entity_type: FakeObject<class::AnyEntityType>,
    habitat: FakeObject<class::ZtHabitat>,
    food: FakeObject<class::ZtFood>,
}

impl VTables {
    fn new() -> Self {
        let mut goal = Box::new([0u32; 34]);
        goal[(goal_slots::RESET_SUB_POS / 4) as usize] = v_goal_reset_sub_pos as *const () as u32;
        goal[(goal_slots::SET_DONE / 4) as usize] = v_goal_set_done as *const () as u32;
        goal[(goal_slots::CLEAR / 4) as usize] = v_goal_clear as *const () as u32;
        goal[(goal_slots::GET_GOAL_TILE / 4) as usize] = v_goal_get_tile as *const () as u32;
        goal[(goal_slots::GET_GOAL_TARGET_POS / 4) as usize] = v_goal_get_target_pos as *const () as u32;
        goal[(goal_slots::GET_TARGET_ENTITY / 4) as usize] = v_goal_get_target_entity as *const () as u32;

        let mut unit = FakeObject::<class::AnyUnit>::new();
        unit[0x174 / 4] = v_unit_food_gone as *const () as u32;
        unit[0x180 / 4] = v_unit_is_swimming as *const () as u32;
        unit[0x198 / 4] = v_unit_stop_or_face as *const () as u32;
        unit[0x1a0 / 4] = v_unit_set_path_target as *const () as u32;
        unit[0x1b0 / 4] = v_unit_set_swim_mode as *const () as u32;
        unit[0x24c / 4] = v_unit_get_habitat as *const () as u32;
        unit[0x258 / 4] = v_animal_on_start_feed as *const () as u32;
        unit[0x268 / 4] = v_keeper_in_tank as *const () as u32;
        unit[0x2d8 / 4] = v_keeper_set_goal_tile as *const () as u32;
        unit[0x2e0 / 4] = v_keeper_set_food_pos as *const () as u32;

        let mut entity_type = FakeObject::<class::AnyEntityType>::new();
        entity_type[0x1c / 4] = v_type_is_cast_class as *const () as u32;
        entity_type[0xa4 / 4] = v_type_get_purchase_cost as *const () as u32;
        entity_type[0xcc / 4] = v_animal_type_include_subhabs as *const () as u32;

        let mut habitat = FakeObject::<class::ZtHabitat>::new();
        habitat[0x20 / 4] = v_habitat_is_tank as *const () as u32;

        let mut food = FakeObject::<class::ZtFood>::new();
        food[0x18 / 4] = v_food_scalar_dtor as *const () as u32;
        food[0x84 / 4] = v_food_validate_position as *const () as u32;

        Self { goal, unit, entity_type, habitat, food }
    }
}

fn goal_words(addr: u32) -> Vec<u32> {
    (0..GOAL_WORDS as u32).map(|i| get_from_memory::<u32>(addr + i * 4)).collect()
}

// ============================================================================
// Test 1: ZTGOALKEEPERFOOD_DETOURS_ENABLED
// ============================================================================

pub fn run_ztgoalkeeperfood_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 16 {
        failures.push(format!("expected 16 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test("ZTGOALKEEPERFOOD_DETOURS_ENABLED", failures, failure_log)
}

// ============================================================================
// Test 2: ZTGOALKEEPERFOOD_LIFECYCLE_LIVE
// ============================================================================

pub fn run_ztgoalkeeperfood_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _env = TestEnv::new();
    let vt = VTables::new();

    let mut animal_type = FakeObject::<class::AnyEntityType>::new();
    animal_type[0] = vt.entity_type.as_ptr() as u32;
    let mut keeper_type = FakeObject::<class::AnyEntityType>::new();
    keeper_type[0] = vt.entity_type.as_ptr() as u32;
    let mut other_type = FakeObject::<class::AnyEntityType>::new();
    other_type[0] = vt.entity_type.as_ptr() as u32;

    let mut animal_unit = FakeObject::<class::AnyUnit>::new();
    animal_unit[0x128 / 4] = animal_type.as_ptr() as u32;
    let mut keeper_unit = FakeObject::<class::AnyUnit>::new();
    keeper_unit[0x128 / 4] = keeper_type.as_ptr() as u32;
    let mut other_unit = FakeObject::<class::AnyUnit>::new();
    other_unit[0x128 / 4] = other_type.as_ptr() as u32;

    reset_state(|s| {
        s.cast_pairs.push((animal_type.as_ptr() as u32, RVA_TAG_ZTANIMAL));
        s.cast_pairs.push((keeper_type.as_ptr() as u32, RVA_TAG_ZTKEEPER));
    });

    // Helper to compare construct + optional getType + destruct(0) + destruct(1).
    let mut check_class = |label: &str,
                           expected_vt_rva: u32,
                           expected_type: Option<i32>,
                           units: &[(&str, u32)],
                           goal_id: i32,
                           real_ctor: unsafe fn(u32, u32, i32) -> u32,
                           port_ctor: unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32,
                           real_dtor: unsafe fn(u32, u8) -> u32,
                           port_dtor: unsafe extern "thiscall" fn(*const u32, u8) -> *const u32,
                           real_gt: Option<unsafe fn(u32) -> i32>,
                           port_gt: Option<unsafe extern "thiscall" fn(*const u32) -> i32>| {
        for &(u_label, u_addr) in units {
            let mut r_buf = FakeObject::<class::AnyGoal>::new();
r_buf.fill(0xcccc_cccc);
            let mut p_buf = FakeObject::<class::AnyGoal>::new();
p_buf.fill(0xcccc_cccc);
            let r_addr = r_buf.as_mut_ptr() as u32;
            let p_addr = p_buf.as_mut_ptr() as u32;

            let r_ret = unsafe { real_ctor(r_addr, u_addr, goal_id) };
            let p_ret = unsafe { port_ctor(p_addr as *const u32, u_addr as *const u32, goal_id) } as u32;
            if r_ret != r_addr || p_ret != p_addr {
                failures.push(format!("{label}/{u_label} ctor return mismatch"));
            }
            if r_buf != p_buf {
                failures.push(format!("{label}/{u_label} ctor words mismatch: real={r_buf:#x?} port={p_buf:#x?}"));
            }
            if r_buf[0] != base() + expected_vt_rva {
                failures.push(format!("{label}/{u_label} unexpected vtable {:#x}", r_buf[0]));
            }

            if let (Some(rgt), Some(pgt), Some(exp)) = (real_gt, port_gt, expected_type) {
                let rv = unsafe { rgt(r_addr) };
                let pv = unsafe { pgt(p_addr as *const u32) };
                if rv != pv || rv != exp {
                    failures.push(format!("{label}/{u_label} getType mismatch: real={rv} port={pv} exp={exp}"));
                }
            }

            let rd = unsafe { real_dtor(r_addr, 0) };
            let pd = unsafe { port_dtor(p_addr as *const u32, 0) } as u32;
            if rd != r_addr || pd != p_addr {
                failures.push(format!("{label}/{u_label} dtor(0) return mismatch"));
            }
            if r_buf != p_buf || r_buf[0] != base() + BFGOAL_VTABLE_RVA {
                failures.push(format!("{label}/{u_label} dtor(0) state mismatch: real={r_buf:#x?} port={p_buf:#x?}"));
            }
        }

        // Scalar-deleting destructor (flags=1) on vanilla OPERATOR_NEW memory.
        let r_mem = unsafe { OPERATOR_NEW.original()(KEEPER_FOOD_GOAL_SIZE) } as u32;
        let p_mem = unsafe { OPERATOR_NEW.original()(KEEPER_FOOD_GOAL_SIZE) } as u32;
        let _ = unsafe { real_ctor(r_mem, 0, goal_id) };
        let _ = unsafe { port_ctor(p_mem as *const u32, std::ptr::null(), goal_id) };
        let rd1 = unsafe { real_dtor(r_mem, 1) };
        let pd1 = unsafe { port_dtor(p_mem as *const u32, 1) } as u32;
        if rd1 != r_mem || pd1 != p_mem {
            failures.push(format!("{label} dtor(1) return mismatch"));
        }
    };

    check_class(
        "KeeperFood",
        KEEPER_FOOD_VTABLE_RVA,
        Some(KEEPER_FOOD_GOAL_TYPE),
        &[("null", 0), ("other", other_unit.as_ptr() as u32), ("animal", animal_unit.as_ptr() as u32)],
        KEEPER_FOOD_GOAL_TYPE,
        live_support::real_keeper_food_construct,
        unsafe { KEEPER_FOOD_CONSTRUCTOR.hooked() },
        live_support::real_keeper_food_destruct,
        unsafe { KEEPER_FOOD_DESTRUCTOR.hooked() },
        Some(live_support::real_keeper_food_get_type),
        Some(unsafe { KEEPER_FOOD_GET_TYPE.hooked() }),
    );

    check_class(
        "PutFood",
        PUT_FOOD_VTABLE_RVA,
        None,
        &[("null", 0), ("other", other_unit.as_ptr() as u32), ("keeper", keeper_unit.as_ptr() as u32)],
        1,
        live_support::real_put_food_construct,
        unsafe { PUT_FOOD_CONSTRUCTOR.hooked() },
        live_support::real_put_food_destruct,
        unsafe { PUT_FOOD_DESTRUCTOR.hooked() },
        None,
        None,
    );

    check_class(
        "PuttingFood",
        PUTTING_FOOD_VTABLE_RVA,
        Some(PUTTING_FOOD_GOAL_TYPE),
        &[("null", 0), ("other", other_unit.as_ptr() as u32), ("keeper", keeper_unit.as_ptr() as u32)],
        PUTTING_FOOD_GOAL_TYPE,
        live_support::real_putting_food_construct,
        unsafe { PUTTING_FOOD_CONSTRUCTOR.hooked() },
        live_support::real_putting_food_destruct,
        unsafe { PUTTING_FOOD_DESTRUCTOR.hooked() },
        Some(live_support::real_putting_food_get_type),
        Some(unsafe { PUTTING_FOOD_GET_TYPE.hooked() }),
    );

    let _ = (PUT_FOOD_GOAL_SIZE, PUTTING_FOOD_GOAL_SIZE, goal_words);
    finish_test("ZTGOALKEEPERFOOD_LIFECYCLE_LIVE", failures, failure_log)
}

// ============================================================================
// Test 3: ZTGOALKEEPERFOOD_LIVE (init, decide, complete)
// ============================================================================

pub fn run_ztgoalkeeperfood_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _env = TestEnv::new();
    let vt = VTables::new();

    // Find LCG seeds that hit each of the 3 branches in ZTGoalKeeperFood::decide:
    // - nearest:  (r1 & 3) != 0
    // - smallest: (r1 & 3) == 0 && (r2 & 3) != 0
    // - random:   (r1 & 3) == 0 && (r2 & 3) == 0
    let lcg_step = |s: u32| -> (u32, u32) {
        let next = s.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        (next, (next >> 16) & 0x7fff)
    };
    let mut seed_nearest = None;
    let mut seed_smallest = None;
    let mut seed_random = None;
    for s in 0u32..10000 {
        let (s1, r1) = lcg_step(s);
        let (_, r2) = lcg_step(s1);
        if (r1 & 3) != 0 && seed_nearest.is_none() {
            seed_nearest = Some(s);
        } else if (r1 & 3) == 0 && (r2 & 3) != 0 && seed_smallest.is_none() {
            seed_smallest = Some(s);
        } else if (r1 & 3) == 0 && (r2 & 3) == 0 && seed_random.is_none() {
            seed_random = Some(s);
        }
        if seed_nearest.is_some() && seed_smallest.is_some() && seed_random.is_some() {
            break;
        }
    }
    let (seed_nearest, seed_smallest, seed_random) = (seed_nearest.unwrap(), seed_smallest.unwrap(), seed_random.unwrap());

    // ---- init(): swimming false & true ------------------------------------------------------------------------------
    for &swimming in &[false, true] {
        let run_one = |use_port: bool| -> (bool, Vec<String>, FakeObject<class::AnyUnit>) {
            let mut animal = FakeObject::<class::AnyUnit>::new();
            animal[0] = vt.unit.as_ptr() as u32;
            save_to_memory::<u8>(animal.as_ptr() as u32 + 0x24c, 1);
            save_to_memory::<u8>(animal.as_ptr() as u32 + 0x3a4, 1);
            save_to_memory::<u32>(animal.as_ptr() as u32 + 0x22c, 0xdead_beef);
            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = animal.as_ptr() as u32;
            reset_state(|s| {
                s.unit_is_swimming = swimming;
            });
            let ret = if use_port {
                unsafe { KEEPER_FOOD_INIT.hooked()(goal.as_ptr()) }
            } else {
                unsafe { live_support::real_keeper_food_init(goal.as_ptr() as u32) }
            };
            let calls = with_state(|s| std::mem::take(&mut s.calls));
            (ret, calls, animal)
        };
        let (rr, rc, ra) = run_one(false);
        let (pr, pc, pa) = run_one(true);
        if rr != pr || rc != pc || ra != pa {
            failures.push(format!("KeeperFood::init(swim={swimming}) mismatch: ret=({rr},{pr}) calls=({rc:?},{pc:?})"));
        }
        if swimming && !rc.iter().any(|c| c == "unit::setSwimMode_1b0(level)") {
            failures.push(format!("KeeperFood::init(swim=true) missing setSwimMode(level): {rc:?}"));
        }
    }

    // ---- decide(): all branches -------------------------------------------------------------------------------------
    struct DecideCase {
        name: &'static str,
        goal_tile: u32,
        has_habitat: bool,
        seed: u32,
        include_subhabs: bool,
        has_food: bool,
        move_state: i32,
        feeding_path_ok: bool,
        go_to_dest_ok: bool,
        must_contain: &'static str,
    }
    let decide_cases = [
        DecideCase {
            name: "already_has_tile",
            goal_tile: 0x1000,
            has_habitat: true,
            seed: seed_nearest,
            include_subhabs: false,
            has_food: true,
            move_state: 0,
            feeding_path_ok: true,
            go_to_dest_ok: true,
            must_contain: "",
        },
        DecideCase {
            name: "no_habitat",
            goal_tile: 0,
            has_habitat: false,
            seed: seed_nearest,
            include_subhabs: false,
            has_food: true,
            move_state: 0,
            feeding_path_ok: true,
            go_to_dest_ok: true,
            must_contain: "",
        },
        DecideCase {
            name: "nearest_success_land",
            goal_tile: 0,
            has_habitat: true,
            seed: seed_nearest,
            include_subhabs: false,
            has_food: true,
            move_state: 1,
            feeding_path_ok: true,
            go_to_dest_ok: true,
            must_contain: "habitat::getNearestKeeperFood(cat=2,sub=0)",
        },
        DecideCase {
            name: "smallest_success_swim",
            goal_tile: 0,
            has_habitat: true,
            seed: seed_smallest,
            include_subhabs: true,
            has_food: true,
            move_state: 3,
            feeding_path_ok: true,
            go_to_dest_ok: true,
            must_contain: "habitat::getSmallestKeeperFood(cat=2,sub=1)",
        },
        DecideCase {
            name: "random_no_food",
            goal_tile: 0,
            has_habitat: true,
            seed: seed_random,
            include_subhabs: false,
            has_food: false,
            move_state: 0,
            feeding_path_ok: true,
            go_to_dest_ok: true,
            must_contain: "habitat::getRandomKeeperFood(cat=2,sub=0)",
        },
        DecideCase {
            name: "path_fail",
            goal_tile: 0,
            has_habitat: true,
            seed: seed_nearest,
            include_subhabs: false,
            has_food: true,
            move_state: 0,
            feeding_path_ok: false,
            go_to_dest_ok: true,
            must_contain: "goal::clear()",
        },
        DecideCase {
            name: "go_to_dest_fail",
            goal_tile: 0,
            has_habitat: true,
            seed: seed_nearest,
            include_subhabs: false,
            has_food: true,
            move_state: 0,
            feeding_path_ok: true,
            go_to_dest_ok: false,
            must_contain: "goal::clear()",
        },
    ];

    for c in &decide_cases {
        let run_one = |use_port: bool| -> (Vec<String>, u32, u8) {
            let mut animal_type = [0u32; TYPE_WORDS];
            animal_type[0] = vt.entity_type.as_ptr() as u32;
            animal_type[0x3c8 / 4] = 2; // food category = 2

            let mut animal = FakeObject::<class::AnyUnit>::new();
            animal[0] = vt.unit.as_ptr() as u32;
            animal[0x114 / 4] = 64;
            animal[0x118 / 4] = 64;
            animal[0x128 / 4] = animal_type.as_ptr() as u32;
            animal[0x1bc / 4] = c.move_state as u32;
            save_to_memory::<u8>(animal.as_ptr() as u32 + 0x39f, 1);

            let mut food = [0u32; FOOD_WORDS];
            food[0x114 / 4] = 128;
            food[0x118 / 4] = 128;
            food[0x11c / 4] = 16;

            let mut habitat = FakeObject::<class::AnyHabitat>::new();
            habitat[0] = vt.habitat.as_ptr() as u32;

            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = animal.as_ptr() as u32;

            save_to_memory::<u32>(base() + RVA_LCG_STATE, c.seed);
            let food_ptr = if c.has_food { food.as_ptr() as u32 } else { 0 };
            reset_state(|s| {
                s.cast_pairs.push((animal_type.as_ptr() as u32, RVA_TAG_ZTANIMAL));
                s.goal_tile = c.goal_tile;
                s.unit_habitat = if c.has_habitat { habitat.as_ptr() as u32 } else { 0 };
                s.animal_type_include_subhabs = c.include_subhabs;
                s.habitat_nearest_food = food_ptr;
                s.habitat_smallest_food = food_ptr;
                s.habitat_random_food = food_ptr;
                s.feeding_path_ok = c.feeding_path_ok;
                s.go_to_dest_ok = c.go_to_dest_ok;
            });

            if use_port {
                unsafe { KEEPER_FOOD_DECIDE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_keeper_food_decide(goal.as_ptr() as u32) };
            }
            let calls = with_state(|s| std::mem::take(&mut s.calls));
            let lcg_after = get_from_memory::<u32>(base() + RVA_LCG_STATE);
            let seeking = get_from_memory::<u8>(animal.as_ptr() as u32 + 0x39f);
            (calls, lcg_after, seeking)
        };

        let (rc, rl, rs) = run_one(false);
        let (pc, pl, ps) = run_one(true);
        if rc != pc || rl != pl || rs != ps {
            failures.push(format!("KeeperFood::decide/{} mismatch: calls=({rc:?},{pc:?}) lcg=({rl:#x},{pl:#x}) seeking=({rs},{ps})", c.name));
        }
        if !c.must_contain.is_empty() && !rc.iter().any(|x| x == c.must_contain) {
            failures.push(format!("KeeperFood::decide/{} missing expected call {}: {rc:?}", c.name, c.must_contain));
        }
    }

    // ---- complete(): all branches -----------------------------------------------------------------------------------
    struct CompleteCase {
        name: &'static str,
        suppress: u8,
        has_ref: bool,
        has_ent: bool,
        is_food: bool,
        units: u32,
        swimming: bool,
        must_contain: &'static str,
    }
    let complete_cases = [
        CompleteCase { name: "suppressed", suppress: 1, has_ref: true, has_ent: true, is_food: true, units: 5, swimming: false, must_contain: "" },
        CompleteCase { name: "null_ref", suppress: 0, has_ref: false, has_ent: false, is_food: false, units: 0, swimming: false, must_contain: "unit::foodGone_174()" },
        CompleteCase { name: "null_ent", suppress: 0, has_ref: true, has_ent: false, is_food: false, units: 0, swimming: false, must_contain: "unit::foodGone_174()" },
        CompleteCase { name: "not_food", suppress: 0, has_ref: true, has_ent: true, is_food: false, units: 5, swimming: false, must_contain: "unit::foodGone_174()" },
        CompleteCase { name: "empty_food", suppress: 0, has_ref: true, has_ent: true, is_food: true, units: 0, swimming: false, must_contain: "unit::foodGone_174()" },
        CompleteCase { name: "eat_land", suppress: 0, has_ref: true, has_ent: true, is_food: true, units: 3, swimming: false, must_contain: "unit::stopOrFace_198(0,0,1)" },
        CompleteCase { name: "eat_swim", suppress: 0, has_ref: true, has_ent: true, is_food: true, units: 3, swimming: true, must_contain: "animal::fEat()" },
    ];

    for c in &complete_cases {
        let run_one = |use_port: bool| -> Vec<String> {
            let mut food_type = [0u32; TYPE_WORDS];
            food_type[0] = vt.entity_type.as_ptr() as u32;
            let mut food = [0u32; FOOD_WORDS];
            food[0x128 / 4] = food_type.as_ptr() as u32;
            food[0x154 / 4] = c.units;
            let mut food_ref = [0u32; 8];
            food_ref[0x10 / 4] = if c.has_ent { food.as_ptr() as u32 } else { 0 };

            let mut animal = FakeObject::<class::AnyUnit>::new();
            animal[0] = vt.unit.as_ptr() as u32;
            save_to_memory::<u8>(animal.as_ptr() as u32 + 0x3a9, c.suppress);
            animal[0x38c / 4] = if c.has_ref { food_ref.as_ptr() as u32 } else { 0 };

            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = animal.as_ptr() as u32;

            reset_state(|s| {
                if c.is_food {
                    s.cast_pairs.push((food_type.as_ptr() as u32, RVA_TAG_ZTFOOD));
                }
                s.unit_is_swimming = c.swimming;
            });

            if use_port {
                unsafe { KEEPER_FOOD_COMPLETE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_keeper_food_complete(goal.as_ptr() as u32) };
            }
            with_state(|s| std::mem::take(&mut s.calls))
        };

        let rc = run_one(false);
        let pc = run_one(true);
        if rc != pc {
            failures.push(format!("KeeperFood::complete/{} mismatch: real={rc:?} port={pc:?}", c.name));
        }
        if !c.must_contain.is_empty() && !rc.iter().any(|x| x == c.must_contain) {
            failures.push(format!("KeeperFood::complete/{} missing {}: {rc:?}", c.name, c.must_contain));
        }
    }

    finish_test("ZTGOALKEEPERFOOD_LIVE", failures, failure_log)
}

// ============================================================================
// Test 4: ZTGOALPUTFOOD_LIVE (decide, complete)
// ============================================================================

pub fn run_ztgoalputfood_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let _env = TestEnv::new();
    let vt = VTables::new();

    // ---- decide() ---------------------------------------------------------------------------------------------------
    struct PutDecideCase {
        name: &'static str,
        goal_tile: u32,
        target_is_animal: bool,
        has_food_type: bool,
        is_tank: bool,
        tank_depth: i32,
        food_depth: i32,
        has_clear_tile: bool,
        get_path_ok: bool,
        go_to_dest_sub_ok: bool,
        invalid_tile_count: usize,
        must_contain: &'static str,
    }
    let cases = [
        PutDecideCase {
            name: "already_has_tile",
            goal_tile: 0x1000,
            target_is_animal: true,
            has_food_type: true,
            is_tank: false,
            tank_depth: 0,
            food_depth: 0,
            has_clear_tile: true,
            get_path_ok: true,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 0,
            must_contain: "",
        },
        PutDecideCase {
            name: "target_not_animal",
            goal_tile: 0,
            target_is_animal: false,
            has_food_type: true,
            is_tank: false,
            tank_depth: 0,
            food_depth: 0,
            has_clear_tile: true,
            get_path_ok: true,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 0,
            must_contain: "keeper::setGoalTile_2d8(0x0,1)",
        },
        PutDecideCase {
            name: "no_food_type",
            goal_tile: 0,
            target_is_animal: true,
            has_food_type: false,
            is_tank: false,
            tank_depth: 0,
            food_depth: 0,
            has_clear_tile: true,
            get_path_ok: true,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 0,
            must_contain: "goal::clear()",
        },
        PutDecideCase {
            name: "land_no_clear_tile",
            goal_tile: 0,
            target_is_animal: true,
            has_food_type: true,
            is_tank: false,
            tank_depth: 0,
            food_depth: 0,
            has_clear_tile: false,
            get_path_ok: true,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 0,
            must_contain: "habitat::getNearClearTile(non_null=true,true)",
        },
        PutDecideCase {
            name: "land_success",
            goal_tile: 0,
            target_is_animal: true,
            has_food_type: true,
            is_tank: false,
            tank_depth: 0,
            food_depth: 0,
            has_clear_tile: true,
            get_path_ok: true,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 0,
            must_contain: "keeper::setFoodPos_2e0([128,192,16])",
        },
        PutDecideCase {
            name: "tank_success_with_depth_rand",
            goal_tile: 0,
            target_is_animal: true,
            has_food_type: true,
            is_tank: true,
            tank_depth: 8,
            food_depth: 2,
            has_clear_tile: true,
            get_path_ok: true,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 0,
            must_contain: "habitat::getRandomClearTile(0,0)",
        },
        PutDecideCase {
            name: "tank_success_no_depth_rand",
            goal_tile: 0,
            target_is_animal: true,
            has_food_type: true,
            is_tank: true,
            tank_depth: 2,
            food_depth: 5,
            has_clear_tile: true,
            get_path_ok: true,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 0,
            must_contain: "keeper::setFoodPos_2e0([128,192,16])",
        },
        PutDecideCase {
            name: "path_fail_below_overflow",
            goal_tile: 0,
            target_is_animal: true,
            has_food_type: true,
            is_tank: true,
            tank_depth: 4,
            food_depth: 1,
            has_clear_tile: true,
            get_path_ok: false,
            go_to_dest_sub_ok: true,
            invalid_tile_count: 19,
            must_contain: "staff::addInvalidTile(non_null=true)",
        },
        PutDecideCase {
            name: "go_to_dest_sub_fail_overflow_msg",
            goal_tile: 0,
            target_is_animal: true,
            has_food_type: true,
            is_tank: false,
            tank_depth: 0,
            food_depth: 0,
            has_clear_tile: true,
            get_path_ok: true,
            go_to_dest_sub_ok: false,
            invalid_tile_count: 20,
            must_contain: "formatDoubleArg(0x2afc,0xaaaa,0xbbbb)",
        },
    ];

    for c in &cases {
        let run_one = |use_port: bool| -> (Vec<String>, u32, u32, Vec<u32>, usize) {
            let mut animal_type = [0u32; TYPE_WORDS];
            animal_type[0] = vt.entity_type.as_ptr() as u32;
            let mut target_animal = FakeObject::<class::AnyUnit>::new();
            target_animal[0x108 / 4] = 0xbbbb;
            target_animal[0x124 / 4] = 777;
            target_animal[0x128 / 4] = animal_type.as_ptr() as u32;

            let mut food_type = [0u32; TYPE_WORDS];
            food_type[0x68 / 4] = c.food_depth as u32;

            let mut habitat = FakeObject::<class::AnyHabitat>::new();
            habitat[0] = vt.habitat.as_ptr() as u32;
            habitat[0x188 / 4] = c.tank_depth as u32;

            let mut clear_tile = [0u8; TILE_STRIDE];
            let ct_addr = clear_tile.as_mut_ptr() as u32;
            save_to_memory::<i32>(ct_addr + 0x34, 128);
            save_to_memory::<i32>(ct_addr + 0x38, 192);
            save_to_memory::<i32>(ct_addr + 0x3c, 16);

            // Empty sentinel node for unit+0x154 target list (self-linked: next = prev = self).
            let mut sentinel = [0u32; 5];
            let sent_addr = sentinel.as_mut_ptr() as u32;
            save_to_memory::<u32>(sent_addr, sent_addr);
            save_to_memory::<u32>(sent_addr + 4, sent_addr);

            let mut invalid_buf = vec![0x1111u32; c.invalid_tile_count.max(1)];
            let inv_begin = invalid_buf.as_mut_ptr() as u32;
            let inv_end = inv_begin + (c.invalid_tile_count as u32) * 4;

            let mut keeper = FakeObject::<class::AnyUnit>::new();
            keeper[0] = vt.unit.as_ptr() as u32;
            keeper[0x108 / 4] = 0xaaaa;
            keeper[0x154 / 4] = sent_addr;
            keeper[0x27c / 4] = inv_begin;
            keeper[0x280 / 4] = inv_end;
            keeper[0x284 / 4] = inv_end;
            keeper[0x2a4 / 4] = 3;

            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = keeper.as_ptr() as u32;

            save_to_memory::<u32>(base() + RVA_LCG_STATE, 0x1234_5678);
            display_message_recorder::begin_capture();
            reset_state(|s| {
                if c.target_is_animal {
                    s.cast_pairs.push((animal_type.as_ptr() as u32, RVA_TAG_ZTANIMAL));
                }
                s.goal_tile = c.goal_tile;
                s.goal_target_entity = target_animal.as_ptr() as u32;
                s.unit_habitat = habitat.as_ptr() as u32;
                s.habitat_is_tank = c.is_tank;
                s.habitat_random_clear_tile = if c.has_clear_tile { ct_addr } else { 0 };
                s.habitat_near_clear_tile = if c.has_clear_tile { ct_addr } else { 0 };
                s.food_type_lookup = if c.has_food_type { food_type.as_ptr() as u32 } else { 0 };
                s.get_path_ok = c.get_path_ok;
                s.go_to_dest_sub_ok = c.go_to_dest_sub_ok;
            });

            if use_port {
                unsafe { PUT_FOOD_DECIDE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_put_food_decide(goal.as_ptr() as u32) };
            }

            let calls = with_state(|s| std::mem::take(&mut s.calls));
            let lcg_after = get_from_memory::<u32>(base() + RVA_LCG_STATE);
            let inv_len_after = (keeper[0x280 / 4].wrapping_sub(keeper[0x27c / 4])) / 4;
            // Read pushed unreachable target ids at keeper+0x270..0x274.
            let unreach_b = keeper[0x270 / 4];
            let unreach_e = keeper[0x274 / 4];
            let mut unreach = Vec::new();
            if unreach_b != 0 && unreach_e > unreach_b {
                let count = (unreach_e - unreach_b) / 4;
                for i in 0..count {
                    unreach.push(get_from_memory::<u32>(unreach_b + i * 4));
                }
            }
            let msgs = display_message_recorder::end_capture().len();
            (calls, lcg_after, inv_len_after, unreach, msgs)
        };

        let (rc, rl, ri, ru, rm) = run_one(false);
        let (pc, pl, pi, pu, pm) = run_one(true);
        if rc != pc || rl != pl || ri != pi || ru != pu || rm != pm {
            failures.push(format!(
                "PutFood::decide/{} mismatch: calls=({rc:?},{pc:?}) lcg=({rl:#x},{pl:#x}) inv=({ri},{pi}) unreach=({ru:?},{pu:?}) msgs=({rm},{pm})",
                c.name
            ));
        }
        if !c.must_contain.is_empty() && !rc.iter().any(|x| x == c.must_contain) {
            failures.push(format!("PutFood::decide/{} missing {}: {rc:?}", c.name, c.must_contain));
        }
    }

    // ---- complete() -------------------------------------------------------------------------------------------------
    for &(label, has_hab, food_amount, must) in &[
        ("no_habitat", false, 5, "goal::clear()"),
        ("zero_food", true, 0, "goal::clear()"),
        ("has_food", true, 4, "goal::resetSub(2,[10,20,30])"),
    ] {
        let run_one = |use_port: bool| -> (Vec<String>, i32) {
            let habitat = FakeObject::<class::AnyHabitat>::new();
            let mut keeper = FakeObject::<class::AnyUnit>::new();
            keeper[0] = vt.unit.as_ptr() as u32;
            keeper[0x2a4 / 4] = 2;
            keeper[0x238 / 4] = 10;
            keeper[0x23c / 4] = 20;
            keeper[0x240 / 4] = 30;

            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = keeper.as_ptr() as u32;

            reset_state(|s| {
                s.unit_habitat = if has_hab { habitat.as_ptr() as u32 } else { 0 };
                s.habitat_food_to_leave = food_amount;
            });

            if use_port {
                unsafe { PUT_FOOD_COMPLETE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_put_food_complete(goal.as_ptr() as u32) };
            }
            (with_state(|s| std::mem::take(&mut s.calls)), keeper[0x294 / 4] as i32)
        };

        let (rc, ra) = run_one(false);
        let (pc, pa) = run_one(true);
        if rc != pc || ra != pa {
            failures.push(format!("PutFood::complete/{label} mismatch: calls=({rc:?},{pc:?}) amount=({ra},{pa})"));
        }
        if !rc.iter().any(|x| x == must) {
            failures.push(format!("PutFood::complete/{label} missing {must}: {rc:?}"));
        }
    }

    finish_test("ZTGOALPUTFOOD_LIVE", failures, failure_log)
}

// ============================================================================
// Test 5: ZTGOALPUTTINGFOOD_LIVE (init, checkDone, complete)
// ============================================================================

pub fn run_ztgoalputtingfood_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let mut env = TestEnv::new();
    let vt = VTables::new();

    // ---- init() -----------------------------------------------------------------------------------------------------
    for &(label, in_tank, food_cat, expected_bs) in &[
        ("tank", true, 0, "entity::setBSNew(bFeedTank,0,1,2)"),
        ("carnivore", false, 1, "entity::setBSNew(bFeedCarn,0,1,2)"),
        ("herbivore", false, 2, "entity::setBSNew(bFeedHerb,0,1,2)"),
    ] {
        let run_one = |use_port: bool| -> (bool, Vec<String>) {
            let mut keeper = FakeObject::<class::AnyUnit>::new();
            keeper[0] = vt.unit.as_ptr() as u32;
            keeper[0x2a4 / 4] = food_cat;
            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = keeper.as_ptr() as u32;

            reset_state(|s| {
                s.goal_tile = 0x4444;
                s.unit_in_tank = in_tank;
            });

            let ret = if use_port {
                unsafe { PUTTING_FOOD_INIT.hooked()(goal.as_ptr()) }
            } else {
                unsafe { live_support::real_putting_food_init(goal.as_ptr() as u32) }
            };
            (ret, with_state(|s| std::mem::take(&mut s.calls)))
        };

        let (rr, rc) = run_one(false);
        let (pr, pc) = run_one(true);
        if rr != pr || rc != pc {
            failures.push(format!("PuttingFood::init/{label} mismatch: ret=({rr},{pr}) calls=({rc:?},{pc:?})"));
        }
        if !rc.iter().any(|x| x == expected_bs) {
            failures.push(format!("PuttingFood::init/{label} missing {expected_bs}: {rc:?}"));
        }
    }

    // ---- checkDone() ------------------------------------------------------------------------------------------------
    for &(bs_name, expect_done) in &[
        ("bFeedHerb", false),
        ("bFeedCarn", false),
        ("bFeedTank", false),
        ("bIdle", true),
        ("", true),
    ] {
        let run_one = |use_port: bool| -> Vec<String> {
            let s = VanillaString::new(bs_name);
            let words = s.words();
            let mut keeper = FakeObject::<class::AnyUnit>::new();
            keeper[0x54 / 4] = words[0];
            keeper[0x58 / 4] = words[1];
            keeper[0x5c / 4] = words[2];
            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = keeper.as_ptr() as u32;

            reset_state(|_| {});
            if use_port {
                unsafe { PUTTING_FOOD_CHECK_DONE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_putting_food_check_done(goal.as_ptr() as u32) };
            }
            drop(s);
            with_state(|st| std::mem::take(&mut st.calls))
        };

        let rc = run_one(false);
        let pc = run_one(true);
        if rc != pc {
            failures.push(format!("PuttingFood::checkDone({bs_name:?}) mismatch: real={rc:?} port={pc:?}"));
        }
        let saw_done = rc.iter().any(|x| x == "goal::setDone(true)");
        if saw_done != expect_done {
            failures.push(format!("PuttingFood::checkDone({bs_name:?}) expect_done={expect_done}, got calls={rc:?}"));
        }
    }

    // ---- complete() -------------------------------------------------------------------------------------------------
    struct PuttingCompleteCase {
        name: &'static str,
        food_to_leave: i32,
        create_food: bool,
        is_tank: bool,
        add_entity_ok: bool,
        must_contain: &'static str,
    }
    let complete_cases = [
        PuttingCompleteCase { name: "zero_amount", food_to_leave: 0, create_food: true, is_tank: false, add_entity_ok: true, must_contain: "goal::clear()" },
        PuttingCompleteCase { name: "create_null", food_to_leave: 3, create_food: false, is_tank: false, add_entity_ok: true, must_contain: "foodType::create(2)->non_null=false" },
        PuttingCompleteCase { name: "add_entity_fail", food_to_leave: 3, create_food: true, is_tank: false, add_entity_ok: false, must_contain: "food::~BFEntity(1)" },
        PuttingCompleteCase { name: "land_success", food_to_leave: 3, create_food: true, is_tank: false, add_entity_ok: true, must_contain: "food::validatePosition(true)" },
        PuttingCompleteCase { name: "tank_success", food_to_leave: 3, create_food: true, is_tank: true, add_entity_ok: true, must_contain: "habitat::setDirtyCharacteristics()" },
    ];

    for c in &complete_cases {
        let mut run_one = |use_port: bool| -> (Vec<String>, u32, u32, u8, [i32; 3], f32, f32, f32) {
            env.reset_game_mgr();
            let _ = (env.world_mgr_addr(), env.game_mgr_addr());

            let mut keeper_type = [0u32; TYPE_WORDS];
            keeper_type[0x200 / 4] = 25; // food units

            let mut food_type = [0u32; TYPE_WORDS];
            food_type[0] = vt.entity_type.as_ptr() as u32;

            let mut food = [0u32; FOOD_WORDS];
            food[0] = vt.food.as_ptr() as u32;
            food[0x128 / 4] = food_type.as_ptr() as u32;
            save_to_memory::<u8>(food.as_ptr() as u32 + 0x140, 1); // snapToGround = true initially

            let mut habitat = FakeObject::<class::AnyHabitat>::new();
            habitat[0] = vt.habitat.as_ptr() as u32;
            save_to_memory::<f32>(habitat.as_ptr() as u32 + 0x108, 100.0);
            save_to_memory::<f32>(habitat.as_ptr() as u32 + 0x110, 500.0);

            let mut keeper = FakeObject::<class::AnyUnit>::new();
            keeper[0] = vt.unit.as_ptr() as u32;
            keeper[0x128 / 4] = keeper_type.as_ptr() as u32;
            keeper[0x2a4 / 4] = 2;

            let mut goal = FakeObject::<class::AnyGoal>::new();
            goal[0] = vt.goal.as_ptr() as u32;
            goal[(goal_offsets::TYPED_UNIT / 4) as usize] = keeper.as_ptr() as u32;

            save_to_memory::<u32>(base() + RVA_LCG_STATE, 0x0042_0001);
            reset_state(|s| {
                s.unit_habitat = habitat.as_ptr() as u32;
                s.habitat_is_tank = c.is_tank;
                s.habitat_food_to_leave = c.food_to_leave;
                s.food_create_result = if c.create_food { food.as_ptr() as u32 } else { 0 };
                s.food_purchase_cost = 42.5;
                s.world_add_entity_ok = c.add_entity_ok;
                s.goal_target_pos = [96, 160, 24];
            });

            if use_port {
                unsafe { PUTTING_FOOD_COMPLETE.hooked()(goal.as_ptr()) };
            } else {
                unsafe { live_support::real_putting_food_complete(goal.as_ptr() as u32) };
            }

            let calls = with_state(|s| std::mem::take(&mut s.calls));
            let rot = food[0x12c / 4];
            let units = food[0x154 / 4];
            let snap = get_from_memory::<u8>(food.as_ptr() as u32 + 0x140);
            let pos = [food[0x114 / 4] as i32, food[0x118 / 4] as i32, food[0x11c / 4] as i32];
            let cur_up = get_from_memory::<f32>(habitat.as_ptr() as u32 + 0x108);
            let tot_up = get_from_memory::<f32>(habitat.as_ptr() as u32 + 0x110);
            let cash = get_from_memory::<f32>(env.game_mgr_addr() + 0x0c);
            (calls, rot, units, snap, pos, cur_up, tot_up, cash)
        };

        let r = run_one(false);
        let p = run_one(true);
        if r != p {
            failures.push(format!("PuttingFood::complete/{} mismatch: real={r:?} port={p:?}", c.name));
        }
        if !r.0.iter().any(|x| x == c.must_contain) {
            failures.push(format!("PuttingFood::complete/{} missing {}: {:?}", c.name, c.must_contain, r.0));
        }
    }

    let _ = VECTORBYTE;
    finish_test("ZTGOALPUTTINGFOOD_LIVE", failures, failure_log)
}
