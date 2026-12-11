//! Keeper food goals: `ZTGoalKeeperFood` (main goal id `114` / `0x72`, `0x18` bytes, `BFGoal` subclass),
//! `ZTGoalPutFood` (sub-goal id `1`, `0x18` bytes, `BFSubGoal` subclass), and `ZTGoalPuttingFood` (sub-goal id `2`,
//! `0x18` bytes, `BFSubGoal` subclass).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables (`KeeperFood` `0x00632ccc`, `PutFood` `0x006324d4`, `PuttingFood` `0x006332a4`), so each class keeps its
//! layout and the Rust bodies run in place. `KeeperFood` caches the owning `ZTAnimal*` at `+0x14` (`0` unless the unit
//! passes `isCastClass(CAST_ZTAnimal)`); `PutFood` and `PuttingFood` cache the owning `ZTKeeper*` at `+0x14` (`0`
//! unless the unit passes `isCastClass(CAST_ZTKeeper)`).

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::{GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE, SET_BSNEW as BFENTITY_SET_BSNEW, SET_WORLD_POS as BFENTITY_SET_WORLD_POS},
        bfpathfinder::GET_PENULTIMATE_POS as BFPATHFINDER_GET_PENULTIMATE_POS,
        bfuimgr::DISPLAY_MESSAGE_1 as BFUIMGR_DISPLAY_MESSAGE_1,
        bfunit::{
            FACE_TOWARD_TILE as BFUNIT_FACE_TOWARD_TILE, GET_PATH_0 as BFUNIT_GET_PATH_POS, GO_TO_DEST_0 as BFUNIT_GO_TO_DEST_NAMED,
            GO_TO_DEST_SUB as BFUNIT_GO_TO_DEST_SUB,
        },
        msvc_std::COPY_UINT_0X404A04 as MSVC_COPY_UINT,
        zoostatus::PURCHASE_FOOD as ZOOSTATUS_PURCHASE_FOOD,
        ztanimal::{F_EAT as ZTANIMAL_F_EAT, GET_FEEDING_PATH as ZTANIMAL_GET_FEEDING_PATH, SET_FOOD as ZTANIMAL_SET_FOOD},
        ztfood::CHANGED_FOOD_VALUE as ZTFOOD_CHANGED_FOOD_VALUE,
        ztfoodtype::{CREATE as ZTFOODTYPE_CREATE, GET_FOOD_TYPE as ZTFOODTYPE_GET_FOOD_TYPE},
        ztgamemgr::SUBTRACT_CASH as ZTGAMEMGR_SUBTRACT_CASH,
        ztgoalcleantank::VECTOR_PUSH_BACK_0X270 as ZTSTAFF_PUSH_UNREACHABLE_TARGET,
        ztgoalkeeperfood::{
            COMPLETE as KEEPER_FOOD_COMPLETE, CONSTRUCTOR as KEEPER_FOOD_CONSTRUCTOR, DECIDE as KEEPER_FOOD_DECIDE, GET_TYPE as KEEPER_FOOD_GET_TYPE,
            INIT as KEEPER_FOOD_INIT,
        },
        ztgoalputfood::{COMPLETE as PUT_FOOD_COMPLETE, CONSTRUCTOR as PUT_FOOD_CONSTRUCTOR, DECIDE as PUT_FOOD_DECIDE},
        ztgoalputtingfood::{
            CHECK_DONE as PUTTING_FOOD_CHECK_DONE, COMPLETE as PUTTING_FOOD_COMPLETE, CONSTRUCTOR as PUTTING_FOOD_CONSTRUCTOR,
            GET_TYPE as PUTTING_FOOD_GET_TYPE, INIT as PUTTING_FOOD_INIT,
        },
        zthabitat::{
            GET_FOOD_TO_LEAVE as ZTHABITAT_GET_FOOD_TO_LEAVE, GET_NEAR_CLEAR_TILE as ZTHABITAT_GET_NEAR_CLEAR_TILE,
            GET_NEAREST_KEEPER_FOOD as ZTHABITAT_GET_NEAREST_KEEPER_FOOD, GET_RANDOM_CLEAR_TILE_0 as ZTHABITAT_GET_RANDOM_CLEAR_TILE,
            GET_RANDOM_KEEPER_FOOD as ZTHABITAT_GET_RANDOM_KEEPER_FOOD, GET_SMALLEST_KEEPER_FOOD as ZTHABITAT_GET_SMALLEST_KEEPER_FOOD,
            SET_DIRTY_CHARACTERISTICS as ZTHABITAT_SET_DIRTY_CHARACTERISTICS,
        },
        ztscenery::SET_FOOD_UNITS as ZTSCENERY_SET_FOOD_UNITS,
        ztstaff::ADD_INVALID_TILE as ZTSTAFF_ADD_INVALID_TILE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::BFGoal,
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, VanillaString},
};

