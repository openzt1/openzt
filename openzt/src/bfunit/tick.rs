//! `BFUnit`'s per-tick work: the behavior sets, the embedded cog goal, arrival checks and the idle decision.
//!
//! The cog goal at `+0x15c` is dispatched through its own vtable, and the methods vanilla calls virtually on the unit
//! (`updateSubGoals`, `clearGoal`, `pickRandomDest`, `doAmbientAnims`) are dispatched through the unit's, so subclass
//! overrides run. `updatePosition` hands the elapsed time to `BFMoveMod::update`, which owns the `BFMove` object.
//!
//! `runBehaviorSet` builds vanilla's two by-value `BFBSCall` arguments straight from the name and the flag byte,
//! without the temporary object vanilla copies one of them from.
//!
//! Where vanilla faults the port answers: `intoNewTile` of a unit on no tile does nothing, and `decide`/`decideSub`
//! with a null `ZTAIMgr` empty the path list and answer `false`.

use openzt_detour::generated::{
    bfaimgr::F_RANDOM_WALK,
    bfbehaviorset::EXECUTE as BEHAVIOR_SET_EXECUTE,
    bfcoggoal::{REACHED_TARGET as BFCOGGOAL_REACHED_TARGET, SET as BFCOGGOAL_SET},
    bfentity::{
        CLEAR_BS as BFENTITY_CLEAR_BS, CLEAR_BSAND_QUEUE as BFENTITY_CLEAR_BS_AND_QUEUE, GET_GRID_POS as BFENTITY_GET_GRID_POS,
        SET_BS as BFENTITY_SET_BS, SET_QUEUED_CALL as BFENTITY_SET_QUEUED_CALL,
    },
    bfmovemod::UPDATE as BFMOVEMOD_UPDATE,
    bfunit::{
        ABORT_GOAL, CHECK_DONE, CHECK_DONE_SUB, DECIDE, DECIDE_SUB, GET_NEXT_POS, GOAL_SET, INTO_NEW_TILE, INVALIDATE_TARGET, PICK_DEST, REACHED_DESTINATION,
        RUN_BEHAVIOR_SET, STOP_EVERYTHING, UPDATE_GOALS, UPDATE_POSITION, UPDATE_SUB_GOALS,
    },
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{bfunit_offsets, map, BFUnit, GLOBAL_ZTAIMGR, MOVE_MODE_3D_PATH, MOVE_MODE_PATH, POSITION};
use crate::{
    bfentity::new_owned_name,
    util::{get_from_memory, low_byte_bool, virtual_method},
    vanilla_string::object_bytes,
    ztaimgr::{TargetList, VanillaPool},
};

/// `BFMap::getNearestDirection(delta)`: the direction (`0..=7`) of the `x`/`y` offset, or `-1` for none. The map
/// arrives in `ECX` and `EDX` is unused. `generated.rs` declares an `f32` return; the answer is the integer in `EAX`.
const GET_NEAREST_DIRECTION_OF: FunctionDef<unsafe extern "fastcall" fn(u32, u32, *const i32) -> i32> = FunctionDef::new(0x0044_0b46);

/// The empty C string `runBehaviorSet` queues as the next call's name.
const EMPTY_CALL_NAME: u32 = 0x0063_8084;
/// The position `goalSet` hands the cog goal.
const GOAL_SET_POSITION: u32 = 0x0063_9360;

/// The embedded behavior set and the `BFEntity` fields around it.
const BEHAVIOR_SET: u32 = 0x14;
/// A vector of 12-byte elements of the behavior set; `checkDone` counts it.
const SET_STEPS_BEGIN: u32 = 0x3c;
const SET_STEPS_END: u32 = 0x40;
const SET_STEP_SIZE: i32 = 12;
/// The running call's name, a `std::string`.
const SET_NAME_BEGIN: u32 = 0x54;
const SET_NAME_END: u32 = 0x58;
const SET_KEEPS_RUNNING: u32 = 0x6d;
/// The queued call: a `std::string` name and the call flag byte after it.
const QUEUED_NAME_BEGIN: u32 = 0xdc;
const QUEUED_NAME_END: u32 = 0xe0;
const QUEUED_CALL_FLAG: u32 = 0xe8;
/// `setBS`'s clear mode for a queued call.
const QUEUED_CLEAR_MODE: i32 = 2;

/// A tile byte whose bit `0x20` makes a unit move in 3D on it.
const TILE_FLAGS: u32 = 0x85;
const TILE_FLAG_3D: u8 = 0x20;

const SLOT_DO_AMBIENT_ANIMS: u32 = 0x48;
const SLOT_UPDATE_SUB_GOALS: u32 = 0x3c;
const SLOT_CLEAR_GOAL: u32 = 0x174;
const SLOT_PICK_RANDOM_DEST: u32 = 0x1f4;
const COG_SLOT_CLEAR_TARGET: u32 = 0xc;
const COG_SLOT_CLEAR_TARGET_SUB: u32 = 0x1c;
const COG_SLOT_INVALIDATE_TARGET: u32 = 0x20;
const COG_SLOT_UPDATE: u32 = 0x24;
const COG_SLOT_UPDATE_SUB: u32 = 0x28;

/// The goal id that waits for a destination or for the next idle decision.
const IDLE_GOAL: u32 = 1;

/// The position `step` units from `position` towards `destination`, or `destination` when it is no further than that,
/// and the offset whose direction the unit faces. The distance is vanilla's: the squared length as a wrapping `i32`,
/// its x87 square root truncated (a negative square gives `0`).
fn next_step(position: [i32; 3], destination: [i32; 3], step: u32) -> ([i32; 3], [i32; 3]) {
    let delta: [i32; 3] = std::array::from_fn(|axis| destination[axis].wrapping_sub(position[axis]));
    let square = delta.iter().rev().fold(0i32, |sum, &part| sum.wrapping_add(part.wrapping_mul(part)));
    let length = truncated_sqrt(square);
    if length <= step {
        return (destination, delta);
    }
    // `length` exceeds `step`, so it is at least 1.
    let scaled: [i32; 3] = std::array::from_fn(|axis| delta[axis].wrapping_mul(step as i32).wrapping_div(length as i32));
    (std::array::from_fn(|axis| scaled[axis].wrapping_add(position[axis])), scaled)
}

/// `FILD`, `FSQRT` and a truncating store on the x87 stack, at whatever precision the FPU is set to, keeping the low
/// dword.
fn truncated_sqrt(value: i32) -> u32 {
    let mut root: i64 = 0;
    unsafe {
        std::arch::asm!(
            "fild dword ptr [{value}]",
            "fsqrt",
            "fisttp qword ptr [{root}]",
            value = in(reg) &value,
            root = in(reg) &mut root,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    root as u32
}

impl BFUnit {
    fn call_self(self, slot: u32) {
        let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.0, slot) };
        unsafe { method(self.0) };
    }

    fn cog_goal(self) -> u32 {
        self.0 + bfunit_offsets::COG_GOAL
    }

    fn call_cog_goal(self, slot: u32) {
        let cog_goal = self.cog_goal();
        let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(cog_goal, slot) };
        unsafe { method(cog_goal) };
    }

    /// `BFUnit::stopEverything(clearGoal, idle, clearQueue)` (`0x004275ef`): ends the behavior sets (and the queued
    /// call when `clear_queue`), stops the unit and, when `clear_goal`, clears the goal.
    pub fn stop_everything(self, clear_goal: bool, idle: bool, clear_queue: bool) {
        let this = self.0 as *const u32;
        if clear_queue {
            unsafe { BFENTITY_CLEAR_BS_AND_QUEUE.hooked()(this) };
        } else {
            unsafe { BFENTITY_CLEAR_BS.hooked()(this) };
        }
        self.stop(1, u8::from(idle));
        if clear_goal {
            self.call_self(SLOT_CLEAR_GOAL);
        }
    }

    /// `BFUnit::updatePosition(elapsed)` (`0x00435bf8`).
    pub fn update_position(self, elapsed: u32) {
        unsafe { BFMOVEMOD_UPDATE.hooked()((self.0 + bfunit_offsets::MOVE_MODE) as *const u32, elapsed) };
    }

    /// `BFUnit::runBehaviorSet` (`0x00435cfb`): unless a set that keeps running has a call, starts the queued call and
    /// queues an empty one, or with nothing queued runs the ambient animations; then executes the behavior set if it
    /// has a call.
    pub fn run_behavior_set(self) {
        let this = self.0 as *const u32;
        let has_call = || self.read::<u32>(SET_NAME_END) != self.read::<u32>(SET_NAME_BEGIN);
        if self.read::<u8>(SET_KEEPS_RUNNING) == 0 || !has_call() {
            if self.read::<u32>(QUEUED_NAME_END) != self.read::<u32>(QUEUED_NAME_BEGIN) {
                self.start_queued_call();
            } else {
                let ambient = unsafe { virtual_method::<unsafe extern "thiscall" fn(*const u32, u32)>(self.0, SLOT_DO_AMBIENT_ANIMS) };
                unsafe { ambient(this, 0) };
            }
        }
        if has_call() {
            let finished: u8 = 0;
            unsafe { BEHAVIOR_SET_EXECUTE.hooked()((self.0 + BEHAVIOR_SET) as *const u32, (&raw const finished).cast()) };
        }
    }

    /// Runs the queued call as the behavior set and replaces it with an empty, forced queued call.
    fn start_queued_call(self) {
        let this = self.0 as *const u32;
        let name = unsafe { new_owned_name(&object_bytes(self.0 + QUEUED_NAME_BEGIN)) };
        let call_flag: u8 = self.read(QUEUED_CALL_FLAG);
        unsafe {
            BFENTITY_SET_BS.hooked()(this, name.begin as *const u32, name.end as *const u32, name.capacity as *const u32, call_flag as i8, 0, QUEUED_CLEAR_MODE)
        };
        let empty = unsafe { new_owned_name(std::ffi::CStr::from_ptr(EMPTY_CALL_NAME as *const std::ffi::c_char).to_bytes()) };
        unsafe { BFENTITY_SET_QUEUED_CALL.hooked()(this, empty.begin as *const u32, empty.end as *const u32, empty.capacity as *const u32, 1, 1) };
    }

    /// `BFUnit::updateGoals` (`0x004360ee`): updates the cog goal, then the sub-goals (virtual).
    pub fn update_goals(self) {
        #[cfg(feature = "reimplementation-tests")]
        if super::live_support::intercept::update_goals(self.0) {
            return;
        }
        self.call_cog_goal(COG_SLOT_UPDATE);
        self.call_self(SLOT_UPDATE_SUB_GOALS);
    }

    /// `BFUnit::updateSubGoals` (`0x00436161`).
    pub fn update_sub_goals(self) {
        self.call_cog_goal(COG_SLOT_UPDATE_SUB);
    }

    /// `BFUnit::checkDone` (`0x004362bf`): clears a reached target. True, flagging the cog goal and clearing the
    /// invalid-goal flag, when the target was reached under the idle goal with at most one step left in the set.
    pub fn check_done(self) -> bool {
        let bytes = self.read::<u32>(SET_STEPS_END).wrapping_sub(self.read::<u32>(SET_STEPS_BEGIN));
        let steps = bytes as i32 / SET_STEP_SIZE;
        let reached = unsafe { BFCOGGOAL_REACHED_TARGET.hooked()(self.cog_goal() as *const u32) };
        if reached {
            self.call_cog_goal(COG_SLOT_CLEAR_TARGET);
        }
        if steps > 1 || !reached || self.read::<u32>(bfunit_offsets::GOAL_ID) != IDLE_GOAL {
            return false;
        }
        self.write(bfunit_offsets::COG_GOAL_FLAG, 1u8);
        self.write(bfunit_offsets::COG_INVALID, 0u8);
        true
    }

    /// `BFUnit::checkDoneSub` (`0x00602a4a`): true, clearing the sub-goal's target, once the unit is on its tile.
    pub fn check_done_sub(self) -> bool {
        let target: u32 = self.read(bfunit_offsets::COG_GOAL_SUB_TILE);
        if self.own_tile() != target {
            return false;
        }
        self.call_cog_goal(COG_SLOT_CLEAR_TARGET_SUB);
        self.write(bfunit_offsets::COG_GOAL_SUB_FLAG, 1u8);
        true
    }

    /// `BFUnit::intoNewTile(direction)` (`0x00436815`): switches between path and 3D path movement with the tile.
    pub fn into_new_tile(self, direction: u32) {
        #[cfg(feature = "reimplementation-tests")]
        if super::live_support::intercept::into_new_tile(self.0, direction) {
            return;
        }
        let _ = direction;
        let tile = self.own_tile();
        if tile == 0 {
            return;
        }
        let mode = if get_from_memory::<u8>(tile + TILE_FLAGS) & TILE_FLAG_3D != 0 { MOVE_MODE_3D_PATH } else { MOVE_MODE_PATH };
        if self.read::<u32>(bfunit_offsets::MOVE_MODE) != mode {
            self.write(bfunit_offsets::MOVE_MODE, mode);
        }
    }

    /// `BFUnit::reachedDestination(position)` (`0x0043a24b`): whether the unit's grid position is the one at
    /// `position`. Only a 3D-path unit compares the elevation.
    pub fn reached_destination(self, position: u32) -> bool {
        let mut grid = [0i32; 3];
        let result = unsafe { BFENTITY_GET_GRID_POS.hooked()(self.0 as *const u32, grid.as_mut_ptr()) };
        let current: [i32; 3] = get_from_memory(result);
        let target: [i32; 3] = get_from_memory(position);
        let axes = if self.read::<u32>(bfunit_offsets::MOVE_MODE) == MOVE_MODE_3D_PATH { 3 } else { 2 };
        current[..axes] == target[..axes]
    }

    /// `BFUnit::decide` (`0x0043dd1d`): under the idle goal, walks somewhere at random. A unit with a target tile
    /// keeps a path it already has.
    pub fn decide(self) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::decide(self.0) {
            return answer;
        }
        if self.read::<u32>(bfunit_offsets::GOAL_ID) != IDLE_GOAL {
            return false;
        }
        if self.read::<u32>(bfunit_offsets::THOUGHT_STATE) != 0 && !TargetList::of_unit(self.0).is_empty() {
            return false;
        }
        self.random_walk()
    }

    /// `BFUnit::decideSub` (`0x00602a77`): [`Self::decide`]'s walk for a unit with no sub-goal tile.
    pub fn decide_sub(self) -> bool {
        if self.read::<u32>(bfunit_offsets::COG_GOAL_SUB_TILE) != 0 {
            return false;
        }
        self.random_walk()
    }

    /// Empties the path list and, when `BFAIMgr::fRandomWalk` picks a destination, goes to it.
    fn random_walk(self) -> bool {
        let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
        unsafe { TargetList::of_unit(self.0).clear(&mut VanillaPool) };
        if manager == 0 || !low_byte_bool(unsafe { F_RANDOM_WALK.hooked()(manager as *const u32, self.0 as *const i32) }) {
            return false;
        }
        self.go_to_dest_moving(false, 1)
    }

    /// `BFUnit::getNextPos(out, outDirection, step)` (`0x00499be7`): the world position `step` units on towards the
    /// destination, and the direction of that move.
    pub fn get_next_pos(self, out: u32, direction_out: u32, step: u32) {
        let (next, delta) = next_step(self.read(POSITION), self.read(bfunit_offsets::DESTINATION), step);
        crate::util::save_to_memory(out, next);
        let direction = unsafe { GET_NEAREST_DIRECTION_OF.hooked()(map() as u32, 0, delta.as_ptr()) };
        crate::util::save_to_memory(direction_out, direction);
    }

    /// `BFUnit::invalidateTarget` (`0x005b241e`): empties the path list and invalidates the cog goal's target.
    pub fn invalidate_target(self) {
        unsafe { TargetList::of_unit(self.0).clear(&mut VanillaPool) };
        self.call_cog_goal(COG_SLOT_INVALIDATE_TARGET);
    }

    /// `BFUnit::abortGoal` (`0x006022b4`): clears the goal (virtual).
    pub fn abort_goal(self) {
        self.call_self(SLOT_CLEAR_GOAL);
    }

    /// `BFUnit::goalSet(goal, argument)` (`0x006022c8`).
    pub fn goal_set(self, goal: i32, argument: u32) {
        unsafe { BFCOGGOAL_SET.hooked()(self.cog_goal() as *const u32, goal, argument as i32, 0, GOAL_SET_POSITION as *const i32, 0) };
    }

    /// `BFUnit::pickDest(position)` (`0x00602ae2`): `pickRandomDest` (virtual).
    pub fn pick_dest(self, position: u32) {
        let pick = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.0, SLOT_PICK_RANDOM_DEST) };
        unsafe { pick(self.0, position) };
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(STOP_EVERYTHING)]
    unsafe extern "thiscall" fn stop_everything(this: *const u32, clear_goal: bool, idle: bool, clear_queue: bool) {
        BFUnit(this as u32).stop_everything(clear_goal, idle, clear_queue)
    }

    #[detour(UPDATE_POSITION)]
    unsafe extern "thiscall" fn update_position(this: *const u32, elapsed: u32) {
        BFUnit(this as u32).update_position(elapsed)
    }

    #[detour(RUN_BEHAVIOR_SET)]
    unsafe extern "thiscall" fn run_behavior_set(this: *const u32) {
        BFUnit(this as u32).run_behavior_set()
    }

    #[detour(UPDATE_GOALS)]
    unsafe extern "thiscall" fn update_goals(this: *const u32) {
        BFUnit(this as u32).update_goals()
    }

    #[detour(UPDATE_SUB_GOALS)]
    unsafe extern "thiscall" fn update_sub_goals(this: *const u32) {
        BFUnit(this as u32).update_sub_goals()
    }

    #[detour(CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) -> u32 {
        u32::from(BFUnit(this as u32).check_done())
    }

    #[detour(CHECK_DONE_SUB)]
    unsafe extern "thiscall" fn check_done_sub(this: *const u32) -> u32 {
        u32::from(BFUnit(this as u32).check_done_sub())
    }

    #[detour(INTO_NEW_TILE)]
    unsafe extern "thiscall" fn into_new_tile(this: *const u32, direction: u32) {
        BFUnit(this as u32).into_new_tile(direction)
    }

    #[detour(REACHED_DESTINATION)]
    unsafe extern "thiscall" fn reached_destination(this: *const u32, position: *const glam::IVec3) -> bool {
        BFUnit(this as u32).reached_destination(position as u32)
    }

    #[detour(DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) -> u32 {
        u32::from(BFUnit(this as u32).decide())
    }

    #[detour(DECIDE_SUB)]
    unsafe extern "thiscall" fn decide_sub(this: *const u32) -> u32 {
        u32::from(BFUnit(this as u32).decide_sub())
    }

    #[detour(GET_NEXT_POS)]
    unsafe extern "thiscall" fn get_next_pos(this: *const u32, out: *const glam::IVec3, direction_out: *const u32, step: u32) {
        BFUnit(this as u32).get_next_pos(out as u32, direction_out as u32, step)
    }

    #[detour(INVALIDATE_TARGET)]
    unsafe extern "thiscall" fn invalidate_target(this: *const u32) {
        BFUnit(this as u32).invalidate_target()
    }

    #[detour(ABORT_GOAL)]
    unsafe extern "thiscall" fn abort_goal(this: *const u32, _flag: u32) {
        BFUnit(this as u32).abort_goal()
    }

    #[detour(GOAL_SET)]
    unsafe extern "thiscall" fn goal_set(this: *const u32, goal: i32, argument: u32) {
        BFUnit(this as u32).goal_set(goal, argument)
    }

    #[detour(PICK_DEST)]
    unsafe extern "thiscall" fn pick_dest(this: *const u32, position: *const glam::IVec3) {
        BFUnit(this as u32).pick_dest(position as u32)
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn stop_everything(this: u32, clear_goal: bool, idle: bool, clear_queue: bool) {
            unsafe { super::STOP_EVERYTHING_DETOUR.call(this as *const u32, clear_goal, idle, clear_queue) }
        }
        pub(crate) fn update_position(this: u32, elapsed: u32) {
            unsafe { super::UPDATE_POSITION_DETOUR.call(this as *const u32, elapsed) }
        }
        pub(crate) fn run_behavior_set(this: u32) {
            unsafe { super::RUN_BEHAVIOR_SET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update_goals(this: u32) {
            unsafe { super::UPDATE_GOALS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update_sub_goals(this: u32) {
            unsafe { super::UPDATE_SUB_GOALS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) -> bool {
            unsafe { super::CHECK_DONE_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn check_done_sub(this: u32) -> bool {
            unsafe { super::CHECK_DONE_SUB_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn into_new_tile(this: u32, direction: u32) {
            unsafe { super::INTO_NEW_TILE_DETOUR.call(this as *const u32, direction) }
        }
        pub(crate) fn reached_destination(this: u32, position: u32) -> bool {
            unsafe { super::REACHED_DESTINATION_DETOUR.call(this as *const u32, position as *const glam::IVec3) }
        }
        pub(crate) fn decide(this: u32) -> bool {
            unsafe { super::DECIDE_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn decide_sub(this: u32) -> bool {
            unsafe { super::DECIDE_SUB_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn get_next_pos(this: u32, out: u32, direction_out: u32, step: u32) {
            unsafe { super::GET_NEXT_POS_DETOUR.call(this as *const u32, out as *const glam::IVec3, direction_out as *const u32, step) }
        }
        pub(crate) fn invalidate_target(this: u32) {
            unsafe { super::INVALIDATE_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn abort_goal(this: u32, flag: u32) {
            unsafe { super::ABORT_GOAL_DETOUR.call(this as *const u32, flag) }
        }
        pub(crate) fn goal_set(this: u32, goal: i32, argument: u32) {
            unsafe { super::GOAL_SET_DETOUR.call(this as *const u32, goal, argument) }
        }
        pub(crate) fn pick_dest(this: u32, position: u32) {
            unsafe { super::PICK_DEST_DETOUR.call(this as *const u32, position as *const glam::IVec3) }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit tick detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_stops_at_the_destination() {
        assert_eq!(next_step([10, 20, 0], [13, 24, 0], 5), ([13, 24, 0], [3, 4, 0]));
        assert_eq!(next_step([10, 20, 0], [13, 24, 0], 50), ([13, 24, 0], [3, 4, 0]));
    }

    #[test]
    fn a_short_step_scales_the_offset_towards_zero() {
        assert_eq!(next_step([0, 0, 0], [30, -40, 0], 7), ([4, -5, 0], [4, -5, 0]));
    }

    #[test]
    fn square_roots_truncate() {
        assert_eq!(truncated_sqrt(0), 0);
        assert_eq!(truncated_sqrt(24), 4);
        assert_eq!(truncated_sqrt(25), 5);
        assert_eq!(truncated_sqrt(-1), 0);
    }
}
