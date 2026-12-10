//! Layout of the goal engine: `BFCogGoal`, the per-unit driver embedded in `BFUnit` at `+0x15c`, and the goal objects it
//! creates through `ZTGoalFactory`, runs and deletes.
//!
//! Layout only: nothing here is detoured. `ZTGoalFactory::create`/`createSub` allocate every goal with vanilla
//! `operator new`, and `BFCogGoal` deletes them through vtable slot `0`.
//!
//! Ids outside `ZTGoalFactory`'s tables (main `100..=134`, sub `1..=29`), including `0` and the idle goal `1`, fall
//! through to `BFGoalFactory`, which builds a `BFOldGoal`.

use glam::i32::IVec3;
use std::mem::{offset_of, size_of};

use crate::{util::LiveMemory, vanilla_string::VanillaString};

/// `BFCogGoal` (vtable `0x00635430`, 11 slots).
#[repr(C)]
pub(crate) struct BFCogGoal {
    pub vtable: u32,
    /// Copied from the string argument of `setID`; `set` empties it.
    pub target_name: VanillaString,
    /// `set`'s second argument.
    pub goal_argument: i32,
    /// The id `update` asks the factory for.
    pub goal_id: i32,
    /// The id `updateSub` asks the factory for.
    pub sub_goal_id: i32,
    pub target_id: u32,
    pub sub_target_id: u32,
    /// `BFTile*`, `0` for none.
    pub target_tile: u32,
    pub sub_target_tile: u32,
    pub target_pos: IVec3,
    pub sub_target_pos: IVec3,
    /// The AI manager's clock (`ZTAIMgr+0xec`) when the goal was last set.
    pub set_time: u32,
    pub field_48: u32,
    /// The goal's completion flag (`setDone`/`getDone`): `BFGoal::update` calls `complete` once it is set. `set` clears it.
    pub done: u8,
    /// The same for the sub-goal; `resetSub` clears it.
    pub sub_done: u8,
    _pad_4e: [u8; 2],
    /// `BFGoal*`, `0` until `update` creates it.
    pub goal: u32,
    pub sub_goal: u32,
    /// The `BFUnit` this is embedded in.
    pub owner: u32,
    /// The world manager's embedded `BFMap`.
    pub map: u32,
    pub _live: LiveMemory,
}

/// The fields every goal starts with. `BFSubGoal` adds none, and so does `BFOldGoal`.
#[repr(C)]
pub(crate) struct BFGoal {
    pub vtable: u32,
    /// `BFUnit*`.
    pub unit: u32,
    /// `BFCogGoal*`, `unit + 0x15c`.
    pub cog_goal: u32,
    /// The id the goal was created with.
    pub id: i32,
    /// Set when `isValid` fails or `BFCogGoal::set` replaces the goal; `BFCogGoal::update` then calls `abort` and
    /// deletes it. Completion is [`BFCogGoal::done`].
    pub aborted: u8,
    _pad_11: [u8; 3],
    pub _live: LiveMemory,
}

/// `BFOldGoal`'s allocation.
pub(crate) const BF_OLD_GOAL_SIZE: usize = 0x14;
/// The allocation of every `ZTGoal*` not listed in [`goal_size`].
pub(crate) const ZT_GOAL_SIZE: usize = 0x18;

/// The allocation size of the main goal `ZTGoalFactory::create` builds for `id`. Sub-goals are all [`ZT_GOAL_SIZE`].
pub(crate) const fn goal_size(id: i32) -> usize {
    match id {
        // Eat, HabitatDuties, Chase, Avoid, WaterRecover
        107 | 110 | 116 | 117 | 131 => 0x1c,
        // BuildingReturn
        130 => 0x24,
        100..=134 => ZT_GOAL_SIZE,
        _ => BF_OLD_GOAL_SIZE,
    }
}

const _: () = {
    assert!(size_of::<BFCogGoal>() == 0x60);
    assert!(offset_of!(BFCogGoal, target_name) == 0x4);
    assert!(offset_of!(BFCogGoal, goal_argument) == 0x10);
    assert!(offset_of!(BFCogGoal, goal_id) == 0x14);
    assert!(offset_of!(BFCogGoal, sub_goal_id) == 0x18);
    assert!(offset_of!(BFCogGoal, target_id) == 0x1c);
    assert!(offset_of!(BFCogGoal, target_tile) == 0x24);
    assert!(offset_of!(BFCogGoal, target_pos) == 0x2c);
    assert!(offset_of!(BFCogGoal, sub_target_pos) == 0x38);
    assert!(offset_of!(BFCogGoal, set_time) == 0x44);
    assert!(offset_of!(BFCogGoal, done) == 0x4c);
    assert!(offset_of!(BFCogGoal, goal) == 0x50);
    assert!(offset_of!(BFCogGoal, owner) == 0x58);
    assert!(size_of::<BFGoal>() == BF_OLD_GOAL_SIZE);
    assert!(offset_of!(BFGoal, aborted) == 0x10);
    assert!(goal_size(0) == 0x14 && goal_size(1) == 0x14 && goal_size(100) == 0x18 && goal_size(135) == 0x14);
};
