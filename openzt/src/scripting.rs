mod actions;
pub(crate) mod behaviors;
#[cfg(any(test, feature = "reimplementation-tests"))]
pub(crate) mod definitions;
pub(crate) mod events;
pub(crate) mod exhibits;
mod format;
mod handles;
mod limits;
pub(crate) mod mod_scripts;
mod placement;
mod sandbox;
pub(crate) mod saved;
pub(crate) mod sources;
pub(crate) mod text;
pub(crate) mod type_writes;
mod units;
mod zoo;

use mlua::{IntoLuaMulti, Lua, MultiValue, VmState};
use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tracing::{error, info};

pub(crate) use self::format::MAX_OUTPUT_BYTES;
use self::format::{write_values, Output};
#[doc(hidden)]
pub use self::limits::CommandTimer;
use self::limits::{collect_garbage, is_memory_full, Budget, MEMORY_LIMIT};
use self::sandbox::LogRoom;
use crate::resource_manager::mod_config::DEFAULT_SCRIPT_TIME_BUDGET_MS;
use crate::resource_manager::openzt_mods::extensions;
use crate::resource_manager::openzt_mods::legacy_attributes::{self, LegacyEntityType};

/// What a command may return: one value, or nothing. Tuples, `MultiValue` and `Result` are left out, so a command
/// cannot report a failure beside its value.
pub trait CommandValue: IntoLuaMulti {}

impl CommandValue for () {}
impl CommandValue for bool {}
impl CommandValue for u32 {}
impl CommandValue for String {}

#[doc(hidden)]
pub fn command_result<T: CommandValue>(result: mlua::Result<T>) -> mlua::Result<T> {
    result
}

/// Macro to simplify registering Lua functions
///
/// The body returns `mlua::Result<T>` where `T` is a [`CommandValue`]. A command that fails returns `Err`, which
/// raises a Lua error that scripts can catch with `pcall`. An empty list is not a failure. A command is never
/// interrupted by the script's time budget.
///
/// # Usage
/// ```rust
/// use openztlib::lua_fn;
///
/// // No arguments
/// lua_fn!("my_func", "Does something", "my_func()", || {
///     Ok("result".to_string())
/// });
///
/// // Single argument
/// lua_fn!("my_func", "Does something", "my_func(arg)", |arg: String| {
///     Ok(format!("Got: {}", arg))
/// });
///
/// // Multiple arguments
/// lua_fn!("my_func", "Does something", "my_func(a, b)", |a: u32, b: String| {
///     Ok(format!("{}: {}", a, b))
/// });
///
/// // Optional argument
/// lua_fn!("my_func", "Does something", "my_func([opt])", |opt: Option<String>| {
///     Ok(opt.unwrap_or_else(|| "default".to_string()))
/// });
///
/// // A command that can fail
/// lua_fn!("my_func", "Does something", "my_func(name)", |name: String| {
///     std::env::var(&name).map_err(mlua::Error::runtime)
/// });
/// ```
#[macro_export]
macro_rules! lua_fn {
    // No arguments
    ($name:expr, $desc:expr, $sig:expr, || $body:block) => {
        $crate::scripting::add_lua_function(
            $name,
            $desc,
            $sig,
            |lua| lua.create_function(|lua, ()| -> ::mlua::Result<_> {
                let _timer = $crate::scripting::CommandTimer::start(lua);
                $crate::scripting::command_result($body)
            }).unwrap()
        ).unwrap()
    };

    // Single argument
    ($name:expr, $desc:expr, $sig:expr, |$arg:ident : $arg_ty:ty| $body:block) => {
        $crate::scripting::add_lua_function(
            $name,
            $desc,
            $sig,
            |lua| lua.create_function(|lua, $arg: $arg_ty| -> ::mlua::Result<_> {
                let _timer = $crate::scripting::CommandTimer::start(lua);
                $crate::scripting::command_result($body)
            }).unwrap()
        ).unwrap()
    };

    // Multiple arguments (2+)
    ($name:expr, $desc:expr, $sig:expr, |$($arg:ident : $arg_ty:ty),+ $(,)?| $body:block) => {
        $crate::scripting::add_lua_function(
            $name,
            $desc,
            $sig,
            |lua| lua.create_function(|lua, ($($arg),+): ($($arg_ty),+)| -> ::mlua::Result<_> {
                let _timer = $crate::scripting::CommandTimer::start(lua);
                $crate::scripting::command_result($body)
            }).unwrap()
        ).unwrap()
    };
}

static LUA_CONTEXT: LazyLock<Mutex<Lua>> = LazyLock::new(|| Mutex::new(new_lua()));

/// Slots of mlua's reference stack to allocate up front.
const REFERENCE_SLOTS: usize = 16 * 1024;

static TIME_BUDGET_MS: AtomicU32 = AtomicU32::new(DEFAULT_SCRIPT_TIME_BUDGET_MS);

/// Sets how long a chunk may run before it is aborted.
pub fn set_time_budget(milliseconds: u32) {
    TIME_BUDGET_MS.store(milliseconds, Ordering::Relaxed);
}

/// A state which holds a chunk to its [`Budget`] and to [`MEMORY_LIMIT`].
fn limited_lua() -> Lua {
    let lua = Lua::new();
    // mlua panics if it cannot grow its reference stack, which the memory limit can cause. The stack never shrinks, so
    // grow it while there is no limit.
    drop((0..REFERENCE_SLOTS).map(|_| lua.create_table()).collect::<Vec<_>>());
    lua.set_interrupt(|lua| match lua.app_data_mut::<Budget>() {
        Some(mut budget) => budget.check(Instant::now()),
        None => Ok(VmState::Continue),
    });
    set_memory_limit(&lua, MEMORY_LIMIT);
    lua
}

