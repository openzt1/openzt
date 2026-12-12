//! Tank upkeep goals: `ZTGoalCleanTank` (sub-goal id `0x18` / `24`), `ZTGoalCleaningTank` (`0x19` / `25`),
//! `ZTGoalGoToFilter` (`0x1a` / `26`) and `ZTGoalFixFilter` (`0x1b` / `27`). All are `0x18` bytes, `BFSubGoal`
//! subclasses (vtables `0x00632bbc`, `0x00632b34`, `0x00632914`, `0x00633dcc`).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so each class keeps its layout and the Rust bodies run in place. `CleanTank` and `CleaningTank` cache the
//! owning `ZTKeeper*` at `+0x14`; `GoToFilter` and `FixFilter` cache the owning `ZTMaint*` there (`0` unless the unit
//! passes `isCastClass`).
//!
//! `CleanTank` walks a keeper to a random clear tile of its tank, `CleaningTank` then plays the clean animation over a
//! random tank tile and, on arrival, cleans the water by the keeper type's `+0x204` percentage until the water is
//! cleaner than its `+0x208` threshold. `GoToFilter` walks a maintenance worker next to a tank filter, and `FixFilter`
//! services the `ZTTankFilter` on the goal tile.
//!
//! `FixFilter::checkDone` is the `ZTGoalFixFence::checkDone` body (`0x004a2370`, shared by both vtables) and is already
//! ported in `ztgoalfence.rs`. `0x006110b6` is filed under `ZTGoalCleanTank` in `generated.rs` but is the
//! `vector<uint>::push_back` over a staff member's skip-entity vector at `+0x270` (macOS `ZTStaff::addInvalidEntity`);
//! it is ported here as [`staff_add_invalid_entity`].
//!
//! Where vanilla dereferences a null entity type (a keeper type that fails the `ZTKeeper` cast in `CleaningTank`) the
//! port reads `0` instead, and `findTileNearFilter` skips the null neighbour `BFMap::getNeighbors` reports for an edge
//! off the map.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::{GET_TILE as BFENTITY_GET_TILE, SET_BSNEW as BFENTITY_SET_BSNEW},
        bfmap::GET_NEIGHBORS_0 as BFMAP_GET_NEIGHBORS,
        bftile::IS_CLEAR_FOR_WALK_BY as BFTILE_IS_CLEAR_FOR_WALK_BY,
        bfunit::{
            GET_PATH_0 as BFUNIT_GET_PATH_POS, GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_SUB as BFUNIT_GO_TO_DEST_SUB,
            GO_TO_DEST_SUB_0X4A8C55 as BFUNIT_GO_TO_DEST_SUB_NAMED,
        },
        poolalloc::DEALLOCATE_N_4 as POOL_DEALLOCATE_N_4,
        zthabitat::{
            GET_RANDOM_CLEAR_TILE_AHEAD as ZTHABITAT_GET_RANDOM_CLEAR_TILE_AHEAD,
            GET_RANDOM_TILE as ZTHABITAT_GET_RANDOM_TILE,
        },
        ztgoalcleantank::{
            CHECK_DONE as CLEAN_TANK_CHECK_DONE, COMPLETE as CLEAN_TANK_COMPLETE, CONSTRUCTOR as CLEAN_TANK_CONSTRUCTOR,
            DECIDE as CLEAN_TANK_DECIDE, GET_TYPE as CLEAN_TANK_GET_TYPE,
        },
        ztgoalcleaningtank::{
            CHECK_DONE as CLEANING_TANK_CHECK_DONE, COMPLETE as CLEANING_TANK_COMPLETE,
            CONSTRUCTOR as CLEANING_TANK_CONSTRUCTOR, DECIDE as CLEANING_TANK_DECIDE, GET_TYPE as CLEANING_TANK_GET_TYPE,
        },
        ztgoalfixfilter::{
            COMPLETE as FIX_FILTER_COMPLETE, CONSTRUCTOR as FIX_FILTER_CONSTRUCTOR, FIX_FILTER as FIX_FILTER_FIX_FILTER,
            GET_TYPE as FIX_FILTER_GET_TYPE, INIT as FIX_FILTER_INIT,
        },
        ztgoalgotofilter::{
            CHECK_DONE as GO_TO_FILTER_CHECK_DONE, COMPLETE as GO_TO_FILTER_COMPLETE,
            CONSTRUCTOR as GO_TO_FILTER_CONSTRUCTOR, DECIDE as GO_TO_FILTER_DECIDE,
            FIND_TILE_NEAR_FILTER as GO_TO_FILTER_FIND_TILE_NEAR_FILTER, GET_TYPE as GO_TO_FILTER_GET_TYPE,
        },
        ztmaint::FINISH_TASK as ZTMAINT_FINISH_TASK,
        ztstaff::ADD_INVALID_TILE as ZTSTAFF_ADD_INVALID_TILE,
        zttankexhibit::CLEAN_WATER_AMOUNT as ZTTANKEXHIBIT_CLEAN_WATER_AMOUNT,
        zttankfilter::SERVICE as ZTTANKFILTER_SERVICE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    ztgoalmaint::{
        base, construct_maint_goal, destruct_maint_goal, entity_casts_to, goal_offsets as maint_goal_offsets,
        type_casts_to, unit_set_goal_tile, ENTITY_TYPE_128, MAINT_TARGET_TILE_234, MAINT_TASK_2C0,
        MAINT_TASK_FAILED_2A4, RVA_GLOBAL_ZTWORLDMGR, TASK_ASSIGNED_UNIT_8, WORLDMGR_MAP_OFFSET,
    },
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::VanillaString,
    ztstaff::staff_offsets,
    zttankfilter::TANK_FILTER_TYPE_TAG_RVA,
};

