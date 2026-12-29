//! The messages of the loaded mods, in the language the game is played in.

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock, Mutex, RwLock,
    },
};

use anyhow::ensure;
use tracing::{info, warn};

use super::{
    locale::{choose_locale, user_locale},
    named,
    specifiers::{build_string_problem, fill, BuildArg},
    FluentArgs, Localisation, Reference,
};
use crate::{
    encoding_utils::{cut_encoded, decode_game_text, encode_bounded, game_encoding},
    lua_fn, mods,
    resource_manager::{mod_config::get_openzt_config, ztd::ZtdArchive},
    string_ids,
    string_registry::{game_language, load_game_bytes, original_string, LOAD_STRING_CAPACITY},
    vanilla_string::VanillaString,
};

/// The longest text `BFApp::loadString` writes, and so the longest the game's readers expect.
pub(crate) const MAX_TEXT_BYTES: usize = LOAD_STRING_CAPACITY - 1;

/// The mod strings already refused as formats.
static REFUSED: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Mutex::default);

static LOCALISATION: LazyLock<RwLock<Localisation>> = LazyLock::new(|| {
    let setting = get_openzt_config().localisation.language;
    let locale = choose_locale(Some(&setting), game_language(), user_locale().as_deref());
    info!("Mod text is shown in {locale}");
    RwLock::new(Localisation::new(locale))
});

/// The archive each mod's `locales/` were read from.
static ARCHIVES: LazyLock<Mutex<BTreeMap<String, PathBuf>>> = LazyLock::new(Mutex::default);

/// The mods already told that literal text is deprecated.
static TOLD_LITERAL: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

#[cfg(feature = "integration-tests")]
static LITERAL_WARNINGS: LazyLock<Mutex<Vec<(String, String)>>> = LazyLock::new(Mutex::default);

/// Set once a loaded mod replaces a game string, so that until then the game's loader costs nothing more.
static REPLACES_GAME_STRINGS: AtomicBool = AtomicBool::new(false);

/// What the game has at `id`, whatever mods replace it with.
fn original(id: u32) -> String {
    original_string(id).unwrap_or_default()
}

/// Lets a mod that has loaded replace game strings, and reports what its author should know about those it names.
pub(crate) fn mod_loaded(mod_id: &str) {
    let mut localisation = LOCALISATION.write().unwrap();
    for warning in localisation.mod_loaded(mod_id, original) {
        warn!("{warning}");
    }
    REPLACES_GAME_STRINGS.fetch_or(localisation.has_named(), Ordering::Release);
}

/// What the game's loader serves for `id` in place of the game's own string.
pub(crate) fn named_text(id: u32) -> Option<String> {
    if !REPLACES_GAME_STRINGS.load(Ordering::Acquire) {
        return None;
    }
    LOCALISATION.read().unwrap().named_text(id)
}

/// Stops `mod_id` replacing game strings, so that a test leaves them as it found them.
#[cfg(any(feature = "reimplementation-tests", feature = "integration-tests"))]
pub(crate) fn unload_named_for_tests(mod_id: &str) {
    LOCALISATION.write().unwrap().unload_named(mod_id);
}

/// Loads a mod's `locales/` files among `files`, read from `archive` (empty for a mod held in memory), unless they are
/// loaded already.
pub(crate) fn load_mod<'a>(mod_id: &str, default_locale: Option<&str>, files: impl IntoIterator<Item = (&'a str, &'a [u8])>, archive: &Path) {
    let mut localisation = LOCALISATION.write().unwrap();
    if localisation.has_mod(mod_id) {
        return;
    }
    if !archive.as_os_str().is_empty() {
        let path = std::path::absolute(archive).unwrap_or_else(|_| archive.to_path_buf());
        ARCHIVES.lock().unwrap().insert(mod_id.to_string(), path);
    }
    for warning in localisation.add_mod(mod_id, default_locale, files, game_encoding()) {
        warn!("{warning}");
    }
}

/// Each of a mod's `locales/` files, by path within the mod.
pub(crate) type LocaleFiles = Vec<(String, Vec<u8>)>;

/// Reads a mod's `locales/` files.
pub(crate) fn locale_files(archive: &mut ZtdArchive) -> anyhow::Result<LocaleFiles> {
    let names: Vec<String> = archive.file_names().filter(|name| super::is_locale_file(name)).collect();
    let mut files = Vec::with_capacity(names.len());
    for name in names {
        let mut file = archive.by_name(&name)?;
        let mut data = vec![0u8; file.size() as usize];
        file.read_exact(&mut data)?;
        files.push((name, data));
    }
    Ok(files)
}

fn read_mod(mod_id: &str, path: &Path) -> anyhow::Result<(mods::Meta, LocaleFiles)> {
    let mut archive = ZtdArchive::new(path)?;
    let meta: mods::Meta = toml::from_str(&String::try_from(archive.by_name("meta.toml")?)?)?;
    ensure!(meta.mod_id() == mod_id, "{} now holds mod `{}`", path.display(), meta.mod_id());
    let files = locale_files(&mut archive)?;
    Ok((meta, files))
}

