//! `ZTAmbient`, the `BFOverlay` subclass for the things that drift across the map with their shadows and sounds (a
//! passing cloud, a flock of birds). An instance is `0x160` bytes: a `BFOverlay` plus three fields. It is still read and
//! written by un-ported vanilla code, so it keeps vanilla's layout and is built in place.
//!
//! ## Fields
//! - `+0x154`: the speed, copied from the type (`type+0x108`); `0` means the entity does not move.
//! - `+0x158`: the movement accumulator, in thousandths of a step.
//! - `+0x15c`: the `Ambients*` (`0x18` bytes, Rust `Box` memory), owned: the destructor destroys and frees it. Only the
//!   methods here read it.
//!
//! ## Behaviour
//! - `initStatusVars` runs `BFEntity`'s. For a type that is an ambient type it then builds the `Ambients` from the type's
//!   sound config (`type+0x114`), copies the speed, picks a map edge, a heading and a position along the edge from the game
//!   RNG, moves there and validates the position. Exactly three draws are made, in that order: edge (`value & 3`), heading
//!   (`value % 3`) and position along the edge (`value % map size`). A type whose base animation holds four frames always
//!   takes the middle heading, after the draw. See [`spawn`] for the table.
//! - `updatePosition` moves along the entity's rotation by a per-direction step table, at least one unit per call, carries
//!   the leftover speed in the accumulator, moves the sound source and plays the ambient sounds at level `0x32`. An entity
//!   whose tile leaves the map marks itself removed; otherwise it validates its position.
//! - `calcShadowWorldPosition` offsets the entity's position by `300` units, towards the corner the view rotation picks.
//! - `save` and `load` handle the speed and the accumulator before the `BFOverlay` data.
//!
//! ## Differences from vanilla
//! - The constructor clears only `+0x15c` and `init` only `+0x158`, so a type that fails the cast check leaves the speed as
//!   `operator_new` left it and vanilla's `updatePosition` writes through a null `Ambients`. The port skips the `Ambients`
//!   writes and the sound when `+0x15c` is null and runs the rest.
//! - A missing entity type, world manager or map, and a map side of `0` or less, are skipped where vanilla faults.
//! - `initStatusVars` destroys and frees the `Ambients` already there; vanilla leaks it. No memory for the `Ambients` is not a
//!   case: the block comes from Rust.

use crate::game_rand::next as game_rand;
use openzt_detour::generated::{
    bfentitytype::GET_BASE_ANIM,
    bfmap::TILE_TO_WORLD,
    standalone::OPERATOR_DELETE,
    ztambient::{CALC_SHADOW_WORLD_POSITION, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, INIT, INIT_STATUS_VARS, LOAD, SAVE, UPDATE_POSITION},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    ambients::Ambients,
    bfentity::{
        geometry::{world_manager, world_map},
        lifecycle,
        orientation, ENTITY_TYPE, POSITION, ROTATION,
    },
    bfoverlay,
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method, world_to_tile},
    ztmegatilemgr::entity_type_matches,
    ztscenery,
};

pub(crate) const VTABLE_ZTAMBIENT: u32 = 0x0062_d6ec;
pub(crate) const ZTAMBIENT_SIZE: usize = 0x160;

/// The vanilla layout of a `ZTAmbient`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTAmbientLayout {
    overlay: crate::bfoverlay::BFOverlayLayout,
    pub speed: i32,
    /// Movement remainder.
    pub accumulator: i32,
    /// Owned `Ambients`.
    pub ambients: u32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTAmbientLayout>() == 0x160);
    assert!(std::mem::offset_of!(ZTAmbientLayout, speed) == 0x154);
    assert!(std::mem::offset_of!(ZTAmbientLayout, accumulator) == 0x158);
    assert!(std::mem::offset_of!(ZTAmbientLayout, ambients) == 0x15c);
};

pub(crate) const SPEED: u32 = std::mem::offset_of!(ZTAmbientLayout, speed) as u32;
pub(crate) const ACCUMULATOR: u32 = std::mem::offset_of!(ZTAmbientLayout, accumulator) as u32;
pub(crate) const AMBIENTS: u32 = std::mem::offset_of!(ZTAmbientLayout, ambients) as u32;
const AMBIENTS_SIZE: u32 = 0x18;
/// The position `Ambients` plays its sounds from.
const AMBIENTS_POSITION: u32 = 0xc;
const AMBIENT_LEVEL: i32 = 0x32;

