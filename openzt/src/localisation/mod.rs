//! Text that OpenZT mods ship as Project Fluent files, one set of bundles per mod. The design is in
//! `orchestrator/plans/fluent-localisation-plan.md`.

mod bundles;
pub(crate) mod game;
pub(crate) mod locale;
pub(crate) mod specifiers;

use std::collections::HashMap;

use encoding_rs::Encoding;
pub(crate) use fluent_bundle::FluentArgs;
use unic_langid::LanguageIdentifier;

use bundles::ModBundles;
pub(crate) use specifiers::Argument;
use specifiers::{arguments, takes_one_string_in_build_string};

/// Whether `name` is a Fluent identifier: `[a-zA-Z][a-zA-Z0-9_-]*`.
pub(crate) fn is_identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Whether `path`, within a mod, is one of its `locales/<tag>/**.ftl` files.
pub(crate) fn is_locale_file(path: &str) -> bool {
    bundles::locale_directory(path).is_some()
}

/// `@message`, `@message.attribute` or `@mod:message[.attribute]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reference<'a> {
    /// `None` for the mod the reference is written in.
    pub mod_id: Option<&'a str>,
    pub message: &'a str,
    pub attribute: Option<&'a str>,
}

impl<'a> Reference<'a> {
    /// `None` if `text` is not a reference.
    pub(crate) fn parse(text: &'a str) -> Option<Self> {
        let body = text.strip_prefix('@')?;
        let (mod_id, path) = match body.split_once(':') {
            Some((mod_id, path)) => (Some(mod_id), path),
            None => (None, body),
        };
        let (message, attribute) = match path.split_once('.') {
            Some((message, attribute)) => (message, Some(attribute)),
            None => (path, None),
        };
        let valid = mod_id.is_none_or(|id| !id.is_empty()) && is_identifier(message) && attribute.is_none_or(is_identifier);
        valid.then_some(Self { mod_id, message, attribute })
    }
}

/// The messages of every mod, in the locale the game is played in.
pub(crate) struct Localisation {
    locale: LanguageIdentifier,
    mods: HashMap<String, ModBundles>,
}

impl Localisation {
    pub(crate) fn new(locale: LanguageIdentifier) -> Self {
        Self { locale, mods: HashMap::new() }
    }

