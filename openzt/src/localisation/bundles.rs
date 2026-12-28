//! The bundles of one mod.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use encoding_rs::Encoding;
use fluent_bundle::{concurrent::FluentBundle, FluentArgs, FluentError, FluentResource};
use fluent_syntax::{ast, unicode::unescape_unicode_to_string};
use tracing::warn;
use unic_langid::LanguageIdentifier;

use super::locale::{en_us, fallback_chain, parse_locale};
use crate::encoding_utils::decode_game_text;

pub(super) struct ModBundles {
    bundles: BTreeMap<LanguageIdentifier, FluentBundle<FluentResource>>,
    /// The locales to try, in order.
    chain: Vec<LanguageIdentifier>,
    /// `message[.attribute]` entries a locale must not serve.
    unfit: HashMap<LanguageIdentifier, HashSet<String>>,
    /// Entries a locale serves only to a caller that passes arguments.
    needs_arguments: HashMap<LanguageIdentifier, HashSet<String>>,
    /// The messages any locale defines.
    message_ids: BTreeSet<String>,
}

pub(super) fn entry_name(message: &str, attribute: Option<&str>) -> String {
    match attribute {
        Some(attribute) => format!("{message}.{attribute}"),
        None => message.to_string(),
    }
}

/// The locale directory of a `locales/<tag>/**.ftl` path, `None` for any other file.
pub(super) fn locale_directory(path: &str) -> Option<&str> {
    let mut parts = path.split(['/', '\\']);
    let root = parts.next()?;
    let directory = parts.next()?;
    let file_name = parts.next_back()?;
    let is_ftl = file_name.rsplit_once('.').is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("ftl"));
    (root.eq_ignore_ascii_case("locales") && is_ftl).then_some(directory)
}

