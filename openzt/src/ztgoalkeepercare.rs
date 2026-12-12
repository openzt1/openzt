//! Keeper health and dirt goals: `ZTGoalHealAnimal` (sub-goal id `3`, `0x18` bytes, `BFSubGoal` subclass),
//! `ZTGoalHealingAnimal` (sub-goal id `4`, `0x18` bytes, `BFSubGoal` subclass), `ZTGoalCleanDirt` (sub-goal id `5`,
//! `0x18` bytes, `BFSubGoal` subclass), and `ZTGoalCleaningDirt` (sub-goal id `6`, `0x18` bytes, `BFSubGoal` subclass).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables (`HealAnimal` `0x006325e4`, `HealingAnimal` `0x0063475c`, `CleanDirt` `0x0063277c`, `CleaningDirt`
//! `0x00633c34`), so each class keeps its layout and the Rust bodies run in place. All four cache the owning
//! `ZTKeeper*` at `+0x14` (`0` unless the unit passes `isCastClass(CAST_ZTKeeper)`).

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::{
            GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE, SET_BS as BFENTITY_SET_BS,
            SET_BSNEW as BFENTITY_SET_BSNEW,
        },
        bfuimgr::DISPLAY_MESSAGE_1 as BFUIMGR_DISPLAY_MESSAGE_1,
        bfunit::{
            FACE_TOWARD_ENTITY as BFUNIT_FACE_TOWARD_ENTITY, GET_PATH_0 as BFUNIT_GET_PATH_POS,
            GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_SUB as BFUNIT_GO_TO_DEST_SUB,
        },
        msvc_std::RAND as MSVC_RAND,
        poolalloc::DEALLOCATE_N_4 as POOL_DEALLOCATE_N_4,
        zoostatus::HEAL_ANIMAL as ZOOSTATUS_HEAL_ANIMAL,
        ztanimal::SET_MAX_HEALTH as ZTANIMAL_SET_MAX_HEALTH,
        ztgamemgr::{REMOVED_ZOO_DOO as ZTGAMEMGR_REMOVED_ZOO_DOO, SUBTRACT_CASH as ZTGAMEMGR_SUBTRACT_CASH},
        ztgoalcleandirt::{
            CHECK_DONE as CLEAN_DIRT_CHECK_DONE, COMPLETE as CLEAN_DIRT_COMPLETE, CONSTRUCTOR as CLEAN_DIRT_CONSTRUCTOR,
            DECIDE as CLEAN_DIRT_DECIDE, GET_TYPE as CLEAN_DIRT_GET_TYPE,
        },
        ztgoalcleaningdirt::{
            CHECK_DONE as CLEANING_DIRT_CHECK_DONE, COMPLETE as CLEANING_DIRT_COMPLETE,
            CONSTRUCTOR as CLEANING_DIRT_CONSTRUCTOR, GET_TYPE as CLEANING_DIRT_GET_TYPE,
            INIT as CLEANING_DIRT_INIT,
        },
        ztgoalcleantank::VECTOR_PUSH_BACK_0X270 as ZTSTAFF_PUSH_UNREACHABLE_TARGET,
        ztgoalhealanimal::{
            CHECK_DONE as HEAL_ANIMAL_CHECK_DONE, COMPLETE as HEAL_ANIMAL_COMPLETE,
            CONSTRUCTOR as HEAL_ANIMAL_CONSTRUCTOR, DECIDE as HEAL_ANIMAL_DECIDE,
        },
        ztgoalhealinganimal::{
            CHECK_DONE as HEALING_ANIMAL_CHECK_DONE, COMPLETE as HEALING_ANIMAL_COMPLETE,
            CONSTRUCTOR as HEALING_ANIMAL_CONSTRUCTOR, GET_TYPE as HEALING_ANIMAL_GET_TYPE,
            INIT as HEALING_ANIMAL_INIT,
        },
        zthabitat::{
            GET_NEAREST_DIRT_PILE as ZTHABITAT_GET_NEAREST_DIRT_PILE,
            GET_NEAREST_SICK_ANIMAL as ZTHABITAT_GET_NEAREST_SICK_ANIMAL,
            SET_DIRTY_CHARACTERISTICS as ZTHABITAT_SET_DIRTY_CHARACTERISTICS,
        },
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
pub const HEAL_ANIMAL_VTABLE_RVA: u32 = 0x0023_25e4;
pub const HEALING_ANIMAL_VTABLE_RVA: u32 = 0x0023_475c;
pub const CLEAN_DIRT_VTABLE_RVA: u32 = 0x0023_277c;
pub const CLEANING_DIRT_VTABLE_RVA: u32 = 0x0023_3c34;

