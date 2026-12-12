//! `ZTGoalBuilding`, `ZTGoalBuildingDo`, `ZTGoalBuildingEnter` and `ZTGoalBuildingExit`: the building-use goals
//! (`0x66`, `0x6a`, `0x68`, `0x69`), all direct `BFGoal` subclasses (`0x18` bytes, built by `ZTGoalFactory`).
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place. Each object holds the
//! `BFGoal` header (`+0x00..+0x10`) plus `zt_unit` (`+0x14`, the unit cast to `ZTUnit`, or `0`).

use openzt_detour::{
    generated::{
        bfmap::{GET_DIRECTION_0 as BFMAP_GET_DIRECTION, GET_TILE_AT as BFMAP_GET_TILE_AT},
        bftile::{IS_CLEAR_FOR_WALK_BY, IS_IN_ZOO},
        ztgoalbuilding::{COMPLETE as BUILDING_COMPLETE, CONSTRUCTOR as BUILDING_CONSTRUCTOR, GET_TYPE as BUILDING_GET_TYPE},
        ztgoalbuildingdo::{
            CHECK_DONE as DO_CHECK_DONE, COMPLETE as DO_COMPLETE, CONSTRUCTOR as DO_CONSTRUCTOR, DECIDE as DO_DECIDE, GET_TYPE as DO_GET_TYPE,
        },
        ztgoalbuildingenter::{
            CHECK_DONE as ENTER_CHECK_DONE, COMPLETE as ENTER_COMPLETE, CONSTRUCTOR as ENTER_CONSTRUCTOR, DECIDE as ENTER_DECIDE,
            GET_TYPE as ENTER_GET_TYPE, INIT as ENTER_INIT,
        },
        ztgoalbuildingexit::{
            CHECK_DONE as EXIT_CHECK_DONE, COMPLETE as EXIT_COMPLETE, CONSTRUCTOR as EXIT_CONSTRUCTOR, DECIDE as EXIT_DECIDE, GET_TYPE as EXIT_GET_TYPE,
        },
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry::{get_grid_pos as bfentity_get_grid_pos, get_inside_pos as bfentity_get_inside_pos, get_tile as bfentity_get_tile},
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    bfunit::BFUnit,
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method, world_to_tile},
    vanilla_string::{object_bytes, VanillaString},
    ztaimgr::{TargetList, VanillaPool},
    ztbuilding::ZTBuilding,
    ztguest::ZTGuest,
    ztunit::ZTUnit,
};

/// Each building goal is `0x18` bytes (`BFGoal` header + `ZTUnit*` at `+0x14`).
pub const GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Local `FunctionDef` overrides for the four scalar-deleting destructors whose return type was mistyped as `()` in
/// `generated.rs` (their tail helpers return `this` in `EAX`). Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const BUILDING_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0042_a49b);
const DO_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0042_a50f);
const ENTER_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0042_a4d5);
const EXIT_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0042_a549);

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// The unit cast to `ZTUnit` (`0` when null or not a `ZTUnit`).
    pub const ZT_UNIT: u32 = 0x14;
}

/// The four building-use goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildingGoalClass {
    Building,
    Do,
    Enter,
    Exit,
}

impl BuildingGoalClass {
    pub const ALL: [BuildingGoalClass; 4] = [
        BuildingGoalClass::Building,
        BuildingGoalClass::Do,
        BuildingGoalClass::Enter,
        BuildingGoalClass::Exit,
    ];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            BuildingGoalClass::Building => 0x0023_2ddc,
            BuildingGoalClass::Do => 0x0023_2e64,
            BuildingGoalClass::Enter => 0x0023_34c4,
            BuildingGoalClass::Exit => 0x0023_37f4,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            BuildingGoalClass::Building => 0x66,
            BuildingGoalClass::Do => 0x6a,
            BuildingGoalClass::Enter => 0x68,
            BuildingGoalClass::Exit => 0x69,
        }
    }
}

/// Global RVAs.
const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
const RVA_GAME_RNG: u32 = 0x0023_8060;
const RVA_MAX_PATH_COST: u32 = 0x0023_5494;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;

/// Class-tag RVAs passed to `BFEntityType::isCastClass` (vtable slot `+0x1c`).
const RVA_TAG_ZTBUILDING: u32 = 0x0023_8680;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

