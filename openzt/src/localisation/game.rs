//! The messages of the loaded mods, in the language the game is played in.

use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex, RwLock},
};

use tracing::{info, warn};

use super::{
    locale::{choose_locale, user_locale},
    specifiers::fill,
    FluentArgs, Localisation, Reference,
};
use crate::{
    encoding_utils::{decode_game_text, encode_bounded, game_encoding},
    resource_manager::mod_config::get_openzt_config,
    string_ids,
    string_registry::{game_language, load_game_bytes},
    vanilla_string::VanillaString,
};

static LOCALISATION: LazyLock<RwLock<Localisation>> = LazyLock::new(|| {
    let setting = get_openzt_config().localisation.language;
    let locale = choose_locale(Some(&setting), game_language(), user_locale().as_deref());
    info!("Mod text is shown in {locale}");
    RwLock::new(Localisation::new(locale))
});

/// The mods already told that literal text is deprecated.
static TOLD_LITERAL: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

#[cfg(feature = "integration-tests")]
static LITERAL_WARNINGS: LazyLock<Mutex<Vec<(String, String)>>> = LazyLock::new(Mutex::default);

/// Loads a mod's `locales/` files among `files`, unless they are loaded already.
pub(crate) fn load_mod<'a>(mod_id: &str, default_locale: Option<&str>, files: impl IntoIterator<Item = (&'a str, &'a [u8])>) {
    let mut localisation = LOCALISATION.write().unwrap();
    if localisation.has_mod(mod_id) {
        return;
    }
    for warning in localisation.add_mod(mod_id, default_locale, files, game_encoding()) {
        warn!("{warning}");
    }
}

/// [`Localisation::resolve`], or [`Localisation::resolve_variant`] where the game reads a `variant`.
pub(crate) fn resolve(mod_id: &str, reference: &str, variant: Option<&str>) -> String {
    let localisation = LOCALISATION.read().unwrap();
    match variant {
        Some(variant) => localisation.resolve_variant(mod_id, reference, variant),
        None => localisation.resolve(mod_id, reference, None),
    }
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

/// The Fluent message of string `id` formatted with `args`, if it has one that takes arguments. `None` leaves the loaded
/// string, whose `%s` the caller fills.
pub(crate) fn message(id: u32, args: impl FnOnce() -> Vec<Arg>) -> Option<Vec<u8>> {
    let (mod_id, reference, variant) = string_ids::message_of(id)?;
    let args = fluent_args(&args());
    let formatted = LOCALISATION.read().unwrap().resolve_with_arguments(&mod_id, &reference, variant, &args)?;
    Some(encode_bounded(&formatted, game_encoding(), usize::MAX))
}

/// String `id` with `args` in it: its Fluent [`message`], else the loaded string with each `%s` replaced by the next of
/// them.
pub(crate) fn text(id: u32, args: impl FnOnce() -> Vec<Arg>) -> Vec<u8> {
    let args = args();
    let values: Vec<Vec<u8>> = args.iter().map(|arg| arg.value().to_vec()).collect();
    message(id, || args).unwrap_or_else(|| fill(&load_game_bytes(id), &values.iter().map(Vec::as_slice).collect::<Vec<_>>()))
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
        for warning in LOCALISATION.write().unwrap().check_reference(mod_id, text) {
            warn!("mod `{mod_id}`, `{field}`: {warning}");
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