/// Vtable RVAs (`va - 0x00400000`).
pub const KEEPER_FOOD_VTABLE_RVA: u32 = 0x0023_2ccc;
pub const PUT_FOOD_VTABLE_RVA: u32 = 0x0023_24d4;
pub const PUTTING_FOOD_VTABLE_RVA: u32 = 0x0023_32a4;

/// Allocation size of all three goal classes (`BFGoal` `0x14` + typed unit pointer `0x4`).
pub const KEEPER_FOOD_GOAL_SIZE: u32 = 0x18;
pub const PUT_FOOD_GOAL_SIZE: u32 = 0x18;
pub const PUTTING_FOOD_GOAL_SIZE: u32 = 0x18;

/// Goal type ids.
pub const KEEPER_FOOD_GOAL_TYPE: i32 = 0x72; // 114
pub const PUT_FOOD_GOAL_TYPE: i32 = 1;
pub const PUTTING_FOOD_GOAL_TYPE: i32 = 2;

/// Local `FunctionDef` overrides for entries mistyped in `generated.rs` (retyped in Ghidra `/zoo.exe`; remove once
/// `generated.rs` is regenerated):
/// - All three scalar-deleting destructors jump to `FUN_00427756`/`FUN_0050836d`/`FUN_00499640`, returning `this` in
///   `EAX` (typed `()` in `generated.rs`).
/// - `ZTUI::general::formatDoubleArg` (`0x006069e8`) is `cdecl(out_str, string_id, arg1, arg2)`.
pub(crate) const KEEPER_FOOD_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0042_773f);
pub(crate) const PUT_FOOD_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0050_8350);
pub(crate) const PUTTING_FOOD_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_9623);
const UI_FORMAT_DOUBLE_ARG: FunctionDef<unsafe extern "cdecl" fn(*mut u32, u32, u32, u32) -> *const u32> = FunctionDef::new(0x0060_69e8);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTAnimal*` (for `KeeperFood`) or `ZTKeeper*` (for `PutFood` / `PuttingFood`), or `0` if cast fails.
    pub const TYPED_UNIT: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_LCG_STATE: u32 = 0x0023_8060;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTFOOD: u32 = 0x0023_86c0;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_GLOBAL_BFUIMGR: u32 = 0x0023_8de0;

/// Entity / unit / habitat / food-type field offsets.
const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_NAME_108: u32 = 0x108;
const ENTITY_ID_124: u32 = 0x124;
const ENTITY_TYPE_128: u32 = 0x128;
const ENTITY_ROTATION_12C: u32 = 0x12c;
const ENTITY_SNAP_TO_GROUND_140: u32 = 0x140;
const FOOD_UNITS_154: u32 = 0x154;
const UNIT_TARGET_LIST_154: u32 = 0x154;
const ANIMAL_MOVE_STATE_1BC: u32 = 0x1bc;
const ANIMAL_UNKNOWN_22C: u32 = 0x22c;
const ANIMAL_UNKNOWN_24C: u32 = 0x24c;
const ANIMAL_FOOD_REF_38C: u32 = 0x38c;
const ANIMAL_SEEKING_FOOD_39F: u32 = 0x39f;
const ANIMAL_UNKNOWN_3A4: u32 = 0x3a4;
const ANIMAL_SUPPRESS_EAT_3A9: u32 = 0x3a9;
const ANIMAL_TYPE_FOOD_3C8: u32 = 0x3c8;
const KEEPER_TARGET_POS_238: u32 = 0x238;
const KEEPER_INVALID_TILES_BEGIN_27C: u32 = 0x27c;
const KEEPER_INVALID_TILES_END_280: u32 = 0x280;
const KEEPER_FOOD_TO_LEAVE_294: u32 = 0x294;
const KEEPER_FOOD_CATEGORY_2A4: u32 = 0x2a4;
const KEEPER_TYPE_FOOD_UNITS_200: u32 = 0x200;
const FOOD_TYPE_DEPTH_68: u32 = 0x68;
const TILE_GRID_POS_34: u32 = 0x34;
const HABITAT_CURRENT_UPKEEP_108: u32 = 0x108;
const HABITAT_TOTAL_UPKEEP_110: u32 = 0x110;
const HABITAT_TANK_DEPTH_188: u32 = 0x188;
const GAMEMGR_ZOO_STATUS_10: u32 = 0x10;

/// Virtual table slot offsets.
const ENTITY_TYPE_IS_CAST_CLASS_1C: u32 = 0x1c;
const ENTITY_TYPE_GET_PURCHASE_COST_A4: u32 = 0xa4;
const ANIMAL_TYPE_INCLUDE_SUBHABS_CC: u32 = 0xcc;
const ENTITY_SCALAR_DTOR_18: u32 = 0x18;
const ENTITY_VALIDATE_POSITION_84: u32 = 0x84;
const UNIT_FOOD_GONE_174: u32 = 0x174;
const UNIT_IS_SWIMMING_180: u32 = 0x180;
const UNIT_STOP_OR_FACE_198: u32 = 0x198;
const UNIT_SET_PATH_TARGET_1A0: u32 = 0x1a0;
const UNIT_SET_SWIM_MODE_1B0: u32 = 0x1b0;
const UNIT_GET_HABITAT_24C: u32 = 0x24c;
const ANIMAL_ON_START_FEED_258: u32 = 0x258;
const KEEPER_IN_TANK_268: u32 = 0x268;
const KEEPER_SET_GOAL_TILE_2D8: u32 = 0x2d8;
const KEEPER_SET_FOOD_POS_2E0: u32 = 0x2e0;
const HABITAT_IS_TANK_20: u32 = 0x20;
const WORLDMGR_ADD_ENTITY_18: u32 = 0x18;

/// Message id for `"<keeper> cannot reach <animal>"` when invalid-tile attempts overflow.
const MSG_CANNOT_REACH_ANIMAL: u32 = 0x2afc;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// Advances vanilla's inline MSVC LCG (`DAT_00638060`) and returns the 15-bit draw `(state >> 16) & 0x7fff`.
fn next_lcg() -> u32 {
    let addr = base() + RVA_LCG_STATE;
    let next = get_from_memory::<u32>(addr).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    save_to_memory::<u32>(addr, next);
    (next >> 16) & 0x7fff
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_IS_CAST_CLASS_1C) };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    type_casts_to(get_from_memory::<u32>(entity + ENTITY_TYPE_128), tag_rva)
}

fn unit_get_habitat(unit: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, UNIT_GET_HABITAT_24C) };
    unsafe { f(unit) }
}

fn habitat_is_tank(habitat: u32) -> bool {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, HABITAT_IS_TANK_20) };
    low_byte_bool(unsafe { f(habitat) })
}

fn keeper_set_goal_tile(keeper: u32, tile: u32, flag: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(keeper, KEEPER_SET_GOAL_TILE_2D8) };
    unsafe { f(keeper, tile, flag) };
}

// ============================================================================
// ZTGoalKeeperFood (main goal id 114 / 0x72, BFGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalKeeperFood` instance.
#[derive(Clone, Copy, Debug)]
pub struct KeeperFoodGoal(pub u32);

