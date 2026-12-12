//! `ZTGoalScenery` and `ZTGoalSceneryDo`: the guest scenery-gawking main goals (`0x80`, `0x81`), `BFGoal` subclasses
//! built by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place.
//! - Both classes are `0x18` bytes: `BFGoal` header (`+0x00..+0x10`) + `guest` (`+0x14`, `ZTGuest*` or `0`).

use openzt_detour::{
    generated::{
        bfentity::{GET_TILE as BFENTITY_GET_TILE, SET_BSNEW as BFENTITY_SET_BSNEW},
        ztgoalscenery::{
            CHECK_DONE as SCENERY_CHECK_DONE, COMPLETE as SCENERY_COMPLETE, CONSTRUCTOR as SCENERY_CONSTRUCTOR,
            GET_TYPE as SCENERY_GET_TYPE,
        },
        ztgoalscenerydo::{
            CHECK_DONE as SCENERY_DO_CHECK_DONE, CONSTRUCTOR as SCENERY_DO_CONSTRUCTOR,
            GET_SCENERY as SCENERY_DO_GET_SCENERY, GET_TYPE as SCENERY_DO_GET_TYPE, INIT as SCENERY_DO_INIT,
        },
        ztguest::{
            ADD_VISITED_SITE as ZTGUEST_ADD_VISITED_SITE, F_GUEST_THOUGHT as ZTGUEST_F_GUEST_THOUGHT,
            GET_GAWK_OBJECT_STRING as ZTGUEST_GET_GAWK_OBJECT_STRING, GET_SCENERY as ZTGUEST_GET_SCENERY,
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
};

/// Both scenery main goals are `0x18` bytes (`BFGoal` + `ZTGuest*` at `+0x14`).
pub const SCENERY_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Local `FunctionDef` overrides for the two scalar-deleting destructors whose return type was mistyped as `()` in
/// `generated.rs` (their tail helpers return `this` in `EAX`). Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const SCENERY_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0044_121c);
const SCENERY_DO_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0044_1256);

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTGuest*`, or `0` when the unit does not cast to `ZTGuest`.
    pub const GUEST: u32 = 0x14;
}

/// The two scenery main goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneryGoalClass {
    Scenery,
    SceneryDo,
}

impl SceneryGoalClass {
    pub const ALL: [SceneryGoalClass; 2] = [SceneryGoalClass::Scenery, SceneryGoalClass::SceneryDo];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            SceneryGoalClass::Scenery => 0x0023_33b4,
            SceneryGoalClass::SceneryDo => 0x0023_343c,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            SceneryGoalClass::Scenery => 0x80,
            SceneryGoalClass::SceneryDo => 0x81,
        }
    }
}

/// Data RVAs in `zoo.exe`.
const RVA_TAG_ZTSCENERYTYPE: u32 = 0x0023_8670;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;

/// Entity / tile / unit field offsets.
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_TYPE: u32 = 0x128;
const TILE_GRID_POS: u32 = 0x34;
const UNIT_FIELD_230: u32 = 0x230;

/// Vtable slot offsets on `BFEntityType` / `ZTSceneryType`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const SCENERY_TYPE_SLOT_GET_THOUGHT: u32 = 0x54;

/// Goal IDs.
const GOAL_SCENERY_DO: i32 = 0x81;

/// Substring matched against the guest's current behavior-set name while gawking at scenery.
const GAWK_OBJECT_BS: &[u8] = b"bGawkObject";

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    type_casts_to(entity_type, tag_rva)
}

fn call_slot_0(obj: u32, slot: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(obj, slot) };
    unsafe { f(obj) }
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Handle over a live scenery goal object in vanilla memory.
#[derive(Clone, Copy, Debug)]
pub struct SceneryGoal(pub u32);

impl SceneryGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guest(self) -> u32 {
        get_from_memory(self.0 + goal_offsets::GUEST)
    }

    fn construct(self, class: SceneryGoalClass, unit: u32, id: i32) {
        self.as_goal().construct_subclass(class.vtable_rva(), unit, id);
        let stored_unit: u32 = get_from_memory(self.0 + goal_offsets::UNIT);
        let guest = if stored_unit != 0 && entity_casts_to(stored_unit, RVA_TAG_ZTGUEST) {
            stored_unit
        } else {
            0
        };
        save_to_memory(self.0 + goal_offsets::GUEST, guest);
    }

    // ---- ZTGoalScenery (0x80) ---------------------------------------------------------------------------------------

    pub fn scenery_check_done(self) {
        if !self.as_goal().virtual_reached_target() {
            return;
        }
        let guest = self.guest();
        let scenery = unsafe { ZTGUEST_GET_SCENERY.hooked()(guest as *const u32) as u32 };
        if scenery != 0 {
            let tile = unsafe { BFENTITY_GET_TILE.hooked()(scenery as *const u32) as u32 };
            let tx: u32 = get_from_memory(tile + TILE_GRID_POS);
            let ty: u32 = get_from_memory(tile + TILE_GRID_POS + 4);
            let tz: u32 = get_from_memory(tile + TILE_GRID_POS + 8);
            unsafe { ZTGUEST_ADD_VISITED_SITE.hooked()(self.guest() as *const u32, tx, ty, tz) };
        }
        self.as_goal().virtual_set_done(true);
        let guest = self.guest();
        let et: u32 = get_from_memory(guest + ENTITY_TYPE);
        if et != 0 {
            let _ = type_casts_to(et, RVA_TAG_ZTUNIT);
        }
        let guest = self.guest();
        let default_val: u32 = get_from_memory(base() + RVA_SHOW_DEFAULT);
        save_to_memory(guest + UNIT_FIELD_230, default_val);
    }

    pub fn scenery_complete(self) {
        self.as_goal().virtual_reset(GOAL_SCENERY_DO, 0, 0);
    }

    // ---- ZTGoalSceneryDo (0x81) -------------------------------------------------------------------------------------

    pub fn do_get_scenery(self) -> i32 {
        let guest = self.guest();
        if guest == 0 {
            return 0;
        }
        unsafe { ZTGUEST_GET_SCENERY.hooked()(guest as *const u32) }
    }

    pub fn do_init(self) -> bool {
        let scenery = self.do_get_scenery() as u32;
        if scenery == 0 {
            return false;
        }
        let guest = self.guest();
        let current_bs = vanilla_string::object_bytes(guest + ENTITY_BS_NAME);
        if !current_bs.is_empty() && contains_bytes(&current_bs, GAWK_OBJECT_BS) {
            return true;
        }

        let gawk_str = VanillaString::rvo_target();
        unsafe { ZTGUEST_GET_GAWK_OBJECT_STRING.hooked()(self.guest() as *const u32, gawk_str.as_ptr()) };
        let owned = unsafe { new_owned_name(&gawk_str.bytes()) };
        let ok = unsafe {
            BFENTITY_SET_BSNEW.hooked()(
                self.guest() as *const u32,
                owned.begin as *const u32,
                owned.end as *const u32,
                owned.capacity as *const u32,
                0,
                0,
                2,
            )
        };
        if ok {
            let et: u32 = get_from_memory(scenery + ENTITY_TYPE);
            if et != 0 && type_casts_to(et, RVA_TAG_ZTSCENERYTYPE) {
                let thought_id = call_slot_0(et, SCENERY_TYPE_SLOT_GET_THOUGHT);
                if thought_id != 0 {
                    unsafe {
                        ZTGUEST_F_GUEST_THOUGHT.hooked()(
                            self.guest() as *const u32,
                            thought_id,
                            std::ptr::null(),
                            std::ptr::null(),
                        );
                    }
                }
            }
        }
        ok
    }

    pub fn do_check_done(self) {
        let bs_bytes = vanilla_string::object_bytes(self.guest() + ENTITY_BS_NAME);
        if !contains_bytes(&bs_bytes, GAWK_OBJECT_BS) {
            self.as_goal().virtual_set_done(true);
        }
    }
}

#[detour_mod]
mod scenery_detours {
    use super::*;

    #[detour(SCENERY_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        SceneryGoal(this as u32).construct(SceneryGoalClass::Scenery, unit as u32, id);
        this
    }

    #[detour(SCENERY_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        SceneryGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(SCENERY_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        SceneryGoalClass::Scenery.goal_type()
    }

    #[detour(SCENERY_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        SceneryGoal(this as u32).scenery_check_done();
    }

    #[detour(SCENERY_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        SceneryGoal(this as u32).scenery_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalScenery::ZTGoalScenery", super::SCENERY_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalScenery::~ZTGoalScenery", super::SCENERY_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalScenery::getType", super::SCENERY_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalScenery::checkDone", super::SCENERY_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalScenery::complete", super::SCENERY_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::SCENERY_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::SCENERY_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::SCENERY_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::SCENERY_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::SCENERY_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod scenery_do_detours {
    use super::*;

    #[detour(SCENERY_DO_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        SceneryGoal(this as u32).construct(SceneryGoalClass::SceneryDo, unit as u32, id);
        this
    }

    #[detour(SCENERY_DO_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        SceneryGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(SCENERY_DO_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        SceneryGoalClass::SceneryDo.goal_type()
    }

    #[detour(SCENERY_DO_GET_SCENERY)]
    unsafe extern "thiscall" fn get_scenery(this: *const u32) -> i32 {
        SceneryGoal(this as u32).do_get_scenery()
    }

    #[detour(SCENERY_DO_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        SceneryGoal(this as u32).do_init()
    }

    #[detour(SCENERY_DO_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        SceneryGoal(this as u32).do_check_done();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalSceneryDo::ZTGoalSceneryDo", super::SCENERY_DO_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSceneryDo::~ZTGoalSceneryDo", super::SCENERY_DO_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSceneryDo::getType", super::SCENERY_DO_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalSceneryDo::getScenery", super::SCENERY_DO_GET_SCENERY_DETOUR.is_enabled()),
                ("ZTGoalSceneryDo::init", super::SCENERY_DO_INIT_DETOUR.is_enabled()),
                ("ZTGoalSceneryDo::checkDone", super::SCENERY_DO_CHECK_DONE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::SCENERY_DO_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::SCENERY_DO_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::SCENERY_DO_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_scenery(this: u32) -> i32 {
            unsafe { super::SCENERY_DO_GET_SCENERY_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::SCENERY_DO_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::SCENERY_DO_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { scenery_detours::init_detours() } {
        error!("Failed to initialise ZTGoalScenery detours: {e:?}");
    }
    if let Err(e) = unsafe { scenery_do_detours::init_detours() } {
        error!("Failed to initialise ZTGoalSceneryDo detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(scenery_detours::test_real::status());
        out.extend(scenery_do_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw() -> SceneryGoal {
        let ptr = unsafe { OPERATOR_NEW.original()(SCENERY_GOAL_SIZE) } as u32;
        for offset in (0..SCENERY_GOAL_SIZE).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        SceneryGoal(ptr)
    }

    pub(crate) fn free_raw(goal: SceneryGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: SceneryGoalClass, unit: u32, id: i32) -> SceneryGoal {
        let goal = allocate_raw();
        let ret = match class {
            SceneryGoalClass::Scenery => scenery_detours::test_real::constructor(goal.0, unit, id),
            SceneryGoalClass::SceneryDo => scenery_do_detours::test_real::constructor(goal.0, unit, id),
        };
        assert_eq!(ret, goal.0);
        goal
    }

    pub(crate) fn build_port(class: SceneryGoalClass, unit: u32, id: i32) -> SceneryGoal {
        let goal = allocate_raw();
        goal.construct(class, unit, id);
        goal
    }

    pub(crate) fn real_destruct(class: SceneryGoalClass, goal: SceneryGoal, flags: u8) -> u32 {
        match class {
            SceneryGoalClass::Scenery => scenery_detours::test_real::destructor(goal.0, flags),
            SceneryGoalClass::SceneryDo => scenery_do_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: SceneryGoalClass, goal: SceneryGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                SceneryGoalClass::Scenery => SCENERY_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                SceneryGoalClass::SceneryDo => SCENERY_DO_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_get_type(class: SceneryGoalClass, goal: SceneryGoal) -> i32 {
        match class {
            SceneryGoalClass::Scenery => scenery_detours::test_real::get_type(goal.0),
            SceneryGoalClass::SceneryDo => scenery_do_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_scenery_check_done(goal: SceneryGoal) {
        scenery_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_scenery_complete(goal: SceneryGoal) {
        scenery_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_do_get_scenery(goal: SceneryGoal) -> i32 {
        scenery_do_detours::test_real::get_scenery(goal.0)
    }

    pub(crate) fn real_do_init(goal: SceneryGoal) -> bool {
        scenery_do_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_do_check_done(goal: SceneryGoal) {
        scenery_do_detours::test_real::check_done(goal.0);
    }
}
