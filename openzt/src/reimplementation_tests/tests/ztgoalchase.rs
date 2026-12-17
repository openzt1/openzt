//! Live reimplementation-comparison tests for `ztgoalchase.rs` (`ZTGoalChase`, `ZTGoalChaseAnimal`, `ZTGoalAvoid`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`ChaseGoal::*`) against identical
//! standalone fixtures with recording vtables and temporary stubs, comparing return values, call logs, and memory
//! state.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::{
    ztanimal::GET_PATH_TO_TARGET as ZTANIMAL_GET_PATH_TO_TARGET,
    ztunit::IS_TARGET_UNIT_IN_RANGE as ZTUNIT_IS_TARGET_UNIT_IN_RANGE,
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
    ztaimgr::{
        live_support::intercept as ztaimgr_intercept,
        target_list::{TargetList, VanillaPool},
    },
    ztanimal::live_support::intercept as ztanimal_intercept,
    ztgoalchase::{goal_offsets, live_support, ChaseGoal, ChaseGoalClass},
    ztguest::live_support::intercept as ztguest_intercept,
    ztunit::live_support::intercept as ztunit_intercept,
};

const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_TAG_ZTSTAFF: u32 = 0x0023_8710;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x314 / 4;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const HABITAT_VTABLE_SLOTS: usize = 0x24 / 4;

