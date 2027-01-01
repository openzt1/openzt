//! `ZTGoalPreattack`: the animal preattack / defense sub-goal (`0x12`), a `BFSubGoal` subclass built by
//! `ZTGoalFactory::createSub`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees this object through its
//! vtable, so the class keeps its layout (`0x18` bytes: `BFSubGoal` + `animal` at `+0x14`) and vtable (`0x006346d4`)
//! and the Rust bodies run in place.

use openzt_detour::generated::{
    bfentity::SET_BS as BFENTITY_SET_BS,
    bfunit::STOP as BFUNIT_STOP,
    ztgoalpreattack::{
        CHECK_DONE as PREATTACK_CHECK_DONE, COMPLETE as PREATTACK_COMPLETE, CONSTRUCTOR as PREATTACK_CONSTRUCTOR,
        DESTRUCTOR as PREATTACK_DESTRUCTOR, GET_TYPE as PREATTACK_GET_TYPE, INIT as PREATTACK_INIT,
    },
    ztunit::FACE_TOWARD_TARGET_UNIT as ZTUNIT_FACE_TOWARD_TARGET_UNIT,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::new_owned_name,
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string,
};

/// `ZTGoalPreattack` is `0x18` bytes (`BFSubGoal` + `ZTAnimal*` at `+0x14`).
pub const PREATTACK_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// `ZTGoalPreattack` vtable RVA (`0x006346d4 - 0x00400000`).
pub const PREATTACK_VTABLE_RVA: u32 = 0x0023_46d4;

/// `ZTGoalPreattack::getType` return value (sub-goal id 18).
pub const PREATTACK_GOAL_TYPE: i32 = 0x12;

/// Offsets of `ZTGoalPreattack` fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTAnimal*`, or `0` if `unit` is null or not a `ZTAnimal`.
    pub const ANIMAL: u32 = 0x14;
}

/// Data RVA of `CAST_ZTAnimal` in `zoo.exe`.
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;

/// Entity / unit / animal field offsets.
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_LOCKED_FLAG_20D: u32 = crate::ztunit::unit_offsets::FINISHED;
const UNIT_DEFENSE_FLAG_24C: u32 = crate::ztunit::unit_offsets::PREDATOR_CHECK_PENDING;

/// Virtual slots on `BFEntityType` and `ZTUnit`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const UNIT_SLOT_GET_TARGET_UNIT: u32 = 0x25c;

/// Behavior-set names used by `ZTGoalPreattack`.
const BS_PREATTACK: &[u8] = b"bPreattack";
const BS_DEFENSE: &[u8] = b"bDefense";

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn set_bs(entity: u32, name: &[u8], call_flag: i8, force: i8, clear_mode: i32) -> bool {
    unsafe {
        let owned = new_owned_name(name);
        BFENTITY_SET_BS.hooked()(
            entity as *const u32,
            owned.begin as *const u32,
            owned.end as *const u32,
            owned.capacity as *const u32,
            call_flag,
            force,
            clear_mode,
        )
    }
}

fn call_get_target_unit(unit: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, UNIT_SLOT_GET_TARGET_UNIT) };
    unsafe { f(unit) }
}

/// Thin live-memory handle over a vanilla `ZTGoalPreattack` instance.
#[derive(Clone, Copy, Debug)]
pub struct PreattackGoal(pub u32);