    /// Loads the `locales/<tag>/*.ftl` entries of `files` (paths within the mod; others are ignored), replacing anything
    /// loaded for `mod_id` before. Text the game's `encoding` can't hold is reported for the locales this game can show.
    /// Returns what the mod's author should be told.
    pub(crate) fn add_mod<'a>(
        &mut self,
        mod_id: &str,
        default_locale: Option<&str>,
        files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
        encoding: &'static Encoding,
    ) -> Vec<String> {
        let (bundles, warnings) = ModBundles::load(&self.locale, default_locale, files, encoding);
        self.mods.insert(mod_id.to_string(), bundles);
        warnings.into_iter().map(|warning| format!("mod `{mod_id}`: {warning}")).collect()
    }

    pub(crate) fn has_mod(&self, mod_id: &str) -> bool {
        self.mods.contains_key(mod_id)
    }

    /// The message or attribute from the first locale of the fallback chain that has it.
    pub(crate) fn format(&self, mod_id: &str, message: &str, attribute: Option<&str>, args: Option<&FluentArgs>) -> Option<String> {
        self.mods.get(mod_id)?.format(message, attribute, args)
    }

    /// The text a reference written in `current_mod` stands for, or the reference itself if nothing has it.
    pub(crate) fn resolve(&self, current_mod: &str, reference: &str, args: Option<&FluentArgs>) -> String {
        Reference::parse(reference)
            .and_then(|parsed| self.format(parsed.mod_id.unwrap_or(current_mod), parsed.message, parsed.attribute, args))
            .unwrap_or_else(|| reference.to_string())
    }

    /// Like [`Self::resolve`] where the game reads the `variant` of a message: the attribute of that name if the message
    /// has one, else its value. A reference to an attribute stands for that attribute.
    pub(crate) fn resolve_variant(&self, current_mod: &str, reference: &str, variant: &str) -> String {
        match Reference::parse(reference) {
            Some(Reference { mod_id, message, attribute: None }) => self
                .mods
                .get(mod_id.unwrap_or(current_mod))
                .and_then(|bundles| bundles.format_variant(message, variant))
                .unwrap_or_else(|| reference.to_string()),
            _ => self.resolve(current_mod, reference, None),
        }
    }

    /// For a caller that passes arguments: the message `reference` stands for, formatted with them. `None` when the
    /// game's own loader already has the text, which then takes its `%s` from the caller.
    pub(crate) fn resolve_with_arguments(&self, current_mod: &str, reference: &str, variant: Option<&str>, args: &FluentArgs) -> Option<String> {
        let Reference { mod_id, message, attribute } = Reference::parse(reference)?;
        let variant = variant.filter(|_| attribute.is_none());
        self.mods.get(mod_id.unwrap_or(current_mod))?.format_with_arguments(message, attribute, variant, args)
    }

    /// The `.gender` of the message `reference` stands for.
    pub(crate) fn gender(&self, current_mod: &str, reference: &str) -> Option<String> {
        let Reference { mod_id, message, attribute } = Reference::parse(reference)?;
        self.mods.get(mod_id.unwrap_or(current_mod))?.gender(message, attribute)
    }

    /// For a reference whose text the game shows as it is: locales where the message needs arguments stop serving it,
    /// and a reference nothing can serve is reported.
    pub(crate) fn check_reference(&mut self, current_mod: &str, reference: &str) -> Vec<String> {
        let mut warnings = Vec::new();
        if let Some(Reference { mod_id, message, attribute }) = Reference::parse(reference) {
            let mod_id = mod_id.unwrap_or(current_mod);
            if let Some(bundles) = self.mods.get_mut(mod_id) {
                let mut found = bundles.require(message, attribute, |_| None);
                if attribute.is_none() {
                    for variant in ["long", "the"] {
                        found.extend(bundles.require(message, Some(variant), |_| None));
                    }
                }
                // The caller names the mod the reference is written in.
                let owner = if mod_id == current_mod { String::new() } else { format!("mod `{mod_id}`: ") };
                warnings.extend(found.into_iter().map(|warning| format!("{owner}{warning}")));
            }
            if self.format(mod_id, message, attribute, None).is_some() {
                return warnings;
            }
        }
        warnings.push(format!("`{reference}` does not name a message that needs no arguments, so the game shows it as written"));
        warnings
    }

    /// For a message the game reads itself: it must resolve without arguments and take `expected` from the game's
    /// `sprintf`. A locale where it doesn't is reported and no longer serves it.
    pub(crate) fn require(&mut self, mod_id: &str, message: &str, attribute: Option<&str>, expected: &[Argument]) -> Vec<String> {
        self.require_text(mod_id, message, attribute, |text| match arguments(text) {
            Ok(found) if found == expected => None,
            Ok(found) => Some(format!("its `%` specifiers take {found:?}, the game passes {expected:?}")),
            Err(sequence) => Some(format!("`{sequence}` is not a `%` specifier (write `%%` for a percent sign)")),
        })
    }

    /// [`Self::require`] for a food type's name, which the game formats with `BFApp::buildString` and one string.
    pub(crate) fn require_food_name(&mut self, mod_id: &str, message: &str, attribute: Option<&str>) -> Vec<String> {
        self.require_text(mod_id, message, attribute, |text| {
            (!takes_one_string_in_build_string(text)).then(|| "a food name needs one `%s`, for how full the food is".to_string())
        })
    }

    fn require_text(&mut self, mod_id: &str, message: &str, attribute: Option<&str>, problem: impl Fn(&str) -> Option<String>) -> Vec<String> {
        let Some(bundles) = self.mods.get_mut(mod_id) else {
            return Vec::new();
        };
        bundles.require(message, attribute, problem).into_iter().map(|warning| format!("mod `{mod_id}`: {warning}")).collect()
    }
}

#[cfg(test)]
mod tests {
    use encoding_rs::{UTF_8, WINDOWS_1252};

    use super::*;

    const fn assert_send_sync<T: Send + Sync>() {}
    const _: () = assert_send_sync::<Localisation>();

    fn localisation(locale: &str, default_locale: Option<&str>, files: &[(&str, &str)]) -> (Localisation, Vec<String>) {
        let mut localisation = Localisation::new(locale.parse().unwrap());
        let warnings = localisation.add_mod("a.mod", default_locale, files.iter().map(|(path, text)| (*path, text.as_bytes())), WINDOWS_1252);
        (localisation, warnings)
    }

    fn format(localisation: &Localisation, message: &str) -> Option<String> {
        localisation.format("a.mod", message, None, None)
    }