/// Reads every mod's `.ftl` files from its archive again. A mod whose archive can't be read keeps its text. Returns
/// what was done, then what the mods' authors should be told.
pub(crate) fn reload() -> String {
    let archives = ARCHIVES.lock().unwrap().clone();
    let (mut reloaded, mut warnings) = (0, Vec::new());
    for (mod_id, path) in &archives {
        match read_mod(mod_id, path) {
            Ok((meta, files)) => {
                let files = files.iter().map(|(name, data)| (name.as_str(), data.as_slice()));
                warnings.extend(LOCALISATION.write().unwrap().add_mod(mod_id, meta.default_locale().as_deref(), files, game_encoding()));
                reloaded += 1;
            }
            Err(e) => warnings.push(format!("mod `{mod_id}`: not reloaded, the text loaded before is kept: {e:#}")),
        }
    }
    {
        let mut localisation = LOCALISATION.write().unwrap();
        warnings.extend(localisation.check_all_named(original));
        REPLACES_GAME_STRINGS.fetch_or(localisation.has_named(), Ordering::Release);
    }
    for warning in &warnings {
        warn!("{warning}");
    }
    let done = format!("Reloaded the .ftl files of {reloaded} mods; the game's language is {}", LOCALISATION.read().unwrap().locale());
    std::iter::once(done).chain(warnings).collect::<Vec<_>>().join("\n")
}

/// [`Localisation::missing_entries`] as one text, or an error if `mod_id` names no mod.
pub(crate) fn missing_report(mod_id: Option<&str>) -> Result<String, String> {
    let localisation = LOCALISATION.read().unwrap();
    let lines = localisation.missing_entries(mod_id);
    match (lines.is_empty(), mod_id) {
        (false, _) => Ok(lines.join("\n")),
        (true, Some(mod_id)) if !localisation.has_mod(mod_id) => Err(format!("Mod `{mod_id}` is not loaded")),
        (true, Some(mod_id)) => Ok(format!("Mod `{mod_id}` has no messages")),
        (true, None) => Ok("No loaded mod has messages".to_string()),
    }
}

pub(super) fn init() {
    lua_fn!("reload_translations", "Reads OpenZT mods' .ftl files again", "reload_translations()", || {
        Ok(reload())
    });
    lua_fn!(
        "list_missing_translations",
        "Lists the messages each locale of an OpenZT mod lacks",
        "list_missing_translations([mod_id])",
        |mod_id: Option<String>| { missing_report(mod_id.as_deref()).map_err(mlua::Error::runtime) }
    );
}

/// [`Localisation::resolve`], or [`Localisation::resolve_variant`] where the game reads a `variant`.
pub(crate) fn resolve(mod_id: &str, reference: &str, variant: Option<&str>) -> String {
    let localisation = LOCALISATION.read().unwrap();
    match variant {
        Some(variant) => localisation.resolve_variant(mod_id, reference, variant),
        None => localisation.resolve(mod_id, reference, None),
    }
}

/// [`Localisation::format_checked`].
pub(crate) fn format_checked(mod_id: &str, message: &str, attribute: Option<&str>, args: &FluentArgs) -> Result<String, String> {
    LOCALISATION.read().unwrap().format_checked(mod_id, message, attribute, args)
}

/// What ported code puts into a string, in the game's bytes.
pub(crate) enum Arg {
    /// A message sees it as `$` this name.
    Text(&'static str, Vec<u8>),
    /// A species' name, which is string `name_id`: `$species`, with `$species-gender` from that message's `.gender`.
    Species { name: Vec<u8>, name_id: u32 },
}

impl Arg {
    fn value(&self) -> &[u8] {
        match self {
            Arg::Text(_, value) | Arg::Species { name: value, .. } => value,
        }
    }
}

fn gender(name_id: u32) -> String {
    let Some((mod_id, reference, _)) = string_ids::message_of(name_id) else {
        return String::new();
    };
    LOCALISATION.read().unwrap().gender(&mod_id, &reference).unwrap_or_default()
}

fn fluent_args(args: &[Arg]) -> FluentArgs<'static> {
    let mut fluent = FluentArgs::new();
    for arg in args {
        let value = decode_game_text(arg.value());
        match arg {
            Arg::Text(name, _) => fluent.set(*name, value),
            Arg::Species { name_id, .. } => {
                fluent.set("species", value);
                // Always set, so that selecting on it takes the default variant for a species without one.
                fluent.set("species-gender", gender(*name_id));
            }
        }
    }
    fluent
}

