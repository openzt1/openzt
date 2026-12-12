//! Rescue goals: `ZTGoalCaptureAnimal` (main goal id `111` / `0x6f`, `0x18` bytes, `BFGoal` subclass),
//! `ZTGoalTranqAnimal` (sub-goal id `14` / `0xe`, `0x18` bytes, `BFSubGoal` subclass), and `ZTGoalRetrieveAnimal`
//! (sub-goal id `15` / `0xf`, `0x18` bytes, `BFSubGoal` subclass).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables (`CaptureAnimal` `0x00633a14`, `TranqAnimal` `0x0063299c`, `RetrieveAnimal` `0x00632a24`), so each class
//! keeps its layout and the Rust bodies run in place. All three cache the owning `ZTStaff*` at `+0x14` (`0` unless the
//! unit passes `isCastClass(CAST_ZTStaff)`).

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfcoggoal::CLEAR as BFCOGGOAL_CLEAR,
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        bfunit::{GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_SUB_0X4A8C55 as BFUNIT_GO_TO_DEST_SUB_NAMED},
        ztanimal::{BOX as ZTANIMAL_BOX, CAN_CAPTURE as ZTANIMAL_CAN_CAPTURE, STOP_CHASE as ZTANIMAL_STOP_CHASE},
        ztgoalcaptureanimal::{
            ABORT as CAPTURE_ANIMAL_ABORT, CHECK_DONE as CAPTURE_ANIMAL_CHECK_DONE,
            COMPLETE as CAPTURE_ANIMAL_COMPLETE, CONSTRUCTOR as CAPTURE_ANIMAL_CONSTRUCTOR,
            GET_TYPE as CAPTURE_ANIMAL_GET_TYPE, INIT as CAPTURE_ANIMAL_INIT,
        },
        ztgoalretrieveanimal::{
            CHECK_DONE as RETRIEVE_ANIMAL_CHECK_DONE, COMPLETE as RETRIEVE_ANIMAL_COMPLETE,
            CONSTRUCTOR as RETRIEVE_ANIMAL_CONSTRUCTOR, DECIDE as RETRIEVE_ANIMAL_DECIDE,
            GET_TYPE as RETRIEVE_ANIMAL_GET_TYPE,
        },
        ztgoaltranqanimal::{
            CHECK_DONE as TRANQ_ANIMAL_CHECK_DONE, COMPLETE as TRANQ_ANIMAL_COMPLETE,
            CONSTRUCTOR as TRANQ_ANIMAL_CONSTRUCTOR, GET_TYPE as TRANQ_ANIMAL_GET_TYPE,
        },
        ztunit::IS_TARGET_UNIT_IN_RANGE as ZTUNIT_IS_TARGET_UNIT_IN_RANGE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, UNIT_COG_GOAL_OFFSET},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, VanillaString},
};

/// Vtable RVAs (`va - 0x00400000`).
pub const CAPTURE_ANIMAL_VTABLE_RVA: u32 = 0x0023_3a14;
pub const TRANQ_ANIMAL_VTABLE_RVA: u32 = 0x0023_299c;
pub const RETRIEVE_ANIMAL_VTABLE_RVA: u32 = 0x0023_2a24;

/// Allocation size of all three goal classes (`BFGoal` `0x14` + `ZTStaff*` `0x4`).
pub const CAPTURE_ANIMAL_GOAL_SIZE: u32 = 0x18;
pub const TRANQ_ANIMAL_GOAL_SIZE: u32 = 0x18;
pub const RETRIEVE_ANIMAL_GOAL_SIZE: u32 = 0x18;

/// Goal type ids.
pub const CAPTURE_ANIMAL_GOAL_TYPE: i32 = 0x6f;
pub const CHASE_ANIMAL_SUB_GOAL_TYPE: i32 = 0xd;
pub const TRANQ_ANIMAL_GOAL_TYPE: i32 = 0xe;
pub const RETRIEVE_ANIMAL_GOAL_TYPE: i32 = 0xf;

