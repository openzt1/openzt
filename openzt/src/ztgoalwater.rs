//! `ZTGoalSurfaceBreath`, `ZTGoalWaterDrown`, and `ZTGoalWaterRecover`: the water-related main goals
//! (`0x7c`, `0x84`, `0x83`), `BFGoal` subclasses built by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through their
//! vtables, so the classes keep their layout and vtables and the Rust bodies run in place.
//! - `ZTGoalSurfaceBreath`: `0x18` bytes (`BFGoal` + `animal` at `+0x14`, `ZTAnimal*` or `0`).
//! - `ZTGoalWaterDrown`: `0x18` bytes (`BFGoal` + `zt_unit` at `+0x14`, `ZTUnit*` or `0`).
//! - `ZTGoalWaterRecover`: `0x1c` bytes (`BFGoal` + `zt_unit` at `+0x14` + `attempts_remaining` at `+0x18`).

use crate::game_rand::next as lcg_next;
use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfaimgr::F_RANDOM_WALK as BFAIMGR_F_RANDOM_WALK,
        bfentity::{
            CLEAR_BS as BFENTITY_CLEAR_BS, GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE,
            SET_BS as BFENTITY_SET_BS,
        },
        bfmap::{CAN_ADD_ENTITY as BFMAP_CAN_ADD_ENTITY, TILE_TO_WORLD as BFMAP_TILE_TO_WORLD},
        bfunit::{
            GET_PATH_0 as BFUNIT_GET_PATH_POS, GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_0 as BFUNIT_GO_TO_DEST_NAMED,
            GO_TO_DEST_1 as BFUNIT_GO_TO_DEST_MOVING, TELEPORT as BFUNIT_TELEPORT,
        },
        standalone::OK_TO_TELEPORT_TO,
        ztgoalsurfacebreath::{
            COMPLETE as SURFACE_BREATH_COMPLETE, CONSTRUCTOR as SURFACE_BREATH_CONSTRUCTOR, DECIDE as SURFACE_BREATH_DECIDE,
            GET_TYPE as SURFACE_BREATH_GET_TYPE, INIT as SURFACE_BREATH_INIT,
            INVALIDATE_TARGET as SURFACE_BREATH_INVALIDATE_TARGET,
        },
        ztgoalwaterdrown::{
            CHECK_DONE as WATER_DROWN_CHECK_DONE, COMPLETE as WATER_DROWN_COMPLETE, CONSTRUCTOR as WATER_DROWN_CONSTRUCTOR,
            DESTRUCTOR as WATER_DROWN_DESTRUCTOR, GET_TYPE as WATER_DROWN_GET_TYPE, INIT as WATER_DROWN_INIT,
        },
        ztgoalwaterrecover::{
            CHECK_DONE as WATER_RECOVER_CHECK_DONE, COMPLETE as WATER_RECOVER_COMPLETE,
            CONSTRUCTOR as WATER_RECOVER_CONSTRUCTOR, DECIDE as WATER_RECOVER_DECIDE, GET_TYPE as WATER_RECOVER_GET_TYPE,
        },
        ztguest::F_GUEST_THOUGHT as ZTGUEST_F_GUEST_THOUGHT,
        ztunit::{F_ZOO_MESSAGE_TILE_0 as ZTUNIT_F_ZOO_MESSAGE_TILE, SET_IS_REMOVED as ZTUNIT_SET_IS_REMOVED},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::new_owned_name,
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::{get_module_base, globals},
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, VanillaString},
    ztaimgr::target_list::{TargetList, VanillaPool},
};

/// `ZTGoalSurfaceBreath` and `ZTGoalWaterDrown` are `0x18` bytes; `ZTGoalWaterRecover` is `0x1c` bytes.
pub const SURFACE_BREATH_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;
pub const WATER_DROWN_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;
pub const WATER_RECOVER_GOAL_SIZE: u32 = 0x1c;

use openzt_detour::generated::{
    ztgoalsurfacebreath::DESTRUCTOR as SURFACE_BREATH_DESTRUCTOR,
    ztgoalwaterrecover::DESTRUCTOR as WATER_RECOVER_DESTRUCTOR,
};

/// Offsets of the goal fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTAnimal*` (SurfaceBreath) or `ZTUnit*` (WaterDrown / WaterRecover), or `0`.
    pub const ZT_UNIT: u32 = 0x14;
    /// `ZTGoalWaterRecover` only: remaining recovery attempts (`i32`, initialized to `(rand() % 3) + 2`).
    pub const RECOVER_ATTEMPTS: u32 = 0x18;
}

/// The three water main goal classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterGoalClass {
    SurfaceBreath,
    WaterDrown,
    WaterRecover,
}

impl WaterGoalClass {
    pub const ALL: [WaterGoalClass; 3] = [
        WaterGoalClass::SurfaceBreath,
        WaterGoalClass::WaterDrown,
        WaterGoalClass::WaterRecover,
    ];