/// The console's state, whose `print` writes into the running chunk's [`Output`].
fn new_lua() -> Lua {
    let lua = limited_lua();
    let print = lua
        .create_function(|lua, args: MultiValue| {
            if let Some(mut output) = lua.app_data_mut::<Output>() {
                // The formatter has its own caps, and can need more references than were allocated.
                let limit = lua.set_memory_limit(0)?;
                write_values(&mut output, &args);
                output.push("\n");
                lua.set_memory_limit(limit)?;
            }
            Ok(())
        })
        .unwrap();
    lua.globals().set("print", print).unwrap();
    sandbox::register_api(&lua, "console", true).unwrap();
    lua
}

fn set_memory_limit(lua: &Lua, limit: usize) {
    lua.set_memory_limit(limit).expect("mlua owns this state, so it controls its allocator");
}

// Metadata for help(), by command name
static LUA_FUNCTION_METADATA: LazyLock<Mutex<BTreeMap<String, LuaFunctionMeta>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

struct LuaFunctionMeta {
    description: String,
    signature: String,
    create: fn(&Lua) -> mlua::Function,
}

/// Registers a Lua function with metadata for help(), replacing any of the same name
pub fn add_lua_function(name: &str, description: &str, signature: &str, func_closure: fn(&Lua) -> mlua::Function) -> Result<(), mlua::Error> {
    let meta = LuaFunctionMeta { description: description.to_string(), signature: signature.to_string(), create: func_closure };
    LUA_FUNCTION_METADATA.lock().unwrap().insert(name.to_string(), meta);

    // Register function in Lua global scope
    let lua = LUA_CONTEXT.lock().unwrap();
    let func = func_closure(&lua);
    let globals = lua.globals();
    globals.set(name, func)
}

/// Replaces the state with one holding only the registered commands.
fn reset_state(lua: &mut Lua) {
    behaviors::forget_owner(saved::CONSOLE);
    let fresh = new_lua();
    for (name, meta) in LUA_FUNCTION_METADATA.lock().unwrap().iter() {
        if let Err(e) = fresh.globals().set(name.as_str(), (meta.create)(&fresh)) {
            error!("Cannot register {name} again: {e}");
        }
    }
    *lua = fresh;
}

/// Drops what a test left in the console's state, such as its event handlers.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn reset_console() {
    reset_state(&mut LUA_CONTEXT.lock().unwrap());
}

/// For each type `zoo.types()` lists, in its order, the comma-separated names `get` answers.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn property_names_by_type() -> Vec<String> {
    handles::types_of(None)
        .map(|entity_type| {
            let mut names = Vec::new();
            if let Ok(mapped) = crate::bfentitytype::map_bfentitytype(entity_type.address) {
                mapped.field_names(&mut names);
            }
            names.join(",")
        })
        .collect()
}

/// Makes an entity of `entity_type` on the tile at `tile` as the build tool does when the player pays `cost`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn build_paying(entity_type: u32, class: &str, tile: [i32; 2], cost: f32) -> mlua::Result<Option<u32>> {
    placement::make_on(entity_type, class, tile, cost)
}

/// Puts the entity on the tile at `tile` whether or not it may stand there.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn force_onto(entity: u32, tile: [i32; 2]) -> mlua::Result<bool> {
    placement::force_onto(entity, tile)
}

/// The addresses of the entity types of the API's class `class`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn types_of_class(class: &'static str) -> Vec<u32> {
    handles::types_of(Some(class)).map(|entity_type| entity_type.address).collect()
}

/// The `help` text: every command in name order, the one named `search` alone, or those whose name or description
/// contains it.
fn help_text(search: Option<&str>) -> String {
    let metadata = LUA_FUNCTION_METADATA.lock().unwrap();
    let found: Vec<(&String, &LuaFunctionMeta)> = match search {
        Some(term) => match metadata.get_key_value(term) {
            Some(exact) => vec![exact],
            None => {
                let lower = term.to_lowercase();
                metadata.iter().filter(|(name, meta)| name.contains(term) || meta.description.to_lowercase().contains(&lower)).collect()
            }
        },
        None => metadata.iter().collect(),
    };

    if found.is_empty() {
        return match search {
            Some(term) => format!("No functions found matching '{}'", term),
            None => "No functions registered".to_string(),
        };
    }
    found.iter().map(|(name, meta)| format!("{} - {}\n  Usage: {}\n\n", name, meta.description, meta.signature)).collect()
}

/// Collects what a chunk left behind if it failed or filled the memory. Returns true if the script's data is still held
/// and fills the limit, in which case the state had to be replaced.
fn reclaim_memory(lua: &mut Lua, failed: bool) -> bool {
    // A failed chunk's garbage is collected even with room to spare.
    if failed && let Err(e) = collect_garbage(lua) {
        error!("Lua garbage collection failed: {e}");
    }
    let full = is_memory_full(lua).unwrap_or_else(|e| {
        error!("Lua garbage collection failed: {e}");
        true
    });
    if full {
        saved::capture(lua, saved::CONSOLE);
        reset_state(lua);
    }
    full
}

/// Reads the console's saved table for the zoo being saved, unless the console is running.
fn capture_console_saved() {
    if let Ok(lua) = LUA_CONTEXT.try_lock() {
        saved::capture(&lua, saved::CONSOLE);
    }
}

const STATE_RESET: &str = "The script's data filled the memory limit, so the Lua state was reset and its globals are gone.";

/// Runs a chunk and returns everything it `print`ed followed by all of its return values, tab-separated.
/// On failure the error follows whatever had been printed. The chunk is held to the configured time budget.
pub fn execute_lua(code: &str) -> Result<String, String> {
    execute_within(code, Duration::from_millis(TIME_BUDGET_MS.load(Ordering::Relaxed).into()))
}

