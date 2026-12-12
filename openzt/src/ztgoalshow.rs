//! Marine-show goals (`ZTGoalGoToShow`, `ZTGoalReturnFromShow`, `ZTGoalConductShow`, `ZTGoalTrickFood`),
//! all `0x18` bytes (`BFGoal`/`BFSubGoal` + unit pointer at `+0x14`) built by `ZTGoalFactory::create` / `createSub`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through
//! their vtables, so each class keeps its layout (`0x18` bytes) and vtable and the Rust bodies run in place.

use glam::IVec3;
use openzt_detour::{
    generated::{
        bfaimgr::F_RANDOM_WALK as BFAIMGR_F_RANDOM_WALK,
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        bfmap::{
            GET_DIRECTION_0 as BFMAP_GET_DIRECTION, GET_NEIGHBOR_0 as BFMAP_GET_NEIGHBOR,
            MOVE_ENTITY as BFMAP_MOVE_ENTITY, TILE_TO_WORLD as BFMAP_TILE_TO_WORLD,
        },
        bftile::SNAP_TO_EDGE as BFTILE_SNAP_TO_EDGE,
        bfuimgr::DISPLAY_MESSAGE_1 as BFUIMGR_DISPLAY_MESSAGE_1,
        bfunit::{
            FACE_AWAY_FROM_TILE as BFUNIT_FACE_AWAY_FROM_TILE, GET_PATH_0 as BFUNIT_GET_PATH_POS,
            GO_TO_DEST_1 as BFUNIT_GO_TO_DEST_MOVING,
        },
        ztanimal::GET_HOME_HABITAT as ZTANIMAL_GET_HOME_HABITAT,
        ztgoalconductshow::{
            ABORT as CONDUCT_SHOW_ABORT, CHECK_DONE as CONDUCT_SHOW_CHECK_DONE, COMPLETE as CONDUCT_SHOW_COMPLETE,
            CONSTRUCTOR as CONDUCT_SHOW_CONSTRUCTOR, GET_TYPE as CONDUCT_SHOW_GET_TYPE, INIT as CONDUCT_SHOW_INIT,
        },
        ztgoalgotoshow::{
            CHECK_DONE as GO_TO_SHOW_CHECK_DONE, COMPLETE as GO_TO_SHOW_COMPLETE,
            CONSTRUCTOR as GO_TO_SHOW_CONSTRUCTOR, DECIDE as GO_TO_SHOW_DECIDE, GET_TYPE as GO_TO_SHOW_GET_TYPE,
        },
        ztgoalreturnfromshow::{
            COMPLETE as RETURN_FROM_SHOW_COMPLETE, CONSTRUCTOR as RETURN_FROM_SHOW_CONSTRUCTOR,
            DECIDE as RETURN_FROM_SHOW_DECIDE, GET_TYPE as RETURN_FROM_SHOW_GET_TYPE,
        },
        ztgoaltrickfood::{
            COMPLETE as TRICK_FOOD_COMPLETE, CONSTRUCTOR as TRICK_FOOD_CONSTRUCTOR, DECIDE as TRICK_FOOD_DECIDE,
            GET_TYPE as TRICK_FOOD_GET_TYPE,
        },
        zthabitat::{
            ADD_SHOW_UNIT as ZTHABITAT_ADD_SHOW_UNIT, GET_GATE_TILE_IN as ZTHABITAT_GET_GATE_TILE_IN,
            GET_GATE_TILE_OUT as ZTHABITAT_GET_GATE_TILE_OUT,
            GET_GATE_TILE_PASS_IN as ZTHABITAT_GET_GATE_TILE_PASS_IN,
            GET_SHOW_PORTAL as ZTHABITAT_GET_SHOW_PORTAL, IS_SHOW_NEIGHBOR as ZTHABITAT_IS_SHOW_NEIGHBOR,
            IS_SHOW_STOPPED as ZTHABITAT_IS_SHOW_STOPPED,
        },
        ztshow::DO_KEEPER_EVENT_1 as ZTSHOW_DO_KEEPER_EVENT,
        ztshowinfo::REMOVE_UNIT as ZTSHOWINFO_REMOVE_UNIT,
        ztshowmgr::GET_SHOW_INFO as ZTSHOWMGR_GET_SHOW_INFO,
        zttankexhibit::GET_PLATFORM_POS as ZTTANKEXHIBIT_GET_PLATFORM_POS,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::VanillaString,
    ztaimgr::target_list::{TargetList, VanillaPool},
};

/// Both goals are `0x18` bytes (`BFGoal` + `ZTAnimal*` at `+0x14`).
pub const SHOW_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Vtable RVAs (`va - 0x00400000`).
pub const GO_TO_SHOW_VTABLE_RVA: u32 = 0x0023_4184;
pub const RETURN_FROM_SHOW_VTABLE_RVA: u32 = 0x0023_40fc;
pub const CONDUCT_SHOW_VTABLE_RVA: u32 = 0x0023_3d44;
pub const TRICK_FOOD_VTABLE_RVA: u32 = 0x0023_3cbc;

/// Goal type IDs returned by `getType()`.
pub const GO_TO_SHOW_GOAL_TYPE: i32 = 0x85; // 133
pub const RETURN_FROM_SHOW_GOAL_TYPE: i32 = 0x86; // 134
pub const CONDUCT_SHOW_GOAL_TYPE: i32 = 0x13; // 19 (sub-goal)
pub const TRICK_FOOD_GOAL_TYPE: i32 = 0x7d; // 125

/// Local `FunctionDef` overrides for functions mistyped in `generated.rs`.
/// All have been retyped in Ghidra (`/zoo.exe`); remove once `generated.rs` is regenerated.
const GO_TO_SHOW_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x005a_3104);
const RETURN_FROM_SHOW_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x005a_36d1);
const CONDUCT_SHOW_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x005a_3168);
const TRICK_FOOD_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x005a_6c78);
const FORMAT_DOUBLE_ARG: FunctionDef<
    unsafe extern "cdecl" fn(*mut VanillaString, u32, *const u8, *const u8) -> *mut VanillaString,
