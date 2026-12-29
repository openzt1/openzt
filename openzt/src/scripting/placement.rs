//! Changes to where an entity is, made as the map view's own tools make them: deletion through its removal, and moves
//! and turns through its placement check and its pick up and drop.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfmap::TILE_TO_WORLD,
    ztmapview::{CLEAR_CONFLICTING_ENTITIES, PLACE_ENTITY_ON_MAP, PREPARE_TO_DELETE_ENTITY, REMOVE_ENTITY_FROM_MAP, SET_CURRENT_COST, SET_ENTITY_POSITION},
};

use super::behaviors::{self, Removal};
use super::handles::{ENTITY_ID, ENTITY_ROTATION, ENTITY_TYPE, TILE_POSITION};
use crate::bfentity::geometry::{get_tile, tile_at, world_map};
use crate::bfentity::orientation::set_direction;
use crate::bfmap::occupancy::without_placement_check;
use crate::globals::globals;
use crate::type_setters::{is_cast_class, UNIT_TAG_RVA};
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::ztanimal::ZTAnimal;
use crate::ztunit::ZTUnit;

/// The position and the height above the terrain, four words.
const ENTITY_POSITION: u32 = 0x114;
/// Where the position is drawn, three words.
const ENTITY_VIRTUAL_POSITION: u32 = 0xb4;
/// Set while the move tool holds an entity.
const ENTITY_HELD: u32 = 0x143;
const TYPE_DELETABLE: u32 = 0x129;
const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const SLOT_ADD_TO_MAP: u32 = 0x74;
const SLOT_REMOVE_FROM_MAP: u32 = 0x78;
const SLOT_VALIDATE_POSITION: u32 = 0x84;
const SLOT_DROP: u32 = 0xc8;
const SLOT_SCALAR_DESTRUCTOR: u32 = 0x18;
const TYPE_SLOT_CREATE: u32 = 0x24;

/// Fences, tank walls and paths are part of their tile's edges or ground: they are not moved or turned.
const FIXED: [&str; 3] = ["fence", "tank_wall", "path"];

fn map_view() -> mlua::Result<u32> {
    match crate::bfuimgr::map_view() {
        0 => Err(mlua::Error::runtime("there is no map")),
        view => Ok(view),
    }
}

fn map() -> mlua::Result<u32> {
    world_map().ok_or_else(|| mlua::Error::runtime("there is no world"))
}

fn is_unit(entity: u32) -> bool {
    is_cast_class(get_from_memory(entity + ENTITY_TYPE), UNIT_TAG_RVA)
}

/// The game offers no way to move or delete scenery whose type is not `deletable`, such as the zoo entrance.
fn refuse_permanent(entity: u32) -> mlua::Result<()> {
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if is_cast_class(entity_type, SCENERY_TAG_RVA) && get_from_memory::<u8>(entity_type + TYPE_DELETABLE) == 0 {
        return Err(mlua::Error::runtime("this is a permanent part of the zoo"));
    }
    Ok(())
}

fn refuse_fixed(class: &str) -> mlua::Result<()> {
    if FIXED.contains(&class) {
        return Err(mlua::Error::runtime(format!("a {class} cannot be moved or turned")));
    }
    Ok(())
}

/// An entity in the move tool is off the map until it is dropped or the move is cancelled, either of which adds it to the
/// map: a writer which added it first would leave it there twice.
fn refuse_held(entity: u32) -> mlua::Result<()> {
    if get_from_memory::<u8>(entity + ENTITY_HELD) != 0 {
        return Err(mlua::Error::runtime("the player is moving this entity"));
    }
    Ok(())
}

/// [`delete`]s the entity, or queues it to be when a behaviour function asks.
pub(super) fn remove(entity: u32) -> mlua::Result<()> {
    behaviors::refuse_running(entity)?;
    refuse_permanent(entity)?;
    map_view()?;
    if behaviors::defer_removal(entity, Removal::Script) {
        return Ok(());
    }
    delete(entity)
}