pub(crate) fn execute_within(code: &str, time_budget: Duration) -> Result<String, String> {
    let mut lua = LUA_CONTEXT.lock().unwrap();
    lua.set_app_data(Output::new(MAX_OUTPUT_BYTES));
    // Otherwise a chunk's `log` has only the room event delivery left.
    lua.set_app_data(LogRoom::default());
    saved::refresh(&lua, saved::CONSOLE);
    lua.set_app_data(Budget::new(time_budget, Instant::now()));
    // Unnamed, errors give the position in this file that loaded the chunk.
    let result = lua.load(code).set_name("=script").eval::<MultiValue>();
    let budget = lua.remove_app_data::<Budget>().expect("set above and only borrowed while the chunk runs");
    let mut output = lua.remove_app_data::<Output>().expect("set above and only borrowed inside print");

    set_memory_limit(&lua, 0);
    // Consumes the returned values, so that they are garbage by the time memory is reclaimed.
    let returned = result.map(|values| {
        if !budget.is_exceeded() {
            write_values(&mut output, &values);
        }
    });
    // An abort that the chunk caught still fails it.
    let failure = if budget.is_exceeded() { Some(budget.error()) } else { returned.err() };
    let reset = reclaim_memory(&mut lua, failure.is_some());
    set_memory_limit(&lua, MEMORY_LIMIT);

    let truncated = output.is_truncated();
    let mut text = output.finish();
    if let Some(e) = &failure {
        if truncated {
            text.push('\n');
        }
        let mut error = Output::new(MAX_OUTPUT_BYTES);
        error.push("Lua error: ");
        error.push(&e.to_string());
        text.push_str(&error.finish());
    }
    if reset {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(STATE_RESET);
    }
    if failure.is_some() { Err(text) } else { Ok(text) }
}

/// Delivers `queue` to the mods and then the console, unless one of their states is running: then it stays queued.
fn deliver_queued(queue: &events::Queue, time_budget: Duration, tick_budget: Duration) {
    let Ok(mut lua) = LUA_CONTEXT.try_lock() else {
        return;
    };
    // What the console's handlers `print` has no reply to go in, so it is logged.
    lua.set_app_data(Output::new(MAX_OUTPUT_BYTES));
    saved::refresh(&lua, saved::CONSOLE);
    let failure = mod_scripts::deliver(queue, &lua, time_budget, tick_budget);
    let output = lua.remove_app_data::<Output>().expect("set above and only borrowed inside print").finish();
    if !output.is_empty() {
        info!("mod `console`: {}", output.trim_end());
        #[cfg(feature = "tui")]
        crate::tui_console::add_command_output(output);
    }
    if let Some(e) = failure {
        error!("The console's event handler was disabled: {e}");
        set_memory_limit(&lua, 0);
        if reclaim_memory(&mut lua, true) {
            error!("{STATE_RESET}");
        }
        set_memory_limit(&lua, MEMORY_LIMIT);
    }
}

fn parse_entity_type(name: &str) -> mlua::Result<LegacyEntityType> {
    name.parse().map_err(|e| mlua::Error::runtime(format!("Invalid entity type: {}", e)))
}

