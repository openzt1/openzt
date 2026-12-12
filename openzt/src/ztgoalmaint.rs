//! Trash and maintenance goals: `ZTGoalMaintDuties` (main goal id `120` / `0x78`, `0x18` bytes, `BFGoal` subclass),
//! `ZTGoalTrashPile` (sub-goal id `7`, `0x18` bytes, `BFSubGoal` subclass), `ZTGoalSweepTrash` (sub-goal id `8`,
//! `0x18` bytes, `BFSubGoal` subclass), and `ZTGoalEmptyTrash` (sub-goal id `10` / `0xa`, `0x18` bytes, `BFSubGoal`
//! subclass).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables (`MaintDuties` `0x0063255c`, `TrashPile` `0x006326f4`, `SweepTrash` `0x00633f64`, `EmptyTrash`
//! `0x0063332c`), so each class keeps its layout and the Rust bodies run in place. All four cache the owning
//! `ZTMaint*` at `+0x14` (`0` unless the unit passes `isCastClass(CAST_ZTMaint)`).

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::{GET_TILE as BFENTITY_GET_TILE, SET_BSNEW as BFENTITY_SET_BSNEW},
        bfmap::{GET_ALL_NEIGHBORS as BFMAP_GET_ALL_NEIGHBORS, GET_NEIGHBORS_0 as BFMAP_GET_NEIGHBORS},
        bfunit::{GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_SUB as BFUNIT_GO_TO_DEST_SUB},
        poolalloc::DEALLOCATE_N_4 as POOL_DEALLOCATE_N_4,
        ztbuilding::USER_DATA_CHANGED as ZTBUILDING_USER_DATA_CHANGED,
        ztgoalemptytrash::{
            CHECK_DONE as EMPTY_TRASH_CHECK_DONE, COMPLETE as EMPTY_TRASH_COMPLETE,
            CONSTRUCTOR as EMPTY_TRASH_CONSTRUCTOR, GET_TYPE as EMPTY_TRASH_GET_TYPE, INIT as EMPTY_TRASH_INIT,
            REMOVE_TRASH_FROM_CAN as EMPTY_TRASH_REMOVE_TRASH_FROM_CAN,
        },
        ztgoalmaintduties::{
            CONSTRUCTOR as MAINT_DUTIES_CONSTRUCTOR, DECIDE as MAINT_DUTIES_DECIDE,
            GET_TYPE as MAINT_DUTIES_GET_TYPE, SET_GOAL_TO_RANDOM as MAINT_DUTIES_SET_GOAL_TO_RANDOM,
        },
        ztgoalsweeptrash::{
            CHECK_DONE as SWEEP_TRASH_CHECK_DONE, COMPLETE as SWEEP_TRASH_COMPLETE,
            CONSTRUCTOR as SWEEP_TRASH_CONSTRUCTOR, GET_TYPE as SWEEP_TRASH_GET_TYPE, INIT as SWEEP_TRASH_INIT,
            REMOVE_TRASH_FROM_GROUND as SWEEP_TRASH_REMOVE_TRASH_FROM_GROUND,
        },
        ztgoaltrashpile::{
            CHECK_DONE as TRASH_PILE_CHECK_DONE, COMPLETE as TRASH_PILE_COMPLETE,
            CONSTRUCTOR as TRASH_PILE_CONSTRUCTOR, DECIDE as TRASH_PILE_DECIDE, GET_TYPE as TRASH_PILE_GET_TYPE,
        },
        ztmaint::{
            FINISH_TASK as ZTMAINT_FINISH_TASK, IS_MATCHING_ENTITY_IN_WORLD as ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD,
            IS_TASK_AVAILABLE as ZTMAINT_IS_TASK_AVAILABLE, SET_NEW_TASK as ZTMAINT_SET_NEW_TASK,
            TRASH_IN_TILE as ZTMAINT_TRASH_IN_TILE,
        },
        ztstaff::ADD_INVALID_TILE as ZTSTAFF_ADD_INVALID_TILE,
        ztunit::FACE_TOWARD_TARGET as ZTUNIT_FACE_TOWARD_TARGET,
        ztunittype::GET_TRASH_TYPE as ZTUNITTYPE_GET_TRASH_TYPE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, VanillaString},
    ztmaint::ZTMaint,
};

/// All four goals are `0x18` bytes (`BFGoal`/`BFSubGoal` `0x14` + `ZTMaint*` `0x4`).
pub const MAINT_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Vtable RVAs (`va - 0x00400000`).
pub const MAINT_DUTIES_VTABLE_RVA: u32 = 0x0023_255c;
pub const TRASH_PILE_VTABLE_RVA: u32 = 0x0023_26f4;
pub const SWEEP_TRASH_VTABLE_RVA: u32 = 0x0023_3f64;
pub const EMPTY_TRASH_VTABLE_RVA: u32 = 0x0023_332c;

