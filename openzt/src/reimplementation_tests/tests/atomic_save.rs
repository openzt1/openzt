//! Live checks of `atomic_save.rs`: driving `ZTUI::gameopts::saveGame` with a faked save dialog for a successful
//! overwrite, a forced world-write failure, and a forced `fclose` failure.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use openzt_detour::generated::{bfapp::LOAD_STRING, ztui_gameopts::SAVE_GAME};

use crate::{
    atomic_save, bfinifile,
    globals::get_module_base,
    missing_content,
    reimplementation_tests::{battery::detour_zoo_main::run_load_live_zoo, harness::finish_test, scenario_dialog_recorder},
    string_registry::GLOBAL_BFAPP,
    util::{get_from_memory, save_to_memory, save_to_protected_memory},
    vanilla_string::{c_string_bytes, VanillaString},
};

const GET_SAVE_FILE_NAME_IMPORT_RVA: u32 = 0x0022_d358;
/// `OPENFILENAMEA::lpstrFile`.
const OPEN_FILE_NAME_BUFFER: u32 = 0x1c;
/// Vanilla's "unable to save" dialog string ID shown by `saveGame` on write failure.
const UNABLE_TO_SAVE_STRING_ID: u32 = 0x2d7d;

static PICKED: Mutex<Vec<u8>> = Mutex::new(Vec::new());

unsafe extern "system" fn pick_save(dialog: u32) -> i32 {
    let buffer: u32 = get_from_memory(dialog + OPEN_FILE_NAME_BUFFER);
    for (offset, &byte) in PICKED.lock().unwrap().iter().chain(&[0]).enumerate() {
        save_to_memory(buffer + offset as u32, byte);
    }
    1
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn c_path(path: &Path) -> std::ffi::CString {
    std::ffi::CString::new(path.to_string_lossy().as_bytes()).expect("a temp path holds no NUL")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn set_last_save(path: &[u8]) {
    let (section, key, value) = (VanillaString::new("user"), VanillaString::new("lastfile"), VanillaString::from_bytes(path));
    bfinifile::save_value_string(section.as_ptr() as u32, key.as_ptr() as u32, value.as_ptr() as u32);
}

fn game_string(id: u32) -> String {
    let mut buffer = [0u8; 1024];
    unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) };
    String::from_utf8_lossy(&c_string_bytes(buffer.as_ptr() as u32)).into_owned()
}

pub(super) fn drive_save_game(path: &Path) -> Result<(bool, Vec<String>), String> {
    let previous_last_save = missing_content::last_save();
    let directory = std::env::current_dir().map_err(|e| e.to_string())?;
    *PICKED.lock().unwrap() = c_path(path).into_bytes();

    let import = base() + GET_SAVE_FILE_NAME_IMPORT_RVA;
    let original: u32 = get_from_memory(import);
    save_to_protected_memory(import, pick_save as *const () as u32).map_err(|e| e.to_string())?;

    scenario_dialog_recorder::begin_capture();
    let saved = unsafe { SAVE_GAME.vanilla()() };
    let shown = scenario_dialog_recorder::end_capture();

    let restore_iat = save_to_protected_memory(import, original).map_err(|e| e.to_string());
    let restore_dir = std::env::set_current_dir(directory).map_err(|e| e.to_string());
    set_last_save(&previous_last_save);
    restore_iat?;
    restore_dir?;
    Ok((saved, shown))
}

fn parse_confirm_id(entry: &str) -> Option<u32> {
    let mut parts = entry.split_whitespace();
    if parts.next()? != "confirm" {
        return None;
    }
    parts.next()?.parse().ok()
}

