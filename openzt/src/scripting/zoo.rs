//! The lookup functions of the API, and the state of the zoo.

use mlua::{Lua, Table};

use super::{actions, saved};
use super::events::date_table;
use super::handles::{self, Entity, EntityType, CLASSES};
use crate::bfentity::geometry::{footprint_tiles, get_tile};
use crate::globals::{get_module_base, globals};
use crate::util::{get_from_memory, ref_from_memory};
use crate::ztgame::mgr::ztgamemgr::rating_from_metric;
use crate::zoostatus::ZooStatus;

/// `ZTApp+0x440`, the byte that holds the simulation still: set while the game is paused.
const APP_SIM_HELD_RVA: u32 = 0x0023_8588;
const GAME_MGR_ZOO_STATUS: u32 = 0x10;

fn class_named(name: &str) -> mlua::Result<&'static str> {
    CLASSES.into_iter().find(|class| *class == name).ok_or_else(|| mlua::Error::runtime(format!("no entity class is named `{name}`")))
}

fn optional_class(name: Option<String>) -> mlua::Result<Option<&'static str>> {
    name.map(|name| class_named(&name)).transpose()
}

/// The entities of any of `classes`, or all of them when there are none.
fn entities_of(classes: &[&str]) -> Vec<Entity> {
    handles::all_entities()
        .filter(|(_, class)| classes.is_empty() || classes.contains(class))
        .map(|(entity, _)| handles::handle_of(entity))
        .collect()
}

/// The entities standing on the tile at `(x, y)`, or covering it with their footprint.
fn entities_at(x: i32, y: i32) -> Vec<Entity> {
    // SAFETY: the entities are live, and this runs on the game thread.
    let covers = |entity: u32| unsafe {
        std::iter::once(get_tile(entity)).chain(footprint_tiles(entity)).any(|tile| tile != 0 && handles::tile_position(tile) == [x, y])
    };
    handles::all_entities().filter(|&(entity, _)| covers(entity)).map(|(entity, _)| handles::handle_of(entity)).collect()
}

/// The finances and ratings of the running game.
fn zoo_status() -> mlua::Result<&'static ZooStatus> {
    actions::require_game()?;
    let status = globals().ztgamemgr_ptr() as u32 + GAME_MGR_ZOO_STATUS;
    // SAFETY: a running game has a game manager, which embeds its `ZooStatus`.
    Ok(unsafe { ref_from_memory::<ZooStatus>(status as *const u32) })
}

/// A rating of 0 to 100 points as a ratio.
fn ratio(points: i32) -> f64 {
    f64::from(points.clamp(0, 100)) / 100.0
}

fn status_table(lua: &Lua, owner: &str) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let add = |name: &str, read: fn(&ZooStatus) -> f64| {
        table.raw_set(name, lua.create_function(move |_, ()| Ok(read(zoo_status()?)))?)
    };
    add("rating", |status| ratio(status.zoo_rating_current))?;
    add("animal_rating", |status| ratio(rating_from_metric(status.animal_rating_metric, status.num_animals.into())))?;
    add("guest_rating", |status| ratio(rating_from_metric(status.guest_rating_metric, status.guest_tile_count)))?;
    add("hungry_guest_count", |status| status.num_hungry_guests.into())?;
    add("thirsty_guest_count", |status| status.num_thirst_guests.into())?;
    add("tired_guest_count", |status| status.num_tired_guests.into())?;
    add("bathroom_guest_count", |status| status.num_guests_restroom_need.into())?;
    add("max_guests", |status| status.max_guests.into())?;
    add("admission_price", |status| status.admission_price.into())?;

    // Counted as the zoo status panel counts them, rather than as of the last rating check.
    for (name, class) in [("animal_count", "animal"), ("guest_count", "guest")] {
        table.raw_set(
            name,
            lua.create_function(move |_, ()| {
                zoo_status()?;
                Ok(entities_of(&[class]).len())
            })?,
        )?;
    }
    table.raw_set(
        "species_count",
        lua.create_function(|_, ()| {
            zoo_status()?;
            Ok(globals().zthabitatmgr().get_num_species())
        })?,
    )?;
    actions::add_status_writers(lua, &table, zoo_status, owner)?;
    table.set_readonly(true);
    Ok(table)
}

