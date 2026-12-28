//! The messages of the loaded mods, in the language the game is played in.

use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex, RwLock},
};

use tracing::{info, warn};

use super::{
    locale::{choose_locale, user_locale},
    Localisation, Reference,
};
use crate::{encoding_utils::game_encoding, resource_manager::mod_config::get_openzt_config, string_registry::game_language};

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
