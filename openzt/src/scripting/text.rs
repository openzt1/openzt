//! `zoo.text`: a message of a mod's locale files with its arguments, which is all a mod can have the game show. It is
//! formatted when shown, in the game's language. The console also shows strings.

use mlua::{AnyUserData, Lua, MetaMethod, Table, UserData, UserDataMethods, Value};

use crate::encoding_utils::{encode_bounded, game_encoding};
use crate::localisation::{self, FluentArgs, Reference};
use crate::string_ids::{self, KeyedString};

/// Between the mod and the message in the key of a string ID given to a script's text. A declared name has no `/`, so
/// these clash with no other string.
const KEY_INFIX: &str = ":script/";

/// Set on the console's state, where a string stands for a text.
pub(super) struct AcceptsStrings;

#[derive(Debug, Clone)]
enum Argument {
    String(String),
    Integer(i64),
    Number(f64),
}

#[derive(Debug, Clone)]
pub(crate) struct Text {
    mod_id: String,
    message: String,
    attribute: Option<String>,
    args: Vec<(String, Argument)>,
}

impl Text {
    /// `message` or `message.attribute`.
    fn entry(&self) -> String {
        match &self.attribute {
            Some(attribute) => format!("{}.{attribute}", self.message),
            None => self.message.clone(),
        }
    }

    fn format(&self) -> mlua::Result<String> {
        let mut args = FluentArgs::new();
        for (name, value) in &self.args {
            match value {
                Argument::String(value) => args.set(name.clone(), value.clone()),
                Argument::Integer(value) => args.set(name.clone(), *value),
                Argument::Number(value) => args.set(name.clone(), *value),
            }
        }
        localisation::game::format_checked(&self.mod_id, &self.message, self.attribute.as_deref(), &args)
            .map_err(|e| mlua::Error::runtime(format!("mod `{}` text `{}`: {e}", self.mod_id, self.entry())))
    }

    /// The string ID the text is saved as, for what the game keeps by ID. It has no arguments, as only the ID is saved.
    pub(super) fn string_id(&self) -> mlua::Result<u32> {
        if !self.args.is_empty() {
            return Err(mlua::Error::runtime("this text is saved as a string ID, so it cannot take arguments"));
        }
        self.format()?;
        let key = format!("{}{KEY_INFIX}{}", self.mod_id, self.entry());
        register(&key, &self.mod_id, &self.entry()).ok_or_else(|| mlua::Error::runtime("there is no string ID left for this text"))
    }
}

fn register(key: &str, mod_id: &str, entry: &str) -> Option<u32> {
    string_ids::id_of(key).or_else(|| string_ids::register(key, KeyedString::of_mod(mod_id, format!("@{entry}"))))
}

/// The ID for `key` from a save, if it is one [`Text::string_id`] made and the mod still has the message.
pub(crate) fn register_saved_key(key: &str) -> Option<u32> {
    let (mod_id, entry) = key.split_once(KEY_INFIX)?;
    let reference = format!("@{entry}");
    let parsed = Reference::parse(&reference)?;
    localisation::game::format_checked(mod_id, parsed.message, parsed.attribute, &FluentArgs::new()).ok()?;
    register(key, mod_id, entry)
}

impl UserData for Text {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(format!("text {}:{}", this.mod_id, this.entry())));
    }
}

fn argument(name: &str, value: Value) -> mlua::Result<Argument> {
    Ok(match value {
        Value::Integer(value) => Argument::Integer(value.into()),
        Value::Number(value) if value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0 => Argument::Integer(value as i64),
        Value::Number(value) if value.is_finite() => Argument::Number(value),
        Value::String(value) => Argument::String(value.to_str()?.to_string()),
        value => return Err(mlua::Error::runtime(format!("the argument `{name}` is a string or a number, not a {}", value.type_name()))),
    })
}

/// `zoo.text(key, args)`. A mod's `key` names a message of its own; the console has none, so it names the mod too.
fn make(mod_id: &str, console: bool, key: &str, args: Option<Table>) -> mlua::Result<Text> {
    let reference = format!("@{key}");
    let refused = || {
        let form = if console { "mod_id:message" } else { "a message of this mod's locale files" };
        mlua::Error::runtime(format!("`{key}` is not {form}"))
    };
    let parsed = Reference::parse(&reference).ok_or_else(refused)?;
    let owner = match (parsed.mod_id, console) {
        (Some(owner), true) => owner,
        (None, false) => mod_id,
        _ => return Err(refused()),
    };
    let mut arguments = Vec::new();
    for pair in args.iter().flat_map(|args| args.pairs::<String, Value>()) {
        let (name, value) = pair?;
        let value = argument(&name, value)?;
        arguments.push((name, value));
    }
    let text = Text { mod_id: owner.to_string(), message: parsed.message.to_string(), attribute: parsed.attribute.map(str::to_string), args: arguments };
    text.format()?;
    Ok(text)
}

/// What a script passed where text is shown, in the game's bytes.
pub(super) fn shown(lua: &Lua, value: &Value) -> mlua::Result<Vec<u8>> {
    let text = match value {
        Value::UserData(data) => borrowed(data)?.format()?,
        Value::String(string) if lua.app_data_ref::<AcceptsStrings>().is_some() => string.to_str()?.to_string(),
        Value::String(_) => return Err(mlua::Error::runtime("a mod cannot show a literal string: make the text with zoo.text")),
        value => return Err(mlua::Error::runtime(format!("expected a text from zoo.text, not a {}", value.type_name()))),
    };
    Ok(encode_bounded(&text, game_encoding(), localisation::game::MAX_TEXT_BYTES))
}

