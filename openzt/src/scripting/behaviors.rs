//! `zoo.behavior`: behaviour functions, called by name from a unit's behaviour data as `mod_id.name(..)`.
//!
//! The dispatcher (`ztaimgr::dispatch`) hands over every name the game does not know. The function runs there, inside
//! the unit's update, once a tick while the call is the unit's current one. Its result is told to the behaviour set as a
//! built-in's is: still running, move to the next call (the call's done flag), or discard the set (a zero result), which
//! is also what the game does with a name nothing knows.
//!
//! What a call keeps between ticks is dropped when the game reuses or destroys its call object ([`forget`]).
//!
//! A function runs inside the world's walk of its entities, which a removal would leave on freed memory, so the entities
//! it removes go once the walk is over ([`remove_deferred`]).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mlua::{AnyUserData, Function, Lua, Table, UserData, UserDataFields, UserDataMethods, Value};
use tracing::{error, info};

use super::format::{Output, MAX_OUTPUT_BYTES};
use super::handles::{self, class_of_entity, ENTITY_ID};
use super::limits::{is_memory_error, is_memory_full, Budget, MEMORY_LIMIT};
use super::sandbox::LogRoom;
use super::{mod_scripts, placement, saved, set_memory_limit};
use crate::encoding_utils::decode_game_text;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::object_bytes;

/// Vanilla parses a name into 128 bytes, an argument into 32 and the text between the parentheses into 128, each with
/// its NUL.
const MAX_NAME: usize = 127;
const MAX_ARGUMENT: usize = 31;
const MAX_ARGUMENT_TEXT: usize = 127;

/// `BFFunctionCall`'s argument vector and done flag.
const CALL_ARGS: u32 = 0x0c;
const CALL_DONE: u32 = 0x18;
const STRING_SIZE: u32 = 12;

/// The registry tables of a state: its functions by full name, and the running calls' data by call address.
const FUNCTIONS: &str = "openzt.behaviors";
const CALLS_DATA: &str = "openzt.calls";

struct Behavior {
    lua: Lua,
    /// The mod the state is of, as [`saved`] names it.
    owner: String,
    /// A failure has been logged.
    reported: bool,
}

/// A call which has run and not finished.
struct Running {
    name: Vec<u8>,
    /// The load it began in: a loaded game's call objects start afresh.
    load: u32,
}

static BEHAVIORS: Mutex<BTreeMap<Vec<u8>, Behavior>> = Mutex::new(BTreeMap::new());
static CALLS: Mutex<BTreeMap<u32, Running>> = Mutex::new(BTreeMap::new());
/// How many entries [`CALLS`] has, so that [`forget`] costs nothing where no mod has a behaviour function.
static CALL_COUNT: AtomicUsize = AtomicUsize::new(0);
/// The unit whose behaviour function is running, or 0.
static RUNNING_UNIT: AtomicU32 = AtomicU32::new(0);
/// The entities to remove once every unit has been updated, by ID.
static REMOVALS: Mutex<Vec<(u32, Removal)>> = Mutex::new(Vec::new());

/// How an entity whose removal is put off is to be removed.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Removal {
    /// `Entity:remove` and `Staff:fire`.
    Script,
    /// The name cheats which delete things.
    Cheat,
}

fn behaviors() -> MutexGuard<'static, BTreeMap<Vec<u8>, Behavior>> {
    BEHAVIORS.lock().unwrap()
}

fn calls() -> MutexGuard<'static, BTreeMap<u32, Running>> {
    CALLS.lock().unwrap()
}

fn removals() -> MutexGuard<'static, Vec<(u32, Removal)>> {
    REMOVALS.lock().unwrap()
}

/// Queues the removal of the entity at `entity` if a behaviour function is running. False when the caller is to remove it
/// now.
pub(crate) fn defer_removal(entity: u32, removal: Removal) -> bool {
    if RUNNING_UNIT.load(Ordering::Relaxed) == 0 {
        return false;
    }
    removals().push((get_from_memory(entity + ENTITY_ID), removal));
    true
}

/// Makes the removals put off, of the entities which are still there. Nothing may be walking the world's entities.
pub(crate) fn remove_deferred() {
    let queued = std::mem::take(&mut *removals());
    for (id, removal) in queued {
        let entity = handles::find_entity(id);
        if entity == 0 {
            continue;
        }
        match removal {
            Removal::Script => {
                if let Err(e) = placement::delete(entity) {
                    error!("A behaviour function's removal failed: {e}");
                }
            }
            Removal::Cheat => crate::ztcheat::delete_for_nothing(&[entity]),
        }
    }
}