/// Deletes the entity as the player's delete button does, with no refund, undo record or confirmation.
pub(super) fn delete(entity: u32) -> mlua::Result<()> {
    let view = map_view()? as *const u32;
    let id: u32 = get_from_memory(entity + ENTITY_ID);
    crate::ztcheat::entity_removed(entity);
    // SAFETY: the entity is a live one of the world, and this runs on the game thread between ticks.
    unsafe {
        PREPARE_TO_DELETE_ENTITY.original()(view, entity as *const u32);
        REMOVE_ENTITY_FROM_MAP.original()(view, entity as *const i32, 0.0, 1, std::ptr::null(), 0);
    }
    if globals().ztworldmgr().get_entity(id as i32, false) as u32 == entity {
        return Err(mlua::Error::runtime(format!("the game did not remove entity {id}")));
    }
    Ok(())
}

/// Where an entity is and which way it faces.
#[derive(Clone, Copy)]
struct Pose {
    position: [i32; 4],
    virtual_position: [i32; 3],
    rotation: u32,
}

impl Pose {
    fn of(entity: u32) -> Pose {
        Pose {
            position: get_from_memory(entity + ENTITY_POSITION),
            virtual_position: get_from_memory(entity + ENTITY_VIRTUAL_POSITION),
            rotation: get_from_memory(entity + ENTITY_ROTATION),
        }
    }

    /// Writes the pose to an entity whose place on the map the caller looks after.
    fn apply(self, entity: u32) {
        save_to_memory(entity + ENTITY_POSITION, self.position);
        save_to_memory(entity + ENTITY_VIRTUAL_POSITION, self.virtual_position);
        face(entity, self.rotation);
    }
}

fn face(entity: u32, rotation: u32) {
    if rotation == u32::MAX {
        save_to_memory(entity + ENTITY_ROTATION, rotation);
    } else {
        // SAFETY: the entity is live.
        unsafe { set_direction(entity, rotation) };
    }
}

fn add_to_map(entity: u32) -> bool {
    // SAFETY: the entity is live and off the map.
    let add = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, SLOT_ADD_TO_MAP) };
    low_byte_bool(unsafe { add(entity) })
}

fn remove_from_map(entity: u32, keep_contents: bool) {
    // SAFETY: the entity is live and on the map.
    let remove = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, SLOT_REMOVE_FROM_MAP) };
    unsafe { remove(entity, u32::from(keep_contents)) };
}

/// The move tool's check of an entity at `position` facing `rotation`: the pose it would give it, or `None` where it
/// would not let it be dropped. Leaves the entity as it was.
fn check_pose(view: u32, entity: u32, position: [i32; 3], rotation: u32) -> Option<Pose> {
    let view = view as *const u32;
    let was = Pose::of(entity);
    face(entity, rotation);
    // The move tool's record of what it holds: the cost at +4, whether it may be dropped at +8, the entity at +0x10.
    let mut held = [0u32; 6];
    held[4] = entity;
    let [x, y, z] = position.map(|axis| axis as u32);
    // SAFETY: the record and the entity outlive the calls, which run on the game thread.
    let found = unsafe {
        SET_ENTITY_POSITION.original()(view, held.as_mut_ptr() as i32, x as usize as *const c_void, y, z, 0);
        let allowed = (std::ptr::addr_of!(held[2]).read_volatile() & 0xff) != 0;
        allowed.then(|| Pose::of(entity))
    };
    was.apply(entity);
    // The check highlights what is in the way and shows a cost.
    unsafe {
        CLEAR_CONFLICTING_ENTITIES.original()(view, std::ptr::null());
        SET_CURRENT_COST.original()(view, 0.0);
    }
    found
}

/// [`check_pose`] for an entity on the map.
fn placement(entity: u32, position: [i32; 3], rotation: u32) -> mlua::Result<Option<Pose>> {
    let view = map_view()?;
    if is_unit(entity) {
        // A unit does not stand in its own way from another tile.
        return Ok(check_pose(view, entity, position, rotation));
    }
    // Anything else has to be off the map to be tested, keeping what it holds.
    remove_from_map(entity, true);
    let found = check_pose(view, entity, position, rotation);
    without_placement_check(|| add_to_map(entity));
    Ok(found)
}

