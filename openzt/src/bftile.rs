//! `BFTile`'s queries, writers, lifecycle and persistence, and the two screen-rectangle helpers its edge code uses.
//!
//! ## Tile layout used here
//! `+0x00` the unit list's sentinel, `+0x04..+0x14` four occupant slots (two rows of two), `+0x14..+0x24` one fence per
//! even direction (N, E, S, W), `+0x24..+0x34` the screen rectangle `[x0, y0, x1, y1]` the tile's edges cover, `+0x34`
//! the `[x, y]` map position, `+0x3c` the elevation, `+0x4c` the saved path, `+0x50..+0x5c` the terrain image's layer
//! `vector`, `+0x80` the terrain type, `+0x81` the slope, `+0x82` two edge-flag bits per even direction, `+0x83` bits
//! `0x3` water, `0x8` path and `0x40` inside the zoo, `+0x85` bit `0x1` set when the tile needs redrawing, `+0x86`
//! non-zero on a tile whose shape may change.
//!
//! ## Differences from vanilla
//! Vanilla faults on a null tile, a null fence or unit, a missing terrain manager, or before the world exists; the port
//! does nothing for those.

use openzt_detour::{
    generated::{
        bftile::{
            ADD_EDGE, ADD_UNIT, CAN_CHANGE_SHAPE, CLEAR, CONSTRUCTOR, GET_MAX_ELEVATION, GET_MIN_ELEVATION, HAS_UNIT, IS_CLEAR_FOR_WALK, IS_CLEAR_FOR_WALK_BY, IS_IN_ZOO, LOAD,
            REMOVE_ALL_EDGES, REMOVE_EDGE, REMOVE_UNIT, SAVE, SET_TERRAIN_TYPE, VALIDATE_POSITIONS,
        },
        standalone::{DEALLOCATE as READ_BYTES_FROM_FILE, EXPAND_RECT, SCALE_RECT, WRITE_BYTES_TO_FILE},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        geometry::{footprint_of, world_manager},
        APP, APP_GUARD, APP_GUARD_INIT,
    },
    bfmap::{corner_elevation, elevation::set_edge_flag, loaded_terrain_info},
    std_vectors,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_list::{self, WORD_NODE_SIZE},
};

/// The size of a tile; the map keeps them in one array.
pub(crate) const TILE_SIZE: u32 = 0x8c;
const TILE_OCCUPANTS: u32 = 0x04;
const TILE_POSITION: u32 = 0x34;
const TILE_ELEVATION: u32 = 0x3c;
const TILE_SAVED_PATH: u32 = 0x4c;
const TILE_IMAGE_LAYERS: u32 = 0x50;
const TILE_IMAGE_STATE: u32 = 0x7c;
const TILE_SLOPE: u32 = 0x81;
const TILE_EDGE_FLAGS: u32 = 0x82;
pub(crate) const TILE_OVERLAY_STATE: u32 = 0x84;
/// The size of one of the terrain image's layers.
const IMAGE_LAYER_SIZE: u32 = 0xc;
const TILE_PAINTABLE: u32 = 0x87;
const TILE_OWNER: u32 = 0x88;
const TILE_FENCES: u32 = 0x14;
const TILE_SCREEN_RECT: u32 = 0x24;
const TILE_TERRAIN_FLAGS: u32 = 0x83;
const TILE_WATER_BITS: u8 = 0x3;
const TILE_PATH_BIT: u8 = 0x8;
const TILE_IN_ZOO_BIT: u8 = 0x40;
const TILE_DIRTY_FLAGS: u32 = 0x85;
/// The bit of [`TILE_DIRTY_FLAGS`] that marks the tile's terrain as changed.
const TILE_TERRAIN_CHANGED_BIT: u8 = 0x2;
const TILE_SHAPE_CHANGEABLE: u32 = 0x86;
const TILE_TERRAIN_TYPE: u32 = 0x80;
/// The bits of [`TILE_TERRAIN_FLAGS`] painting sets from the water depth: water and, at bit `2`, deep water.
const TILE_DEPTH_BITS: u8 = 0x7;
const ENTITY_TYPE: u32 = 0x128;
const TYPE_IS_TRANSIENT: u32 = 0x6d;
/// Entity vtable slots: the screen rectangle of a unit, revalidating an entity's position, whether an occupant may be
/// walked through, asked of nobody in particular or of one unit, and whether it can be in water or only in water.
const SLOT_GET_SCREEN_RECT: u32 = 0x24;
const SLOT_SWIMS: u32 = 0xbc;
const SLOT_ONLY_SWIMS: u32 = 0xc0;
const SLOT_VALIDATE_POSITION: u32 = 0x84;
const SLOT_IS_WALKABLE: u32 = 0xb4;
const SLOT_IS_WALKABLE_BY: u32 = 0xb8;
/// `ZTApp`'s developer-mode byte.
const APP_DEV_MODE: u32 = 0x442;
/// The zoom level of the map embedded in the world manager.
const WORLD_MAP_ZOOM: u32 = 0x14;
/// The image an entity draws with, inside the entity.
const ENTITY_IMAGE: u32 = 0x74;
/// An image's frames are a `vector` of 12-byte elements, each starting with a pointer to the frame's rectangle.
const IMAGE_FRAMES_BEGIN: u32 = 0x0;
const IMAGE_FRAMES_END: u32 = 0x4;
const IMAGE_FRAME_SIZE: i32 = 0xc;
const IMAGE_OFFSET_X: u32 = 0x40;
const IMAGE_OFFSET_Y: u32 = 0x44;
const IMAGE_CURRENT_FRAME: u32 = 0x58;

