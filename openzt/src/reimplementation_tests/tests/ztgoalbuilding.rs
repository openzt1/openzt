//! Live reimplementation-comparison tests for `ztgoalbuilding.rs` (`ZTGoalBuilding`, `ZTGoalBuildingDo`,
//! `ZTGoalBuildingEnter`, `ZTGoalBuildingExit`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`BuildingGoal::*`) against
//! identical standalone fixtures with recording vtables (for goal and unit virtual calls) and compares return values,
//! call logs, RNG state, and memory state.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::Mutex;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    globals::get_module_base,
    reimplementation_tests::harness::{finish_test, write_success_line},
    util::{get_from_memory, save_to_memory},
    ztaimgr::{TargetList, VanillaPool},
    ztgoalbuilding::{goal_offsets, live_support, BuildingGoal, BuildingGoalClass, GOAL_SIZE},
};

const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
const RVA_GAME_RNG: u32 = 0x0023_8060;
const RVA_MAX_PATH_COST: u32 = 0x0023_5494;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;

const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x300 / 4;
const TYPE_VTABLE_SLOTS: usize = 16;

const ENTITY_MIXER: u32 = 0x74;
const ENTITY_POS: u32 = 0x114;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_TIME_STAMP: u32 = 0x138;
const UNIT_STEEP_CLIMB_LIMIT: u32 = 0x150;
const UNIT_TARGET_LIST: u32 = 0x154;
const UNIT_BUILDING_EXIT_FLAG: u32 = 0x210;
const UNIT_TARGET_SUBPOS: u32 = 0x214;
const UNIT_SHOW_TIMER: u32 = 0x230;
const UNIT_TARGET_TILE: u32 = 0x244;
const UNIT_BUILDING_SLOT: u32 = 0x24d;

const BTYPE_DURATION: u32 = 0x174;
const BTYPE_USER_STAYS_OUTSIDE: u32 = 0x194;
const BTYPE_WAIT_FOR_EVENT: u32 = 0x19a;
const BTYPE_HIDE_USER: u32 = 0x1a6;
const BTYPE_NO_ENTER_WALK: u32 = 0x1a7;
const BTYPE_NO_EXIT_WALK: u32 = 0x1a8;

