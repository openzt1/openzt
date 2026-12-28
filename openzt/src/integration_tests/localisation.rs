use std::io::Write;
use std::path::Path;

use crate::localisation::game::{missing_report, reload, text, Arg};
use crate::resource_manager::lazyresourcemap::get_file;
use crate::resource_manager::openzt_mods::{get_habitat_id, get_location_id, load_open_zt_mod};
use crate::resource_manager::ztd::ZtdArchive;
use crate::scripting::execute_lua;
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
    test_reload_and_missing_translations,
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

const RELOAD_MOD_ID: &str = "reload_test";

/// Writes the reload test mod to `path`, with these two locales.
fn write_reload_mod(path: &Path, default_locale: &str, german: &str, english: &str) -> anyhow::Result<()> {
    let meta = format!(
        r#"name = "Reload Test Mod"
description = "Reloaded translations"
authors = ["OpenZT Test Suite"]
mod_id = "{RELOAD_MOD_ID}"
version = "1.0.0"
ztd_type = "openzt"
default_locale = "{default_locale}"
"#
    );
    let defs = "[strings]\nsign = \"@sign\"\nlate = \"@late\"\n";
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, text) in [("meta.toml", meta.as_str()), ("defs/strings.toml", defs), ("locales/de-DE/a.ftl", german), ("locales/en-US/a.ftl", english)] {
        writer.start_file(name, options)?;
        writer.write_all(text.as_bytes())?;
    }
    writer.finish()?;
    Ok(())
}

fn reload_and_missing(path: &Path) -> Result<(), String> {
    let write = |default_locale, german, english| write_reload_mod(path, default_locale, german, english).map_err(|e| format!("could not write the mod: {e:#}"));
    let shown = |name: &str| string_ids::id_of(&string_ids::string_key(RELOAD_MOD_ID, name, None)).and_then(get_string_from_registry);
    let expect = |when: &str, expected: [&str; 2], missing: [&str; 2]| {
        let found = [shown("sign"), shown("late")];
        if found.iter().map(Option::as_deref).ne(expected.map(Some)) {
            return Err(format!("{when}: expected {expected:?}, got {found:?}"));
        }
        let report = missing_report(Some(RELOAD_MOD_ID))?;
        let lines = [format!("{RELOAD_MOD_ID} de-DE: {}", missing[0]), format!("{RELOAD_MOD_ID} en-US: {}", missing[1])];
        if report != lines.join("\n") {
            return Err(format!("{when}: expected {lines:?}, got {report:?}"));
        }
        Ok(())
    };

    write("de-DE", "sign = Altes Schild", "sign = Old sign\nenglish-only = x")?;
    let mut archive = ZtdArchive::new(path).map_err(|e| format!("{e:#}"))?;
    load_open_zt_mod(&mut archive, path).map_err(|e| format!("could not load the mod: {e:#}"))?;
    drop(archive);
    expect("loaded", ["Altes Schild", "@late"], ["missing english-only, late", "missing late"])?;

    write("de-DE", "late = Spät", "sign = New sign")?;
    let report = reload();
    if report.contains(RELOAD_MOD_ID) {
        return Err(format!("reloading a good mod reported {report:?}"));
    }
    expect("reloaded", ["New sign", "Spät"], ["missing sign", "missing late"])?;

    // `default_locale` is read again too: with en-US, the German file no longer stands in.
    write("en-US", "late = { }\nsign = Neues Schild", "sign = Newest sign\nlate = Late")?;
    let report = reload();
    if !report.contains("mod `reload_test`: locales/de-DE/a.ftl line 1") {
        return Err(format!("the parse error was not reported: {report:?}"));
    }
    expect("with a broken message", ["Newest sign", "Late"], ["missing late", "nothing missing"])?;

    std::fs::write(path, b"not a zip").map_err(|e| e.to_string())?;
    let report = reload();
    if !report.contains("mod `reload_test`: not reloaded") {
        return Err(format!("the unreadable archive was not reported: {report:?}"));
    }
    expect("after a failed reload", ["Newest sign", "Late"], ["missing late", "nothing missing"])?;

    // This build skips `lib.rs`, which registers the console commands.
    crate::localisation::init();
    let listed = execute_lua(&format!("return list_missing_translations('{RELOAD_MOD_ID}')"))?;
    if listed != missing_report(Some(RELOAD_MOD_ID))? {
        return Err(format!("list_missing_translations returned {listed:?}"));
    }
    if !execute_lua("return list_missing_translations()")?.contains(RELOAD_MOD_ID) {
        return Err("list_missing_translations() does not list every mod".to_string());
    }
    let reloaded = execute_lua("return reload_translations()")?;
    if !reloaded.starts_with("Reloaded the .ftl files of ") {
        return Err(format!("reload_translations returned {reloaded:?}"));
    }
    Ok(())
}

fn test_reload_and_missing_translations() -> TestResult {
    let test_name = "test_reload_and_missing_translations";
    let path = std::env::temp_dir().join(format!("openzt_reload_test_{}.ztd", std::process::id()));
    let result = reload_and_missing(&path);
    let _ = std::fs::remove_file(&path);
    match result {
        Ok(()) => TestResult::pass(test_name),
        Err(e) => TestResult::fail(test_name, e),
    }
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
