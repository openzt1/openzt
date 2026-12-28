use crate::localisation::game::{text, Arg};
use crate::resource_manager::lazyresourcemap::get_file;
use crate::resource_manager::openzt_mods::{get_habitat_id, get_location_id};
use crate::string_ids;
use crate::string_registry::{get_string_from_registry, load_game_bytes};
use crate::vanilla_string::VanillaString;
use crate::zthabitatmgr::ZTHabitatMgr;
use crate::ztui_panels::format_double_arg;

use super::TestResult;

const MOD_ID: &str = "localisation_test";

/// The locale the test mod is loaded in: it has no `it-IT`, so its `default_locale` (de-DE) stands in, then en-US.
pub const LOCALE: &str = "it-IT";

/// The localisation test mod, as an in-memory file map.
#[cfg(feature = "integration-tests")]
pub fn create_test_mod_file_map() -> std::collections::HashMap<String, Box<[u8]>> {
    let files: [(&str, &[u8]); 7] = [
        ("meta.toml", include_bytes!("../../resources/test/localisation-test/meta.toml")),
        ("defs/references.toml", include_bytes!("../../resources/test/localisation-test/defs/references.toml")),
        ("defs/message_ids.toml", include_bytes!("../../resources/test/localisation-test/defs/message_ids.toml")),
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
    test_name_and_help_ids_name_messages,
    test_message_arguments,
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

/// The number the localisation mod's patches left in `section` for `key`.
fn patched_id(section: &str, key: &str) -> Option<u32> {
    let (_, data) = get_file("animals/test_message_ids.ai")?;
    let text = String::from_utf8_lossy(&data);
    let mut lines = text.lines().skip_while(|line| line.trim() != format!("[{section}]")).skip(1).take_while(|line| !line.trim_start().starts_with('['));
    lines.find_map(|line| line.split_once('=').filter(|(found, _)| found.trim() == key)?.1.trim().parse().ok())
}

fn test_name_and_help_ids_name_messages() -> TestResult {
    let test_name = "test_name_and_help_ids_name_messages";
    let (name, help) = (patched_id("direct", "cNameID"), patched_id("direct", "cHelpID"));
    let (sign, missing) = (patched_id("other", "cNameID"), patched_id("other", "cHelpID"));
    let allocated = string_id("snow-leopard");
    if name != allocated || help != allocated || allocated.is_none() {
        return TestResult::fail(test_name, format!("cNameID {name:?} and cHelpID {help:?} should be {allocated:?}"));
    }
    check_displayed(
        test_name,
        &[
            ("the name", name, "Schneeleopard"),
            ("its article name", name.map(|id| id + 55000), "der Schneeleopard"),
            ("the long help", help.map(|id| id + 30000), "Ein Schneeleopard."),
            ("an attribute", sign, "Vorsicht, bissig"),
            ("a missing message", missing, "@no-such-animal"),
            ("a missing message's long help", missing.map(|id| id + 30000), "@no-such-animal"),
        ],
    )
}

fn test_message_arguments() -> TestResult {
    let test_name = "test_message_arguments";
    let [Some(species), Some(donation), Some(blocked), Some(pair), Some(fence), Some(percent)] = ["species", "donation", "blocked", "pair", "fence", "percent"].map(string_id) else {
        return TestResult::fail(test_name, "A declared string has no ID".to_string());
    };
    // The game's own loader can't pass arguments.
    let shown = check_displayed(test_name, &[("a message needing arguments", Some(donation), "@donation")]);
    if !shown.passed {
        return shown;
    }

    let money = || vec![Arg::Text("money", b"$500".to_vec())];
    let mut formatted = vec![
        ("a named argument", text(donation, money), "Spende: $500"),
        ("a species and its gender", text(blocked, || vec![Arg::Species { name: load_game_bytes(species), name_id: species }]), "Der Schneeleopard ist im Weg."),
        ("a species without a gender", text(blocked, || vec![Arg::Species { name: b"Okapi".to_vec(), name_id: donation }]), "Das Okapi ist im Weg."),
        ("a message with %s", text(percent, money), "Spende von $500"),
    ];
    let out = VanillaString::rvo_target();
    format_double_arg(out.as_ptr() as u32, pair, c"a".as_ptr() as u32, c"b".as_ptr() as u32);
    formatted.push(("formatDoubleArg", out.bytes(), "b vor a"));
    let out = VanillaString::rvo_target();
    ZTHabitatMgr::format_habitat_message(out.as_ptr() as *mut u32, fence, 0);
    formatted.push(("formatHabitatMessage", out.bytes(), "Zaun bei []"));

    for (what, bytes, expected) in formatted {
        if bytes != expected.as_bytes() {
            return TestResult::fail(test_name, format!("{what} should be '{expected}', got '{}'", String::from_utf8_lossy(&bytes)));
        }
    }
    TestResult::pass(test_name)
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
