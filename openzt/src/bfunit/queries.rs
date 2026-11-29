//! `BFUnit`'s cost, validity and terrain queries.
//!
//! A tile's edge cost to a cardinal neighbour is `1`, or the sentinel [`max_cost`] when a cliff or fence blocks it.
//! `fencesOK` can raise it to `8` or add `15`, and a unit flagged `field_20f` standing on the tile pays `2` or `4` to
//! turn. A diagonal edge costs the largest of the four cardinal edges around the corner, plus `13` when it would cut a
//! path corner. `getPathCost` adds the destination's `getTerrainCost` and caps the sum at the sentinel. The cost
//! methods call each other through the unit's vtable wherever vanilla does, so subclass overrides apply.
//!
//! Vanilla faults on a null entity type in `getMinHeight`/`getMaxHeight` (the port answers `0`), on a diagonal edge
//! that leads off the map (the port answers the sentinel) and in the turn cost of a unit that is on no tile (the port
//! charges none).
//!
//! `tileFilter` takes two stack arguments (`RET 0x8`) that the generated entry omits, so it is declared here.

use openzt_detour::generated::{
    bfentity::{GET_TILE as BFENTITY_GET_TILE, SET_WORLD_POS as BFENTITY_SET_WORLD_POS, VALIDATE_POSITION as BFENTITY_VALIDATE_POSITION},
    bfmap::{GET_HEIGHT_ABOVE_TERRAIN as BFMAP_GET_HEIGHT_ABOVE_TERRAIN, GET_NEIGHBOR_0 as BFMAP_GET_NEIGHBOR, SET_HEIGHT_ABOVE_TERRAIN as BFMAP_SET_HEIGHT_ABOVE_TERRAIN},
    bftile::{GET_CORNER_ELEVATION, HAS_UNIT, IS_CLEAR_FOR_WALK_BY, IS_GENTLY_SLOPED, IS_IN_ZOO},
    bfunit::{
        CAN_IGNORE_BLOCKING, CHECK_ELEVATION, CLIFFS_OK, FENCES_OK, GET_COST, GET_EDGE_COST, GET_HEIGHT_ABOVE_TERRAIN, GET_MAX_HEIGHT, GET_MIN_HEIGHT, GET_PATH_COST,
        GET_TERRAIN_COST, IS_BLOCKED, IS_MAX_COST_FOR_ALL, IS_NON_PATH_STEEP, IS_SAME_TILE, IS_SNAP_TO_GROUND, SET_HEIGHT_ABOVE_TERRAIN, VALIDATE_POSITION,
    },
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{bfunit_offsets, map, BFUnit, ENTITY_TYPE, MOVE_MODE_PATH, POSITION, ROTATION, UNIT_TYPE_TAG_RVA};
use crate::{
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    ztmapview::BFTile,
    ztmegatilemgr::entity_type_matches,
};

/// `BFUnit::tileFilter(tile, flag)`; the flag is unused.
const BFUNIT_TILE_FILTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> u32> = FunctionDef::new(0x0042_3ac2);

const MAX_COST_RVA: u32 = 0x0023_5494;
/// The type-cast argument `isBlocked` passes when it asks whether the unit is an entity.
const ENTITY_TAG_RVA: u32 = 0x0023_9360;
const SNAP_TO_GROUND: u32 = 0x140;
const TYPE_MIN_HEIGHT: u32 = 0x114;
const TYPE_MAX_HEIGHT: u32 = 0x118;

const SLOT_GET_SWIMS: u32 = 0xbc;
const SLOT_FENCES_OK: u32 = 0x158;
const SLOT_CLIFFS_OK: u32 = 0x15c;
const SLOT_GET_EDGE_COST: u32 = 0x160;
const SLOT_GET_TERRAIN_COST: u32 = 0x164;
const SLOT_GET_UNDERWATER: u32 = 0x16c;
const SLOT_CAN_IGNORE_BLOCKING: u32 = 0x18c;
const SLOT_GET_NON_PATH_COST: u32 = 0x194;

const TILE_ENTITY_EDGES: u32 = std::mem::offset_of!(BFTile, north_fence) as u32;
const TILE_POSITION: u32 = std::mem::offset_of!(BFTile, pos) as u32;
const TILE_SLOPE: u32 = std::mem::offset_of!(BFTile, unknown_byte_2) as u32;
const TILE_CLIFF_BITS: u32 = std::mem::offset_of!(BFTile, cliff_bits) as u32;
const TILE_TERRAIN_FLAGS: u32 = std::mem::offset_of!(BFTile, terrain_flags) as u32;
const TILE_HABITAT_FLAGS: u32 = std::mem::offset_of!(BFTile, habitat_flags) as u32;
const TERRAIN_WATER_BITS: u8 = 0x3;
const TERRAIN_PATH_BIT: u8 = 0x8;
const HABITAT_TANK_BIT: u8 = 0x20;
/// Slope bytes a non-path tile can have without counting as steep.
const WALKABLE_SLOPES: [u8; 4] = [0x41, 0x50, 0x14, 0x05];
/// What a diagonal step that cuts a path corner adds.
const CORNER_CUT_COST: i32 = 0xd;
/// What `fencesOK`'s second answer replaces the cost with, and what its first adds.
const SLOWED_EDGE_COST: i32 = 8;
const PENALTY_EDGE_COST: i32 = 0xf;

/// The path-cost sentinel (`DAT_00635494`).
fn max_cost() -> i32 {
    get_from_memory(get_module_base("zoo.exe") as u32 + MAX_COST_RVA)
}

fn neighbor(tile: u32, direction: u32) -> u32 {
    unsafe { BFMAP_GET_NEIGHBOR.hooked()(map(), tile as *const u32, direction) }
}

fn tile_byte(tile: u32, offset: u32) -> u8 {
    get_from_memory(tile + offset)
}

fn is_path(tile: u32) -> bool {
    tile_byte(tile, TILE_TERRAIN_FLAGS) & TERRAIN_PATH_BIT != 0
}

/// The direction (`0..=7`, clockwise from `-y`) from a tile at `from` to one at `to`, or `-1` for the same tile.
fn direction_between(from: [i32; 2], to: [i32; 2]) -> i32 {
    let (x, y) = (to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]));
    match (x.signum(), y.signum()) {
        (0, -1) => 0,
        (1, -1) => 1,
        (1, 0) => 2,
        (1, 1) => 3,
        (0, 1) => 4,
        (-1, 1) => 5,
        (-1, 0) => 6,
        (-1, -1) => 7,
        _ => -1,
    }
}

