//! The movement behind `BFUnit::updatePosition`: `BFMoveMod`'s `update`, `load` and `save`, `BFMove::update`, and the
//! `doProgress` bodies of the free, path and 3D path classes, with the 3D one's `reset`, `save` and `load`.
//!
//! `BFMoveMod` ([`MoveMod`]) is embedded in the unit: the mode, the owner and the move object it owns. The object is a
//! Rust box ([`MoveObject`]) that stands for all three vanilla classes. It keeps their `{vtable, owner, map}` start,
//! holds its type in the padding after it and the 3D state where `BF3DPathMove` has it. [`BFMove`] is a handle on one.
//! Its vtable is a trap whose slots only log, so a vanilla virtual call on the object does not jump into its data.
//! An object without that vtable is vanilla's: it is freed and reset through its own vtable, `BFMove::update` calls its
//! `doProgress` through it, and only its `{vtable, owner, map}` start is read.
//!
//! The vanilla classes' vtables reach `BFMove::update`, the three `doProgress` bodies and the 3D movement's `reset`,
//! `save` and `load` through detours. The free and path movements' `load` is a `return true` folded with that of many
//! unrelated classes, detoured for all of them.
//!
//! `update` replaces an object whose type is not the mode. `load` answers false for a type with no class, where vanilla
//! reads through a null object, and frees an object the unit already had, which vanilla leaks. Every method that
//! vanilla dispatches virtually on the unit is dispatched through the unit's vtable here too.
//!
//! The 3D movement walks the unit's path list a node at a time. It starts a step towards the first node when the
//! state's `new_step` byte is set, interpolates between the position at that moment and that position plus the offset
//! to the node's grid position, and pops the node once the unit's grid position equals it. `reset` only sets
//! `new_step`.
//!
//! The 2D path movement walks the same list, whose first node is the tile the unit is leaving: it heads from the
//! unit's tile to the node after it (validating that step), turns with `BFMap::getTurningDirection`, moves `step` units
//! along the turned direction and pops the first node when it leaves that node's tile. Units whose `diagonalOK`
//! answers true while `ZTAIMgr`'s corner-cutting byte is set head for the first node itself and are not limited on
//! diagonals. A step onto a tile off the map, where vanilla reads through a null tile, is refused like any other step
//! the map does not allow.

use std::sync::atomic::{AtomicU32, Ordering};

use openzt_detour::generated::{
    bf3dpathmove::{DO_PROGRESS as PATH_3D_DO_PROGRESS, GET_TYPE as PATH_3D_GET_TYPE, LOAD as PATH_3D_LOAD, RESET as PATH_3D_RESET, SAVE as PATH_3D_SAVE},
    bfentity::{SET_DIRECTION as BFENTITY_SET_DIRECTION, SET_WORLD_POS as BFENTITY_SET_WORLD_POS},
    bffreemove::{DO_PROGRESS as FREE_DO_PROGRESS, VF_RETURN1 as MOVE_LOAD_NOTHING},
    bfmap::VALIDATE as BFMAP_VALIDATE,
    bfmove::{DESTRUCTOR_1 as BFMOVE_DESTRUCTOR_1, UPDATE as BFMOVE_UPDATE},
    bfmovefactory::{CREATE as BFMOVEFACTORY_CREATE, DESTRUCTOR_1 as BFMOVEFACTORY_DESTRUCTOR_1},
    bfmovemod::{LOAD as MOVE_MOD_LOAD, SAVE as MOVE_MOD_SAVE, UPDATE as MOVE_MOD_UPDATE},
    bfpathmove::DO_PROGRESS as PATH_DO_PROGRESS,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{
    bfunit_offsets, map, no_position, tick::truncated_sqrt, BFUnit, GLOBAL_ZTAIMGR, MOVE_MODE_3D_PATH, MOVE_MODE_FREE, MOVE_MODE_PATH,
    POSITION, ROTATION,
};
use crate::bfmap::{self, occupancy};
use crate::{
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    globals::get_module_base,
    util::{ftol_low32_f64, get_from_memory, save_to_memory, virtual_method},
    ztaimgr::{TargetList, VanillaPool},
};

/// Vtable RVAs (`zoo.exe` base `0x00400000`) for `BFMove`, its three concrete subclasses, and `BFMoveFactory`.
const BFMOVE_VTABLE_RVA: u32 = 0x0023_2184;
const BFFREEMOVE_VTABLE_RVA: u32 = 0x0023_2144;
const BFPATHMOVE_VTABLE_RVA: u32 = 0x0023_2164;
const BF3DPATHMOVE_VTABLE_RVA: u32 = 0x0023_0d08;
const BFMOVEFACTORY_VTABLE_RVA: u32 = 0x0023_22a4;
/// Vanilla allocation size for `BFFreeMove` and `BFPathMove`.
const SIMPLE_MOVE_SIZE: u32 = 0x10;

/// The start of every move object.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct BFMoveFields {
    pub vtable: u32,
    pub owner: u32,
    /// The `BFMap` embedded in the world manager.
    pub map: u32,
    /// The mode the object moves in. Padding in vanilla's objects.
    pub kind: u32,
}

/// The 3D movement's state, after [`BFMoveFields`].
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct Path3DState {
    /// The unit's position when the current step began.
    pub start: [i32; 3],
    /// The world offset from [`Self::start`] to the step's end.
    pub delta: [i32; 3],
    /// The truncated length of [`Self::delta`].
    pub length: i32,
    /// How far along the step the unit is.
    pub covered: i32,
    /// Set to begin a new step on the next progress.
    pub new_step: u8,
    _gap_25: [u8; 3],
}

/// The object `unit+0x1c4` owns. Only the 3D movement uses `state`.
#[repr(C)]
struct MoveObject {
    fields: BFMoveFields,
    state: Path3DState,
}

/// The slots of the vanilla move vtable, with the argument counts their callers push.
#[repr(C)]
struct TrapVtable {
    delete: unsafe extern "thiscall" fn(u32, u32) -> u32,
    save: unsafe extern "thiscall" fn(u32, u32) -> u32,
    load: unsafe extern "thiscall" fn(u32, u32, u32) -> u32,
    get_type: unsafe extern "thiscall" fn(u32) -> u32,
    update: unsafe extern "thiscall" fn(u32, u32) -> u32,
    init: unsafe extern "thiscall" fn(u32) -> u32,
    reset: unsafe extern "thiscall" fn(u32) -> u32,
    do_progress: unsafe extern "thiscall" fn(u32, u32) -> u32,
}

