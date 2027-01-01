//! `BFUnit`: the mobile-object base under `ZTUnit` (`ZTUnit` -> `BFUnit` -> `BFEntity`).
//!
//! Vanilla-layout-compatible (style 1): the ported `ZT*` unit classes, the un-ported `ZTGoal*` family and `BFCogGoal`
//! read these fields by raw offset, so the object stays vanilla memory. [`BFUnit`] is a handle
//! on it, [`BFUnitTail`] the fields after `BFEntity` and [`bfunit_offsets`] their offsets. Nothing here owns an
//! allocation.
//!
//! The cost, validity and terrain queries are in [`queries`], the animation names, speeds and playback in
//! [`animation`], construction, persistence and map membership in [`lifecycle`], destinations, path requests and
//! facing in [`destinations`], the per-tick behavior sets, goals and decisions in [`tick`], the move objects that
//! progress a moving unit in [`movement`], and events and selection in [`events`].
//!
//! `getMoveAnimSpeed` (`0x4a9e00`) and `getMoveAnimSymbol` (`0x4a9bb9`) answer the movement speed and animation
//! symbol of the unit's current movement, chosen by what the deepest active behavior set is calling. Both walk the child chain from the embedded `BFBehaviorSet` (`+0x14`) to the last set, ask `ZTAIMgr`
//! (through `GLOBAL_ZTAIMgr`'s vtable) whether that set's parsed call is a slow (`+0x28`), medium (`+0x2c`) or
//! fast (`+0x30`) move function, and call the matching entity vtable slot, the first match winning and no match
//! using the slow slot. The speed uses `+0x140`/`+0x144`/`+0x148` and returns the low 16 bits; the symbol uses
//! `+0x120`/`+0x124`/`+0x128` and returns the whole register.
//!
//! Vanilla first copies the call (`0x4a9917`, then `0x4a9a05`) into a local `BFFunctionCall`, passes that to
//! the predicates and destroys it afterwards. The predicates only read the call, so the port passes the set's
//! own call object and builds no copy; the only difference is the pool traffic of the copy. Vanilla's branch
//! for an embedded set that is null, which would use an empty call, cannot occur and is omitted.
//!
//! `stop` (`0x43e642`), `setMoving` (`0x43e5a5`) and the goal clear at `0x43e6c0` are the unit's movement-state
//! writers. The goal clear is `BFUnit::clearGoal` in the macOS binary (same sequence: `BFGoal::clear` on the
//! embedded cog goal, empty the target list, clear two flag bytes) and is `bfunit::CLEAR_GOAL`. Each empties
//! the target list through `ztaimgr::TargetList`, which returns the nodes to vanilla's pool exactly as
//! vanilla's inlined freelist pushes do.

use crate::util::function_at;
use openzt_detour::generated::bfcoggoal::CLEAR as BFGOAL_CLEAR;
use openzt_detour::generated::bfunit::{CLEAR_GOAL, GET_MOVE_ANIM_SPEED, GET_MOVE_ANIM_SYMBOL, SET_MOVING, STOP};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    ztaimgr::{TargetList, VanillaPool},
};

mod animation;
mod bs_call;
mod destinations;
pub(crate) mod draw;
mod events;
mod lifecycle;
pub(crate) mod movement;
mod queries;
mod tick;

pub use events::UnitEvent;
pub(crate) use movement::MoveMod;
#[cfg(feature = "reimplementation-tests")]
pub(crate) use movement::delete_own_object;
pub(crate) use tick::truncated_sqrt;

/// `BFEntity` fields: the world position (x, y, z), the entity type and the rotation (`0..=7`).
const POSITION: u32 = crate::bfentity::POSITION;
const ENTITY_TYPE: u32 = 0x128;
const ROTATION: u32 = crate::bfentity::ROTATION;
/// The type-cast argument that answers for `BFUnitType`.
const UNIT_TYPE_TAG_RVA: u32 = 0x0023_86b0;

/// `GLOBAL_ZTWorldMgr`'s RVA; the map is embedded in the world manager.
const WORLD_MGR_RVA: u32 = 0x0023_8040;
const WORLD_MAP: u32 = 0x8;
/// The three words that stand for no position (`DAT_00639370`).
const NO_POSITION: u32 = 0x0063_9370;

fn world_manager() -> u32 {
    get_from_memory(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA)
}

fn map() -> *const u32 {
    (world_manager() + WORLD_MAP) as *const u32
}

fn no_position() -> [i32; 3] {
    get_from_memory(NO_POSITION)
}

