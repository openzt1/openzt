//! `ZTGoalHeliBase`, `ZTGoalHeliEnter`, `ZTGoalHeliExit` and `ZTGoalHeliReturn`: the goals that drive the rescue
//! helicopter, all direct `BFGoal` subclasses (`0x18` bytes, built by `ZTGoalFactory`).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place. A goal owns nothing; it holds
//! the unit and the cog goal it belongs to and the helicopter it drives.
//!
//! The cycle: `ZTGoalHeliBase` (`0x6a`, the helicopter sits in its helibase until an escaped animal is found), then
//! `ZTGoalHeliExit` (`0x69`, spin up and ascend), the rescue goal (`0x6f`), `ZTGoalHeliReturn` (`0x67`, fly back to the
//! helibase) and `ZTGoalHeliEnter` (`0x68`, descend and spin down), then back to the base goal.
//!
//! `ZTGoalHeliBase` has no `init` of its own; the other three goals' `init` bodies return whether they started their
//! behaviour.

use openzt_detour::generated::{
    ztbuilding::{GET_SLOT_EXIT, GET_SLOT_LOC},
    ztgoalhelibase::{
        CHECK_DONE as BASE_CHECK_DONE, COMPLETE as BASE_COMPLETE, CONSTRUCTOR as BASE_CONSTRUCTOR, DESTRUCTOR_0 as BASE_DESTRUCTOR,
        DESTRUCTOR_1 as BASE_DESTRUCT,
    },
    ztgoalhelienter::{
        CHECK_DONE as ENTER_CHECK_DONE, COMPLETE as ENTER_COMPLETE, CONSTRUCTOR as ENTER_CONSTRUCTOR, DESTRUCTOR_0 as ENTER_DESTRUCTOR, DESTRUCTOR_1 as ENTER_DESTRUCT,
        INIT as ENTER_INIT,
    },
    ztgoalheliexit::{
        CHECK_DONE as EXIT_CHECK_DONE, COMPLETE as EXIT_COMPLETE, CONSTRUCTOR as EXIT_CONSTRUCTOR, DECIDE as EXIT_DECIDE, DESTRUCTOR_0 as EXIT_DESTRUCTOR,
        DESTRUCTOR_1 as EXIT_DESTRUCT, INIT as EXIT_INIT,
    },
    ztgoalhelireturn::{
        CHECK_DONE as RETURN_CHECK_DONE, COMPLETE as RETURN_COMPLETE, CONSTRUCTOR as RETURN_CONSTRUCTOR, DECIDE as RETURN_DECIDE,
        DESTRUCTOR_0 as RETURN_DESTRUCTOR, DESTRUCTOR_1 as RETURN_DESTRUCT, INIT as RETURN_INIT,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{geometry::get_tile as bfentity_get_tile, new_owned_name, set_bs_new},
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    bfunit::BFUnit,
    util::{get_from_memory, ref_from_memory, save_to_memory},
    vanilla_string::VanillaString,
    ztbuilding::ZTBuilding,
    zthelicopter::{heli_offsets, ZTHelicopter},
    ztkeeper::{call_slot_0, call_slot_1},
    ztstaff::staff_offsets,
};

/// A helicopter goal is this many bytes (`ZTGoalFactory::create` allocates `0x18` for every one).
pub const GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Offsets of the goal fields. `+0x00..+0x10` are `BFGoal`'s.
pub mod goal_offsets {
    /// The `BFUnit` the goal belongs to.
    pub const UNIT: u32 = 0x4;
    /// The unit's cog goal (`unit + 0x15c`).
    pub const COG_GOAL: u32 = 0x8;
    /// The id the goal was created with.
    pub const ID: u32 = 0xc;
    /// `BFGoal::aborted` flag (`+0x10`).
    pub const DONE: u32 = 0x10;
    /// The unit as a helicopter, `0` when it is not one.
    pub const HELICOPTER: u32 = 0x14;
}

/// The four classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeliGoalClass {
    Base,
    Enter,
    Exit,
    Return,
}