/// The world the queued IDs belong to is gone.
pub(super) fn drop_removals() {
    removals().clear();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Running,
    Next,
    Abort,
}

impl Outcome {
    fn parse(value: &Value) -> Option<Self> {
        let Value::String(text) = value else {
            return None;
        };
        match &*text.as_bytes() {
            b"running" => Some(Outcome::Running),
            b"next" => Some(Outcome::Next),
            b"abort" => Some(Outcome::Abort),
            _ => None,
        }
    }
}

/// The second argument of a behaviour function.
pub(super) struct Call {
    first_tick: bool,
    data: Table,
    args: Vec<Vec<u8>>,
}

impl Call {
    fn argument(&self, index: i64) -> mlua::Result<&[u8]> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.args.get(index.checked_sub(1)?))
            .map(Vec::as_slice)
            .ok_or_else(|| mlua::Error::runtime(format!("the call has no argument {index}: it has {}", self.args.len())))
    }
}

impl UserData for Call {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("first_tick", |_, this| Ok(this.first_tick));
        fields.add_field_method_get("data", |_, this| Ok(this.data.clone()));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("number", |_, this, index: i64| {
            let text = String::from_utf8_lossy(this.argument(index)?).into_owned();
            text.parse::<f64>()
                .ok()
                .filter(|number| number.is_finite())
                .ok_or_else(|| mlua::Error::runtime(format!("argument {index} is `{text}`, not a number")))
        });
        methods.add_method("string", |_, this, index: i64| Ok(decode_game_text(this.argument(index)?)));
    }
}

#[cfg(test)]
pub(super) fn sample_call(lua: &Lua) -> Call {
    Call { first_tick: true, data: lua.create_table().unwrap(), args: Vec::new() }
}

/// The name behaviour data calls `name` of the mod `mod_id` by.
fn full_name(mod_id: &str, name: &str) -> mlua::Result<String> {
    if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        return Err(mlua::Error::runtime(format!("a behaviour's name is letters, digits and `_`, which `{name}` is not")));
    }
    if mod_id.contains(['(', ')', ',', '"']) {
        return Err(mlua::Error::runtime(format!("behaviour data cannot name the mod `{mod_id}`")));
    }
    let full = format!("{mod_id}.{name}");
    if full.len() > MAX_NAME {
        return Err(mlua::Error::runtime(format!("`{full}` is longer than the {MAX_NAME} bytes a behaviour's name has room for")));
    }
    Ok(full)
}

/// Whether the arguments are ones the game's parser holds.
fn check_arguments(args: &[Vec<u8>]) -> Result<(), String> {
    if let Some(long) = args.iter().find(|arg| arg.len() > MAX_ARGUMENT) {
        return Err(format!("its argument `{}` is longer than {MAX_ARGUMENT} bytes", decode_game_text(long)));
    }
    let text = args.iter().map(|arg| arg.len() + 1).sum::<usize>().saturating_sub(1);
    if text > MAX_ARGUMENT_TEXT {
        return Err(format!("its arguments take more than {MAX_ARGUMENT_TEXT} bytes"));
    }
    Ok(())
}

/// Adds `behavior` to the API table of `lua`.
pub(super) fn register(lua: &Lua, api: &Table, mod_id: &str, console: bool) -> mlua::Result<()> {
    let mod_id = mod_id.to_string();
    let owner = if console { saved::CONSOLE.to_string() } else { mod_id.clone() };
    api.raw_set("behavior", lua.create_function(move |lua, (name, function): (String, Function)| add(lua, &mod_id, &owner, &name, function))?)
}

fn add(lua: &Lua, mod_id: &str, owner: &str, name: &str, function: Function) -> mlua::Result<()> {
    let full = full_name(mod_id, name)?;
    let functions = match lua.named_registry_value::<Option<Table>>(FUNCTIONS)? {
        Some(functions) => functions,
        None => {
            let functions = lua.create_table()?;
            lua.set_named_registry_value(FUNCTIONS, &functions)?;
            lua.set_named_registry_value(CALLS_DATA, lua.create_table()?)?;
            functions
        }
    };
    functions.raw_set(full.as_str(), function)?;
    behaviors().insert(full.into_bytes(), Behavior { lua: lua.clone(), owner: owner.to_string(), reported: false });
    Ok(())
}