/// Local `FunctionDef` overrides for entries mistyped in `generated.rs` (surfaced for Ghidra retype and next
/// `generated.rs` regeneration):
/// - All three scalar-deleting destructors jump to `FUN_0050d3bd` / `FUN_0050daf0` / `FUN_004a13c3`
///   (`MOV EAX, ESI; POP ESI; RET 4`), returning `this` in `EAX` (typed `()` in `generated.rs`).
pub(crate) const CAPTURE_ANIMAL_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0050_d3a6);
pub(crate) const TRANQ_ANIMAL_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0050_dad3);
pub(crate) const RETRIEVE_ANIMAL_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x004a_13a6);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTStaff*`, or `0` if `unit` fails `isCastClass(CAST_ZTStaff)`.
    pub const TYPED_UNIT: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTSTAFF: u32 = 0x0023_8710;

/// Entity / animal / animal-type field offsets.
const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_TYPE_128: u32 = 0x128;
const ANIMAL_TYPE_TRANQ_DURATION_248: u32 = 0x248;
const ANIMAL_TRANQ_TIMER_2C0: u32 = 0x2c0;
const ANIMAL_TRANQ_ELAPSED_300: u32 = 0x300;
const ANIMAL_IS_TRANQED_393: u32 = 0x393;
const ANIMAL_FLAG_3A5: u32 = 0x3a5;

/// Virtual table slot offsets.
const ENTITY_TYPE_IS_CAST_CLASS_1C: u32 = 0x1c;
const UNIT_STOP_174: u32 = 0x174;
const STAFF_END_CAPTURE_31C: u32 = 0x31c;
const STAFF_POST_TRANQ_320: u32 = 0x320;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_IS_CAST_CLASS_1C) };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    type_casts_to(get_from_memory::<u32>(entity + ENTITY_TYPE_128), tag_rva)
}

fn call_unit_slot_0(unit: u32, slot: u32) {
    if unit == 0 {
        return;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, slot) };
    unsafe { f(unit) };
}

// ============================================================================
// ZTGoalCaptureAnimal (main goal id 111 / 0x6f, BFGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalCaptureAnimal` instance.
#[derive(Clone, Copy, Debug)]
pub struct CaptureAnimalGoal(pub u32);

impl CaptureAnimalGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn staff(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalCaptureAnimal::ZTGoalCaptureAnimal(unit, id)` (`0x0050d62b`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(CAPTURE_ANIMAL_VTABLE_RVA, unit, goal_id);
        let staff = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTSTAFF) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, staff);
        this
    }

    /// `ZTGoalCaptureAnimal::~ZTGoalCaptureAnimal(flags)` (`0x0050d3a6`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalCaptureAnimal::getType()` (`0x0050cf55`).
    pub fn get_type(self) -> i32 {
        CAPTURE_ANIMAL_GOAL_TYPE
    }

    /// `ZTGoalCaptureAnimal::init()` (`0x0050d5dc`).
    pub fn init(self) -> bool {
        let goal = self.as_bf_goal();
        let target = goal.virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            return false;
        }
        let sub_id = if get_from_memory::<u8>(target + ANIMAL_IS_TRANQED_393) == 0 {
            CHASE_ANIMAL_SUB_GOAL_TYPE
        } else {
            RETRIEVE_ANIMAL_GOAL_TYPE
        };
        let target_id = goal.virtual_get_goal_id();
        goal.virtual_reset_sub_target(sub_id, target_id, 0);
        true
    }

    /// `ZTGoalCaptureAnimal::checkDone()` (`0x0050cf14`).
    pub fn check_done(self) {
        let goal = self.as_bf_goal();
        let target = goal.virtual_get_target_entity();
        if target != 0 && entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            let staff = self.staff();
            if unsafe { ZTANIMAL_CAN_CAPTURE.hooked()(target as *const c_void, staff as i32) } {
                return;
            }
        }
        goal.virtual_set_done(true);
    }

    /// `ZTGoalCaptureAnimal::abort()` (`0x0050d429`).
    pub fn abort(self) {
        call_unit_slot_0(self.staff(), STAFF_END_CAPTURE_31C);
    }

    /// `ZTGoalCaptureAnimal::complete()` (`0x0050d434`).
    pub fn complete(self) {
        call_unit_slot_0(self.staff(), UNIT_STOP_174);
        call_unit_slot_0(self.staff(), STAFF_END_CAPTURE_31C);
    }
}