impl HeliGoalClass {
    pub const ALL: [HeliGoalClass; 4] = [HeliGoalClass::Base, HeliGoalClass::Enter, HeliGoalClass::Exit, HeliGoalClass::Return];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            HeliGoalClass::Base => 0x0023_3bac,
            HeliGoalClass::Enter => 0x0023_43a4,
            HeliGoalClass::Exit => 0x0023_431c,
            HeliGoalClass::Return => 0x0023_442c,
        }
    }
}

/// `ZTStaff::foundEscapedAnimal`'s vtable offset on the unit.
const UNIT_SLOT_FOUND_ESCAPED_ANIMAL: u32 = 0x32c;
/// Unit vtable slot of `setWorldDest`.
const UNIT_SLOT_SET_WORLD_DEST: u32 = 0x1a4;
/// `BFUnit` position and destination.
const POSITION: u32 = crate::bfentity::POSITION;
const DESTINATION: u32 = crate::bfunit::bfunit_offsets::DESTINATION;
/// Goal ids `reset` is called with.
const GOAL_BASE: u32 = 0x6a;
const GOAL_EXIT: u32 = 0x69;
const GOAL_ENTER: u32 = 0x68;
const GOAL_RETURN: u32 = 0x67;
const GOAL_RESCUE: u32 = 0x6f;
/// Behaviour sets.
const BS_SPINDOWN: &[u8] = b"bSpindown";
const BS_SPINUP: &[u8] = b"bSpinup";
const BS_ASCEND: &str = "bAscend";
const BS_DESCEND: &str = "bDescend";
const BS_FLY: &str = "bFly";
/// `setBSNew` arguments: call flag, force, clear mode.
const SET_BS_CALL_FLAG: u8 = 0;
const SET_BS_FORCE: u8 = 1;
const SET_BS_CLEAR_MODE: i32 = 2;
/// Flight modes `ZTHelicopter::setMode` takes.
const MODE_LANDED: i32 = 0;
const MODE_FLYING: i32 = 1;

type Position = [i32; 3];

/// A helicopter goal in vanilla memory, addressed by its raw pointer. All reads and writes are volatile through the
/// address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeliGoal(pub u32);

