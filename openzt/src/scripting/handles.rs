//! The handles scripts hold for game objects. A handle holds what identifies its object, never a pointer.

use field_accessor_as_string_trait::FieldValue;
use mlua::{IntoLua, Lua, MetaMethod, UserData, UserDataMethods, UserDataRef, Value};

use crate::bfentity::geometry::{get_tile, world_map};
use crate::bfentitytype::{map_bfentitytype, ZTEntityTypeClass};
use crate::encoding_utils::decode_game_text;
use crate::globals::globals;
use crate::provenance::{SUBTYPE_NAME_OFFSET, TYPE_NAME_OFFSET};
use crate::resource_manager::openzt_mods::extensions::{get_extension_by_base, get_type_base, ExtensionRecord};
use crate::type_setters::type_id;
use crate::util::{get_from_memory, ref_from_memory};
use crate::vanilla_string::object_bytes;
use crate::ztworld::mgr::BFWorldMgr;

const ENTITY_NAME: u32 = 0x108;
const ENTITY_POSITION: u32 = 0x114;
const ENTITY_ID: u32 = 0x124;
pub(super) const ENTITY_TYPE: u32 = 0x128;
const ENTITY_ROTATION: u32 = 0x12c;
const ENTITY_VISIBLE: u32 = 0x13f;
const TILE_POSITION: u32 = 0x34;
/// Set for the types of effects, such as water ripples, which are not saved and are not game objects to a script.
const TYPE_IS_TRANSIENT: u32 = 0x6d;
const TYPE_DEFAULT_SUBTYPE: u32 = 0x10;
const TYPE_AVAILABLE: u32 = 0xcc;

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
/// are scenery, as the game casts them. No entity type is an `item`: the game's items are not entities.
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

/// The names a type goes by, `(kind, variant)`. Animals, people, fences, walls and tank filters are named by `zt_type`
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

/// Every entity type scripts see, or those of `class`.
pub(super) fn types_of(class: Option<&'static str>) -> impl Iterator<Item = EntityType> {
    all_types().filter_map(move |address| {
        let found = class_of_vtable(get_from_memory(address))?;
        class.is_none_or(|class| class == found).then(|| EntityType::of(address))
    })
}

/// The type of `class` named `kind` and `variant`. Without a variant, the kind's default one, or else its first.
pub(super) fn find_type(class: &'static str, kind: &str, variant: Option<&str>) -> Option<EntityType> {
    let mut of_kind = types_of(Some(class)).filter(|entity_type| entity_type.kind == kind);
    match variant {
        Some(variant) => of_kind.find(|entity_type| entity_type.variant == variant),
        None => {
            let of_kind: Vec<EntityType> = of_kind.collect();
            let is_default = |entity_type: &&EntityType| {
                decode_game_text(&object_bytes(entity_type.address + TYPE_DEFAULT_SUBTYPE)) == entity_type.variant
            };
            of_kind.iter().find(is_default).or_else(|| of_kind.first()).cloned()
        }
    }
}

pub(super) fn handle_of(entity: u32) -> Entity {
    Entity(get_from_memory(entity + ENTITY_ID))
}

/// The handle of the entity at `entity`, if scripts see it.
pub(super) fn visible_handle(entity: u32) -> Option<Entity> {
    (entity != 0 && class_of_entity(entity).is_some()).then(|| handle_of(entity))
}

fn find_entity(id: u32) -> u32 {
    world().map_or(0, |world| world.get_entity(id as i32, false) as u32)
}

/// The handle of the entity with `id`, if there is one and scripts see it.
pub(super) fn entity_by_id(id: u32) -> Option<Entity> {
    visible_handle(find_entity(id))
}

/// An entity of the world, by `BFEntity+0x124`.
pub(crate) struct Entity(pub u32);

impl Entity {
    /// Where the entity is now, an error when the handle is stale.
    pub(super) fn address(&self) -> mlua::Result<u32> {
        // Unit tests have no world, and use handles only for what reads nothing from the entity.
        let entity = if cfg!(test) { 1 } else { find_entity(self.0) };
        if entity == 0 {
            return Err(mlua::Error::runtime(format!("entity {} no longer exists", self.0)));
        }
        Ok(entity)
    }
}

/// `{x, y}`, for the tile at `tile`.
pub(super) fn tile_position(tile: u32) -> [i32; 2] {
    get_from_memory(tile + TILE_POSITION)
}

