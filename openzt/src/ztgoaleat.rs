//! `ZTGoalEat`, `ZTGoalEatStanding`, `ZTGoalEatingStanding`, and `ZTGoalDrinkWater`: the eating and drinking main
//! goals (`0x6b`, `0x6c`, `0x6d`, `0x7a`), `BFGoal` subclasses built by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place.
//! - `ZTGoalEat`: `0x1c` bytes (`BFGoal` + `guest` at `+0x14` + `found_satisfier` byte at `+0x18`).
//! - `ZTGoalEatStanding`: `0x18` bytes (`BFGoal` + `guest` at `+0x14`).
//! - `ZTGoalEatingStanding`: `0x18` bytes (`BFGoal` + `guest` at `+0x14`).
//! - `ZTGoalDrinkWater`: `0x18` bytes (`BFGoal` + `animal` at `+0x14`).

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfaimgr::F_RANDOM_WALK as BFAIMGR_F_RANDOM_WALK,
        bfentity::{
            GET_TILE as BFENTITY_GET_TILE, SET_BS as BFENTITY_SET_BS, SET_QUEUED_CALL as BFENTITY_SET_QUEUED_CALL,
        },
        bfunit::{GO_TO_DEST_0 as BFUNIT_GO_TO_DEST_NAMED, GO_TO_DEST_1 as BFUNIT_GO_TO_DEST_MOVING},
        ztanimal::GET_FEEDING_PATH as ZTANIMAL_GET_FEEDING_PATH,
        ztgoaldrinkwater::{
            CHECK_DONE as DRINK_WATER_CHECK_DONE, COMPLETE as DRINK_WATER_COMPLETE,
            CONSTRUCTOR as DRINK_WATER_CONSTRUCTOR, DECIDE as DRINK_WATER_DECIDE, GET_TYPE as DRINK_WATER_GET_TYPE,
        },
        ztgoaleat::{
            CHECK_DONE as EAT_CHECK_DONE, COMPLETE as EAT_COMPLETE, CONSTRUCTOR as EAT_CONSTRUCTOR,
            GET_TYPE as EAT_GET_TYPE, INIT as EAT_INIT,
        },
        ztgoaleatingstanding::{
            CHECK_DONE as EATING_STANDING_CHECK_DONE, COMPLETE as EATING_STANDING_COMPLETE,
            CONSTRUCTOR as EATING_STANDING_CONSTRUCTOR, GET_TYPE as EATING_STANDING_GET_TYPE,
            INIT as EATING_STANDING_INIT,
        },
        ztgoaleatstanding::{
            COMPLETE as EAT_STANDING_COMPLETE, CONSTRUCTOR as EAT_STANDING_CONSTRUCTOR,
            DECIDE as EAT_STANDING_DECIDE, GET_TYPE as EAT_STANDING_GET_TYPE,
        },
        ztguest::{CONSUME_ITEM as ZTGUEST_CONSUME_ITEM, GET_ITEM as ZTGUEST_GET_ITEM},
        zthabitat::GET_NEAREST_CLEAR_WATER_TILE as ZTHABITAT_GET_NEAREST_CLEAR_WATER_TILE,
        ztitem::GET_ITEM_BY_ID as ZTITEM_GET_ITEM_BY_ID,
        ztunit::{
            FIND_NEAREST_SATISFIER as ZTUNIT_FIND_NEAREST_SATISFIER,
            UPDATE_BUILDING_TILES as ZTUNIT_UPDATE_BUILDING_TILES,
        },
        ztworldmgr::GET_NEED_INDEX as ZTWORLDMGR_GET_NEED_INDEX,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::new_owned_name,
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, VanillaString},
    ztaimgr::target_list::{TargetList, VanillaPool},
};

