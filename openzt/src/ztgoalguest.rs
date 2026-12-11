//! Guest viewing & leaving main goals (`ZTGoalGuestHabitat`, `ZTGoalGuestVA`, `ZTGoalLeave`),
//! all `BFGoal` subclasses (`0x18` bytes: `BFGoal` + `ZTGuest*` at `+0x14`) built by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through
//! their vtables, so each class keeps its layout (`0x18` bytes) and vtable and the Rust bodies run in place.

use openzt_detour::{
    generated::{
        bfaimgr::F_RANDOM_WALK as BFAIMGR_F_RANDOM_WALK,
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        bfunit::{
            FACE_TOWARD_ENTITY as BFUNIT_FACE_TOWARD_ENTITY, GET_DEST_TILE as BFUNIT_GET_DEST_TILE,
            GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_0 as BFUNIT_GO_TO_DEST_NAMED,
            GO_TO_DEST_1 as BFUNIT_GO_TO_DEST_MOVING,
        },
        zoostatus::CHANGE_ENDOWMENT_MEMBERS as ZOOSTATUS_CHANGE_ENDOWMENT_MEMBERS,
        ztgoalguesthabitat::{
            CHECK_DONE as GUEST_HABITAT_CHECK_DONE, COMPLETE as GUEST_HABITAT_COMPLETE,
            CONSTRUCTOR as GUEST_HABITAT_CONSTRUCTOR, DECIDE as GUEST_HABITAT_DECIDE,
            GET_TYPE as GUEST_HABITAT_GET_TYPE,
        },
        ztgoalguestva::{
            COMPLETE as GUEST_VA_COMPLETE, CONSTRUCTOR as GUEST_VA_CONSTRUCTOR, DECIDE as GUEST_VA_DECIDE,
            GET_TYPE as GUEST_VA_GET_TYPE,
        },
        ztgoalleave::{
            CHECK_DONE as LEAVE_CHECK_DONE, COMPLETE as LEAVE_COMPLETE, CONSTRUCTOR as LEAVE_CONSTRUCTOR,
            DECIDE as LEAVE_DECIDE, GET_TYPE as LEAVE_GET_TYPE, INIT as LEAVE_INIT,
        },
        ztguest::{
            DO_TOURGUIDE_BONUS as ZTGUEST_DO_TOURGUIDE_BONUS, F_GUEST_THOUGHT as ZTGUEST_F_GUEST_THOUGHT,
        },
        zthabitatmgr::GET_ZOO_ENTRANCE_TILE as ZTHABITATMGR_GET_ZOO_ENTRANCE_TILE,
        ztunit::SET_IS_REMOVED as ZTUNIT_SET_IS_REMOVED,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::VanillaString,
};

/// All three goals are `0x18` bytes (`BFGoal` + `ZTGuest*` at `+0x14`).
pub const GUEST_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Vtable RVAs (`va - 0x00400000`).
pub const GUEST_HABITAT_VTABLE_RVA: u32 = 0x0023_2f74;
pub const GUEST_VA_VTABLE_RVA: u32 = 0x0023_3a9c;
pub const LEAVE_VTABLE_RVA: u32 = 0x0023_310c;

/// Goal type IDs returned by `getType()`.
pub const GUEST_HABITAT_GOAL_TYPE: i32 = 0x65; // 101
pub const GAWK_GOAL_TYPE: i32 = 0x70; // 112
pub const LEAVE_GOAL_TYPE: i32 = 0x71; // 113
pub const GUEST_VA_GOAL_TYPE: i32 = 0x76; // 118
pub const GUIDE_DUTIES_GOAL_TYPE: i32 = 0x77; // 119

/// Local `FunctionDef` overrides for signatures mistyped in `generated.rs`.
/// All four have been retyped in Ghidra (`/zoo.exe`); remove once `generated.rs` is regenerated.
const GUEST_HABITAT_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0042_60f5);
const GUEST_VA_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0058_d2e2);
const LEAVE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x004f_a2e4);
const LEAVE_FIND_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef::new(0x004a_6889);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTGuest*`, or `0` if `unit` is null or not a `ZTGuest`.
    pub const GUEST: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_RNG_STATE: u32 = 0x0023_8060;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_TAG_ZTGUIDE: u32 = 0x0023_8770;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;
const RVA_RUN_DEFAULT: u32 = 0x0023_94b0;

/// Entity / unit / guest / game-mgr field offsets.
const ENTITY_TYPE: u32 = 0x128;

const UNIT_GOAL_ID_170: u32 = 0x170;
const UNIT_GOAL_DONE_1A8: u32 = 0x1a8;
const UNIT_FLAG_20D: u32 = 0x20d;
const UNIT_FIELD_230: u32 = 0x230;
const UNIT_FLAG_24C: u32 = 0x24c;
const UNIT_FLAG_25C: u32 = 0x25c;

const GUEST_HAPPY_2A8: u32 = 0x2a8;
const GUEST_GUIDE_ID_2E4: u32 = 0x2e4;
const GUEST_ARRIVED_AT_VA_338: u32 = 0x338;
const GUEST_FLAG_339: u32 = 0x339;
const GUEST_PANICKED_33A: u32 = 0x33a;
const GUEST_PANICKED_33B: u32 = 0x33b;

const GAMEMGR_ZOOSTATUS_10: u32 = 0x10;
const GAMEMGR_ENDOWMENT_THRESHOLD_148: u32 = 0x148;
const GAMEMGR_ENDOWMENT_CHANCE_158: u32 = 0x158;
const GAMEMGR_MONTH_IDX_15C: u32 = 0x15c;
const GAMEMGR_YEAR_IDX_160: u32 = 0x160;
const GAMEMGR_MONTHLY_LEFT_670: u32 = 0x670;
const GAMEMGR_YEARLY_LEFT_FA4: u32 = 0xfa4;
const GAMEMGR_TOTAL_LEFT_1150: u32 = 0x1150;

/// Virtual slots.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const WORLDMGR_SLOT_GET_ENTITY: u32 = 0x24;
const GUEST_SLOT_CLEAR_GOAL_178: u32 = 0x178;

/// Behavior-set and thought constants.
const BS_RUN_FROM_PREDATOR: &[u8] = b"bRunFromPredator";
const THOUGHT_LEAVE_PANICKED: u32 = 0x2807;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// Advances the vanilla MSVC LCG (`DAT_00638060`) by one step and returns `(state >> 16) & 0x7fff`.
fn lcg_next() -> u32 {
    let addr = base() + RVA_RNG_STATE;
    let state = get_from_memory::<u32>(addr).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    save_to_memory(addr, state);
    (state >> 16) & 0x7fff
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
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
    if entity_type == 0 {
        return false;
    }
    type_casts_to(entity_type, tag_rva)
}

fn construct_guest_goal(this: u32, vtable_rva: u32, unit: u32, goal_id: i32) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.construct_subclass(vtable_rva, unit, goal_id);
    let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
    let guest = if entity_casts_to(stored_unit, RVA_TAG_ZTGUEST) { stored_unit } else { 0 };
    save_to_memory(this + goal_offsets::GUEST, guest);
    this
}

fn set_guest_field_230(guest: u32, rva: u32) {
    let entity_type = get_from_memory::<u32>(guest + ENTITY_TYPE);
    if entity_type != 0 {
        let _ = type_casts_to(entity_type, RVA_TAG_ZTUNIT);
    }
    let value = get_from_memory::<u32>(base() + rva);
    save_to_memory(guest + UNIT_FIELD_230, value);
}

// ============================================================================
// ZTGoalGuestHabitat
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalGuestHabitat` instance.
#[derive(Clone, Copy, Debug)]
pub struct GuestHabitatGoal(pub u32);