/// The world position of the middle of `tile`.
fn tile_centre(map: u32, tile: u32) -> [i32; 3] {
    const CENTRE: [i32; 3] = [0x20, 0x20, 0];
    let mut position = [0i32; 3];
    // SAFETY: the tile is the map's, and the arrays are three words each.
    unsafe { TILE_TO_WORLD.hooked()(map as *const u32, position.as_mut_ptr(), (tile + TILE_POSITION) as *const i32, CENTRE.as_ptr()) };
    position
}

/// Puts the entity on the tile at `(x, y)` without asking whether it may stand there.
#[cfg(feature = "reimplementation-tests")]
pub(super) fn force_onto(entity: u32, [x, y]: [i32; 2]) -> mlua::Result<bool> {
    let map = map()?;
    let tile = tile_at(map, x, y);
    if tile == 0 {
        return Ok(false);
    }
    let mut pose = Pose::of(entity);
    pose.position[..3].copy_from_slice(&tile_centre(map, tile));
    remove_from_map(entity, true);
    pose.apply(entity);
    Ok(without_placement_check(|| add_to_map(entity)))
}

/// Makes an entity of `entity_type` on the tile at `(x, y)` as the player's build tool does, without its cost or undo
/// record. `None` where the tool would not let it be placed.
pub(super) fn spawn(entity_type: u32, class: &str, tile: [i32; 2]) -> mlua::Result<Option<u32>> {
    make_on(entity_type, class, tile, 0.0)
}

/// [`spawn`] charging `cost`, which also records an undo as the build tool does.
pub(super) fn make_on(entity_type: u32, class: &str, [x, y]: [i32; 2], cost: f32) -> mlua::Result<Option<u32>> {
    // Items are records, fences, walls and paths are built by their own tools, and the helicopter is the game's.
    if FIXED.contains(&class) || class == "item" || class == "vehicle" {
        return Err(mlua::Error::runtime(format!("a {class} cannot be spawned")));
    }
    // The player cannot delete food or rubble either, but the game makes and removes them itself.
    if matches!(class, "scenery" | "building") && get_from_memory::<u8>(entity_type + TYPE_DELETABLE) == 0 {
        return Err(mlua::Error::runtime("this is a permanent part of a zoo"));
    }
    let map = map()?;
    let view = map_view()?;
    let tile = tile_at(map, x, y);
    if tile == 0 {
        return Ok(None);
    }
    // SAFETY: the address is a loaded entity type's.
    let create = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, TYPE_SLOT_CREATE) };
    let entity = unsafe { create(entity_type, 0) };
    if entity == 0 {
        return Err(mlua::Error::runtime("the game could not make the entity"));
    }
    let destroy = || {
        // SAFETY: the entity was made above and is not on the map.
        let destructor = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, SLOT_SCALAR_DESTRUCTOR) };
        unsafe { destructor(entity, 1) };
    };
    let Some(pose) = check_pose(view, entity, tile_centre(map, tile), get_from_memory(entity + ENTITY_ROTATION)) else {
        destroy();
        return Ok(None);
    };
    pose.apply(entity);
    // A cost of zero charges nothing, and the last argument leaves out the undo record.
    // SAFETY: the view and the entity are live, and this runs on the game thread between ticks.
    let placed = unsafe { PLACE_ENTITY_ON_MAP.hooked()(view as *const u32, entity as *const u32, cost, i32::from(cost == 0.0)) };
    if placed.is_null() {
        destroy();
        return Ok(None);
    }
    Ok(Some(entity))
}