/// Drops what `owner` registered, for a state which is gone or is to run nothing more.
pub(super) fn forget_owner(owner: &str) {
    let mut removed = Vec::new();
    behaviors().retain(|name, behavior| {
        let keep = behavior.owner != owner;
        if !keep {
            removed.push(name.clone());
        }
        keep
    });
    let mut calls = calls();
    calls.retain(|_, running| !removed.contains(&running.name));
    CALL_COUNT.store(calls.len(), Ordering::Relaxed);
}

/// Drops what is kept for the call object at `call`, which the game is resetting or destroying.
pub(crate) fn forget(call: u32) {
    if CALL_COUNT.load(Ordering::Relaxed) == 0 {
        return;
    }
    let running = {
        let mut calls = calls();
        let running = calls.remove(&call);
        CALL_COUNT.store(calls.len(), Ordering::Relaxed);
        running
    };
    let Some(running) = running else {
        return;
    };
    let Some(lua) = behaviors().get(&running.name).map(|behavior| behavior.lua.clone()) else {
        return;
    };
    // Raw, so that no Lua runs inside the game's call.
    if let Ok(data) = lua.named_registry_value::<Table>(CALLS_DATA)
        && let Err(e) = data.raw_set(call, Value::Nil)
    {
        error!("A behaviour call's data could not be dropped: {e}");
    }
}

/// Refuses a change which would take the behaviour set from under the function running for `unit`.
pub(super) fn refuse_running(unit: u32) -> mlua::Result<()> {
    if unit != 0 && RUNNING_UNIT.load(Ordering::Relaxed) == unit {
        return Err(mlua::Error::runtime("a behaviour function cannot remove, move or send walking its own unit"));
    }
    Ok(())
}

fn call_arguments(call: u32) -> Vec<Vec<u8>> {
    let begin: u32 = get_from_memory(call + CALL_ARGS);
    let end: u32 = get_from_memory(call + CALL_ARGS + 4);
    (begin..end).step_by(STRING_SIZE as usize).map(object_bytes).collect()
}

/// Logs `message` for the behaviour `name`, the first time it fails.
fn report(name: &[u8], message: &str) {
    let mut behaviors = behaviors();
    let Some(behavior) = behaviors.get_mut(name).filter(|behavior| !behavior.reported) else {
        return;
    };
    behavior.reported = true;
    let mut capped = Output::new(MAX_OUTPUT_BYTES);
    capped.push(message);
    error!("behaviour `{}` failed: {}", decode_game_text(name), capped.finish());
}

/// Runs the behaviour function `name` for the call object at `call` of the unit at `unit`, and returns what the game's
/// `executeCall` returns for it: zero discards the behaviour set. `None` where no mod has the name.
pub(crate) fn run(name: &[u8], call: u32, unit: u32) -> Option<u8> {
    // The game's own names have no dot.
    if !name.contains(&b'.') {
        return None;
    }
    let (lua, owner) = behaviors().get(name).map(|behavior| (behavior.lua.clone(), behavior.owner.clone()))?;
    // Its state is in the middle of a script, which a change that script made has led here: the next tick will do.
    if lua.app_data_ref::<Budget>().is_some() {
        save_to_memory(call + CALL_DONE, 0u8);
        return Some(1);
    }

    let previous = RUNNING_UNIT.swap(unit, Ordering::Relaxed);
    let outcome = invoke(&lua, &owner, name, call, unit);
    RUNNING_UNIT.store(previous, Ordering::Relaxed);

    if outcome != Outcome::Running {
        forget(call);
    }
    save_to_memory(call + CALL_DONE, u8::from(outcome == Outcome::Next));
    Some(u8::from(outcome != Outcome::Abort))
}

/// The call's data table, and whether it is new.
fn call_data(lua: &Lua, name: &[u8], call: u32) -> mlua::Result<(bool, Table)> {
    let store: Table = lua.named_registry_value(CALLS_DATA)?;
    let load = handles::current_load();
    let mut calls = calls();
    if calls.get(&call).is_some_and(|running| running.load == load && running.name == name)
        && let Some(data) = store.raw_get::<Option<Table>>(call)?
    {
        return Ok((false, data));
    }
    let data = lua.create_table()?;
    store.raw_set(call, &data)?;
    calls.insert(call, Running { name: name.to_vec(), load });
    CALL_COUNT.store(calls.len(), Ordering::Relaxed);
    Ok((true, data))
}