fn cash_table(lua: &Lua, mod_id: &str) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    table.raw_set(
        "balance",
        lua.create_function(|_, ()| {
            zoo_status()?;
            Ok(f64::from(globals().ztgamemgr().cash()))
        })?,
    )?;
    actions::add_cash_writers(lua, &table, mod_id)?;
    table.set_readonly(true);
    Ok(table)
}

/// Adds the lookups and the zoo's state to the API table of `lua`, for the mod `mod_id` or the console.
pub(super) fn register(lua: &Lua, api: &Table, mod_id: &str, console: bool) -> mlua::Result<()> {
    for (name, classes) in [
        ("animals", &["animal"] as &'static [&'static str]),
        ("guests", &["guest"]),
        ("staff", &["keeper", "maintenance_worker", "tour_guide"]),
        ("buildings", &["building"]),
    ] {
        api.raw_set(name, lua.create_function(move |_, ()| Ok(entities_of(classes)))?)?;
    }
    api.raw_set(
        "entities",
        lua.create_function(|_, class: Option<String>| Ok(optional_class(class)?.map_or_else(|| entities_of(&[]), |class| entities_of(&[class]))))?,
    )?;
    api.raw_set("exhibits", lua.create_function(|_, ()| Ok(super::exhibits::all()))?)?;
    api.raw_set("entity", lua.create_function(|_, id: u32| Ok(handles::entity_by_id(id)))?)?;
    api.raw_set("entity_at", lua.create_function(|_, tile: Table| Ok(entities_at(tile.get("x")?, tile.get("y")?)))?)?;
    api.raw_set("is_selected", lua.create_function(|_, ()| Ok(handles::visible_handle(crate::bfuimgr::selected_entity())))?)?;
    api.raw_set("types", lua.create_function(|_, class: Option<String>| Ok(handles::types_of(optional_class(class)?).collect::<Vec<EntityType>>()))?)?;
    api.raw_set(
        "find_type",
        lua.create_function(|_, (class, type_name, subtype_name): (String, String, Option<String>)| {
            Ok(handles::find_type(class_named(&class)?, &type_name, subtype_name.as_deref()))
        })?,
    )?;
    api.raw_set(
        "date",
        lua.create_function(|lua, ()| {
            zoo_status()?;
            date_table(lua, globals().ztgamemgr().calendar_date())
        })?,
    )?;
    api.raw_set("is_paused", lua.create_function(|_, ()| Ok(get_from_memory::<u8>(get_module_base("zoo.exe") as u32 + APP_SIM_HELD_RVA) != 0))?)?;
    api.raw_set("cash", cash_table(lua, mod_id)?)?;
    api.raw_set("status", status_table(lua, if console { saved::CONSOLE } else { mod_id })?)?;
    actions::register(lua, api)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_become_ratios_that_stay_in_range() {
        for (points, expected) in [(0, 0.0), (50, 0.5), (100, 1.0), (-20, 0.0), (130, 1.0)] {
            assert_eq!(ratio(points), expected, "{points}");
        }
        // The animal and guest ratings from the game's averages of -100 to 100.
        for (metric, expected) in [(-100, 0.0), (0, 0.5), (100, 1.0)] {
            assert_eq!(ratio(rating_from_metric(metric, 1)), expected, "{metric}");
        }
        assert_eq!(ratio(rating_from_metric(100, 0)), 0.0, "an empty zoo has no rating");
    }

    #[test]
    fn only_the_api_s_classes_are_accepted() {
        assert_eq!(class_named("tank_wall").unwrap(), "tank_wall");
        assert!(class_named("ambient").is_err());
        assert_eq!(optional_class(None).unwrap(), None);
    }
}