impl ModBundles {
    pub(super) fn load<'a>(
        requested: &LanguageIdentifier,
        default_locale: Option<&str>,
        files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
        encoding: &'static Encoding,
    ) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();

        let default_locale = match default_locale {
            Some(tag) => parse_locale(tag).unwrap_or_else(|| {
                warnings.push(format!("default_locale `{tag}` is not a locale, using en-US"));
                en_us()
            }),
            None => en_us(),
        };

        // Sorted, so which of two definitions of a message wins doesn't depend on the archive.
        let mut files: Vec<(&str, &[u8])> = files.into_iter().collect();
        files.sort_by_key(|(path, _)| path.to_ascii_lowercase().replace('\\', "/"));

        let mut by_locale: BTreeMap<LanguageIdentifier, Vec<(&str, &[u8])>> = BTreeMap::new();
        for (path, data) in files {
            let Some(tag) = locale_directory(path) else { continue };
            match parse_locale(tag) {
                Some(locale) => by_locale.entry(locale).or_default().push((path, data)),
                None => warnings.push(format!("{path}: `{tag}` is not a locale")),
            }
        }

        let available: Vec<&LanguageIdentifier> = by_locale.keys().collect();
        let chain = fallback_chain(requested, &default_locale, &available);

        let mut bundles = BTreeMap::new();
        let mut message_ids = BTreeSet::new();
        for (locale, files) in by_locale {
            let mut bundle = FluentBundle::new_concurrent(vec![locale.clone()]);
            // The isolation marks can't be encoded for the game.
            bundle.set_use_isolating(false);
            bundle.add_builtins().expect("a new bundle has no functions");
            let shown = chain.contains(&locale);

            for (path, data) in files {
                let text = decode_game_text(data);
                let resource = FluentResource::try_new(text.trim_start_matches('\u{feff}').to_string()).unwrap_or_else(|(resource, errors)| {
                    for error in errors {
                        let line = resource.source()[..error.pos.start].matches('\n').count() + 1;
                        warnings.push(format!("{path} line {line}: {}", error.kind));
                    }
                    resource
                });
                message_ids.extend(resource.entries().filter_map(|entry| match entry {
                    ast::Entry::Message(message) => Some(message.id.name.to_string()),
                    _ => None,
                }));
                if shown {
                    report_unencodable(&resource, encoding, path, &mut warnings);
                }
                for error in bundle.add_resource(resource).err().into_iter().flatten() {
                    warnings.push(match error {
                        FluentError::Overriding { id, .. } => format!("{path}: `{id}` is already defined for {locale}, ignored"),
                        error => format!("{path}: {error}"),
                    });
                }
            }
            bundles.insert(locale, bundle);
        }

        (Self { bundles, chain, unfit: HashMap::new(), needs_arguments: HashMap::new(), message_ids }, warnings)
    }

    /// The `message[.attribute]` entries each locale has.
    pub(super) fn entries(&self) -> impl Iterator<Item = (&LanguageIdentifier, BTreeSet<String>)> {
        self.bundles.iter().map(|(locale, bundle)| {
            let mut entries = BTreeSet::new();
            for id in &self.message_ids {
                let Some(message) = bundle.get_message(id) else { continue };
                if message.value().is_some() {
                    entries.insert(id.clone());
                }
                entries.extend(message.attributes().map(|attribute| entry_name(id, Some(attribute.id()))));
            }
            (locale, entries)
        })
    }

    fn format_in(&self, locale: &LanguageIdentifier, message: &str, attribute: Option<&str>, args: Option<&FluentArgs>) -> Option<(String, Vec<FluentError>)> {
        let listed = |entries: &HashMap<LanguageIdentifier, HashSet<String>>| entries.get(locale).is_some_and(|entries| entries.contains(&entry_name(message, attribute)));
        if listed(&self.unfit) || (args.is_none() && listed(&self.needs_arguments)) {
            return None;
        }
        self.format_entry(locale, message, attribute, args)
    }

    fn format_entry(&self, locale: &LanguageIdentifier, message: &str, attribute: Option<&str>, args: Option<&FluentArgs>) -> Option<(String, Vec<FluentError>)> {
        let bundle = self.bundles.get(locale)?;
        let message = bundle.get_message(message)?;
        let pattern = match attribute {
            Some(attribute) => message.get_attribute(attribute)?.value(),
            None => message.value()?,
        };
        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, args, &mut errors).into_owned();
        Some((text, errors))
    }

    pub(super) fn format(&self, message: &str, attribute: Option<&str>, args: Option<&FluentArgs>) -> Option<String> {
        self.chain.iter().find_map(|locale| {
            let (text, errors) = self.format_in(locale, message, attribute, args)?;
            if !errors.is_empty() {
                warn!("Formatting `{}` for {locale}: {errors:?}", entry_name(message, attribute));
            }
            Some(text)
        })
    }

    /// The `variant` attribute or the value of the message, from the first locale that has either: its value is preferred
    /// over another language's attribute.
    pub(super) fn format_variant(&self, message: &str, variant: &str) -> Option<String> {
        self.chain.iter().find_map(|locale| {
            let (text, errors) = self.format_in(locale, message, Some(variant), None).or_else(|| self.format_in(locale, message, None, None))?;
            if !errors.is_empty() {
                warn!("Formatting `{message}` for {locale}: {errors:?}");
            }
            Some(text)
        })
    }

    /// The message formatted with `args`, from the first locale where it asks for arguments and gets all it asks for.
    /// `None` if a locale needing none comes first: the game's loader serves that one. With a `variant`, a locale's
    /// attribute of that name stands in for the value, as in [`Self::format_variant`].
    pub(super) fn format_with_arguments(&self, message: &str, attribute: Option<&str>, variant: Option<&str>, args: &FluentArgs) -> Option<String> {
        for locale in &self.chain {
            let attribute = variant.filter(|&variant| self.format_entry(locale, message, Some(variant), None).is_some()).or(attribute);
            let unfit = self.unfit.get(locale).is_some_and(|unfit| unfit.contains(&entry_name(message, attribute)));
            let Some((_, errors)) = self.format_entry(locale, message, attribute, None).filter(|_| !unfit) else { continue };
            if errors.is_empty() {
                return None;
            }
            let (text, errors) = self.format_entry(locale, message, attribute, Some(args))?;
            if errors.is_empty() {
                return Some(text);
            }
            warn!("Formatting `{}` for {locale} with arguments: {errors:?}", entry_name(message, attribute));
        }
        None
    }

    /// The `.gender` of the message in the locale whose text [`Self::format`] serves.
    pub(super) fn gender(&self, message: &str, attribute: Option<&str>) -> Option<String> {
        let locale = self.chain.iter().find(|locale| self.format_in(locale, message, attribute, None).is_some())?;
        self.format_in(locale, message, Some("gender"), None).map(|(gender, _)| gender)
    }

    /// Stops each locale where `problem` finds the text unfit from serving it, and each where it needs arguments from
    /// serving it to the game's own loader.
    pub(super) fn require(&mut self, message: &str, attribute: Option<&str>, problem: impl Fn(&str) -> Option<String>) -> Vec<String> {
        let name = entry_name(message, attribute);
        let mut warnings = Vec::new();
        for locale in self.chain.clone() {
            let Some((text, errors)) = self.format_in(&locale, message, attribute, None) else { continue };
            let (entries, problem) = if !errors.is_empty() {
                (&mut self.needs_arguments, format!("the game reads it without arguments, but {errors:?}"))
            } else if let Some(problem) = problem(&text) {
                (&mut self.unfit, problem)
            } else {
                continue;
            };
            warnings.push(format!("`{name}` for {locale} is not used where the game reads it: {problem}"));
            entries.entry(locale).or_default().insert(name.clone());
        }
        warnings
    }
}