> = FunctionDef::new(0x0060_69e8);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTAnimal*`, or `0` if `unit` is null or not a `ZTAnimal`.
    pub const ANIMAL: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_GLOBAL_BFUIMGR: u32 = 0x0023_8de0;
const RVA_GLOBAL_ZTSHOWMGR: u32 = 0x0023_9008;

/// Entity / unit / animal / habitat / tile / show-info field offsets.
const WORLDMGR_MAP_OFFSET: u32 = 0x8;
const HABITATMGR_GRID_28: u32 = 0x28;

const TILE_X_34: u32 = 0x34;
const TILE_Y_38: u32 = 0x38;
const TILE_Z_3C: u32 = 0x3c;

const ENTITY_NAME_CSTR_108: u32 = 0x108;
const ENTITY_ID_124: u32 = 0x124;
const ENTITY_TYPE_128: u32 = 0x128;
const ENTITY_ROTATION_12C: u32 = 0x12c;

const UNIT_FLAG_20D: u32 = 0x20d;
const UNIT_GOAL_TILE_234: u32 = 0x234;
const ANIMAL_GOING_TO_SHOW_24F: u32 = 0x24f;
const ANIMAL_RETURNING_FROM_SHOW_250: u32 = 0x250;
const ANIMAL_SHOW_STAGE_252: u32 = 0x252;
const ANIMAL_SHOW_ID_254: u32 = 0x254;
const ANIMAL_TRICK_FOOD_TILE_38C: u32 = 0x38c;

const HABITAT_IS_SHOW_FLAG_04: u32 = 0x4;
const HABITAT_TILES_HEAD_40: u32 = 0x40;
const HABITAT_NAME_CSTR_154: u32 = 0x154;
const HABITAT_TANK_DEPTH_188: u32 = 0x188;

const SHOW_INFO_SHOW_04: u32 = 0x4;
const SHOW_INFO_ID_70: u32 = 0x70;
const SHOW_INFO_TANK_A0: u32 = 0xa0;

/// UI message string IDs for portal failure notifications.
const MSG_PORTAL_FAILED: u32 = 0x2afc;
const MSG_PORTAL_FAILED_BUSY: u32 = 0x2afd;
const MSG_PRIORITY: i32 = 2;

/// Show-arrival and trick-food event IDs.
const SHOW_MSG_ID: u32 = 0x271b;
const KEEPER_EVENT_TRICK_FOOD: u32 = 0x271f;
const KEEPER_SHOW_ACTIVE_STATE: i32 = 2;
const TRICK_FOOD_NEED_DELTAS: [i32; 6] = [10, 10, -10, 0, 0, 0];

/// Vtable slot offsets.
const ENTITY_SLOT_HANDLE_MSG: u32 = 0x0;
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const ENTITY_TYPE_SLOT_GET_TYPE_ID_20: u32 = 0x20;
const HABITAT_SLOT_IS_TANK: u32 = 0x20;
const UNIT_SLOT_UPDATE_ANIM_13C: u32 = 0x13c;
const UNIT_SLOT_CLEAR_GOAL_174: u32 = 0x174;
const UNIT_SLOT_SET_ANIM_1B0: u32 = 0x1b0;
const ANIMAL_SLOT_ADJUST_NEEDS_1FC: u32 = 0x1fc;
const ANIMAL_SLOT_SET_SHOW_STATE_20C: u32 = 0x20c;
const UNIT_SLOT_GET_HABITAT: u32 = 0x24c;
const ANIMAL_SLOT_TRICK_FOOD_FAILED_2C0: u32 = 0x2c0;
const ANIMAL_SLOT_SHOW_FAILED_2C4: u32 = 0x2c4;
const KEEPER_SLOT_GET_SHOW_STATE_2C8: u32 = 0x2c8;
const UNIT_SLOT_SET_GOAL_TILE: u32 = 0x2d8;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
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

fn construct_animal_goal(this: u32, unit: u32, goal_id: i32, vtable_rva: u32) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.construct_subclass(vtable_rva, unit, goal_id);
    let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
    let animal = if entity_casts_to(stored_unit, RVA_TAG_ZTANIMAL) { stored_unit } else { 0 };
    save_to_memory(this + goal_offsets::ANIMAL, animal);
    this
}

fn destruct_animal_goal(this: u32, flags: u8) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.scalar_deleting_destruct(flags) as u32
}

fn habitat_at_tile(tile: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    let hab_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR);
    if hab_mgr == 0 {
        return 0;
    }
    let grid = get_from_memory::<u32>(hab_mgr + HABITATMGR_GRID_28);
    if grid == 0 {
        return 0;
    }
    let x = get_from_memory::<u32>(tile + TILE_X_34);
    let y = get_from_memory::<u32>(tile + TILE_Y_38);
    let col = get_from_memory::<u32>(grid + x * 0xc);
    if col == 0 {
        return 0;
    }
    get_from_memory::<u32>(col + y * 0x28)
}

fn habitat_is_tank(habitat: u32) -> bool {
    if habitat == 0 {
        return false;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(habitat, HABITAT_SLOT_IS_TANK) };
    low_byte_bool(unsafe { f(habitat) })
}

fn unit_get_habitat(unit: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit, UNIT_SLOT_GET_HABITAT) };
    unsafe { f(unit) }
}

fn unit_set_goal_tile(unit: u32, tile: u32, flag: u32) {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(unit, UNIT_SLOT_SET_GOAL_TILE) };
    unsafe { f(unit, tile, flag) };
}

/// Grid Z coordinate of the swim level in a tank exhibit: `(first_tile.z or 0) + tank.depth - 2`.
fn tank_swim_grid_z(tank: u32) -> i32 {
    let head = get_from_memory::<u32>(tank + HABITAT_TILES_HEAD_40);
    let first_tile = if head != 0 {
        let first_node = get_from_memory::<u32>(head);
        if first_node != 0 { get_from_memory::<u32>(first_node + 8) } else { 0 }
    } else {
        0
    };
    let base_z = if first_tile == 0 { 0 } else { get_from_memory::<i32>(first_tile + TILE_Z_3C) };
    let depth = get_from_memory::<i32>(tank + HABITAT_TANK_DEPTH_188);
    base_z.wrapping_add(depth).wrapping_sub(2)
}

fn display_portal_failure_message(animal: u32, target_hab: u32, msg_id: u32) {
    let animal_name = get_from_memory::<u32>(animal + ENTITY_NAME_CSTR_108) as *const u8;
    let hab_name = get_from_memory::<u32>(target_hab + HABITAT_NAME_CSTR_154) as *const u8;
    let mut msg = VanillaString::rvo_target();
    unsafe { FORMAT_DOUBLE_ARG.hooked()(&mut msg, msg_id, animal_name, hab_name) };
    let bfuimgr = base() + RVA_GLOBAL_BFUIMGR;
    unsafe {
        BFUIMGR_DISPLAY_MESSAGE_1.hooked()(
            bfuimgr as *const u32,
            msg.as_ptr() as *const i32,
            MSG_PRIORITY,
            std::ptr::null(),
            animal as *const u32,
            true,
            false,
        );
    }
}

/// Shared portal-crossing step in `ZTGoalGoToShow::complete` and `ZTGoalReturnFromShow::complete`.
/// Returns the destination tile's `ZTHabitat*` (`neighbor`).
fn cross_show_portal_if_neighbor(animal: u32) -> u32 {
    let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(animal as *const u32) } as u32;
    let dest_tile = get_from_memory::<u32>(animal + UNIT_GOAL_TILE_234);
    let neighbor = habitat_at_tile(dest_tile);
    let cur_hab = unit_get_habitat(animal);
    if cur_hab != neighbor
        && neighbor != 0
        && cur_hab != 0
        && unsafe { ZTHABITAT_IS_SHOW_NEIGHBOR.hooked()(cur_hab as *const u32, neighbor as *const u32) }
        && get_from_memory::<i32>(neighbor + HABITAT_TANK_DEPTH_188) > 0
    {
        let dir = unsafe { BFMAP_GET_DIRECTION.hooked()(dest_tile as i32, cur_tile as i32) };
        let mut snapped = [0i32; 3];
        unsafe { BFTILE_SNAP_TO_EDGE.hooked()(snapped.as_mut_ptr() as *const u32, dir as u32) };
        let mut world_pos = [0i32; 3];
        let map = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET;
        unsafe {
            BFMAP_TILE_TO_WORLD.hooked()(
                map as *const u32,
                world_pos.as_mut_ptr(),
                (dest_tile + TILE_X_34) as *const i32,
                snapped.as_ptr(),
            );
        }
        let move_pos = IVec3::new(world_pos[0], world_pos[1], tank_swim_grid_z(neighbor).wrapping_mul(16));
        unsafe { BFMAP_MOVE_ENTITY.hooked()(animal as *const u32, &move_pos) };
        let new_rot = if dir == -1 { 0xffff_ffffu32 } else { (dir.wrapping_sub(4) as u32) & 7 };
        save_to_memory(animal + ENTITY_ROTATION_12C, new_rot);
    }
    neighbor
}

/// Thin live-memory handle over a vanilla `ZTGoalGoToShow` instance.
#[derive(Clone, Copy, Debug)]
pub struct GoToShowGoal(pub u32);

impl GoToShowGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn animal(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::ANIMAL)
    }

    /// `ZTGoalGoToShow::ZTGoalGoToShow(unit, goal_id)` (`0x005a3c4f`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_animal_goal(this, unit, goal_id, GO_TO_SHOW_VTABLE_RVA)
    }

    /// Scalar-deleting destructor `ZTGoalGoToShow::~ZTGoalGoToShow(flags)` (`0x005a3104`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_animal_goal(this, flags)
    }

    /// `ZTGoalGoToShow::getType()` (`0x005a307d`).
    pub fn get_type(self) -> i32 {
        GO_TO_SHOW_GOAL_TYPE
    }

    /// `ZTGoalGoToShow::checkDone()` (`0x005a2e9e`).
    pub fn check_done(self) {
        if self.as_bf_goal().virtual_reached_target() {
            // Vanilla builds and immediately frees the stripped debug string "Reached show portal"; omitted.
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalGoToShow::decide()` (`0x005a3083`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let animal = self.animal();
        if animal == 0 {
            return;
        }
        let show_id = get_from_memory::<u16>(animal + ANIMAL_SHOW_ID_254);
        let show_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTSHOWMGR);
        let show_info = if show_mgr != 0 {
            unsafe { ZTSHOWMGR_GET_SHOW_INFO.hooked()(show_mgr as *const u32, show_id) as u32 }
        } else {
            0
        };
        let mut show_tank: u32 = 0;
        if show_info != 0 {
            show_tank = get_from_memory::<u32>(show_info + SHOW_INFO_TANK_A0);
            let cur_hab = unit_get_habitat(self.animal());
            if show_tank != 0 && cur_hab != 0 {
                if cur_hab == show_tank {
                    // Vanilla builds and passes "Already in show tank" to ::nullsub; omitted.
                    let gate = unsafe { ZTHABITAT_GET_GATE_TILE_IN.hooked()(show_tank as *const u32) } as u32;
                    unit_set_goal_tile(self.animal(), gate, 1);
                    self.as_bf_goal().virtual_set_done(true);
                    return;
                }
                let portal = unsafe {
                    ZTHABITAT_GET_SHOW_PORTAL.hooked()(cur_hab as *const u32, show_tank as *const u32)
                } as u32;
                if portal != 0 {
                    let portal_tile = unsafe { BFENTITY_GET_TILE.hooked()(portal as *const u32) } as u32;
                    if portal_tile != 0 {
                        let portal_rot = get_from_memory::<u32>(portal + ENTITY_ROTATION_12C);
                        let map = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET;
                        let neighbor_tile = unsafe {
                            BFMAP_GET_NEIGHBOR.hooked()(map as *const u32, portal_tile as *const u32, portal_rot)
                        };
                        let mut target_grid = [
                            get_from_memory::<i32>(portal_tile + TILE_X_34),
                            get_from_memory::<i32>(portal_tile + TILE_Y_38),
                            get_from_memory::<i32>(portal_tile + TILE_Z_3C),
                        ];
                        let portal_hab = habitat_at_tile(portal_tile);
                        let tank = if habitat_is_tank(portal_hab) { portal_hab } else { 0 };
                        if tank != 0 {
                            target_grid[2] = tank_swim_grid_z(tank);
                        }
                        let has_path = unsafe {
                            BFUNIT_GET_PATH_POS.hooked()(self.animal() as *const u32, target_grid.as_ptr(), 0)
                        };
                        if has_path {
                            unit_set_goal_tile(self.animal(), neighbor_tile, 1);
                            let moved = unsafe {
                                BFUNIT_GO_TO_DEST_MOVING.hooked()(self.animal() as *const u32, true, 1)
                            };
                            if moved {
                                return;
                            }
                        }
                    }
                }
            }
        }

        let animal = self.animal();
        save_to_memory(animal + ANIMAL_GOING_TO_SHOW_24F, 0u8);
        if show_tank != 0 {
            let msg_id = if get_from_memory::<u8>(animal + UNIT_FLAG_20D) == 0 {
                MSG_PORTAL_FAILED
            } else {
                MSG_PORTAL_FAILED_BUSY
            };
            display_portal_failure_message(animal, show_tank, msg_id);
        }
        let animal = self.animal();
        let on_fail = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32)>(animal, ANIMAL_SLOT_SHOW_FAILED_2C4)
        };
        unsafe { on_fail(animal) };
        self.as_bf_goal().virtual_clear();
        // Vanilla builds and passes "Failed to find show portal" to ::nullsub; omitted.
    }

    /// `ZTGoalGoToShow::complete()` (`0x005a3846`).
    pub fn complete(self) {
        let animal = self.animal();
        if animal == 0 {
            return;
        }
        let neighbor = cross_show_portal_if_neighbor(animal);
        let animal = self.animal();
        save_to_memory(animal + ANIMAL_GOING_TO_SHOW_24F, 0u8);
        if unit_get_habitat(animal) == neighbor {
            let animal = self.animal();
            let handle_msg = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32)>(
                    animal,
                    ENTITY_SLOT_HANDLE_MSG,
                )
            };
            let entity_id = get_from_memory::<u32>(animal + ENTITY_ID_124);
            unsafe { handle_msg(animal, SHOW_MSG_ID, entity_id, 0x55, 0, 0, 1) };

            let animal = self.animal();
            let handle_msg = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32)>(
                    animal,
                    ENTITY_SLOT_HANDLE_MSG,
                )
            };
            unsafe { handle_msg(animal, SHOW_MSG_ID, 0, 0x57, 0, 0, 1) };

            let animal = self.animal();
            let handle_msg = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32)>(
                    animal,
                    ENTITY_SLOT_HANDLE_MSG,
                )
            };
            let show_id = get_from_memory::<u16>(animal + ANIMAL_SHOW_ID_254) as u32;
            unsafe { handle_msg(animal, SHOW_MSG_ID, show_id, 0x53, 0, 0, 1) };
        }
        self.as_bf_goal().virtual_clear();

        let animal = self.animal();
        let ai_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTAIMGR);
        unsafe { TargetList::of_unit(animal).clear(&mut VanillaPool) };

        let surface = VanillaString::new("surface");
        let set_anim = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(animal, UNIT_SLOT_SET_ANIM_1B0)
        };
        unsafe { set_anim(animal, surface.as_ptr() as u32) };
        drop(surface);

        let animal = self.animal();
        let walked = unsafe { BFAIMGR_F_RANDOM_WALK.hooked()(ai_mgr as *const u32, animal as *const i32) };
        if low_byte_bool(walked) {
            unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(self.animal() as *const u32, false, 1) };
        }
    }
}

