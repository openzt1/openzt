//! What scripts write to entity types. The game reads every type from its configuration again when it sets a game up (a
//! scenario starting, or a zoo loaded with no game running), so what `main.luau` writes is recorded and applied again
//! after that. What is written later is undone when the world is replaced, so that it does not carry into the next zoo
//! where the types are not read again.

use std::sync::{Mutex, MutexGuard};

use field_accessor_as_string_trait::FieldValue;
use mlua::Lua;
use tracing::error;

use super::handles::EntityType;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Write {
    Property(String, FieldValue),
    Available(bool),
}

impl Write {
    fn has_the_target_of(&self, other: &Write) -> bool {
        match (self, other) {
            (Write::Property(key, _), Write::Property(other, _)) => key == other,
            (Write::Available(_), Write::Available(_)) => true,
            _ => false,
        }
    }

    /// The write that puts back what `entity_type` holds now where this one is going.
    fn undo(&self, entity_type: &EntityType) -> mlua::Result<Write> {
        Ok(match self {
            Write::Property(key, _) => Write::Property(key.clone(), entity_type.property(key)?),
            Write::Available(_) => Write::Available(entity_type.is_available()?),
        })
    }

    fn apply(&self, entity_type: &EntityType) -> mlua::Result<()> {
        match self {
            Write::Property(key, value) => entity_type.write_property(key, value),
            Write::Available(available) => entity_type.set_available(*available),
        }
    }
}

#[derive(Debug, Clone)]
struct Change {
    entity_type: EntityType,
    written: Write,
    undo: Write,
}

/// The writes of a `main.luau` as it runs, held on its state.
struct Recording(Vec<Change>);

/// What the running mods' `main.luau` wrote, by mod, in the order written.
static RECORDED: Mutex<Vec<(String, Change)>> = Mutex::new(Vec::new());
/// What each later write replaced, the first time for each property of a type.
static LATER: Mutex<Vec<(EntityType, Write)>> = Mutex::new(Vec::new());

fn recorded() -> MutexGuard<'static, Vec<(String, Change)>> {
    RECORDED.lock().unwrap()
}

fn later() -> MutexGuard<'static, Vec<(EntityType, Write)>> {
    LATER.lock().unwrap()
}

fn remember(journal: &mut Vec<(EntityType, Write)>, entity_type: &EntityType, undo: Write) {
    if !journal.iter().any(|(known, write)| known == entity_type && write.has_the_target_of(&undo)) {
        journal.push((entity_type.clone(), undo));
    }
}

fn restore(entity_type: &EntityType, write: &Write) {
    if let Err(e) = write.apply(entity_type) {
        error!("A script's write to an {entity_type} could not be applied: {e}");
    }
}

/// Writes to `entity_type` for a script of `lua`. `check` refuses values the game cannot take.
pub(super) fn write(lua: &Lua, entity_type: &EntityType, write: Write) -> mlua::Result<()> {
    let undo = write.undo(entity_type)?;
    match &write {
        Write::Property(key, value) => entity_type.set_property(key, value)?,
        Write::Available(available) => entity_type.set_available(*available)?,
    }
    match lua.app_data_mut::<Recording>() {
        Some(mut recording) => recording.0.push(Change { entity_type: entity_type.clone(), written: write, undo }),
        None => remember(&mut later(), entity_type, undo),
    }
    Ok(())
}

/// Starts recording the writes of `lua`, which is about to run `main.luau`.
pub(super) fn record(lua: &Lua) {
    lua.set_app_data(Recording(Vec::new()));
}

/// `main.luau` of `mod_id` ran: what it wrote lasts.
pub(super) fn keep(lua: &Lua, mod_id: &str) {
    if let Some(recording) = lua.remove_app_data::<Recording>() {
        recorded().extend(recording.0.into_iter().map(|change| (mod_id.to_string(), change)));
    }
}

/// `main.luau` failed: what it wrote is undone.
pub(super) fn discard(lua: &Lua) {
    if let Some(recording) = lua.remove_app_data::<Recording>() {
        for change in recording.0.iter().rev() {
            restore(&change.entity_type, &change.undo);
        }
    }
}

/// Drops what `mod_id` recorded, for one whose script is to run again or is gone.
pub(super) fn forget_mod(mod_id: &str) {
    recorded().retain(|(id, _)| id != mod_id);
}

/// The game has read every entity type from its configuration again.
pub(crate) fn types_reloaded() {
    // Cloned so that nothing is locked while the game's code runs.
    let changes = recorded().clone();
    for (_, change) in &changes {
        restore(&change.entity_type, &change.written);
    }
}

/// The world is being replaced.
pub(super) fn world_replaced() {
    let journal = std::mem::take(&mut *later());
    for (entity_type, undo) in journal.iter().rev() {
        restore(entity_type, undo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(type_name: &str) -> EntityType {
        EntityType { class: "animal", type_name: type_name.into(), subtype_name: "m".into(), address: 0 }
    }

    #[test]
    fn the_first_value_a_property_held_is_the_one_put_back() {
        let property = |key: &str, value: i64| Write::Property(key.into(), FieldValue::Integer(value));
        let mut journal = Vec::new();
        for (type_name, undo) in [("lion", property("a", 1)), ("lion", property("a", 2)), ("lion", property("b", 3)), ("tiger", property("a", 4))] {
            remember(&mut journal, &named(type_name), undo);
        }
        remember(&mut journal, &named("lion"), Write::Available(true));
        remember(&mut journal, &named("lion"), Write::Available(false));
        assert_eq!(
            journal,
            [
                (named("lion"), property("a", 1)),
                (named("lion"), property("b", 3)),
                (named("tiger"), property("a", 4)),
                (named("lion"), Write::Available(true)),
            ]
        );
    }
}
