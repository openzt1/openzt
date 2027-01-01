//! The handles scripts hold for game objects. A handle holds what identifies its object, never a pointer.

use std::sync::atomic::{AtomicU32, Ordering};

use field_accessor_as_string_trait::{FieldAccessorAsStringTrait, FieldValue};
use mlua::{IntoLua, Lua, MetaMethod, Table, UserData, UserDataMethods, UserDataRef, Value};

use super::type_writes::{self, Write};
use super::{placement, text};

use crate::bfentity::geometry::{get_tile, world_map};
use crate::bfentitytype::{map_bfentitytype, ZTEntityTypeClass};
use crate::encoding_utils::decode_game_text;
use crate::globals::globals;
use crate::provenance::{SUBTYPE_NAME_OFFSET, TYPE_NAME_OFFSET};
use crate::resource_manager::openzt_mods::extensions::{get_extension_by_base, get_type_base, ExtensionRecord};
use crate::type_setters::type_id;
use crate::util::{get_from_memory, ref_from_memory, virtual_method};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztitem::ZTItem;
use crate::ztworld::mgr::BFWorldMgr;

const ENTITY_NAME: u32 = crate::bfentity::NAME;
const ENTITY_POSITION: u32 = crate::bfentity::POSITION;
pub(super) const ENTITY_ID: u32 = crate::bfentity::ID;
pub(super) const ENTITY_TYPE: u32 = 0x128;
pub(super) const ENTITY_ROTATION: u32 = crate::bfentity::ROTATION;
const ENTITY_VISIBLE: u32 = crate::bfentity::VISIBLE;
pub(super) const TILE_POSITION: u32 = 0x34;
/// Set for the types of effects, such as water ripples, which are not saved and are not game objects to a script.
const TYPE_IS_TRANSIENT: u32 = 0x6d;
const TYPE_DEFAULT_SUBTYPE: u32 = 0x10;
const TYPE_AVAILABLE: u32 = 0xcc;
const ENTITY_SLOT_SET_VISIBLE: u32 = 0xcc;
const ENTITY_SLOT_SET_NAME: u32 = 0x1c;
const TYPE_SLOT_SET_AVAILABLE: u32 = 0x3c;
const ITEM: &str = "item";

/// The classes an entity or entity type can have.
pub(super) const CLASSES: [&str; 14] = [
    "animal",
    "guest",
    "keeper",
    "maintenance_worker",
    "tour_guide",
    "building",
    "scenery",
    "fence",
    "tank_wall",
    "path",
    "food",
    "item",
    "rubble",
    "vehicle",
];

/// The class of an entity type, `None` for one that is decoration (ambient and overlay types) or unknown. Tank filters
/// are scenery, as the game casts them. No `BFEntityType` is an `item`: those are [`ZTItem`] records.
fn class_of_vtable(vtable: u32) -> Option<&'static str> {
    Some(match ZTEntityTypeClass::from(vtable) {
        ZTEntityTypeClass::Animal => "animal",
        ZTEntityTypeClass::Guest => "guest",
        ZTEntityTypeClass::Keeper => "keeper",
        ZTEntityTypeClass::MaintenanceWorker => "maintenance_worker",
        ZTEntityTypeClass::TourGuide => "tour_guide",
        ZTEntityTypeClass::Building => "building",
        ZTEntityTypeClass::Scenery | ZTEntityTypeClass::TankFilter => "scenery",
        ZTEntityTypeClass::Fence => "fence",
        ZTEntityTypeClass::TankWall => "tank_wall",
        ZTEntityTypeClass::Path => "path",
        ZTEntityTypeClass::Food => "food",
        ZTEntityTypeClass::Rubble => "rubble",
        ZTEntityTypeClass::Drt => "vehicle",
        ZTEntityTypeClass::Ambient
        | ZTEntityTypeClass::BFOverlay
        | ZTEntityTypeClass::BFUnit
        | ZTEntityTypeClass::ZTUnit
        | ZTEntityTypeClass::Staff
        | ZTEntityTypeClass::BFEntity
        | ZTEntityTypeClass::Unknown => return None,
    })
}