impl HeliGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0) }
    }

    fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }

    /// The helicopter the goal drives, `None` when it has none (vanilla dereferences null).
    fn helicopter(self) -> Option<ZTHelicopter> {
        let helicopter: u32 = self.read(goal_offsets::HELICOPTER);
        (helicopter != 0).then_some(ZTHelicopter(helicopter))
    }

    /// The `BFGoal` constructor (inlined into each subclass constructor), the class's vtable, and the unit as a helicopter
    /// (`0` when the unit is missing or is not a helicopter).
    pub fn construct(self, class: HeliGoalClass, unit: u32, id: u32) {
        self.as_goal().construct_subclass(class.vtable_rva(), unit, id as i32);
        let helicopter = if unit != 0 && ZTHelicopter(unit).helicopter_type().is_some() { unit } else { 0 };
        self.write(goal_offsets::HELICOPTER, helicopter);
    }

    /// The destructors (all four are the same): the vtable goes back to `BFGoal`'s. The scalar-deleting wrapper then frees
    /// the object when asked to.
    pub fn destruct(self) {
        self.as_goal().destruct_in_place();
    }

    /// `BFGoal::setDone(true)` through the vtable.
    fn set_done(self) {
        self.as_goal().virtual_set_done(true);
    }

    /// `BFGoal::reset(goal, target, flag)` through the vtable: moves the cog goal on to `goal`.
    fn reset(self, goal: u32, target: u32, flag: u32) {
        self.as_goal().virtual_reset(goal as i32, target as i32, flag);
    }

    /// The helicopter has reached its destination (all three coordinates).
    fn at_destination(helicopter: ZTHelicopter) -> bool {
        let here: Position = get_from_memory(helicopter.0 + POSITION);
        let destination: Position = get_from_memory(helicopter.0 + DESTINATION);
        here == destination
    }

    /// Moves the helicopter's destination (virtual `setWorldDest`) to the position `slot_location` returned.
    fn set_destination(helicopter: ZTHelicopter, location: u32) {
        let position: Position = get_from_memory(location);
        call_slot_1(helicopter.0, UNIT_SLOT_SET_WORLD_DEST, position.as_ptr() as u32);
    }

    /// The id of the animal `foundEscapedAnimal` chose (`+0x290` of the helicopter).
    fn escaped_animal(helicopter: ZTHelicopter) -> u32 {
        get_from_memory(helicopter.0 + staff_offsets::ESCAPED_ANIMAL)
    }

    /// Sends the helicopter to its destination with the behaviour set `name`.
    fn go_to_dest(helicopter: ZTHelicopter, name: &str, call_flag: u8, force: u8) {
        let name = VanillaString::new(name);
        BFUnit(helicopter.0).go_to_dest(name.as_ptr() as u32, call_flag, force);
    }

    /// Runs the behaviour set `name` (result ignored unless the caller wants it).
    fn set_behavior(helicopter: ZTHelicopter, name: &[u8]) -> bool {
        unsafe { set_bs_new(helicopter.0, new_owned_name(name), SET_BS_CALL_FLAG, SET_BS_FORCE, SET_BS_CLEAR_MODE) }
    }

    // ---- ZTGoalHeliBase ---------------------------------------------------------------------------------------------

    /// `ZTGoalHeliBase::checkDone` (`0x0050687c`): done as soon as the helicopter's `foundEscapedAnimal` finds an animal.
    pub fn base_check_done(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        if call_slot_0(helicopter.0, UNIT_SLOT_FOUND_ESCAPED_ANIMAL) & 0xff != 0 {
            self.set_done();
        }
    }

    /// `ZTGoalHeliBase::complete` (`0x0048d3e1`): on to the exit goal (`0x69`).
    pub fn base_complete(self) {
        self.reset(GOAL_EXIT, 0, 0);
    }

    // ---- ZTGoalHeliEnter --------------------------------------------------------------------------------------------

    /// `ZTGoalHeliEnter::init` (`0x005a491d`): with a helibase the helicopter is added to its slot `0`, its destination is
    /// the slot's location and it flies there (`bDescend`). Returns whether it did; with no helibase vanilla dereferences
    /// null, so the port reports failure.
    pub fn enter_init(self) -> bool {
        let Some(helicopter) = self.helicopter() else {
            return false;
        };
        let Some(helibase) = helicopter.get_helibase() else {
            return false;
        };
        ZTBuilding(helibase).add_user(helicopter.0, 0);
        let mut scratch = [0u32; 3];
        let location = unsafe { GET_SLOT_LOC.hooked()(helibase as *const u32, scratch.as_mut_ptr(), 0) } as u32;
        Self::set_destination(helicopter, location);
        Self::go_to_dest(helicopter, BS_DESCEND, 0, 1);
        true
    }

    /// `ZTGoalHeliEnter::checkDone` (`0x005a479a`): at the destination the helicopter stops, starts spinning down
    /// (`bSpindown`) and the goal is done.
    pub fn enter_check_done(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        if !Self::at_destination(helicopter) {
            return;
        }
        BFUnit(helicopter.0).stop(1, 0);
        Self::set_behavior(helicopter, BS_SPINDOWN);
        self.set_done();
    }

    /// `ZTGoalHeliEnter::complete` (`0x005a47f3`): unless it is still spinning down the helicopter lands (mode `0`) and the
    /// goal moves on to the base goal (`0x6a`).
    pub fn enter_complete(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        if helicopter.behavior_set_is(BS_SPINDOWN) {
            return;
        }
        helicopter.set_mode(MODE_LANDED);
        self.reset(GOAL_BASE, 0, 0);
    }

    // ---- ZTGoalHeliExit ---------------------------------------------------------------------------------------------

    /// `ZTGoalHeliExit::init` (`0x0048d3ed`): with a helibase the destination is its slot-`0` exit and the helicopter starts
    /// spinning up (`bSpinup`); the result is whether that behaviour was accepted. With no helibase vanilla dereferences
    /// null, so the port reports failure.
    pub fn exit_init(self) -> bool {
        let Some(helicopter) = self.helicopter() else {
            return false;
        };
        let Some(helibase) = helicopter.get_helibase() else {
            return false;
        };
        let mut scratch = [0u32; 3];
        let location = unsafe { GET_SLOT_EXIT.hooked()(helibase as *const u32, scratch.as_mut_ptr(), 0) } as u32;
        Self::set_destination(helicopter, location);
        Self::set_behavior(helicopter, BS_SPINUP)
    }

    /// `ZTGoalHeliExit::checkDone` (`0x0048c045`): at the destination the helicopter stops, takes off (mode `1`) and the
    /// goal is done.
    pub fn exit_check_done(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        if !Self::at_destination(helicopter) {
            return;
        }
        BFUnit(helicopter.0).stop(1, 0);
        helicopter.set_mode(MODE_FLYING);
        self.set_done();
    }

    /// `ZTGoalHeliExit::decide` (`0x0048c081`): unless it is spinning up or already flying, the helicopter takes off and
    /// climbs (`bAscend`).
    pub fn exit_decide(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        if helicopter.behavior_set_is(BS_SPINUP) || get_from_memory::<i32>(helicopter.0 + heli_offsets::MODE) == MODE_FLYING {
            return;
        }
        helicopter.set_mode(MODE_FLYING);
        Self::go_to_dest(helicopter, BS_ASCEND, 0, 0);
    }

    /// `ZTGoalHeliExit::complete` (`0x0048c4d1`): the helicopter leaves its helibase and the goal moves on to the rescue
    /// goal (`0x6f`) on the chosen animal. With no helibase there is nobody to leave (vanilla dereferences null).
    pub fn exit_complete(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        if let Some(helibase) = helicopter.get_helibase() {
            ZTBuilding(helibase).remove_user(helicopter.0, false);
        }
        self.reset(GOAL_RESCUE, Self::escaped_animal(helicopter), 0);
    }

    // ---- ZTGoalHeliReturn -------------------------------------------------------------------------------------------

    /// `ZTGoalHeliReturn::init` (`0x005a45f0`): with a helibase the destination is its slot-`0` exit and the helicopter
    /// flies there (`bFly`). With no helibase vanilla dereferences null, so the port reports failure.
    pub fn return_init(self) -> bool {
        let Some(helicopter) = self.helicopter() else {
            return false;
        };
        let Some(helibase) = helicopter.get_helibase() else {
            return false;
        };
        let mut scratch = [0u32; 3];
        let location = unsafe { GET_SLOT_EXIT.hooked()(helibase as *const u32, scratch.as_mut_ptr(), 0) } as u32;
        Self::set_destination(helicopter, location);
        Self::go_to_dest(helicopter, BS_FLY, 0, 1);
        true
    }

    /// `ZTGoalHeliReturn::checkDone` (`0x005a4556`): done when the helicopter stands on the tile it is headed for.
    pub fn return_check_done(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        let destination = BFUnit(helicopter.0).get_dest_tile();
        let tile = unsafe { bfentity_get_tile(helicopter.0) };
        if tile == destination {
            self.set_done();
        }
    }

    /// `ZTGoalHeliReturn::decide` (`0x005a4577`): another escaped animal sends the helicopter after it (`0x6f`).
    pub fn return_decide(self) {
        let Some(helicopter) = self.helicopter() else {
            return;
        };
        if call_slot_0(helicopter.0, UNIT_SLOT_FOUND_ESCAPED_ANIMAL) & 0xff != 0 {
            self.reset(GOAL_RESCUE, Self::escaped_animal(helicopter), 0);
        }
    }

    /// `ZTGoalHeliReturn::complete` (`0x005a47e7`): on to the enter goal (`0x68`).
    pub fn return_complete(self) {
        self.reset(GOAL_ENTER, 0, 0);
    }
}