/// `BFTile::snapToEdge` (`0x0049336d`). It answers its output pointer in `EAX`, which every vanilla caller reads and the
/// `void` `generated.rs` entry does not say.
pub(crate) const SNAP_TO_EDGE_WITH_RESULT: FunctionDef<unsafe extern "cdecl" fn(*mut i32, u32) -> *mut i32> = FunctionDef::new(0x0049_336d);

/// `BFTile::isInZoo` (`0x0040fb8d`): the tile's in-zoo bit, or developer mode when `allow_dev_mode` is set.
pub(crate) fn is_in_zoo(tile: u32, allow_dev_mode: bool) -> bool {
    if tile == 0 {
        return false;
    }
    if get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_IN_ZOO_BIT != 0 {
        return true;
    }
    if !allow_dev_mode {
        return false;
    }
    if get_from_memory::<u32>(APP_GUARD) == 0 {
        save_to_memory(APP_GUARD, APP_GUARD_INIT);
    }
    get_from_memory::<u8>(APP + APP_DEV_MODE) != 0
}

/// `BFTile::canChangeElevation` (`0x0045d92d`). It answers `isInZoo`'s `AL`, which every vanilla caller reads and the
/// `void` `generated.rs` entry does not say.
pub(crate) const CAN_CHANGE_ELEVATION_WITH_RESULT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef::new(0x0045_d92d);

fn occupant(tile: u32, slot: u32) -> u32 {
    get_from_memory(tile + TILE_OCCUPANTS + slot * 4)
}

/// Whether any occupant slot is empty or holds an entity `walkable` accepts, asking the slots in order until one does.
fn has_open_slot(tile: u32, walkable: impl Fn(u32) -> u32) -> bool {
    tile != 0
        && (0..4).any(|slot| {
            let entity = occupant(tile, slot);
            entity == 0 || low_byte_bool(walkable(entity))
        })
}

/// `BFTile::isClearForWalk` (`0x0043f578`): whether any of the tile's four occupant slots is empty or holds an entity
/// that may be walked through (`+0xb4`).
pub(crate) fn is_clear_for_walk(tile: u32) -> bool {
    has_open_slot(tile, |entity| unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, SLOT_IS_WALKABLE)(entity) })
}

/// `BFTile::isClearForWalkBy` (`0x004404d9`): [`is_clear_for_walk`] as `unit` sees it (`+0xb8`).
pub(crate) fn is_clear_for_walk_by(tile: u32, unit: u32) -> bool {
    has_open_slot(tile, |entity| unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity, SLOT_IS_WALKABLE_BY)(entity, unit) })
}

/// Win32 `IsRectEmpty` on an `[x0, y0, x1, y1]` rectangle.
fn is_rect_empty([left, top, right, bottom]: [i32; 4]) -> bool {
    right <= left || bottom <= top
}

/// Whether Win32 `IntersectRect` finds an overlap between two rectangles.
fn rects_intersect(first: [i32; 4], second: [i32; 4]) -> bool {
    first[0].max(second[0]) < first[2].min(second[2]) && first[1].max(second[1]) < first[3].min(second[3])
}