/// The class of the entity at `entity`, `None` for one scripts do not see.
pub(super) fn class_of_entity(entity: u32) -> Option<&'static str> {
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if entity_type == 0 || get_from_memory::<u8>(entity_type + TYPE_IS_TRANSIENT) != 0 {
        return None;
    }
    class_of_vtable(get_from_memory(entity_type))
}

/// The names a type goes by, `(type_name, subtype_name)`. Animals, people, fences, walls and tank filters are named by `zt_type`
/// and vary by `zt_sub_type`; for the rest `zt_type` is only a category, and `zt_sub_type` is the name.
fn names_of(address: u32) -> (String, String) {
    let name = |offset| decode_game_text(&object_bytes(address + offset));
    let (zt_type, sub_type) = (name(TYPE_NAME_OFFSET), name(SUBTYPE_NAME_OFFSET));
    let has_variants = matches!(
        ZTEntityTypeClass::from(get_from_memory::<u32>(address)),
        ZTEntityTypeClass::Animal
            | ZTEntityTypeClass::Guest
            | ZTEntityTypeClass::Keeper
            | ZTEntityTypeClass::MaintenanceWorker
            | ZTEntityTypeClass::TourGuide
            | ZTEntityTypeClass::Drt
            | ZTEntityTypeClass::Fence
            | ZTEntityTypeClass::TankWall
            | ZTEntityTypeClass::TankFilter
    );
    if has_variants || sub_type.is_empty() {
        (zt_type, sub_type)
    } else {
        (sub_type, String::new())
    }
}

fn world() -> Option<&'static BFWorldMgr> {
    let world = globals().ztworldmgr_ptr() as *const u32;
    // SAFETY: a non-null world manager global points at the live world.
    (!world.is_null()).then(|| unsafe { ref_from_memory::<BFWorldMgr>(world) })
}

/// The non-null elements of the world's pointer vector `{start, end}`.
fn pointers(start: u32, end: u32) -> impl Iterator<Item = u32> {
    (start..end).step_by(4).map(get_from_memory::<u32>).filter(|&pointer| pointer != 0)
}

/// Every entity scripts see, with its class.
pub(super) fn all_entities() -> impl Iterator<Item = (u32, &'static str)> {
    world()
        .into_iter()
        .flat_map(|world| pointers(world.entity_array_start, world.entity_array_end))
        .filter_map(|entity| Some((entity, class_of_entity(entity)?)))
}

/// Every entity type of the world.
fn all_types() -> impl Iterator<Item = u32> {
    world().into_iter().flat_map(|world| pointers(world.entity_type_array_start, world.entity_type_array_end))
}

/// Every entity type scripts see, or those of `class`, the items last.
pub(super) fn types_of(class: Option<&'static str>) -> impl Iterator<Item = EntityType> {
    let items = if class.is_none_or(|class| class == ITEM) { crate::ztitem::all_items() } else { Vec::new() };
    all_types()
        .filter_map(move |address| {
            let found = class_of_vtable(get_from_memory(address))?;
            class.is_none_or(|class| class == found).then(|| EntityType::of(address))
        })
        .chain(items.into_iter().map(|(name, item)| EntityType::item(&name, item)))
}

/// The type of `class` named `type_name` and `subtype_name`. Without a subtype name, the default one of that type name,
/// or else its first.
pub(super) fn find_type(class: &'static str, type_name: &str, subtype_name: Option<&str>) -> Option<EntityType> {
    let mut of_name = types_of(Some(class)).filter(|entity_type| entity_type.type_name == type_name);
    match subtype_name {
        Some(subtype_name) => of_name.find(|entity_type| entity_type.subtype_name == subtype_name),
        None => {
            let of_name: Vec<EntityType> = of_name.collect();
            let is_default = |entity_type: &&EntityType| {
                class != ITEM && decode_game_text(&object_bytes(entity_type.address + TYPE_DEFAULT_SUBTYPE)) == entity_type.subtype_name
            };
            of_name.iter().find(is_default).or_else(|| of_name.first()).cloned()
        }
    }
}

pub(super) fn handle_of(entity: u32) -> Entity {
    Entity::new(get_from_memory(entity + ENTITY_ID))
}

