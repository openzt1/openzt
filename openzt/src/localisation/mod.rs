//! Text that OpenZT mods ship as Project Fluent files, one set of bundles per mod. The design is in
//! `orchestrator/plans/fluent-localisation-plan.md`.

mod bundles;
pub(crate) mod game;
pub(crate) mod locale;
pub(crate) mod specifiers;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use encoding_rs::Encoding;
pub(crate) use fluent_bundle::FluentArgs;
use unic_langid::LanguageIdentifier;

use bundles::{entry_name, ModBundles, Problem};
use specifiers::takes_one_string_in_build_string;

/// Whether `name` is a Fluent identifier: `[a-zA-Z][a-zA-Z0-9_-]*`.
pub(crate) fn is_identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Registers the console commands for mod authors.
pub(crate) fn init() {
    game::init();
}

/// Whether `path`, within a mod, is a `.ftl` file under `locales/`, read or not.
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

/// [`ModBundles::require`], with each locale it stops worded by what each reader will get.
fn require(bundles: &mut ModBundles, message: &str, attribute: Option<&str>, variant: bool, problem: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let found = bundles.require(message, attribute, problem);
    let name = entry_name(message, attribute);
    let instead = match bundles.served_from(message, attribute, variant) {
        Some(locale) => format!("the {locale} text is used"),
        None => "the reference is shown as written".to_string(),
    };
    found
        .into_iter()
        .map(|(locale, problem)| match problem {
            Problem::NeedsArguments(variables) => format!(
                "`{name}` for {locale} takes {}, so only text OpenZT passes that to shows it; where the game reads it itself, {instead}",
                variables.join(" and ")
            ),
            Problem::Unfit(problem) => format!("`{name}` for {locale} is not used, and {instead}: {problem}"),
        })
        .collect()
}

/// A check made of a mod's messages, kept to be run again when its files are replaced.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Check {
    /// A text in `field` of `current_mod` that the game shows as it is.
    Shown { current_mod: String, field: String, reference: String },
    FoodName { mod_id: String, message: String, attribute: Option<String> },
}

impl Check {
    /// The mod whose messages are checked.
    fn target(&self) -> Option<&str> {
        match self {
            Check::Shown { current_mod, reference, .. } => Reference::parse(reference).map(|reference| reference.mod_id.unwrap_or(current_mod)),
            Check::FoodName { mod_id, .. } => Some(mod_id),
        }
    }
}

/// The messages of every mod, in the locale the game is played in.
pub(crate) struct Localisation {
    locale: LanguageIdentifier,
    mods: HashMap<String, ModBundles>,
    checks: BTreeSet<Check>,
}

impl Localisation {
    pub(crate) fn new(locale: LanguageIdentifier) -> Self {
        Self { locale, mods: HashMap::new(), checks: BTreeSet::new() }
    }

    pub(crate) fn locale(&self) -> &LanguageIdentifier {
        &self.locale
    }