const TILE_BUILDING_PRIMARY: u32 = 0x10;
const TILE_GRID_X: u32 = 0x34;
const TILE_GRID_Y: u32 = 0x38;
const TILE_GRID_Z: u32 = 0x3c;
const TILE_SIZE: usize = 0x8c;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: BuildingGoal) -> Vec<u32> {
    (0..GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Recording fake vtables -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    goal_tile: u32,
    reached_target: bool,
    check_building_ret: u32,
    check_building_found: u8,
    move_cost: i32,
    has_special_enter_bs: bool,
    can_swim: bool,
    unit_cast_tags: Vec<u32>,
    building_cast_tags: Vec<u32>,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    goal_tile: 0,
    reached_target: false,
    check_building_ret: 0,
    check_building_found: 0,
    move_cost: 0,
    has_special_enter_bs: false,
    can_swim: false,
    unit_cast_tags: Vec::new(),
    building_cast_tags: Vec::new(),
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

unsafe extern "thiscall" fn fake_goal_set_target_pos(_this: u32, pos: u32) {
    let x: i32 = get_from_memory(pos);
    let y: i32 = get_from_memory(pos + 4);
    let z: i32 = get_from_memory(pos + 8);
    FAKE.lock().unwrap().calls.push(format!("goal.setGoalTargetPos({x},{y},{z})"));
}

unsafe extern "thiscall" fn fake_goal_set_target_grid_pos(_this: u32, pos: u32) {
    let x: i32 = get_from_memory(pos);
    let y: i32 = get_from_memory(pos + 4);
    let z: i32 = get_from_memory(pos + 8);
    FAKE.lock().unwrap().calls.push(format!("goal.setGoalTargetGridPos({x},{y},{z})"));
}

unsafe extern "thiscall" fn fake_goal_get_tile(_this: u32) -> u32 {
    let tile = FAKE.lock().unwrap().goal_tile;
    FAKE.lock().unwrap().calls.push(format!("goal.getGoalTile()->{}", u32::from(tile != 0)));
    tile
}

unsafe extern "thiscall" fn fake_goal_reached_target(_this: u32) -> u32 {
    let reached = FAKE.lock().unwrap().reached_target;
    FAKE.lock().unwrap().calls.push(format!("goal.reachedTarget()->{reached}"));
    u32::from(reached)
}

unsafe extern "thiscall" fn fake_unit_can_swim(_this: u32) -> u32 {
    let v = FAKE.lock().unwrap().can_swim;
    FAKE.lock().unwrap().calls.push(format!("unit.canSwim()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_unit_set_visible(_this: u32, vis: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setVisible({vis})"));
}

unsafe extern "thiscall" fn fake_unit_on_enter_water(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.onEnterWater()".to_string());
}

unsafe extern "thiscall" fn fake_unit_get_move_cost(_this: u32, _tile: u32, dir: i32) -> i32 {
    let c = FAKE.lock().unwrap().move_cost;
    FAKE.lock().unwrap().calls.push(format!("unit.getMoveCost(dir={dir})->{c}"));
    c
}

unsafe extern "thiscall" fn fake_unit_clear_goal(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.clearGoal()".to_string());
}

unsafe extern "thiscall" fn fake_unit_clear_goal_flag(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.clearGoalFlag({flag})"));
}

unsafe extern "thiscall" fn fake_unit_has_special_enter_bs(_this: u32) -> u32 {
    let v = FAKE.lock().unwrap().has_special_enter_bs;
    FAKE.lock().unwrap().calls.push(format!("unit.hasSpecialEnterBS()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_unit_set_entering(_this: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setEntering({flag})"));
}

unsafe extern "thiscall" fn fake_unit_animate_in_building(_this: u32, building: u32) {
    FAKE.lock().unwrap().calls.push(format!("unit.animateInBuilding(nonnull={})", building != 0));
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

unsafe extern "thiscall" fn fake_unit_on_building_done(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.onBuildingDone()".to_string());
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

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x2c / 4] = fake_goal_reset as *const () as usize as u32;
    vt[0x48 / 4] = fake_goal_set_done as *const () as usize as u32;
    vt[0x4c / 4] = fake_goal_set_tile as *const () as usize as u32;
    vt[0x50 / 4] = fake_goal_set_target_pos as *const () as usize as u32;
    vt[0x54 / 4] = fake_goal_set_target_grid_pos as *const () as usize as u32;
    vt[0x6c / 4] = fake_goal_get_tile as *const () as usize as u32;
    vt[0x84 / 4] = fake_goal_reached_target as *const () as usize as u32;
    vt
}

fn make_unit_vtable() -> Box<[u32; UNIT_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; UNIT_VTABLE_SLOTS]);
    vt[0xbc / 4] = fake_unit_can_swim as *const () as usize as u32;
    vt[0xcc / 4] = fake_unit_set_visible as *const () as usize as u32;
    vt[0x138 / 4] = fake_unit_on_enter_water as *const () as usize as u32;
    vt[0x160 / 4] = fake_unit_get_move_cost as *const () as usize as u32;
    vt[0x174 / 4] = fake_unit_clear_goal as *const () as usize as u32;
    vt[0x178 / 4] = fake_unit_clear_goal_flag as *const () as usize as u32;
    vt[0x264 / 4] = fake_unit_has_special_enter_bs as *const () as usize as u32;
    vt[0x274 / 4] = fake_unit_set_entering as *const () as usize as u32;
    vt[0x2b4 / 4] = fake_unit_animate_in_building as *const () as usize as u32;
    vt[0x2e8 / 4] = fake_unit_check_building as *const () as usize as u32;
    vt[0x2ec / 4] = fake_unit_on_building_done as *const () as usize as u32;
    vt
}

fn make_type_vtable(is_cast_fn: usize) -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = is_cast_fn as u32;
    vt
}

struct Fixture {
    goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    unit_vt: Box<[u32; UNIT_VTABLE_SLOTS]>,
    unit_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    building_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    unit_type: FakeObject<class::AnyEntityType>,
    building_type: FakeObject<class::AnyEntityType>,
    unit: FakeObject<class::AnyUnit>,
    building: FakeObject<class::ZtBuilding>,
    tile: FakeObject<class::BfTile>,
    target_list_sentinel: Box<[u32; 3]>,
    goal: BuildingGoal,
}