static TRAP_VTABLE: TrapVtable = TrapVtable {
    delete: trap_1::<0x0>,
    save: trap_1::<0x4>,
    load: trap_2::<0x8>,
    get_type: trap_0::<0xc>,
    update: trap_1::<0x10>,
    init: trap_0::<0x14>,
    reset: trap_0::<0x18>,
    do_progress: trap_1::<0x1c>,
};

/// How many vanilla virtual calls have landed on a move object.
static TRAP_HITS: AtomicU32 = AtomicU32::new(0);

fn trapped(object: u32, slot: u32) -> u32 {
    TRAP_HITS.fetch_add(1, Ordering::Relaxed);
    error!("Vanilla code called slot {slot:#x} of the move object at {object:#x}");
    0
}

unsafe extern "thiscall" fn trap_0<const SLOT: u32>(this: u32) -> u32 {
    trapped(this, SLOT)
}

unsafe extern "thiscall" fn trap_1<const SLOT: u32>(this: u32, _: u32) -> u32 {
    trapped(this, SLOT)
}

unsafe extern "thiscall" fn trap_2<const SLOT: u32>(this: u32, _: u32, _: u32) -> u32 {
    trapped(this, SLOT)
}

fn trap_vtable() -> u32 {
    std::ptr::addr_of!(TRAP_VTABLE) as u32
}

/// Offsets from the start of a move object.
pub(crate) mod move_offsets {
    use super::{BFMoveFields, Path3DState};
    use std::mem::{offset_of, size_of};

    const STATE: u32 = size_of::<BFMoveFields>() as u32;
    pub const OWNER: u32 = offset_of!(BFMoveFields, owner) as u32;
    pub const MAP: u32 = offset_of!(BFMoveFields, map) as u32;
    pub const KIND: u32 = offset_of!(BFMoveFields, kind) as u32;
    pub const START: u32 = STATE + offset_of!(Path3DState, start) as u32;
    pub const DELTA: u32 = STATE + offset_of!(Path3DState, delta) as u32;
    pub const LENGTH: u32 = STATE + offset_of!(Path3DState, length) as u32;
    pub const COVERED: u32 = STATE + offset_of!(Path3DState, covered) as u32;
    pub const NEW_STEP: u32 = STATE + offset_of!(Path3DState, new_step) as u32;
    pub const SIZE: u32 = STATE + size_of::<Path3DState>() as u32;
}

const _: () = {
    use move_offsets::*;
    assert!(OWNER == 4 && MAP == 8 && KIND == 0xc && SIZE == 0x34);
    assert!(std::mem::size_of::<MoveObject>() == SIZE as usize && std::mem::size_of::<TrapVtable>() == 0x20);
    assert!(START == 0x10 && DELTA == 0x1c && LENGTH == 0x28 && COVERED == 0x2c && NEW_STEP == 0x30);
};

const OBJECT_SLOT_DELETE: u32 = 0x0;
const OBJECT_SLOT_RESET: u32 = 0x18;
const OBJECT_SLOT_DO_PROGRESS: u32 = 0x1c;
const UNIT_SLOT_VALIDATE_POSITION: u32 = 0x84;
const UNIT_SLOT_RESET_MOVE_ANIM: u32 = 0x138;
const UNIT_SLOT_INTO_NEW_TILE: u32 = 0x150;
const UNIT_SLOT_INVALIDATE_TARGET: u32 = 0x17c;
const UNIT_SLOT_DIAGONAL_OK: u32 = 0x1ac;
const UNIT_SLOT_REACHED_DESTINATION: u32 = 0x1b4;
const UNIT_SLOT_GET_NEXT_POS: u32 = 0x1b8;

/// The product of the entity's footprint `x` and `y` (`cFootprintX`, `cFootprintY`), which `addToMap` stores.
const FOOTPRINT_AREA: u32 = 0x150;
const TILE_GRID_POSITION: u32 = 0x34;
const TILE_FLAGS: u32 = 0x85;
/// `ZTAIMgr`'s byte that lets units whose `diagonalOK` answers true cut corners.
const AIMGR_CORNER_CUTTING: u32 = 0x120;

const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const MAP_TILE_SIZE: u32 = 0x8c;

/// The speed-time product that is one unit of distance.
const PROGRESS_PER_UNIT: u32 = 1000;
/// The longest step the 2D path movement takes, and the one it takes instead of a longer one.
const MAX_PATH_STEP: u32 = 0x40;
const LONG_PATH_STEP: u32 = 0x10;
/// The `(x, y)` offset of each direction (the table at `0x00630d44`).
const DIRECTION_OFFSETS: [[i32; 2]; 8] = [[0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1]];
/// The factor of a diagonal's components (the double at `0x006353f8`).
const DIAGONAL_FACTOR: f64 = 0.7072;
/// The first save version that holds the type of the move object apart from the mode.
const FIRST_VERSION_WITH_MOVE_TYPE: u32 = 0x5d;
/// The type `BFMoveMod::save` writes for no object.
const NO_MOVE_TYPE: i32 = -1;
/// The first save version that holds the whole 3D state.
const FIRST_VERSION_WITH_3D_STATE: u32 = 0x60;

/// The step `update` takes for `total` (speed times elapsed time) and the remainder it keeps: whole units of distance,
/// or a step of `1` that keeps everything when there is not yet one.
fn progress_step(total: u32) -> (u32, u32) {
    if total < PROGRESS_PER_UNIT {
        (1, total)
    } else {
        (total / PROGRESS_PER_UNIT, total % PROGRESS_PER_UNIT)
    }
}

/// The elevation level of the world height `z`: sixteen units each, rounding down.
fn elevation_level(z: i32) -> i32 {
    if z < 0 {
        z.wrapping_sub(0xf) / 16
    } else {
        z / 16
    }
}

/// The tile coordinates of a world position. A tile is `64` wide; vanilla rounds towards zero.
fn tile_coordinates([x, y, _]: [i32; 3]) -> (i32, i32) {
    (x / 64, y / 64)
}

