//! `ZTGoalChase`, `ZTGoalChaseAnimal`, and `ZTGoalAvoid`: the chasing and predator-avoidance goals (`0x74`, sub `0xd`,
//! and `0x75`), `BFGoal`/`BFSubGoal` subclasses built by `ZTGoalFactory::create` and `ZTGoalFactory::createSub`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place.
//! - `ZTGoalChase`: `0x1c` bytes (`BFGoal` + `animal` at `+0x14` + `preattack_started` at `+0x18` + `preattack_done`
//!   at `+0x19`).
//! - `ZTGoalChaseAnimal`: `0x18` bytes (`BFSubGoal` + `staff` at `+0x14`).
//! - `ZTGoalAvoid`: `0x1c` bytes (`BFGoal` + `unit` at `+0x14` + `preattack_done` at `+0x18` + `preattack_started` at
//!   `+0x19`).
//!
//! `ZTGoalAvoid::init` (`0x0043eb4f`, `MOV AL, 1; RET`) is only 3 bytes with `ZTUnit::getRandomOK` immediately at
//! `0x0043eb52` (an ICF-merged stub shared by 17 `ZTGoal*` vtables), so it cannot take a 5-byte detour and stays
//! vanilla.

use std::ffi::c_void;

use glam::IVec3;
use openzt_detour::{
    generated::{
        bfaimgr::F_RANDOM_WALK as BFAIMGR_F_RANDOM_WALK,
        bfentity::{
            GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE, SET_BS as BFENTITY_SET_BS,
            SET_BSNEW as BFENTITY_SET_BSNEW, SET_WORLD_POS as BFENTITY_SET_WORLD_POS,
        },
        bfunit::{
            GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_0 as BFUNIT_GO_TO_DEST_NAMED,
            GO_TO_DEST_SUB_0X4A8C55 as BFUNIT_GO_TO_DEST_SUB_NAMED,
        },
        ztanimal::{
            GET_FEEDING_PATH as ZTANIMAL_GET_FEEDING_PATH, GET_PATH_TO_TARGET as ZTANIMAL_GET_PATH_TO_TARGET,
            IS_PREATTACK as ZTANIMAL_IS_PREATTACK, SET_DYING as ZTANIMAL_SET_DYING,
            STOP_CHASE as ZTANIMAL_STOP_CHASE, WITHIN_PREATTACK_RANGE as ZTANIMAL_WITHIN_PREATTACK_RANGE,
        },
        ztgoalavoid::{
            CHECK_DONE as AVOID_CHECK_DONE, CONSTRUCTOR as AVOID_CONSTRUCTOR, DECIDE as AVOID_DECIDE,
            EXIT_TANK as AVOID_EXIT_TANK, GET_TYPE as AVOID_GET_TYPE,
        },
        ztgoalchase::{
            CHECK_DONE as CHASE_CHECK_DONE, COMPLETE as CHASE_COMPLETE, CONSTRUCTOR as CHASE_CONSTRUCTOR,
            DECIDE as CHASE_DECIDE, DONE_CAUGHT as CHASE_DONE_CAUGHT, GET_TYPE as CHASE_GET_TYPE,
            INIT as CHASE_INIT,
        },
        ztgoalchaseanimal::{
            CHECK_DONE as CHASE_ANIMAL_CHECK_DONE, COMPLETE as CHASE_ANIMAL_COMPLETE,
            CONSTRUCTOR as CHASE_ANIMAL_CONSTRUCTOR, DECIDE as CHASE_ANIMAL_DECIDE,
            GET_TYPE as CHASE_ANIMAL_GET_TYPE,
        },
        ztguest::F_GUEST_THOUGHT as ZTGUEST_F_GUEST_THOUGHT,
        ztunit::{
            FACE_TOWARD_TARGET_UNIT as ZTUNIT_FACE_TOWARD_TARGET_UNIT, F_WAS_CAUGHT as ZTUNIT_F_WAS_CAUGHT,
            GET_TARGET_UNIT as ZTUNIT_GET_TARGET_UNIT, IN_FRIENDLY_CHASE as ZTUNIT_IN_FRIENDLY_CHASE,
            IS_TARGET_UNIT_IN_RANGE as ZTUNIT_IS_TARGET_UNIT_IN_RANGE,
        },
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::new_owned_name,
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, VanillaString},
    ztaimgr::target_list::TargetList,
};

/// `ZTGoalChase` and `ZTGoalAvoid` are `0x1c` bytes; `ZTGoalChaseAnimal` is `0x18` bytes.
pub const CHASE_GOAL_SIZE: u32 = 0x1c;
pub const CHASE_ANIMAL_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;
pub const AVOID_GOAL_SIZE: u32 = 0x1c;