/// A `BFUnit` is this many bytes: `BFEntity` followed by [`BFUnitTail`].
pub const BF_UNIT_SIZE: u32 = 0x214;
/// Where [`BFUnitTail`] starts inside a unit (the end of `BFEntity`).
const BF_UNIT_TAIL_START: u32 = 0x154;

/// The `BFUnit` fields from the end of `BFEntity` (`0x154`) to the end of `BFUnit` (`0x214`). Fields no ported method
/// names are gaps; `field_*` are fields vanilla initialises or saves whose role is unknown.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct BFUnitTail {
    /// Sentinel of the unit's list of path steps (20-byte nodes `{next, previous, x, y, z}`).
    pub path_steps: u32,
    /// Zeroed by the constructor.
    pub field_158: u32,
    /// Start of the embedded `BFCogGoal` (`0x15c..0x1bc`).
    pub cog_goal: [u8; 0x14],
    /// The goal id: `0x6e` on habitat duties, `0x6f` retrieving an escaped animal, `0x66`-`0x6a` in shows and buildings.
    pub goal_id: u32,
    /// The embedded `BFCogGoal`'s state word.
    pub sub_goal_id: u32,
    /// The id of the unit being chased or fled from.
    pub target_unit_id: u32,
    _gap_17c: [u8; 4],
    /// The embedded `BFCogGoal`'s target tile, or null. For a guest it is non-zero once there is a state to voice a
    /// thought about.
    pub cog_target_tile: u32,
    /// The tile of the embedded `BFCogGoal`'s sub-goal, or null.
    pub cog_goal_sub_tile: u32,
    _gap_188: [u8; 0x20],
    /// A byte of the embedded `BFCogGoal`; the routines only run their goal while it is clear.
    pub cog_goal_flag: u8,
    /// [`Self::cog_goal_flag`]'s counterpart for the sub-goal.
    pub cog_goal_sub_flag: u8,
    _gap_1aa: [u8; 0xa],
    /// The embedded `BFCogGoal`'s pointer back to the unit.
    pub cog_goal_owner: u32,
    _gap_1b8: [u8; 4],
    /// Start of the embedded `BFMoveMod`: the move mode, one of [`MOVE_MODE_FREE`], [`MOVE_MODE_PATH`] and
    /// [`MOVE_MODE_3D_PATH`].
    pub move_mode: u32,
    /// `BFMoveMod`'s owner (the unit).
    pub move_owner: u32,
    /// `BFMoveMod`'s owned move object (a Rust box, see [`movement`]), or null. `BFMoveMod::update` replaces it when
    /// its type differs from the mode.
    pub move_object: u32,
    /// The embedded `BFBSCall`, which owns pool storage.
    pub bs_call: [u8; 0x10],
    /// The direction of the unit's last move to another tile along its path, which `BFPathMove` turns from. `init`
    /// copies the entity's rotation here.
    pub travel_direction: i32,
    /// World destination (x, y, z).
    pub destination: [i32; 3],
    /// The speed-time product `BFMove::update` has not yet turned into distance; it clears this at the start of every
    /// update. Zeroed by `init` and saved.
    pub step_remainder: u32,
    /// The move-target name, a vanilla `std::string`: the bytes `[begin, end)` and the end of the capacity.
    pub move_target_begin: u32,
    pub move_target_end: u32,
    pub move_target_capacity: u32,
    /// Movement speed written by `setSpeed`.
    pub speed: u32,
    /// Percentage `updateAnimation` scales the elapsed time by while moving; `init` sets `100`.
    pub anim_speed_percent: u16,
    _gap_1fe: [u8; 2],
    /// Set by `init` from the entity type and `ZTAIMgr`.
    pub ai_info_shown: u32,
    /// A saved byte.
    pub guest_speed_variation: u8,
    _gap_205: [u8; 3],
    /// `-1` while diving, `1` while rising.
    pub vertical_direction: i32,
    /// Set while the unit moves, and so plays movement animations.
    pub moving: u8,
    /// Suppresses a non-forced move start. `clearStateVariables` and an animal's `releasePredator` clear it.
    pub finished: u8,
    /// Set when the cog goal is invalid.
    pub cog_invalid: u8,
    /// Written by `init` and `checkDone`.
    pub turn_costs_extra: u8,
    /// Answer of `canIgnoreBlocking` when no blocking building is involved.
    pub ignores_blocking: u8,
    /// Set when the unit was added to the map as an entity rather than as a unit. Saved.
    pub placed_as_entity: u8,
    _gap_212: [u8; 2],
}