const TYPE_SPEED: u32 = 0x108;
const TYPE_AMBIENTS_NAME: u32 = 0x114;
/// `DAT_00638740`'s offset: the tag an ambient type answers to `isCastClass`.
const AMBIENT_TYPE_TAG_RVA: u32 = 0x0023_8740;
/// The vector at `getBaseAnim()+0x10..+0x14` holds frames this many bytes wide.
const BASE_ANIM_FRAMES: u32 = 0x10;
const BASE_ANIM_FRAME_SIZE: i32 = 0x1c;
const FOUR_FRAME_ANIM: i32 = 4;
const FOUR_FRAME_HEADING: u32 = 1;

const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
/// The view rotation, in the world manager.
const WORLD_VIEW_ROTATION: u32 = 0x18;
const SHADOW_OFFSET: i32 = 300;

const VTABLE_VALIDATE_POSITION: u32 = 0x84;
const VTABLE_SET_IS_REMOVED: u32 = 0xa8;

/// The `(dx, dy)` step of each rotation, `0x630d44` in the executable.
const STEP_TABLE: [(i8, i8); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

/// `ZTAmbient::ZTAmbient` (`0x4fc3aa`): the `BFOverlay` constructor, the `ZTAmbient` vtable, and no `Ambients`.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { bfoverlay::construct(this, entity_type) };
    save_to_memory(this, VTABLE_ZTAMBIENT);
    save_to_memory(this + AMBIENTS, 0u32);
}

/// `ZTAmbient::~ZTAmbient` (`0x420519`): restores the `ZTAmbient` vtable, destroys and deletes the `Ambients`, then runs
/// the `BFOverlay` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    let ambients = word(this + AMBIENTS);
    save_to_memory(this, VTABLE_ZTAMBIENT);
    unsafe {
        free_ambients(ambients);
        bfoverlay::destroy(this);
    }
}

/// A zeroed `Ambients` block (`0x18` bytes) owned by Rust, as `Box` memory: only `ZTAmbient` code reads `+0x15c`.
fn new_ambients_block() -> u32 {
    let block = Box::into_raw(Box::new([0u32; AMBIENTS_SIZE as usize / 4])) as u32;
    #[cfg(feature = "reimplementation-tests")]
    live_support::OWNED_BLOCKS.lock().unwrap().insert(block);
    block
}

/// Destroys the `Ambients` at `block` and frees it. Does nothing for `0`.
///
/// # Safety
/// `block` is `0` or a constructed `Ambients` that no entity uses any more.
unsafe fn free_ambients(block: u32) {
    if block == 0 {
        return;
    }
    unsafe { ref_from_memory::<Ambients>(block).destruct() };
    #[cfg(feature = "reimplementation-tests")]
    if !live_support::OWNED_BLOCKS.lock().unwrap().remove(&block) {
        // Built by a live test's real pole on vanilla's allocator: not ours to free.
        return;
    }
    drop(unsafe { Box::from_raw(block as *mut [u32; AMBIENTS_SIZE as usize / 4]) });
}

/// `ZTAmbient::init` (`0x4fc145`): `ZTScenery::init` (the body `BFOverlay` shares), then a cleared accumulator.
pub(crate) unsafe fn init_ambient(this: u32) {
    unsafe { ztscenery::init_scenery(this) };
    save_to_memory(this + ACCUMULATOR, 0u32);
}

