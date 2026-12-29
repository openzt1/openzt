//! What a mod's script can reach: an allow-list of globals, `print` into the log, and a `require` that finds only
//! `@openzt` and the mod's own scripts.

use std::collections::BTreeMap;
use std::sync::Arc;

use mlua::luau::{NavigateError, Require};
use mlua::chunk::ChunkMode;
use mlua::{Function, Lua, LuaString, MultiValue, Value};
use tracing::info;

use super::format::{write_values, Output, MAX_OUTPUT_BYTES};

/// A mod's scripts, by their path under `scripts/`.
pub type ScriptFiles = BTreeMap<String, Box<[u8]>>;

/// The version of the API `require("@openzt")` returns.
const API_VERSION: u32 = 1;

/// The chunk name of a script is this followed by its path, which errors report and `require` starts from.
const CHUNK_PREFIX: &str = "@scripts/";

const EXTENSIONS: [&str; 2] = [".luau", ".lua"];

/// Every global a mod has. Anything else the runtime provides is removed.
pub const ALLOWED_GLOBALS: [&str; 31] = [
    "_G",
    "_VERSION",
    "assert",
    "bit32",
    "buffer",
    "coroutine",
    "error",
    "getmetatable",
    "ipairs",
    "math",
    "next",
    "pairs",
    "pcall",
    "print",
    "rawequal",
    "rawget",
    "rawlen",
    "rawset",
    "require",
    "select",
    "setmetatable",
    "string",
    "table",
    "tonumber",
    "tostring",
    "type",
    "typeof",
    "unpack",
    "utf8",
    "vector",
    "xpcall",
];

/// The bytes a run may still write to the log.
pub struct LogRoom(pub usize);

impl Default for LogRoom {
    fn default() -> Self {
        LogRoom(MAX_OUTPUT_BYTES)
    }
}

/// Writes one log line for `mod_id`, unless the run has used up its [`LogRoom`].
fn log(lua: &Lua, mod_id: &str, write: impl FnOnce(&mut Output)) -> mlua::Result<()> {
    let room = lua.app_data_ref::<LogRoom>().map_or(MAX_OUTPUT_BYTES, |room| room.0);
    if room == 0 {
        return Ok(());
    }
    // The formatter has its own caps, and can need more references than were allocated.
    let limit = lua.set_memory_limit(0)?;
    let mut line = Output::new(room);
    write(&mut line);
    lua.set_memory_limit(limit)?;
    let truncated = line.is_truncated();
    let line = line.finish();
    info!("mod `{mod_id}`: {line}");
    if let Some(mut left) = lua.app_data_mut::<LogRoom>() {
        // An empty line costs something too, so that a loop of them ends.
        left.0 = if truncated { 0 } else { room.saturating_sub(line.len() + 1) };
    }
    Ok(())
}

/// Makes `require("@openzt")` return the API, logging as `mod_id`. The console's API also shows literal strings.
pub fn register_api(lua: &Lua, mod_id: &str, console: bool) -> mlua::Result<()> {
    let api = lua.create_table()?;
    api.raw_set("version", API_VERSION)?;
    super::text::register_api(lua, &api, mod_id, console)?;
    super::saved::register(lua, &api, mod_id, console)?;
    super::behaviors::register(lua, &api, mod_id, console)?;
    super::zoo::register(lua, &api, mod_id, console)?;
    let mod_id = mod_id.to_string();
    api.raw_set("log", lua.create_function(move |lua, message: LuaString| log(lua, &mod_id, |line| line.push(&message.to_string_lossy())))?)?;
    super::events::register(lua, &api)?;
    api.set_readonly(true);
    lua.register_module("@openzt", api)
}

