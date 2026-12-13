//! Goal engine: `BFCogGoal` (the per-unit driver embedded in `BFUnit` at `+0x15c`) and the common header of `BFGoal`.
//!
//! Vanilla-layout-compatible (style 1): `BFCogGoal` sits inside `BFUnit` and is read by raw offset from both ported and
//! un-ported code. Its `target_name` string lives in vanilla's `PoolAlloc` heap and its `goal`/`sub_goal` objects are
//! built by `ZTGoalFactory`/`BFGoalFactory` with vanilla `operator new` and deleted through vtable slot `0`.
//!
//! Ids outside `ZTGoalFactory`'s tables (main `100..=134`, sub `1..=29`), including `0` and the idle goal `1`, fall
//! through to `BFGoalFactory`, which builds a `BFOldGoal`.

use std::{
    ffi::c_void,
    mem::{offset_of, size_of},
};

use glam::i32::IVec3;
use openzt_detour::{
    generated::{
        bfcoggoal::{
            CLEAR, CLEAR_SUB, CLEAR_SUB_0X43EACC, CLEAR_TARGET, CLEAR_TARGET_SUB, CONSTRUCTOR, DESTRUCTOR,
            GET_TARGET_GRID_POS, GET_TARGET_GRID_POS_SUB, GET_TARGET_POS, HAS_TARGET, HAS_TARGET_SUB, HAS_TILE,
            HAS_TILE_SUB, INVALIDATE_TARGET, LOAD, REACHED_TARGET, SAVE, SET, SET_ID, SET_IDSUB, SET_TARGET_GRID_POS,
            SET_TARGET_GRID_POS_SUB, SET_TARGET_POS, SET_TARGET_POS_SUB, SET_TILE, SET_TILE_SUB, UPDATE, UPDATE_SUB,
            VALID, VALID_SUB,
        },
        bfentity::{GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE},
        bfgoal::{
            CHECK_DURATION as GOAL_CHECK_DURATION, CLEAR as GOAL_CLEAR, CLEAR_TARGET as GOAL_CLEAR_TARGET,
            CONSTRUCTOR as GOAL_CONSTRUCTOR, DESTRUCTOR_0 as GOAL_DESTRUCTOR_0, DESTRUCTOR_1 as GOAL_DESTRUCTOR_1,
            GET_DONE as GOAL_GET_DONE, GET_GOAL_ID as GOAL_GET_GOAL_ID,
            GET_GOAL_TARGET_GRID_POS as GOAL_GET_GOAL_TARGET_GRID_POS,
            GET_GOAL_TARGET_POS as GOAL_GET_GOAL_TARGET_POS, GET_GOAL_TILE as GOAL_GET_GOAL_TILE,
            GET_SUB_GOAL as GOAL_GET_SUB_GOAL, GET_SUB_TYPE as GOAL_GET_SUB_TYPE,
            GET_TARGET_ENTITY as GOAL_GET_TARGET_ENTITY, INVALIDATE_TARGET as GOAL_INVALIDATE_TARGET,
            IS_VALID as GOAL_IS_VALID, RESET as GOAL_RESET, RESET_SUB_0 as GOAL_RESET_SUB_0,
            RESET_SUB_1 as GOAL_RESET_SUB_1, SET_DONE as GOAL_SET_DONE, SET_DURATION as GOAL_SET_DURATION,
            SET_GOAL_ID as GOAL_SET_GOAL_ID, SET_GOAL_TARGET_GRID_POS as GOAL_SET_GOAL_TARGET_GRID_POS,
            SET_GOAL_TARGET_POS as GOAL_SET_GOAL_TARGET_POS, SET_GOAL_TILE as GOAL_SET_GOAL_TILE,
            UPDATE as GOAL_UPDATE,
        },
        bfgoalfactory::{
            CONSTRUCTOR as BF_FACTORY_CONSTRUCTOR, CREATE as BF_FACTORY_CREATE, CREATE_SUB as BF_FACTORY_CREATE_SUB,
            DESTRUCTOR as BF_FACTORY_DESTRUCTOR,
        },
        bfoldgoal::{
            CONSTRUCTOR as OLD_GOAL_CONSTRUCTOR, DESTRUCTOR_1 as OLD_GOAL_DESTRUCTOR_1,
            DESTRUCTOR_2 as OLD_GOAL_DESTRUCTOR_2, UPDATE as OLD_GOAL_UPDATE,
        },
        bfoldsubgoal::{CONSTRUCTOR as OLD_SUB_GOAL_CONSTRUCTOR, UPDATE as OLD_SUB_GOAL_UPDATE},
        bfsubgoal::{
            CLEAR as SUB_GOAL_CLEAR, CLEAR_TARGET as SUB_GOAL_CLEAR_TARGET, CONSTRUCTOR as SUB_GOAL_CONSTRUCTOR,
            DESTRUCTOR as SUB_GOAL_DESTRUCTOR, GET_DONE as SUB_GOAL_GET_DONE, GET_GOAL_ID as SUB_GOAL_GET_GOAL_ID,
            GET_GOAL_TARGET_GRID_POS as SUB_GOAL_GET_GOAL_TARGET_GRID_POS,
            GET_GOAL_TARGET_POS as SUB_GOAL_GET_GOAL_TARGET_POS, GET_GOAL_TILE as SUB_GOAL_GET_GOAL_TILE,
            GET_TARGET_ENTITY as SUB_GOAL_GET_TARGET_ENTITY, IS_VALID as SUB_GOAL_IS_VALID,
            REACHED_TARGET as SUB_GOAL_REACHED_TARGET, SET_DONE as SUB_GOAL_SET_DONE,
            SET_GOAL_ID as SUB_GOAL_SET_GOAL_ID, SET_GOAL_TARGET_GRID_POS as SUB_GOAL_SET_GOAL_TARGET_GRID_POS,
            SET_GOAL_TARGET_POS as SUB_GOAL_SET_GOAL_TARGET_POS, SET_GOAL_TILE as SUB_GOAL_SET_GOAL_TILE,
        },
        msvc_std_basic_string::BASIC_STRING_0,
        poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
        standalone::{OPERATOR_DELETE, OPERATOR_NEW},
        ztgoalavoid, ztgoalbagdoo, ztgoalbuilding, ztgoalbuildingdo, ztgoalbuildingenter, ztgoalbuildingentrance,
        ztgoalbuildingexit, ztgoalbuildingreturn, ztgoalcaptureanimal, ztgoalchase, ztgoalchaseanimal, ztgoalcleandirt,
        ztgoalcleantank, ztgoalcleaningdirt, ztgoalcleaningtank, ztgoalconductshow, ztgoaldrinkwater, ztgoaleat,
        ztgoaleatingstanding, ztgoaleatstanding, ztgoalemptytrash,
        ztgoalfactory::{
            CREATE as ZT_FACTORY_CREATE, CREATE_SUB as ZT_FACTORY_CREATE_SUB, DESTRUCTOR_1 as ZT_FACTORY_DESTRUCTOR_1,
        },
        ztgoalfixfence, ztgoalfixfilter, ztgoalgawk, ztgoalgotofence, ztgoalgotofilter, ztgoalgotoshow,
        ztgoalguesthabitat, ztgoalguestva, ztgoalguideduties, ztgoalguideva, ztgoalhabitatduties, ztgoalhealanimal,
        ztgoalhealinganimal, ztgoalhelibase, ztgoalhelienter, ztgoalheliexit, ztgoalhelireturn, ztgoalkeeperfood,
        ztgoalkeeperhabitat, ztgoalladderbaseinside, ztgoalladderbaseoutside, ztgoalladderdowninside,
        ztgoalladderdownoutside, ztgoalladderupinside, ztgoalladderupoutside, ztgoalleave, ztgoalmaintduties,
        ztgoalotherfood, ztgoalpreattack, ztgoalputfood, ztgoalputtingfood, ztgoalretrieveanimal, ztgoalreturnfromshow,
        ztgoalscenery, ztgoalscenerydo, ztgoalsick, ztgoalsite, ztgoalsurfacebreath, ztgoalsweeptrash, ztgoaltankenter,
        ztgoaltankexit, ztgoaltargetbuilding, ztgoaltranqanimal, ztgoaltrashcan, ztgoaltrashpile, ztgoaltrickfood,
        ztgoalwaterdrown, ztgoalwaterrecover, ztgoalzoodoo,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method, world_to_tile, LiveMemory},
    vanilla_string::{range_bytes, VanillaString},
    write_live,
};

/// `BFCogGoal`'s vtable (`0x00635430`, 11 slots) as an RVA from `zoo.exe`.
const BFCOGGOAL_VTABLE_RVA: u32 = 0x0023_5430;
/// `BFGoal`'s vtable (`0x006323c4`, 34 slots) as an RVA from `zoo.exe`.
pub(crate) const BFGOAL_VTABLE_RVA: u32 = 0x0023_23c4;
/// `BFSubGoal`'s vtable (`0x0063244c`, 34 slots) as an RVA from `zoo.exe`.
pub(crate) const BFSUBGOAL_VTABLE_RVA: u32 = 0x0023_244c;
/// `BFOldGoal`'s vtable (`0x0063233c`, 34 slots) as an RVA from `zoo.exe`.
pub(crate) const BFOLDGOAL_VTABLE_RVA: u32 = 0x0023_233c;
/// `BFOldSubGoal`'s vtable (`0x006322b4`, 34 slots) as an RVA from `zoo.exe`.
pub(crate) const BFOLDSUBGOAL_VTABLE_RVA: u32 = 0x0023_22b4;
/// `BFGoalFactory`'s vtable (`0x006353c0`, 3 slots) as an RVA from `zoo.exe`.
pub(crate) const BFGOALFACTORY_VTABLE_RVA: u32 = 0x0023_53c0;
/// `ZTGoalFactory`'s vtable (`0x006353b4`, 3 slots) as an RVA from `zoo.exe`.
pub(crate) const ZTGOALFACTORY_VTABLE_RVA: u32 = 0x0023_53b4;
/// Offset of the embedded `BFCogGoal` inside `BFUnit`.
pub(crate) const UNIT_COG_GOAL_OFFSET: u32 = 0x15c;
/// `GLOBAL_ZTWorldMgr` (`0x00638040`) as an RVA.
const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
/// `BFWorldMgr::getEntity(id, searchInactive)` vtable slot offset.
const WORLDMGR_SLOT_GET_ENTITY: u32 = 0x24;
/// `GLOBAL_ZTAIMgr` (`0x00638098`) as an RVA.
const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
/// Static `std::string` (`DAT_00639360`) passed as the name by `clear`/`clearTarget`/`clearTargetSub`. It is not empty
/// (six bytes), so clearing a goal stores a name, although nothing reads it.
const EMPTY_STRING_RVA: u32 = 0x0023_9360;
/// Global goal factory pointer (`DAT_0063936c`, `BFGoalFactory*` / `ZTGoalFactory*`).
const GOAL_FACTORY_RVA: u32 = 0x0023_936c;
/// The sentinel "no position" `IVec3` (`DAT_00639370..0x0063937c`).
const NO_POSITION_RVA: u32 = 0x0023_9370;

/// Local `FunctionDef` overrides for `generated.rs` entries whose return type was mistyped as `()` in Ghidra
/// (tail-jumps to `bool`-returning `BFCogGoal` methods, or scalar-deleting destructors returning `this` in `EAX`).
/// Retyped in Ghidra; remove once `generated.rs` is regenerated.
const BFGOAL_HAS_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef::new(0x0049_8ced);
const BFGOAL_REACHED_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef::new(0x0043_6806);
const BFSUBGOAL_HAS_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef::new(0x0049_93ae);
const BFOLDGOAL_DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0043_ec54);
const BFOLDSUBGOAL_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0043_ebf0);
const ZTGOALFACTORY_DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0050_290b);

/// `BFEntity::entity_type` offset and `BFEntityType::isCastClass` vtable slot offset.
const ENTITY_TYPE_OFFSET: u32 = 0x128;
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
/// Class-tag constants (`&CAST_ZT*`) used by `ZTGoalFactory::create`, as RVAs from `zoo.exe`.
const RVA_TAG_ZTHELICOPTER: u32 = 0x0023_8790;
const RVA_TAG_ZTGUIDE: u32 = 0x0023_8770;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

/// Embedded `BFMap` offset within `ZTWorldMgr`.
const WORLD_MAP_OFFSET: u32 = 0x8;
/// `BFMap` dimensions and tile array offsets.
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const TILE_SIZE: u32 = 0x8c;

/// `BFTile` grid coordinates (`x`, `y`, `z`).
const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const TILE_Z: u32 = 0x3c;

/// `ZTAIMgr` clock field read by `BFCogGoal::set`.
const AIMGR_CLOCK: u32 = 0xec;

/// `BFEntity` world coordinates and `BFUnit` movement/cog-invalid fields.
const ENTITY_POS: u32 = 0x114;
const UNIT_MOVE_MODE: u32 = 0x1bc;
const UNIT_COG_INVALID: u32 = 0x20e;

/// `BFGoal` aborted flag offset.
const GOAL_ABORTED: u32 = 0x10;

/// Initial capacity of `BFCogGoal::target_name` allocated by the constructor.
const TARGET_NAME_INIT_CAP: u32 = 8;

/// `BFCogGoal` vtable slot offsets.
pub(crate) mod cog_slots {
    pub const VALID: u32 = 0x0;
    pub const HAS_TARGET: u32 = 0x4;
    pub const CLEAR_TARGET: u32 = 0xc;
    pub const VALID_SUB: u32 = 0x10;
    pub const HAS_TARGET_SUB: u32 = 0x14;
    pub const CLEAR_TARGET_SUB: u32 = 0x1c;
}

/// `BFUnit` vtable slot offsets called by `BFOldGoal::update` and `BFOldSubGoal::update`.
pub(crate) mod unit_slots {
    pub const SKIP_GOAL_UPDATE: u32 = 0xac;
    pub const ON_IDLE_DONE_1: u32 = 0x174;
    pub const IS_MOVING: u32 = 0x184;
    pub const ON_IDLE_DONE_2: u32 = 0x188;
    pub const STOP_MOVING: u32 = 0x1d8;
    pub const CHOOSE_TARGET: u32 = 0x1e0;
    pub const CHOOSE_SUB_TARGET: u32 = 0x1e4;
    pub const UPDATE_GOAL_STATUS: u32 = 0x1e8;
    pub const UPDATE_SUB_GOAL_STATUS: u32 = 0x1ec;
}