#[detour_mod]
mod base_detours {
    use super::*;

    #[detour(BASE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        HeliGoal(this as u32).construct(HeliGoalClass::Base, unit as u32, id as u32);
        this
    }

    #[detour(BASE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) {
        HeliGoal(this as u32).as_goal().scalar_deleting_destruct(flags);
    }

    #[detour(BASE_DESTRUCT)]
    unsafe extern "thiscall" fn destruct(this: *const u32) -> *const u32 {
        HeliGoal(this as u32).destruct();
        this
    }

    #[detour(BASE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        HeliGoal(this as u32).base_check_done();
    }

    #[detour(BASE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        HeliGoal(this as u32).base_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) {
            unsafe { super::BASE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) };
        }
        pub(crate) fn destruct(this: u32) {
            unsafe { super::BASE_DESTRUCT_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::BASE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::BASE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod enter_detours {
    use super::*;

    #[detour(ENTER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        HeliGoal(this as u32).construct(HeliGoalClass::Enter, unit as u32, id as u32);
        this
    }

    #[detour(ENTER_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) {
        HeliGoal(this as u32).as_goal().scalar_deleting_destruct(flags);
    }

    #[detour(ENTER_DESTRUCT)]
    unsafe extern "thiscall" fn destruct(this: *const u32) -> *const u32 {
        HeliGoal(this as u32).destruct();
        this
    }

    #[detour(ENTER_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        HeliGoal(this as u32).enter_check_done();
    }

    #[detour(ENTER_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        HeliGoal(this as u32).enter_complete();
    }

    #[detour(ENTER_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        HeliGoal(this as u32).enter_init()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) {
            unsafe { super::ENTER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) };
        }
        pub(crate) fn destruct(this: u32) {
            unsafe { super::ENTER_DESTRUCT_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::ENTER_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::ENTER_COMPLETE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::ENTER_INIT_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod exit_detours {
    use super::*;

    #[detour(EXIT_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        HeliGoal(this as u32).construct(HeliGoalClass::Exit, unit as u32, id as u32);
        this
    }

    #[detour(EXIT_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) {
        HeliGoal(this as u32).as_goal().scalar_deleting_destruct(flags);
    }

    #[detour(EXIT_DESTRUCT)]
    unsafe extern "thiscall" fn destruct(this: *const u32) -> *const u32 {
        HeliGoal(this as u32).destruct();
        this
    }

    #[detour(EXIT_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        HeliGoal(this as u32).exit_check_done();
    }

    #[detour(EXIT_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        HeliGoal(this as u32).exit_decide();
    }

    #[detour(EXIT_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        HeliGoal(this as u32).exit_complete();
    }

    #[detour(EXIT_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        HeliGoal(this as u32).exit_init()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) {
            unsafe { super::EXIT_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) };
        }
        pub(crate) fn destruct(this: u32) {
            unsafe { super::EXIT_DESTRUCT_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::EXIT_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::EXIT_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::EXIT_COMPLETE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::EXIT_INIT_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod return_detours {
    use super::*;

    #[detour(RETURN_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        HeliGoal(this as u32).construct(HeliGoalClass::Return, unit as u32, id as u32);
        this
    }

    #[detour(RETURN_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) {
        HeliGoal(this as u32).as_goal().scalar_deleting_destruct(flags);
    }

    #[detour(RETURN_DESTRUCT)]
    unsafe extern "thiscall" fn destruct(this: *const u32) -> *const u32 {
        HeliGoal(this as u32).destruct();
        this
    }

    #[detour(RETURN_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        HeliGoal(this as u32).return_check_done();
    }

    #[detour(RETURN_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        HeliGoal(this as u32).return_decide();
    }

    #[detour(RETURN_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        HeliGoal(this as u32).return_complete();
    }

    #[detour(RETURN_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        HeliGoal(this as u32).return_init()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) {
            unsafe { super::RETURN_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) };
        }
        pub(crate) fn destruct(this: u32) {
            unsafe { super::RETURN_DESTRUCT_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::RETURN_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::RETURN_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::RETURN_COMPLETE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::RETURN_INIT_DETOUR.call(this as *const u32) }
        }
    }
}