/// All four goals are `0x18` bytes (`BFSubGoal` `0x14` + typed unit `0x4`).
pub const TANK_UPKEEP_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Vtable RVAs (`va - 0x00400000`).
pub const CLEAN_TANK_VTABLE_RVA: u32 = 0x0023_2bbc;
pub const CLEANING_TANK_VTABLE_RVA: u32 = 0x0023_2b34;
pub const GO_TO_FILTER_VTABLE_RVA: u32 = 0x0023_2914;
pub const FIX_FILTER_VTABLE_RVA: u32 = 0x0023_3dcc;

/// Sub-goal type IDs.
pub const CLEAN_TANK_GOAL_TYPE: i32 = 0x18;
pub const CLEANING_TANK_GOAL_TYPE: i32 = 0x19;
pub const GO_TO_FILTER_GOAL_TYPE: i32 = 0x1a;
pub const FIX_FILTER_GOAL_TYPE: i32 = 0x1b;

/// Scalar-deleting destructors end in `MOV EAX, ESI; POP ESI; RET 4` and so return `this`; `generated.rs` types them
/// `()`. `0x006110b6` is `ZTStaff::addInvalidEntity`, filed under `ztgoalcleantank` in `generated.rs` (retype and
/// rename it in Ghidra, then regenerate; the local definitions below can then go).
pub(crate) const CLEAN_TANK_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0048_abc2);
pub(crate) const CLEANING_TANK_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0047_f6ab);
pub(crate) const GO_TO_FILTER_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0059_591f);
pub(crate) const FIX_FILTER_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0059_5dbb);
pub(crate) const ZTSTAFF_ADD_INVALID_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> =
    FunctionDef::new(0x0061_10b6);

/// Data RVAs in `zoo.exe`.
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;

/// `BFTile` fields.
const TILE_ENTITY_10: u32 = 0x10;
const TILE_POSITION_34: u32 = 0x34;
const TILE_TERRAIN_FLAGS_83: u32 = 0x83;
const TILE_FLAGS_85: u32 = 0x85;
const TILE_NO_WALK_FLAG_20: u8 = 0x20;
const TILE_WATER_BITS_3: u8 = 0x3;

/// Tank fields: `water_level` and the water purity `CleaningTank` compares to the keeper type's threshold.
const TANK_WATER_LEVEL_188: u32 = 0x188;
const TANK_WATER_PURITY_1A8: u32 = 0x1a8;

/// `ZTKeeperType` fields: percentage of purity a cleaning pass restores and the purity at which cleaning stops.
const KEEPER_TYPE_CLEAN_TANK_PCT_204: u32 = 0x204;
const KEEPER_TYPE_CLEAN_TANK_THRESHOLD_208: u32 = 0x208;

/// `BFUnit` fields: the vertical direction (`slot_0x138` re-reads the move animation when it changes) and the
/// tank-animation selector (`3` surface, `4` submerged).
const UNIT_VERTICAL_DIRECTION_208: u32 = 0x208;
const UNIT_TANK_SELECTOR_258: u32 = 0x258;