const _: () = assert!(std::mem::size_of::<BFUnitTail>() as u32 == BF_UNIT_SIZE - BF_UNIT_TAIL_START);

impl BFUnitTail {
    pub(crate) const fn zeroed() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// [`BFUnitTail::move_mode`] values: `BFFreeMove`, `BFPathMove` (the constructor's default) and `BF3DPathMove`.
pub const MOVE_MODE_FREE: u32 = 1;
pub const MOVE_MODE_PATH: u32 = 2;
pub const MOVE_MODE_3D_PATH: u32 = 3;

/// Offsets of the [`BFUnitTail`] fields from the start of the unit.
pub mod bfunit_offsets {
    use super::{BFUnitTail, BF_UNIT_TAIL_START as BF};
    use std::mem::offset_of;

    pub const PATH_LIST: u32 = BF + offset_of!(BFUnitTail, path_steps) as u32;
    pub const FIELD_158: u32 = BF + offset_of!(BFUnitTail, field_158) as u32;
    pub const COG_GOAL: u32 = BF + offset_of!(BFUnitTail, cog_goal) as u32;
    pub const GOAL_ID: u32 = BF + offset_of!(BFUnitTail, goal_id) as u32;
    pub const SUB_GOAL_ID: u32 = BF + offset_of!(BFUnitTail, sub_goal_id) as u32;
    pub const TARGET_UNIT_ID: u32 = BF + offset_of!(BFUnitTail, target_unit_id) as u32;
    pub const COG_TARGET_TILE: u32 = BF + offset_of!(BFUnitTail, cog_target_tile) as u32;
    pub const COG_GOAL_FLAG: u32 = BF + offset_of!(BFUnitTail, cog_goal_flag) as u32;
    pub const COG_GOAL_SUB_TILE: u32 = BF + offset_of!(BFUnitTail, cog_goal_sub_tile) as u32;
    pub const COG_GOAL_SUB_FLAG: u32 = BF + offset_of!(BFUnitTail, cog_goal_sub_flag) as u32;
    pub const COG_GOAL_OWNER: u32 = BF + offset_of!(BFUnitTail, cog_goal_owner) as u32;
    pub const MOVE_MODE: u32 = BF + offset_of!(BFUnitTail, move_mode) as u32;
    pub const MOVE_OWNER: u32 = BF + offset_of!(BFUnitTail, move_owner) as u32;
    pub const MOVE_OBJECT: u32 = BF + offset_of!(BFUnitTail, move_object) as u32;
    pub const BS_CALL: u32 = BF + offset_of!(BFUnitTail, bs_call) as u32;
    pub const TRAVEL_DIRECTION: u32 = BF + offset_of!(BFUnitTail, travel_direction) as u32;
    pub const DESTINATION: u32 = BF + offset_of!(BFUnitTail, destination) as u32;
    pub const STEP_REMAINDER: u32 = BF + offset_of!(BFUnitTail, step_remainder) as u32;
    pub const MOVE_TARGET_BEGIN: u32 = BF + offset_of!(BFUnitTail, move_target_begin) as u32;
    pub const MOVE_TARGET_END: u32 = BF + offset_of!(BFUnitTail, move_target_end) as u32;
    pub const MOVE_TARGET_CAPACITY: u32 = BF + offset_of!(BFUnitTail, move_target_capacity) as u32;
    pub const SPEED: u32 = BF + offset_of!(BFUnitTail, speed) as u32;
    pub const ANIM_SPEED_PERCENT: u32 = BF + offset_of!(BFUnitTail, anim_speed_percent) as u32;
    pub const AI_INFO_SHOWN: u32 = BF + offset_of!(BFUnitTail, ai_info_shown) as u32;
    pub const GUEST_SPEED_VARIATION: u32 = BF + offset_of!(BFUnitTail, guest_speed_variation) as u32;
    pub const VERTICAL_DIRECTION: u32 = BF + offset_of!(BFUnitTail, vertical_direction) as u32;
    pub const MOVING: u32 = BF + offset_of!(BFUnitTail, moving) as u32;
    pub const FINISHED: u32 = BF + offset_of!(BFUnitTail, finished) as u32;
    pub const COG_INVALID: u32 = BF + offset_of!(BFUnitTail, cog_invalid) as u32;
    pub const TURN_COSTS_EXTRA: u32 = BF + offset_of!(BFUnitTail, turn_costs_extra) as u32;
    pub const IGNORES_BLOCKING: u32 = BF + offset_of!(BFUnitTail, ignores_blocking) as u32;
    pub const PLACED_AS_ENTITY: u32 = BF + offset_of!(BFUnitTail, placed_as_entity) as u32;
}

/// The addresses vanilla reads and writes, as the decompiles show them: a change to [`BFUnitTail`] that moves a field
/// fails the build here.
const _: () = {
    use bfunit_offsets::*;
    assert!(PATH_LIST == 0x154 && FIELD_158 == 0x158 && COG_GOAL == 0x15c && GOAL_ID == 0x170 && SUB_GOAL_ID == 0x174);
    assert!(TARGET_UNIT_ID == 0x178 && COG_TARGET_TILE == 0x180 && COG_GOAL_FLAG == 0x1a8 && COG_GOAL_OWNER == 0x1b4);
    assert!(COG_GOAL_SUB_TILE == 0x184 && COG_GOAL_SUB_FLAG == 0x1a9);
    assert!(MOVE_MODE == 0x1bc && MOVE_OWNER == 0x1c0 && MOVE_OBJECT == 0x1c4 && BS_CALL == 0x1c8);
    assert!(TRAVEL_DIRECTION == 0x1d8 && DESTINATION == 0x1dc && STEP_REMAINDER == 0x1e8);
    assert!(MOVE_TARGET_BEGIN == 0x1ec && MOVE_TARGET_END == 0x1f0 && MOVE_TARGET_CAPACITY == 0x1f4);
    assert!(SPEED == 0x1f8 && ANIM_SPEED_PERCENT == 0x1fc && AI_INFO_SHOWN == 0x200 && GUEST_SPEED_VARIATION == 0x204);
    assert!(VERTICAL_DIRECTION == 0x208 && MOVING == 0x20c && FINISHED == 0x20d && COG_INVALID == 0x20e);
    assert!(TURN_COSTS_EXTRA == 0x20f && IGNORES_BLOCKING == 0x210 && PLACED_AS_ENTITY == 0x211);
};

/// `BFEntity` flag bytes `stop` writes: `+0xd4` cleared by `stop(true, ..)`, `+0xd6` set by every `stop`.
const ENTITY_CLEAR_ON_STOP: u32 = 0xd4;
const ENTITY_STOP_REQUESTED: u32 = 0xd6;

/// `GLOBAL_ZTAIMgr`, a pointer to the real manager.
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
const EMBEDDED_SET: u32 = 0x14;
const SET_CHILD: u32 = 0x4c;
const SET_CALL: u32 = 0xc;
const AIMGR_VTABLE_IS_SLOW_MOVE: u32 = 0x28;
const AIMGR_VTABLE_IS_MEDIUM_MOVE: u32 = 0x2c;
const AIMGR_VTABLE_IS_FAST_MOVE: u32 = 0x30;
const ENTITY_VTABLE_SLOW_SPEED: u32 = 0x140;
const ENTITY_VTABLE_MEDIUM_SPEED: u32 = 0x144;
const ENTITY_VTABLE_FAST_SPEED: u32 = 0x148;

unsafe fn predicate(manager: u32, slot: u32, call: u32) -> bool {
    let vtable = get_from_memory::<u32>(manager);
    let function = get_from_memory::<u32>(vtable + slot);
    unsafe { function_at::<unsafe extern "thiscall" fn(u32, u32) -> u8>(function)(manager, call) != 0 }
}

/// Entity vtable slots `(slow, medium, fast)` for `getMoveAnimSymbol`.
const SYMBOL_SLOTS: [u32; 3] = [0x120, 0x124, 0x128];
/// Entity vtable slots `(slow, medium, fast)` for `getMoveAnimSpeed`.
const SPEED_SLOTS: [u32; 3] = [ENTITY_VTABLE_SLOW_SPEED, ENTITY_VTABLE_MEDIUM_SPEED, ENTITY_VTABLE_FAST_SPEED];

/// Picks the slot for a call's move class. The predicates are tried slow, medium, fast and stop at the first
/// match (the later ones are not evaluated); no match uses the slow slot.
fn select_move_slot(slots: [u32; 3], is_slow: bool, is_medium: impl FnOnce() -> bool, is_fast: impl FnOnce() -> bool) -> u32 {
    if is_slow {
        slots[0]
    } else if is_medium() {
        slots[1]
    } else if is_fast() {
        slots[2]
    } else {
        slots[0]
    }
}

/// Calls the entity vtable slot for the move class of the deepest behavior set's call and returns its `EAX`.
/// `slots` is `(slow, medium, fast)`; no match uses the slow slot.
unsafe fn dispatch_by_move_class(unit: u32, slots: [u32; 3]) -> u32 {
    let mut set = unit + EMBEDDED_SET;
    loop {
        let child = get_from_memory::<u32>(set + SET_CHILD);
        if child == 0 {
            break;
        }
        set = child;
    }
    let call = set + SET_CALL;
    let manager = get_from_memory::<u32>(GLOBAL_ZTAIMGR);
    let slot = unsafe {
        select_move_slot(
            slots,
            predicate(manager, AIMGR_VTABLE_IS_SLOW_MOVE, call),
            || predicate(manager, AIMGR_VTABLE_IS_MEDIUM_MOVE, call),
            || predicate(manager, AIMGR_VTABLE_IS_FAST_MOVE, call),
        )
    };
    let function = get_from_memory::<u32>(get_from_memory::<u32>(unit) + slot);
    unsafe { function_at::<unsafe extern "thiscall" fn(u32) -> u32>(function)(unit) }
}

/// The byte `setMoving` stores at `+0x20c`. A forced call stores `moving` as given; otherwise the unit moves
/// only when asked to and not flagged finished.
fn moving_value(moving: u8, force: u8, finished: u8) -> u8 {
    if force != 0 {
        moving
    } else if moving != 0 && finished == 0 {
        1
    } else {
        0
    }
}

/// A unit in vanilla memory, addressed by its raw pointer. All reads and writes are volatile through the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BFUnit(pub u32);

impl BFUnit {
    fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }

    /// `BFUnit::getMoveAnimSpeed`.
    pub fn get_move_anim_speed(self) -> u16 {
        unsafe { dispatch_by_move_class(self.0, SPEED_SLOTS) as u16 }
    }

    /// `BFUnit::getMoveAnimSymbol`.
    pub fn get_move_anim_symbol(self) -> u32 {
        unsafe { dispatch_by_move_class(self.0, SYMBOL_SLOTS) }
    }

    /// `BFUnit::setMoving(moving, force)`. Vanilla also builds and destroys a throwaway `"Moving"`/`"Stopped Moving"`
    /// string (a pool allocation and its free, which leaves the freelist as it was); the port skips it.
    pub fn set_moving(self, moving: u8, force: u8) {
        let value = moving_value(moving, force, self.read(bfunit_offsets::FINISHED));
        self.write(bfunit_offsets::MOVING, value);
    }

    /// `BFUnit::stop(clear, idle)`: clears `+0xd4` when `clear` is set, flags `+0xd6`, empties the target list,
    /// runs `setMoving(false, false)` and, when `idle` is set, [`Self::idle`].
    pub fn stop(self, clear: u8, idle: u8) {
        if clear != 0 {
            self.write(ENTITY_CLEAR_ON_STOP, 0u8);
        }
        self.write(ENTITY_STOP_REQUESTED, 1u8);
        unsafe { TargetList::of_unit(self.0).clear(&mut VanillaPool) };
        self.set_moving(0, 0);
        if idle != 0 {
            self.idle();
        }
    }

