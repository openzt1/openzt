//! `zoo.saved`: one table of state per mod, kept in the save's trailer, with what else a mod's saved data is: the cap it
//! set on the number of guests.
//!
//! The data is held here as bytes, which are what is saved for a mod whose script isn't running. A running mod's table is
//! filled from them before the first script runs after a load or new game, and read back into them when the zoo is saved.
//! Neither runs any Lua: the table is reached only by raw access.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

use mlua::{IntoLua, Lua, Table, Value};
use tracing::{error, warn};

use super::exhibits::{self, Exhibit, Tank};
use super::handles::{self, Entity, EntityType};
use crate::globals::globals;
use crate::resource_manager::openzt_mods::loading::get_mod_ids;
use crate::resource_manager::openzt_mods::ztd_registry::is_mod_archive_disabled;
use crate::util::ref_from_memory;
use crate::zoostatus::ZooStatus;

/// The bytes one mod's table may take in a save.
const LIMIT: usize = 256 * 1024;
const GAME_MGR_ZOO_STATUS: u32 = 0x10;
/// Tables one inside another.
const MAX_DEPTH: usize = 32;
/// Problems with one table that are each logged.
const MAX_PROBLEMS: usize = 8;
/// The console's data is kept under a name no mod can have.
pub(super) const CONSOLE: &str = "";
/// The registry entry holding a state's table.
const TABLE: &str = "openzt.saved";

/// What a save keeps of the mods' state.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct SavedState {
    pub mods: BTreeMap<String, ModData>,
    /// A tile of each exhibit the data holds a handle to, by identity. The game finds its own exhibit records so.
    pub exhibits: BTreeMap<u32, [i32; 2]>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ModData {
    pub version: String,
    /// The encoded table, empty for none.
    pub data: Vec<u8>,
    /// The most guests the mod set, if it was the last to.
    pub max_guests: Option<i32>,
}

struct Store {
    mods: BTreeMap<String, ModData>,
    /// Changes when `mods` is replaced, by a load or a new game.
    generation: u64,
    /// The mods of the loaded zoo's data that aren't installed, until the player has been told.
    missing: Vec<String>,
}

impl Store {
    fn replace(&mut self, mods: BTreeMap<String, ModData>) {
        self.mods = mods;
        self.generation += 1;
        self.missing.clear();
    }
}

static STORE: Mutex<Store> = Mutex::new(Store { mods: BTreeMap::new(), generation: 0, missing: Vec::new() });
/// The version of each mod found at startup, disabled ones included.
static INSTALLED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// What a state with a table knows of it.
struct Saved {
    /// The defaults, encoded.
    defaults: Vec<u8>,
    /// The store's generation the table holds.
    filled: Option<u64>,
    /// The generation it could not be filled with.
    failed: Option<u64>,
}

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap()
}

pub(crate) fn add_installed(mod_id: &str, version: &str) {
    INSTALLED.lock().unwrap().insert(mod_id.to_string(), version.to_string());
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn forget_installed(mod_id: &str) {
    INSTALLED.lock().unwrap().remove(mod_id);
}

/// The string at `key` of `mod_id`'s data, without reading a running mod's table again.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn text_in(mod_id: &str, key: &str) -> Option<String> {
    let data = store().mods.get(mod_id)?.data.clone();
    entries(&data).into_iter().find_map(|(found, value)| match (found, value) {
        (Item::Text(found), Item::Text(value)) if found == key.as_bytes() => Some(String::from_utf8_lossy(&value).into_owned()),
        _ => None,
    })
}

fn is_installed(mod_id: &str) -> bool {
    mod_id == CONSOLE || INSTALLED.lock().unwrap().contains_key(mod_id) || get_mod_ids().iter().any(|loaded| loaded == mod_id)
}

/// The version of each OpenZT mod whose content and scripts are loaded, by its ID.
pub(crate) fn enabled_mods() -> BTreeMap<String, String> {
    let installed = INSTALLED.lock().unwrap().clone();
    get_mod_ids()
        .into_iter()
        .filter(|mod_id| !is_mod_archive_disabled(mod_id))
        .map(|mod_id| {
            let version = installed.get(&mod_id).cloned().unwrap_or_default();
            (mod_id, version)
        })
        .collect()
}

/// Records that `mod_id` has set the most guests, which the zoo is saved with from here on.
pub(super) fn set_max_guests(mod_id: &str, max_guests: i32) {
    let mut store = store();
    store.mods.retain(|_, data| {
        data.max_guests = None;
        !data.data.is_empty()
    });
    store.mods.entry(mod_id.to_string()).or_default().max_guests = Some(max_guests);
}

/// The cap to apply: that of the console, or of a mod which is enabled.
fn max_guests_to_apply() -> Option<i32> {
    let enabled = enabled_mods();
    let store = store();
    let mut caps = store.mods.iter().filter(|(mod_id, _)| *mod_id == CONSOLE || enabled.contains_key(*mod_id));
    caps.find_map(|(_, data)| data.max_guests)
}

