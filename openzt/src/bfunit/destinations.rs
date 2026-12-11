//! `BFUnit`'s destinations, path requests and facing.
//!
//! A unit's world destination is "none" while it holds [`no_position`]. `goToDest` starts a movement behavior set
//! towards it (`bFly` for a free-moving unit, otherwise `bRun` or `bWalk`) and hands the cog goal the position;
//! `getPath` asks `ZTAIMgr` for a path to a grid position, or for a free-moving unit just sets the destination.
//!
//! The `goToDestSub` pair differs from `goToDest` in that it ignores the finished flag and sets the cog goal's
//! sub-goal position.
//!
//! Vanilla faults in `teleport` for a unit that is on no tile; the port skips the removal.

use openzt_detour::generated::{
    bfcoggoal::{SET_TARGET_POS as BFCOGGOAL_SET_TARGET_POS, SET_TARGET_POS_SUB as BFCOGGOAL_SET_TARGET_POS_SUB},
    bfentity::{GET_GRID_POS as BFENTITY_GET_GRID_POS, GET_TILE as BFENTITY_GET_TILE, SET_BS as BFENTITY_SET_BS, SET_DIRECTION as BFENTITY_SET_DIRECTION, SET_WORLD_POS as BFENTITY_SET_WORLD_POS},
    bfmap::{GET_NEAREST_DIRECTION_0 as BFMAP_GET_NEAREST_DIRECTION, TILE_TO_WORLD},
    bftile::{ADD_UNIT as BFTILE_ADD_UNIT, REMOVE_UNIT as BFTILE_REMOVE_UNIT},
    bfunit::{
        FACE_AWAY_FROM_TILE, FACE_TOWARD_ENTITY, FACE_TOWARD_TILE, GET_DEST_TILE, GET_PATH_0, GET_PATH_1, GO_TO_DEST_0, GO_TO_DEST_1, GO_TO_DEST_SUB, GO_TO_DEST_SUB_0X4A8C55,
        SET_DEST_TILE, SET_GRID_DEST, SET_MOVE_TARGET, SET_SPEED, SET_WORLD_DEST_0, SET_WORLD_DEST_1, TELEPORT,
    },
    msvc_std_basic_string::ASSIGN_0X4AB456 as STRING_ASSIGN,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{bfunit_offsets, map, movement::MoveMod, no_position, world_manager, BFUnit, GLOBAL_ZTAIMGR, MOVE_MODE_FREE};
use crate::{
    bfentity::new_owned_name,
    owned_strings::OwnedString,
    util::{get_from_memory, low_byte_bool, virtual_method, world_to_tile},
    vanilla_string::object_bytes,
    ztmapview::BFTile,
};

/// The `std::string` `"0"`, the move-target name that stands for none.
const NO_TARGET_NAME: u32 = 0x0063_9500;
const TILE_GRID_POSITION: u32 = std::mem::offset_of!(BFTile, pos) as u32;
const TILE_SIZE: u32 = std::mem::size_of::<BFTile>() as u32;
const WORLD_MAP_WIDTH: u32 = 0x34;
const WORLD_MAP_HEIGHT: u32 = 0x38;
const WORLD_TILES: u32 = 0x40;
/// A tile's offset to its centre, `tileToWorld`'s second input.
const TILE_CENTRE: [i32; 3] = [0x20, 0x20, 0];
/// `setBS`'s clear mode for a movement set.
const MOVEMENT_CLEAR_MODE: i32 = 2;

const COG_GOAL_SLOT_MOVE_TARGET_CHANGED: u32 = 0xc;
const AIMGR_SLOT_GET_PATH: u32 = 0x18;
const SLOT_SET_GRID_DEST: u32 = 0x1a0;
const SLOT_SET_WORLD_DEST: u32 = 0x1a4;

/// The behavior set that moves a unit.
fn movement_set(free_moving: bool, run: bool) -> &'static [u8] {
    if free_moving {
        b"bFly"
    } else if run {
        b"bRun"
    } else {
        b"bWalk"
    }
}

