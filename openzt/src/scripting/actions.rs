//! What a script does to the zoo itself: money, messages, new entities, awards and research. These take the same paths
//! as the scenario triggers and the player's tools.
//!
//! All of it runs on the game thread, and takes neither the mods' nor the console's state lock, which handlers already
//! run under.

use mlua::{Lua, Table, UserDataRef, Value};

use super::events::game_running;
use super::handles::{self, tile_argument, EntityType};
use super::{placement, saved, sources, text};
use crate::encoding_utils::decode_game_text;
use crate::globals::globals;
use crate::util::ref_from_memory;
use crate::vanilla_string::VanillaString;
use crate::ztresearch::ZTResearchMgr;
use crate::ztscenario::triggers;
use crate::zoostatus::ZooStatus;

/// The message queue's colours are general, good and urgent, by the priority modulo 3, and it drops a repeat of a recent
/// message below priority 3.
fn message_priority(name: Option<&str>) -> mlua::Result<i32> {
    match name {
        Some("low") => Ok(0),
        None | Some("normal") => Ok(3),
        Some("high") => Ok(5),
        Some(other) => Err(mlua::Error::runtime(format!("a priority is \"low\", \"normal\" or \"high\", not `{other}`"))),
    }
}

pub(super) fn require_game() -> mlua::Result<()> {
    // Unit tests have no game to read.
    if cfg!(test) || !game_running() {
        return Err(mlua::Error::runtime("no game is running"));
    }
    Ok(())
}

/// An amount of money as the game holds it.
fn money(amount: f64) -> mlua::Result<f32> {
    let held = amount as f32;
    if !held.is_finite() {
        return Err(mlua::Error::runtime(format!("{amount} is not an amount of money")));
    }
    Ok(held)
}

/// Adds the writers of `zoo.cash` to its table, for scripts of `mod_id`.
pub(super) fn add_cash_writers(lua: &Lua, cash: &Table, mod_id: &str) -> mlua::Result<()> {
    let setter = mod_id.to_string();
    cash.raw_set(
        "set_balance",
        lua.create_function(move |_, amount: f64| {
            let amount = money(amount)?;
            require_game()?;
            // SAFETY: a running game has a game manager, and this runs on the game thread.
            sources::changing_cash("script", Some(&setter), || unsafe { triggers::set_cash(amount) });
            Ok(())
        })?,
    )?;
    let adder = mod_id.to_string();
    cash.raw_set(
        "add",
        lua.create_function(move |_, amount: f64| {
            let amount = money(amount)?;
            require_game()?;
            // SAFETY: as above.
            sources::changing_cash("script", Some(&adder), || unsafe { triggers::add_cash(amount) });
            Ok(())
        })?,
    )?;
    cash.raw_set(
        "donate",
        lua.create_function(|_, amount: f64| {
            let amount = money(amount)?;
            if amount < 0.0 {
                return Err(mlua::Error::runtime(format!("a donation is not negative, as {amount} is")));
            }
            require_game()?;
            // SAFETY: as above.
            unsafe { triggers::donate(amount) };
            Ok(())
        })?,
    )
}

/// Adds the writers of `zoo.status` to its table. `status` is the running game's finances and ratings, and `owner` the
/// name the state's saved data is kept under.
pub(super) fn add_status_writers(lua: &Lua, table: &Table, status: fn() -> mlua::Result<&'static ZooStatus>, owner: &str) -> mlua::Result<()> {
    let owner = owner.to_string();
    table.raw_set(
        "set_max_guests",
        lua.create_function(move |_, value: i32| {
            if value < 0 {
                return Err(mlua::Error::runtime(format!("the most guests is not negative, as {value} is")));
            }
            status()?.set_max_guests(value);
            saved::set_max_guests(&owner, value);
            Ok(())
        })?,
    )?;
    table.raw_set(
        "set_admission_price",
        lua.create_function(move |_, price: f64| {
            let price = money(price)?;
            let status = status()?;
            status.set_adult_admission_price(price);
            status.show_prices();
            Ok(())
        })?,
    )
}

fn message(lua: &Lua, (text, options): (Value, Option<Table>)) -> mlua::Result<()> {
    let bytes = text::shown(lua, &text)?;
    let priority: Option<String> = options.map(|options| options.get("priority")).transpose()?.flatten();
    let priority = message_priority(priority.as_deref())?;
    require_game()?;
    // SAFETY: a running game has its interface, and this runs on the game thread.
    unsafe { triggers::show_message(&VanillaString::from_bytes(&bytes), priority) };
    Ok(())
}