impl KeeperFoodGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn animal(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalKeeperFood::ZTGoalKeeperFood(unit, id)` (`0x004a8ec4`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(KEEPER_FOOD_VTABLE_RVA, unit, goal_id);
        let animal = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTANIMAL) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, animal);
        this
    }

    /// `ZTGoalKeeperFood::~ZTGoalKeeperFood(flags)` (`0x0042773f`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalKeeperFood::getType()` (`0x00438496`).
    pub fn get_type(self) -> i32 {
        KEEPER_FOOD_GOAL_TYPE
    }

    /// `ZTGoalKeeperFood::init()` (`0x0049fade`).
    pub fn init(self) -> bool {
        let animal = self.animal();
        save_to_memory::<u8>(animal + ANIMAL_UNKNOWN_24C, 0);
        save_to_memory::<u8>(animal + ANIMAL_UNKNOWN_3A4, 0);
        let on_start = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(animal, ANIMAL_ON_START_FEED_258) };
        unsafe { on_start(animal) };
        save_to_memory::<u32>(animal + ANIMAL_UNKNOWN_22C, 0);
        let is_swimming = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(animal, UNIT_IS_SWIMMING_180) };
        if low_byte_bool(unsafe { is_swimming(animal) }) {
            let level = VanillaString::new("level");
            let set_mode = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const u32)>(animal, UNIT_SET_SWIM_MODE_1B0) };
            unsafe { set_mode(animal, level.as_ptr()) };
        }
        true
    }

    /// `ZTGoalKeeperFood::decide()` (`0x0043849c`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let animal = self.animal();
        let habitat = unit_get_habitat(animal);
        if habitat == 0 {
            return;
        }

        // Three-way randomized food heuristic: 3/4 nearest, 3/16 smallest, 1/16 random.
        let mode = if (next_lcg() & 3) != 0 {
            0 // nearest
        } else if (next_lcg() & 3) != 0 {
            1 // smallest
        } else {
            2 // random
        };

        let entity_type = get_from_memory::<u32>(animal + ENTITY_TYPE_128);
        let animal_type = if entity_type != 0 && type_casts_to(entity_type, RVA_TAG_ZTANIMAL) { entity_type } else { 0 };
        let include_subhabs = if animal_type != 0 {
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(animal_type, ANIMAL_TYPE_INCLUDE_SUBHABS_CC) };
            low_byte_bool(unsafe { f(animal_type) })
        } else {
            false
        };
        let entity_type2 = get_from_memory::<u32>(animal + ENTITY_TYPE_128);
        let food_category = if entity_type2 != 0 && type_casts_to(entity_type2, RVA_TAG_ZTANIMAL) {
            get_from_memory::<u32>(entity_type2 + ANIMAL_TYPE_FOOD_3C8)
        } else {
            0
        };
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(animal as *const u32) } as u32;

        let food = match mode {
            0 => unsafe { ZTHABITAT_GET_NEAREST_KEEPER_FOOD.hooked()(habitat as *const u32, tile as *const u32, food_category, include_subhabs) as u32 },
            1 => unsafe { ZTHABITAT_GET_SMALLEST_KEEPER_FOOD.hooked()(habitat as *const u32, tile as *const u32, food_category, include_subhabs) as u32 },
            _ => unsafe { ZTHABITAT_GET_RANDOM_KEEPER_FOOD.hooked()(habitat as *const u32, tile as *const u32, food_category, include_subhabs) as u32 },
        };

        if food != 0 {
            let mut grid_pos = [0i32; 3];
            let grid_pos_ptr = unsafe { BFENTITY_GET_GRID_POS.hooked()(food as *const u32, grid_pos.as_mut_ptr()) };
            let not_swimming = get_from_memory::<i32>(animal + ANIMAL_MOVE_STATE_1BC) != 3;
            let got_path = low_byte_bool(unsafe { ZTANIMAL_GET_FEEDING_PATH.hooked()(animal as *const c_void, grid_pos_ptr, not_swimming as u8) });
            if got_path {
                let bs = VanillaString::new("bFindKeeperFood");
                let ok = unsafe { BFUNIT_GO_TO_DEST_NAMED.hooked()(animal as *const u32, bs.as_ptr(), 0, 0) };
                drop(bs);
                if ok {
                    unsafe { ZTANIMAL_SET_FOOD.hooked()(animal as *const u32, food as *const u32) };
                    // Vanilla builds and discards the stripped debug string "Going to keeper food".
                    save_to_memory::<u8>(animal + ANIMAL_SEEKING_FOOD_39F, 0);
                    return;
                }
            }
        }

        self.as_bf_goal().virtual_clear();
        // Vanilla builds and discards the stripped debug string "Stopped Going to keeper food".
        save_to_memory::<u8>(animal + ANIMAL_SEEKING_FOOD_39F, 0);
    }

    /// `ZTGoalKeeperFood::complete()` (`0x004fd66a`).
    pub fn complete(self) {
        let animal = self.animal();
        if get_from_memory::<u8>(animal + ANIMAL_SUPPRESS_EAT_3A9) != 0 {
            return;
        }
        let food_ref = get_from_memory::<u32>(animal + ANIMAL_FOOD_REF_38C);
        let food = if food_ref != 0 {
            let ent = get_from_memory::<u32>(food_ref + 0x10);
            if ent != 0 && entity_casts_to(ent, RVA_TAG_ZTFOOD) {
                ent
            } else {
                0
            }
        } else {
            0
        };

        if food != 0 && entity_casts_to(food, RVA_TAG_ZTFOOD) && get_from_memory::<u32>(food + FOOD_UNITS_154) > 0 {
            // Vanilla builds and discards the stripped debug string "Got to keeper food".
            let is_swimming = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(animal, UNIT_IS_SWIMMING_180) };
            if !low_byte_bool(unsafe { is_swimming(animal) }) {
                let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32)>(animal, UNIT_STOP_OR_FACE_198) };
                unsafe { f(animal, 0, 0, 1) };
            }
            let _ = unsafe { ZTANIMAL_F_EAT.hooked()(animal as *const u32) };
            return;
        }

        // Vanilla builds and discards the stripped debug string "Keeper food was gone".
        let food_gone = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(animal, UNIT_FOOD_GONE_174) };
        unsafe { food_gone(animal) };
    }
}