/// The handle of the entity at `entity`, if scripts see it.
pub(super) fn visible_handle(entity: u32) -> Option<Entity> {
    (entity != 0 && class_of_entity(entity).is_some()).then(|| handle_of(entity))
}

pub(super) fn find_entity(id: u32) -> u32 {
    world().map_or(0, |world| world.get_entity(id as i32, false) as u32)
}

/// The handle of the entity with `id`, if there is one and scripts see it.
pub(super) fn entity_by_id(id: u32) -> Option<Entity> {
    visible_handle(find_entity(id))
}

/// Counts the times the world has been replaced, by a load, a new game or teardown.
static WORLD_LOAD: AtomicU32 = AtomicU32::new(0);

/// Makes every entity and exhibit handle stale. The IDs of the next world are not those of this one, even for the same
/// save.
pub(super) fn world_replaced() {
    super::type_writes::world_replaced();
    super::behaviors::drop_removals();
    WORLD_LOAD.fetch_add(1, Ordering::Relaxed);
}

/// The stamp of the world as it is now.
pub(super) fn current_load() -> u32 {
    WORLD_LOAD.load(Ordering::Relaxed)
}

/// A stamp no world has, for a handle that was already stale when saved.
pub(super) const NO_LOAD: u32 = u32::MAX;

/// An entity of the world, by `BFEntity+0x124`, and the load it was found in.
pub(crate) struct Entity {
    pub id: u32,
    load: u32,
}

impl Entity {
    /// The entity with `id` in the world as it is now.
    pub(super) fn new(id: u32) -> Self {
        Entity { id, load: current_load() }
    }

    pub(super) fn stale(id: u32) -> Self {
        Entity { id, load: NO_LOAD }
    }

    /// Whether the handle was made in the world as it is now.
    pub(super) fn is_of_this_load(&self) -> bool {
        self.load == current_load()
    }

    /// Where the entity is now, an error when the handle is stale.
    pub(super) fn address(&self) -> mlua::Result<u32> {
        if !self.is_of_this_load() {
            return Err(mlua::Error::runtime(format!("entity {} no longer exists: the zoo has been loaded again since", self.id)));
        }
        // Unit tests have no world, and use handles only for what reads nothing from the entity.
        let entity = if cfg!(test) { 1 } else { find_entity(self.id) };
        if entity == 0 {
            return Err(mlua::Error::runtime(format!("entity {} no longer exists", self.id)));
        }
        Ok(entity)
    }
}

/// `{x, y}`, for the tile at `tile`.
pub(super) fn tile_position(tile: u32) -> [i32; 2] {
    get_from_memory(tile + TILE_POSITION)
}

/// The `(x, y)` of a `{x, y}` table.
pub(super) fn tile_argument(tile: &Table) -> mlua::Result<[i32; 2]> {
    Ok([tile.get("x")?, tile.get("y")?])
}

pub(super) fn point_table(lua: &Lua, [x, y]: [i32; 2]) -> mlua::Result<mlua::Table> {
    let table = lua.create_table()?;
    table.raw_set("x", x)?;
    table.raw_set("y", y)?;
    Ok(table)
}

impl UserData for Entity {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("id", |_, this, ()| this.address().map(|_| this.id));
        methods.add_method("exists", |_, this, ()| Ok(this.address().is_ok()));
        methods.add_method("type", |_, this, ()| Ok(EntityType::of(get_from_memory(this.address()? + ENTITY_TYPE))));
        methods.add_method("class", |_, this, ()| {
            let entity = this.address()?;
            class_of_entity(entity).ok_or_else(|| mlua::Error::runtime(format!("entity {} has no class", this.id)))
        });
        methods.add_method("name", |_, this, ()| Ok(decode_game_text(&object_bytes(this.address()? + ENTITY_NAME))));
        methods.add_method("tile", |lua, this, ()| {
            // SAFETY: the address is a live entity's, and this runs on the game thread.
            let tile = unsafe { get_tile(this.address()?) };
            if tile == 0 {
                return Err(mlua::Error::runtime(format!("entity {} is not on the map", this.id)));
            }
            point_table(lua, tile_position(tile))
        });
        methods.add_method("rotation", |_, this, ()| Ok(get_from_memory::<i32>(this.address()? + ENTITY_ROTATION)));
        methods.add_method("height", |_, this, ()| {
            let position: [i32; 3] = get_from_memory(this.address()? + ENTITY_POSITION);
            let map = world_map().ok_or_else(|| mlua::Error::runtime("there is no world"))?;
            Ok(crate::bfmap::height_above_terrain(map, position))
        });
        methods.add_method("is_visible", |_, this, ()| Ok(get_from_memory::<u8>(this.address()? + ENTITY_VISIBLE) != 0));
        methods.add_method("is_selected", |_, this, ()| {
            let entity = this.address()?;
            Ok(crate::bfuimgr::selected_entity() == entity)
        });
        methods.add_method("exhibit", |_, this, ()| Ok(super::exhibits::exhibit_of(this.address()?)));
        add_writers(methods);
        super::units::add_methods(methods);
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<Entity>| Ok((this.id, this.load) == (other.id, other.load)));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(format!("entity {}", this.id)));
    }
}