/// Thin live-memory handle over a vanilla `ZTGoalReturnFromShow` instance.
#[derive(Clone, Copy, Debug)]
pub struct ReturnFromShowGoal(pub u32);

impl ReturnFromShowGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn animal(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::ANIMAL)
    }

    /// `ZTGoalReturnFromShow::ZTGoalReturnFromShow(unit, goal_id)` (`0x005a8457`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_animal_goal(this, unit, goal_id, RETURN_FROM_SHOW_VTABLE_RVA)
    }

    /// Scalar-deleting destructor `ZTGoalReturnFromShow::~ZTGoalReturnFromShow(flags)` (`0x005a36d1`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_animal_goal(this, flags)
    }

    /// `ZTGoalReturnFromShow::getType()` (`0x005a2f1f`).
    pub fn get_type(self) -> i32 {
        RETURN_FROM_SHOW_GOAL_TYPE
    }

    fn finish_already_in_home(self, target_hab: u32) {
        // Vanilla builds and passes "Already in home tank" to ::nullsub; omitted.
        let gate = unsafe { ZTHABITAT_GET_GATE_TILE_IN.hooked()(target_hab as *const u32) } as u32;
        unit_set_goal_tile(self.animal(), gate, 1);
        self.as_bf_goal().virtual_set_done(true);
    }

    /// `ZTGoalReturnFromShow::decide()` (`0x005a2f25`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let animal = self.animal();
        if animal == 0 {
            return;
        }
        let home_hab = unsafe { ZTANIMAL_GET_HOME_HABITAT.hooked()(animal as *const u32) } as u32;
        let cur_hab = unit_get_habitat(self.animal());

        if home_hab == 0 {
            if cur_hab != 0 {
                self.finish_already_in_home(cur_hab);
                return;
            }
        } else if cur_hab != 0 {
            let cur_is_show_tank =
                habitat_is_tank(cur_hab) && get_from_memory::<u32>(cur_hab + HABITAT_IS_SHOW_FLAG_04) != 0;
            if cur_hab == home_hab || !cur_is_show_tank {
                self.finish_already_in_home(home_hab);
                return;
            }
            let portal = unsafe {
                ZTHABITAT_GET_SHOW_PORTAL.hooked()(cur_hab as *const u32, home_hab as *const u32)
            } as u32;
            if portal != 0 {
                let portal_tile = unsafe { BFENTITY_GET_TILE.hooked()(portal as *const u32) } as u32;
                if portal_tile != 0 {
                    let portal_rot = get_from_memory::<u32>(portal + ENTITY_ROTATION_12C);
                    let map = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR) + WORLDMGR_MAP_OFFSET;
                    let neighbor_tile = unsafe {
                        BFMAP_GET_NEIGHBOR.hooked()(map as *const u32, portal_tile as *const u32, portal_rot)
                    };
                    let target_grid = [
                        get_from_memory::<i32>(portal_tile + TILE_X_34),
                        get_from_memory::<i32>(portal_tile + TILE_Y_38),
                        tank_swim_grid_z(cur_hab),
                    ];
                    let has_path = unsafe {
                        BFUNIT_GET_PATH_POS.hooked()(self.animal() as *const u32, target_grid.as_ptr(), 0)
                    };
                    if has_path {
                        unit_set_goal_tile(self.animal(), neighbor_tile, 1);
                        let moved = unsafe {
                            BFUNIT_GO_TO_DEST_MOVING.hooked()(self.animal() as *const u32, true, 1)
                        };
                        if moved {
                            return;
                        }
                    }
                }
            }
        }

        let animal = self.animal();
        save_to_memory(animal + ANIMAL_RETURNING_FROM_SHOW_250, 0u8);
        if home_hab != 0 {
            display_portal_failure_message(animal, home_hab, MSG_PORTAL_FAILED);
        }
        self.as_bf_goal().virtual_clear();
        // Vanilla builds and passes "Failed to find show portal" to ::nullsub; omitted.
    }

    /// `ZTGoalReturnFromShow::complete()` (`0x005a370b`).
    pub fn complete(self) {
        let animal = self.animal();
        if animal == 0 {
            return;
        }
        let _ = cross_show_portal_if_neighbor(animal);
        let animal = self.animal();
        save_to_memory(animal + ANIMAL_RETURNING_FROM_SHOW_250, 0u8);
        self.as_bf_goal().virtual_clear();
    }
}

