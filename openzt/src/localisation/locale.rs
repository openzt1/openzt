//! Which locale the game is played in, and which of a mod's locales can stand in for it.

use tracing::warn;
use unic_langid::LanguageIdentifier;
use windows::Win32::Globalization::{GetUserDefaultLocaleName, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES};

/// `LOCALE_NAME_MAX_LENGTH`
const LOCALE_NAME_LENGTH: usize = 85;
/// The primary language is the low ten bits of a language ID.
const PRIMARY_LANGUAGE_MASK: u16 = 0x3ff;
const LANG_NEUTRAL: u16 = 0;
const LANG_INVARIANT: u16 = 0x7f;

pub(super) fn en_us() -> LanguageIdentifier {
    "en-US".parse().expect("en-US is a locale")
}

pub(super) fn parse_locale(tag: &str) -> Option<LanguageIdentifier> {
    tag.trim().parse::<LanguageIdentifier>().ok().filter(|locale| !locale.language.is_empty())
}

fn locale_name(buffer: &[u16], length: i32) -> Option<String> {
    // The length counts the NUL, and is 0 on failure.
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    String::from_utf16(buffer.get(..length)?).ok()
}

/// The locale of a Windows language ID, as a string table resource is tagged with. `None` for a neutral one.
fn language_id_locale(language: u16) -> Option<LanguageIdentifier> {
    if matches!(language & PRIMARY_LANGUAGE_MASK, LANG_NEUTRAL | LANG_INVARIANT) {
        return None;
    }
    let mut buffer = [0u16; LOCALE_NAME_LENGTH];
    let length = unsafe { LCIDToLocaleName(u32::from(language), Some(&mut buffer), LOCALE_ALLOW_NEUTRAL_NAMES) };
    parse_locale(&locale_name(&buffer, length)?)
}

/// The Windows user's locale name.
pub(crate) fn user_locale() -> Option<String> {
    let mut buffer = [0u16; LOCALE_NAME_LENGTH];
    let length = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    locale_name(&buffer, length)
}

/// The OpenZT setting, else the language DLL's language, else the Windows user's locale, else en-US.
pub(crate) fn choose_locale(setting: Option<&str>, dll_language: Option<u16>, user_locale: Option<&str>) -> LanguageIdentifier {
    let setting = setting.filter(|tag| !tag.trim().is_empty()).and_then(|tag| {
        let locale = parse_locale(tag);
        if locale.is_none() {
            warn!("Language setting `{tag}` is not a locale, ignoring it");
        }
        locale
    });
    setting.or_else(|| dll_language.and_then(language_id_locale)).or_else(|| user_locale.and_then(parse_locale)).unwrap_or_else(en_us)
}

/// Those of `available` to try for `requested`, in order: itself, the same language elsewhere, the mod's default, en-US.
pub(super) fn fallback_chain(requested: &LanguageIdentifier, default_locale: &LanguageIdentifier, available: &[&LanguageIdentifier]) -> Vec<LanguageIdentifier> {
    let mut relatives: Vec<&LanguageIdentifier> = available.iter().copied().filter(|locale| locale.language == requested.language).collect();
    // The same script first, then the language without a region.
    relatives.sort_by_key(|locale| (locale.script != requested.script, locale.region.is_some(), locale.to_string()));

    let en_us = en_us();
    let mut chain = Vec::new();
    for locale in std::iter::once(requested).chain(relatives).chain([default_locale, &en_us]) {
        if available.contains(&locale) && !chain.contains(locale) {
            chain.push(locale.clone());
        }
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locale(tag: &str) -> LanguageIdentifier {
        tag.parse().unwrap()
    }

    #[test]
    fn test_choice_order() {
        let german = Some(0x0407);
        assert_eq!(choose_locale(Some("fr-CA"), german, Some("it-IT")), locale("fr-CA"));
        assert_eq!(choose_locale(Some("pt_br"), None, None), locale("pt-BR"));
        assert_eq!(choose_locale(None, german, Some("it-IT")), locale("de-DE"));
        assert_eq!(choose_locale(Some(" "), german, None), locale("de-DE"));
        assert_eq!(choose_locale(Some("??"), None, Some("it-IT")), locale("it-IT"));
        assert_eq!(choose_locale(None, None, None), locale("en-US"));
    }

    #[test]
    fn test_language_ids() {
        assert_eq!(language_id_locale(0x0409), Some(locale("en-US")));
        assert_eq!(language_id_locale(0x040c), Some(locale("fr-FR")));
        assert_eq!(language_id_locale(0x0007), Some(locale("de")));
        // Neutral, "user default", "system default" and invariant name no language.
        for language in [0x0000, 0x0400, 0x0800, 0x007f] {
            assert_eq!(language_id_locale(language), None, "{language:#x}");
        }
    }

    #[test]
    fn test_user_locale_is_a_locale() {
        assert!(user_locale().as_deref().and_then(parse_locale).is_some());
    }

    #[test]
    fn test_fallback_prefers_the_same_script() {
        let available = ["zh-Hans-CN", "zh-Hant-HK", "zh", "de", "de-DE", "de-CH", "en-US"].map(locale);
        let available: Vec<&LanguageIdentifier> = available.iter().collect();
        let chain = |requested: &str| fallback_chain(&locale(requested), &locale("en-US"), &available);
        assert_eq!(chain("zh-Hant-TW"), ["zh-Hant-HK", "zh", "zh-Hans-CN", "en-US"].map(locale));
        assert_eq!(chain("de-CH"), ["de-CH", "de", "de-DE", "en-US"].map(locale));
        assert_eq!(chain("ja-JP"), ["en-US"].map(locale));
    }
}