fn spawn(_: &Lua, (entity_type, tile): (UserDataRef<EntityType>, Table)) -> mlua::Result<Option<handles::Entity>> {
    let tile = tile_argument(&tile)?;
    require_game()?;
    // An item's address is that of its record, which is not an entity type: it is refused by its class.
    let entity = placement::spawn(entity_type.resolve()?, entity_type.class, tile)?;
    Ok(entity.and_then(handles::visible_handle))
}

fn grant_award(_: &Lua, award: i32) -> mlua::Result<()> {
    require_game()?;
    // SAFETY: the award manager is a global of the game, and this runs on the game thread.
    unsafe {
        if triggers::award_payload(award) == 0 {
            return Err(mlua::Error::runtime(format!("there is no award {award}")));
        }
        triggers::add_award(award);
    }
    Ok(())
}

/// Completes the first unfinished research program shown as `name`.
fn complete_research(_: &Lua, name: String) -> mlua::Result<()> {
    require_game()?;
    let manager = globals().ztresearchmgr_ptr();
    if manager.is_null() {
        return Err(mlua::Error::runtime("this game has no research"));
    }
    // SAFETY: a non-null research manager global points at the live manager.
    let manager = unsafe { ref_from_memory::<ZTResearchMgr>(manager as *const u32) };
    let mut known = false;
    for branch in manager.branches() {
        for program in branch.categories().flat_map(|category| category.programs()) {
            if decode_game_text(&program.cached_name.bytes()) != name {
                continue;
            }
            known = true;
            if !program.is_complete() {
                branch.complete(program);
                return Ok(());
            }
        }
    }
    match known {
        true => Ok(()),
        false => Err(mlua::Error::runtime(format!("no research program is named `{name}`"))),
    }
}

/// A number from `low` to `high` from `draw`, which gives numbers from 0 to `0x7fff`.
fn number_in(low: i64, high: i64, mut draw: impl FnMut() -> u32) -> mlua::Result<i64> {
    const DRAWS: i64 = 0x8000;
    let span = high.checked_sub(low).and_then(|span| span.checked_add(1)).filter(|&span| (1..=DRAWS * DRAWS).contains(&span));
    let Some(span) = span else {
        return Err(mlua::Error::runtime(format!("there is no random number from {low} to {high}: it takes at most {} values", DRAWS * DRAWS)));
    };
    let mut drawn = i64::from(draw());
    if span > DRAWS {
        drawn = drawn * DRAWS + i64::from(draw());
    }
    Ok(low + drawn % span)
}

/// Adds the zoo's actions to the API table of `lua`.
pub(super) fn register(lua: &Lua, api: &Table) -> mlua::Result<()> {
    api.raw_set("message", lua.create_function(message)?)?;
    api.raw_set("spawn", lua.create_function(spawn)?)?;
    api.raw_set("grant_award", lua.create_function(grant_award)?)?;
    api.raw_set("complete_research", lua.create_function(complete_research)?)?;
    api.raw_set("random", lua.create_function(|_, (low, high): (i64, i64)| number_in(low, high, crate::game_rand::rand))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priorities_are_the_game_s_general_and_urgent_ones() {
        assert_eq!(message_priority(Some("low")).unwrap(), 0);
        assert_eq!(message_priority(Some("normal")).unwrap(), 3);
        assert_eq!(message_priority(None).unwrap(), 3);
        assert_eq!(message_priority(Some("high")).unwrap(), 5);
        assert!(message_priority(Some("urgent")).is_err());
    }

    #[test]
    fn random_numbers_stay_in_their_range() {
        let drawing = |values: &'static [u32]| {
            let mut values = values.iter();
            move || *values.next().expect("another draw")
        };
        assert_eq!(number_in(1, 6, drawing(&[0])).unwrap(), 1);
        assert_eq!(number_in(1, 6, drawing(&[11])).unwrap(), 6);
        assert_eq!(number_in(-5, -5, drawing(&[0x7fff])).unwrap(), -5);
        // A range wider than one draw takes two.
        assert_eq!(number_in(0, 0x8000, drawing(&[1, 0])).unwrap(), 0x8000);
        assert_eq!(number_in(0, 0x3fff_ffff, drawing(&[0x7fff, 0x7fff])).unwrap(), 0x3fff_ffff);
        for (low, high) in [(2, 1), (0, 0x4000_0000), (i64::MIN, i64::MAX)] {
            assert!(number_in(low, high, drawing(&[])).is_err(), "{low} to {high}");
        }
    }

    #[test]
    fn money_is_finite() {
        assert_eq!(money(-12.5).unwrap(), -12.5);
        for amount in [f64::NAN, f64::INFINITY, 1e39] {
            assert!(money(amount).is_err(), "{amount}");
        }
    }
}
