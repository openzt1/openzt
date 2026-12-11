//! Guest litter & maintenance sub-goals (`ZTGoalZooDoo`, `ZTGoalBagDoo`, `ZTGoalTrashCan`),
//! all `BFSubGoal` subclasses (`0x18` bytes: `BFGoal` + `ZTMaint*` at `+0x14`) built by `ZTGoalFactory::createSub`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through
//! their vtables, so each class keeps its layout (`0x18` bytes) and vtable and the Rust bodies run in place.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::{GET_TILE as BFENTITY_GET_TILE, SET_BSNEW as BFENTITY_SET_BSNEW},
        bfmap::{
            ARE_NEIGHBORS as BFMAP_ARE_NEIGHBORS, DISTANCE_CARTESIAN_SQUARED as BFMAP_DISTANCE_CARTESIAN_SQUARED,
            GET_NEIGHBORS_0 as BFMAP_GET_NEIGHBORS,
        },
        bftile::IS_IN_ZOO as BFTILE_IS_IN_ZOO,
        bfunit::{GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_SUB as BFUNIT_GO_TO_DEST_SUB},
        msvc_std::RAND as MSVC_RAND,
        poolalloc::DEALLOCATE_N_4 as POOL_DEALLOCATE_N_4,
        ztgamemgr::REMOVED_ZOO_DOO as ZTGAMEMGR_REMOVED_ZOO_DOO,
        ztgoalbagdoo::{
            CHECK_DONE as BAGDOO_CHECK_DONE, COMPLETE as BAGDOO_COMPLETE, CONSTRUCTOR as BAGDOO_CONSTRUCTOR,
            GET_TYPE as BAGDOO_GET_TYPE, INIT as BAGDOO_INIT, REMOVE_ZOODOO as BAGDOO_REMOVE_ZOODOO,
        },
        ztgoaltrashcan::{
            CHECK_DONE as TRASHCAN_CHECK_DONE, COMPLETE as TRASHCAN_COMPLETE, CONSTRUCTOR as TRASHCAN_CONSTRUCTOR,
            DECIDE as TRASHCAN_DECIDE, FIND_NEAREST_TRASH_CAN as TRASHCAN_FIND_NEAREST_TRASH_CAN,
            GET_TYPE as TRASHCAN_GET_TYPE,
        },
        ztgoalzoodoo::{
            CHECK_DONE as ZOODOO_CHECK_DONE, COMPLETE as ZOODOO_COMPLETE, CONSTRUCTOR as ZOODOO_CONSTRUCTOR,
            DECIDE as ZOODOO_DECIDE, GET_TYPE as ZOODOO_GET_TYPE,
        },
        zthabitat::GET_NUM_ANIMALS_0 as ZTHABITAT_GET_NUM_ANIMALS,
        ztmaint::{
            FINISH_TASK as ZTMAINT_FINISH_TASK, IS_MATCHING_ENTITY_IN_WORLD as ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD,
            IS_TARGETED as ZTMAINT_IS_TARGETED, TRASH_IN_TILE as ZTMAINT_TRASH_IN_TILE,
        },
        ztstaff::ADD_INVALID_TILE as ZTSTAFF_ADD_INVALID_TILE,
        ztunittype::GET_DINO_DIRT_TYPE as ZTUNITTYPE_GET_DINO_DIRT_TYPE,
        ztworldmgr::SATISFIES as ZTWORLDMGR_SATISFIES,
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
};

/// All three goals are `0x18` bytes (`BFSubGoal` + `ZTMaint*` at `+0x14`).
pub const LITTER_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Vtable RVAs (`va - 0x00400000`).
pub const ZOODOO_VTABLE_RVA: u32 = 0x0023_2aac;
pub const BAGDOO_VTABLE_RVA: u32 = 0x0023_464c;
pub const TRASHCAN_VTABLE_RVA: u32 = 0x0023_266c;

/// Sub-goal type IDs.
pub const TRASHCAN_GOAL_TYPE: i32 = 0x9; // 9
pub const EMPTY_TRASH_GOAL_TYPE: i32 = 0xa; // 10
pub const ZOODOO_GOAL_TYPE: i32 = 0xb; // 11
pub const BAGDOO_GOAL_TYPE: i32 = 0xc; // 12