/// `BFTile::hasUnit(rect)` (`0x00427360`): for an empty `rect`, whether the tile lists any unit; otherwise whether the
/// screen rectangle of any listed unit meets it. A path tile listing exactly one unit answers false either way.
pub(crate) fn has_unit(tile: u32, rect: [i32; 4]) -> bool {
    if tile == 0 {
        return false;
    }
    let units: u32 = get_from_memory(tile);
    if vanilla_list::nodes(units).count() == 1 && get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_PATH_BIT != 0 {
        return false;
    }
    if is_rect_empty(rect) {
        return vanilla_list::nodes(units).next().is_some();
    }
    vanilla_list::nodes(units).any(|node| {
        let unit = vanilla_list::value(node);
        let mut buffer = [0i32; 4];
        let bounds = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut i32) -> *const i32>(unit, SLOT_GET_SCREEN_RECT)(unit, buffer.as_mut_ptr()) };
        rects_intersect(get_from_memory(bounds as u32), rect)
    })
}

/// `BFTile::canChangeElevation` (`0x0045d92d`): whether the tile is in the zoo, or developer mode is on.
pub(crate) fn can_change_elevation(tile: u32) -> bool {
    is_in_zoo(tile, true)
}

/// `BFTile::canChangeShape` (`0x0045e028`): a changeable, dry tile in the zoo (or in developer mode) whose occupants all
/// have a one by one footprint.
pub(crate) fn can_change_shape(tile: u32) -> bool {
    if tile == 0 {
        return false;
    }
    let in_zoo = is_in_zoo(tile, true);
    if get_from_memory::<u8>(tile + TILE_SHAPE_CHANGEABLE) == 0 || get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS != 0 {
        return false;
    }
    in_zoo
        && (0..4).all(|slot| {
            let entity = occupant(tile, slot);
            entity == 0 || matches!(unsafe { footprint_of(entity) }, [1, 1, _])
        })
}

/// Whether an occupant of the tile answers the swimming question `slot` with `answer`. The fourth slot, where a building
/// sits, is asked first and again in turn.
fn any_occupant_swims(tile: u32, slot: u32, answer: bool) -> bool {
    [3, 0, 1, 2, 3].into_iter().any(|index| entity_answers(occupant(tile, index), slot, answer))
}

fn entity_answers(entity: u32, slot: u32, answer: bool) -> bool {
    entity != 0 && low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, slot)(entity) }) == answer
}

/// `BFTile::onlySwimmingEntities` (`0x004de3f7`): whether every occupant of the tile can be in water (`+0xbc`).
pub(crate) fn only_swimming_entities(tile: u32) -> bool {
    !any_occupant_swims(tile, SLOT_SWIMS, false)
}

/// `BFTile::hasSwimOnlyEntities` (`0x00489540`): whether an occupant or a fence of the tile needs water (`+0xc0`).
pub(crate) fn has_swim_only_entities(tile: u32) -> bool {
    any_occupant_swims(tile, SLOT_ONLY_SWIMS, true) || (0..4).any(|slot| entity_answers(get_from_memory(tile + TILE_FENCES + slot * 4), SLOT_ONLY_SWIMS, true))
}

/// `BFTile::hasUnits`, inlined into `BFMap::canPaint`: whether the tile lists a unit that is saved (not transient).
pub(crate) fn has_units(tile: u32) -> bool {
    vanilla_list::nodes(get_from_memory(tile)).any(|node| {
        let entity_type: u32 = get_from_memory(vanilla_list::value(node) + ENTITY_TYPE);
        get_from_memory::<u8>(entity_type + TYPE_IS_TRANSIENT) == 0
    })
}

/// `BFTile::setTerrainType` (`0x004f17e0`): gives the tile the terrain of `info` (its type at `+0x4`, its water depth at
/// `+0x10`), or bare land for `0`, and revalidates everything on the tile when it turns to or from water.
pub(crate) fn set_terrain_type(tile: u32, info: u32) {
    if tile == 0 {
        return;
    }
    let flags: u8 = get_from_memory(tile + TILE_TERRAIN_FLAGS);
    let was_water = flags & TILE_WATER_BITS != 0;
    if info == 0 {
        save_to_memory(tile + TILE_TERRAIN_TYPE, 0u8);
        save_to_memory(tile + TILE_TERRAIN_FLAGS, flags & !TILE_DEPTH_BITS);
    } else {
        let terrain = get_from_memory::<u32>(info + 0x4) as u8;
        if get_from_memory::<u8>(tile + TILE_TERRAIN_TYPE) != terrain {
            save_to_memory(tile + TILE_DIRTY_FLAGS, get_from_memory::<u8>(tile + TILE_DIRTY_FLAGS) | TILE_TERRAIN_CHANGED_BIT);
        }
        save_to_memory(tile + TILE_TERRAIN_TYPE, terrain);
        let depth: i32 = get_from_memory(info + 0x10);
        let depth_bits = u8::from(depth > 0) | (u8::from(depth > 1) << 2);
        save_to_memory(tile + TILE_TERRAIN_FLAGS, get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & !TILE_DEPTH_BITS | depth_bits);
    }
    if was_water != (get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS != 0) {
        validate_positions(tile, false);
    }
}