impl Fixture {
    fn new(class: BuildingGoalClass) -> Self {
        let goal_vt = make_goal_vtable();
        let unit_vt = make_unit_vtable();
        let unit_type_vt = make_type_vtable(fake_unit_type_is_cast_class as *const () as usize);
        let building_type_vt = make_type_vtable(fake_building_type_is_cast_class as *const () as usize);

        let mut unit_type = FakeObject::<class::AnyEntityType>::new();
        unit_type[0] = unit_type_vt.as_ptr() as u32;

        let mut building_type = FakeObject::<class::AnyEntityType>::new();
        building_type[0] = building_type_vt.as_ptr() as u32;

        let mut target_list_sentinel = Box::new([0u32; 3]);
        let sentinel_addr = target_list_sentinel.as_mut_ptr() as u32;
        target_list_sentinel[0] = sentinel_addr;
        target_list_sentinel[1] = sentinel_addr;

        let mut unit = FakeObject::<class::AnyUnit>::new();
        let unit_addr = unit.as_mut_ptr() as u32;
        save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
        save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);
        save_to_memory(unit_addr + UNIT_TARGET_LIST, sentinel_addr);
        save_to_memory(unit_addr + UNIT_BUILDING_SLOT, 0xffu8);

        let mut building = FakeObject::<class::ZtBuilding>::new();
        let building_addr = building.as_mut_ptr() as u32;
        save_to_memory(building_addr + ENTITY_TYPE, building_type.as_ptr() as u32);
        save_to_memory(building_addr + ENTITY_ID, 777i32);

        let mut tile = FakeObject::<class::BfTile>::new();
        let tile_addr = tile.as_mut_ptr() as u32;
        save_to_memory(tile_addr + TILE_GRID_X, 5i32);
        save_to_memory(tile_addr + TILE_GRID_Y, 6i32);
        save_to_memory(tile_addr + TILE_GRID_Z, 0i32);
        // Put building in quadrant 0 (x in 0..32, y in 0..32)
        save_to_memory(tile_addr + 4, building_addr);
        save_to_memory(unit_addr + UNIT_TARGET_TILE, tile_addr);
        save_to_memory(unit_addr + UNIT_TARGET_SUBPOS, 10i32);
        save_to_memory(unit_addr + UNIT_TARGET_SUBPOS + 4, 10i32);
        save_to_memory(unit_addr + UNIT_TARGET_SUBPOS + 8, 0i32);

        let goal = live_support::allocate_raw();
        save_to_memory(goal.0, goal_vt.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, unit_addr);
        save_to_memory(goal.0 + goal_offsets::COG_GOAL, unit_addr + 0x15c);
        save_to_memory(goal.0 + goal_offsets::ID, class.goal_type());
        save_to_memory(goal.0 + goal_offsets::ABORTED, 0u8);
        save_to_memory(goal.0 + goal_offsets::ZT_UNIT, unit_addr);

        Self {
            goal_vt,
            unit_vt,
            unit_type_vt,
            building_type_vt,
            unit_type,
            building_type,
            unit,
            building,
            tile,
            target_list_sentinel,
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
        unsafe { TargetList::of_unit(self.unit_addr()).clear(&mut VanillaPool) };
        live_support::free_raw(self.goal);
    }
}

/// Finds an RNG seed `s` whose next step `(next >> 16) & 0x7fff` has `roll % 15 == 0` (when `hit == true`) or `!= 0`.
fn find_rng_seed(hit: bool) -> u32 {
    for seed in 1u32..1000 {
        let next = seed.wrapping_mul(0x0003_43fd).wrapping_add(0x0026_9ec3);
        let roll = (next >> 16) & 0x7fff;
        if (roll % 15 == 0) == hit {
            return seed;
        }
    }
    1
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

/// `ZTGOALBUILDING_DETOURS_ENABLED`: every detour of the four Stage 5 goal classes reports enabled.
pub(crate) fn run_ztgoalbuilding_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDING_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, vec![format!("detours not enabled: {disabled:?}")], failure_log)
    }
}