const AIMGR_CLOCK: u32 = 0xec;
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_WORLD_POS: u32 = 0x114;
const ENTITY_TILE: u32 = 0x120;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = 0x12c;
const ENTITY_CHASE_TIME: u32 = 0x138;
const UNIT_TARGET_LIST: u32 = 0x154;
const UNIT_RANDOM_WALK_POS: u32 = 0x1dc;
const UNIT_FLAG_20D: u32 = 0x20d;
const UNIT_CHASER_ID_22C: u32 = 0x22c;
const UNIT_AVOID_FLAG_24C: u32 = 0x24c;
const UNIT_CAUGHT_FLAG_25C: u32 = 0x25c;
const ANIMAL_TARGET_ID_2E4: u32 = 0x2e4;
const GUEST_FLAG_339: u32 = 0x339;
const GUEST_CAUGHT_FLAG_33B: u32 = 0x33b;
const ANIMAL_IS_EGG_395: u32 = 0x395;
const ANIMAL_CAUGHT_FLAG_3A5: u32 = 0x3a5;
const STAFF_TYPE_RANGE_1EC: u32 = 0x1ec;
const ANIMAL_TYPE_CARRY_GUEST_3D8: u32 = 0x3d8;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(class: ChaseGoalClass, goal: ChaseGoal) -> Vec<u32> {
    (0..class.size() / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    /// Per-type-pointer `(type_addr, tag_ptr)` pairs accepted by `isCastClass`.
    cast_pairs: Vec<(u32, u32)>,
    /// Per-type-pointer `(type_addr, type_id)` pairs returned by `getTypeId` (slot +0x20).
    type_ids: Vec<(u32, i32)>,
    goal_id: i32,
    sub_type: i32,
    goal_tile: u32,
    target_entity: u32,
    target_unit: u32,
    friendly_chase: bool,
    is_preattack: bool,
    within_preattack_range: bool,
    caught_target_2f4: bool,
    get_path_to_target: bool,
    feeding_path: bool,
    go_to_dest: bool,
    go_to_dest_sub: bool,
    get_path_tile: bool,
    in_range: bool,
    can_stop_260: bool,
    guest_check_264: bool,
    is_safe_from_2f0: bool,
    get_avoid_path_30c: bool,
    habitat_ptr: u32,
    habitat_is_tank: bool,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    type_ids: Vec::new(),
    goal_id: 0,
    sub_type: 0,
    goal_tile: 0,
    target_entity: 0,
    target_unit: 0,
    friendly_chase: false,
    is_preattack: false,
    within_preattack_range: false,
    caught_target_2f4: false,
    get_path_to_target: false,
    feeding_path: false,
    go_to_dest: false,
    go_to_dest_sub: false,
    get_path_tile: false,
    in_range: false,
    can_stop_260: false,
    guest_check_264: false,
    is_safe_from_2f0: false,
    get_avoid_path_30c: false,
    habitat_ptr: 0,
    habitat_is_tank: false,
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

unsafe extern "thiscall" fn fake_goal_reset_sub(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.resetSub({goal_id:#x}, {target_id}, {tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_get_sub_type(_this: u32) -> i32 {
    FAKE.lock().unwrap().sub_type
}

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: bool) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_set_tile(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.setGoalTile({tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_set_target_pos(_this: u32, pos_ptr: u32) {
    let x = get_from_memory::<i32>(pos_ptr);
    let y = get_from_memory::<i32>(pos_ptr + 4);
    let z = get_from_memory::<i32>(pos_ptr + 8);
    FAKE.lock().unwrap().calls.push(format!("goal.setTargetPos({x}, {y}, {z})"));
}

unsafe extern "thiscall" fn fake_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clear()".to_string());
}

unsafe extern "thiscall" fn fake_goal_get_id(_this: u32) -> i32 {
    FAKE.lock().unwrap().goal_id
}

unsafe extern "thiscall" fn fake_goal_get_tile(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn fake_goal_get_target_entity(_this: u32) -> u32 {
    FAKE.lock().unwrap().target_entity
}

unsafe extern "thiscall" fn fake_type_is_cast_class(this: u32, tag_ptr: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().cast_pairs.contains(&(this, tag_ptr)))
}

unsafe extern "thiscall" fn fake_type_get_id(this: u32) -> i32 {
    FAKE.lock()
        .unwrap()
        .type_ids
        .iter()
        .find(|&&(addr, _)| addr == this)
        .map_or(0, |&(_, id)| id)
}

unsafe extern "thiscall" fn fake_habitat_is_tank(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().habitat_is_tank)
}

unsafe extern "thiscall" fn fake_unit_add_to_map(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.addToMap()".to_string());
}

unsafe extern "thiscall" fn fake_unit_remove_from_map(_this: u32, keep: u8) {
    FAKE.lock().unwrap().calls.push(format!("unit.removeFromMap({keep})"));
}

unsafe extern "thiscall" fn fake_unit_reset_cc(_this: u32, arg: u8) {
    FAKE.lock().unwrap().calls.push(format!("unit.slotCC({arg})"));
}

unsafe extern "thiscall" fn fake_unit_clear_goal(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.clearGoal()".to_string());
}

unsafe extern "thiscall" fn fake_unit_slot_198(_this: u32, a: u8, b: u8, c: u8) {
    FAKE.lock().unwrap().calls.push(format!("unit.slot198({a}, {b}, {c})"));
}

unsafe extern "thiscall" fn fake_unit_set_goal_1d8(_this: u32, goal_id: i32, arg: i32) {
    FAKE.lock().unwrap().calls.push(format!("unit.setGoal1D8({goal_id:#x}, {arg})"));
}

unsafe extern "thiscall" fn fake_unit_get_habitat(_this: u32) -> u32 {
    FAKE.lock().unwrap().habitat_ptr
}

unsafe extern "thiscall" fn fake_unit_on_caught_258(_this: u32) {
    FAKE.lock().unwrap().calls.push("unit.slot258()".to_string());
}

unsafe extern "thiscall" fn fake_unit_can_stop_260(_this: u32) -> u32 {
    let v = FAKE.lock().unwrap().can_stop_260;
    FAKE.lock().unwrap().calls.push(format!("unit.slot260()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_guest_check_264(_this: u32) -> u32 {
    let v = FAKE.lock().unwrap().guest_check_264;
    FAKE.lock().unwrap().calls.push(format!("guest.slot264()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_animal_preattack_2d8(_this: u32, a: u8, b: u8) {
    FAKE.lock().unwrap().calls.push(format!("animal.slot2D8({a}, {b})"));
}

unsafe extern "thiscall" fn fake_unit_is_safe_from_2f0(_this: u32, _other: u32) -> u32 {
    let v = FAKE.lock().unwrap().is_safe_from_2f0;
    FAKE.lock().unwrap().calls.push(format!("unit.slot2F0()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_animal_caught_target_2f4(_this: u32, _other: u32) -> u32 {
    let v = FAKE.lock().unwrap().caught_target_2f4;
    FAKE.lock().unwrap().calls.push(format!("animal.slot2F4()->{v}"));
    u32::from(v)
}

unsafe extern "thiscall" fn fake_unit_get_avoid_path_30c(_this: u32) -> u32 {
    let v = FAKE.lock().unwrap().get_avoid_path_30c;
    FAKE.lock().unwrap().calls.push(format!("unit.slot30C()->{v}"));
    u32::from(v)
}

// ---- Test-only temporary detours & intercepts -----------------------------------------------------------------------

unsafe extern "thiscall" fn stub_get_path_to_target(_animal: *const u32) -> bool {
    let mut g = FAKE.lock().unwrap();
    let v = g.get_path_to_target;
    g.calls.push(format!("animal.getPathToTarget()->{v}"));
    v
}

unsafe extern "thiscall" fn stub_is_target_unit_in_range(_unit: *const u32, range: i32) -> bool {
    let mut g = FAKE.lock().unwrap();
    let v = g.in_range;
    g.calls.push(format!("unit.isTargetUnitInRange({range})->{v}"));
    v
}

struct TempDetours {
    _get_path_to_target: GenericDetour<unsafe extern "thiscall" fn(*const u32) -> bool>,
    _is_target_unit_in_range: GenericDetour<unsafe extern "thiscall" fn(*const u32, i32) -> bool>,
}

impl TempDetours {
    fn install() -> Self {
        let d1 = unsafe {
            let d = GenericDetour::new(ZTANIMAL_GET_PATH_TO_TARGET.original(), stub_get_path_to_target).unwrap();
            d.enable().unwrap();
            d
        };
        let d2 = unsafe {
            let d = GenericDetour::new(ZTUNIT_IS_TARGET_UNIT_IN_RANGE.original(), stub_is_target_unit_in_range).unwrap();
            d.enable().unwrap();
            d
        };
        Self { _get_path_to_target: d1, _is_target_unit_in_range: d2 }
    }
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *ztunit_intercept::GET_TARGET_UNIT.lock().unwrap() = Some(|_u| Some(FAKE.lock().unwrap().target_unit));
        *ztunit_intercept::IN_FRIENDLY_CHASE.lock().unwrap() = Some(|_u| {
            let mut g = FAKE.lock().unwrap();
            let v = g.friendly_chase;
            g.calls.push(format!("unit.inFriendlyChase()->{v}"));
            Some(v)
        });
        *ztunit_intercept::FACE_TOWARD_TARGET_UNIT.lock().unwrap() = Some(|_u| {
            FAKE.lock().unwrap().calls.push("unit.faceTowardTargetUnit()".to_string());
            true
        });
        *ztunit_intercept::F_WAS_CAUGHT.lock().unwrap() = Some(|_u| {
            FAKE.lock().unwrap().calls.push("unit.fWasCaught()".to_string());
            Some(true)
        });
        *ztanimal_intercept::IS_PREATTACK.lock().unwrap() = Some(|_a, _t| {
            let mut g = FAKE.lock().unwrap();
            let v = g.is_preattack;
            g.calls.push(format!("animal.isPreattack()->{v}"));
            Some(v)
        });
        *ztanimal_intercept::WITHIN_PREATTACK_RANGE.lock().unwrap() = Some(|_a, _t| {
            let mut g = FAKE.lock().unwrap();
            let v = g.within_preattack_range;
            g.calls.push(format!("animal.withinPreattackRange()->{v}"));
            Some(v)
        });
        *ztanimal_intercept::GET_FEEDING_PATH.lock().unwrap() = Some(|_a, dest, shortcut| {
            let x = get_from_memory::<i32>(dest);
            let y = get_from_memory::<i32>(dest + 4);
            let z = get_from_memory::<i32>(dest + 8);
            let mut g = FAKE.lock().unwrap();
            let v = g.feeding_path;
            g.calls.push(format!("animal.getFeedingPath(({x},{y},{z}), {shortcut})->{v}"));
            Some(v)
        });
        *ztanimal_intercept::STOP_CHASE.lock().unwrap() = Some(|_a, force| {
            FAKE.lock().unwrap().calls.push(format!("animal.stopChase({force})"));
            true
        });
        *ztanimal_intercept::SET_DYING.lock().unwrap() = Some(|_a, flag| {
            FAKE.lock().unwrap().calls.push(format!("animal.setDying({flag})"));
            true
        });
        bfunit_intercept::GO_TO_DEST.lock().unwrap().push(|_u, name_ptr, call_flag, force| {
            let name = String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr)).into_owned();
            let mut g = FAKE.lock().unwrap();
            let v = g.go_to_dest;
            g.calls.push(format!("unit.goToDest(\"{name}\", {call_flag}, {force})->{v}"));
            Some(v)
        });
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = Some(|_u, name_ptr, call_flag, force| {
            let name = String::from_utf8_lossy(&vanilla_string::object_bytes(name_ptr)).into_owned();
            let mut g = FAKE.lock().unwrap();
            let v = g.go_to_dest_sub;
            g.calls.push(format!("unit.goToDestSub(\"{name}\", {call_flag}, {force})->{v}"));
            Some(v)
        });
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(|_u, tile, flag| {
            let mut g = FAKE.lock().unwrap();
            let v = g.get_path_tile;
            g.calls.push(format!("unit.getPath({tile:#x}, {flag})->{v}"));
            Some(v)
        });
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = Some(|_mgr, _unit| {
            FAKE.lock().unwrap().calls.push("aimgr.fRandomWalk()".to_string());
            Some(true)
        });
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = Some(|_guest, thought, subject, other| {
            FAKE.lock()
                .unwrap()
                .calls
                .push(format!("guest.fGuestThought({thought:#x}, subj_nz={}, other={other:#x})", subject != 0));
            true
        });
        *set_bs_override::HOOK.lock().unwrap() = Some(|_entity, begin, end, call_flag, force, clear_mode| {
            let name = String::from_utf8_lossy(&vanilla_string::range_bytes(begin, end)).into_owned();
            FAKE.lock()
                .unwrap()
                .calls
                .push(format!("entity.setBS(\"{name}\", {call_flag}, {force}, {clear_mode})"));
            Some(true)
        });
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *ztunit_intercept::GET_TARGET_UNIT.lock().unwrap() = None;
        *ztunit_intercept::IN_FRIENDLY_CHASE.lock().unwrap() = None;
        *ztunit_intercept::FACE_TOWARD_TARGET_UNIT.lock().unwrap() = None;
        *ztunit_intercept::F_WAS_CAUGHT.lock().unwrap() = None;
        *ztanimal_intercept::IS_PREATTACK.lock().unwrap() = None;
        *ztanimal_intercept::WITHIN_PREATTACK_RANGE.lock().unwrap() = None;
        *ztanimal_intercept::GET_FEEDING_PATH.lock().unwrap() = None;
        *ztanimal_intercept::STOP_CHASE.lock().unwrap() = None;
        *ztanimal_intercept::SET_DYING.lock().unwrap() = None;
        bfunit_intercept::GO_TO_DEST.lock().unwrap().pop();
        *bfunit_intercept::GO_TO_DEST_SUB_NAMED.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *ztaimgr_intercept::F_RANDOM_WALK.lock().unwrap() = None;
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

// ---- Standalone fixture ---------------------------------------------------------------------------------------------

struct Fixture {
    _goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    _unit_vtable: Box<[u32; UNIT_VTABLE_SLOTS]>,
    _type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    _habitat_vtable: Box<[u32; HABITAT_VTABLE_SLOTS]>,
    unit: Box<[u32; 0x3b0 / 4]>,
    target: Box<[u32; vanilla::ZT_ANIMAL / 4]>,
    unit_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    target_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    habitat: Box<[u32; vanilla::ZT_HABITAT / 4]>,
    _target_sentinel: Box<[u32; 5]>,
    goal: ChaseGoal,
    bs_string: Option<VanillaString>,
}

impl Fixture {
    fn new(class: ChaseGoalClass) -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x34 / 4] = fake_goal_reset_sub as *const () as usize as u32;
        goal_vtable[0x38 / 4] = fake_goal_get_sub_type as *const () as usize as u32;
        goal_vtable[0x48 / 4] = fake_goal_set_done as *const () as usize as u32;
        goal_vtable[0x4c / 4] = fake_goal_set_tile as *const () as usize as u32;
        goal_vtable[0x50 / 4] = fake_goal_set_target_pos as *const () as usize as u32;
        goal_vtable[0x5c / 4] = fake_goal_clear as *const () as usize as u32;
        goal_vtable[0x64 / 4] = fake_goal_get_id as *const () as usize as u32;
        goal_vtable[0x6c / 4] = fake_goal_get_tile as *const () as usize as u32;
        goal_vtable[0x78 / 4] = fake_goal_get_target_entity as *const () as usize as u32;

        let mut unit_vtable = Box::new([0u32; UNIT_VTABLE_SLOTS]);
        unit_vtable[0x74 / 4] = fake_unit_add_to_map as *const () as usize as u32;
        unit_vtable[0x78 / 4] = fake_unit_remove_from_map as *const () as usize as u32;
        unit_vtable[0xcc / 4] = fake_unit_reset_cc as *const () as usize as u32;
        unit_vtable[0x174 / 4] = fake_unit_clear_goal as *const () as usize as u32;
        unit_vtable[0x198 / 4] = fake_unit_slot_198 as *const () as usize as u32;
        unit_vtable[0x1d8 / 4] = fake_unit_set_goal_1d8 as *const () as usize as u32;
        unit_vtable[0x24c / 4] = fake_unit_get_habitat as *const () as usize as u32;
        unit_vtable[0x258 / 4] = fake_unit_on_caught_258 as *const () as usize as u32;
        unit_vtable[0x260 / 4] = fake_unit_can_stop_260 as *const () as usize as u32;
        unit_vtable[0x264 / 4] = fake_guest_check_264 as *const () as usize as u32;
        unit_vtable[0x2d8 / 4] = fake_animal_preattack_2d8 as *const () as usize as u32;
        unit_vtable[0x2f0 / 4] = fake_unit_is_safe_from_2f0 as *const () as usize as u32;
        unit_vtable[0x2f4 / 4] = fake_animal_caught_target_2f4 as *const () as usize as u32;
        unit_vtable[0x30c / 4] = fake_unit_get_avoid_path_30c as *const () as usize as u32;

        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = fake_type_is_cast_class as *const () as usize as u32;
        type_vtable[0x20 / 4] = fake_type_get_id as *const () as usize as u32;

        let mut habitat_vtable = Box::new([0u32; HABITAT_VTABLE_SLOTS]);
        habitat_vtable[0x20 / 4] = fake_habitat_is_tank as *const () as usize as u32;

        let mut unit = Box::new([0u32; 0x3b0 / 4]);
        let mut target = Box::new([0u32; vanilla::ZT_ANIMAL / 4]);
        let mut unit_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        let mut target_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        let mut habitat = Box::new([0u32; vanilla::ZT_HABITAT / 4]);

        unit_type[0] = type_vtable.as_ptr() as u32;
        target_type[0] = type_vtable.as_ptr() as u32;
        habitat[0] = habitat_vtable.as_ptr() as u32;
        unit[0] = unit_vtable.as_ptr() as u32;
        unit[(ENTITY_TYPE / 4) as usize] = unit_type.as_ptr() as u32;
        target[0] = unit_vtable.as_ptr() as u32;
        target[(ENTITY_TYPE / 4) as usize] = target_type.as_ptr() as u32;

        let mut target_sentinel = Box::new([0u32; 5]);
        let s_addr = target_sentinel.as_mut_ptr() as u32;
        target_sentinel[0] = s_addr;
        target_sentinel[1] = s_addr;
        unit[(UNIT_TARGET_LIST / 4) as usize] = s_addr;

        let unit_addr = unit.as_ptr() as u32;
        let goal = live_support::allocate_raw(class);
        save_to_memory(goal.0, goal_vtable.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, unit_addr);
        save_to_memory(goal.0 + goal_offsets::COG_GOAL, unit_addr + 0x15c);
        save_to_memory(goal.0 + goal_offsets::ID, class.goal_type());
        save_to_memory(goal.0 + goal_offsets::SUBJECT, unit_addr);

        Self {
            _goal_vtable: goal_vtable,
            _unit_vtable: unit_vtable,
            _type_vtable: type_vtable,
            _habitat_vtable: habitat_vtable,
            unit,
            target,
            unit_type,
            target_type,
            habitat,
            _target_sentinel: target_sentinel,
            goal,
            bs_string: None,
        }
    }

    fn unit_addr(&self) -> u32 {
        self.unit.as_ptr() as u32
    }

    fn target_addr(&self) -> u32 {
        self.target.as_ptr() as u32
    }

    fn unit_type_addr(&self) -> u32 {
        self.unit_type.as_ptr() as u32
    }

    fn target_type_addr(&self) -> u32 {
        self.target_type.as_ptr() as u32
    }

    fn habitat_addr(&self) -> u32 {
        self.habitat.as_ptr() as u32
    }

    fn init_target_list(&mut self, count: usize) {
        let list = TargetList::of_unit(self.unit_addr());
        for i in 0..count {
            unsafe { list.push_back(&mut VanillaPool, [i as i32 * 64, 0, 0]) };
        }
    }

    fn set_bs_name(&mut self, name: &[u8]) {
        let s = VanillaString::from_bytes(name);
        let words = s.words();
        let addr = self.unit_addr() + ENTITY_BS_NAME;
        save_to_memory(addr, words[0]);
        save_to_memory(addr + 4, words[1]);
        save_to_memory(addr + 8, words[2]);
        self.bs_string = Some(s);
    }

    fn snapshot_unit(&self) -> Vec<u32> {
        // Mask out pointer-valued fields (`ENTITY_TYPE`, `ENTITY_BS_NAME`, `UNIT_TARGET_LIST`) which differ between
        // twin allocations.
        self.unit
            .iter()
            .enumerate()
            .map(|(i, &w)| {
                let off = (i * 4) as u32;
                if off == 0
                    || off == ENTITY_TYPE
                    || (ENTITY_BS_NAME..ENTITY_BS_NAME + 12).contains(&off)
                    || off == UNIT_TARGET_LIST
                {
                    0
                } else {
                    w
                }
            })
            .collect()
    }

    fn snapshot_target(&self) -> Vec<u32> {
        self.target
            .iter()
            .enumerate()
            .map(|(i, &w)| {
                let off = (i * 4) as u32;
                if off == 0 || off == ENTITY_TYPE {
                    0
                } else {
                    w
                }
            })
            .collect()
    }

    fn snapshot_goal_flags(&self) -> (u8, u8) {
        (
            get_from_memory::<u8>(self.goal.0 + goal_offsets::FLAG_18),
            get_from_memory::<u8>(self.goal.0 + goal_offsets::FLAG_19),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe { TargetList::of_unit(self.unit_addr()).clear(&mut VanillaPool) };
        live_support::free_raw(self.goal);
    }
}

fn compare_case(
    failures: &mut Vec<String>,
    label: &str,
    class: ChaseGoalClass,
    setup: impl Fn(&mut Fixture, &mut FakeState),
    run_real: impl Fn(ChaseGoal) -> i32,
    run_port: impl Fn(ChaseGoal) -> i32,
) {
    let mut real_fx = Fixture::new(class);
    {
        let mut fake = reset_fake();
        setup(&mut real_fx, &mut fake);
    }
    let real_ret = run_real(real_fx.goal);
    let real_calls = take_calls();
    let real_unit = real_fx.snapshot_unit();
    let real_target = real_fx.snapshot_target();
    let real_flags = real_fx.snapshot_goal_flags();

    let mut port_fx = Fixture::new(class);
    {
        let mut fake = reset_fake();
        setup(&mut port_fx, &mut fake);
    }
    let port_ret = run_port(port_fx.goal);
    let port_calls = take_calls();
    let port_unit = port_fx.snapshot_unit();
    let port_target = port_fx.snapshot_target();
    let port_flags = port_fx.snapshot_goal_flags();

    if real_ret != port_ret {
        failures.push(format!("{label}: ret real={real_ret} port={port_ret}"));
    }
    if real_calls != port_calls {
        failures.push(format!("{label}: calls real={real_calls:?} port={port_calls:?}"));
    }
    if real_flags != port_flags {
        failures.push(format!("{label}: flags real={real_flags:?} port={port_flags:?}"));
    }
    if real_unit != port_unit {
        failures.push(format!("{label}: unit state diverged"));
    }
    if real_target != port_target {
        failures.push(format!("{label}: target state diverged"));
    }
}

// ---- Test 1: Detours enabled ----------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalchase_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALCHASE_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 23 {
        failures.push(format!("expected 23 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

// ---- Test 2: Constructors, getType, and destructors -----------------------------------------------------------------

pub(crate) fn run_ztgoalchase_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALCHASE_LIFECYCLE_LIVE";
    let mut failures = Vec::new();
    let b = base();

    let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    type_vtable[0x1c / 4] = fake_type_is_cast_class as *const () as usize as u32;
    let mut unit_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    unit_type[0] = type_vtable.as_ptr() as u32;
    let mut unit = Box::new([0u32; vanilla::ZT_ANIMAL / 4]);
    unit[(ENTITY_TYPE / 4) as usize] = unit_type.as_ptr() as u32;
    let unit_addr = unit.as_ptr() as u32;
    let unit_type_addr = unit_type.as_ptr() as u32;

    for class in ChaseGoalClass::ALL {
        let matching_tag = match class {
            ChaseGoalClass::Chase => b + RVA_TAG_ZTANIMAL,
            ChaseGoalClass::ChaseAnimal => b + RVA_TAG_ZTSTAFF,
            ChaseGoalClass::Avoid => b + RVA_TAG_ZTUNIT,
        };

        for (case, u, pairs) in [
            ("match", unit_addr, vec![(unit_type_addr, matching_tag)]),
            ("mismatch", unit_addr, vec![]),
            ("null", 0u32, vec![]),
        ] {
            {
                let mut f = reset_fake();
                f.cast_pairs = pairs.clone();
            }
            let real_g = live_support::build_real(class, u, 0x123);
            let port_g = live_support::build_port(class, u, 0x123);

            if goal_words(class, real_g) != goal_words(class, port_g) {
                failures.push(format!(
                    "{class:?} ctor ({case}): real={:08x?} port={:08x?}",
                    goal_words(class, real_g),
                    goal_words(class, port_g)
                ));
            }

            let real_ty = live_support::real_get_type(class, real_g);
            let port_ty = class.goal_type();
            if real_ty != port_ty {
                failures.push(format!("{class:?} getType: real={real_ty:#x} port={port_ty:#x}"));
            }

            // Scalar-deleting destructor (flags = 0: non-deleting)
            let real_ret = live_support::real_destruct(class, real_g, 0);
            let port_ret = live_support::hooked_destruct(class, port_g, 0);
            if real_ret != real_g.0 || port_ret != port_g.0 {
                failures.push(format!("{class:?} dtor(0) ret mismatch"));
            }
            let real_vtable = get_from_memory::<u32>(real_g.0);
            let port_vtable = get_from_memory::<u32>(port_g.0);
            if real_vtable != b + BFGOAL_VTABLE_RVA || port_vtable != b + BFGOAL_VTABLE_RVA {
                failures.push(format!("{class:?} dtor(0) vtable real={real_vtable:#x} port={port_vtable:#x}"));
            }

            // Scalar-deleting destructor (flags = 1: frees allocation)
            let real_ret1 = live_support::real_destruct(class, real_g, 1);
            let port_ret1 = live_support::hooked_destruct(class, port_g, 1);
            if real_ret1 != real_g.0 || port_ret1 != port_g.0 {
                failures.push(format!("{class:?} dtor(1) ret mismatch"));
            }
        }
    }

    // Non-deleting ZTGoalChase::~ZTGoalChase_1
    {
        {
            let mut f = reset_fake();
            f.cast_pairs = vec![(unit_type_addr, b + RVA_TAG_ZTANIMAL)];
        }
        let real_g = live_support::build_real(ChaseGoalClass::Chase, unit_addr, 0x74);
        let port_g = live_support::build_port(ChaseGoalClass::Chase, unit_addr, 0x74);
        live_support::real_chase_destruct_1(real_g);
        live_support::hooked_chase_destruct_1(port_g);
        if get_from_memory::<u32>(real_g.0) != get_from_memory::<u32>(port_g.0)
            || get_from_memory::<u32>(port_g.0) != b + BFGOAL_VTABLE_RVA
        {
            failures.push("ZTGoalChase::~ZTGoalChase_1 vtable mismatch".to_string());
        }
        live_support::free_raw(real_g);
        live_support::free_raw(port_g);
    }

    finish_test(test_name, failures, failure_log)
}

// ---- Test 3: ZTGoalChase --------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalchase_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALCHASE_LIVE";
    let mut failures = Vec::new();
    let _detours = TempDetours::install();
    let _guard = InterceptGuard::install();
    let b = base();

    // init
    let ai_mgr = get_from_memory::<u32>(b + RVA_GLOBAL_ZTAIMGR);
    if ai_mgr != 0 {
        compare_case(
            &mut failures,
            "chase.init",
            ChaseGoalClass::Chase,
            |fx, fake| {
                save_to_memory(fx.goal.0 + goal_offsets::FLAG_18, 1u8);
                save_to_memory(fx.goal.0 + goal_offsets::FLAG_19, 1u8);
                fake.goal_id = 42;
            },
            |g| i32::from(live_support::real_chase_init(g)),
            |g| i32::from(g.chase_init()),
        );
    }

    // checkDone: no target -> setDone(true)
    compare_case(
        &mut failures,
        "chase.checkDone.no_target",
        ChaseGoalClass::Chase,
        |_fx, fake| {
            fake.target_unit = 0;
        },
        |g| { live_support::real_chase_check_done(g); 0 },
        |g| { g.chase_check_done(); 0 },
    );

    // checkDone: preattack in range -> resetSub(0x12, 0, 0), setGoalTile(0)
    compare_case(
        &mut failures,
        "chase.checkDone.preattack_in_range",
        ChaseGoalClass::Chase,
        |fx, fake| {
            fake.target_unit = fx.target_addr();
            fake.friendly_chase = false;
            fake.is_preattack = true;
            fake.within_preattack_range = true;
        },
        |g| { live_support::real_chase_check_done(g); 0 },
        |g| { g.chase_check_done(); 0 },
    );

    // checkDone: preattack finished (flag_18=1, sub_type=0) + caught_target_2f4=true -> setDone(true)
    compare_case(
        &mut failures,
        "chase.checkDone.caught",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.goal.0 + goal_offsets::FLAG_18, 1u8);
            fake.sub_type = 0;
            fake.target_unit = fx.target_addr();
            fake.caught_target_2f4 = true;
        },
        |g| { live_support::real_chase_check_done(g); 0 },
        |g| { g.chase_check_done(); 0 },
    );

    // checkDone: friendly chase, not caught, target list len 1 -> setGoalTile(0)
    compare_case(
        &mut failures,
        "chase.checkDone.list_len_1",
        ChaseGoalClass::Chase,
        |fx, fake| {
            fx.init_target_list(1);
            fake.target_unit = fx.target_addr();
            fake.friendly_chase = true;
            fake.caught_target_2f4 = false;
        },
        |g| { live_support::real_chase_check_done(g); 0 },
        |g| { g.chase_check_done(); 0 },
    );

    // checkDone: friendly chase, not caught, target list len 2 -> stays moving
    compare_case(
        &mut failures,
        "chase.checkDone.list_len_2",
        ChaseGoalClass::Chase,
        |fx, fake| {
            fx.init_target_list(2);
            fake.target_unit = fx.target_addr();
            fake.friendly_chase = true;
            fake.caught_target_2f4 = false;
        },
        |g| { live_support::real_chase_check_done(g); 0 },
        |g| { g.chase_check_done(); 0 },
    );

    // decide: waiting on preattack (flag_18=1, flag_19=0)
    compare_case(
        &mut failures,
        "chase.decide.preattack_wait",
        ChaseGoalClass::Chase,
        |fx, _fake| {
            save_to_memory(fx.goal.0 + goal_offsets::FLAG_18, 1u8);
            save_to_memory(fx.goal.0 + goal_offsets::FLAG_19, 0u8);
        },
        |g| { live_support::real_chase_decide(g); 0 },
        |g| { g.chase_decide(); 0 },
    );

    // decide: normal prey, path + goToDest ok
    compare_case(
        &mut failures,
        "chase.decide.normal_ok",
        ChaseGoalClass::Chase,
        |fx, fake| {
            fake.target_unit = fx.target_addr();
            fake.get_path_to_target = true;
            fake.go_to_dest = true;
        },
        |g| { live_support::real_chase_decide(g); 0 },
        |g| { g.chase_decide(); 0 },
    );

    // decide: normal prey, path fails -> stopChase(true)
    compare_case(
        &mut failures,
        "chase.decide.no_path",
        ChaseGoalClass::Chase,
        |fx, fake| {
            fake.target_unit = fx.target_addr();
            fake.get_path_to_target = false;
        },
        |g| { live_support::real_chase_decide(g); 0 },
        |g| { g.chase_decide(); 0 },
    );

    // decide: egg target -> getGridPos + getFeedingPath + goToDest
    compare_case(
        &mut failures,
        "chase.decide.egg",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.target_addr() + ENTITY_WORLD_POS, 128i32);
            save_to_memory(fx.target_addr() + ENTITY_WORLD_POS + 4, 256i32);
            save_to_memory(fx.target_addr() + ENTITY_WORLD_POS + 8, 16i32);
            save_to_memory(fx.target_addr() + ANIMAL_IS_EGG_395, 1u8);
            fake.target_unit = fx.target_addr();
            fake.cast_pairs.push((fx.target_type_addr(), b + RVA_TAG_ZTANIMAL));
            fake.feeding_path = true;
            fake.go_to_dest = true;
        },
        |g| { live_support::real_chase_decide(g); 0 },
        |g| { g.chase_decide(); 0 },
    );

    // complete: not yet caught (animal+0x3a5 == 0) -> fCaught
    compare_case(
        &mut failures,
        "chase.complete.not_caught",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + ANIMAL_CAUGHT_FLAG_3A5, 0u8);
            fake.target_unit = 0; // fCaught calls stopChase(false)
        },
        |g| { live_support::real_chase_complete(g); 0 },
        |g| { g.chase_complete(); 0 },
    );

    // complete: already caught + doneCaught true -> stopChase(false)
    compare_case(
        &mut failures,
        "chase.complete.done_caught_true",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + ANIMAL_CAUGHT_FLAG_3A5, 1u8);
            fx.set_bs_name(b"bIdle");
            fake.target_unit = 0;
        },
        |g| { live_support::real_chase_complete(g); 0 },
        |g| { g.chase_complete(); 0 },
    );

    // fCaught: same type id -> stopChase(false)
    compare_case(
        &mut failures,
        "chase.fCaught.same_type",
        ChaseGoalClass::Chase,
        |fx, fake| {
            fake.target_unit = fx.target_addr();
            fake.type_ids = vec![(fx.unit_type_addr(), 7), (fx.target_type_addr(), 7)];
        },
        |g| { live_support::real_chase_f_caught(g); 0 },
        |g| { g.chase_f_caught(); 0 },
    );

    // fCaught: guest already handled by another animal (target+0x25c != 0)
    compare_case(
        &mut failures,
        "chase.fCaught.guest_already_caught",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + ENTITY_ID, 100u32);
            save_to_memory(fx.unit_addr() + ANIMAL_CAUGHT_FLAG_3A5, 1u8);
            save_to_memory(fx.unit_addr() + UNIT_FLAG_20D, 1u8);
            save_to_memory(fx.target_addr() + UNIT_CHASER_ID_22C, 200u32);
            save_to_memory(fx.target_addr() + UNIT_CAUGHT_FLAG_25C, 1u8);
            fake.target_unit = fx.target_addr();
            fake.cast_pairs.push((fx.target_type_addr(), b + RVA_TAG_ZTGUEST));
            fake.type_ids = vec![(fx.unit_type_addr(), 1), (fx.target_type_addr(), 2)];
        },
        |g| { live_support::real_chase_f_caught(g); 0 },
        |g| { g.chase_f_caught(); 0 },
    );

    // fCaught: guest caught with carry-guest flag (animal_type+0x3d8 = 1)
    compare_case(
        &mut failures,
        "chase.fCaught.guest_carry",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + ENTITY_ID, 100u32);
            save_to_memory(fx.unit_addr() + ENTITY_WORLD_POS, 111i32);
            save_to_memory(fx.unit_addr() + ENTITY_WORLD_POS + 4, 222i32);
            save_to_memory(fx.unit_addr() + ENTITY_WORLD_POS + 8, 33i32);
            save_to_memory(fx.unit_addr() + ENTITY_ROTATION, 5u32);
            save_to_memory(fx.unit_type_addr() + ANIMAL_TYPE_CARRY_GUEST_3D8, 1u8);
            fake.target_unit = fx.target_addr();
            fake.cast_pairs.push((fx.target_type_addr(), b + RVA_TAG_ZTGUEST));
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTANIMAL));
            fake.type_ids = vec![(fx.unit_type_addr(), 1), (fx.target_type_addr(), 2)];
        },
        |g| { live_support::real_chase_f_caught(g); 0 },
        |g| { g.chase_f_caught(); 0 },
    );

    // fCaught: egg target
    compare_case(
        &mut failures,
        "chase.fCaught.egg",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.target_addr() + ANIMAL_IS_EGG_395, 1u8);
            fake.target_unit = fx.target_addr();
            fake.cast_pairs.push((fx.target_type_addr(), b + RVA_TAG_ZTANIMAL));
            fake.type_ids = vec![(fx.unit_type_addr(), 1), (fx.target_type_addr(), 2)];
        },
        |g| { live_support::real_chase_f_caught(g); 0 },
        |g| { g.chase_f_caught(); 0 },
    );

    // fCaught: non-egg prey animal
    compare_case(
        &mut failures,
        "chase.fCaught.prey",
        ChaseGoalClass::Chase,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + UNIT_RANDOM_WALK_POS, 10i32);
            save_to_memory(fx.unit_addr() + UNIT_RANDOM_WALK_POS + 4, 20i32);
            save_to_memory(fx.unit_addr() + UNIT_RANDOM_WALK_POS + 8, 30i32);
            fake.target_unit = fx.target_addr();
            fake.cast_pairs.push((fx.target_type_addr(), b + RVA_TAG_ZTANIMAL));
            fake.type_ids = vec![(fx.unit_type_addr(), 1), (fx.target_type_addr(), 2)];
        },
        |g| { live_support::real_chase_f_caught(g); 0 },
        |g| { g.chase_f_caught(); 0 },
    );

    // doneCaught: active caught animations return false
    for bs in [b"bCaughtGuest".as_slice(), b"bCaughtPrey".as_slice(), b"bCaughtEgg".as_slice()] {
        compare_case(
            &mut failures,
            &format!("chase.doneCaught.{}", String::from_utf8_lossy(bs)),
            ChaseGoalClass::Chase,
            |fx, _fake| {
                fx.set_bs_name(bs);
            },
            |g| i32::from(live_support::real_chase_done_caught(g)),
            |g| i32::from(g.chase_done_caught()),
        );
    }

    // doneCaught: guest target delegates to slot +0x260
    for can_stop in [false, true] {
        compare_case(
            &mut failures,
            &format!("chase.doneCaught.guest_{can_stop}"),
            ChaseGoalClass::Chase,
            |fx, fake| {
                fx.set_bs_name(b"bIdle");
                fake.target_unit = fx.target_addr();
                fake.cast_pairs.push((fx.target_type_addr(), b + RVA_TAG_ZTGUEST));
                fake.can_stop_260 = can_stop;
            },
            |g| i32::from(live_support::real_chase_done_caught(g)),
            |g| i32::from(g.chase_done_caught()),
        );
    }

    finish_test(test_name, failures, failure_log)
}

