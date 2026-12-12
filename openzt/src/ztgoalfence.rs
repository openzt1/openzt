//! Fence repair goals: `ZTGoalGoToFence` (sub-goal id `0x10` / `16`, `0x18` bytes, `BFSubGoal` subclass, vtable
//! `0x00632804`) and `ZTGoalFixFence` (sub-goal id `0x11` / `17`, `0x18` bytes, `BFSubGoal` subclass, vtable
//! `0x0063398c`).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so each class keeps its layout and the Rust bodies run in place. Both cache the owning `ZTMaint*` at
//! `+0x14` (`0` unless the unit passes `isCastClass(CAST_ZTMaint)`).
//!
//! Where vanilla dereferences a null tile or a null entity type, the port treats it as "nothing there":
//! `findFenceToFix` skips a fence without a tile or neighbour, and `fixFence` passes a missing neighbour on to
//! `fixFenceOnTile`, which ignores it.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::{GET_TILE as BFENTITY_GET_TILE, SET_BSNEW as BFENTITY_SET_BSNEW},
        bfmap::{DISTANCE_CARTESIAN_SQUARED as BFMAP_DISTANCE_CARTESIAN_SQUARED, GET_NEIGHBOR_0 as BFMAP_GET_NEIGHBOR},
        bftile::IS_CLEAR_FOR_WALK as BFTILE_IS_CLEAR_FOR_WALK,
        bfunit::{GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_SUB as BFUNIT_GO_TO_DEST_SUB},
        poolalloc::DEALLOCATE_N_4 as POOL_DEALLOCATE_N_4,
        standalone::FIX_FENCE_ON_TILE,
        ztfence::{
            GET_DETERIORATION as ZTFENCE_GET_DETERIORATION, GET_MWTILE as ZTFENCE_GET_MWTILE,
            IS_ELECTRIFIED as ZTFENCE_IS_ELECTRIFIED,
        },
        ztgoalfixfence::{
            CHECK_DONE as FIX_FENCE_CHECK_DONE, COMPLETE as FIX_FENCE_COMPLETE, CONSTRUCTOR as FIX_FENCE_CONSTRUCTOR,
            FIX_FENCE as FIX_FENCE_FIX_FENCE, GET_TYPE as FIX_FENCE_GET_TYPE, INIT as FIX_FENCE_INIT,
            IS_FENCE_TO_FIX as FIX_FENCE_IS_FENCE_TO_FIX,
        },
        ztgoalgotofence::{
            CHECK_DONE as GO_TO_FENCE_CHECK_DONE, COMPLETE as GO_TO_FENCE_COMPLETE,
            CONSTRUCTOR as GO_TO_FENCE_CONSTRUCTOR, DECIDE as GO_TO_FENCE_DECIDE,
            FIND_FENCE_TO_FIX as GO_TO_FENCE_FIND_FENCE_TO_FIX, GET_TYPE as GO_TO_FENCE_GET_TYPE,
        },
        ztmaint::{
            FINISH_TASK as ZTMAINT_FINISH_TASK, FIND_FENCE_TO_FIX_ON_TILE as ZTMAINT_FIND_FENCE_TO_FIX_ON_TILE,
            GET_FENCE_LIST as ZTMAINT_GET_FENCE_LIST, IS_TARGETED as ZTMAINT_IS_TARGETED,
        },
        ztstaff::{ADD_INVALID_TILE as ZTSTAFF_ADD_INVALID_TILE, IS_INVALID_TILE as ZTSTAFF_IS_INVALID_TILE},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztgoalmaint::{
        base, construct_maint_goal, destruct_maint_goal, entity_casts_to, goal_offsets, type_casts_to,
        unit_set_goal_tile, ENTITY_BS_NAME_54, ENTITY_TYPE_128, MAINT_TARGET_TILE_234, MAINT_TASK_2C0,
        MAINT_TASK_FAILED_2A4, RVA_GLOBAL_ZTWORLDMGR, RVA_TAG_ZTMAINT, TASK_ASSIGNED_UNIT_8, WORLDMGR_MAP_OFFSET,
    },
};