/// Allocation size of all four goal classes (`BFGoal` `0x14` + `ZTKeeper*` `0x4`).
pub const HEAL_ANIMAL_GOAL_SIZE: u32 = 0x18;
pub const HEALING_ANIMAL_GOAL_SIZE: u32 = 0x18;
pub const CLEAN_DIRT_GOAL_SIZE: u32 = 0x18;
pub const CLEANING_DIRT_GOAL_SIZE: u32 = 0x18;

/// Sub-goal type ids.
pub const HEAL_ANIMAL_GOAL_TYPE: i32 = 3;
pub const HEALING_ANIMAL_GOAL_TYPE: i32 = 4;
pub const CLEAN_DIRT_GOAL_TYPE: i32 = 5;
pub const CLEANING_DIRT_GOAL_TYPE: i32 = 6;

/// Local `FunctionDef` overrides for entries mistyped in `generated.rs` (retyped in Ghidra `/zoo.exe`; remove once
/// `generated.rs` is regenerated):
/// - All four scalar-deleting destructors jump to `FUN_004701a9`/`FUN_00508ba3`/`FUN_00426ab2`/`FUN_00426a6c`,
///   returning `this` in `EAX` (typed `()` in `generated.rs`).
/// - `ZTUI::general::formatDoubleArg` (`0x006069e8`) is `cdecl(out_str, string_id, arg1, arg2)`.
pub(crate) const HEAL_ANIMAL_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0047_018c);
pub(crate) const HEALING_ANIMAL_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0050_8b86);
pub(crate) const CLEAN_DIRT_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0042_6a95);
pub(crate) const CLEANING_DIRT_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0042_6a4f);
const UI_FORMAT_DOUBLE_ARG: FunctionDef<unsafe extern "cdecl" fn(*mut u32, u32, u32, u32) -> *const u32> =
    FunctionDef::new(0x0060_69e8);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTKeeper*`, or `0` if `unit` fails `isCastClass(CAST_ZTKeeper)`.
    pub const TYPED_UNIT: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_HEAL_COST_MULT: u32 = 0x0023_503c;
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_GLOBAL_BFUIMGR: u32 = 0x0023_8de0;
const RVA_HEAL_MORPH_EASTER_EGG: u32 = 0x0024_e83a;

/// Entity / unit / animal / keeper / tile / habitat field offsets.
const ENTITY_BS_NAME_54: u32 = 0x54;
const ENTITY_NAME_108: u32 = 0x108;
const ENTITY_ID_124: u32 = 0x124;
const ENTITY_TYPE_128: u32 = 0x128;
const ENTITY_TYPE_SUBTYPE_STR_A4: u32 = 0xa4;
const ANIMAL_TYPE_CAN_MORPH_404: u32 = 0x404;
const ANIMAL_TYPE_HAS_SICK_BS_44D: u32 = 0x44d;
const ANIMAL_HEAL_LOCK_20D: u32 = 0x20d;
const ANIMAL_IS_EGG_395: u32 = 0x395;
const KEEPER_GOAL_TILE_234: u32 = 0x234;
const TILE_DIRT_ENTITY_10: u32 = 0x10;
const HABITAT_DIRTY_FLAG_31: u32 = 0x31;
const HABITAT_CURRENT_UPKEEP_108: u32 = 0x108;
const HABITAT_TOTAL_UPKEEP_110: u32 = 0x110;
const GAMEMGR_ZOO_STATUS_10: u32 = 0x10;

/// Virtual table slot offsets.
const WORLDMGR_FIND_TYPES_14: u32 = 0x14;
const WORLDMGR_GET_ENTITY_24: u32 = 0x24;
const ENTITY_TYPE_IS_CAST_CLASS_1C: u32 = 0x1c;
const ENTITY_TYPE_GET_ID_20: u32 = 0x20;
const ANIMAL_TYPE_GET_HEAL_BASE_COST_BC: u32 = 0xbc;
const ENTITY_MORPH_7C: u32 = 0x7c;
const ENTITY_SET_IS_REMOVED_A8: u32 = 0xa8;
const ENTITY_SET_VISIBLE_CC: u32 = 0xcc;
const UNIT_STOP_OR_FACE_198: u32 = 0x198;
const UNIT_GET_HABITAT_24C: u32 = 0x24c;
const KEEPER_SET_GOAL_TILE_2D8: u32 = 0x2d8;
const KEEPER_IS_DIRT_PILE_324: u32 = 0x324;

/// Message id for `"<keeper> cannot reach <entity>"`.
const MSG_CANNOT_REACH: u32 = 0x2afc;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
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

fn keeper_set_goal_tile(keeper: u32, tile: u32, flag: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(keeper, KEEPER_SET_GOAL_TILE_2D8) };
    unsafe { f(keeper, tile, flag) };
}

fn animal_type_has_sick_bs(animal: u32) -> bool {
    let entity_type = get_from_memory::<u32>(animal + ENTITY_TYPE_128);
    if entity_type != 0 && type_casts_to(entity_type, RVA_TAG_ZTANIMAL) {
        get_from_memory::<u8>(entity_type + ANIMAL_TYPE_HAS_SICK_BS_44D) != 0
    } else {
        // Vanilla dereferences `*(0x44d)` when the cast fails; guard defensively.
        false
    }
}

fn display_cannot_reach_message(keeper: u32, target: u32) {
    let msg = VanillaString::rvo_target();
    let keeper_name = get_from_memory::<u32>(keeper + ENTITY_NAME_108);
    let target_name = get_from_memory::<u32>(target + ENTITY_NAME_108);
    unsafe {
        UI_FORMAT_DOUBLE_ARG.hooked()(msg.as_ptr() as *mut u32, MSG_CANNOT_REACH, keeper_name, target_name);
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

fn find_dirt_on_goal_tile(goal: &BFGoal, keeper: u32) -> u32 {
    let tile = goal.virtual_get_goal_tile();
    if tile == 0 {
        return 0;
    }
    let ent = get_from_memory::<u32>(tile + TILE_DIRT_ENTITY_10);
    if ent == 0 {
        return 0;
    }
    let is_dirt = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(keeper, KEEPER_IS_DIRT_PILE_324) };
    if low_byte_bool(unsafe { is_dirt(keeper, ent) }) {
        ent
    } else {
        0
    }
}

// ============================================================================
// ZTGoalHealAnimal (sub-goal id 3, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalHealAnimal` instance.
#[derive(Clone, Copy, Debug)]
pub struct HealAnimalGoal(pub u32);