/// Goal type IDs.
pub const IDLE_GOAL_TYPE: i32 = 1;
pub const TRASH_PILE_GOAL_TYPE: i32 = 7;
pub const SWEEP_TRASH_GOAL_TYPE: i32 = 8;
pub const TRASH_CAN_GOAL_TYPE: i32 = 9;
pub const EMPTY_TRASH_GOAL_TYPE: i32 = 10;
pub const MAINT_DUTIES_GOAL_TYPE: i32 = 0x78; // 120

/// Local `FunctionDef` overrides for entries mistyped in `generated.rs` (surfaced for Ghidra retype and next
/// `generated.rs` regeneration):
/// - All four scalar-deleting destructors jump to `FUN_004a95a6` / `FUN_0052d077` / `FUN_0052cfef` / `FUN_0052d24d`
///   (`MOV EAX, ESI; POP ESI; RET 4`), returning `this` in `EAX` (typed `()` in `generated.rs`).
/// - `ZTMaint::findClosestEntity` (`0x0060c2ca`) takes 4 stack arguments `(pos, str, bool, void*)` (previously retyped
///   in `ztgoallitter.rs`).
pub(crate) const MAINT_DUTIES_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32, u8) -> *const i32> =
    FunctionDef::new(0x004a_958f);
pub(crate) const TRASH_PILE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0052_d05a);
pub(crate) const SWEEP_TRASH_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0052_cfd2);
pub(crate) const EMPTY_TRASH_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0052_d230);
const ZTMAINT_FIND_CLOSEST_ENTITY: FunctionDef<
    unsafe extern "thiscall" fn(*const u32, *const u32, *const u8, bool, *const c_void) -> u32,