/// The Fluent message of string `id` formatted with `args`, if it has one that takes arguments: the one its reference
/// names, or the one a mod names for a game string. `None` leaves the loaded string, whose `%s` the caller fills.
pub(crate) fn message(id: u32, args: impl FnOnce() -> Vec<Arg>) -> Option<Vec<u8>> {
    let formatted = match string_ids::message_of(id) {
        Some((mod_id, reference, variant)) => {
            let args = fluent_args(&args());
            LOCALISATION.read().unwrap().resolve_with_arguments(&mod_id, &reference, variant, &args)?
        }
        None => {
            if !REPLACES_GAME_STRINGS.load(Ordering::Acquire) || named::by_id(id).is_none() {
                return None;
            }
            // Before the lock: a species' gender takes it too.
            let args = fluent_args(&args());
            LOCALISATION.read().unwrap().named_with_arguments(id, &args)?
        }
    };
    Some(encode_bounded(&formatted, game_encoding(), MAX_TEXT_BYTES))
}

/// String `id` with `args` in it: its Fluent [`message`], else the loaded string with each `%s` replaced by the next of
/// them.
pub(crate) fn text(id: u32, args: impl FnOnce() -> Vec<Arg>) -> Vec<u8> {
    let args = args();
    let values: Vec<Vec<u8>> = args.iter().map(|arg| arg.value().to_vec()).collect();
    message(id, || args).unwrap_or_else(|| {
        let filled = fill(&load_game_bytes(id), &values.iter().map(Vec::as_slice).collect::<Vec<_>>());
        // Only an over-long mod name can take the game's text this far.
        cut_encoded(filled, game_encoding(), MAX_TEXT_BYTES)
    })
}

/// What `format`, a `BFApp::buildString` call for string `id` over `args`, makes. `buildString` reads whatever
/// arguments the text asks for, so a mod's string is checked first: one it can't format is shown as it is, and a
/// formatted one is cut to what the game's loader could have written.
pub(crate) fn built(id: u32, args: &[BuildArg], format: impl FnOnce() -> VanillaString) -> VanillaString {
    let Some(key) = string_ids::key_of(id) else {
        return format();
    };
    let text = load_game_bytes(id);
    if let Some(problem) = build_string_problem(&text, args) {
        if REFUSED.lock().unwrap().insert(id) {
            warn!("`{key}` (string {id}) can't be formatted, so it is shown as written: {problem}");
        }
        return VanillaString::from_bytes(&text);
    }
    let formatted = format();
    let bytes = formatted.bytes();
    if bytes.len() <= MAX_TEXT_BYTES {
        formatted
    } else {
        VanillaString::from_bytes(&cut_encoded(bytes, game_encoding(), MAX_TEXT_BYTES))
    }
}

#[cfg(feature = "integration-tests")]
pub(crate) fn was_refused(id: u32) -> bool {
    REFUSED.lock().unwrap().contains(&id)
}

/// [`message`] as a vanilla string, else what `format` makes with the game's own formatter.
pub(crate) fn message_or(id: u32, args: impl FnOnce() -> Vec<Arg>, format: impl FnOnce() -> VanillaString) -> VanillaString {
    message(id, args).map_or_else(format, |text| VanillaString::from_bytes(&text))
}

/// Stops the locales that can't serve the message `reference` points to as a food type's name from doing so.
pub(crate) fn require_food_name(mod_id: &str, reference: &str) {
    let Some(parsed) = Reference::parse(reference) else { return };
    for warning in LOCALISATION.write().unwrap().require_food_name(parsed.mod_id.unwrap_or(mod_id), parsed.message, parsed.attribute) {
        warn!("{warning}");
    }
}

/// Reports what a mod's author should know about a text its definitions have the game show.
pub(crate) fn check_text(mod_id: &str, field: &str, text: &str) {
    if text.starts_with('@') {
        for warning in LOCALISATION.write().unwrap().check_reference(mod_id, field, text) {
            warn!("{warning}");
        }
    } else if TOLD_LITERAL.lock().unwrap().insert(mod_id.to_string()) {
        let warning = format!("mod `{mod_id}`: literal text in `{field}` is deprecated; use `@<message>` and `locales/<lang>/*.ftl`");
        warn!("{warning}");
        #[cfg(feature = "integration-tests")]
        LITERAL_WARNINGS.lock().unwrap().push((mod_id.to_string(), warning));
    }
}

/// Forgets every loaded mod and plays in `locale`, whatever this machine would choose.
#[cfg(feature = "integration-tests")]
pub(crate) fn set_locale_for_tests(locale: &str) {
    *LOCALISATION.write().unwrap() = Localisation::new(locale.parse().expect("a test locale"));
}

#[cfg(feature = "integration-tests")]
pub(crate) fn literal_warnings(mod_id: &str) -> Vec<String> {
    LITERAL_WARNINGS.lock().unwrap().iter().filter(|(warned, _)| warned == mod_id).map(|(_, warning)| warning.clone()).collect()
}