/// The map's tile at `(x, y)`, or `0` outside the map.
fn tile_at(map: u32, x: i32, y: i32) -> u32 {
    if x < 0 || y < 0 || x >= get_from_memory::<i32>(map + MAP_WIDTH) || y >= get_from_memory::<i32>(map + MAP_HEIGHT) {
        return 0;
    }
    let index = get_from_memory::<i32>(map + MAP_WIDTH).wrapping_mul(y).wrapping_add(x) as u32;
    get_from_memory::<u32>(map + MAP_TILES).wrapping_add(index.wrapping_mul(MAP_TILE_SIZE))
}

/// The `(x, y)` a 2D path step of `step` towards `direction` moves by; a value that is not a direction (such as `-1`)
/// moves nowhere. A diagonal step at least `(32 - radius) * 2` long on the `x` axis is limited, when `limited` says
/// so: it becomes the direction's components scaled by [`DIAGONAL_FACTOR`] and truncated, times that length less one.
/// Both truncate to zero (see `docs/vanilla-quirks.md`).
fn path_step_offset(direction: i32, step: u32, footprint_area: i32, limited: bool) -> [i32; 2] {
    let offset = usize::try_from(direction).ok().and_then(|index| DIRECTION_OFFSETS.get(index)).copied().unwrap_or([0, 0]);
    let moved = offset.map(|part| part.wrapping_mul(step as i32));
    // Only a diagonal moves on both axes.
    if !limited || moved[0] == 0 || moved[1] == 0 {
        return moved;
    }
    let radius = if footprint_area > 4 { 5 } else { 0x14 };
    let limit: i32 = (0x20 - radius) * 2;
    if moved[0].wrapping_abs() < limit {
        return moved;
    }
    offset.map(|part| ftol_low32_f64(f64::from(part) * DIAGONAL_FACTOR).wrapping_mul(limit - 1))
}

/// The direction behind a unit facing `direction`; `-1` stays `-1`.
fn opposite_direction(direction: i32) -> u32 {
    if direction == -1 {
        u32::MAX
    } else {
        direction.wrapping_sub(4) as u32 & 7
    }
}

/// The position `covered` along a step of `length`. A step of no length is not divided.
fn interpolate(start: [i32; 3], delta: [i32; 3], covered: i32, length: i32) -> [i32; 3] {
    std::array::from_fn(|axis| {
        let scaled = delta[axis].wrapping_mul(covered);
        let offset = if length > 0 { scaled / length } else { scaled };
        start[axis].wrapping_add(offset)
    })
}

/// The world offset of a grid offset: tiles are `64` wide and an elevation level `16` high.
fn grid_to_world_offset([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x.wrapping_shl(6), y.wrapping_shl(6), z.wrapping_shl(4)]
}

/// The unit's embedded `BFMoveMod`, addressed by its raw pointer (`unit + 0x1bc`): the mode, the owner and the move
/// object, or null.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MoveMod(pub u32);

const MODE: u32 = 0x0;
const MOD_OWNER: u32 = bfunit_offsets::MOVE_OWNER - bfunit_offsets::MOVE_MODE;
const MOD_OBJECT: u32 = bfunit_offsets::MOVE_OBJECT - bfunit_offsets::MOVE_MODE;

impl MoveMod {
    pub fn of_unit(unit: u32) -> Self {
        Self(unit + bfunit_offsets::MOVE_MODE)
    }

    fn mode(self) -> u32 {
        get_from_memory(self.0 + MODE)
    }

    fn object(self) -> u32 {
        get_from_memory(self.0 + MOD_OBJECT)
    }

    /// Frees the object, if there is one, and forgets it.
    pub fn delete_object(self) {
        let object = self.object();
        if object != 0 {
            BFMove(object).delete();
        }
        save_to_memory(self.0 + MOD_OBJECT, 0u32);
    }

    /// Resets the object, if there is one. Only the 3D movement has anything to reset.
    pub fn reset_object(self) {
        let object = self.object();
        if object == 0 {
            return;
        }
        let movement = BFMove(object);
        if !movement.is_own() {
            let reset = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(object, OBJECT_SLOT_RESET) };
            unsafe { reset(object) };
        } else if movement.kind() == MOVE_MODE_3D_PATH {
            movement.path_3d_reset();
        }
    }

    /// Makes and stores the object of `move_type`; null for a type with no class.
    fn create_object(self, move_type: u32) -> u32 {
        let object = match move_type {
            MOVE_MODE_FREE | MOVE_MODE_PATH | MOVE_MODE_3D_PATH => BFMove::allocate(get_from_memory(self.0 + MOD_OWNER), move_type).0,
            _ => 0,
        };
        save_to_memory(self.0 + MOD_OBJECT, object);
        object
    }

    /// `BFMoveMod::update(elapsed)` (`0x00435c0b`): makes the object match the mode, then updates it.
    pub fn update(self, elapsed: u32) {
        let object = self.object();
        if object != 0 && !(BFMove(object).is_own() && BFMove(object).kind() == self.mode()) {
            self.delete_object();
        }
        if self.object() == 0 {
            self.create_object(self.mode());
        }
        let object = self.object();
        if object != 0 {
            BFMove(object).update(elapsed);
        }
    }

    /// `BFMoveMod::load(file, version)` (`0x00456f0a`): the mode, the object's type from version `0x5d` (the mode
    /// before it), and for a type that is not negative a new object that loads itself.
    pub fn load(self, file: u32, version: u32) -> bool {
        let bytes = file as *const u8;
        let mut ok = unsafe { read_file_bytes((self.0 + MODE) as *mut u8, 4, bytes) };
        let mut move_type = 0i32;
        if version >= FIRST_VERSION_WITH_MOVE_TYPE {
            ok &= unsafe { read_file_bytes(std::ptr::addr_of_mut!(move_type) as *mut u8, 4, bytes) };
        } else {
            move_type = self.mode() as i32;
        }
        if move_type < 0 {
            return ok;
        }
        self.delete_object();
        let object = self.create_object(move_type as u32);
        if object == 0 {
            return false;
        }
        // The free and path movements save nothing.
        let loaded = BFMove(object).kind() != MOVE_MODE_3D_PATH || BFMove(object).path_3d_load(file, version);
        ok && loaded
    }

    /// `BFMoveMod::save(file)` (`0x004773db`): the mode, the object's type (`-1` for none) and the object. Every
    /// write is attempted.
    pub fn save(self, file: u32) -> bool {
        let bytes = file as *const i8;
        let mut ok = unsafe { write_file_bytes((self.0 + MODE) as *const u8, 4, bytes) };
        let object = self.object();
        let move_type = if object == 0 { NO_MOVE_TYPE } else { BFMove(object).kind() as i32 };
        ok &= unsafe { write_file_bytes(std::ptr::addr_of!(move_type) as *const u8, 4, bytes) };
        let object = self.object();
        if object != 0 && BFMove(object).kind() == MOVE_MODE_3D_PATH {
            ok &= BFMove(object).path_3d_save(file);
        }
        ok
    }
}

