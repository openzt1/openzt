mod format;

use mlua::{IntoLuaMulti, Lua, MultiValue};
use std::sync::LazyLock;
use std::sync::Mutex;
use tracing::info;

pub(crate) use self::format::MAX_OUTPUT_BYTES;
use self::format::{write_values, Output};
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
/// raises a Lua error that scripts can catch with `pcall`. An empty list is not a failure.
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
            |lua| lua.create_function(|_, ()| -> ::mlua::Result<_> { $crate::scripting::command_result($body) }).unwrap()
        ).unwrap()
    };

    // Single argument
    ($name:expr, $desc:expr, $sig:expr, |$arg:ident : $arg_ty:ty| $body:block) => {
        $crate::scripting::add_lua_function(
            $name,
            $desc,
            $sig,
            |lua| lua.create_function(|_, $arg: $arg_ty| -> ::mlua::Result<_> { $crate::scripting::command_result($body) }).unwrap()
        ).unwrap()
    };

    // Multiple arguments (2+)
    ($name:expr, $desc:expr, $sig:expr, |$($arg:ident : $arg_ty:ty),+ $(,)?| $body:block) => {
        $crate::scripting::add_lua_function(
            $name,
            $desc,
            $sig,
            |lua| lua.create_function(|_, ($($arg),+): ($($arg_ty),+)| -> ::mlua::Result<_> { $crate::scripting::command_result($body) }).unwrap()
        ).unwrap()
    };
}

static LUA_CONTEXT: LazyLock<Mutex<Lua>> = LazyLock::new(|| Mutex::new(new_lua()));

/// A state whose `print` writes into the running chunk's [`Output`].
fn new_lua() -> Lua {
    let lua = Lua::new();
    let print = lua
        .create_function(|lua, args: MultiValue| {
            if let Some(mut output) = lua.app_data_mut::<Output>() {
                write_values(&mut output, &args);
                output.push("\n");
            }
            Ok(())
        })
        .unwrap();
    lua.globals().set("print", print).unwrap();
    lua
}

// Metadata for help() function
static LUA_FUNCTION_METADATA: LazyLock<Mutex<Vec<LuaFunctionMeta>>> = LazyLock::new(|| Mutex::new(Vec::new()));

struct LuaFunctionMeta {
    name: String,
    description: String,
    signature: String,
}

/// Registers a Lua function with metadata for help()
pub fn add_lua_function(name: &str, description: &str, signature: &str, func_closure: fn(&Lua) -> mlua::Function) -> Result<(), mlua::Error> {
    // Add metadata
    LUA_FUNCTION_METADATA.lock().unwrap().push(LuaFunctionMeta {
        name: name.to_string(),
        description: description.to_string(),
        signature: signature.to_string(),
    });

    // Register function in Lua global scope
    let lua = LUA_CONTEXT.lock().unwrap();
    let func = func_closure(&lua);
    let globals = lua.globals();
    globals.set(name, func)
}

/// Runs a chunk and returns everything it `print`ed followed by all of its return values, tab-separated.
/// On failure the error follows whatever had been printed.
pub fn execute_lua(code: &str) -> Result<String, String> {
    let lua = LUA_CONTEXT.lock().unwrap();
    lua.set_app_data(Output::new(MAX_OUTPUT_BYTES));
    let result = lua.load(code).eval::<MultiValue>();
    let mut output = lua.remove_app_data::<Output>().expect("set above and only borrowed inside print");
    match result {
        Ok(values) => {
            write_values(&mut output, &values);
            Ok(output.finish())
        }
        Err(e) => {
            let truncated = output.is_truncated();
            let mut text = output.finish();
            if truncated {
                text.push('\n');
            }
            let mut error = Output::new(MAX_OUTPUT_BYTES);
            error.push("Lua error: ");
            error.push(&e.to_string());
            text.push_str(&error.finish());
            Err(text)
        }
    }
}

fn parse_entity_type(name: &str) -> mlua::Result<LegacyEntityType> {
    name.parse().map_err(|e| mlua::Error::runtime(format!("Invalid entity type: {}", e)))
}

pub fn init() {
    info!("Initializing Lua scripting");

    // Register the continue() function
    lua_fn!("click_continue", "Clicks the continue button", "continue()", || {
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
        "help([search_term])",
        |search: Option<String>| {
            let metadata = LUA_FUNCTION_METADATA.lock().unwrap();
            let filtered: Vec<&LuaFunctionMeta> = match &search {
                Some(term) => metadata
                    .iter()
                    .filter(|m| m.name.contains(term.as_str()) || m.description.to_lowercase().contains(&term.to_lowercase()))
                    .collect(),
                None => metadata.iter().collect(),
            };

            if filtered.is_empty() {
                if let Some(term) = search {
                    return Ok(format!("No functions found matching '{}'", term));
                } else {
                    return Ok("No functions registered".to_string());
                }
            }

            let mut result = String::new();
            for meta in filtered {
                result.push_str(&format!("{} - {}\n  Usage: {}\n\n", meta.name, meta.description, meta.signature));
            }
            Ok(result)
        }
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
}