> = FunctionDef::new(0x0060_c2ca);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTMaint*`, or `0` if `unit` fails `isCastClass(CAST_ZTMaint)`.
    pub const MAINT: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
pub(crate) const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_MSVC_RNG_SEED: u32 = 0x0023_8060;
const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
pub(crate) const RVA_TAG_ZTMAINT: u32 = 0x0023_8780;
/// Value is the sentinel node of `ZTMaintTaskPool`'s circular doubly-linked list (`DAT_00638fa4`).
const RVA_MAINT_TASK_LIST: u32 = 0x0023_8fa4;

/// Struct field offsets.
pub(crate) const WORLDMGR_MAP_OFFSET: u32 = 0x8;

pub(crate) const TILE_X_34: u32 = 0x34;
pub(crate) const TILE_Y_38: u32 = 0x38;

pub(crate) const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_POS_X_114: u32 = 0x114;
pub(crate) const ENTITY_TYPE_128: u32 = 0x128;

const BUILDING_TRASH_19C: u32 = 0x19c;

/// `ZTMaintType` field at `+0x1f4` (`> 0` selects `BFMap::getAllNeighbors` instead of `BFMap::getNeighbors` in
/// `ZTGoalSweepTrash::removeTrashFromGround`).
const MAINT_TYPE_SWEEP_ALL_NEIGHBORS_1F4: u32 = 0x1f4;

const UNIT_FLAG_20E: u32 = 0x20e;
pub(crate) const MAINT_TARGET_TILE_234: u32 = 0x234;
const STAFF_SKIP_TILES_BEGIN_27C: u32 = 0x27c;
const STAFF_SKIP_TILES_END_280: u32 = 0x280;
const MAINT_CUR_TASK_BIT_294: u32 = 0x294;
const MAINT_PREV_TASK_BIT_298: u32 = 0x298;
pub(crate) const MAINT_TASK_FAILED_2A4: u32 = 0x2a4;
const MAINT_AVAILABLE_TASK_COUNT_2BC: u32 = 0x2bc;
pub(crate) const MAINT_TASK_2C0: u32 = 0x2c0;

/// `ZTMaintTask` (`0x10` bytes) field offsets.
const TASK_KIND_0: u32 = 0x0;
const TASK_TILE_4: u32 = 0x4;
pub(crate) const TASK_ASSIGNED_UNIT_8: u32 = 0x8;
const TASK_PRIORITY_C: u32 = 0xc;

/// Vtable slot offsets.
pub(crate) const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const ENTITY_SLOT_SET_IS_REMOVED_A8: u32 = 0xa8;
const ENTITY_SLOT_SET_VISIBLE_CC: u32 = 0xcc;
const UNIT_SLOT_STOP_174: u32 = 0x174;
const UNIT_SLOT_SET_GOAL_TILE_2D8: u32 = 0x2d8;

pub(crate) fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn lcg_next() -> u32 {
    let addr = base() + RVA_MSVC_RNG_SEED;
    let next = get_from_memory::<u32>(addr).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    save_to_memory(addr, next);
    ((next as i32) >> 16) as u32 & 0x7fff
}

pub(crate) fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

pub(crate) fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    type_casts_to(get_from_memory::<u32>(entity + ENTITY_TYPE_128), tag_rva)
}

pub(crate) fn unit_set_goal_tile(unit: u32, tile: u32, sub_goal: u32) {
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(unit, UNIT_SLOT_SET_GOAL_TILE_2D8)
    };
    unsafe { f(unit, tile, sub_goal) };
}

fn call_unit_slot_0(unit: u32, slot: u32) {
    if unit == 0 {
        return;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, slot) };
    unsafe { f(unit) };
}

fn tile_dist_sq(tile_a: u32, tile_b: u32) -> i32 {
    if tile_a == 0 || tile_b == 0 {
        return 0x7fff_ffff;
    }
    let dx = get_from_memory::<i32>(tile_b + TILE_X_34).wrapping_sub(get_from_memory::<i32>(tile_a + TILE_X_34));
    let dy = get_from_memory::<i32>(tile_b + TILE_Y_38).wrapping_sub(get_from_memory::<i32>(tile_a + TILE_Y_38));
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

fn skip_tiles_contains(maint: u32, tile: u32) -> bool {
    let mut cur = get_from_memory::<u32>(maint + STAFF_SKIP_TILES_BEGIN_27C);
    let end = get_from_memory::<u32>(maint + STAFF_SKIP_TILES_END_280);
    while cur != end {
        if get_from_memory::<u32>(cur) == tile {
            return true;
        }
        cur = cur.wrapping_add(4);
    }
    false
}

fn task_kind_to_bit(kind: i32) -> Option<u32> {
    match kind {
        7 | 0xb => Some(1),
        9 => Some(0),
        0x10 => Some(2),
        0x1a => Some(3),
        _ => None,
    }
}

pub(crate) fn construct_maint_goal(this: u32, unit: u32, goal_id: i32, vtable_rva: u32) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.construct_subclass(vtable_rva, unit, goal_id);
    let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
    let maint = if entity_casts_to(stored_unit, RVA_TAG_ZTMAINT) { stored_unit } else { 0 };
    save_to_memory(this + goal_offsets::MAINT, maint);
    this
}

pub(crate) fn destruct_maint_goal(this: u32, flags: u8) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.scalar_deleting_destruct(flags) as u32
}

// ============================================================================
// ZTGoalMaintDuties (main goal id 120 / 0x78, BFGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalMaintDuties` instance.
#[derive(Clone, Copy, Debug)]
pub struct MaintDutiesGoal(pub u32);