    #[test]
    fn test_parse_reference() {
        let reference = |mod_id, message, attribute| Some(Reference { mod_id, message, attribute });
        assert_eq!(Reference::parse("@red-panda"), reference(None, "red-panda", None));
        assert_eq!(Reference::parse("@red-panda.help"), reference(None, "red-panda", Some("help")));
        assert_eq!(Reference::parse("@other.mod:snow-leopard"), reference(Some("other.mod"), "snow-leopard", None));
        assert_eq!(Reference::parse("@other.mod:snow-leopard.help"), reference(Some("other.mod"), "snow-leopard", Some("help")));
        for text in ["red-panda", "@", "@:x", "@9lives", "@a.b.c", "@a b", "@mod:"] {
            assert_eq!(Reference::parse(text), None, "{text}");
        }
    }

    #[test]
    fn test_messages_and_attributes() {
        let (localisation, warnings) = localisation(
            "de-DE",
            None,
            &[("locales/de-DE/animals.ftl", "red-panda = Roter Panda\r\n    .help =\r\n        Ein scheuer\r\n        Kletterer.\r\n")],
        );
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(localisation.resolve("a.mod", "@red-panda", None), "Roter Panda");
        assert_eq!(localisation.resolve("a.mod", "@red-panda.help", None), "Ein scheuer\nKletterer.");
        assert_eq!(localisation.resolve("other", "@a.mod:red-panda", None), "Roter Panda");
    }

    #[test]
    fn test_fallback_chain() {
        let files = [
            ("locales/de-AT/a.ftl", "exact = de-AT"),
            ("locales/de-DE/a.ftl", "exact = de-DE\nregion = de-DE"),
            ("locales/fr-FR/a.ftl", "exact = fr-FR\nregion = fr-FR\ndefault = fr-FR"),
            ("locales/en-US/a.ftl", "exact = en-US\nregion = en-US\ndefault = en-US\nenglish = en-US\n    .help = help"),
            ("locales/it-IT/a.ftl", "unreachable = it-IT"),
        ];
        let (localisation, warnings) = localisation("de-AT", Some("fr-FR"), &files);
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(format(&localisation, "exact").as_deref(), Some("de-AT"));
        assert_eq!(format(&localisation, "region").as_deref(), Some("de-DE"));
        assert_eq!(format(&localisation, "default").as_deref(), Some("fr-FR"));
        assert_eq!(format(&localisation, "english").as_deref(), Some("en-US"));
        assert_eq!(localisation.resolve("a.mod", "@english.help", None), "help");
        assert_eq!(format(&localisation, "unreachable"), None);
        assert_eq!(localisation.resolve("a.mod", "@unreachable", None), "@unreachable");
        assert_eq!(localisation.resolve("a.mod", "@no.such:mod", None), "@no.such:mod");
    }

    #[test]
    fn test_missing_attribute_falls_back() {
        let files = [("locales/de-DE/a.ftl", "panda = Panda"), ("locales/en-US/a.ftl", "panda = Panda\n    .help = Shy.\nonly-help =\n    .help = Help.")];
        let (localisation, _) = localisation("de-DE", None, &files);
        assert_eq!(localisation.resolve("a.mod", "@panda.help", None), "Shy.");
        assert_eq!(localisation.resolve("a.mod", "@only-help", None), "@only-help");
    }

    #[test]
    fn test_arguments_plurals_and_no_isolation_marks() {
        let ftl = "born = { $name } had { $count ->\n    [one] a cub\n   *[other] { $count } cubs\n}.";
        let (localisation, warnings) = localisation("en-GB", None, &[("locales/en-GB/a.ftl", ftl)]);
        assert_eq!(warnings, Vec::<String>::new());
        let mut args = FluentArgs::new();
        args.set("name", "Mei");
        args.set("count", 1);
        assert_eq!(localisation.format("a.mod", "born", None, Some(&args)).as_deref(), Some("Mei had a cub."));
        args.set("count", 3);
        assert_eq!(localisation.format("a.mod", "born", None, Some(&args)).as_deref(), Some("Mei had 3 cubs."));
    }