pub(super) fn point_table(lua: &Lua, [x, y]: [i32; 2]) -> mlua::Result<mlua::Table> {
    let table = lua.create_table()?;
    table.raw_set("x", x)?;
    table.raw_set("y", y)?;
    Ok(table)
}

impl UserData for Entity {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("id", |_, this, ()| this.address().map(|_| this.0));
        methods.add_method("exists", |_, this, ()| Ok(this.address().is_ok()));
        methods.add_method("type", |_, this, ()| Ok(EntityType::of(get_from_memory(this.address()? + ENTITY_TYPE))));
        methods.add_method("class", |_, this, ()| {
            let entity = this.address()?;
            class_of_entity(entity).ok_or_else(|| mlua::Error::runtime(format!("entity {} has no class", this.0)))
        });
        methods.add_method("name", |_, this, ()| Ok(decode_game_text(&object_bytes(this.address()? + ENTITY_NAME))));
        methods.add_method("tile", |lua, this, ()| {
            // SAFETY: the address is a live entity's, and this runs on the game thread.
            let tile = unsafe { get_tile(this.address()?) };
            if tile == 0 {
                return Err(mlua::Error::runtime(format!("entity {} is not on the map", this.0)));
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
        super::units::add_methods(methods);
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<Entity>| Ok(this.0 == other.0));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(format!("entity {}", this.0)));
    }
}

/// The type shared by every entity of one kind, by its class and the names that identify it.
#[derive(Debug, Clone)]
pub(crate) struct EntityType {
    pub class: &'static str,
    pub kind: String,
    pub variant: String,
    /// Where the type was last found.
    pub address: u32,
}

impl PartialEq for EntityType {
    fn eq(&self, other: &Self) -> bool {
        (self.class, &self.kind, &self.variant) == (other.class, &other.kind, &other.variant)
    }
}

impl EntityType {
    /// Reads the `BFEntityType` at `address`.
    pub(crate) fn of(address: u32) -> Self {
        let (kind, variant) = names_of(address);
        EntityType { class: class_of_vtable(get_from_memory(address)).unwrap_or_default(), kind, variant, address }
    }

    fn resolve(&self) -> mlua::Result<u32> {
        let same = |&address: &u32| EntityType::of(address) == *self;
        all_types()
            .find(|&address| address == self.address)
            .filter(same)
            .or_else(|| all_types().find(same))
            .ok_or_else(|| mlua::Error::runtime(format!("{self} is not loaded")))
    }

    /// The extension data a mod attached to this type.
    fn extension(&self) -> mlua::Result<Option<ExtensionRecord>> {
        Ok(get_type_base(self.resolve()?).and_then(|base| get_extension_by_base(&base)))
    }

    /// The property `key`, by its Rust field name.
    pub(crate) fn property(&self, key: &str) -> mlua::Result<FieldValue> {
        let entity_type = map_bfentitytype(self.resolve()?).map_err(mlua::Error::runtime)?;
        entity_type.field_value(key).ok_or_else(|| mlua::Error::runtime(format!("{self} has no property `{key}`")))
    }
}

impl std::fmt::Display for EntityType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "entity type {}/{}", self.kind, self.variant)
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

impl UserData for EntityType {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("class", |_, this, ()| Ok(this.class));
        methods.add_method("kind", |_, this, ()| Ok(this.kind.clone()));
        methods.add_method("variant", |_, this, ()| Ok(this.variant.clone()));
        methods.add_method("name", |_, this, ()| {
            let name_id = type_id(this.resolve()?) as u32;
            Ok(decode_game_text(&crate::string_registry::load_game_bytes(name_id)))
        });
        methods.add_method("has_tag", |_, this, tag: String| Ok(this.extension()?.is_some_and(|record| record.extension.tags().contains(&tag))));
        methods.add_method("attribute", |_, this, key: String| {
            Ok(this.extension()?.and_then(|record| record.extension.attributes().get(&key).cloned()))
        });
        methods.add_method("get", |lua, this, key: String| property_value(lua, this.property(&key)?));
        methods.add_method("is_available", |_, this, ()| Ok(get_from_memory::<u8>(this.resolve()? + TYPE_AVAILABLE) != 0));
        methods.add_method("entities", |_, this, ()| {
            let address = this.resolve()?;
            let of_type = all_entities().filter(|&(entity, _)| get_from_memory::<u32>(entity + ENTITY_TYPE) == address);
            Ok(of_type.map(|(entity, _)| handle_of(entity)).collect::<Vec<_>>())
        });
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<EntityType>| Ok(*this == *other));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(this.to_string()));
    }
}