/// Picks the entity up and drops it at `pose`, or back where it was if the map refuses it there.
fn relocate(entity: u32, class: &str, pose: Pose) -> bool {
    if is_unit(entity) {
        ZTUnit(entity).pick_up();
        if class == "animal" && ZTAnimal(entity).is_escaped() {
            ZTAnimal(entity).box_animal();
        }
    }
    save_to_memory(entity + ENTITY_HELD, 1u8);
    remove_from_map(entity, false);
    let was = Pose::of(entity);
    pose.apply(entity);
    let habitats = (!globals().zthabitatmgr_ptr().is_null()).then(|| globals().zthabitatmgr());
    if let Some(habitats) = habitats {
        habitats.entity_about_to_be_placed(entity);
    }
    let added = add_to_map(entity);
    if !added {
        was.apply(entity);
        without_placement_check(|| add_to_map(entity));
    }
    save_to_memory(entity + ENTITY_HELD, 0u8);
    // SAFETY: the entity is live and on the map again.
    unsafe {
        let validate = virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, SLOT_VALIDATE_POSITION);
        validate(entity, 1);
    }
    if let Some(habitats) = habitats {
        habitats.entity_placed(entity);
    }
    // SAFETY: as above.
    unsafe {
        let dropped = virtual_method::<unsafe extern "thiscall" fn(u32)>(entity, SLOT_DROP);
        dropped(entity);
    }
    added
}

/// Moves the entity to the tile at `(x, y)`, as the player's move tool does. False where it cannot stand there.
pub(super) fn move_to(entity: u32, class: &str, [x, y]: [i32; 2]) -> mlua::Result<bool> {
    behaviors::refuse_running(entity)?;
    refuse_held(entity)?;
    refuse_fixed(class)?;
    refuse_permanent(entity)?;
    let map = map()?;
    let tile = tile_at(map, x, y);
    if tile == 0 {
        return Ok(false);
    }
    // SAFETY: the entity is live.
    if unsafe { get_tile(entity) } == tile {
        return Ok(true);
    }
    if class == "animal" && ZTAnimal(entity).is_dying() {
        return Ok(false);
    }
    let found = placement(entity, tile_centre(map, tile), get_from_memory(entity + ENTITY_ROTATION))?;
    Ok(found.is_some_and(|pose| relocate(entity, class, pose)))
}

/// Turns the entity to face `rotation`, in eighths of a turn. Only units face the odd ones.
pub(super) fn set_rotation(entity: u32, class: &str, rotation: i32) -> mlua::Result<()> {
    if !(0..8).contains(&rotation) {
        return Err(mlua::Error::runtime(format!("a rotation is 0 to 7, not {rotation}")));
    }
    refuse_held(entity)?;
    refuse_fixed(class)?;
    refuse_permanent(entity)?;
    let rotation = rotation as u32;
    if is_unit(entity) {
        face(entity, rotation);
        return Ok(());
    }
    if !rotation.is_multiple_of(2) {
        return Err(mlua::Error::runtime(format!("a {class} faces 0, 2, 4 or 6, not {rotation}")));
    }
    if get_from_memory::<u32>(entity + ENTITY_ROTATION) == rotation {
        return Ok(());
    }
    let [x, y, z, _] = get_from_memory::<[i32; 4]>(entity + ENTITY_POSITION);
    match placement(entity, [x, y, z], rotation)? {
        Some(pose) if pose.rotation == rotation && relocate(entity, class, pose) => Ok(()),
        _ => Err(mlua::Error::runtime(format!("there is no room for it to face {rotation}"))),
    }
}

/// Sends the unit walking to the tile at `(x, y)`. False when it cannot walk there.
pub(super) fn walk_to(unit: u32, class: &str, [x, y]: [i32; 2]) -> mlua::Result<bool> {
    behaviors::refuse_running(unit)?;
    refuse_held(unit)?;
    let tile = tile_at(map()?, x, y);
    if tile == 0 {
        return Ok(false);
    }
    // SAFETY: the unit is live.
    if unsafe { get_tile(unit) } == tile {
        return Ok(true);
    }
    let animal = ZTAnimal(unit);
    if class == "animal" && (animal.is_egg() != 0 || animal.is_boxed() || animal.is_dying()) {
        return Ok(false);
    }
    Ok(ZTUnit(unit).walk_to(tile))
}