/// Where `initStatusVars` puts a new ambient: the tile `(x, y)` and the rotation. `edge` is the first draw `& 3`,
/// `heading` the second `% 3` (already forced for a four-frame animation), `along` the third draw, and `width`/`height` the
/// map's sides. The tile is on the edge the first draw names and runs away from it:
///
/// | edge | tile | heading 0 | 1 | 2 |
/// |---|---|---|---|---|
/// | 0 | `(along % width, height-1)` | 1 | 0 | 7 |
/// | 1 | `(along % width, 0)` | 3 | 4 | 5 |
/// | 2 | `(width-1, along % height)` | 7 | 6 | 5 |
/// | 3 | `(0, along % height)` | 1 | 2 | 3 |
///
/// A side of `0` or less puts the coordinate along the edge at `0`.
fn spawn(edge: u32, heading: u32, along: u32, width: i32, height: i32) -> ((i32, i32), u32) {
    let along_edge = |size: i32| if size <= 0 { 0 } else { (along as i32).wrapping_rem(size) };
    let rotations: [u32; 3] = match edge & 3 {
        0 => [1, 0, 7],
        1 => [3, 4, 5],
        2 => [7, 6, 5],
        _ => [1, 2, 3],
    };
    let tile = match edge & 3 {
        0 => (along_edge(width), height.wrapping_sub(1)),
        1 => (along_edge(width), 0),
        2 => (width.wrapping_sub(1), along_edge(height)),
        _ => (0, along_edge(height)),
    };
    (tile, rotations[heading as usize % 3])
}

/// `ZTAmbient::initStatusVars` (`0x4fc160`).
pub(crate) unsafe fn init_status_vars(this: u32) {
    unsafe { lifecycle::init_status_vars(this) };
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 || !unsafe { entity_type_matches(this, AMBIENT_TYPE_TAG_RVA) } {
        return;
    }
    unsafe {
        free_ambients(word(this + AMBIENTS));
        let ambients = new_ambients_block();
        let origin = [0i32; 3];
        ref_from_memory::<Ambients>(ambients).construct(word(entity_type + TYPE_AMBIENTS_NAME) as *const u8, origin.as_ptr());
        save_to_memory(this + AMBIENTS, ambients);
        save_to_memory(this + SPEED, word(entity_type + TYPE_SPEED));

        let edge = game_rand() & 3;
        let mut heading = game_rand() % 3;
        let base_anim = GET_BASE_ANIM.hooked()(entity_type as *const u32) as u32;
        if base_anim != 0 {
            let frames = (word(base_anim + BASE_ANIM_FRAMES + 4) as i32).wrapping_sub(word(base_anim + BASE_ANIM_FRAMES) as i32) / BASE_ANIM_FRAME_SIZE;
            if frames == FOUR_FRAME_ANIM {
                heading = FOUR_FRAME_HEADING;
            }
        }
        let along = game_rand();

        let Some(map) = world_map() else { return };
        let ((x, y), rotation) = spawn(edge, heading, along, word(map + MAP_WIDTH) as i32, word(map + MAP_HEIGHT) as i32);
        let tile = [x, y, 0];
        let no_offset = [0i32; 3];
        let mut position = [0i32; 3];
        TILE_TO_WORLD.hooked()(map as *const u32, position.as_mut_ptr(), tile.as_ptr(), no_offset.as_ptr());
        orientation::set_world_pos(this, position.as_ptr() as u32);
        save_to_memory(this + ROTATION, rotation);
        let validate: unsafe extern "thiscall" fn(u32, u32) = virtual_method(this, VTABLE_VALIDATE_POSITION);
        validate(this, 0);
    }
}

/// The units one `updatePosition` call moves for speed `speed` over `delta` ticks with `accumulator` carried over:
/// `(steps, new accumulator)`. Speed `0` never moves and clears the accumulator; otherwise a call moves at least one step.
fn advance(speed: u32, accumulator: u32, delta: u32) -> (u32, u32) {
    if speed == 0 {
        return (0, 0);
    }
    let total = accumulator.wrapping_add(speed.wrapping_mul(delta));
    if total >= 1000 {
        (total / 1000, total % 1000)
    } else {
        (1, total)
    }
}

/// The `(dx, dy)` of a rotation; `(0, 0)` above `7`.
fn step_of(rotation: u32) -> (i32, i32) {
    STEP_TABLE.get(rotation as usize).map_or((0, 0), |&(dx, dy)| (i32::from(dx), i32::from(dy)))
}