    pub const fn vtable_rva(self) -> u32 {
        match self {
            WaterGoalClass::SurfaceBreath => 0x0023_420c,
            WaterGoalClass::WaterDrown => 0x0023_3fec,
            WaterGoalClass::WaterRecover => 0x0023_4074,
        }
    }

    pub const fn goal_type(self) -> i32 {
        match self {
            WaterGoalClass::SurfaceBreath => 0x7c,
            WaterGoalClass::WaterDrown => 0x84,
            WaterGoalClass::WaterRecover => 0x83,
        }
    }

    pub const fn size(self) -> u32 {
        match self {
            WaterGoalClass::SurfaceBreath => SURFACE_BREATH_GOAL_SIZE,
            WaterGoalClass::WaterDrown => WATER_DROWN_GOAL_SIZE,
            WaterGoalClass::WaterRecover => WATER_RECOVER_GOAL_SIZE,
        }
    }
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GAME_RNG: u32 = 0x0023_8060;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

/// Entity / tile / map / unit / animal / guest field offsets.
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_TYPE: u32 = 0x128;
const TILE_GRID_POS: u32 = 0x34;
const TILE_WATER_FLAGS: u32 = 0x83;
const TILE_STRIDE: u32 = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const UNIT_FIELD_22C: u32 = 0x22c;
const UNIT_FLAG_24C: u32 = 0x24c;
const GUEST_COMPANION_320: u32 = 0x320;
const GUEST_COMPANION_324: u32 = 0x324;
const ANIMAL_BREATH: u32 = 0x360;
const ANIMAL_FLAG_3A4: u32 = 0x3a4;
const ANIMAL_TYPE_MAX_BREATH: u32 = 0x208;

/// Vtable slot offsets on `BFEntityType` and `BFUnit`/`ZTUnit`/`ZTAnimal`/`ZTGuest`.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const UNIT_SLOT_SET_VISIBLE: u32 = 0xcc;
const UNIT_SLOT_ON_DROWN_TELEPORT: u32 = 0x13c;
const UNIT_SLOT_CAN_ENTER_TILE: u32 = 0x168;
const UNIT_SLOT_CLEAR_GOAL: u32 = 0x174;
const UNIT_SLOT_ON_WATER_EXIT: u32 = 0x198;
const UNIT_SLOT_SET_TARGET_TILE: u32 = 0x1a8;
const UNIT_SLOT_SET_MOVE_MODE: u32 = 0x1b0;
const UNIT_SLOT_FIND_SURFACE_POS: u32 = 0x1f4;
const UNIT_SLOT_GET_CURRENT_TANK: u32 = 0x250;
const ANIMAL_SLOT_RESET_SURFACE: u32 = 0x258;
const ANIMAL_SLOT_NEEDS_SURFACE_BREATH: u32 = 0x268;
const UNIT_SLOT_SET_ENTERING: u32 = 0x274;
const UNIT_SLOT_SET_WATER_FLAG: u32 = 0x294;
const UNIT_SLOT_SET_SPECIAL_ENTER_BS: u32 = 0x29c;
const UNIT_SLOT_GET_SPECIAL_ENTER_BS: u32 = 0x2a0;

/// Goal / message / thought IDs.
const GOAL_WATER_DROWN: i32 = 0x84;
const MSG_GUEST_DROWNING: u32 = 0x2920;
const MSG_GUEST_DROWNED: u32 = 0x280b;
const THOUGHT_DROWNING: u32 = 0x2946;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn type_casts_to(entity_type: u32, tag_rva: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS) };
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

fn call_slot_1(obj: u32, slot: u32, arg0: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(obj, slot) };
    unsafe { f(obj, arg0) }
}

fn call_slot_2(obj: u32, slot: u32, arg0: u32, arg1: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(obj, slot) };
    unsafe { f(obj, arg0, arg1) }
}

fn call_slot_3(obj: u32, slot: u32, arg0: u32, arg1: u32, arg2: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32) -> u32>(obj, slot) };
    unsafe { f(obj, arg0, arg1, arg2) }
}

/// Returns the `BFTile*` at `(tx, ty)` in `map` (`BFMap*`), or `0` if out of bounds.
fn map_tile_at(map: u32, tx: i32, ty: i32) -> u32 {
    if tx < 0 || ty < 0 {
        return 0;
    }
    let width: i32 = get_from_memory(map + MAP_WIDTH);
    let height: i32 = get_from_memory(map + MAP_HEIGHT);
    if tx >= width || ty >= height {
        return 0;
    }
    let tiles: u32 = get_from_memory(map + MAP_TILES);
    let idx = (ty * width + tx) as u32;
    tiles.wrapping_add(idx.wrapping_mul(TILE_STRIDE))
}

/// Handle over a live water main goal object in vanilla memory.
#[derive(Clone, Copy, Debug)]
pub struct WaterGoal(pub u32);