// ============================================================================
// ZTGoalTranqAnimal (sub-goal id 14 / 0xe, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalTranqAnimal` instance.
#[derive(Clone, Copy, Debug)]
pub struct TranqAnimalGoal(pub u32);

impl TranqAnimalGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn staff(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalTranqAnimal::ZTGoalTranqAnimal(unit, id)` (`0x0050da68`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(TRANQ_ANIMAL_VTABLE_RVA, unit, goal_id);
        let staff = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTSTAFF) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, staff);
        this
    }

    /// `ZTGoalTranqAnimal::~ZTGoalTranqAnimal(flags)` (`0x0050dad3`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalTranqAnimal::getType()` (`0x0050da62`).
    pub fn get_type(self) -> i32 {
        TRANQ_ANIMAL_GOAL_TYPE
    }

    /// `ZTGoalTranqAnimal::checkDone()` (`0x0050da26`).
    pub fn check_done(self) {
        let staff = self.staff();
        if staff != 0 && vanilla_string::object_bytes(staff + ENTITY_BS_NAME_54) == b"bFireWeapon" {
            return;
        }
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalTranqAnimal::complete()` (`0x0050dd6e`).
    pub fn complete(self) {
        let goal = self.as_bf_goal();
        let target = goal.virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            goal.virtual_clear();
            return;
        }

        let entity_type = get_from_memory::<u32>(target + ENTITY_TYPE_128);
        let animal_type = if entity_type != 0 && type_casts_to(entity_type, RVA_TAG_ZTANIMAL) {
            entity_type
        } else {
            0
        };

        let flag_3a5 = get_from_memory::<u8>(target + ANIMAL_FLAG_3A5);
        save_to_memory::<u8>(target + ANIMAL_IS_TRANQED_393, 1);
        if flag_3a5 == 0 {
            unsafe {
                ZTANIMAL_STOP_CHASE.hooked()(target as *const u32, true);
                BFCOGGOAL_CLEAR.hooked()((target + UNIT_COG_GOAL_OFFSET) as *const c_void);
            }
        }

        let tranq_duration = if animal_type != 0 {
            get_from_memory::<u32>(animal_type + ANIMAL_TYPE_TRANQ_DURATION_248)
        } else {
            0
        };
        save_to_memory::<u32>(target + ANIMAL_TRANQ_ELAPSED_300, 0);
        save_to_memory::<u32>(target + ANIMAL_TRANQ_TIMER_2C0, tranq_duration);

        call_unit_slot_0(self.staff(), STAFF_POST_TRANQ_320);

        let staff = self.staff();
        if !unsafe { ZTANIMAL_CAN_CAPTURE.hooked()(target as *const c_void, staff as i32) } {
            goal.virtual_clear();
            return;
        }

        // Skips the stripped debug string `"Retrieve Animal"` that vanilla builds and discards.
        let target_id = goal.virtual_get_goal_id();
        goal.virtual_reset_sub_target(RETRIEVE_ANIMAL_GOAL_TYPE, target_id, 0);
    }
}

// ============================================================================
// ZTGoalRetrieveAnimal (sub-goal id 15 / 0xf, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalRetrieveAnimal` instance.
#[derive(Clone, Copy, Debug)]
pub struct RetrieveAnimalGoal(pub u32);

impl RetrieveAnimalGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn staff(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalRetrieveAnimal::ZTGoalRetrieveAnimal(unit, id)` (`0x0050dc0d`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(RETRIEVE_ANIMAL_VTABLE_RVA, unit, goal_id);
        let staff = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTSTAFF) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, staff);
        this
    }

    /// `ZTGoalRetrieveAnimal::~ZTGoalRetrieveAnimal(flags)` (`0x004a13a6`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalRetrieveAnimal::getType()` (`0x0050d33f`).
    pub fn get_type(self) -> i32 {
        RETRIEVE_ANIMAL_GOAL_TYPE
    }

    /// `ZTGoalRetrieveAnimal::checkDone()` (`0x0050d2d8`).
    pub fn check_done(self) {
        let goal = self.as_bf_goal();
        let target = goal.virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            goal.virtual_clear();
            return;
        }
        if get_from_memory::<u8>(target + ANIMAL_IS_TRANQED_393) == 0 {
            let target_id = goal.virtual_get_goal_id();
            goal.virtual_reset_sub_target(CHASE_ANIMAL_SUB_GOAL_TYPE, target_id, 0);
            return;
        }
        let staff = self.staff();
        if unsafe { ZTUNIT_IS_TARGET_UNIT_IN_RANGE.hooked()(staff as *const u32, 1) } {
            goal.virtual_set_done(true);
            return;
        }
        let goal_tile = goal.virtual_get_goal_tile();
        let staff_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.staff() as *const u32) as u32 };
        if staff_tile == goal_tile {
            goal.virtual_set_goal_tile(0);
        }
    }

    /// `ZTGoalRetrieveAnimal::decide()` (`0x0050d345`).
    pub fn decide(self) {
        let goal = self.as_bf_goal();
        if goal.virtual_get_goal_tile() != 0 {
            return;
        }
        let target = goal.virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            goal.virtual_clear();
            return;
        }
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(target as *const u32) };
        let staff = self.staff();
        if !unsafe { BFUNIT_GET_PATH_TILE.hooked()(staff as *const u32, tile as *const u32, true) } {
            return;
        }
        let bs = VanillaString::new("bRetrieveAnimal");
        let staff = self.staff();
        unsafe {
            BFUNIT_GO_TO_DEST_SUB_NAMED.hooked()(staff as *const u32, bs.as_ptr() as *const u32, 1, 0);
        }
    }

    /// `ZTGoalRetrieveAnimal::complete()` (`0x0050df5d`).
    pub fn complete(self) {
        let goal = self.as_bf_goal();
        let target = goal.virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            goal.virtual_clear();
            return;
        }
        unsafe {
            ZTANIMAL_BOX.hooked()(target as *const u32);
        }
        // Skips the stripped debug string `"Boxed Animal"` that vanilla builds and discards.
    }
}