/// Puts the saved cap on the number of guests in place of the one the game set the zoo up with.
pub(crate) fn apply_max_guests() {
    let game = globals().ztgamemgr_ptr() as u32;
    if let Some(max_guests) = max_guests_to_apply()
        && game != 0
    {
        // SAFETY: the game manager embeds its `ZooStatus`.
        unsafe { ref_from_memory::<ZooStatus>((game + GAME_MGR_ZOO_STATUS) as *const u32) }.set_max_guests(max_guests);
    }
}

fn name_of(mod_id: &str) -> &str {
    if mod_id == CONSOLE { "console" } else { mod_id }
}

/// Adds `saved` to the API table of `lua`.
pub(super) fn register(lua: &Lua, api: &Table, mod_id: &str, console: bool) -> mlua::Result<()> {
    let mod_id = if console { CONSOLE } else { mod_id }.to_string();
    api.raw_set("saved", lua.create_function(move |lua, defaults: Table| saved(lua, &mod_id, &defaults))?)
}

/// The state's one table, made on the first call. Later calls add the defaults it has none of yet.
fn saved(lua: &Lua, mod_id: &str, defaults: &Table) -> mlua::Result<Table> {
    let (defaults, problems) = encode(defaults).ok_or_else(|| mlua::Error::runtime(format!("the defaults take more than {LIMIT} bytes")))?;
    if let Some(problem) = problems.first() {
        return Err(mlua::Error::runtime(format!("cannot be saved: {problem}")));
    }
    let known = lua.app_data_ref::<Saved>().map(|saved| saved.defaults.clone());
    let Some(known) = known else {
        let table = lua.create_table()?;
        lua.set_named_registry_value(TABLE, &table)?;
        lua.set_app_data(Saved { defaults, filled: None, failed: None });
        refresh(lua, mod_id);
        return Ok(table);
    };
    refresh(lua, mod_id);
    let table: Table = lua.named_registry_value(TABLE)?;
    let (mut known, added) = (entries(&known), entries(&defaults));
    for (key, value) in added {
        if known.iter().any(|(known, _)| *known == key) {
            continue;
        }
        let lua_key = to_lua(lua, &key)?;
        if table.raw_get::<Value>(&lua_key)?.is_nil() {
            table.raw_set(lua_key, to_lua(lua, &value)?)?;
        }
        known.push((key, value));
    }
    if let Some(mut saved) = lua.app_data_mut::<Saved>() {
        saved.defaults = encode_items(&known);
    }
    Ok(table)
}

/// Fills the state's table again if the zoo has been replaced since it was filled. One which can't be filled is not tried
/// again for that zoo, and is not read back when it is saved.
pub(super) fn refresh(lua: &Lua, mod_id: &str) {
    let generation = store().generation;
    let defaults = match lua.app_data_ref::<Saved>() {
        Some(saved) if saved.filled != Some(generation) && saved.failed != Some(generation) => saved.defaults.clone(),
        _ => return,
    };
    let result = without_memory_limit(lua, || fill(lua, mod_id, &defaults));
    if let Err(e) = &result {
        error!("mod `{}`: its saved table could not be filled, so saving keeps what the zoo had: {e}", name_of(mod_id));
    }
    if let Some(mut saved) = lua.app_data_mut::<Saved>() {
        match result {
            Ok(()) => saved.filled = Some(generation),
            Err(_) => saved.failed = Some(generation),
        }
    }
}

fn without_memory_limit<T>(lua: &Lua, run: impl FnOnce() -> mlua::Result<T>) -> mlua::Result<T> {
    let limit = lua.set_memory_limit(0)?;
    let result = run();
    lua.set_memory_limit(limit)?;
    result
}

/// The table holds the defaults, and over them what the zoo saved, key by key.
fn fill(lua: &Lua, mod_id: &str, defaults: &[u8]) -> mlua::Result<()> {
    let table: Table = lua.named_registry_value(TABLE)?;
    // Before any table it holds is given new contents.
    if table.is_readonly() {
        return Err(mlua::Error::runtime("it is frozen"));
    }
    let data = store().mods.get(mod_id).map(|saved| saved.data.clone());
    let data = data.filter(|data| !data.is_empty()).map(|data| entries(&data)).unwrap_or_default();
    let mut filled = HashSet::from([table.to_pointer()]);
    replace_contents(lua, &table, Some(&table), &overlay(entries(defaults), data), &mut filled)
}

/// `saved` over `defaults`, key by key. Where both have a table, the tables the default one holds are there too, so that a
/// script which holds one of the defaults' tables holds it in every zoo.
fn overlay(defaults: Vec<(Item, Item)>, saved: Vec<(Item, Item)>) -> Vec<(Item, Item)> {
    let mut contents = saved;
    for (key, default) in defaults {
        match contents.iter_mut().find(|(found, _)| *found == key) {
            Some((_, value)) => add_tables(value, default),
            None => contents.push((key, default)),
        }
    }
    contents
}