/// A handle on a move object, addressed by its raw pointer. All reads and writes are volatile through the address,
/// because the unit methods that movement calls can reach the same object again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BFMove(pub u32);

impl BFMove {
    fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }

    fn owner(self) -> u32 {
        self.read(move_offsets::OWNER)
    }

    fn map(self) -> u32 {
        self.read(move_offsets::MAP)
    }

    /// An object of `kind` that starts a new 3D step, its start and delta holding "no position" as
    /// `BF3DPathMove`'s constructor leaves them.
    fn allocate(owner: u32, kind: u32) -> Self {
        let object = Box::new(MoveObject {
            fields: BFMoveFields { vtable: trap_vtable(), owner, map: map() as u32, kind },
            state: Path3DState { start: no_position(), delta: no_position(), length: 0, covered: 0, new_step: 1, _gap_25: [0; 3] },
        });
        Self(Box::into_raw(object) as u32)
    }

    /// Whether [`Self::allocate`] made the object. Only such an object has a [`Self::kind`].
    pub fn is_own(self) -> bool {
        self.read::<u32>(0) == trap_vtable()
    }

    pub fn kind(self) -> u32 {
        self.read(move_offsets::KIND)
    }

    /// Frees the object through the allocator that made it.
    fn delete(self) {
        if self.is_own() {
            drop(unsafe { Box::from_raw(self.0 as *mut MoveObject) });
        } else {
            let delete = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.0, OBJECT_SLOT_DELETE) };
            unsafe { delete(self.0, 1) };
        }
    }

    /// `BFMove::update(elapsed)` (`0x00435c42`): turns the unit's speed over `elapsed` into a distance for
    /// `doProgress` while it moves, and ends with the unit's `validatePosition`.
    pub fn update(self, elapsed: u32) {
        let owner = self.owner();
        save_to_memory(owner + bfunit_offsets::STEP_REMAINDER, 0u32);
        let speed: u32 = get_from_memory(owner + bfunit_offsets::SPEED);
        if get_from_memory::<u8>(owner + bfunit_offsets::MOVING) != 0 && speed != 0 {
            let (step, remainder) = progress_step(speed.wrapping_mul(elapsed));
            save_to_memory(owner + bfunit_offsets::STEP_REMAINDER, remainder);
            if self.do_progress(step) {
                save_to_memory(self.owner() + bfunit_offsets::IGNORES_BLOCKING, 0u8);
            }
        }
        let owner = self.owner();
        let validate = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(owner, UNIT_SLOT_VALIDATE_POSITION) };
        unsafe { validate(owner, 1) };
    }

    /// `doProgress`, virtual on a vanilla object. Ours has only the trap vtable.
    fn do_progress(self, step: u32) -> bool {
        if !self.is_own() {
            let do_progress = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(self.0, OBJECT_SLOT_DO_PROGRESS) };
            // Only the low byte of the answer is defined.
            return unsafe { do_progress(self.0, step) } as u8 != 0;
        }
        match self.kind() {
            MOVE_MODE_FREE => self.free_do_progress(step),
            MOVE_MODE_PATH => self.path_do_progress(step),
            _ => self.path_3d_do_progress(step),
        }
    }

    /// Moves the unit to `position` and `direction`, taking it off the map first and putting it back when that changes
    /// its tile (or either tile is off the map). Answers whether it did.
    fn move_owner(self, position: [i32; 3], from_tile: u32, to_tile: u32, direction: Option<u32>) -> bool {
        let (map, owner) = (self.map(), self.owner());
        let same_tile = to_tile != 0 && to_tile == from_tile;
        if !same_tile {
            occupancy::remove_unit(map, owner);
        }
        unsafe { BFENTITY_SET_WORLD_POS.hooked()(owner as *const u32, position.as_ptr().cast()) };
        if let Some(direction) = direction {
            unsafe { BFENTITY_SET_DIRECTION.hooked()(owner as *const u32, direction) };
        }
        if !same_tile {
            occupancy::add_unit(map, owner);
        }
        !same_tile
    }

    /// `BFFreeMove::doProgress(step)` (`0x00499a64`): one `getNextPos` step towards the destination. True once the
    /// unit is already there and faces the direction `getNextPos` answers.
    pub fn free_do_progress(self, step: u32) -> bool {
        let owner = self.owner();
        let position: [i32; 3] = get_from_memory(owner + POSITION);
        let mut next = [0i32; 3];
        // Vanilla passes the argument's own slot for the direction.
        let mut direction = step;
        let get_next_pos = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32, *mut u32, u32)>(owner, UNIT_SLOT_GET_NEXT_POS) };
        unsafe { get_next_pos(owner, next.as_mut_ptr(), &mut direction, step) };
        if next == position && direction == get_from_memory::<u32>(owner + ROTATION) {
            return true;
        }
        let map = self.map();
        let (x, y) = tile_coordinates(position);
        let from_tile = tile_at(map, x, y);
        let (x, y) = tile_coordinates(next);
        self.move_owner(next, from_tile, tile_at(map, x, y), Some(direction));
        false
    }

    /// `BFPathMove::doProgress(step)` (`0x00439cee`). True when the path is used up or unusable, the next step is
    /// refused or the unit has reached its destination.
    pub fn path_do_progress(self, step: u32) -> bool {
        let step = if step > MAX_PATH_STEP { LONG_PATH_STEP } else { step };
        let owner = self.owner();
        if owner == 0 || step == 0 {
            return false;
        }
        let path = TargetList::of_unit(owner);
        let Some(head) = path.front() else {
            return true;
        };
        let head_tile = tile_at(self.map(), head[0], head[1]);
        let destination_tile = if head_tile == 0 { 0 } else { BFUnit(owner).get_dest_tile() };
        if destination_tile == 0 {
            unsafe { path.clear(&mut VanillaPool) };
            return true;
        }
        let (x, y) = tile_coordinates(get_from_memory(owner + POSITION));
        let current = tile_at(self.map(), x, y);

        let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
        let cuts_corners = || get_from_memory::<u8>(manager + AIMGR_CORNER_CUTTING) != 0 && self.diagonal_ok();

        let reached_destination = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(owner, UNIT_SLOT_REACHED_DESTINATION) };
        // Only the low byte of the answer is defined.
        let arrived = unsafe { reached_destination(owner, destination_tile + TILE_GRID_POSITION) } as u8 != 0;

        // The tile the unit heads for, and the direction to it.
        let (ahead, heading) = if destination_tile == current {
            (current, get_from_memory::<i32>(self.owner() + bfunit_offsets::TRAVEL_DIRECTION))
        } else {
            let ahead = if cuts_corners() && !(current != 0 && current == head_tile) {
                head_tile
            } else if let Some(mut second) = TargetList::of_unit(self.owner()).second() {
                let tile = tile_at(self.map(), second[0], second[1]);
                let valid = tile != 0 && current != 0 && {
                    let climbs = (get_from_memory::<u8>(tile + TILE_FLAGS) >> 5) as i8 & 1;
                    let from = (current + TILE_GRID_POSITION) as *mut i32;
                    unsafe { BFMAP_VALIDATE.hooked()(self.map() as *const u32, from, second.as_mut_ptr(), self.owner() as *const i32, climbs) != 0 }
                };
                if !valid {
                    self.invalidate_target();
                    return true;
                }
                tile
            } else {
                0
            };
            (ahead, bfmap::tile_direction(current, ahead))
        };

        let owner = self.owner();
        let travel: i32 = get_from_memory(owner + bfunit_offsets::TRAVEL_DIRECTION);
        let turned = bfmap::turning_direction(travel, heading, owner);
        let limited = !cuts_corners();
        let footprint_area = get_from_memory(self.owner() + FOOTPRINT_AREA);
        let offset = path_step_offset(turned, step, footprint_area, limited);
        let position: [i32; 3] = get_from_memory(self.owner() + POSITION);
        let next = [position[0].wrapping_add(offset[0]), position[1].wrapping_add(offset[1]), position[2]];
        let (x, y) = tile_coordinates(next);
        let next_tile = tile_at(self.map(), x, y);
        let stays = next_tile != 0 && next_tile == current;

        // With one node left the unit stays on its tile, unless it cuts the corner onto the tile it heads for.
        let path = TargetList::of_unit(self.owner());
        if path.len() == 1 && !stays && !(cuts_corners() && next_tile != 0 && next_tile == ahead) {
            unsafe { path.clear(&mut VanillaPool) };
            return true;
        }

        if !stays {
            occupancy::remove_unit(self.map(), self.owner());
        }
        unsafe { BFENTITY_SET_WORLD_POS.hooked()(self.owner() as *const u32, next.as_ptr().cast()) };
        unsafe { BFENTITY_SET_DIRECTION.hooked()(self.owner() as *const u32, turned as u32) };
        if !stays {
            let entered = bfmap::tile_direction(current, next_tile);
            save_to_memory(self.owner() + bfunit_offsets::TRAVEL_DIRECTION, entered);
            occupancy::add_unit(self.map(), self.owner());
            if current != 0 && current == head_tile {
                unsafe { TargetList::of_unit(self.owner()).pop_front(&mut VanillaPool) };
            }
            self.into_new_tile(opposite_direction(entered));
        }

        if arrived {
            unsafe { TargetList::of_unit(self.owner()).clear(&mut VanillaPool) };
        }
        arrived
    }

    /// The unit's `diagonalOK`, virtual.
    fn diagonal_ok(self) -> bool {
        let owner = self.owner();
        let diagonal_ok = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(owner, UNIT_SLOT_DIAGONAL_OK) };
        // Only the low byte of the answer is defined.
        unsafe { diagonal_ok(owner) as u8 != 0 }
    }

    /// The unit's `invalidateTarget`, virtual.
    fn invalidate_target(self) {
        let owner = self.owner();
        let invalidate = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(owner, UNIT_SLOT_INVALIDATE_TARGET) };
        unsafe { invalidate(owner) };
    }

    /// The unit's `intoNewTile`, virtual.
    fn into_new_tile(self, direction: u32) {
        let owner = self.owner();
        let into_new_tile = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(owner, UNIT_SLOT_INTO_NEW_TILE) };
        unsafe { into_new_tile(owner, direction) };
    }

    /// `BF3DPathMove::doProgress(step)` (`0x004973d9`). True when the path is used up or the next node cannot be
    /// entered.
    pub fn path_3d_do_progress(self, step: u32) -> bool {
        let owner = self.owner();
        if owner == 0 || step == 0 {
            return false;
        }
        let path = TargetList::of_unit(owner);
        let Some(mut target) = path.front() else {
            unsafe { path.clear(&mut VanillaPool) };
            return true;
        };
        let position: [i32; 3] = get_from_memory(owner + POSITION);
        let (x, y) = tile_coordinates(position);
        let mut current = [x, y, elevation_level(position[2])];
        let map = self.map();
        let from_tile = tile_at(map, x, y);

        if target == current {
            unsafe { path.pop_front(&mut VanillaPool) };
            let Some(next) = path.front() else {
                unsafe { path.clear(&mut VanillaPool) };
                return true;
            };
            target = next;
            self.write(move_offsets::NEW_STEP, 1u8);
        }
        if self.read::<u8>(move_offsets::NEW_STEP) != 0 && !self.begin_step(position, &mut current, &mut target) {
            self.invalidate_target();
            return true;
        }

        let covered = self.read::<i32>(move_offsets::COVERED).wrapping_add(step as i32);
        let length: i32 = self.read(move_offsets::LENGTH);
        self.write(move_offsets::COVERED, covered);
        let start: [i32; 3] = self.read(move_offsets::START);
        let delta: [i32; 3] = self.read(move_offsets::DELTA);
        let mut next = interpolate(start, delta, covered, length);
        let (mut x, mut y) = tile_coordinates(next);
        // A step that runs past its end somewhere other than the node stops at the end of the step.
        if covered > length && [x, y, elevation_level(next[2])] != target {
            let start: [i32; 3] = self.read(move_offsets::START);
            let delta: [i32; 3] = self.read(move_offsets::DELTA);
            next = std::array::from_fn(|axis| delta[axis].wrapping_add(start[axis]));
            (x, y) = (target[0], target[1]);
            self.path_3d_reset();
        }
        let to_tile = tile_at(self.map(), x, y);
        if self.move_owner(next, from_tile, to_tile, None) {
            let direction = bfmap::tile_direction(to_tile, from_tile);
            self.into_new_tile(direction as u32);
        }
        false
    }

    /// Starts a step from `position` towards the node at `target`: validates the move from the grid position
    /// `current`, faces the unit, notes a change of vertical direction and stores the step. False, storing nothing,
    /// when the map refuses the move.
    fn begin_step(self, position: [i32; 3], current: &mut [i32; 3], target: &mut [i32; 3]) -> bool {
        let owner = self.owner();
        let valid = unsafe {
            BFMAP_VALIDATE.hooked()(self.map() as *const u32, current.as_mut_ptr(), target.as_mut_ptr(), owner as *const i32, 1)
        };
        if valid == 0 {
            return false;
        }
        let delta: [i32; 3] = std::array::from_fn(|axis| target[axis].wrapping_sub(current[axis]));
        self.write(move_offsets::DELTA, delta);
        let direction = bfmap::direction_of_offset(delta[0], delta[1]);
        unsafe { BFENTITY_SET_DIRECTION.hooked()(owner as *const u32, direction as u32) };

        let vertical: i32 = self.read(move_offsets::DELTA + 8);
        if get_from_memory::<i32>(owner + bfunit_offsets::VERTICAL_DIRECTION) != vertical {
            save_to_memory(owner + bfunit_offsets::VERTICAL_DIRECTION, vertical);
            let reset_anim = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(owner, UNIT_SLOT_RESET_MOVE_ANIM) };
            unsafe { reset_anim(owner) };
        }

        let delta = grid_to_world_offset(self.read(move_offsets::DELTA));
        self.write(move_offsets::DELTA, delta);
        self.write(move_offsets::START, position);
        let square = delta.iter().fold(0i32, |sum, &part| sum.wrapping_add(part.wrapping_mul(part)));
        self.write(move_offsets::LENGTH, truncated_sqrt(square) as i32);
        self.write(move_offsets::COVERED, 0i32);
        self.write(move_offsets::NEW_STEP, 0u8);
        true
    }

    /// `BF3DPathMove::getType` (`0x00492d7a`): returns `3` (`MOVE_MODE_3D_PATH`). Also shared by `cls_0x6325e4`'s
    /// vtable slot `+0x4`.
    pub fn path_3d_get_type(self) -> u32 {
        MOVE_MODE_3D_PATH as u32
    }

    /// `BF3DPathMove::reset` (`0x0041124f`).
    pub fn path_3d_reset(self) {
        self.write(move_offsets::NEW_STEP, 1u8);
    }

    /// The saved words of [`Path3DState`], in file order.
    fn path_3d_words(self) -> impl Iterator<Item = u32> {
        (move_offsets::START..move_offsets::NEW_STEP).step_by(4).map(move |offset| self.0 + offset)
    }

    /// `BF3DPathMove::save(file)` (`0x0060409f`): the `new_step` byte and the eight words. Every write is attempted.
    pub fn path_3d_save(self, file: u32) -> bool {
        let file = file as *const i8;
        let write = |address: u32, size: u32| unsafe { write_file_bytes(address as *const u8, size, file) };
        let mut ok = write(self.0 + move_offsets::NEW_STEP, 1);
        for address in self.path_3d_words() {
            ok &= write(address, 4);
        }
        ok
    }

    /// `BF3DPathMove::load(file, version)` (`0x00457210`). Older saves hold three words that are discarded, and the
    /// object is reset. Every read is attempted.
    pub fn path_3d_load(self, file: u32, version: u32) -> bool {
        let file = file as *const u8;
        let read = |address: u32, size: u32| unsafe { read_file_bytes(address as *mut u8, size, file) };
        let mut ok = read(self.0 + move_offsets::NEW_STEP, 1);
        if version < FIRST_VERSION_WITH_3D_STATE {
            let mut discarded = [0u32; 3];
            for word in &mut discarded {
                ok &= read(word as *mut u32 as u32, 4);
            }
            self.path_3d_reset();
        } else {
            for address in self.path_3d_words() {
                ok &= read(address, 4);
            }
        }
        ok
    }
}