/// View over a live `ZTGoalConductShow` (`0x18` bytes, `BFSubGoal` subclass, id `0x13`).
#[derive(Clone, Copy)]
pub struct ConductShowGoal(pub u32);

impl ConductShowGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn keeper(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::ANIMAL)
    }

    /// `ZTGoalConductShow::ZTGoalConductShow(unit, id)` (`0x005aa181`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.construct_subclass(CONDUCT_SHOW_VTABLE_RVA, unit, goal_id);
        let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
        let keeper = if entity_casts_to(stored_unit, RVA_TAG_ZTKEEPER) { stored_unit } else { 0 };
        save_to_memory(this + goal_offsets::ANIMAL, keeper);
        this
    }

    /// `ZTGoalConductShow::~ZTGoalConductShow(flags)` (`0x005a3168`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_animal_goal(this, flags)
    }

    /// `ZTGoalConductShow::getType()` (`0x0059f963`).
    pub fn get_type(self) -> i32 {
        CONDUCT_SHOW_GOAL_TYPE
    }

    /// `ZTGoalConductShow::init()` (`0x005aa24d`).
    pub fn init(self) -> bool {
        let keeper = self.keeper();
        let hab = unit_get_habitat(keeper);
        if hab == 0 {
            return false;
        }
        if habitat_is_tank(hab) {
            let mut platform_pos = [0i32; 3];
            let pos_ptr = unsafe { ZTTANKEXHIBIT_GET_PLATFORM_POS.hooked()(hab as *const u32, platform_pos.as_mut_ptr()) };
            let copied = IVec3::new(
                get_from_memory::<i32>(pos_ptr as u32),
                get_from_memory::<i32>(pos_ptr as u32 + 4),
                get_from_memory::<i32>(pos_ptr as u32 + 8),
            );
            unsafe {
                BFMAP_MOVE_ENTITY.hooked()(self.keeper() as *const u32, &copied as *const IVec3);
            }
            let gate_out = unsafe { ZTHABITAT_GET_GATE_TILE_OUT.hooked()(hab as *const u32) } as u32;
            unsafe {
                BFUNIT_FACE_AWAY_FROM_TILE.hooked()(self.keeper() as *const u32, gate_out as *const u32);
            }
            let keeper = self.keeper();
            let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(keeper, UNIT_SLOT_UPDATE_ANIM_13C) };
            unsafe { f(keeper) };
        }
        unsafe {
            ZTHABITAT_ADD_SHOW_UNIT.hooked()(hab as *const u32, self.keeper());
        }
        let show_info = get_from_memory::<u32>(hab + HABITAT_IS_SHOW_FLAG_04);
        let show_id = if show_info == 0 { 0u16 } else { get_from_memory::<u16>(show_info + SHOW_INFO_ID_70) };
        save_to_memory(self.keeper() + ANIMAL_SHOW_ID_254, show_id);
        true
    }

    /// `ZTGoalConductShow::abort()` (`0x005a8532`).
    pub fn abort(self) {
        let show_id = get_from_memory::<u16>(self.keeper() + ANIMAL_SHOW_ID_254);
        let show_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTSHOWMGR);
        let show_info = unsafe { ZTSHOWMGR_GET_SHOW_INFO.hooked()(show_mgr as *const u32, show_id) } as u32;
        if show_info != 0 {
            let keeper = self.keeper();
            let entity_id = get_from_memory::<u32>(keeper + ENTITY_ID_124);
            let entity_type = get_from_memory::<u32>(keeper + ENTITY_TYPE_128);
            let get_type_id = unsafe {
                virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_GET_TYPE_ID_20)
            };
            let type_id = unsafe { get_type_id(entity_type) };
            unsafe {
                ZTSHOWINFO_REMOVE_UNIT.hooked()(show_info as *const u32, type_id, entity_id as usize as *const i32);
            }
        }
        save_to_memory(self.keeper() + ANIMAL_SHOW_ID_254, 0u16);
    }

    /// `ZTGoalConductShow::checkDone()` (`0x0059f99f`).
    pub fn check_done(self) {
        let keeper = self.keeper();
        let hab = unit_get_habitat(keeper);
        if hab == 0 {
            let keeper = self.keeper();
            let clear_goal = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(keeper, UNIT_SLOT_CLEAR_GOAL_174) };
            unsafe { clear_goal(keeper) };
            return;
        }
        let keeper_show_id = get_from_memory::<u16>(self.keeper() + ANIMAL_SHOW_ID_254);
        let hab_show_info = get_from_memory::<u32>(hab + HABITAT_IS_SHOW_FLAG_04);
        let hab_show_id = if hab_show_info == 0 { 0u16 } else { get_from_memory::<u16>(hab_show_info + SHOW_INFO_ID_70) };
        if hab_show_id != keeper_show_id {
            self.as_bf_goal().virtual_set_done(true);
            return;
        }
        if low_byte_bool(unsafe { ZTHABITAT_IS_SHOW_STOPPED.hooked()(hab as *const u32) }) {
            self.as_bf_goal().virtual_set_done(true);
            return;
        }
        let keeper = self.keeper();
        let get_state =
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(keeper, KEEPER_SLOT_GET_SHOW_STATE_2C8) };
        if unsafe { get_state(keeper) } != KEEPER_SHOW_ACTIVE_STATE {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalConductShow::complete()` (`0x0058d068`).
    pub fn complete(self) {
        self.as_bf_goal().virtual_clear();
    }
}

/// View over a live `ZTGoalTrickFood` (`0x18` bytes, `BFGoal` subclass, id `0x7d`).
#[derive(Clone, Copy)]
pub struct TrickFoodGoal(pub u32);

impl TrickFoodGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn animal(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::ANIMAL)
    }

    /// `ZTGoalTrickFood::ZTGoalTrickFood(unit, id)` (`0x005a72d9`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_animal_goal(this, unit, goal_id, TRICK_FOOD_VTABLE_RVA)
    }

    /// `ZTGoalTrickFood::~ZTGoalTrickFood(flags)` (`0x005a6c78`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_animal_goal(this, flags)
    }

    /// `ZTGoalTrickFood::getType()` (`0x005a25c7`).
    pub fn get_type(self) -> i32 {
        TRICK_FOOD_GOAL_TYPE
    }

    /// `ZTGoalTrickFood::decide()` (`0x005a25cd`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let animal = self.animal();
        let hab = unit_get_habitat(animal);
        if hab == 0 {
            return;
        }
        let _ = habitat_is_tank(hab);
        let gate_tile = unsafe { ZTHABITAT_GET_GATE_TILE_PASS_IN.hooked()(hab as *const u32, self.animal() as *const u32) } as u32;
        if gate_tile != 0 {
            let target_grid = [
                get_from_memory::<i32>(gate_tile + TILE_X_34),
                get_from_memory::<i32>(gate_tile + TILE_Y_38),
                get_from_memory::<i32>(gate_tile + TILE_Z_3C).wrapping_add(get_from_memory::<i32>(hab + HABITAT_TANK_DEPTH_188)),
            ];
            let has_path = unsafe { BFUNIT_GET_PATH_POS.hooked()(self.animal() as *const u32, target_grid.as_ptr(), 0) };
            if has_path {
                let moved = unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(self.animal() as *const u32, false, 0) };
                if moved {
                    save_to_memory(self.animal() + ANIMAL_TRICK_FOOD_TILE_38C, gate_tile);
                    // Vanilla builds and discards "Going to get trick food"; omitted.
                    return;
                }
            }
        }
        self.as_bf_goal().virtual_clear();
        let animal = self.animal();
        let on_failed =
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(animal, ANIMAL_SLOT_TRICK_FOOD_FAILED_2C0) };
        unsafe { on_failed(animal) };
        // Vanilla builds and passes "Stopped going to get trick food" to ::nullsub; omitted.
    }

    /// `ZTGoalTrickFood::complete()` (`0x005a6cb2`).
    pub fn complete(self) {
        let animal = self.animal();
        let show_id = get_from_memory::<u16>(animal + ANIMAL_SHOW_ID_254);
        let stage = get_from_memory::<u16>(animal + ANIMAL_SHOW_STAGE_252);
        let set_show_state = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(animal, ANIMAL_SLOT_SET_SHOW_STATE_20C)
        };
        unsafe { set_show_state(animal, stage as u32, show_id as u32) };

        let show_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTSHOWMGR);
        let show_info = unsafe { ZTSHOWMGR_GET_SHOW_INFO.hooked()(show_mgr as *const u32, show_id) } as u32;
        if show_info != 0 {
            let entity_id = get_from_memory::<u32>(self.animal() + ENTITY_ID_124);
            unsafe {
                ZTSHOW_DO_KEEPER_EVENT.hooked()(
                    (show_info + SHOW_INFO_SHOW_04) as *const u32,
                    KEEPER_EVENT_TRICK_FOOD,
                    entity_id,
                );
            }
        }

        let animal = self.animal();
        let deltas = TRICK_FOOD_NEED_DELTAS;
        let adjust_needs = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, *const i32)>(animal, ANIMAL_SLOT_ADJUST_NEEDS_1FC)
        };
        unsafe { adjust_needs(animal, deltas.as_ptr()) };
        self.as_bf_goal().virtual_clear();
    }
}

#[detour_mod]
mod show_goal_detours {
    use super::*;

    #[detour(GO_TO_SHOW_CONSTRUCTOR)]
    unsafe extern "thiscall" fn go_to_show_construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        GoToShowGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GO_TO_SHOW_DESTRUCTOR)]
    unsafe extern "thiscall" fn go_to_show_destruct(this: *const u32, flags: u8) -> *const u32 {
        GoToShowGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GO_TO_SHOW_GET_TYPE)]
    unsafe extern "thiscall" fn go_to_show_get_type(this: *const u32) -> i32 {
        GoToShowGoal(this as u32).get_type()
    }

    #[detour(GO_TO_SHOW_CHECK_DONE)]
    unsafe extern "thiscall" fn go_to_show_check_done(this: *const u32) {
        GoToShowGoal(this as u32).check_done();
    }

    #[detour(GO_TO_SHOW_DECIDE)]
    unsafe extern "thiscall" fn go_to_show_decide(this: *const u32) {
        GoToShowGoal(this as u32).decide();
    }

    #[detour(GO_TO_SHOW_COMPLETE)]
    unsafe extern "thiscall" fn go_to_show_complete(this: *const u32) {
        GoToShowGoal(this as u32).complete();
    }

    #[detour(RETURN_FROM_SHOW_CONSTRUCTOR)]
    unsafe extern "thiscall" fn return_from_show_construct(
        this: *const u32,
        unit: *const u32,
        goal_id: i32,
    ) -> *const u32 {
        ReturnFromShowGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(RETURN_FROM_SHOW_DESTRUCTOR)]
    unsafe extern "thiscall" fn return_from_show_destruct(this: *const u32, flags: u8) -> *const u32 {
        ReturnFromShowGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(RETURN_FROM_SHOW_GET_TYPE)]
    unsafe extern "thiscall" fn return_from_show_get_type(this: *const u32) -> i32 {
        ReturnFromShowGoal(this as u32).get_type()
    }

    #[detour(RETURN_FROM_SHOW_DECIDE)]
    unsafe extern "thiscall" fn return_from_show_decide(this: *const u32) {
        ReturnFromShowGoal(this as u32).decide();
    }

    #[detour(RETURN_FROM_SHOW_COMPLETE)]
    unsafe extern "thiscall" fn return_from_show_complete(this: *const u32) {
        ReturnFromShowGoal(this as u32).complete();
    }

    #[detour(CONDUCT_SHOW_CONSTRUCTOR)]
    unsafe extern "thiscall" fn conduct_show_construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        ConductShowGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(CONDUCT_SHOW_DESTRUCTOR)]
    unsafe extern "thiscall" fn conduct_show_destruct(this: *const u32, flags: u8) -> *const u32 {
        ConductShowGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(CONDUCT_SHOW_GET_TYPE)]
    unsafe extern "thiscall" fn conduct_show_get_type(this: *const u32) -> i32 {
        ConductShowGoal(this as u32).get_type()
    }

    #[detour(CONDUCT_SHOW_INIT)]
    unsafe extern "thiscall" fn conduct_show_init(this: *const u32) -> bool {
        ConductShowGoal(this as u32).init()
    }

    #[detour(CONDUCT_SHOW_ABORT)]
    unsafe extern "thiscall" fn conduct_show_abort(this: *const u32) {
        ConductShowGoal(this as u32).abort();
    }

    #[detour(CONDUCT_SHOW_CHECK_DONE)]
    unsafe extern "thiscall" fn conduct_show_check_done(this: *const u32) {
        ConductShowGoal(this as u32).check_done();
    }

    #[detour(CONDUCT_SHOW_COMPLETE)]
    unsafe extern "thiscall" fn conduct_show_complete(this: *const u32) {
        ConductShowGoal(this as u32).complete();
    }

    #[detour(TRICK_FOOD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn trick_food_construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        TrickFoodGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(TRICK_FOOD_DESTRUCTOR)]
    unsafe extern "thiscall" fn trick_food_destruct(this: *const u32, flags: u8) -> *const u32 {
        TrickFoodGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(TRICK_FOOD_GET_TYPE)]
    unsafe extern "thiscall" fn trick_food_get_type(this: *const u32) -> i32 {
        TrickFoodGoal(this as u32).get_type()
    }

    #[detour(TRICK_FOOD_DECIDE)]
    unsafe extern "thiscall" fn trick_food_decide(this: *const u32) {
        TrickFoodGoal(this as u32).decide();
    }

    #[detour(TRICK_FOOD_COMPLETE)]
    unsafe extern "thiscall" fn trick_food_complete(this: *const u32) {
        TrickFoodGoal(this as u32).complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalGoToShow::ZTGoalGoToShow", GO_TO_SHOW_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGoToShow::~ZTGoalGoToShow", GO_TO_SHOW_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGoToShow::getType", GO_TO_SHOW_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalGoToShow::checkDone", GO_TO_SHOW_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalGoToShow::decide", GO_TO_SHOW_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalGoToShow::complete", GO_TO_SHOW_COMPLETE_DETOUR.is_enabled()),
                (
                    "ZTGoalReturnFromShow::ZTGoalReturnFromShow",
                    RETURN_FROM_SHOW_CONSTRUCTOR_DETOUR.is_enabled(),
                ),
                (
                    "ZTGoalReturnFromShow::~ZTGoalReturnFromShow",
                    RETURN_FROM_SHOW_DESTRUCTOR_DETOUR.is_enabled(),
                ),
                ("ZTGoalReturnFromShow::getType", RETURN_FROM_SHOW_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalReturnFromShow::decide", RETURN_FROM_SHOW_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalReturnFromShow::complete", RETURN_FROM_SHOW_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalConductShow::ZTGoalConductShow", CONDUCT_SHOW_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalConductShow::~ZTGoalConductShow", CONDUCT_SHOW_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalConductShow::getType", CONDUCT_SHOW_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalConductShow::init", CONDUCT_SHOW_INIT_DETOUR.is_enabled()),
                ("ZTGoalConductShow::abort", CONDUCT_SHOW_ABORT_DETOUR.is_enabled()),
                ("ZTGoalConductShow::checkDone", CONDUCT_SHOW_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalConductShow::complete", CONDUCT_SHOW_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalTrickFood::ZTGoalTrickFood", TRICK_FOOD_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTrickFood::~ZTGoalTrickFood", TRICK_FOOD_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalTrickFood::getType", TRICK_FOOD_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalTrickFood::decide", TRICK_FOOD_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalTrickFood::complete", TRICK_FOOD_COMPLETE_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_go_to_show_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { GO_TO_SHOW_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_go_to_show_destruct(this: u32, flags: u8) -> u32 {
            unsafe { GO_TO_SHOW_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_go_to_show_get_type(this: u32) -> i32 {
            unsafe { GO_TO_SHOW_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_go_to_show_check_done(this: u32) {
            unsafe { GO_TO_SHOW_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_go_to_show_decide(this: u32) {
            unsafe { GO_TO_SHOW_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_go_to_show_complete(this: u32) {
            unsafe { GO_TO_SHOW_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_return_from_show_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe {
                RETURN_FROM_SHOW_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32
            }
        }

        pub(crate) fn real_return_from_show_destruct(this: u32, flags: u8) -> u32 {
            unsafe { RETURN_FROM_SHOW_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_return_from_show_get_type(this: u32) -> i32 {
            unsafe { RETURN_FROM_SHOW_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_return_from_show_decide(this: u32) {
            unsafe { RETURN_FROM_SHOW_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_return_from_show_complete(this: u32) {
            unsafe { RETURN_FROM_SHOW_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_conduct_show_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { CONDUCT_SHOW_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_conduct_show_destruct(this: u32, flags: u8) -> u32 {
            unsafe { CONDUCT_SHOW_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_conduct_show_get_type(this: u32) -> i32 {
            unsafe { CONDUCT_SHOW_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_conduct_show_init(this: u32) -> bool {
            unsafe { CONDUCT_SHOW_INIT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_conduct_show_abort(this: u32) {
            unsafe { CONDUCT_SHOW_ABORT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_conduct_show_check_done(this: u32) {
            unsafe { CONDUCT_SHOW_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_conduct_show_complete(this: u32) {
            unsafe { CONDUCT_SHOW_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_trick_food_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { TRICK_FOOD_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_trick_food_destruct(this: u32, flags: u8) -> u32 {
            unsafe { TRICK_FOOD_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_trick_food_get_type(this: u32) -> i32 {
            unsafe { TRICK_FOOD_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_trick_food_decide(this: u32) {
            unsafe { TRICK_FOOD_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_trick_food_complete(this: u32) {
            unsafe { TRICK_FOOD_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { show_goal_detours::init_detours() } {
        error!("Failed to initialise ZTGoal* show detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use show_goal_detours::live_support;