/// `BFGoal` vtable slot offsets.
#[allow(dead_code)]
pub(crate) mod goal_slots {
    pub const SCALAR_DELETING_DTOR: u32 = 0x0;
    pub const GET_TYPE: u32 = 0x4;
    pub const SAVE: u32 = 0x8;
    pub const LOAD: u32 = 0xc;
    pub const INIT: u32 = 0x10;
    pub const UPDATE: u32 = 0x14;
    pub const ABORT: u32 = 0x18;
    pub const INVALIDATE_TARGET: u32 = 0x1c;
    pub const DECIDE: u32 = 0x20;
    pub const CHECK_DONE: u32 = 0x24;
    pub const COMPLETE: u32 = 0x28;
    pub const RESET: u32 = 0x2c;
    pub const RESET_SUB_POS: u32 = 0x30;
    pub const RESET_SUB_TARGET: u32 = 0x34;
    pub const GET_SUB_TYPE: u32 = 0x38;
    pub const GET_SUB_GOAL: u32 = 0x3c;
    pub const SET_DURATION: u32 = 0x40;
    pub const CHECK_DURATION: u32 = 0x44;
    pub const SET_DONE: u32 = 0x48;
    pub const SET_GOAL_TILE: u32 = 0x4c;
    pub const SET_GOAL_TARGET_POS: u32 = 0x50;
    pub const SET_GOAL_TARGET_GRID_POS: u32 = 0x54;
    pub const SET_GOAL_ID: u32 = 0x58;
    pub const CLEAR: u32 = 0x5c;
    pub const CLEAR_TARGET: u32 = 0x60;
    pub const GET_GOAL_ID: u32 = 0x64;
    pub const GET_DONE: u32 = 0x68;
    pub const GET_GOAL_TILE: u32 = 0x6c;
    pub const GET_GOAL_TARGET_POS: u32 = 0x70;
    pub const GET_GOAL_TARGET_GRID_POS: u32 = 0x74;
    pub const GET_TARGET_ENTITY: u32 = 0x78;
    pub const HAS_TARGET: u32 = 0x7c;
    pub const IS_VALID: u32 = 0x80;
    pub const REACHED_TARGET: u32 = 0x84;
}

/// `BFGoalFactory` / `ZTGoalFactory` vtable slot offsets.
mod factory_slots {
    pub const CREATE: u32 = 0x4;
    pub const CREATE_SUB: u32 = 0x8;
}

/// `BFCogGoal` (vtable `0x00635430`, 11 slots).
#[repr(C)]
pub(crate) struct BFCogGoal {
    pub vtable: u32,
    /// Copied from the string argument of `setID`/`setIDSub`; `set` empties it.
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
    /// Duration threshold written by `BFGoal::setDuration` and compared against `clock - set_time` in `checkDuration`.
    pub field_48: u32,
    /// The goal's completion flag (`setDone`/`getDone`): `BFGoal::update` calls `complete` once it is set. `set` clears it.
    pub done: u8,
    /// The same for the sub-goal; `clearSub` clears it.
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

/// Selects whether a shared [`BFGoal`] helper operates on the main-goal (`BFGoal`) or sub-goal (`BFSubGoal`) fields
/// of the owning [`BFCogGoal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum GoalKind {
    Main,
    Sub,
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

/// `BFGoalFactory` / `ZTGoalFactory` (vtable-only 4-byte factory objects).
#[repr(C)]
pub(crate) struct BFGoalFactory {
    pub vtable: u32,
    pub _live: LiveMemory,
}

/// `BFOldGoal`'s allocation.
#[allow(dead_code)]
pub(crate) const BF_OLD_GOAL_SIZE: usize = 0x14;
/// The allocation of every `ZTGoal*` not listed in [`goal_size`].
#[allow(dead_code)]
pub(crate) const ZT_GOAL_SIZE: usize = 0x18;

/// The allocation size of the main goal `ZTGoalFactory::create` builds for `id`. Sub-goals are all [`ZT_GOAL_SIZE`].
#[allow(dead_code)]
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
    assert!(size_of::<BFGoalFactory>() == 0x4);
    assert!(offset_of!(BFGoal, aborted) == 0x10);
    assert!(goal_size(0) == 0x14 && goal_size(1) == 0x14 && goal_size(100) == 0x18 && goal_size(135) == 0x14);
};

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn empty_string_addr() -> u32 {
    base() + EMPTY_STRING_RVA
}

fn no_position() -> IVec3 {
    let at = base() + NO_POSITION_RVA;
    IVec3::new(get_from_memory(at), get_from_memory(at + 4), get_from_memory(at + 8))
}

/// Vanilla's z-coordinate world-to-grid conversion (`getTargetGridPos` / `getTargetGridPosSub`):
/// floor-divides negative values by 16 (`(z - 15) / 16`) and truncates non-negative values (`z / 16`).
fn world_to_grid_z(value: i32) -> i32 {
    let adjusted = if value < 0 { value.wrapping_sub(0xf) } else { value };
    adjusted.wrapping_add((adjusted >> 31) & 0xf) >> 4
}

fn world_pos_to_grid_pos(pos: IVec3) -> IVec3 {
    let none = no_position();
    if pos == none {
        return none;
    }
    IVec3::new(world_to_tile(pos.x), world_to_tile(pos.y), world_to_grid_z(pos.z))
}

fn map_tile_at(map: u32, gx: i32, gy: i32) -> u32 {
    if map == 0 || gx < 0 || gy < 0 {
        return 0;
    }
    let width: i32 = get_from_memory(map + MAP_WIDTH);
    let height: i32 = get_from_memory(map + MAP_HEIGHT);
    if gx >= width || gy >= height {
        return 0;
    }
    let tiles: u32 = get_from_memory(map + MAP_TILES);
    let index = (width.wrapping_mul(gy).wrapping_add(gx)) as u32;
    tiles.wrapping_add(index.wrapping_mul(TILE_SIZE))
}

fn world_mgr_map() -> u32 {
    let world_mgr: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
    if world_mgr == 0 {
        0
    } else {
        world_mgr.wrapping_add(WORLD_MAP_OFFSET)
    }
}

/// Assigns `bytes` into the vanilla `std::string` at `dst_addr`, reusing the existing buffer when it fits (matching
/// MSVC `basic_string::assign`) and otherwise replacing it with a freshly allocated `VanillaString`.
unsafe fn assign_vanilla_string_bytes(dst_addr: u32, bytes: &[u8]) {
    let begin: u32 = get_from_memory(dst_addr);
    let cap_end: u32 = get_from_memory(dst_addr + 8);
    if begin != 0 && cap_end > begin && (cap_end - begin - 1) as usize >= bytes.len() {
        if !bytes.is_empty() {
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), begin as *mut u8, bytes.len()) };
        }
        let new_end = begin.wrapping_add(bytes.len() as u32);
        save_to_memory(new_end, 0u8);
        save_to_memory(dst_addr + 4, new_end);
    } else {
        let replacement = VanillaString::from_bytes(bytes);
        if begin != 0 {
            unsafe { BASIC_STRING_0.original()(dst_addr as *const c_void) };
        }
        let words = replacement.release();
        save_to_memory(dst_addr, words[0]);
        save_to_memory(dst_addr + 4, words[1]);
        save_to_memory(dst_addr + 8, words[2]);
    }
}

unsafe fn assign_vanilla_string_from(dst_addr: u32, src_addr: u32) {
    if dst_addr == src_addr {
        return;
    }
    let src_begin: u32 = get_from_memory(src_addr);
    let src_end: u32 = get_from_memory(src_addr + 4);
    let bytes = range_bytes(src_begin, src_end);
    unsafe { assign_vanilla_string_bytes(dst_addr, &bytes) };
}

unsafe fn delete_goal_object(goal: u32) {
    let dtor = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(goal, goal_slots::SCALAR_DELETING_DTOR) };
    unsafe { dtor(goal, 1) };
}

unsafe fn factory_create_goal(owner: u32, id: i32, slot: u32) -> u32 {
    let factory: u32 = get_from_memory(base() + GOAL_FACTORY_RVA);
    let create = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, i32) -> u32>(factory, slot) };
    unsafe { create(factory, owner, id) }
}

impl BFCogGoal {
    fn addr(&self) -> u32 {
        self as *const Self as u32
    }

