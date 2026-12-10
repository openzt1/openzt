//! `ZTGoalLadderBaseInside`, `ZTGoalLadderBaseOutside`, `ZTGoalLadderDownInside`, `ZTGoalLadderDownOutside`,
//! `ZTGoalLadderUpInside`, and `ZTGoalLadderUpOutside`:
//! the six ladder sub-goals (`0x17`, `0x16`, `0x1d`, `0x15`, `0x1c`, `0x14`), all `BFSubGoal` subclasses built by
//! `ZTGoalFactory::createSub`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place.
//! - All six classes are `0x18` bytes: `BFSubGoal` header (`+0x00..+0x10`) + `zt_unit` (`+0x14`, `ZTUnit*` or `0`).

use openzt_detour::{
    generated::{
        bfentity::CLEAR_BS as BFENTITY_CLEAR_BS,
        bfmap::{GET_DIRECTION_0 as BFMAP_GET_DIRECTION, MOVE_ENTITY as BFMAP_MOVE_ENTITY},
        zthabitat::{GET_GATE_TILE_IN, GET_GATE_TILE_OUT},
        ztgoalladderbaseinside::{
            CHECK_DONE as BASE_INSIDE_CHECK_DONE, COMPLETE as BASE_INSIDE_COMPLETE, CONSTRUCTOR as BASE_INSIDE_CONSTRUCTOR,
            DECIDE as BASE_INSIDE_DECIDE, GET_TYPE as BASE_INSIDE_GET_TYPE, INIT as BASE_INSIDE_INIT,
        },
        ztgoalladderbaseoutside::{
            CHECK_DONE as BASE_OUTSIDE_CHECK_DONE, COMPLETE as BASE_OUTSIDE_COMPLETE, CONSTRUCTOR as BASE_OUTSIDE_CONSTRUCTOR,
            DECIDE as BASE_OUTSIDE_DECIDE, GET_TYPE as BASE_OUTSIDE_GET_TYPE, INIT as BASE_OUTSIDE_INIT,
        },
        ztgoalladderdowninside::{
            ABORT as DOWN_INSIDE_ABORT, CHECK_DONE as DOWN_INSIDE_CHECK_DONE, COMPLETE as DOWN_INSIDE_COMPLETE,
            CONSTRUCTOR as DOWN_INSIDE_CONSTRUCTOR, DECIDE as DOWN_INSIDE_DECIDE, GET_TYPE as DOWN_INSIDE_GET_TYPE,
            INIT as DOWN_INSIDE_INIT,
        },
        ztgoalladderdownoutside::{
            ABORT as DOWN_OUTSIDE_ABORT, CHECK_DONE as DOWN_OUTSIDE_CHECK_DONE, COMPLETE as DOWN_OUTSIDE_COMPLETE,
            CONSTRUCTOR as DOWN_OUTSIDE_CONSTRUCTOR, DECIDE as DOWN_OUTSIDE_DECIDE, GET_TYPE as DOWN_OUTSIDE_GET_TYPE,
            INIT as DOWN_OUTSIDE_INIT,
        },
        ztgoalladderupinside::{
            CHECK_DONE as UP_INSIDE_CHECK_DONE, COMPLETE as UP_INSIDE_COMPLETE, CONSTRUCTOR as UP_INSIDE_CONSTRUCTOR,
            DECIDE as UP_INSIDE_DECIDE, GET_TYPE as UP_INSIDE_GET_TYPE, INIT as UP_INSIDE_INIT,
        },
        ztgoalladderupoutside::{
            ABORT as UP_OUTSIDE_ABORT, CHECK_DONE as UP_OUTSIDE_CHECK_DONE, COMPLETE as UP_OUTSIDE_COMPLETE,
            CONSTRUCTOR as UP_OUTSIDE_CONSTRUCTOR, DECIDE as UP_OUTSIDE_DECIDE, GET_TYPE as UP_OUTSIDE_GET_TYPE,
            INIT as UP_OUTSIDE_INIT,
        },
        zttankexhibit::{
            GET_LADDER_BASE_INSIDE_POS, GET_LADDER_BASE_OUTSIDE_POS, GET_LADDER_TOP_INSIDE_POS, GET_LADDER_TOP_OUTSIDE_POS,
            GET_PLATFORM_POS, GET_WATER_LEVEL,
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
    vanilla_string::VanillaString,
};

/// All four ladder sub-goals are `0x18` bytes (`BFSubGoal` + `ZTUnit*` at `+0x14`).
pub const LADDER_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Local `FunctionDef` overrides for the six scalar-deleting destructors whose return type was mistyped as `()` in
/// `generated.rs` (their tail helpers return `this` in `EAX`). Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const BASE_INSIDE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_a37c);
const BASE_OUTSIDE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_addc);
const DOWN_INSIDE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_b64f);
const DOWN_OUTSIDE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_a46c);
const UP_INSIDE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_b31a);
const UP_OUTSIDE_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef::new(0x0049_b001);

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`/`BFSubGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTUnit*`, or `0` when the unit does not cast to `ZTUnit`.
    pub const ZT_UNIT: u32 = 0x14;
}

/// The six ladder sub-goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadderGoalClass {
    BaseInside,
    BaseOutside,
    DownInside,
    DownOutside,
    UpInside,
    UpOutside,
}

impl LadderGoalClass {
    pub const ALL: [LadderGoalClass; 6] = [
        LadderGoalClass::BaseInside,
        LadderGoalClass::BaseOutside,
        LadderGoalClass::DownInside,
        LadderGoalClass::DownOutside,
        LadderGoalClass::UpInside,
        LadderGoalClass::UpOutside,
    ];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            LadderGoalClass::BaseInside => 0x0023_321c,
            LadderGoalClass::BaseOutside => 0x0023_3904,
            LadderGoalClass::DownInside => 0x0023_5780,
            LadderGoalClass::DownOutside => 0x0023_5670,
            LadderGoalClass::UpInside => 0x0023_56f8,
            LadderGoalClass::UpOutside => 0x0023_55e8,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            LadderGoalClass::BaseInside => 0x17,
            LadderGoalClass::BaseOutside => 0x16,
            LadderGoalClass::DownInside => 0x1d,
            LadderGoalClass::DownOutside => 0x15,
            LadderGoalClass::UpInside => 0x1c,
            LadderGoalClass::UpOutside => 0x14,
        }
    }
}

/// Global RVAs.
const GLOBAL_ZTHABITATMGR_RVA: u32 = 0x0023_805c;

/// Class-tag RVAs passed to `BFEntityType::isCastClass` (vtable slot `+0x1c`).
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

/// Entity / unit / tile / habitat field offsets.
const ENTITY_POS_X: u32 = 0x114;
const ENTITY_POS_Y: u32 = 0x118;
const ENTITY_POS_Z: u32 = 0x11c;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_DIRECTION: u32 = 0x12c;
const UNIT_GOAL_ID: u32 = 0x170;
const UNIT_MOVEMENT_STATE: u32 = 0x1bc;
const UNIT_HABITAT_ID: u32 = 0x234;

const TILE_GRID_X: u32 = 0x34;
const TILE_GRID_Y: u32 = 0x38;
const TILE_GRID_Z: u32 = 0x3c;

const HABITAT_WATER_LEVEL: u32 = 0x188;
const HABITAT_MGR_COLUMNS: u32 = 0x28;

/// Vtable slot offsets on `BFEntityType`, `ZTHabitat`, and `BFUnit`/`ZTUnit`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const HABITAT_SLOT_IS_TANK: u32 = 0x20;
const UNIT_SLOT_UPDATE_STATE: u32 = 0x84;
const UNIT_SLOT_ON_LADDER_ABORT: u32 = 0x13c;
const UNIT_SLOT_SET_DEST_POS: u32 = 0x1a4;
const UNIT_SLOT_GET_HABITAT_BY_ID: u32 = 0x248;
const UNIT_SLOT_GET_CURRENT_TANK: u32 = 0x250;
const UNIT_SLOT_IS_IN_TANK: u32 = 0x268;
const UNIT_SLOT_GET_SWIM_STATE: u32 = 0x2c8;
const UNIT_SLOT_ON_LADDER_PATH_FAILED: u32 = 0x310;

/// Goal / sub-goal IDs used in transitions.
const GOAL_TANK_EXIT: i32 = 0x7f;
const GOAL_WATER_DROWN: i32 = 0x84;
const SUBGOAL_LADDER_UP_OUTSIDE: i32 = 0x14;
const SUBGOAL_LADDER_DOWN_OUTSIDE: i32 = 0x15;
const SUBGOAL_LADDER_UP_INSIDE: i32 = 0x1c;

fn zoo_base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn is_cast_class(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    let check = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { check(entity_type, zoo_base() + tag_rva) })
}

fn habitat_is_tank(habitat: u32) -> bool {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, HABITAT_SLOT_IS_TANK) };
    low_byte_bool(unsafe { f(habitat) })
}

fn unit_get_current_tank(unit: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, UNIT_SLOT_GET_CURRENT_TANK) };
    unsafe { f(unit, 0) }
}

fn unit_get_habitat_by_id(unit: u32) -> u32 {
    let hab_id: u32 = get_from_memory(unit + UNIT_HABITAT_ID);
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(unit, UNIT_SLOT_GET_HABITAT_BY_ID) };
    unsafe { f(unit, hab_id) }
}

fn unit_is_in_tank(unit: u32) -> bool {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, UNIT_SLOT_IS_IN_TANK) };
    low_byte_bool(unsafe { f(unit) })
}

fn unit_get_swim_state(unit: u32) -> i32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(unit, UNIT_SLOT_GET_SWIM_STATE) };
    unsafe { f(unit) }
}

fn unit_set_dest_pos(unit: u32, pos: &[i32; 3]) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, UNIT_SLOT_SET_DEST_POS) };
    unsafe { f(unit, pos.as_ptr() as u32) };
}

fn unit_on_ladder_path_failed(unit: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, UNIT_SLOT_ON_LADDER_PATH_FAILED) };
    unsafe { f(unit) };
}

fn unit_update_state(unit: u32, flag: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, UNIT_SLOT_UPDATE_STATE) };
    unsafe { f(unit, flag) };
}

fn unit_on_ladder_abort(unit: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(unit, UNIT_SLOT_ON_LADDER_ABORT) };
    unsafe { f(unit) };
}

fn get_gate_tile_in(habitat: u32) -> u32 {
    unsafe { GET_GATE_TILE_IN.hooked()(habitat as *const u32) as u32 }
}

fn get_gate_tile_out(habitat: u32) -> u32 {
    unsafe { GET_GATE_TILE_OUT.hooked()(habitat as *const u32) as u32 }
}

fn tank_at_tile(tile: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    let mgr: u32 = get_from_memory(zoo_base() + GLOBAL_ZTHABITATMGR_RVA);
    let gx: i32 = get_from_memory(tile + TILE_GRID_X);
    let gy: i32 = get_from_memory(tile + TILE_GRID_Y);
    let columns: u32 = get_from_memory(mgr + HABITAT_MGR_COLUMNS);
    let row: u32 = get_from_memory(columns.wrapping_add((gx as u32).wrapping_mul(0xc)));
    let hab: u32 = get_from_memory(row.wrapping_add((gy as u32).wrapping_mul(0x28)));
    if hab != 0 && habitat_is_tank(hab) {
        hab
    } else {
        0
    }
}

/// Handle over a live ladder sub-goal object in vanilla memory.
#[derive(Clone, Copy, Debug)]
pub struct LadderGoal(pub u32);

impl LadderGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn zt_unit(self) -> u32 {
        get_from_memory(self.0 + goal_offsets::ZT_UNIT)
    }

    fn construct(self, class: LadderGoalClass, unit: u32, id: i32) {
        self.as_goal().construct_subclass(class.vtable_rva(), unit, id);
        let stored_unit: u32 = get_from_memory(self.0 + goal_offsets::UNIT);
        let zt_unit = if stored_unit != 0 && is_cast_class(stored_unit, RVA_TAG_ZTUNIT) {
            stored_unit
        } else {
            0
        };
        save_to_memory(self.0 + goal_offsets::ZT_UNIT, zt_unit);
    }

    // ---- ZTGoalLadderBaseInside (0x17) ------------------------------------------------------------------------------

    pub fn base_inside_init(self) -> bool {
        unit_is_in_tank(self.zt_unit())
    }

    pub fn base_inside_check_done(self) {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        if self.as_goal().virtual_reached_target() {
            let gate_in = get_gate_tile_in(hab);
            let unit_tile = unsafe { bfentity_get_tile(unit) };
            if unit_tile == gate_in {
                self.as_goal().virtual_set_done(true);
            } else {
                self.as_goal().virtual_clear_target();
            }
        }
    }

    pub fn base_inside_decide(self) {
        if self.as_goal().virtual_has_target() {
            return;
        }
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }

        let gate_in = get_gate_tile_in(hab);
        let unit_tile = unsafe { bfentity_get_tile(unit) };
        let grid_pos: [i32; 3] = if unit_tile == gate_in {
            let mut tmp = [0i32; 3];
            unsafe { bfentity_get_grid_pos(unit, tmp.as_mut_ptr() as u32) };
            tmp
        } else {
            let gx: i32 = get_from_memory(gate_in + TILE_GRID_X);
            let gy: i32 = get_from_memory(gate_in + TILE_GRID_Y);
            let gz: i32 = get_from_memory(gate_in + TILE_GRID_Z);
            let water_level: i32 = get_from_memory(hab + HABITAT_WATER_LEVEL);
            [gx, gy, gz.wrapping_add(water_level)]
        };

        if BFUnit(unit).get_path(grid_pos.as_ptr() as u32, 1) && BFUnit(unit).go_to_dest_sub(false) {
            return;
        }

        self.as_goal().virtual_clear();
        let unit_after = self.zt_unit();
        if unit_after != 0 && is_cast_class(unit_after, RVA_TAG_ZTGUEST) {
            self.as_goal().virtual_reset(GOAL_WATER_DROWN, 0, 0);
        }
    }

    pub fn base_inside_complete(self) {
        let unit = self.zt_unit();
        if unit_get_swim_state(unit) != 2 {
            self.as_goal().virtual_reset_sub_target(SUBGOAL_LADDER_UP_INSIDE, 0, 0);
            return;
        }
        let goal_id: i32 = get_from_memory(unit + UNIT_GOAL_ID);
        if goal_id == GOAL_TANK_EXIT {
            self.as_goal().virtual_reset_sub_target(SUBGOAL_LADDER_DOWN_OUTSIDE, 0, 0);
        } else {
            self.as_goal().virtual_clear();
        }
    }

    // ---- ZTGoalLadderBaseOutside (0x16) -----------------------------------------------------------------------------

    pub fn base_outside_init(self) -> bool {
        let hab = unit_get_habitat_by_id(self.zt_unit());
        hab != 0 && habitat_is_tank(hab)
    }

    pub fn base_outside_check_done(self) {
        if !self.as_goal().virtual_reached_target() {
            return;
        }
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        let gate_out = get_gate_tile_out(hab);
        let unit_tile = unsafe { bfentity_get_tile(unit) };
        if unit_tile == gate_out {
            self.as_goal().virtual_set_done(true);
        } else {
            self.as_goal().virtual_clear_target();
        }
    }

    pub fn base_outside_decide(self) {
        if self.as_goal().virtual_has_target() {
            return;
        }
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        let gate_out = get_gate_tile_out(hab);
        if gate_out != 0 {
            let mut grid_pos = [
                get_from_memory::<i32>(gate_out + TILE_GRID_X),
                get_from_memory::<i32>(gate_out + TILE_GRID_Y),
                get_from_memory::<i32>(gate_out + TILE_GRID_Z),
            ];
            let tank = tank_at_tile(gate_out);
            if tank != 0 {
                let water_level = unsafe { GET_WATER_LEVEL.hooked()(tank as *const u32) } as i32;
                grid_pos[2] = grid_pos[2].wrapping_add(water_level);
            }
            if BFUnit(unit).get_path(grid_pos.as_ptr() as u32, 1) && BFUnit(unit).go_to_dest_sub(false) {
                return;
            }
        }
        unit_on_ladder_path_failed(self.zt_unit());
    }

    pub fn base_outside_complete(self) {
        self.as_goal().virtual_reset_sub_target(SUBGOAL_LADDER_UP_OUTSIDE, 0, 0);
    }

    // ---- ZTGoalLadderDownInside (0x1d) ------------------------------------------------------------------------------

    pub fn down_inside_init(self) -> bool {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            return false;
        }
        let gate_in = get_gate_tile_in(hab);
        let gate_out = get_gate_tile_out(hab);
        let dir = unsafe { BFMAP_GET_DIRECTION.hooked()(gate_in as i32, gate_out as i32) };

        let mut top_pos = [0i32; 3];
        unsafe { GET_LADDER_TOP_INSIDE_POS.hooked()(hab as *const u32, top_pos.as_mut_ptr()) };
        unsafe { BFMAP_MOVE_ENTITY.hooked()(unit as *const u32, top_pos.as_ptr() as *const glam::IVec3) };

        let unit = self.zt_unit();
        save_to_memory(unit + ENTITY_DIRECTION, dir);
        save_to_memory(unit + UNIT_MOVEMENT_STATE, 1u32);
        true
    }

    pub fn down_inside_abort(self) {
        save_to_memory(self.zt_unit() + UNIT_MOVEMENT_STATE, 3u32);
    }

    pub fn down_inside_check_done(self) {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        if self.as_goal().virtual_reached_target() {
            let mut base_pos = [0i32; 3];
            unsafe { GET_LADDER_BASE_INSIDE_POS.hooked()(hab as *const u32, base_pos.as_mut_ptr()) };
            let water_level: i32 = get_from_memory(hab + HABITAT_WATER_LEVEL);
            let target_z = base_pos[2].wrapping_add(water_level.wrapping_shl(4));
            let unit_z: i32 = get_from_memory(self.zt_unit() + ENTITY_POS_Z);
            if unit_z > target_z {
                self.as_goal().virtual_clear_target();
            } else {
                self.as_goal().virtual_set_done(true);
            }
        } else {
            let gate_in = get_gate_tile_in(hab);
            let unit_tile = unsafe { bfentity_get_tile(unit) };
            if gate_in != unit_tile {
                self.as_goal().virtual_clear();
            }
        }
    }

    pub fn down_inside_decide(self) {
        if self.as_goal().virtual_has_target() {
            return;
        }
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        let mut base_pos = [0i32; 3];
        unsafe { GET_LADDER_BASE_INSIDE_POS.hooked()(hab as *const u32, base_pos.as_mut_ptr()) };
        let water_level: i32 = get_from_memory(hab + HABITAT_WATER_LEVEL);
        base_pos[2] = base_pos[2].wrapping_add(water_level.wrapping_shl(4));

        unit_set_dest_pos(unit, &base_pos);
        let climb_down = VanillaString::new("bClimbDown");
        BFUnit(self.zt_unit()).go_to_dest_sub_named(&climb_down as *const VanillaString as u32, 0, 1);
    }

    pub fn down_inside_complete(self) {
        unsafe { BFENTITY_CLEAR_BS.hooked()(self.zt_unit() as *const u32) };
        self.as_goal().virtual_clear();
    }

    // ---- ZTGoalLadderDownOutside (0x15) -----------------------------------------------------------------------------

    pub fn down_outside_init(self) -> bool {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            return false;
        }
        let gate_in = get_gate_tile_in(hab);
        let gate_out = get_gate_tile_out(hab);
        let dir = unsafe { BFMAP_GET_DIRECTION.hooked()(gate_out as i32, gate_in as i32) };

        let mut top_pos = [0i32; 3];
        unsafe { GET_LADDER_TOP_OUTSIDE_POS.hooked()(hab as *const u32, top_pos.as_mut_ptr()) };
        unsafe { BFMAP_MOVE_ENTITY.hooked()(unit as *const u32, top_pos.as_ptr() as *const glam::IVec3) };

        let unit = self.zt_unit();
        save_to_memory(unit + ENTITY_DIRECTION, dir);
        save_to_memory(unit + UNIT_MOVEMENT_STATE, 1u32);
        true
    }

    pub fn down_outside_abort(self) {
        let unit = self.zt_unit();
        save_to_memory(unit + UNIT_MOVEMENT_STATE, 2u32);
        unit_update_state(self.zt_unit(), 1);
        unit_on_ladder_abort(self.zt_unit());
    }

    pub fn down_outside_check_done(self) {
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab == 0 || !habitat_is_tank(hab) {
            self.as_goal().virtual_clear();
            return;
        }
        if self.as_goal().virtual_reached_target() {
            let mut base_pos = [0i32; 3];
            unsafe { GET_LADDER_BASE_OUTSIDE_POS.hooked()(hab as *const u32, base_pos.as_mut_ptr()) };
            let mut target_buf = [0i32; 3];
            let target_ptr = self.as_goal().virtual_get_goal_target_pos(target_buf.as_mut_ptr() as u32);
            let target_pos: [i32; 3] = get_from_memory(target_ptr);
            if target_pos == base_pos {
                self.as_goal().virtual_set_done(true);
            } else {
                self.as_goal().virtual_clear_target();
            }
        } else {
            let gate_out = get_gate_tile_out(hab);
            let unit_tile = unsafe { bfentity_get_tile(unit) };
            if gate_out != unit_tile {
                self.as_goal().virtual_clear();
            }
        }
    }

    pub fn down_outside_decide(self) {
        if self.as_goal().virtual_has_target() {
            return;
        }
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab == 0 || !habitat_is_tank(hab) {
            self.as_goal().virtual_clear();
            return;
        }
        let mut base_pos = [0i32; 3];
        unsafe { GET_LADDER_BASE_OUTSIDE_POS.hooked()(hab as *const u32, base_pos.as_mut_ptr()) };

        unit_set_dest_pos(unit, &base_pos);
        let climb_down = VanillaString::new("bClimbDown");
        BFUnit(self.zt_unit()).go_to_dest_sub_named(&climb_down as *const VanillaString as u32, 0, 1);
    }

    pub fn down_outside_complete(self) {
        unsafe { BFENTITY_CLEAR_BS.hooked()(self.zt_unit() as *const u32) };
        self.as_goal().virtual_clear();
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab != 0 {
            let mut pos = [
                get_from_memory::<i32>(unit + ENTITY_POS_X),
                get_from_memory::<i32>(unit + ENTITY_POS_Y),
                get_from_memory::<i32>(unit + ENTITY_POS_Z),
            ];
            let tile = unsafe { bfentity_get_tile(unit) };
            let water_level: i32 = get_from_memory(hab + HABITAT_WATER_LEVEL);
            let tile_z: i32 = get_from_memory(tile + TILE_GRID_Z);
            let min_z = water_level.wrapping_add(tile_z).wrapping_shl(4);
            if min_z > pos[2] {
                pos[2] = min_z;
                unsafe { BFMAP_MOVE_ENTITY.hooked()(self.zt_unit() as *const u32, pos.as_ptr() as *const glam::IVec3) };
            }
        }
    }

    // ---- ZTGoalLadderUpInside (0x1c) --------------------------------------------------------------------------------

    pub fn up_inside_init(self) -> bool {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            return false;
        }
        let mut pos = [0i32; 3];
        unsafe { GET_LADDER_BASE_INSIDE_POS.hooked()(hab as *const u32, pos.as_mut_ptr()) };
        // Vanilla `.asm` overwrites `pos.z` with the unit's current `pos.z` (`unit + 0x11c`) before moving.
        let unit = self.zt_unit();
        pos[2] = get_from_memory(unit + ENTITY_POS_Z);
        unsafe { BFMAP_MOVE_ENTITY.hooked()(unit as *const u32, pos.as_ptr() as *const glam::IVec3) };

        let gate_in = get_gate_tile_in(hab);
        let gate_out = get_gate_tile_out(hab);
        let dir = unsafe { BFMAP_GET_DIRECTION.hooked()(gate_in as i32, gate_out as i32) };

        let unit = self.zt_unit();
        save_to_memory(unit + ENTITY_DIRECTION, dir);
        save_to_memory(unit + UNIT_MOVEMENT_STATE, 1u32);
        true
    }

    pub fn up_inside_check_done(self) {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        if self.as_goal().virtual_reached_target() {
            let mut top_pos = [0i32; 3];
            unsafe { GET_LADDER_TOP_INSIDE_POS.hooked()(hab as *const u32, top_pos.as_mut_ptr()) };
            let mut target_buf = [0i32; 3];
            let target_ptr = self.as_goal().virtual_get_goal_target_pos(target_buf.as_mut_ptr() as u32);
            let target_pos: [i32; 3] = get_from_memory(target_ptr);
            if target_pos == top_pos {
                self.as_goal().virtual_set_done(true);
            } else {
                self.as_goal().virtual_clear_target();
            }
        } else {
            let gate_in = get_gate_tile_in(hab);
            let unit_tile = unsafe { bfentity_get_tile(unit) };
            if gate_in != unit_tile {
                self.as_goal().virtual_clear();
            }
        }
    }

    pub fn up_inside_decide(self) {
        if self.as_goal().virtual_has_target() {
            return;
        }
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        let mut top_pos = [0i32; 3];
        unsafe { GET_LADDER_TOP_INSIDE_POS.hooked()(hab as *const u32, top_pos.as_mut_ptr()) };
        unit_set_dest_pos(unit, &top_pos);
        let climb_up = VanillaString::new("bClimbUp");
        BFUnit(self.zt_unit()).go_to_dest_sub_named(&climb_up as *const VanillaString as u32, 0, 1);
    }

    pub fn up_inside_complete(self) {
        let unit = self.zt_unit();
        let hab = unit_get_current_tank(unit);
        if hab == 0 {
            self.as_goal().virtual_clear();
            return;
        }
        let goal_id: i32 = get_from_memory(self.zt_unit() + UNIT_GOAL_ID);
        if goal_id == GOAL_TANK_EXIT {
            self.as_goal().virtual_reset_sub_target(SUBGOAL_LADDER_DOWN_OUTSIDE, 0, 0);
            return;
        }
        unsafe { BFENTITY_CLEAR_BS.hooked()(self.zt_unit() as *const u32) };
        self.as_goal().virtual_clear();
    }

    // ---- ZTGoalLadderUpOutside (0x14) -------------------------------------------------------------------------------

    pub fn up_outside_init(self) -> bool {
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab == 0 || !habitat_is_tank(hab) {
            return false;
        }
        let mut pos = [0i32; 3];
        unsafe { GET_LADDER_BASE_OUTSIDE_POS.hooked()(hab as *const u32, pos.as_mut_ptr()) };
        unsafe { BFMAP_MOVE_ENTITY.hooked()(self.zt_unit() as *const u32, pos.as_ptr() as *const glam::IVec3) };

        let gate_in = get_gate_tile_in(hab);
        let gate_out = get_gate_tile_out(hab);
        let dir = unsafe { BFMAP_GET_DIRECTION.hooked()(gate_out as i32, gate_in as i32) };

        let unit = self.zt_unit();
        save_to_memory(unit + ENTITY_DIRECTION, dir);
        save_to_memory(unit + UNIT_MOVEMENT_STATE, 1u32);
        true
    }

    pub fn up_outside_abort(self) {
        let unit = self.zt_unit();
        if unit_is_in_tank(unit) {
            save_to_memory(self.zt_unit() + UNIT_MOVEMENT_STATE, 3u32);
            unit_on_ladder_abort(self.zt_unit());
        } else {
            save_to_memory(self.zt_unit() + UNIT_MOVEMENT_STATE, 2u32);
            unit_update_state(self.zt_unit(), 1);
            unit_on_ladder_abort(self.zt_unit());
        }
    }

    pub fn up_outside_check_done(self) {
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab == 0 || !habitat_is_tank(hab) {
            self.as_goal().virtual_clear();
            return;
        }
        if self.as_goal().virtual_reached_target() {
            let mut top_pos = [0i32; 3];
            unsafe { GET_LADDER_TOP_OUTSIDE_POS.hooked()(hab as *const u32, top_pos.as_mut_ptr()) };
            let mut target_buf = [0i32; 3];
            let target_ptr = self.as_goal().virtual_get_goal_target_pos(target_buf.as_mut_ptr() as u32);
            let target_pos: [i32; 3] = get_from_memory(target_ptr);
            if target_pos == top_pos {
                self.as_goal().virtual_set_done(true);
            } else {
                self.as_goal().virtual_clear_target();
            }
        } else {
            let gate_out = get_gate_tile_out(hab);
            let unit_tile = unsafe { bfentity_get_tile(unit) };
            if gate_out != unit_tile {
                self.as_goal().virtual_clear();
            }
        }
    }

    pub fn up_outside_decide(self) {
        if self.as_goal().virtual_has_target() {
            return;
        }
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab == 0 || !habitat_is_tank(hab) {
            self.as_goal().virtual_clear();
            return;
        }
        let mut top_pos = [0i32; 3];
        unsafe { GET_LADDER_TOP_OUTSIDE_POS.hooked()(hab as *const u32, top_pos.as_mut_ptr()) };
        unit_set_dest_pos(unit, &top_pos);
        let climb_up = VanillaString::new("bClimbUp");
        BFUnit(self.zt_unit()).go_to_dest_sub_named(&climb_up as *const VanillaString as u32, 0, 1);
    }

    pub fn up_outside_complete(self) {
        let unit = self.zt_unit();
        let hab = unit_get_habitat_by_id(unit);
        if hab != 0 && habitat_is_tank(hab) {
            let mut platform_pos = [0i32; 3];
            unsafe { GET_PLATFORM_POS.hooked()(hab as *const u32, platform_pos.as_mut_ptr()) };
            unsafe { BFMAP_MOVE_ENTITY.hooked()(self.zt_unit() as *const u32, platform_pos.as_ptr() as *const glam::IVec3) };
            unsafe { BFENTITY_CLEAR_BS.hooked()(self.zt_unit() as *const u32) };
            self.as_goal().virtual_clear();
            return;
        }
        self.as_goal().virtual_clear();
    }
}

#[detour_mod]
mod base_inside_detours {
    use super::*;

    #[detour(BASE_INSIDE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        LadderGoal(this as u32).construct(LadderGoalClass::BaseInside, unit as u32, id);
        this
    }

    #[detour(BASE_INSIDE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        LadderGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(BASE_INSIDE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        LadderGoalClass::BaseInside.goal_type()
    }

    #[detour(BASE_INSIDE_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        LadderGoal(this as u32).base_inside_init()
    }

    #[detour(BASE_INSIDE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        LadderGoal(this as u32).base_inside_check_done();
    }

    #[detour(BASE_INSIDE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        LadderGoal(this as u32).base_inside_decide();
    }

    #[detour(BASE_INSIDE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        LadderGoal(this as u32).base_inside_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalLadderBaseInside::ZTGoalLadderBaseInside", super::BASE_INSIDE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseInside::~ZTGoalLadderBaseInside", super::BASE_INSIDE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseInside::getType", super::BASE_INSIDE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseInside::init", super::BASE_INSIDE_INIT_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseInside::checkDone", super::BASE_INSIDE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseInside::decide", super::BASE_INSIDE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseInside::complete", super::BASE_INSIDE_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::BASE_INSIDE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::BASE_INSIDE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::BASE_INSIDE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::BASE_INSIDE_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::BASE_INSIDE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::BASE_INSIDE_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::BASE_INSIDE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod base_outside_detours {
    use super::*;

    #[detour(BASE_OUTSIDE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        LadderGoal(this as u32).construct(LadderGoalClass::BaseOutside, unit as u32, id);
        this
    }

    #[detour(BASE_OUTSIDE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        LadderGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(BASE_OUTSIDE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        LadderGoalClass::BaseOutside.goal_type()
    }

    #[detour(BASE_OUTSIDE_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        LadderGoal(this as u32).base_outside_init()
    }

    #[detour(BASE_OUTSIDE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        LadderGoal(this as u32).base_outside_check_done();
    }

    #[detour(BASE_OUTSIDE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        LadderGoal(this as u32).base_outside_decide();
    }

    #[detour(BASE_OUTSIDE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        LadderGoal(this as u32).base_outside_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalLadderBaseOutside::ZTGoalLadderBaseOutside", super::BASE_OUTSIDE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseOutside::~ZTGoalLadderBaseOutside", super::BASE_OUTSIDE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseOutside::getType", super::BASE_OUTSIDE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseOutside::init", super::BASE_OUTSIDE_INIT_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseOutside::checkDone", super::BASE_OUTSIDE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseOutside::decide", super::BASE_OUTSIDE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalLadderBaseOutside::complete", super::BASE_OUTSIDE_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::BASE_OUTSIDE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::BASE_OUTSIDE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::BASE_OUTSIDE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::BASE_OUTSIDE_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::BASE_OUTSIDE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::BASE_OUTSIDE_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::BASE_OUTSIDE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod down_inside_detours {
    use super::*;

    #[detour(DOWN_INSIDE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        LadderGoal(this as u32).construct(LadderGoalClass::DownInside, unit as u32, id);
        this
    }

    #[detour(DOWN_INSIDE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        LadderGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(DOWN_INSIDE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        LadderGoalClass::DownInside.goal_type()
    }

    #[detour(DOWN_INSIDE_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        LadderGoal(this as u32).down_inside_init()
    }

    #[detour(DOWN_INSIDE_ABORT)]
    unsafe extern "thiscall" fn abort(this: *const u32) {
        LadderGoal(this as u32).down_inside_abort();
    }

    #[detour(DOWN_INSIDE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        LadderGoal(this as u32).down_inside_check_done();
    }

    #[detour(DOWN_INSIDE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        LadderGoal(this as u32).down_inside_decide();
    }

    #[detour(DOWN_INSIDE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        LadderGoal(this as u32).down_inside_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalLadderDownInside::ZTGoalLadderDownInside", super::DOWN_INSIDE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderDownInside::~ZTGoalLadderDownInside", super::DOWN_INSIDE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderDownInside::getType", super::DOWN_INSIDE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalLadderDownInside::init", super::DOWN_INSIDE_INIT_DETOUR.is_enabled()),
                ("ZTGoalLadderDownInside::abort", super::DOWN_INSIDE_ABORT_DETOUR.is_enabled()),
                ("ZTGoalLadderDownInside::checkDone", super::DOWN_INSIDE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalLadderDownInside::decide", super::DOWN_INSIDE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalLadderDownInside::complete", super::DOWN_INSIDE_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::DOWN_INSIDE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::DOWN_INSIDE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::DOWN_INSIDE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::DOWN_INSIDE_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn abort(this: u32) {
            unsafe { super::DOWN_INSIDE_ABORT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::DOWN_INSIDE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::DOWN_INSIDE_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::DOWN_INSIDE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod down_outside_detours {
    use super::*;

    #[detour(DOWN_OUTSIDE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        LadderGoal(this as u32).construct(LadderGoalClass::DownOutside, unit as u32, id);
        this
    }

    #[detour(DOWN_OUTSIDE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        LadderGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(DOWN_OUTSIDE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        LadderGoalClass::DownOutside.goal_type()
    }

    #[detour(DOWN_OUTSIDE_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        LadderGoal(this as u32).down_outside_init()
    }

    #[detour(DOWN_OUTSIDE_ABORT)]
    unsafe extern "thiscall" fn abort(this: *const u32) {
        LadderGoal(this as u32).down_outside_abort();
    }

    #[detour(DOWN_OUTSIDE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        LadderGoal(this as u32).down_outside_check_done();
    }

    #[detour(DOWN_OUTSIDE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        LadderGoal(this as u32).down_outside_decide();
    }

    #[detour(DOWN_OUTSIDE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        LadderGoal(this as u32).down_outside_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalLadderDownOutside::ZTGoalLadderDownOutside", super::DOWN_OUTSIDE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderDownOutside::~ZTGoalLadderDownOutside", super::DOWN_OUTSIDE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderDownOutside::getType", super::DOWN_OUTSIDE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalLadderDownOutside::init", super::DOWN_OUTSIDE_INIT_DETOUR.is_enabled()),
                ("ZTGoalLadderDownOutside::abort", super::DOWN_OUTSIDE_ABORT_DETOUR.is_enabled()),
                ("ZTGoalLadderDownOutside::checkDone", super::DOWN_OUTSIDE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalLadderDownOutside::decide", super::DOWN_OUTSIDE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalLadderDownOutside::complete", super::DOWN_OUTSIDE_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::DOWN_OUTSIDE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::DOWN_OUTSIDE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::DOWN_OUTSIDE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::DOWN_OUTSIDE_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn abort(this: u32) {
            unsafe { super::DOWN_OUTSIDE_ABORT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::DOWN_OUTSIDE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::DOWN_OUTSIDE_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::DOWN_OUTSIDE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod up_inside_detours {
    use super::*;

    #[detour(UP_INSIDE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        LadderGoal(this as u32).construct(LadderGoalClass::UpInside, unit as u32, id);
        this
    }

    #[detour(UP_INSIDE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        LadderGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(UP_INSIDE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        LadderGoalClass::UpInside.goal_type()
    }

    #[detour(UP_INSIDE_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        LadderGoal(this as u32).up_inside_init()
    }

    #[detour(UP_INSIDE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        LadderGoal(this as u32).up_inside_check_done();
    }

    #[detour(UP_INSIDE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        LadderGoal(this as u32).up_inside_decide();
    }

    #[detour(UP_INSIDE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        LadderGoal(this as u32).up_inside_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalLadderUpInside::ZTGoalLadderUpInside", super::UP_INSIDE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderUpInside::~ZTGoalLadderUpInside", super::UP_INSIDE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderUpInside::getType", super::UP_INSIDE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalLadderUpInside::init", super::UP_INSIDE_INIT_DETOUR.is_enabled()),
                ("ZTGoalLadderUpInside::checkDone", super::UP_INSIDE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalLadderUpInside::decide", super::UP_INSIDE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalLadderUpInside::complete", super::UP_INSIDE_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::UP_INSIDE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::UP_INSIDE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::UP_INSIDE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::UP_INSIDE_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::UP_INSIDE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::UP_INSIDE_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::UP_INSIDE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod up_outside_detours {
    use super::*;

    #[detour(UP_OUTSIDE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        LadderGoal(this as u32).construct(LadderGoalClass::UpOutside, unit as u32, id);
        this
    }

    #[detour(UP_OUTSIDE_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        LadderGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(UP_OUTSIDE_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        LadderGoalClass::UpOutside.goal_type()
    }

    #[detour(UP_OUTSIDE_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        LadderGoal(this as u32).up_outside_init()
    }

    #[detour(UP_OUTSIDE_ABORT)]
    unsafe extern "thiscall" fn abort(this: *const u32) {
        LadderGoal(this as u32).up_outside_abort();
    }

    #[detour(UP_OUTSIDE_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        LadderGoal(this as u32).up_outside_check_done();
    }

    #[detour(UP_OUTSIDE_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        LadderGoal(this as u32).up_outside_decide();
    }

    #[detour(UP_OUTSIDE_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        LadderGoal(this as u32).up_outside_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalLadderUpOutside::ZTGoalLadderUpOutside", super::UP_OUTSIDE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderUpOutside::~ZTGoalLadderUpOutside", super::UP_OUTSIDE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalLadderUpOutside::getType", super::UP_OUTSIDE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalLadderUpOutside::init", super::UP_OUTSIDE_INIT_DETOUR.is_enabled()),
                ("ZTGoalLadderUpOutside::abort", super::UP_OUTSIDE_ABORT_DETOUR.is_enabled()),
                ("ZTGoalLadderUpOutside::checkDone", super::UP_OUTSIDE_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalLadderUpOutside::decide", super::UP_OUTSIDE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalLadderUpOutside::complete", super::UP_OUTSIDE_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::UP_OUTSIDE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::UP_OUTSIDE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::UP_OUTSIDE_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::UP_OUTSIDE_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn abort(this: u32) {
            unsafe { super::UP_OUTSIDE_ABORT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::UP_OUTSIDE_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::UP_OUTSIDE_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::UP_OUTSIDE_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { base_inside_detours::init_detours() } {
        error!("Failed to initialise ZTGoalLadderBaseInside detours: {e:?}");
    }
    if let Err(e) = unsafe { base_outside_detours::init_detours() } {
        error!("Failed to initialise ZTGoalLadderBaseOutside detours: {e:?}");
    }
    if let Err(e) = unsafe { down_inside_detours::init_detours() } {
        error!("Failed to initialise ZTGoalLadderDownInside detours: {e:?}");
    }
    if let Err(e) = unsafe { down_outside_detours::init_detours() } {
        error!("Failed to initialise ZTGoalLadderDownOutside detours: {e:?}");
    }
    if let Err(e) = unsafe { up_inside_detours::init_detours() } {
        error!("Failed to initialise ZTGoalLadderUpInside detours: {e:?}");
    }
    if let Err(e) = unsafe { up_outside_detours::init_detours() } {
        error!("Failed to initialise ZTGoalLadderUpOutside detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(base_inside_detours::test_real::status());
        out.extend(base_outside_detours::test_real::status());
        out.extend(down_inside_detours::test_real::status());
        out.extend(down_outside_detours::test_real::status());
        out.extend(up_inside_detours::test_real::status());
        out.extend(up_outside_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw() -> LadderGoal {
        let ptr = unsafe { OPERATOR_NEW.original()(LADDER_GOAL_SIZE) } as u32;
        for offset in (0..LADDER_GOAL_SIZE).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        LadderGoal(ptr)
    }

    pub(crate) fn free_raw(goal: LadderGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: LadderGoalClass, unit: u32, id: i32) -> LadderGoal {
        let goal = allocate_raw();
        let _ = match class {
            LadderGoalClass::BaseInside => base_inside_detours::test_real::constructor(goal.0, unit, id),
            LadderGoalClass::BaseOutside => base_outside_detours::test_real::constructor(goal.0, unit, id),
            LadderGoalClass::DownInside => down_inside_detours::test_real::constructor(goal.0, unit, id),
            LadderGoalClass::DownOutside => down_outside_detours::test_real::constructor(goal.0, unit, id),
            LadderGoalClass::UpInside => up_inside_detours::test_real::constructor(goal.0, unit, id),
            LadderGoalClass::UpOutside => up_outside_detours::test_real::constructor(goal.0, unit, id),
        };
        goal
    }

    pub(crate) fn build_port(class: LadderGoalClass, unit: u32, id: i32) -> LadderGoal {
        let goal = allocate_raw();
        goal.construct(class, unit, id);
        goal
    }

    pub(crate) fn real_destruct(class: LadderGoalClass, goal: LadderGoal, flags: u8) -> u32 {
        match class {
            LadderGoalClass::BaseInside => base_inside_detours::test_real::destructor(goal.0, flags),
            LadderGoalClass::BaseOutside => base_outside_detours::test_real::destructor(goal.0, flags),
            LadderGoalClass::DownInside => down_inside_detours::test_real::destructor(goal.0, flags),
            LadderGoalClass::DownOutside => down_outside_detours::test_real::destructor(goal.0, flags),
            LadderGoalClass::UpInside => up_inside_detours::test_real::destructor(goal.0, flags),
            LadderGoalClass::UpOutside => up_outside_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: LadderGoalClass, goal: LadderGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                LadderGoalClass::BaseInside => BASE_INSIDE_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                LadderGoalClass::BaseOutside => BASE_OUTSIDE_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                LadderGoalClass::DownInside => DOWN_INSIDE_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                LadderGoalClass::DownOutside => DOWN_OUTSIDE_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                LadderGoalClass::UpInside => UP_INSIDE_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                LadderGoalClass::UpOutside => UP_OUTSIDE_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_get_type(class: LadderGoalClass, goal: LadderGoal) -> i32 {
        match class {
            LadderGoalClass::BaseInside => base_inside_detours::test_real::get_type(goal.0),
            LadderGoalClass::BaseOutside => base_outside_detours::test_real::get_type(goal.0),
            LadderGoalClass::DownInside => down_inside_detours::test_real::get_type(goal.0),
            LadderGoalClass::DownOutside => down_outside_detours::test_real::get_type(goal.0),
            LadderGoalClass::UpInside => up_inside_detours::test_real::get_type(goal.0),
            LadderGoalClass::UpOutside => up_outside_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_base_inside_init(goal: LadderGoal) -> bool {
        base_inside_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_base_inside_check_done(goal: LadderGoal) {
        base_inside_detours::test_real::check_done(goal.0);
    }
    pub(crate) fn real_base_inside_decide(goal: LadderGoal) {
        base_inside_detours::test_real::decide(goal.0);
    }
    pub(crate) fn real_base_inside_complete(goal: LadderGoal) {
        base_inside_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_base_outside_init(goal: LadderGoal) -> bool {
        base_outside_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_base_outside_check_done(goal: LadderGoal) {
        base_outside_detours::test_real::check_done(goal.0);
    }
    pub(crate) fn real_base_outside_decide(goal: LadderGoal) {
        base_outside_detours::test_real::decide(goal.0);
    }
    pub(crate) fn real_base_outside_complete(goal: LadderGoal) {
        base_outside_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_down_inside_init(goal: LadderGoal) -> bool {
        down_inside_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_down_inside_abort(goal: LadderGoal) {
        down_inside_detours::test_real::abort(goal.0);
    }
    pub(crate) fn real_down_inside_check_done(goal: LadderGoal) {
        down_inside_detours::test_real::check_done(goal.0);
    }
    pub(crate) fn real_down_inside_decide(goal: LadderGoal) {
        down_inside_detours::test_real::decide(goal.0);
    }
    pub(crate) fn real_down_inside_complete(goal: LadderGoal) {
        down_inside_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_down_outside_init(goal: LadderGoal) -> bool {
        down_outside_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_down_outside_abort(goal: LadderGoal) {
        down_outside_detours::test_real::abort(goal.0);
    }
    pub(crate) fn real_down_outside_check_done(goal: LadderGoal) {
        down_outside_detours::test_real::check_done(goal.0);
    }
    pub(crate) fn real_down_outside_decide(goal: LadderGoal) {
        down_outside_detours::test_real::decide(goal.0);
    }
    pub(crate) fn real_down_outside_complete(goal: LadderGoal) {
        down_outside_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_up_inside_init(goal: LadderGoal) -> bool {
        up_inside_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_up_inside_check_done(goal: LadderGoal) {
        up_inside_detours::test_real::check_done(goal.0);
    }
    pub(crate) fn real_up_inside_decide(goal: LadderGoal) {
        up_inside_detours::test_real::decide(goal.0);
    }
    pub(crate) fn real_up_inside_complete(goal: LadderGoal) {
        up_inside_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_up_outside_init(goal: LadderGoal) -> bool {
        up_outside_detours::test_real::init(goal.0)
    }
    pub(crate) fn real_up_outside_abort(goal: LadderGoal) {
        up_outside_detours::test_real::abort(goal.0);
    }
    pub(crate) fn real_up_outside_check_done(goal: LadderGoal) {
        up_outside_detours::test_real::check_done(goal.0);
    }
    pub(crate) fn real_up_outside_decide(goal: LadderGoal) {
        up_outside_detours::test_real::decide(goal.0);
    }
    pub(crate) fn real_up_outside_complete(goal: LadderGoal) {
        up_outside_detours::test_real::complete(goal.0);
    }
}