/// Set while the live battery's "real" poles run, which reach `BFMoveMod` and the move objects' methods from inside
/// other vanilla bodies.
#[cfg(feature = "reimplementation-tests")]
static VANILLA_MOVEMENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a hooked `BFMoveMod` call goes to vanilla: only inside [`with_vanilla_movement`], and never for a unit that
/// holds one of our objects, which vanilla cannot read.
#[cfg(feature = "reimplementation-tests")]
fn runs_vanilla(move_mod: u32) -> bool {
    let object = MoveMod(move_mod).object();
    VANILLA_MOVEMENT.load(Ordering::Relaxed) && !(object != 0 && BFMove(object).is_own())
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(MOVE_MOD_UPDATE)]
    unsafe extern "thiscall" fn move_mod_update(this: *const u32, elapsed: u32) {
        #[cfg(feature = "reimplementation-tests")]
        if runs_vanilla(this as u32) {
            return unsafe { MOVE_MOD_UPDATE_DETOUR.call(this, elapsed) };
        }
        MoveMod(this as u32).update(elapsed)
    }

    #[detour(MOVE_MOD_LOAD)]
    unsafe extern "thiscall" fn move_mod_load(this: *const u32, file: *const u8, version: u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if runs_vanilla(this as u32) {
            return unsafe { MOVE_MOD_LOAD_DETOUR.call(this, file, version) };
        }
        u32::from(MoveMod(this as u32).load(file as u32, version))
    }

    #[detour(MOVE_MOD_SAVE)]
    unsafe extern "thiscall" fn move_mod_save(this: *const u32, file: *const i8) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if runs_vanilla(this as u32) {
            return unsafe { MOVE_MOD_SAVE_DETOUR.call(this, file) };
        }
        u32::from(MoveMod(this as u32).save(file as u32))
    }

    #[detour(MOVE_LOAD_NOTHING)]
    unsafe extern "thiscall" fn move_load_nothing(_this: *const u32, _file: u32, _version: u32) -> u8 {
        1
    }

    #[detour(BFMOVE_UPDATE)]
    unsafe extern "thiscall" fn move_update(this: *const u32, elapsed: u32) {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { BFMOVE_UPDATE_DETOUR.call(this, elapsed) };
        }
        BFMove(this as u32).update(elapsed)
    }

    #[detour(FREE_DO_PROGRESS)]
    unsafe extern "thiscall" fn free_move_do_progress(this: *const u32, step: u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { FREE_DO_PROGRESS_DETOUR.call(this, step) };
        }
        u32::from(BFMove(this as u32).free_do_progress(step))
    }

    #[detour(PATH_DO_PROGRESS)]
    unsafe extern "thiscall" fn path_move_do_progress(this: *const u32, step: u32) -> i8 {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { PATH_DO_PROGRESS_DETOUR.call(this, step) };
        }
        i8::from(BFMove(this as u32).path_do_progress(step))
    }

    #[detour(PATH_3D_GET_TYPE)]
    unsafe extern "thiscall" fn path_3d_move_get_type(this: *const u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { PATH_3D_GET_TYPE_DETOUR.call(this) };
        }
        BFMove(this as u32).path_3d_get_type()
    }

    #[detour(PATH_3D_DO_PROGRESS)]
    unsafe extern "thiscall" fn path_3d_move_do_progress(this: *const u32, step: u32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { PATH_3D_DO_PROGRESS_DETOUR.call(this, step) };
        }
        u32::from(BFMove(this as u32).path_3d_do_progress(step))
    }

    #[detour(PATH_3D_RESET)]
    unsafe extern "thiscall" fn path_3d_move_reset(this: *const u32) {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { PATH_3D_RESET_DETOUR.call(this) };
        }
        BFMove(this as u32).path_3d_reset()
    }

    #[detour(PATH_3D_SAVE)]
    unsafe extern "thiscall" fn path_3d_move_save(this: *const u32, file: *const u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { PATH_3D_SAVE_DETOUR.call(this, file) };
        }
        BFMove(this as u32).path_3d_save(file as u32)
    }

    #[detour(PATH_3D_LOAD)]
    unsafe extern "thiscall" fn path_3d_move_load(this: *const u32, file: *const u32, version: u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { PATH_3D_LOAD_DETOUR.call(this, file, version) };
        }
        BFMove(this as u32).path_3d_load(file as u32, version)
    }

    #[detour(BFMOVE_DESTRUCTOR_1)]
    unsafe extern "thiscall" fn move_destructor_1(this: *const u32, flags: u32) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { BFMOVE_DESTRUCTOR_1_DETOUR.call(this, flags) };
        }
        unsafe { destroy_bf_move(this as u32, flags) as *const u32 }
    }

    #[detour(BFMOVEFACTORY_CREATE)]
    unsafe extern "thiscall" fn move_factory_create(this: *const u32, unit: *const u32, kind: i32) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { BFMOVEFACTORY_CREATE_DETOUR.call(this, unit, kind) };
        }
        unsafe { bf_move_factory_create(this as u32, unit as u32, kind) as *const u32 }
    }

    #[detour(BFMOVEFACTORY_DESTRUCTOR_1)]
    unsafe extern "thiscall" fn move_factory_destructor_1(this: *const u32, flags: u8) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if VANILLA_MOVEMENT.load(Ordering::Relaxed) {
            return unsafe { BFMOVEFACTORY_DESTRUCTOR_1_DETOUR.call(this, flags) };
        }
        unsafe { destroy_bf_move_factory(this as u32, flags) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile. They take vanilla move objects.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::super::with_vanilla_movement;
        use openzt_detour::generated::{
            bf3dpathmove::{DO_PROGRESS as PATH_3D_DO_PROGRESS, LOAD as PATH_3D_LOAD, RESET as PATH_3D_RESET, SAVE as PATH_3D_SAVE},
            bffreemove::DO_PROGRESS as FREE_DO_PROGRESS,
            bfmove::UPDATE as BFMOVE_UPDATE,
            bfpathmove::DO_PROGRESS as PATH_DO_PROGRESS,
        };

        pub(crate) fn move_mod_update(this: u32, elapsed: u32) {
            unsafe { super::MOVE_MOD_UPDATE_DETOUR.call(this as *const u32, elapsed) }
        }
        pub(crate) fn move_mod_load(this: u32, file: u32, version: u32) -> bool {
            // Only the low byte of the answer is defined.
            unsafe { super::MOVE_MOD_LOAD_DETOUR.call(this as *const u32, file as *const u8, version) as u8 != 0 }
        }
        pub(crate) fn move_mod_save(this: u32, file: u32) -> bool {
            unsafe { super::MOVE_MOD_SAVE_DETOUR.call(this as *const u32, file as *const i8) as u8 != 0 }
        }
        pub(crate) fn update(this: u32, elapsed: u32) {
            unsafe { BFMOVE_UPDATE.vanilla()(this as *const u32, elapsed) }
        }
        pub(crate) fn path_do_progress(this: u32, step: u32) -> bool {
            unsafe { PATH_DO_PROGRESS.vanilla()(this as *const u32, step) != 0 }
        }
        pub(crate) fn free_do_progress(this: u32, step: u32) -> bool {
            // Only the low byte of the answer is defined.
            unsafe { FREE_DO_PROGRESS.vanilla()(this as *const u32, step) as u8 != 0 }
        }
        // The 3D bodies reach `reset` through the object's vtable, so the detours hand over while they run.
        pub(crate) fn path_3d_do_progress(this: u32, step: u32) -> bool {
            with_vanilla_movement(|| unsafe { PATH_3D_DO_PROGRESS.vanilla()(this as *const u32, step) as u8 != 0 })
        }
        pub(crate) fn path_3d_reset(this: u32) {
            unsafe { PATH_3D_RESET.vanilla()(this as *const u32) }
        }
        pub(crate) fn path_3d_save(this: u32, file: u32) -> bool {
            unsafe { PATH_3D_SAVE.vanilla()(this as *const u32, file as *const u32) }
        }
        pub(crate) fn path_3d_load(this: u32, file: u32, version: u32) -> bool {
            with_vanilla_movement(|| unsafe { PATH_3D_LOAD.vanilla()(this as *const u32, file as *const u32, version) })
        }
    }
}