fn invoke(lua: &Lua, owner: &str, name: &[u8], call: u32, unit: u32) -> Outcome {
    let args = call_arguments(call);
    if let Err(e) = check_arguments(&args) {
        report(name, &e);
        return Outcome::Abort;
    }
    if unit == 0 || class_of_entity(unit).is_none() {
        report(name, "it was called for something scripts do not see");
        return Outcome::Abort;
    }

    saved::refresh(lua, owner);
    // What the console's functions `print` has no reply to go in, so it is logged.
    let console = owner == saved::CONSOLE && lua.app_data_ref::<Output>().is_none();
    if console {
        lua.set_app_data(Output::new(MAX_OUTPUT_BYTES));
    }
    let time_budget = Duration::from_millis(super::TIME_BUDGET_MS.load(Ordering::Relaxed).into());
    lua.set_app_data(Budget::new(time_budget, Instant::now()));
    let result = call_function(lua, name, call, unit, args);
    let budget = lua.remove_app_data::<Budget>().expect("set above and only borrowed while the function runs");
    if console && let Some(output) = lua.remove_app_data::<Output>() {
        let output = output.finish();
        if !output.is_empty() {
            info!("mod `console`: {}", output.trim_end());
        }
    }

    set_memory_limit(lua, 0);
    let exceeded = if budget.is_exceeded() {
        Some(budget.error().to_string())
    } else if let Some(e) = result.as_ref().err().filter(|e| is_memory_error(e)) {
        Some(e.to_string())
    } else {
        match is_memory_full(lua) {
            Ok(false) => None,
            Ok(true) => Some("the script's data filled the memory limit".to_string()),
            Err(e) => Some(format!("garbage collection failed: {e}")),
        }
    };
    set_memory_limit(lua, MEMORY_LIMIT);

    if let Some(e) = exceeded {
        report(name, &e);
        if owner == saved::CONSOLE {
            behaviors().remove(name);
        } else {
            forget_owner(owner);
            mod_scripts::disable(owner, format!("its behaviour `{}`: {e}", decode_game_text(name)));
        }
        return Outcome::Abort;
    }
    match result {
        Ok(value) => Outcome::parse(&value).unwrap_or_else(|| {
            report(name, "it returned something other than \"running\", \"next\" or \"abort\"");
            Outcome::Abort
        }),
        Err(e) => {
            report(name, &e.to_string());
            Outcome::Abort
        }
    }
}

fn call_function(lua: &Lua, name: &[u8], call: u32, unit: u32, args: Vec<Vec<u8>>) -> mlua::Result<Value> {
    let functions: Table = lua.named_registry_value(FUNCTIONS)?;
    let function: Function = functions.raw_get(lua.create_string(name)?)?;
    let (first_tick, data) = call_data(lua, name, call)?;
    if first_tick {
        lua.set_app_data(LogRoom::default());
    }
    let argument: AnyUserData = lua.create_userdata(Call { first_tick, data, args })?;
    let result = function.call::<Value>((handles::handle_of(unit), &argument));
    // Frees its references now: a tick's worth of calls would pile up until the next collection.
    drop(argument.take::<Call>());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_mods_and_fits_the_parser() {
        assert_eq!(full_name("my.mod", "sulk_2").unwrap(), "my.mod.sulk_2");
        for name in ["", "a.b", "a b", "f(", "a,b", "é"] {
            assert!(full_name("mod", name).is_err(), "{name:?}");
        }
        assert!(full_name("a(b", "sulk").is_err());
        let longest = "n".repeat(MAX_NAME - "mod.".len());
        assert_eq!(full_name("mod", &longest).unwrap().len(), MAX_NAME);
        assert!(full_name("mod", &format!("{longest}n")).is_err());
    }

    #[test]
    fn arguments_fit_the_parser() {
        let args = |lengths: &[usize]| lengths.iter().map(|&length| vec![b'a'; length]).collect::<Vec<_>>();
        assert!(check_arguments(&[]).is_ok());
        assert!(check_arguments(&args(&[MAX_ARGUMENT, 0])).is_ok());
        assert!(check_arguments(&args(&[MAX_ARGUMENT + 1])).is_err());
        // Four of 31 and their commas are 127 bytes.
        assert!(check_arguments(&args(&[31, 31, 31, 31])).is_ok());
        assert!(check_arguments(&args(&[31, 31, 31, 31, 0])).is_err());
    }

    #[test]
    fn a_result_is_one_of_three_words() {
        let lua = Lua::new();
        let parse = |text: &str| Outcome::parse(&Value::String(lua.create_string(text).unwrap()));
        assert_eq!(parse("running"), Some(Outcome::Running));
        assert_eq!(parse("next"), Some(Outcome::Next));
        assert_eq!(parse("abort"), Some(Outcome::Abort));
        assert_eq!(parse("done"), None);
        assert_eq!(Outcome::parse(&Value::Boolean(true)), None);
    }
}