impl WaterGoal {
    fn as_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn zt_unit(self) -> u32 {
        get_from_memory(self.0 + goal_offsets::ZT_UNIT)
    }

    fn construct_surface_breath(self, unit: u32, id: i32) {
        self.as_goal().construct_subclass(WaterGoalClass::SurfaceBreath.vtable_rva(), unit, id);
        let stored_unit: u32 = get_from_memory(self.0 + goal_offsets::UNIT);
        let animal = if stored_unit != 0 && entity_casts_to(stored_unit, RVA_TAG_ZTANIMAL) {
            stored_unit
        } else {
            0
        };
        save_to_memory(self.0 + goal_offsets::ZT_UNIT, animal);
    }

    fn construct_water_drown(self, unit: u32, id: i32) {
        self.as_goal().construct_subclass(WaterGoalClass::WaterDrown.vtable_rva(), unit, id);
        let stored_unit: u32 = get_from_memory(self.0 + goal_offsets::UNIT);
        let zt_unit = if stored_unit != 0 && entity_casts_to(stored_unit, RVA_TAG_ZTUNIT) {
            stored_unit
        } else {
            0
        };
        save_to_memory(self.0 + goal_offsets::ZT_UNIT, zt_unit);
    }

    fn construct_water_recover(self, unit: u32, id: i32) {
        self.as_goal().construct_subclass(WaterGoalClass::WaterRecover.vtable_rva(), unit, id);
        let stored_unit: u32 = get_from_memory(self.0 + goal_offsets::UNIT);
        let zt_unit = if stored_unit != 0 && entity_casts_to(stored_unit, RVA_TAG_ZTUNIT) {
            stored_unit
        } else {
            0
        };
        save_to_memory(self.0 + goal_offsets::ZT_UNIT, zt_unit);
        if zt_unit != 0 {
            call_slot_1(zt_unit, UNIT_SLOT_SET_ENTERING, 1);
        }
        let attempts = (lcg_next() % 3) as i32 + 2;
        save_to_memory(self.0 + goal_offsets::RECOVER_ATTEMPTS, attempts);
    }

    // ---- ZTGoalSurfaceBreath (0x7c) ---------------------------------------------------------------------------------

    pub fn surface_breath_init(self) -> bool {
        if !low_byte_bool(call_slot_0(self.zt_unit(), ANIMAL_SLOT_NEEDS_SURFACE_BREATH)) {
            return false;
        }
        save_to_memory(self.zt_unit() + UNIT_FLAG_24C, 0u8);
        save_to_memory(self.zt_unit() + ANIMAL_FLAG_3A4, 0u8);
        call_slot_0(self.zt_unit(), ANIMAL_SLOT_RESET_SURFACE);
        save_to_memory(self.zt_unit() + UNIT_FIELD_22C, 0u32);
        true
    }