// ============================================================================
// Detours
// ============================================================================

#[detour_mod]
mod capture_animal_detours {
    use super::*;

    #[detour(CAPTURE_ANIMAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        CaptureAnimalGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(CAPTURE_ANIMAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        CaptureAnimalGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(CAPTURE_ANIMAL_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        CaptureAnimalGoal(this as u32).get_type()
    }

    #[detour(CAPTURE_ANIMAL_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        CaptureAnimalGoal(this as u32).init()
    }

    #[detour(CAPTURE_ANIMAL_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        CaptureAnimalGoal(this as u32).check_done()
    }

    #[detour(CAPTURE_ANIMAL_ABORT)]
    unsafe extern "thiscall" fn abort(this: *const u32) {
        CaptureAnimalGoal(this as u32).abort()
    }

    #[detour(CAPTURE_ANIMAL_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        CaptureAnimalGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { CAPTURE_ANIMAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { CAPTURE_ANIMAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { CAPTURE_ANIMAL_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_init(this: u32) -> bool {
        unsafe { CAPTURE_ANIMAL_INIT_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { CAPTURE_ANIMAL_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_abort(this: u32) {
        unsafe { CAPTURE_ANIMAL_ABORT_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { CAPTURE_ANIMAL_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod tranq_animal_detours {
    use super::*;

    #[detour(TRANQ_ANIMAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        TranqAnimalGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(TRANQ_ANIMAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        TranqAnimalGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(TRANQ_ANIMAL_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        TranqAnimalGoal(this as u32).get_type()
    }

    #[detour(TRANQ_ANIMAL_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        TranqAnimalGoal(this as u32).check_done()
    }

    #[detour(TRANQ_ANIMAL_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        TranqAnimalGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { TRANQ_ANIMAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { TRANQ_ANIMAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { TRANQ_ANIMAL_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { TRANQ_ANIMAL_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { TRANQ_ANIMAL_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod retrieve_animal_detours {
    use super::*;

    #[detour(RETRIEVE_ANIMAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        RetrieveAnimalGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(RETRIEVE_ANIMAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        RetrieveAnimalGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(RETRIEVE_ANIMAL_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        RetrieveAnimalGoal(this as u32).get_type()
    }

    #[detour(RETRIEVE_ANIMAL_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        RetrieveAnimalGoal(this as u32).check_done()
    }

    #[detour(RETRIEVE_ANIMAL_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        RetrieveAnimalGoal(this as u32).decide()
    }

    #[detour(RETRIEVE_ANIMAL_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        RetrieveAnimalGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { RETRIEVE_ANIMAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { RETRIEVE_ANIMAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { RETRIEVE_ANIMAL_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { RETRIEVE_ANIMAL_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { RETRIEVE_ANIMAL_DECIDE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { RETRIEVE_ANIMAL_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { capture_animal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalCaptureAnimal detours: {e:?}");
    }
    if let Err(e) = unsafe { tranq_animal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalTranqAnimal detours: {e:?}");
    }
    if let Err(e) = unsafe { retrieve_animal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalRetrieveAnimal detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = capture_animal_detours::status();
        out.extend(tranq_animal_detours::status());
        out.extend(retrieve_animal_detours::status());
        out
    }

    pub(crate) unsafe fn real_capture_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { capture_animal_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_capture_destruct(this: u32, flags: u8) -> u32 {
        unsafe { capture_animal_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_capture_get_type(this: u32) -> i32 {
        unsafe { capture_animal_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_capture_init(this: u32) -> bool {
        unsafe { capture_animal_detours::real_init(this) }
    }
    pub(crate) unsafe fn real_capture_check_done(this: u32) {
        unsafe { capture_animal_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_capture_abort(this: u32) {
        unsafe { capture_animal_detours::real_abort(this) }
    }
    pub(crate) unsafe fn real_capture_complete(this: u32) {
        unsafe { capture_animal_detours::real_complete(this) }
    }

    pub(crate) unsafe fn real_tranq_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { tranq_animal_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_tranq_destruct(this: u32, flags: u8) -> u32 {
        unsafe { tranq_animal_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_tranq_get_type(this: u32) -> i32 {
        unsafe { tranq_animal_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_tranq_check_done(this: u32) {
        unsafe { tranq_animal_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_tranq_complete(this: u32) {
        unsafe { tranq_animal_detours::real_complete(this) }
    }

    pub(crate) unsafe fn real_retrieve_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { retrieve_animal_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_retrieve_destruct(this: u32, flags: u8) -> u32 {
        unsafe { retrieve_animal_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_retrieve_get_type(this: u32) -> i32 {
        unsafe { retrieve_animal_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_retrieve_check_done(this: u32) {
        unsafe { retrieve_animal_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_retrieve_decide(this: u32) {
        unsafe { retrieve_animal_detours::real_decide(this) }
    }
    pub(crate) unsafe fn real_retrieve_complete(this: u32) {
        unsafe { retrieve_animal_detours::real_complete(this) }
    }
}