/// The world position of the grid position `(x, y, z)`: tiles are `64` wide and an elevation step `16` high.
fn grid_to_world([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x.wrapping_shl(6), y.wrapping_shl(6), z.wrapping_shl(4)]
}

/// The direction facing away from `direction` (`0..=7`), keeping `-1` for none.
fn opposite(direction: i32) -> u32 {
    if direction == -1 {
        u32::MAX
    } else {
        direction.wrapping_sub(4) as u32 & 7
    }
}

fn tile_of(entity: u32) -> i32 {
    unsafe { BFENTITY_GET_TILE.hooked()(entity as *const u32) }
}

/// The direction from one tile to another, or `-1` when either is null or they are the same.
fn nearest_direction(from: i32, to: i32) -> i32 {
    // The second register argument is unused.
    unsafe { BFMAP_GET_NEAREST_DIRECTION.hooked()(map() as u32, 0, from, to) }
}

impl BFUnit {
    fn set_direction(self, direction: u32) {
        unsafe { BFENTITY_SET_DIRECTION.hooked()(self.0 as *const u32, direction) };
    }

    fn free_moving(self) -> bool {
        self.read::<u32>(bfunit_offsets::MOVE_MODE) == MOVE_MODE_FREE
    }

    fn has_destination(self) -> bool {
        self.read::<[i32; 3]>(bfunit_offsets::DESTINATION) != no_position()
    }

    /// Runs a copy of the behavior set `name` (a `std::string`); answers whether its script loaded.
    fn start_movement_set(self, name: u32, call_flag: u8, force: u8) -> bool {
        let words = unsafe { new_owned_name(&object_bytes(name)) };
        unsafe {
            BFENTITY_SET_BS.hooked()(
                self.0 as *const u32,
                words.begin as *const u32,
                words.end as *const u32,
                words.capacity as *const u32,
                call_flag as i8,
                force as i8,
                MOVEMENT_CLEAR_MODE,
            )
        }
    }