fn add_tables(value: &mut Item, default: Item) {
    let (Item::Table(entries), Item::Table(defaults)) = (value, default) else {
        return;
    };
    for (key, default) in defaults.into_iter().filter(|(_, default)| matches!(default, Item::Table(_))) {
        match entries.iter_mut().find(|(found, _)| *found == key) {
            Some((_, value)) => add_tables(value, default),
            None => entries.push((key, default)),
        }
    }
}

/// Gives `table` the entries `contents`. `held` is the table a script may have taken from the same place, and the tables
/// in it are kept where `contents` has one under the same key. `filled` are those already given contents.
fn replace_contents(lua: &Lua, table: &Table, held: Option<&Table>, contents: &[(Item, Item)], filled: &mut HashSet<*const c_void>) -> mlua::Result<()> {
    let mut values = Vec::with_capacity(contents.len());
    for (key, value) in contents {
        let key = to_lua(lua, key)?;
        let value = match value {
            Item::Table(contents) => {
                let held = match held.map(|held| held.raw_get::<Value>(&key)).transpose()? {
                    Some(Value::Table(held)) if !filled.contains(&held.to_pointer()) => Some(held),
                    _ => None,
                };
                let table = match &held {
                    Some(held) if !held.is_readonly() && held.metatable().is_none() => held.clone(),
                    _ => lua.create_table()?,
                };
                filled.insert(table.to_pointer());
                filled.extend(held.as_ref().map(Table::to_pointer));
                replace_contents(lua, &table, held.as_ref(), contents, filled)?;
                Value::Table(table)
            }
            value => to_lua(lua, value)?,
        };
        values.push((key, value));
    }
    table.clear()?;
    values.into_iter().try_for_each(|(key, value)| table.raw_set(key, value))
}

/// Reads the state's table into the store, which keeps what it had if the table is too big or predates the zoo.
pub(super) fn capture(lua: &Lua, mod_id: &str) {
    let generation = store().generation;
    if !lua.app_data_ref::<Saved>().is_some_and(|saved| saved.filled == Some(generation)) {
        return;
    }
    let name = name_of(mod_id);
    let encoded = without_memory_limit(lua, || Ok(encode(&lua.named_registry_value::<Table>(TABLE)?)));
    match encoded {
        Ok(Some((data, problems))) => {
            for problem in problems {
                error!("mod `{name}`: not saved: {problem}");
            }
            let mut store = store();
            if !entries(&data).is_empty() {
                store.mods.entry(mod_id.to_string()).or_default().data = data;
            } else if let Some(kept) = store.mods.get_mut(mod_id) {
                kept.data = Vec::new();
                if kept.max_guests.is_none() {
                    store.mods.remove(mod_id);
                }
            }
        }
        Ok(None) => error!("mod `{name}`: its saved table takes more than {LIMIT} bytes, so the zoo keeps what it had"),
        Err(e) => error!("mod `{name}`: its saved table could not be read, so the zoo keeps what it had: {e}"),
    }
}

/// What the save being written keeps: the data of installed mods, running or not.
pub(crate) fn to_save() -> SavedState {
    super::mod_scripts::capture_saved();
    super::capture_console_saved();
    let mut state = SavedState::default();
    let mods = store().mods.clone();
    for (mod_id, mut data) in mods {
        if !is_installed(&mod_id) {
            continue;
        }
        if let Some(version) = INSTALLED.lock().unwrap().get(&mod_id) {
            data.version.clone_from(version);
        }
        state.mods.insert(mod_id, data);
    }
    for identity in exhibits_named(state.mods.values()) {
        if let Some(position) = exhibits::position_of(identity) {
            state.exhibits.insert(identity, position);
        }
    }
    state
}

/// The zoo just loaded holds `state`.
pub(crate) fn loaded(state: SavedState) {
    exhibits::restore(&state.exhibits, exhibits_named(state.mods.values()).last().copied().unwrap_or(0));
    let missing: Vec<String> = state
        .mods
        .iter()
        .filter(|(mod_id, _)| !is_installed(mod_id))
        .map(|(mod_id, data)| format!("{mod_id} {}", data.version).trim_end().to_string())
        .collect();
    let mut store = store();
    store.replace(state.mods);
    if !missing.is_empty() {
        warn!("The zoo has saved data of mods that aren't installed, which saving it will discard: {}", missing.join(", "));
        store.missing = missing;
    }
}

/// The zoo is gone, and its data with it.
pub(crate) fn reset() {
    store().replace(BTreeMap::new());
}