/// `ZTGOALBUILDING_LIFECYCLE_LIVE`: constructors, `getType`, and destructors match vanilla byte-for-byte.
pub(crate) fn run_ztgoalbuilding_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDING_LIFECYCLE_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let unit_type_vt = make_type_vtable(fake_unit_type_is_cast_class as *const () as usize);
    let mut unit_type = FakeObject::<class::AnyEntityType>::new();
    unit_type[0] = unit_type_vt.as_ptr() as u32;
    let mut unit = FakeObject::<class::ZtAnimal>::new();
    let unit_addr = unit.as_mut_ptr() as u32;
    save_to_memory(unit_addr + ENTITY_TYPE, unit_type.as_ptr() as u32);

    for class in BuildingGoalClass::ALL {
        for (label, u, is_zt_unit) in [("zt_unit", unit_addr, true), ("non_zt_unit", unit_addr, false), ("null", 0, false)] {
            {
                let mut g = reset_fake();
                if is_zt_unit {
                    g.unit_cast_tags.push(RVA_TAG_ZTUNIT);
                }
            }
            let real = live_support::build_real(class, u, class.goal_type());
            let port = live_support::build_port(class, u, class.goal_type());
            if goal_words(real) != goal_words(port) {
                failures.push(format!("{class:?} ctor ({label}): real {:x?}, port {:x?}", goal_words(real), goal_words(port)));
            }
            let expected_zt = if is_zt_unit { u } else { 0 };
            if get_from_memory::<u32>(port.0 + goal_offsets::ZT_UNIT) != expected_zt {
                failures.push(format!("{class:?} ctor ({label}): zt_unit mismatch"));
            }

            let real_type = live_support::real_get_type(class, real);
            let port_type = class.goal_type();
            if real_type != port_type {
                failures.push(format!("{class:?} getType: real {real_type:#x}, port {port_type:#x}"));
            }

            let real_ret = live_support::real_destruct(class, real, 0);
            let port_ret = live_support::hooked_destruct(class, port, 0);
            if real_ret != real.0 || port_ret != port.0 {
                failures.push(format!("{class:?} dtor(0) return: real {real_ret:#x} (want {:#x}), port {port_ret:#x} (want {:#x})", real.0, port.0));
            }
            if goal_words(real) != goal_words(port) {
                failures.push(format!("{class:?} dtor(0) state: real {:x?}, port {:x?}", goal_words(real), goal_words(port)));
            }
            if get_from_memory::<u32>(port.0) != base() + BFGOAL_VTABLE_RVA {
                failures.push(format!("{class:?} dtor(0) did not restore BFGoal vtable"));
            }
            live_support::free_raw(real);
            // Delete port through hooked scalar-deleting destructor (flags = 1).
            let del_ret = live_support::hooked_destruct(class, port, 1);
            if del_ret != port.0 {
                failures.push(format!("{class:?} dtor(1) return: {del_ret:#x} != {:#x}", port.0));
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `ZTGOALBUILDING_AND_DO_LIVE`: `ZTGoalBuilding::complete` and `ZTGoalBuildingDo::{checkDone, decide, complete}`.
pub(crate) fn run_ztgoalbuilding_and_do_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDING_AND_DO_LIVE";
    let mut failures: Vec<String> = Vec::new();

    // 1. ZTGoalBuilding::complete
    for (label, has_building, found) in [("no_building", false, 0u8), ("found", true, 1u8), ("not_found_non_guest", true, 0u8)] {
        let real_fx = Fixture::new(BuildingGoalClass::Building);
        let port_fx = Fixture::new(BuildingGoalClass::Building);
        save_to_memory(real_fx.unit_addr() + UNIT_SHOW_TIMER, 0x1234_5678u32);
        save_to_memory(port_fx.unit_addr() + UNIT_SHOW_TIMER, 0x1234_5678u32);

        {
            let mut g = reset_fake();
            g.unit_cast_tags.push(RVA_TAG_ZTUNIT);
            g.check_building_ret = if has_building { real_fx.building_addr() } else { 0 };
            g.check_building_found = found;
        }
        live_support::real_building_complete(real_fx.goal);
        let real_calls = take_calls();

        {
            let mut g = reset_fake();
            g.unit_cast_tags.push(RVA_TAG_ZTUNIT);
            g.check_building_ret = if has_building { port_fx.building_addr() } else { 0 };
            g.check_building_found = found;
        }
        port_fx.goal.building_complete();
        let port_calls = take_calls();

        if real_calls != port_calls {
            failures.push(format!("Building::complete ({label}) calls: real {real_calls:?}, port {port_calls:?}"));
        }
        let real_timer: u32 = get_from_memory(real_fx.unit_addr() + UNIT_SHOW_TIMER);
        let port_timer: u32 = get_from_memory(port_fx.unit_addr() + UNIT_SHOW_TIMER);
        if real_timer != port_timer {
            failures.push(format!("Building::complete ({label}) timer: real {real_timer:#x}, port {port_timer:#x}"));
        }
        if has_building && found != 0 && port_timer != get_from_memory::<u32>(base() + RVA_SHOW_DEFAULT) {
            failures.push(format!("Building::complete ({label}) did not write RVA_SHOW_DEFAULT"));
        }
    }

    // 2. ZTGoalBuildingDo::checkDone & decide
    let aimgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
    if aimgr != 0 {
        let clock: i32 = get_from_memory(aimgr + 0xec);
        let cases: [(&str, bool, i32, i32, u8, u8, u8); 6] = [
            ("no_building", false, 0, 10, 0, 1, 0),
            ("not_elapsed", true, clock - 5, 10, 0, 1, 0),
            ("animate_user", true, clock - 20, 10, 0, 0, 0),
            ("wait_for_event", true, clock - 20, 10, 0, 1, 1),
            ("done_hide_user", true, clock - 20, 10, 0, 1, 0),
            ("done_stays_outside", true, clock - 20, 10, 1, 0, 0),
        ];
        for (label, is_bldg, stamp, duration, stays_out, hide_user, wait_ev) in cases {
            let real_fx = Fixture::new(BuildingGoalClass::Do);
            let port_fx = Fixture::new(BuildingGoalClass::Do);
            for fx in [&real_fx, &port_fx] {
                save_to_memory(fx.unit_addr() + ENTITY_TIME_STAMP, stamp);
                save_to_memory(fx.building_type_addr() + BTYPE_DURATION, duration);
                save_to_memory(fx.building_type_addr() + BTYPE_USER_STAYS_OUTSIDE, stays_out);
                save_to_memory(fx.building_type_addr() + BTYPE_HIDE_USER, hide_user);
                save_to_memory(fx.building_type_addr() + BTYPE_WAIT_FOR_EVENT, wait_ev);
            }

            {
                let mut g = reset_fake();
                if is_bldg {
                    g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
                }
            }
            live_support::real_do_check_done(real_fx.goal);
            let real_calls = take_calls();

            {
                let mut g = reset_fake();
                if is_bldg {
                    g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
                }
            }
            port_fx.goal.do_check_done();
            let port_calls = take_calls();

            if real_calls != port_calls {
                failures.push(format!("Do::checkDone ({label}) calls: real {real_calls:?}, port {port_calls:?}"));
            }
        }
    }

    // 3. ZTGoalBuildingDo::decide (no side effects, just verify both run cleanly)
    {
        let real_fx = Fixture::new(BuildingGoalClass::Do);
        let port_fx = Fixture::new(BuildingGoalClass::Do);
        {
            let mut g = reset_fake();
            g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
        }
        live_support::real_do_decide(real_fx.goal);
        let real_calls = take_calls();
        {
            let mut g = reset_fake();
            g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
        }
        port_fx.goal.do_decide();
        let port_calls = take_calls();
        if real_calls != port_calls {
            failures.push(format!("Do::decide calls: real {real_calls:?}, port {port_calls:?}"));
        }
    }

    // 4. ZTGoalBuildingDo::complete
    for (label, has_bldg, stays_out, no_exit_walk) in [
        ("no_building", false, 0u8, 0u8),
        ("normal_reset", true, 1u8, 0u8),
        ("clear_mixer_and_reset", true, 0u8, 1u8),
    ] {
        let real_fx = Fixture::new(BuildingGoalClass::Do);
        let port_fx = Fixture::new(BuildingGoalClass::Do);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.building_type_addr() + BTYPE_USER_STAYS_OUTSIDE, stays_out);
            save_to_memory(fx.building_type_addr() + BTYPE_NO_EXIT_WALK, no_exit_walk);
            // Zeroed mixer at unit + 0x74 is safe for GXMixer::clearAll (empty head pointers).
            for w in 0..8u32 {
                save_to_memory(fx.unit_addr() + ENTITY_MIXER + w * 4, 0u32);
            }
        }

        {
            let mut g = reset_fake();
            g.check_building_ret = if has_bldg { real_fx.building_addr() } else { 0 };
        }
        live_support::real_do_complete(real_fx.goal);
        let real_calls = take_calls();

        {
            let mut g = reset_fake();
            g.check_building_ret = if has_bldg { port_fx.building_addr() } else { 0 };
        }
        port_fx.goal.do_complete();
        let port_calls = take_calls();

        if real_calls != port_calls {
            failures.push(format!("Do::complete ({label}) calls: real {real_calls:?}, port {port_calls:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `ZTGOALBUILDING_ENTER_LIVE`: `ZTGoalBuildingEnter::{init, checkDone, decide, complete}`.
pub(crate) fn run_ztgoalbuilding_enter_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDING_ENTER_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let rng_addr = base() + RVA_GAME_RNG;
    let saved_rng: u32 = get_from_memory(rng_addr);

    // 1. init
    {
        let real_fx = Fixture::new(BuildingGoalClass::Enter);
        let port_fx = Fixture::new(BuildingGoalClass::Enter);
        drop(reset_fake());
        let r_ret = live_support::real_enter_init(real_fx.goal);
        let r_calls = take_calls();
        drop(reset_fake());
        let p_ret = port_fx.goal.enter_init();
        let p_calls = take_calls();
        if r_ret != p_ret || !p_ret || r_calls != p_calls {
            failures.push(format!("Enter::init: real ({r_ret}, {r_calls:?}), port ({p_ret}, {p_calls:?})"));
        }
    }

    // 2. checkDone (all RNG + building + reachedTarget combinations)
    let seed_hit = find_rng_seed(true);
    let seed_miss = find_rng_seed(false);
    for (label, seed, has_bldg, reached) in [
        ("miss_not_reached", seed_miss, false, false),
        ("miss_reached", seed_miss, false, true),
        ("hit_no_bldg", seed_hit, false, true),
        ("hit_bldg_not_reached", seed_hit, true, false),
        ("hit_bldg_reached", seed_hit, true, true),
    ] {
        let real_fx = Fixture::new(BuildingGoalClass::Enter);
        let port_fx = Fixture::new(BuildingGoalClass::Enter);

        save_to_memory(rng_addr, seed);
        {
            let mut g = reset_fake();
            g.check_building_ret = if has_bldg { real_fx.building_addr() } else { 0 };
            g.reached_target = reached;
        }
        live_support::real_enter_check_done(real_fx.goal);
        let r_calls = take_calls();
        let r_rng: u32 = get_from_memory(rng_addr);

        save_to_memory(rng_addr, seed);
        {
            let mut g = reset_fake();
            g.check_building_ret = if has_bldg { port_fx.building_addr() } else { 0 };
            g.reached_target = reached;
        }
        port_fx.goal.enter_check_done();
        let p_calls = take_calls();
        let p_rng: u32 = get_from_memory(rng_addr);

        if r_calls != p_calls || r_rng != p_rng {
            failures.push(format!("Enter::checkDone ({label}): real ({r_rng:#x}, {r_calls:?}), port ({p_rng:#x}, {p_calls:?})"));
        }
    }

    // 3. decide (early return, no building, hide_user/no_enter_walk shortcut, impassable cost)
    for (label, has_goal_tile, is_bldg, hide_user, no_enter_walk) in [
        ("already_has_tile", true, true, 0u8, 0u8),
        ("no_building", false, false, 0u8, 0u8),
        ("hide_user_shortcut", false, true, 1u8, 0u8),
        ("no_enter_walk_shortcut", false, true, 0u8, 1u8),
    ] {
        let real_fx = Fixture::new(BuildingGoalClass::Enter);
        let port_fx = Fixture::new(BuildingGoalClass::Enter);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.unit_addr() + ENTITY_POS, 128i32);
            save_to_memory(fx.unit_addr() + ENTITY_POS + 4, 256i32);
            save_to_memory(fx.unit_addr() + ENTITY_POS + 8, 0i32);
            save_to_memory(fx.building_type_addr() + BTYPE_HIDE_USER, hide_user);
            save_to_memory(fx.building_type_addr() + BTYPE_NO_ENTER_WALK, no_enter_walk);
        }

        {
            let mut g = reset_fake();
            g.goal_tile = if has_goal_tile { real_fx.tile_addr() } else { 0 };
            if is_bldg {
                g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
            }
        }
        live_support::real_enter_decide(real_fx.goal);
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.goal_tile = if has_goal_tile { port_fx.tile_addr() } else { 0 };
            if is_bldg {
                g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
            }
        }
        port_fx.goal.enter_decide();
        let p_calls = take_calls();

        if r_calls != p_calls {
            failures.push(format!("Enter::decide ({label}): real {r_calls:?}, port {p_calls:?}"));
        }
    }

    // 4. complete (no building, found=0, found=1 with animate_user=true + TargetList clear)
    for (label, has_bldg, found) in [("no_building", false, 0u8), ("not_found", true, 0u8), ("found_animate", true, 1u8)] {
        let real_fx = Fixture::new(BuildingGoalClass::Enter);
        let port_fx = Fixture::new(BuildingGoalClass::Enter);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.building_type_addr() + BTYPE_USER_STAYS_OUTSIDE, 0u8);
            save_to_memory(fx.building_type_addr() + BTYPE_HIDE_USER, 0u8);
            unsafe {
                let list = TargetList::of_unit(fx.unit_addr());
                list.push_back(&mut VanillaPool, [1, 2, 0]);
                list.push_back(&mut VanillaPool, [3, 4, 0]);
            }
        }

        {
            let mut g = reset_fake();
            g.check_building_ret = if has_bldg { real_fx.building_addr() } else { 0 };
            g.check_building_found = found;
        }
        live_support::real_enter_complete(real_fx.goal);
        let r_calls = take_calls();
        let r_len = TargetList::of_unit(real_fx.unit_addr()).len();

        {
            let mut g = reset_fake();
            g.check_building_ret = if has_bldg { port_fx.building_addr() } else { 0 };
            g.check_building_found = found;
        }
        port_fx.goal.enter_complete();
        let p_calls = take_calls();
        let p_len = TargetList::of_unit(port_fx.unit_addr()).len();

        if r_calls != p_calls || r_len != p_len {
            failures.push(format!("Enter::complete ({label}): real (len={r_len}, {r_calls:?}), port (len={p_len}, {p_calls:?})"));
        }
        if has_bldg && found != 0 && p_len != 0 {
            failures.push(format!("Enter::complete ({label}) did not clear TargetList"));
        }
    }

    save_to_memory(rng_addr, saved_rng);
    finish_test(test_name, failures, failure_log)
}