    /// `BFUnit::goToDest(name, callFlag, force)` (`0x00422072`): unless the unit is finished or has no destination,
    /// starts the behavior set `name` (a `std::string`) and gives the cog goal the destination.
    pub fn go_to_dest(self, name: u32, call_flag: u8, force: u8) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::go_to_dest(self.0, name, u32::from(call_flag), force as i8) {
            return answer;
        }
        if self.read::<u8>(bfunit_offsets::FINISHED) != 0 || !self.has_destination() {
            return false;
        }
        let started = self.start_movement_set(name, call_flag, force);
        if started {
            let destination = (self.0 + bfunit_offsets::DESTINATION) as *const i32;
            unsafe { BFCOGGOAL_SET_TARGET_POS.hooked()((self.0 + bfunit_offsets::COG_GOAL) as *const u32, destination) };
        }
        started
    }

    /// `BFUnit::goToDest(run, force)` (`0x00422127`): [`Self::go_to_dest`] with the movement set for the unit.
    pub fn go_to_dest_moving(self, run: bool, force: u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::go_to_dest_moving(self.0, run, force) {
            return answer;
        }
        let name = OwnedString::from_bytes(movement_set(self.free_moving(), run));
        self.go_to_dest(name.as_ptr() as u32, 1, force as u8)
    }

    /// `BFUnit::goToDestSub(name, callFlag, force)` (`0x004a8c55`).
    pub fn go_to_dest_sub_named(self, name: u32, call_flag: u8, force: u8) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::go_to_dest_sub_named(self.0, name, call_flag, force) {
            return answer;
        }
        if !self.has_destination() {
            return false;
        }
        let started = self.start_movement_set(name, call_flag, force);
        if started {
            let destination = (self.0 + bfunit_offsets::DESTINATION) as *const i32;
            unsafe { BFCOGGOAL_SET_TARGET_POS_SUB.hooked()((self.0 + bfunit_offsets::COG_GOAL) as *const u32, destination) };
        }
        started
    }

    /// `BFUnit::goToDestSub(run)` (`0x004a8cfb`): [`Self::go_to_dest_sub_named`] with the movement set, unforced.
    pub fn go_to_dest_sub(self, run: bool) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::go_to_dest_sub(self.0, run) {
            return answer;
        }
        let name = OwnedString::from_bytes(movement_set(self.free_moving(), run));
        self.go_to_dest_sub_named(name.as_ptr() as u32, 1, 0)
    }

    /// `BFUnit::getPath(position, flag)` (`0x004221c3`): a path to the grid position at `position`. False for no
    /// position or no `ZTAIMgr`.
    pub fn get_path(self, position: u32, flag: u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::get_path(self.0, position, flag) {
            return answer;
        }
        if get_from_memory::<[i32; 3]>(position) == no_position() {
            return false;
        }
        if self.free_moving() {
            let set_grid_dest = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.0, SLOT_SET_GRID_DEST) };
            unsafe { set_grid_dest(self.0, position) };
            return true;
        }
        let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
        if manager == 0 {
            return false;
        }
        let mut grid = [0i32; 3];
        let result = unsafe { BFENTITY_GET_GRID_POS.hooked()(self.0 as *const u32, grid.as_mut_ptr()) };
        let start: [i32; 3] = get_from_memory(result);
        let find = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const i32, u32, u32, u32) -> u32>(manager, AIMGR_SLOT_GET_PATH) };
        low_byte_bool(unsafe { find(manager, start.as_ptr(), position, self.0, flag) })
    }

    /// `BFUnit::getPath(tile, flag)` (`0x00422238`): [`Self::get_path`] to the tile.
    pub fn get_path_to_tile(self, tile: u32, flag: bool) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::get_path_to_tile(self.0, tile, flag) {
            return answer;
        }
        self.get_path(tile.wrapping_add(TILE_GRID_POSITION), u32::from(flag))
    }

    /// `BFUnit::faceTowardTile(tile)` (`0x00426d1a`).
    pub fn face_toward_tile(self, tile: i32) {
        #[cfg(feature = "reimplementation-tests")]
        if super::live_support::intercept::face_toward_tile(self.0, tile) {
            return;
        }
        if tile != 0 {
            self.set_direction(nearest_direction(tile_of(self.0), tile) as u32);
        }
    }

    /// `BFUnit::faceTowardEntity(entity)` (`0x00426d4d`).
    pub fn face_toward_entity(self, entity: u32) {
        #[cfg(feature = "reimplementation-tests")]
        if super::live_support::intercept::face_toward_entity(self.0, entity as i32) {
            return;
        }
        if entity != 0 {
            let other = tile_of(entity);
            self.set_direction(nearest_direction(tile_of(self.0), other) as u32);
        }
    }

    /// `BFUnit::faceAwayFromTile(tile)` (`0x005aa20b`).
    pub fn face_away_from_tile(self, tile: i32) {
        if tile != 0 {
            self.set_direction(opposite(nearest_direction(tile_of(self.0), tile)));
        }
    }

    /// `BFUnit::getDestTile` (`0x00436323`): the tile of the world destination, or null off the map.
    pub fn get_dest_tile(self) -> u32 {
        let [x, y, _] = self.read::<[i32; 3]>(bfunit_offsets::DESTINATION);
        let (x, y) = (world_to_tile(x), world_to_tile(y));
        let world = world_manager();
        let width: i32 = get_from_memory(world + WORLD_MAP_WIDTH);
        let height: i32 = get_from_memory(world + WORLD_MAP_HEIGHT);
        if x < 0 || y < 0 || x >= width || y >= height {
            return 0;
        }
        let index = width.wrapping_mul(y).wrapping_add(x) as u32;
        get_from_memory::<u32>(world + WORLD_TILES).wrapping_add(index.wrapping_mul(TILE_SIZE))
    }

    /// `BFUnit::setMoveTarget(name)` (`0x00436586`): stores the `std::string` at `name`, telling the cog goal first.
    /// Does nothing for `"0"` or for the name already held.
    pub fn set_move_target(self, name: u32) {
        let wanted = object_bytes(name);
        let held = self.0 + bfunit_offsets::MOVE_TARGET_BEGIN;
        if wanted == object_bytes(NO_TARGET_NAME) || wanted == object_bytes(held) {
            return;
        }
        let cog_goal = self.0 + bfunit_offsets::COG_GOAL;
        let changed = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(cog_goal, COG_GOAL_SLOT_MOVE_TARGET_CHANGED) };
        unsafe { changed(cog_goal) };
        unsafe { STRING_ASSIGN.hooked()(held as *const std::ffi::c_void, name as *const i32) };
    }

    /// `BFUnit::setSpeed` (`0x004365e0`).
    pub fn set_speed(self, speed: u32) {
        self.write(bfunit_offsets::SPEED, speed);
    }

    /// `BFUnit::setWorldDest(position)` (`0x0043d25e`, and the copy at `0x0048bf55`): stores the destination and
    /// resets the movement object.
    pub fn set_world_dest(self, position: u32) {
        self.write(bfunit_offsets::DESTINATION, get_from_memory::<[i32; 3]>(position));
        MoveMod::of_unit(self.0).reset_object();
    }

    fn virtual_set_world_dest(self, position: u32) {
        let set = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.0, SLOT_SET_WORLD_DEST) };
        unsafe { set(self.0, position) };
    }

    /// `BFUnit::setGridDest(position)` (`0x0043d29a`): the grid position as the world destination.
    pub fn set_grid_dest(self, position: u32) {
        let world = grid_to_world(get_from_memory(position));
        self.virtual_set_world_dest(world.as_ptr() as u32);
    }

    /// `BFUnit::setDestTile(tile)` (`0x004a7a90`): the centre of `tile`, or of the "none" position for a null tile,
    /// as the world destination.
    pub fn set_dest_tile(self, tile: u32) {
        let grid: [i32; 3] = if tile == 0 { no_position() } else { get_from_memory(tile + TILE_GRID_POSITION) };
        let mut world = [0i32; 3];
        let result = unsafe { TILE_TO_WORLD.hooked()(map(), world.as_mut_ptr(), grid.as_ptr(), TILE_CENTRE.as_ptr()) };
        self.virtual_set_world_dest(result as u32);
    }

    /// `BFUnit::teleport(tile)` (`0x00602af2`): stops the unit and moves it to the centre of `tile`. False for a null
    /// tile.
    pub fn teleport(self, tile: u32) -> bool {
        if tile == 0 {
            return false;
        }
        self.stop(1, 1);
        let own = tile_of(self.0) as u32;
        if own != 0 {
            unsafe { BFTILE_REMOVE_UNIT.hooked()(own as *const u32, self.0 as *const i32) };
        }
        // `addUnit` always answers true.
        unsafe { BFTILE_ADD_UNIT.hooked()(tile as *const u32, self.0 as *const u32) };
        let grid = (tile + TILE_GRID_POSITION) as *const i32;
        let mut world = [0i32; 3];
        let result = unsafe { TILE_TO_WORLD.hooked()(map(), world.as_mut_ptr(), grid, TILE_CENTRE.as_ptr()) };
        unsafe { BFENTITY_SET_WORLD_POS.hooked()(self.0 as *const u32, result as *const glam::IVec3) };
        true
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GO_TO_DEST_0)]
    unsafe extern "thiscall" fn go_to_dest(this: *const u32, name: *const u32, call_flag: u32, force: i8) -> bool {
        BFUnit(this as u32).go_to_dest(name as u32, call_flag as u8, force as u8)
    }

    #[detour(GO_TO_DEST_1)]
    unsafe extern "thiscall" fn go_to_dest_moving(this: *const u32, run: bool, force: u32) -> bool {
        BFUnit(this as u32).go_to_dest_moving(run, force)
    }

    #[detour(GO_TO_DEST_SUB_0X4A8C55)]
    unsafe extern "thiscall" fn go_to_dest_sub_named(this: *const u32, name: *const u32, call_flag: u32, force: i8) -> bool {
        BFUnit(this as u32).go_to_dest_sub_named(name as u32, call_flag as u8, force as u8)
    }

    #[detour(GO_TO_DEST_SUB)]
    unsafe extern "thiscall" fn go_to_dest_sub(this: *const u32, run: u32) -> bool {
        BFUnit(this as u32).go_to_dest_sub(run as u8 != 0)
    }

    #[detour(GET_PATH_0)]
    unsafe extern "thiscall" fn get_path(this: *const u32, position: *const i32, flag: u32) -> bool {
        BFUnit(this as u32).get_path(position as u32, flag)
    }

    #[detour(GET_PATH_1)]
    unsafe extern "thiscall" fn get_path_to_tile(this: *const u32, tile: *const u32, flag: bool) -> bool {
        BFUnit(this as u32).get_path_to_tile(tile as u32, flag)
    }

    #[detour(FACE_TOWARD_TILE)]
    unsafe extern "thiscall" fn face_toward_tile(this: *const u32, tile: i32) {
        BFUnit(this as u32).face_toward_tile(tile)
    }

    #[detour(FACE_TOWARD_ENTITY)]
    unsafe extern "thiscall" fn face_toward_entity(this: *const u32, entity: i32) {
        BFUnit(this as u32).face_toward_entity(entity as u32)
    }

    #[detour(FACE_AWAY_FROM_TILE)]
    unsafe extern "thiscall" fn face_away_from_tile(this: *const u32, tile: *const u32) {
        #[cfg(feature = "reimplementation-tests")]
        if crate::bfunit::live_support::intercept::face_away_from_tile(this as u32, tile as u32) {
            return;
        }
        BFUnit(this as u32).face_away_from_tile(tile as i32)
    }

    #[detour(GET_DEST_TILE)]
    unsafe extern "thiscall" fn get_dest_tile(this: *const u32) -> i32 {
        BFUnit(this as u32).get_dest_tile() as i32
    }

    #[detour(SET_MOVE_TARGET)]
    unsafe extern "thiscall" fn set_move_target(this: *const u32, name: *const u32) {
        BFUnit(this as u32).set_move_target(name as u32)
    }

    #[detour(SET_SPEED)]
    unsafe extern "thiscall" fn set_speed(this: *const u32, speed: u32) {
        BFUnit(this as u32).set_speed(speed)
    }

    #[detour(SET_WORLD_DEST_0)]
    unsafe extern "thiscall" fn set_world_dest(this: *const u32, position: *const glam::IVec3) {
        BFUnit(this as u32).set_world_dest(position as u32)
    }

    #[detour(SET_WORLD_DEST_1)]
    unsafe extern "thiscall" fn set_world_dest_copy(this: *const u32, position: *const glam::IVec3) {
        BFUnit(this as u32).set_world_dest(position as u32)
    }

    #[detour(SET_GRID_DEST)]
    unsafe extern "thiscall" fn set_grid_dest(this: *const u32, position: *const glam::IVec3) {
        BFUnit(this as u32).set_grid_dest(position as u32)
    }

    #[detour(SET_DEST_TILE)]
    unsafe extern "thiscall" fn set_dest_tile(this: *const u32, tile: *const u32) {
        BFUnit(this as u32).set_dest_tile(tile as u32)
    }

    #[detour(TELEPORT)]
    unsafe extern "thiscall" fn teleport(this: *const u32, tile: *const std::ffi::c_void) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(result) = crate::bfunit::live_support::intercept::teleport(this as u32, tile as u32) {
            return result;
        }
        BFUnit(this as u32).teleport(tile as u32)
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn go_to_dest(this: u32, name: u32, call_flag: u32, force: i8) -> bool {
            unsafe { super::GO_TO_DEST_0_DETOUR.call(this as *const u32, name as *const u32, call_flag, force) }
        }
        pub(crate) fn go_to_dest_moving(this: u32, run: bool, force: u32) -> bool {
            unsafe { super::GO_TO_DEST_1_DETOUR.call(this as *const u32, run, force) }
        }
        pub(crate) fn go_to_dest_sub_named(this: u32, name: u32, call_flag: u32, force: i8) -> bool {
            unsafe { super::GO_TO_DEST_SUB_0X4A8C55_DETOUR.call(this as *const u32, name as *const u32, call_flag, force) }
        }
        pub(crate) fn go_to_dest_sub(this: u32, run: u32) -> bool {
            unsafe { super::GO_TO_DEST_SUB_DETOUR.call(this as *const u32, run) }
        }
        pub(crate) fn get_path(this: u32, position: u32, flag: u32) -> bool {
            unsafe { super::GET_PATH_0_DETOUR.call(this as *const u32, position as *const i32, flag) }
        }
        pub(crate) fn get_path_to_tile(this: u32, tile: u32, flag: bool) -> bool {
            unsafe { super::GET_PATH_1_DETOUR.call(this as *const u32, tile as *const u32, flag) }
        }
        pub(crate) fn face_toward_tile(this: u32, tile: i32) {
            unsafe { super::FACE_TOWARD_TILE_DETOUR.call(this as *const u32, tile) }
        }
        pub(crate) fn face_toward_entity(this: u32, entity: u32) {
            unsafe { super::FACE_TOWARD_ENTITY_DETOUR.call(this as *const u32, entity as i32) }
        }
        pub(crate) fn face_away_from_tile(this: u32, tile: u32) {
            unsafe { super::FACE_AWAY_FROM_TILE_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn get_dest_tile(this: u32) -> u32 {
            unsafe { super::GET_DEST_TILE_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn set_move_target(this: u32, name: u32) {
            unsafe { super::SET_MOVE_TARGET_DETOUR.call(this as *const u32, name as *const u32) }
        }
        pub(crate) fn set_speed(this: u32, speed: u32) {
            unsafe { super::SET_SPEED_DETOUR.call(this as *const u32, speed) }
        }
        pub(crate) fn set_world_dest(this: u32, position: u32) {
            unsafe { super::SET_WORLD_DEST_0_DETOUR.call(this as *const u32, position as *const glam::IVec3) }
        }
        pub(crate) fn set_world_dest_copy(this: u32, position: u32) {
            unsafe { super::SET_WORLD_DEST_1_DETOUR.call(this as *const u32, position as *const glam::IVec3) }
        }
        pub(crate) fn set_grid_dest(this: u32, position: u32) {
            unsafe { super::SET_GRID_DEST_DETOUR.call(this as *const u32, position as *const glam::IVec3) }
        }
        pub(crate) fn set_dest_tile(this: u32, tile: u32) {
            unsafe { super::SET_DEST_TILE_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn teleport(this: u32, tile: u32) -> bool {
            unsafe { super::TELEPORT_DETOUR.call(this as *const u32, tile as *const std::ffi::c_void) }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit destination detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_moving_units_fly_whatever_was_asked() {
        assert_eq!(movement_set(true, true), b"bFly");
        assert_eq!(movement_set(true, false), b"bFly");
        assert_eq!(movement_set(false, true), b"bRun");
        assert_eq!(movement_set(false, false), b"bWalk");
    }

    #[test]
    fn grid_positions_scale_by_tile_and_elevation_step() {
        assert_eq!(grid_to_world([3, -2, 5]), [192, -128, 80]);
    }

    #[test]
    fn facing_away_turns_half_way_round_and_keeps_none() {
        assert_eq!(opposite(0), 4);
        assert_eq!(opposite(3), 7);
        assert_eq!(opposite(6), 2);
        assert_eq!(opposite(-1), u32::MAX);
    }
}