impl MaintDutiesGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalMaintDuties::ZTGoalMaintDuties(unit, id)` (`0x004a964c`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, MAINT_DUTIES_VTABLE_RVA)
    }

    /// `ZTGoalMaintDuties::~ZTGoalMaintDuties(flags)` (`0x004a958f`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalMaintDuties::getType()` (`0x00439cca`).
    pub fn get_type(self) -> i32 {
        MAINT_DUTIES_GOAL_TYPE
    }

    /// `ZTGoalMaintDuties::decide()` (`0x00439cd0`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_sub_type() != 0 {
            return;
        }

        let maint = self.maint();
        if get_from_memory::<u16>(maint + MAINT_AVAILABLE_TASK_COUNT_2BC) != 0 {
            let sentinel = get_from_memory::<u32>(base() + RVA_MAINT_TASK_LIST);
            if sentinel != 0 {
                let first = get_from_memory::<u32>(sentinel);
                if first != sentinel {
                    let mut best_dist = u32::MAX;
                    let mut best_bit = u32::MAX;
                    let mut best_task: u32 = 0;

                    let mut node = first;
                    while node != sentinel {
                        let task = get_from_memory::<u32>(node + 8);
                        if let Some(bit_idx) = task_kind_to_bit(get_from_memory::<i32>(task + TASK_KIND_0)) {
                            let maint_now = self.maint();
                            let zm = ZTMaint(maint_now);
                            if bit_idx < zm.task_bit_count()
                                && low_byte_bool(unsafe {
                                    ZTMAINT_IS_TASK_AVAILABLE.hooked()(maint_now as *const i32, bit_idx)
                                })
                                && zm.task_bit(bit_idx)
                            {
                                let task_tile = get_from_memory::<u32>(task + TASK_TILE_4);
                                if !skip_tiles_contains(self.maint(), task_tile) {
                                    if best_task != 0
                                        && get_from_memory::<u8>(best_task + TASK_PRIORITY_C) != 0
                                        && get_from_memory::<u8>(task + TASK_PRIORITY_C) == 0
                                    {
                                        break;
                                    }

                                    let my_tile =
                                        unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
                                    let dist = tile_dist_sq(my_tile, task_tile) as u32;
                                    if dist < best_dist {
                                        let assigned = get_from_memory::<u32>(task + TASK_ASSIGNED_UNIT_8);
                                        let take = if assigned != 0 {
                                            let my_tile2 = unsafe {
                                                BFENTITY_GET_TILE.hooked()(self.maint() as *const u32)
                                            } as u32;
                                            let my_d = tile_dist_sq(my_tile2, task_tile);
                                            let other_tile =
                                                unsafe { BFENTITY_GET_TILE.hooked()(assigned as *const u32) } as u32;
                                            let other_d = tile_dist_sq(other_tile, task_tile);
                                            my_d < other_d
                                        } else {
                                            true
                                        };
                                        if take {
                                            best_dist = dist;
                                            best_bit = bit_idx;
                                            best_task = task;
                                        }
                                    }
                                }
                            }
                        }
                        node = get_from_memory::<u32>(node);
                    }

                    if best_task != 0 {
                        let maint_now = self.maint();
                        let prev_bit = get_from_memory::<u32>(maint_now + MAINT_CUR_TASK_BIT_294);
                        save_to_memory(maint_now + MAINT_PREV_TASK_BIT_298, prev_bit);
                        save_to_memory(maint_now + MAINT_CUR_TASK_BIT_294, best_bit);
                        save_to_memory(maint_now + MAINT_TASK_FAILED_2A4, 0u8);

                        let sub_kind = get_from_memory::<i32>(best_task + TASK_KIND_0);
                        self.as_bf_goal().virtual_reset_sub_target(sub_kind, 0, 0);

                        let target_tile = get_from_memory::<u32>(best_task + TASK_TILE_4);
                        unit_set_goal_tile(self.maint(), target_tile, 1);

                        let prev_worker = get_from_memory::<u32>(best_task + TASK_ASSIGNED_UNIT_8);
                        if prev_worker != 0 {
                            let prev_task = get_from_memory::<u32>(prev_worker + MAINT_TASK_2C0);
                            if prev_task != 0 {
                                save_to_memory(prev_task + TASK_ASSIGNED_UNIT_8, 0u32);
                                save_to_memory(prev_worker + MAINT_TASK_2C0, 0u32);
                            }
                            call_unit_slot_0(prev_worker, UNIT_SLOT_STOP_174);
                        }

                        unsafe { ZTMAINT_SET_NEW_TASK.hooked()(self.maint() as *const i32, best_task) };
                        save_to_memory(best_task + TASK_ASSIGNED_UNIT_8, self.maint());
                        return;
                    }
                }
            }
        }

        unsafe { MAINT_DUTIES_SET_GOAL_TO_RANDOM.hooked()(self.0 as *const i32) };
    }

    /// `ZTGoalMaintDuties::setGoalToRandom()` (`0x004a95cc`).
    pub fn set_goal_to_random(self) {
        self.as_bf_goal().virtual_reset(IDLE_GOAL_TYPE, 0, 0);
        save_to_memory(self.maint() + UNIT_FLAG_20E, 0u8);
        save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 0u8);
        let r1 = lcg_next() % 3;
        save_to_memory(self.maint() + MAINT_CUR_TASK_BIT_294, r1);
        let r2 = lcg_next() % 3;
        save_to_memory(self.maint() + MAINT_PREV_TASK_BIT_298, r2);
    }
}

// ============================================================================
// ZTGoalTrashPile (sub-goal id 7, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalTrashPile` instance.
#[derive(Clone, Copy, Debug)]
pub struct TrashPileGoal(pub u32);