/// The address and class of an entity to be changed.
fn changeable(entity: &Entity) -> mlua::Result<(u32, &'static str)> {
    let address = entity.address()?;
    let class = class_of_entity(address).ok_or_else(|| mlua::Error::runtime(format!("entity {} has no class", entity.id)))?;
    Ok((address, class))
}

fn add_writers<M: UserDataMethods<Entity>>(methods: &mut M) {
    methods.add_method("set_name", |lua, this, name: Value| {
        let name = VanillaString::from_bytes(&text::shown_name(lua, &name)?);
        let (entity, _) = changeable(this)?;
        // SAFETY: the address is a live entity's, and the slot copies the string.
        let set_name = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const u32)>(entity, ENTITY_SLOT_SET_NAME) };
        super::sources::renaming_entity(entity, || unsafe { set_name(entity, name.as_ptr()) });
        Ok(())
    });
    methods.add_method("set_visible", |_, this, visible: bool| {
        let (entity, _) = changeable(this)?;
        // SAFETY: the address is a live entity's.
        let set_visible = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, ENTITY_SLOT_SET_VISIBLE) };
        unsafe { set_visible(entity, u32::from(visible)) };
        Ok(())
    });
    methods.add_method("set_rotation", |_, this, rotation: i32| {
        let (entity, class) = changeable(this)?;
        placement::set_rotation(entity, class, rotation)
    });
    methods.add_method("move_to", |_, this, tile: Table| {
        let tile = tile_argument(&tile)?;
        let (entity, class) = changeable(this)?;
        placement::move_to(entity, class, tile)
    });
    methods.add_method("remove", |_, this, ()| placement::remove(changeable(this)?.0));
}

/// The type shared by every entity of one kind, by its class and the names that identify it. For an `item`, the item
/// record of that name.
#[derive(Debug, Clone)]
pub(crate) struct EntityType {
    pub class: &'static str,
    pub type_name: String,
    pub subtype_name: String,
    /// Where the type was last found.
    pub address: u32,
}

impl PartialEq for EntityType {
    fn eq(&self, other: &Self) -> bool {
        (self.class, &self.type_name, &self.subtype_name) == (other.class, &other.type_name, &other.subtype_name)
    }
}

impl EntityType {
    /// Reads the `BFEntityType` at `address`.
    pub(crate) fn of(address: u32) -> Self {
        let (type_name, subtype_name) = names_of(address);
        EntityType { class: class_of_vtable(get_from_memory(address)).unwrap_or_default(), type_name, subtype_name, address }
    }

    fn item(name: &[u8], address: u32) -> Self {
        EntityType { class: ITEM, type_name: decode_game_text(name), subtype_name: String::new(), address }
    }

    fn is_item(&self) -> bool {
        self.class == ITEM
    }

    pub(super) fn resolve(&self) -> mlua::Result<u32> {
        if self.is_item() {
            return crate::ztitem::all_items()
                .into_iter()
                .find(|(name, _)| decode_game_text(name) == self.type_name)
                .map(|(_, item)| item)
                .ok_or_else(|| mlua::Error::runtime(format!("{self} is not loaded")));
        }
        let same = |&address: &u32| EntityType::of(address) == *self;
        all_types()
            .find(|&address| address == self.address)
            .filter(same)
            .or_else(|| all_types().find(same))
            .ok_or_else(|| mlua::Error::runtime(format!("{self} is not loaded")))
    }