    fn read_goal(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, goal) as u32)
    }

    fn read_sub_goal(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, sub_goal) as u32)
    }

    fn read_goal_id(&self) -> i32 {
        get_from_memory(self.addr() + offset_of!(Self, goal_id) as u32)
    }

    fn read_sub_goal_id(&self) -> i32 {
        get_from_memory(self.addr() + offset_of!(Self, sub_goal_id) as u32)
    }

    fn read_owner(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, owner) as u32)
    }

    fn read_map(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, map) as u32)
    }

    fn read_target_id(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, target_id) as u32)
    }

    fn read_sub_target_id(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, sub_target_id) as u32)
    }

    fn read_target_tile(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, target_tile) as u32)
    }

    fn read_sub_target_tile(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, sub_target_tile) as u32)
    }

    fn read_sub_target_pos(&self) -> IVec3 {
        let addr = self.addr() + offset_of!(Self, sub_target_pos) as u32;
        IVec3::new(get_from_memory(addr), get_from_memory(addr + 4), get_from_memory(addr + 8))
    }

    fn read_set_time(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, set_time) as u32)
    }

    fn read_duration(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, field_48) as u32)
    }

    fn read_done(&self) -> bool {
        get_from_memory::<u8>(self.addr() + offset_of!(Self, done) as u32) != 0
    }

    fn read_sub_done(&self) -> bool {
        get_from_memory::<u8>(self.addr() + offset_of!(Self, sub_done) as u32) != 0
    }

    /// `BFCogGoal::BFCogGoal()` (`0x004f5852`).
    pub(crate) fn construct(&self) -> *const u32 {
        let buf = unsafe { POOL_ALLOCATE.original()(TARGET_NAME_INIT_CAP) } as u32;
        save_to_memory(buf, 0u8);
        let name_addr = self.addr() + offset_of!(Self, target_name) as u32;
        save_to_memory(name_addr, buf);
        save_to_memory(name_addr + 4, buf);
        save_to_memory(name_addr + 8, buf.wrapping_add(TARGET_NAME_INIT_CAP));

        write_live!(self, target_pos, IVec3::ZERO);
        write_live!(self, sub_target_pos, IVec3::ZERO);
        write_live!(self, vtable, base() + BFCOGGOAL_VTABLE_RVA);
        write_live!(self, owner, 0);
        write_live!(self, goal, 0);
        write_live!(self, sub_goal, 0);
        let world_mgr: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
        write_live!(self, map, world_mgr.wrapping_add(WORLD_MAP_OFFSET));
        self.clear();
        self.addr() as *const u32
    }

    /// `BFCogGoal::~BFCogGoal()` (`0x004f9be0`).
    pub(crate) fn destruct(&self) -> *const u32 {
        write_live!(self, vtable, base() + BFCOGGOAL_VTABLE_RVA);
        let goal = self.read_goal();
        if goal != 0 {
            unsafe { delete_goal_object(goal) };
        }
        let sub_goal = self.read_sub_goal();
        if sub_goal != 0 {
            unsafe { delete_goal_object(sub_goal) };
        }
        let name_addr = self.addr() + offset_of!(Self, target_name) as u32;
        let begin: u32 = get_from_memory(name_addr);
        let cap_end: u32 = get_from_memory(name_addr + 8);
        if begin != 0 {
            unsafe { POOL_DEALLOCATE.original()(begin as *const u32, cap_end.wrapping_sub(begin)) };
        }
        begin as *const u32
    }

    /// `BFCogGoal::valid()` (`0x004361d2`).
    pub(crate) fn valid(&self) -> bool {
        self.read_goal_id() != 0
    }

    /// `BFCogGoal::validSub()` (`0x004361dd`).
    pub(crate) fn valid_sub(&self) -> bool {
        self.read_sub_goal_id() != 0
    }

    /// `BFCogGoal::hasTile()` (`0x0043741d`).
    pub(crate) fn has_tile(&self) -> bool {
        get_from_memory::<u32>(self.addr() + offset_of!(Self, target_tile) as u32) != 0
    }

    /// `BFCogGoal::hasTileSub()` (`0x0060342a`).
    pub(crate) fn has_tile_sub(&self) -> bool {
        get_from_memory::<u32>(self.addr() + offset_of!(Self, sub_target_tile) as u32) != 0
    }

    /// `BFCogGoal::hasTargetSub()` (`0x004365ed`).
    pub(crate) fn has_target_sub(&self) -> bool {
        let sub_id: u32 = get_from_memory(self.addr() + offset_of!(Self, sub_target_id) as u32);
        let sub_tile: u32 = get_from_memory(self.addr() + offset_of!(Self, sub_target_tile) as u32);
        sub_id != 0 || sub_tile != 0
    }

    /// `BFCogGoal::hasTarget()` (`0x0043630e`).
    pub(crate) fn has_target(&self) -> bool {
        let target_id: u32 = get_from_memory(self.addr() + offset_of!(Self, target_id) as u32);
        let target_tile: u32 = get_from_memory(self.addr() + offset_of!(Self, target_tile) as u32);
        if target_id != 0 || target_tile != 0 {
            return true;
        }
        let has_sub = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), cog_slots::HAS_TARGET_SUB) };
        low_byte_bool(unsafe { has_sub(self.addr()) })
    }

    /// `BFCogGoal::setTile(tile)` (`0x0041300b`).
    pub(crate) fn set_tile(&self, tile: u32) {
        if tile == 0 {
            write_live!(self, target_tile, 0);
            write_live!(self, target_pos, no_position());
            return;
        }
        write_live!(self, target_tile, tile);
        let x: i32 = get_from_memory(tile + TILE_X);
        let y: i32 = get_from_memory(tile + TILE_Y);
        let z: i32 = get_from_memory(tile + TILE_Z);
        write_live!(self, target_pos, IVec3::new(x.wrapping_shl(6), y.wrapping_shl(6), z.wrapping_shl(4)));
    }

    /// `BFCogGoal::setTileSub(tile)` (`0x004131c8`).
    pub(crate) fn set_tile_sub(&self, tile: u32) {
        if tile == 0 {
            write_live!(self, sub_target_tile, 0);
            write_live!(self, sub_target_pos, no_position());
            return;
        }
        write_live!(self, sub_target_tile, tile);
        let x: i32 = get_from_memory(tile + TILE_X);
        let y: i32 = get_from_memory(tile + TILE_Y);
        let z: i32 = get_from_memory(tile + TILE_Z);
        write_live!(self, sub_target_pos, IVec3::new(x.wrapping_shl(6), y.wrapping_shl(6), z.wrapping_shl(4)));
    }

    fn set_id_inner(&self, id: i32, name_addr: u32) {
        write_live!(self, target_id, id as u32);
        unsafe { assign_vanilla_string_from(self.addr() + offset_of!(Self, target_name) as u32, name_addr) };
    }

    /// `BFCogGoal::setID(id, name)` (`0x0041303c`).
    pub(crate) fn set_id(&self, id: i32, name_addr: u32) {
        #[cfg(feature = "reimplementation-tests")]
        if live_support::intercept::set_id(self.addr(), id, name_addr) {
            return;
        }
        self.set_id_inner(id, name_addr);
    }

    /// `BFCogGoal::setIDSub(id, name)` (`0x0041308d`).
    pub(crate) fn set_id_sub(&self, id: i32, name_addr: u32) {
        write_live!(self, sub_target_id, id as u32);
        unsafe { assign_vanilla_string_from(self.addr() + offset_of!(Self, target_name) as u32, name_addr) };
    }

    /// `BFCogGoal::clearTarget()` (`0x0043e8f4`).
    pub(crate) fn clear_target(&self) {
        self.set_id(0, empty_string_addr());
        self.set_tile(0);
    }

    /// `BFCogGoal::clearTargetSub()` (`0x004131f9`).
    pub(crate) fn clear_target_sub(&self) {
        self.set_id_sub(0, empty_string_addr());
        self.set_tile_sub(0);
    }

    /// `BFCogGoal::clearSub()` (`0x00413304`) and `BFCogGoal::clearSub_0x43eacc()` (`0x0043eacc`).
    pub(crate) fn clear_sub(&self) {
        write_live!(self, sub_goal_id, 0);
        let sub_goal = self.read_sub_goal();
        if sub_goal != 0 {
            save_to_memory(sub_goal + GOAL_ABORTED, 1u8);
        }
        write_live!(self, sub_done, 0u8);
        let clear_target_sub = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), cog_slots::CLEAR_TARGET_SUB) };
        unsafe { clear_target_sub(self.addr()) };
    }

    /// `BFCogGoal::set(goalId, argument, targetId, name, tile)` (`0x0041322b`).
    pub(crate) fn set(&self, goal_id: i32, argument: i32, target_id: i32, name_addr: u32, tile: u32) {
        #[cfg(feature = "reimplementation-tests")]
        if live_support::intercept::set(self.addr(), goal_id, argument, target_id, name_addr, tile) {
            return;
        }
        write_live!(self, goal_id, goal_id);
        let goal = self.read_goal();
        if goal != 0 {
            save_to_memory(goal + GOAL_ABORTED, 1u8);
        }
        write_live!(self, goal_argument, argument);
        self.set_id_inner(target_id, name_addr);
        self.set_tile(tile);
        write_live!(self, done, 0u8);
        unsafe { assign_vanilla_string_bytes(self.addr() + offset_of!(Self, target_name) as u32, &[]) };
        write_live!(self, field_48, 0);
        let ai_mgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
        let clock: u32 = if ai_mgr != 0 { get_from_memory(ai_mgr + AIMGR_CLOCK) } else { 0 };
        write_live!(self, set_time, clock);
        self.clear_sub();
    }

    /// `BFCogGoal::clear()` (`0x0041332f`).
    pub(crate) fn clear(&self) {
        #[cfg(feature = "reimplementation-tests")]
        if live_support::intercept::clear(self.addr()) {
            return;
        }
        self.set(0, 0, 0, empty_string_addr(), 0);
    }

    /// `BFCogGoal::setTargetPos(pos)` (`0x00413c2b`).
    pub(crate) fn set_target_pos(&self, pos_addr: u32) {
        #[cfg(feature = "reimplementation-tests")]
        if live_support::intercept::set_target_pos(self.addr(), pos_addr) {
            return;
        }
        let pos = IVec3::new(get_from_memory(pos_addr), get_from_memory(pos_addr + 4), get_from_memory(pos_addr + 8));
        let none = no_position();
        if pos == none {
            write_live!(self, target_tile, 0);
            write_live!(self, target_pos, none);
            return;
        }
        let tile = map_tile_at(self.read_map(), world_to_tile(pos.x), world_to_tile(pos.y));
        write_live!(self, target_tile, tile);
        write_live!(self, target_pos, pos);
    }

    /// `BFCogGoal::setTargetPosSub(pos)` (`0x004a8b97`).
    pub(crate) fn set_target_pos_sub(&self, pos_addr: u32) {
        let pos = IVec3::new(get_from_memory(pos_addr), get_from_memory(pos_addr + 4), get_from_memory(pos_addr + 8));
        let none = no_position();
        if pos == none {
            write_live!(self, sub_target_tile, 0);
            write_live!(self, sub_target_pos, none);
            return;
        }
        let tile = map_tile_at(self.read_map(), world_to_tile(pos.x), world_to_tile(pos.y));
        write_live!(self, sub_target_tile, tile);
        write_live!(self, sub_target_pos, pos);
    }

    /// `BFCogGoal::setTargetGridPos(gridPos)` (`0x0042e4a1`).
    pub(crate) fn set_target_grid_pos(&self, pos_addr: u32) {
        let grid = IVec3::new(get_from_memory(pos_addr), get_from_memory(pos_addr + 4), get_from_memory(pos_addr + 8));
        let none = no_position();
        if grid == none {
            write_live!(self, target_tile, 0);
            write_live!(self, target_pos, none);
            return;
        }
        let tile = map_tile_at(self.read_map(), grid.x, grid.y);
        write_live!(self, target_tile, tile);
        write_live!(
            self,
            target_pos,
            IVec3::new(grid.x.wrapping_shl(6), grid.y.wrapping_shl(6), grid.z.wrapping_shl(4))
        );
    }

    /// `BFCogGoal::setTargetGridPosSub(gridPos)` (`0x00603451`).
    pub(crate) fn set_target_grid_pos_sub(&self, pos_addr: u32) {
        let grid = IVec3::new(get_from_memory(pos_addr), get_from_memory(pos_addr + 4), get_from_memory(pos_addr + 8));
        let none = no_position();
        if grid == none {
            write_live!(self, sub_target_tile, 0);
            write_live!(self, sub_target_pos, none);
            return;
        }
        let tile = map_tile_at(self.read_map(), grid.x, grid.y);
        write_live!(self, sub_target_tile, tile);
        write_live!(
            self,
            sub_target_pos,
            IVec3::new(grid.x.wrapping_shl(6), grid.y.wrapping_shl(6), grid.z.wrapping_shl(4))
        );
    }

    /// `BFCogGoal::getTargetPos(out)` (`0x00603433`).
    pub(crate) fn get_target_pos(&self, out: *mut IVec3) -> *const IVec3 {
        let pos: IVec3 = get_from_memory(self.addr() + offset_of!(Self, target_pos) as u32);
        unsafe { out.write_volatile(pos) };
        out as *const IVec3
    }

    /// `BFCogGoal::getTargetGridPos(out)` (`0x004971a9`).
    pub(crate) fn get_target_grid_pos(&self, out: *mut IVec3) -> *const IVec3 {
        let pos: IVec3 = get_from_memory(self.addr() + offset_of!(Self, target_pos) as u32);
        unsafe { out.write_volatile(world_pos_to_grid_pos(pos)) };
        out as *const IVec3
    }

    /// `BFCogGoal::getTargetGridPosSub(out)` (`0x004993d7`).
    pub(crate) fn get_target_grid_pos_sub(&self, out: *mut IVec3) -> *const IVec3 {
        let pos: IVec3 = get_from_memory(self.addr() + offset_of!(Self, sub_target_pos) as u32);
        unsafe { out.write_volatile(world_pos_to_grid_pos(pos)) };
        out as *const IVec3
    }

    /// `BFCogGoal::reachedTarget()` (`0x00436207`).
    pub(crate) fn reached_target(&self) -> bool {
        let owner = self.read_owner();
        let move_mode: i32 = get_from_memory(owner + UNIT_MOVE_MODE);
        if move_mode == 1 {
            let unit_pos = IVec3::new(
                get_from_memory(owner + ENTITY_POS),
                get_from_memory(owner + ENTITY_POS + 4),
                get_from_memory(owner + ENTITY_POS + 8),
            );
            let mut target = IVec3::ZERO;
            self.get_target_pos(&mut target);
            return unit_pos == target;
        }
        if move_mode == 3 {
            let mut unit_grid = [0i32; 3];
            let ptr = unsafe { BFENTITY_GET_GRID_POS.hooked()(owner as *const u32, unit_grid.as_mut_ptr() as *const i32) };
            let grid = IVec3::new(
                get_from_memory(ptr as u32),
                get_from_memory(ptr as u32 + 4),
                get_from_memory(ptr as u32 + 8),
            );
            let mut target = IVec3::ZERO;
            self.get_target_grid_pos(&mut target);
            return grid == target;
        }
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(owner as *const u32) } as u32;
        get_from_memory::<u32>(self.addr() + offset_of!(Self, target_tile) as u32) == tile
    }

    /// Sub-goal counterpart of `reachedTarget()`, inlined into `BFSubGoal::reachedTarget` (`0x0049933b`).
    pub(crate) fn reached_target_sub(&self) -> bool {
        let owner = self.read_owner();
        let move_mode: i32 = get_from_memory(owner + UNIT_MOVE_MODE);
        if move_mode == 1 {
            let unit_pos = IVec3::new(
                get_from_memory(owner + ENTITY_POS),
                get_from_memory(owner + ENTITY_POS + 4),
                get_from_memory(owner + ENTITY_POS + 8),
            );
            return unit_pos == self.read_sub_target_pos();
        }
        if move_mode == 3 {
            let mut unit_grid = [0i32; 3];
            let ptr = unsafe { BFENTITY_GET_GRID_POS.hooked()(owner as *const u32, unit_grid.as_mut_ptr() as *const i32) };
            let grid = IVec3::new(
                get_from_memory(ptr as u32),
                get_from_memory(ptr as u32 + 4),
                get_from_memory(ptr as u32 + 8),
            );
            let mut target = IVec3::ZERO;
            self.get_target_grid_pos_sub(&mut target);
            return grid == target;
        }
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(owner as *const u32) } as u32;
        self.read_sub_target_tile() == tile
    }

    /// `BFCogGoal::invalidateTarget()` (`0x005b2465`).
    pub(crate) fn invalidate_target(&self) {
        let goal = self.read_goal();
        if goal == 0 {
            let clear_target = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), cog_slots::CLEAR_TARGET) };
            unsafe { clear_target(self.addr()) };
        } else {
            let inv = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(goal, goal_slots::INVALIDATE_TARGET) };
            unsafe { inv(goal) };
        }
        let sub_goal = self.read_sub_goal();
        if sub_goal == 0 {
            let clear_target_sub = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), cog_slots::CLEAR_TARGET_SUB) };
            unsafe { clear_target_sub(self.addr()) };
        } else {
            let inv = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(sub_goal, goal_slots::INVALIDATE_TARGET) };
            unsafe { inv(sub_goal) };
        }
    }

    /// `BFCogGoal::update()` (`0x004361a1`).
    pub(crate) fn update(&self) {
        let goal = self.read_goal();
        if goal != 0 && get_from_memory::<u8>(goal + GOAL_ABORTED) != 0 {
            let abort = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(goal, goal_slots::ABORT) };
            unsafe { abort(goal) };
            let current = self.read_goal();
            if current != 0 {
                unsafe { delete_goal_object(current) };
            }
            write_live!(self, goal, 0);
        }
        if self.read_goal() == 0 {
            let created = unsafe { factory_create_goal(self.read_owner(), self.read_goal_id(), factory_slots::CREATE) };
            write_live!(self, goal, created);
            if created != 0 {
                let init_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(created, goal_slots::INIT) };
                if !low_byte_bool(unsafe { init_fn(created) }) {
                    let current = self.read_goal();
                    if current != 0 {
                        unsafe { delete_goal_object(current) };
                    }
                    write_live!(self, goal, 0);
                    self.clear();
                }
            }
        }
        let goal = self.read_goal();
        if goal != 0 {
            let update_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(goal, goal_slots::UPDATE) };
            unsafe { update_fn(goal) };
        }
    }

    /// `BFCogGoal::updateSub()` (`0x00436170`).
    pub(crate) fn update_sub(&self) {
        let sub_goal = self.read_sub_goal();
        if sub_goal != 0 && get_from_memory::<u8>(sub_goal + GOAL_ABORTED) != 0 {
            let abort = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(sub_goal, goal_slots::ABORT) };
            unsafe { abort(sub_goal) };
            let current = self.read_sub_goal();
            if current != 0 {
                unsafe { delete_goal_object(current) };
            }
            write_live!(self, sub_goal, 0);
        }
        if self.read_sub_goal() == 0 {
            let created = unsafe { factory_create_goal(self.read_owner(), self.read_sub_goal_id(), factory_slots::CREATE_SUB) };
            write_live!(self, sub_goal, created);
            if created != 0 {
                let init_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(created, goal_slots::INIT) };
                if !low_byte_bool(unsafe { init_fn(created) }) {
                    let current = self.read_sub_goal();
                    if current != 0 {
                        unsafe { delete_goal_object(current) };
                    }
                    write_live!(self, sub_goal, 0);
                    self.clear_sub();
                }
            }
        }
        let sub_goal = self.read_sub_goal();
        if sub_goal != 0 {
            let update_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(sub_goal, goal_slots::UPDATE) };
            unsafe { update_fn(sub_goal) };
        }
    }

    /// `BFCogGoal::save(file)` (`0x00478025`). Every write is attempted regardless of earlier failures.
    pub(crate) fn save(&self, file: *const i8) -> u32 {
        let at = |offset: usize| (self.addr() + offset as u32) as *const u8;
        let write = |src: *const u8, size: u32| unsafe { write_file_bytes(src, size, file) };

        let mut ok = write(at(offset_of!(Self, goal_id)), 4);
        ok &= write(at(offset_of!(Self, sub_goal_id)), 4);
        ok &= write(at(offset_of!(Self, target_id)), 4);
        ok &= write(at(offset_of!(Self, sub_target_id)), 4);
        ok &= write(at(offset_of!(Self, target_pos)), 4);
        ok &= write(at(offset_of!(Self, target_pos) + 4), 4);
        ok &= write(at(offset_of!(Self, target_pos) + 8), 4);
        ok &= write(at(offset_of!(Self, sub_target_pos)), 4);
        ok &= write(at(offset_of!(Self, sub_target_pos) + 4), 4);
        ok &= write(at(offset_of!(Self, sub_target_pos) + 8), 4);
        ok &= write(at(offset_of!(Self, done)), 1);
        ok &= write(at(offset_of!(Self, sub_done)), 1);
        ok &= write(at(offset_of!(Self, set_time)), 4);
        ok &= write(at(offset_of!(Self, field_48)), 4);

        let goal = self.read_goal();
        if goal == 0 {
            let none = -1i32;
            ok &= write(&none as *const i32 as *const u8, 4);
        } else {
            let get_type = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(goal, goal_slots::GET_TYPE) };
            let goal_type = unsafe { get_type(goal) };
            ok &= write(&goal_type as *const i32 as *const u8, 4);
            let current = self.read_goal();
            let save_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const i8) -> u32>(current, goal_slots::SAVE) };
            unsafe { save_fn(current, file) };
        }

        let sub_goal = self.read_sub_goal();
        if sub_goal == 0 {
            let none = -1i32;
            ok &= write(&none as *const i32 as *const u8, 4);
        } else {
            let get_type = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(sub_goal, goal_slots::GET_TYPE) };
            let sub_type = unsafe { get_type(sub_goal) };
            ok &= write(&sub_type as *const i32 as *const u8, 4);
            let current = self.read_sub_goal();
            let save_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const i8) -> u32>(current, goal_slots::SAVE) };
            unsafe { save_fn(current, file) };
        }

        ok as u32
    }

    /// `BFCogGoal::load(file, version)` (`0x00454aaf`).
    pub(crate) fn load(&self, file: *const u32, version: u32) -> bool {
        let file_u8 = file as *const u8;
        let read_i32 = |val: &mut i32| unsafe { read_file_bytes(val as *mut i32 as *mut u8, 4, file_u8) };
        let read_u32 = |val: &mut u32| unsafe { read_file_bytes(val as *mut u32 as *mut u8, 4, file_u8) };
        let read_u8 = |val: &mut u8| unsafe { read_file_bytes(val as *mut u8, 1, file_u8) };

        let mut ok = true;
        if version > 0x22 {
            let mut goal_id = self.read_goal_id();
            let mut sub_goal_id = self.read_sub_goal_id();
            let mut target_id: u32 = get_from_memory(self.addr() + offset_of!(Self, target_id) as u32);
            let mut sub_target_id: u32 = get_from_memory(self.addr() + offset_of!(Self, sub_target_id) as u32);
            ok &= read_i32(&mut goal_id);
            ok &= read_i32(&mut sub_goal_id);
            ok &= read_u32(&mut target_id);
            ok &= read_u32(&mut sub_target_id);
            write_live!(self, goal_id, goal_id);
            write_live!(self, sub_goal_id, sub_goal_id);
            write_live!(self, target_id, target_id);
            write_live!(self, sub_target_id, sub_target_id);

            if version < 0x56 {
                let none = no_position();
                let mut gx = none.x;
                let mut gy = none.y;
                ok &= read_i32(&mut gx);
                ok &= read_i32(&mut gy);
                if ok && IVec3::new(gx, gy, none.z) != none {
                    self.set_tile(map_tile_at(world_mgr_map(), gx, gy));
                }

                let mut sgx = none.x;
                let mut sgy = none.y;
                ok &= read_i32(&mut sgx);
                ok &= read_i32(&mut sgy);
                if ok && IVec3::new(sgx, sgy, none.z) != none {
                    self.set_tile_sub(map_tile_at(world_mgr_map(), sgx, sgy));
                }
            } else {
                let mut pos = IVec3::ZERO;
                ok &= read_i32(&mut pos.x);
                ok &= read_i32(&mut pos.y);
                ok &= read_i32(&mut pos.z);
                self.set_target_pos(&pos as *const IVec3 as u32);

                ok &= read_i32(&mut pos.x);
                ok &= read_i32(&mut pos.y);
                ok &= read_i32(&mut pos.z);
                self.set_target_pos_sub(&pos as *const IVec3 as u32);
            }

            let mut done: u8 = get_from_memory(self.addr() + offset_of!(Self, done) as u32);
            let mut sub_done: u8 = get_from_memory(self.addr() + offset_of!(Self, sub_done) as u32);
            ok &= read_u8(&mut done);
            ok &= read_u8(&mut sub_done);
            write_live!(self, done, done);
            write_live!(self, sub_done, sub_done);
        }

        if version < 0x35 {
            write_live!(self, set_time, 0);
            write_live!(self, field_48, 0);
        } else {
            let mut set_time: u32 = get_from_memory(self.addr() + offset_of!(Self, set_time) as u32);
            let mut field_48: u32 = get_from_memory(self.addr() + offset_of!(Self, field_48) as u32);
            ok &= read_u32(&mut set_time);
            ok &= read_u32(&mut field_48);
            write_live!(self, set_time, set_time);
            write_live!(self, field_48, field_48);
        }

        if version < 0x48 {
            write_live!(self, goal, 0);
            write_live!(self, sub_goal, 0);
            return ok;
        }

        let mut goal_type = version as i32;
        ok &= read_i32(&mut goal_type);
        if !ok {
            return false;
        }
        if goal_type >= 0 {
            let created = unsafe { factory_create_goal(self.read_owner(), goal_type, factory_slots::CREATE) };
            write_live!(self, goal, created);
            let load_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const u32, u32) -> u32>(created, goal_slots::LOAD) };
            ok &= low_byte_bool(unsafe { load_fn(created, file, version) });
            if goal_type != self.read_goal_id() {
                let current = self.read_goal();
                if current != 0 {
                    save_to_memory(current + GOAL_ABORTED, 1u8);
                }
            }
        }

        let mut sub_type = file as i32;
        ok &= read_i32(&mut sub_type);
        if !ok {
            return false;
        }
        if sub_type >= 0 {
            let created = unsafe { factory_create_goal(self.read_owner(), sub_type, factory_slots::CREATE_SUB) };
            write_live!(self, sub_goal, created);
            let load_fn = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const u32, u32) -> u32>(created, goal_slots::LOAD) };
            ok &= low_byte_bool(unsafe { load_fn(created, file, version) });
            // Vanilla sets `this->goal->aborted = 1` (`+0x50`, not `+0x54`) on a sub-goal type mismatch.
            if sub_type != self.read_sub_goal_id() {
                let current = self.read_goal();
                if current != 0 {
                    save_to_memory(current + GOAL_ABORTED, 1u8);
                }
            }
        }

        ok
    }
}