    /// Loads the `locales/<tag>/*.ftl` entries of `files` (paths within the mod; others are ignored), replacing anything
    /// loaded for `mod_id` before and checking again what was checked of it. Text the game's `encoding` can't hold is
    /// reported for the locales this game can show. Returns what the mod's author should be told.
    pub(crate) fn add_mod<'a>(
        &mut self,
        mod_id: &str,
        default_locale: Option<&str>,
        files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
        encoding: &'static Encoding,
    ) -> Vec<String> {
        let (bundles, warnings) = ModBundles::load(&self.locale, default_locale, files, encoding);
        self.mods.insert(mod_id.to_string(), bundles);
        let mut warnings: Vec<String> = warnings.into_iter().map(|warning| format!("mod `{mod_id}`: {warning}")).collect();
        let again: Vec<Check> = self.checks.iter().filter(|check| check.target() == Some(mod_id)).cloned().collect();
        for check in again {
            warnings.extend(match check {
                Check::Shown { current_mod, field, reference } => self.check_reference(&current_mod, &field, &reference),
                Check::FoodName { mod_id, message, attribute } => self.require_food_name(&mod_id, &message, attribute.as_deref()),
            });
        }
        warnings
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

    /// For a reference in `field` whose text the game shows as it is: locales where the message needs arguments stop
    /// serving it, and a reference nothing can serve is reported.
    pub(crate) fn check_reference(&mut self, current_mod: &str, field: &str, reference: &str) -> Vec<String> {
        self.checks.insert(Check::Shown { current_mod: current_mod.to_string(), field: field.to_string(), reference: reference.to_string() });
        let problems = self.problems_showing(current_mod, reference);
        problems.into_iter().map(|problem| format!("mod `{current_mod}`, `{field}`: {problem}")).collect()
    }

    fn problems_showing(&mut self, current_mod: &str, reference: &str) -> Vec<String> {
        let mut warnings = Vec::new();
        if let Some(Reference { mod_id, message, attribute }) = Reference::parse(reference) {
            let mod_id = mod_id.unwrap_or(current_mod);
            if let Some(bundles) = self.mods.get_mut(mod_id) {
                // The caller names the mod the reference is written in.
                let owner = if mod_id == current_mod { String::new() } else { format!("mod `{mod_id}`: ") };
                let found = require(bundles, message, attribute, false, |_| None);
                let explained = !found.is_empty();
                warnings.extend(found);
                if attribute.is_none() {
                    for variant in ["long", "the"] {
                        warnings.extend(require(bundles, message, Some(variant), true, |_| None));
                    }
                }
                warnings = warnings.into_iter().map(|warning| format!("{owner}{warning}")).collect();
                if bundles.served_from(message, attribute, false).is_some() {
                    return warnings;
                }
                if bundles.takes_arguments(message, attribute) {
                    if !explained {
                        warnings.push(format!("`{reference}` takes arguments, so only text OpenZT passes them to shows its message; where the game reads it itself, it is shown as written"));
                    }
                    return warnings;
                }
            }
        }
        warnings.push(format!("`{reference}` does not name a message the game can use, so it is shown as written"));
        warnings
    }

    /// For a food type's name, which the game formats with `BFApp::buildString` and one string: a locale whose message
    /// needs arguments, or doesn't take that string, is reported and no longer serves it.
    pub(crate) fn require_food_name(&mut self, mod_id: &str, message: &str, attribute: Option<&str>) -> Vec<String> {
        self.checks.insert(Check::FoodName { mod_id: mod_id.to_string(), message: message.to_string(), attribute: attribute.map(str::to_string) });
        let Some(bundles) = self.mods.get_mut(mod_id) else {
            return Vec::new();
        };
        let found = require(bundles, message, attribute, false, |text| {
            (!takes_one_string_in_build_string(text)).then(|| "a food name needs one `%s`, for how full the food is".to_string())
        });
        found.into_iter().map(|warning| format!("mod `{mod_id}`: {warning}")).collect()
    }

    /// A line per mod and locale naming the entries that locale lacks, of those its mod's other locales have and those
    /// the mods' texts refer to. `.gender` is only needed where a language's grammar asks for it, so it isn't expected.
    pub(crate) fn missing_entries(&self, only: Option<&str>) -> Vec<String> {
        let mut referred: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for check in &self.checks {
            let Check::Shown { current_mod, reference, .. } = check else { continue };
            let Some(Reference { mod_id, message, attribute }) = Reference::parse(reference) else { continue };
            referred.entry(mod_id.unwrap_or(current_mod)).or_default().insert(entry_name(message, attribute));
        }
        let mod_ids: BTreeSet<&str> =
            self.mods.keys().map(String::as_str).chain(referred.keys().copied()).filter(|&mod_id| only.is_none_or(|only| only == mod_id)).collect();

        let list = |entries: &mut dyn Iterator<Item = &String>| entries.map(String::as_str).collect::<Vec<_>>().join(", ");
        let mut lines = Vec::new();
        for mod_id in mod_ids {
            let mut wanted = referred.remove(mod_id).unwrap_or_default();
            let Some(bundles) = self.mods.get(mod_id) else {
                lines.push(format!("{mod_id}: not loaded, but referred to: {}", list(&mut wanted.iter())));
                continue;
            };
            let locales: Vec<_> = bundles.entries().collect();
            wanted.extend(locales.iter().flat_map(|(_, entries)| entries).filter(|entry| !entry.ends_with(".gender")).cloned());
            if locales.is_empty() && !wanted.is_empty() {
                lines.push(format!("{mod_id}: no .ftl files, missing {}", list(&mut wanted.iter())));
            }
            for (locale, entries) in locales {
                let missing = list(&mut wanted.difference(&entries));
                lines.push(match missing.as_str() {
                    "" => format!("{mod_id} {locale}: nothing missing"),
                    _ => format!("{mod_id} {locale}: missing {missing}"),
                });
            }
        }
        lines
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
                "gift = Spende: { $money }\nplain = Spende: %s\ntwice = %s und %s\nsold = { $species-gender ->\n    [masculine] Der\n   *[other] Das\n} { $species }\n    .long = Lang: { $species }",
            ),
            ("locales/en-US/a.ftl", "gift = Gift of { $money }\nplain = Gift: { $money }\ntwice = Gift: { $money }\nwho = { $name }\nbroken = { $money } { missing }"),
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
        assert_eq!(localisation.check_reference("a.mod", "field", "@gift").len(), 2);
        assert_eq!(localisation.resolve("a.mod", "@gift", None), "@gift");
        assert_eq!(localisation.resolve_with_arguments("a.mod", "@gift", None, &args).as_deref(), Some("Spende: $5"));

        // Unfit text is not served to either: the next locale's stands in.
        assert_eq!(localisation.require_food_name("a.mod", "twice", None).len(), 2);
        assert_eq!(localisation.resolve_with_arguments("a.mod", "@twice", None, &args).as_deref(), Some("Gift: $5"));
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
        let check = |localisation: &mut Localisation, reference| localisation.check_reference("a.mod", "field", reference);

        let warnings = check(&mut localisation, "@hello");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("de-DE") && warnings[0].contains("`hello`"), "{warnings:?}");
        assert_eq!(localisation.resolve("a.mod", "@hello", None), "Hello");

        // Not a format, so a percent sign is just text.
        assert_eq!(check(&mut localisation, "@rate"), Vec::<String>::new());
        assert_eq!(check(&mut localisation, "@panda").len(), 1);
        assert_eq!(localisation.resolve_variant("a.mod", "@panda", "long"), "Panda");

        for reference in ["@nothing", "@other:hello", "@panda.help", "@9"] {
            let warnings = check(&mut localisation, reference);
            assert_eq!(warnings.len(), 1, "{reference}: {warnings:?}");
            assert!(warnings[0].contains(reference) && warnings[0].contains("shown as written"), "{warnings:?}");
        }
    }

    #[test]
    fn test_warnings_say_who_gets_the_message_and_what_others_get() {
        let files = [
            ("locales/de-DE/a.ftl", "gift = { $money } von { $who }\nchow = { $fullness }\nbroken = { nowhere }\nfine = Gut"),
            ("locales/en-US/a.ftl", "chow = Chow\nbroken = Broken\nfine = { $who }"),
        ];
        let (mut localisation, _) = localisation("de-DE", None, &files);
        let mut check = |reference| localisation.check_reference("a.mod", "field", reference);
        let by_openzt = "so only text OpenZT passes that to shows it; where the game reads it itself,";

        assert_eq!(
            check("@gift"),
            [format!("mod `a.mod`, `field`: `gift` for de-DE takes $money and $who, {by_openzt} the reference is shown as written")]
        );
        // A second text naming it gets no second report of the locale, but is still told what it shows.
        assert_eq!(
            check("@gift"),
            ["mod `a.mod`, `field`: `@gift` takes arguments, so only text OpenZT passes them to shows its message; where the game reads it itself, it is shown as written"]
        );
        assert_eq!(check("@chow"), [format!("mod `a.mod`, `field`: `chow` for de-DE takes $fullness, {by_openzt} the en-US text is used")]);
        assert_eq!(check("@broken"), ["mod `a.mod`, `field`: `broken` for de-DE is not used, and the en-US text is used: Resolver error: Unknown message: nowhere"]);
        // en-US is behind a locale that serves everyone, so nothing is lost there.
        assert_eq!(check("@fine"), Vec::<String>::new());
        assert_eq!(localisation.resolve("a.mod", "@broken", None), "Broken");
    }

    #[test]
    fn test_loose_files_are_reported() {
        let files = [("locales/de-DE.ftl", "panda = Panda"), ("Locales\\animals.FTL", "yak = Yak"), ("locales/notes.txt", "x"), ("locales/en-US/a.ftl", "good = Good")];
        let (localisation, warnings) = localisation("de-DE", None, &files);
        assert_eq!(
            warnings,
            ["Locales\\animals.FTL", "locales/de-DE.ftl"]
                .map(|path| format!("mod `a.mod`: {path}: not read, as it is not in a locale's directory; move it to locales/<locale>/"))
        );
        assert_eq!(format(&localisation, "panda"), None);
        assert!(is_locale_file("locales/de-DE.ftl") && !is_locale_file("locales/notes.txt") && !is_locale_file("de-DE.ftl"));
    }

    #[test]
    fn test_replaced_files_are_checked_again() {
        let (mut localisation, _) = localisation("de-DE", None, &[("locales/de-DE/a.ftl", "chow = Futter")]);
        assert_eq!(localisation.check_reference("a.mod", "strings.sign", "@sign").len(), 1);
        assert_eq!(localisation.require_food_name("a.mod", "chow", None).len(), 1);

        let replace = |localisation: &mut Localisation, text: &str| {
            localisation.add_mod("a.mod", None, [("locales/de-DE/a.ftl", text.as_bytes())], WINDOWS_1252)
        };
        assert_eq!(replace(&mut localisation, "chow = Futter %s\nsign = Schild"), Vec::<String>::new());
        assert_eq!(format(&localisation, "sign").as_deref(), Some("Schild"));
        assert_eq!(format(&localisation, "chow").as_deref(), Some("Futter %s"));

        let warnings = replace(&mut localisation, "chow = Futter\nsign = { $who }");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.starts_with("mod `a.mod`, `strings.sign`: ")), "{warnings:?}");
        assert_eq!(format(&localisation, "chow"), None);

        // Another mod's files leave the checks of this one alone.
        assert_eq!(localisation.add_mod("b.mod", None, [], WINDOWS_1252), Vec::<String>::new());
    }

    #[test]
    fn test_missing_entries() {
        let files = [
            ("locales/de-DE/a.ftl", "panda = Panda\n    .gender = masculine\nhelp =\n    .long = Lang"),
            ("locales/en-US/a.ftl", "panda = Panda\n    .help = Shy.\nyak = Yak"),
        ];
        let (mut localisation, _) = localisation("de-DE", None, &files);
        localisation.add_mod("empty.mod", None, [], WINDOWS_1252);
        for reference in ["@nowhere", "@panda", "@b.mod:wolf", "@empty.mod:elk.help", "@9"] {
            localisation.check_reference("a.mod", "field", reference);
        }
        assert_eq!(
            localisation.missing_entries(None),
            [
                "a.mod de-DE: missing nowhere, panda.help, yak",
                "a.mod en-US: missing help.long, nowhere",
                "b.mod: not loaded, but referred to: wolf",
                "empty.mod: no .ftl files, missing elk.help",
            ]
        );
        assert_eq!(localisation.missing_entries(Some("b.mod")), ["b.mod: not loaded, but referred to: wolf"]);
        assert_eq!(localisation.missing_entries(Some("c.mod")), Vec::<String>::new());

        localisation.add_mod("a.mod", None, [("locales/en-US/a.ftl", "nowhere = x\npanda = Panda".as_bytes())], WINDOWS_1252);
        assert_eq!(localisation.missing_entries(Some("a.mod")), ["a.mod en-US: nothing missing"]);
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
}