    pub fn surface_breath_decide(self) {
        if self.as_goal().virtual_has_target() {
            return;
        }
        if call_slot_1(self.zt_unit(), UNIT_SLOT_GET_CURRENT_TANK, 0) == 0 {
            return;
        }
        let mode = VanillaString::new("surface");
        call_slot_1(self.zt_unit(), UNIT_SLOT_SET_MOVE_MODE, mode.as_ptr() as u32);
        drop(mode);

        let mut pos = [0i32; 3];
        let got_pos = low_byte_bool(call_slot_1(
            self.zt_unit(),
            UNIT_SLOT_FIND_SURFACE_POS,
            pos.as_mut_ptr() as u32,
        ));
        if got_pos
            && unsafe { BFUNIT_GET_PATH_POS.hooked()(self.zt_unit() as *const u32, pos.as_ptr(), 0) }
            && unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(self.zt_unit() as *const u32, false, 0) }
        {
            return;
        }
        self.as_goal().virtual_clear();
    }

    pub fn surface_breath_complete(self) {
        let animal = self.zt_unit();
        let et: u32 = get_from_memory(animal + ENTITY_TYPE);
        let animal_type = if et != 0 && type_casts_to(et, RVA_TAG_ZTANIMAL) { et } else { 0 };
        let owned = unsafe { new_owned_name(b"bBreathe") };
        let ok = unsafe {
            BFENTITY_SET_BS.hooked()(
                animal as *const u32,
                owned.begin as *const u32,
                owned.end as *const u32,
                owned.capacity as *const u32,
                0,
                1,
                2,
            )
        };
        if ok && animal_type != 0 {
            let max_breath: u32 = get_from_memory(animal_type + ANIMAL_TYPE_MAX_BREATH);
            save_to_memory(animal + ANIMAL_BREATH, max_breath);
        }
        call_slot_0(animal, UNIT_SLOT_CLEAR_GOAL);
    }

    pub fn surface_breath_invalidate_target(self) {
        unsafe { BFENTITY_CLEAR_BS.hooked()(self.zt_unit() as *const u32) };
        self.as_goal().virtual_clear_target();
    }

    // ---- ZTGoalWaterDrown (0x84) ------------------------------------------------------------------------------------

    pub fn water_drown_init(self) -> bool {
        let guest = self.zt_unit();
        if guest == 0 || !entity_casts_to(guest, RVA_TAG_ZTGUEST) {
            return false;
        }
        if get_from_memory::<u32>(guest + GUEST_COMPANION_324) != 0
            || get_from_memory::<u32>(guest + GUEST_COMPANION_320) != 0
        {
            let world_mgr: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
            let map = world_mgr + MAP_OFFSET_IN_WORLDMGR;
            let tile0 = unsafe { BFENTITY_GET_TILE.hooked()(self.zt_unit() as *const u32) as u32 };
            let base_x: i32 = get_from_memory(tile0 + TILE_GRID_POS);
            let tile1 = unsafe { BFENTITY_GET_TILE.hooked()(self.zt_unit() as *const u32) as u32 };
            let base_y: i32 = get_from_memory(tile1 + TILE_GRID_POS + 4);

            let mut found_tile = 0u32;
            let mut min_d = -1i32;
            let mut max_d = 1i32;
            while found_tile == 0 && min_d >= -150 {
                for dx in min_d..max_d {
                    if found_tile != 0 {
                        break;
                    }
                    let tx = base_x + dx;
                    for dy in min_d..max_d {
                        if found_tile != 0 {
                            break;
                        }
                        let ty = base_y + dy;
                        let tile = map_tile_at(map, tx, ty);
                        if ok_to_teleport_to(tile) {
                            let tile_pos = [tx, ty, 0i32];
                            let sub_pos = [0x20i32, 0x20i32, 0i32];
                            let mut world_pos = [0i32; 3];
                            let wm_now: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
                            let out = unsafe {
                                BFMAP_TILE_TO_WORLD.hooked()(
                                    (wm_now + MAP_OFFSET_IN_WORLDMGR) as *const u32,
                                    world_pos.as_mut_ptr(),
                                    tile_pos.as_ptr(),
                                    sub_pos.as_ptr(),
                                )
                            };
                            let check_pos = [
                                get_from_memory::<i32>(out as u32),
                                get_from_memory::<i32>(out as u32 + 4),
                                get_from_memory::<i32>(out as u32 + 8),
                            ];
                            if unsafe {
                                BFMAP_CAN_ADD_ENTITY.hooked()(
                                    map as *const u32,
                                    self.zt_unit() as *const u32,
                                    check_pos.as_ptr(),
                                    false,
                                    std::ptr::null(),
                                )
                            } {
                                found_tile = tile;
                            }
                        }
                    }
                }
                min_d -= 1;
                max_d += 1;
            }
            if found_tile != 0 {
                call_slot_1(self.zt_unit(), UNIT_SLOT_SET_WATER_FLAG, 0);
                call_slot_1(self.zt_unit(), UNIT_SLOT_SET_ENTERING, 0);
                unsafe { BFUNIT_TELEPORT.hooked()(self.zt_unit() as *const u32, found_tile as *const c_void) };
            }
            call_slot_3(self.zt_unit(), UNIT_SLOT_ON_WATER_EXIT, 1, 0, 1);
            call_slot_0(self.zt_unit(), UNIT_SLOT_ON_DROWN_TELEPORT);
            return true;
        }

        let tile = unsafe { BFENTITY_GET_TILE.hooked()(self.zt_unit() as *const u32) as u32 };
        unsafe { ZTUNIT_F_ZOO_MESSAGE_TILE.hooked()(self.zt_unit() as *const u32, MSG_GUEST_DROWNING, 2, tile, 0, 0) };
        unsafe { ZTGUEST_F_GUEST_THOUGHT.hooked()(guest as *const u32, THOUGHT_DROWNING, std::ptr::null(), std::ptr::null()) };

        let bs_ptr = call_slot_0(self.zt_unit(), UNIT_SLOT_GET_SPECIAL_ENTER_BS);
        let current_suit = vanilla_string::object_bytes(bs_ptr);
        let drown_name: &[u8] = if current_suit == b"bReturnchroom0" {
            b"bSuitDrown"
        } else {
            b"bSurfDrown"
        };
        let drown_str = VanillaString::from_bytes(drown_name);
        call_slot_1(self.zt_unit(), UNIT_SLOT_SET_SPECIAL_ENTER_BS, drown_str.as_ptr() as u32);
        let owned = unsafe { new_owned_name(drown_name) };
        unsafe {
            BFENTITY_SET_BS.hooked()(
                self.zt_unit() as *const u32,
                owned.begin as *const u32,
                owned.end as *const u32,
                owned.capacity as *const u32,
                0,
                1,
                2,
            );
        }
        call_slot_1(self.zt_unit(), UNIT_SLOT_SET_WATER_FLAG, 0);
        drop(drown_str);
        true
    }

    pub fn water_drown_check_done(self) {
        let bs = vanilla_string::object_bytes(self.zt_unit() + ENTITY_BS_NAME);
        if bs != b"bSurfDrown" && bs != b"bSuitDrown" {
            self.as_goal().virtual_set_done(true);
        }
    }

    pub fn water_drown_complete(self) {
        self.as_goal().virtual_clear();
        unsafe { ZTUNIT_SET_IS_REMOVED.hooked()(self.zt_unit() as *const u32, 1) };
        call_slot_1(self.zt_unit(), UNIT_SLOT_SET_VISIBLE, 0);
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(self.zt_unit() as *const u32) as u32 };
        unsafe { ZTUNIT_F_ZOO_MESSAGE_TILE.hooked()(self.zt_unit() as *const u32, MSG_GUEST_DROWNED, 2, tile, 0, 1) };
    }

    // ---- ZTGoalWaterRecover (0x83) ----------------------------------------------------------------------------------

    pub fn water_recover_check_done(self) {
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(self.zt_unit() as *const u32) as u32 };
        let in_water = (get_from_memory::<u8>(tile + TILE_WATER_FLAGS) & 0x3) != 0;
        let attempts: i32 = get_from_memory(self.0 + goal_offsets::RECOVER_ATTEMPTS);
        if !in_water || attempts <= 0 {
            self.as_goal().virtual_set_done(true);
        } else if self.as_goal().virtual_reached_target() {
            self.as_goal().virtual_set_goal_tile(0);
        }
    }

    pub fn water_recover_decide(self) {
        if self.as_goal().virtual_get_goal_tile() != 0 {
            return;
        }

        let mut found_tile = 0u32;
        let mut got_path = false;

        for _ in 0..10 {
            let mut gpos = [0i32; 3];
            let out = unsafe { BFENTITY_GET_GRID_POS.hooked()(self.zt_unit() as *const u32, gpos.as_mut_ptr()) };
            let gx = get_from_memory::<i32>(out as u32);
            let gy = get_from_memory::<i32>(out as u32 + 4);

            for _ in 0..30 {
                let dx = (lcg_next() % 10) as i32 - 5;
                let dy = (lcg_next() % 10) as i32 - 5;
                let tx = gx + dx;
                let ty = gy + dy;
                let world_mgr: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
                let tile = map_tile_at(world_mgr + MAP_OFFSET_IN_WORLDMGR, tx, ty);
                if tile != 0
                    && low_byte_bool(call_slot_2(self.zt_unit(), UNIT_SLOT_CAN_ENTER_TILE, tile, 1))
                    && (get_from_memory::<u8>(tile + TILE_WATER_FLAGS) & 0x3) == 0
                {
                    got_path = unsafe { BFUNIT_GET_PATH_TILE.hooked()(self.zt_unit() as *const u32, tile as *const u32, false) };
                    found_tile = tile;
                    break;
                }
            }
            if got_path {
                break;
            }
        }

        if !got_path {
            let mut gpos = [0i32; 3];
            let out = unsafe { BFENTITY_GET_GRID_POS.hooked()(self.zt_unit() as *const u32, gpos.as_mut_ptr()) };
            let mut tx = get_from_memory::<i32>(out as u32);
            let ty = get_from_memory::<i32>(out as u32 + 4);
            let world_mgr: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
            let mut tile = map_tile_at(world_mgr + MAP_OFFSET_IN_WORLDMGR, tx, ty);
            if tile != 0 {
                while crate::bftile::is_in_zoo(tile, true)
                    && (get_from_memory::<u8>(tile + TILE_WATER_FLAGS) & 0x3) != 0
                {
                    tx += 1;
                    let wm: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
                    tile = map_tile_at(wm + MAP_OFFSET_IN_WORLDMGR, tx, ty);
                    if tile == 0 {
                        break;
                    }
                }
                if tile != 0
                    && crate::bftile::is_in_zoo(tile, true)
                    && (get_from_memory::<u8>(tile + TILE_WATER_FLAGS) & 0x3) == 0
                    && unsafe { BFUNIT_GET_PATH_TILE.hooked()(self.zt_unit() as *const u32, tile as *const u32, false) }
                {
                    found_tile = tile;
                    got_path = true;
                }
            }
        }

        if got_path {
            let bs_ptr = call_slot_0(self.zt_unit(), UNIT_SLOT_GET_SPECIAL_ENTER_BS);
            let bs_bytes = vanilla_string::object_bytes(bs_ptr);
            let anim = if bs_bytes.is_empty() {
                VanillaString::new("bInWater")
            } else {
                VanillaString::from_bytes(&bs_bytes)
            };
            call_slot_1(self.zt_unit(), UNIT_SLOT_SET_TARGET_TILE, found_tile);
            unsafe { BFUNIT_GO_TO_DEST_NAMED.hooked()(self.zt_unit() as *const u32, anim.as_ptr(), 0, 1) };
            return;
        }

        let attempts = get_from_memory::<i32>(self.0 + goal_offsets::RECOVER_ATTEMPTS) - 1;
        save_to_memory(self.0 + goal_offsets::RECOVER_ATTEMPTS, attempts);
        if attempts <= 0 {
            return;
        }
        let ai_mgr: u32 = get_from_memory(base() + RVA_GLOBAL_ZTAIMGR);
        unsafe { TargetList::of_unit(self.zt_unit()).clear(&mut VanillaPool) };
        if low_byte_bool(unsafe { BFAIMGR_F_RANDOM_WALK.hooked()(ai_mgr as *const u32, self.zt_unit() as *const i32) }) {
            unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(self.zt_unit() as *const u32, false, 1) };
        }
    }

    pub fn water_recover_complete(self) {
        let attempts: i32 = get_from_memory(self.0 + goal_offsets::RECOVER_ATTEMPTS);
        if attempts <= 0 {
            self.as_goal().virtual_reset(GOAL_WATER_DROWN, 0, 0);
        } else {
            self.as_goal().virtual_clear();
            call_slot_1(self.zt_unit(), UNIT_SLOT_SET_WATER_FLAG, 0);
            call_slot_1(self.zt_unit(), UNIT_SLOT_SET_ENTERING, 0);
        }
    }
}