/// `BFMove::~BFMove` (`0x004277aa`, deleting destructor shared by `BFMove`, `BFFreeMove`, `BFPathMove`, and `BF3DPathMove`).
pub(crate) unsafe fn destroy_bf_move(this: u32, flags: u32) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory::<u32>(this, base + BFMOVE_VTABLE_RVA);
    if (flags & 1) != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
    this
}

/// `BFMoveFactory::create` (`0x00412eec`): allocates a vanilla `BFFreeMove` (1), `BFPathMove` (2), or `BF3DPathMove` (3)
/// through `operator_new`, or returns `0` for any other kind or on allocation failure.
pub(crate) unsafe fn bf_move_factory_create(_this: u32, unit: u32, kind: i32) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    match kind {
        1 | 2 => {
            let ptr = unsafe { OPERATOR_NEW.original()(SIMPLE_MOVE_SIZE) } as u32;
            if ptr == 0 {
                return 0;
            }
            let vtable_rva = if kind == 1 { BFFREEMOVE_VTABLE_RVA } else { BFPATHMOVE_VTABLE_RVA };
            save_to_memory::<u32>(ptr, base + vtable_rva);
            save_to_memory::<u32>(ptr + move_offsets::OWNER, unit);
            save_to_memory::<u32>(ptr + move_offsets::MAP, map() as u32);
            ptr
        }
        3 => {
            let ptr = unsafe { OPERATOR_NEW.original()(move_offsets::SIZE) } as u32;
            if ptr == 0 {
                return 0;
            }
            save_to_memory::<u32>(ptr, base + BF3DPATHMOVE_VTABLE_RVA);
            save_to_memory::<u32>(ptr + move_offsets::OWNER, unit);
            save_to_memory::<u32>(ptr + move_offsets::MAP, map() as u32);
            let zero_pos = no_position();
            save_to_memory::<[i32; 3]>(ptr + move_offsets::START, zero_pos);
            save_to_memory::<[i32; 3]>(ptr + move_offsets::DELTA, zero_pos);
            save_to_memory::<i32>(ptr + move_offsets::LENGTH, 0);
            save_to_memory::<i32>(ptr + move_offsets::COVERED, 0);
            save_to_memory::<u8>(ptr + move_offsets::NEW_STEP, 1);
            ptr
        }
        _ => 0,
    }
}