impl GuestHabitatGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guest(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUEST)
    }

    /// `ZTGoalGuestHabitat::ZTGoalGuestHabitat(unit, goal_id)` (`0x00413ed7`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_guest_goal(this, GUEST_HABITAT_VTABLE_RVA, unit, goal_id)
    }

    /// Scalar-deleting destructor `ZTGoalGuestHabitat::~ZTGoalGuestHabitat(flags)` (`0x004260f5`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalGuestHabitat::getType()` (`0x00436800`).
    pub fn get_type(self) -> i32 {
        GUEST_HABITAT_GOAL_TYPE
    }

    /// `ZTGoalGuestHabitat::checkDone()` (`0x0043aa96`).
    pub fn check_done(self) {
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        let guest = self.guest();
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(guest as *const u32) as u32 };
        if cur_tile == goal_tile {
            self.as_bf_goal().virtual_set_done(true);
            set_guest_field_230(self.guest(), RVA_SHOW_DEFAULT);
        }
    }

    /// `ZTGoalGuestHabitat::decide()` (`0x0043aab4`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() == 0 {
            self.as_bf_goal().virtual_clear();
        }
    }

    /// `ZTGoalGuestHabitat::complete()` (`0x0042612f`).
    pub fn complete(self) {
        self.as_bf_goal().virtual_reset(GAWK_GOAL_TYPE, 0, 0);
    }
}

