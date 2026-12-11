//! Keeper habitat main goals: `ZTGoalHabitatDuties` (id `110`, `0x1c` bytes) and `ZTGoalKeeperHabitat` (id `101`,
//! `0x18` bytes), `BFGoal` subclasses built by `ZTGoalFactory::create` (keepers get `KeeperHabitat` for id `101`, guests
//! `GuestHabitat`).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables (`HabitatDuties` `0x00632d54`, `KeeperHabitat` `0x00632c44`), so each class keeps its layout and the Rust bodies
//! run in place. Both hold the owning keeper (`ZTKeeper*`, `0` unless the unit passes `isCastClass(CAST_ZTKeeper)`) at
//! `+0x14`; `HabitatDuties` also keeps a "give up" byte at `+0x18`.
//!
//! `KeeperHabitat::getNeediestHabitat` sorts its candidate habitats with a comparator vanilla keeps at `0x0049da35` (a
//! `cdecl(a, b)` over the keeper stored in a global at `0x0063c5ac`, no Ghidra function), through vanilla's own
//! `std::sort` instantiations, so ties order exactly as vanilla orders them.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        bfuimgr::DISPLAY_MESSAGE_1 as BFUIMGR_DISPLAY_MESSAGE_1,
        bfunit::{GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_1 as BFUNIT_GO_TO_DEST},
        msvc_std::{
            FINAL_INSERTION_SORT_0X4112DF as MSVC_FINAL_INSERTION_SORT, SORT_LOOP_0X49D9C2 as MSVC_SORT_LOOP,
        },
        poolalloc::DEALLOCATE as POOL_DEALLOCATE,
        zthabitat::{
            BLOCK_SERVICE as ZTHABITAT_BLOCK_SERVICE, GET_FOOD_TO_LEAVE as ZTHABITAT_GET_FOOD_TO_LEAVE,
            GET_GATE_TILE_IN as ZTHABITAT_GET_GATE_TILE_IN, GET_GATE_TILE_OUT as ZTHABITAT_GET_GATE_TILE_OUT,
            GET_GATE_TILE_PASS_IN as ZTHABITAT_GET_GATE_TILE_PASS_IN,
            GET_NEEDY_NESTED_TANK as ZTHABITAT_GET_NEEDY_NESTED_TANK, GET_NUM_DIRT_TILES as ZTHABITAT_GET_NUM_DIRT_TILES,
            GET_NUM_SICKLY_ANIMALS as ZTHABITAT_GET_NUM_SICKLY_ANIMALS, GET_RANDOM_HUNGRY_ANIMAL as ZTHABITAT_GET_RANDOM_HUNGRY_ANIMAL,
            GET_RANDOM_TILE as ZTHABITAT_GET_RANDOM_TILE, IS_BEING_SERVICED as ZTHABITAT_IS_BEING_SERVICED,
            NEEDS_SERVICE as ZTHABITAT_NEEDS_SERVICE, NEEDS_SHOW_KEEPER as ZTHABITAT_NEEDS_SHOW_KEEPER,
            RECALCULATE_CHARACTERISTICS as ZTHABITAT_RECALCULATE_CHARACTERISTICS,
            SET_TIME_LAST_SERVICED as ZTHABITAT_SET_TIME_LAST_SERVICED,
            TRIGGER_KEEPER_ARRIVED as ZTHABITAT_TRIGGER_KEEPER_ARRIVED,
        },
        zthabitatmgr::{
            CHECK_ENTER_HABITAT as ZTHABITATMGR_CHECK_ENTER_HABITAT, FORMAT_HABITAT_MESSAGE as ZTHABITATMGR_FORMAT_HABITAT_MESSAGE,
            GET_NEEDY_NESTED_TANK as ZTHABITATMGR_GET_NEEDY_NESTED_TANK, GET_OUTERMOST_TANK as ZTHABITATMGR_GET_OUTERMOST_TANK,
        },
        ztgoalhabitatduties::{
            CHECK_DONE as DUTIES_CHECK_DONE, COMPLETE as DUTIES_COMPLETE, CONSTRUCTOR as DUTIES_CONSTRUCTOR,
            DECIDE as DUTIES_DECIDE, GET_TYPE as DUTIES_GET_TYPE, INIT as DUTIES_INIT, NEED_CLEAN as DUTIES_NEED_CLEAN,
            NEED_HEAL as DUTIES_NEED_HEAL,
        },
        ztgoalkeeperhabitat::{
            CHECK_DONE as KEEPER_CHECK_DONE, CHECK_HABITAT_GATE as KEEPER_CHECK_HABITAT_GATE, COMPLETE as KEEPER_COMPLETE,
            CONSTRUCTOR as KEEPER_CONSTRUCTOR, DECIDE as KEEPER_DECIDE, GET_NEEDIEST_HABITAT as KEEPER_GET_NEEDIEST_HABITAT,
        },
        ztkeeper::{IN_TARGET_HABITAT as ZTKEEPER_IN_TARGET_HABITAT, NOTIFY_HABITAT_NOT_COMING as ZTKEEPER_NOTIFY_HABITAT_NOT_COMING},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::BFGoal,
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    ztaimgr::target_list::TargetList,
};

/// Vtable RVAs (`va - 0x00400000`).
pub const DUTIES_VTABLE_RVA: u32 = 0x0023_2d54;
pub const KEEPER_HABITAT_VTABLE_RVA: u32 = 0x0023_2c44;

/// `HabitatDuties` is `BFGoal` + `ZTKeeper*` (`+0x14`) + a byte (`+0x18`); `KeeperHabitat` stops after the keeper.
pub const DUTIES_GOAL_SIZE: u32 = 0x1c;
pub const KEEPER_HABITAT_GOAL_SIZE: u32 = 0x18;