/// `BFTile::removeAllEdges` (`0x004c6a17`): empties the four fence slots and flags the tile for redrawing.
pub(crate) fn remove_all_edges(tile: u32) {
    if tile == 0 {
        return;
    }
    for direction in [0, 2, 4, 6] {
        remove_edge(tile, direction);
    }
    mark_dirty(tile);
}

/// `BFTile::clear` (`0x004c6964`): empties the occupants, fences and unit list and makes the tile bare, dry land inside
/// the zoo. Its position, elevation and owner stay.
pub(crate) fn clear(tile: u32) {
    if tile == 0 {
        return;
    }
    save_to_memory(tile + TILE_FENCES, [0u32; 4]);
    save_to_memory(tile + TILE_OCCUPANTS, [0u32; 4]);
    mark_dirty(tile);
    remove_all_edges(tile);
    vanilla_list::clear(get_from_memory(tile));
    mark_dirty(tile);
    set_terrain_type(tile, 0);
    save_to_memory(tile + TILE_SLOPE, 0u8);
    save_to_memory(tile + TILE_EDGE_FLAGS, 0u8);
    let dirty: u8 = get_from_memory(tile + TILE_DIRTY_FLAGS);
    save_to_memory(tile + TILE_DIRTY_FLAGS, dirty & 0xc3 | 0x3);
    save_to_memory(tile + TILE_TERRAIN_FLAGS, TILE_IN_ZOO_BIT);
    save_to_memory(tile + TILE_SAVED_PATH, 0u32);
    save_to_memory(tile + TILE_OVERLAY_STATE, 0u8);
}

/// `BFTile::BFTile` (`0x004c88ea`): builds a tile with an empty unit list at position `(0, 0)` in the memory at `tile`.
pub(crate) fn construct(tile: u32) {
    if tile == 0 {
        return;
    }
    vanilla_list::construct(tile, WORD_NODE_SIZE);
    // The position, the elevation and the three words after it.
    save_to_memory(tile + TILE_POSITION, [0u32; 6]);
    save_to_memory(tile + TILE_IMAGE_LAYERS, [0u32; 3]);
    save_to_memory(tile + TILE_IMAGE_STATE, [0u8; 2]);
    clear(tile);
    save_to_memory(tile + TILE_OWNER, 0u32);
    let terrain_flags: u8 = get_from_memory(tile + TILE_TERRAIN_FLAGS);
    save_to_memory(tile + TILE_TERRAIN_FLAGS, terrain_flags & 0x3f | TILE_IN_ZOO_BIT);
    let dirty: u8 = get_from_memory(tile + TILE_DIRTY_FLAGS);
    save_to_memory(tile + TILE_DIRTY_FLAGS, dirty & 0xef);
    save_to_memory(tile + TILE_SHAPE_CHANGEABLE, 1u8);
    save_to_memory(tile + TILE_PAINTABLE, 1u8);
}

/// `BFTile::~BFTile` (`0x0057d169`, inlined into `BFMap::setMapDimensions`): [`clear`]s the tile, then frees the terrain
/// image's layers and the unit list.
pub(crate) fn destroy(tile: u32) {
    if tile == 0 {
        return;
    }
    clear(tile);
    std_vectors::free_buffer(tile + TILE_IMAGE_LAYERS, IMAGE_LAYER_SIZE);
    vanilla_list::destroy(tile, WORD_NODE_SIZE);
}

/// The four two-bit fields of the edge flags in reverse order, direction `0` highest, as a save holds them.
fn saved_edge_flags(flags: u8) -> u32 {
    [0, 2, 4, 6].into_iter().fold(0, |saved, shift| saved << 2 | u32::from(flags >> shift & 0x3))
}