/// `BFMoveFactory::~BFMoveFactory` (`0x0050293f`, deleting destructor for `BFMoveFactory` vtable `0x6322a4`).
pub(crate) unsafe fn destroy_bf_move_factory(this: u32, flags: u8) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory::<u32>(this, base + BFMOVEFACTORY_VTABLE_RVA);
    if (flags & 1) != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
    this
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit movement detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

/// Runs `run` with the hooked `BFMoveMod` bodies handing over to vanilla.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn with_vanilla_movement<R>(run: impl FnOnce() -> R) -> R {
    let before = VANILLA_MOVEMENT.swap(true, Ordering::Relaxed);
    let result = run();
    VANILLA_MOVEMENT.store(before, Ordering::Relaxed);
    result
}

/// Frees an object of ours that a unit holds, ahead of a vanilla destructor, which could not.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn delete_own_object(unit: u32) {
    let object = MoveMod::of_unit(unit).object();
    if object != 0 && BFMove(object).is_own() {
        MoveMod::of_unit(unit).delete_object();
    }
}

/// Gives a unit our object of `mode`'s class and sets the mode.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn attach_own_object(unit: u32, mode: u32) {
    save_to_memory(unit + bfunit_offsets::MOVE_MODE, mode);
    MoveMod::of_unit(unit).create_object(mode);
}