/// The characters of `text` that `encoding` can't hold, each once.
fn unencodable(text: &str, encoding: &'static Encoding) -> String {
    let mut missing = String::new();
    if !encoding.encode(text).2 {
        return missing;
    }
    let mut utf8 = [0; 4];
    for character in text.chars() {
        if !missing.contains(character) && encoding.encode(character.encode_utf8(&mut utf8)).2 {
            missing.push(character);
        }
    }
    missing
}

fn report_unencodable(resource: &FluentResource, encoding: &'static Encoding, path: &str, warnings: &mut Vec<String>) {
    for entry in resource.entries() {
        let (id, value, attributes) = match entry {
            ast::Entry::Message(message) => (message.id.name.to_string(), message.value.as_ref(), &message.attributes),
            ast::Entry::Term(term) => (format!("-{}", term.id.name), Some(&term.value), &term.attributes),
            _ => continue,
        };
        let patterns = value.map(|pattern| (None, pattern)).into_iter().chain(attributes.iter().map(|attribute| (Some(attribute.id.name), &attribute.value)));
        for (attribute, pattern) in patterns {
            let mut text = String::new();
            collect_pattern(pattern, &mut text);
            let missing = unencodable(&text, encoding);
            if !missing.is_empty() {
                let name = entry_name(&id, attribute);
                warnings.push(format!("{path}: `{name}` has characters the game can't show in {}: {missing}", encoding.name()));
            }
        }
    }
}

/// Appends every piece of literal text a pattern can produce.
fn collect_pattern(pattern: &ast::Pattern<&str>, text: &mut String) {
    for element in &pattern.elements {
        match element {
            ast::PatternElement::TextElement { value } => text.push_str(value),
            ast::PatternElement::Placeable { expression } => collect_expression(expression, text),
        }
    }
}

fn collect_expression(expression: &ast::Expression<&str>, text: &mut String) {
    match expression {
        ast::Expression::Select { variants, .. } => variants.iter().for_each(|variant| collect_pattern(&variant.value, text)),
        ast::Expression::Inline(inline) => collect_inline(inline, text),
    }
}

fn collect_inline(expression: &ast::InlineExpression<&str>, text: &mut String) {
    let arguments = match expression {
        ast::InlineExpression::StringLiteral { value } => return text.push_str(&unescape_unicode_to_string(value)),
        ast::InlineExpression::Placeable { expression } => return collect_expression(expression, text),
        ast::InlineExpression::FunctionReference { arguments, .. } => arguments,
        ast::InlineExpression::TermReference { arguments: Some(arguments), .. } => arguments,
        _ => return,
    };
    for argument in arguments.positional.iter().chain(arguments.named.iter().map(|named| &named.value)) {
        collect_inline(argument, text);
    }
}