/// Both goals are `0x18` bytes (`BFSubGoal` `0x14` + `ZTMaint*` `0x4`).
pub const FENCE_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Vtable RVAs (`va - 0x00400000`).
pub const GO_TO_FENCE_VTABLE_RVA: u32 = 0x0023_2804;
pub const FIX_FENCE_VTABLE_RVA: u32 = 0x0023_398c;

/// Sub-goal type IDs.
pub const GO_TO_FENCE_GOAL_TYPE: i32 = 0x10;
pub const FIX_FENCE_GOAL_TYPE: i32 = 0x11;

/// Both scalar-deleting destructors end in `MOV EAX, ESI; POP ESI; RET 4` and so return `this` (typed `()` in
/// `generated.rs`; surfaced for the next regeneration).
pub(crate) const GO_TO_FENCE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0049_e39c);
pub(crate) const FIX_FENCE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0059_a440);

const RVA_TAG_ZTFENCE: u32 = 0x0023_8660;

/// `ZTFence` (entity) fields.
const FENCE_ROTATION_12C: u32 = 0x12c;
const FENCE_URGENT_164: u32 = 0x164;
/// `ZTFenceType` byte that, with a non-electrified fence, makes a repair urgent.
const FENCE_TYPE_URGENT_198: u32 = 0x198;
/// Tile edge slots: the fence entities on the four edges at `+0x14 + (direction / 2) * 4`.
const TILE_EDGE_SLOTS_14: u32 = 0x14;
/// `ZTMaint` fields.
const MAINT_PREV_TASK_BIT_298: u32 = 0x298;
const MAINT_FENCE_DIRECTION_12C: u32 = 0x12c;
/// `ZTMaintType` value `> 0` makes a repair also cover the two edges either side of the fixed one.
const MAINT_TYPE_REPAIR_WIDE_1F8: u32 = 0x1f8;

/// `EDirection` value meaning "no direction".
const NO_DIRECTION: u32 = 0xffff_ffff;

fn map_address() -> u32 {
    get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET
}

fn get_neighbor(tile: u32, direction: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    unsafe { BFMAP_GET_NEIGHBOR.hooked()(map_address() as *const u32, tile as *const u32, direction) }
}

fn is_fence(entity: u32) -> bool {
    entity_casts_to(entity, RVA_TAG_ZTFENCE)
}

/// The fence on edge `direction` of `tile`, or `0`.
fn edge_fence(tile: u32, direction: u32) -> u32 {
    if tile == 0 || direction == NO_DIRECTION {
        return 0;
    }
    get_from_memory::<u32>(tile + TILE_EDGE_SLOTS_14 + (direction / 2) * 4)
}

fn is_electrified(fence: u32) -> bool {
    unsafe { ZTFENCE_IS_ELECTRIFIED.hooked()(fence as *const c_void) }
}

fn get_deterioration(fence: u32) -> i32 {
    unsafe { ZTFENCE_GET_DETERIORATION.hooked()(fence as *const c_void) }
}

/// `fixFenceOnTile(tile, direction)` (`0x0059a4a4`, cdecl): heals the fence on the edge from both sides.
fn fix_fence_on_tile(tile: u32, direction: u32) {
    unsafe { FIX_FENCE_ON_TILE.hooked()(tile as *const u32, direction) };
}

fn release_task(maint: u32) {
    let task = get_from_memory::<u32>(maint + MAINT_TASK_2C0);
    if task != 0 {
        save_to_memory(task + TASK_ASSIGNED_UNIT_8, 0u32);
        save_to_memory(maint + MAINT_TASK_2C0, 0u32);
    }
}

/// `ZTMaint::findFenceToFixOnTile`: the direction of the fence to fix on `tile` (`0xffffffff` for none) and its wear.
fn find_fence_to_fix_on_tile(tile: u32) -> (u32, i32) {
    let mut wear: i32 = 0x7fff_ffff;
    let direction = unsafe {
        ZTMAINT_FIND_FENCE_TO_FIX_ON_TILE.hooked()(tile as *const u32, &mut wear as *mut i32 as *const i32)
    };
    (direction, wear)
}

// ============================================================================
// ZTGoalGoToFence (sub-goal id 0x10, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalGoToFence` instance.
#[derive(Clone, Copy, Debug)]
pub struct GoToFenceGoal(pub u32);