/// Installs the helicopter goals' detours. Called once at DLL load (via `lib.rs`) and before the `ZTGOALHELI_*` tests in
/// `reimplementation_tests::init`.
pub fn init() {
    if let Err(e) = unsafe { base_detours::init_detours() } {
        error!("Failed to initialise ztgoalhelibase detours: {e:?}");
    }
    if let Err(e) = unsafe { enter_detours::init_detours() } {
        error!("Failed to initialise ztgoalhelienter detours: {e:?}");
    }
    if let Err(e) = unsafe { exit_detours::init_detours() } {
        error!("Failed to initialise ztgoalheliexit detours: {e:?}");
    }
    if let Err(e) = unsafe { return_detours::init_detours() } {
        error!("Failed to initialise ztgoalhelireturn detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::{base_detours, enter_detours, exit_detours, return_detours, HeliGoal, HeliGoalClass, GOAL_SIZE};

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = base_detours::status();
        status.extend(enter_detours::status());
        status.extend(exit_detours::status());
        status.extend(return_detours::status());
        status
    }

    /// Zeroed goal-sized memory from vanilla's allocator, unconstructed.
    pub fn allocate_zeroed_goal() -> HeliGoal {
        let memory = unsafe { OPERATOR_NEW.original()(GOAL_SIZE) } as u32;
        unsafe { std::ptr::write_bytes(memory as *mut u8, 0, GOAL_SIZE as usize) };
        HeliGoal(memory)
    }

    /// A goal built by the real vanilla constructor of `class`.
    pub fn build_real(class: HeliGoalClass, unit: u32, id: i32) -> HeliGoal {
        let goal = allocate_zeroed_goal();
        match class {
            HeliGoalClass::Base => base_detours::test_real::constructor(goal.0, unit, id),
            HeliGoalClass::Enter => enter_detours::test_real::constructor(goal.0, unit, id),
            HeliGoalClass::Exit => exit_detours::test_real::constructor(goal.0, unit, id),
            HeliGoalClass::Return => return_detours::test_real::constructor(goal.0, unit, id),
        }
        goal
    }

    /// A goal built by the Rust constructor.
    pub fn build_port(class: HeliGoalClass, unit: u32, id: i32) -> HeliGoal {
        let goal = allocate_zeroed_goal();
        goal.construct(class, unit, id as u32);
        goal
    }

    /// Runs the real non-deleting destructor of `class`. The deleting wrapper's vanilla body calls it by address, which
    /// is detoured, so the wrapper can't serve as the real side.
    pub fn real_destruct(class: HeliGoalClass, goal: HeliGoal) {
        match class {
            HeliGoalClass::Base => base_detours::test_real::destruct(goal.0),
            HeliGoalClass::Enter => enter_detours::test_real::destruct(goal.0),
            HeliGoalClass::Exit => exit_detours::test_real::destruct(goal.0),
            HeliGoalClass::Return => return_detours::test_real::destruct(goal.0),
        }
    }

    /// Frees a goal through vanilla's allocator.
    pub fn free(goal: HeliGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) use super::{base_detours::test_real as real_base, enter_detours::test_real as real_enter, exit_detours::test_real as real_exit, return_detours::test_real as real_return};

    /// The real `init` body of `class`, through the trampoline. The base goal has no `init` of its own.
    pub fn real_init(class: HeliGoalClass, goal: HeliGoal) -> bool {
        match class {
            HeliGoalClass::Enter => enter_detours::test_real::init(goal.0),
            HeliGoalClass::Exit => exit_detours::test_real::init(goal.0),
            HeliGoalClass::Return => return_detours::test_real::init(goal.0),
            HeliGoalClass::Base => false,
        }
    }
}