/// Replaces `okToTeleportTo` in the live tests, for the real and the ported goals alike.
#[cfg(feature = "reimplementation-tests")]
pub(crate) static OK_TO_TELEPORT_OVERRIDE: std::sync::Mutex<Option<fn(u32) -> bool>> = std::sync::Mutex::new(None);

/// Tile fields `okToTeleportTo` reads.
const TELEPORT_TILE_X: u32 = 0x34;
const TELEPORT_TILE_Y: u32 = 0x38;
const TELEPORT_BLOCK_FLAGS_83: u32 = 0x83;
const TELEPORT_BLOCK_BITS_83: u8 = 0x3;
const TELEPORT_BLOCK_FLAGS_85: u32 = 0x85;
const TELEPORT_BLOCK_BIT_85: u8 = 0x20;
const TELEPORT_HABITAT_FLAG_2C: u32 = 0x2c;

/// `okToTeleportTo` (`0x0061aaff`): whether a unit may be dropped on `tile`: in the zoo, neither of the blocking tile
/// flags set, and in a habitat whose `+0x2c` byte is set. A tile without a habitat answers `false`; vanilla faults.
pub(crate) fn ok_to_teleport_to(tile: u32) -> bool {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(hook) = OK_TO_TELEPORT_OVERRIDE.lock().ok().and_then(|hook| *hook) {
        return hook(tile);
    }
    if tile == 0
        || !crate::bftile::is_in_zoo(tile, true)
        || get_from_memory::<u8>(tile + TELEPORT_BLOCK_FLAGS_83) & TELEPORT_BLOCK_BITS_83 != 0
        || get_from_memory::<u8>(tile + TELEPORT_BLOCK_FLAGS_85) & TELEPORT_BLOCK_BIT_85 != 0
    {
        return false;
    }
    let manager = globals().zthabitatmgr_ptr();
    if manager.is_null() {
        return false;
    }
    let habitat = unsafe { &*manager }.get_habitat_ptr(get_from_memory(tile + TELEPORT_TILE_X), get_from_memory(tile + TELEPORT_TILE_Y));
    habitat != 0 && get_from_memory::<u8>(habitat + TELEPORT_HABITAT_FLAG_2C) != 0
}