/// Unit vtable slots.
const UNIT_SLOT_RESET_MOVE_ANIM_138: u32 = 0x138;
const UNIT_SLOT_SET_MOVE_TARGET_1B0: u32 = 0x1b0;
const UNIT_SLOT_PICK_Z_DEST_1F8: u32 = 0x1f8;
const UNIT_SLOT_GET_TANK_250: u32 = 0x250;

const TANK_SELECTOR_SURFACE: u32 = 3;
const TANK_SELECTOR_SUBMERGED: u32 = 4;

fn map_address() -> u32 {
    get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET
}

/// `unit->getTank(0)` (`ZTUnit::getTank`, slot `+0x250`).
fn unit_get_tank(unit: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, UNIT_SLOT_GET_TANK_250) };
    unsafe { f(unit, 0) }
}

fn unit_set_move_target(unit: u32, name: &VanillaString) {
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, *const u32)>(unit, UNIT_SLOT_SET_MOVE_TARGET_1B0)
    };
    unsafe { f(unit, name.as_ptr()) };
}

fn unit_pick_z_dest(unit: u32, pos: &mut [i32; 3]) {
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32)>(unit, UNIT_SLOT_PICK_Z_DEST_1F8)
    };
    unsafe { f(unit, pos.as_mut_ptr()) };
}

fn tile_position(tile: u32) -> [i32; 3] {
    [
        get_from_memory::<i32>(tile + TILE_POSITION_34),
        get_from_memory::<i32>(tile + TILE_POSITION_34 + 4),
        get_from_memory::<i32>(tile + TILE_POSITION_34 + 8),
    ]
}

fn construct_keeper_goal(this: u32, unit: u32, goal_id: i32, vtable_rva: u32) -> u32 {
    unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(vtable_rva, unit, goal_id);
    let keeper = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTKEEPER) { unit } else { 0 };
    save_to_memory::<u32>(this + maint_goal_offsets::MAINT, keeper);
    this
}

fn destruct_keeper_goal(this: u32, flags: u8) -> u32 {
    unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
}

fn release_task(maint: u32) {
    let task = get_from_memory::<u32>(maint + MAINT_TASK_2C0);
    if task != 0 {
        save_to_memory(task + TASK_ASSIGNED_UNIT_8, 0u32);
        save_to_memory(maint + MAINT_TASK_2C0, 0u32);
    }
}

/// `0x006110b6` (`ZTStaff::addInvalidEntity`): appends `entity_id` to the staff member's skip-entity vector at `+0x270`.
pub fn staff_add_invalid_entity(staff: u32, entity_id: u32) -> bool {
    crate::zthabitat::support::vector_push_pool_alloc4(staff + staff_offsets::SKIP_ENTITIES_BEGIN, entity_id);
    true
}

// ============================================================================
// ZTGoalCleanTank (sub-goal id 0x18, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalCleanTank` instance.
#[derive(Clone, Copy, Debug)]
pub struct CleanTankGoal(pub u32);

