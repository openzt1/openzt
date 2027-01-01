//! `ZTGoalOtherFood`: the animal "other food" main goal (`0x73` = 115), a `BFGoal` subclass built by
//! `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees this object through its
//! vtable, so the class keeps its layout (`0x18` bytes: `BFGoal` + `animal` at `+0x14`) and vtable (`0x0063453c`)
//! and the Rust bodies run in place.

use openzt_detour::generated::ztgoalotherfood::{
    CONSTRUCTOR as OTHER_FOOD_CONSTRUCTOR, DESTRUCTOR as OTHER_FOOD_DESTRUCTOR, GET_TYPE as OTHER_FOOD_GET_TYPE,
    INIT as OTHER_FOOD_INIT,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
};

/// `ZTGoalOtherFood` is `0x18` bytes (`BFGoal` + `ZTAnimal*` at `+0x14`).
pub const OTHER_FOOD_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// `ZTGoalOtherFood` vtable RVA (`0x0063453c - 0x00400000`).
pub const OTHER_FOOD_VTABLE_RVA: u32 = 0x0023_453c;

/// `ZTGoalOtherFood::getType` return value (goal id 115).
pub const OTHER_FOOD_GOAL_TYPE: i32 = 0x73;

/// Offsets of `ZTGoalOtherFood` fields (`+0x00..+0x10` are `BFGoal`'s).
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

/// Entity / animal field offsets.
const ENTITY_TYPE_128: u32 = 0x128;
const ANIMAL_FOOD_TARGET_22C: u32 = crate::ztunit::unit_offsets::PREDATOR;
const ANIMAL_DEFENSE_FLAG_24C: u32 = crate::ztunit::unit_offsets::PREDATOR_CHECK_PENDING;

/// Vtable slot offsets.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const ANIMAL_SLOT_RESET_OTHER_FOOD_258: u32 = 0x258;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE_128);
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

/// View over a live `ZTGoalOtherFood` (`0x18` bytes).
#[derive(Clone, Copy)]
pub struct OtherFoodGoal(pub u32);

impl OtherFoodGoal {
    fn animal(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::ANIMAL)
    }

    /// `ZTGoalOtherFood::ZTGoalOtherFood(unit, id)` (`0x0061ad92`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.construct_subclass(OTHER_FOOD_VTABLE_RVA, unit, goal_id);
        let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
        let animal = if entity_casts_to(stored_unit, RVA_TAG_ZTANIMAL) { stored_unit } else { 0 };
        save_to_memory(this + goal_offsets::ANIMAL, animal);
        this
    }

    /// `ZTGoalOtherFood::~ZTGoalOtherFood(flags)` (`0x0061ade4`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalOtherFood::getType()` (`0x0061adde`).
    pub fn get_type(self) -> i32 {
        OTHER_FOOD_GOAL_TYPE
    }

    /// `ZTGoalOtherFood::init()` (`0x004a0bbf`).
    pub fn init(self) -> bool {
        save_to_memory(self.animal() + ANIMAL_DEFENSE_FLAG_24C, 0u8);
        save_to_memory(self.animal() + crate::ztanimal::animal_offsets::CHASING, 0u8);
        let animal = self.animal();
        let reset = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32)>(animal, ANIMAL_SLOT_RESET_OTHER_FOOD_258)
        };
        unsafe { reset(animal) };
        save_to_memory(self.animal() + ANIMAL_FOOD_TARGET_22C, 0u32);
        true
    }
}

#[detour_mod]
mod other_food_detours {
    use super::*;

    #[detour(OTHER_FOOD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn other_food_construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        OtherFoodGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(OTHER_FOOD_DESTRUCTOR)]
    unsafe extern "thiscall" fn other_food_destruct(this: *const u32, flags: u8) -> *const u32 {
        OtherFoodGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(OTHER_FOOD_GET_TYPE)]
    unsafe extern "thiscall" fn other_food_get_type(this: *const u32) -> i32 {
        OtherFoodGoal(this as u32).get_type()
    }

    #[detour(OTHER_FOOD_INIT)]
    unsafe extern "thiscall" fn other_food_init(this: *const u32) -> bool {
        OtherFoodGoal(this as u32).init()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalOtherFood::ZTGoalOtherFood", OTHER_FOOD_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalOtherFood::~ZTGoalOtherFood", OTHER_FOOD_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalOtherFood::getType", OTHER_FOOD_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalOtherFood::init", OTHER_FOOD_INIT_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { OTHER_FOOD_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_destruct(this: u32, flags: u8) -> u32 {
            unsafe { OTHER_FOOD_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_get_type(this: u32) -> i32 {
            unsafe { OTHER_FOOD_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_init(this: u32) -> bool {
            unsafe { OTHER_FOOD_INIT_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { other_food_detours::init_detours() } {
        error!("Failed to initialise ZTGoalOtherFood detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use other_food_detours::live_support;