/// `BFTile::save` (`0x00479975`): writes the elevation, slope, terrain type and edge flags, each attempted whether or not
/// the one before it was written.
pub(crate) fn save(tile: u32, file: *const u32) -> bool {
    if tile == 0 {
        return false;
    }
    let write = |source: u32, size: u32| unsafe { WRITE_BYTES_TO_FILE.hooked()(source as *const u32, size, 1, file as *const i8) } == 1;
    let elevation = write(tile + TILE_ELEVATION, 4);
    let slope = write(tile + TILE_SLOPE, 1);
    let terrain = write(tile + TILE_TERRAIN_TYPE, 1);
    let edges = saved_edge_flags(get_from_memory(tile + TILE_EDGE_FLAGS));
    let edges_written = write(&edges as *const u32 as u32, 4);
    elevation & slope & terrain & edges_written
}

/// `BFTile::load` (`0x004c864e`): [`clear`]s the tile and reads what [`save`] wrote. The layout is the same in every save
/// version. A short stream leaves the tile partly loaded and answers false.
pub(crate) fn load(tile: u32, file: *const u8) -> bool {
    if tile == 0 {
        return false;
    }
    clear(tile);
    let read = |target: u32, size: u32| unsafe { READ_BYTES_FROM_FILE.hooked()(target as *const u32, size, 1, file) } == 1;
    let elevation = read(tile + TILE_ELEVATION, 4);
    let slope = read(tile + TILE_SLOPE, 1);
    let terrain = read(tile + TILE_TERRAIN_TYPE, 1);
    if !(elevation & slope & terrain) {
        return false;
    }
    set_terrain_type(tile, loaded_terrain_info(u32::from(get_from_memory::<u8>(tile + TILE_TERRAIN_TYPE))));
    let mut edges = 0u32;
    if !read(&mut edges as *mut u32 as u32, 4) {
        return false;
    }
    for (direction, shift) in [(0, 6), (2, 4), (4, 2), (6, 0)] {
        set_edge_flag(tile, direction, (edges >> shift & 0x3) as u8, 0);
    }
    true
}

/// The occupant slot of a position inside a tile (two rows of two), or `None` for a position outside the tile.
fn occupant_slot([x, y]: [i32; 2]) -> Option<u32> {
    ((0..64).contains(&x) && (0..64).contains(&y)).then(|| (x / 32 * 2 + y / 32) as u32)
}

/// The entity in the slot of the in-tile position `position`, `0` for an empty slot or a position outside the tile.
pub(crate) fn occupant_at(tile: u32, position: [i32; 2]) -> u32 {
    occupant_slot(position).map_or(0, |slot| occupant(tile, slot))
}

/// `BFTile::addEntity` (`0x004f402a`): puts `entity` in the slot of the in-tile position `position` and grows the tile's
/// screen rectangle to cover its image. False when the position is outside the tile or the slot is taken.
pub(crate) fn add_entity(tile: u32, entity: u32, position: [i32; 2]) -> bool {
    let Some(slot) = occupant_slot(position).filter(|_| tile != 0) else {
        return false;
    };
    if occupant(tile, slot) != 0 {
        return false;
    }
    save_to_memory(tile + TILE_OCCUPANTS + slot * 4, entity);
    cover_image(tile, entity);
    mark_dirty(tile);
    true
}

/// `BFTile::removeEntity` (`0x004fe5c0`): empties the slot of the in-tile position `position` if `entity` is in it.
pub(crate) fn remove_entity(tile: u32, entity: u32, position: [i32; 2]) -> bool {
    let Some(slot) = occupant_slot(position).filter(|_| tile != 0) else {
        return false;
    };
    if occupant(tile, slot) != entity {
        return false;
    }
    save_to_memory(tile + TILE_OCCUPANTS + slot * 4, 0u32);
    mark_dirty(tile);
    true
}

fn corner_elevations(tile: u32) -> [i32; 4] {
    [1, 3, 5, 7].map(|corner| corner_elevation(tile, corner))
}

/// `BFTile::getMaxElevation` (`0x0045d8b5`): the highest of the tile's four corners.
pub(crate) fn max_elevation(tile: u32) -> i32 {
    corner_elevations(tile).into_iter().fold(i32::MIN, i32::max)
}

/// `BFTile::getMinElevation` (`0x00492d80`): the lowest of the tile's four corners.
pub(crate) fn min_elevation(tile: u32) -> i32 {
    corner_elevations(tile).into_iter().fold(i32::MAX, i32::min)
}