impl PreattackGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn animal(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::ANIMAL)
    }

    /// `ZTGoalPreattack::ZTGoalPreattack(unit, goal_id)` (`0x0061b25b`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.construct_subclass(PREATTACK_VTABLE_RVA, unit, goal_id);
        let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
        let animal = if entity_casts_to(stored_unit, RVA_TAG_ZTANIMAL) { stored_unit } else { 0 };
        save_to_memory(this + goal_offsets::ANIMAL, animal);
        this
    }

    /// Scalar-deleting destructor `ZTGoalPreattack::~ZTGoalPreattack(flags)` (`0x0061b2ad`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalPreattack::getType()` (`0x0061b2a7`).
    pub fn get_type(self) -> i32 {
        PREATTACK_GOAL_TYPE
    }

    /// `ZTGoalPreattack::init()` (`0x0061b2d6`).
    ///
    /// Skips vanilla's stripped debug strings (`"Started preattack"` and `"Started defense"` passed to `::nullsub`).
    pub fn init(self) -> bool {
        let _ = self.as_bf_goal().virtual_get_type();
        let animal = self.animal();
        if animal == 0 {
            return false;
        }
        if get_from_memory::<u8>(animal + crate::ztanimal::animal_offsets::CHASING) != 0 {
            unsafe { ZTUNIT_FACE_TOWARD_TARGET_UNIT.hooked()(animal as *const u32) };
            save_to_memory(animal + UNIT_LOCKED_FLAG_20D, 1u8);
            unsafe { BFUNIT_STOP.hooked()(animal as *const u32, 1, 0) };
            let ok = set_bs(animal, BS_PREATTACK, 0, 1, 2);
            let target = call_get_target_unit(animal);
            if entity_casts_to(target, RVA_TAG_ZTANIMAL) {
                save_to_memory(target + UNIT_LOCKED_FLAG_20D, 1u8);
            }
            if !ok {
                save_to_memory(animal + UNIT_LOCKED_FLAG_20D, 0u8);
                return false;
            }
            return true;
        }
        if get_from_memory::<u8>(animal + UNIT_DEFENSE_FLAG_24C) != 0 {
            unsafe { ZTUNIT_FACE_TOWARD_TARGET_UNIT.hooked()(animal as *const u32) };
            save_to_memory(animal + UNIT_LOCKED_FLAG_20D, 1u8);
            unsafe { BFUNIT_STOP.hooked()(animal as *const u32, 1, 0) };
            let ok = set_bs(animal, BS_DEFENSE, 0, 1, 2);
            if !ok {
                save_to_memory(animal + UNIT_LOCKED_FLAG_20D, 0u8);
            }
            return ok;
        }
        false
    }

    /// `ZTGoalPreattack::checkDone()` (`0x0061b4c6`).
    pub fn check_done(self) {
        let animal = self.animal();
        if animal == 0 {
            return;
        }
        let bs_name = vanilla_string::object_bytes(animal + ENTITY_BS_NAME);
        if get_from_memory::<u8>(animal + crate::ztanimal::animal_offsets::CHASING) != 0 {
            if bs_name.as_slice() != BS_PREATTACK {
                self.as_bf_goal().virtual_set_done(true);
            }
        } else if get_from_memory::<u8>(animal + UNIT_DEFENSE_FLAG_24C) != 0 && bs_name.as_slice() != BS_DEFENSE {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalPreattack::complete()` (`0x0061b5d9`).
    pub fn complete(self) {
        let animal = self.animal();
        if animal != 0 {
            save_to_memory(animal + UNIT_LOCKED_FLAG_20D, 0u8);
            let target = call_get_target_unit(animal);
            if entity_casts_to(target, RVA_TAG_ZTANIMAL) {
                save_to_memory(target + UNIT_LOCKED_FLAG_20D, 0u8);
            }
        }
        self.as_bf_goal().virtual_clear();
    }
}

#[detour_mod]
mod preattack_detours {
    use super::*;

    #[detour(PREATTACK_CONSTRUCTOR)]
    unsafe extern "thiscall" fn preattack_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        PreattackGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(PREATTACK_DESTRUCTOR)]
    unsafe extern "thiscall" fn preattack_destructor(this: *const u32, flags: u8) -> *const u32 {
        PreattackGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(PREATTACK_GET_TYPE)]
    unsafe extern "thiscall" fn preattack_get_type(this: *const u32) -> i32 {
        PreattackGoal(this as u32).get_type()
    }

    #[detour(PREATTACK_INIT)]
    unsafe extern "thiscall" fn preattack_init(this: *const u32) -> bool {
        PreattackGoal(this as u32).init()
    }

    #[detour(PREATTACK_CHECK_DONE)]
    unsafe extern "thiscall" fn preattack_check_done(this: *const u32) {
        PreattackGoal(this as u32).check_done()
    }

    #[detour(PREATTACK_COMPLETE)]
    unsafe extern "thiscall" fn preattack_complete(this: *const u32) {
        PreattackGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalPreattack::ZTGoalPreattack", PREATTACK_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalPreattack::~ZTGoalPreattack", PREATTACK_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalPreattack::getType", PREATTACK_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalPreattack::init", PREATTACK_INIT_DETOUR.is_enabled()),
                ("ZTGoalPreattack::checkDone", PREATTACK_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalPreattack::complete", PREATTACK_COMPLETE_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { PREATTACK_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_destruct(this: u32, flags: u8) -> u32 {
            unsafe { PREATTACK_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_get_type(this: u32) -> i32 {
            unsafe { PREATTACK_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_init(this: u32) -> bool {
            unsafe { PREATTACK_INIT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_check_done(this: u32) {
            unsafe { PREATTACK_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_complete(this: u32) {
            unsafe { PREATTACK_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { preattack_detours::init_detours() } {
        error!("Failed to initialise ZTGoalPreattack detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use preattack_detours::live_support;
