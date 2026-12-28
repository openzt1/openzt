use crate::resource_manager::openzt_mods::{get_habitat_id, get_location_id};
use crate::string_ids;
use crate::string_registry::get_string_from_registry;

use super::TestResult;

const MOD_ID: &str = "localisation_test";

/// The locale the test mod is loaded in: it has no `it-IT`, so its `default_locale` (de-DE) stands in, then en-US.
pub const LOCALE: &str = "it-IT";

/// The localisation test mod, as an in-memory file map.
#[cfg(feature = "integration-tests")]
pub fn create_test_mod_file_map() -> std::collections::HashMap<String, Box<[u8]>> {
    let files: [(&str, &[u8]); 6] = [
        ("meta.toml", include_bytes!("../../resources/test/localisation-test/meta.toml")),
        ("defs/references.toml", include_bytes!("../../resources/test/localisation-test/defs/references.toml")),
        ("locales/de-DE/animals.ftl", include_bytes!("../../resources/test/localisation-test/locales/de-DE/animals.ftl")),
        ("locales/en-US/animals.ftl", include_bytes!("../../resources/test/localisation-test/locales/en-US/animals.ftl")),
        ("resources/test/icon", include_bytes!("../../resources/test/N")),
        ("resources/test/icon.pal", include_bytes!("../../resources/test/ltb.pal")),
    ];
    files.iter().map(|&(name, data)| (name.to_string(), data.into())).collect()
}

crate::integration_tests![
    test_habitat_and_location_references,
    test_declared_string_references,
    test_unresolved_reference_shows_as_written,
    test_message_needing_arguments_falls_back,
    test_literal_text_warns_once,
];

/// Fails unless each ID displays its text.
fn check_displayed(test_name: &str, expected: &[(&str, Option<u32>, &str)]) -> TestResult {
    for &(what, id, text) in expected {
        let Some(id) = id else {
            return TestResult::fail(test_name, format!("{what} has no string ID"));
        };
        let displayed = get_string_from_registry(id);
        if displayed.as_deref() != Some(text) {
            return TestResult::fail(test_name, format!("{what} ({id}) should display '{text}', got {displayed:?}"));
        }
    }
    TestResult::pass(test_name)
}

fn string_id(name: &str) -> Option<u32> {
    string_ids::id_of(&string_ids::string_key(MOD_ID, name, None))
}

fn test_habitat_and_location_references() -> TestResult {
    let habitat = get_habitat_id(MOD_ID, "bamboo");
    check_displayed(
        "test_habitat_and_location_references",
        &[
            ("the habitat", habitat, "Bambuswald"),
            ("the habitat's long help", habitat.map(|id| id + 30000), "Ein Wald aus Bambus."),
            ("the location, only in en-US", get_location_id(MOD_ID, "himalaya"), "The Himalayas"),
        ],
    )
}

fn test_declared_string_references() -> TestResult {
    check_displayed(
        "test_declared_string_references",
        &[
            ("panda", string_id("panda"), "Roter Panda"),
            // The German value, not the English `.long`.
            ("panda's long help", string_id("panda").map(|id| id + 30000), "Roter Panda"),
            ("tooltip", string_id("tooltip"), "Ein scheuer Kletterer aus dem Himalaya."),
            ("sign", string_id("sign"), "Roter Panda"),
            ("sign's long help", string_id("sign").map(|id| id + 30000), "Ein scheuer Kletterer aus dem Himalaya."),
        ],
    )
}

fn test_unresolved_reference_shows_as_written() -> TestResult {
    check_displayed("test_unresolved_reference_shows_as_written", &[("missing", string_id("missing"), "@no-such-message")])
}

fn test_message_needing_arguments_falls_back() -> TestResult {
    check_displayed("test_message_needing_arguments_falls_back", &[("greeting", string_id("greeting"), "Hello")])
}

fn test_literal_text_warns_once() -> TestResult {
    let test_name = "test_literal_text_warns_once";
    #[cfg(feature = "integration-tests")]
    {
        // The loading order mod has literal names in several files, which `test_display_name_is_not_table_key` checks
        // still display.
        let warnings = crate::localisation::game::literal_warnings("loading_order_test");
        let expected = "mod `loading_order_test`: literal text in `habitats.test_habitat_a.name` is deprecated; use `@<message>` and `locales/<lang>/*.ftl`";
        if warnings != [expected] {
            return TestResult::fail(test_name, format!("Expected one warning, got {warnings:?}"));
        }
        let warnings = crate::localisation::game::literal_warnings(MOD_ID);
        if !warnings.is_empty() {
            return TestResult::fail(test_name, format!("A mod with only references was warned: {warnings:?}"));
        }
    }
    TestResult::pass(test_name)
}