/// Entity / unit / building / tile / map field offsets.
const ENTITY_MIXER: u32 = 0x74;
const ENTITY_POS: u32 = 0x114;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_DIRECTION: u32 = 0x12c;
const ENTITY_TIME_STAMP: u32 = 0x138;
const UNIT_STEEP_CLIMB_LIMIT: u32 = 0x150;
const UNIT_BUILDING_EXIT_FLAG: u32 = 0x210;
const UNIT_TARGET_SUBPOS: u32 = 0x214;
const UNIT_SHOW_TIMER: u32 = 0x230;
const UNIT_TARGET_TILE: u32 = 0x244;
const UNIT_BUILDING_SLOT: u32 = 0x24d;
const GUEST_EXITED_BUILDING: u32 = 0x33e;

const BUILDING_SLOT_LIST_HEAD: u32 = 0x18c;
const BUILDING_EXIT_BLOCKED_FLAG: u32 = 0x19c;

const BTYPE_DURATION: u32 = 0x174;
const BTYPE_USER_STAYS_OUTSIDE: u32 = 0x194;
const BTYPE_WAIT_FOR_EVENT: u32 = 0x19a;
const BTYPE_HIDE_USER: u32 = 0x1a6;
const BTYPE_NO_ENTER_WALK: u32 = 0x1a7;
const BTYPE_NO_EXIT_WALK: u32 = 0x1a8;

const TILE_BUILDING_PRIMARY: u32 = 0x10;
const TILE_GRID_X: u32 = 0x34;
const TILE_GRID_Y: u32 = 0x38;
const TILE_GRID_Z: u32 = 0x3c;
const TILE_SLOPE_BYTE: u32 = 0x81;
const TILE_WATER_FLAGS_BYTE: u32 = 0x83;
const TILE_SIZE: u32 = 0x8c;

const WORLD_MAP_OFFSET: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const AIMGR_CLOCK: u32 = 0xec;

/// Vtable slot offsets on `BFEntityType` and `BFUnit`/`ZTUnit`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const UNIT_SLOT_CAN_SWIM: u32 = 0xbc;
const UNIT_SLOT_SET_VISIBLE: u32 = 0xcc;
const UNIT_SLOT_ON_ENTER_WATER: u32 = 0x138;
const UNIT_SLOT_GET_MOVE_COST: u32 = 0x160;
const UNIT_SLOT_CLEAR_GOAL: u32 = 0x174;
const UNIT_SLOT_CLEAR_GOAL_FLAG: u32 = 0x178;
const UNIT_SLOT_HAS_SPECIAL_ENTER_BS: u32 = 0x264;
const UNIT_SLOT_SET_ENTERING: u32 = 0x274;
const UNIT_SLOT_GET_SPECIAL_ENTER_BS: u32 = 0x2a0;
const UNIT_SLOT_ANIMATE_IN_BUILDING: u32 = 0x2b4;
const UNIT_SLOT_CHECK_BUILDING: u32 = 0x2e8;
const UNIT_SLOT_ON_BUILDING_DONE: u32 = 0x2ec;

/// Goal ids passed to `BFGoal::reset`.
const GOAL_BUILDING_ENTRANCE: i32 = 0x67;
const GOAL_BUILDING_EXIT: i32 = 0x69;
const GOAL_BUILDING_DO: i32 = 0x6a;
const GOAL_BUILDING_RETURN: i32 = 0x82;

/// Guest thought / zoo message ids.
const THOUGHT_BUILDING_FULL: u32 = 0x2803;
const MSG_GUEST_TRAPPED_IN_BUILDING: u32 = 0x284a;
const MSG_ANIMAL_TRAPPED_IN_BUILDING: u32 = 0x284b;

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