pub fn init() {
    info!("Initializing Lua scripting");

    lua_fn!("click_continue", "Clicks the continue button", "click_continue()", || {
        unsafe {
            // Through the detour, which checks the save for missing content.
            openzt_detour::generated::ztui::CLICK_CONTINUE.hooked()();
        }
        Ok(())
    });

    // Register the help() function
    lua_fn!(
        "help",
        "Lists available Lua functions or searches by keyword",
        "help([name_or_keyword])",
        |search: Option<String>| { Ok(help_text(search.as_deref())) }
    );

    // Register the get_legacy_attribute() function
    lua_fn!(
        "get_legacy_attribute",
        "Get a legacy entity attribute (name_id currently supported)",
        "get_legacy_attribute(entity_type, entity_name, [subtype], attribute)",
        |entity_type: String, entity_name: String, args: mlua::Variadic<String>| {
            // Parse variadic args: either (subtype, attribute) or just (attribute)
            let (subtype, attribute) = match args.as_slice() {
                [subtype, attribute] => (Some(subtype.as_str()), attribute.as_str()),
                [attribute] => (None, attribute.as_str()),
                _ => return Err(mlua::Error::runtime("get_legacy_attribute takes 3 or 4 arguments")),
            };

            legacy_attributes::get_legacy_attribute_with_subtype(parse_entity_type(&entity_type)?, &entity_name, subtype, attribute)
                .map_err(mlua::Error::runtime)
        }
    );

    // Register the list_legacy_entities() function
    lua_fn!(
        "list_legacy_entities",
        "List all legacy entities (optionally filtered by type)",
        "list_legacy_entities([entity_type])",
        |entity_type: Option<String>| {
            use crate::resource_manager::openzt_mods::legacy_attributes::LEGACY_ATTRIBUTES_MAP;

            let map = LEGACY_ATTRIBUTES_MAP.lock().unwrap();

            if let Some(type_str) = entity_type {
                // List specific type
                let entity_type = parse_entity_type(&type_str)?;

                if let Some(entities) = map.get(&entity_type) {
                    let mut result = format!("{} ({} entities):\n", type_str, entities.len());
                    let mut entity_names: Vec<_> = entities.keys().collect();
                    entity_names.sort();
                    for name in entity_names {
                        if let Some(attrs) = entities.get(name) {
                            let subtype_list = attrs.subtype_list();

                            // Check if all subtypes share the same name_id
                            let name_ids: Vec<_> = attrs.subtype_attributes.values().filter_map(|v| v.name_id).collect();
                            let all_same = name_ids.len() == 1 || name_ids.windows(2).all(|w| w[0] == w[1]);

                            // Build the display string
                            if subtype_list.is_empty() {
                                // No subtypes - show single name_id if available
                                if let Some(name_id) = attrs.get_name_id(None) {
                                    result.push_str(&format!("  {} -> name_id={}\n", name, name_id));
                                } else {
                                    result.push_str(&format!("  {} -> (no name_id)\n", name));
                                }
                            } else if !name_ids.is_empty() && all_same {
                                // Has subtypes and they all share the same name_id - show compact format
                                result.push_str(&format!("  {} -> [{}] name_id={}\n", name, subtype_list, name_ids[0]));
                            } else {
                                // Has subtypes with different name_ids - show each subtype
                                result.push_str(&format!("  {}:\n", name));
                                let mut subtype_name_ids: Vec<(String, Option<u32>)> = attrs
                                    .subtype_attributes
                                    .iter()
                                    .filter(|(k, _)| !k.is_empty())
                                    .map(|(k, v)| (k.clone(), v.name_id))
                                    .collect();
                                subtype_name_ids.sort();
                                for (subtype, name_id) in subtype_name_ids {
                                    if let Some(nid) = name_id {
                                        result.push_str(&format!("    [{}] name_id={}\n", subtype, nid));
                                    } else {
                                        result.push_str(&format!("    [{}] (no name_id)\n", subtype));
                                    }
                                }
                            }
                        }
                    }
                    Ok(result)
                } else {
                    Ok(format!("No entities found for type '{}'", type_str))
                }
            } else {
                // List ALL entities with their attributes (for debugging)
                let mut result = String::from("All legacy entities:\n");
                let mut types: Vec<_> = map.keys().collect();
                types.sort_by_key(|t| t.as_str());
                for entity_type in types {
                    if let Some(entities) = map.get(entity_type) {
                        result.push_str(&format!("\n[{}] ({} entities):\n", entity_type.as_str(), entities.len()));
                        let mut entity_names: Vec<_> = entities.keys().collect();
                        entity_names.sort();
                        for name in entity_names {
                            if let Some(attrs) = entities.get(name) {
                                let subtype_list = attrs.subtype_list();

                                // Check if all subtypes share the same name_id
                                let name_ids: Vec<_> = attrs.subtype_attributes.values().filter_map(|v| v.name_id).collect();
                                let all_same = name_ids.len() == 1 || name_ids.windows(2).all(|w| w[0] == w[1]);

                                // Build the display string
                                if subtype_list.is_empty() {
                                    // No subtypes - show single name_id if available
                                    if let Some(name_id) = attrs.get_name_id(None) {
                                        result.push_str(&format!("  {} -> name_id={}\n", name, name_id));
                                    } else {
                                        result.push_str(&format!("  {} -> (no name_id)\n", name));
                                    }
                                } else if !name_ids.is_empty() && all_same {
                                    // Has subtypes and they all share the same name_id - show compact format
                                    result.push_str(&format!("  {} -> [{}] name_id={}\n", name, subtype_list, name_ids[0]));
                                } else {
                                    // Has subtypes with different name_ids - show each subtype
                                    result.push_str(&format!("  {}:\n", name));
                                    let mut subtype_name_ids: Vec<(String, Option<u32>)> = attrs
                                        .subtype_attributes
                                        .iter()
                                        .filter(|(k, _)| !k.is_empty())
                                        .map(|(k, v)| (k.clone(), v.name_id))
                                        .collect();
                                    subtype_name_ids.sort();
                                    for (subtype, name_id) in subtype_name_ids {
                                        if let Some(nid) = name_id {
                                            result.push_str(&format!("    [{}] name_id={}\n", subtype, nid));
                                        } else {
                                            result.push_str(&format!("    [{}] (no name_id)\n", subtype));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(result)
            }
        }
    );

    // Register the list_legacy_types() function
    lua_fn!(
        "list_legacy_types",
        "List all available legacy entity types with counts",
        "list_legacy_types()",
        || {
            use crate::resource_manager::openzt_mods::legacy_attributes::LEGACY_ATTRIBUTES_MAP;

            let map = LEGACY_ATTRIBUTES_MAP.lock().unwrap();
            let mut result = String::from("Available legacy entity types:\n");

            // Sort types alphabetically
            let mut types: Vec<_> = map.keys().collect();
            types.sort_by_key(|t| t.as_str());

            for entity_type in types {
                if let Some(entities) = map.get(entity_type) {
                    result.push_str(&format!("  {} ({} entities)\n", entity_type.as_str(), entities.len()));
                }
            }

            // Also list types that have no entities
            let all_types = &[
                ("animals", LegacyEntityType::Animal),
                ("buildings", LegacyEntityType::Building),
                ("fences", LegacyEntityType::Fence),
                ("food", LegacyEntityType::Food),
                ("guests", LegacyEntityType::Guest),
                ("items", LegacyEntityType::Item),
                ("paths", LegacyEntityType::Path),
                ("scenery", LegacyEntityType::Scenery),
                ("staff", LegacyEntityType::Staff),
                ("walls", LegacyEntityType::Wall),
            ];

            for (name, ty) in all_types {
                if !map.contains_key(ty) {
                    result.push_str(&format!("  {} (0 entities)\n", name));
                }
            }

            Ok(result)
        }
    );

    // Register the get_extension() function
    lua_fn!(
        "get_extension",
        "Get extension data by extension key (e.g., 'animals.elephant')",
        "get_extension(extension_key)",
        |extension_key: String| {
            let record = extensions::require_extension(&extension_key).map_err(mlua::Error::runtime)?;
            let tags_str = if record.extension.tags().is_empty() {
                "(none)".to_string()
            } else {
                record.extension.tags().join(", ")
            };
            let attrs_str = if record.extension.attributes().is_empty() {
                "(none)".to_string()
            } else {
                record
                    .extension
                    .attributes()
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            Ok(format!("Mod: {}\nBase: {}\nTags: {}\nAttributes: {}", record.mod_id, record.base, tags_str, attrs_str))
        }
    );

    // Register the get_extension_by_base() function
    lua_fn!(
        "get_extension_by_base",
        "Get extension data by base entity (e.g., 'legacy.animals.elephant')",
        "get_extension_by_base(base)",
        |base: String| {
            let record = extensions::get_extension_by_base(&base).ok_or_else(|| mlua::Error::runtime(format!("No extension data for base '{}'", base)))?;
            let tags_str = if record.extension.tags().is_empty() {
                "(none)".to_string()
            } else {
                record.extension.tags().join(", ")
            };
            let attrs_str = if record.extension.attributes().is_empty() {
                "(none)".to_string()
            } else {
                record
                    .extension
                    .attributes()
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            Ok(format!("Mod: {}\nKey: {}\nTags: {}\nAttributes: {}", record.mod_id, record.extension_key, tags_str, attrs_str))
        }
    );

    // Register the get_extension_tags() function
    lua_fn!(
        "get_extension_tags",
        "Get tags for an extension by key",
        "get_extension_tags(extension_key)",
        |extension_key: String| {
            let tags = extensions::get_entity_tags(&extension_key).map_err(mlua::Error::runtime)?;
            Ok(if tags.is_empty() { "(no tags)".to_string() } else { tags.join(", ") })
        }
    );

    // Register the get_extension_attribute() function
    lua_fn!(
        "get_extension_attribute",
        "Get a specific attribute for an extension",
        "get_extension_attribute(extension_key, attribute_key)",
        |extension_key: String, attribute_key: String| {
            extensions::get_entity_attribute(&extension_key, &attribute_key)
                .map_err(mlua::Error::runtime)?
                .ok_or_else(|| mlua::Error::runtime(format!("Extension '{}' has no attribute '{}'", extension_key, attribute_key)))
        }
    );

    // Register the extension_has_tag() function
    lua_fn!(
        "extension_has_tag",
        "Check if an extension has a specific tag",
        "extension_has_tag(extension_key, tag)",
        |extension_key: String, tag: String| {
            extensions::entity_has_tag(&extension_key, &tag).map_err(mlua::Error::runtime)
        }
    );

    // Register the list_extensions_with_tag() function
    lua_fn!(
        "list_extensions_with_tag",
        "List all extensions that have a specific tag",
        "list_extensions_with_tag(tag)",
        |tag: String| {
            let exts = extensions::list_extensions_with_tag(&tag);
            Ok(if exts.is_empty() { "(no extensions found)".to_string() } else { exts.join(", ") })
        }
    );

    // Register the list_registered_tags() function
    lua_fn!(
        "list_registered_tags",
        "List all registered tags (optionally filtered by entity type)",
        "list_registered_tags([entity_type])",
        |entity_type: Option<String>| {
            use crate::resource_manager::openzt_mods::extensions::EXTENSION_REGISTRY;

            let registry = EXTENSION_REGISTRY.lock().unwrap();
            let tags = registry.list_tags();

            let filtered = if let Some(type_str) = entity_type {
                let et = parse_entity_type(&type_str)?;
                tags.iter().filter(|def| def.scope.includes(et)).cloned().collect::<Vec<_>>()
            } else {
                tags.to_vec()
            };

            if filtered.is_empty() {
                Ok("(no registered tags)".to_string())
            } else {
                let result = filtered
                    .iter()
                    .map(|def| format!("{} ({}) - {}", def.name, def.module, def.description))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(result)
            }
        }
    );

    // Register the list_registered_attributes() function
    lua_fn!(
        "list_registered_attributes",
        "List all registered attributes (optionally filtered by entity type)",
        "list_registered_attributes([entity_type])",
        |entity_type: Option<String>| {
            use crate::resource_manager::openzt_mods::extensions::EXTENSION_REGISTRY;

            let registry = EXTENSION_REGISTRY.lock().unwrap();
            let attrs = registry.list_attributes();

            let filtered = if let Some(type_str) = entity_type {
                let et = parse_entity_type(&type_str)?;
                attrs.iter().filter(|def| def.scope.includes(et)).cloned().collect::<Vec<_>>()
            } else {
                attrs.to_vec()
            };

            if filtered.is_empty() {
                Ok("(no registered attributes)".to_string())
            } else {
                let result = filtered
                    .iter()
                    .map(|def| format!("{} ({}) - {}", def.name, def.module, def.description))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(result)
            }
        }
    );

    // Register the hide_roofs() function
    lua_fn!("hide_roofs", "Hide all entities tagged with 'roof'", "hide_roofs()", || {
        crate::roofs::hide_roofs();
        Ok("Roofs hidden".to_string())
    });

    // Register the ping() function
    lua_fn!("ping", "Test console connectivity", "ping()", || {
        Ok("pong".to_string())
    });

    #[cfg(feature = "perf-stats")]
    {
        lua_fn!(
            "perf_stats",
            "Table of detour call counts and timings since start or the last reset, by self time",
            "perf_stats([top])",
            |top: Option<usize>| { crate::perf_stats::report(top.unwrap_or(40)).map_err(mlua::Error::runtime) }
        );
        lua_fn!(
            "perf_stats_save",
            "Write every called detour's timings to a CSV file (for diffing builds)",
            "perf_stats_save(path)",
            |path: String| {
                crate::perf_stats::csv()
                    .and_then(|csv| std::fs::write(&path, csv).map_err(|e| e.to_string()))
                    .map_err(mlua::Error::runtime)?;
                Ok(format!("Wrote {}", path))
            }
        );
        lua_fn!("perf_stats_reset", "Zero all detour timing counters", "perf_stats_reset()", || {
            crate::perf_stats::reset();
            Ok("Reset".to_string())
        });
    }

    lua_fn!(
        "load_game",
        "Load a .zoo save file into the running game (same fopen/loadFile/fclose sequence as the load-game UI, minus the dialog)",
        "load_game(path)",
        |path: String| {
            use openzt_detour::generated::{
                standalone::{FCLOSE, FOPEN},
                ztui_gameopts::LOAD_FILE,
            };

            let path_cstring = std::ffi::CString::new(path.clone()).map_err(|e| mlua::Error::runtime(format!("Invalid path {:?}: {}", path, e)))?;
            let file_ptr = unsafe { FOPEN.original()(path_cstring.as_ptr() as u32, c"rb".as_ptr()) };
            if file_ptr.is_null() {
                return Err(mlua::Error::runtime(format!("fopen failed for {:?}", path)));
            }
            let load_result = unsafe { LOAD_FILE.hooked()(file_ptr as *const u8) };
            unsafe { FCLOSE.original()(file_ptr) };

            if (load_result & 0xff) != 0 {
                Ok(format!("Loaded {}", path))
            } else {
                Err(mlua::Error::runtime(format!("Load failed (raw result {:#010x}) for {:?}", load_result, path)))
            }
        }
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_is_luau() {
        assert!(execute_lua("return _VERSION").unwrap().starts_with("Luau"));
    }

    // Commands such as `read_entity_offset` parse their arguments from the text Lua converts them to.
    #[test]
    fn command_receives_numbers_as_parseable_text() {
        lua_fn!("test_join_args", "test", "test_join_args(...)", |args: mlua::Variadic<String>| { Ok(args.join(",")) });
        let joined = execute_lua("return test_join_args(9500, 0x150, 4294967295, -1, 1.5, 'u32')");
        assert_eq!(joined.as_deref(), Ok("9500,336,4294967295,-1,1.5,u32"));
    }

    #[test]
    fn every_return_value_is_reported() {
        assert_eq!(execute_lua("return 1, nil, 'x', nil").as_deref(), Ok("1\tnil\tx\tnil"));
        assert_eq!(execute_lua("return nil").as_deref(), Ok("nil"));
        assert_eq!(execute_lua("return").as_deref(), Ok(""));
        assert_eq!(execute_lua("local x = 1").as_deref(), Ok(""));
        assert_eq!(execute_lua("1 + 1").as_deref(), Ok("2"));
    }

    #[test]
    fn errors_name_the_line_of_the_script() {
        let error = execute_lua("local x = 1\nerror('boom')").unwrap_err();
        assert!(error.contains("script:2: boom") && !error.contains("scripting.rs"), "{error}");
    }

    #[test]
    fn help_lists_commands_in_name_order_and_an_exact_name_alone() {
        lua_fn!("test_help_b", "test", "test_help_b()", || { Ok(true) });
        lua_fn!("test_help_a", "test", "test_help_a()", || { Ok(true) });
        // A second registration replaces the first.
        lua_fn!("test_help", "Finds test_help_a and test_help_b", "test_help(x)", || { Ok(true) });
        lua_fn!("test_help", "Finds test_help_a and test_help_b", "test_help()", || { Ok(true) });
        let names = |text: &str| text.lines().filter_map(|line| line.split_once(" - ")).map(|(name, _)| name.to_string()).collect::<Vec<_>>();
        assert_eq!(names(&help_text(Some("test_help"))), ["test_help"]);
        assert_eq!(names(&help_text(Some("test_help_"))), ["test_help", "test_help_a", "test_help_b"]);
        assert!(help_text(Some("test_help")).contains("Usage: test_help()"));
        let all = names(&help_text(None));
        assert!(all.is_sorted() && all.iter().filter(|name| *name == "test_help").count() == 1, "{all:?}");
        assert_eq!(help_text(Some("no such thing")), "No functions found matching 'no such thing'");
    }

    /// Registers the commands the game does, without the detours their modules install alongside.
    fn register_every_command() {
        init();
        crate::bfentitytype::init();
        crate::expansions::register_lua_commands();
        crate::localisation::init();
        crate::provenance::init();
        crate::resource_manager::commands::init_commands();
        crate::settings::init();
        crate::string_ids::init();
        crate::string_registry::register_lua_commands();
        crate::ztadvterrainmgr::register_lua_commands();
        crate::zoostatus::register_lua_commands();
        crate::ztgame::mgr::register_lua_commands();
        crate::zthabitatmgr::register_lua_commands();
        crate::ztresearch::register_lua_commands();
        crate::ztui::init();
        crate::ztworldmgr::register_lua_commands();
    }

    /// The functions called by the Lua in a Markdown file: its `lua` blocks and `--oneshot` arguments.
    fn lua_calls(markdown: &str) -> Vec<String> {
        let (mut fence, mut calls) = (None, Vec::new());
        for line in markdown.lines() {
            if let Some(language) = line.trim_start().strip_prefix("```") {
                fence = if fence.is_some() { None } else { Some(language) };
            } else if fence == Some("lua") {
                add_calls(line, &mut calls);
            } else if let Some((_, argument)) = line.split_once("--oneshot \"") {
                add_calls(argument.split('"').next().unwrap_or_default(), &mut calls);
            }
        }
        calls
    }

    /// Adds the names that are followed by `(`, or passed first to `pcall`, outside strings and comments.
    fn add_calls(line: &str, calls: &mut Vec<String>) {
        let mut code = String::new();
        let mut quote = None;
        for (i, c) in line.char_indices() {
            match quote {
                Some(open) if c == open => quote = None,
                Some(_) => {}
                None if c == '"' || c == '\'' || c == '`' => quote = Some(c),
                None if line[i..].starts_with("--") => break,
                None => code.push(c),
            }
        }
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == ':';
        for (open, _) in code.match_indices('(') {
            let before = code[..open].trim_end();
            let name = &before[before.trim_end_matches(is_name).len()..];
            // Methods and keywords are not globals that could be looked up.
            if name.is_empty() || name.contains(':') || ["and", "function", "if", "not", "or", "return", "while"].contains(&name) {
                continue;
            }
            calls.push(name.to_string());
            if name == "pcall" {
                let argument = code[open + 1..].trim_start();
                let argument = &argument[..argument.find(|c| !is_name(c)).unwrap_or(argument.len())];
                if !argument.is_empty() && argument != "function" {
                    calls.push(argument.to_string());
                }
            }
        }
    }

    #[test]
    fn lua_calls_are_found_in_examples() {
        let markdown = "in_prose()\n```lua\nfirst() -- commented(1)\nlocal s = \"quoted()\" t:method() pcall(second, s)\n\
                        if (a.third ({})) then end\n```\n```rust\nrust_call()\n```\n```bash\nconsole --oneshot \"fourth(1)\"\n```";
        assert_eq!(lua_calls(markdown), ["first", "pcall", "second", "a.third", "fourth"]);
    }

    #[test]
    fn documented_functions_are_registered() {
        register_every_command();
        for (file, markdown) in [("docs/console.md", include_str!("../../docs/console.md")), ("README.md", include_str!("../../README.md"))] {
            let calls = lua_calls(markdown);
            assert!(calls.iter().any(|name| name == "help"), "no examples found in {file}");
            for name in calls {
                let kind = execute_lua(&format!("return type({name})"));
                assert_eq!(kind.as_deref(), Ok("function"), "{file} calls {name}");
            }
        }
    }

    // A rejected amount never reaches game memory.
    #[test]
    fn add_cash_needs_a_finite_amount() {
        crate::ztgame::mgr::register_lua_commands();
        for amount in ["0/0", "math.huge", "-math.huge", "1e39"] {
            let error = execute_lua(&format!("add_cash({amount})")).unwrap_err();
            assert!(error.contains("add_cash takes a finite amount"), "{amount}: {error}");
        }
    }

    #[test]
    fn printed_text_precedes_return_values() {
        let code = "print('a', 1, nil) local t = {} t.t = t print(t) print() return 'r', 2";
        assert_eq!(execute_lua(code).as_deref(), Ok("a\t1\tnil\n{t = <cycle>}\n\nr\t2"));
        let from_coroutine = "coroutine.wrap(function() print('inside') end)()";
        assert_eq!(execute_lua(from_coroutine).as_deref(), Ok("inside\n"));
    }

    #[test]
    fn printed_text_precedes_the_error() {
        let error = execute_lua("print('before') error('boom')").unwrap_err();
        assert!(error.starts_with("before\nLua error: "), "{error}");
        assert!(error.contains("boom"), "{error}");
        assert_eq!(execute_lua("return 1").as_deref(), Ok("1"));
    }

    #[test]
    fn output_is_capped_across_prints_and_errors() {
        let flood = "for i = 1, 3000 do print(string.rep('x', 1000)) end";
        let printed = execute_lua(&format!("{flood} return 'dropped'")).unwrap();
        assert!(printed.ends_with("x... (output truncated)") && printed.len() < MAX_OUTPUT_BYTES + 100);
        let failed = execute_lua(&format!("{flood} error('boom')")).unwrap_err();
        assert!(failed.contains("(output truncated)\nLua error: ") && failed.contains("boom"));
        assert!(execute_lua("error(string.rep('y', 3000000))").unwrap_err().len() < MAX_OUTPUT_BYTES + 100);
    }

    #[test]
    fn a_failing_command_raises_a_catchable_error() {
        lua_fn!("test_find", "test", "test_find(name)", |name: String| {
            if name.is_empty() {
                return Err(mlua::Error::runtime("nothing to find"));
            }
            Ok(name)
        });
        let caught = "local ok, err = pcall(test_find, '') return ok, string.find(tostring(err), 'nothing to find', 1, true) ~= nil";
        assert_eq!(execute_lua(caught).as_deref(), Ok("false\ttrue"));
        assert_eq!(execute_lua("return pcall(test_find, 'x')").as_deref(), Ok("true\tx"));
        let uncaught = execute_lua("return test_find('')").unwrap_err();
        assert!(uncaught.contains("nothing to find"), "{uncaught}");
    }

    // None of these reach game memory, so the real commands can run here.
    #[test]
    fn failed_lookups_raise() {
        init();
        crate::settings::init();
        crate::localisation::init();
        for call in [
            "get_legacy_attribute('nonsense', 'elephant', 'name_id')",
            "get_legacy_attribute('animals', 'no such animal', 'name_id')",
            "get_legacy_attribute('animals', 'elephant')",
            "list_legacy_entities('nonsense')",
            "get_extension('no.such')",
            "get_extension_by_base('legacy.animals.nothing')",
            "get_extension_tags('no.such')",
            "get_extension_attribute('no.such', 'key')",
            "extension_has_tag('no.such', 'tag')",
            "list_registered_tags('nonsense')",
            "list_registered_attributes('nonsense')",
            "get_setting('AI', 'no such setting')",
            "set_setting('AI', 'no such setting', '1')",
            "list_settings('AI')",
            "list_missing_translations('no.such.mod')",
        ] {
            let got = execute_lua(&format!("return (pcall(function() return {call} end))"));
            assert_eq!(got.as_deref(), Ok("false"), "{call}");
        }
        assert_eq!(execute_lua("return list_extensions_with_tag('no such tag')").as_deref(), Ok("(no extensions found)"));
    }

    #[test]
    fn command_argument_errors_are_catchable_and_leave_the_state_usable() {
        lua_fn!("test_needs_u32", "test", "test_needs_u32(n)", |n: u32| { Ok(n) });
        assert_eq!(execute_lua("return (pcall(test_needs_u32, -1))").as_deref(), Ok("false"));
        assert!(execute_lua("test_needs_u32('x')").is_err());
        assert_eq!(execute_lua("return test_needs_u32('7')").as_deref(), Ok("7"));
    }

    const SHORT: Duration = Duration::from_millis(100);
    // Long enough that only the memory limit can stop a chunk that fills it.
    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn runaway_scripts_are_aborted_however_they_catch_it() {
        for code in [
            "while true do end",
            "repeat until false",
            "for i = 1, math.huge do end",
            "local function f() f() end while true do pcall(f) end",
            "while true do pcall(function() while true do end end) end",
            "pcall(function() while true do end end) return 'swallowed'",
            "local ok = pcall(function() while true do end end) local x = 1",
            "local function spin() while true do pcall(spin) end end spin()",
            "xpcall(function() while true do end end, function() while true do end end) return 1",
            "while true do coroutine.resume(coroutine.create(function() while true do end end)) end",
            "while true do pcall(coroutine.wrap(function() while true do end end)) end",
            "table.sort({ 3, 2, 1 }, function() while true do end end)",
            "return string.find(string.rep('a', 100000), '.-.-.-.-b$')",
        ] {
            let started = Instant::now();
            let got = execute_within(code, SHORT);
            assert!(got.as_ref().is_err_and(|e| e.contains("time budget of 100 ms")), "{code}: {got:?}");
            assert!(started.elapsed() < Duration::from_secs(10), "{code} took {:?}", started.elapsed());
            assert_eq!(execute_within("return 1", SHORT).as_deref(), Ok("1"), "after {code}");
        }
    }

    #[test]
    fn an_aborted_script_keeps_what_it_printed() {
        let error = execute_within("print('started') while true do end", SHORT).unwrap_err();
        assert!(error.starts_with("started\nLua error: "), "{error}");
    }

    #[test]
    fn a_slow_command_does_not_fail_its_script() {
        lua_fn!("test_sleep", "test", "test_sleep(ms)", |ms: u32| {
            std::thread::sleep(Duration::from_millis(ms.into()));
            Ok(())
        });
        assert_eq!(execute_within("test_sleep(300) return 'done'", SHORT).as_deref(), Ok("done"));
        let endless = execute_within("while true do test_sleep(110) end", SHORT);
        assert!(endless.as_ref().is_err_and(|e| e.contains("time budget")), "{endless:?}");
    }

    #[test]
    fn a_script_that_needs_too_much_memory_fails_and_the_state_recovers() {
        lua_fn!("test_survivor", "test", "test_survivor()", || { Ok(true) });
        for code in [
            "local s = 'x' while true do s = s .. s end",
            "local t = {} while true do t[#t + 1] = { #t } end",
            "return buffer.create(200000000)",
        ] {
            let got = execute_within(code, LONG);
            assert!(got.as_ref().is_err_and(|e| e.contains("memory") && !e.contains(STATE_RESET)), "{code}: {got:?}");
            assert_eq!(execute_within("return test_survivor(), #string.rep('x', 1000000)", LONG).as_deref(), Ok("true\t1000000"), "after {code}");
        }
    }

    #[test]
    fn globals_that_fill_the_memory_reset_the_state() {
        lua_fn!("test_outlives_reset", "test", "test_outlives_reset()", || { Ok(true) });
        let fill = "test_kept = {} while true do test_kept[#test_kept + 1] = { #test_kept } end";
        let caught = format!("pcall(function() {fill} end) return 'caught'");
        for code in [fill, &caught] {
            let got = execute_within(code, LONG).unwrap_or_else(|e| e);
            assert!(got.ends_with(STATE_RESET), "{code}: {got}");
            assert_eq!(execute_within("return test_kept, test_outlives_reset()", LONG).as_deref(), Ok("nil\ttrue"), "after {code}");
        }
        // The new state is limited too.
        assert!(execute_within("local s = 'x' while true do s = s .. s end", LONG).is_err());
    }

    #[test]
    fn values_returned_by_an_aborted_script_are_not_counted_as_its_data() {
        let code = "local big = {} for i = 1, 59 do big[i] = buffer.create(1048576) end pcall(function() while true do end end) return big";
        let got = execute_within(code, Duration::from_secs(1)).unwrap_err();
        assert!(got.contains("time budget") && !got.contains(STATE_RESET), "{got}");
    }

    #[test]
    fn results_are_formatted_when_the_memory_is_full() {
        let full = "local keep = {} pcall(function() while true do keep[#keep + 1] = {} end end) ";
        let got = execute_within(&format!("{full} return keep[1], keep[2], keep[3]"), LONG);
        assert_eq!(got.as_deref(), Ok("{}\t{}\t{}"));
        let printed = execute_within(&format!("{full} print(keep) return 1"), LONG).unwrap_or_else(|e| e);
        assert!(printed.contains("too many entries"), "{}", &printed[..printed.len().min(200)]);
        assert_eq!(execute_within("return 1", LONG).as_deref(), Ok("1"));
    }
}