    /// The extension data a mod attached to this type.
    fn extension(&self) -> mlua::Result<Option<ExtensionRecord>> {
        let address = self.resolve()?;
        let base = if self.is_item() { Some(format!("legacy.items.{}", self.type_name)) } else { get_type_base(address) };
        Ok(base.and_then(|base| get_extension_by_base(&base)))
    }

    /// The fields of the type's record.
    fn record(&self) -> mlua::Result<&'static dyn FieldAccessorAsStringTrait> {
        let address = self.resolve()?;
        if self.is_item() {
            // SAFETY: the address is that of an item record in the game's map, which lasts as long as the game.
            let item: &'static ZTItem = unsafe { ref_from_memory(address as *const u32) };
            return Ok(item);
        }
        let entity_type = map_bfentitytype(address).map_err(mlua::Error::runtime)?;
        Ok(entity_type)
    }

    /// The property `key`, by its Rust field name.
    pub(crate) fn property(&self, key: &str) -> mlua::Result<FieldValue> {
        self.record()?.field_value(key).ok_or_else(|| mlua::Error::runtime(format!("{self} has no property `{key}`")))
    }

    /// [`write_property`](Self::write_property) of a value the game can take.
    pub(super) fn set_property(&self, key: &str, value: &FieldValue) -> mlua::Result<()> {
        let record = self.record()?;
        check_limit(self.class, key, value, |field| record.field_value(field))
            .map_err(|e| mlua::Error::runtime(format!("{self} property `{key}`: {e}")))?;
        self.write_property(key, value)
    }

    pub(super) fn write_property(&self, key: &str, value: &FieldValue) -> mlua::Result<()> {
        let written = self.record()?.set_value(key, value).ok_or_else(|| mlua::Error::runtime(format!("{self} has no property `{key}`")))?;
        written.map_err(|e| mlua::Error::runtime(format!("{self} property `{key}`: {e}")))
    }

    fn name(&self) -> mlua::Result<String> {
        let address = self.resolve()?;
        let name_id = if self.is_item() { get_from_memory(address) } else { type_id(address) as u32 };
        Ok(decode_game_text(&crate::string_registry::load_game_bytes(name_id)))
    }

    pub(super) fn is_available(&self) -> mlua::Result<bool> {
        let address = self.resolve()?;
        Ok(self.is_item() || get_from_memory::<u8>(address + TYPE_AVAILABLE) != 0)
    }

    /// Locks or unlocks the type, as research does.
    pub(super) fn set_available(&self, available: bool) -> mlua::Result<()> {
        let address = self.resolve()?;
        if !self.is_item() {
            // SAFETY: the address is a loaded entity type's.
            let set_available = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(address, TYPE_SLOT_SET_AVAILABLE) };
            unsafe { set_available(address, u32::from(available)) };
        }
        if self.is_available()? != available {
            return Err(mlua::Error::runtime(format!("{self} is always available")));
        }
        Ok(())
    }
}

impl std::fmt::Display for EntityType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "entity type {}/{}", self.type_name, self.subtype_name)
    }
}

/// What the game's arithmetic cannot take of a writable number.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Limit {
    /// The game divides by it.
    NotZero,
    /// The game divides by the difference between it and the named property.
    Differs(&'static str),
    /// The game loops this many times, or over a square of this radius.
    AtMost(i64),
}

fn limit_of(class: &str, key: &str) -> Option<Limit> {
    Some(match (class, key) {
        ("fence" | "tank_wall", "life") | ("guest", "max_energy") => Limit::NotZero,
        ("animal", "happiness_min") => Limit::Differs("happiness_max"),
        ("animal", "happiness_max") => Limit::Differs("happiness_min"),
        ("animal", "hunger_min") => Limit::Differs("hunger_max"),
        ("animal", "hunger_max") => Limit::Differs("hunger_min"),
        ("animal", "health_min") => Limit::Differs("max_hits"),
        ("animal", "max_hits") => Limit::Differs("health_min"),
        ("animal", "offspring") => Limit::AtMost(32),
        ("tour_guide", "crowd_radius") | ("building", "use_anim_count") => Limit::AtMost(64),
        (_, "avoid_edges") => Limit::AtMost(64),
        _ => return None,
    })
}