impl HealAnimalGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalHealAnimal::ZTGoalHealAnimal(unit, id)` (`0x0047045a`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(HEAL_ANIMAL_VTABLE_RVA, unit, goal_id);
        let keeper = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTKEEPER) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, keeper);
        this
    }

    /// `ZTGoalHealAnimal::~ZTGoalHealAnimal(flags)` (`0x0047018c`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalHealAnimal::checkDone()` (`0x00438481`).
    pub fn check_done(self) {
        if self.as_bf_goal().virtual_reached_target() {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalHealAnimal::complete()` (`0x00470010`).
    pub fn complete(self) {
        let tile = get_from_memory::<u32>(self.keeper() + KEEPER_GOAL_TILE_234);
        let target_id = self.as_bf_goal().virtual_get_goal_id();
        self.as_bf_goal().virtual_reset_sub_target(HEALING_ANIMAL_GOAL_TYPE, target_id, tile);
    }

    /// `ZTGoalHealAnimal::decide()` (`0x00508b3c`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let keeper = self.keeper();
        let habitat = unit_get_habitat(keeper);
        let animal = unsafe { ZTHABITAT_GET_NEAREST_SICK_ANIMAL.hooked()(habitat as *const u32, keeper as i32, 0) } as u32;
        if animal == 0 {
            keeper_set_goal_tile(keeper, 0, 1);
            self.as_bf_goal().virtual_clear();
            return;
        }
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(animal as *const u32) } as u32;
        if tile == 0 {
            keeper_set_goal_tile(keeper, 0, 1);
            self.as_bf_goal().virtual_clear();
            return;
        }

        let mut grid_pos = [0i32; 3];
        let grid_pos_ptr = unsafe { BFENTITY_GET_GRID_POS.hooked()(animal as *const u32, grid_pos.as_mut_ptr()) };
        let path_pos = [
            get_from_memory::<i32>(grid_pos_ptr as u32),
            get_from_memory::<i32>(grid_pos_ptr as u32 + 4),
            get_from_memory::<i32>(grid_pos_ptr as u32 + 8),
        ];

        if unsafe { BFUNIT_GET_PATH_POS.hooked()(keeper as *const u32, path_pos.as_ptr(), 0) } {
            let moved = unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(keeper as *const u32, 0) };
            let animal_id = get_from_memory::<u32>(animal + ENTITY_ID_124);
            self.as_bf_goal().virtual_set_goal_id(animal_id);
            // Vanilla builds and discards the stripped debug string "Going to heal animal".
            keeper_set_goal_tile(keeper, tile, 1);

            if !animal_type_has_sick_bs(animal) {
                let stop = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32)>(animal, UNIT_STOP_OR_FACE_198) };
                unsafe { stop(animal, 1, 0, 1) };
                save_to_memory::<u8>(animal + ANIMAL_HEAL_LOCK_20D, 1);
            } else {
                let bs = vanilla_string::object_bytes(animal + ENTITY_BS_NAME_54);
                if bs.as_slice() != b"bSick" {
                    let words = VanillaString::new("bSick").release();
                    let _ = unsafe {
                        BFENTITY_SET_BS.hooked()(
                            animal as *const u32,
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

            if moved {
                return;
            }
        }

        // Vanilla builds and passes the stripped debug string "Couldn't reach animal to heal" to ::nullsub.
        let animal_id = get_from_memory::<u32>(animal + ENTITY_ID_124);
        let _ = unsafe { ZTSTAFF_PUSH_UNREACHABLE_TARGET.hooked()(keeper as *const u32, animal_id) };
        keeper_set_goal_tile(keeper, 0, 1);
        self.as_bf_goal().virtual_clear();
        display_cannot_reach_message(keeper, animal);
    }
}

// ============================================================================
// ZTGoalHealingAnimal (sub-goal id 4, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalHealingAnimal` instance.
#[derive(Clone, Copy, Debug)]
pub struct HealingAnimalGoal(pub u32);

impl HealingAnimalGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalHealingAnimal::ZTGoalHealingAnimal(unit, id)` (`0x00470121`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(HEALING_ANIMAL_VTABLE_RVA, unit, goal_id);
        let keeper = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTKEEPER) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, keeper);
        this
    }

    /// `ZTGoalHealingAnimal::~ZTGoalHealingAnimal(flags)` (`0x00508b86`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalHealingAnimal::getType()` (`0x0047000a`).
    pub fn get_type(self) -> i32 {
        HEALING_ANIMAL_GOAL_TYPE
    }

    /// `ZTGoalHealingAnimal::init()` (`0x0047002e`).
    pub fn init(self) -> bool {
        let target = self.as_bf_goal().virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            keeper_set_goal_tile(self.keeper(), 0, 1);
            return false;
        }
        // Vanilla builds and discards the stripped debug string "Healing Animal".
        let keeper = self.keeper();
        unsafe { BFUNIT_FACE_TOWARD_ENTITY.hooked()(keeper as *const u32, target as i32) };

        let bs_name = if get_from_memory::<u8>(target + ANIMAL_IS_EGG_395) != 0 {
            "bHealEgg"
        } else {
            "bHeal"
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

    /// `ZTGoalHealingAnimal::checkDone()` (`0x0046ff99`).
    pub fn check_done(self) {
        let target = self.as_bf_goal().virtual_get_target_entity();
        if target == 0 || !entity_casts_to(target, RVA_TAG_ZTANIMAL) {
            self.as_bf_goal().virtual_clear();
            return;
        }
        let expected: &[u8] = if get_from_memory::<u8>(target + ANIMAL_IS_EGG_395) != 0 {
            b"bHealEgg"
        } else {
            b"bHeal"
        };
        let bs = vanilla_string::object_bytes(self.keeper() + ENTITY_BS_NAME_54);
        if bs.as_slice() != expected {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalHealingAnimal::complete()` (`0x00470261`).
    pub fn complete(self) {
        let world_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let target_id = self.as_bf_goal().virtual_get_goal_id();
        let get_entity = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32, u8) -> u32>(world_mgr, WORLDMGR_GET_ENTITY_24) };
        let animal = unsafe { get_entity(world_mgr, target_id, 1) };

        let mut heal_cost: f32 = 0.0;
        if animal != 0 && entity_casts_to(animal, RVA_TAG_ZTANIMAL) {
            let animal_type = get_from_memory::<u32>(animal + ENTITY_TYPE_128);
            let get_cost = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> f32>(animal_type, ANIMAL_TYPE_GET_HEAL_BASE_COST_BC) };
            let base_cost = unsafe { get_cost(animal_type) };
            let mult = get_from_memory::<f32>(base() + RVA_HEAL_COST_MULT);
            heal_cost = ((base_cost as f64) * (mult as f64)) as f32;

            let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
            unsafe {
                ZOOSTATUS_HEAL_ANIMAL.hooked()((game_mgr + GAMEMGR_ZOO_STATUS_10) as *const u32, heal_cost);
                ZTGAMEMGR_SUBTRACT_CASH.hooked()(game_mgr as *const u32, heal_cost, false);
            }

            // Easter egg: when DAT_0064e83a is non-zero, 1-in-10 heals morph the animal into another animal type
            // of the same subtype that has byte[+0x404] != 0 and a different type id.
            if get_from_memory::<u8>(base() + RVA_HEAL_MORPH_EASTER_EGG) != 0 && (unsafe { MSVC_RAND.original()() } as i32) % 10 == 0 {
                let class_str = VanillaString::from_bytes(&vanilla_string::object_bytes(base() + RVA_TAG_ZTANIMAL));
                let subtype_str = VanillaString::from_bytes(&vanilla_string::object_bytes(animal_type + ENTITY_TYPE_SUBTYPE_STR_A4));
                let mut found: [u32; 3] = [0; 3];
                let world_mgr_now = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
                let find_types = unsafe {
                    virtual_method::<unsafe extern "thiscall" fn(u32, *mut [u32; 3], *const u32, *const u32, *const u32) -> *const [u32; 3]>(
                        world_mgr_now,
                        WORLDMGR_FIND_TYPES_14,
                    )
                };
                unsafe { find_types(world_mgr_now, &mut found, class_str.as_ptr(), std::ptr::null(), subtype_str.as_ptr()) };

                let get_id = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(animal_type, ENTITY_TYPE_GET_ID_20) };
                let cur_id = unsafe { get_id(animal_type) };

                let mut candidates: Vec<u32> = Vec::new();
                let mut cur = found[0];
                let end = found[1];
                while cur != end {
                    let cand = get_from_memory::<u32>(cur);
                    if cand != 0 && type_casts_to(cand, RVA_TAG_ZTANIMAL) && get_from_memory::<u8>(cand + ANIMAL_TYPE_CAN_MORPH_404) != 0 {
                        let cand_get_id = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(cand, ENTITY_TYPE_GET_ID_20) };
                        if unsafe { cand_get_id(cand) } != cur_id {
                            candidates.push(cand);
                        }
                    }
                    cur = cur.wrapping_add(4);
                }

                if !candidates.is_empty() {
                    let idx = ((unsafe { MSVC_RAND.original()() } as i32) % (candidates.len() as i32)) as usize;
                    let chosen = candidates[idx];
                    if chosen != 0 {
                        let morph = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u8)>(animal, ENTITY_MORPH_7C) };
                        unsafe { morph(animal, chosen, 0) };
                        let animal_hab = unit_get_habitat(animal);
                        if animal_hab != 0 {
                            save_to_memory::<u8>(animal_hab + HABITAT_DIRTY_FLAG_31, 1);
                        }
                    }
                }

                if found[0] != 0 {
                    let cap_elems = (found[2].wrapping_sub(found[0]) as i32) >> 2;
                    unsafe { POOL_DEALLOCATE_N_4.original()(found[0] as *const u32, cap_elems) };
                }
            }

            unsafe { ZTANIMAL_SET_MAX_HEALTH.hooked()(animal as *const c_void) };

            if !animal_type_has_sick_bs(animal) {
                save_to_memory::<u8>(animal + ANIMAL_HEAL_LOCK_20D, 0);
            } else {
                let words = VanillaString::new("bDoneSick").release();
                let _ = unsafe {
                    BFENTITY_SET_BS.hooked()(
                        animal as *const u32,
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

        let keeper = self.keeper();
        let habitat = unit_get_habitat(keeper);
        if habitat != 0 {
            let cur = get_from_memory::<f32>(habitat + HABITAT_CURRENT_UPKEEP_108);
            save_to_memory::<f32>(habitat + HABITAT_CURRENT_UPKEEP_108, cur + heal_cost);
            let tot = get_from_memory::<f32>(habitat + HABITAT_TOTAL_UPKEEP_110);
            save_to_memory::<f32>(habitat + HABITAT_TOTAL_UPKEEP_110, tot + heal_cost);
            unsafe { ZTHABITAT_SET_DIRTY_CHARACTERISTICS.hooked()(habitat as *const u32) };
            save_to_memory::<u8>(habitat + HABITAT_DIRTY_FLAG_31, 1);
        }

        keeper_set_goal_tile(keeper, 0, 1);
        self.as_bf_goal().virtual_clear();
    }
}

// ============================================================================
// ZTGoalCleanDirt (sub-goal id 5, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalCleanDirt` instance.
#[derive(Clone, Copy, Debug)]
pub struct CleanDirtGoal(pub u32);

impl CleanDirtGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalCleanDirt::ZTGoalCleanDirt(unit, id)` (`0x004a2963`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(CLEAN_DIRT_VTABLE_RVA, unit, goal_id);
        let keeper = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTKEEPER) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, keeper);
        this
    }

    /// `ZTGoalCleanDirt::~ZTGoalCleanDirt(flags)` (`0x00426a95`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalCleanDirt::getType()` (`0x00412623`).
    pub fn get_type(self) -> i32 {
        CLEAN_DIRT_GOAL_TYPE
    }

    /// `ZTGoalCleanDirt::checkDone()` (`0x00412603`).
    pub fn check_done(self) {
        let keeper_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.keeper() as *const u32) } as u32;
        if keeper_tile == self.as_bf_goal().virtual_get_goal_tile() {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalCleanDirt::complete()` (`0x00426adb`).
    pub fn complete(self) {
        let tile = get_from_memory::<u32>(self.keeper() + KEEPER_GOAL_TILE_234);
        self.as_bf_goal().virtual_reset_sub_target(CLEANING_DIRT_GOAL_TYPE, 0, tile);
    }

    /// `ZTGoalCleanDirt::decide()` (`0x00412629`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let keeper = self.keeper();
        let habitat = unit_get_habitat(keeper);
        let dirt = unsafe { ZTHABITAT_GET_NEAREST_DIRT_PILE.hooked()(habitat as *const u32, keeper as *const u32, false) } as u32;
        let dirt_tile = if dirt != 0 {
            unsafe { BFENTITY_GET_TILE.hooked()(dirt as *const u32) as u32 }
        } else {
            0
        };
        if dirt == 0 || dirt_tile == 0 {
            keeper_set_goal_tile(keeper, 0, 1);
            self.as_bf_goal().virtual_clear();
            return;
        }

        if unsafe { BFUNIT_GET_PATH_TILE.hooked()(keeper as *const u32, dirt_tile as *const u32, false) } {
            let moved = unsafe { BFUNIT_GO_TO_DEST_SUB.hooked()(keeper as *const u32, 0) };
            // Vanilla builds and discards the stripped debug string "Going to clean dirt".
            keeper_set_goal_tile(keeper, dirt_tile, 1);
            if moved {
                return;
            }
        }

        // Vanilla builds and passes the stripped debug string "Couldn't reach dirt to clean" to ::nullsub.
        let _ = unsafe { ZTSTAFF_ADD_INVALID_TILE.hooked()(keeper as *const u32, dirt_tile as *const u32) };
        keeper_set_goal_tile(keeper, 0, 1);
        self.as_bf_goal().virtual_clear();
        display_cannot_reach_message(keeper, dirt);
    }
}

// ============================================================================
// ZTGoalCleaningDirt (sub-goal id 6, BFSubGoal subclass)
// ============================================================================

/// Thin live-memory handle over a vanilla `ZTGoalCleaningDirt` instance.
#[derive(Clone, Copy, Debug)]
pub struct CleaningDirtGoal(pub u32);

impl CleaningDirtGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::TYPED_UNIT)
    }

    /// `ZTGoalCleaningDirt::ZTGoalCleaningDirt(unit, id)` (`0x0042f860`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.construct_subclass(CLEANING_DIRT_VTABLE_RVA, unit, goal_id);
        let keeper = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTKEEPER) { unit } else { 0 };
        save_to_memory::<u32>(this + goal_offsets::TYPED_UNIT, keeper);
        this
    }

    /// `ZTGoalCleaningDirt::~ZTGoalCleaningDirt(flags)` (`0x00426a4f`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalCleaningDirt::getType()` (`0x004269d8`).
    pub fn get_type(self) -> i32 {
        CLEANING_DIRT_GOAL_TYPE
    }

    /// `ZTGoalCleaningDirt::init()` (`0x0042f8cb`).
    pub fn init(self) -> bool {
        let keeper = self.keeper();
        let dirt = find_dirt_on_goal_tile(self.as_bf_goal(), keeper);
        if dirt == 0 {
            keeper_set_goal_tile(keeper, 0, 1);
            return false;
        }
        unsafe { BFUNIT_FACE_TOWARD_ENTITY.hooked()(keeper as *const u32, dirt as i32) };
        // Vanilla builds and discards the stripped debug string "Cleaning Dirt".
        let words = VanillaString::new("bClean").release();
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

    /// `ZTGoalCleaningDirt::checkDone()` (`0x004269de`).
    pub fn check_done(self) {
        let bs = vanilla_string::object_bytes(self.keeper() + ENTITY_BS_NAME_54);
        if bs.as_slice() != b"bClean" {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalCleaningDirt::complete()` (`0x004a2dc5`).
    pub fn complete(self) {
        let keeper = self.keeper();
        let dirt = find_dirt_on_goal_tile(self.as_bf_goal(), keeper);
        if dirt != 0 {
            let set_visible = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u8)>(dirt, ENTITY_SET_VISIBLE_CC) };
            unsafe { set_visible(dirt, 0) };
            let set_removed = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u8, u8)>(dirt, ENTITY_SET_IS_REMOVED_A8) };
            unsafe { set_removed(dirt, 1, 0) };
            let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
            unsafe { ZTGAMEMGR_REMOVED_ZOO_DOO.hooked()(game_mgr as *const u32, dirt as *const u32) };
        }
        let habitat = unit_get_habitat(keeper);
        if habitat != 0 {
            unsafe { ZTHABITAT_SET_DIRTY_CHARACTERISTICS.hooked()(habitat as *const u32) };
        }
        keeper_set_goal_tile(keeper, 0, 1);
        self.as_bf_goal().virtual_clear();
    }
}

// ============================================================================
// Detours
// ============================================================================

#[detour_mod]
mod heal_animal_detours {
    use super::*;

    #[detour(HEAL_ANIMAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        HealAnimalGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(HEAL_ANIMAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        HealAnimalGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(HEAL_ANIMAL_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        HealAnimalGoal(this as u32).check_done()
    }

    #[detour(HEAL_ANIMAL_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        HealAnimalGoal(this as u32).complete()
    }

    #[detour(HEAL_ANIMAL_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        HealAnimalGoal(this as u32).decide()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { HEAL_ANIMAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { HEAL_ANIMAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { HEAL_ANIMAL_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { HEAL_ANIMAL_COMPLETE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { HEAL_ANIMAL_DECIDE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod healing_animal_detours {
    use super::*;

    #[detour(HEALING_ANIMAL_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        HealingAnimalGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(HEALING_ANIMAL_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        HealingAnimalGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(HEALING_ANIMAL_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        HealingAnimalGoal(this as u32).get_type()
    }

    #[detour(HEALING_ANIMAL_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        HealingAnimalGoal(this as u32).init()
    }

    #[detour(HEALING_ANIMAL_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        HealingAnimalGoal(this as u32).check_done()
    }

    #[detour(HEALING_ANIMAL_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        HealingAnimalGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { HEALING_ANIMAL_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { HEALING_ANIMAL_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { HEALING_ANIMAL_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_init(this: u32) -> bool {
        unsafe { HEALING_ANIMAL_INIT_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { HEALING_ANIMAL_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { HEALING_ANIMAL_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod clean_dirt_detours {
    use super::*;

    #[detour(CLEAN_DIRT_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        CleanDirtGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(CLEAN_DIRT_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        CleanDirtGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(CLEAN_DIRT_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        CleanDirtGoal(this as u32).get_type()
    }

    #[detour(CLEAN_DIRT_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        CleanDirtGoal(this as u32).check_done()
    }

    #[detour(CLEAN_DIRT_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        CleanDirtGoal(this as u32).complete()
    }

    #[detour(CLEAN_DIRT_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        CleanDirtGoal(this as u32).decide()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { CLEAN_DIRT_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { CLEAN_DIRT_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { CLEAN_DIRT_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { CLEAN_DIRT_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { CLEAN_DIRT_COMPLETE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_decide(this: u32) {
        unsafe { CLEAN_DIRT_DECIDE_DETOUR.call(this as *const u32) }
    }
}

#[detour_mod]
mod cleaning_dirt_detours {
    use super::*;

    #[detour(CLEANING_DIRT_CONSTRUCTOR)]
    unsafe extern "thiscall" fn construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        CleaningDirtGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(CLEANING_DIRT_DESTRUCTOR)]
    unsafe extern "thiscall" fn destruct(this: *const u32, flags: u8) -> *const u32 {
        CleaningDirtGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(CLEANING_DIRT_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(this: *const u32) -> i32 {
        CleaningDirtGoal(this as u32).get_type()
    }

    #[detour(CLEANING_DIRT_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        CleaningDirtGoal(this as u32).init()
    }

    #[detour(CLEANING_DIRT_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        CleaningDirtGoal(this as u32).check_done()
    }

    #[detour(CLEANING_DIRT_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        CleaningDirtGoal(this as u32).complete()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { CLEANING_DIRT_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_destruct(this: u32, flags: u8) -> u32 {
        unsafe { CLEANING_DIRT_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_get_type(this: u32) -> i32 {
        unsafe { CLEANING_DIRT_GET_TYPE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_init(this: u32) -> bool {
        unsafe { CLEANING_DIRT_INIT_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_check_done(this: u32) {
        unsafe { CLEANING_DIRT_CHECK_DONE_DETOUR.call(this as *const u32) }
    }
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) unsafe fn real_complete(this: u32) {
        unsafe { CLEANING_DIRT_COMPLETE_DETOUR.call(this as *const u32) }
    }
}

pub fn init() {
    if let Err(e) = unsafe { heal_animal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalHealAnimal detours: {e:?}");
    }
    if let Err(e) = unsafe { healing_animal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalHealingAnimal detours: {e:?}");
    }
    if let Err(e) = unsafe { clean_dirt_detours::init_detours() } {
        error!("Failed to initialise ZTGoalCleanDirt detours: {e:?}");
    }
    if let Err(e) = unsafe { cleaning_dirt_detours::init_detours() } {
        error!("Failed to initialise ZTGoalCleaningDirt detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = heal_animal_detours::status();
        out.extend(healing_animal_detours::status());
        out.extend(clean_dirt_detours::status());
        out.extend(cleaning_dirt_detours::status());
        out
    }

    pub(crate) unsafe fn real_heal_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { heal_animal_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_heal_destruct(this: u32, flags: u8) -> u32 {
        unsafe { heal_animal_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_heal_check_done(this: u32) {
        unsafe { heal_animal_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_heal_complete(this: u32) {
        unsafe { heal_animal_detours::real_complete(this) }
    }
    pub(crate) unsafe fn real_heal_decide(this: u32) {
        unsafe { heal_animal_detours::real_decide(this) }
    }

    pub(crate) unsafe fn real_healing_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { healing_animal_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_healing_destruct(this: u32, flags: u8) -> u32 {
        unsafe { healing_animal_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_healing_get_type(this: u32) -> i32 {
        unsafe { healing_animal_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_healing_init(this: u32) -> bool {
        unsafe { healing_animal_detours::real_init(this) }
    }
    pub(crate) unsafe fn real_healing_check_done(this: u32) {
        unsafe { healing_animal_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_healing_complete(this: u32) {
        unsafe { healing_animal_detours::real_complete(this) }
    }

    pub(crate) unsafe fn real_clean_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { clean_dirt_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_clean_destruct(this: u32, flags: u8) -> u32 {
        unsafe { clean_dirt_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_clean_get_type(this: u32) -> i32 {
        unsafe { clean_dirt_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_clean_check_done(this: u32) {
        unsafe { clean_dirt_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_clean_complete(this: u32) {
        unsafe { clean_dirt_detours::real_complete(this) }
    }
    pub(crate) unsafe fn real_clean_decide(this: u32) {
        unsafe { clean_dirt_detours::real_decide(this) }
    }

    pub(crate) unsafe fn real_cleaning_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        unsafe { cleaning_dirt_detours::real_construct(this, unit, goal_id) }
    }
    pub(crate) unsafe fn real_cleaning_destruct(this: u32, flags: u8) -> u32 {
        unsafe { cleaning_dirt_detours::real_destruct(this, flags) }
    }
    pub(crate) unsafe fn real_cleaning_get_type(this: u32) -> i32 {
        unsafe { cleaning_dirt_detours::real_get_type(this) }
    }
    pub(crate) unsafe fn real_cleaning_init(this: u32) -> bool {
        unsafe { cleaning_dirt_detours::real_init(this) }
    }
    pub(crate) unsafe fn real_cleaning_check_done(this: u32) {
        unsafe { cleaning_dirt_detours::real_check_done(this) }
    }
    pub(crate) unsafe fn real_cleaning_complete(this: u32) {
        unsafe { cleaning_dirt_detours::real_complete(this) }
    }
}