// ---- Test 4: ZTGoalChaseAnimal --------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalchaseanimal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALCHASEANIMAL_LIVE";
    let mut failures = Vec::new();
    let _detours = TempDetours::install();
    let _guard = InterceptGuard::install();
    let b = base();

    // checkDone: in range -> setDone(true)
    compare_case(
        &mut failures,
        "chaseAnimal.checkDone.in_range",
        ChaseGoalClass::ChaseAnimal,
        |fx, fake| {
            save_to_memory(fx.unit_type_addr() + STAFF_TYPE_RANGE_1EC, 5i32);
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTSTAFF));
            fake.in_range = true;
        },
        |g| { live_support::real_chase_animal_check_done(g); 0 },
        |g| { g.chase_animal_check_done(); 0 },
    );

    // checkDone: out of range + on goal tile -> setGoalTile(0)
    compare_case(
        &mut failures,
        "chaseAnimal.checkDone.at_tile",
        ChaseGoalClass::ChaseAnimal,
        |fx, fake| {
            save_to_memory(fx.unit_type_addr() + STAFF_TYPE_RANGE_1EC, 5i32);
            save_to_memory(fx.unit_addr() + ENTITY_TILE, 0x1234_0000u32);
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTSTAFF));
            fake.in_range = false;
            fake.goal_tile = 0x1234_0000;
        },
        |g| { live_support::real_chase_animal_check_done(g); 0 },
        |g| { g.chase_animal_check_done(); 0 },
    );

    // decide: no target -> goal.clear()
    compare_case(
        &mut failures,
        "chaseAnimal.decide.no_target",
        ChaseGoalClass::ChaseAnimal,
        |_fx, fake| {
            fake.goal_tile = 0;
            fake.target_entity = 0;
        },
        |g| { live_support::real_chase_animal_decide(g); 0 },
        |g| { g.chase_animal_decide(); 0 },
    );

    // decide: target with tile, getPath ok -> goToDestSub("bChaseAnimal", 0, 0)
    compare_case(
        &mut failures,
        "chaseAnimal.decide.move",
        ChaseGoalClass::ChaseAnimal,
        |fx, fake| {
            save_to_memory(fx.target_addr() + ENTITY_TILE, 0x2222_0000u32);
            fake.goal_tile = 0;
            fake.target_entity = fx.target_addr();
            fake.get_path_tile = true;
            fake.go_to_dest_sub = true;
        },
        |g| { live_support::real_chase_animal_decide(g); 0 },
        |g| { g.chase_animal_decide(); 0 },
    );

    // complete: slot198(0,0,1), faceTowardTargetUnit, setBSNew("bFireWeapon",0,1,2), resetSub(0xe, goal_id, 0)
    compare_case(
        &mut failures,
        "chaseAnimal.complete",
        ChaseGoalClass::ChaseAnimal,
        |_fx, fake| {
            fake.goal_id = 77;
        },
        |g| { live_support::real_chase_animal_complete(g); 0 },
        |g| { g.chase_animal_complete(); 0 },
    );

    finish_test(test_name, failures, failure_log)
}