impl TrashPileGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalTrashPile::ZTGoalTrashPile(unit, id)` (`0x0052d30c`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, TRASH_PILE_VTABLE_RVA)
    }

    /// `ZTGoalTrashPile::~ZTGoalTrashPile(flags)` (`0x0052d05a`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalTrashPile::getType()` (`0x0052cf85`).
    pub fn get_type(self) -> i32 {
        TRASH_PILE_GOAL_TYPE
    }

    /// `ZTGoalTrashPile::checkDone()` (`0x0052cef4`).
    pub fn check_done(self) {
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
        if cur_tile == goal_tile {
            // Vanilla builds and immediately discards the stripped debug string "Reached trash pile".
            self.as_bf_goal().virtual_set_done(true);
            return;
        }
        let trash_str = VanillaString::new("objectsothertrash");
        let exists = low_byte_bool(unsafe {
            ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD.hooked()(
                self.maint() as *const i32,
                trash_str.as_ptr() as *const u8,
                0,
            )
        });
        drop(trash_str);
        if !exists {
            // Vanilla builds and immediately discards the stripped debug string "Done with trash piles".
            self.as_bf_goal().virtual_clear();
        }
    }

    /// `ZTGoalTrashPile::decide()` (`0x0052cfa0`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }

        let maint = self.maint();
        let mut tile = get_from_memory::<u32>(maint + MAINT_TARGET_TILE_234);
        if tile == 0 {
            let trash_str = VanillaString::new("objectsothertrash");
            let closest = unsafe {
                ZTMAINT_FIND_CLOSEST_ENTITY.hooked()(
                    maint as *const u32,
                    (maint + ENTITY_POS_X_114) as *const u32,
                    trash_str.as_ptr() as *const u8,
                    false,
                    std::ptr::null(),
                )
            };
            drop(trash_str);
            if closest != 0 {
                tile = unsafe { BFENTITY_GET_TILE.hooked()(closest as *const u32) } as u32;
            }
        }

        if tile != 0 {
            let has_path =
                unsafe { BFUNIT_GET_PATH_TILE.hooked()(self.maint() as *const u32, tile as *const u32, false) };
            let moved = if has_path {
                unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(self.maint() as *const u32, 0) }
            } else {
                let _ = unsafe { ZTSTAFF_ADD_INVALID_TILE.hooked()(self.maint() as *const u32, tile as *const u32) };
                false
            };
            if moved {
                // Vanilla builds and immediately discards the stripped debug string "Going to trash pile".
                unit_set_goal_tile(self.maint(), tile, 1);
                return;
            }
        }

        unit_set_goal_tile(self.maint(), 0, 1);
        save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 1u8);
        self.as_bf_goal().virtual_clear();
        let maint_now = self.maint();
        let task = get_from_memory::<u32>(maint_now + MAINT_TASK_2C0);
        if task != 0 {
            save_to_memory(task + TASK_ASSIGNED_UNIT_8, 0u32);
            save_to_memory(maint_now + MAINT_TASK_2C0, 0u32);
        }
    }

    /// `ZTGoalTrashPile::complete()` (`0x0052d5f5`).
    pub fn complete(self) {
        let target_tile = get_from_memory::<u32>(self.maint() + MAINT_TARGET_TILE_234);
        self.as_bf_goal().virtual_reset_sub_target(SWEEP_TRASH_GOAL_TYPE, 0, target_tile);
    }
}

// ============================================================================
// ZTGoalSweepTrash (sub-goal id 8, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalSweepTrash` instance.
#[derive(Clone, Copy, Debug)]
pub struct SweepTrashGoal(pub u32);