/// Local `FunctionDef` overrides for `generated.rs` entries whose signatures were mistyped in Ghidra (scalar-deleting
/// destructors returning `this` in `EAX`, the non-deleting `~ZTGoalChase` returning `()`, and `__fastcall` entries
/// retyped to `__thiscall`). Retyped in Ghidra; remove once `generated.rs` is regenerated.
const CHASE_DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x004a_4d98);
const CHASE_DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef::new(0x004a_4da2);
const CHASE_F_CAUGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef::new(0x004a_6043);
const CHASE_ANIMAL_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0050_d360);
const AVOID_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x004a_4dfd);
const AVOID_COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef::new(0x0061_ae0d);

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTAnimal*` (`Chase`), `ZTStaff*` (`ChaseAnimal`), or `ZTUnit*` (`Avoid`), or `0`.
    pub const SUBJECT: u32 = 0x14;
    /// `ZTGoalChase`: `preattack_started`; `ZTGoalAvoid`: `preattack_done`.
    pub const FLAG_18: u32 = 0x18;
    /// `ZTGoalChase`: `preattack_done`; `ZTGoalAvoid`: `preattack_started`.
    pub const FLAG_19: u32 = 0x19;
}

/// The three chasing/avoidance goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChaseGoalClass {
    Chase,
    ChaseAnimal,
    Avoid,
}

impl ChaseGoalClass {
    pub const ALL: [ChaseGoalClass; 3] = [ChaseGoalClass::Chase, ChaseGoalClass::ChaseAnimal, ChaseGoalClass::Avoid];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            ChaseGoalClass::Chase => 0x0023_2eec,
            ChaseGoalClass::ChaseAnimal => 0x0023_288c,
            ChaseGoalClass::Avoid => 0x0023_376c,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            ChaseGoalClass::Chase => 0x74,
            ChaseGoalClass::ChaseAnimal => 0xd,
            ChaseGoalClass::Avoid => 0x75,
        }
    }

    pub const fn size(self) -> u32 {
        match self {
            ChaseGoalClass::Chase => CHASE_GOAL_SIZE,
            ChaseGoalClass::ChaseAnimal => CHASE_ANIMAL_GOAL_SIZE,
            ChaseGoalClass::Avoid => AVOID_GOAL_SIZE,
        }
    }

    const fn cast_tag_rva(self) -> u32 {
        match self {
            ChaseGoalClass::Chase => RVA_TAG_ZTANIMAL,
            ChaseGoalClass::ChaseAnimal => RVA_TAG_ZTSTAFF,
            ChaseGoalClass::Avoid => RVA_TAG_ZTUNIT,
        }
    }
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_TAG_ZTSTAFF: u32 = 0x0023_8710;

/// Entity / unit / guest / animal / staff / AI manager field offsets.
const AIMGR_CLOCK: u32 = 0xec;
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_WORLD_POS: u32 = 0x114;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = 0x12c;
const ENTITY_CHASE_TIME: u32 = 0x138;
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

/// Vtable slot offsets on `BFEntityType`, `BFEntity`, `BFUnit`/`ZTUnit`, `ZTHabitat`, and `ZTAnimal`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const ENTITY_TYPE_SLOT_GET_TYPE_ID: u32 = 0x20;
const HABITAT_SLOT_IS_TANK: u32 = 0x20;
const ENTITY_SLOT_ADD_TO_MAP: u32 = 0x74;
const ENTITY_SLOT_REMOVE_FROM_MAP: u32 = 0x78;
const UNIT_SLOT_RESET_CC: u32 = 0xcc;
const UNIT_SLOT_CLEAR_GOAL: u32 = 0x174;
const UNIT_SLOT_STOP_OR_RESET_198: u32 = 0x198;
const UNIT_SLOT_SET_GOAL_1D8: u32 = 0x1d8;
const UNIT_SLOT_GET_HABITAT: u32 = 0x24c;
const UNIT_SLOT_ON_CAUGHT_258: u32 = 0x258;
const UNIT_SLOT_CAN_STOP_260: u32 = 0x260;
const GUEST_SLOT_CHECK_264: u32 = 0x264;
const ANIMAL_SLOT_PREATTACK_2D8: u32 = 0x2d8;
const UNIT_SLOT_IS_SAFE_FROM_2F0: u32 = 0x2f0;
const ANIMAL_SLOT_CAUGHT_TARGET_2F4: u32 = 0x2f4;
const UNIT_SLOT_GET_AVOID_PATH_30C: u32 = 0x30c;

/// Goal / sub-goal IDs and thought IDs.
const GOAL_SUB_TRANQ_ANIMAL: i32 = 0xe;
const GOAL_SUB_PREATTACK: i32 = 0x12;
const GOAL_EXIT_TANK: i32 = 0x7f;
const THOUGHT_CAUGHT_BY_ANIMAL: u32 = 0x2806;
const THOUGHT_EXIT_TANK_AVOID: u32 = 0x2948;

/// Behavior-set names used by these goals.
const BS_CHASE_PREY: &[u8] = b"bChasePrey";
const BS_CAUGHT_GUEST: &[u8] = b"bCaughtGuest";
const BS_CAUGHT_PREY: &[u8] = b"bCaughtPrey";
const BS_CAUGHT_EGG: &[u8] = b"bCaughtEgg";
const BS_EATEN_EGG: &[u8] = b"bEatenEgg";
const BS_CHASE_ANIMAL: &[u8] = b"bChaseAnimal";
const BS_FIRE_WEAPON: &[u8] = b"bFireWeapon";
const BS_RUN_FROM_PREDATOR: &[u8] = b"bRunFromPredator";

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
    type_casts_to(entity_type, tag_rva)
}

fn entity_type_id(entity: u32) -> i32 {
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(entity_type, ENTITY_TYPE_SLOT_GET_TYPE_ID) };
    unsafe { f(entity_type) }
}

fn entity_bs_name_eq(entity: u32, expected: &[u8]) -> bool {
    vanilla_string::object_bytes(entity + ENTITY_BS_NAME).as_slice() == expected
}

fn set_bs_with(entity: u32, name: &[u8], call_flag: i8, force: i8, clear_mode: i32, use_new: bool) {
    unsafe {
        let owned = new_owned_name(name);
        if use_new {
            BFENTITY_SET_BSNEW.hooked()(
                entity as *const u32,
                owned.begin as *const u32,
                owned.end as *const u32,
                owned.capacity as *const u32,
                call_flag,
                force,
                clear_mode,
            );
        } else {
            BFENTITY_SET_BS.hooked()(
                entity as *const u32,
                owned.begin as *const u32,
                owned.end as *const u32,
                owned.capacity as *const u32,
                call_flag,
                force,
                clear_mode,
            );
        }
    }
}

fn call_unit_stop_198(unit: u32, a1: u8, a2: u8, a3: u8) {
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u8, u8, u8)>(unit, UNIT_SLOT_STOP_OR_RESET_198)
    };
    unsafe { f(unit, a1, a2, a3) };
}

fn call_unit_clear_goal(unit: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, UNIT_SLOT_CLEAR_GOAL) };
    unsafe { f(unit) };
}

fn call_unit_bool_0(unit: u32, slot: u32) -> bool {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, slot) };
    low_byte_bool(unsafe { f(unit) })
}

fn call_unit_bool_1(unit: u32, slot: u32, arg: u32) -> bool {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, slot) };
    low_byte_bool(unsafe { f(unit, arg) })
}

/// Thin live-memory handle over a vanilla `ZTGoalChase`, `ZTGoalChaseAnimal`, or `ZTGoalAvoid` instance.
#[derive(Clone, Copy, Debug)]
pub struct ChaseGoal(pub u32);

impl ChaseGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn subject(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::SUBJECT)
    }

    fn flag_18(self) -> u8 {
        get_from_memory::<u8>(self.0 + goal_offsets::FLAG_18)
    }

    fn set_flag_18(self, value: u8) {
        save_to_memory(self.0 + goal_offsets::FLAG_18, value);
    }

    fn flag_19(self) -> u8 {
        get_from_memory::<u8>(self.0 + goal_offsets::FLAG_19)
    }

    fn set_flag_19(self, value: u8) {
        save_to_memory(self.0 + goal_offsets::FLAG_19, value);
    }

    pub fn construct(self, class: ChaseGoalClass, unit: u32, id: i32) -> *const u32 {
        self.as_bf_goal().construct_subclass(class.vtable_rva(), unit, id);
        if class == ChaseGoalClass::Avoid {
            self.set_flag_19(0);
            self.set_flag_18(0);
        }
        let subject = if entity_casts_to(unit, class.cast_tag_rva()) { unit } else { 0 };
        save_to_memory(self.0 + goal_offsets::SUBJECT, subject);
        self.0 as *const u32
    }

    pub fn destruct_chase_in_place(self) {
        save_to_memory(self.0, base() + ChaseGoalClass::Chase.vtable_rva());
        self.as_bf_goal().destruct_in_place();
    }

    pub fn scalar_deleting_destruct(self, flags: u8) -> *const u32 {
        self.as_bf_goal().scalar_deleting_destruct(flags)
    }

    // ---- ZTGoalChase -----------------------------------------------------------------------------------------------

    pub fn chase_init(self) -> bool {
        self.set_flag_18(0);
        self.set_flag_19(0);
        // Vanilla builds and immediately discards the stripped debug string "Started chasing".
        let goal_id = self.as_bf_goal().virtual_get_goal_id();
        let animal = self.subject();
        if animal != 0 {
            save_to_memory(animal + ANIMAL_TARGET_ID_2E4, goal_id);
            let ai_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTAIMGR);
            if ai_mgr != 0 {
                let clock = get_from_memory::<u32>(ai_mgr + AIMGR_CLOCK);
                save_to_memory(animal + ENTITY_CHASE_TIME, clock);
            }
        }
        true
    }

    pub fn chase_check_done(self) {
        let goal = self.as_bf_goal();
        if self.flag_18() != 0 && goal.virtual_get_sub_type() == 0 {
            self.set_flag_19(1);
        }
        let animal = self.subject();
        let target = unsafe { ZTUNIT_GET_TARGET_UNIT.hooked()(animal as *const u32) } as u32;
        if target == 0 {
            goal.virtual_set_done(true);
            return;
        }
        if self.flag_18() == 0 || self.flag_19() == 0 {
            let friendly = low_byte_bool(unsafe { ZTUNIT_IN_FRIENDLY_CHASE.hooked()(animal as *const u32) });
            if friendly || !unsafe { ZTANIMAL_IS_PREATTACK.hooked()(animal as *const u32, target as i32) } {
                self.set_flag_18(1);
                self.set_flag_19(1);
            }
        }
        if self.flag_18() == 0 && self.flag_19() == 0
            && unsafe { ZTANIMAL_WITHIN_PREATTACK_RANGE.hooked()(animal as *const u32, target as i32) }
        {
            self.set_flag_18(1);
            goal.virtual_reset_sub_target(GOAL_SUB_PREATTACK, 0, 0);
            goal.virtual_set_goal_tile(0);
            return;
        }
        if self.flag_19() != 0 && call_unit_bool_1(animal, ANIMAL_SLOT_CAUGHT_TARGET_2F4, target) {
            goal.virtual_set_done(true);
            return;
        }
        if TargetList::of_unit(animal).len() <= 1 {
            goal.virtual_set_goal_tile(0);
        }
    }

    pub fn chase_decide(self) {
        if self.flag_18() != 0 && self.flag_19() == 0 {
            return;
        }
        let goal = self.as_bf_goal();
        if goal.virtual_get_goal_tile() != 0 {
            return;
        }
        let animal = self.subject();
        let target = unsafe { ZTUNIT_GET_TARGET_UNIT.hooked()(animal as *const u32) } as u32;
        let got_path = if target != 0
            && entity_casts_to(target, RVA_TAG_ZTANIMAL)
            && get_from_memory::<u8>(target + ANIMAL_IS_EGG_395) != 0
        {
            let mut grid_pos = [0i32; 3];
            let pos_ptr = unsafe { BFENTITY_GET_GRID_POS.hooked()(target as *const u32, grid_pos.as_mut_ptr()) };
            low_byte_bool(unsafe { ZTANIMAL_GET_FEEDING_PATH.hooked()(animal as *const c_void, pos_ptr, 1) })
        } else {
            unsafe { ZTANIMAL_GET_PATH_TO_TARGET.hooked()(animal as *const u32) }
        };
        if got_path {
            let bs = VanillaString::from_bytes(BS_CHASE_PREY);
            let moved = unsafe { BFUNIT_GO_TO_DEST_NAMED.hooked()(animal as *const u32, bs.as_ptr(), 0, 1) };
            if moved {
                // Vanilla builds and immediately discards the stripped debug string "Chasing".
                return;
            }
        }
        unsafe { ZTANIMAL_STOP_CHASE.hooked()(animal as *const u32, true) };
    }

    pub fn chase_complete(self) {
        let animal = self.subject();
        if get_from_memory::<u8>(animal + ANIMAL_CAUGHT_FLAG_3A5) == 0 {
            unsafe { CHASE_F_CAUGHT.hooked()(self.0 as *const u32) };
            // Vanilla builds and immediately discards the stripped debug string "*Caught Prey*".
        } else if unsafe { CHASE_DONE_CAUGHT.hooked()(self.0 as *const u32) } {
            unsafe { ZTANIMAL_STOP_CHASE.hooked()(animal as *const u32, false) };
        }
    }

    pub fn chase_f_caught(self) {
        let animal = self.subject();
        let target = unsafe { ZTUNIT_GET_TARGET_UNIT.hooked()(animal as *const u32) } as u32;
        let guest = if entity_casts_to(target, RVA_TAG_ZTGUEST) { target } else { 0 };
        if target == 0 {
            unsafe { ZTANIMAL_STOP_CHASE.hooked()(animal as *const u32, false) };
            return;
        }
        let target_type_id = entity_type_id(target);
        let animal_type_id = entity_type_id(animal);
        if animal_type_id == target_type_id
            || get_from_memory::<u8>(target + UNIT_FLAG_20D) != 0
            || (guest != 0 && get_from_memory::<u8>(guest + GUEST_CAUGHT_FLAG_33B) != 0)
        {
            unsafe { ZTANIMAL_STOP_CHASE.hooked()(animal as *const u32, false) };
            return;
        }

        // Vanilla builds and immediately discards the stripped debug string "Caught prey".
        call_unit_stop_198(animal, 0, 0, 1);
        unsafe { ZTUNIT_FACE_TOWARD_TARGET_UNIT.hooked()(animal as *const u32) };

        let target_chaser_id = get_from_memory::<u32>(target + UNIT_CHASER_ID_22C);
        if guest != 0 {
            let animal_id = get_from_memory::<u32>(animal + ENTITY_ID);
            let already_handled = if target_chaser_id == animal_id {
                get_from_memory::<u8>(animal + ANIMAL_CAUGHT_FLAG_3A5) != 0
            } else {
                get_from_memory::<u8>(target + UNIT_CAUGHT_FLAG_25C) != 0
            };
            if already_handled {
                call_unit_clear_goal(animal);
                save_to_memory(animal + ANIMAL_CAUGHT_FLAG_3A5, 0u8);
                save_to_memory(animal + UNIT_FLAG_20D, 0u8);
                let reset_cc = unsafe {
                    virtual_method::<unsafe extern "thiscall" fn(u32, u8)>(animal, UNIT_SLOT_RESET_CC)
                };
                unsafe { reset_cc(animal, 1) };
                return;
            }

            call_unit_stop_198(target, 0, 0, 1);
            save_to_memory(target + UNIT_FLAG_20D, 1u8);
            save_to_memory(target + UNIT_CHASER_ID_22C, get_from_memory::<u32>(animal + ENTITY_ID));
            let on_caught = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32)>(animal, UNIT_SLOT_ON_CAUGHT_258)
            };
            unsafe { on_caught(animal) };
            unsafe { ZTUNIT_F_WAS_CAUGHT.hooked()(target as *const u32) };
            set_bs_with(animal, BS_CAUGHT_GUEST, 0, 1, 2, false);

            let animal_type = get_from_memory::<u32>(animal + ENTITY_TYPE);
            if type_casts_to(animal_type, RVA_TAG_ZTANIMAL)
                && get_from_memory::<u8>(animal_type + ANIMAL_TYPE_CARRY_GUEST_3D8) != 0
            {
                let remove_from_map = unsafe {
                    virtual_method::<unsafe extern "thiscall" fn(u32, u8)>(guest, ENTITY_SLOT_REMOVE_FROM_MAP)
                };
                unsafe { remove_from_map(guest, 0) };
                unsafe {
                    BFENTITY_SET_WORLD_POS.hooked()(guest as *const u32, (animal + ENTITY_WORLD_POS) as *const IVec3);
                }
                let add_to_map = unsafe {
                    virtual_method::<unsafe extern "thiscall" fn(u32)>(guest, ENTITY_SLOT_ADD_TO_MAP)
                };
                unsafe { add_to_map(guest) };
                save_to_memory(guest + ENTITY_ROTATION, get_from_memory::<u32>(animal + ENTITY_ROTATION));
            }

            save_to_memory(guest + GUEST_CAUGHT_FLAG_33B, 1u8);
            unsafe {
                ZTGUEST_F_GUEST_THOUGHT.hooked()(
                    guest as *const u32,
                    THOUGHT_CAUGHT_BY_ANIMAL,
                    animal as *const i32,
                    std::ptr::null(),
                );
            }
            save_to_memory(animal + ANIMAL_CAUGHT_FLAG_3A5, 1u8);
            save_to_memory(animal + UNIT_FLAG_20D, 1u8);
            return;
        }

        if entity_casts_to(target, RVA_TAG_ZTANIMAL) && get_from_memory::<u8>(target + ANIMAL_IS_EGG_395) != 0 {
            set_bs_with(target, BS_EATEN_EGG, 0, 1, 2, false);
            unsafe { ZTANIMAL_SET_DYING.hooked()(target as *const u32, true) };
            set_bs_with(animal, BS_CAUGHT_EGG, 0, 1, 2, false);
            save_to_memory(animal + ANIMAL_CAUGHT_FLAG_3A5, 1u8);
            return;
        }

        call_unit_stop_198(target, 0, 1, 1);
        save_to_memory(target + UNIT_FLAG_20D, 1u8);
        let ai_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTAIMGR);
        unsafe { BFAIMGR_F_RANDOM_WALK.hooked()(ai_mgr as *const u32, animal as *const i32) };
        let walk_pos: [u32; 3] = [
            get_from_memory::<u32>(animal + UNIT_RANDOM_WALK_POS),
            get_from_memory::<u32>(animal + UNIT_RANDOM_WALK_POS + 4),
            get_from_memory::<u32>(animal + UNIT_RANDOM_WALK_POS + 8),
        ];
        self.as_bf_goal().virtual_set_goal_target_pos(walk_pos.as_ptr() as u32);
        set_bs_with(animal, BS_CAUGHT_PREY, 0, 1, 2, false);
        save_to_memory(animal + ANIMAL_CAUGHT_FLAG_3A5, 1u8);
    }

    pub fn chase_done_caught(self) -> bool {
        let animal = self.subject();
        let target = unsafe { ZTUNIT_GET_TARGET_UNIT.hooked()(animal as *const u32) } as u32;
        let guest = if entity_casts_to(target, RVA_TAG_ZTGUEST) { target } else { 0 };
        if entity_bs_name_eq(animal, BS_CAUGHT_GUEST)
            || entity_bs_name_eq(animal, BS_CAUGHT_PREY)
            || entity_bs_name_eq(animal, BS_CAUGHT_EGG)
        {
            return false;
        }
        if guest == 0 {
            return true;
        }
        call_unit_bool_0(guest, UNIT_SLOT_CAN_STOP_260)
    }

    // ---- ZTGoalChaseAnimal -----------------------------------------------------------------------------------------

    pub fn chase_animal_check_done(self) {
        let goal = self.as_bf_goal();
        let staff = self.subject();
        let staff_type = get_from_memory::<u32>(staff + ENTITY_TYPE);
        let range = if type_casts_to(staff_type, RVA_TAG_ZTSTAFF) {
            get_from_memory::<i32>(staff_type + STAFF_TYPE_RANGE_1EC)
        } else {
            return;
        };
        if unsafe { ZTUNIT_IS_TARGET_UNIT_IN_RANGE.hooked()(staff as *const u32, range) } {
            goal.virtual_set_done(true);
            return;
        }
        let goal_tile = goal.virtual_get_goal_tile();
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(staff as *const u32) } as u32;
        if cur_tile == goal_tile {
            goal.virtual_set_goal_tile(0);
        }
    }

    pub fn chase_animal_decide(self) {
        let goal = self.as_bf_goal();
        if goal.virtual_get_goal_tile() != 0 {
            return;
        }
        let target = goal.virtual_get_target_entity();
        if target == 0 {
            goal.virtual_clear();
            return;
        }
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(target as *const u32) } as u32;
        if tile != 0 {
            let staff = self.subject();
            if unsafe { BFUNIT_GET_PATH_TILE.hooked()(staff as *const u32, tile as *const u32, true) } {
                let bs = VanillaString::from_bytes(BS_CHASE_ANIMAL);
                let _ = unsafe { BFUNIT_GO_TO_DEST_SUB_NAMED.hooked()(staff as *const u32, bs.as_ptr(), 0, 0) };
            }
        }
    }

    pub fn chase_animal_complete(self) {
        let goal = self.as_bf_goal();
        let staff = self.subject();
        call_unit_stop_198(staff, 0, 0, 1);
        unsafe { ZTUNIT_FACE_TOWARD_TARGET_UNIT.hooked()(staff as *const u32) };
        set_bs_with(staff, BS_FIRE_WEAPON, 0, 1, 2, true);
        // Vanilla builds and immediately discards the stripped debug string "Tranquilize Animal".
        let target_id = goal.virtual_get_goal_id();
        goal.virtual_reset_sub_target(GOAL_SUB_TRANQ_ANIMAL, target_id, 0);
    }

    // ---- ZTGoalAvoid -----------------------------------------------------------------------------------------------

    pub fn avoid_check_done(self) {
        let goal = self.as_bf_goal();
        let unit = self.subject();
        if get_from_memory::<u8>(unit + UNIT_CAUGHT_FLAG_25C) != 0 {
            if call_unit_bool_0(unit, UNIT_SLOT_CAN_STOP_260) {
                save_to_memory(unit + UNIT_CAUGHT_FLAG_25C, 0u8);
                call_unit_clear_goal(unit);
                save_to_memory(unit + UNIT_AVOID_FLAG_24C, 0u8);
                if entity_casts_to(unit, RVA_TAG_ZTGUEST) && !call_unit_bool_0(unit, GUEST_SLOT_CHECK_264) {
                    save_to_memory(unit + GUEST_FLAG_339, 1u8);
                }
            }
            return;
        }

        let target = unsafe { ZTUNIT_GET_TARGET_UNIT.hooked()(unit as *const u32) } as u32;
        let is_safe = target == 0 || call_unit_bool_1(unit, UNIT_SLOT_IS_SAFE_FROM_2F0, target);
        if is_safe && call_unit_bool_0(unit, UNIT_SLOT_CAN_STOP_260) {
            call_unit_clear_goal(unit);
            // Vanilla builds and discards the stripped debug string "Stopping Avoiding" when unit+0x24c != 0.
            save_to_memory(unit + UNIT_AVOID_FLAG_24C, 0u8);
            if target != 0
                && entity_casts_to(target, RVA_TAG_ZTANIMAL)
                && get_from_memory::<u32>(target + ANIMAL_TARGET_ID_2E4) == get_from_memory::<u32>(unit + ENTITY_ID)
                && low_byte_bool(unsafe { ZTUNIT_IN_FRIENDLY_CHASE.hooked()(unit as *const u32) })
            {
                let on_caught = unsafe {
                    virtual_method::<unsafe extern "thiscall" fn(u32)>(target, UNIT_SLOT_ON_CAUGHT_258)
                };
                unsafe { on_caught(target) };
            }
            save_to_memory(unit + UNIT_CHASER_ID_22C, 0u32);
            if entity_casts_to(unit, RVA_TAG_ZTGUEST) && !call_unit_bool_0(unit, GUEST_SLOT_CHECK_264) {
                save_to_memory(unit + GUEST_FLAG_339, 1u8);
            }
            return;
        }

        if TargetList::of_unit(unit).len() <= 1 {
            if goal.virtual_get_goal_tile() != 0 {
                unsafe { AVOID_EXIT_TANK.hooked()(self.0 as *const u32) };
            }
            goal.virtual_set_goal_tile(0);
        }
    }

    pub fn avoid_decide(self) {
        let goal = self.as_bf_goal();
        let unit = self.subject();
        if entity_casts_to(unit, RVA_TAG_ZTGUEST) && get_from_memory::<u8>(unit + UNIT_CAUGHT_FLAG_25C) != 0 {
            return;
        }
        if goal.virtual_get_goal_id() != 0
            && goal.virtual_get_goal_tile() == 0
            && call_unit_bool_0(unit, UNIT_SLOT_GET_AVOID_PATH_30C)
        {
            let bs = VanillaString::from_bytes(BS_RUN_FROM_PREDATOR);
            let _moved = unsafe { BFUNIT_GO_TO_DEST_NAMED.hooked()(unit as *const u32, bs.as_ptr(), 0, 1) };
            // If moved, vanilla builds and immediately discards the stripped debug string "Avoiding Predator".
        }

        let unit = self.subject();
        if !entity_casts_to(unit, RVA_TAG_ZTANIMAL) {
            return;
        }
        let target = unsafe { ZTUNIT_GET_TARGET_UNIT.hooked()(unit as *const u32) } as u32;
        if self.flag_19() == 0 || self.flag_18() == 0 {
            let friendly = low_byte_bool(unsafe { ZTUNIT_IN_FRIENDLY_CHASE.hooked()(unit as *const u32) });
            if friendly || !unsafe { ZTANIMAL_IS_PREATTACK.hooked()(unit as *const u32, target as i32) } {
                self.set_flag_19(1);
                self.set_flag_18(1);
            }
        }
        if target != 0
            && self.flag_19() == 0
            && self.flag_18() == 0
            && unsafe { ZTANIMAL_WITHIN_PREATTACK_RANGE.hooked()(unit as *const u32, target as i32) }
        {
            self.set_flag_19(1);
            self.set_flag_18(0);
            goal.virtual_reset_sub_target(GOAL_SUB_PREATTACK, 0, 0);
            let preattack_fn = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32, u8, u8)>(unit, ANIMAL_SLOT_PREATTACK_2D8)
            };
            unsafe { preattack_fn(unit, 0, 1) };
        }
        if self.flag_19() != 0 && goal.virtual_get_sub_type() == 0 {
            self.set_flag_18(1);
        }
    }

    pub fn avoid_complete(self) {
        unsafe { AVOID_EXIT_TANK.hooked()(self.0 as *const u32) };
    }

    pub fn avoid_exit_tank(self) {
        let unit = self.subject();
        if !entity_casts_to(unit, RVA_TAG_ZTGUEST) {
            return;
        }
        let get_habitat = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, UNIT_SLOT_GET_HABITAT)
        };
        let habitat = unsafe { get_habitat(unit) };
        if habitat == 0 {
            return;
        }
        let is_tank = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, HABITAT_SLOT_IS_TANK)
        };
        if !low_byte_bool(unsafe { is_tank(habitat) }) || get_from_memory::<u8>(unit + UNIT_CAUGHT_FLAG_25C) != 0 {
            return;
        }
        call_unit_stop_198(unit, 1, 1, 1);
        unsafe {
            ZTGUEST_F_GUEST_THOUGHT.hooked()(
                unit as *const u32,
                THOUGHT_EXIT_TANK_AVOID,
                std::ptr::null(),
                std::ptr::null(),
            );
        }
        let set_goal = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, i32, i32)>(unit, UNIT_SLOT_SET_GOAL_1D8)
        };
        unsafe { set_goal(unit, GOAL_EXIT_TANK, 0) };
        save_to_memory(unit + UNIT_AVOID_FLAG_24C, 0u8);
    }
}

#[detour_mod]
mod chase_detours {
    use super::*;

    #[detour(CHASE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        ChaseGoal(this as u32).construct(ChaseGoalClass::Chase, unit as u32, id)
    }

    #[detour(CHASE_DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_0(this: *const u32, flags: u8) -> *const u32 {
        ChaseGoal(this as u32).destruct_chase_in_place();
        unsafe { BFGoal::release_if_deleting(this as u32, flags) };
        this
    }

    #[detour(CHASE_DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_1(this: *const u32) {
        ChaseGoal(this as u32).destruct_chase_in_place();
    }

    #[detour(CHASE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        ChaseGoalClass::Chase.goal_type()
    }

    #[detour(CHASE_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        ChaseGoal(this as u32).chase_init()
    }

    #[detour(CHASE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        ChaseGoal(this as u32).chase_check_done();
    }

    #[detour(CHASE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        ChaseGoal(this as u32).chase_decide();
    }

    #[detour(CHASE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        ChaseGoal(this as u32).chase_complete();
    }

    #[detour(CHASE_F_CAUGHT)]
    unsafe extern "thiscall" fn f_caught(this: *const u32) {
        ChaseGoal(this as u32).chase_f_caught();
    }

    #[detour(CHASE_DONE_CAUGHT)]
    unsafe extern "thiscall" fn done_caught(this: *const u32) -> bool {
        ChaseGoal(this as u32).chase_done_caught()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalChase::ZTGoalChase", super::CHASE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalChase::~ZTGoalChase_0", super::CHASE_DESTRUCTOR_0_DETOUR.is_enabled()),
                ("ZTGoalChase::~ZTGoalChase_1", super::CHASE_DESTRUCTOR_1_DETOUR.is_enabled()),
                ("ZTGoalChase::getType", super::CHASE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalChase::init", super::CHASE_INIT_DETOUR.is_enabled()),
                ("ZTGoalChase::checkDone", super::CHASE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalChase::decide", super::CHASE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalChase::complete", super::CHASE_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalChase::fCaught", super::CHASE_F_CAUGHT_DETOUR.is_enabled()),
                ("ZTGoalChase::doneCaught", super::CHASE_DONE_CAUGHT_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::CHASE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor_0(this: u32, flags: u8) -> u32 {
            unsafe { super::CHASE_DESTRUCTOR_0_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn destructor_1(this: u32) {
            unsafe { super::CHASE_DESTRUCTOR_1_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::CHASE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::CHASE_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::CHASE_CHECK_DONE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::CHASE_DECIDE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::CHASE_COMPLETE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn f_caught(this: u32) {
            unsafe { super::CHASE_F_CAUGHT_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn done_caught(this: u32) -> bool {
            unsafe { super::CHASE_DONE_CAUGHT_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod chase_animal_detours {
    use super::*;

    #[detour(CHASE_ANIMAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        ChaseGoal(this as u32).construct(ChaseGoalClass::ChaseAnimal, unit as u32, id)
    }

    #[detour(CHASE_ANIMAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        ChaseGoal(this as u32).scalar_deleting_destruct(flags)
    }

    #[detour(CHASE_ANIMAL_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        ChaseGoalClass::ChaseAnimal.goal_type()
    }

    #[detour(CHASE_ANIMAL_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        ChaseGoal(this as u32).chase_animal_check_done();
    }

    #[detour(CHASE_ANIMAL_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        ChaseGoal(this as u32).chase_animal_decide();
    }

    #[detour(CHASE_ANIMAL_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        ChaseGoal(this as u32).chase_animal_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalChaseAnimal::ZTGoalChaseAnimal", super::CHASE_ANIMAL_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalChaseAnimal::~ZTGoalChaseAnimal", super::CHASE_ANIMAL_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalChaseAnimal::getType", super::CHASE_ANIMAL_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalChaseAnimal::checkDone", super::CHASE_ANIMAL_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalChaseAnimal::decide", super::CHASE_ANIMAL_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalChaseAnimal::complete", super::CHASE_ANIMAL_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::CHASE_ANIMAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::CHASE_ANIMAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::CHASE_ANIMAL_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::CHASE_ANIMAL_CHECK_DONE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::CHASE_ANIMAL_DECIDE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::CHASE_ANIMAL_COMPLETE_DETOUR.call(this as *const u32) };
        }
    }
}

#[detour_mod]
mod avoid_detours {
    use super::*;

    #[detour(AVOID_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        ChaseGoal(this as u32).construct(ChaseGoalClass::Avoid, unit as u32, id)
    }

    #[detour(AVOID_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        ChaseGoal(this as u32).scalar_deleting_destruct(flags)
    }

    #[detour(AVOID_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        ChaseGoalClass::Avoid.goal_type()
    }

    #[detour(AVOID_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        ChaseGoal(this as u32).avoid_check_done();
    }

    #[detour(AVOID_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        ChaseGoal(this as u32).avoid_decide();
    }

    #[detour(AVOID_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        ChaseGoal(this as u32).avoid_complete();
    }

    #[detour(AVOID_EXIT_TANK)]
    unsafe extern "thiscall" fn exit_tank(this: *const u32) {
        ChaseGoal(this as u32).avoid_exit_tank();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalAvoid::ZTGoalAvoid", super::AVOID_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalAvoid::~ZTGoalAvoid", super::AVOID_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalAvoid::getType", super::AVOID_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalAvoid::checkDone", super::AVOID_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalAvoid::decide", super::AVOID_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalAvoid::complete", super::AVOID_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalAvoid::exitTank", super::AVOID_EXIT_TANK_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::AVOID_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::AVOID_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::AVOID_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::AVOID_CHECK_DONE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::AVOID_DECIDE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::AVOID_COMPLETE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn exit_tank(this: u32) {
            unsafe { super::AVOID_EXIT_TANK_DETOUR.call(this as *const u32) };
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { chase_detours::init_detours() } {
        error!("Failed to initialise ZTGoalChase detours: {e:?}");
    }
    if let Err(e) = unsafe { chase_animal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalChaseAnimal detours: {e:?}");
    }
    if let Err(e) = unsafe { avoid_detours::init_detours() } {
        error!("Failed to initialise ZTGoalAvoid detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(chase_detours::test_real::status());
        out.extend(chase_animal_detours::test_real::status());
        out.extend(avoid_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw(class: ChaseGoalClass) -> ChaseGoal {
        let size = class.size();
        let ptr = unsafe { OPERATOR_NEW.original()(size) } as u32;
        for offset in (0..size).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        ChaseGoal(ptr)
    }

    pub(crate) fn free_raw(goal: ChaseGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: ChaseGoalClass, unit: u32, id: i32) -> ChaseGoal {
        let goal = allocate_raw(class);
        let ret = match class {
            ChaseGoalClass::Chase => chase_detours::test_real::constructor(goal.0, unit, id),
            ChaseGoalClass::ChaseAnimal => chase_animal_detours::test_real::constructor(goal.0, unit, id),
            ChaseGoalClass::Avoid => avoid_detours::test_real::constructor(goal.0, unit, id),
        };
        assert_eq!(ret, goal.0);
        goal
    }

    pub(crate) fn build_port(class: ChaseGoalClass, unit: u32, id: i32) -> ChaseGoal {
        let goal = allocate_raw(class);
        goal.construct(class, unit, id);
        goal
    }

    pub(crate) fn real_destruct(class: ChaseGoalClass, goal: ChaseGoal, flags: u8) -> u32 {
        match class {
            ChaseGoalClass::Chase => chase_detours::test_real::destructor_0(goal.0, flags),
            ChaseGoalClass::ChaseAnimal => chase_animal_detours::test_real::destructor(goal.0, flags),
            ChaseGoalClass::Avoid => avoid_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: ChaseGoalClass, goal: ChaseGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                ChaseGoalClass::Chase => CHASE_DESTRUCTOR_0.hooked()(goal.0 as *const u32, flags) as u32,
                ChaseGoalClass::ChaseAnimal => CHASE_ANIMAL_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                ChaseGoalClass::Avoid => AVOID_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_chase_destruct_1(goal: ChaseGoal) {
        chase_detours::test_real::destructor_1(goal.0);
    }

    pub(crate) fn hooked_chase_destruct_1(goal: ChaseGoal) {
        unsafe { CHASE_DESTRUCTOR_1.hooked()(goal.0 as *const u32) };
    }

    pub(crate) fn real_get_type(class: ChaseGoalClass, goal: ChaseGoal) -> i32 {
        match class {
            ChaseGoalClass::Chase => chase_detours::test_real::get_type(goal.0),
            ChaseGoalClass::ChaseAnimal => chase_animal_detours::test_real::get_type(goal.0),
            ChaseGoalClass::Avoid => avoid_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_chase_init(goal: ChaseGoal) -> bool {
        chase_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_chase_check_done(goal: ChaseGoal) {
        chase_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_chase_decide(goal: ChaseGoal) {
        chase_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_chase_complete(goal: ChaseGoal) {
        chase_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_chase_f_caught(goal: ChaseGoal) {
        chase_detours::test_real::f_caught(goal.0);
    }

    pub(crate) fn real_chase_done_caught(goal: ChaseGoal) -> bool {
        chase_detours::test_real::done_caught(goal.0)
    }

    pub(crate) fn real_chase_animal_check_done(goal: ChaseGoal) {
        chase_animal_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_chase_animal_decide(goal: ChaseGoal) {
        chase_animal_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_chase_animal_complete(goal: ChaseGoal) {
        chase_animal_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_avoid_check_done(goal: ChaseGoal) {
        avoid_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_avoid_decide(goal: ChaseGoal) {
        avoid_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_avoid_complete(goal: ChaseGoal) {
        avoid_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_avoid_exit_tank(goal: ChaseGoal) {
        avoid_detours::test_real::exit_tank(goal.0);
    }
}