    /// `BFUnit::clearGoal` (`0x43e6c0`): clears the cog goal, empties the target list and clears the invalid-goal
    /// flag and `+0x210`.
    pub fn clear_goal(self) {
        unsafe { BFGOAL_CLEAR.hooked()((self.0 + bfunit_offsets::COG_GOAL) as *const std::ffi::c_void) };
        unsafe { TargetList::of_unit(self.0).clear(&mut VanillaPool) };
        self.write(bfunit_offsets::COG_INVALID, 0u8);
        self.write(bfunit_offsets::IGNORES_BLOCKING, 0u8);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_MOVE_ANIM_SPEED)]
    unsafe extern "thiscall" fn get_move_anim_speed_detour(this: *const u32) -> u16 {
        BFUnit(this as u32).get_move_anim_speed()
    }

    #[detour(GET_MOVE_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_move_anim_symbol_detour(this: *const u32) -> u32 {
        BFUnit(this as u32).get_move_anim_symbol()
    }

    #[detour(SET_MOVING)]
    unsafe extern "thiscall" fn set_moving_detour(this: *const u32, moving: i8, force: i8) {
        BFUnit(this as u32).set_moving(moving as u8, force as u8)
    }

    #[detour(STOP)]
    unsafe extern "thiscall" fn stop_detour(this: *const u32, clear: i8, idle: i8) {
        #[cfg(feature = "reimplementation-tests")]
        if live_support::intercept::stop(this as u32, clear as u8, idle as u8) {
            return;
        }
        BFUnit(this as u32).stop(clear as u8, idle as u8)
    }

    #[detour(CLEAR_GOAL)]
    unsafe extern "thiscall" fn clear_goal_detour(this: *const u32) {
        BFUnit(this as u32).clear_goal()
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_move_anim_symbol(this: u32) -> u32 {
            unsafe { super::GET_MOVE_ANIM_SYMBOL_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_move_anim_speed(this: u32) -> u16 {
            unsafe { super::GET_MOVE_ANIM_SPEED_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn stop(this: u32, clear: u8, idle: u8) {
            unsafe { super::STOP_DETOUR.call(this as *const u32, clear as i8, idle as i8) }
        }
        pub(crate) fn set_moving(this: u32, moving: u8, force: u8) {
            unsafe { super::SET_MOVING_DETOUR.call(this as *const u32, moving as i8, force as i8) }
        }
        pub(crate) fn clear_goal(this: u32) {
            unsafe { super::CLEAR_GOAL_DETOUR.call(this as *const u32) }
        }
    }
}

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit detours: {e:?}");
    }
    animation::init();
    bs_call::init();
    destinations::init();
    draw::init();
    events::init();
    lifecycle::init();
    movement::init();
    queries::init();
    tick::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    pub(crate) use super::detours::test_real as real;
    pub(crate) use super::animation::test_real as real_animation;
    pub(crate) use super::destinations::test_real as real_destinations;
    pub(crate) use super::events::test_real as real_events;
    pub(crate) use super::lifecycle::test_real as real_lifecycle;
    pub(crate) use super::movement::test_real as real_movement;
    pub(crate) use super::movement::{
        attach_own_object, move_offsets, object_type, trap_hits, with_vanilla_movement, BFMove, MoveMod,
    };
    pub(crate) use super::queries::test_real as real_queries;
    pub(crate) use super::tick::test_real as real_tick;

    /// A `BFUnit` built by the real vanilla constructor over `entity_type` (`0` or a `BFEntityType` pointer), in
    /// vanilla's allocator. Its vtable is the base `BFUnit` one. The block is animal-sized because
    /// `ZTSceneryType::isWalkableBy` reads `+0x3b0` of a unit over an animal type.
    pub(crate) fn build_standalone_unit(entity_type: u32) -> BFUnit {
        let size = BF_UNIT_SIZE.max(crate::ztanimal::ANIMAL_SIZE);
        let memory = unsafe { OPERATOR_NEW.original()(size) } as u32;
        unsafe { std::ptr::write_bytes(memory as *mut u8, 0, size as usize) };
        real_lifecycle::constructor(memory, entity_type);
        BFUnit(memory)
    }

    /// Tears a unit down through the real scalar-deleting destructor, which also frees the memory.
    pub(crate) fn destroy_standalone_unit(unit: BFUnit) {
        real_lifecycle::deleting_destructor(unit.0, 1);
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = detours::status();
        status.extend(super::animation::detour_status());
        status.extend(super::bs_call::detour_status());
        status.extend(super::destinations::detour_status());
        status.extend(super::draw::detour_status());
        status.extend(super::events::detour_status());
        status.extend(super::lifecycle::detour_status());
        status.extend(super::movement::detour_status());
        status.extend(super::queries::detour_status());
        status.extend(super::tick::detour_status());
        status
    }

    /// Test hooks that stand in for a method a live test wants recorded instead of run. A hook installed once stays
    /// set; it decides per call whether to intercept, so callers that reach the method through Rust or through the
    /// hooked address see the same scripted answer.
    pub(crate) mod intercept {
        use std::sync::Mutex;

        /// Returns `true` when it handled the call.
        pub(crate) static VALIDATE_POSITION: Mutex<Option<fn(u32, bool) -> bool>> = Mutex::new(None);
        /// `(unit, from_height, height)`.
        pub(crate) static CHECK_ELEVATION: Mutex<Option<fn(u32, i32, i32) -> Option<bool>>> = Mutex::new(None);
        /// `(unit, tile, direction)`.
        pub(crate) static CLIFFS_OK: Mutex<Option<fn(u32, u32, u32) -> Option<bool>>> = Mutex::new(None);

        /// `(unit, version)`.
        pub(crate) static LOAD: Mutex<Option<fn(u32, u32) -> Option<bool>>> = Mutex::new(None);
        pub(crate) static ADD_TO_MAP: Mutex<Option<fn(u32) -> Option<bool>>> = Mutex::new(None);
        /// `(unit, keep)`.
        pub(crate) static REMOVE_FROM_MAP: Mutex<Option<fn(u32, bool) -> bool>> = Mutex::new(None);
        /// `goToDest(name, callFlag, force)`: `(unit, name, callFlag, force)`. Several test modules script it, so the
        /// hooks are tried in turn and the first answer wins.
        pub(crate) static GO_TO_DEST: Mutex<Vec<GoToDestHook>> = Mutex::new(Vec::new());
        pub(crate) type GoToDestHook = fn(u32, u32, u32, i8) -> Option<bool>;
        /// `goToDest(run, force)`: `(unit, run, force)`.
        pub(crate) static GO_TO_DEST_MOVING: Mutex<Option<fn(u32, bool, u32) -> Option<bool>>> = Mutex::new(None);
        /// `goToDestSub(name, callFlag, force)`: `(unit, name, callFlag, force)`.
        pub(crate) static GO_TO_DEST_SUB_NAMED: Mutex<Option<fn(u32, u32, u8, u8) -> Option<bool>>> = Mutex::new(None);
        /// `goToDestSub(run)`: `(unit, run)`.
        pub(crate) static GO_TO_DEST_SUB: Mutex<Option<fn(u32, bool) -> Option<bool>>> = Mutex::new(None);
        /// `getPath(position, flag)`: `(unit, position, flag)`.
        pub(crate) static GET_PATH: Mutex<Option<fn(u32, u32, u32) -> Option<bool>>> = Mutex::new(None);
        /// `getPath(tile, flag)`: `(unit, tile, flag)`.
        pub(crate) static GET_PATH_TO_TILE: Mutex<Option<fn(u32, u32, bool) -> Option<bool>>> = Mutex::new(None);
        /// `(unit, tile)`.
        pub(crate) static FACE_TOWARD_TILE: Mutex<Option<fn(u32, i32) -> bool>> = Mutex::new(None);
        /// `(unit, tile)`.
        pub(crate) static FACE_AWAY_FROM_TILE: Mutex<Option<fn(u32, u32) -> bool>> = Mutex::new(None);
        /// `(unit, clear, idle)`.
        pub(crate) static STOP: Mutex<Option<fn(u32, u8, u8) -> bool>> = Mutex::new(None);
        /// `(unit, entity)`.
        pub(crate) static FACE_TOWARD_ENTITY: Mutex<Option<fn(u32, i32) -> bool>> = Mutex::new(None);
        /// `(unit, tile)`.
        pub(crate) static TELEPORT: Mutex<Option<fn(u32, u32) -> Option<bool>>> = Mutex::new(None);

        pub(crate) static UPDATE_GOALS: Mutex<Option<fn(u32) -> bool>> = Mutex::new(None);
        /// `(unit, direction)`.
        pub(crate) static INTO_NEW_TILE: Mutex<Option<fn(u32, u32) -> bool>> = Mutex::new(None);
        pub(crate) static DECIDE: Mutex<Option<fn(u32) -> Option<bool>>> = Mutex::new(None);

        fn read<F: Copy>(hook: &Mutex<Option<F>>) -> Option<F> {
            *hook.lock().unwrap()
        }

        pub(in crate::bfunit) fn update_goals(unit: u32) -> bool {
            read(&UPDATE_GOALS).is_some_and(|hook| hook(unit))
        }

        pub(in crate::bfunit) fn into_new_tile(unit: u32, direction: u32) -> bool {
            read(&INTO_NEW_TILE).is_some_and(|hook| hook(unit, direction))
        }

        pub(in crate::bfunit) fn decide(unit: u32) -> Option<bool> {
            read(&DECIDE).and_then(|hook| hook(unit))
        }

        pub(in crate::bfunit) fn face_away_from_tile(unit: u32, tile: u32) -> bool {
            read(&FACE_AWAY_FROM_TILE).is_some_and(|hook| hook(unit, tile))
        }

        pub(in crate::bfunit) fn stop(unit: u32, clear: u8, idle: u8) -> bool {
            read(&STOP).is_some_and(|hook| hook(unit, clear, idle))
        }

        pub(in crate::bfunit) fn load(unit: u32, version: u32) -> Option<bool> {
            read(&LOAD).and_then(|hook| hook(unit, version))
        }

        pub(in crate::bfunit) fn add_to_map(unit: u32) -> Option<bool> {
            read(&ADD_TO_MAP).and_then(|hook| hook(unit))
        }

        pub(in crate::bfunit) fn remove_from_map(unit: u32, keep: bool) -> bool {
            read(&REMOVE_FROM_MAP).is_some_and(|hook| hook(unit, keep))
        }

        pub(in crate::bfunit) fn teleport(unit: u32, tile: u32) -> Option<bool> {
            read(&TELEPORT).and_then(|hook| hook(unit, tile))
        }

        pub(in crate::bfunit) fn go_to_dest(unit: u32, name: u32, call_flag: u32, force: i8) -> Option<bool> {
            let hooks = GO_TO_DEST.lock().unwrap().clone();
            hooks.into_iter().find_map(|hook| hook(unit, name, call_flag, force))
        }

        pub(in crate::bfunit) fn go_to_dest_moving(unit: u32, run: bool, force: u32) -> Option<bool> {
            read(&GO_TO_DEST_MOVING).and_then(|hook| hook(unit, run, force))
        }

        pub(in crate::bfunit) fn go_to_dest_sub_named(unit: u32, name: u32, call_flag: u8, force: u8) -> Option<bool> {
            read(&GO_TO_DEST_SUB_NAMED).and_then(|hook| hook(unit, name, call_flag, force))
        }

        pub(in crate::bfunit) fn go_to_dest_sub(unit: u32, run: bool) -> Option<bool> {
            read(&GO_TO_DEST_SUB).and_then(|hook| hook(unit, run))
        }

        pub(in crate::bfunit) fn get_path(unit: u32, position: u32, flag: u32) -> Option<bool> {
            read(&GET_PATH).and_then(|hook| hook(unit, position, flag))
        }

        pub(in crate::bfunit) fn get_path_to_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
            read(&GET_PATH_TO_TILE).and_then(|hook| hook(unit, tile, flag))
        }

        pub(in crate::bfunit) fn face_toward_tile(unit: u32, tile: i32) -> bool {
            read(&FACE_TOWARD_TILE).is_some_and(|hook| hook(unit, tile))
        }

        pub(in crate::bfunit) fn face_toward_entity(unit: u32, entity: i32) -> bool {
            read(&FACE_TOWARD_ENTITY).is_some_and(|hook| hook(unit, entity))
        }

        pub(in crate::bfunit) fn validate_position(unit: u32, flag: bool) -> bool {
            let hook = *VALIDATE_POSITION.lock().unwrap();
            hook.is_some_and(|hook| hook(unit, flag))
        }

        pub(in crate::bfunit) fn check_elevation(unit: u32, from_height: i32, height: i32) -> Option<bool> {
            let hook = *CHECK_ELEVATION.lock().unwrap();
            hook.and_then(|hook| hook(unit, from_height, height))
        }

        pub(in crate::bfunit) fn cliffs_ok(unit: u32, tile: u32, direction: u32) -> Option<bool> {
            let hook = *CLIFFS_OK.lock().unwrap();
            hook.and_then(|hook| hook(unit, tile, direction))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const SLOTS: [u32; 3] = [10, 20, 30];

    #[test]
    fn set_moving_stores_the_request_unless_finished_and_unforced() {
        // Not forced: moves only when asked and not finished; the stored byte is normalised to 0 or 1.
        assert_eq!(moving_value(1, 0, 0), 1);
        assert_eq!(moving_value(7, 0, 0), 1);
        assert_eq!(moving_value(1, 0, 1), 0);
        assert_eq!(moving_value(0, 0, 0), 0);
        // Forced: the request is stored as given, whatever finished says.
        assert_eq!(moving_value(1, 1, 1), 1);
        assert_eq!(moving_value(0, 1, 0), 0);
        assert_eq!(moving_value(7, 1, 0), 7);
    }

    #[test]
    fn slot_follows_the_first_matching_move_class() {
        assert_eq!(select_move_slot(SLOTS, true, || true, || true), 10);
        assert_eq!(select_move_slot(SLOTS, false, || true, || true), 20);
        assert_eq!(select_move_slot(SLOTS, false, || false, || true), 30);
        assert_eq!(select_move_slot(SLOTS, false, || false, || false), 10);
    }

    #[test]
    fn later_predicates_are_not_evaluated_after_a_match() {
        let medium_calls = Cell::new(0);
        let fast_calls = Cell::new(0);
        select_move_slot(SLOTS, true, || { medium_calls.set(1); false }, || { fast_calls.set(1); false });
        assert_eq!((medium_calls.get(), fast_calls.get()), (0, 0));
        select_move_slot(SLOTS, false, || { medium_calls.set(1); true }, || { fast_calls.set(1); false });
        assert_eq!((medium_calls.get(), fast_calls.get()), (1, 0));
    }
}