// ============================================================================
// ZTGoalGuestVA
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalGuestVA` instance.
#[derive(Clone, Copy, Debug)]
pub struct GuestVAGoal(pub u32);

impl GuestVAGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guest(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUEST)
    }

    /// `ZTGoalGuestVA::ZTGoalGuestVA(unit, goal_id)` (`0x0058d276`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_guest_goal(this, GUEST_VA_VTABLE_RVA, unit, goal_id)
    }

    /// Scalar-deleting destructor `ZTGoalGuestVA::~ZTGoalGuestVA(flags)` (`0x0058d2e2`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalGuestVA::getType()` (`0x0058ce66`).
    pub fn get_type(self) -> i32 {
        GUEST_VA_GOAL_TYPE
    }

    /// `ZTGoalGuestVA::decide()` (`0x0058ce6c`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() == 0 {
            let guest = self.guest();
            let f = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(guest, GUEST_SLOT_CLEAR_GOAL_178)
            };
            unsafe { f(guest, 0) };
        }
    }

    /// `ZTGoalGuestVA::complete()` (`0x0058d0cf`).
    pub fn complete(self) {
        let guest = self.guest();
        if get_from_memory::<u8>(guest + GUEST_ARRIVED_AT_VA_338) != 0 {
            return;
        }
        let guide_id = get_from_memory::<i32>(guest + GUEST_GUIDE_ID_2E4);
        if guide_id == 0 {
            return;
        }
        let world_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let guide = if world_mgr != 0 {
            let get_entity = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32, i32, u8) -> u32>(world_mgr, WORLDMGR_SLOT_GET_ENTITY)
            };
            let entity = unsafe { get_entity(world_mgr, guide_id, 1) };
            if entity != 0 && entity_casts_to(entity, RVA_TAG_ZTGUIDE) {
                entity
            } else {
                0
            }
        } else {
            0
        };
        if guide == 0 {
            return;
        }
        if get_from_memory::<i32>(guide + UNIT_GOAL_ID_170) != GUIDE_DUTIES_GOAL_TYPE {
            return;
        }
        if get_from_memory::<u8>(guide + UNIT_GOAL_DONE_1A8) != 0 {
            return;
        }
        unsafe { BFUNIT_FACE_TOWARD_ENTITY.hooked()(self.guest() as *const u32, guide as i32) };
        unsafe { ZTGUEST_DO_TOURGUIDE_BONUS.hooked()(self.guest() as *const u32) };
        // Vanilla constructs and immediately destroys the stripped debug string `"Arrived at VA with Tour Guide"` here.
        save_to_memory(self.guest() + GUEST_ARRIVED_AT_VA_338, 1u8);
    }
}