/// Calls `ZTUnit` vtable slot `+0x2e8(out_flag, check_flag)` and returns the building pointer (or `0`).
fn call_check_building(unit: u32, out_flag: &mut u8, check_flag: u32) -> u32 {
    call_unit_2(unit, UNIT_SLOT_CHECK_BUILDING, out_flag as *mut u8 as u32, check_flag)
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

/// Shared guest-thought + visited-site fallback used by `ZTGoalBuilding::complete` and `ZTGoalBuildingEnter::complete`
/// when `check_building` returned a building with `found == 0`.
fn notify_guest_building_unavailable(goal: BuildingGoal, building: u32) {
    let unit = goal.zt_unit();
    if unit == 0 || !entity_casts_to(unit, RVA_TAG_ZTGUEST) {
        return;
    }
    ZTGuest(unit).guest_thought(THOUGHT_BUILDING_FULL, building, 0);
    let unit = goal.zt_unit();
    let pos: [i32; 3] = [
        get_from_memory(unit + UNIT_TARGET_SUBPOS),
        get_from_memory(unit + UNIT_TARGET_SUBPOS + 4),
        get_from_memory(unit + UNIT_TARGET_SUBPOS + 8),
    ];
    let tile: u32 = get_from_memory(unit + UNIT_TARGET_TILE);
    if ZTUnit::is_fun_satisfier(tile, pos.as_ptr()) {
        let tile: u32 = get_from_memory(goal.zt_unit() + UNIT_TARGET_TILE);
        let x: u32 = get_from_memory(tile + TILE_GRID_X);
        let y: u32 = get_from_memory(tile + TILE_GRID_Y);
        let z: u32 = get_from_memory(tile + TILE_GRID_Z);
        ZTGuest(unit).add_visited_site(x, y, z);
    }
}

/// A building-use goal in vanilla memory, addressed by its raw pointer. All reads and writes are volatile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingGoal(pub u32);

impl BuildingGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0) }
    }

    fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }

    fn zt_unit(self) -> u32 {
        self.read(goal_offsets::ZT_UNIT)
    }

    /// Constructs any of the four building goals: `BFGoal` base init, class vtable, and `zt_unit` (`+0x14`).
    pub fn construct(self, class: BuildingGoalClass, unit: u32, id: i32) {
        self.as_goal().construct_subclass(class.vtable_rva(), unit, id);
        let zt_unit = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTUNIT) { unit } else { 0 };
        self.write(goal_offsets::ZT_UNIT, zt_unit);
    }

    /// Restores `BFGoal`'s vtable (in-place destructor).
    pub fn destruct(self) {
        self.as_goal().destruct_in_place();
    }

    // ---- ZTGoalBuilding (`0x66`) ------------------------------------------------------------------------------------

    /// `ZTGoalBuilding::complete` (`0x004a830c`).
    pub fn building_complete(self) {
        let mut found: u8 = 0;
        let building = call_check_building(self.zt_unit(), &mut found, 1);
        if building != 0 {
            if found != 0 {
                self.as_goal().virtual_reset(GOAL_BUILDING_ENTRANCE, 0, 0);
                let unit = self.zt_unit();
                let entity_type: u32 = get_from_memory(unit + ENTITY_TYPE);
                if entity_type != 0 {
                    let _ = type_casts_to(entity_type, RVA_TAG_ZTUNIT);
                }
                let unit = self.zt_unit();
                let default_val: u32 = get_from_memory(base() + RVA_SHOW_DEFAULT);
                save_to_memory(unit + UNIT_SHOW_TIMER, default_val);
                return;
            }
            notify_guest_building_unavailable(self, building);
        }
        call_unit_1(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL_FLAG, 0);
    }

    // ---- ZTGoalBuildingDo (`0x6a`) ----------------------------------------------------------------------------------

    /// `ZTGoalBuildingDo::checkDone` (`0x0042a1db`).
    pub fn do_check_done(self) {
        let aimgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
        let building = building_at_target(self.zt_unit());
        let btype = if building != 0 { get_from_memory::<u32>(building + ENTITY_TYPE) } else { 0 };
        if aimgr == 0 || btype == 0 {
            call_unit_1(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL_FLAG, 0);
            return;
        }
        let clock: i32 = get_from_memory(aimgr + AIMGR_CLOCK);
        let stamp: i32 = get_from_memory(self.zt_unit() + ENTITY_TIME_STAMP);
        let duration: i32 = get_from_memory(btype + BTYPE_DURATION);
        if clock.wrapping_sub(stamp) >= duration {
            let btype2: u32 = get_from_memory(building + ENTITY_TYPE);
            let animate_user = get_from_memory::<u8>(btype2 + BTYPE_USER_STAYS_OUTSIDE) == 0
                && get_from_memory::<u8>(btype2 + BTYPE_HIDE_USER) == 0;
            if !animate_user && get_from_memory::<u8>(btype + BTYPE_WAIT_FOR_EVENT) == 0 {
                self.as_goal().virtual_set_done(true);
                call_unit_0(self.zt_unit(), UNIT_SLOT_ON_BUILDING_DONE);
            }
        }
    }

    /// `ZTGoalBuildingDo::decide` (`0x0042a2b0`): looks up the target building and discards the result.
    pub fn do_decide(self) {
        let _ = building_at_target(self.zt_unit());
    }

    /// `ZTGoalBuildingDo::complete` (`0x0042aa41`).
    pub fn do_complete(self) {
        let mut found: u8 = 0;
        let building = call_check_building(self.zt_unit(), &mut found, 1);
        if building == 0 {
            call_unit_0(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL);
            return;
        }
        let btype: u32 = get_from_memory(building + ENTITY_TYPE);
        if get_from_memory::<u8>(btype + BTYPE_USER_STAYS_OUTSIDE) == 0 && get_from_memory::<u8>(btype + BTYPE_NO_EXIT_WALK) != 0 {
            unsafe { crate::gxmixer::clear_all(self.zt_unit() + ENTITY_MIXER) };
        }
        self.as_goal().virtual_reset(GOAL_BUILDING_EXIT, 0, 0);
    }

    // ---- ZTGoalBuildingEnter (`0x68`) -------------------------------------------------------------------------------

    /// `ZTGoalBuildingEnter::init` (`0x0042cc04`).
    pub fn enter_init(self) -> bool {
        call_unit_1(self.zt_unit(), UNIT_SLOT_SET_ENTERING, 1);
        true
    }

    /// `ZTGoalBuildingEnter::checkDone` (`0x0042a789`).
    pub fn enter_check_done(self) {
        if lcg_next().is_multiple_of(15) {
            let mut found: u8 = 0;
            let building = call_check_building(self.zt_unit(), &mut found, 1);
            if building == 0 {
                call_unit_0(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL);
                return;
            }
        }
        if self.as_goal().virtual_reached_target() {
            self.as_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalBuildingEnter::decide` (`0x0042a7cf`).
    pub fn enter_decide(self) {
        if self.as_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let mut grid_pos = [0i32; 3];
        unsafe { bfentity_get_grid_pos(self.zt_unit(), grid_pos.as_mut_ptr() as u32) };
        let building = building_at_target(self.zt_unit());
        if building != 0 {
            let btype: u32 = get_from_memory(building + ENTITY_TYPE);
            if get_from_memory::<u8>(btype + BTYPE_HIDE_USER) != 0 || get_from_memory::<u8>(btype + BTYPE_NO_ENTER_WALK) != 0 {
                self.as_goal().virtual_set_goal_target_pos(self.zt_unit() + ENTITY_POS);
                return;
            }
            let world: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
            let map = world + WORLD_MAP_OFFSET;
            let mut inside_pos = [0i32; 3];
            unsafe { bfentity_get_inside_pos(building, inside_pos.as_mut_ptr() as u32, grid_pos.as_ptr() as u32) };
            let map_w: i32 = get_from_memory(map + MAP_WIDTH);
            let map_h: i32 = get_from_memory(map + MAP_HEIGHT);
            if inside_pos[0] >= 0 && inside_pos[1] >= 0 && inside_pos[0] < map_w && inside_pos[1] < map_h {
                let tiles: u32 = get_from_memory(map + MAP_TILES);
                let target_tile = tiles + ((inside_pos[1] * map_w + inside_pos[0]) as u32) * TILE_SIZE;
                if target_tile != 0 {
                    let unit_tile = unsafe { bfentity_get_tile(self.zt_unit()) };
                    let dir = unsafe { BFMAP_GET_DIRECTION.hooked()(unit_tile as i32, target_tile as i32) };
                    let cost = call_unit_2(self.zt_unit(), UNIT_SLOT_GET_MOVE_COST, unit_tile, dir as u32) as i32;
                    let max_cost: i32 = get_from_memory(base() + RVA_MAX_PATH_COST);
                    if cost < max_cost {
                        save_to_memory::<u8>(self.zt_unit() + UNIT_BUILDING_EXIT_FLAG, 1);
                        if BFUnit(self.zt_unit()).get_path(inside_pos.as_ptr() as u32, 0) {
                            let went = if low_byte_bool(call_unit_0(self.zt_unit(), UNIT_SLOT_HAS_SPECIAL_ENTER_BS)) {
                                let name_ptr = call_unit_0(self.zt_unit(), UNIT_SLOT_GET_SPECIAL_ENTER_BS);
                                let copy = VanillaString::from_bytes(&object_bytes(name_ptr));
                                BFUnit(self.zt_unit()).go_to_dest(copy.as_ptr() as u32, 0, 1)
                            } else {
                                BFUnit(self.zt_unit()).go_to_dest_moving(false, 1)
                            };
                            if went {
                                return;
                            }
                        }
                    }
                }
            }
        }
        call_unit_1(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL_FLAG, 0);
    }

    /// `ZTGoalBuildingEnter::complete` (`0x0042cd39`).
    pub fn enter_complete(self) {
        call_unit_1(self.zt_unit(), UNIT_SLOT_SET_ENTERING, 0);
        let mut found: u8 = 0;
        let building = call_check_building(self.zt_unit(), &mut found, 1);
        if building != 0 {
            if found != 0 {
                let btype: u32 = get_from_memory(building + ENTITY_TYPE);
                let animate_user = get_from_memory::<u8>(btype + BTYPE_USER_STAYS_OUTSIDE) == 0
                    && get_from_memory::<u8>(btype + BTYPE_HIDE_USER) == 0;
                if animate_user {
                    call_unit_1(self.zt_unit(), UNIT_SLOT_ANIMATE_IN_BUILDING, building);
                } else {
                    let unit = self.zt_unit();
                    let slot = get_from_memory::<u8>(unit + UNIT_BUILDING_SLOT) as u32;
                    ZTBuilding(building).add_user(unit, slot);
                }
                unsafe { TargetList::of_unit(self.zt_unit()).clear(&mut VanillaPool) };
                self.as_goal().virtual_reset(GOAL_BUILDING_DO, 0, 0);
                return;
            }
            notify_guest_building_unavailable(self, building);
        }
        call_unit_1(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL_FLAG, 0);
    }

    // ---- ZTGoalBuildingExit (`0x69`) --------------------------------------------------------------------------------

    /// `ZTGoalBuildingExit::checkDone` (`0x0042a84f`).
    pub fn exit_check_done(self) {
        if lcg_next().is_multiple_of(15) {
            let mut found: u8 = 0;
            let building = call_check_building(self.zt_unit(), &mut found, 0);
            let tile = unsafe { bfentity_get_tile(self.zt_unit()) };
            let mut tile_building: u32 = get_from_memory(tile + TILE_BUILDING_PRIMARY);
            if tile_building != 0 && !entity_casts_to(tile_building, RVA_TAG_ZTBUILDING) {
                tile_building = 0;
            }
            if building == 0 {
                call_unit_0(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL);
                return;
            }
            if tile_building != 0 {
                if self.as_goal().virtual_reached_target() {
                    self.as_goal().virtual_set_done(true);
                }
                return;
            }
            let btype: u32 = get_from_memory(building + ENTITY_TYPE);
            if btype != 0 {
                let _ = type_casts_to(btype, RVA_TAG_ZTBUILDING);
            }
            self.as_goal().virtual_set_done(true);
            return;
        }
        if self.as_goal().virtual_reached_target() {
            self.as_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalBuildingExit::decide` (`0x0042a899`).
    pub fn exit_decide(self) {
        if self.as_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let mut succeeded = false;
        let mut blocked = false;
        let unit_tile = unsafe { bfentity_get_tile(self.zt_unit()) };
        let building = building_at_target(self.zt_unit());
        if building != 0 {
            let btype: u32 = get_from_memory(building + ENTITY_TYPE);
            if get_from_memory::<u8>(btype + BTYPE_NO_EXIT_WALK) != 0 || get_from_memory::<u8>(btype + BTYPE_HIDE_USER) != 0 {
                self.as_goal().virtual_set_goal_tile(unit_tile);
                return;
            }
            let raw_slot: u8 = get_from_memory(self.zt_unit() + UNIT_BUILDING_SLOT);
            let slot = if raw_slot == 0xff { 0 } else { raw_slot as u32 };
            let entrances = ZTBuilding(building).slot_entrances(slot);
            let world: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
            let map = world.wrapping_add(WORLD_MAP_OFFSET);
            if !entrances.is_empty() && map != 0 {
                let idx = (lcg_next() as i32 % entrances.len() as i32) as usize;
                let world_pos = entrances[idx];
                let grid_x = world_to_tile(world_pos[0]);
                let grid_y = world_to_tile(world_pos[1]);
                let grid_z = world_pos[2].div_euclid(16);
                let target_grid = [grid_x, grid_y, grid_z];
                let target_tile = unsafe { BFMAP_GET_TILE_AT.hooked()(map as *const u32, grid_x, grid_y) } as u32;
                if target_tile != 0 {
                    let dir = unsafe { BFMAP_GET_DIRECTION.hooked()(unit_tile as i32, target_tile as i32) };
                    let cost = call_unit_2(self.zt_unit(), UNIT_SLOT_GET_MOVE_COST, unit_tile, dir as u32) as i32;
                    let max_cost: i32 = get_from_memory(base() + RVA_MAX_PATH_COST);
                    let basic_ok = cost < max_cost
                        && low_byte_bool(unsafe { IS_IN_ZOO.hooked()(target_tile as *const u32, 0) })
                        && unsafe { IS_CLEAR_FOR_WALK_BY.hooked()(target_tile as *const u32, self.zt_unit() as *const u32) };
                    if !basic_ok {
                        blocked = true;
                    } else {
                        let unit = self.zt_unit();
                        let water_blocked = (get_from_memory::<u8>(target_tile + TILE_WATER_FLAGS_BYTE) & 0x3) != 0;
                        let can_step = if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTANIMAL) {
                            let slope = get_from_memory::<u8>(target_tile + TILE_SLOPE_BYTE);
                            let slope_ok = slope == 0
                                || matches!(slope, 0x41 | 0x50 | 0x14 | 0x05)
                                || get_from_memory::<i32>(unit + UNIT_STEEP_CLIMB_LIMIT) < 4;
                            if !slope_ok {
                                false
                            } else {
                                low_byte_bool(call_unit_0(unit, UNIT_SLOT_CAN_SWIM)) || !water_blocked
                            }
                        } else {
                            !water_blocked
                        };
                        if !can_step {
                            blocked = true;
                        } else {
                            save_to_memory::<u8>(self.zt_unit() + UNIT_BUILDING_EXIT_FLAG, 1);
                            if BFUnit(self.zt_unit()).get_path(target_grid.as_ptr() as u32, 0)
                                && BFUnit(self.zt_unit()).go_to_dest_moving(false, 1)
                            {
                                save_to_memory::<i32>(self.zt_unit() + ENTITY_DIRECTION, dir);
                                if (get_from_memory::<u8>(target_tile + TILE_WATER_FLAGS_BYTE) & 0x3) != 0 {
                                    call_unit_0(self.zt_unit(), UNIT_SLOT_ON_ENTER_WATER);
                                }
                                self.as_goal().virtual_set_goal_target_grid_pos(target_grid.as_ptr() as u32);
                                succeeded = true;
                            }
                        }
                    }
                }
            }
            if succeeded {
                return;
            }
        }
        save_to_memory::<u8>(self.zt_unit() + UNIT_BUILDING_EXIT_FLAG, 1);
        if building != 0 && blocked {
            let unit = self.zt_unit();
            if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTGUEST) && get_from_memory::<i32>(building + BUILDING_EXIT_BLOCKED_FLAG) <= 0 {
                ZTUnit(unit).f_zoo_message_entity(MSG_GUEST_TRAPPED_IN_BUILDING, 2, building, 0);
            } else if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTANIMAL) {
                ZTUnit(unit).f_zoo_message_entity(MSG_ANIMAL_TRAPPED_IN_BUILDING, 2, building, 0);
            }
        }
    }

    /// `ZTGoalBuildingExit::complete` (`0x0042dddf`).
    pub fn exit_complete(self) {
        save_to_memory::<u8>(self.zt_unit() + UNIT_BUILDING_EXIT_FLAG, 0);
        let building = building_at_target(self.zt_unit());
        let unit = self.zt_unit();
        let slot: u8 = get_from_memory(unit + UNIT_BUILDING_SLOT);
        if slot != 0xff && building != 0 {
            if get_from_memory::<u32>(building + BUILDING_SLOT_LIST_HEAD) != 0 {
                if !ZTBuilding(building).remove_user(unit, false) {
                    let unit = self.zt_unit();
                    let slot = get_from_memory::<u8>(unit + UNIT_BUILDING_SLOT) as u32;
                    ZTBuilding(building).exit_via_exit(unit, slot);
                }
            } else {
                ZTBuilding(building).exit_via_exit(unit, slot as u32);
            }
        }
        call_unit_1(self.zt_unit(), UNIT_SLOT_SET_VISIBLE, 1);
        call_unit_0(self.zt_unit(), UNIT_SLOT_CLEAR_GOAL);
        let unit = self.zt_unit();
        if unit != 0 && entity_casts_to(unit, RVA_TAG_ZTGUEST) {
            if low_byte_bool(call_unit_0(unit, UNIT_SLOT_HAS_SPECIAL_ENTER_BS)) {
                let building_id = if building != 0 { get_from_memory::<i32>(building + ENTITY_ID) } else { 0 };
                self.as_goal().virtual_reset(GOAL_BUILDING_RETURN, building_id, 0);
                unsafe { crate::gxmixer::clear_all(unit + ENTITY_MIXER) };
            } else {
                save_to_memory::<u8>(unit + GUEST_EXITED_BUILDING, 1);
            }
        }
    }
}

