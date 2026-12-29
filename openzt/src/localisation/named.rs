//! Game strings a mod can replace by the name of a Fluent message. The table holds the fixed IDs that ported code formats
//! through [`super::game`]; `docs/localisation.md` lists them for authors. A released name is permanent.

/// What a message's name starts with to replace a game string.
pub(crate) const PREFIX: &str = "game-";

/// About a female animal the game asks for the string this far above the usual one.
const FEMININE_ID_OFFSET: u32 = 30000;
/// The attribute that serves it.
pub(crate) const FEMININE_ATTRIBUTE: &str = "long";

/// What reads the string's `%` specifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Formatter {
    /// `sprintf`, or OpenZT filling each `%s`.
    Printf,
    /// `BFApp::buildString`, where `%1s` and `%2s` name the first and second argument.
    BuildString,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct NamedString {
    pub id: u32,
    pub name: &'static str,
    /// The variables a message for it is given.
    pub arguments: &'static [&'static str],
    pub formatter: Formatter,
    /// Whether the game has a second form for female animals.
    pub feminine: bool,
}

const fn entry(id: u32, name: &'static str, arguments: &'static [&'static str], formatter: Formatter, feminine: bool) -> NamedString {
    NamedString { id, name, arguments, formatter, feminine }
}

const fn filled(id: u32, name: &'static str, arguments: &'static [&'static str]) -> NamedString {
    entry(id, name, arguments, Formatter::Printf, false)
}

const fn built(id: u32, name: &'static str, arguments: &'static [&'static str]) -> NamedString {
    entry(id, name, arguments, Formatter::BuildString, false)
}

const fn animal(id: u32, name: &'static str) -> NamedString {
    entry(id, name, NAME, Formatter::Printf, true)
}

const NONE: &[&str] = &[];
const NAME: &[&str] = &["name"];
const HABITAT: &[&str] = &["habitat"];
const SPECIES: &[&str] = &["species", "species-gender"];
const PAIR: &[&str] = &["first", "second"];

pub(crate) const TABLE: &[NamedString] = &[
    filled(0x3a9a, "game-donation", &["money"]),
    filled(0x3a9b, "game-no-donation", NONE),
    filled(0x2935, "game-water-too-murky", HABITAT),
    filled(0x2936, "game-tank-fill-blocked", SPECIES),
    filled(0x2af8, "game-exhibit-unreachable-by-staff", HABITAT),
    filled(0x2af9, "game-exhibit-entrance-blocked", HABITAT),
    built(0x2ce2, "game-marine-show-soon", HABITAT),
    built(0x2ce4, "game-show-ended", HABITAT),
    filled(0x2afc, "game-cannot-reach", PAIR),
    filled(0x2afd, "game-healing-delays-show", PAIR),
    built(0x2afa, "game-staff-eaten", &["staff", "animal"]),
    built(0x2846, "game-animal-escaped-into-exhibit", &["animal", "habitat"]),
    built(0x2910, "game-rubble-name", NAME),
    filled(0x283f, "game-keeper-heading-to-exhibit", HABITAT),
    filled(0x2844, "game-keeper-tranquilizing", NAME),
    filled(0x2845, "game-keeper-containing", NAME),
    filled(0x2856, "game-keeper-running-show", SPECIES),
    filled(0x28a0, "game-guide-heading-to-exhibit", HABITAT),
    animal(0x2717, "game-animal-escaped"),
    animal(0x271a, "game-animal-taken-away"),
    animal(0x272c, "game-animal-unhappy"),
    animal(0x272d, "game-animal-very-sick"),
    animal(0x272e, "game-animal-no-food"),
    animal(0x272f, "game-animal-dislikes-exhibit"),
    animal(0x2730, "game-animal-birth"),
    animal(0x2802, "game-animal-died-of-age"),
    animal(0x280b, "game-drowned"),
    animal(0x2852, "game-animal-hatched"),
    animal(0x2920, "game-drowning"),
    animal(0x3a98, "game-animal-ill"),
    animal(0x3a99, "game-animal-infected"),
    // Named for the building, so these have no second form.
    filled(0x284a, "game-guests-trapped", NAME),
    filled(0x284b, "game-animals-trapped", NAME),
    // Guests' thoughts; `$name` is the animal, building or exhibit one is about.
    filled(0x2758, "game-thought-prices-low", NAME),
    filled(0x2759, "game-thought-prices-high", NAME),
    filled(0x275f, "game-thought-hungry", NONE),
    filled(0x2761, "game-thought-no-food", NONE),
    filled(0x2762, "game-thought-thirsty", NONE),
    filled(0x2763, "game-thought-no-drink", NONE),
    filled(0x2764, "game-thought-needs-restroom", NONE),
    filled(0x2766, "game-thought-no-restroom", NONE),
    filled(0x2767, "game-thought-leaving-unimpressed", NONE),
    filled(0x2768, "game-thought-leaving-unhappy", NONE),
    filled(0x2769, "game-thought-leaving-disgusted", NONE),
    filled(0x276a, "game-thought-wants-souvenir", NONE),
    filled(0x276b, "game-thought-no-gift-shop", NONE),
    filled(0x276c, "game-thought-tired", NONE),
    filled(0x276d, "game-thought-no-seat", NONE),
    filled(0x2770, "game-thought-many-sick-animals", NONE),
    filled(0x2772, "game-thought-animal-overjoyed", NAME),
    filled(0x2773, "game-thought-animal-furious", NAME),
    filled(0x2774, "game-thought-likes-grouping", NONE),
    filled(0x2776, "game-thought-view-blocked", NAME),
    filled(0x2777, "game-thought-lovely-area", NONE),
    filled(0x2778, "game-thought-zoo-crowded", NONE),
    filled(0x27fd, "game-thought-holding-trash", NONE),
    filled(0x27fe, "game-thought-seen-everything", NONE),
    filled(0x2801, "game-thought-bad-smell", NONE),
    filled(0x2803, "game-thought-place-crowded", NAME),
    filled(0x2805, "game-thought-animal-loose", NAME),
    filled(0x2806, "game-thought-attacked", NAME),
    filled(0x2807, "game-thought-leaving-animals-loose", NONE),
    filled(0x2808, "game-thought-flee-exhibit", NONE),
    filled(0x2809, "game-thought-electrocuted", NAME),
    filled(0x280a, "game-thought-egg", NAME),
    filled(0x2829, "game-thought-animal-happy", NAME),
    filled(0x282a, "game-thought-animal-pleased", NAME),
    filled(0x282b, "game-thought-animal-angry", NAME),
    filled(0x282c, "game-thought-animal-upset", NAME),
    filled(0x282d, "game-thought-feeling-ill", NONE),
    filled(0x282f, "game-thought-show-awful", NONE),
    filled(0x2830, "game-thought-show-fair", NONE),
    filled(0x2831, "game-thought-show-good", NONE),
    filled(0x2832, "game-thought-show-great", NONE),
    filled(0x2931, "game-thought-animal-sick", NAME),
    filled(0x2946, "game-thought-drowning", NONE),
    filled(0x2948, "game-thought-in-water", NONE),
    filled(0x2972, "game-thought-trick-puzzling", NONE),
    filled(0x2974, "game-thought-trick-good", NONE),
    filled(0x2975, "game-thought-trick-amazing", NONE),
];

pub(crate) fn by_name(name: &str) -> Option<&'static NamedString> {
    TABLE.iter().find(|entry| entry.name == name)
}

/// The entry string `id` serves, with the attribute the game reads of it when `id` is the form for females.
pub(crate) fn by_id(id: u32) -> Option<(&'static NamedString, Option<&'static str>)> {
    let found = |id: u32| TABLE.iter().find(|entry| entry.id == id);
    if let Some(entry) = found(id) {
        return Some((entry, None));
    }
    let entry = found(id.checked_sub(FEMININE_ID_OFFSET)?).filter(|entry| entry.feminine)?;
    Some((entry, Some(FEMININE_ATTRIBUTE)))
}

/// The ID of the form of `entry` for females, if it has one.
pub(crate) fn feminine_id(entry: &NamedString) -> Option<u32> {
    entry.feminine.then(|| entry.id + FEMININE_ID_OFFSET)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::localisation::is_identifier;

    #[test]
    fn test_ids_and_names_are_unique() {
        let ids: HashSet<u32> = TABLE.iter().flat_map(|entry| [Some(entry.id), feminine_id(entry)]).flatten().collect();
        assert_eq!(ids.len(), TABLE.len() + TABLE.iter().filter(|entry| entry.feminine).count());
        let names: HashSet<&str> = TABLE.iter().map(|entry| entry.name).collect();
        assert_eq!(names.len(), TABLE.len());
        for entry in TABLE {
            assert!(entry.name.starts_with(PREFIX) && is_identifier(entry.name), "{}", entry.name);
        }
    }

    #[test]
    fn test_by_id() {
        assert_eq!(by_id(0x3a9a).map(|(entry, variant)| (entry.name, variant)), Some(("game-donation", None)));
        assert_eq!(by_id(0x272e + 30000).map(|(entry, variant)| (entry.name, variant)), Some(("game-animal-no-food", Some("long"))));
        assert!(by_id(0x3a9a + 30000).is_none());
        assert!(by_id(0x2525).is_none());
    }

    #[test]
    fn test_docs_list_every_name_with_its_arguments() {
        let docs = include_str!("../../../docs/localisation.md");
        for entry in TABLE {
            let arguments: Vec<String> = entry.arguments.iter().map(|argument| format!("`${argument}`")).collect();
            let row = format!("| `{}` | {} |", entry.name, if arguments.is_empty() { "-".to_string() } else { arguments.join(", ") });
            assert!(docs.contains(&row), "docs/localisation.md lacks the row {row}");
        }
    }
}
