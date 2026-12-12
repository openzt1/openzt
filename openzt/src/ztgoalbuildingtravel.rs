//! `ZTGoalBuildingEntrance`, `ZTGoalBuildingReturn` and `ZTGoalTargetBuilding`: the building-travel goals
//! (`0x67`, `0x82`, `0x7b`), all direct `BFGoal` subclasses built by `ZTGoalFactory`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place.
//! - `ZTGoalBuildingEntrance` (`0x18` bytes): `BFGoal` header (`+0x00..+0x10`) + `zt_unit` (`+0x14`).
//! - `ZTGoalBuildingReturn` (`0x24` bytes): `BFGoal` header (`+0x00..+0x10`) + `zt_unit` (`+0x14`) +
//!   `moves_remaining` (`+0x18`, i32) + `idle_end_time` (`+0x1c`, u32) + `has_idle_behavior` (`+0x20`, u8) +
//!   `is_idling` (`+0x21`, u8) + `views_exhibits` (`+0x22`, u8).
//! - `ZTGoalTargetBuilding` (`0x18` bytes): `BFGoal` header (`+0x00..+0x10`) + `zt_animal` (`+0x14`).

use openzt_detour::{
    generated::{
        standalone::VIEW_NEARBY_EXHIBIT as STANDALONE_VIEW_NEARBY_EXHIBIT,
        ztgoalbuildingentrance::{
            CHECK_DONE as ENTRANCE_CHECK_DONE, COMPLETE as ENTRANCE_COMPLETE, CONSTRUCTOR as ENTRANCE_CONSTRUCTOR, DECIDE as ENTRANCE_DECIDE,
            GET_TYPE as ENTRANCE_GET_TYPE,
        },
        ztgoalbuildingreturn::{
            CHECK_DONE as RETURN_CHECK_DONE, COMPLETE as RETURN_COMPLETE, CONSTRUCTOR as RETURN_CONSTRUCTOR, DECIDE as RETURN_DECIDE,
            GET_TYPE as RETURN_GET_TYPE, INIT as RETURN_INIT, INVALIDATE_TARGET as RETURN_INVALIDATE_TARGET,
        },
        ztgoaltargetbuilding::{
            CHECK_DONE as TARGET_CHECK_DONE, COMPLETE as TARGET_COMPLETE, CONSTRUCTOR as TARGET_CONSTRUCTOR, DESTRUCTOR as TARGET_DESTRUCTOR,
            GET_TYPE as TARGET_GET_TYPE,
        },
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry::{get_grid_pos as bfentity_get_grid_pos, get_tile as bfentity_get_tile},
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    bfunit::BFUnit,
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{object_bytes, VanillaString},
    ztbuilding::ZTBuilding,
    ztguest::ZTGuest,
    ztunit::ZTUnit,
};

/// `ZTGoalBuildingEntrance` and `ZTGoalTargetBuilding` are `0x18` bytes; `ZTGoalBuildingReturn` is `0x24` bytes.
pub const STANDARD_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;
pub const RETURN_GOAL_SIZE: u32 = 0x24;

/// Local `FunctionDef` overrides for the two scalar-deleting destructors whose return type was mistyped as `()` in
/// `generated.rs` (their tail helpers return `this` in `EAX`). Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const ENTRANCE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0042_c836);
const RETURN_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x005a_058e);

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTUnit*` (`Entrance`/`Return`) or `ZTAnimal*` (`TargetBuilding`), or `0`.
    pub const TYPED_UNIT: u32 = 0x14;
    /// `ZTGoalBuildingReturn`-only fields (`+0x18..+0x22`).
    pub const RETURN_MOVES_REMAINING: u32 = 0x18;
    pub const RETURN_IDLE_END_TIME: u32 = 0x1c;
    pub const RETURN_HAS_IDLE_BEHAVIOR: u32 = 0x20;
    pub const RETURN_IS_IDLING: u32 = 0x21;
    pub const RETURN_VIEWS_EXHIBITS: u32 = 0x22;
}

/// The three building-travel goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildingTravelGoalClass {
    Entrance,
    Return,
    TargetBuilding,
}

impl BuildingTravelGoalClass {
    pub const ALL: [BuildingTravelGoalClass; 3] = [
        BuildingTravelGoalClass::Entrance,
        BuildingTravelGoalClass::Return,
        BuildingTravelGoalClass::TargetBuilding,
    ];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            BuildingTravelGoalClass::Entrance => 0x0023_3084,
            BuildingTravelGoalClass::Return => 0x0023_35d4,
            BuildingTravelGoalClass::TargetBuilding => 0x0023_4294,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            BuildingTravelGoalClass::Entrance => 0x67,
            BuildingTravelGoalClass::Return => 0x82,
            BuildingTravelGoalClass::TargetBuilding => 0x7b,
        }
    }

    pub const fn size(self) -> u32 {
        match self {
            BuildingTravelGoalClass::Entrance | BuildingTravelGoalClass::TargetBuilding => STANDARD_GOAL_SIZE,
            BuildingTravelGoalClass::Return => RETURN_GOAL_SIZE,
        }
    }
}

/// Global RVAs.
const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
const GLOBAL_ZTGAMEMGR_RVA: u32 = 0x0023_8048;
const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
const RVA_GAME_RNG: u32 = 0x0023_8060;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;

/// Class-tag RVAs passed to `BFEntityType::isCastClass` (vtable slot `+0x1c`).
const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

/// Entity / unit / animal / building / tile / manager field offsets.
const ENTITY_TYPE: u32 = 0x128;
const UNIT_TARGET_SUBPOS: u32 = 0x214;
const UNIT_ENTRANCE_POS: u32 = 0x220;
const UNIT_SHOW_TIMER: u32 = 0x230;
const UNIT_TARGET_TILE: u32 = 0x244;
const ANIMAL_TARGETING_BUILDING_FLAG: u32 = 0x3b1;

const BUILDING_PRICE: u32 = 0x1ac;

const BTYPE_BASE_PRICE: u32 = 0x178;
const BTYPE_HAS_MEMBERS: u32 = 0x19b;
const BTYPE_HAS_IDLE_BEHAVIOR: u32 = 0x19c;
const BTYPE_VIEWS_EXHIBITS: u32 = 0x19d;
const BTYPE_CHARGES_ADMISSION: u32 = 0x23d;

const TILE_GRID_X: u32 = 0x34;
const TILE_GRID_Y: u32 = 0x38;
const TILE_GRID_Z: u32 = 0x3c;
const TILE_WATER_FLAGS_BYTE: u32 = 0x83;
const TILE_SIZE: u32 = 0x8c;

const WORLD_MAP_WIDTH: u32 = 0x34;
const WORLD_MAP_HEIGHT: u32 = 0x38;
const WORLD_MAP_TILES: u32 = 0x40;
const GAMEMGR_MAX_PRICE_MULTIPLIER: u32 = 0x118;
const AIMGR_CLOCK: u32 = 0xec;

/// Vtable slot offsets on `BFEntityType`, `BFWorldMgr`, and `BFUnit`/`ZTUnit`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const WORLD_MGR_SLOT_GET_TYPE: u32 = 0x0c;
const UNIT_SLOT_CAN_WALK_TILE: u32 = 0x168;
const UNIT_SLOT_CLEAR_GOAL_FLAG: u32 = 0x178;
const UNIT_SLOT_HAS_SPECIAL_ENTER_BS: u32 = 0x264;
const UNIT_SLOT_GET_RETURN_BUILDING_TYPE: u32 = 0x298;
const UNIT_SLOT_GET_SPECIAL_ENTER_BS: u32 = 0x2a0;
const UNIT_SLOT_ON_RETURN_COMPLETE: u32 = 0x2b0;
const UNIT_SLOT_CHECK_BUILDING: u32 = 0x2e8;

/// Goal ids passed to `BFGoal::reset`.
const GOAL_BUILDING_ENTER: i32 = 0x68;
const GOAL_WATER_RECOVER: i32 = 0x83;

/// Guest thought ids.
const THOUGHT_BUILDING_TOO_EXPENSIVE: u32 = 0x2759;
const THOUGHT_BUILDING_FULL: u32 = 0x2803;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    type_casts_to(entity_type, tag_rva)
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

/// Advances the vanilla MSVC LCG (`DAT_00638060`) by one step and returns `(state >> 16) & 0x7fff`.
fn lcg_next() -> u32 {
    let addr = base() + RVA_GAME_RNG;
    let seed = get_from_memory::<u32>(addr).wrapping_mul(0x0003_43fd).wrapping_add(0x0026_9ec3);
    save_to_memory(addr, seed);
    (seed >> 16) & 0x7fff
}

fn call_unit_0(unit: u32, slot: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, slot) };
    unsafe { f(unit) }
}

fn call_unit_1(unit: u32, slot: u32, arg0: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, slot) };
    unsafe { f(unit, arg0) }
}

fn call_unit_2(unit: u32, slot: u32, arg0: u32, arg1: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(unit, slot) };
    unsafe { f(unit, arg0, arg1) }
}

fn call_check_building(unit: u32, out_flag: &mut u8, check_flag: u32) -> u32 {
    call_unit_2(unit, UNIT_SLOT_CHECK_BUILDING, out_flag as *mut u8 as u32, check_flag)
}

/// Looks up the tile at `(gx, gy)` in `GLOBAL_ZTWorldMgr`, returning `0` if out of bounds.
fn lookup_world_tile(gx: i32, gy: i32) -> u32 {
    if gx < 0 || gy < 0 {
        return 0;
    }
    let world: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
    let map_w: i32 = get_from_memory(world + WORLD_MAP_WIDTH);
    let map_h: i32 = get_from_memory(world + WORLD_MAP_HEIGHT);
    if gx >= map_w || gy >= map_h {
        return 0;
    }
    let tiles: u32 = get_from_memory(world + WORLD_MAP_TILES);
    tiles + ((gy * map_w + gx) as u32) * TILE_SIZE
}

/// Looks up the `ZTBuilding` at the unit's target quadrant on `unit + 0x244` (`target_tile`).
fn building_at_target(unit: u32) -> u32 {
    let tile: u32 = get_from_memory(unit + UNIT_TARGET_TILE);
    if tile == 0 {
        return 0;
    }
    let x: i32 = get_from_memory(unit + UNIT_TARGET_SUBPOS);
    let y: i32 = get_from_memory(unit + UNIT_TARGET_SUBPOS + 4);
    if !(0..0x40).contains(&x) || !(0..0x40).contains(&y) {
        return 0;
    }
    let quadrant = ((x / 32) * 2 + (y / 32)) as u32;
    let candidate: u32 = get_from_memory(tile + 4 + quadrant * 4);
    if candidate != 0 && entity_casts_to(candidate, RVA_TAG_ZTBUILDING) {
        candidate
    } else {
        0
    }
}

/// A building-travel goal in vanilla memory, addressed by its raw pointer. All reads and writes are volatile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingTravelGoal(pub u32);

impl BuildingTravelGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0) }
    }

    fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }

    fn typed_unit(self) -> u32 {
        self.read(goal_offsets::TYPED_UNIT)
    }

    /// Constructs `ZTGoalBuildingEntrance` (`0x004a826d`).
    pub fn construct_entrance(self, unit: u32, id: i32) {
        self.as_goal().construct_subclass(BuildingTravelGoalClass::Entrance.vtable_rva(), unit, id);
        let zt_unit = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTUNIT) { unit } else { 0 };
        self.write(goal_offsets::TYPED_UNIT, zt_unit);
    }

    /// Constructs `ZTGoalBuildingReturn` (`0x005acdba`).
    pub fn construct_return(self, unit: u32, id: i32) {
        self.as_goal().construct_subclass(BuildingTravelGoalClass::Return.vtable_rva(), unit, id);
        self.write(goal_offsets::RETURN_MOVES_REMAINING, 0i32);
        let aimgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
        let clock: u32 = get_from_memory(aimgr + AIMGR_CLOCK);
        self.write(goal_offsets::RETURN_IDLE_END_TIME, clock);
        self.write(goal_offsets::RETURN_HAS_IDLE_BEHAVIOR, 0u8);
        self.write(goal_offsets::RETURN_IS_IDLING, 0u8);
        self.write(goal_offsets::RETURN_VIEWS_EXHIBITS, 0u8);

        let zt_unit = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTUNIT) { unit } else { 0 };
        self.write(goal_offsets::TYPED_UNIT, zt_unit);

        if zt_unit != 0 {
            let world: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
            let type_id = call_unit_0(zt_unit, UNIT_SLOT_GET_RETURN_BUILDING_TYPE) as i32;
            let get_type = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32) -> u32>(world, WORLD_MGR_SLOT_GET_TYPE) };
            let btype = unsafe { get_type(world, type_id) };
            if btype != 0 && type_casts_to(btype, RVA_TAG_ZTBUILDING) {
                if get_from_memory::<u8>(btype + BTYPE_HAS_IDLE_BEHAVIOR) != 0 {
                    self.write(goal_offsets::RETURN_HAS_IDLE_BEHAVIOR, 1u8);
                }
                if get_from_memory::<u8>(btype + BTYPE_VIEWS_EXHIBITS) != 0 {
                    self.write(goal_offsets::RETURN_VIEWS_EXHIBITS, 1u8);
                }
            }
        }
    }

    /// Constructs `ZTGoalTargetBuilding` (`0x0061ac58`).
    pub fn construct_target_building(self, unit: u32, id: i32) {
        self.as_goal().construct_subclass(BuildingTravelGoalClass::TargetBuilding.vtable_rva(), unit, id);
        let zt_animal = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTANIMAL) { unit } else { 0 };
        self.write(goal_offsets::TYPED_UNIT, zt_animal);
    }

    // ---- ZTGoalBuildingEntrance (`0x67`) ----------------------------------------------------------------------------

    /// `ZTGoalBuildingEntrance::checkDone` (`0x004124b1`).
    pub fn entrance_check_done(self) {
        if self.as_goal().virtual_reached_target() {
            self.as_goal().virtual_set_done(true);
            let unit = self.typed_unit();
            let entity_type: u32 = get_from_memory(unit + ENTITY_TYPE);
            if entity_type != 0 {
                let _ = type_casts_to(entity_type, RVA_TAG_ZTUNIT);
            }
            let unit = self.typed_unit();
            let default_val: u32 = get_from_memory(base() + RVA_SHOW_DEFAULT);
            save_to_memory(unit + UNIT_SHOW_TIMER, default_val);
        }
    }

    /// `ZTGoalBuildingEntrance::decide` (`0x0042a0ab`).
    pub fn entrance_decide(self) {
        if self.as_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let unit = self.typed_unit();
        let px: i32 = get_from_memory(unit + UNIT_ENTRANCE_POS);
        let py: i32 = get_from_memory(unit + UNIT_ENTRANCE_POS + 4);
        let pz: i32 = get_from_memory(unit + UNIT_ENTRANCE_POS + 8);
        let grid_pos = [px / 64, py / 64, pz.div_euclid(16)];
        let entrance_tile = lookup_world_tile(grid_pos[0], grid_pos[1]);
        let building = building_at_target(unit);

        let unit = self.typed_unit();
        let entity_type: u32 = get_from_memory(unit + ENTITY_TYPE);
        if entity_type != 0 {
            let _ = type_casts_to(entity_type, RVA_TAG_ZTUNIT);
        }
        let unit = self.typed_unit();
        let default_val: u32 = get_from_memory(base() + RVA_SHOW_DEFAULT);
        save_to_memory(unit + UNIT_SHOW_TIMER, default_val);

        if entrance_tile != 0 && building != 0 && BFUnit(self.typed_unit()).get_path(grid_pos.as_ptr() as u32, 0) {
            let went = if low_byte_bool(call_unit_0(self.typed_unit(), UNIT_SLOT_HAS_SPECIAL_ENTER_BS)) {
                let name_ptr = call_unit_0(self.typed_unit(), UNIT_SLOT_GET_SPECIAL_ENTER_BS);
                let copy = VanillaString::from_bytes(&object_bytes(name_ptr));
                BFUnit(self.typed_unit()).go_to_dest(copy.as_ptr() as u32, 0, 1)
            } else {
                BFUnit(self.typed_unit()).go_to_dest_moving(false, 1)
            };
            if went {
                // Vanilla builds `"Going to entrance of building " + building.name` into a local UIText/string
                // and immediately destroys it (stripped debug log).
                return;
            }
        }
        call_unit_1(self.typed_unit(), UNIT_SLOT_CLEAR_GOAL_FLAG, 0);
    }

    /// `ZTGoalBuildingEntrance::complete` (`0x0042c8af`).
    pub fn entrance_complete(self) {
        let mut found: u8 = 0;
        let building = call_check_building(self.typed_unit(), &mut found, 1);
        if building != 0 {
            if found != 0 {
                let btype: u32 = get_from_memory(building + ENTITY_TYPE);
                if btype != 0 && type_casts_to(btype, RVA_TAG_ZTBUILDING) && get_from_memory::<u8>(btype + BTYPE_CHARGES_ADMISSION) != 0 {
                    let unit = self.typed_unit();
                    let pos: [i32; 3] = [
                        get_from_memory(unit + UNIT_TARGET_SUBPOS),
                        get_from_memory(unit + UNIT_TARGET_SUBPOS + 4),
                        get_from_memory(unit + UNIT_TARGET_SUBPOS + 8),
                    ];
                    let tile: u32 = get_from_memory(unit + UNIT_TARGET_TILE);
                    if ZTUnit::is_fun_satisfier(tile, pos.as_ptr()) {
                        let unit = self.typed_unit();
                        if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTGUEST) {
                            let game_mgr: u32 = get_from_memory(base() + GLOBAL_ZTGAMEMGR_RVA);
                            let price_mult: f32 = get_from_memory(game_mgr + GAMEMGR_MAX_PRICE_MULTIPLIER);
                            let base_price: f32 = get_from_memory(btype + BTYPE_BASE_PRICE);
                            let actual_price: f32 = get_from_memory(building + BUILDING_PRICE);
                            // Match x87 `FLD actual; FLD mult; FMUL base; FCOMPP; TEST AH, 0x41; JNZ` (<= or NaN).
                            if ((price_mult as f64) * (base_price as f64)).partial_cmp(&(actual_price as f64)) != Some(std::cmp::Ordering::Greater) {
                                let tile: u32 = get_from_memory(self.typed_unit() + UNIT_TARGET_TILE);
                                let x: u32 = get_from_memory(tile + TILE_GRID_X);
                                let y: u32 = get_from_memory(tile + TILE_GRID_Y);
                                let z: u32 = get_from_memory(tile + TILE_GRID_Z);
                                ZTGuest(unit).add_visited_site(x, y, z);
                                ZTGuest(unit).guest_thought(THOUGHT_BUILDING_TOO_EXPENSIVE, building, 0);
                                ZTGuest(unit).do_angry_price_change();
                                if !low_byte_bool(call_unit_0(self.typed_unit(), UNIT_SLOT_HAS_SPECIAL_ENTER_BS)) {
                                    call_unit_1(self.typed_unit(), UNIT_SLOT_CLEAR_GOAL_FLAG, 0);
                                }
                                return;
                            }
                        }
                        self.as_goal().virtual_reset(GOAL_BUILDING_ENTER, 0, 0);
                        return;
                    }
                }
                self.as_goal().virtual_reset(GOAL_BUILDING_ENTER, 0, 0);
                return;
            }
            let unit = self.typed_unit();
            if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTGUEST) {
                ZTGuest(unit).guest_thought(THOUGHT_BUILDING_FULL, building, 0);
                let unit_now = self.typed_unit();
                let pos: [i32; 3] = [
                    get_from_memory(unit_now + UNIT_TARGET_SUBPOS),
                    get_from_memory(unit_now + UNIT_TARGET_SUBPOS + 4),
                    get_from_memory(unit_now + UNIT_TARGET_SUBPOS + 8),
                ];
                let tile: u32 = get_from_memory(unit_now + UNIT_TARGET_TILE);
                if ZTUnit::is_fun_satisfier(tile, pos.as_ptr()) {
                    let tile: u32 = get_from_memory(self.typed_unit() + UNIT_TARGET_TILE);
                    let x: u32 = get_from_memory(tile + TILE_GRID_X);
                    let y: u32 = get_from_memory(tile + TILE_GRID_Y);
                    let z: u32 = get_from_memory(tile + TILE_GRID_Z);
                    ZTGuest(unit).add_visited_site(x, y, z);
                }
            }
        }
        call_unit_1(self.typed_unit(), UNIT_SLOT_CLEAR_GOAL_FLAG, 0);
    }

    // ---- ZTGoalBuildingReturn (`0x82`) ------------------------------------------------------------------------------

    /// `ZTGoalBuildingReturn::init` (`0x00596fef`).
    pub fn return_init(self) -> bool {
        let target = self.as_goal().virtual_get_target_entity();
        if target != 0 && entity_casts_to(target, RVA_TAG_ZTBUILDING) {
            let moves = ZTBuilding(target).num_return_moves();
            self.write(goal_offsets::RETURN_MOVES_REMAINING, moves);
            return true;
        }
        false
    }

    /// `ZTGoalBuildingReturn::invalidateTarget` (`0x0061abef`).
    pub fn return_invalidate_target(self) {
        let target = self.as_goal().virtual_get_target_entity();
        if target != 0 && entity_casts_to(target, RVA_TAG_ZTBUILDING) {
            let btype: u32 = get_from_memory(target + ENTITY_TYPE);
            let btype = if btype != 0 && type_casts_to(btype, RVA_TAG_ZTBUILDING) { btype } else { 0 };
            if btype != 0 && get_from_memory::<u8>(btype + BTYPE_HAS_MEMBERS) != 0 {
                ZTBuilding(target).remove_member(self.typed_unit());
            }
        }
        self.as_goal().virtual_reset(GOAL_WATER_RECOVER, 0, 0);
    }

    /// `ZTGoalBuildingReturn::checkDone` (`0x0059fe03`).
    pub fn return_check_done(self) {
        let idle_expired = if self.read::<u8>(goal_offsets::RETURN_HAS_IDLE_BEHAVIOR) != 0 && self.read::<u8>(goal_offsets::RETURN_IS_IDLING) != 0 {
            let aimgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
            let clock: u32 = get_from_memory(aimgr + AIMGR_CLOCK);
            clock >= self.read::<u32>(goal_offsets::RETURN_IDLE_END_TIME)
        } else {
            false
        };

        if !idle_expired {
            if !self.as_goal().virtual_reached_target() {
                return;
            }
            if self.read::<u8>(goal_offsets::RETURN_HAS_IDLE_BEHAVIOR) != 0 && self.read::<u8>(goal_offsets::RETURN_IS_IDLING) != 0 {
                return;
            }
        }

        self.as_goal().virtual_set_goal_tile(0);
        if self.read::<i32>(goal_offsets::RETURN_MOVES_REMAINING) < 0 {
            self.as_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalBuildingReturn::decide` (`0x0059fe56`).
    pub fn return_decide(self) {
        if self.as_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let moves = self.read::<i32>(goal_offsets::RETURN_MOVES_REMAINING).wrapping_sub(1);
        self.write(goal_offsets::RETURN_MOVES_REMAINING, moves);

        if self.read::<u8>(goal_offsets::RETURN_HAS_IDLE_BEHAVIOR) != 0 {
            let next_idle = self.read::<u8>(goal_offsets::RETURN_IS_IDLING) == 0;
            self.write(goal_offsets::RETURN_IS_IDLING, u8::from(next_idle));
            if moves < 1 {
                self.write(goal_offsets::RETURN_IS_IDLING, 0u8);
            } else if next_idle {
                let aimgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
                let clock: u32 = get_from_memory(aimgr + AIMGR_CLOCK);
                let delay = (lcg_next() % 7) + 6;
                self.write(goal_offsets::RETURN_IDLE_END_TIME, clock.wrapping_add(delay));
                let tile = unsafe { bfentity_get_tile(self.typed_unit()) };
                let _ = BFUnit(self.typed_unit()).get_path_to_tile(tile, false);
                let idle_str = VanillaString::from_bytes(b"bSuitIdle");
                let _ = BFUnit(self.typed_unit()).go_to_dest(idle_str.as_ptr() as u32, 0, 1);
            }
        }

        if self.read::<u8>(goal_offsets::RETURN_IS_IDLING) == 0 {
            let mut found_path = false;
            for _ in 0..20 {
                let mut grid_pos = [0i32; 3];
                unsafe { bfentity_get_grid_pos(self.typed_unit(), grid_pos.as_mut_ptr() as u32) };
                let range: i32 = if self.read::<u8>(goal_offsets::RETURN_HAS_IDLE_BEHAVIOR) != 0 { 6 } else { 10 };
                let half = range / 2;
                let mut picked_tile = 0u32;
                for _ in 0..30 {
                    let dx = (lcg_next() as i32 % range) - half;
                    let dy = (lcg_next() as i32 % range) - half;
                    let tx = grid_pos[0].wrapping_add(dx);
                    let ty = grid_pos[1].wrapping_add(dy);
                    picked_tile = lookup_world_tile(tx, ty);
                    if picked_tile != 0
                        && low_byte_bool(call_unit_2(self.typed_unit(), UNIT_SLOT_CAN_WALK_TILE, picked_tile, 1))
                        && (get_from_memory::<u8>(picked_tile + TILE_WATER_FLAGS_BYTE) & 0x3) != 0
                    {
                        break;
                    }
                }
                if BFUnit(self.typed_unit()).get_path_to_tile(picked_tile, false) {
                    found_path = true;
                    break;
                }
            }

            if !found_path {
                // Vanilla fallback loop (`for dx = -1; dx < 1; dx += 2` / `for dy = -1; dy < 1; dy += 2`) only
                // tests `(-1, -1)` because of the strict `< 1` bound; reproduced verbatim for parity.
                let mut grid_pos = [0i32; 3];
                unsafe { bfentity_get_grid_pos(self.typed_unit(), grid_pos.as_mut_ptr() as u32) };
                let fallback_tile = lookup_world_tile(grid_pos[0].wrapping_sub(1), grid_pos[1].wrapping_sub(1));
                if fallback_tile != 0
                    && (get_from_memory::<u8>(fallback_tile + TILE_WATER_FLAGS_BYTE) & 0x3) != 0
                    && low_byte_bool(call_unit_2(self.typed_unit(), UNIT_SLOT_CAN_WALK_TILE, fallback_tile, 1))
                {
                    found_path = BFUnit(self.typed_unit()).get_path_to_tile(fallback_tile, false);
                }
            }

            if found_path {
                let name_ptr = call_unit_0(self.typed_unit(), UNIT_SLOT_GET_SPECIAL_ENTER_BS);
                let copy = VanillaString::from_bytes(&object_bytes(name_ptr));
                let _ = BFUnit(self.typed_unit()).go_to_dest(copy.as_ptr() as u32, 0, 1);
            } else {
                self.as_goal().virtual_set_done(true);
            }
        }

        if self.read::<u8>(goal_offsets::RETURN_VIEWS_EXHIBITS) != 0 {
            unsafe { STANDALONE_VIEW_NEARBY_EXHIBIT.original()(self.typed_unit() as *const u32) };
        }
    }

    /// `ZTGoalBuildingReturn::complete` (`0x005a05c8`).
    pub fn return_complete(self) {
        let returned = low_byte_bool(call_unit_0(self.typed_unit(), UNIT_SLOT_ON_RETURN_COMPLETE));
        self.as_goal().virtual_clear();
        if !returned {
            self.as_goal().virtual_reset(GOAL_WATER_RECOVER, 0, 0);
        }
    }

    // ---- ZTGoalTargetBuilding (`0x7b`) ------------------------------------------------------------------------------

    /// `ZTGoalTargetBuilding::checkDone` (`0x0061acd3`).
    pub fn target_building_check_done(self) {
        let goal_tile = self.as_goal().virtual_get_goal_tile();
        let animal_tile = unsafe { bfentity_get_tile(self.typed_unit()) };
        if animal_tile == goal_tile {
            // Vanilla builds `"Reached targeted building"`, calls `::nullsub` (no-op), and frees the string.
            self.as_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalTargetBuilding::complete` (`0x0061ad83`).
    pub fn target_building_complete(self) {
        save_to_memory::<u8>(self.typed_unit() + ANIMAL_TARGETING_BUILDING_FLAG, 0);
        self.as_goal().virtual_clear();
    }
}

#[detour_mod]
mod entrance_detours {
    use super::*;

    #[detour(ENTRANCE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BuildingTravelGoal(this as u32).construct_entrance(unit as u32, id);
        this
    }

    #[detour(ENTRANCE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        BuildingTravelGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(ENTRANCE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        BuildingTravelGoalClass::Entrance.goal_type()
    }

    #[detour(ENTRANCE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        BuildingTravelGoal(this as u32).entrance_check_done();
    }

    #[detour(ENTRANCE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        BuildingTravelGoal(this as u32).entrance_decide();
    }

    #[detour(ENTRANCE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        BuildingTravelGoal(this as u32).entrance_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalBuildingEntrance::ZTGoalBuildingEntrance", super::ENTRANCE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingEntrance::~ZTGoalBuildingEntrance", super::ENTRANCE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingEntrance::getType", super::ENTRANCE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalBuildingEntrance::checkDone", super::ENTRANCE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalBuildingEntrance::decide", super::ENTRANCE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalBuildingEntrance::complete", super::ENTRANCE_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::ENTRANCE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::ENTRANCE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::ENTRANCE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::ENTRANCE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::ENTRANCE_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::ENTRANCE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod return_detours {
    use super::*;

    #[detour(RETURN_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BuildingTravelGoal(this as u32).construct_return(unit as u32, id);
        this
    }

    #[detour(RETURN_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        BuildingTravelGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(RETURN_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        BuildingTravelGoalClass::Return.goal_type()
    }

    #[detour(RETURN_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        BuildingTravelGoal(this as u32).return_init()
    }

    #[detour(RETURN_INVALIDATE_TARGET)]
    unsafe extern "thiscall" fn invalidate_target(this: *const u32) {
        BuildingTravelGoal(this as u32).return_invalidate_target();
    }

    #[detour(RETURN_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        BuildingTravelGoal(this as u32).return_check_done();
    }

    #[detour(RETURN_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        BuildingTravelGoal(this as u32).return_decide();
    }

    #[detour(RETURN_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        BuildingTravelGoal(this as u32).return_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalBuildingReturn::ZTGoalBuildingReturn", super::RETURN_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingReturn::~ZTGoalBuildingReturn", super::RETURN_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingReturn::getType", super::RETURN_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalBuildingReturn::init", super::RETURN_INIT_DETOUR.is_enabled()),
                ("ZTGoalBuildingReturn::invalidateTarget", super::RETURN_INVALIDATE_TARGET_DETOUR.is_enabled()),
                ("ZTGoalBuildingReturn::checkDone", super::RETURN_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalBuildingReturn::decide", super::RETURN_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalBuildingReturn::complete", super::RETURN_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::RETURN_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::RETURN_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::RETURN_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::RETURN_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn invalidate_target(this: u32) {
            unsafe { super::RETURN_INVALIDATE_TARGET_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::RETURN_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::RETURN_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::RETURN_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod target_building_detours {
    use super::*;

    #[detour(TARGET_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BuildingTravelGoal(this as u32).construct_target_building(unit as u32, id);
        this
    }

    #[detour(TARGET_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        BuildingTravelGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(TARGET_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        BuildingTravelGoalClass::TargetBuilding.goal_type()
    }

    #[detour(TARGET_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        BuildingTravelGoal(this as u32).target_building_check_done();
    }

    #[detour(TARGET_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        BuildingTravelGoal(this as u32).target_building_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalTargetBuilding::ZTGoalTargetBuilding", super::TARGET_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTargetBuilding::~ZTGoalTargetBuilding", super::TARGET_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTargetBuilding::getType", super::TARGET_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalTargetBuilding::checkDone", super::TARGET_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalTargetBuilding::complete", super::TARGET_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::TARGET_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::TARGET_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::TARGET_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::TARGET_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::TARGET_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { entrance_detours::init_detours() } {
        error!("Failed to initialise ZTGoalBuildingEntrance detours: {e:?}");
    }
    if let Err(e) = unsafe { return_detours::init_detours() } {
        error!("Failed to initialise ZTGoalBuildingReturn detours: {e:?}");
    }
    if let Err(e) = unsafe { target_building_detours::init_detours() } {
        error!("Failed to initialise ZTGoalTargetBuilding detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(entrance_detours::test_real::status());
        out.extend(return_detours::test_real::status());
        out.extend(target_building_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw(size: u32) -> BuildingTravelGoal {
        let ptr = unsafe { OPERATOR_NEW.original()(size) } as u32;
        for offset in (0..size).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        BuildingTravelGoal(ptr)
    }

    pub(crate) fn free_raw(goal: BuildingTravelGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: BuildingTravelGoalClass, unit: u32, id: i32) -> BuildingTravelGoal {
        let goal = allocate_raw(class.size());
        let _ = match class {
            BuildingTravelGoalClass::Entrance => entrance_detours::test_real::constructor(goal.0, unit, id),
            BuildingTravelGoalClass::Return => return_detours::test_real::constructor(goal.0, unit, id),
            BuildingTravelGoalClass::TargetBuilding => target_building_detours::test_real::constructor(goal.0, unit, id),
        };
        goal
    }

    pub(crate) fn build_port(class: BuildingTravelGoalClass, unit: u32, id: i32) -> BuildingTravelGoal {
        let goal = allocate_raw(class.size());
        match class {
            BuildingTravelGoalClass::Entrance => goal.construct_entrance(unit, id),
            BuildingTravelGoalClass::Return => goal.construct_return(unit, id),
            BuildingTravelGoalClass::TargetBuilding => goal.construct_target_building(unit, id),
        }
        goal
    }

    pub(crate) fn real_destruct(class: BuildingTravelGoalClass, goal: BuildingTravelGoal, flags: u8) -> u32 {
        match class {
            BuildingTravelGoalClass::Entrance => entrance_detours::test_real::destructor(goal.0, flags),
            BuildingTravelGoalClass::Return => return_detours::test_real::destructor(goal.0, flags),
            BuildingTravelGoalClass::TargetBuilding => target_building_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: BuildingTravelGoalClass, goal: BuildingTravelGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                BuildingTravelGoalClass::Entrance => ENTRANCE_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                BuildingTravelGoalClass::Return => RETURN_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                BuildingTravelGoalClass::TargetBuilding => TARGET_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_get_type(class: BuildingTravelGoalClass, goal: BuildingTravelGoal) -> i32 {
        match class {
            BuildingTravelGoalClass::Entrance => entrance_detours::test_real::get_type(goal.0),
            BuildingTravelGoalClass::Return => return_detours::test_real::get_type(goal.0),
            BuildingTravelGoalClass::TargetBuilding => target_building_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_entrance_check_done(goal: BuildingTravelGoal) {
        entrance_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_entrance_decide(goal: BuildingTravelGoal) {
        entrance_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_entrance_complete(goal: BuildingTravelGoal) {
        entrance_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_return_init(goal: BuildingTravelGoal) -> bool {
        return_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_return_invalidate_target(goal: BuildingTravelGoal) {
        return_detours::test_real::invalidate_target(goal.0);
    }

    pub(crate) fn real_return_check_done(goal: BuildingTravelGoal) {
        return_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_return_decide(goal: BuildingTravelGoal) {
        return_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_return_complete(goal: BuildingTravelGoal) {
        return_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_target_building_check_done(goal: BuildingTravelGoal) {
        target_building_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_target_building_complete(goal: BuildingTravelGoal) {
        target_building_detours::test_real::complete(goal.0);
    }
}