impl CleanTankGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + maint_goal_offsets::MAINT)
    }

    /// `ZTGoalCleanTank::ZTGoalCleanTank(unit, id)` (`0x0047f828`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_keeper_goal(this, unit, goal_id, CLEAN_TANK_VTABLE_RVA)
    }

    /// `ZTGoalCleanTank::~ZTGoalCleanTank(flags)` (`0x0048abc2`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_keeper_goal(this, flags)
    }

    /// `ZTGoalCleanTank::getType()` (`0x005965c6`).
    pub fn get_type(self) -> i32 {
        CLEAN_TANK_GOAL_TYPE
    }

    /// `ZTGoalCleanTank::checkDone()` (`0x0059658a`).
    pub fn check_done(self) {
        let tank = unit_get_tank(self.keeper());
        if tank == 0 || get_from_memory::<i32>(tank + TANK_WATER_LEVEL_188) < 1 {
            self.as_bf_goal().virtual_clear();
        } else if self.as_bf_goal().virtual_reached_target() {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalCleanTank::complete()` (`0x0058a82d`).
    pub fn complete(self) {
        self.as_bf_goal().virtual_reset_sub_target(CLEANING_TANK_GOAL_TYPE, 0, 0);
    }

    /// `ZTGoalCleanTank::decide()` (`0x005965cc`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_has_target() {
            return;
        }
        let keeper = self.keeper();
        let tank = unit_get_tank(keeper);
        if tank == 0 {
            return;
        }

        let tile = unsafe { ZTHABITAT_GET_RANDOM_CLEAR_TILE_AHEAD.hooked()(tank as *const u32, keeper as *const u32) } as u32;
        if tile != 0 {
            let mut pos = tile_position(tile);
            unit_set_move_target(keeper, &VanillaString::new("random"));
            unit_pick_z_dest(keeper, &mut pos);
            if unsafe { BFUNIT_GET_PATH_POS.hooked()(keeper as *const u32, pos.as_ptr(), 0) }
                && unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(keeper as *const u32, 0) }
            {
                // Vanilla builds and immediately discards the stripped debug string "Going to clean the tank".
                return;
            }
        }
        self.as_bf_goal().virtual_clear();
        // Vanilla hands the stripped debug string "Stopped going to clean the tank" to a no-op.
    }
}

// ============================================================================
// ZTGoalCleaningTank (sub-goal id 0x19, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalCleaningTank` instance.
#[derive(Clone, Copy, Debug)]
pub struct CleaningTankGoal(pub u32);

impl CleaningTankGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + maint_goal_offsets::MAINT)
    }

    /// The keeper's `ZTKeeperType` field at `offset`, or `0` when the type fails the `ZTKeeper` cast (vanilla reads
    /// the field through null).
    fn keeper_type_field(self, offset: u32) -> i32 {
        let keeper_type = get_from_memory::<u32>(self.keeper() + ENTITY_TYPE_128);
        if type_casts_to(keeper_type, RVA_TAG_ZTKEEPER) {
            get_from_memory::<i32>(keeper_type + offset)
        } else {
            0
        }
    }

    /// `ZTGoalCleaningTank::ZTGoalCleaningTank(unit, id)` (`0x0058a7ab`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_keeper_goal(this, unit, goal_id, CLEANING_TANK_VTABLE_RVA)
    }

    /// `ZTGoalCleaningTank::~ZTGoalCleaningTank(flags)` (`0x0047f6ab`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_keeper_goal(this, flags)
    }

    /// `ZTGoalCleaningTank::getType()` (`0x005961de`).
    pub fn get_type(self) -> i32 {
        CLEANING_TANK_GOAL_TYPE
    }

    /// `ZTGoalCleaningTank::checkDone()` (`0x0059619e`).
    pub fn check_done(self) {
        let tank = unit_get_tank(self.keeper());
        if tank == 0 || get_from_memory::<i32>(tank + TANK_WATER_LEVEL_188) < 1 {
            self.as_bf_goal().virtual_clear();
            return;
        }
        if self.as_bf_goal().virtual_reached_target() {
            let amount = self.keeper_type_field(KEEPER_TYPE_CLEAN_TANK_PCT_204);
            unsafe { ZTTANKEXHIBIT_CLEAN_WATER_AMOUNT.hooked()(tank as *const u32, amount) };
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalCleaningTank::complete()` (`0x0047f64a`): keeps cleaning while the tank's purity is below the keeper type's
    /// threshold.
    pub fn complete(self) {
        let tank = unit_get_tank(self.keeper());
        if tank != 0
            && get_from_memory::<i32>(tank + TANK_WATER_PURITY_1A8)
                < self.keeper_type_field(KEEPER_TYPE_CLEAN_TANK_THRESHOLD_208)
        {
            self.as_bf_goal().virtual_reset_sub_target(CLEAN_TANK_GOAL_TYPE, 0, 0);
        } else {
            self.as_bf_goal().virtual_clear();
        }
    }

    /// `ZTGoalCleaningTank::decide()` (`0x005961e4`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_has_target() {
            return;
        }
        let keeper = self.keeper();
        let tank = unit_get_tank(keeper);
        if tank == 0 {
            return;
        }

        let tile = unsafe { ZTHABITAT_GET_RANDOM_TILE.hooked()(tank as *const u32) };
        if tile != 0 {
            let mut pos = tile_position(tile);
            if get_from_memory::<u32>(keeper + UNIT_VERTICAL_DIRECTION_208) != 0 {
                save_to_memory::<u32>(keeper + UNIT_VERTICAL_DIRECTION_208, 0);
                let reset = unsafe {
                    virtual_method::<unsafe extern "thiscall" fn(u32)>(keeper, UNIT_SLOT_RESET_MOVE_ANIM_138)
                };
                unsafe { reset(keeper) };
            }
            unit_set_move_target(keeper, &VanillaString::new("level"));
            unit_pick_z_dest(keeper, &mut pos);
            if unsafe { BFUNIT_GET_PATH_POS.hooked()(keeper as *const u32, pos.as_ptr(), 0) } {
                let animation = match get_from_memory::<u32>(keeper + UNIT_TANK_SELECTOR_258) {
                    TANK_SELECTOR_SURFACE => Some("bCleanTankSurf"),
                    TANK_SELECTOR_SUBMERGED => Some("bCleanTankSub"),
                    _ => None,
                };
                if let Some(animation) = animation {
                    let name = VanillaString::new(animation);
                    if unsafe { BFUNIT_GO_TO_DEST_SUB_NAMED.hooked()(keeper as *const u32, name.as_ptr(), 0, 1) } {
                        // Vanilla builds and immediately discards the stripped debug string "Cleaning the tank".
                        return;
                    }
                }
            }
        }
        self.as_bf_goal().virtual_clear();
        // Vanilla hands the stripped debug string "Stopped cleaning the tank" to a no-op.
    }
}

// ============================================================================
// ZTGoalGoToFilter (sub-goal id 0x1a, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalGoToFilter` instance.
#[derive(Clone, Copy, Debug)]
pub struct GoToFilterGoal(pub u32);

impl GoToFilterGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + maint_goal_offsets::MAINT)
    }

    /// `ZTGoalGoToFilter::ZTGoalGoToFilter(unit, id)` (`0x005958b4`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, GO_TO_FILTER_VTABLE_RVA)
    }

    /// `ZTGoalGoToFilter::~ZTGoalGoToFilter(flags)` (`0x0059591f`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalGoToFilter::getType()` (`0x005ae362`).
    pub fn get_type(self) -> i32 {
        GO_TO_FILTER_GOAL_TYPE
    }

    /// `ZTGoalGoToFilter::checkDone()` (`0x005ae33e`).
    pub fn check_done(self) {
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        let current_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.maint() as *const u32) } as u32;
        if current_tile == goal_tile {
            // Vanilla builds and immediately discards the stripped debug string "Done with going to filter".
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalGoToFilter::complete()` (`0x00596000`).
    pub fn complete(self) {
        let target_tile = get_from_memory::<u32>(self.maint() + MAINT_TARGET_TILE_234);
        self.as_bf_goal().virtual_reset_sub_target(FIX_FILTER_GOAL_TYPE, 0, target_tile);
    }

    /// Whether `tile` is in the worker's skip-tile vector at `+0x27c`.
    fn is_skipped_tile(maint: u32, tile: u32) -> bool {
        let begin = get_from_memory::<u32>(maint + staff_offsets::SKIP_TILES_BEGIN);
        let end = get_from_memory::<u32>(maint + staff_offsets::SKIP_TILES_END);
        let mut cursor = begin;
        while cursor != end {
            if get_from_memory::<u32>(cursor) == tile {
                return true;
            }
            cursor = cursor.wrapping_add(4);
        }
        false
    }

    /// `ZTGoalGoToFilter::decide()` (`0x005ae320`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let maint = self.maint();
        let filter_tile = get_from_memory::<u32>(maint + MAINT_TARGET_TILE_234);

        if filter_tile != 0 && !Self::is_skipped_tile(maint, filter_tile) {
            let destination = unsafe {
                GO_TO_FILTER_FIND_TILE_NEAR_FILTER.hooked()(self.0 as *const u32, filter_tile as *const u32)
            } as u32;
            if destination == 0 {
                let _ = unsafe { ZTSTAFF_ADD_INVALID_TILE.hooked()(maint as *const u32, filter_tile as *const u32) };
            }
            let task = get_from_memory::<u32>(maint + MAINT_TASK_2C0);
            let urgent = if task != 0 { get_from_memory::<u8>(task + 0xc) } else { 0 };
            if destination != 0
                && unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(maint as *const u32, u32::from(urgent)) }
            {
                self.as_bf_goal().virtual_set_goal_tile(destination);
                unit_set_goal_tile(maint, filter_tile, 1);
                // Vanilla builds and immediately discards the stripped debug string "Going to filter".
                return;
            }
        }

        unit_set_goal_tile(maint, 0, 1);
        save_to_memory(maint + MAINT_TASK_FAILED_2A4, 1u8);
        self.as_bf_goal().virtual_clear();
        release_task(maint);
    }

    /// `ZTGoalGoToFilter::findTileNearFilter(filter_tile)` (`0x00595965`): the first walkable neighbour of
    /// `filter_tile`, in `BFMap::getNeighbors` order, that the worker can path to (`0` for none).
    pub fn find_tile_near_filter(self, filter_tile: u32) -> u32 {
        let maint = self.maint();

        let mut neighbors = [0u32; 3];
        unsafe { BFMAP_GET_NEIGHBORS.hooked()(map_address() as *const u32, neighbors.as_mut_ptr(), filter_tile as i32) };
        let count = ((neighbors[1].wrapping_sub(neighbors[0]) as i32) >> 2).max(0) as usize;
        let tiles: Vec<u32> =
            (0..count).map(|i| get_from_memory::<u32>(neighbors[0].wrapping_add((i * 4) as u32))).collect();
        if neighbors[0] != 0 {
            let capacity = (neighbors[2].wrapping_sub(neighbors[0]) as i32) >> 2;
            unsafe { POOL_DEALLOCATE_N_4.hooked()(neighbors[0] as *const u32, capacity) };
        }

        let walkable: Vec<u32> = tiles
            .into_iter()
            .filter(|&tile| {
                // `getNeighbors` reports `0` for an edge off the map; vanilla reads the flags through it.
                tile != 0
                    && get_from_memory::<u8>(tile + TILE_FLAGS_85) & TILE_NO_WALK_FLAG_20 == 0
                    && get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS_83) & TILE_WATER_BITS_3 == 0
                    && unsafe { BFTILE_IS_CLEAR_FOR_WALK_BY.hooked()(tile as *const u32, maint as *const u32) }
            })
            .collect();
        walkable
            .into_iter()
            .find(|&tile| unsafe { BFUNIT_GET_PATH_TILE.hooked()(maint as *const u32, tile as *const u32, false) })
            .unwrap_or(0)
    }
}

// ============================================================================
// ZTGoalFixFilter (sub-goal id 0x1b, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalFixFilter` instance.
#[derive(Clone, Copy, Debug)]
pub struct FixFilterGoal(pub u32);

impl FixFilterGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn maint(self) -> u32 {
        get_from_memory::<u32>(self.0 + maint_goal_offsets::MAINT)
    }

    /// `ZTGoalFixFilter::ZTGoalFixFilter(unit, id)` (`0x00595f06`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_maint_goal(this, unit, goal_id, FIX_FILTER_VTABLE_RVA)
    }

    /// `ZTGoalFixFilter::~ZTGoalFixFilter(flags)` (`0x00595dbb`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_maint_goal(this, flags)
    }

    /// `ZTGoalFixFilter::getType()` (`0x004a23c0`).
    pub fn get_type(self) -> i32 {
        FIX_FILTER_GOAL_TYPE
    }

    /// `ZTGoalFixFilter::init()` (`0x00595e11`).
    pub fn init(self) -> bool {
        let maint = self.maint();
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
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
                // Vanilla builds and immediately discards the stripped debug string "About to fix filter".
                return true;
            }
        }
        release_task(maint);
        false
    }

    /// `ZTGoalFixFilter::fixFilter()` (`0x00595cde`): services the tank filter on the goal tile.
    pub fn fix_filter(self) -> bool {
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        if tile == 0 {
            return false;
        }
        let filter = get_from_memory::<u32>(tile + TILE_ENTITY_10);
        if filter == 0 || !entity_casts_to(filter, TANK_FILTER_TYPE_TAG_RVA) {
            return false;
        }
        unsafe { ZTTANKFILTER_SERVICE.hooked()(filter as *const u32) };
        true
    }

    /// `ZTGoalFixFilter::complete()` (`0x00595d17`).
    pub fn complete(self) {
        // Vanilla builds and immediately discards the stripped debug string "Fixing filter".
        unsafe { FIX_FILTER_FIX_FILTER.hooked()(self.0 as *const u32) };
        unsafe { ZTMAINT_FINISH_TASK.hooked()(self.maint() as *const c_void) };
        self.as_bf_goal().virtual_clear();
    }
}