#[allow(dead_code)]
impl BFGoal {
    pub(crate) fn addr(&self) -> u32 {
        self as *const Self as u32
    }

    pub(crate) fn unit(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, unit) as u32)
    }

    pub(crate) fn cog_goal_ptr(&self) -> u32 {
        get_from_memory(self.addr() + offset_of!(Self, cog_goal) as u32)
    }

    pub(crate) fn cog_goal(&self) -> &BFCogGoal {
        unsafe { ref_from_memory::<BFCogGoal>(self.cog_goal_ptr()) }
    }

    /// `BFGoal::getType()` (`0x004781e5`, 4 bytes in `zoo.exe` — stays vanilla, mirrored here for Rust callers).
    pub(crate) fn get_type(&self) -> i32 {
        get_from_memory(self.addr() + offset_of!(Self, id) as u32)
    }

    /// `BFGoal::BFGoal(unit, id)` (`0x004139fd`).
    pub(crate) fn construct(&self, unit: u32, id: i32) -> *const u32 {
        write_live!(self, unit, unit);
        write_live!(self, vtable, base() + BFGOAL_VTABLE_RVA);
        write_live!(self, id, id);
        write_live!(self, cog_goal, unit.wrapping_add(UNIT_COG_GOAL_OFFSET));
        write_live!(self, aborted, 0u8);
        self.addr() as *const u32
    }

    /// Runs `BFGoal::BFGoal(unit, id)` and installs a subclass's vtable (`base + vtable_rva`).
    pub(crate) fn construct_subclass(&self, vtable_rva: u32, unit: u32, id: i32) -> *const u32 {
        self.construct(unit, id);
        write_live!(self, vtable, base() + vtable_rva);
        self.addr() as *const u32
    }

    /// `BFGoal::~BFGoal()` (`0x0041226c`): restores `BFGoal`'s vtable in place without freeing.
    pub(crate) fn destruct_in_place(&self) -> *const u32 {
        write_live!(self, vtable, base() + BFGOAL_VTABLE_RVA);
        self.addr() as *const u32
    }

    /// Frees `addr` through vanilla's `operator delete` when the scalar-deleting destructor's `flags & 1` bit is set.
    pub(crate) unsafe fn release_if_deleting(addr: u32, flags: u8) {
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(addr) };
        }
    }

    /// `BFGoal::~BFGoal(flags)` (`0x00604185`): restores `BFGoal`'s vtable and frees when `flags & 1 != 0`.
    pub(crate) fn scalar_deleting_destruct(&self, flags: u8) -> *const u32 {
        self.destruct_in_place();
        unsafe { Self::release_if_deleting(self.addr(), flags) };
        self.addr() as *const u32
    }

    // ---- Virtual dispatch helpers for `BFGoal` and subclasses -------------------------------------------------------

    pub(crate) fn virtual_get_type(&self) -> i32 {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(self.addr(), goal_slots::GET_TYPE) };
        unsafe { f(self.addr()) }
    }

    pub(crate) fn virtual_decide(&self) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), goal_slots::DECIDE) };
        unsafe { f(self.addr()) };
    }

    pub(crate) fn virtual_check_done(&self) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), goal_slots::CHECK_DONE) };
        unsafe { f(self.addr()) };
    }

    pub(crate) fn virtual_complete(&self) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), goal_slots::COMPLETE) };
        unsafe { f(self.addr()) };
    }

    pub(crate) fn virtual_reset(&self, goal_id: i32, target_id: i32, tile: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32, i32, u32)>(self.addr(), goal_slots::RESET) };
        unsafe { f(self.addr(), goal_id, target_id, tile) };
    }

    pub(crate) fn virtual_reset_sub_pos(&self, goal_id: i32, pos_addr: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32, u32)>(self.addr(), goal_slots::RESET_SUB_POS) };
        unsafe { f(self.addr(), goal_id, pos_addr) };
    }

    pub(crate) fn virtual_reset_sub_target(&self, goal_id: i32, target_id: i32, tile: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32, i32, u32)>(self.addr(), goal_slots::RESET_SUB_TARGET) };
        unsafe { f(self.addr(), goal_id, target_id, tile) };
    }

    pub(crate) fn virtual_get_sub_type(&self) -> i32 {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(self.addr(), goal_slots::GET_SUB_TYPE) };
        unsafe { f(self.addr()) }
    }

    pub(crate) fn virtual_set_duration(&self, duration: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.addr(), goal_slots::SET_DURATION) };
        unsafe { f(self.addr(), duration) };
    }

    pub(crate) fn virtual_check_duration(&self) -> bool {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), goal_slots::CHECK_DURATION) };
        low_byte_bool(unsafe { f(self.addr()) })
    }

    pub(crate) fn virtual_set_done(&self, done: bool) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, bool)>(self.addr(), goal_slots::SET_DONE) };
        unsafe { f(self.addr(), done) };
    }

    pub(crate) fn virtual_clear_target(&self) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), goal_slots::CLEAR_TARGET) };
        unsafe { f(self.addr()) };
    }

    pub(crate) fn virtual_clear(&self) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.addr(), goal_slots::CLEAR) };
        unsafe { f(self.addr()) };
    }

    pub(crate) fn virtual_get_target_entity(&self) -> u32 {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), goal_slots::GET_TARGET_ENTITY) };
        unsafe { f(self.addr()) }
    }

    pub(crate) fn virtual_get_goal_id(&self) -> i32 {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(self.addr(), goal_slots::GET_GOAL_ID) };
        unsafe { f(self.addr()) }
    }

    pub(crate) fn virtual_set_goal_id(&self, id: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.addr(), goal_slots::SET_GOAL_ID) };
        unsafe { f(self.addr(), id) };
    }

    pub(crate) fn virtual_get_done(&self) -> bool {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), goal_slots::GET_DONE) };
        low_byte_bool(unsafe { f(self.addr()) })
    }

    pub(crate) fn virtual_is_valid(&self) -> bool {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), goal_slots::IS_VALID) };
        low_byte_bool(unsafe { f(self.addr()) })
    }

    pub(crate) fn virtual_get_goal_tile(&self) -> u32 {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), goal_slots::GET_GOAL_TILE) };
        unsafe { f(self.addr()) }
    }

    pub(crate) fn virtual_set_goal_tile(&self, tile: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.addr(), goal_slots::SET_GOAL_TILE) };
        unsafe { f(self.addr(), tile) };
    }

    pub(crate) fn virtual_set_goal_target_pos(&self, pos_addr: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.addr(), goal_slots::SET_GOAL_TARGET_POS) };
        unsafe { f(self.addr(), pos_addr) };
    }

    pub(crate) fn virtual_set_goal_target_grid_pos(&self, pos_addr: u32) {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.addr(), goal_slots::SET_GOAL_TARGET_GRID_POS) };
        unsafe { f(self.addr(), pos_addr) };
    }

    pub(crate) fn virtual_get_goal_target_pos(&self, out_pos_addr: u32) -> u32 {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(self.addr(), goal_slots::GET_GOAL_TARGET_POS) };
        unsafe { f(self.addr(), out_pos_addr) }
    }

    pub(crate) fn virtual_has_target(&self) -> bool {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), goal_slots::HAS_TARGET) };
        low_byte_bool(unsafe { f(self.addr()) })
    }

    pub(crate) fn virtual_reached_target(&self) -> bool {
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.addr(), goal_slots::REACHED_TARGET) };
        low_byte_bool(unsafe { f(self.addr()) })
    }

    // ---- Shared main/sub-goal helpers (slots `+0x48..+0x84`) --------------------------------------------------------

    pub(crate) fn set_done_for(&self, kind: GoalKind, done: bool) {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => write_live!(cog, done, done as u8),
            GoalKind::Sub => write_live!(cog, sub_done, done as u8),
        }
    }

    pub(crate) fn get_done_for(&self, kind: GoalKind) -> bool {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.read_done(),
            GoalKind::Sub => cog.read_sub_done(),
        }
    }

    pub(crate) fn set_goal_tile_for(&self, kind: GoalKind, tile: u32) {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.set_tile(tile),
            GoalKind::Sub => cog.set_tile_sub(tile),
        }
    }

    pub(crate) fn get_goal_tile_for(&self, kind: GoalKind) -> u32 {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.read_target_tile(),
            GoalKind::Sub => cog.read_sub_target_tile(),
        }
    }

    pub(crate) fn set_goal_target_pos_for(&self, kind: GoalKind, pos_addr: u32) {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.set_target_pos(pos_addr),
            GoalKind::Sub => cog.set_target_pos_sub(pos_addr),
        }
    }

    pub(crate) fn get_goal_target_pos_for(&self, kind: GoalKind, out: *mut IVec3) -> *const IVec3 {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.get_target_pos(out),
            GoalKind::Sub => {
                let pos = cog.read_sub_target_pos();
                save_to_memory(out as u32, pos);
                out as *const IVec3
            }
        }
    }

    pub(crate) fn set_goal_target_grid_pos_for(&self, kind: GoalKind, pos_addr: u32) {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.set_target_grid_pos(pos_addr),
            GoalKind::Sub => cog.set_target_grid_pos_sub(pos_addr),
        }
    }

    pub(crate) fn get_goal_target_grid_pos_for(&self, kind: GoalKind, out: *mut IVec3) -> *const IVec3 {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.get_target_grid_pos(out),
            GoalKind::Sub => cog.get_target_grid_pos_sub(out),
        }
    }

    pub(crate) fn set_goal_id_for(&self, kind: GoalKind, id: i32) {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.set_id(id, empty_string_addr()),
            GoalKind::Sub => cog.set_id_sub(id, empty_string_addr()),
        }
    }

    pub(crate) fn get_goal_id_for(&self, kind: GoalKind) -> u32 {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.read_target_id(),
            GoalKind::Sub => cog.read_sub_target_id(),
        }
    }

    pub(crate) fn clear_for(&self, kind: GoalKind) {
        let cog = self.cog_goal();
        match kind {
            GoalKind::Main => cog.clear(),
            GoalKind::Sub => cog.clear_sub(),
        }
    }

    pub(crate) fn clear_target_for(&self, kind: GoalKind) {
        let cog_ptr = self.cog_goal_ptr();
        let slot = match kind {
            GoalKind::Main => cog_slots::CLEAR_TARGET,
            GoalKind::Sub => cog_slots::CLEAR_TARGET_SUB,
        };
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(cog_ptr, slot) };
        unsafe { f(cog_ptr) };
    }

    pub(crate) fn has_target_for(&self, kind: GoalKind) -> bool {
        let cog_ptr = self.cog_goal_ptr();
        let slot = match kind {
            GoalKind::Main => cog_slots::HAS_TARGET,
            GoalKind::Sub => cog_slots::HAS_TARGET_SUB,
        };
        let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(cog_ptr, slot) };
        low_byte_bool(unsafe { f(cog_ptr) })
    }

    pub(crate) fn get_target_entity_for(&self, kind: GoalKind) -> i32 {
        let target_id = self.get_goal_id_for(kind);
        if target_id == 0 {
            return 0;
        }
        let world_mgr: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
        if world_mgr == 0 {
            return 0;
        }
        let get_entity = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, u32, bool) -> i32>(world_mgr, WORLDMGR_SLOT_GET_ENTITY)
        };
        unsafe { get_entity(world_mgr, target_id, true) }
    }

    pub(crate) fn is_valid_for(&self, kind: GoalKind) -> bool {
        let cog = self.cog_goal();
        let expected = match kind {
            GoalKind::Main => cog.read_goal_id(),
            GoalKind::Sub => cog.read_sub_goal_id(),
        };
        expected == self.virtual_get_type()
    }

    // ---- `BFGoal` methods -------------------------------------------------------------------------------------------

    /// `BFGoal::update()` (`0x0043679e`).
    pub(crate) fn update(&self) {
        if !self.virtual_get_done() {
            self.virtual_check_done();
        }
        if !self.virtual_is_valid() {
            write_live!(self, aborted, 1u8);
            return;
        }
        if !self.virtual_get_done() {
            self.virtual_decide();
        } else {
            self.virtual_complete();
        }
    }

    /// `BFGoal::invalidateTarget()` (`0x005b2492`).
    pub(crate) fn invalidate_target(&self) {
        self.virtual_clear_target();
    }

    /// `BFGoal::reset(goalId, targetId, tile)` (`0x00422034`).
    pub(crate) fn reset(&self, goal_id: i32, target_id: i32, tile: u32) {
        self.cog_goal().set(goal_id, 0, 0, empty_string_addr(), 0);
        self.cog_goal().set_id(target_id, empty_string_addr());
        self.cog_goal().set_tile(tile);
    }

    /// `BFGoal::resetSub(subGoalId, targetId, tile)` (`0x004a8b25`).
    pub(crate) fn reset_sub_target(&self, sub_goal_id: i32, target_id: i32, tile: u32) {
        let cog = self.cog_goal();
        write_live!(cog, sub_done, 0u8);
        write_live!(cog, sub_goal_id, sub_goal_id);
        let sub_goal = cog.read_sub_goal();
        if sub_goal != 0 {
            save_to_memory(sub_goal + GOAL_ABORTED, 1u8);
        }
        self.cog_goal().set_id_sub(target_id, empty_string_addr());
        self.cog_goal().set_tile_sub(tile);
    }

    /// `BFGoal::resetSub(subGoalId, pos)` (`0x00508410`).
    pub(crate) fn reset_sub_pos(&self, sub_goal_id: i32, pos_addr: u32) {
        let cog = self.cog_goal();
        write_live!(cog, sub_done, 0u8);
        write_live!(cog, sub_goal_id, sub_goal_id);
        let sub_goal = cog.read_sub_goal();
        if sub_goal != 0 {
            save_to_memory(sub_goal + GOAL_ABORTED, 1u8);
        }
        self.cog_goal().set_target_pos_sub(pos_addr);
    }

    /// `BFGoal::getSubType()` (`0x0043680e`).
    pub(crate) fn get_sub_type(&self) -> i32 {
        self.cog_goal().read_sub_goal_id()
    }

    /// `BFGoal::getSubGoal()` (`0x00603fd6`).
    pub(crate) fn get_sub_goal(&self) -> u32 {
        self.cog_goal().read_sub_goal()
    }

    /// `BFGoal::setDuration(duration)` (`0x0042e8fc`).
    pub(crate) fn set_duration(&self, duration: u32) {
        let cog = self.cog_goal();
        write_live!(cog, field_48, duration);
    }

    /// `BFGoal::checkDuration()` (`0x0042323d`).
    pub(crate) fn check_duration(&self) -> bool {
        let cog = self.cog_goal();
        let ai_mgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
        if ai_mgr == 0 {
            return false;
        }
        let now: u32 = get_from_memory(ai_mgr + AIMGR_CLOCK);
        let elapsed = now.wrapping_sub(cog.read_set_time());
        elapsed > cog.read_duration()
    }

    /// `BFGoal::reachedTarget()` (`0x00436806`) and `BFSubGoal::reachedTarget()` (`0x0049933b`).
    pub(crate) fn reached_target_for(&self, kind: GoalKind) -> bool {
        match kind {
            GoalKind::Main => self.cog_goal().reached_target(),
            GoalKind::Sub => self.cog_goal().reached_target_sub(),
        }
    }

    /// `BFGoal::reachedTarget()` (`0x00436806`).
    pub(crate) fn reached_target(&self) -> bool {
        self.reached_target_for(GoalKind::Main)
    }

    /// `BFOldGoal::update()` (`0x00436244`).
    ///
    /// Per-tick idle/legacy goal logic for any unit whose goal id falls outside `ZTGoalFactory`'s tables
    /// (including `0` = cleared and `1` = idle).
    pub(crate) fn old_goal_update(&self) {
        let initial_unit = self.unit();
        let cog_ptr = initial_unit.wrapping_add(UNIT_COG_GOAL_OFFSET);
        let cog = unsafe { ref_from_memory::<BFCogGoal>(cog_ptr) };

        let cog_valid = || {
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(cog_ptr, cog_slots::VALID) };
            low_byte_bool(unsafe { f(cog_ptr) })
        };
        let cog_has_target = || {
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(cog_ptr, cog_slots::HAS_TARGET) };
            low_byte_bool(unsafe { f(cog_ptr) })
        };
        let cog_valid_sub = || {
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(cog_ptr, cog_slots::VALID_SUB) };
            low_byte_bool(unsafe { f(cog_ptr) })
        };

        let unit_call_bool = |slot: u32| -> bool {
            let u = self.unit();
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(u, slot) };
            low_byte_bool(unsafe { f(u) })
        };
        let unit_call_void = |slot: u32| {
            let u = self.unit();
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(u, slot) };
            unsafe { f(u) };
        };
        let unit_stop_and_clear_invalid = || {
            let u = self.unit();
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(u, unit_slots::STOP_MOVING) };
            unsafe { f(u, 1, 1) };
            save_to_memory(self.unit() + UNIT_COG_INVALID, 0u8);
        };

        if !cog_valid() || cog.read_done() || unit_call_bool(unit_slots::SKIP_GOAL_UPDATE) {
            if get_from_memory::<u8>(self.unit() + UNIT_COG_INVALID) != 0 {
                if (!cog_valid() || cog.read_done()) && unit_call_bool(unit_slots::IS_MOVING) {
                    unit_stop_and_clear_invalid();
                }
                save_to_memory(self.unit() + UNIT_COG_INVALID, 0u8);
            }
        } else {
            unit_call_void(unit_slots::UPDATE_GOAL_STATUS);
            if !cog.read_done() {
                let needs_target = if !cog_has_target() {
                    true
                } else {
                    cog.read_target_id() != 0 && cog.read_target_tile() == 0
                };
                if needs_target && !cog_valid_sub() {
                    unit_call_void(unit_slots::CHOOSE_TARGET);
                    if cog.read_target_tile() == 0 && unit_call_bool(unit_slots::IS_MOVING) {
                        unit_stop_and_clear_invalid();
                    }
                }
            }
        }

        let goal_id = cog.read_goal_id();
        if goal_id == 1 {
            if cog.read_done() {
                unit_call_void(unit_slots::ON_IDLE_DONE_1);
                save_to_memory(self.unit() + UNIT_COG_INVALID, 0u8);
                unit_call_void(unit_slots::ON_IDLE_DONE_2);
            }
        } else if goal_id == 0 && unit_call_bool(unit_slots::IS_MOVING) {
            unit_stop_and_clear_invalid();
        }
    }

    /// `BFOldSubGoal::update()` (`0x004361e8`).
    pub(crate) fn old_sub_goal_update(&self) {
        let initial_unit = self.unit();
        let cog_ptr = initial_unit.wrapping_add(UNIT_COG_GOAL_OFFSET);
        let cog = unsafe { ref_from_memory::<BFCogGoal>(cog_ptr) };

        let valid_sub = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(cog_ptr, cog_slots::VALID_SUB) };
        if !low_byte_bool(unsafe { valid_sub(cog_ptr) }) || cog.read_sub_done() {
            return;
        }
        let u = self.unit();
        let update_status =
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(u, unit_slots::UPDATE_SUB_GOAL_STATUS) };
        unsafe { update_status(u) };
        if cog.read_sub_done() {
            return;
        }
        let has_target_sub =
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(cog_ptr, cog_slots::HAS_TARGET_SUB) };
        if low_byte_bool(unsafe { has_target_sub(cog_ptr) }) {
            return;
        }
        let u = self.unit();
        let choose = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(u, unit_slots::CHOOSE_SUB_TARGET) };
        unsafe { choose(u) };
    }
}

