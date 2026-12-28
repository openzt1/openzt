use crate::lua_fn;

mod ai;
mod debug;
mod util;

fn command_get_setting(section: &str, key: &str) -> mlua::Result<String> {
    if section.is_empty() || key.is_empty() {
        return Err(mlua::Error::runtime("Empty arguments"));
    }
    ai::get_settings()
        .iter()
        .chain(debug::get_settings().iter())
        .find_map(|setting| if setting.check(section, key) { Some(setting.get()) } else { None })
        .ok_or_else(|| mlua::Error::runtime(format!("Setting {} {} not found", section, key)))
}

fn command_set_setting(section: &str, key: &str, value: &str) -> mlua::Result<String> {
    if section.is_empty() || key.is_empty() || value.is_empty() {
        return Err(mlua::Error::runtime("Empty arguments"));
    }
    let Some(setting) = ai::get_settings()
        .into_iter()
        .chain(debug::get_settings())
        .find_map(|setting| if setting.check(section, key) { Some(setting) } else { None })
    else {
        return Err(mlua::Error::runtime(format!("Setting {} {} not found", section, key)));
    };

    setting.set(value).map_err(mlua::Error::runtime)?;
    Ok("Success".to_string())
}

pub fn init() {
    // get_setting(section, key) - two string args
    lua_fn!("get_setting", "Gets a setting value", "get_setting(section, key)", |section: String, key: String| {
        command_get_setting(&section, &key)
    });

    // set_setting(section, key, value) - three string args
    lua_fn!(
        "set_setting",
        "Sets a setting value",
        "set_setting(section, key, value)",
        |section: String, key: String, value: String| { command_set_setting(&section, &key, &value) }
    );

    // list_settings([category]) - optional string arg
    lua_fn!(
        "list_settings",
        "Lists available settings, optionally filtered by category",
        "list_settings([category])",
        |category: Option<String>| {
            // TODO: list the settings themselves
            match category {
                None => Ok("Available setting categories: AI, Debug".to_string()),
                Some(_) => Err(mlua::Error::runtime("Listing the settings of one category is not implemented")),
            }
        }
    );
}