// ---- Test 5: ZTGoalAvoid --------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalavoid_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALAVOID_LIVE";
    let mut failures = Vec::new();
    let _detours = TempDetours::install();
    let _guard = InterceptGuard::install();
    let b = base();

    // checkDone: caught flag set + canStop -> clears flags, clearGoal, guest flag 0x339 = 1 when slot264 false
    compare_case(
        &mut failures,
        "avoid.checkDone.caught_guest_stop",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + UNIT_CAUGHT_FLAG_25C, 1u8);
            save_to_memory(fx.unit_addr() + UNIT_AVOID_FLAG_24C, 1u8);
            fake.can_stop_260 = true;
            fake.guest_check_264 = false;
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTGUEST));
        },
        |g| { live_support::real_avoid_check_done(g); 0 },
        |g| { g.avoid_check_done(); 0 },
    );

    // checkDone: safe from friendly-chasing animal -> clears goal, calls target.slot258(), clears chaser_id
    compare_case(
        &mut failures,
        "avoid.checkDone.safe_friendly_animal",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + ENTITY_ID, 55u32);
            save_to_memory(fx.unit_addr() + UNIT_AVOID_FLAG_24C, 1u8);
            save_to_memory(fx.unit_addr() + UNIT_CHASER_ID_22C, 99u32);
            save_to_memory(fx.target_addr() + ANIMAL_TARGET_ID_2E4, 55u32);
            fake.target_unit = fx.target_addr();
            fake.is_safe_from_2f0 = true;
            fake.can_stop_260 = true;
            fake.friendly_chase = true;
            fake.cast_pairs.push((fx.target_type_addr(), b + RVA_TAG_ZTANIMAL));
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTGUEST));
            fake.guest_check_264 = false;
        },
        |g| { live_support::real_avoid_check_done(g); 0 },
        |g| { g.avoid_check_done(); 0 },
    );

    // checkDone: unsafe, target list len 1, goal_tile != 0 -> exitTank + setGoalTile(0)
    compare_case(
        &mut failures,
        "avoid.checkDone.unsafe_exit_tank",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            fx.init_target_list(1);
            save_to_memory(fx.unit_addr() + UNIT_AVOID_FLAG_24C, 1u8);
            fake.target_unit = fx.target_addr();
            fake.is_safe_from_2f0 = false;
            fake.goal_tile = 0x3333_0000;
            fake.habitat_ptr = fx.habitat_addr();
            fake.habitat_is_tank = true;
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTGUEST));
        },
        |g| { live_support::real_avoid_check_done(g); 0 },
        |g| { g.avoid_check_done(); 0 },
    );

    // decide: caught guest returns early
    compare_case(
        &mut failures,
        "avoid.decide.caught_guest",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + UNIT_CAUGHT_FLAG_25C, 1u8);
            fake.goal_id = 1;
            fake.get_avoid_path_30c = true;
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTGUEST));
        },
        |g| { live_support::real_avoid_decide(g); 0 },
        |g| { g.avoid_decide(); 0 },
    );

    // decide: animal runs from predator + enters preattack
    compare_case(
        &mut failures,
        "avoid.decide.animal_preattack",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            fake.goal_id = 9;
            fake.goal_tile = 0;
            fake.get_avoid_path_30c = true;
            fake.go_to_dest = true;
            fake.target_unit = fx.target_addr();
            fake.friendly_chase = false;
            fake.is_preattack = true;
            fake.within_preattack_range = true;
            fake.sub_type = 0x12;
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTANIMAL));
        },
        |g| { live_support::real_avoid_decide(g); 0 },
        |g| { g.avoid_decide(); 0 },
    );

    // decide: animal preattack finished (flag_19=1, sub_type=0) -> flag_18=1
    compare_case(
        &mut failures,
        "avoid.decide.animal_preattack_done",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            save_to_memory(fx.goal.0 + goal_offsets::FLAG_19, 1u8);
            fake.goal_id = 0;
            fake.target_unit = fx.target_addr();
            fake.friendly_chase = false;
            fake.is_preattack = true;
            fake.sub_type = 0;
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTANIMAL));
        },
        |g| { live_support::real_avoid_decide(g); 0 },
        |g| { g.avoid_decide(); 0 },
    );

    // complete -> exitTank (guest in tank, not caught)
    compare_case(
        &mut failures,
        "avoid.complete.guest_in_tank",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + UNIT_AVOID_FLAG_24C, 1u8);
            fake.habitat_ptr = fx.habitat_addr();
            fake.habitat_is_tank = true;
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTGUEST));
        },
        |g| { live_support::real_avoid_complete(g); 0 },
        |g| { g.avoid_complete(); 0 },
    );

    // exitTank: guest in non-tank habitat -> no-op
    compare_case(
        &mut failures,
        "avoid.exitTank.not_tank",
        ChaseGoalClass::Avoid,
        |fx, fake| {
            save_to_memory(fx.unit_addr() + UNIT_AVOID_FLAG_24C, 1u8);
            fake.habitat_ptr = fx.habitat_addr();
            fake.habitat_is_tank = false;
            fake.cast_pairs.push((fx.unit_type_addr(), b + RVA_TAG_ZTGUEST));
        },
        |g| { live_support::real_avoid_exit_tank(g); 0 },
        |g| { g.avoid_exit_tank(); 0 },
    );

    // Verify guest flag 0x339 offset is covered (suppress unused warning if any)
    let _ = (AIMGR_CLOCK, ENTITY_CHASE_TIME, GUEST_FLAG_339);

    finish_test(test_name, failures, failure_log)
}