/// A [`shown`] name, which the game does not take if it is blank.
pub(super) fn shown_name(lua: &Lua, value: &Value) -> mlua::Result<Vec<u8>> {
    let name = shown(lua, value)?;
    if name.iter().all(u8::is_ascii_whitespace) {
        return Err(mlua::Error::runtime("a name cannot be blank"));
    }
    Ok(name)
}

pub(super) fn borrowed(data: &AnyUserData) -> mlua::Result<mlua::UserDataRef<Text>> {
    data.borrow().map_err(|_| mlua::Error::runtime("expected a text from zoo.text"))
}

/// Adds `text` to the API table of `lua`, for the mod `mod_id` or the console.
pub(super) fn register_api(lua: &Lua, api: &Table, mod_id: &str, console: bool) -> mlua::Result<()> {
    if console {
        lua.set_app_data(AcceptsStrings);
    }
    let mod_id = mod_id.to_string();
    api.raw_set("text", lua.create_function(move |_, (key, args): (String, Option<Table>)| make(&mod_id, console, &key, args))?)
}

/// Loads `ftl` as the English text of `mod_id`.
#[cfg(any(test, feature = "reimplementation-tests"))]
pub(crate) fn load_test_messages(mod_id: &str, ftl: &str) {
    localisation::game::load_mod(mod_id, Some("en-US"), [("locales/en-US/test.ftl", ftl.as_bytes())], std::path::Path::new(""));
}

#[cfg(test)]
mod tests {
    use super::*;

    const FTL: &str = "plain = A plain text\ngreeting = Hello { $name }, { $count } times\n    .help = Help\n";

    /// A state with `zoo.text` as `mod_id` or the console has it.
    fn state(mod_id: &str, console: bool) -> Lua {
        load_test_messages("test.text", FTL);
        let lua = Lua::new();
        let api = lua.create_table().unwrap();
        register_api(&lua, &api, mod_id, console).unwrap();
        lua.globals().set("zoo", api).unwrap();
        lua
    }

    fn show(lua: &Lua, code: &str) -> Result<String, String> {
        let value: Value = lua.load(code).eval().map_err(|e| e.to_string())?;
        shown(lua, &value).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|e| e.to_string())
    }

    fn assert_fails(lua: &Lua, code: &str, expected: &str) {
        let result = show(lua, code);
        assert!(result.as_ref().is_err_and(|e| e.contains(expected)), "{code} gave {result:?}, not {expected:?}");
    }

    #[test]
    fn a_text_is_a_message_of_the_mod_with_its_arguments() {
        let lua = state("test.text", false);
        assert_eq!(show(&lua, "return zoo.text('plain')").as_deref(), Ok("A plain text"));
        assert_eq!(show(&lua, "return zoo.text('greeting', { name = 'Bo', count = 3 })").as_deref(), Ok("Hello Bo, 3 times"));
        assert_eq!(show(&lua, "return zoo.text('greeting.help')").as_deref(), Ok("Help"));
        assert_fails(&lua, "return zoo.text('missing')", "no such message");
        assert_fails(&lua, "return zoo.text('greeting', { name = 'Bo' })", "count");
        assert_fails(&lua, "return zoo.text('greeting', { name = {}, count = 1 })", "a string or a number");
        for key in ["test.text:plain", "@plain", "not a key", ""] {
            assert_fails(&lua, &format!("return zoo.text('{key}')"), "locale files");
        }
    }

    #[test]
    fn only_the_console_shows_a_literal_string() {
        let lua = state("test.text", false);
        assert_fails(&lua, "return 'literal'", "zoo.text");
        assert_fails(&lua, "return 4", "expected a text");
        let console = state("console", true);
        assert_eq!(show(&console, "return 'literal'").as_deref(), Ok("literal"));
        assert_eq!(show(&console, "return zoo.text('test.text:plain')").as_deref(), Ok("A plain text"));
        assert_fails(&console, "return zoo.text('plain')", "mod_id:message");
    }

    #[test]
    fn a_saved_text_has_a_string_id_which_a_save_can_name_again() {
        let lua = state("test.text", false);
        let text = |code: &str| lua.load(code).eval::<AnyUserData>().unwrap();
        let plain = borrowed(&text("return zoo.text('plain')")).unwrap().string_id().unwrap();
        assert_eq!(borrowed(&text("return zoo.text('plain')")).unwrap().string_id().unwrap(), plain);
        assert_eq!(string_ids::lookup(plain).as_deref(), Some("A plain text"));
        assert_eq!(register_saved_key("test.text:script/plain"), Some(plain));
        for key in ["test.text:script/missing", "test.text:script/greeting", "none.such:script/plain", "test.text:plain"] {
            assert_eq!(register_saved_key(key), None, "{key}");
        }
        let with_arguments = text("return zoo.text('greeting', { name = 'Bo', count = 3 })");
        assert!(borrowed(&with_arguments).unwrap().string_id().is_err());
    }
}