/// Tells the player once, after a load, of data that saving will discard.
pub(super) fn show_warning() {
    let missing = std::mem::take(&mut store().missing);
    if !missing.is_empty() {
        crate::missing_content::show_listing("This zoo has saved data of mods that aren't installed: ", &missing, ". Saving the zoo will discard it.");
    }
}

/// The identities of the exhibits the data holds handles to.
fn exhibits_named<'a>(mods: impl Iterator<Item = &'a ModData>) -> BTreeSet<u32> {
    fn visit(item: &Item, found: &mut BTreeSet<u32>) {
        match item {
            Item::Exhibit { identity, stale: false } | Item::Tank { identity, stale: false } => {
                found.insert(*identity);
            }
            Item::Table(entries) => entries.iter().for_each(|(_, value)| visit(value, found)),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    for data in mods.filter(|data| !data.data.is_empty()) {
        match decode(&data.data) {
            Some(item) => visit(&item, &mut found),
            None => error!("Some mod's saved data can't be read"),
        }
    }
    found
}

/// A value as it is saved.
#[derive(Debug, Clone, PartialEq)]
enum Item {
    Bool(bool),
    Number(f64),
    Text(Vec<u8>),
    Buffer(Vec<u8>),
    Vector([f32; 3]),
    Table(Vec<(Item, Item)>),
    Entity { id: u32, stale: bool },
    Exhibit { identity: u32, stale: bool },
    Tank { identity: u32, stale: bool },
    Type { class: &'static str, type_name: String, subtype_name: String },
}

const BOOL: u8 = 0;
const NUMBER: u8 = 1;
const TEXT: u8 = 2;
const BUFFER: u8 = 3;
const VECTOR: u8 = 4;
const TABLE_TAG: u8 = 5;
const ENTITY: u8 = 6;
const EXHIBIT: u8 = 7;
const TANK: u8 = 8;
const TYPE: u8 = 9;

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, value: &[u8]) {
    put_u32(out, value.len() as u32);
    out.extend_from_slice(value);
}

fn put_handle(out: &mut Vec<u8>, tag: u8, id: u32, stale: bool) {
    out.push(tag);
    put_u32(out, id);
    out.push(u8::from(stale));
}

fn put(out: &mut Vec<u8>, item: &Item) {
    match item {
        Item::Bool(value) => out.extend([BOOL, u8::from(*value)]),
        Item::Number(value) => {
            out.push(NUMBER);
            out.extend_from_slice(&value.to_le_bytes());
        }
        Item::Text(bytes) => {
            out.push(TEXT);
            put_bytes(out, bytes);
        }
        Item::Buffer(bytes) => {
            out.push(BUFFER);
            put_bytes(out, bytes);
        }
        Item::Vector(parts) => {
            out.push(VECTOR);
            parts.iter().for_each(|part| out.extend_from_slice(&part.to_le_bytes()));
        }
        Item::Table(entries) => {
            out.push(TABLE_TAG);
            put_u32(out, entries.len() as u32);
            for (key, value) in entries {
                put(out, key);
                put(out, value);
            }
        }
        Item::Entity { id, stale } => put_handle(out, ENTITY, *id, *stale),
        Item::Exhibit { identity, stale } => put_handle(out, EXHIBIT, *identity, *stale),
        Item::Tank { identity, stale } => put_handle(out, TANK, *identity, *stale),
        Item::Type { class, type_name, subtype_name } => {
            out.push(TYPE);
            put_bytes(out, class.as_bytes());
            put_bytes(out, type_name.as_bytes());
            put_bytes(out, subtype_name.as_bytes());
        }
    }
}

fn encode_items(entries: &[(Item, Item)]) -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, &Item::Table(entries.to_vec()));
    out
}

/// Why a value isn't written.
enum Refused {
    Value(String),
    TooBig,
}

impl From<mlua::Error> for Refused {
    fn from(e: mlua::Error) -> Self {
        Refused::Value(e.to_string())
    }
}

#[derive(Default)]
struct Encoder {
    out: Vec<u8>,
    /// The tables holding the value being written.
    open: Vec<*const c_void>,
    path: String,
    problems: Vec<String>,
}

/// The table, with what of it can't be saved left out and described. `None` if it takes more than [`LIMIT`] bytes.
fn encode(table: &Table) -> Option<(Vec<u8>, Vec<String>)> {
    let mut encoder = Encoder { path: "saved".to_string(), ..Encoder::default() };
    match encoder.table(table) {
        Ok(()) => Some((encoder.out, encoder.problems)),
        Err(_) => None,
    }
}

fn path_part(key: &Value) -> String {
    match key {
        Value::String(name) => {
            let name = name.to_string_lossy();
            let is_name = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if is_name { format!(".{name}") } else { format!("[{name:?}]") }
        }
        Value::Integer(key) => format!("[{key}]"),
        Value::Number(key) => format!("[{key}]"),
        Value::Boolean(key) => format!("[{key}]"),
        other => format!("[{}]", other.type_name()),
    }
}