/// Refuses a `value` for `key` which would fault or hang the game. `current` reads the type's properties. Values that are
/// not whole numbers are left for the write to refuse.
fn check_limit(class: &str, key: &str, value: &FieldValue, current: impl Fn(&str) -> Option<FieldValue>) -> Result<(), String> {
    let (Some(limit), &FieldValue::Integer(number)) = (limit_of(class, key), value) else {
        return Ok(());
    };
    // What the type already holds may be written back.
    if current(key).as_ref() == Some(value) {
        return Ok(());
    }
    match limit {
        Limit::NotZero if number == 0 => Err("the game divides by it, so it cannot be 0".to_string()),
        Limit::Differs(other) if current(other).as_ref() == Some(value) => {
            Err(format!("the game divides by its difference from `{other}`, so it cannot be {number} as that is"))
        }
        // Some counts are unsigned to the game, where a negative number is a very large one.
        Limit::AtMost(most) if !(0..=most).contains(&number) => Err(format!("it is 0 to {most}, not {number}")),
        _ => Ok(()),
    }
}

/// A property as a script has it, with the game's text decoded.
fn property_value(lua: &Lua, value: FieldValue) -> mlua::Result<Value> {
    Ok(match value {
        FieldValue::Nil => Value::Nil,
        FieldValue::Bool(value) => Value::Boolean(value),
        FieldValue::Integer(value) => value.into_lua(lua)?,
        FieldValue::Number(value) => Value::Number(value),
        FieldValue::Text(bytes) => decode_game_text(&bytes).into_lua(lua)?,
        FieldValue::List(values) => {
            let table = lua.create_table_with_capacity(values.len(), 0)?;
            for (index, value) in values.into_iter().enumerate() {
                table.raw_set(index + 1, property_value(lua, value)?)?;
            }
            Value::Table(table)
        }
        FieldValue::Map(entries) => {
            let table = lua.create_table()?;
            for (key, value) in entries {
                let key = property_value(lua, key)?;
                if !key.is_nil() {
                    table.raw_set(key, property_value(lua, value)?)?;
                }
            }
            Value::Table(table)
        }
        FieldValue::Record(fields) => {
            let table = lua.create_table()?;
            for (name, value) in fields {
                table.raw_set(name, property_value(lua, value)?)?;
            }
            Value::Table(table)
        }
    })
}

/// Tables nested deeper than any property is.
const MAX_DEPTH: u32 = 3;

/// A script's value as a property takes it. A table with the keys `1..=n` is a list.
fn value_of(value: Value, depth: u32) -> mlua::Result<FieldValue> {
    Ok(match value {
        Value::Nil => FieldValue::Nil,
        Value::Boolean(value) => FieldValue::Bool(value),
        Value::Integer(value) => FieldValue::Integer(value.into()),
        // Every whole number up to 2^53 is exact.
        Value::Number(value) if value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0 => FieldValue::Integer(value as i64),
        Value::Number(value) => FieldValue::Number(value),
        Value::String(value) => FieldValue::Text(value.as_bytes().to_vec()),
        Value::Table(table) if depth < MAX_DEPTH => {
            let mut entries = Vec::new();
            for pair in table.pairs::<Value, Value>() {
                let (key, value) = pair?;
                entries.push((value_of(key, depth + 1)?, value_of(value, depth + 1)?));
            }
            entries.sort_by_key(|(key, _)| match key {
                FieldValue::Integer(key) => *key,
                _ => i64::MAX,
            });
            if (1..).zip(&entries).all(|(index, (key, _))| *key == FieldValue::Integer(index)) {
                FieldValue::List(entries.into_iter().map(|(_, value)| value).collect())
            } else {
                FieldValue::Map(entries)
            }
        }
        value => return Err(mlua::Error::runtime(format!("a property cannot be set to a {}", value.type_name()))),
    })
}