// ============================================================================
// ZTGoalLeave
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalLeave` instance.
#[derive(Clone, Copy, Debug)]
pub struct LeaveGoal(pub u32);

impl LeaveGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guest(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUEST)
    }

    /// `ZTGoalLeave::ZTGoalLeave(unit, goal_id)` (`0x004a6758`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_guest_goal(this, LEAVE_VTABLE_RVA, unit, goal_id)
    }

    /// Scalar-deleting destructor `ZTGoalLeave::~ZTGoalLeave(flags)` (`0x004fa2e4`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalLeave::getType()` (`0x004233e4`).
    pub fn get_type(self) -> i32 {
        LEAVE_GOAL_TYPE
    }

    /// `ZTGoalLeave::init()` (`0x004a67eb`).
    pub fn init(self) -> bool {
        let guest = self.guest();
        if get_from_memory::<u8>(guest + GUEST_PANICKED_33A) != 0 {
            unsafe {
                ZTGUEST_F_GUEST_THOUGHT.hooked()(
                    guest as *const u32,
                    THOUGHT_LEAVE_PANICKED,
                    std::ptr::null(),
                    std::ptr::null(),
                );
            }
        }
        save_to_memory(self.guest() + UNIT_FLAG_20D, 0u8);
        true
    }

    /// `ZTGoalLeave::checkDone()` (`0x004233c4`).
    pub fn check_done(self) {
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.guest() as *const u32) as u32 };
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        if cur_tile == goal_tile {
            let habitat_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR);
            let entrance_tile = if habitat_mgr != 0 {
                unsafe { ZTHABITATMGR_GET_ZOO_ENTRANCE_TILE.hooked()(habitat_mgr as *const u32) as u32 }
            } else {
                0
            };
            if cur_tile != entrance_tile {
                self.as_bf_goal().virtual_set_goal_tile(0);
                return;
            }
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalLeave::findExit()` (`0x004a6889`).
    pub fn find_exit(self) -> bool {
        let habitat_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR);
        let entrance_tile = if habitat_mgr != 0 {
            unsafe { ZTHABITATMGR_GET_ZOO_ENTRANCE_TILE.hooked()(habitat_mgr as *const u32) as u32 }
        } else {
            0
        };
        let mut moved = false;
        if entrance_tile != 0 {
            set_guest_field_230(self.guest(), RVA_SHOW_DEFAULT);
            let got_path = unsafe {
                BFUNIT_GET_PATH_TILE.hooked()(self.guest() as *const u32, entrance_tile as *const u32, true)
            };
            if got_path {
                let guest = self.guest();
                let panicked_a = get_from_memory::<u8>(guest + GUEST_PANICKED_33A) != 0;
                let panicked_b = get_from_memory::<u8>(guest + GUEST_PANICKED_33B) != 0;
                if !panicked_a && !panicked_b {
                    moved = unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(guest as *const u32, false, 1) };
                    // If moved, vanilla builds and immediately discards the stripped debug string `"Leaving Zoo"`.
                } else {
                    set_guest_field_230(guest, RVA_RUN_DEFAULT);
                    let bs = VanillaString::from_bytes(BS_RUN_FROM_PREDATOR);
                    moved = unsafe {
                        BFUNIT_GO_TO_DEST_NAMED.hooked()(self.guest() as *const u32, bs.as_ptr(), 0, 1)
                    };
                    // If moved, vanilla builds and immediately discards the stripped debug string
                    // `"Leaving Zoo -- Saw Escaped Animal"`.
                }
                let dest_tile = unsafe { BFUNIT_GET_DEST_TILE.hooked()(self.guest() as *const u32) as u32 };
                if dest_tile == entrance_tile && moved {
                    save_to_memory(self.guest() + GUEST_FLAG_339, 0u8);
                }
            }
        }
        if !moved {
            set_guest_field_230(self.guest(), RVA_SHOW_DEFAULT);
        }
        moved
    }

    /// `ZTGoalLeave::decide()` (`0x004233ea`).
    pub fn decide(self) {
        let guest = self.guest();
        if get_from_memory::<u8>(guest + UNIT_FLAG_25C) == 0 {
            save_to_memory(guest + UNIT_FLAG_24C, 0u8);
            save_to_memory(guest + UNIT_FLAG_20D, 0u8);
        }
        if self.as_bf_goal().virtual_get_goal_tile() == 0 && !self.find_exit() {
            let ai_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTAIMGR);
            if ai_mgr != 0 {
                let walked = low_byte_bool(unsafe {
                    BFAIMGR_F_RANDOM_WALK.hooked()(ai_mgr as *const u32, self.guest() as *const i32)
                });
                if walked {
                    unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(self.guest() as *const u32, false, 0) };
                }
            }
        }
    }

    /// `ZTGoalLeave::complete()` (`0x004fa85d`).
    pub fn complete(self) {
        let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
        if game_mgr != 0 {
            let guest_happy = get_from_memory::<i32>(self.guest() + GUEST_HAPPY_2A8);
            let threshold = get_from_memory::<i32>(game_mgr + GAMEMGR_ENDOWMENT_THRESHOLD_148);
            if guest_happy > threshold {
                let roll = (lcg_next() as i32) % 100;
                let chance = get_from_memory::<i32>(game_mgr + GAMEMGR_ENDOWMENT_CHANCE_158);
                if roll < chance {
                    unsafe {
                        ZOOSTATUS_CHANGE_ENDOWMENT_MEMBERS.hooked()(
                            (game_mgr + GAMEMGR_ZOOSTATUS_10) as *const u32,
                            1,
                        );
                    }
                }
            }
            let month_idx = get_from_memory::<i32>(game_mgr + GAMEMGR_MONTH_IDX_15C);
            let month_addr = (game_mgr + GAMEMGR_MONTHLY_LEFT_670).wrapping_add((month_idx as u32).wrapping_mul(4));
            save_to_memory(month_addr, get_from_memory::<f32>(month_addr) + 1.0f32);

            let year_idx = get_from_memory::<i32>(game_mgr + GAMEMGR_YEAR_IDX_160);
            let year_addr = (game_mgr + GAMEMGR_YEARLY_LEFT_FA4).wrapping_add((year_idx as u32).wrapping_mul(4));
            save_to_memory(year_addr, get_from_memory::<f32>(year_addr) + 1.0f32);

            let total_addr = game_mgr + GAMEMGR_TOTAL_LEFT_1150;
            save_to_memory(total_addr, get_from_memory::<f32>(total_addr) + 1.0f32);
        }
        unsafe { ZTUNIT_SET_IS_REMOVED.hooked()(self.guest() as *const u32, 1) };
        save_to_memory(self.guest() + GUEST_FLAG_339, 0u8);
        self.as_bf_goal().virtual_clear();
    }
}

#[detour_mod]
mod guest_goal_detours {
    use super::*;

    // ZTGoalGuestHabitat (6)
    #[detour(GUEST_HABITAT_CONSTRUCTOR)]
    unsafe extern "thiscall" fn guest_habitat_constructor(
        this: *const u32,
        unit: *const u32,
        goal_id: i32,
    ) -> *const u32 {
        GuestHabitatGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GUEST_HABITAT_DESTRUCTOR)]
    unsafe extern "thiscall" fn guest_habitat_destructor(this: *const u32, flags: u8) -> *const u32 {
        GuestHabitatGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GUEST_HABITAT_GET_TYPE)]
    unsafe extern "thiscall" fn guest_habitat_get_type(this: *const u32) -> i32 {
        GuestHabitatGoal(this as u32).get_type()
    }

    #[detour(GUEST_HABITAT_CHECK_DONE)]
    unsafe extern "thiscall" fn guest_habitat_check_done(this: *const u32) {
        GuestHabitatGoal(this as u32).check_done()
    }

    #[detour(GUEST_HABITAT_DECIDE)]
    unsafe extern "thiscall" fn guest_habitat_decide(this: *const u32) {
        GuestHabitatGoal(this as u32).decide()
    }

    #[detour(GUEST_HABITAT_COMPLETE)]
    unsafe extern "thiscall" fn guest_habitat_complete(this: *const u32) {
        GuestHabitatGoal(this as u32).complete()
    }

    // ZTGoalGuestVA (5)
    #[detour(GUEST_VA_CONSTRUCTOR)]
    unsafe extern "thiscall" fn guest_va_constructor(
        this: *const u32,
        unit: *const u32,
        goal_id: i32,
    ) -> *const u32 {
        GuestVAGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GUEST_VA_DESTRUCTOR)]
    unsafe extern "thiscall" fn guest_va_destructor(this: *const u32, flags: u8) -> *const u32 {
        GuestVAGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GUEST_VA_GET_TYPE)]
    unsafe extern "thiscall" fn guest_va_get_type(this: *const u32) -> i32 {
        GuestVAGoal(this as u32).get_type()
    }

    #[detour(GUEST_VA_DECIDE)]
    unsafe extern "thiscall" fn guest_va_decide(this: *const u32) {
        GuestVAGoal(this as u32).decide()
    }

    #[detour(GUEST_VA_COMPLETE)]
    unsafe extern "thiscall" fn guest_va_complete(this: *const u32) {
        GuestVAGoal(this as u32).complete()
    }

    // ZTGoalLeave (8)
    #[detour(LEAVE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn leave_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        LeaveGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(LEAVE_DESTRUCTOR)]
    unsafe extern "thiscall" fn leave_destructor(this: *const u32, flags: u8) -> *const u32 {
        LeaveGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(LEAVE_GET_TYPE)]
    unsafe extern "thiscall" fn leave_get_type(this: *const u32) -> i32 {
        LeaveGoal(this as u32).get_type()
    }

    #[detour(LEAVE_INIT)]
    unsafe extern "thiscall" fn leave_init(this: *const u32) -> bool {
        LeaveGoal(this as u32).init()
    }

    #[detour(LEAVE_CHECK_DONE)]
    unsafe extern "thiscall" fn leave_check_done(this: *const u32) {
        LeaveGoal(this as u32).check_done()
    }

    #[detour(LEAVE_DECIDE)]
    unsafe extern "thiscall" fn leave_decide(this: *const u32) {
        LeaveGoal(this as u32).decide()
    }

    #[detour(LEAVE_COMPLETE)]
    unsafe extern "thiscall" fn leave_complete(this: *const u32) {
        LeaveGoal(this as u32).complete()
    }

    #[detour(LEAVE_FIND_EXIT)]
    unsafe extern "thiscall" fn leave_find_exit(this: *const u32) -> bool {
        LeaveGoal(this as u32).find_exit()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalGuestHabitat::ZTGoalGuestHabitat", GUEST_HABITAT_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuestHabitat::~ZTGoalGuestHabitat", GUEST_HABITAT_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuestHabitat::getType", GUEST_HABITAT_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalGuestHabitat::checkDone", GUEST_HABITAT_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalGuestHabitat::decide", GUEST_HABITAT_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalGuestHabitat::complete", GUEST_HABITAT_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalGuestVA::ZTGoalGuestVA", GUEST_VA_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuestVA::~ZTGoalGuestVA", GUEST_VA_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuestVA::getType", GUEST_VA_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalGuestVA::decide", GUEST_VA_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalGuestVA::complete", GUEST_VA_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalLeave::ZTGoalLeave", LEAVE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLeave::~ZTGoalLeave", LEAVE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLeave::getType", LEAVE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalLeave::init", LEAVE_INIT_DETOUR.is_enabled()),
                ("ZTGoalLeave::checkDone", LEAVE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalLeave::decide", LEAVE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalLeave::complete", LEAVE_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalLeave::findExit", LEAVE_FIND_EXIT_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_guest_habitat_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { GUEST_HABITAT_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_guest_habitat_destruct(this: u32, flags: u8) -> u32 {
            unsafe { GUEST_HABITAT_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_guest_habitat_get_type(this: u32) -> i32 {
            unsafe { GUEST_HABITAT_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guest_habitat_check_done(this: u32) {
            unsafe { GUEST_HABITAT_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guest_habitat_decide(this: u32) {
            unsafe { GUEST_HABITAT_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guest_habitat_complete(this: u32) {
            unsafe { GUEST_HABITAT_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guest_va_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { GUEST_VA_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_guest_va_destruct(this: u32, flags: u8) -> u32 {
            unsafe { GUEST_VA_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_guest_va_get_type(this: u32) -> i32 {
            unsafe { GUEST_VA_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guest_va_decide(this: u32) {
            unsafe { GUEST_VA_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guest_va_complete(this: u32) {
            unsafe { GUEST_VA_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_leave_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { LEAVE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_leave_destruct(this: u32, flags: u8) -> u32 {
            unsafe { LEAVE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_leave_get_type(this: u32) -> i32 {
            unsafe { LEAVE_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_leave_init(this: u32) -> bool {
            unsafe { LEAVE_INIT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_leave_check_done(this: u32) {
            unsafe { LEAVE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_leave_decide(this: u32) {
            unsafe { LEAVE_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_leave_complete(this: u32) {
            unsafe { LEAVE_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_leave_find_exit(this: u32) -> bool {
            unsafe { LEAVE_FIND_EXIT_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { guest_goal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalGuestHabitat/ZTGoalGuestVA/ZTGoalLeave detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use guest_goal_detours::live_support;