/// `ZTAmbient::updatePosition` (`0x434e9c`, vtable `+0x44`). Touch nothing after `setIsRemoved`: the entity may be freed.
pub(crate) unsafe fn update_position(this: u32, delta: u32) {
    let speed = word(this + SPEED);
    if speed == 0 {
        save_to_memory(this + ACCUMULATOR, 0u32);
        return;
    }
    let (steps, accumulator) = advance(speed, word(this + ACCUMULATOR), delta);
    save_to_memory(this + ACCUMULATOR, accumulator);

    let (dx, dy) = step_of(word(this + ROTATION));
    let current: [i32; 3] = get_from_memory(this + POSITION);
    let position = [current[0].wrapping_add(dx.wrapping_mul(steps as i32)), current[1].wrapping_add(dy.wrapping_mul(steps as i32)), current[2]];
    unsafe { orientation::set_world_pos(this, position.as_ptr() as u32) };

    let ambients = word(this + AMBIENTS);
    if ambients != 0 {
        for (axis, value) in position.into_iter().enumerate() {
            save_to_memory(ambients + AMBIENTS_POSITION + axis as u32 * 4, value);
        }
        unsafe { ref_from_memory::<Ambients>(ambients).play(delta as i32, AMBIENT_LEVEL) };
    }

    let (tile_x, tile_y) = (world_to_tile(position[0]), world_to_tile(position[1]));
    let inside = world_map().is_some_and(|map| tile_x >= 0 && tile_y >= 0 && tile_x < word(map + MAP_WIDTH) as i32 && tile_y < word(map + MAP_HEIGHT) as i32);
    unsafe {
        if inside {
            let validate: unsafe extern "thiscall" fn(u32, u32) = virtual_method(this, VTABLE_VALIDATE_POSITION);
            validate(this, 0);
        } else {
            let set_is_removed: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(this, VTABLE_SET_IS_REMOVED);
            set_is_removed(this, 1, 0);
        }
    }
}

/// The shadow's world position for an entity at `(x, y)` under view rotation `view`: `300` units to the corner the
/// rotation picks.
fn shadow_position(x: i32, y: i32, view: i32) -> (i32, i32) {
    match view {
        0 => (x.wrapping_sub(SHADOW_OFFSET), y.wrapping_add(SHADOW_OFFSET)),
        1 => (x.wrapping_add(SHADOW_OFFSET), y.wrapping_add(SHADOW_OFFSET)),
        2 => (x.wrapping_add(SHADOW_OFFSET), y.wrapping_sub(SHADOW_OFFSET)),
        _ => (x.wrapping_sub(SHADOW_OFFSET), y.wrapping_sub(SHADOW_OFFSET)),
    }
}

/// `ZTAmbient::calcShadowWorldPosition` (`0x433cad`): writes the shadow's `x` through `out_x` and `y` through `out_y`.
pub(crate) unsafe fn calc_shadow_world_position(this: u32, out_x: u32, out_y: u32) {
    let world = world_manager();
    let view = if world == 0 { 0 } else { word(world + WORLD_VIEW_ROTATION) as i32 };
    let (x, y) = shadow_position(word(this + POSITION) as i32, word(this + POSITION + 4) as i32, view);
    save_to_memory(out_y, y);
    save_to_memory(out_x, x);
}

/// `ZTAmbient::save` (`0x47a7fd`): the speed and the accumulator, then `BFOverlay::save`; every write is attempted and the
/// result is whether all succeeded.
pub(crate) unsafe fn save(this: u32, file: *const i8) -> bool {
    unsafe {
        let speed = write_file_bytes((this + SPEED) as *const u8, 4, file);
        let accumulator = write_file_bytes((this + ACCUMULATOR) as *const u8, 4, file);
        bfoverlay::save(this, file) && speed && accumulator
    }
}