/// Turns `lua` into the state a mod's scripts run in. The globals are read-only from here on.
pub fn sandbox(lua: &Lua, mod_id: &str, files: Arc<ScriptFiles>) -> mlua::Result<()> {
    let globals = lua.globals();
    let mut forbidden = Vec::new();
    for pair in globals.pairs::<Value, Value>() {
        let (name, _) = pair?;
        let allowed = matches!(&name, Value::String(name) if name.to_str().is_ok_and(|name| ALLOWED_GLOBALS.contains(&&*name)));
        if !allowed {
            forbidden.push(name);
        }
    }
    for name in forbidden {
        globals.raw_set(name, Value::Nil)?;
    }

    let id = mod_id.to_string();
    globals.raw_set("print", lua.create_function(move |lua, args: MultiValue| log(lua, &id, |line| write_values(line, &args)))?)?;
    globals.raw_set("require", lua.create_require_function(ScriptRequirer { files, at: Vec::new() })?)?;
    register_api(lua, mod_id, false)?;
    lua.sandbox(true)
}

/// Compiles a script. Text only: the VM does not check bytecode, which could crash the game.
pub fn load_script(lua: &Lua, files: &ScriptFiles, path: &str) -> mlua::Result<Function> {
    let source = files.get(path).ok_or_else(|| mlua::Error::runtime(format!("no script scripts/{path}")))?;
    lua.load(&source[..]).set_name(format!("{CHUNK_PREFIX}{path}")).set_mode(ChunkMode::Text).into_function()
}

/// Luau's `require` navigation over a mod's scripts. Nothing outside `scripts/` has a path.
struct ScriptRequirer {
    files: Arc<ScriptFiles>,
    /// The module or folder navigated to, as folder names under `scripts/`.
    at: Vec<String>,
}

impl ScriptRequirer {
    /// The script `at` names: `name.luau`, `name.lua`, or the `init` file of a folder.
    fn module(&self) -> Result<Option<String>, NavigateError> {
        let path = self.at.join("/");
        let mut candidates = Vec::new();
        if self.at.last().is_some_and(|name| name != "init") {
            candidates.extend(EXTENSIONS.map(|extension| format!("{path}{extension}")));
        }
        let folder = if path.is_empty() { path } else { format!("{path}/") };
        candidates.extend(EXTENSIONS.map(|extension| format!("{folder}init{extension}")));
        let mut found = candidates.into_iter().filter(|candidate| self.files.contains_key(candidate));
        let module = found.next();
        match found.next() {
            Some(_) => Err(NavigateError::Ambiguous),
            None => Ok(module),
        }
    }

    fn is_folder(&self) -> bool {
        let folder = format!("{}/", self.at.join("/"));
        self.at.is_empty() || self.files.keys().any(|path| path.starts_with(&folder))
    }
}

impl Require for ScriptRequirer {
    fn is_require_allowed(&self, chunk_name: &str) -> bool {
        chunk_name.starts_with(CHUNK_PREFIX)
    }

    fn reset(&mut self, chunk_name: &str) -> Result<(), NavigateError> {
        let path = chunk_name.strip_prefix(CHUNK_PREFIX).ok_or(NavigateError::NotFound)?;
        let path = EXTENSIONS.iter().find_map(|extension| path.strip_suffix(extension)).unwrap_or(path);
        self.at = path.split('/').map(str::to_string).collect();
        // An `init` file stands for its folder.
        if self.at.last().is_some_and(|name| name == "init") {
            self.at.pop();
        }
        Ok(())
    }

    fn jump_to_alias(&mut self, _path: &str) -> Result<(), NavigateError> {
        Err(NavigateError::NotFound)
    }

    fn to_parent(&mut self) -> Result<(), NavigateError> {
        self.at.pop().map(drop).ok_or(NavigateError::NotFound)
    }

    fn to_child(&mut self, name: &str) -> Result<(), NavigateError> {
        self.at.push(name.to_string());
        let found = self.module().and_then(|module| if module.is_some() || self.is_folder() { Ok(()) } else { Err(NavigateError::NotFound) });
        if found.is_err() {
            self.at.pop();
        }
        found
    }

    fn has_module(&self) -> bool {
        matches!(self.module(), Ok(Some(_)))
    }

    fn cache_key(&self) -> String {
        self.module().ok().flatten().unwrap_or_default()
    }

    fn has_config(&self) -> bool {
        false
    }

    fn config(&self) -> std::io::Result<Vec<u8>> {
        Err(std::io::ErrorKind::NotFound.into())
    }

    fn loader(&self, lua: &Lua) -> mlua::Result<Function> {
        load_script(lua, &self.files, &self.cache_key())
    }
}