/// A move object's type: ours holds it, vanilla's answers `getType`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn object_type(object: u32) -> u32 {
    if BFMove(object).is_own() {
        return BFMove(object).kind();
    }
    let get_type = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(object, 0xc) };
    unsafe { get_type(object) }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn trap_hits() -> u32 {
    TRAP_HITS.load(Ordering::Relaxed)
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_whole_units_or_one_while_less_than_a_unit_has_built_up() {
        assert_eq!(progress_step(0), (1, 0));
        assert_eq!(progress_step(999), (1, 999));
        assert_eq!(progress_step(1000), (1, 0));
        assert_eq!(progress_step(2500), (2, 500));
        assert_eq!(progress_step(u32::MAX), (4_294_967, 295));
    }

    #[test]
    fn elevation_levels_round_down_and_tiles_towards_zero() {
        assert_eq!(elevation_level(31), 1);
        assert_eq!(elevation_level(0), 0);
        assert_eq!(elevation_level(-1), -1);
        assert_eq!(elevation_level(-16), -1);
        assert_eq!(elevation_level(-17), -2);
        assert_eq!(tile_coordinates([127, -63, 0]), (1, 0));
    }

    #[test]
    fn a_path_step_follows_the_direction_and_stalls_when_a_long_diagonal_is_limited() {
        assert_eq!(path_step_offset(2, 16, 1, true), [16, 0]);
        assert_eq!(path_step_offset(5, 16, 1, true), [-16, 16]);
        assert_eq!(path_step_offset(-1, 16, 1, true), [0, 0]);
        // A small footprint is limited from 24, a large one from 54.
        assert_eq!(path_step_offset(1, 23, 4, true), [23, -23]);
        assert_eq!(path_step_offset(1, 24, 4, true), [0, 0]);
        assert_eq!(path_step_offset(1, 53, 5, true), [53, -53]);
        assert_eq!(path_step_offset(1, 54, 5, true), [0, 0]);
        assert_eq!(path_step_offset(1, 64, 4, false), [64, -64]);
        assert_eq!(opposite_direction(2), 6);
        assert_eq!(opposite_direction(5), 1);
        assert_eq!(opposite_direction(-1), u32::MAX);
    }

    #[test]
    fn interpolation_scales_the_offset_by_the_distance_covered() {
        assert_eq!(interpolate([10, 20, 0], [64, -64, 16], 32, 91), [32, -2, 5]);
        assert_eq!(interpolate([10, 20, 0], [0, 0, 0], 5, 0), [10, 20, 0]);
        assert_eq!(grid_to_world_offset([1, -1, 2]), [64, -64, 32]);
    }
}
