//! The handles scripts hold for game objects. A handle holds what identifies its object, never a pointer.

use mlua::{MetaMethod, UserData, UserDataMethods, UserDataRef};

use crate::globals::globals;
use crate::provenance::{SUBTYPE_NAME_OFFSET, TYPE_NAME_OFFSET};
use crate::util::{get_from_memory, ref_from_memory};
use crate::vanilla_string::object_bytes;
use crate::ztworld::mgr::BFWorldMgr;

const ENTITY_TYPE: u32 = 0x128;

/// An entity of the world, by `BFEntity+0x124`.
pub(crate) struct Entity(pub u32);

impl Entity {
    fn address(&self) -> mlua::Result<u32> {
        let world = globals().ztworldmgr_ptr() as *const u32;
        let entity = unsafe { ref_from_memory::<BFWorldMgr>(world) }.get_entity(self.0 as i32, false) as u32;
        if entity == 0 {
            return Err(mlua::Error::runtime(format!("entity {} no longer exists", self.0)));
        }
        Ok(entity)
    }
}

impl UserData for Entity {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("id", |_, this, ()| Ok(this.0));
        methods.add_method("exists", |_, this, ()| Ok(this.address().is_ok()));
        methods.add_method("type", |_, this, ()| Ok(EntityType::of(get_from_memory(this.address()? + ENTITY_TYPE))));
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<Entity>| Ok(this.0 == other.0));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(format!("entity {}", this.0)));
    }
}

/// The type shared by every entity of one kind, by the names that identify it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EntityType {
    pub kind: String,
    pub variant: String,
}

impl EntityType {
    /// Reads the `BFEntityType` at `address`.
    pub(crate) fn of(address: u32) -> Self {
        let name = |offset| String::from_utf8_lossy(&object_bytes(address + offset)).into_owned();
        EntityType { kind: name(TYPE_NAME_OFFSET), variant: name(SUBTYPE_NAME_OFFSET) }
    }
}

impl UserData for EntityType {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("kind", |_, this, ()| Ok(this.kind.clone()));
        methods.add_method("variant", |_, this, ()| Ok(this.variant.clone()));
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<EntityType>| Ok(*this == *other));
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(format!("entity type {}/{}", this.kind, this.variant)));
    }
}