#[detour_mod]
mod teleport_detours {
    use super::*;

    #[detour(OK_TO_TELEPORT_TO)]
    unsafe extern "cdecl" fn ok_to_teleport_to_detour(tile: *const u32) -> bool {
        ok_to_teleport_to(tile as u32)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        status()
    }
}

#[detour_mod]
mod surface_breath_detours {
    use super::*;

    #[detour(SURFACE_BREATH_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        WaterGoal(this as u32).construct_surface_breath(unit as u32, id);
        this
    }

    #[detour(SURFACE_BREATH_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        WaterGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(SURFACE_BREATH_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        WaterGoalClass::SurfaceBreath.goal_type()
    }

    #[detour(SURFACE_BREATH_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        WaterGoal(this as u32).surface_breath_init()
    }

    #[detour(SURFACE_BREATH_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        WaterGoal(this as u32).surface_breath_decide();
    }

    #[detour(SURFACE_BREATH_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        WaterGoal(this as u32).surface_breath_complete();
    }

    #[detour(SURFACE_BREATH_INVALIDATE_TARGET)]
    unsafe extern "thiscall" fn invalidate_target(this: *const u32) {
        WaterGoal(this as u32).surface_breath_invalidate_target();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalSurfaceBreath::ZTGoalSurfaceBreath", super::SURFACE_BREATH_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSurfaceBreath::~ZTGoalSurfaceBreath", super::SURFACE_BREATH_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSurfaceBreath::getType", super::SURFACE_BREATH_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalSurfaceBreath::init", super::SURFACE_BREATH_INIT_DETOUR.is_enabled()),
                ("ZTGoalSurfaceBreath::decide", super::SURFACE_BREATH_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalSurfaceBreath::complete", super::SURFACE_BREATH_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalSurfaceBreath::invalidateTarget", super::SURFACE_BREATH_INVALIDATE_TARGET_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::SURFACE_BREATH_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::SURFACE_BREATH_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::SURFACE_BREATH_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::SURFACE_BREATH_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::SURFACE_BREATH_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::SURFACE_BREATH_COMPLETE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn invalidate_target(this: u32) {
            unsafe { super::SURFACE_BREATH_INVALIDATE_TARGET_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod water_drown_detours {
    use super::*;

    #[detour(WATER_DROWN_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        WaterGoal(this as u32).construct_water_drown(unit as u32, id);
        this
    }

    #[detour(WATER_DROWN_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        WaterGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(WATER_DROWN_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        WaterGoalClass::WaterDrown.goal_type()
    }

    #[detour(WATER_DROWN_INIT)]
    unsafe extern "thiscall" fn init(this: *const u32) -> bool {
        WaterGoal(this as u32).water_drown_init()
    }

    #[detour(WATER_DROWN_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        WaterGoal(this as u32).water_drown_check_done();
    }

    #[detour(WATER_DROWN_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        WaterGoal(this as u32).water_drown_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalWaterDrown::ZTGoalWaterDrown", super::WATER_DROWN_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalWaterDrown::~ZTGoalWaterDrown", super::WATER_DROWN_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalWaterDrown::getType", super::WATER_DROWN_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalWaterDrown::init", super::WATER_DROWN_INIT_DETOUR.is_enabled()),
                ("ZTGoalWaterDrown::checkDone", super::WATER_DROWN_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalWaterDrown::complete", super::WATER_DROWN_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::WATER_DROWN_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::WATER_DROWN_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::WATER_DROWN_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init(this: u32) -> bool {
            unsafe { super::WATER_DROWN_INIT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::WATER_DROWN_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::WATER_DROWN_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

#[detour_mod]
mod water_recover_detours {
    use super::*;

    #[detour(WATER_RECOVER_CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, unit: *const u32, id: i32) -> *const u32 {
        WaterGoal(this as u32).construct_water_recover(unit as u32, id);
        this
    }

    #[detour(WATER_RECOVER_DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor(this: *const u32, flags: u8) -> *const u32 {
        WaterGoal(this as u32).as_goal().scalar_deleting_destruct(flags)
    }

    #[detour(WATER_RECOVER_GET_TYPE)]
    unsafe extern "thiscall" fn get_type(_this: *const u32) -> i32 {
        WaterGoalClass::WaterRecover.goal_type()
    }

    #[detour(WATER_RECOVER_CHECK_DONE)]
    unsafe extern "thiscall" fn check_done(this: *const u32) {
        WaterGoal(this as u32).water_recover_check_done();
    }

    #[detour(WATER_RECOVER_DECIDE)]
    unsafe extern "thiscall" fn decide(this: *const u32) {
        WaterGoal(this as u32).water_recover_decide();
    }

    #[detour(WATER_RECOVER_COMPLETE)]
    unsafe extern "thiscall" fn complete(this: *const u32) {
        WaterGoal(this as u32).water_recover_complete();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalWaterRecover::ZTGoalWaterRecover", super::WATER_RECOVER_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalWaterRecover::~ZTGoalWaterRecover", super::WATER_RECOVER_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalWaterRecover::getType", super::WATER_RECOVER_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalWaterRecover::checkDone", super::WATER_RECOVER_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalWaterRecover::decide", super::WATER_RECOVER_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalWaterRecover::complete", super::WATER_RECOVER_COMPLETE_DETOUR.is_enabled()),
            ]
        }
        pub(crate) fn constructor(this: u32, unit: u32, id: i32) -> u32 {
            unsafe { super::WATER_RECOVER_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, id) as u32 }
        }
        pub(crate) fn destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::WATER_RECOVER_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn get_type(this: u32) -> i32 {
            unsafe { super::WATER_RECOVER_GET_TYPE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn check_done(this: u32) {
            unsafe { super::WATER_RECOVER_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decide(this: u32) {
            unsafe { super::WATER_RECOVER_DECIDE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn complete(this: u32) {
            unsafe { super::WATER_RECOVER_COMPLETE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { teleport_detours::init_detours() } {
        error!("Failed to initialise okToTeleportTo detour: {e:?}");
    }
    if let Err(e) = unsafe { surface_breath_detours::init_detours() } {
        error!("Failed to initialise ZTGoalSurfaceBreath detours: {e:?}");
    }
    if let Err(e) = unsafe { water_drown_detours::init_detours() } {
        error!("Failed to initialise ZTGoalWaterDrown detours: {e:?}");
    }
    if let Err(e) = unsafe { water_recover_detours::init_detours() } {
        error!("Failed to initialise ZTGoalWaterRecover detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    use super::*;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        out.extend(teleport_detours::detour_status());
        out.extend(surface_breath_detours::test_real::status());
        out.extend(water_drown_detours::test_real::status());
        out.extend(water_recover_detours::test_real::status());
        out
    }

    pub(crate) fn allocate_raw(class: WaterGoalClass) -> WaterGoal {
        let size = class.size();
        let ptr = unsafe { OPERATOR_NEW.original()(size) } as u32;
        for offset in (0..size).step_by(4) {
            save_to_memory(ptr + offset, 0u32);
        }
        WaterGoal(ptr)
    }

    pub(crate) fn free_raw(goal: WaterGoal) {
        unsafe { OPERATOR_DELETE.original()(goal.0) };
    }

    pub(crate) fn build_real(class: WaterGoalClass, unit: u32, id: i32) -> WaterGoal {
        let goal = allocate_raw(class);
        let ret = match class {
            WaterGoalClass::SurfaceBreath => surface_breath_detours::test_real::constructor(goal.0, unit, id),
            WaterGoalClass::WaterDrown => water_drown_detours::test_real::constructor(goal.0, unit, id),
            WaterGoalClass::WaterRecover => water_recover_detours::test_real::constructor(goal.0, unit, id),
        };
        assert_eq!(ret, goal.0);
        goal
    }

    pub(crate) fn build_port(class: WaterGoalClass, unit: u32, id: i32) -> WaterGoal {
        let goal = allocate_raw(class);
        match class {
            WaterGoalClass::SurfaceBreath => goal.construct_surface_breath(unit, id),
            WaterGoalClass::WaterDrown => goal.construct_water_drown(unit, id),
            WaterGoalClass::WaterRecover => goal.construct_water_recover(unit, id),
        }
        goal
    }

    pub(crate) fn real_destruct(class: WaterGoalClass, goal: WaterGoal, flags: u8) -> u32 {
        match class {
            WaterGoalClass::SurfaceBreath => surface_breath_detours::test_real::destructor(goal.0, flags),
            WaterGoalClass::WaterDrown => water_drown_detours::test_real::destructor(goal.0, flags),
            WaterGoalClass::WaterRecover => water_recover_detours::test_real::destructor(goal.0, flags),
        }
    }

    pub(crate) fn hooked_destruct(class: WaterGoalClass, goal: WaterGoal, flags: u8) -> u32 {
        unsafe {
            match class {
                WaterGoalClass::SurfaceBreath => SURFACE_BREATH_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                WaterGoalClass::WaterDrown => WATER_DROWN_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
                WaterGoalClass::WaterRecover => WATER_RECOVER_DESTRUCTOR.hooked()(goal.0 as *const u32, flags) as u32,
            }
        }
    }

    pub(crate) fn real_get_type(class: WaterGoalClass, goal: WaterGoal) -> i32 {
        match class {
            WaterGoalClass::SurfaceBreath => surface_breath_detours::test_real::get_type(goal.0),
            WaterGoalClass::WaterDrown => water_drown_detours::test_real::get_type(goal.0),
            WaterGoalClass::WaterRecover => water_recover_detours::test_real::get_type(goal.0),
        }
    }

    pub(crate) fn real_surface_breath_init(goal: WaterGoal) -> bool {
        surface_breath_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_surface_breath_decide(goal: WaterGoal) {
        surface_breath_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_surface_breath_complete(goal: WaterGoal) {
        surface_breath_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_surface_breath_invalidate_target(goal: WaterGoal) {
        surface_breath_detours::test_real::invalidate_target(goal.0);
    }

    pub(crate) fn real_water_drown_init(goal: WaterGoal) -> bool {
        water_drown_detours::test_real::init(goal.0)
    }

    pub(crate) fn real_water_drown_check_done(goal: WaterGoal) {
        water_drown_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_water_drown_complete(goal: WaterGoal) {
        water_drown_detours::test_real::complete(goal.0);
    }

    pub(crate) fn real_water_recover_check_done(goal: WaterGoal) {
        water_recover_detours::test_real::check_done(goal.0);
    }

    pub(crate) fn real_water_recover_decide(goal: WaterGoal) {
        water_recover_detours::test_real::decide(goal.0);
    }

    pub(crate) fn real_water_recover_complete(goal: WaterGoal) {
        water_recover_detours::test_real::complete(goal.0);
    }
}