// ============================================================================
// ZTGoalPutFood (sub-goal id 1, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalPutFood` instance.
#[derive(Clone, Copy, Debug)]
pub struct PutFoodGoal(pub u32);

impl PutFoodGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalPutFood::ZTGoalPutFood(unit, id)` (`0x005082e5`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(PUT_FOOD_VTABLE_RVA, unit, goal_id);
        let keeper = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTKEEPER) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, keeper);
        this
    }

    /// `ZTGoalPutFood::~ZTGoalPutFood(flags)` (`0x00508350`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalPutFood::decide()` (`0x004993b9`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let keeper = self.keeper();
        let habitat = unit_get_habitat(keeper);
        let mut tile: u32 = 0;
        let mut pos = [0i32; 3];

        let target = self.as_bf_goal().virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            keeper_set_goal_tile(keeper, 0, 1);
            self.as_bf_goal().virtual_clear();
            return;
        }

        let food_category = get_from_memory::<i32>(keeper + KEEPER_FOOD_CATEGORY_2A4);
        let food_type = unsafe { ZTFOODTYPE_GET_FOOD_TYPE.hooked()(food_category) } as u32;
        if food_type == 0 || habitat == 0 {
            keeper_set_goal_tile(keeper, 0, 1);
            self.as_bf_goal().virtual_clear();
            return;
        }

        if habitat_is_tank(habitat) {
            tile = unsafe { ZTHABITAT_GET_RANDOM_CLEAR_TILE.hooked()(habitat as *const u32, false, false) } as u32;
            if tile == 0 {
                keeper_set_goal_tile(keeper, 0, 1);
                self.as_bf_goal().virtual_clear();
                return;
            }
            pos[0] = get_from_memory::<i32>(tile + TILE_GRID_POS_34);
            pos[1] = get_from_memory::<i32>(tile + TILE_GRID_POS_34 + 4);
            pos[2] = get_from_memory::<i32>(tile + TILE_GRID_POS_34 + 8);
            let tank_depth = get_from_memory::<i32>(habitat + HABITAT_TANK_DEPTH_188);
            let food_depth = get_from_memory::<i32>(food_type + FOOD_TYPE_DEPTH_68);
            let extra_z = if food_depth < tank_depth {
                let draw = next_lcg() as i32;
                (draw % (tank_depth - food_depth)) + food_depth
            } else {
                0
            };
            pos[2] = pos[2].wrapping_add(extra_z);
        } else {
            let near_tile = unsafe { ZTHABITAT_GET_NEAR_CLEAR_TILE.hooked()(habitat as *const u32, keeper as *const u32, target as *const u32) } as u32;
            if near_tile == 0 {
                keeper_set_goal_tile(keeper, 0, 1);
                self.as_bf_goal().virtual_clear();
                return;
            }
            // Note: vanilla does NOT store `near_tile` in `tile` (`[ESP+0x14]`), so `addInvalidTile` receives 0 on path failure here.
            pos[0] = get_from_memory::<i32>(near_tile + TILE_GRID_POS_34);
            pos[1] = get_from_memory::<i32>(near_tile + TILE_GRID_POS_34 + 4);
            pos[2] = get_from_memory::<i32>(near_tile + TILE_GRID_POS_34 + 8);
        }

        if unsafe { BFUNIT_GET_PATH_POS.hooked()(keeper as *const u32, pos.as_ptr(), 0) } {
            let mut pen_pos = [0u32; 3];
            let pen_ptr = unsafe { BFPATHFINDER_GET_PENULTIMATE_POS.hooked()(pen_pos.as_mut_ptr(), (keeper + UNIT_TARGET_LIST_154) as *const i32) };
            let set_path_target = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const u32)>(keeper, UNIT_SET_PATH_TARGET_1A0) };
            unsafe { set_path_target(keeper, pen_ptr) };

            if unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(keeper as *const u32, 0) } {
                // Vanilla builds and discards the stripped debug string "Going to drop food".
                let set_food_pos = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const i32)>(keeper, KEEPER_SET_FOOD_POS_2E0) };
                unsafe { set_food_pos(keeper, pos.as_ptr()) };
                return;
            }
        }

        // Vanilla builds and discards the stripped debug string "Couldn't reach place to put food".
        let _ = unsafe { ZTSTAFF_ADD_INVALID_TILE.hooked()(keeper as *const u32, tile as *const u32) };
        keeper_set_goal_tile(keeper, 0, 1);
        self.as_bf_goal().virtual_clear();

        let invalid_begin = get_from_memory::<u32>(keeper + KEEPER_INVALID_TILES_BEGIN_27C);
        let invalid_end = get_from_memory::<u32>(keeper + KEEPER_INVALID_TILES_END_280);
        if ((invalid_end.wrapping_sub(invalid_begin) & !3) as i32) >= 0x50 {
            let animal_id = get_from_memory::<u32>(target + ENTITY_ID_124);
            let _ = unsafe { ZTSTAFF_PUSH_UNREACHABLE_TARGET.hooked()(keeper as *const u32, animal_id) };

            let begin = get_from_memory::<u32>(keeper + KEEPER_INVALID_TILES_BEGIN_27C);
            let end = get_from_memory::<u32>(keeper + KEEPER_INVALID_TILES_END_280);
            let new_end = unsafe { MSVC_COPY_UINT.hooked()(end as *const u32, end as *const u32, begin as *const u32) } as u32;
            save_to_memory::<u32>(keeper + KEEPER_INVALID_TILES_END_280, new_end);

            let msg = VanillaString::rvo_target();
            let keeper_name = get_from_memory::<u32>(keeper + ENTITY_NAME_108);
            let target_name = get_from_memory::<u32>(target + ENTITY_NAME_108);
            unsafe { UI_FORMAT_DOUBLE_ARG.hooked()(msg.as_ptr() as *mut u32, MSG_CANNOT_REACH_ANIMAL, keeper_name, target_name) };
            unsafe {
                BFUIMGR_DISPLAY_MESSAGE_1.hooked()(
                    (base() + RVA_GLOBAL_BFUIMGR) as *const u32,
                    msg.as_ptr() as *const i32,
                    2,
                    std::ptr::null(),
                    keeper as *const u32,
                    true,
                    false,
                );
            }
        }
    }

    /// `ZTGoalPutFood::complete()` (`0x00508396`).
    pub fn complete(self) {
        let keeper = self.keeper();
        let habitat = unit_get_habitat(keeper);
        if habitat == 0 || keeper == 0 {
            self.as_bf_goal().virtual_clear();
            return;
        }
        let food_category = get_from_memory::<u32>(keeper + KEEPER_FOOD_CATEGORY_2A4);
        let amount = unsafe { ZTHABITAT_GET_FOOD_TO_LEAVE.hooked()(habitat as *const u32, food_category, true) };
        save_to_memory::<i32>(keeper + KEEPER_FOOD_TO_LEAVE_294, amount);
        if get_from_memory::<i32>(keeper + KEEPER_FOOD_TO_LEAVE_294) <= 0 {
            self.as_bf_goal().virtual_clear();
            return;
        }
        let pos = [
            get_from_memory::<u32>(keeper + KEEPER_TARGET_POS_238),
            get_from_memory::<u32>(keeper + KEEPER_TARGET_POS_238 + 4),
            get_from_memory::<u32>(keeper + KEEPER_TARGET_POS_238 + 8),
        ];
        self.as_bf_goal().virtual_reset_sub_pos(PUTTING_FOOD_GOAL_TYPE, pos.as_ptr() as u32);
    }
}