/// `ZTGoalEat` is `0x1c` bytes; the other three eating/drinking goals are `0x18` bytes.
pub const EAT_GOAL_SIZE: u32 = 0x1c;
pub const EAT_STANDING_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;
pub const EATING_STANDING_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;
pub const DRINK_WATER_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Local `FunctionDef` overrides for the four scalar-deleting destructors whose return type was mistyped as `()` in
/// `generated.rs` (their tail helpers return `this` in `EAX`). Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const EAT_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0059_d3ac);
const EAT_STANDING_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0052_d967);
const EATING_STANDING_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0052_da06);
const DRINK_WATER_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0042_66a6);

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTGuest*` (`Eat`, `EatStanding`, `EatingStanding`) or `ZTAnimal*` (`DrinkWater`), or `0`.
    pub const SUBJECT: u32 = 0x14;
    /// `ZTGoalEat` only: whether a valid satisfier building was found (`bool`/`u8`).
    pub const EAT_FOUND: u32 = 0x18;
}

/// The four eating/drinking main goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EatGoalClass {
    Eat,
    EatStanding,
    EatingStanding,
    DrinkWater,
}

impl EatGoalClass {
    pub const ALL: [EatGoalClass; 4] = [
        EatGoalClass::Eat,
        EatGoalClass::EatStanding,
        EatGoalClass::EatingStanding,
        EatGoalClass::DrinkWater,
    ];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            EatGoalClass::Eat => 0x0023_365c,
            EatGoalClass::EatStanding => 0x0023_3edc,
            EatGoalClass::EatingStanding => 0x0023_3e54,
            EatGoalClass::DrinkWater => 0x0023_36e4,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            EatGoalClass::Eat => 0x6b,
            EatGoalClass::EatStanding => 0x6c,
            EatGoalClass::EatingStanding => 0x6d,
            EatGoalClass::DrinkWater => 0x7a,
        }
    }

    pub const fn size(self) -> u32 {
        match self {
            EatGoalClass::Eat => EAT_GOAL_SIZE,
            EatGoalClass::EatStanding => EAT_STANDING_GOAL_SIZE,
            EatGoalClass::EatingStanding => EATING_STANDING_GOAL_SIZE,
            EatGoalClass::DrinkWater => DRINK_WATER_GOAL_SIZE,
        }
    }

    const fn cast_tag_rva(self) -> u32 {
        match self {
            EatGoalClass::Eat | EatGoalClass::EatStanding | EatGoalClass::EatingStanding => RVA_TAG_ZTGUEST,
            EatGoalClass::DrinkWater => RVA_TAG_ZTANIMAL,
        }
    }
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_EAT_SEARCH_DIST: u32 = 0x0023_90d8;
const RVA_NEED_EAT_STRING: u32 = 0x0023_b178;
const RVA_ITEM_FOOD_STRING: u32 = 0x0024_ebd8;

/// Entity / tile / unit / guest / animal field offsets.
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_QUEUED_BS_NAME: u32 = 0xdc;
const ENTITY_X_COORD: u32 = 0x114;
const ENTITY_Y_COORD: u32 = 0x118;
const ENTITY_Z_COORD: u32 = 0x11c;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const TILE_GRID_POS: u32 = 0x34;
const TILE_WATER_FLAGS: u32 = 0x83;
const UNIT_BUILDING_SUB_POS: u32 = 0x214;
const UNIT_NEED_INDEX: u32 = 0x24e;
const GUEST_FIELD_2AC: u32 = 0x2ac;
const GUEST_TYPE_FIELD_2AC: u32 = 0x2ac;
const GUEST_FLAG_33E: u32 = 0x33e;
const GUEST_FLAG_33F: u32 = 0x33f;
const ANIMAL_STATE_380: u32 = 0x380;
const ANIMAL_DRINK_TILE_38C: u32 = 0x38c;
const ANIMAL_FLAG_3A1: u32 = 0x3a1;
const ANIMAL_FLAG_3A2: u32 = 0x3a2;
const ANIMAL_FLAG_3A3: u32 = 0x3a3;

/// Vtable slot offsets on `BFEntityType`, `BFUnit`/`ZTUnit`, `ZTGuest`, and `ZTAnimal`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const UNIT_SLOT_CLEAR_GOAL: u32 = 0x174;
const UNIT_SLOT_STOP_OR_RESET_198: u32 = 0x198;
const ANIMAL_SLOT_GET_HABITAT: u32 = 0x24c;
const ANIMAL_SLOT_CHECK_2C8: u32 = 0x2c8;
const GUEST_SLOT_SET_TARGET_BUILDING_TILE: u32 = 0x2e4;

/// Goal IDs transitioned to by `complete`.
const GOAL_BUILDING: i32 = 0x66;
const GOAL_EATING_STANDING: i32 = 0x6d;

/// Behavior-set names used by these goals.
const BS_EAT: &[u8] = b"bEat";
const BS_EAT_STANDING: &[u8] = b"bEatStanding";
const BS_FIND_OTHER_FOOD: &[u8] = b"bFindOtherFood";

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    type_casts_to(entity_type, tag_rva)
}

fn call_slot_0(obj: u32, slot: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(obj, slot) };
    unsafe { f(obj) }
}

fn call_slot_1(obj: u32, slot: u32, a: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(obj, slot) };
    unsafe { f(obj, a) }
}

fn call_slot_3(obj: u32, slot: u32, a: u32, b: u32, c: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32) -> u32>(obj, slot) };
    unsafe { f(obj, a, b, c) }
}

/// Handle over a live eating/drinking goal object in vanilla memory.
#[derive(Clone, Copy, Debug)]
pub struct EatGoal(pub u32);

impl EatGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn subject(self) -> u32 {
        get_from_memory(self.0 + goal_offsets::SUBJECT)
    }

    fn construct(self, class: EatGoalClass, unit: u32, id: i32) {
        self.as_goal().construct_subclass(class.vtable_rva(), unit, id);
        let stored_unit: u32 = get_from_memory(self.0 + goal_offsets::UNIT);
        let subject = if stored_unit != 0 && entity_casts_to(stored_unit, class.cast_tag_rva()) {
            stored_unit
        } else {
            0
        };
        save_to_memory(self.0 + goal_offsets::SUBJECT, subject);
    }

    // ---- ZTGoalEat (0x6b) -------------------------------------------------------------------------------------------

    pub fn eat_init(self) -> bool {
        save_to_memory(self.0 + goal_offsets::EAT_FOUND, 0u8);
        true
    }

    pub fn eat_check_done(self) {
        let guest = self.subject();
        let et: u32 = get_from_memory(guest + ENTITY_TYPE);
        if et != 0 {
            let _ = type_casts_to(et, RVA_TAG_ZTGUEST);
        }

        let mut found_entity: u32 = 0;
        let max_dist: i32 = get_from_memory(base() + RVA_EAT_SEARCH_DIST);
        let need_str = base() + RVA_NEED_EAT_STRING;
        let guest_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.subject() as *const u32) };
        let found = unsafe {
            ZTUNIT_FIND_NEAREST_SATISFIER.hooked()(
                self.subject() as *const u32,
                guest_tile,
                need_str as *const i32,
                &mut found_entity as *mut u32,
                max_dist,
                -1,
            )
        };
        save_to_memory(self.0 + goal_offsets::EAT_FOUND, found as u8);

        if found && found_entity != 0 {
            let target_tile = unsafe { BFENTITY_GET_TILE.hooked()(found_entity as *const u32) };
            call_slot_1(self.subject(), GUEST_SLOT_SET_TARGET_BUILDING_TILE, target_tile as u32);

            let z: i32 = get_from_memory(found_entity + ENTITY_Z_COORD);
            let sub_z = if z < 0 {
                z.wrapping_rem(16).wrapping_add(16)
            } else {
                z.wrapping_rem(16)
            };
            let x: i32 = get_from_memory(found_entity + ENTITY_X_COORD);
            let sub_x = x.wrapping_rem(64);
            let y: i32 = get_from_memory(found_entity + ENTITY_Y_COORD);
            let sub_y = y.wrapping_rem(64);

            let guest = self.subject();
            save_to_memory(guest + UNIT_BUILDING_SUB_POS, sub_x);
            save_to_memory(guest + UNIT_BUILDING_SUB_POS + 4, sub_y);
            save_to_memory(guest + UNIT_BUILDING_SUB_POS + 8, sub_z);

            let updated = unsafe { ZTUNIT_UPDATE_BUILDING_TILES.hooked()(self.subject() as *const u32, false) };
            if updated {
                let need_idx = unsafe { ZTWORLDMGR_GET_NEED_INDEX.hooked()(need_str as *const i8) };
                if need_idx != -1 {
                    save_to_memory(self.subject() + UNIT_NEED_INDEX, need_idx as u8);
                    self.as_goal().virtual_set_done(true);
                    return;
                }
            } else {
                save_to_memory(self.0 + goal_offsets::EAT_FOUND, 0u8);
            }
        }
        self.as_goal().virtual_set_done(true);
    }

    pub fn eat_complete(self) {
        if get_from_memory::<u8>(self.0 + goal_offsets::EAT_FOUND) != 0 {
            let entity_id: i32 = get_from_memory(self.subject() + ENTITY_ID);
            self.as_goal().virtual_reset(GOAL_BUILDING, entity_id, 0);
            return;
        }
        call_slot_0(self.subject(), UNIT_SLOT_CLEAR_GOAL);
        let need_idx = unsafe { ZTWORLDMGR_GET_NEED_INDEX.hooked()((base() + RVA_NEED_EAT_STRING) as *const i8) };
        if need_idx != -1 {
            save_to_memory(self.subject() + UNIT_NEED_INDEX, need_idx as u8);
        }
        save_to_memory(self.subject() + GUEST_FLAG_33F, 1u8);
    }

    // ---- ZTGoalEatStanding (0x6c) -----------------------------------------------------------------------------------

    pub fn eat_standing_decide(self) {
        if self.as_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let ai_mgr: u32 = get_from_memory(base() + RVA_GLOBAL_ZTAIMGR);
        let guest = self.subject();
        unsafe { TargetList::of_unit(guest).clear(&mut VanillaPool) };
        let ok = low_byte_bool(unsafe {
            BFAIMGR_F_RANDOM_WALK.hooked()(ai_mgr as *const u32, self.subject() as *const i32)
        });
        if ok {
            unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(self.subject() as *const u32, false, 1) };
        }
    }

    pub fn eat_standing_complete(self) {
        self.as_goal().virtual_reset(GOAL_EATING_STANDING, 0, 0);
    }

    // ---- ZTGoalEatingStanding (0x6d) --------------------------------------------------------------------------------

    pub fn eating_standing_init(self) -> bool {
        let item_id =
            unsafe { ZTGUEST_GET_ITEM.hooked()(self.subject() as *const u32, (base() + RVA_ITEM_FOOD_STRING) as *const i8) }
                as i32;
        if item_id <= 0 {
            call_slot_0(self.subject(), UNIT_SLOT_CLEAR_GOAL);
            return false;
        }
        let item = unsafe { ZTITEM_GET_ITEM_BY_ID.hooked()(item_id) } as u32;
        if item == 0 {
            return false;
        }
        unsafe { ZTGUEST_CONSUME_ITEM.hooked()(self.subject() as *const u32, item as *const u32) };

        let guest = self.subject();
        let et: u32 = get_from_memory(guest + ENTITY_TYPE);
        let guest_type = if et != 0 && type_casts_to(et, RVA_TAG_ZTGUEST) { et } else { 0 };
        if guest_type != 0 {
            let delta: i32 = get_from_memory(guest_type + GUEST_TYPE_FIELD_2AC);
            let cur: i32 = get_from_memory(guest + GUEST_FIELD_2AC);
            save_to_memory(guest + GUEST_FIELD_2AC, cur.wrapping_add(delta));
        }

        let owned = unsafe { new_owned_name(BS_EAT_STANDING) };
        unsafe {
            BFENTITY_SET_BS.hooked()(
                self.subject() as *const u32,
                owned.begin as *const u32,
                owned.end as *const u32,
                owned.capacity as *const u32,
                0,
                1,
                1,
            )
        }
    }

    pub fn eating_standing_check_done(self) {
        let bs = vanilla_string::object_bytes(self.subject() + ENTITY_BS_NAME);
        if bs.as_slice() != BS_EAT_STANDING {
            self.as_goal().virtual_set_done(true);
        }
    }

    pub fn eating_standing_complete(self) {
        call_slot_0(self.subject(), UNIT_SLOT_CLEAR_GOAL);
        save_to_memory(self.subject() + GUEST_FLAG_33E, 1u8);
    }

    // ---- ZTGoalDrinkWater (0x7a) ------------------------------------------------------------------------------------

    pub fn drink_water_check_done(self) {
        let goal_tile = self.as_goal().virtual_get_goal_tile();
        let animal_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.subject() as *const u32) } as u32;
        if animal_tile == goal_tile {
            self.as_goal().virtual_set_done(true);
            // Skips vanilla's stripped debug string `"Got to water"`.
            call_slot_3(self.subject(), UNIT_SLOT_STOP_OR_RESET_198, 0, 0, 1);
        }
    }

    pub fn drink_water_decide(self) {
        if self.as_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let habitat = call_slot_0(self.subject(), ANIMAL_SLOT_GET_HABITAT);
        if habitat == 0 {
            return;
        }
        let animal_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.subject() as *const u32) } as u32;
        let water_tile =
            unsafe { ZTHABITAT_GET_NEAREST_CLEAR_WATER_TILE.hooked()(habitat as *const u32, animal_tile as *const u32) }
                as u32;
        if water_tile != 0 {
            let got_path = low_byte_bool(unsafe {
                ZTANIMAL_GET_FEEDING_PATH.hooked()(
                    self.subject() as *const c_void,
                    (water_tile + TILE_GRID_POS) as *const i32,
                    0,
                )
            });
            if got_path {
                let bs_name = VanillaString::from_bytes(BS_FIND_OTHER_FOOD);
                let went = unsafe {
                    BFUNIT_GO_TO_DEST_NAMED.hooked()(self.subject() as *const u32, bs_name.as_ptr(), 0, 0)
                };
                if went {
                    let animal = self.subject();
                    save_to_memory(animal + ANIMAL_DRINK_TILE_38C, water_tile);
                    // Skips vanilla's stripped debug string `"Going to drink water"`.
                    save_to_memory(animal + ANIMAL_FLAG_3A1, 0u8);
                    return;
                }
            }
        }
        self.as_goal().virtual_clear();
        // Skips vanilla's stripped debug string `"Stopped Going to drink water"`.
        save_to_memory(self.subject() + ANIMAL_FLAG_3A1, 0u8);
    }

    pub fn drink_water_complete(self) {
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(self.subject() as *const u32) } as u32;
        let animal = self.subject();
        let flag_3a2: u8 = get_from_memory(animal + ANIMAL_FLAG_3A2);
        let flag_3a3: u8 = get_from_memory(animal + ANIMAL_FLAG_3A3);
        let tile_water_flags: u8 = get_from_memory(tile + TILE_WATER_FLAGS);

        if flag_3a2 == 0
            && flag_3a3 == 0
            && (tile_water_flags & 3) == 0
            && vanilla_string::object_bytes(animal + ENTITY_BS_NAME).as_slice() != BS_EAT
        {
            let owned = unsafe { new_owned_name(BS_EAT) };
            let set_ok = unsafe {
                BFENTITY_SET_BS.hooked()(
                    self.subject() as *const u32,
                    owned.begin as *const u32,
                    owned.end as *const u32,
                    owned.capacity as *const u32,
                    0,
                    1,
                    2,
                )
            };
            if !set_ok {
                call_slot_0(self.subject(), UNIT_SLOT_CLEAR_GOAL);
                return;
            }
            // Skips vanilla's stripped debug string `"Drinking Water"`.
            let animal = self.subject();
            save_to_memory(animal + ANIMAL_FLAG_3A2, 1u8);

            if vanilla_string::object_bytes(animal + ENTITY_QUEUED_BS_NAME).as_slice() == BS_EAT {
                return;
            }
            if get_from_memory::<i32>(animal + ANIMAL_STATE_380) == 1 {
                return;
            }
            let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(animal as *const u32) } as u32;
            if (get_from_memory::<u8>(cur_tile + TILE_WATER_FLAGS) & 3) != 0 {
                return;
            }
            if get_from_memory::<i32>(animal + ANIMAL_STATE_380) == 2 {
                return;
            }
            if call_slot_0(animal, ANIMAL_SLOT_CHECK_2C8) != 0 {
                return;
            }
            let owned_q = unsafe { new_owned_name(BS_EAT) };
            unsafe {
                BFENTITY_SET_QUEUED_CALL.hooked()(
                    self.subject() as *const u32,
                    owned_q.begin as *const u32,
                    owned_q.end as *const u32,
                    owned_q.capacity as *const u32,
                    0,
                    1,
                );
            }
            return;
        }

        let animal = self.subject();
        let flag_3a2: u8 = get_from_memory(animal + ANIMAL_FLAG_3A2);
        let mut stop = false;
        if flag_3a2 != 0 && vanilla_string::object_bytes(animal + ENTITY_BS_NAME).as_slice() != BS_EAT {
            stop = true;
        }
        if !stop && get_from_memory::<u8>(animal + ANIMAL_FLAG_3A3) == 0 && flag_3a2 != 0 {
            return;
        }
        // Skips vanilla's stripped debug string `"Stopped Drinking"`.
        call_slot_3(self.subject(), UNIT_SLOT_STOP_OR_RESET_198, 1, 0, 1);
    }
}

#[detour_mod]
mod eat_detours {
    use super::*;

    #[detour(EAT_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        EatGoal(this as u32).construct(EatGoalClass::Eat, unit as u32, id);
        this
    }

    #[detour(EAT_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        EatGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(EAT_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        EatGoalClass::Eat.goal_type()
    }

    #[detour(EAT_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        EatGoal(this as u32).eat_init()
    }

    #[detour(EAT_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        EatGoal(this as u32).eat_check_done();
    }

    #[detour(EAT_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        EatGoal(this as u32).eat_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalEat::ZTGoalEat", super::EAT_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalEat::~ZTGoalEat", super::EAT_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalEat::getType", super::EAT_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalEat::init", super::EAT_INIT_DETOUR.is_enabled()),
                ("ZTGoalEat::checkDone", super::EAT_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalEat::complete", super::EAT_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::EAT_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::EAT_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::EAT_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::EAT_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::EAT_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::EAT_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod eat_standing_detours {
    use super::*;

    #[detour(EAT_STANDING_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        EatGoal(this as u32).construct(EatGoalClass::EatStanding, unit as u32, id);
        this
    }

    #[detour(EAT_STANDING_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        EatGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(EAT_STANDING_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        EatGoalClass::EatStanding.goal_type()
    }

    #[detour(EAT_STANDING_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        EatGoal(this as u32).eat_standing_decide();
    }

    #[detour(EAT_STANDING_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        EatGoal(this as u32).eat_standing_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalEatStanding::ZTGoalEatStanding", super::EAT_STANDING_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalEatStanding::~ZTGoalEatStanding", super::EAT_STANDING_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalEatStanding::getType", super::EAT_STANDING_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalEatStanding::decide", super::EAT_STANDING_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalEatStanding::complete", super::EAT_STANDING_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::EAT_STANDING_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::EAT_STANDING_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::EAT_STANDING_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::EAT_STANDING_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::EAT_STANDING_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod eating_standing_detours {
    use super::*;

    #[detour(EATING_STANDING_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        EatGoal(this as u32).construct(EatGoalClass::EatingStanding, unit as u32, id);
        this
    }

    #[detour(EATING_STANDING_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        EatGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(EATING_STANDING_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        EatGoalClass::EatingStanding.goal_type()
    }

    #[detour(EATING_STANDING_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        EatGoal(this as u32).eating_standing_init()
    }

    #[detour(EATING_STANDING_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        EatGoal(this as u32).eating_standing_check_done();
    }

    #[detour(EATING_STANDING_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        EatGoal(this as u32).eating_standing_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                (
                    "ZTGoalEatingStanding::ZTGoalEatingStanding",
                    super::EATING_STANDING_CONSTRUCTOR_DETOUR.is_enabled(),
                ),
                (
                    "ZTGoalEatingStanding::~ZTGoalEatingStanding",
                    super::EATING_STANDING_DESTRUCTOR_DETOUR.is_enabled(),
                ),
                ("ZTGoalEatingStanding::getType", super::EATING_STANDING_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalEatingStanding::init", super::EATING_STANDING_INIT_DETOUR.is_enabled()),
                ("ZTGoalEatingStanding::checkDone", super::EATING_STANDING_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalEatingStanding::complete", super::EATING_STANDING_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe {
                super::EATING_STANDING_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32
            }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::EATING_STANDING_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::EATING_STANDING_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::EATING_STANDING_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::EATING_STANDING_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::EATING_STANDING_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod drink_water_detours {
    use super::*;

    #[detour(DRINK_WATER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        EatGoal(this as u32).construct(EatGoalClass::DrinkWater, unit as u32, id);
        this
    }

    #[detour(DRINK_WATER_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        EatGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(DRINK_WATER_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        EatGoalClass::DrinkWater.goal_type()
    }

    #[detour(DRINK_WATER_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        EatGoal(this as u32).drink_water_check_done();
    }

    #[detour(DRINK_WATER_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        EatGoal(this as u32).drink_water_decide();
    }

    #[detour(DRINK_WATER_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        EatGoal(this as u32).drink_water_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalDrinkWater::ZTGoalDrinkWater", super::DRINK_WATER_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalDrinkWater::~ZTGoalDrinkWater", super::DRINK_WATER_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalDrinkWater::getType", super::DRINK_WATER_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalDrinkWater::checkDone", super::DRINK_WATER_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalDrinkWater::decide", super::DRINK_WATER_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalDrinkWater::complete", super::DRINK_WATER_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::DRINK_WATER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::DRINK_WATER_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::DRINK_WATER_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::DRINK_WATER_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::DRINK_WATER_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::DRINK_WATER_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { eat_detours::init_detours() } {
        error!("Failed to initialise ZTGoalEat detours: {e:?}");
    }
    if let Err(e) = unsafe { eat_standing_detours::init_detours() } {
        error!("Failed to initialise ZTGoalEatStanding detours: {e:?}");
    }
    if let Err(e) = unsafe { eating_standing_detours::init_detours() } {
        error!("Failed to initialise ZTGoalEatingStanding detours: {e:?}");
    }
    if let Err(e) = unsafe { drink_water_detours::init_detours() } {
        error!("Failed to initialise ZTGoalDrinkWater detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(eat_detours::test_real::status());
        out.extend(eat_standing_detours::test_real::status());
        out.extend(eating_standing_detours::test_real::status());
        out.extend(drink_water_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw(class: EatGoalClass) -> EatGoal {
        let size = class.size();
        let ptr = unsafe { OPERATOR_NEW.original()(size) } as u32;
        for offset in (0..size).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        EatGoal(ptr)
    }

    pub(crate) fn free_raw(goal: EatGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: EatGoalClass, unit: u32, id: i32) -> EatGoal {
        let goal = allocate_raw(class);
        let ret = match class {
            EatGoalClass::Eat => eat_detours::test_real::constructor(goal.0, unit, id),
            EatGoalClass::EatStanding => eat_standing_detours::test_real::constructor(goal.0, unit, id),
            EatGoalClass::EatingStanding => eating_standing_detours::test_real::constructor(goal.0, unit, id),
            EatGoalClass::DrinkWater => drink_water_detours::test_real::constructor(goal.0, unit, id),
        };
        assert_eq!(ret, goal.0);
        goal
    }

    pub(crate) fn build_port(class: EatGoalClass, unit: u32, id: i32) -> EatGoal {
        let goal = allocate_raw(class);
        goal.construct(class, unit, id);
        goal
    }

    pub(crate) fn real_destruct(class: EatGoalClass, goal: EatGoal, flags: u8) -> u32 {
        match class {
            EatGoalClass::Eat => eat_detours::test_real::destructor(goal.0, flags),
            EatGoalClass::EatStanding => eat_standing_detours::test_real::destructor(goal.0, flags),
            EatGoalClass::EatingStanding => eating_standing_detours::test_real::destructor(goal.0, flags),
            EatGoalClass::DrinkWater => drink_water_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: EatGoalClass, goal: EatGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                EatGoalClass::Eat => EAT_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                EatGoalClass::EatStanding => EAT_STANDING_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                EatGoalClass::EatingStanding => {
                    EATING_STANDING_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32
                }
                EatGoalClass::DrinkWater => DRINK_WATER_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_get_type(class: EatGoalClass, goal: EatGoal) -> i32 {
        match class {
            EatGoalClass::Eat => eat_detours::test_real::get_type(goal.0),
            EatGoalClass::EatStanding => eat_standing_detours::test_real::get_type(goal.0),
            EatGoalClass::EatingStanding => eating_standing_detours::test_real::get_type(goal.0),
            EatGoalClass::DrinkWater => drink_water_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_eat_init(goal: EatGoal) -> bool {
        eat_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_eat_check_done(goal: EatGoal) {
        eat_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_eat_complete(goal: EatGoal) {
        eat_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_eat_standing_decide(goal: EatGoal) {
        eat_standing_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_eat_standing_complete(goal: EatGoal) {
        eat_standing_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_eating_standing_init(goal: EatGoal) -> bool {
        eating_standing_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_eating_standing_check_done(goal: EatGoal) {
        eating_standing_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_eating_standing_complete(goal: EatGoal) {
        eating_standing_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_drink_water_check_done(goal: EatGoal) {
        drink_water_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_drink_water_decide(goal: EatGoal) {
        drink_water_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_drink_water_complete(goal: EatGoal) {
        drink_water_detours::test_real::complete(goal.0);
    }
}