fn check_atomic_save(path: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    let tmp = with_suffix(path, ".tmp");
    let bak = with_suffix(path, ".bak");
    let clear_sidecars = || {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&bak);
    };

    // 1. Success overwriting an existing save: previous bytes move to `.bak`, new save replaces target, no `.tmp`.
    clear_sidecars();
    let sentinel_ok = b"openzt previous save before success";
    std::fs::write(path, sentinel_ok).map_err(|e| e.to_string())?;
    let (saved, shown) = drive_save_game(path)?;
    if !saved {
        failures.push("success case: saveGame returned false".to_string());
    }
    if !shown.is_empty() {
        failures.push(format!("success case: unexpected dialog(s): {shown:?}"));
    }
    if tmp.exists() {
        failures.push("success case: .tmp file still exists".to_string());
    }
    match std::fs::read(path) {
        Ok(bytes) => {
            if !bytes.starts_with(b"TZFB") || bytes == sentinel_ok {
                failures.push(format!("success case: target does not hold a new save ({} bytes)", bytes.len()));
            }
        }
        Err(e) => failures.push(format!("success case: could not read target: {e}")),
    }
    match std::fs::read(&bak) {
        Ok(bytes) if bytes == sentinel_ok => {}
        Ok(bytes) => failures.push(format!("success case: .bak mismatch ({} bytes)", bytes.len())),
        Err(e) => failures.push(format!("success case: missing .bak: {e}")),
    }

    // 2. Forced world-write failure: previous file stays byte-identical, no `.tmp`, vanilla error dialog shown.
    clear_sidecars();
    let sentinel_write_fail = b"openzt previous save before write failure";
    std::fs::write(path, sentinel_write_fail).map_err(|e| e.to_string())?;
    let (saved, shown) = {
        let _fail = atomic_save::live_support::force_world_save_failure();
        drive_save_game(path)?
    };
    if saved {
        failures.push("write-failure case: saveGame returned true".to_string());
    }
    let expected_dialog = [format!("confirm {UNABLE_TO_SAVE_STRING_ID} 1")];
    if shown != expected_dialog {
        failures.push(format!("write-failure case: showed {shown:?}, expected {expected_dialog:?}"));
    }
    if tmp.exists() {
        failures.push("write-failure case: .tmp file still exists".to_string());
    }
    if bak.exists() {
        failures.push("write-failure case: .bak file should not have been created".to_string());
    }
    match std::fs::read(path) {
        Ok(bytes) if bytes == sentinel_write_fail => {}
        Ok(bytes) => failures.push(format!("write-failure case: previous save was modified ({} bytes)", bytes.len())),
        Err(e) => failures.push(format!("write-failure case: previous save was lost: {e}")),
    }

    // 3. Forced fclose failure: previous file stays byte-identical, no `.tmp`, our dialog names the intact file.
    clear_sidecars();
    let sentinel_close_fail = b"openzt previous save before fclose failure";
    std::fs::write(path, sentinel_close_fail).map_err(|e| e.to_string())?;
    let (_saved, shown) = {
        let _fail = atomic_save::live_support::force_fclose_failure();
        drive_save_game(path)?
    };
    if tmp.exists() {
        failures.push("fclose-failure case: .tmp file still exists".to_string());
    }
    if bak.exists() {
        failures.push("fclose-failure case: .bak file should not have been created".to_string());
    }
    match std::fs::read(path) {
        Ok(bytes) if bytes == sentinel_close_fail => {}
        Ok(bytes) => failures.push(format!("fclose-failure case: previous save was modified ({} bytes)", bytes.len())),
        Err(e) => failures.push(format!("fclose-failure case: previous save was lost: {e}")),
    }
    let expected_name = path.to_string_lossy();
    match shown.as_slice() {
        [only] => match parse_confirm_id(only) {
            Some(id) => {
                let text = game_string(id);
                if !text.contains(expected_name.as_ref()) {
                    failures.push(format!("fclose-failure case: dialog {text:?} does not name {expected_name:?}"));
                }
            }
            None => failures.push(format!("fclose-failure case: unexpected dialog entry {only:?}")),
        },
        other => failures.push(format!("fclose-failure case: expected 1 dialog, got {other:?}")),
    }

    Ok(())
}

/// `ATOMIC_SAVE_LIVE`: drives `ZTUI::gameopts::saveGame` for success, forced world-write failure, and forced `fclose`
/// failure, checking that `.bak` is created on overwrite and that neither failure damages the previous file or leaves
/// `.tmp` behind.
pub(crate) fn run_atomic_save_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ATOMIC_SAVE_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let path = std::env::temp_dir().join(format!("openzt_atomic_save_{}.zoo", std::process::id()));
    if let Err(e) = check_atomic_save(&path, &mut failures) {
        failures.push(e);
    }
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(with_suffix(&path, ".tmp"));
    let _ = std::fs::remove_file(with_suffix(&path, ".bak"));
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_atomic_save_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let disabled: Vec<&'static str> = atomic_save::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let failures = if disabled.is_empty() { Vec::new() } else { vec![format!("detours not enabled: {disabled:?}")] };
    finish_test("ATOMIC_SAVE_DETOURS_ENABLED", failures, failure_log)
}