    #[test]
    fn test_resolve_with_arguments() {
        let files = [
            (
                "locales/de-DE/a.ftl",
                "gift = Spende: { $money }\nplain = Spende: %s\nsold = { $species-gender ->\n    [masculine] Der\n   *[other] Das\n} { $species }\n    .long = Lang: { $species }",
            ),
            ("locales/en-US/a.ftl", "gift = Gift of { $money }\nplain = Gift: { $money }\nwho = { $name }\nbroken = { $money } { missing }"),
        ];
        let (mut localisation, _) = localisation("de-DE", None, &files);
        let mut args = FluentArgs::new();
        args.set("money", "$5");
        args.set("species", "Panda");
        args.set("species-gender", "masculine");
        let resolve = |localisation: &Localisation, reference, variant| localisation.resolve_with_arguments("a.mod", reference, variant, &args);

        assert_eq!(resolve(&localisation, "@gift", None).as_deref(), Some("Spende: $5"));
        assert_eq!(resolve(&localisation, "@sold", None).as_deref(), Some("Der Panda"));
        assert_eq!(resolve(&localisation, "@sold", Some("long")).as_deref(), Some("Lang: Panda"));
        // The locale that serves it needs no arguments, so the game's `%s` is filled instead.
        assert_eq!(resolve(&localisation, "@plain", None), None);
        // Nothing gives `$name` or the message it refers to.
        assert_eq!(resolve(&localisation, "@who", None), None);
        assert_eq!(resolve(&localisation, "@broken", None), None);
        assert_eq!(resolve(&localisation, "@nothing", None), None);

        // Rejected for the game's own loader, still served with arguments.
        assert_eq!(localisation.check_reference("a.mod", "@gift").len(), 3);
        assert_eq!(localisation.resolve("a.mod", "@gift", None), "@gift");
        assert_eq!(localisation.resolve_with_arguments("a.mod", "@gift", None, &args).as_deref(), Some("Spende: $5"));

        // Unfit text is not served to either: the next locale's stands in.
        assert_eq!(localisation.require("a.mod", "plain", None, &[]).len(), 2);
        assert_eq!(localisation.resolve_with_arguments("a.mod", "@plain", None, &args).as_deref(), Some("Gift: $5"));
    }

    #[test]
    fn test_gender_is_that_of_the_locale_shown() {
        let files = [
            ("locales/de-DE/a.ftl", "panda = Panda\n    .gender = masculine\nwolf = Wolf"),
            ("locales/en-US/a.ftl", "wolf = Wolf\n    .gender = neuter\nyak = Yak\n    .gender = neuter"),
        ];
        let (localisation, _) = localisation("de-DE", None, &files);
        assert_eq!(localisation.gender("a.mod", "@panda").as_deref(), Some("masculine"));
        assert_eq!(localisation.gender("a.mod", "@wolf"), None);
        assert_eq!(localisation.gender("other", "@a.mod:yak").as_deref(), Some("neuter"));
        assert_eq!(localisation.gender("a.mod", "Panda"), None);
    }