// ============================================================================
// Detours
// ============================================================================

#[detour_mod]
mod clean_tank_detours {
    use super::*;

    #[detour(CLEAN_TANK_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        CleanTankGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(CLEAN_TANK_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        CleanTankGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(CLEAN_TANK_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        CleanTankGoal(this as u32).get_type()
    }

    #[detour(CLEAN_TANK_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        CleanTankGoal(this as u32).check_done()
    }

    #[detour(CLEAN_TANK_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        CleanTankGoal(this as u32).complete()
    }

    #[detour(CLEAN_TANK_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        CleanTankGoal(this as u32).decide()
    }

    #[detour(ZTSTAFF_ADD_INVALID_ENTITY)]
    unsafe extern "thiscall" fn add_invalid_entity(this: *const u32, entity_id: u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(handled) = super::intercept::add_invalid_entity(this as u32, entity_id) {
            return handled;
        }
        staff_add_invalid_entity(this as u32, entity_id)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { CLEAN_TANK_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { CLEAN_TANK_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { CLEAN_TANK_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { CLEAN_TANK_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { CLEAN_TANK_COMPLETE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { CLEAN_TANK_DECIDE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_add_invalid_entity(this: u32, entity_id: u32) -> bool {
        unsafe { ZTSTAFF_ADD_INVALID_ENTITY_DETOUR.call(this as *const u32, entity_id) }
    }
}

#[detour_mod]
mod cleaning_tank_detours {
    use super::*;

    #[detour(CLEANING_TANK_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        CleaningTankGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(CLEANING_TANK_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        CleaningTankGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(CLEANING_TANK_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        CleaningTankGoal(this as u32).get_type()
    }

    #[detour(CLEANING_TANK_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        CleaningTankGoal(this as u32).check_done()
    }

    #[detour(CLEANING_TANK_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        CleaningTankGoal(this as u32).complete()
    }

    #[detour(CLEANING_TANK_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        CleaningTankGoal(this as u32).decide()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { CLEANING_TANK_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { CLEANING_TANK_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { CLEANING_TANK_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { CLEANING_TANK_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { CLEANING_TANK_COMPLETE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { CLEANING_TANK_DECIDE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod go_to_filter_detours {
    use super::*;

    #[detour(GO_TO_FILTER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        GoToFilterGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GO_TO_FILTER_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        GoToFilterGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GO_TO_FILTER_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        GoToFilterGoal(this as u32).get_type()
    }

    #[detour(GO_TO_FILTER_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        GoToFilterGoal(this as u32).check_done()
    }

    #[detour(GO_TO_FILTER_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        GoToFilterGoal(this as u32).complete()
    }

    #[detour(GO_TO_FILTER_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        GoToFilterGoal(this as u32).decide()
    }

    #[detour(GO_TO_FILTER_FIND_TILE_NEAR_FILTER)]
    unsafe extern "thiscall" fn find_tile_near_filter(this: *const u32, filter_tile: *const u32) -> *const i32 {
        GoToFilterGoal(this as u32).find_tile_near_filter(filter_tile as u32) as *const i32
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { GO_TO_FILTER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { GO_TO_FILTER_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { GO_TO_FILTER_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { GO_TO_FILTER_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { GO_TO_FILTER_COMPLETE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { GO_TO_FILTER_DECIDE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_find_tile_near_filter(this: u32, filter_tile: u32) -> u32 {
        unsafe { GO_TO_FILTER_FIND_TILE_NEAR_FILTER_DETOUR.call(this as *const u32, filter_tile as *const u32) as u32 }
    }
}

#[detour_mod]
mod fix_filter_detours {
    use super::*;

    #[detour(FIX_FILTER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        FixFilterGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(FIX_FILTER_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        FixFilterGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(FIX_FILTER_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        FixFilterGoal(this as u32).get_type()
    }

    #[detour(FIX_FILTER_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        FixFilterGoal(this as u32).init()
    }

    #[detour(FIX_FILTER_FIX_FILTER)]
    unsafe extern "thiscall" fn fix_filter(this: *const u32) -> bool {
        FixFilterGoal(this as u32).fix_filter()
    }

    #[detour(FIX_FILTER_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        FixFilterGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { FIX_FILTER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { FIX_FILTER_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { FIX_FILTER_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_init(this: u32) -> bool {
        unsafe { FIX_FILTER_INIT_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_fix_filter(this: u32) -> bool {
        unsafe { FIX_FILTER_FIX_FILTER_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { FIX_FILTER_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { clean_tank_detours::init_detours() } {
        error!("Failed to initialise ZTGoalCleanTank detours: {e:?}");
    }
    if let Err(e) = unsafe { cleaning_tank_detours::init_detours() } {
        error!("Failed to initialise ZTGoalCleaningTank detours: {e:?}");
    }
    if let Err(e) = unsafe { go_to_filter_detours::init_detours() } {
        error!("Failed to initialise ZTGoalGoToFilter detours: {e:?}");
    }
    if let Err(e) = unsafe { fix_filter_detours::init_detours() } {
        error!("Failed to initialise ZTGoalFixFilter detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod intercept {
    use std::sync::Mutex;

    /// `(staff, entity_id)`: answers `ZTStaff::addInvalidEntity` without touching the staff member's vector.
    pub(crate) static ADD_INVALID_ENTITY: Mutex<Option<fn(u32, u32) -> bool>> = Mutex::new(None);

    pub(super) fn add_invalid_entity(staff: u32, entity_id: u32) -> Option<bool> {
        let hook = *ADD_INVALID_ENTITY.lock().unwrap();
        hook.map(|hook| hook(staff, entity_id))
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = clean_tank_detours::status();
        out.extend(cleaning_tank_detours::status());
        out.extend(go_to_filter_detours::status());
        out.extend(fix_filter_detours::status());
        out
    }

    pub(crate) unsafe fn real_clean_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { clean_tank_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_clean_destruct(this: u32, flags: u8) -> u32 {
        unsafe { clean_tank_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_clean_get_type(this: u32) -> i32 {
        unsafe { clean_tank_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_clean_check_done(this: u32) {
        unsafe { clean_tank_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_clean_complete(this: u32) {
        unsafe { clean_tank_detours::real_complete(this) }
    }
    pub(crate) unsafe fn real_clean_decide(this: u32) {
        unsafe { clean_tank_detours::real_decide(this) }
    }
    pub(crate) unsafe fn real_add_invalid_entity(this: u32, entity_id: u32) -> bool {
        unsafe { clean_tank_detours::real_add_invalid_entity(this, entity_id) }
    }

    pub(crate) unsafe fn real_cleaning_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { cleaning_tank_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_cleaning_destruct(this: u32, flags: u8) -> u32 {
        unsafe { cleaning_tank_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_cleaning_get_type(this: u32) -> i32 {
        unsafe { cleaning_tank_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_cleaning_check_done(this: u32) {
        unsafe { cleaning_tank_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_cleaning_complete(this: u32) {
        unsafe { cleaning_tank_detours::real_complete(this) }
    }
    pub(crate) unsafe fn real_cleaning_decide(this: u32) {
        unsafe { cleaning_tank_detours::real_decide(this) }
    }

    pub(crate) unsafe fn real_go_to_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { go_to_filter_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_go_to_destruct(this: u32, flags: u8) -> u32 {
        unsafe { go_to_filter_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_go_to_get_type(this: u32) -> i32 {
        unsafe { go_to_filter_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_go_to_check_done(this: u32) {
        unsafe { go_to_filter_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_go_to_complete(this: u32) {
        unsafe { go_to_filter_detours::real_complete(this) }
    }
    pub(crate) unsafe fn real_go_to_decide(this: u32) {
        unsafe { go_to_filter_detours::real_decide(this) }
    }
    pub(crate) unsafe fn real_find_tile_near_filter(this: u32, filter_tile: u32) -> u32 {
        unsafe { go_to_filter_detours::real_find_tile_near_filter(this, filter_tile) }
    }

    pub(crate) unsafe fn real_fix_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { fix_filter_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_fix_destruct(this: u32, flags: u8) -> u32 {
        unsafe { fix_filter_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_fix_get_type(this: u32) -> i32 {
        unsafe { fix_filter_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_fix_init(this: u32) -> bool {
        unsafe { fix_filter_detours::real_init(this) }
    }
    pub(crate) unsafe fn real_fix_filter(this: u32) -> bool {
        unsafe { fix_filter_detours::real_fix_filter(this) }
    }
    pub(crate) unsafe fn real_fix_complete(this: u32) {
        unsafe { fix_filter_detours::real_complete(this) }
    }
}