// ============================================================================
// ZTGoalPuttingFood (sub-goal id 2, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalPuttingFood` instance.
#[derive(Clone, Copy, Debug)]
pub struct PuttingFoodGoal(pub u32);

impl PuttingFoodGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalPuttingFood::ZTGoalPuttingFood(unit, id)` (`0x00508448`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(PUTTING_FOOD_VTABLE_RVA, unit, goal_id);
        let keeper = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTKEEPER) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, keeper);
        this
    }

    /// `ZTGoalPuttingFood::~ZTGoalPuttingFood(flags)` (`0x00499623`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalPuttingFood::getType()` (`0x00435d3f`).
    pub fn get_type(self) -> i32 {
        PUTTING_FOOD_GOAL_TYPE
    }

    /// `ZTGoalPuttingFood::init()` (`0x005084b3`).
    pub fn init(self) -> bool {
        // Vanilla builds and discards the stripped debug string "Putting Down Food".
        let tile = self.as_bf_goal().virtual_get_goal_tile();
        let keeper = self.keeper();
        unsafe { BFUNIT_FACE_TOWARD_TILE.hooked()(keeper as *const u32, tile as i32) };

        let in_tank = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(keeper, KEEPER_IN_TANK_268) };
        let bs_name = if low_byte_bool(unsafe { in_tank(keeper) }) {
            "bFeedTank"
        } else if get_from_memory::<i32>(keeper + KEEPER_FOOD_CATEGORY_2A4) == 1 {
            "bFeedCarn"
        } else {
            "bFeedHerb"
        };

        let words = VanillaString::new(bs_name).release();
        let _ = unsafe {
            BFENTITY_SET_BSNEW.hooked()(
                keeper as *const u32,
                words[0] as *const u32,
                words[1] as *const u32,
                words[2] as *const u32,
                0,
                1,
                2,
            )
        };
        true
    }

    /// `ZTGoalPuttingFood::checkDone()` (`0x0049959d`).
    pub fn check_done(self) {
        let bs = vanilla_string::object_bytes(self.keeper() + ENTITY_BS_NAME_54);
        if bs.as_slice() == b"bFeedHerb" || bs.as_slice() == b"bFeedCarn" || bs.as_slice() == b"bFeedTank" {
            return;
        }
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalPuttingFood::complete()` (`0x0048f624`).
    pub fn complete(self) {
        let keeper = self.keeper();
        let habitat = unit_get_habitat(keeper);
        let food_category = get_from_memory::<u32>(keeper + KEEPER_FOOD_CATEGORY_2A4);
        let amount = unsafe { ZTHABITAT_GET_FOOD_TO_LEAVE.hooked()(habitat as *const u32, food_category, true) };
        save_to_memory::<i32>(keeper + KEEPER_FOOD_TO_LEAVE_294, amount);

        let world_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        if get_from_memory::<i32>(keeper + KEEPER_FOOD_TO_LEAVE_294) > 0 {
            let keeper_type = get_from_memory::<u32>(keeper + ENTITY_TYPE_128);
            let food_units = get_from_memory::<i32>(keeper_type + KEEPER_TYPE_FOOD_UNITS_200);
            let food = unsafe { ZTFOODTYPE_CREATE.hooked()(food_category as i32) } as u32;
            if food != 0 {
                unsafe { ZTSCENERY_SET_FOOD_UNITS.hooked()(food as *const c_void, food_units) };
                unsafe { ZTFOOD_CHANGED_FOOD_VALUE.hooked()(food as *const u32) };
                let rot = next_lcg() & 7;
                save_to_memory::<u32>(food + ENTITY_ROTATION_12C, rot);

                let mut target_pos = [0u32; 3];
                let target_pos_ptr = self.as_bf_goal().virtual_get_goal_target_pos(target_pos.as_mut_ptr() as u32);
                let pos = [
                    get_from_memory::<i32>(target_pos_ptr),
                    get_from_memory::<i32>(target_pos_ptr + 4),
                    get_from_memory::<i32>(target_pos_ptr + 8),
                ];

                let habitat2 = unit_get_habitat(keeper);
                if habitat2 != 0 && habitat_is_tank(habitat2) {
                    save_to_memory::<u8>(food + ENTITY_SNAP_TO_GROUND_140, 0);
                }
                unsafe { BFENTITY_SET_WORLD_POS.hooked()(food as *const u32, pos.as_ptr() as *const _) };

                let add_entity = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(world_mgr, WORLDMGR_ADD_ENTITY_18) };
                if !low_byte_bool(unsafe { add_entity(world_mgr, food) }) {
                    let dtor = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(food, ENTITY_SCALAR_DTOR_18) };
                    unsafe { dtor(food, 1) };
                } else {
                    if habitat2 != 0 {
                        unsafe { ZTHABITAT_SET_DIRTY_CHARACTERISTICS.hooked()(habitat2 as *const u32) };
                    }
                    let validate = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, bool)>(food, ENTITY_VALIDATE_POSITION_84) };
                    unsafe { validate(food, true) };

                    let food_type = get_from_memory::<u32>(food + ENTITY_TYPE_128);
                    let get_cost = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> f32>(food_type, ENTITY_TYPE_GET_PURCHASE_COST_A4) };
                    let cost = unsafe { get_cost(food_type) };

                    let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
                    unsafe { ZOOSTATUS_PURCHASE_FOOD.hooked()((game_mgr + GAMEMGR_ZOO_STATUS_10) as *const u32, cost) };
                    unsafe { ZTGAMEMGR_SUBTRACT_CASH.hooked()(game_mgr as *const u32, cost, false) };

                    if habitat2 != 0 {
                        let cur = get_from_memory::<f32>(habitat2 + HABITAT_CURRENT_UPKEEP_108);
                        save_to_memory::<f32>(habitat2 + HABITAT_CURRENT_UPKEEP_108, cur + cost);
                        let tot = get_from_memory::<f32>(habitat2 + HABITAT_TOTAL_UPKEEP_110);
                        save_to_memory::<f32>(habitat2 + HABITAT_TOTAL_UPKEEP_110, tot + cost);
                    }
                }
            }
        }

        keeper_set_goal_tile(keeper, 0, 1);
        self.as_bf_goal().virtual_clear();
    }
}

// ============================================================================
// Detours
// ============================================================================

#[detour_mod]
mod keeper_food_detours {
    use super::*;

    #[detour(KEEPER_FOOD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        KeeperFoodGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(KEEPER_FOOD_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        KeeperFoodGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(KEEPER_FOOD_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        KeeperFoodGoal(this as u32).get_type()
    }

    #[detour(KEEPER_FOOD_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        KeeperFoodGoal(this as u32).init()
    }

    #[detour(KEEPER_FOOD_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        KeeperFoodGoal(this as u32).decide()
    }

    #[detour(KEEPER_FOOD_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        KeeperFoodGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { KEEPER_FOOD_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { KEEPER_FOOD_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { KEEPER_FOOD_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_init(this: u32) -> bool {
        unsafe { KEEPER_FOOD_INIT_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { KEEPER_FOOD_DECIDE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { KEEPER_FOOD_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod put_food_detours {
    use super::*;

    #[detour(PUT_FOOD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        PutFoodGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(PUT_FOOD_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        PutFoodGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(PUT_FOOD_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        PutFoodGoal(this as u32).decide()
    }

    #[detour(PUT_FOOD_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        PutFoodGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { PUT_FOOD_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { PUT_FOOD_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { PUT_FOOD_DECIDE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { PUT_FOOD_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod putting_food_detours {
    use super::*;

    #[detour(PUTTING_FOOD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        PuttingFoodGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(PUTTING_FOOD_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        PuttingFoodGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(PUTTING_FOOD_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        PuttingFoodGoal(this as u32).get_type()
    }

    #[detour(PUTTING_FOOD_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        PuttingFoodGoal(this as u32).init()
    }

    #[detour(PUTTING_FOOD_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        PuttingFoodGoal(this as u32).check_done()
    }

    #[detour(PUTTING_FOOD_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        PuttingFoodGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { PUTTING_FOOD_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { PUTTING_FOOD_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { PUTTING_FOOD_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_init(this: u32) -> bool {
        unsafe { PUTTING_FOOD_INIT_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { PUTTING_FOOD_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { PUTTING_FOOD_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { keeper_food_detours::init_detours() } {
        error!("Failed to initialise ztgoalkeeperfood (KeeperFood) detours: {e:?}");
    }
    if let Err(e) = unsafe { put_food_detours::init_detours() } {
        error!("Failed to initialise ztgoalkeeperfood (PutFood) detours: {e:?}");
    }
    if let Err(e) = unsafe { putting_food_detours::init_detours() } {
        error!("Failed to initialise ztgoalkeeperfood (PuttingFood) detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = keeper_food_detours::status();
        out.extend(put_food_detours::status());
        out.extend(putting_food_detours::status());
        out
    }

    pub unsafe fn real_keeper_food_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { keeper_food_detours::real_construct(this, unit, goal_id) }
    }
    pub unsafe fn real_keeper_food_destruct(this: u32, flags: u8) -> u32 {
        unsafe { keeper_food_detours::real_destruct(this, flags) }
    }
    pub unsafe fn real_keeper_food_get_type(this: u32) -> i32 {
        unsafe { keeper_food_detours::real_get_type(this) }
    }
    pub unsafe fn real_keeper_food_init(this: u32) -> bool {
        unsafe { keeper_food_detours::real_init(this) }
    }
    pub unsafe fn real_keeper_food_decide(this: u32) {
        unsafe { keeper_food_detours::real_decide(this) }
    }
    pub unsafe fn real_keeper_food_complete(this: u32) {
        unsafe { keeper_food_detours::real_complete(this) }
    }

    pub unsafe fn real_put_food_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { put_food_detours::real_construct(this, unit, goal_id) }
    }
    pub unsafe fn real_put_food_destruct(this: u32, flags: u8) -> u32 {
        unsafe { put_food_detours::real_destruct(this, flags) }
    }
    pub unsafe fn real_put_food_decide(this: u32) {
        unsafe { put_food_detours::real_decide(this) }
    }
    pub unsafe fn real_put_food_complete(this: u32) {
        unsafe { put_food_detours::real_complete(this) }
    }

    pub unsafe fn real_putting_food_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { putting_food_detours::real_construct(this, unit, goal_id) }
    }
    pub unsafe fn real_putting_food_destruct(this: u32, flags: u8) -> u32 {
        unsafe { putting_food_detours::real_destruct(this, flags) }
    }
    pub unsafe fn real_putting_food_get_type(this: u32) -> i32 {
        unsafe { putting_food_detours::real_get_type(this) }
    }
    pub unsafe fn real_putting_food_init(this: u32) -> bool {
        unsafe { putting_food_detours::real_init(this) }
    }
    pub unsafe fn real_putting_food_check_done(this: u32) {
        unsafe { putting_food_detours::real_check_done(this) }
    }
    pub unsafe fn real_putting_food_complete(this: u32) {
        unsafe { putting_food_detours::real_complete(this) }
    }
}