/// The two cardinal directions a diagonal passes between, `(vertical, horizontal)`.
fn corner_sides(direction: u32) -> Option<(u32, u32)> {
    match direction {
        1 => Some((0, 2)),
        3 => Some((4, 2)),
        5 => Some((4, 6)),
        7 => Some((0, 6)),
        _ => None,
    }
}

/// The edge cost of a unit that has to turn from `rotation` to `direction`: `2` for a quarter turn, `4` for more than
/// that and less than a three-quarter turn the other way, otherwise `1`.
fn turn_cost(rotation: i32, direction: u32) -> i32 {
    match rotation.wrapping_sub(direction as i32).wrapping_abs() {
        2 | 6 => 2,
        3..=5 => 4,
        _ => 1,
    }
}

/// The offset of the edge entity of a tile that faces `direction`; vanilla halves the direction rounding toward zero.
fn edge_offset(direction: i32) -> u32 {
    TILE_ENTITY_EDGES.wrapping_add((direction / 2).wrapping_mul(4) as u32)
}

impl BFUnit {
    fn entity_ptr(self) -> *const u32 {
        self.0 as *const u32
    }

    fn slot_bool(self, slot: u32) -> bool {
        let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.0, slot) };
        low_byte_bool(unsafe { method(self.0) })
    }

    /// The entity type pointer when it is a `BFUnitType`.
    pub(super) fn unit_type_checked(self) -> Option<u32> {
        unsafe { entity_type_matches(self.0, UNIT_TYPE_TAG_RVA) }.then(|| self.read(ENTITY_TYPE))
    }

    pub(super) fn own_tile(self) -> u32 {
        unsafe { BFENTITY_GET_TILE.hooked()(self.entity_ptr()) as u32 }
    }

    /// `BFUnit::validatePosition` (`0x004102fc`): `BFEntity`'s.
    pub fn validate_position(self, flag: bool) {
        #[cfg(feature = "reimplementation-tests")]
        if super::live_support::intercept::validate_position(self.0, flag) {
            return;
        }
        unsafe { BFENTITY_VALIDATE_POSITION.hooked()(self.entity_ptr(), flag) };
    }

    /// `BFUnit::isSnapToGround` (`0x00410309`): the entity snaps to the ground and moves on paths.
    pub fn is_snap_to_ground(self) -> bool {
        self.read::<u8>(SNAP_TO_GROUND) != 0 && self.read::<u32>(bfunit_offsets::MOVE_MODE) == MOVE_MODE_PATH
    }

    /// `BFUnit::isSameTile` (`0x00414530`): `tile` is the tile the unit is on.
    pub fn is_same_tile(self, tile: u32) -> bool {
        let own = self.own_tile();
        tile != 0 && tile == own
    }

    /// `BFUnit::getPathCost` (`0x0041456c`): the edge cost from `from` towards `to` plus the terrain cost of `to`,
    /// at most the sentinel.
    pub fn get_path_cost(self, from: u32, to: u32) -> i32 {
        let position = |tile: u32| [get_from_memory(tile + TILE_POSITION), get_from_memory(tile + TILE_POSITION + 4)];
        let direction = direction_between(position(from), position(to));
        let edge = self.virtual_edge_cost(from, direction as u32);
        let terrain = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> i32>(self.0, SLOT_GET_TERRAIN_COST) };
        edge.wrapping_add(unsafe { terrain(self.0, to) }).min(max_cost())
    }

    fn virtual_edge_cost(self, tile: u32, direction: u32) -> i32 {
        let edge = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> i32>(self.0, SLOT_GET_EDGE_COST) };
        unsafe { edge(self.0, tile, direction) }
    }

    /// `BFUnit::getEdgeCost` (`0x004145da`): the cost of leaving `tile` towards `direction`.
    pub fn get_edge_cost(self, tile: u32, direction: u32) -> i32 {
        if direction == u32::MAX {
            return 0;
        }
        match corner_sides(direction) {
            Some((vertical, horizontal)) => self.diagonal_edge_cost(tile, direction, vertical, horizontal),
            None => self.cardinal_edge_cost(tile, direction),
        }
    }

    fn diagonal_edge_cost(self, tile: u32, direction: u32, vertical: u32, horizontal: u32) -> i32 {
        let diagonal = neighbor(tile, direction);
        let vertical_tile = neighbor(tile, vertical);
        let horizontal_tile = neighbor(tile, horizontal);
        if diagonal == 0 || vertical_tile == 0 || horizontal_tile == 0 {
            return max_cost();
        }
        let first = self.virtual_edge_cost(tile, horizontal);
        let near = first.max(self.virtual_edge_cost(tile, vertical));
        let third = self.virtual_edge_cost(horizontal_tile, vertical);
        let far = third.max(self.virtual_edge_cost(vertical_tile, horizontal));
        let cost = near.max(far);
        if is_path(tile) && is_path(diagonal) && !(is_path(vertical_tile) && is_path(horizontal_tile)) {
            cost.wrapping_add(CORNER_CUT_COST)
        } else {
            cost
        }
    }

    fn cardinal_edge_cost(self, tile: u32, direction: u32) -> i32 {
        let cliffs = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(self.0, SLOT_CLIFFS_OK) };
        if !low_byte_bool(unsafe { cliffs(self.0, tile, direction) }) {
            return max_cost();
        }
        let (mut penalty, mut slowed) = (0u8, 0u8);
        let fences = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, *mut u8, *mut u8) -> u32>(self.0, SLOT_FENCES_OK) };
        if !low_byte_bool(unsafe { fences(self.0, tile, direction, &mut penalty, &mut slowed) }) {
            return max_cost();
        }
        let mut cost = 1;
        if self.read::<u8>(bfunit_offsets::FIELD_20F) != 0 {
            let own = self.own_tile();
            let position = |tile: u32| get_from_memory::<[i32; 3]>(tile + TILE_POSITION);
            if own != 0 && position(tile) == position(own) {
                cost = turn_cost(self.read(ROTATION), direction);
            }
        }
        if slowed != 0 {
            cost = SLOWED_EDGE_COST;
        }
        if penalty != 0 {
            cost += PENALTY_EDGE_COST;
        }
        cost
    }

    /// `BFUnit::isMaxCostForAll` (`0x004146d4`): outside the zoo, water for a unit that cannot swim, or a tank tile
    /// for a unit that cannot go under water.
    pub fn is_max_cost_for_all(self, tile: u32) -> bool {
        if !low_byte_bool(unsafe { IS_IN_ZOO.hooked()(tile as *const u32, 0) }) {
            return true;
        }
        if !self.slot_bool(SLOT_GET_SWIMS) && tile_byte(tile, TILE_TERRAIN_FLAGS) & TERRAIN_WATER_BITS != 0 {
            return true;
        }
        !self.slot_bool(SLOT_GET_UNDERWATER) && tile_byte(tile, TILE_HABITAT_FLAGS) & HABITAT_TANK_BIT != 0
    }

    /// `BFUnit::cliffsOK` (`0x00414798`): the tile's two cliff bits for `direction` are at most `1`.
    pub fn cliffs_ok(self, tile: u32, direction: u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::cliffs_ok(self.0, tile, direction) {
            return answer;
        }
        // The shift is of one byte by the low five bits of the count, so counts from eight leave nothing.
        let bits = u32::from(tile_byte(tile, TILE_CLIFF_BITS)) >> (direction & 0x1f);
        bits & 3 <= 1
    }

    /// `BFUnit::tileFilter` (`0x00423ac2`): there is a tile and it is not maximally costly for everyone.
    pub fn tile_filter(self, tile: u32) -> bool {
        tile != 0 && !self.is_max_cost_for_all(tile)
    }

    /// `BFUnit::isBlocked` (`0x00423bc6`): the tile is not clear to walk through and the unit cannot ignore that.
    pub fn is_blocked(self, tile: u32) -> bool {
        let entity = if unsafe { entity_type_matches(self.0, ENTITY_TAG_RVA) } { self.0 } else { 0 };
        if unsafe { IS_CLEAR_FOR_WALK_BY.hooked()(tile as *const u32, entity as *const u32) } {
            return false;
        }
        let ignores = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(self.0, SLOT_CAN_IGNORE_BLOCKING) };
        !low_byte_bool(unsafe { ignores(self.0, tile) })
    }

    /// `BFUnit::isNonPathSteep` (`0x0044045e`): a non-path tile with a slope units struggle on.
    pub fn is_non_path_steep(tile: u32) -> bool {
        if is_path(tile) {
            return false;
        }
        let slope = tile_byte(tile, TILE_SLOPE);
        slope != 0 && !WALKABLE_SLOPES.contains(&slope)
    }

    /// `BFUnit::getMinHeight` (`0x0048c2cc`).
    pub fn get_min_height(self) -> i32 {
        self.unit_type_checked().map_or(0, |unit_type| get_from_memory(unit_type + TYPE_MIN_HEIGHT))
    }

    /// `BFUnit::getMaxHeight` (`0x0048c2f7`).
    pub fn get_max_height(self) -> i32 {
        self.unit_type_checked().map_or(0, |unit_type| get_from_memory(unit_type + TYPE_MAX_HEIGHT))
    }

    /// `BFUnit::setHeightAboveTerrain` (`0x00492a51`): moves the unit to `height` above the terrain under it.
    pub fn set_height_above_terrain(self, height: i32) {
        let mut position: [i32; 3] = self.read(POSITION);
        unsafe {
            BFMAP_SET_HEIGHT_ABOVE_TERRAIN.hooked()(map(), position.as_mut_ptr() as *const u32, height);
            BFENTITY_SET_WORLD_POS.hooked()(self.entity_ptr(), position.as_ptr() as *const glam::IVec3);
        }
    }

    /// `BFUnit::getHeightAboveTerrain` (`0x00602c74`).
    pub fn get_height_above_terrain(self) -> i32 {
        unsafe { BFMAP_GET_HEIGHT_ABOVE_TERRAIN.hooked()(map(), (self.0 + POSITION) as *const glam::IVec3) }
    }

    /// `BFUnit::checkElevation` (`0x00493e1c`): `height` is the elevation of one of the corners of `to`.
    pub fn check_elevation(self, _from: u32, _from_height: i32, to: u32, height: i32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::check_elevation(self.0, _from_height, height) {
            return answer;
        }
        [1, 7, 3, 5].into_iter().any(|corner| height == unsafe { GET_CORNER_ELEVATION.hooked()(to as *const u32, corner) })
    }

    /// `BFUnit::canIgnoreBlocking` (`0x006022bf`).
    pub fn can_ignore_blocking(self, _tile: u32) -> u8 {
        self.read(bfunit_offsets::IGNORES_BLOCKING)
    }

    /// `BFUnit::fencesOK` (`0x00602307`): clears both outputs and answers whether neither this tile nor its neighbour
    /// has an entity on the shared edge. `direction` `-1` is always fine.
    ///
    /// # Safety
    /// `penalty` and `slowed` are writable.
    pub unsafe fn fences_ok(self, tile: u32, direction: u32, penalty: *mut u8, slowed: *mut u8) -> bool {
        save_to_memory(penalty as u32, 0u8);
        save_to_memory(slowed as u32, 0u8);
        if tile == 0 {
            return false;
        }
        if direction == u32::MAX {
            return true;
        }
        let other = neighbor(tile, direction);
        if other == 0 {
            return false;
        }
        let near: u32 = get_from_memory(tile.wrapping_add(edge_offset(direction as i32)));
        let far: u32 = get_from_memory(other.wrapping_add(edge_offset((direction.wrapping_sub(4) & 7) as i32)));
        near == 0 && far == 0
    }

    /// `BFUnit::getCost` (`0x0060238f`): `1` on a path, otherwise the unit's non-path cost.
    pub fn get_cost(self, tile: u32) -> i32 {
        if is_path(tile) {
            return 1;
        }
        let non_path = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(self.0, SLOT_GET_NON_PATH_COST) };
        unsafe { non_path(self.0) }
    }

    /// `BFUnit::getTerrainCost` (`0x006023ac`): `1` for the unit's own tile, the sentinel for a tile that is closed or
    /// blocked, the sentinel minus `4` for a steep one, otherwise [`Self::get_cost`], plus `3` when another unit is
    /// there.
    pub fn get_terrain_cost(self, tile: u32) -> i32 {
        let cost = self.get_cost(tile);
        if self.is_same_tile(tile) {
            return 1;
        }
        if self.is_max_cost_for_all(tile) || self.is_blocked(tile) {
            return max_cost();
        }
        if !is_path(tile) && tile_byte(tile, TILE_SLOPE) != 0 && !low_byte_bool(unsafe { IS_GENTLY_SLOPED.hooked()(tile as *const u32) }) {
            return max_cost().wrapping_sub(4);
        }
        if unsafe { HAS_UNIT.hooked()(tile as *const u32, 0, 0, 0, 0) } {
            return cost.wrapping_add(3);
        }
        if is_path(tile) {
            1
        } else {
            cost
        }
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(VALIDATE_POSITION)]
    unsafe extern "thiscall" fn validate_position(this: *const u32, flag: bool) {
        BFUnit(this as u32).validate_position(flag)
    }

    #[detour(IS_SNAP_TO_GROUND)]
    unsafe extern "thiscall" fn is_snap_to_ground(this: *const u32) -> u32 {
        u32::from(BFUnit(this as u32).is_snap_to_ground())
    }

    #[detour(IS_SAME_TILE)]
    unsafe extern "thiscall" fn is_same_tile(this: *const u32, tile: *const u32) -> u8 {
        u8::from(BFUnit(this as u32).is_same_tile(tile as u32))
    }

    #[detour(GET_PATH_COST)]
    unsafe extern "thiscall" fn get_path_cost(this: *const u32, from: i32, to: i32) -> u32 {
        BFUnit(this as u32).get_path_cost(from as u32, to as u32) as u32
    }

    #[detour(GET_EDGE_COST)]
    unsafe extern "thiscall" fn get_edge_cost(this: *const u32, tile: *const u32, direction: u32) -> i32 {
        BFUnit(this as u32).get_edge_cost(tile as u32, direction)
    }

    #[detour(IS_MAX_COST_FOR_ALL)]
    unsafe extern "thiscall" fn is_max_cost_for_all(this: *const u32, tile: *const u32) -> u32 {
        u32::from(BFUnit(this as u32).is_max_cost_for_all(tile as u32))
    }

    #[detour(CLIFFS_OK)]
    unsafe extern "thiscall" fn cliffs_ok(this: *const u32, tile: *const u32, direction: u32) -> bool {
        BFUnit(this as u32).cliffs_ok(tile as u32, direction)
    }

    #[detour(BFUNIT_TILE_FILTER)]
    unsafe extern "thiscall" fn tile_filter(this: *const u32, tile: *const u32, _flag: bool) -> u32 {
        u32::from(BFUnit(this as u32).tile_filter(tile as u32))
    }

    #[detour(IS_BLOCKED)]
    unsafe extern "thiscall" fn is_blocked(this: *const u32, tile: *const std::ffi::c_void) -> u32 {
        u32::from(BFUnit(this as u32).is_blocked(tile as u32))
    }

    /// Vanilla ignores `ECX`; the one argument is the tile.
    #[detour(IS_NON_PATH_STEEP)]
    unsafe extern "stdcall" fn is_non_path_steep(tile: i32) -> u32 {
        u32::from(BFUnit::is_non_path_steep(tile as u32))
    }

    #[detour(GET_MIN_HEIGHT)]
    unsafe extern "thiscall" fn get_min_height(this: *const u32) -> i32 {
        BFUnit(this as u32).get_min_height()
    }

    #[detour(GET_MAX_HEIGHT)]
    unsafe extern "thiscall" fn get_max_height(this: *const u32) -> i32 {
        BFUnit(this as u32).get_max_height()
    }

    #[detour(SET_HEIGHT_ABOVE_TERRAIN)]
    unsafe extern "thiscall" fn set_height_above_terrain(this: *const u32, height: i32) {
        BFUnit(this as u32).set_height_above_terrain(height)
    }

    #[detour(CHECK_ELEVATION)]
    unsafe extern "thiscall" fn check_elevation(this: *const u32, from: *const u32, from_height: i32, to: *const u32, height: i32) -> bool {
        BFUnit(this as u32).check_elevation(from as u32, from_height, to as u32, height)
    }

    #[detour(CAN_IGNORE_BLOCKING)]
    unsafe extern "thiscall" fn can_ignore_blocking(this: *const u32, tile: u32) -> u8 {
        BFUnit(this as u32).can_ignore_blocking(tile)
    }

    #[detour(FENCES_OK)]
    unsafe extern "thiscall" fn fences_ok(this: *const u32, tile: *const u32, direction: u32, penalty: *const bool, slowed: *const bool) -> u32 {
        u32::from(unsafe { BFUnit(this as u32).fences_ok(tile as u32, direction, penalty as *mut u8, slowed as *mut u8) })
    }

    #[detour(GET_COST)]
    unsafe extern "thiscall" fn get_cost(this: *const u32, tile: *const u32) -> u32 {
        BFUnit(this as u32).get_cost(tile as u32) as u32
    }

    #[detour(GET_TERRAIN_COST)]
    unsafe extern "thiscall" fn get_terrain_cost(this: *const u32, tile: *const u32) -> i32 {
        BFUnit(this as u32).get_terrain_cost(tile as u32)
    }

    #[detour(GET_HEIGHT_ABOVE_TERRAIN)]
    unsafe extern "thiscall" fn get_height_above_terrain(this: *const u32) -> i32 {
        BFUnit(this as u32).get_height_above_terrain()
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn validate_position(this: u32, flag: bool) {
            unsafe { super::VALIDATE_POSITION_DETOUR.call(this as *const u32, flag) }
        }
        pub(crate) fn is_snap_to_ground(this: u32) -> u32 {
            unsafe { super::IS_SNAP_TO_GROUND_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_same_tile(this: u32, tile: u32) -> u8 {
            unsafe { super::IS_SAME_TILE_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn get_path_cost(this: u32, from: u32, to: u32) -> i32 {
            unsafe { super::GET_PATH_COST_DETOUR.call(this as *const u32, from as i32, to as i32) as i32 }
        }
        pub(crate) fn get_edge_cost(this: u32, tile: u32, direction: u32) -> i32 {
            unsafe { super::GET_EDGE_COST_DETOUR.call(this as *const u32, tile as *const u32, direction) }
        }
        pub(crate) fn is_max_cost_for_all(this: u32, tile: u32) -> u32 {
            unsafe { super::IS_MAX_COST_FOR_ALL_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn cliffs_ok(this: u32, tile: u32, direction: u32) -> bool {
            unsafe { super::CLIFFS_OK_DETOUR.call(this as *const u32, tile as *const u32, direction) }
        }
        pub(crate) fn tile_filter(this: u32, tile: u32) -> u32 {
            unsafe { super::BFUNIT_TILE_FILTER_DETOUR.call(this as *const u32, tile as *const u32, false) }
        }
        pub(crate) fn is_blocked(this: u32, tile: u32) -> u32 {
            unsafe { super::IS_BLOCKED_DETOUR.call(this as *const u32, tile as *const std::ffi::c_void) }
        }
        pub(crate) fn is_non_path_steep(tile: u32) -> u32 {
            unsafe { super::IS_NON_PATH_STEEP_DETOUR.call(tile as i32) }
        }
        pub(crate) fn get_min_height(this: u32) -> i32 {
            unsafe { super::GET_MIN_HEIGHT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_max_height(this: u32) -> i32 {
            unsafe { super::GET_MAX_HEIGHT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_height_above_terrain(this: u32, height: i32) {
            unsafe { super::SET_HEIGHT_ABOVE_TERRAIN_DETOUR.call(this as *const u32, height) }
        }
        pub(crate) fn check_elevation(this: u32, from: u32, from_height: i32, to: u32, height: i32) -> bool {
            unsafe { super::CHECK_ELEVATION_DETOUR.call(this as *const u32, from as *const u32, from_height, to as *const u32, height) }
        }
        pub(crate) fn can_ignore_blocking(this: u32, tile: u32) -> u8 {
            unsafe { super::CAN_IGNORE_BLOCKING_DETOUR.call(this as *const u32, tile) }
        }
        pub(crate) fn fences_ok(this: u32, tile: u32, direction: u32, penalty: &mut u8, slowed: &mut u8) -> u32 {
            unsafe { super::FENCES_OK_DETOUR.call(this as *const u32, tile as *const u32, direction, penalty as *mut u8 as *const bool, slowed as *mut u8 as *const bool) }
        }
        pub(crate) fn get_cost(this: u32, tile: u32) -> i32 {
            unsafe { super::GET_COST_DETOUR.call(this as *const u32, tile as *const u32) as i32 }
        }
        pub(crate) fn get_terrain_cost(this: u32, tile: u32) -> i32 {
            unsafe { super::GET_TERRAIN_COST_DETOUR.call(this as *const u32, tile as *const u32) }
        }
        pub(crate) fn get_height_above_terrain(this: u32) -> i32 {
            unsafe { super::GET_HEIGHT_ABOVE_TERRAIN_DETOUR.call(this as *const u32) }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit query detours: {e:?}");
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
    fn directions_run_clockwise_from_minus_y() {
        let expected = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];
        for (direction, (x, y)) in expected.into_iter().enumerate() {
            assert_eq!(direction_between([5, 5], [5 + x * 3, 5 + y * 3]), direction as i32);
        }
        assert_eq!(direction_between([5, 5], [5, 5]), -1);
    }

    #[test]
    fn only_odd_directions_have_corner_sides() {
        assert_eq!(corner_sides(1), Some((0, 2)));
        assert_eq!(corner_sides(3), Some((4, 2)));
        assert_eq!(corner_sides(5), Some((4, 6)));
        assert_eq!(corner_sides(7), Some((0, 6)));
        assert!([0, 2, 4, 6, 9].into_iter().all(|direction| corner_sides(direction).is_none()));
    }

    #[test]
    fn turning_costs_by_the_size_of_the_difference() {
        let costs: Vec<i32> = (0..8).map(|direction| turn_cost(0, direction)).collect();
        assert_eq!(costs, [1, 1, 2, 4, 4, 4, 2, 1]);
        assert_eq!(turn_cost(6, 0), 2);
    }

    #[test]
    fn edges_are_paired_by_halving_the_direction() {
        assert_eq!(edge_offset(0), TILE_ENTITY_EDGES);
        assert_eq!(edge_offset(1), TILE_ENTITY_EDGES);
        assert_eq!(edge_offset(6), TILE_ENTITY_EDGES + 12);
    }
}
