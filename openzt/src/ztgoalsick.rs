//! `ZTGoalSick`: the guest-sickness main goal (`0x79`), a `BFGoal` subclass built by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees this object through its
//! vtable, so the class keeps its layout (`0x18` bytes: `BFGoal` + `guest` at `+0x14`) and vtable (`0x006344b4`) and
//! the Rust bodies run in place.

use openzt_detour::{
    generated::{
        bfentity::SET_QUEUED_CALL_NEW as BFENTITY_SET_QUEUED_CALL_NEW,
        ztgoalsick::{
            CHECK_DONE as SICK_CHECK_DONE, COMPLETE as SICK_COMPLETE, CONSTRUCTOR as SICK_CONSTRUCTOR,
            GET_TYPE as SICK_GET_TYPE, INIT as SICK_INIT,
        },
        ztguest::F_GUEST_THOUGHT as ZTGUEST_F_GUEST_THOUGHT,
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
    vanilla_string,
};

/// `ZTGoalSick` is `0x18` bytes (`BFGoal` + `ZTGuest*` at `+0x14`).
pub const SICK_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// `ZTGoalSick` vtable RVA (`0x006344b4 - 0x00400000`).
pub const SICK_VTABLE_RVA: u32 = 0x0023_44b4;

/// `ZTGoalSick::getType` return value (main goal id 121).
pub const SICK_GOAL_TYPE: i32 = 0x79;

/// Local `FunctionDef` override for `ztgoalsick::DESTRUCTOR` (`0x005b05a4`), which returns `this` in `EAX` via
/// `FUN_005b05bb` but is typed as returning `()` in `generated.rs`. Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const SICK_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x005b_05a4);

/// Offsets of `ZTGoalSick` fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTGuest*`, or `0` if `unit` is null or not a `ZTGuest`.
    pub const GUEST: u32 = 0x14;
}

/// Data RVA of `CAST_ZTGuest` in `zoo.exe`.
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

/// Entity / guest field offsets.
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_TYPE: u32 = 0x128;
const GUEST_SICK_DONE_FLAG_33E: u32 = 0x33e;

/// Virtual slot on `BFEntityType`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;

/// Behavior-set name and thought ID used by `ZTGoalSick`.
const BS_SICK: &[u8] = b"bSick";
const THOUGHT_SICK: u32 = 0x282d;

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

/// Thin live-memory handle over a vanilla `ZTGoalSick` instance.
#[derive(Clone, Copy, Debug)]
pub struct SickGoal(pub u32);

impl SickGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guest(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUEST)
    }

    /// `ZTGoalSick::ZTGoalSick(unit, goal_id)` (`0x005b06c2`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.construct_subclass(SICK_VTABLE_RVA, unit, goal_id);
        let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
        let guest = if entity_casts_to(stored_unit, RVA_TAG_ZTGUEST) { stored_unit } else { 0 };
        save_to_memory(this + goal_offsets::GUEST, guest);
        this
    }

    /// Scalar-deleting destructor `ZTGoalSick::~ZTGoalSick(flags)` (`0x005b05a4`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalSick::getType()` (`0x005b05de`).
    pub fn get_type(self) -> i32 {
        SICK_GOAL_TYPE
    }

    /// `ZTGoalSick::init()` (`0x005b0635`).
    pub fn init(self) -> bool {
        let guest = self.guest();
        if guest == 0 {
            return true;
        }
        let queued = unsafe {
            let owned = new_owned_name(BS_SICK);
            low_byte_bool(BFENTITY_SET_QUEUED_CALL_NEW.hooked()(
                guest as *const u32,
                owned.begin as *const u32,
                owned.end as usize as i32,
                owned.capacity as usize as i32,
                0,
                1,
            ))
        };
        if queued {
            unsafe {
                ZTGUEST_F_GUEST_THOUGHT.hooked()(
                    guest as *const u32,
                    THOUGHT_SICK,
                    std::ptr::null(),
                    std::ptr::null(),
                );
            }
        }
        true
    }

    /// `ZTGoalSick::checkDone()` (`0x005b05e4`).
    pub fn check_done(self) {
        let guest = self.guest();
        if guest == 0 || vanilla_string::object_bytes(guest + ENTITY_BS_NAME).as_slice() != BS_SICK {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalSick::complete()` (`0x005b0621`).
    pub fn complete(self) {
        self.as_bf_goal().virtual_clear();
        let guest = self.guest();
        if guest != 0 {
            save_to_memory(guest + GUEST_SICK_DONE_FLAG_33E, 1u8);
        }
    }
}

#[detour_mod]
mod sick_detours {
    use super::*;

    #[detour(SICK_CONSTRUCTOR)]
    unsafe extern "thiscall" fn sick_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        SickGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(SICK_DESTRUCTOR)]
    unsafe extern "thiscall" fn sick_destructor(this: *const u32, flags: u8) -> *const u32 {
        SickGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(SICK_GET_TYPE)]
    unsafe extern "thiscall" fn sick_get_type(this: *const u32) -> i32 {
        SickGoal(this as u32).get_type()
    }

    #[detour(SICK_INIT)]
    unsafe extern "thiscall" fn sick_init(this: *const u32) -> bool {
        SickGoal(this as u32).init()
    }

    #[detour(SICK_CHECK_DONE)]
    unsafe extern "thiscall" fn sick_check_done(this: *const u32) {
        SickGoal(this as u32).check_done()
    }

    #[detour(SICK_COMPLETE)]
    unsafe extern "thiscall" fn sick_complete(this: *const u32) {
        SickGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalSick::ZTGoalSick", SICK_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSick::~ZTGoalSick", SICK_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSick::getType", SICK_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalSick::init", SICK_INIT_DETOUR.is_enabled()),
                ("ZTGoalSick::checkDone", SICK_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalSick::complete", SICK_COMPLETE_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { SICK_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_destruct(this: u32, flags: u8) -> u32 {
            unsafe { SICK_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_get_type(this: u32) -> i32 {
            unsafe { SICK_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_init(this: u32) -> bool {
            unsafe { SICK_INIT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_check_done(this: u32) {
            unsafe { SICK_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_complete(this: u32) {
            unsafe { SICK_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { sick_detours::init_detours() } {
        error!("Failed to initialise ZTGoalSick detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use sick_detours::live_support;