#[detour_mod]
mod building_detours {
    use super::*;

    #[detour(BUILDING_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BuildingGoal(this as u32).construct(BuildingGoalClass::Building, unit as u32, id);
        this
    }

    #[detour(BUILDING_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        BuildingGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(BUILDING_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        BuildingGoalClass::Building.goal_type()
    }

    #[detour(BUILDING_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        BuildingGoal(this as u32).building_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalBuilding::ZTGoalBuilding", super::BUILDING_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuilding::~ZTGoalBuilding", super::BUILDING_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuilding::getType", super::BUILDING_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalBuilding::complete", super::BUILDING_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::BUILDING_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::BUILDING_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::BUILDING_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::BUILDING_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod do_detours {
    use super::*;

    #[detour(DO_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BuildingGoal(this as u32).construct(BuildingGoalClass::Do, unit as u32, id);
        this
    }

    #[detour(DO_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        BuildingGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(DO_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        BuildingGoalClass::Do.goal_type()
    }

    #[detour(DO_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        BuildingGoal(this as u32).do_check_done();
    }

    #[detour(DO_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        BuildingGoal(this as u32).do_decide();
    }

    #[detour(DO_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        BuildingGoal(this as u32).do_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalBuildingDo::ZTGoalBuildingDo", super::DO_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingDo::~ZTGoalBuildingDo", super::DO_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingDo::getType", super::DO_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalBuildingDo::checkDone", super::DO_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalBuildingDo::decide", super::DO_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalBuildingDo::complete", super::DO_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::DO_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::DO_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::DO_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::DO_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::DO_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::DO_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod enter_detours {
    use super::*;

    #[detour(ENTER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BuildingGoal(this as u32).construct(BuildingGoalClass::Enter, unit as u32, id);
        this
    }

    #[detour(ENTER_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        BuildingGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(ENTER_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        BuildingGoalClass::Enter.goal_type()
    }

    #[detour(ENTER_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        BuildingGoal(this as u32).enter_init()
    }

    #[detour(ENTER_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        BuildingGoal(this as u32).enter_check_done();
    }

    #[detour(ENTER_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        BuildingGoal(this as u32).enter_decide();
    }

    #[detour(ENTER_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        BuildingGoal(this as u32).enter_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalBuildingEnter::ZTGoalBuildingEnter", super::ENTER_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingEnter::~ZTGoalBuildingEnter", super::ENTER_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingEnter::getType", super::ENTER_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalBuildingEnter::init", super::ENTER_INIT_DETOUR.is_enabled()),
                ("ZTGoalBuildingEnter::checkDone", super::ENTER_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalBuildingEnter::decide", super::ENTER_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalBuildingEnter::complete", super::ENTER_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::ENTER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::ENTER_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::ENTER_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::ENTER_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::ENTER_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::ENTER_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::ENTER_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod exit_detours {
    use super::*;

    #[detour(EXIT_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        BuildingGoal(this as u32).construct(BuildingGoalClass::Exit, unit as u32, id);
        this
    }

    #[detour(EXIT_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        BuildingGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(EXIT_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        BuildingGoalClass::Exit.goal_type()
    }

    #[detour(EXIT_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        BuildingGoal(this as u32).exit_check_done();
    }

    #[detour(EXIT_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        BuildingGoal(this as u32).exit_decide();
    }

    #[detour(EXIT_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        BuildingGoal(this as u32).exit_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalBuildingExit::ZTGoalBuildingExit", super::EXIT_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingExit::~ZTGoalBuildingExit", super::EXIT_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalBuildingExit::getType", super::EXIT_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalBuildingExit::checkDone", super::EXIT_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalBuildingExit::decide", super::EXIT_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalBuildingExit::complete", super::EXIT_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::EXIT_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::EXIT_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::EXIT_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::EXIT_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::EXIT_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::EXIT_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { building_detours::init_detours() } {
        error!("Failed to initialise ZTGoalBuilding detours: {e:?}");
    }
    if let Err(e) = unsafe { do_detours::init_detours() } {
        error!("Failed to initialise ZTGoalBuildingDo detours: {e:?}");
    }
    if let Err(e) = unsafe { enter_detours::init_detours() } {
        error!("Failed to initialise ZTGoalBuildingEnter detours: {e:?}");
    }
    if let Err(e) = unsafe { exit_detours::init_detours() } {
        error!("Failed to initialise ZTGoalBuildingExit detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(building_detours::test_real::status());
        out.extend(do_detours::test_real::status());
        out.extend(enter_detours::test_real::status());
        out.extend(exit_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw() -> BuildingGoal {
        let ptr = unsafe { OPERATOR_NEW.original()(GOAL_SIZE) } as u32;
        for offset in (0..GOAL_SIZE).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        BuildingGoal(ptr)
    }

    pub(crate) fn free_raw(goal: BuildingGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: BuildingGoalClass, unit: u32, id: i32) -> BuildingGoal {
        let goal = allocate_raw();
        let _ = match class {
            BuildingGoalClass::Building => building_detours::test_real::constructor(goal.0, unit, id),
            BuildingGoalClass::Do => do_detours::test_real::constructor(goal.0, unit, id),
            BuildingGoalClass::Enter => enter_detours::test_real::constructor(goal.0, unit, id),
            BuildingGoalClass::Exit => exit_detours::test_real::constructor(goal.0, unit, id),
        };
        goal
    }

    pub(crate) fn build_port(class: BuildingGoalClass, unit: u32, id: i32) -> BuildingGoal {
        let goal = allocate_raw();
        goal.construct(class, unit, id);
        goal
    }

    pub(crate) fn real_destruct(class: BuildingGoalClass, goal: BuildingGoal, flags: u8) -> u32 {
        match class {
            BuildingGoalClass::Building => building_detours::test_real::destructor(goal.0, flags),
            BuildingGoalClass::Do => do_detours::test_real::destructor(goal.0, flags),
            BuildingGoalClass::Enter => enter_detours::test_real::destructor(goal.0, flags),
            BuildingGoalClass::Exit => exit_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: BuildingGoalClass, goal: BuildingGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                BuildingGoalClass::Building => BUILDING_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                BuildingGoalClass::Do => DO_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                BuildingGoalClass::Enter => ENTER_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                BuildingGoalClass::Exit => EXIT_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_get_type(class: BuildingGoalClass, goal: BuildingGoal) -> i32 {
        match class {
            BuildingGoalClass::Building => building_detours::test_real::get_type(goal.0),
            BuildingGoalClass::Do => do_detours::test_real::get_type(goal.0),
            BuildingGoalClass::Enter => enter_detours::test_real::get_type(goal.0),
            BuildingGoalClass::Exit => exit_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_building_complete(goal: BuildingGoal) {
        building_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_do_check_done(goal: BuildingGoal) {
        do_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_do_decide(goal: BuildingGoal) {
        do_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_do_complete(goal: BuildingGoal) {
        do_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_enter_init(goal: BuildingGoal) -> bool {
        enter_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_enter_check_done(goal: BuildingGoal) {
        enter_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_enter_decide(goal: BuildingGoal) {
        enter_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_enter_complete(goal: BuildingGoal) {
        enter_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_exit_check_done(goal: BuildingGoal) {
        exit_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_exit_decide(goal: BuildingGoal) {
        exit_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_exit_complete(goal: BuildingGoal) {
        exit_detours::test_real::complete(goal.0);
    }
}