impl SweepTrashGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalSweepTrash::ZTGoalSweepTrash(unit, id)` (`0x0052d6f1`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, SWEEP_TRASH_VTABLE_RVA)
    }

    /// `ZTGoalSweepTrash::~ZTGoalSweepTrash(flags)` (`0x0052cfd2`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalSweepTrash::getType()` (`0x0052d054`).
    pub fn get_type(self) -> i32 {
        SWEEP_TRASH_GOAL_TYPE
    }

    /// `ZTGoalSweepTrash::init()` (`0x0052d609`).
    pub fn init(self) -> bool {
        if self.as_bf_goal().virtual_get_goal_tile() == 0 {
            save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 1u8);
            return false;
        }
        let words = VanillaString::new("bSweep").release();
        let ok = unsafe {
            BFENTITY_SET_BSNEW.hooked()(
                self.maint() as *const u32,
                words[0] as *const u32,
                words[1] as *const u32,
                words[2] as *const u32,
                0,
                1,
                2,
            )
        };
        if !ok {
            return false;
        }
        // Vanilla builds and immediately discards the stripped debug string "Sweeping trash".
        true
    }

    /// `ZTGoalSweepTrash::checkDone()` (`0x0052d018`).
    pub fn check_done(self) {
        if vanilla_string::object_bytes(self.maint() + ENTITY_BS_NAME_54) == b"bSweep" {
            return;
        }
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalSweepTrash::removeTrashFromGround()` (`0x0052d76a`).
    pub fn remove_trash_from_ground(self) -> bool {
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        if goal_tile == 0 {
            return false;
        }

        let maint = self.maint();
        let ent_type = get_from_memory::<u32>(maint + ENTITY_TYPE_128);
        let use_all_neighbors = ent_type != 0
            && type_casts_to(ent_type, RVA_TAG_ZTMAINT)
            && get_from_memory::<i32>(ent_type + MAINT_TYPE_SWEEP_ALL_NEIGHBORS_1F4) > 0;

        let mut raw_vec = [0u32; 3];
        let map = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET;
        if use_all_neighbors {
            let _ = unsafe { BFMAP_GET_ALL_NEIGHBORS.hooked()(map as *const u32, raw_vec.as_mut_ptr(), goal_tile as i32) };
        } else {
            let _ = unsafe { BFMAP_GET_NEIGHBORS.hooked()(map as *const u32, raw_vec.as_mut_ptr(), goal_tile as i32) };
        }

        let count = ((raw_vec[1].wrapping_sub(raw_vec[0]) as i32) >> 2).max(0) as usize;
        let mut tiles = Vec::with_capacity(count + 1);
        for i in 0..count {
            tiles.push(get_from_memory::<u32>(raw_vec[0].wrapping_add((i * 4) as u32)));
        }
        if raw_vec[0] != 0 {
            let cap = (raw_vec[2].wrapping_sub(raw_vec[0]) as i32) >> 2;
            unsafe { POOL_DEALLOCATE_N_4.hooked()(raw_vec[0] as *const u32, cap) };
        }
        tiles.push(goal_tile);

        let trash_type = unsafe { ZTUNITTYPE_GET_TRASH_TYPE.hooked()() } as u32;
        let mut removed = false;
        for tile in tiles {
            if tile == 0 {
                continue;
            }
            for slot_off in [0x4u32, 0x8, 0xc, 0x10] {
                let ent = get_from_memory::<u32>(tile + slot_off);
                if ent != 0 && get_from_memory::<u32>(ent + ENTITY_TYPE_128) == trash_type {
                    let set_visible = unsafe {
                        virtual_method::<unsafe extern "thiscall" fn(u32, u8)>(ent, ENTITY_SLOT_SET_VISIBLE_CC)
                    };
                    unsafe { set_visible(ent, 0) };
                    let set_is_removed = unsafe {
                        virtual_method::<unsafe extern "thiscall" fn(u32, u8, u8)>(ent, ENTITY_SLOT_SET_IS_REMOVED_A8)
                    };
                    unsafe { set_is_removed(ent, 1, 0) };
                    removed = true;
                }
            }
        }
        removed
    }

    /// `ZTGoalSweepTrash::complete()` (`0x0052d8e8`).
    pub fn complete(self) {
        let removed = unsafe { SWEEP_TRASH_REMOVE_TRASH_FROM_GROUND.hooked()(self.0 as *const u32) };
        if !removed {
            save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 1u8);
        }
        unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        self.as_bf_goal().virtual_clear();
    }
}

// ============================================================================
// ZTGoalEmptyTrash (sub-goal id 10 / 0xa, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalEmptyTrash` instance.
#[derive(Clone, Copy, Debug)]
pub struct EmptyTrashGoal(pub u32);

impl EmptyTrashGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalEmptyTrash::ZTGoalEmptyTrash(unit, id)` (`0x0048b4d1`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, EMPTY_TRASH_VTABLE_RVA)
    }

    /// `ZTGoalEmptyTrash::~ZTGoalEmptyTrash(flags)` (`0x0052d230`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalEmptyTrash::getType()` (`0x0052d2b2`).
    pub fn get_type(self) -> i32 {
        EMPTY_TRASH_GOAL_TYPE
    }

    /// `ZTGoalEmptyTrash::init()` (`0x0048b3f2`).
    pub fn init(self) -> bool {
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        if tile != 0 && unsafe { ZTMAINT_TRASH_IN_TILE.hooked()(tile as *const u32) } != 0 {
            // Vanilla builds and immediately discards the stripped debug string "Emptying trashcan".
            let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
            if cur_tile != tile {
                unsafe { ZTUNIT_FACE_TOWARD_TARGET.hooked()(self.maint() as *const u32) };
            }
            let words = VanillaString::new("bEmpty").release();
            let _ = unsafe {
                BFENTITY_SET_BSNEW.hooked()(
                    self.maint() as *const u32,
                    words[0] as *const u32,
                    words[1] as *const u32,
                    words[2] as *const u32,
                    0,
                    1,
                    2,
                )
            };
            return true;
        }
        // Vanilla builds and immediately discards the stripped debug string "Can't empty trashcan".
        save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 1u8);
        unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        false
    }

    /// `ZTGoalEmptyTrash::checkDone()` (`0x0052d276`).
    pub fn check_done(self) {
        if vanilla_string::object_bytes(self.maint() + ENTITY_BS_NAME_54) == b"bEmpty" {
            return;
        }
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalEmptyTrash::removeTrashFromCan()` (`0x0059bdc1`).
    pub fn remove_trash_from_can(self) -> bool {
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        if tile == 0 {
            return false;
        }
        let mut removed = false;
        for slot_off in [0x4u32, 0x8, 0xc, 0x10] {
            let ent = get_from_memory::<u32>(tile + slot_off);
            if ent != 0
                && entity_casts_to(ent, RVA_TAG_ZTBUILDING)
                && get_from_memory::<u32>(ent + BUILDING_TRASH_19C) != 0
            {
                save_to_memory(ent + BUILDING_TRASH_19C, 0u32);
                unsafe { ZTBUILDING_USER_DATA_CHANGED.hooked()(ent as *const u32) };
                removed = true;
            }
        }
        removed
    }

    /// `ZTGoalEmptyTrash::complete()` (`0x0059be1c`).
    pub fn complete(self) {
        let removed = unsafe { EMPTY_TRASH_REMOVE_TRASH_FROM_CAN.hooked()(self.0 as *const u32) };
        if !removed {
            save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 1u8);
        }
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        // Vanilla passes a null goal tile straight to `trashInTile` and faults; a null tile holds no trash here.
        let trash_left = tile != 0 && unsafe { ZTMAINT_TRASH_IN_TILE.hooked()(tile as *const u32) } != 0;
        if !trash_left {
            self.as_bf_goal().virtual_clear();
            unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        } else {
            self.as_bf_goal().virtual_reset_sub_target(TRASH_CAN_GOAL_TYPE, 0, 0);
            unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        }
    }
}

// ============================================================================
// Detours
// ============================================================================

#[detour_mod]
mod maint_duties_detours {
    use super::*;

    #[detour(MAINT_DUTIES_CONSTRUCTOR)]
    unsafe extern "thiscall" fn maint_duties_constructor(
        this: *const i32,
        unit: *const u32,
        goal_id: i32,
    ) -> *const i32 {
        MaintDutiesGoal::construct(this as u32, unit as u32, goal_id) as *const i32
    }

    #[detour(MAINT_DUTIES_DESTRUCTOR)]
    unsafe extern "thiscall" fn maint_duties_destructor(this: *const i32, flags: u8) -> *const i32 {
        MaintDutiesGoal::destruct(this as u32, flags) as *const i32
    }

    #[detour(MAINT_DUTIES_GET_TYPE)]
    unsafe extern "thiscall" fn maint_duties_get_type(this: *const i32) -> i32 {
        MaintDutiesGoal(this as u32).get_type()
    }

    #[detour(MAINT_DUTIES_DECIDE)]
    unsafe extern "thiscall" fn maint_duties_decide(this: *const i32) {
        MaintDutiesGoal(this as u32).decide();
    }

    #[detour(MAINT_DUTIES_SET_GOAL_TO_RANDOM)]
    unsafe extern "thiscall" fn maint_duties_set_goal_to_random(this: *const i32) {
        MaintDutiesGoal(this as u32).set_goal_to_random();
    }
}

#[detour_mod]
mod trash_pile_detours {
    use super::*;

    #[detour(TRASH_PILE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn trash_pile_constructor(
        this: *const u32,
        unit: *const u32,
        goal_id: i32,
    ) -> *const u32 {
        TrashPileGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(TRASH_PILE_DESTRUCTOR)]
    unsafe extern "thiscall" fn trash_pile_destructor(this: *const u32, flags: u8) -> *const u32 {
        TrashPileGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(TRASH_PILE_GET_TYPE)]
    unsafe extern "thiscall" fn trash_pile_get_type(this: *const u32) -> i32 {
        TrashPileGoal(this as u32).get_type()
    }

    #[detour(TRASH_PILE_CHECK_DONE)]
    unsafe extern "thiscall" fn trash_pile_check_done(this: *const u32) {
        TrashPileGoal(this as u32).check_done();
    }

    #[detour(TRASH_PILE_DECIDE)]
    unsafe extern "thiscall" fn trash_pile_decide(this: *const u32) {
        TrashPileGoal(this as u32).decide();
    }

    #[detour(TRASH_PILE_COMPLETE)]
    unsafe extern "thiscall" fn trash_pile_complete(this: *const u32) {
        TrashPileGoal(this as u32).complete();
    }
}

#[detour_mod]
mod sweep_trash_detours {
    use super::*;

    #[detour(SWEEP_TRASH_CONSTRUCTOR)]
    unsafe extern "thiscall" fn sweep_trash_constructor(
        this: *const u32,
        unit: *const u32,
        goal_id: i32,
    ) -> *const u32 {
        SweepTrashGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(SWEEP_TRASH_DESTRUCTOR)]
    unsafe extern "thiscall" fn sweep_trash_destructor(this: *const u32, flags: u8) -> *const u32 {
        SweepTrashGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(SWEEP_TRASH_GET_TYPE)]
    unsafe extern "thiscall" fn sweep_trash_get_type(this: *const u32) -> i32 {
        SweepTrashGoal(this as u32).get_type()
    }

    #[detour(SWEEP_TRASH_INIT)]
    unsafe extern "thiscall" fn sweep_trash_init(this: *const u32) -> bool {
        SweepTrashGoal(this as u32).init()
    }

    #[detour(SWEEP_TRASH_CHECK_DONE)]
    unsafe extern "thiscall" fn sweep_trash_check_done(this: *const u32) {
        SweepTrashGoal(this as u32).check_done();
    }

    #[detour(SWEEP_TRASH_REMOVE_TRASH_FROM_GROUND)]
    unsafe extern "thiscall" fn sweep_trash_remove_trash_from_ground(this: *const u32) -> bool {
        SweepTrashGoal(this as u32).remove_trash_from_ground()
    }

    #[detour(SWEEP_TRASH_COMPLETE)]
    unsafe extern "thiscall" fn sweep_trash_complete(this: *const u32) {
        SweepTrashGoal(this as u32).complete();
    }
}

#[detour_mod]
mod empty_trash_detours {
    use super::*;

    #[detour(EMPTY_TRASH_CONSTRUCTOR)]
    unsafe extern "thiscall" fn empty_trash_constructor(
        this: *const u32,
        unit: *const u32,
        goal_id: i32,
    ) -> *const u32 {
        EmptyTrashGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(EMPTY_TRASH_DESTRUCTOR)]
    unsafe extern "thiscall" fn empty_trash_destructor(this: *const u32, flags: u8) -> *const u32 {
        EmptyTrashGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(EMPTY_TRASH_GET_TYPE)]
    unsafe extern "thiscall" fn empty_trash_get_type(this: *const u32) -> i32 {
        EmptyTrashGoal(this as u32).get_type()
    }

    #[detour(EMPTY_TRASH_INIT)]
    unsafe extern "thiscall" fn empty_trash_init(this: *const u32) -> bool {
        EmptyTrashGoal(this as u32).init()
    }

    #[detour(EMPTY_TRASH_CHECK_DONE)]
    unsafe extern "thiscall" fn empty_trash_check_done(this: *const u32) {
        EmptyTrashGoal(this as u32).check_done();
    }

    #[detour(EMPTY_TRASH_REMOVE_TRASH_FROM_CAN)]
    unsafe extern "thiscall" fn empty_trash_remove_trash_from_can(this: *const u32) -> bool {
        EmptyTrashGoal(this as u32).remove_trash_from_can()
    }

    #[detour(EMPTY_TRASH_COMPLETE)]
    unsafe extern "thiscall" fn empty_trash_complete(this: *const u32) {
        EmptyTrashGoal(this as u32).complete();
    }
}

pub fn init() {
    if let Err(e) = unsafe { maint_duties_detours::init_detours() } {
        error!("Failed to initialize ZTGoalMaintDuties detours: {:?}", e);
    }
    if let Err(e) = unsafe { trash_pile_detours::init_detours() } {
        error!("Failed to initialize ZTGoalTrashPile detours: {:?}", e);
    }
    if let Err(e) = unsafe { sweep_trash_detours::init_detours() } {
        error!("Failed to initialize ZTGoalSweepTrash detours: {:?}", e);
    }
    if let Err(e) = unsafe { empty_trash_detours::init_detours() } {
        error!("Failed to initialize ZTGoalEmptyTrash detours: {:?}", e);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub mod live_support {
    use super::*;

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = maint_duties_detours::status();
        status.extend(trash_pile_detours::status());
        status.extend(sweep_trash_detours::status());
        status.extend(empty_trash_detours::status());
        status
    }

    pub unsafe fn call_maint_duties_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { MAINT_DUTIES_DESTRUCTOR.original()(this as *const i32, flags) as u32 }
    }

    pub unsafe fn call_maint_duties_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { MAINT_DUTIES_DESTRUCTOR.hooked()(this as *const i32, flags) as u32 }
    }

    pub unsafe fn call_trash_pile_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { TRASH_PILE_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_trash_pile_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { TRASH_PILE_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_sweep_trash_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { SWEEP_TRASH_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_sweep_trash_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { SWEEP_TRASH_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_empty_trash_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { EMPTY_TRASH_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_empty_trash_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { EMPTY_TRASH_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }
}
