use std::io::Write;
use std::path::Path;
use std::time::Duration;

use crate::resource_manager::openzt_mods::load_open_zt_mod;
use crate::resource_manager::openzt_mods::ztd_registry::{register_ztd, ZtdLoadStatus};
use crate::resource_manager::ztd::ZtdArchive;
use crate::scripting::{mod_scripts, saved};

use super::TestResult;

crate::integration_tests![test_mod_scripts_load_from_archives, test_a_disabled_archive_runs_no_scripts];

/// Writes a mod holding these files to `path` and loads it as the game does.
fn load_mod(path: &Path, mod_id: &str, files: &[(&str, &str)]) -> anyhow::Result<()> {
    let meta = format!(
        r#"name = "{mod_id}"
description = "Scripting test mod"
authors = ["OpenZT Test Suite"]
mod_id = "{mod_id}"
version = "1.0.0"
ztd_type = "openzt"
"#
    );
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for &(name, text) in [("meta.toml", meta.as_str())].iter().chain(files) {
        writer.start_file(name, options)?;
        writer.write_all(text.as_bytes())?;
    }
    writer.finish()?;
    load_open_zt_mod(&mut ZtdArchive::new(path)?, path)?;
    Ok(())
}

/// Each mod: its ID, its files, and what the reason it is disabled for contains, if it should be.
type TestMod<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<&'a str>);

const TEST_MODS: [TestMod; 6] = [
    (
        "scripting_good",
        &[
            ("scripts/main.luau", "assert(require('@openzt').version == 1) assert(require('./lib/helper') == 'help') print('loaded')"),
            ("scripts/lib/helper.luau", "return 'help'"),
        ],
        None,
    ),
    ("scripting_failing", &[("scripts/main.luau", "error('broken')")], Some("broken")),
    ("scripting_looping", &[("scripts/main.luau", "while true do end")], Some("time budget")),
    // The file it reaches for is in the archive, outside `scripts/`.
    ("scripting_escaping", &[("scripts/main.luau", "require('../secret')"), ("secret.luau", "return 1")], Some("error requiring module")),
    ("scripting_forbidden", &[("scripts/main.luau", "loadstring('return 1')")], Some("attempt to call a nil value")),
    ("scripting_after", &[("scripts/main.luau", "assert(io == nil and os == nil and getfenv == nil)")], None),
];

fn check() -> Result<(), String> {
    for (mod_id, files, _) in TEST_MODS {
        let path = std::env::temp_dir().join(format!("openzt_{mod_id}_{}.ztd", std::process::id()));
        let loaded = load_mod(&path, mod_id, files);
        let _ = std::fs::remove_file(&path);
        loaded.map_err(|e| format!("could not load {mod_id}: {e:#}"))?;
    }

    mod_scripts::run_queued_within(Duration::from_millis(500));

    for (mod_id, _, disabled_for) in TEST_MODS {
        let status = mod_scripts::status(mod_id);
        let expected = match (&status, disabled_for) {
            (Some(Ok(())), None) => true,
            (Some(Err(e)), Some(reason)) => e.contains(reason),
            _ => false,
        };
        if !expected {
            return Err(format!("{mod_id}: expected {disabled_for:?}, got {status:?}"));
        }
    }
    Ok(())
}

/// A mod whose archive is listed as disabled has its content loaded, but runs no scripts and is not one of the enabled mods.
fn check_disabled_archive() -> Result<(), String> {
    const MOD: &str = "scripting_disabled";
    let path = std::env::temp_dir().join(format!("openzt_{MOD}_{}.ztd", std::process::id()));
    let name = path.file_name().and_then(|name| name.to_str()).ok_or("the path has no name")?;
    register_ztd(name, ZtdLoadStatus::Disabled);
    let loaded = load_mod(&path, MOD, &[("scripts/main.luau", "print('ran')")]);
    let _ = std::fs::remove_file(&path);
    loaded.map_err(|e| format!("could not load {MOD}: {e:#}"))?;
    mod_scripts::run_queued_within(Duration::from_millis(500));

    if let Some(status) = mod_scripts::status(MOD) {
        return Err(format!("its script ran: {status:?}"));
    }
    if saved::enabled_mods().contains_key(MOD) {
        return Err("it is listed as enabled".to_string());
    }
    Ok(())
}

fn test_a_disabled_archive_runs_no_scripts() -> TestResult {
    let test_name = "test_a_disabled_archive_runs_no_scripts";
    match check_disabled_archive() {
        Ok(()) => TestResult::pass(test_name),
        Err(e) => TestResult::fail(test_name, e),
    }
}

fn test_mod_scripts_load_from_archives() -> TestResult {
    let test_name = "test_mod_scripts_load_from_archives";
    match check() {
        Ok(()) => TestResult::pass(test_name),
        Err(e) => TestResult::fail(test_name, e),
    }
}