/// The fence slot of an even `direction`, computed as vanilla does (no range check), or `None` for an odd one.
fn fence_slot(tile: u32, direction: i32) -> Option<u32> {
    (direction % 2 == 0).then(|| tile.wrapping_add(TILE_FENCES).wrapping_add(((direction / 2) as u32).wrapping_mul(4)))
}

fn mark_dirty(tile: u32) {
    save_to_memory(tile + TILE_DIRTY_FLAGS, get_from_memory::<u8>(tile + TILE_DIRTY_FLAGS) | 1);
}

/// `BFTile::removeEdge` (`0x004f165b`): empties the fence slot of `direction`. False when the direction is odd or the
/// slot already empty.
pub(crate) fn remove_edge(tile: u32, direction: i32) -> bool {
    let Some(slot) = fence_slot(tile, direction).filter(|_| tile != 0) else {
        return false;
    };
    if get_from_memory::<u32>(slot) == 0 {
        return false;
    }
    save_to_memory(slot, 0u32);
    mark_dirty(tile);
    true
}

/// `BFTile::addEdge` (`0x0044cd6d`): puts `fence` in the slot of `direction` and grows the tile's screen rectangle to
/// cover the fence's image. False when the direction is odd or the slot taken.
pub(crate) fn add_edge(tile: u32, fence: u32, direction: i32) -> bool {
    let Some(slot) = fence_slot(tile, direction).filter(|_| tile != 0) else {
        return false;
    };
    if get_from_memory::<u32>(slot) != 0 {
        return false;
    }
    save_to_memory(slot, fence);
    if fence != 0 {
        cover_image(tile, fence);
    }
    mark_dirty(tile);
    true
}

/// Grows the tile's screen rectangle to cover `entity`'s image.
fn cover_image(tile: u32, entity: u32) {
    let world = world_manager();
    if world != 0 {
        expand_rect(tile + TILE_SCREEN_RECT, entity + ENTITY_IMAGE, get_from_memory(world + WORLD_MAP_ZOOM));
    }
}

/// `BFTile::addUnit` (`0x00410b0f`): appends `unit` to the tile's unit list and grows the tile's screen rectangle to
/// cover its image. False, doing nothing, for a null tile or unit.
pub(crate) fn add_unit(tile: u32, unit: u32) -> bool {
    if tile == 0 || unit == 0 {
        return false;
    }
    vanilla_list::push_back(get_from_memory(tile), unit);
    cover_image(tile, unit);
    mark_dirty(tile);
    true
}

/// `BFTile::removeUnit` (`0x004121ed`): takes every entry for `unit` out of the tile's unit list.
pub(crate) fn remove_unit(tile: u32, unit: u32) {
    if tile == 0 || unit == 0 {
        return;
    }
    vanilla_list::remove_matching(get_from_memory(tile), unit);
    mark_dirty(tile);
}

/// `BFTile::validatePositions` (`0x0044a0bf`): has every entity on the tile (occupants, then fences, then listed units)
/// revalidate its position (`+0x84`), after flagging the terrain as changed when `mark_changed` is set. Each slot and list
/// link is read as it is reached, so the calls see the changes earlier ones made.
pub(crate) fn validate_positions(tile: u32, mark_changed: bool) {
    if tile == 0 {
        return;
    }
    if mark_changed {
        save_to_memory(tile + TILE_DIRTY_FLAGS, get_from_memory::<u8>(tile + TILE_DIRTY_FLAGS) | TILE_TERRAIN_CHANGED_BIT);
    }
    let revalidate = |entity: u32| {
        if entity != 0 {
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, SLOT_VALIDATE_POSITION)(entity, 1) };
        }
    };
    for slot in 0..4 {
        revalidate(occupant(tile, slot));
    }
    for slot in 0..4 {
        revalidate(get_from_memory(tile + TILE_FENCES + slot * 4));
    }
    for node in vanilla_list::nodes(get_from_memory(tile)) {
        revalidate(vanilla_list::value(node));
    }
}

/// `BFTile::snapToEdge`: the in-tile position of the middle of the edge (or the corner) `direction` points at; the middle
/// of the tile for a direction outside `0..=7`.
pub(crate) fn snap_to_edge(direction: u32) -> [i32; 3] {
    let (x, y) = match direction {
        0 => (0x20, 0),
        1 => (0x3f, 0),
        2 => (0x3f, 0x20),
        3 => (0x3f, 0x3f),
        4 => (0x20, 0x3f),
        5 => (0, 0x3f),
        6 => (0, 0x20),
        7 => (0, 0),
        _ => (0x20, 0x20),
    };
    [x, y, 0]
}