impl Encoder {
    fn table(&mut self, table: &Table) -> Result<(), Refused> {
        self.out.push(TABLE_TAG);
        let count_at = self.out.len();
        put_u32(&mut self.out, 0);
        self.open.push(table.to_pointer());
        let mut count: u32 = 0;
        let result = table.pairs::<Value, Value>().try_for_each(|pair| {
            let (key, value) = pair?;
            let (mark, path) = (self.out.len(), self.path.len());
            self.path.push_str(&path_part(&key));
            match self.key(&key).and_then(|()| self.value(&value)) {
                Ok(()) => count += 1,
                Err(Refused::Value(why)) => {
                    self.out.truncate(mark);
                    if self.problems.len() < MAX_PROBLEMS {
                        self.problems.push(format!("{}: {why}", self.path));
                    }
                }
                Err(Refused::TooBig) => return Err(Refused::TooBig),
            }
            self.path.truncate(path);
            Ok(())
        });
        self.open.pop();
        self.out[count_at..count_at + 4].copy_from_slice(&count.to_le_bytes());
        result
    }

    fn key(&mut self, key: &Value) -> Result<(), Refused> {
        match key {
            Value::Boolean(_) | Value::Integer(_) | Value::Number(_) | Value::String(_) => self.value(key),
            other => Err(Refused::Value(format!("a {} cannot be a key", other.type_name()))),
        }
    }

    fn value(&mut self, value: &Value) -> Result<(), Refused> {
        // Checked before a long value is copied.
        let fits = |length: usize| if length > LIMIT { Err(Refused::TooBig) } else { Ok(()) };
        let item = match value {
            Value::Boolean(value) => Item::Bool(*value),
            Value::Integer(value) => Item::Number(*value as f64),
            Value::Number(value) => Item::Number(*value),
            Value::String(value) => {
                let bytes = value.as_bytes();
                fits(bytes.len())?;
                Item::Text(bytes.to_vec())
            }
            Value::Buffer(value) => {
                fits(value.len())?;
                Item::Buffer(value.to_vec())
            }
            Value::Vector(value) => Item::Vector([value.x(), value.y(), value.z()]),
            Value::Table(table) => {
                return if table.metatable().is_some() {
                    Err(Refused::Value("a table with a metatable is not plain data".to_string()))
                } else if self.open.contains(&table.to_pointer()) {
                    Err(Refused::Value("a table that holds itself".to_string()))
                } else if self.open.len() >= MAX_DEPTH {
                    Err(Refused::Value(format!("more than {MAX_DEPTH} tables inside one another")))
                } else {
                    self.table(table)
                };
            }
            Value::UserData(value) => {
                if let Ok(entity) = value.borrow::<Entity>() {
                    Item::Entity { id: entity.id, stale: !entity.is_of_this_load() }
                } else if let Ok(exhibit) = value.borrow::<Exhibit>() {
                    Item::Exhibit { identity: exhibit.identity, stale: !exhibit.is_of_this_load() }
                } else if let Ok(tank) = value.borrow::<Tank>() {
                    Item::Tank { identity: tank.0.identity, stale: !tank.0.is_of_this_load() }
                } else if let Ok(entity_type) = value.borrow::<EntityType>() {
                    Item::Type { class: entity_type.class, type_name: entity_type.type_name.clone(), subtype_name: entity_type.subtype_name.clone() }
                } else {
                    return Err(Refused::Value("only handles to game objects can be saved, not a `Text` or other userdata".to_string()));
                }
            }
            other => return Err(Refused::Value(format!("a {} cannot be saved", other.type_name()))),
        };
        put(&mut self.out, &item);
        if self.out.len() > LIMIT {
            return Err(Refused::TooBig);
        }
        Ok(())
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = self.u32()?;
        self.take(length as usize)
    }

    fn handle(&mut self) -> Option<(u32, bool)> {
        Some((self.u32()?, self.u8()? != 0))
    }

    fn item(&mut self, depth: usize) -> Option<Item> {
        Some(match self.u8()? {
            BOOL => Item::Bool(self.u8()? != 0),
            NUMBER => Item::Number(f64::from_le_bytes(self.take(8)?.try_into().ok()?)),
            TEXT => Item::Text(self.bytes()?.to_vec()),
            BUFFER => Item::Buffer(self.bytes()?.to_vec()),
            VECTOR => {
                let mut parts = [0.0; 3];
                for part in &mut parts {
                    *part = f32::from_le_bytes(self.take(4)?.try_into().ok()?);
                }
                Item::Vector(parts)
            }
            TABLE_TAG if depth < MAX_DEPTH => {
                let mut entries = Vec::new();
                for _ in 0..self.u32()? {
                    entries.push((self.item(depth + 1)?, self.item(depth + 1)?));
                }
                Item::Table(entries)
            }
            ENTITY => self.handle().map(|(id, stale)| Item::Entity { id, stale })?,
            EXHIBIT => self.handle().map(|(identity, stale)| Item::Exhibit { identity, stale })?,
            TANK => self.handle().map(|(identity, stale)| Item::Tank { identity, stale })?,
            TYPE => {
                let class = self.bytes()?;
                let class = handles::CLASSES.into_iter().find(|known| known.as_bytes() == class)?;
                let type_name = String::from_utf8(self.bytes()?.to_vec()).ok()?;
                let subtype_name = String::from_utf8(self.bytes()?.to_vec()).ok()?;
                Item::Type { class, type_name, subtype_name }
            }
            _ => return None,
        })
    }
}

