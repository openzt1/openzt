//! `ZTGoalTankEnter` and `ZTGoalTankExit`: the tank entry/exit main goals (`0x7e`, `0x7f`), `BFGoal` subclasses built
//! by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place.
//! - Both classes are `0x18` bytes: `BFGoal` header (`+0x00..+0x10`) + `zt_unit` (`+0x14`, `ZTUnit*` or `0`).

use openzt_detour::{
    generated::{
        zthabitat::GET_GATE_TILE_IN,
        ztgoaltankenter::{
            CHECK_DONE as TANK_ENTER_CHECK_DONE, COMPLETE as TANK_ENTER_COMPLETE, CONSTRUCTOR as TANK_ENTER_CONSTRUCTOR,
            GET_TYPE as TANK_ENTER_GET_TYPE, INIT as TANK_ENTER_INIT,
        },
        ztgoaltankexit::{
            COMPLETE as TANK_EXIT_COMPLETE, CONSTRUCTOR as TANK_EXIT_CONSTRUCTOR, DECIDE as TANK_EXIT_DECIDE,
            GET_TYPE as TANK_EXIT_GET_TYPE, INIT as TANK_EXIT_INIT,
        },
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
};

/// Both tank-door main goals are `0x18` bytes (`BFGoal` + `ZTUnit*` at `+0x14`).
pub const TANK_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Local `FunctionDef` overrides for the two scalar-deleting destructors whose return type was mistyped as `()` in
/// `generated.rs` (their tail helpers return `this` in `EAX`). Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const TANK_ENTER_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_afc7);
const TANK_EXIT_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_a432);

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTUnit*`, or `0` when the unit does not cast to `ZTUnit`.
    pub const ZT_UNIT: u32 = 0x14;
}

/// The two tank-door main goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TankGoalClass {
    Enter,
    Exit,
}

impl TankGoalClass {
    pub const ALL: [TankGoalClass; 2] = [TankGoalClass::Enter, TankGoalClass::Exit];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            TankGoalClass::Enter => 0x0023_387c,
            TankGoalClass::Exit => 0x0023_3194,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            TankGoalClass::Enter => 0x7e,
            TankGoalClass::Exit => 0x7f,
        }
    }
}

/// Class-tag RVAs passed to `BFEntityType::isCastClass` (vtable slot `+0x1c`).
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;

/// Entity / unit field offsets.
const ENTITY_BS_NAME_BEGIN: u32 = 0x54;
const ENTITY_BS_NAME_END: u32 = 0x58;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_HABITAT_ID: u32 = 0x234;
const UNIT_TANK_EXIT_FLAG: u32 = 0x24c;

/// Vtable slot offsets on `BFEntityType`, `ZTHabitat`, and `BFUnit`/`ZTUnit`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const HABITAT_SLOT_IS_TANK: u32 = 0x20;
const UNIT_SLOT_SET_DEFAULT_BS: u32 = 0x48;
const UNIT_SLOT_ON_TANK_EXIT_COMPLETE: u32 = 0x198;
const UNIT_SLOT_GET_HABITAT_BY_ID: u32 = 0x248;
const UNIT_SLOT_GET_CURRENT_TANK: u32 = 0x250;
const UNIT_SLOT_SET_TANK_EXIT_TILE: u32 = 0x2d8;

/// Goal / sub-goal IDs used in transitions.
const GOAL_HABITAT_DUTIES: i32 = 0x6e;
const SUBGOAL_LADDER_BASE_OUTSIDE: i32 = 0x16;
const SUBGOAL_LADDER_BASE_INSIDE: i32 = 0x17;

fn zoo_base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn is_cast_class(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    let check = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { check(entity_type, zoo_base() + tag_rva) })
}

fn habitat_is_tank(habitat: u32) -> bool {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, HABITAT_SLOT_IS_TANK) };
    low_byte_bool(unsafe { f(habitat) })
}

fn unit_get_current_tank(unit: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, UNIT_SLOT_GET_CURRENT_TANK) };
    unsafe { f(unit, 0) }
}

fn unit_get_habitat_by_id(unit: u32) -> u32 {
    let hab_id: u32 = get_from_memory(unit + UNIT_HABITAT_ID);
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, UNIT_SLOT_GET_HABITAT_BY_ID) };
    unsafe { f(unit, hab_id) }
}

fn unit_set_default_bs(unit: u32, arg: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, UNIT_SLOT_SET_DEFAULT_BS) };
    unsafe { f(unit, arg) };
}

fn unit_on_tank_exit_complete(unit: u32, a: u32, b: u32, c: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32)>(unit, UNIT_SLOT_ON_TANK_EXIT_COMPLETE) };
    unsafe { f(unit, a, b, c) };
}

fn unit_set_tank_exit_tile(unit: u32, tile: u32, flag: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(unit, UNIT_SLOT_SET_TANK_EXIT_TILE) };
    unsafe { f(unit, tile, flag) };
}

fn get_gate_tile_in(habitat: u32) -> u32 {
    unsafe { GET_GATE_TILE_IN.hooked()(habitat as *const u32) as u32 }
}

/// Handle over a live tank-door main goal object in vanilla memory.
#[derive(Clone, Copy, Debug)]
pub struct TankGoal(pub u32);

impl TankGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn zt_unit(self) -> u32 {
        get_from_memory(self.0 + goal_offsets::ZT_UNIT)
    }

    fn construct(self, class: TankGoalClass, unit: u32, id: i32) {
        self.as_goal().construct_subclass(class.vtable_rva(), unit, id);
        let stored_unit: u32 = get_from_memory(self.0 + goal_offsets::UNIT);
        let zt_unit = if stored_unit != 0 && is_cast_class(stored_unit, RVA_TAG_ZTUNIT) {
            stored_unit
        } else {
            0
        };
        save_to_memory(self.0 + goal_offsets::ZT_UNIT, zt_unit);
    }

    // ---- ZTGoalTankEnter (0x7e) -------------------------------------------------------------------------------------

    pub fn enter_init(self) -> bool {
        let hab = unit_get_habitat_by_id(self.zt_unit());
        if hab != 0 && habitat_is_tank(hab) {
            self.as_goal().virtual_reset_sub_target(SUBGOAL_LADDER_BASE_OUTSIDE, 0, 0);
            true
        } else {
            false
        }
    }

    pub fn enter_check_done(self) {
        if self.as_goal().virtual_get_sub_type() == 0 {
            self.as_goal().virtual_set_done(true);
        }
    }

    pub fn enter_complete(self) {
        let unit = self.zt_unit();
        if unit != 0 && is_cast_class(unit, RVA_TAG_ZTKEEPER) {
            self.as_goal().virtual_reset(GOAL_HABITAT_DUTIES, 0, 0);
            return;
        }
        self.as_goal().virtual_clear();
    }

    // ---- ZTGoalTankExit (0x7f) --------------------------------------------------------------------------------------

    pub fn exit_init(self) -> bool {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            return false;
        }
        let gate_in = get_gate_tile_in(hab);
        unit_set_tank_exit_tile(self.zt_unit(), gate_in, 1);
        self.as_goal().virtual_reset_sub_target(SUBGOAL_LADDER_BASE_INSIDE, 0, 0);
        true
    }

    pub fn exit_decide(self) {
        let unit = self.zt_unit();
        let begin: u32 = get_from_memory(unit + ENTITY_BS_NAME_BEGIN);
        let end: u32 = get_from_memory(unit + ENTITY_BS_NAME_END);
        if begin == end {
            unit_set_default_bs(unit, 0);
        }
    }

    pub fn exit_complete(self) {
        let unit = self.zt_unit();
        if unit != 0 && is_cast_class(unit, RVA_TAG_ZTKEEPER) {
            self.as_goal().virtual_reset(GOAL_HABITAT_DUTIES, 0, 0);
            return;
        }
        self.as_goal().virtual_clear();
        unit_on_tank_exit_complete(self.zt_unit(), 1, 1, 1);
        save_to_memory(self.zt_unit() + UNIT_TANK_EXIT_FLAG, 0u8);
    }
}

#[detour_mod]
mod tank_enter_detours {
    use super::*;

    #[detour(TANK_ENTER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        TankGoal(this as u32).construct(TankGoalClass::Enter, unit as u32, id);
        this
    }

    #[detour(TANK_ENTER_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        TankGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(TANK_ENTER_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        TankGoalClass::Enter.goal_type()
    }

    #[detour(TANK_ENTER_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        TankGoal(this as u32).enter_init()
    }

    #[detour(TANK_ENTER_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        TankGoal(this as u32).enter_check_done();
    }

    #[detour(TANK_ENTER_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        TankGoal(this as u32).enter_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalTankEnter::ZTGoalTankEnter", super::TANK_ENTER_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTankEnter::~ZTGoalTankEnter", super::TANK_ENTER_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTankEnter::getType", super::TANK_ENTER_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalTankEnter::init", super::TANK_ENTER_INIT_DETOUR.is_enabled()),
                ("ZTGoalTankEnter::checkDone", super::TANK_ENTER_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalTankEnter::complete", super::TANK_ENTER_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::TANK_ENTER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::TANK_ENTER_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::TANK_ENTER_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::TANK_ENTER_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::TANK_ENTER_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::TANK_ENTER_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod tank_exit_detours {
    use super::*;

    #[detour(TANK_EXIT_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        TankGoal(this as u32).construct(TankGoalClass::Exit, unit as u32, id);
        this
    }

    #[detour(TANK_EXIT_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        TankGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(TANK_EXIT_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        TankGoalClass::Exit.goal_type()
    }

    #[detour(TANK_EXIT_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        TankGoal(this as u32).exit_init()
    }

    #[detour(TANK_EXIT_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        TankGoal(this as u32).exit_decide();
    }

    #[detour(TANK_EXIT_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        TankGoal(this as u32).exit_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalTankExit::ZTGoalTankExit", super::TANK_EXIT_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTankExit::~ZTGoalTankExit", super::TANK_EXIT_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTankExit::getType", super::TANK_EXIT_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalTankExit::init", super::TANK_EXIT_INIT_DETOUR.is_enabled()),
                ("ZTGoalTankExit::decide", super::TANK_EXIT_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalTankExit::complete", super::TANK_EXIT_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::TANK_EXIT_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::TANK_EXIT_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::TANK_EXIT_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::TANK_EXIT_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::TANK_EXIT_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::TANK_EXIT_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { tank_enter_detours::init_detours() } {
        error!("Failed to initialise ZTGoalTankEnter detours: {e:?}");
    }
    if let Err(e) = unsafe { tank_exit_detours::init_detours() } {
        error!("Failed to initialise ZTGoalTankExit detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(tank_enter_detours::test_real::status());
        out.extend(tank_exit_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw() -> TankGoal {
        let ptr = unsafe { OPERATOR_NEW.original()(TANK_GOAL_SIZE) } as u32;
        for offset in (0..TANK_GOAL_SIZE).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        TankGoal(ptr)
    }

    pub(crate) fn free_raw(goal: TankGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: TankGoalClass, unit: u32, id: i32) -> TankGoal {
        let goal = allocate_raw();
        let _ = match class {
            TankGoalClass::Enter => tank_enter_detours::test_real::constructor(goal.0, unit, id),
            TankGoalClass::Exit => tank_exit_detours::test_real::constructor(goal.0, unit, id),
        };
        goal
    }

    pub(crate) fn build_port(class: TankGoalClass, unit: u32, id: i32) -> TankGoal {
        let goal = allocate_raw();
        goal.construct(class, unit, id);
        goal
    }

    pub(crate) fn real_destruct(class: TankGoalClass, goal: TankGoal, flags: u8) -> u32 {
        match class {
            TankGoalClass::Enter => tank_enter_detours::test_real::destructor(goal.0, flags),
            TankGoalClass::Exit => tank_exit_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: TankGoalClass, goal: TankGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                TankGoalClass::Enter => TANK_ENTER_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                TankGoalClass::Exit => TANK_EXIT_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_get_type(class: TankGoalClass, goal: TankGoal) -> i32 {
        match class {
            TankGoalClass::Enter => tank_enter_detours::test_real::get_type(goal.0),
            TankGoalClass::Exit => tank_exit_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_enter_init(goal: TankGoal) -> bool {
        tank_enter_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_enter_check_done(goal: TankGoal) {
        tank_enter_detours::test_real::check_done(goal.0);
    }
    pub(crate) fn real_enter_complete(goal: TankGoal) {
        tank_enter_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_exit_init(goal: TankGoal) -> bool {
        tank_exit_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_exit_decide(goal: TankGoal) {
        tank_exit_detours::test_real::decide(goal.0);
    }
    pub(crate) fn real_exit_complete(goal: TankGoal) {
        tank_exit_detours::test_real::complete(goal.0);
    }
}