/// A screen coordinate at map zoom level `zoom`: multiplied above `1`, divided by `-zoom` below `-1`.
pub(crate) fn zoomed(value: i32, zoom: i32) -> i32 {
    if zoom < -1 {
        value.wrapping_div(zoom).wrapping_neg()
    } else if zoom > 1 {
        value.wrapping_mul(zoom)
    } else {
        value
    }
}

/// `scaleRect` (`0x0040f33d`): `rect` (`[x0, y0, x1, y1]`) zoomed, then moved by `(dx, dy)`.
pub(crate) fn scale_rect(rect: [i32; 4], dx: i32, dy: i32, zoom: i32) -> [i32; 4] {
    let [x0, y0, x1, y1] = rect.map(|value| zoomed(value, zoom));
    [x0.wrapping_add(dx), y0.wrapping_add(dy), x1.wrapping_add(dx), y1.wrapping_add(dy)]
}

/// `expandRect` (`0x0040f38d`): grows the rectangle at `rect` to cover the current frame of the image at `image`, scaled
/// to `zoom`. Nothing changes when the image has no such frame.
pub(crate) fn expand_rect(rect: u32, image: u32, zoom: i32) {
    let begin: u32 = get_from_memory(image + IMAGE_FRAMES_BEGIN);
    let end: u32 = get_from_memory(image + IMAGE_FRAMES_END);
    let count = (end.wrapping_sub(begin) as i32 / IMAGE_FRAME_SIZE) as u32;
    let index: u32 = get_from_memory(image + IMAGE_CURRENT_FRAME);
    if index >= count {
        return;
    }
    let frame: u32 = get_from_memory(begin + index * IMAGE_FRAME_SIZE as u32);
    if frame == 0 {
        return;
    }
    let frame: [i32; 4] = get_from_memory(frame);
    let [x0, y0, x1, y1] = scale_rect(frame, get_from_memory(image + IMAGE_OFFSET_X), get_from_memory(image + IMAGE_OFFSET_Y), zoom);
    let [left, top, right, bottom]: [i32; 4] = get_from_memory(rect);
    save_to_memory(rect + 4, top.min(y0));
    save_to_memory(rect + 0xc, bottom.max(y1));
    save_to_memory(rect, left.min(x0));
    save_to_memory(rect + 8, right.max(x1));
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32) -> *const u32 {
        construct(this as u32);
        this
    }

    #[detour(CLEAR)]
    unsafe extern "thiscall" fn clear_detour(this: *const u32) {
        clear(this as u32);
    }

    #[detour(REMOVE_ALL_EDGES)]
    unsafe extern "thiscall" fn remove_all_edges_detour(this: *const u32) {
        remove_all_edges(this as u32);
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        save(this as u32, file)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u8, _version: u32) -> bool {
        load(this as u32, file)
    }

    #[detour(SET_TERRAIN_TYPE)]
    unsafe extern "thiscall" fn set_terrain_type_detour(this: *const u32, info: *const i32) {
        set_terrain_type(this as u32, info as u32);
    }

    #[detour(VALIDATE_POSITIONS)]
    unsafe extern "thiscall" fn validate_positions_detour(this: *const u32, _map: *const u32, mark_changed: bool) {
        validate_positions(this as u32, mark_changed);
    }

    #[detour(IS_CLEAR_FOR_WALK)]
    unsafe extern "thiscall" fn is_clear_for_walk_detour(this: *const u32) -> bool {
        is_clear_for_walk(this as u32)
    }

    #[detour(IS_CLEAR_FOR_WALK_BY)]
    unsafe extern "thiscall" fn is_clear_for_walk_by_detour(this: *const u32, unit: *const u32) -> bool {
        is_clear_for_walk_by(this as u32, unit as u32)
    }

    #[detour(HAS_UNIT)]
    unsafe extern "thiscall" fn has_unit_detour(this: *const u32, left: i32, top: i32, right: i32, bottom: i32) -> bool {
        has_unit(this as u32, [left, top, right, bottom])
    }

    #[detour(CAN_CHANGE_ELEVATION_WITH_RESULT)]
    unsafe extern "thiscall" fn can_change_elevation_detour(this: *const u32) -> bool {
        can_change_elevation(this as u32)
    }

    #[detour(CAN_CHANGE_SHAPE)]
    unsafe extern "thiscall" fn can_change_shape_detour(this: *const u32) -> u32 {
        u32::from(can_change_shape(this as u32))
    }

    #[detour(GET_MAX_ELEVATION)]
    unsafe extern "thiscall" fn get_max_elevation_detour(this: *const u32) -> i32 {
        max_elevation(this as u32)
    }

    #[detour(GET_MIN_ELEVATION)]
    unsafe extern "thiscall" fn get_min_elevation_detour(this: *const u32) -> i32 {
        min_elevation(this as u32)
    }

    #[detour(IS_IN_ZOO)]
    unsafe extern "thiscall" fn is_in_zoo_detour(this: *const u32, allow_dev_mode: i8) -> u32 {
        u32::from(is_in_zoo(this as u32, allow_dev_mode != 0))
    }

    #[detour(REMOVE_EDGE)]
    unsafe extern "thiscall" fn remove_edge_detour(this: *const u32, direction: *const u32) -> u32 {
        u32::from(remove_edge(this as u32, direction as i32))
    }

    #[detour(ADD_EDGE)]
    unsafe extern "thiscall" fn add_edge_detour(this: *const u32, fence: *const u32, direction: u32) -> u32 {
        u32::from(add_edge(this as u32, fence as u32, direction as i32))
    }

    #[detour(ADD_UNIT)]
    unsafe extern "thiscall" fn add_unit_detour(this: *const u32, unit: *const u32) -> bool {
        add_unit(this as u32, unit as u32)
    }

    #[detour(REMOVE_UNIT)]
    unsafe extern "thiscall" fn remove_unit_detour(this: *const u32, unit: *const i32) {
        remove_unit(this as u32, unit as u32);
    }

    #[detour(SNAP_TO_EDGE_WITH_RESULT)]
    unsafe extern "cdecl" fn snap_to_edge_detour(out: *mut i32, direction: u32) -> *mut i32 {
        save_to_memory(out as u32, snap_to_edge(direction));
        out
    }

    #[detour(SCALE_RECT)]
    unsafe extern "cdecl" fn scale_rect_detour(out: *const i32, x0: i32, y0: i32, x1: i32, y1: i32, dx: i32, dy: i32, zoom: i32) -> *const i32 {
        save_to_memory(out as u32, scale_rect([x0, y0, x1, y1], dx, dy, zoom));
        out
    }

    #[detour(EXPAND_RECT)]
    unsafe extern "cdecl" fn expand_rect_detour(rect: *const u32, image: *const u32, zoom: i32) {
        expand_rect(rect as u32, image as u32, zoom);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bftile detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_meet_only_with_a_shared_area() {
        assert!(is_rect_empty([0, 0, 0, 5]) && is_rect_empty([0, 5, 5, 5]) && !is_rect_empty([0, 0, 1, 1]));
        assert!(rects_intersect([0, 0, 10, 10], [9, 9, 20, 20]));
        assert!(!rects_intersect([0, 0, 10, 10], [10, 0, 20, 10]));
        assert!(!rects_intersect([0, 0, 10, 10], [5, 5, 5, 8]));
    }

    #[test]
    fn saved_edge_flags_reverse_the_two_bit_fields() {
        assert_eq!(saved_edge_flags(0b11_10_01_00), 0b00_01_10_11);
        assert_eq!(saved_edge_flags(0x02), 0x80);
    }

    #[test]
    fn zoom_scales_outside_minus_one_to_one() {
        assert_eq!([-1, 0, 1].map(|zoom| zoomed(10, zoom)), [10, 10, 10]);
        assert_eq!(zoomed(10, 3), 30);
        assert_eq!(zoomed(10, -3), 3);
        assert_eq!(zoomed(-10, -3), -3);
    }

    #[test]
    fn snap_to_edge_covers_corners_edges_and_centre() {
        assert_eq!(snap_to_edge(0), [0x20, 0, 0]);
        assert_eq!(snap_to_edge(3), [0x3f, 0x3f, 0]);
        assert_eq!(snap_to_edge(7), [0, 0, 0]);
        assert_eq!(snap_to_edge(8), [0x20, 0x20, 0]);
        assert_eq!(snap_to_edge(u32::MAX), [0x20, 0x20, 0]);
    }
}
