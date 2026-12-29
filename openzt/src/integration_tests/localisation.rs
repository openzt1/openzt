use std::io::Write;
use std::path::Path;

use crate::encoding_utils::{encode_bounded, game_encoding};
use crate::localisation::game::{missing_report, reload, text, unload_named_for_tests, was_refused, Arg};
use crate::localisation::specifiers::BuildArg;
use crate::resource_manager::lazyresourcemap::get_file;
use crate::resource_manager::openzt_mods::{get_habitat_id, get_location_id, load_open_zt_mod, load_open_zt_mod_from_memory};
use crate::resource_manager::ztd::ZtdArchive;
use crate::scripting::execute_lua;
use crate::string_ids;
use crate::string_registry::{get_string_from_registry, load_game_bytes};
use crate::vanilla_string::VanillaString;
use crate::ztfood::format_name;
use crate::zthabitatmgr::ZTHabitatMgr;
use crate::ztscenario::goals::build_text;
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
    test_unformattable_and_over_long_text,
    test_named_game_strings,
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

const FORMAT_MOD_ID: &str = "format_test";

/// Loads a mod of texts the game formats: `[strings]` entries, some of them Fluent messages.
fn load_format_mod() -> anyhow::Result<()> {
    let meta = format!(
        r#"name = "Format Test Mod"
description = "Texts the game formats"
authors = ["OpenZT Test Suite"]
mod_id = "{FORMAT_MOD_ID}"
version = "1.0.0"
ztd_type = "openzt"
"#
    );
    let defs = format!(
        r#"[strings]
bad-message = "@bad-message"
long-gift = "@long-gift"
ordered = "%2d then %1d then %d, 100%% sure"
too-many = "%d of %d"
trailing = "50%"
number = "%d coins"
meat = "Meat %s"
padded = "Meat %5s"
two-meats = "Meat %s and %s"
long-filled = "x%s"
long-built = "{}%d"
"#,
        "a".repeat(509)
    );
    let ftl = format!("bad-message = %s hat gewonnen
long-gift = {{ $money }} {}
", "é".repeat(600));
    let files = [("meta.toml", meta), ("defs/strings.toml", defs), ("locales/en-US/a.ftl", ftl)];
    let file_map = files.into_iter().map(|(name, text)| (name.to_string(), text.into_bytes().into_boxed_slice())).collect();
    load_open_zt_mod_from_memory(file_map, "format-test", Path::new(""))?;
    Ok(())
}

fn unformattable_and_over_long() -> Result<(), String> {
    load_format_mod().map_err(|e| format!("could not load the mod: {e:#}"))?;
    let id = |name: &str| string_ids::id_of(&string_ids::string_key(FORMAT_MOD_ID, name, None)).ok_or(format!("{name} has no ID"));
    let number = |value| BuildArg::Int(value);
    let coins = c"$5";
    let full = c"full";
    let expect = |what: &str, bytes: Vec<u8>, expected: &[u8]| {
        if bytes == expected {
            Ok(())
        } else {
            Err(format!("{what} should be '{}', got '{}'", String::from_utf8_lossy(expected), String::from_utf8_lossy(&bytes)))
        }
    };
    // What a scenario site makes of a string, and whether it was refused.
    let scenario = |name: &str, args: &[BuildArg], expected: &str, refused: bool| {
        let id = id(name)?;
        // Twice: a refused string stays refused.
        for _ in 0..2 {
            expect(name, unsafe { build_text(id, args) }.bytes(), expected.as_bytes())?;
        }
        if was_refused(id) != refused {
            return Err(format!("{name}: refused should be {refused}"));
        }
        Ok(())
    };

    scenario("ordered", &[number(7), number(8), number(9)], "8 then 7 then 9, 100% sure", false)?;
    scenario("bad-message", &[number(1)], "%s hat gewonnen", true)?;
    scenario("too-many", &[number(1)], "%d of %d", true)?;
    scenario("trailing", &[number(1)], "50%", true)?;
    scenario("number", &[BuildArg::Text(coins.as_ptr() as u32)], "%d coins", true)?;

    for (name, expected, refused) in [("meat", "Meat full", false), ("padded", "Meat full", false), ("two-meats", "Meat %s and %s", true)] {
        let id = id(name)?;
        expect(name, unsafe { format_name(id, full.as_ptr().cast()) }.bytes(), expected.as_bytes())?;
        if was_refused(id) != refused {
            return Err(format!("{name}: refused should be {refused}"));
        }
    }

    let cut = |text: String| encode_bounded(&text, game_encoding(), 511);
    let long = "é".repeat(600);
    let long_gift = text(id("long-gift")?, || vec![Arg::Text("money", b"$5".to_vec())]);
    expect("an over-long message", long_gift, &cut(format!("$5 {long}")))?;
    let filled = text(id("long-filled")?, || vec![Arg::Text("name", encode_bounded(&long, game_encoding(), usize::MAX))]);
    expect("an over-long filled string", filled, &cut(format!("x{long}")))?;
    let built = unsafe { build_text(id("long-built")?, &[number(1234567)]) }.bytes();
    expect("an over-long built string", built, &cut(format!("{}1234567", "a".repeat(509))))
}

fn test_unformattable_and_over_long_text() -> TestResult {
    let test_name = "test_unformattable_and_over_long_text";
    match unformattable_and_over_long() {
        Ok(()) => TestResult::pass(test_name),
        Err(e) => TestResult::fail(test_name, e),
    }
}

/// A thought about nothing, so the game's loader is all that reads it.
const HUNGRY_THOUGHT: u32 = 0x275f;
const NAMED_MODS: [(&str, &str); 2] =
    [("named_first", "game-thought-hungry = Erste
game-nonsense = x
"), ("named_second", "game-thought-hungry = Zweite
")];

/// Loads a mod with only a `meta.toml` and `ftl` as its en-US text.
fn load_named_mod(mod_id: &str, ftl: &str) -> anyhow::Result<()> {
    let meta = format!("name = \"{mod_id}\"
description = \"Game strings\"
authors = [\"OpenZT Test Suite\"]
mod_id = \"{mod_id}\"
version = \"1.0.0\"
ztd_type = \"openzt\"
");
    let files = [("meta.toml", meta.as_str()), ("locales/en-US/a.ftl", ftl)];
    let file_map = files.into_iter().map(|(name, text)| (name.to_string(), text.as_bytes().into())).collect();
    load_open_zt_mod_from_memory(file_map, mod_id, Path::new(""))?;
    Ok(())
}

fn named_game_strings() -> Result<(), String> {
    let shown = || String::from_utf8_lossy(&load_game_bytes(HUNGRY_THOUGHT)).into_owned();
    let expect = |when: &str, expected: &str| {
        let found = shown();
        if found == expected { Ok(()) } else { Err(format!("{when}: expected '{expected}', got '{found}'")) }
    };
    let original = shown();
    if original.is_empty() {
        return Err("the game has no string to replace".to_string());
    }

    for ((mod_id, ftl), expected) in NAMED_MODS.into_iter().zip(["Erste", "Zweite"]) {
        load_named_mod(mod_id, ftl).map_err(|e| format!("could not load {mod_id}: {e:#}"))?;
        expect(mod_id, expected)?;
    }
    let report = reload();
    for warning in [
        "mods `named_first` and `named_second` both define `game-thought-hungry`; `named_second` loads later",
        "mod `named_first`: `game-nonsense` is not the name of a game string",
    ] {
        if !report.contains(warning) {
            return Err(format!("{warning:?} was not reported: {report:?}"));
        }
    }
    expect("reloaded", "Zweite")?;

    unload_named_for_tests("named_second");
    expect("without the second mod", "Erste")?;
    unload_named_for_tests("named_first");
    expect("without either mod", &original)
}

fn test_named_game_strings() -> TestResult {
    let test_name = "test_named_game_strings";
    let result = named_game_strings();
    for (mod_id, _) in NAMED_MODS {
        unload_named_for_tests(mod_id);
    }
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