/// Local `FunctionDef` overrides for functions mistyped in `generated.rs`.
/// All four have been retyped in Ghidra (`/zoo.exe`); remove once `generated.rs` is regenerated.
const ZOODOO_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x004a_982b);
const BAGDOO_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0050_e4a2);
const TRASHCAN_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0052_d1c3);
const ZTMAINT_FIND_CLOSEST_ENTITY: FunctionDef<
    unsafe extern "thiscall" fn(*const u32, *const u32, *const u8, bool, *const c_void) -> u32,
> = FunctionDef::new(0x0060_c2ca);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTMaint*`, or `0` if `unit` is null or not a `ZTMaint`.
    pub const MAINT: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_MSVC_RNG_SEED: u32 = 0x0023_8060;
const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
const RVA_TAG_ZTFOOD: u32 = 0x0023_86c0;
const RVA_TAG_ZTMAINT: u32 = 0x0023_8780;

/// Struct field offsets.
const WORLDMGR_MAP_OFFSET: u32 = 0x8;
const WORLDMGR_ENTITIES_BEGIN_80: u32 = 0x80;
const WORLDMGR_ENTITIES_END_84: u32 = 0x84;

const HABITATMGR_GRID_28: u32 = 0x28;
const HABITAT_IS_OPEN_2C: u32 = 0x2c;

const TILE_SUBTILE_1_1_ENT_10: u32 = 0x10;
const TILE_X_34: u32 = 0x34;
const TILE_Y_38: u32 = 0x38;

const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_POS_X_114: u32 = 0x114;
const ENTITY_TYPE_128: u32 = 0x128;
const BUILDING_TRASH_19C: u32 = 0x19c;

const MAINT_TARGET_TILE_234: u32 = 0x234;
const MAINT_TASK_FAILED_2A4: u32 = 0x2a4;
const MAINT_TASK_2C0: u32 = 0x2c0;
const TASK_ASSIGNED_UNIT_8: u32 = 0x8;

/// Vtable slot offsets.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const ENTITY_SLOT_SET_IS_REMOVED_A8: u32 = 0xa8;
const ENTITY_SLOT_SET_VISIBLE_CC: u32 = 0xcc;
const UNIT_SLOT_SET_GOAL_TILE_2D8: u32 = 0x2d8;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn lcg_next() -> u32 {
    let addr = base() + RVA_MSVC_RNG_SEED;
    let next = get_from_memory::<u32>(addr).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    save_to_memory(addr, next);
    ((next as i32) >> 16) as u32 & 0x7fff
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE_128);
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn unit_set_goal_tile(unit: u32, tile: u32, sub_goal: u32) {
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(unit, UNIT_SLOT_SET_GOAL_TILE_2D8)
    };
    unsafe { f(unit, tile, sub_goal) };
}

fn habitat_at_tile(tile: u32) -> u32 {
    let hab_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR);
    let grid = get_from_memory::<u32>(hab_mgr + HABITATMGR_GRID_28);
    let x = get_from_memory::<i32>(tile + TILE_X_34);
    let y = get_from_memory::<i32>(tile + TILE_Y_38);
    let col = get_from_memory::<u32>(grid.wrapping_add((x.wrapping_mul(12)) as u32));
    get_from_memory::<u32>(col.wrapping_add((y.wrapping_mul(0x28)) as u32))
}

fn construct_maint_subgoal(this: u32, unit: u32, goal_id: i32, vtable_rva: u32) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.construct_subclass(vtable_rva, unit, goal_id);
    let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
    let maint = if entity_casts_to(stored_unit, RVA_TAG_ZTMAINT) { stored_unit } else { 0 };
    save_to_memory(this + goal_offsets::MAINT, maint);
    this
}

fn destruct_maint_subgoal(this: u32, flags: u8) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.scalar_deleting_destruct(flags) as u32
}

/// Thin live-memory handle over a vanilla `ZTGoalZooDoo` instance.
#[derive(Clone, Copy, Debug)]
pub struct ZooDooGoal(pub u32);

impl ZooDooGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalZooDoo::ZTGoalZooDoo(unit, id)` (`0x004a27eb`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_subgoal(this, unit, goal_id, ZOODOO_VTABLE_RVA)
    }

    /// `ZTGoalZooDoo::~ZTGoalZooDoo(flags)` (`0x004a982b`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_subgoal(this, flags)
    }

    /// `ZTGoalZooDoo::getType()` (`0x004a2746`).
    pub fn get_type(self) -> i32 {
        ZOODOO_GOAL_TYPE
    }

    /// `ZTGoalZooDoo::checkDone()` (`0x004a25df`).
    pub fn check_done(self) {
        let poo_str = VanillaString::new("objectsotherpoo");
        let exists = low_byte_bool(unsafe {
            ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD.hooked()(
                self.maint() as *const i32,
                poo_str.as_ptr() as *const u8,
                1,
            )
        });
        drop(poo_str);
        if !exists {
            self.as_bf_goal().virtual_clear();
            return;
        }
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
        if cur_tile == goal_tile {
            // Vanilla builds and immediately discards the stripped debug string "Done with zoodoo".
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalZooDoo::decide()` (`0x004a274c`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }

        let mut keep_task = true;
        let maint = self.maint();
        let mut tile = get_from_memory::<u32>(maint + MAINT_TARGET_TILE_234);

        if tile == 0 {
            let poo_str = VanillaString::new("objectsotherpoo");
            let closest = unsafe {
                ZTMAINT_FIND_CLOSEST_ENTITY.hooked()(
                    maint as *const u32,
                    (maint + ENTITY_POS_X_114) as *const u32,
                    poo_str.as_ptr() as *const u8,
                    true,
                    std::ptr::null(),
                )
            };
            drop(poo_str);
            if closest == 0 {
                keep_task = false;
            } else {
                tile = unsafe { BFENTITY_GET_TILE.hooked()(closest as *const u32) } as u32;
            }
        } else {
            let hab = habitat_at_tile(tile);
            if hab == 0
                || (get_from_memory::<u8>(hab + HABITAT_IS_OPEN_2C) == 0
                    && unsafe { ZTHABITAT_GET_NUM_ANIMALS.hooked()(hab as *const u32, true) } != 0)
            {
                keep_task = false;
                tile = 0;
            }
        }

        if keep_task && tile != 0 {
            let has_path = unsafe { BFUNIT_GET_PATH_TILE.hooked()(self.maint() as *const u32, tile as *const u32, false) };
            let moved = if has_path {
                unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(self.maint() as *const u32, 0) }
            } else {
                let _ = unsafe { ZTSTAFF_ADD_INVALID_TILE.hooked()(self.maint() as *const u32, tile as *const u32) };
                false
            };
            if moved {
                unit_set_goal_tile(self.maint(), tile, 1);
                // Vanilla builds and immediately discards the stripped debug string "Going to zoo doo".
                return;
            }
        }

        unit_set_goal_tile(self.maint(), 0, 1);
        // Vanilla builds and immediately discards the stripped debug string "Can't bag zoodoo".
        save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 1u8);
        self.as_bf_goal().virtual_clear();
        if !keep_task {
            unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        } else {
            let maint = self.maint();
            let task = get_from_memory::<u32>(maint + MAINT_TASK_2C0);
            if task != 0 {
                save_to_memory(task + TASK_ASSIGNED_UNIT_8, 0u32);
                save_to_memory(maint + MAINT_TASK_2C0, 0u32);
            }
        }
    }

    /// `ZTGoalZooDoo::complete()` (`0x0050e17f`).
    pub fn complete(self) {
        let target_tile = get_from_memory::<u32>(self.maint() + MAINT_TARGET_TILE_234);
        self.as_bf_goal().virtual_reset_sub_target(BAGDOO_GOAL_TYPE, 0, target_tile);
    }
}

/// Thin live-memory handle over a vanilla `ZTGoalBagDoo` instance.
#[derive(Clone, Copy, Debug)]
pub struct BagDooGoal(pub u32);

impl BagDooGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalBagDoo::ZTGoalBagDoo(unit, id)` (`0x0050e193`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_subgoal(this, unit, goal_id, BAGDOO_VTABLE_RVA)
    }

    /// `ZTGoalBagDoo::~ZTGoalBagDoo(flags)` (`0x0050e4a2`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_subgoal(this, flags)
    }

    /// `ZTGoalBagDoo::getType()` (`0x0050d9b1`).
    pub fn get_type(self) -> i32 {
        BAGDOO_GOAL_TYPE
    }

    /// `ZTGoalBagDoo::init()` (`0x0050e211`).
    pub fn init(self) -> bool {
        // Vanilla builds and immediately discards the stripped debug string "About to bag zoodoo".
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        if tile != 0 {
            let ent = get_from_memory::<u32>(tile + TILE_SUBTILE_1_1_ENT_10);
            if ent != 0 {
                let ent_type = get_from_memory::<u32>(ent + ENTITY_TYPE_128);
                let dino_dirt_type = unsafe { ZTUNITTYPE_GET_DINO_DIRT_TYPE.hooked()() } as u32;
                let bs_name = if ent_type == dino_dirt_type { "bBagDino" } else { "bBag" };
                let words = VanillaString::new(bs_name).release();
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
            }
        }
        true
    }

    /// `ZTGoalBagDoo::checkDone()` (`0x0050d958`).
    pub fn check_done(self) {
        let bs = vanilla_string::object_bytes(self.maint() + ENTITY_BS_NAME_54);
        if bs.as_slice() == b"bBagDino" || bs.as_slice() == b"bBag" {
            return;
        }
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalBagDoo::complete()` (`0x0050e3ef`).
    pub fn complete(self) {
        // Vanilla builds and immediately discards the stripped debug string "Bagging zoodoo".
        let _ = unsafe { BAGDOO_REMOVE_ZOODOO.hooked()(self.0 as *const u32) };
        unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        unit_set_goal_tile(self.maint(), 0, 1);
        self.as_bf_goal().virtual_clear();
    }

    /// `ZTGoalBagDoo::removeZoodoo()` (`0x0050e392`).
    pub fn remove_zoodoo(self) -> bool {
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        if tile == 0 {
            return false;
        }
        let ent = get_from_memory::<u32>(tile + TILE_SUBTILE_1_1_ENT_10);
        if ent == 0 {
            return false;
        }
        let is_food = entity_casts_to(ent, RVA_TAG_ZTFOOD);
        let set_visible = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, u8)>(ent, ENTITY_SLOT_SET_VISIBLE_CC)
        };
        unsafe { set_visible(ent, 0) };
        let set_is_removed = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, u8, u8)>(ent, ENTITY_SLOT_SET_IS_REMOVED_A8)
        };
        unsafe { set_is_removed(ent, 1, 0) };
        if !is_food {
            let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
            unsafe { ZTGAMEMGR_REMOVED_ZOO_DOO.hooked()(game_mgr as *const u32, ent as *const u32) };
        }
        true
    }
}

/// Thin live-memory handle over a vanilla `ZTGoalTrashCan` instance.
#[derive(Clone, Copy, Debug)]
pub struct TrashCanGoal(pub u32);

impl TrashCanGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::MAINT)
    }

    /// `ZTGoalTrashCan::ZTGoalTrashCan(unit, id)` (`0x0052d0a0`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_subgoal(this, unit, goal_id, TRASHCAN_VTABLE_RVA)
    }

    /// `ZTGoalTrashCan::~ZTGoalTrashCan(flags)` (`0x0052d1c3`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_subgoal(this, flags)
    }

    /// `ZTGoalTrashCan::getType()` (`0x00427177`).
    pub fn get_type(self) -> i32 {
        TRASHCAN_GOAL_TYPE
    }

    /// `ZTGoalTrashCan::checkDone()` (`0x0042717d`).
    pub fn check_done(self) {
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
        if cur_tile != goal_tile {
            return;
        }
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
        let target_tile = get_from_memory::<u32>(self.maint() + MAINT_TARGET_TILE_234);
        if cur_tile != 0 && target_tile != 0 {
            let map = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET;
            let neighbors = unsafe {
                BFMAP_ARE_NEIGHBORS.hooked()(map as *const u32, cur_tile as *const u32, target_tile as *const u32)
            };
            if neighbors {
                let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
                if unsafe { ZTMAINT_TRASH_IN_TILE.hooked()(goal_tile as *const u32) } != 0 {
                    // Vanilla builds and immediately discards the stripped debug string "Done reaching trashcan".
                    self.as_bf_goal().virtual_set_done(true);
                    return;
                }
            }
        }
        // Vanilla builds and immediately discards the stripped debug string "Done with trashcans".
        self.as_bf_goal().virtual_clear();
    }

    /// `ZTGoalTrashCan::decide()` (`0x004271a1`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }

        let mut tile = get_from_memory::<u32>(self.maint() + MAINT_TARGET_TILE_234);
        if tile == 0 {
            let trash_str = VanillaString::new("trash");
            let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) };
            let mut found_ent: i32 = 0;
            let found = unsafe {
                TRASHCAN_FIND_NEAREST_TRASH_CAN.hooked()(
                    self.0 as *const u32,
                    cur_tile,
                    trash_str.as_ptr() as *const i8,
                    &mut found_ent as *mut i32,
                )
            };
            drop(trash_str);
            if !found {
                self.fail_decide();
                return;
            }
            let ent_tile = unsafe { BFENTITY_GET_TILE.hooked()(found_ent as *const u32) } as u32;
            if unsafe { ZTMAINT_TRASH_IN_TILE.hooked()(ent_tile as *const u32) } == 0 {
                self.fail_decide();
                return;
            }
            tile = unsafe { BFENTITY_GET_TILE.hooked()(found_ent as *const u32) } as u32;
            if tile == 0 {
                self.fail_decide();
                return;
            }
        }

        let mut has_path =
            unsafe { BFUNIT_GET_PATH_TILE.hooked()(self.maint() as *const u32, tile as *const u32, false) };
        if !has_path {
            let _ = unsafe { ZTSTAFF_ADD_INVALID_TILE.hooked()(self.maint() as *const u32, tile as *const u32) };
            let mut neighbors = [0u32; 3];
            let map = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET;
            let _ = unsafe { BFMAP_GET_NEIGHBORS.hooked()(map as *const u32, neighbors.as_mut_ptr(), tile as i32) };
            let count = (neighbors[1].wrapping_sub(neighbors[0]) as i32) >> 2;
            if count != 0 {
                let idx = (lcg_next() as i32) % count;
                let neighbor_tile = get_from_memory::<u32>(neighbors[0].wrapping_add((idx.wrapping_mul(4)) as u32));
                has_path = unsafe {
                    BFUNIT_GET_PATH_TILE.hooked()(self.maint() as *const u32, neighbor_tile as *const u32, false)
                };
                if !has_path {
                    let _ = unsafe {
                        ZTSTAFF_ADD_INVALID_TILE.hooked()(self.maint() as *const u32, neighbor_tile as *const u32)
                    };
                }
            }
            if neighbors[0] != 0 {
                let cap = (neighbors[2].wrapping_sub(neighbors[0]) as i32) >> 2;
                unsafe { POOL_DEALLOCATE_N_4.hooked()(neighbors[0] as *const u32, cap) };
            }
            if !has_path {
                self.fail_decide();
                return;
            }
        }

        let moved = unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(self.maint() as *const u32, 0) };
        if moved {
            // Vanilla builds and immediately discards the stripped debug string "Going to trashcan".
            unit_set_goal_tile(self.maint(), tile, 1);
            return;
        }

        self.fail_decide();
    }

    fn fail_decide(self) {
        unit_set_goal_tile(self.maint(), 0, 1);
        save_to_memory(self.maint() + MAINT_TASK_FAILED_2A4, 1u8);
        self.as_bf_goal().virtual_clear();
        let maint = self.maint();
        let task = get_from_memory::<u32>(maint + MAINT_TASK_2C0);
        if task != 0 {
            save_to_memory(task + TASK_ASSIGNED_UNIT_8, 0u32);
            save_to_memory(maint + MAINT_TASK_2C0, 0u32);
        }
    }

    /// `ZTGoalTrashCan::complete()` (`0x0052d209`).
    pub fn complete(self) {
        let target_tile = get_from_memory::<u32>(self.maint() + MAINT_TARGET_TILE_234);
        self.as_bf_goal().virtual_reset_sub_target(EMPTY_TRASH_GOAL_TYPE, 0, target_tile);
    }

    /// `ZTGoalTrashCan::findNearestTrashCan(from_tile, need_str, out_entity)` (`0x0061b146`).
    pub fn find_nearest_trash_can(self, from_tile: i32, need_str: *const i8, out_entity: *const i32) -> bool {
        let world_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let map = world_mgr + WORLDMGR_MAP_OFFSET;
        let mut cur = get_from_memory::<u32>(world_mgr + WORLDMGR_ENTITIES_BEGIN_80);
        let end_ptr_addr = world_mgr + WORLDMGR_ENTITIES_END_84;

        let mut best_ent: u32 = 0;
        let mut best_score: i32 = i32::MAX;

        while cur != get_from_memory::<u32>(end_ptr_addr) {
            let ent = get_from_memory::<u32>(cur);
            if ent != 0 && entity_casts_to(ent, RVA_TAG_ZTBUILDING) {
                let ent_tile = unsafe { BFENTITY_GET_TILE.hooked()(ent as *const u32) } as u32;
                let in_zoo = low_byte_bool(unsafe { BFTILE_IS_IN_ZOO.hooked()(ent_tile as *const u32, 1) });
                if in_zoo
                    && low_byte_bool(unsafe {
                        ZTWORLDMGR_SATISFIES.hooked()(ent as i32, need_str, std::ptr::null())
                    })
                {
                    let trash = get_from_memory::<i32>(ent + BUILDING_TRASH_19C);
                    if trash > 0xc {
                        let ent_tile2 = unsafe { BFENTITY_GET_TILE.hooked()(ent as *const u32) } as u32;
                        let dist_sq = unsafe {
                            BFMAP_DISTANCE_CARTESIAN_SQUARED.hooked()(
                                map as *const u32,
                                from_tile as *const u32,
                                ent_tile2 as *const u32,
                            )
                        };
                        let rand_val = (unsafe { MSVC_RAND.hooked()() } as i32) % 0x3c;
                        let score = dist_sq.wrapping_add(rand_val.wrapping_sub(trash));
                        if score < best_score {
                            let ent_tile3 = unsafe { BFENTITY_GET_TILE.hooked()(ent as *const u32) };
                            let targeted = low_byte_bool(unsafe {
                                ZTMAINT_IS_TARGETED.hooked()(self.maint() as *const i32, ent_tile3)
                            });
                            if !targeted {
                                best_ent = ent;
                                best_score = score;
                            }
                        }
                    }
                }
            }
            cur = cur.wrapping_add(4);
        }

        save_to_memory(out_entity as u32, best_ent);
        best_ent != 0
    }
}

#[detour_mod]
mod zoodoo_detours {
    use super::*;

    #[detour(ZOODOO_CONSTRUCTOR)]
    unsafe extern "thiscall" fn zoodoo_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        ZooDooGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(ZOODOO_DESTRUCTOR)]
    unsafe extern "thiscall" fn zoodoo_destructor(this: *const u32, flags: u8) -> *const u32 {
        ZooDooGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(ZOODOO_GET_TYPE)]
    unsafe extern "thiscall" fn zoodoo_get_type(this: *const u32) -> i32 {
        ZooDooGoal(this as u32).get_type()
    }

    #[detour(ZOODOO_CHECK_DONE)]
    unsafe extern "thiscall" fn zoodoo_check_done(this: *const u32) {
        ZooDooGoal(this as u32).check_done();
    }

    #[detour(ZOODOO_DECIDE)]
    unsafe extern "thiscall" fn zoodoo_decide(this: *const u32) {
        ZooDooGoal(this as u32).decide();
    }

    #[detour(ZOODOO_COMPLETE)]
    unsafe extern "thiscall" fn zoodoo_complete(this: *const u32) {
        ZooDooGoal(this as u32).complete();
    }
}

#[detour_mod]
mod bagdoo_detours {
    use super::*;

    #[detour(BAGDOO_CONSTRUCTOR)]
    unsafe extern "thiscall" fn bagdoo_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        BagDooGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(BAGDOO_DESTRUCTOR)]
    unsafe extern "thiscall" fn bagdoo_destructor(this: *const u32, flags: u8) -> *const u32 {
        BagDooGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(BAGDOO_GET_TYPE)]
    unsafe extern "thiscall" fn bagdoo_get_type(this: *const u32) -> i32 {
        BagDooGoal(this as u32).get_type()
    }

    #[detour(BAGDOO_INIT)]
    unsafe extern "thiscall" fn bagdoo_init(this: *const u32) -> bool {
        BagDooGoal(this as u32).init()
    }

    #[detour(BAGDOO_CHECK_DONE)]
    unsafe extern "thiscall" fn bagdoo_check_done(this: *const u32) {
        BagDooGoal(this as u32).check_done();
    }

    #[detour(BAGDOO_COMPLETE)]
    unsafe extern "thiscall" fn bagdoo_complete(this: *const u32) {
        BagDooGoal(this as u32).complete();
    }

    #[detour(BAGDOO_REMOVE_ZOODOO)]
    unsafe extern "thiscall" fn bagdoo_remove_zoodoo(this: *const u32) -> bool {
        BagDooGoal(this as u32).remove_zoodoo()
    }
}

#[detour_mod]
mod trashcan_detours {
    use super::*;

    #[detour(TRASHCAN_CONSTRUCTOR)]
    unsafe extern "thiscall" fn trashcan_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        TrashCanGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(TRASHCAN_DESTRUCTOR)]
    unsafe extern "thiscall" fn trashcan_destructor(this: *const u32, flags: u8) -> *const u32 {
        TrashCanGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(TRASHCAN_GET_TYPE)]
    unsafe extern "thiscall" fn trashcan_get_type(this: *const u32) -> i32 {
        TrashCanGoal(this as u32).get_type()
    }

    #[detour(TRASHCAN_CHECK_DONE)]
    unsafe extern "thiscall" fn trashcan_check_done(this: *const u32) {
        TrashCanGoal(this as u32).check_done();
    }

    #[detour(TRASHCAN_DECIDE)]
    unsafe extern "thiscall" fn trashcan_decide(this: *const u32) {
        TrashCanGoal(this as u32).decide();
    }

    #[detour(TRASHCAN_COMPLETE)]
    unsafe extern "thiscall" fn trashcan_complete(this: *const u32) {
        TrashCanGoal(this as u32).complete();
    }

    #[detour(TRASHCAN_FIND_NEAREST_TRASH_CAN)]
    unsafe extern "thiscall" fn trashcan_find_nearest_trash_can(
        this: *const u32,
        from_tile: i32,
        need_str: *const i8,
        out_entity: *const i32,
    ) -> bool {
        TrashCanGoal(this as u32).find_nearest_trash_can(from_tile, need_str, out_entity)
    }
}

pub fn init() {
    if let Err(e) = unsafe { zoodoo_detours::init_detours() } {
        error!("Failed to initialize ZTGoalZooDoo detours: {:?}", e);
    }
    if let Err(e) = unsafe { bagdoo_detours::init_detours() } {
        error!("Failed to initialize ZTGoalBagDoo detours: {:?}", e);
    }
    if let Err(e) = unsafe { trashcan_detours::init_detours() } {
        error!("Failed to initialize ZTGoalTrashCan detours: {:?}", e);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub mod live_support {
    use super::*;

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = zoodoo_detours::status();
        status.extend(bagdoo_detours::status());
        status.extend(trashcan_detours::status());
        status
    }

    pub unsafe fn call_zoodoo_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { ZOODOO_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_zoodoo_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { ZOODOO_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_bagdoo_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { BAGDOO_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_bagdoo_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { BAGDOO_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_trashcan_destructor_original(this: u32, flags: u8) -> u32 {
        unsafe { TRASHCAN_DESTRUCTOR.original()(this as *const u32, flags) as u32 }
    }

    pub unsafe fn call_trashcan_destructor_hooked(this: u32, flags: u8) -> u32 {
        unsafe { TRASHCAN_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 }
    }
}