/// Main goal ids.
pub const DUTIES_GOAL_TYPE: i32 = 0x6e; // 110
pub const KEEPER_HABITAT_GOAL_TYPE: i32 = 0x65; // 101

/// Local `FunctionDef` overrides for entries mistyped in `generated.rs`. Remove each once `generated.rs` is regenerated
/// with the right type. Ghidra (`/zoo.exe`) has the right types except for `needFood`, which it still has as `stdcall`.
/// - both destructors are scalar-deleting destructors that return `this` in `EAX` (typed `()` in `generated.rs`).
/// - `HabitatDuties::needShow` tail-calls `ZTHabitat::needsShowKeeper` and returns its `AL`.
/// - `HabitatDuties::needFood` is `thiscall(this = goal, habitat, out)` (`RET 8`, goal in `ECX`), typed `stdcall(habitat, out)`.
/// - `ZTUI::general::formatDoubleArg` is `cdecl(out, string_id, arg1, arg2)`.
pub(crate) const DUTIES_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_e97b);
pub(crate) const DUTIES_NEED_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef::new(0x0049_eed6);
pub(crate) const DUTIES_NEED_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *mut i32) -> u32> =
    FunctionDef::new(0x0049_efa6);
pub(crate) const KEEPER_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0044_091a);
pub(crate) const UI_FORMAT_DOUBLE_ARG: FunctionDef<unsafe extern "cdecl" fn(*mut u32, u32, u32, u32) -> *const u32> =
    FunctionDef::new(0x0060_69e8);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTKeeper*`, or `0` if `unit` is null or not a `ZTKeeper`.
    pub const KEEPER: u32 = 0x14;
    /// `HabitatDuties` only: set when the keeper has nothing to do here, read by `checkDone`.
    pub const GIVE_UP: u32 = 0x18;
}

/// `HabitatDuties` sub-goal ids pushed by `decide` through `resetSub`.
pub mod duty_goals {
    pub const FEED: i32 = 0x1;
    pub const HEAL: i32 = 0x3;
    pub const CLEAN: i32 = 0x5;
    pub const SHOW_BASE: i32 = 0x13;
    pub const CLEAN_TANK: i32 = 0x18;
    pub const SERVICE_TANK: i32 = 0x1d;
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_GLOBAL_BFUIMGR: u32 = 0x0023_8de0;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
/// `i32` threshold a tank's water-quality reading is compared with by `needClean`.
const RVA_TANK_CLEAN_THRESHOLD: u32 = 0x0023_90a4;
/// The keeper the habitat-order comparator reads (`DAT_0063c5ac`).
const RVA_SORT_KEEPER: u32 = 0x0023_c5ac;
/// The habitat-order comparator itself (`cdecl(a, b)`, `0x0049da35`), a label in the middle of vanilla's code.
const RVA_HABITAT_COMPARATOR: u32 = 0x0009_da35;

/// Struct field offsets.
const ENTITY_TYPE_128: u32 = 0x128;
const ANIMAL_ID_124: u32 = 0x124;
const ANIMAL_TYPE_FOOD_3C8: u32 = 0x3c8;
const HABITAT_FLAG_04: u32 = 0x4;
const HABITAT_DONE_2C: u32 = 0x2c;
const HABITAT_CLOCK_EC: u32 = 0xec;
const HABITAT_SERVICING_F0: u32 = 0xf0;
const HABITAT_SERVICED_F4: u32 = 0xf4;
const HABITAT_TANK_DEPTH_188: u32 = 0x188;
const HABITAT_TANK_DIRT_1A8: u32 = 0x1a8;
const HABITAT_DIRTY_2D: u32 = 0x2d;
const HABITAT_NAME_154: u32 = 0x154;
const HABITAT_VISITED_168: u32 = 0x168;
const HABITATMGR_EXHIBITS_BEGIN_1C: u32 = 0x1c;
const HABITATMGR_EXHIBITS_END_20: u32 = 0x20;
const AIMGR_CLOCK_EC: u32 = 0xec;
const WORLDMGR_MAP_OFFSET: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const TILE_SIZE: u32 = 0x8c;

/// `ZTKeeper` fields.
const KEEPER_NAME_108: u32 = 0x108;
const KEEPER_TARGET_TILE_234: u32 = 0x234;
const KEEPER_HABITAT_LIST_260: u32 = 0x260;
const KEEPER_VISITED_BEGIN_270: u32 = 0x270;
const KEEPER_VISITED_END_274: u32 = 0x274;
const KEEPER_SECOND_BEGIN_27C: u32 = 0x27c;
const KEEPER_SECOND_END_280: u32 = 0x280;
const KEEPER_FOOD_TO_LEAVE_294: u32 = 0x294;
const KEEPER_NUM_SICKLY_298: u32 = 0x298;
const KEEPER_NUM_DIRT_29C: u32 = 0x29c;
const KEEPER_LOCKED_2A0: u32 = 0x2a0;
const KEEPER_FOOD_CATEGORY_2A4: u32 = 0x2a4;
const KEEPER_PATH_RETRY_2A8: u32 = 0x2a8;

/// Vtable slot offsets (entity types, habitats, units).
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const HABITAT_SLOT_IS_TANK: u32 = 0x20;
const UNIT_SLOT_CLEAR_GOAL: u32 = 0x174;
const UNIT_SLOT_HABITAT_FROM_TILE: u32 = 0x248;
const UNIT_SLOT_HABITAT: u32 = 0x24c;
const UNIT_SLOT_ROLE: u32 = 0x2c8;
const UNIT_SLOT_SET_GOAL_TILE: u32 = 0x2d8;
const UNIT_SLOT_NO_HABITAT_FOUND: u32 = 0x310;

/// What `unit` slot `+0x2c8` answers for a keeper who is allowed in tank habitats.
const KEEPER_ROLE_TANK: i32 = 2;

/// Message ids `checkHabitatGate` shows.
const MSG_CANNOT_ENTER: u32 = 0x2afc;
const MSG_BLOCKED_ENTRY: u32 = 0x2af9;
const MESSAGE_PRIORITY: i32 = 2;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn global(rva: u32) -> u32 {
    get_from_memory::<u32>(base() + rva)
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
    entity != 0 && type_casts_to(get_from_memory::<u32>(entity + ENTITY_TYPE_128), tag_rva)
}

fn unit_habitat(unit: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, UNIT_SLOT_HABITAT) };
    unsafe { f(unit) }
}

fn unit_habitat_from_tile(unit: u32, tile: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, UNIT_SLOT_HABITAT_FROM_TILE) };
    unsafe { f(unit, tile) }
}

fn unit_clear_goal(unit: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, UNIT_SLOT_CLEAR_GOAL) };
    unsafe { f(unit) }
}

fn unit_role(unit: u32) -> i32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(unit, UNIT_SLOT_ROLE) };
    unsafe { f(unit) }
}

fn unit_set_goal_tile(unit: u32, tile: u32, sub_goal: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(unit, UNIT_SLOT_SET_GOAL_TILE) };
    unsafe { f(unit, tile, sub_goal) }
}

fn unit_no_habitat_found(unit: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, UNIT_SLOT_NO_HABITAT_FOUND) };
    unsafe { f(unit) }
}

/// The address of map tile `(x, y)`, or `0` off the map.
fn world_tile(x: i32, y: i32) -> u32 {
    let map = global(RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET;
    let width: i32 = get_from_memory(map + MAP_WIDTH);
    let height: i32 = get_from_memory(map + MAP_HEIGHT);
    if x < 0 || y < 0 || width <= x || height <= y {
        return 0;
    }
    get_from_memory::<u32>(map + MAP_TILES).wrapping_add((width.wrapping_mul(y).wrapping_add(x) as u32).wrapping_mul(TILE_SIZE))
}

fn habitat_is_tank(habitat: u32) -> bool {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, HABITAT_SLOT_IS_TANK) };
    low_byte_bool(unsafe { f(habitat) })
}

/// The `construct` half every keeper goal shares: `BFGoal` fields, vtable, then the unit as a `ZTKeeper` (or `0`).
fn construct_keeper_goal(this: u32, unit: u32, goal_id: i32, vtable_rva: u32) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.construct_subclass(vtable_rva, unit, goal_id);
    let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
    let keeper = if stored_unit != 0 && entity_casts_to(stored_unit, RVA_TAG_ZTKEEPER) { stored_unit } else { 0 };
    save_to_memory(this + goal_offsets::KEEPER, keeper);
    keeper
}

/// `vector::erase(begin, end)` over an already-empty copy range, as vanilla's inlined `clear()` of the keeper's two
/// visited-habitat vectors compiles: each `end` pointer is set back to its `begin`.
fn clear_keeper_vectors(keeper: u32) {
    let begin = get_from_memory::<u32>(keeper + KEEPER_VISITED_BEGIN_270);
    save_to_memory(keeper + KEEPER_VISITED_END_274, begin);
    let begin = get_from_memory::<u32>(keeper + KEEPER_SECOND_BEGIN_27C);
    save_to_memory(keeper + KEEPER_SECOND_END_280, begin);
}

fn clear_exhibit_visited_marks(mgr: u32) {
    let mut cursor = get_from_memory::<u32>(mgr + HABITATMGR_EXHIBITS_BEGIN_1C);
    while cursor != get_from_memory::<u32>(mgr + HABITATMGR_EXHIBITS_END_20) {
        let exhibit = get_from_memory::<u32>(cursor);
        cursor = cursor.wrapping_add(4);
        save_to_memory(exhibit + HABITAT_VISITED_168, 0u8);
    }
}

/// A vanilla `std::string` (`{begin, end, cap_end}`) the callee built on the vanilla pool, freed on drop the way vanilla's
/// own `~basic_string` does it: `deallocate(begin, cap_end - begin)`.
struct PoolString([u32; 3]);

impl PoolString {
    fn new() -> Self {
        Self([0; 3])
    }

    fn as_mut_ptr(&mut self) -> *mut u32 {
        self.0.as_mut_ptr()
    }
}

impl Drop for PoolString {
    fn drop(&mut self) {
        if self.0[0] != 0 {
            unsafe { POOL_DEALLOCATE.original()(self.0[0] as *const u32, self.0[2].wrapping_sub(self.0[0])) };
        }
    }
}

/// Thin live-memory handle over a vanilla `ZTGoalHabitatDuties` instance.
#[derive(Clone, Copy, Debug)]
pub struct HabitatDutiesGoal(pub u32);

impl HabitatDutiesGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::KEEPER)
    }

    /// `ZTGoalHabitatDuties::ZTGoalHabitatDuties(unit, id)` (`0x0049f26e`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        let keeper = construct_keeper_goal(this, unit, goal_id, DUTIES_VTABLE_RVA);
        // Vanilla writes through the keeper pointer without a null test, so a non-keeper unit crashes here in both.
        clear_keeper_vectors(keeper);
        save_to_memory(this + goal_offsets::GIVE_UP, 0u8);
        this
    }

    /// `ZTGoalHabitatDuties::~ZTGoalHabitatDuties(flags)` (`0x0049e97b`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalHabitatDuties::getType()` (`0x00423fda`).
    pub fn get_type(self) -> i32 {
        DUTIES_GOAL_TYPE
    }

    /// `ZTGoalHabitatDuties::init()` (`0x0049f3ca`). Vanilla then builds and discards the stripped debug string
    /// `"Starting duties In habitat <name>"`.
    pub fn init(self) -> bool {
        let keeper = self.keeper();
        let habitat = unit_habitat(keeper);
        if habitat == 0 {
            return false;
        }
        clear_keeper_vectors(keeper);
        unsafe { ZTHABITAT_TRIGGER_KEEPER_ARRIVED.hooked()(habitat as *const u32, keeper as *const u32, true) };
        true
    }

    /// `ZTGoalHabitatDuties::checkDone()` (`0x00423fe0`).
    pub fn check_done(self) {
        let habitat = unit_habitat(self.keeper());
        let habitat_done = habitat != 0 && get_from_memory::<u8>(habitat + HABITAT_DONE_2C) != 0;
        if habitat_done || get_from_memory::<u8>(self.0 + goal_offsets::GIVE_UP) != 0 {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalHabitatDuties::needShow(habitat)` (`0x0049eed6`).
    pub fn need_show(self, habitat: u32) -> bool {
        low_byte_bool(unsafe { ZTHABITAT_NEEDS_SHOW_KEEPER.hooked()(habitat as *const u32, self.keeper() as *const u32) })
    }

    /// `ZTGoalHabitatDuties::needFood(habitat, out_animal_id)` (`0x0049efa6`): on `true`, `*out` is the hungry animal's id.
    pub fn need_food(self, habitat: u32, out_animal_id: *mut i32) -> bool {
        let keeper = self.keeper();
        if habitat_is_tank(habitat) && get_from_memory::<u32>(habitat + HABITAT_FLAG_04) != 0 {
            return false;
        }
        save_to_memory(keeper + KEEPER_FOOD_CATEGORY_2A4, 0u32);
        let animal = unsafe {
            ZTHABITAT_GET_RANDOM_HUNGRY_ANIMAL.hooked()(habitat as *const u32, keeper as *const u32, true, habitat as *const u32)
        } as u32;
        if animal == 0 {
            return false;
        }
        let animal_type = get_from_memory::<u32>(animal + ENTITY_TYPE_128);
        let category =
            if animal_type != 0 && type_casts_to(animal_type, RVA_TAG_ZTANIMAL) { get_from_memory::<u32>(animal_type + ANIMAL_TYPE_FOOD_3C8) } else { 0 };
        save_to_memory(keeper + KEEPER_FOOD_CATEGORY_2A4, category);
        let food = unsafe {
            ZTHABITAT_GET_FOOD_TO_LEAVE.hooked()(habitat as *const u32, get_from_memory::<u32>(keeper + KEEPER_FOOD_CATEGORY_2A4), true)
        };
        save_to_memory(keeper + KEEPER_FOOD_TO_LEAVE_294, food);
        if get_from_memory::<i32>(keeper + KEEPER_FOOD_TO_LEAVE_294) <= 0 {
            return false;
        }
        save_to_memory(out_animal_id as u32, get_from_memory::<u32>(animal + ANIMAL_ID_124));
        true
    }

    /// `ZTGoalHabitatDuties::needHeal(habitat)` (`0x0049f1fe`).
    pub fn need_heal(self, habitat: u32) -> bool {
        let keeper = self.keeper();
        let sick = unsafe { ZTHABITAT_GET_NUM_SICKLY_ANIMALS.hooked()(habitat as *const u32, keeper as *const u32, false) };
        save_to_memory(keeper + KEEPER_NUM_SICKLY_298, sick);
        get_from_memory::<i32>(keeper + KEEPER_NUM_SICKLY_298) > 0
    }

    /// `ZTGoalHabitatDuties::needClean(habitat)` (`0x0049f22b`).
    pub fn need_clean(self, habitat: u32) -> bool {
        let keeper = self.keeper();
        if habitat_is_tank(habitat) {
            get_from_memory::<i32>(habitat + HABITAT_TANK_DEPTH_188) > 0
                && get_from_memory::<i32>(habitat + HABITAT_TANK_DIRT_1A8) < get_from_memory::<i32>(base() + RVA_TANK_CLEAN_THRESHOLD)
        } else {
            let dirt = unsafe { ZTHABITAT_GET_NUM_DIRT_TILES.hooked()(habitat as *const u32, keeper as *const u32) };
            save_to_memory(keeper + KEEPER_NUM_DIRT_29C, dirt);
            get_from_memory::<i32>(keeper + KEEPER_NUM_DIRT_29C) > 0
        }
    }

    /// `ZTGoalHabitatDuties::decide()` (`0x0042400a`).
    pub fn decide(self) {
        let keeper = self.keeper();
        let habitat_mgr = global(RVA_GLOBAL_ZTHABITATMGR);
        let habitat = unit_habitat(keeper);
        // Vanilla dereferences a null habitat in `blockService`; give up instead.
        if habitat == 0 {
            save_to_memory(self.0 + goal_offsets::GIVE_UP, 1u8);
            return;
        }

        let blocked = unsafe { ZTHABITAT_BLOCK_SERVICE.hooked()(habitat as *const u32, keeper as *const u32, false, true) };
        if blocked != 0 {
            let needy = unsafe {
                ZTHABITATMGR_GET_NEEDY_NESTED_TANK.hooked()(habitat_mgr as *const u32, habitat as *const c_void, keeper as *const i32)
            };
            if needy.is_null() {
                save_to_memory(self.0 + goal_offsets::GIVE_UP, 1u8);
                return;
            }
        }
        if self.as_bf_goal().virtual_get_sub_type() != 0 {
            return;
        }

        let mut sub_target: i32 = 0;
        let mut goal_id: i32;
        if self.need_show(habitat) {
            goal_id = duty_goals::SHOW_BASE + if unit_role(keeper) != KEEPER_ROLE_TANK { 4 } else { 0 };
        } else if self.need_food(habitat, &mut sub_target) {
            goal_id = duty_goals::FEED;
        } else {
            let sick = unsafe { ZTHABITAT_GET_NUM_SICKLY_ANIMALS.hooked()(habitat as *const u32, keeper as *const u32, false) };
            save_to_memory(keeper + KEEPER_NUM_SICKLY_298, sick);
            if get_from_memory::<i32>(keeper + KEEPER_NUM_SICKLY_298) >= 1 {
                goal_id = duty_goals::HEAL;
            } else if self.need_clean(habitat) {
                goal_id = if habitat_is_tank(habitat) { duty_goals::CLEAN_TANK } else { duty_goals::CLEAN };
            } else {
                clear_exhibit_visited_marks(habitat_mgr);
                let needy = unsafe { ZTHABITAT_GET_NEEDY_NESTED_TANK.hooked()(habitat as *const u32, keeper as *const u32) };
                if needy.is_null() || unit_role(keeper) != KEEPER_ROLE_TANK {
                    save_to_memory(self.0 + goal_offsets::GIVE_UP, 1u8);
                    return;
                }
                goal_id = duty_goals::SERVICE_TANK;
            }
        }

        if habitat_is_tank(habitat) && unit_role(keeper) == KEEPER_ROLE_TANK && goal_id != duty_goals::SHOW_BASE {
            goal_id = duty_goals::SERVICE_TANK;
            sub_target = 0;
        }
        self.as_bf_goal().virtual_reset_sub_target(goal_id, sub_target, 0);
    }

    /// `ZTGoalHabitatDuties::complete()` (`0x0049ebe7`). Vanilla builds and discards the stripped debug string
    /// `"Finished habitat <name>"` when there is a habitat.
    pub fn complete(self) {
        let keeper = self.keeper();
        let habitat_mgr = global(RVA_GLOBAL_ZTHABITATMGR);
        let habitat = unit_habitat(keeper);
        let now = get_from_memory::<u32>(global(RVA_GLOBAL_ZTAIMGR) + AIMGR_CLOCK_EC);
        // Vanilla writes through a null habitat here before testing for one below.
        if habitat != 0 {
            unsafe { ZTHABITAT_SET_TIME_LAST_SERVICED.hooked()(habitat as *const u32, now, true) };
        }
        save_to_memory(keeper + KEEPER_FOOD_TO_LEAVE_294, 0u32);
        save_to_memory(keeper + KEEPER_NUM_SICKLY_298, 0u32);
        save_to_memory(keeper + KEEPER_NUM_DIRT_29C, 0u32);
        clear_keeper_vectors(keeper);
        unit_clear_goal(keeper);
        if habitat == 0 {
            return;
        }
        clear_exhibit_visited_marks(habitat_mgr);
        let needy = unsafe { ZTHABITAT_GET_NEEDY_NESTED_TANK.hooked()(habitat as *const u32, keeper as *const u32) } as u32;
        if needy != 0 {
            let tile = unsafe { ZTHABITAT_GET_RANDOM_TILE.hooked()(needy as *const u32) };
            unit_set_goal_tile(keeper, tile, 1);
            self.as_bf_goal().virtual_reset(0x7e, 0, 0);
        }
    }
}

/// Thin live-memory handle over a vanilla `ZTGoalKeeperHabitat` instance.
#[derive(Clone, Copy, Debug)]
pub struct KeeperHabitatGoal(pub u32);

impl KeeperHabitatGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::KEEPER)
    }

    /// `ZTGoalKeeperHabitat::ZTGoalKeeperHabitat(unit, id)` (`0x004a8811`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_keeper_goal(this, unit, goal_id, KEEPER_HABITAT_VTABLE_RVA);
        this
    }

    /// `ZTGoalKeeperHabitat::~ZTGoalKeeperHabitat(flags)` (`0x0044091a`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        unsafe { ref_from_memory::<BFGoal>(this as *const u32) }.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalKeeperHabitat::checkDone()` (`0x00423f75`). Vanilla builds and discards the stripped debug string
    /// `"Trying to go to a habitat"` on the failure branch.
    pub fn check_done(self) {
        let keeper = self.keeper();
        let habitat_mgr = global(RVA_GLOBAL_ZTHABITATMGR);
        let current = unit_habitat(keeper);
        let target = unit_habitat_from_tile(keeper, get_from_memory::<u32>(keeper + KEEPER_TARGET_TILE_234));
        if !self.as_bf_goal().virtual_reached_target() {
            if target != 0
                && unsafe { ZTHABITAT_BLOCK_SERVICE.hooked()(target as *const u32, keeper as *const u32, false, true) } != 0
            {
                unit_clear_goal(keeper);
            }
            return;
        }
        if current != target {
            // Vanilla dereferences a null target here; treat it as the wrong place and go again.
            if target == 0 {
                unit_clear_goal(keeper);
                self.as_bf_goal().virtual_reset(KEEPER_HABITAT_GOAL_TYPE, 0, 0);
                return;
            }
            let outer = unsafe { ZTHABITATMGR_GET_OUTERMOST_TANK.hooked()(habitat_mgr as *const u32, target as *const u32) };
            let gate = unsafe { ZTHABITAT_GET_GATE_TILE_OUT.hooked()(outer) };
            let at = unsafe { BFENTITY_GET_TILE.hooked()(keeper as *const u32) };
            if at != gate || !habitat_is_tank(target) {
                unit_clear_goal(keeper);
                self.as_bf_goal().virtual_reset(KEEPER_HABITAT_GOAL_TYPE, 0, 0);
                return;
            }
        }
        self.as_bf_goal().virtual_clear_target();
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalKeeperHabitat::complete()` (`0x0049f644`). Vanilla builds and discards the stripped debug string
    /// `"Aborted going to habitat"` on the abort branch.
    pub fn complete(self) {
        let keeper = self.keeper();
        let habitat_mgr = global(RVA_GLOBAL_ZTHABITATMGR);
        let target = unit_habitat_from_tile(keeper, get_from_memory::<u32>(keeper + KEEPER_TARGET_TILE_234));
        if target != 0 && habitat_is_tank(target) {
            let outer = unsafe { ZTHABITATMGR_GET_OUTERMOST_TANK.hooked()(habitat_mgr as *const u32, target as *const u32) } as u32;
            if outer != target {
                let tile = unsafe { ZTHABITAT_GET_RANDOM_TILE.hooked()(outer as *const u32) };
                unit_set_goal_tile(keeper, tile, 1);
            }
            self.as_bf_goal().virtual_reset(0x7e, 0, 0);
            return;
        }
        unsafe { ZTKEEPER_IN_TARGET_HABITAT.hooked()(keeper as *const c_void) };
        self.as_bf_goal().virtual_clear_target();
        let abort = if target == 0 {
            true
        } else if unsafe { ZTHABITAT_IS_BEING_SERVICED.hooked()(target as *const u32) } != 0 {
            if get_from_memory::<u8>(target + HABITAT_DIRTY_2D) != 0 {
                unsafe { ZTHABITAT_RECALCULATE_CHARACTERISTICS.hooked()(target as *const u32) };
            }
            get_from_memory::<i32>(target + HABITAT_SERVICING_F0) >= 2
        } else {
            false
        };
        if abort {
            unit_clear_goal(keeper);
        } else {
            self.as_bf_goal().virtual_reset(DUTIES_GOAL_TYPE, 0, 0);
        }
    }

    /// `ZTGoalKeeperHabitat::getNeediestHabitat()` (`0x0049d7c7`): the first sorted candidate that needs the keeper, is not
    /// where he stands, nobody is servicing and nobody has queued; failing that, the first needy candidate that is idle
    /// enough (under two servicers and queued keepers) and has waited over `1000` ticks.
    pub fn get_neediest_habitat(self) -> u32 {
        let keeper = self.keeper();
        let current = unit_habitat(keeper);
        let habitat_mgr = global(RVA_GLOBAL_ZTHABITATMGR);
        if habitat_mgr == 0 || get_from_memory::<u32>(keeper + KEEPER_LOCKED_2A0) != 0 {
            return 0;
        }

        let list = get_from_memory::<u32>(keeper + KEEPER_HABITAT_LIST_260);
        let mut candidates: Vec<u32> = Vec::new();
        let mut node = get_from_memory::<u32>(list);
        while node != list {
            candidates.push(get_from_memory::<u32>(node + 8));
            node = get_from_memory::<u32>(node);
        }
        if candidates.is_empty() {
            let mut cursor = get_from_memory::<u32>(habitat_mgr + HABITATMGR_EXHIBITS_BEGIN_1C);
            let end = get_from_memory::<u32>(habitat_mgr + HABITATMGR_EXHIBITS_END_20);
            while cursor != end {
                candidates.push(get_from_memory::<u32>(cursor));
                cursor = cursor.wrapping_add(4);
            }
        }
        if candidates.is_empty() {
            return 0;
        }

        save_to_memory(base() + RVA_SORT_KEEPER, keeper);
        let range = candidates.as_mut_ptr_range();
        let first = range.start as *const c_void;
        let last = range.end as *const c_void;
        let mut depth = 0;
        let mut remaining = candidates.len();
        while remaining != 1 {
            depth += 1;
            remaining >>= 1;
        }
        let comparator = (base() + RVA_HABITAT_COMPARATOR) as *const c_void;
        unsafe {
            MSVC_SORT_LOOP.hooked()(first, last, std::ptr::null(), depth * 2, comparator);
            MSVC_FINAL_INSERTION_SORT.hooked()(first, last, comparator);
        }

        let needs = |habitat: u32| {
            low_byte_bool(unsafe { ZTHABITAT_NEEDS_SERVICE.hooked()(habitat as *const u32, keeper as *const u32, true) })
        };
        for &habitat in &candidates {
            if needs(habitat)
                && habitat != current
                && unsafe { ZTHABITAT_IS_BEING_SERVICED.hooked()(habitat as *const u32) } == 0
                && get_from_memory::<u32>(habitat + HABITAT_SERVICED_F4) == 0
            {
                return habitat;
            }
        }
        for &habitat in &candidates {
            if needs(habitat) && habitat != current {
                let queued = get_from_memory::<i32>(habitat + HABITAT_SERVICED_F4);
                if get_from_memory::<u8>(habitat + HABITAT_DIRTY_2D) != 0 {
                    unsafe { ZTHABITAT_RECALCULATE_CHARACTERISTICS.hooked()(habitat as *const u32) };
                }
                if get_from_memory::<i32>(habitat + HABITAT_SERVICING_F0).wrapping_add(queued) <= 1 {
                    let ai_mgr = global(RVA_GLOBAL_ZTAIMGR);
                    let waited = if ai_mgr != 0 {
                        get_from_memory::<u32>(ai_mgr + AIMGR_CLOCK_EC).wrapping_sub(get_from_memory::<u32>(habitat + HABITAT_CLOCK_EC))
                    } else {
                        0
                    };
                    if waited > 1000 {
                        return habitat;
                    }
                }
            }
        }
        0
    }

    /// `ZTGoalKeeperHabitat::checkHabitatGate(habitat, flag)` (`0x004e85e8`): `flag` is returned unless the keeper may not
    /// enter, in which case a toast explains why and `ZTKeeper::notifyHabitatNotComing` runs.
    pub fn check_habitat_gate(self, habitat: u32, flag: bool) -> bool {
        let keeper = self.keeper();
        let habitat_mgr = global(RVA_GLOBAL_ZTHABITATMGR);
        let mut message_id = MSG_CANNOT_ENTER;
        let mut flag = flag;
        if habitat_mgr != 0
            && unsafe { ZTHABITATMGR_CHECK_ENTER_HABITAT.hooked()(habitat as *const u32, keeper as *const u32) } != 0
        {
            message_id = MSG_BLOCKED_ENTRY;
            flag = false;
        } else if flag {
            return flag;
        }

        let mut text = PoolString::new();
        if message_id == MSG_CANNOT_ENTER {
            unsafe {
                UI_FORMAT_DOUBLE_ARG.hooked()(
                    text.as_mut_ptr(),
                    MSG_CANNOT_ENTER,
                    get_from_memory::<u32>(keeper + KEEPER_NAME_108),
                    get_from_memory::<u32>(habitat + HABITAT_NAME_154),
                )
            };
        } else {
            unsafe { ZTHABITATMGR_FORMAT_HABITAT_MESSAGE.hooked()(text.as_mut_ptr(), message_id, habitat as i32) };
        }
        let gate_in = unsafe { ZTHABITAT_GET_GATE_TILE_IN.hooked()(habitat as *const u32) };
        unsafe {
            BFUIMGR_DISPLAY_MESSAGE_1.hooked()(
                (base() + RVA_GLOBAL_BFUIMGR) as *const u32,
                text.as_mut_ptr() as *const i32,
                MESSAGE_PRIORITY,
                gate_in,
                std::ptr::null(),
                true,
                false,
            )
        };
        unsafe { ZTKEEPER_NOTIFY_HABITAT_NOT_COMING.hooked()(keeper as *const u32, 0) };
        flag
    }

    /// `ZTGoalKeeperHabitat::decide()` (`0x00423f57`). Vanilla builds and discards the stripped debug string
    /// `"Going to habitat <name>"` after a successful start.
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let keeper = self.keeper();
        let habitat_mgr = global(RVA_GLOBAL_ZTHABITATMGR);

        let habitat = self.get_neediest_habitat();
        if habitat == 0 {
            unit_no_habitat_found(keeper);
            return;
        }

        let gate = if !habitat_is_tank(habitat) {
            (unsafe { ZTHABITAT_GET_GATE_TILE_PASS_IN.hooked()(habitat as *const u32, keeper as *const u32) }) as u32
        } else {
            let outer = unsafe { ZTHABITATMGR_GET_OUTERMOST_TANK.hooked()(habitat_mgr as *const u32, habitat as *const u32) };
            unsafe { ZTHABITAT_GET_GATE_TILE_OUT.hooked()(outer) as u32 }
        };

        if !self.walk_to_habitat(habitat, gate) {
            unit_no_habitat_found(keeper);
        }
    }

    /// The tail of `decide`: path to `gate`, then head for a random tile of `habitat`. `false` when the keeper is not going.
    fn walk_to_habitat(self, habitat: u32, gate: u32) -> bool {
        let keeper = self.keeper();
        if gate == 0 {
            return self.check_habitat_gate(habitat, false);
        }

        let mut via_other_habitat = false;
        if !unsafe { BFUNIT_GET_PATH_TILE.hooked()(keeper as *const u32, gate as *const u32, false) } {
            save_to_memory(keeper + KEEPER_PATH_RETRY_2A8, 1u8);
            let found = unsafe { BFUNIT_GET_PATH_TILE.hooked()(keeper as *const u32, gate as *const u32, true) };
            let last_tile = TargetList::of_unit(keeper).positions().last().map_or(0, |&[x, y, _]| world_tile(x, y));
            if unit_habitat_from_tile(keeper, last_tile) != habitat && !habitat_is_tank(habitat) {
                via_other_habitat = true;
            }
            save_to_memory(keeper + KEEPER_PATH_RETRY_2A8, 0u8);
            if !found {
                return self.check_habitat_gate(habitat, false);
            }
        }

        if !unsafe { BFUNIT_GO_TO_DEST.hooked()(keeper as *const u32, false, 1) } {
            return self.check_habitat_gate(habitat, false);
        }
        let tile = unsafe { ZTHABITAT_GET_RANDOM_TILE.hooked()(habitat as *const u32) };
        unit_set_goal_tile(keeper, tile, 1);
        if via_other_habitat {
            return self.check_habitat_gate(habitat, true);
        }
        let queued = get_from_memory::<u32>(habitat + HABITAT_SERVICED_F4);
        save_to_memory(habitat + HABITAT_SERVICED_F4, queued.wrapping_add(1));
        true
    }
}

#[detour_mod]
mod habitat_detours {
    use super::*;

    #[detour(DUTIES_CONSTRUCTOR)]
    unsafe extern "thiscall" fn duties_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        HabitatDutiesGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(DUTIES_DESTRUCTOR)]
    unsafe extern "thiscall" fn duties_destructor(this: *const u32, flags: u8) -> *const u32 {
        HabitatDutiesGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(DUTIES_GET_TYPE)]
    unsafe extern "thiscall" fn duties_get_type(this: *const u32) -> i32 {
        HabitatDutiesGoal(this as u32).get_type()
    }

    #[detour(DUTIES_INIT)]
    unsafe extern "thiscall" fn duties_init(this: *const u32) -> bool {
        HabitatDutiesGoal(this as u32).init()
    }

    #[detour(DUTIES_CHECK_DONE)]
    unsafe extern "thiscall" fn duties_check_done(this: *const u32) {
        HabitatDutiesGoal(this as u32).check_done();
    }

    #[detour(DUTIES_DECIDE)]
    unsafe extern "thiscall" fn duties_decide(this: *const u32) {
        HabitatDutiesGoal(this as u32).decide();
    }

    #[detour(DUTIES_COMPLETE)]
    unsafe extern "thiscall" fn duties_complete(this: *const u32) {
        HabitatDutiesGoal(this as u32).complete();
    }

    #[detour(DUTIES_NEED_SHOW)]
    unsafe extern "thiscall" fn duties_need_show(this: *const u32, habitat: *const u32) -> u32 {
        u32::from(HabitatDutiesGoal(this as u32).need_show(habitat as u32))
    }

    #[detour(DUTIES_NEED_FOOD)]
    unsafe extern "thiscall" fn duties_need_food(this: *const u32, habitat: *const u32, out_animal_id: *mut i32) -> u32 {
        u32::from(HabitatDutiesGoal(this as u32).need_food(habitat as u32, out_animal_id))
    }

    #[detour(DUTIES_NEED_HEAL)]
    unsafe extern "thiscall" fn duties_need_heal(this: *const u32, habitat: *const u32) -> u32 {
        u32::from(HabitatDutiesGoal(this as u32).need_heal(habitat as u32))
    }

    #[detour(DUTIES_NEED_CLEAN)]
    unsafe extern "thiscall" fn duties_need_clean(this: *const u32, habitat: *const u32) -> u32 {
        u32::from(HabitatDutiesGoal(this as u32).need_clean(habitat as u32))
    }

    #[detour(KEEPER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn keeper_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        KeeperHabitatGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(KEEPER_DESTRUCTOR)]
    unsafe extern "thiscall" fn keeper_destructor(this: *const u32, flags: u8) -> *const u32 {
        KeeperHabitatGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(KEEPER_CHECK_DONE)]
    unsafe extern "thiscall" fn keeper_check_done(this: *const u32) {
        KeeperHabitatGoal(this as u32).check_done();
    }

    #[detour(KEEPER_DECIDE)]
    unsafe extern "thiscall" fn keeper_decide(this: *const u32) {
        KeeperHabitatGoal(this as u32).decide();
    }

    #[detour(KEEPER_COMPLETE)]
    unsafe extern "thiscall" fn keeper_complete(this: *const u32) {
        KeeperHabitatGoal(this as u32).complete();
    }

    #[detour(KEEPER_GET_NEEDIEST_HABITAT)]
    unsafe extern "thiscall" fn keeper_get_neediest_habitat(this: *const u32) -> *const i32 {
        KeeperHabitatGoal(this as u32).get_neediest_habitat() as *const i32
    }

    #[detour(KEEPER_CHECK_HABITAT_GATE)]
    unsafe extern "thiscall" fn keeper_check_habitat_gate(this: *const u32, habitat: *const u32, flag: bool) -> bool {
        KeeperHabitatGoal(this as u32).check_habitat_gate(habitat as u32, flag)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalHabitatDuties::ZTGoalHabitatDuties", DUTIES_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::~ZTGoalHabitatDuties", DUTIES_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::getType", DUTIES_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::init", DUTIES_INIT_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::checkDone", DUTIES_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::decide", DUTIES_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::complete", DUTIES_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::needShow", DUTIES_NEED_SHOW_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::needFood", DUTIES_NEED_FOOD_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::needHeal", DUTIES_NEED_HEAL_DETOUR.is_enabled()),
                ("ZTGoalHabitatDuties::needClean", DUTIES_NEED_CLEAN_DETOUR.is_enabled()),
                ("ZTGoalKeeperHabitat::ZTGoalKeeperHabitat", KEEPER_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalKeeperHabitat::~ZTGoalKeeperHabitat", KEEPER_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalKeeperHabitat::checkDone", KEEPER_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalKeeperHabitat::decide", KEEPER_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalKeeperHabitat::complete", KEEPER_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalKeeperHabitat::getNeediestHabitat", KEEPER_GET_NEEDIEST_HABITAT_DETOUR.is_enabled()),
                ("ZTGoalKeeperHabitat::checkHabitatGate", KEEPER_CHECK_HABITAT_GATE_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_duties_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { DUTIES_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_duties_destruct(this: u32, flags: u8) -> u32 {
            unsafe { DUTIES_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_duties_get_type(this: u32) -> i32 {
            unsafe { DUTIES_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_duties_init(this: u32) -> bool {
            unsafe { DUTIES_INIT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_duties_check_done(this: u32) {
            unsafe { DUTIES_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_duties_decide(this: u32) {
            unsafe { DUTIES_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_duties_complete(this: u32) {
            unsafe { DUTIES_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_duties_need_show(this: u32, habitat: u32) -> bool {
            low_byte_bool(unsafe { DUTIES_NEED_SHOW_DETOUR.call(this as *const u32, habitat as *const u32) })
        }

        pub(crate) fn real_duties_need_food(this: u32, habitat: u32, out: *mut i32) -> bool {
            low_byte_bool(unsafe { DUTIES_NEED_FOOD_DETOUR.call(this as *const u32, habitat as *const u32, out) })
        }

        pub(crate) fn real_duties_need_heal(this: u32, habitat: u32) -> bool {
            low_byte_bool(unsafe { DUTIES_NEED_HEAL_DETOUR.call(this as *const u32, habitat as *const u32) })
        }

        pub(crate) fn real_duties_need_clean(this: u32, habitat: u32) -> bool {
            low_byte_bool(unsafe { DUTIES_NEED_CLEAN_DETOUR.call(this as *const u32, habitat as *const u32) })
        }

        pub(crate) fn real_keeper_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { KEEPER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_keeper_destruct(this: u32, flags: u8) -> u32 {
            unsafe { KEEPER_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_keeper_check_done(this: u32) {
            unsafe { KEEPER_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_keeper_decide(this: u32) {
            unsafe { KEEPER_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_keeper_complete(this: u32) {
            unsafe { KEEPER_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_keeper_get_neediest_habitat(this: u32) -> u32 {
            unsafe { KEEPER_GET_NEEDIEST_HABITAT_DETOUR.call(this as *const u32) as u32 }
        }

        pub(crate) fn real_keeper_check_habitat_gate(this: u32, habitat: u32, flag: bool) -> bool {
            unsafe { KEEPER_CHECK_HABITAT_GATE_DETOUR.call(this as *const u32, habitat as *const u32, flag) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { habitat_detours::init_detours() } {
        error!("Failed to initialize ZTGoalHabitatDuties/ZTGoalKeeperHabitat detours: {:?}", e);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use habitat_detours::live_support;