    #[test]
    fn test_files_of_a_locale_share_a_bundle() {
        let files = [
            ("locales/en-US/b.ftl", "panda = second\nleopard = Leopard { panda }"),
            ("Locales\\en-us\\a.FTL", "\u{feff}panda = first"),
            ("locales/en-US/notes.txt", "panda = not read"),
            ("meta.toml", "panda = not read"),
        ];
        let (localisation, warnings) = localisation("en-US", None, &files);
        assert_eq!(format(&localisation, "panda").as_deref(), Some("first"));
        assert_eq!(format(&localisation, "leopard").as_deref(), Some("Leopard first"));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("a.mod") && warnings[0].contains("b.ftl") && warnings[0].contains("panda"), "{warnings:?}");
    }

    #[test]
    fn test_bad_input_is_reported_and_the_rest_loads() {
        let files = [("locales/en-US/a.ftl", "good = Good\nbad = { }\nalso = Also"), ("locales/!!/a.ftl", "x = y")];
        let (localisation, warnings) = localisation("en-US", Some("??"), &files);
        assert_eq!(format(&localisation, "good").as_deref(), Some("Good"));
        assert_eq!(format(&localisation, "also").as_deref(), Some("Also"));
        assert_eq!(format(&localisation, "bad"), None);
        assert!(warnings.iter().any(|w| w.contains("default_locale")), "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("locales/!!/a.ftl")), "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("locales/en-US/a.ftl line 2")), "{warnings:?}");
    }

    #[test]
    fn test_unencodable_characters_are_reported_for_reachable_locales() {
        let files = [
            (
                "locales/en-US/a.ftl",
                "# Łódź in a comment\nfine = Café\ncity = Łódź\n    .help = { \"\\u0119\" }\n-term = ő\nplural = { $n ->\n   *[other] ź\n}",
            ),
            ("locales/ru-RU/a.ftl", "city = Лодзь"),
        ];
        let (_, warnings) = localisation("en-US", None, &files);
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        for (warning, expected) in warnings.iter().zip([["`city`", "Łź"], ["`city.help`", "ę"], ["`-term`", "ő"], ["`plural`", "ź"]]) {
            assert!(expected.iter().all(|part| warning.contains(part)), "{warning}");
        }

        let mut utf8 = Localisation::new("en-US".parse().unwrap());
        assert_eq!(utf8.add_mod("a.mod", None, files.iter().map(|(path, text)| (*path, text.as_bytes())), UTF_8), Vec::<String>::new());
    }

    #[test]
    fn test_variant_prefers_the_locale_over_the_attribute() {
        let files = [
            ("locales/de-DE/a.ftl", "panda = Panda\n    .help = Scheu.\nwald = Wald\n    .long = Ein Wald."),
            ("locales/en-US/a.ftl", "panda = Panda (en)\n    .long = A panda.\nforest = Forest\n    .long = A forest."),
        ];
        let (localisation, warnings) = localisation("de-DE", None, &files);
        assert_eq!(warnings, Vec::<String>::new());
        let long = |reference| localisation.resolve_variant("a.mod", reference, "long");
        assert_eq!(long("@panda"), "Panda");
        assert_eq!(long("@wald"), "Ein Wald.");
        assert_eq!(long("@forest"), "A forest.");
        assert_eq!(long("@a.mod:panda.help"), "Scheu.");
        assert_eq!(long("@nothing"), "@nothing");
    }

    #[test]
    fn test_check_reference() {
        let files = [
            ("locales/de-DE/a.ftl", "hello = Hallo { $who }\nrate = 100% sicher\npanda = Panda\n    .long = { $n }"),
            ("locales/en-US/a.ftl", "hello = Hello\nneeds = { $who }"),
        ];
        let (mut localisation, _) = localisation("de-DE", None, &files);
        let check = |localisation: &mut Localisation, reference| localisation.check_reference("a.mod", reference);

        let warnings = check(&mut localisation, "@hello");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("de-DE") && warnings[0].contains("`hello`"), "{warnings:?}");
        assert_eq!(localisation.resolve("a.mod", "@hello", None), "Hello");

        // Not a format, so a percent sign is just text.
        assert_eq!(check(&mut localisation, "@rate"), Vec::<String>::new());
        assert_eq!(check(&mut localisation, "@panda").len(), 1);
        assert_eq!(localisation.resolve_variant("a.mod", "@panda", "long"), "Panda");

        for (reference, count) in [("@needs", 2), ("@nothing", 1), ("@other:hello", 1), ("@panda.help", 1), ("@9", 1)] {
            let warnings = check(&mut localisation, reference);
            assert_eq!(warnings.len(), count, "{reference}: {warnings:?}");
            assert!(warnings.last().unwrap().contains(reference), "{warnings:?}");
        }
    }

    #[test]
    fn test_require_food_name() {
        let files = [("locales/de-DE/a.ftl", "chow = Futter\nmeat = Fleisch %s"), ("locales/en-US/a.ftl", "chow = Chow %s\nmeat = Meat")];
        let (mut localisation, _) = localisation("de-DE", None, &files);

        let warnings = localisation.require_food_name("a.mod", "chow", None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("a.mod") && warnings[0].contains("`chow` for de-DE"), "{warnings:?}");
        assert_eq!(format(&localisation, "chow").as_deref(), Some("Chow %s"));

        assert_eq!(localisation.require_food_name("a.mod", "meat", None).len(), 1);
        assert_eq!(format(&localisation, "meat").as_deref(), Some("Fleisch %s"));
    }

    #[test]
    fn test_require_skips_locales_with_the_wrong_specifiers() {
        let files = [
            ("locales/de-DE/a.ftl", "hungry = Hunger hat %d\nneeds = %s { $who }\nplain = 100% sicher\nok = %s hat Hunger"),
            ("locales/en-US/a.ftl", "hungry = %s is hungry\nneeds = %s needs\nplain = Sure\nok = %s is hungry"),
        ];
        let (mut localisation, _) = localisation("de-DE", None, &files);
        let string = [Argument::String];

        let warnings = localisation.require("a.mod", "hungry", None, &string);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("de-DE") && warnings[0].contains("hungry"), "{warnings:?}");
        assert_eq!(format(&localisation, "hungry").as_deref(), Some("%s is hungry"));

        assert_eq!(localisation.require("a.mod", "needs", None, &string).len(), 1);
        assert_eq!(format(&localisation, "needs").as_deref(), Some("%s needs"));

        assert_eq!(localisation.require("a.mod", "plain", None, &[]).len(), 1);
        assert_eq!(format(&localisation, "plain").as_deref(), Some("Sure"));

        assert_eq!(localisation.require("a.mod", "ok", None, &string), Vec::<String>::new());
        assert_eq!(format(&localisation, "ok").as_deref(), Some("%s hat Hunger"));

        // No locale fits: the reference shows rather than text that would break the game's `sprintf`.
        assert_eq!(localisation.require("a.mod", "ok", None, &[Argument::Int]).len(), 2);
        assert_eq!(localisation.resolve("a.mod", "@ok", None), "@ok");
    }
}