fn decode(bytes: &[u8]) -> Option<Item> {
    let mut reader = Reader(bytes);
    let item = reader.item(0)?;
    reader.0.is_empty().then_some(item)
}

/// The entries of an encoded table.
fn entries(encoded: &[u8]) -> Vec<(Item, Item)> {
    match decode(encoded) {
        Some(Item::Table(entries)) => entries,
        _ => {
            error!("Some mod's saved data can't be read");
            Vec::new()
        }
    }
}

fn to_lua(lua: &Lua, item: &Item) -> mlua::Result<Value> {
    Ok(match item {
        Item::Bool(value) => Value::Boolean(*value),
        Item::Number(value) => Value::Number(*value),
        Item::Text(bytes) => Value::String(lua.create_string(bytes)?),
        Item::Buffer(bytes) => Value::Buffer(lua.create_buffer(bytes)?),
        Item::Vector([x, y, z]) => Value::Vector(mlua::Vector::new(*x, *y, *z)),
        Item::Table(entries) => {
            let table = lua.create_table()?;
            for (key, value) in entries {
                table.raw_set(to_lua(lua, key)?, to_lua(lua, value)?)?;
            }
            Value::Table(table)
        }
        Item::Entity { id, stale } => if *stale { Entity::stale(*id) } else { Entity::new(*id) }.into_lua(lua)?,
        Item::Exhibit { identity, stale } => Exhibit::restored(*identity, *stale).into_lua(lua)?,
        Item::Tank { identity, stale } => Tank(Exhibit::restored(*identity, *stale)).into_lua(lua)?,
        // Found by its names when first used.
        Item::Type { class, type_name, subtype_name } => {
            EntityType { class, type_name: type_name.clone(), subtype_name: subtype_name.clone(), address: 0 }.into_lua(lua)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::limited_lua;

    fn table(lua: &Lua, code: &str) -> Table {
        lua.load(code).eval().unwrap()
    }

    #[test]
    fn plain_data_and_handles_come_back_as_they_were() {
        let lua = limited_lua();
        let source = table(&lua, "return { 1, 2.5, 'three', flag = false, nested = { list = { true } }, [false] = 0, b = buffer.fromstring('ab\\0c'), v = vector.create(1, 2, 3) }");
        source.raw_set("animal", Entity::new(7)).unwrap();
        source.raw_set("gone", Entity::stale(8)).unwrap();
        source.raw_set("exhibit", Exhibit::new(3)).unwrap();
        source.raw_set("tank", Tank(Exhibit::new(4))).unwrap();
        source.raw_set("type", EntityType { class: "animal", type_name: "lion".into(), subtype_name: "m".into(), address: 0 }).unwrap();
        let (data, problems) = encode(&source).unwrap();
        assert_eq!(problems, Vec::<String>::new());

        let copy = lua.create_table().unwrap();
        for (key, value) in entries(&data) {
            copy.raw_set(to_lua(&lua, &key).unwrap(), to_lua(&lua, &value).unwrap()).unwrap();
        }
        lua.globals().set("copy", &copy).unwrap();
        lua.load(
            "assert(copy[1] == 1 and copy[2] == 2.5 and copy[3] == 'three' and #copy == 3)
            assert(copy.flag == false and copy.nested.list[1] == true and copy[false] == 0)
            assert(buffer.tostring(copy.b) == 'ab\\0c' and copy.v == vector.create(1, 2, 3))
            assert(tostring(copy.animal) == 'entity 7' and copy.animal:exists() and not copy.gone:exists())
            assert(tostring(copy.exhibit) == 'exhibit 3' and tostring(copy.tank) == 'tank of exhibit 4')
            assert(copy.type:type_name() == 'lion' and copy.type:subtype_name() == 'm' and copy.type:class() == 'animal')",
        )
        .exec()
        .unwrap();
        let named = exhibits_named([ModData { data, ..ModData::default() }].iter());
        assert_eq!(named, BTreeSet::from([3, 4]));
    }

    #[test]
    fn what_cannot_be_saved_is_left_out_and_named() {
        let lua = limited_lua();
        let source = table(
            &lua,
            "local cycle = {} cycle.again = cycle
            local shared = { 1 }
            return { kept = 1, f = print, t = coroutine.create(print), nested = { cycle = cycle, ['odd key'] = { [{}] = 1 } },
                meta = setmetatable({}, {}), a = shared, b = shared }",
        );
        let (data, problems) = encode(&source).unwrap();
        let mut problems = problems;
        problems.sort();
        assert_eq!(
            problems,
            [
                "saved.f: a function cannot be saved",
                "saved.meta: a table with a metatable is not plain data",
                "saved.nested.cycle.again: a table that holds itself",
                "saved.nested[\"odd key\"][table]: a table cannot be a key",
                "saved.t: a thread cannot be saved",
            ]
        );
        let kept: Vec<Item> = entries(&data).into_iter().map(|(key, _)| key).collect();
        for name in ["kept", "nested", "a", "b"] {
            assert!(kept.contains(&Item::Text(name.into())), "{name} is missing from {kept:?}");
        }
        assert_eq!(kept.len(), 4);
    }

    #[test]
    fn a_table_too_big_or_too_deep_is_refused() {
        let lua = limited_lua();
        for code in [
            "return { string.rep('x', 300000) }",
            "local t = {} for i = 1, 40000 do t[i] = i end return t",
            // Small in memory, but 2^30 tables written out.
            "local t = { 1 } for i = 1, 30 do t = { t, t } end return t",
        ] {
            assert!(encode(&table(&lua, code)).is_none(), "{code}");
        }
        let deep = table(&lua, "local t = {} for i = 1, 40 do t = { t } end return t");
        let (data, problems) = encode(&deep).unwrap();
        assert!(problems.iter().any(|problem| problem.contains("inside one another")), "{problems:?}");
        assert!(decode(&data).is_some());
    }

    #[test]
    fn data_that_is_cut_short_or_unknown_is_not_read() {
        let lua = limited_lua();
        let (data, _) = encode(&table(&lua, "return { a = { 1, 'two' } }")).unwrap();
        for bytes in [&data[..data.len() - 1], &data[1..], &[99][..], &[TABLE_TAG, 0xff, 0xff, 0xff, 0xff][..]] {
            assert_eq!(decode(bytes), None, "{bytes:?}");
        }
    }

    // Uses the one store, so the steps of a zoo's life are all in one test.
    #[test]
    fn a_table_follows_the_zoo() {
        let lua = limited_lua();
        let mod_id = "test.saved";
        let api = lua.create_table().unwrap();
        register(&lua, &api, mod_id, false).unwrap();
        lua.globals().set("zoo", &api).unwrap();
        lua.load(
            "saved = zoo.saved({ visits = 0, seen = {} })
            assert(saved.visits == 0 and zoo.saved({ visits = 5, best = 1 }) == saved)
            assert(saved.visits == 0 and saved.best == 1)
            assert(not pcall(zoo.saved, { f = print }))
            saved.visits = 2 saved.seen.lion = true",
        )
        .exec()
        .unwrap();
        capture(&lua, mod_id);
        let written = data_in_store(mod_id).unwrap();

        // Another zoo, then the first again.
        reset();
        refresh(&lua, mod_id);
        lua.load("assert(saved.visits == 0 and saved.best == 1 and saved.seen.lion == nil)").exec().unwrap();
        store().replace(BTreeMap::from([(mod_id.to_string(), written.clone())]));
        // The table predates the load, so saving now keeps what was loaded.
        capture(&lua, mod_id);
        assert_eq!(data_in_store(mod_id), Some(written.clone()));
        refresh(&lua, mod_id);
        lua.load("assert(saved.visits == 2 and saved.seen.lion)").exec().unwrap();

        // Too big to save: the zoo keeps what it had.
        lua.load("saved.big = string.rep('x', 300000)").exec().unwrap();
        capture(&lua, mod_id);
        assert_eq!(data_in_store(mod_id), Some(written));

        lua.load("table.clear(saved)").exec().unwrap();
        capture(&lua, mod_id);
        assert_eq!(data_in_store(mod_id), None);

        // A cap on the guests is kept with or without a table, and by the last mod to set it.
        set_max_guests(mod_id, 40);
        capture(&lua, mod_id);
        assert_eq!(data_in_store(mod_id), Some(ModData { max_guests: Some(40), ..ModData::default() }));
        set_max_guests("test.other", 50);
        assert_eq!(data_in_store(mod_id), None);
        assert_eq!(data_in_store("test.other").and_then(|data| data.max_guests), Some(50));
        reset();
        assert_eq!(data_in_store("test.other"), None);

        a_held_table_follows_the_zoo();
        a_table_which_cannot_be_filled_is_not_saved();
    }

    fn state_with(mod_id: &str, code: &str) -> Lua {
        let lua = limited_lua();
        let api = lua.create_table().unwrap();
        register(&lua, &api, mod_id, false).unwrap();
        lua.globals().set("zoo", &api).unwrap();
        run(&lua, code);
        lua
    }

    fn run(lua: &Lua, code: &str) {
        lua.load(code).exec().unwrap();
    }

    fn load_zoo(lua: &Lua, mod_id: &str, data: &ModData) {
        store().replace(BTreeMap::from([(mod_id.to_string(), data.clone())]));
        refresh(lua, mod_id);
    }

    fn a_held_table_follows_the_zoo() {
        let mod_id = "test.held";
        let lua = state_with(
            mod_id,
            "saved = zoo.saved({ seen = {}, deep = { counts = { lions = 0 } }, frozen = { inner = {} } })
            seen, deep, counts, frozen, inner = saved.seen, saved.deep, saved.deep.counts, saved.frozen, saved.frozen.inner
            saved.seen.first = true
            saved.extra = { n = 1 }
            saved.plain = { 1 }
            extra = saved.extra",
        );
        capture(&lua, mod_id);
        let first = data_in_store(mod_id).unwrap();

        // A new game: the defaults' tables are the ones held, and others are gone.
        reset();
        refresh(&lua, mod_id);
        run(
            &lua,
            "assert(saved.seen == seen and saved.deep == deep and saved.deep.counts == counts and saved.frozen == frozen)
            assert(seen.first == nil and saved.extra == nil and saved.plain == nil)
            seen.new = true counts.lions = 4",
        );
        capture(&lua, mod_id);
        let second = data_in_store(mod_id).unwrap();

        // The first zoo again: a table it has where there is none now is a new one.
        load_zoo(&lua, mod_id, &first);
        run(
            &lua,
            "assert(saved.seen == seen and seen.first and seen.new == nil and counts.lions == 0)
            assert(saved.extra ~= extra and saved.extra.n == 1)
            extra = saved.extra",
        );
        load_zoo(&lua, mod_id, &second);
        run(&lua, "assert(seen.new and seen.first == nil and counts.lions == 4 and saved.extra == nil)");
        load_zoo(&lua, mod_id, &first);
        run(&lua, "extra = saved.extra");
        load_zoo(&lua, mod_id, &first);
        run(&lua, "assert(saved.extra == extra)");

        // A held table is saved.
        run(&lua, "seen.later = true");
        capture(&lua, mod_id);
        load_zoo(&lua, mod_id, &data_in_store(mod_id).unwrap());
        run(&lua, "assert(seen.later and seen.first)");

        // Frozen tables and ones with a metatable are replaced, and those they hold kept.
        run(&lua, "table.freeze(frozen) setmetatable(deep, {})");
        load_zoo(&lua, mod_id, &second);
        run(
            &lua,
            "assert(saved.frozen ~= frozen and saved.frozen.inner == inner and not table.isfrozen(saved.frozen))
            assert(saved.deep ~= deep and saved.deep.counts == counts and counts.lions == 4 and not getmetatable(saved.deep))",
        );

        // One under two keys keeps one of them.
        run(&lua, "saved.seen = { a = { n = 1 } } saved.other = { a = { n = 2 } }");
        capture(&lua, mod_id);
        let apart = data_in_store(mod_id).unwrap();
        run(&lua, "shared = {} saved.seen = shared saved.other = shared");
        load_zoo(&lua, mod_id, &apart);
        run(
            &lua,
            "assert(saved.seen ~= saved.other and saved.seen.a ~= saved.other.a)
            assert(saved.seen == shared or saved.other == shared)
            assert(saved.seen.a.n == 1 and saved.other.a.n == 2)",
        );

        // A default's table is there when the zoo's data has the one around it and not it.
        run(&lua, "counts = saved.deep.counts saved.deep.counts = nil");
        capture(&lua, mod_id);
        load_zoo(&lua, mod_id, &data_in_store(mod_id).unwrap());
        run(&lua, "assert(saved.deep.counts ~= nil and saved.deep.counts.lions == 0)");
        reset();
    }

    fn a_table_which_cannot_be_filled_is_not_saved() {
        let mod_id = "test.stuck";
        let lua = state_with(mod_id, "saved = zoo.saved({ seen = {} }) seen = saved.seen saved.zoo = 1");
        capture(&lua, mod_id);
        let first = data_in_store(mod_id).unwrap();
        run(&lua, "saved.zoo = 2");
        capture(&lua, mod_id);
        let second = data_in_store(mod_id).unwrap();

        load_zoo(&lua, mod_id, &first);
        run(&lua, "table.freeze(saved)");
        load_zoo(&lua, mod_id, &second);
        // Nothing of it was changed, and saving keeps what the zoo had.
        run(&lua, "assert(saved.zoo == 1 and saved.seen == seen)");
        refresh(&lua, mod_id);
        capture(&lua, mod_id);
        assert_eq!(data_in_store(mod_id), Some(second));
        reset();
    }

    fn data_in_store(mod_id: &str) -> Option<ModData> {
        store().mods.get(mod_id).cloned()
    }
}