/// `ZTAmbient::load` (`0x450261`): the speed and the accumulator, then `BFOverlay::load`, which runs even after a short
/// read; the result is whether all succeeded.
pub(crate) unsafe fn load(this: u32, file: *const u8, version: u32) -> bool {
    unsafe {
        let speed = read_file_bytes((this + SPEED) as *mut u8, 4, file);
        let accumulator = read_file_bytes((this + ACCUMULATOR) as *mut u8, 4, file);
        bfoverlay::load(this, file, version) && speed && accumulator
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, entity_type: u32) -> *const u32 {
        unsafe { construct(this as u32, entity_type) };
        this
    }

    /// Callers ignore `EAX`.
    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy(this as u32) };
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_detour(this: *const u32, _flag: bool) {
        unsafe { init_ambient(this as u32) }
    }

    #[detour(INIT_STATUS_VARS)]
    unsafe extern "thiscall" fn init_status_vars_detour(this: *const u32) {
        unsafe { init_status_vars(this as u32) }
    }

    #[detour(UPDATE_POSITION)]
    unsafe extern "thiscall" fn update_position_detour(this: *const u32, delta: u32) {
        unsafe { update_position(this as u32, delta) }
    }

    #[detour(CALC_SHADOW_WORLD_POSITION)]
    unsafe extern "thiscall" fn calc_shadow_world_position_detour(this: *const u32, out_x: *const i32, out_y: *const i32) {
        unsafe { calc_shadow_world_position(this as u32, out_x as u32, out_y as u32) }
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        unsafe { save(this as u32, file as *const i8) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { load(this as u32, file as *const u8, version) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn init(this: u32) {
            unsafe { super::INIT_DETOUR.call(this as *const u32, false) }
        }
        pub(crate) fn init_status_vars(this: u32) {
            unsafe { super::INIT_STATUS_VARS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update_position(this: u32, delta: u32) {
            unsafe { super::UPDATE_POSITION_DETOUR.call(this as *const u32, delta) }
        }
        pub(crate) fn calc_shadow_world_position(this: u32, out_x: u32, out_y: u32) {
            unsafe { super::CALC_SHADOW_WORLD_POSITION_DETOUR.call(this as *const u32, out_x as *const i32, out_y as *const i32) }
        }
        pub(crate) fn save(this: u32, file: *const i8) -> bool {
            unsafe { super::SAVE_DETOUR.call(this as *const u32, file as *const u32) }
        }
        pub(crate) fn load(this: u32, file: *const u8, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this as *const u32, file as *const u32, version) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztambient detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::{collections::BTreeSet, sync::Mutex};

    /// The `Ambients` blocks the port allocated. The live battery also gives entities blocks from vanilla's allocator (the
    /// real pole builds them); those are destroyed but never freed through Rust.
    pub(super) static OWNED_BLOCKS: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_matches_the_edge_table() {
        let tile = |edge, heading| spawn(edge, heading, 1234, 100, 80);
        assert_eq!(tile(0, 0), ((34, 79), 1));
        assert_eq!(tile(0, 1), ((34, 79), 0));
        assert_eq!(tile(0, 2), ((34, 79), 7));
        assert_eq!(tile(1, 0), ((34, 0), 3));
        assert_eq!(tile(1, 1), ((34, 0), 4));
        assert_eq!(tile(1, 2), ((34, 0), 5));
        assert_eq!(tile(2, 0), ((99, 34), 7));
        assert_eq!(tile(2, 1), ((99, 34), 6));
        assert_eq!(tile(2, 2), ((99, 34), 5));
        assert_eq!(tile(3, 0), ((0, 34), 1));
        assert_eq!(tile(3, 1), ((0, 34), 2));
        assert_eq!(tile(3, 2), ((0, 34), 3));
    }

    #[test]
    fn spawn_survives_an_empty_map() {
        assert_eq!(spawn(0, 0, 5, 0, 0), ((0, -1), 1));
        assert_eq!(spawn(2, 1, 5, -3, 0), ((-4, 0), 6));
    }

    #[test]
    fn advance_moves_at_least_one_step() {
        assert_eq!(advance(0, 777, 50), (0, 0));
        assert_eq!(advance(10, 0, 5), (1, 50));
        assert_eq!(advance(10, 990, 5), (1, 40));
        assert_eq!(advance(500, 0, 7), (3, 500));
        assert_eq!(advance(1000, 0, 2), (2, 0));
    }

    #[test]
    fn steps_follow_the_rotation() {
        assert_eq!(step_of(0), (0, -1));
        assert_eq!(step_of(3), (1, 1));
        assert_eq!(step_of(7), (-1, -1));
        assert_eq!(step_of(8), (0, 0));
        assert_eq!(step_of(u32::MAX), (0, 0));
    }

    #[test]
    fn shadow_offsets_by_view_rotation() {
        assert_eq!(shadow_position(1000, 2000, 0), (700, 2300));
        assert_eq!(shadow_position(1000, 2000, 1), (1300, 2300));
        assert_eq!(shadow_position(1000, 2000, 2), (1300, 1700));
        assert_eq!(shadow_position(1000, 2000, 3), (700, 1700));
        assert_eq!(shadow_position(1000, 2000, 9), (700, 1700));
    }
}