/// `ZTGOALBUILDING_EXIT_LIVE`: `ZTGoalBuildingExit::{checkDone, decide, complete}`.
pub(crate) fn run_ztgoalbuilding_exit_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALBUILDING_EXIT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let rng_addr = base() + RVA_GAME_RNG;
    let saved_rng: u32 = get_from_memory(rng_addr);

    let world: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
    let live_tile = if world != 0 {
        let tiles: u32 = get_from_memory(world + 0x8 + 0x38);
        tiles
    } else {
        0
    };

    // 1. checkDone
    let seed_hit = find_rng_seed(true);
    let seed_miss = find_rng_seed(false);
    if live_tile != 0 {
        let saved_primary: u32 = get_from_memory(live_tile + TILE_BUILDING_PRIMARY);
        for (label, seed, has_bldg, tile_has_bldg, reached) in [
            ("miss_not_reached", seed_miss, false, false, false),
            ("miss_reached", seed_miss, false, false, true),
            ("hit_no_bldg", seed_hit, false, false, false),
            ("hit_bldg_on_tile_not_reached", seed_hit, true, true, false),
            ("hit_bldg_on_tile_reached", seed_hit, true, true, true),
            ("hit_bldg_off_tile", seed_hit, true, false, false),
        ] {
            let real_fx = Fixture::new(BuildingGoalClass::Exit);
            let port_fx = Fixture::new(BuildingGoalClass::Exit);
            // Position both units on tile (0, 0) so BFEntity::getTile returns live_tile.
            for fx in [&real_fx, &port_fx] {
                save_to_memory(fx.unit_addr() + ENTITY_POS, 0i32);
                save_to_memory(fx.unit_addr() + ENTITY_POS + 4, 0i32);
                save_to_memory(fx.unit_addr() + ENTITY_POS + 8, 0i32);
            }

            save_to_memory(live_tile + TILE_BUILDING_PRIMARY, if tile_has_bldg { real_fx.building_addr() } else { 0 });
            save_to_memory(rng_addr, seed);
            {
                let mut g = reset_fake();
                g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
                g.check_building_ret = if has_bldg { real_fx.building_addr() } else { 0 };
                g.reached_target = reached;
            }
            live_support::real_exit_check_done(real_fx.goal);
            let r_calls = take_calls();
            let r_rng: u32 = get_from_memory(rng_addr);

            save_to_memory(live_tile + TILE_BUILDING_PRIMARY, if tile_has_bldg { port_fx.building_addr() } else { 0 });
            save_to_memory(rng_addr, seed);
            {
                let mut g = reset_fake();
                g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
                g.check_building_ret = if has_bldg { port_fx.building_addr() } else { 0 };
                g.reached_target = reached;
            }
            port_fx.goal.exit_check_done();
            let p_calls = take_calls();
            let p_rng: u32 = get_from_memory(rng_addr);

            if r_calls != p_calls || r_rng != p_rng {
                failures.push(format!("Exit::checkDone ({label}): real ({r_rng:#x}, {r_calls:?}), port ({p_rng:#x}, {p_calls:?})"));
            }
        }
        save_to_memory(live_tile + TILE_BUILDING_PRIMARY, saved_primary);
    }

    // 2. decide (early return, no building, no_exit_walk/hide_user shortcut, empty entrances)
    for (label, has_goal_tile, is_bldg, hide_user, no_exit_walk) in [
        ("already_has_tile", true, true, 0u8, 0u8),
        ("no_building", false, false, 0u8, 0u8),
        ("hide_user_shortcut", false, true, 1u8, 0u8),
        ("no_exit_walk_shortcut", false, true, 0u8, 1u8),
        ("empty_entrances", false, true, 0u8, 0u8),
    ] {
        let real_fx = Fixture::new(BuildingGoalClass::Exit);
        let port_fx = Fixture::new(BuildingGoalClass::Exit);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.unit_addr() + ENTITY_POS, 0i32);
            save_to_memory(fx.unit_addr() + ENTITY_POS + 4, 0i32);
            save_to_memory(fx.unit_addr() + ENTITY_POS + 8, 0i32);
            save_to_memory(fx.unit_addr() + UNIT_BUILDING_EXIT_FLAG, 0u8);
            save_to_memory(fx.building_type_addr() + BTYPE_HIDE_USER, hide_user);
            save_to_memory(fx.building_type_addr() + BTYPE_NO_EXIT_WALK, no_exit_walk);
        }

        {
            let mut g = reset_fake();
            g.goal_tile = if has_goal_tile { real_fx.tile_addr() } else { 0 };
            if is_bldg {
                g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
            }
            g.move_cost = get_from_memory::<i32>(base() + RVA_MAX_PATH_COST);
        }
        live_support::real_exit_decide(real_fx.goal);
        let r_calls = take_calls();
        let r_flag: u8 = get_from_memory(real_fx.unit_addr() + UNIT_BUILDING_EXIT_FLAG);

        {
            let mut g = reset_fake();
            g.goal_tile = if has_goal_tile { port_fx.tile_addr() } else { 0 };
            if is_bldg {
                g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
            }
            g.move_cost = get_from_memory::<i32>(base() + RVA_MAX_PATH_COST);
        }
        port_fx.goal.exit_decide();
        let p_calls = take_calls();
        let p_flag: u8 = get_from_memory(port_fx.unit_addr() + UNIT_BUILDING_EXIT_FLAG);

        if r_calls != p_calls || r_flag != p_flag {
            failures.push(format!("Exit::decide ({label}): real (flag={r_flag}, {r_calls:?}), port (flag={p_flag}, {p_calls:?})"));
        }
    }

    // 3. complete (non-guest, guest normal exit, guest special return to building)
    for (label, is_guest, has_special_bs) in [
        ("non_guest", false, false),
        ("guest_normal", true, false),
        ("guest_return", true, true),
    ] {
        let real_fx = Fixture::new(BuildingGoalClass::Exit);
        let port_fx = Fixture::new(BuildingGoalClass::Exit);
        for fx in [&real_fx, &port_fx] {
            save_to_memory(fx.unit_addr() + UNIT_BUILDING_EXIT_FLAG, 1u8);
            save_to_memory(fx.unit_addr() + crate::ztguest::guest_offsets::STAND_DOWN, 0u8);
            save_to_memory(fx.unit_addr() + UNIT_STEEP_CLIMB_LIMIT, 0i32);
            for w in 0..8u32 {
                save_to_memory(fx.unit_addr() + ENTITY_MIXER + w * 4, 0u32);
            }
        }

        {
            let mut g = reset_fake();
            g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
            if is_guest {
                g.unit_cast_tags.push(RVA_TAG_ZTGUEST);
            }
            g.has_special_enter_bs = has_special_bs;
        }
        live_support::real_exit_complete(real_fx.goal);
        let r_calls = take_calls();
        let r_exit_flag: u8 = get_from_memory(real_fx.unit_addr() + UNIT_BUILDING_EXIT_FLAG);
        let r_guest_flag: u8 = get_from_memory(real_fx.unit_addr() + crate::ztguest::guest_offsets::STAND_DOWN);

        {
            let mut g = reset_fake();
            g.building_cast_tags.push(RVA_TAG_ZTBUILDING);
            if is_guest {
                g.unit_cast_tags.push(RVA_TAG_ZTGUEST);
            }
            g.has_special_enter_bs = has_special_bs;
        }
        port_fx.goal.exit_complete();
        let p_calls = take_calls();
        let p_exit_flag: u8 = get_from_memory(port_fx.unit_addr() + UNIT_BUILDING_EXIT_FLAG);
        let p_guest_flag: u8 = get_from_memory(port_fx.unit_addr() + crate::ztguest::guest_offsets::STAND_DOWN);

        if r_calls != p_calls || r_exit_flag != p_exit_flag || r_guest_flag != p_guest_flag {
            failures.push(format!(
                "Exit::complete ({label}): real (exit={r_exit_flag}, guest={r_guest_flag}, {r_calls:?}), port (exit={p_exit_flag}, guest={p_guest_flag}, {p_calls:?})"
            ));
        }
    }

    save_to_memory(rng_addr, saved_rng);
    finish_test(test_name, failures, failure_log)
}