#[detour_mod]
mod cog_detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.construct()
    }

    #[detour(DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.destruct()
    }

    #[detour(VALID)]
    unsafe extern "thiscall" fn valid(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.valid()
    }

    #[detour(VALID_SUB)]
    unsafe extern "thiscall" fn valid_sub(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.valid_sub()
    }

    #[detour(HAS_TILE)]
    unsafe extern "thiscall" fn has_tile(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.has_tile()
    }

    #[detour(HAS_TILE_SUB)]
    unsafe extern "thiscall" fn has_tile_sub(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.has_tile_sub()
    }

    #[detour(HAS_TARGET)]
    unsafe extern "thiscall" fn has_target(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.has_target()
    }

    #[detour(HAS_TARGET_SUB)]
    unsafe extern "thiscall" fn has_target_sub(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.has_target_sub()
    }

    #[detour(SET_TILE)]
    unsafe extern "thiscall" fn set_tile(this: *const u32, tile: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_tile(tile as u32);
    }

    #[detour(SET_TILE_SUB)]
    unsafe extern "thiscall" fn set_tile_sub(this: *const u32, tile: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_tile_sub(tile as u32);
    }

    #[detour(SET_ID)]
    unsafe extern "thiscall" fn set_id(this: *const u32, id: i32, name: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_id(id, name as u32);
    }

    #[detour(SET_IDSUB)]
    unsafe extern "thiscall" fn set_id_sub(this: *const u32, id: i32, name: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_id_sub(id, name as u32);
    }

    #[detour(CLEAR_TARGET)]
    unsafe extern "thiscall" fn clear_target(this: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.clear_target();
    }

    #[detour(CLEAR_TARGET_SUB)]
    unsafe extern "thiscall" fn clear_target_sub(this: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.clear_target_sub();
    }

    #[detour(CLEAR_SUB)]
    unsafe extern "thiscall" fn clear_sub(this: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.clear_sub();
    }

    #[detour(CLEAR_SUB_0X43EACC)]
    unsafe extern "thiscall" fn clear_sub_0x43eacc(this: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.clear_sub();
    }

    #[detour(SET)]
    unsafe extern "thiscall" fn set(this: *const u32, goal_id: i32, argument: i32, target_id: i32, name: *const u32, tile: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set(goal_id, argument, target_id, name as u32, tile as u32);
    }

    #[detour(CLEAR)]
    unsafe extern "fastcall" fn clear(this: *const c_void) {
        unsafe { ref_from_memory::<BFCogGoal>(this as u32) }.clear();
    }

    #[detour(SET_TARGET_POS)]
    unsafe extern "thiscall" fn set_target_pos(this: *const u32, pos: *const i32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_target_pos(pos as u32);
    }

    #[detour(SET_TARGET_POS_SUB)]
    unsafe extern "thiscall" fn set_target_pos_sub(this: *const u32, pos: *const i32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_target_pos_sub(pos as u32);
    }

    #[detour(SET_TARGET_GRID_POS)]
    unsafe extern "thiscall" fn set_target_grid_pos(this: *const u32, pos: *const IVec3) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_target_grid_pos(pos as u32);
    }

    #[detour(SET_TARGET_GRID_POS_SUB)]
    unsafe extern "thiscall" fn set_target_grid_pos_sub(this: *const u32, pos: *const IVec3) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.set_target_grid_pos_sub(pos as u32);
    }

    #[detour(GET_TARGET_POS)]
    unsafe extern "thiscall" fn get_target_pos(this: *const u32, out: *const IVec3) -> *const IVec3 {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.get_target_pos(out as *mut IVec3)
    }

    #[detour(GET_TARGET_GRID_POS)]
    unsafe extern "thiscall" fn get_target_grid_pos(this: *const u32, out: *const i32) -> *const i32 {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.get_target_grid_pos(out as *mut IVec3) as *const i32
    }

    #[detour(GET_TARGET_GRID_POS_SUB)]
    unsafe extern "thiscall" fn get_target_grid_pos_sub(this: *const u32, out: *const IVec3) -> *const IVec3 {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.get_target_grid_pos_sub(out as *mut IVec3)
    }

    #[detour(REACHED_TARGET)]
    unsafe extern "thiscall" fn reached_target(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.reached_target()
    }

    #[detour(INVALIDATE_TARGET)]
    unsafe extern "thiscall" fn invalidate_target(this: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.invalidate_target();
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update(this: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.update();
    }

    #[detour(UPDATE_SUB)]
    unsafe extern "thiscall" fn update_sub(this: *const u32) {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.update_sub();
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save(this: *const u32, file: *const i8) -> u32 {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.save(file)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { ref_from_memory::<BFCogGoal>(this) }.load(file, version)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod real {
        use super::*;

        pub(crate) fn construct(this: u32) -> u32 {
            unsafe { CONSTRUCTOR_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn destruct(this: u32) -> u32 {
            unsafe { DESTRUCTOR_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn valid(this: u32) -> bool {
            unsafe { VALID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn valid_sub(this: u32) -> bool {
            unsafe { VALID_SUB_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn has_tile(this: u32) -> bool {
            unsafe { HAS_TILE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn has_tile_sub(this: u32) -> bool {
            unsafe { HAS_TILE_SUB_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn has_target(this: u32) -> bool {
            unsafe { HAS_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn has_target_sub(this: u32) -> bool {
            unsafe { HAS_TARGET_SUB_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_tile(this: u32, tile: u32) {
            unsafe { SET_TILE_DETOUR.call(this as *const u32, tile as *const u32) };
        }
        pub(crate) fn set_tile_sub(this: u32, tile: u32) {
            unsafe { SET_TILE_SUB_DETOUR.call(this as *const u32, tile as *const u32) };
        }
        pub(crate) fn set_id(this: u32, id: i32, name: u32) {
            unsafe { SET_ID_DETOUR.call(this as *const u32, id, name as *const u32) };
        }
        pub(crate) fn set_id_sub(this: u32, id: i32, name: u32) {
            unsafe { SET_IDSUB_DETOUR.call(this as *const u32, id, name as *const u32) };
        }
        pub(crate) fn clear_target(this: u32) {
            unsafe { CLEAR_TARGET_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn clear_target_sub(this: u32) {
            unsafe { CLEAR_TARGET_SUB_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn clear_sub(this: u32) {
            unsafe { CLEAR_SUB_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn clear_sub_0x43eacc(this: u32) {
            unsafe { CLEAR_SUB_0X43EACC_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn set(this: u32, goal_id: i32, argument: i32, target_id: i32, name: u32, tile: u32) {
            unsafe { SET_DETOUR.call(this as *const u32, goal_id, argument, target_id, name as *const u32, tile as *const u32) };
        }
        pub(crate) fn clear(this: u32) {
            unsafe { CLEAR_DETOUR.call(this as *const c_void) };
        }
        pub(crate) fn set_target_pos(this: u32, pos: *const i32) {
            unsafe { SET_TARGET_POS_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn set_target_pos_sub(this: u32, pos: *const i32) {
            unsafe { SET_TARGET_POS_SUB_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn set_target_grid_pos(this: u32, pos: *const IVec3) {
            unsafe { SET_TARGET_GRID_POS_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn set_target_grid_pos_sub(this: u32, pos: *const IVec3) {
            unsafe { SET_TARGET_GRID_POS_SUB_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn get_target_pos(this: u32, out: *mut IVec3) -> *const IVec3 {
            unsafe { GET_TARGET_POS_DETOUR.call(this as *const u32, out as *const IVec3) }
        }
        pub(crate) fn get_target_grid_pos(this: u32, out: *mut IVec3) -> *const IVec3 {
            unsafe { GET_TARGET_GRID_POS_DETOUR.call(this as *const u32, out as *const i32) as *const IVec3 }
        }
        pub(crate) fn get_target_grid_pos_sub(this: u32, out: *mut IVec3) -> *const IVec3 {
            unsafe { GET_TARGET_GRID_POS_SUB_DETOUR.call(this as *const u32, out as *const IVec3) }
        }
        pub(crate) fn reached_target(this: u32) -> bool {
            unsafe { REACHED_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn invalidate_target(this: u32) {
            unsafe { INVALIDATE_TARGET_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn update(this: u32) {
            unsafe { UPDATE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn update_sub(this: u32) {
            unsafe { UPDATE_SUB_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn save(this: u32, file: *const i8) -> u32 {
            unsafe { SAVE_DETOUR.call(this as *const u32, file) }
        }
        pub(crate) fn load(this: u32, file: *const u32, version: u32) -> bool {
            unsafe { LOAD_DETOUR.call(this as *const u32, file, version) }
        }
    }
}

#[detour_mod]
mod goal_detours {
    use super::*;

    #[detour(GOAL_DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_0(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.destruct_in_place()
    }

    #[detour(GOAL_DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_1(this: *const u32, flags: u8) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.scalar_deleting_destruct(flags)
    }

    #[detour(GOAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.construct(unit as u32, id)
    }

    #[detour(GOAL_RESET)]
    unsafe extern "thiscall" fn reset(this: *const u32, goal_id: i32, target_id: i32, tile: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.reset(goal_id, target_id, tile as u32);
    }

    #[detour(GOAL_SET_GOAL_TILE)]
    unsafe extern "thiscall" fn set_goal_tile(this: *const u32, tile: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_tile_for(GoalKind::Main, tile as u32);
    }

    #[detour(GOAL_CHECK_DURATION)]
    unsafe extern "thiscall" fn check_duration(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.check_duration()
    }

    #[detour(GOAL_SET_GOAL_TARGET_GRID_POS)]
    unsafe extern "thiscall" fn set_goal_target_grid_pos(this: *const u32, pos: *const IVec3) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_target_grid_pos_for(GoalKind::Main, pos as u32);
    }

    #[detour(GOAL_SET_DURATION)]
    unsafe extern "thiscall" fn set_duration(this: *const u32, duration: u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_duration(duration);
    }

    #[detour(GOAL_GET_TARGET_ENTITY)]
    unsafe extern "thiscall" fn get_target_entity(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_target_entity_for(GoalKind::Main)
    }

    #[detour(GOAL_UPDATE)]
    unsafe extern "thiscall" fn update(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.update();
    }

    #[detour(GOAL_GET_DONE)]
    unsafe extern "thiscall" fn get_done(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_done_for(GoalKind::Main)
    }

    #[detour(GOAL_IS_VALID)]
    unsafe extern "thiscall" fn is_valid(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.is_valid_for(GoalKind::Main)
    }

    #[detour(GOAL_GET_GOAL_TILE)]
    unsafe extern "thiscall" fn get_goal_tile(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_tile_for(GoalKind::Main) as *const u32
    }

    #[detour(BFGOAL_REACHED_TARGET)]
    unsafe extern "thiscall" fn reached_target(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.reached_target()
    }

    #[detour(GOAL_GET_SUB_TYPE)]
    unsafe extern "thiscall" fn get_sub_type(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_sub_type()
    }

    #[detour(GOAL_SET_DONE)]
    unsafe extern "thiscall" fn set_done(this: *const u32, done: bool) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_done_for(GoalKind::Main, done);
    }

    #[detour(GOAL_CLEAR)]
    unsafe extern "thiscall" fn clear(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.clear_for(GoalKind::Main);
    }

    #[detour(GOAL_CLEAR_TARGET)]
    unsafe extern "thiscall" fn clear_target(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.clear_target_for(GoalKind::Main);
    }

    #[detour(BFGOAL_HAS_TARGET)]
    unsafe extern "thiscall" fn has_target(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.has_target_for(GoalKind::Main)
    }

    #[detour(GOAL_GET_GOAL_ID)]
    unsafe extern "thiscall" fn get_goal_id(this: *const u32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_id_for(GoalKind::Main)
    }

    #[detour(GOAL_SET_GOAL_TARGET_POS)]
    unsafe extern "thiscall" fn set_goal_target_pos(this: *const u32, pos: *const IVec3) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_target_pos_for(GoalKind::Main, pos as u32);
    }

    #[detour(GOAL_RESET_SUB_0)]
    unsafe extern "thiscall" fn reset_sub_0(this: *const u32, sub_goal_id: i32, target_id: i32, tile: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.reset_sub_target(sub_goal_id, target_id, tile as u32);
    }

    #[detour(GOAL_RESET_SUB_1)]
    unsafe extern "thiscall" fn reset_sub_1(this: *const u32, sub_goal_id: i32, pos: *const IVec3) {
        unsafe { ref_from_memory::<BFGoal>(this) }.reset_sub_pos(sub_goal_id, pos as u32);
    }

    #[detour(GOAL_INVALIDATE_TARGET)]
    unsafe extern "thiscall" fn invalidate_target(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.invalidate_target();
    }

    #[detour(GOAL_GET_SUB_GOAL)]
    unsafe extern "thiscall" fn get_sub_goal(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_sub_goal() as *const u32
    }

    #[detour(GOAL_SET_GOAL_ID)]
    unsafe extern "thiscall" fn set_goal_id(this: *const u32, id: i32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_id_for(GoalKind::Main, id);
    }

    #[detour(GOAL_GET_GOAL_TARGET_POS)]
    unsafe extern "thiscall" fn get_goal_target_pos(this: *const u32, out: *const IVec3) -> *const IVec3 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_target_pos_for(GoalKind::Main, out as *mut IVec3)
    }

    #[detour(GOAL_GET_GOAL_TARGET_GRID_POS)]
    unsafe extern "thiscall" fn get_goal_target_grid_pos(this: *const u32, out: *const IVec3) -> *const IVec3 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_target_grid_pos_for(GoalKind::Main, out as *mut IVec3)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod real {
        use super::*;

        pub(crate) fn destructor_0(this: u32) -> u32 {
            unsafe { GOAL_DESTRUCTOR_0_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn destructor_1(this: u32, flags: u8) -> u32 {
            unsafe { GOAL_DESTRUCTOR_1_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn construct(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { GOAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn reset(this: u32, goal_id: i32, target_id: i32, tile: u32) {
            unsafe { GOAL_RESET_DETOUR.call(this as *const u32, goal_id, target_id, tile as *const u32) };
        }
        pub(crate) fn set_goal_tile(this: u32, tile: u32) {
            unsafe { GOAL_SET_GOAL_TILE_DETOUR.call(this as *const u32, tile as *const u32) };
        }
        pub(crate) fn check_duration(this: u32) -> bool {
            unsafe { GOAL_CHECK_DURATION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_goal_target_grid_pos(this: u32, pos: *const IVec3) {
            unsafe { GOAL_SET_GOAL_TARGET_GRID_POS_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn set_duration(this: u32, duration: u32) {
            unsafe { GOAL_SET_DURATION_DETOUR.call(this as *const u32, duration) };
        }
        pub(crate) fn get_target_entity(this: u32) -> i32 {
            unsafe { GOAL_GET_TARGET_ENTITY_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update(this: u32) {
            unsafe { GOAL_UPDATE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn get_done(this: u32) -> bool {
            unsafe { GOAL_GET_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_valid(this: u32) -> bool {
            unsafe { GOAL_IS_VALID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_goal_tile(this: u32) -> u32 {
            unsafe { GOAL_GET_GOAL_TILE_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn reached_target(this: u32) -> bool {
            unsafe { BFGOAL_REACHED_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_sub_type(this: u32) -> i32 {
            unsafe { GOAL_GET_SUB_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_done(this: u32, done: bool) {
            unsafe { GOAL_SET_DONE_DETOUR.call(this as *const u32, done) };
        }
        pub(crate) fn clear(this: u32) {
            unsafe { GOAL_CLEAR_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn clear_target(this: u32) {
            unsafe { GOAL_CLEAR_TARGET_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn has_target(this: u32) -> bool {
            unsafe { BFGOAL_HAS_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_goal_id(this: u32) -> u32 {
            unsafe { GOAL_GET_GOAL_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_goal_target_pos(this: u32, pos: *const IVec3) {
            unsafe { GOAL_SET_GOAL_TARGET_POS_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn reset_sub_0(this: u32, sub_goal_id: i32, target_id: i32, tile: u32) {
            unsafe { GOAL_RESET_SUB_0_DETOUR.call(this as *const u32, sub_goal_id, target_id, tile as *const u32) };
        }
        pub(crate) fn reset_sub_1(this: u32, sub_goal_id: i32, pos: *const IVec3) {
            unsafe { GOAL_RESET_SUB_1_DETOUR.call(this as *const u32, sub_goal_id, pos) };
        }
        pub(crate) fn invalidate_target(this: u32) {
            unsafe { GOAL_INVALIDATE_TARGET_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn get_sub_goal(this: u32) -> u32 {
            unsafe { GOAL_GET_SUB_GOAL_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn set_goal_id(this: u32, id: i32) {
            unsafe { GOAL_SET_GOAL_ID_DETOUR.call(this as *const u32, id) };
        }
        pub(crate) fn get_goal_target_pos(this: u32, out: *mut IVec3) -> *const IVec3 {
            unsafe { GOAL_GET_GOAL_TARGET_POS_DETOUR.call(this as *const u32, out as *const IVec3) }
        }
        pub(crate) fn get_goal_target_grid_pos(this: u32, out: *mut IVec3) -> *const IVec3 {
            unsafe { GOAL_GET_GOAL_TARGET_GRID_POS_DETOUR.call(this as *const u32, out as *const IVec3) }
        }
    }
}

#[detour_mod]
mod sub_goal_detours {
    use super::*;

    #[detour(SUB_GOAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.construct_subclass(BFSUBGOAL_VTABLE_RVA, unit as u32, id)
    }

    #[detour(SUB_GOAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.scalar_deleting_destruct(flags)
    }

    #[detour(SUB_GOAL_GET_TARGET_ENTITY)]
    unsafe extern "thiscall" fn get_target_entity(this: *const u32) -> i32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_target_entity_for(GoalKind::Sub)
    }

    #[detour(SUB_GOAL_GET_GOAL_ID)]
    unsafe extern "thiscall" fn get_goal_id(this: *const u32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_id_for(GoalKind::Sub)
    }

    #[detour(SUB_GOAL_GET_DONE)]
    unsafe extern "thiscall" fn get_done(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_done_for(GoalKind::Sub)
    }

    #[detour(SUB_GOAL_IS_VALID)]
    unsafe extern "thiscall" fn is_valid(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.is_valid_for(GoalKind::Sub)
    }

    #[detour(SUB_GOAL_GET_GOAL_TILE)]
    unsafe extern "thiscall" fn get_goal_tile(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_tile_for(GoalKind::Sub) as *const u32
    }

    #[detour(SUB_GOAL_SET_GOAL_ID)]
    unsafe extern "thiscall" fn set_goal_id(this: *const u32, id: i32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_id_for(GoalKind::Sub, id);
    }

    #[detour(SUB_GOAL_REACHED_TARGET)]
    unsafe extern "thiscall" fn reached_target(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.reached_target_for(GoalKind::Sub)
    }

    #[detour(BFSUBGOAL_HAS_TARGET)]
    unsafe extern "thiscall" fn has_target(this: *const u32) -> bool {
        unsafe { ref_from_memory::<BFGoal>(this) }.has_target_for(GoalKind::Sub)
    }

    #[detour(SUB_GOAL_GET_GOAL_TARGET_POS)]
    unsafe extern "thiscall" fn get_goal_target_pos(this: *const u32, out: *const IVec3) -> *const IVec3 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_target_pos_for(GoalKind::Sub, out as *mut IVec3)
    }

    #[detour(SUB_GOAL_SET_GOAL_TILE)]
    unsafe extern "thiscall" fn set_goal_tile(this: *const u32, tile: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_tile_for(GoalKind::Sub, tile as u32);
    }

    #[detour(SUB_GOAL_SET_DONE)]
    unsafe extern "thiscall" fn set_done(this: *const u32, done: bool) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_done_for(GoalKind::Sub, done);
    }

    #[detour(SUB_GOAL_CLEAR)]
    unsafe extern "thiscall" fn clear(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.clear_for(GoalKind::Sub);
    }

    #[detour(SUB_GOAL_CLEAR_TARGET)]
    unsafe extern "thiscall" fn clear_target(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.clear_target_for(GoalKind::Sub);
    }

    #[detour(SUB_GOAL_SET_GOAL_TARGET_POS)]
    unsafe extern "thiscall" fn set_goal_target_pos(this: *const u32, pos: *const IVec3) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_target_pos_for(GoalKind::Sub, pos as u32);
    }

    #[detour(SUB_GOAL_SET_GOAL_TARGET_GRID_POS)]
    unsafe extern "thiscall" fn set_goal_target_grid_pos(this: *const u32, pos: *const IVec3) {
        unsafe { ref_from_memory::<BFGoal>(this) }.set_goal_target_grid_pos_for(GoalKind::Sub, pos as u32);
    }

    #[detour(SUB_GOAL_GET_GOAL_TARGET_GRID_POS)]
    unsafe extern "thiscall" fn get_goal_target_grid_pos(this: *const u32, out: *const IVec3) -> *const IVec3 {
        unsafe { ref_from_memory::<BFGoal>(this) }.get_goal_target_grid_pos_for(GoalKind::Sub, out as *mut IVec3)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod real {
        use super::*;

        pub(crate) fn construct(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { SUB_GOAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { SUB_GOAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_target_entity(this: u32) -> i32 {
            unsafe { SUB_GOAL_GET_TARGET_ENTITY_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_goal_id(this: u32) -> u32 {
            unsafe { SUB_GOAL_GET_GOAL_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_done(this: u32) -> bool {
            unsafe { SUB_GOAL_GET_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_valid(this: u32) -> bool {
            unsafe { SUB_GOAL_IS_VALID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_goal_tile(this: u32) -> u32 {
            unsafe { SUB_GOAL_GET_GOAL_TILE_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn set_goal_id(this: u32, id: i32) {
            unsafe { SUB_GOAL_SET_GOAL_ID_DETOUR.call(this as *const u32, id) };
        }
        pub(crate) fn reached_target(this: u32) -> bool {
            unsafe { SUB_GOAL_REACHED_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn has_target(this: u32) -> bool {
            unsafe { BFSUBGOAL_HAS_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_goal_target_pos(this: u32, out: *mut IVec3) -> *const IVec3 {
            unsafe { SUB_GOAL_GET_GOAL_TARGET_POS_DETOUR.call(this as *const u32, out as *const IVec3) }
        }
        pub(crate) fn set_goal_tile(this: u32, tile: u32) {
            unsafe { SUB_GOAL_SET_GOAL_TILE_DETOUR.call(this as *const u32, tile as *const u32) };
        }
        pub(crate) fn set_done(this: u32, done: bool) {
            unsafe { SUB_GOAL_SET_DONE_DETOUR.call(this as *const u32, done) };
        }
        pub(crate) fn clear(this: u32) {
            unsafe { SUB_GOAL_CLEAR_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn clear_target(this: u32) {
            unsafe { SUB_GOAL_CLEAR_TARGET_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn set_goal_target_pos(this: u32, pos: *const IVec3) {
            unsafe { SUB_GOAL_SET_GOAL_TARGET_POS_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn set_goal_target_grid_pos(this: u32, pos: *const IVec3) {
            unsafe { SUB_GOAL_SET_GOAL_TARGET_GRID_POS_DETOUR.call(this as *const u32, pos) };
        }
        pub(crate) fn get_goal_target_grid_pos(this: u32, out: *mut IVec3) -> *const IVec3 {
            unsafe { SUB_GOAL_GET_GOAL_TARGET_GRID_POS_DETOUR.call(this as *const u32, out as *const IVec3) }
        }
    }
}

#[detour_mod]
mod old_goal_detours {
    use super::*;

    #[detour(OLD_GOAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.construct_subclass(BFOLDGOAL_VTABLE_RVA, unit as u32, id)
    }

    #[detour(OLD_GOAL_UPDATE)]
    unsafe extern "thiscall" fn update(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.old_goal_update();
    }

    #[detour(BFOLDGOAL_DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_0(this: *const u32, flags: u8) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.scalar_deleting_destruct(flags)
    }

    #[detour(OLD_GOAL_DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_1(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.destruct_in_place()
    }

    #[detour(OLD_GOAL_DESTRUCTOR_2)]
    unsafe extern "thiscall" fn destructor_2(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.destruct_in_place()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod real {
        use super::*;

        pub(crate) fn construct(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { OLD_GOAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn update(this: u32) {
            unsafe { OLD_GOAL_UPDATE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn destructor_0(this: u32, flags: u8) -> u32 {
            unsafe { BFOLDGOAL_DESTRUCTOR_0_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn destructor_1(this: u32) -> u32 {
            unsafe { OLD_GOAL_DESTRUCTOR_1_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn destructor_2(this: u32) -> u32 {
            unsafe { OLD_GOAL_DESTRUCTOR_2_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

#[detour_mod]
mod old_sub_goal_detours {
    use super::*;

    #[detour(OLD_SUB_GOAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.construct_subclass(BFOLDSUBGOAL_VTABLE_RVA, unit as u32, id)
    }

    #[detour(OLD_SUB_GOAL_UPDATE)]
    unsafe extern "thiscall" fn update(this: *const u32) {
        unsafe { ref_from_memory::<BFGoal>(this) }.old_sub_goal_update();
    }

    #[detour(BFOLDSUBGOAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        unsafe { ref_from_memory::<BFGoal>(this) }.scalar_deleting_destruct(flags)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod real {
        use super::*;

        pub(crate) fn construct(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { OLD_SUB_GOAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn update(this: u32) {
            unsafe { OLD_SUB_GOAL_UPDATE_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { BFOLDSUBGOAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
    }
}

/// Returns whether `unit`'s `BFEntityType` matches the class-tag constant at `tag_rva`.
fn unit_is_cast_class(unit: u32, tag_rva: u32) -> bool {
    if unit == 0 {
        return false;
    }
    let entity_type: u32 = get_from_memory(unit + ENTITY_TYPE_OFFSET);
    if entity_type == 0 {
        return false;
    }
    let is_cast_class: unsafe extern "thiscall" fn(*const u32, *const u32) -> u32 =
        unsafe { virtual_method(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { is_cast_class(entity_type as *const u32, (base() + tag_rva) as *const u32) })
}

/// Allocates `size` bytes via vanilla `operator new` and constructs a goal in place with `ctor`.
fn alloc_and_construct_goal(
    size: usize,
    unit: u32,
    id: i32,
    ctor: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32>,
) -> *const u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(size as u32) } as *const u32;
    if memory.is_null() {
        return std::ptr::null();
    }
    unsafe { ctor.hooked()(memory, unit as *const u32, id) }
}

impl BFGoalFactory {
    /// `BFGoalFactory::BFGoalFactory` (`0x00502904`, also invoked as the in-place base destructor).
    pub(crate) fn init_base_vtable(&self) -> *const u32 {
        write_live!(self, vtable, base() + BFGOALFACTORY_VTABLE_RVA);
        self as *const Self as *const u32
    }

    /// `BFGoalFactory::~BFGoalFactory` (`0x00603e6b`, scalar-deleting destructor).
    pub(crate) fn destruct_bf(&self, flags: u8) -> *const c_void {
        self.init_base_vtable();
        let ptr = self as *const Self as *const c_void;
        if (flags & 1) != 0 {
            unsafe { OPERATOR_DELETE.original()(ptr as u32) };
        }
        ptr
    }

    /// `ZTGoalFactory::~ZTGoalFactory` (`0x00502915`, in-place destructor).
    pub(crate) fn destruct_zt_in_place(&self) -> *const u32 {
        write_live!(self, vtable, base() + ZTGOALFACTORY_VTABLE_RVA);
        write_live!(self, vtable, base() + BFGOALFACTORY_VTABLE_RVA);
        self as *const Self as *const u32
    }

    /// `ZTGoalFactory::~ZTGoalFactory` (`0x0050290b`, scalar-deleting destructor).
    pub(crate) fn destruct_zt(&self, flags: u8) -> *const u32 {
        self.destruct_zt_in_place();
        let ptr = self as *const Self as *const u32;
        if (flags & 1) != 0 {
            unsafe { OPERATOR_DELETE.original()(ptr as u32) };
        }
        ptr
    }

    /// `BFGoalFactory::create` (`0x00413bec`): builds a `BFOldGoal` (`0x14` bytes).
    pub(crate) fn create_base(unit: u32, id: i32) -> *const u32 {
        alloc_and_construct_goal(BF_OLD_GOAL_SIZE, unit, id, OLD_GOAL_CONSTRUCTOR)
    }

    /// `BFGoalFactory::createSub` (`0x00413aa7`): builds a `BFOldSubGoal` (`0x14` bytes).
    pub(crate) fn create_sub_base(unit: u32, id: i32) -> *const u32 {
        alloc_and_construct_goal(BF_OLD_GOAL_SIZE, unit, id, OLD_SUB_GOAL_CONSTRUCTOR)
    }

    /// `ZTGoalFactory::create` (`0x00413acd`): builds a main `ZTGoal*` for ids `100..=134` (dispatching by unit type
    /// for ids `101`, `103..=106`, and `118`), falling through to [`Self::create_base`] for all other ids.
    pub(crate) fn create_zt(unit: u32, id: i32) -> *const u32 {
        let size = goal_size(id);
        let ctor = match id {
            100 => ztgoalsite::CONSTRUCTOR,
            101 => {
                if unit_is_cast_class(unit, RVA_TAG_ZTKEEPER) {
                    ztgoalkeeperhabitat::CONSTRUCTOR
                } else if unit_is_cast_class(unit, RVA_TAG_ZTGUEST) {
                    ztgoalguesthabitat::CONSTRUCTOR
                } else {
                    return std::ptr::null();
                }
            }
            102 => ztgoalbuilding::CONSTRUCTOR,
            103 => {
                if unit_is_cast_class(unit, RVA_TAG_ZTHELICOPTER) {
                    ztgoalhelireturn::CONSTRUCTOR
                } else {
                    ztgoalbuildingentrance::CONSTRUCTOR
                }
            }
            104 => {
                if unit_is_cast_class(unit, RVA_TAG_ZTHELICOPTER) {
                    ztgoalhelienter::CONSTRUCTOR
                } else {
                    ztgoalbuildingenter::CONSTRUCTOR
                }
            }
            105 => {
                if unit_is_cast_class(unit, RVA_TAG_ZTHELICOPTER) {
                    ztgoalheliexit::CONSTRUCTOR
                } else {
                    ztgoalbuildingexit::CONSTRUCTOR
                }
            }
            106 => {
                if unit_is_cast_class(unit, RVA_TAG_ZTHELICOPTER) {
                    ztgoalhelibase::CONSTRUCTOR
                } else {
                    ztgoalbuildingdo::CONSTRUCTOR
                }
            }
            107 => ztgoaleat::CONSTRUCTOR,
            108 => ztgoaleatstanding::CONSTRUCTOR,
            109 => ztgoaleatingstanding::CONSTRUCTOR,
            110 => ztgoalhabitatduties::CONSTRUCTOR,
            111 => ztgoalcaptureanimal::CONSTRUCTOR,
            112 => ztgoalgawk::CONSTRUCTOR,
            113 => ztgoalleave::CONSTRUCTOR,
            114 => ztgoalkeeperfood::CONSTRUCTOR,
            115 => ztgoalotherfood::CONSTRUCTOR,
            116 => ztgoalchase::CONSTRUCTOR,
            117 => ztgoalavoid::CONSTRUCTOR,
            118 => {
                if unit_is_cast_class(unit, RVA_TAG_ZTGUIDE) {
                    ztgoalguideva::CONSTRUCTOR
                } else if unit_is_cast_class(unit, RVA_TAG_ZTGUEST) {
                    ztgoalguestva::CONSTRUCTOR
                } else {
                    return std::ptr::null();
                }
            }
            119 => ztgoalguideduties::CONSTRUCTOR,
            120 => {
                let memory = unsafe { OPERATOR_NEW.hooked()(size as u32) } as *const i32;
                if memory.is_null() {
                    return std::ptr::null();
                }
                return unsafe { ztgoalmaintduties::CONSTRUCTOR.hooked()(memory, unit as *const u32, id) } as *const u32;
            }
            121 => ztgoalsick::CONSTRUCTOR,
            122 => ztgoaldrinkwater::CONSTRUCTOR,
            123 => ztgoaltargetbuilding::CONSTRUCTOR,
            124 => ztgoalsurfacebreath::CONSTRUCTOR,
            125 => ztgoaltrickfood::CONSTRUCTOR,
            126 => ztgoaltankenter::CONSTRUCTOR,
            127 => ztgoaltankexit::CONSTRUCTOR,
            128 => ztgoalscenery::CONSTRUCTOR,
            129 => ztgoalscenerydo::CONSTRUCTOR,
            130 => ztgoalbuildingreturn::CONSTRUCTOR,
            131 => ztgoalwaterrecover::CONSTRUCTOR,
            132 => ztgoalwaterdrown::CONSTRUCTOR,
            133 => ztgoalgotoshow::CONSTRUCTOR,
            134 => ztgoalreturnfromshow::CONSTRUCTOR,
            _ => return Self::create_base(unit, id),
        };
        alloc_and_construct_goal(size, unit, id, ctor)
    }

    /// `ZTGoalFactory::createSub` (`0x00413a23`): builds a sub-goal `ZTGoal*` (`0x18` bytes) for ids `1..=29`,
    /// falling through to [`Self::create_sub_base`] for all other ids.
    pub(crate) fn create_sub_zt(unit: u32, id: i32) -> *const u32 {
        let ctor = match id {
            1 => ztgoalputfood::CONSTRUCTOR,
            2 => ztgoalputtingfood::CONSTRUCTOR,
            3 => ztgoalhealanimal::CONSTRUCTOR,
            4 => ztgoalhealinganimal::CONSTRUCTOR,
            5 => ztgoalcleandirt::CONSTRUCTOR,
            6 => ztgoalcleaningdirt::CONSTRUCTOR,
            7 => ztgoaltrashpile::CONSTRUCTOR,
            8 => ztgoalsweeptrash::CONSTRUCTOR,
            9 => ztgoaltrashcan::CONSTRUCTOR,
            10 => ztgoalemptytrash::CONSTRUCTOR,
            11 => ztgoalzoodoo::CONSTRUCTOR,
            12 => ztgoalbagdoo::CONSTRUCTOR,
            13 => ztgoalchaseanimal::CONSTRUCTOR,
            14 => ztgoaltranqanimal::CONSTRUCTOR,
            15 => ztgoalretrieveanimal::CONSTRUCTOR,
            16 => ztgoalgotofence::CONSTRUCTOR,
            17 => ztgoalfixfence::CONSTRUCTOR,
            18 => ztgoalpreattack::CONSTRUCTOR,
            19 => ztgoalconductshow::CONSTRUCTOR,
            20 => ztgoalladderupoutside::CONSTRUCTOR,
            21 => ztgoalladderdownoutside::CONSTRUCTOR,
            22 => ztgoalladderbaseoutside::CONSTRUCTOR,
            23 => ztgoalladderbaseinside::CONSTRUCTOR,
            24 => ztgoalcleantank::CONSTRUCTOR,
            25 => ztgoalcleaningtank::CONSTRUCTOR,
            26 => ztgoalgotofilter::CONSTRUCTOR,
            27 => ztgoalfixfilter::CONSTRUCTOR,
            28 => ztgoalladderupinside::CONSTRUCTOR,
            29 => ztgoalladderdowninside::CONSTRUCTOR,
            _ => return Self::create_sub_base(unit, id),
        };
        alloc_and_construct_goal(ZT_GOAL_SIZE, unit, id, ctor)
    }
}

#[detour_mod]
mod bf_factory_detours {
    use super::*;

    #[detour(BF_FACTORY_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoalFactory>(this) }.init_base_vtable()
    }

    #[detour(BF_FACTORY_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const c_void {
        unsafe { ref_from_memory::<BFGoalFactory>(this) }.destruct_bf(flags)
    }

    #[detour(BF_FACTORY_CREATE)]
    unsafe extern "thiscall" fn create(_this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BFGoalFactory::create_base(unit as u32, id)
    }

    #[detour(BF_FACTORY_CREATE_SUB)]
    unsafe extern "thiscall" fn create_sub(_this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BFGoalFactory::create_sub_base(unit as u32, id)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod real {
        use super::*;

        pub(crate) fn construct(this: u32) -> u32 {
            unsafe { BF_FACTORY_CONSTRUCTOR_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn destruct(this: u32, flags: u8) -> u32 {
            unsafe { BF_FACTORY_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn create(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { BF_FACTORY_CREATE_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn create_sub(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { BF_FACTORY_CREATE_SUB_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
    }
}

#[detour_mod]
mod zt_factory_detours {
    use super::*;

    #[detour(ZTGOALFACTORY_DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_0(this: *const u32, flags: u8) -> *const u32 {
        unsafe { ref_from_memory::<BFGoalFactory>(this) }.destruct_zt(flags)
    }

    #[detour(ZT_FACTORY_DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_1(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<BFGoalFactory>(this) }.destruct_zt_in_place()
    }

    #[detour(ZT_FACTORY_CREATE)]
    unsafe extern "thiscall" fn create(_this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BFGoalFactory::create_zt(unit as u32, id)
    }

    #[detour(ZT_FACTORY_CREATE_SUB)]
    unsafe extern "thiscall" fn create_sub(_this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BFGoalFactory::create_sub_zt(unit as u32, id)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod real {
        use super::*;

        pub(crate) fn destruct_0(this: u32, flags: u8) -> u32 {
            unsafe { ZTGOALFACTORY_DESTRUCTOR_0_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn destruct_1(this: u32) -> u32 {
            unsafe { ZT_FACTORY_DESTRUCTOR_1_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn create(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { ZT_FACTORY_CREATE_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn create_sub(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { ZT_FACTORY_CREATE_SUB_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { cog_detours::init_detours() } {
        error!("Failed to initialise bfcoggoal detours: {e:?}");
    }
    if let Err(e) = unsafe { goal_detours::init_detours() } {
        error!("Failed to initialise bfgoal detours: {e:?}");
    }
    if let Err(e) = unsafe { sub_goal_detours::init_detours() } {
        error!("Failed to initialise bfsubgoal detours: {e:?}");
    }
    if let Err(e) = unsafe { old_goal_detours::init_detours() } {
        error!("Failed to initialise bfoldgoal detours: {e:?}");
    }
    if let Err(e) = unsafe { old_sub_goal_detours::init_detours() } {
        error!("Failed to initialise bfoldsubgoal detours: {e:?}");
    }
    if let Err(e) = unsafe { bf_factory_detours::init_detours() } {
        error!("Failed to initialise bfgoalfactory detours: {e:?}");
    }
    if let Err(e) = unsafe { zt_factory_detours::init_detours() } {
        error!("Failed to initialise ztgoalfactory detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        cog_detours::status()
    }

    pub(crate) fn goal_detour_status() -> Vec<(&'static str, bool)> {
        goal_detours::status()
    }

    pub(crate) fn sub_goal_detour_status() -> Vec<(&'static str, bool)> {
        sub_goal_detours::status()
    }

    pub(crate) fn old_goal_detour_status() -> Vec<(&'static str, bool)> {
        old_goal_detours::status()
    }

    pub(crate) fn old_sub_goal_detour_status() -> Vec<(&'static str, bool)> {
        old_sub_goal_detours::status()
    }

    pub(crate) fn bf_factory_detour_status() -> Vec<(&'static str, bool)> {
        bf_factory_detours::status()
    }

    pub(crate) fn zt_factory_detour_status() -> Vec<(&'static str, bool)> {
        zt_factory_detours::status()
    }

    pub(crate) use super::bf_factory_detours::real as real_bf_factory;
    pub(crate) use super::cog_detours::real;
    pub(crate) use super::goal_detours::real as real_goal;
    pub(crate) use super::old_goal_detours::real as real_old_goal;
    pub(crate) use super::old_sub_goal_detours::real as real_old_sub_goal;
    pub(crate) use super::sub_goal_detours::real as real_sub_goal;
    pub(crate) use super::zt_factory_detours::real as real_zt_factory;

    /// Test hooks that stand in for a `BFCogGoal` setter a live test wants recorded instead of run.
    pub(crate) mod intercept {
        use std::sync::Mutex;

        /// `(cog, goal_id, argument, target_id, name, tile) -> handled`.
        pub(crate) type SetHook = fn(u32, i32, i32, i32, u32, u32) -> bool;
        /// `(cog, id, name) -> handled`.
        pub(crate) type SetIdHook = fn(u32, i32, u32) -> bool;
        /// `(cog) -> handled`.
        pub(crate) type ClearHook = fn(u32) -> bool;
        /// `(cog, pos_ptr) -> handled`.
        pub(crate) type SetTargetPosHook = fn(u32, u32) -> bool;

        pub(crate) static SET: Mutex<Vec<SetHook>> = Mutex::new(Vec::new());
        pub(crate) static SET_ID: Mutex<Vec<SetIdHook>> = Mutex::new(Vec::new());
        pub(crate) static CLEAR: Mutex<Vec<ClearHook>> = Mutex::new(Vec::new());
        pub(crate) static SET_TARGET_POS: Mutex<Vec<SetTargetPosHook>> = Mutex::new(Vec::new());

        pub(in crate::bfgoal) fn set(cog: u32, goal_id: i32, argument: i32, target_id: i32, name: u32, tile: u32) -> bool {
            let hooks = SET.lock().unwrap().clone();
            hooks.into_iter().any(|hook| hook(cog, goal_id, argument, target_id, name, tile))
        }

        pub(in crate::bfgoal) fn set_id(cog: u32, id: i32, name: u32) -> bool {
            let hooks = SET_ID.lock().unwrap().clone();
            hooks.into_iter().any(|hook| hook(cog, id, name))
        }

        pub(in crate::bfgoal) fn clear(cog: u32) -> bool {
            let hooks = CLEAR.lock().unwrap().clone();
            hooks.into_iter().any(|hook| hook(cog))
        }

        pub(in crate::bfgoal) fn set_target_pos(cog: u32, pos: u32) -> bool {
            let hooks = SET_TARGET_POS.lock().unwrap().clone();
            hooks.into_iter().any(|hook| hook(cog, pos))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_to_grid_z_matches_vanilla_division() {
        assert_eq!(world_to_grid_z(0), 0);
        assert_eq!(world_to_grid_z(15), 0);
        assert_eq!(world_to_grid_z(16), 1);
        assert_eq!(world_to_grid_z(31), 1);
        assert_eq!(world_to_grid_z(32), 2);
        assert_eq!(world_to_grid_z(-1), -1);
        assert_eq!(world_to_grid_z(-16), -1);
        assert_eq!(world_to_grid_z(-17), -2);
        assert_eq!(world_to_grid_z(-32), -2);
        assert_eq!(world_to_grid_z(-33), -3);
    }
}