impl UserData for EntityType {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("class", |_, this, ()| Ok(this.class));
        methods.add_method("type_name", |_, this, ()| Ok(this.type_name.clone()));
        methods.add_method("subtype_name", |_, this, ()| Ok(this.subtype_name.clone()));
        methods.add_method("name", |_, this, ()| this.name());
        methods.add_method("has_tag", |_, this, tag: String| Ok(this.extension()?.is_some_and(|record| record.extension.tags().contains(&tag))));
        methods.add_method("attribute", |_, this, key: String| {
            Ok(this.extension()?.and_then(|record| record.extension.attributes().get(&key).cloned()))
        });
        methods.add_method("get", |lua, this, key: String| property_value(lua, this.property(&key)?));
        methods.add_method("set", |lua, this, (key, value): (String, Value)| type_writes::write(lua, this, Write::Property(key, value_of(value, 0)?)));
        methods.add_method("is_available", |_, this, ()| this.is_available());
        methods.add_method("set_available", |lua, this, available: bool| type_writes::write(lua, this, Write::Available(available)));
        methods.add_method("entities", |_, this, ()| {
            let address = this.resolve()?;
            let of_type = all_entities().filter(|&(entity, _)| get_from_memory::<u32>(entity + ENTITY_TYPE) == address);
            Ok(of_type.map(|(entity, _)| handle_of(entity)).collect::<Vec<_>>())
        });
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<EntityType>| Ok(*this == *other));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(this.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(code: &str) -> mlua::Result<FieldValue> {
        let lua = Lua::new();
        value_of(lua.load(code).eval()?, 0)
    }

    #[test]
    fn values_that_would_fault_or_hang_the_game_are_refused() {
        let current = |key: &str| {
            Some(FieldValue::Integer(match key {
                "happiness_min" => -100,
                "happiness_max" => 100,
                "offspring" => 40,
                _ => 1,
            }))
        };
        let check = |class, key, value| check_limit(class, key, &FieldValue::Integer(value), current);
        for (class, key, value) in [
            ("fence", "life", 0),
            ("tank_wall", "life", 0),
            ("guest", "max_energy", 0),
            ("animal", "happiness_min", 100),
            ("animal", "happiness_max", -100),
            ("animal", "offspring", 33),
            ("animal", "offspring", -1),
            ("tour_guide", "crowd_radius", 65),
            ("building", "use_anim_count", -1),
            ("scenery", "avoid_edges", 4_000_000_000),
        ] {
            assert!(check(class, key, value).is_err(), "{class} {key} = {value}");
        }
        for (class, key, value) in [
            ("fence", "life", 7),
            ("animal", "max_energy", 0),
            ("animal", "happiness_min", -100),
            ("animal", "happiness_max", 101),
            // As the type already has it.
            ("animal", "offspring", 40),
            ("animal", "offspring", 0),
            ("building", "use_anim_count", 64),
            ("building", "upkeep", 0),
        ] {
            assert_eq!(check(class, key, value), Ok(()), "{class} {key} = {value}");
        }
        assert_eq!(check_limit("fence", "life", &FieldValue::Bool(true), current), Ok(()), "left for the write to refuse");
    }

    #[test]
    fn a_handle_from_an_earlier_load_is_stale() {
        assert!(Entity::new(7).address().is_ok());
        let old = Entity { id: 7, load: u32::MAX };
        let error = old.address().unwrap_err().to_string();
        assert!(error.contains("no longer exists"), "{error}");
    }

    #[test]
    fn script_values_become_property_values() {
        let int = FieldValue::Integer;
        for (code, expected) in [
            ("return true", FieldValue::Bool(true)),
            ("return 3", int(3)),
            ("return 2.5", FieldValue::Number(2.5)),
            ("return {}", FieldValue::List(Vec::new())),
            ("return { 5, 6 }", FieldValue::List(vec![int(5), int(6)])),
            ("return { [7] = 1, [2] = 9 }", FieldValue::Map(vec![(int(2), int(9)), (int(7), int(1))])),
        ] {
            assert_eq!(converted(code).unwrap(), expected, "{code}");
        }
        assert!(converted("return print").is_err());
        assert!(converted("local t = {} t[1] = t return t").is_err(), "a table holding itself");
    }
}