impl GoToFenceGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalGoToFence::ZTGoalGoToFence(unit, id)` (`0x0049e331`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, GO_TO_FENCE_VTABLE_RVA)
    }

    /// `ZTGoalGoToFence::~ZTGoalGoToFence(flags)` (`0x0049e39c`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalGoToFence::getType()` (`0x004a7a14`).
    pub fn get_type(self) -> i32 {
        GO_TO_FENCE_GOAL_TYPE
    }

    /// `ZTGoalGoToFence::checkDone()` (`0x004a79f0`).
    pub fn check_done(self) {
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
        if cur_tile == goal_tile {
            // Vanilla builds and immediately discards the stripped debug string "Done with going to fence".
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalGoToFence::complete()` (`0x0059a2b6`).
    pub fn complete(self) {
        let target_tile = get_from_memory::<u32>(self.maint() + MAINT_TARGET_TILE_234);
        self.as_bf_goal().virtual_reset_sub_target(FIX_FENCE_GOAL_TYPE, 0, target_tile);
    }

    /// `ZTGoalGoToFence::decide()` (`0x004a7a1a`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }

        let maint = self.maint();
        let mut urgent: u8 = 0;
        let mut finish_task = false;
        let mut destination: u32 = 0;
        let mut moving = false;

        let target_tile = get_from_memory::<u32>(maint + MAINT_TARGET_TILE_234);
        if target_tile == 0 {
            let from = unsafe { BFENTITY_GET_TILE.hooked()(maint as *const u32) } as u32;
            destination = unsafe {
                GO_TO_FENCE_FIND_FENCE_TO_FIX.hooked()(
                    self.0 as *const u32,
                    from as *const u32,
                    &urgent as *const u8 as *const bool,
                )
            } as u32;
        } else {
            let (direction, _) = find_fence_to_fix_on_tile(target_tile);
            let fence = if direction == NO_DIRECTION {
                0
            } else {
                let on_tile = edge_fence(target_tile, direction);
                if on_tile != 0 {
                    on_tile
                } else {
                    // Seen from the neighbour on the far side of the edge.
                    edge_fence(get_neighbor(target_tile, direction), direction.wrapping_sub(4) & 7)
                }
            };
            if fence != 0 && is_fence(fence) {
                moving = true;
                let mw_tile =
                    unsafe { ZTFENCE_GET_MWTILE.hooked()(fence as *const u32, maint as i32) } as u32;
                let path_tile = if mw_tile != 0 { mw_tile } else { target_tile };
                if unsafe { BFUNIT_GET_PATH_TILE.hooked()(maint as *const u32, path_tile as *const u32, false) } {
                    let task = get_from_memory::<u32>(maint + MAINT_TASK_2C0);
                    if task != 0 {
                        urgent = get_from_memory::<u8>(task + 0xc);
                    }
                    destination = path_tile;
                } else {
                    let _ = unsafe {
                        ZTSTAFF_ADD_INVALID_TILE.hooked()(maint as *const u32, target_tile as *const u32)
                    };
                    moving = false;
                }
            } else {
                finish_task = true;
            }
        }

        if destination != 0 && (target_tile == 0 || moving) {
            moving = unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(maint as *const u32, u32::from(urgent)) };
        }
        if destination != 0 && moving {
            // Vanilla builds and immediately discards the stripped debug string "Going to fence".
            unit_set_goal_tile(maint, destination, 1);
            return;
        }

        unit_set_goal_tile(maint, 0, 1);
        save_to_memory(maint + MAINT_TASK_FAILED_2A4, 1u8);
        self.as_bf_goal().virtual_clear();
        if finish_task {
            unsafe { ZTMAINT_FINISH_TASK.hooked()(maint as *const c_void) };
        } else {
            release_task(maint);
        }
    }

    /// `ZTGoalGoToFence::findFenceToFix(from, urgent)` (`0x0061ae12`): of every fence in the world, the tile (the
    /// fence's own or the one across its edge) nearest `from`, discounted by the fence's wear, that no other worker
    /// is heading for and that this worker can path to. Writes whether the repair is urgent to `*urgent`.
    pub fn find_fence_to_fix(self, from: u32, urgent: u32) -> u32 {
        let maint = self.maint();

        let mut list = [0u32; 3];
        unsafe { ZTMAINT_GET_FENCE_LIST.hooked()(list.as_mut_ptr() as *const c_void) };
        let count = ((list[1].wrapping_sub(list[0]) as i32) >> 2).max(0) as usize;
        let fences: Vec<u32> = (0..count).map(|i| get_from_memory::<u32>(list[0].wrapping_add((i * 4) as u32))).collect();
        if list[0] != 0 {
            let capacity = (list[2].wrapping_sub(list[0]) as i32) >> 2;
            unsafe { POOL_DEALLOCATE_N_4.hooked()(list[0] as *const u32, capacity) };
        }

        save_to_memory(urgent, 0u8);
        let mut best_tile: u32 = 0;
        let mut best_distance: i32 = 0x7fff_ffff;
        let map = map_address();
        let maint_state = get_from_memory::<i32>(maint + MAINT_PREV_TASK_BIT_298);

        for fence in fences {
            let mut fence_urgent = get_from_memory::<u8>(fence + FENCE_URGENT_164) != 0;
            let fence_type = get_from_memory::<u32>(fence + ENTITY_TYPE_128);
            // Vanilla reads `+0x198` of the cast result unchecked; a fence whose type is not a fence type reads as 0.
            let mut electrifiable = type_casts_to(fence_type, RVA_TAG_ZTFENCE)
                && get_from_memory::<u8>(fence_type + FENCE_TYPE_URGENT_198) != 0
                && !is_electrified(fence);

            let rotation = get_from_memory::<u32>(fence + FENCE_ROTATION_12C);
            let tile = unsafe { BFENTITY_GET_TILE.hooked()(fence as *const u32) } as u32;
            let neighbor = get_neighbor(tile, rotation);

            if tile != 0 && low_byte_bool(unsafe { ZTMAINT_IS_TARGETED.hooked()(maint as *const i32, tile as i32) }) {
                continue;
            }
            if neighbor != 0
                && low_byte_bool(unsafe { ZTMAINT_IS_TARGETED.hooked()(maint as *const i32, neighbor as i32) })
            {
                continue;
            }

            let wear = if maint_state == 2 || maint_state == 3 {
                0
            } else {
                let own_wear = get_deterioration(fence);
                let mut across_wear = 0;
                let across = if rotation == NO_DIRECTION { 0 } else { edge_fence(neighbor, rotation.wrapping_sub(4) & 7) };
                if across != 0 && is_fence(across) {
                    across_wear = get_deterioration(across);
                    fence_urgent |= get_from_memory::<u8>(across + FENCE_URGENT_164) != 0;
                    let across_type = get_from_memory::<u32>(across + ENTITY_TYPE_128);
                    electrifiable |= get_from_memory::<u8>(across_type + FENCE_TYPE_URGENT_198) != 0
                        && !is_electrified(fence);
                }
                own_wear.max(across_wear)
            };

            for candidate in [tile, neighbor] {
                if candidate == 0 || unsafe { ZTSTAFF_IS_INVALID_TILE.hooked()(maint as *const u32, candidate as *const u32) } {
                    continue;
                }
                let mut distance = unsafe {
                    BFMAP_DISTANCE_CARTESIAN_SQUARED.hooked()(map as *const u32, from as *const u32, candidate as *const u32)
                }
                .wrapping_sub(wear);
                if !unsafe { BFTILE_IS_CLEAR_FOR_WALK.hooked()(candidate as *const u32) } {
                    distance = distance.wrapping_add(1000);
                }
                if distance < best_distance {
                    save_to_memory(urgent, u8::from(wear > 100 || fence_urgent || electrifiable));
                    best_tile = candidate;
                    best_distance = distance;
                }
            }
        }

        if best_tile != 0
            && !unsafe { BFUNIT_GET_PATH_TILE.hooked()(maint as *const u32, best_tile as *const u32, false) }
        {
            let _ = unsafe { ZTSTAFF_ADD_INVALID_TILE.hooked()(maint as *const u32, best_tile as *const u32) };
            best_tile = 0;
        }
        best_tile
    }
}

// ============================================================================
// ZTGoalFixFence (sub-goal id 0x11, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalFixFence` instance.
#[derive(Clone, Copy, Debug)]
pub struct FixFenceGoal(pub u32);

impl FixFenceGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalFixFence::ZTGoalFixFence(unit, id)` (`0x0059a3d5`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, FIX_FENCE_VTABLE_RVA)
    }

    /// `ZTGoalFixFence::~ZTGoalFixFence(flags)` (`0x0059a440`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalFixFence::getType()` (`0x004a23ac`).
    pub fn get_type(self) -> i32 {
        FIX_FENCE_GOAL_TYPE
    }

    /// `ZTGoalFixFence::isFenceToFix(tile)` (`0x0059a1f0`): the direction of the fence to fix at `tile`, else the
    /// direction (pointing back at `tile`) of the least worn fence on one of its four edge neighbours.
    pub fn is_fence_to_fix(self, tile: u32) -> u32 {
        let (direction, _) = find_fence_to_fix_on_tile(tile);
        if direction != NO_DIRECTION {
            return direction;
        }
        let mut best_wear: i32 = 0x7fff_ffff;
        let mut result = NO_DIRECTION;
        for step in [0u32, 2, 4, 6] {
            let neighbor = get_neighbor(tile, step);
            if neighbor == 0 {
                continue;
            }
            let (found, wear) = find_fence_to_fix_on_tile(neighbor);
            if wear < best_wear {
                result = if found == NO_DIRECTION { NO_DIRECTION } else { found.wrapping_sub(4) & 7 };
                best_wear = wear;
            }
        }
        result
    }

    /// `ZTGoalFixFence::init()` (`0x0059a2ca`).
    pub fn init(self) -> bool {
        let maint = self.maint();
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        if tile != 0 {
            let direction = unsafe { FIX_FENCE_IS_FENCE_TO_FIX.hooked()(self.0 as *const u32, tile as *const u32) };
            if direction != NO_DIRECTION {
                save_to_memory(maint + MAINT_FENCE_DIRECTION_12C, direction);
                let words = VanillaString::new("bFix").release();
                let started = unsafe {
                    BFENTITY_SET_BSNEW.hooked()(
                        maint as *const u32,
                        words[0] as *const u32,
                        words[1] as *const u32,
                        words[2] as *const u32,
                        0,
                        1,
                        2,
                    )
                };
                if started {
                    // Vanilla builds and immediately discards the stripped debug string "About to fix fence".
                    return true;
                }
            }
        }
        release_task(maint);
        false
    }

    /// `ZTGoalFixFence::checkDone()` (`0x004a2370`).
    pub fn check_done(self) {
        if vanilla_string::object_bytes(self.maint() + ENTITY_BS_NAME_54) == b"bFix" {
            return;
        }
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalFixFence::fixFence()` (`0x0059a51d`): heals the fence at the goal tile and, for a worker whose type
    /// repairs wide, the two edges either side.
    pub fn fix_fence(self) -> bool {
        let maint = self.maint();
        let mut tile = self.as_bf_goal().virtual_get_goal_tile();
        if tile == 0 {
            return false;
        }

        let (mut direction, _) = find_fence_to_fix_on_tile(tile);
        if direction == NO_DIRECTION {
            let to_fix = unsafe { FIX_FENCE_IS_FENCE_TO_FIX.hooked()(self.0 as *const u32, tile as *const u32) };
            tile = get_neighbor(tile, to_fix);
            direction = if to_fix == NO_DIRECTION { NO_DIRECTION } else { to_fix.wrapping_sub(4) & 7 };
        }
        fix_fence_on_tile(tile, direction);

        let maint_type = get_from_memory::<u32>(maint + ENTITY_TYPE_128);
        if maint_type != 0
            && type_casts_to(maint_type, RVA_TAG_ZTMAINT)
            && get_from_memory::<i32>(maint_type + MAINT_TYPE_REPAIR_WIDE_1F8) > 0
        {
            let (before, after) = if direction == NO_DIRECTION {
                (NO_DIRECTION, NO_DIRECTION)
            } else {
                (direction.wrapping_sub(2) & 7, direction.wrapping_add(2) & 7)
            };
            fix_fence_on_tile(get_neighbor(tile, before), direction);
            fix_fence_on_tile(get_neighbor(tile, after), direction);
        }
        true
    }

    /// `ZTGoalFixFence::complete()` (`0x0059a596`).
    pub fn complete(self) {
        // Vanilla builds and immediately discards the stripped debug string "Fixing fence".
        unsafe { FIX_FENCE_FIX_FENCE.hooked()(self.0 as *const u32) };
        unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        self.as_bf_goal().virtual_clear();
    }
}

// ============================================================================
// Detours
// ============================================================================

#[detour_mod]
mod go_to_fence_detours {
    use super::*;

    #[detour(GO_TO_FENCE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn go_to_fence_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        GoToFenceGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GO_TO_FENCE_DESTRUCTOR)]
    unsafe extern "thiscall" fn go_to_fence_destructor(this: *const u32, flags: u8) -> *const u32 {
        GoToFenceGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GO_TO_FENCE_GET_TYPE)]
    unsafe extern "thiscall" fn go_to_fence_get_type(this: *const u32) -> i32 {
        GoToFenceGoal(this as u32).get_type()
    }

    #[detour(GO_TO_FENCE_CHECK_DONE)]
    unsafe extern "thiscall" fn go_to_fence_check_done(this: *const u32) {
        GoToFenceGoal(this as u32).check_done();
    }

    #[detour(GO_TO_FENCE_DECIDE)]
    unsafe extern "thiscall" fn go_to_fence_decide(this: *const u32) {
        GoToFenceGoal(this as u32).decide();
    }

    #[detour(GO_TO_FENCE_COMPLETE)]
    unsafe extern "thiscall" fn go_to_fence_complete(this: *const u32) {
        GoToFenceGoal(this as u32).complete();
    }

    #[detour(GO_TO_FENCE_FIND_FENCE_TO_FIX)]
    unsafe extern "thiscall" fn go_to_fence_find_fence_to_fix(
        this: *const u32,
        from: *const u32,
        urgent: *const bool,
    ) -> *const u32 {
        GoToFenceGoal(this as u32).find_fence_to_fix(from as u32, urgent as u32) as *const u32
    }
}

#[detour_mod]
mod fix_fence_detours {
    use super::*;

    #[detour(FIX_FENCE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn fix_fence_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        FixFenceGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(FIX_FENCE_DESTRUCTOR)]
    unsafe extern "thiscall" fn fix_fence_destructor(this: *const u32, flags: u8) -> *const u32 {
        FixFenceGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(FIX_FENCE_GET_TYPE)]
    unsafe extern "thiscall" fn fix_fence_get_type(this: *const u32) -> i32 {
        FixFenceGoal(this as u32).get_type()
    }

    #[detour(FIX_FENCE_IS_FENCE_TO_FIX)]
    unsafe extern "thiscall" fn fix_fence_is_fence_to_fix(this: *const u32, tile: *const u32) -> u32 {
        FixFenceGoal(this as u32).is_fence_to_fix(tile as u32)
    }

    #[detour(FIX_FENCE_INIT)]
    unsafe extern "thiscall" fn fix_fence_init(this: *const u32) -> bool {
        FixFenceGoal(this as u32).init()
    }

    #[detour(FIX_FENCE_CHECK_DONE)]
    unsafe extern "thiscall" fn fix_fence_check_done(this: *const u32) {
        FixFenceGoal(this as u32).check_done();
    }

    #[detour(FIX_FENCE_FIX_FENCE)]
    unsafe extern "thiscall" fn fix_fence_fix_fence(this: *const u32) -> bool {
        FixFenceGoal(this as u32).fix_fence()
    }

    #[detour(FIX_FENCE_COMPLETE)]
    unsafe extern "thiscall" fn fix_fence_complete(this: *const u32) {
        FixFenceGoal(this as u32).complete();
    }
}

pub fn init() {
    if let Err(e) = unsafe { go_to_fence_detours::init_detours() } {
        error!("Failed to initialize ZTGoalGoToFence detours: {:?}", e);
    }
    if let Err(e) = unsafe { fix_fence_detours::init_detours() } {
        error!("Failed to initialize ZTGoalFixFence detours: {:?}", e);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub mod live_support {
    use super::*;

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = go_to_fence_detours::status();
        status.extend(fix_fence_detours::status());
        status
    }

    pub unsafe fn call_go_to_fence_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { GO_TO_FENCE_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_go_to_fence_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { GO_TO_FENCE_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_fix_fence_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { FIX_FENCE_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_fix_fence_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { FIX_FENCE_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }
}
