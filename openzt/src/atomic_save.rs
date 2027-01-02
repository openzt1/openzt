//! Atomic saves for `ZTUI::gameopts::saveGame` (`save-compat-fixes-plan.md`, stage 1).
//!
//! Vanilla `saveGame` (`0x004769ac`) truncates the chosen save immediately with `fopen(path, "wb")`, ignores the return
//! value of `fclose`, and calls `DeleteFileA(path)` on a failed write, destroying the previous save.
//!
//! This module redirects those three call sites in `saveGame`:
//! - `fopen` (`0x00476d80`) opens `<path>.tmp` and records `<path>`. A failed open leaves state empty so vanilla takes
//!   its own error path.
//! - `ZTWorldMgr::save` records whether all world writes succeeded via [`note_world_save`]. If a header write fails,
//!   `ZTWorldMgr::save` never runs, so the save is still treated as failed.
//! - `fclose` (`0x00476fa6`) closes the temporary file. Only when writes succeeded and `fclose` returned `0` does it
//!   move an existing `<path>` to `<path>.bak` and rename `<path>.tmp` to `<path>`. Otherwise it deletes `<path>.tmp`,
//!   and if only `fclose` or the rename failed (where vanilla believes the save succeeded), it shows an error dialog
//!   naming the file left intact.
//! - `DeleteFileA` (`0x005c9c68`, a 6-byte `FF 15` indirect call patched to `E8 rel32; NOP`) does nothing while a
//!   redirected save is in progress, leaving the previous save untouched.

use std::{ffi::CString, sync::Mutex};

use openzt_detour::generated::standalone::{FCLOSE, FOPEN};
use tracing::error;
use windows::{
    core::PCSTR,
    Win32::Storage::FileSystem::{DeleteFileA, GetFileAttributesA, MoveFileExA, INVALID_FILE_ATTRIBUTES, MOVEFILE_REPLACE_EXISTING},
};

use crate::{
    encoding_utils::{decode_with_encoding, game_encoding},
    globals::get_module_base,
    missing_content,
    util::{function_at, get_from_memory, save_to_protected_memory},
    vanilla_string::c_string_bytes,
};

/// `saveGame`'s `CALL fopen` (`E8 rel32`, 5 bytes).
const SAVE_GAME_FOPEN_CALL: u32 = 0x0047_6d80;
/// `saveGame`'s `CALL fclose` (`E8 rel32`, 5 bytes).
const SAVE_GAME_FCLOSE_CALL: u32 = 0x0047_6fa6;
/// `saveGame`'s `CALL dword ptr [DeleteFileA]` (`FF 15 <iat>`, 6 bytes).
const SAVE_GAME_DELETE_FILE_CALL: u32 = 0x005c_9c68;
/// IAT slot for `KERNEL32.DLL::DeleteFileA` (`0x0062d0ec`).
const DELETE_FILE_A_IMPORT_RVA: u32 = 0x0022_d0ec;

#[derive(Debug, Default)]
struct State {
    active: Option<ActiveSave>,
    /// Set by `open_save`, cleared once `fclose` sees a successful write (so `saveGame` skips `DeleteFileA`) or once
    /// `delete_file_save` suppresses vanilla's failure cleanup.
    suppress_delete: bool,
}

#[derive(Debug)]
struct ActiveSave {
    file: usize,
    paths: SavePaths,
    world_saved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SavePaths {
    target: Vec<u8>,
    temp: Vec<u8>,
    backup: Vec<u8>,
}

impl SavePaths {
    fn from_target(target: Vec<u8>) -> Self {
        let mut temp = Vec::with_capacity(target.len() + 4);
        temp.extend_from_slice(&target);
        temp.extend_from_slice(b".tmp");
        let mut backup = Vec::with_capacity(target.len() + 4);
        backup.extend_from_slice(&target);
        backup.extend_from_slice(b".bak");
        Self { target, temp, backup }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum FinalizeOutcome {
    /// Writes succeeded, `fclose` returned 0, and `<path>.tmp` is now `<path>`.
    Committed,
    /// Writes failed before `fclose`: `<path>.tmp` was removed; vanilla will show its own error dialog.
    WriteFailed,
    /// Writes succeeded, but `fclose` or the rename failed: vanilla believes it saved, so we must report the error.
    /// Holds the ANSI path of the file left intact, if a previous save existed.
    CommitFailed { intact: Option<Vec<u8>> },
}

trait FileOps {
    fn exists(&mut self, path: &[u8]) -> bool;
    fn replace(&mut self, from: &[u8], to: &[u8]) -> bool;
    fn delete(&mut self, path: &[u8]) -> bool;
}

struct Win32FileOps;

impl Win32FileOps {
    fn cstr(path: &[u8]) -> Option<CString> {
        CString::new(path).ok()
    }
}

impl FileOps for Win32FileOps {
    fn exists(&mut self, path: &[u8]) -> bool {
        let Some(cstr) = Self::cstr(path) else {
            return false;
        };
        unsafe { GetFileAttributesA(PCSTR::from_raw(cstr.as_ptr() as *const u8)) != INVALID_FILE_ATTRIBUTES }
    }

    fn replace(&mut self, from: &[u8], to: &[u8]) -> bool {
        let (Some(from), Some(to)) = (Self::cstr(from), Self::cstr(to)) else {
            return false;
        };
        unsafe {
            MoveFileExA(PCSTR::from_raw(from.as_ptr() as *const u8), PCSTR::from_raw(to.as_ptr() as *const u8), MOVEFILE_REPLACE_EXISTING).is_ok()
        }
    }

    fn delete(&mut self, path: &[u8]) -> bool {
        let Some(cstr) = Self::cstr(path) else {
            return false;
        };
        unsafe { DeleteFileA(PCSTR::from_raw(cstr.as_ptr() as *const u8)).is_ok() }
    }
}

static STATE: Mutex<State> = Mutex::new(State { active: None, suppress_delete: false });

/// Finishes an atomic save after `fclose` has closed the temporary file handle.
fn finalize_save(paths: &SavePaths, world_saved: bool, close_result: u32, fs: &mut impl FileOps) -> FinalizeOutcome {
    if !world_saved {
        fs.delete(&paths.temp);
        return FinalizeOutcome::WriteFailed;
    }
    if close_result != 0 {
        let had_existing = fs.exists(&paths.target);
        fs.delete(&paths.temp);
        return FinalizeOutcome::CommitFailed { intact: had_existing.then(|| paths.target.clone()) };
    }

    let had_existing = fs.exists(&paths.target);
    if had_existing && !fs.replace(&paths.target, &paths.backup) {
        fs.delete(&paths.temp);
        return FinalizeOutcome::CommitFailed { intact: Some(paths.target.clone()) };
    }

    if fs.replace(&paths.temp, &paths.target) {
        return FinalizeOutcome::Committed;
    }

    fs.delete(&paths.temp);
    let intact = if had_existing {
        if fs.replace(&paths.backup, &paths.target) {
            Some(paths.target.clone())
        } else {
            Some(paths.backup.clone())
        }
    } else {
        None
    };
    FinalizeOutcome::CommitFailed { intact }
}

fn show_commit_error(paths: &SavePaths, intact: Option<&[u8]>) {
    let decode = |bytes: &[u8]| decode_with_encoding(bytes, game_encoding());
    match intact {
        Some(intact_path) => {
            let name = decode(intact_path);
            error!("Atomic save failed to commit; previous save left intact at {name}");
            missing_content::show_listing("The zoo could not be saved. Your previous save is intact at ", &[name], ".");
        }
        None => {
            let name = decode(&paths.target);
            error!("Atomic save failed to commit {name}");
            missing_content::show_listing("The zoo could not be saved to ", &[name], ".");
        }
    }
}

/// Records whether `ZTWorldMgr::save` succeeded for `file`. Called from the `ZTWorldMgr::save` port.
pub(crate) fn note_world_save(file: *const u32, succeeded: bool) {
    if let Some(active) = STATE.lock().unwrap().active.as_mut()
        && active.file == file as usize
    {
        active.world_saved = succeeded;
    }
}

/// Replacement for `saveGame`'s `fopen`: opens `<path>.tmp` read/write (`"w+b"`) so `save_trailer` can read back the
/// header and world data to checksum them, and remembers `<path>`.
unsafe extern "cdecl" fn open_save(path: u32, _mode: *const i8) -> *const u32 {
    let target = c_string_bytes(path);
    let paths = SavePaths::from_target(target);
    let Ok(temp_cstr) = CString::new(paths.temp.clone()) else {
        return std::ptr::null();
    };
    let file = unsafe { FOPEN.hooked()(temp_cstr.as_ptr() as u32, c"w+b".as_ptr()) };
    let mut state = STATE.lock().unwrap();
    if file.is_null() {
        state.active = None;
        state.suppress_delete = false;
        return std::ptr::null();
    }
    state.active = Some(ActiveSave { file: file as usize, paths, world_saved: false });
    state.suppress_delete = true;
    file
}

/// Replacement for `saveGame`'s `fclose`: closes the temporary file and commits or cleans up.
unsafe extern "cdecl" fn close_save(file: *const u32) -> u32 {
    let close_result = unsafe { FCLOSE.hooked()(file) };
    #[cfg(feature = "reimplementation-tests")]
    let close_result = if live_support::take_forced_fclose_failure() { u32::MAX } else { close_result };

    let active = {
        let mut state = STATE.lock().unwrap();
        let taken = state.active.take();
        if let Some(ref active) = taken
            && active.world_saved
        {
            // `saveGame` skips its `DeleteFileA` call when `ZTWorldMgr::save` returned true.
            state.suppress_delete = false;
        }
        taken
    };

    let Some(active) = active else {
        return close_result;
    };

    let mut fs = Win32FileOps;
    if let FinalizeOutcome::CommitFailed { intact } = finalize_save(&active.paths, active.world_saved, close_result, &mut fs) {
        show_commit_error(&active.paths, intact.as_deref());
    }
    close_result
}

/// Replacement for `saveGame`'s `DeleteFileA`: does nothing while a redirected save is in progress.
unsafe extern "stdcall" fn delete_file_save(path: *const u8) -> i32 {
    let suppressed = {
        let mut state = STATE.lock().unwrap();
        std::mem::take(&mut state.suppress_delete)
    };
    if suppressed {
        return 1;
    }
    let iat = get_module_base("zoo.exe") as u32 + DELETE_FILE_A_IMPORT_RVA;
    let real_addr: u32 = get_from_memory(iat);
    let real_delete = unsafe { function_at::<unsafe extern "stdcall" fn(*const u8) -> i32>(real_addr) };
    unsafe { real_delete(path) }
}

fn call_target(call: u32) -> u32 {
    (call + 5).wrapping_add(u32::from_le_bytes(get_from_memory(call + 1)))
}

fn check_rel_call(site: u32, expected_original: u32, replacement: u32, label: &str) -> anyhow::Result<()> {
    let opcode: u8 = get_from_memory(site);
    let target = call_target(site);
    anyhow::ensure!(
        opcode == 0xe8 && (target == expected_original || target == replacement),
        "no call to {label} at {site:#x}: opcode {opcode:#x}, target {target:#x}"
    );
    Ok(())
}

fn check_delete_file_call(replacement: u32) -> anyhow::Result<()> {
    let bytes: [u8; 6] = get_from_memory(SAVE_GAME_DELETE_FILE_CALL);
    let iat = get_module_base("zoo.exe") as u32 + DELETE_FILE_A_IMPORT_RVA;
    let is_original = bytes[0] == 0xff && bytes[1] == 0x15 && u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) == iat;
    let is_patched = bytes[0] == 0xe8 && bytes[5] == 0x90 && call_target(SAVE_GAME_DELETE_FILE_CALL) == replacement;
    anyhow::ensure!(
        is_original || is_patched,
        "no indirect call to DeleteFileA at {SAVE_GAME_DELETE_FILE_CALL:#x}: bytes {bytes:02x?}"
    );
    Ok(())
}

fn patch_save_game() -> anyhow::Result<()> {
    let fopen_rep = open_save as *const () as u32;
    let fclose_rep = close_save as *const () as u32;
    let delete_rep = delete_file_save as *const () as u32;

    // Validate all three call sites before patching any of them.
    check_rel_call(SAVE_GAME_FOPEN_CALL, FOPEN.address, fopen_rep, "fopen")?;
    check_rel_call(SAVE_GAME_FCLOSE_CALL, FCLOSE.address, fclose_rep, "fclose")?;
    check_delete_file_call(delete_rep)?;

    save_to_protected_memory(SAVE_GAME_FOPEN_CALL + 1, fopen_rep.wrapping_sub(SAVE_GAME_FOPEN_CALL + 5).to_le_bytes())?;
    save_to_protected_memory(SAVE_GAME_FCLOSE_CALL + 1, fclose_rep.wrapping_sub(SAVE_GAME_FCLOSE_CALL + 5).to_le_bytes())?;
    let rel = delete_rep.wrapping_sub(SAVE_GAME_DELETE_FILE_CALL + 5).to_le_bytes();
    save_to_protected_memory(SAVE_GAME_DELETE_FILE_CALL, [0xe8, rel[0], rel[1], rel[2], rel[3], 0x90])?;
    Ok(())
}

pub fn init() {
    if let Err(e) = patch_save_game() {
        error!("Atomic saves won't be used: {e:#}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    let delete_bytes: [u8; 6] = get_from_memory(SAVE_GAME_DELETE_FILE_CALL);
    vec![
        ("saveGame fopen call", call_target(SAVE_GAME_FOPEN_CALL) == open_save as *const () as u32),
        ("saveGame fclose call", call_target(SAVE_GAME_FCLOSE_CALL) == close_save as *const () as u32),
        (
            "saveGame DeleteFileA call",
            delete_bytes[0] == 0xe8 && delete_bytes[5] == 0x90 && call_target(SAVE_GAME_DELETE_FILE_CALL) == delete_file_save as *const () as u32,
        ),
    ]
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::{AtomicBool, Ordering};

    static FORCE_WORLD_SAVE_FAILURE: AtomicBool = AtomicBool::new(false);
    static FORCE_FCLOSE_FAILURE: AtomicBool = AtomicBool::new(false);

    pub(crate) struct FailureGuard(&'static AtomicBool);

    impl Drop for FailureGuard {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }

    pub(crate) fn force_world_save_failure() -> FailureGuard {
        FORCE_WORLD_SAVE_FAILURE.store(true, Ordering::SeqCst);
        FailureGuard(&FORCE_WORLD_SAVE_FAILURE)
    }

    pub(crate) fn force_fclose_failure() -> FailureGuard {
        FORCE_FCLOSE_FAILURE.store(true, Ordering::SeqCst);
        FailureGuard(&FORCE_FCLOSE_FAILURE)
    }

    pub(crate) fn take_forced_world_save_failure() -> bool {
        FORCE_WORLD_SAVE_FAILURE.swap(false, Ordering::SeqCst)
    }

    pub(crate) fn take_forced_fclose_failure() -> bool {
        FORCE_FCLOSE_FAILURE.swap(false, Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[derive(Default)]
    struct FakeFs {
        files: BTreeMap<Vec<u8>, Vec<u8>>,
        fail_replace: Vec<(Vec<u8>, Vec<u8>)>,
    }

    impl FakeFs {
        fn insert(&mut self, path: &[u8], data: &[u8]) {
            self.files.insert(path.to_vec(), data.to_vec());
        }

        fn get(&self, path: &[u8]) -> Option<&[u8]> {
            self.files.get(path).map(Vec::as_slice)
        }
    }

    impl FileOps for FakeFs {
        fn exists(&mut self, path: &[u8]) -> bool {
            self.files.contains_key(path)
        }

        fn replace(&mut self, from: &[u8], to: &[u8]) -> bool {
            if self.fail_replace.iter().any(|(f, t)| f == from && t == to) {
                return false;
            }
            let Some(data) = self.files.remove(from) else {
                return false;
            };
            self.files.insert(to.to_vec(), data);
            true
        }

        fn delete(&mut self, path: &[u8]) -> bool {
            self.files.remove(path).is_some()
        }
    }

    #[test]
    fn paths_append_ascii_suffixes_preserving_ansi_bytes() {
        let paths = SavePaths::from_target(b"C:\\Saves\\Caf\xe9.zoo".to_vec());
        assert_eq!(paths.target, b"C:\\Saves\\Caf\xe9.zoo");
        assert_eq!(paths.temp, b"C:\\Saves\\Caf\xe9.zoo.tmp");
        assert_eq!(paths.backup, b"C:\\Saves\\Caf\xe9.zoo.bak");
    }

    #[test]
    fn commit_moves_existing_to_backup_and_renames_temp() {
        let paths = SavePaths::from_target(b"zoo.zoo".to_vec());
        let mut fs = FakeFs::default();
        fs.insert(&paths.target, b"old");
        fs.insert(&paths.temp, b"new");

        assert_eq!(finalize_save(&paths, true, 0, &mut fs), FinalizeOutcome::Committed);
        assert_eq!(fs.get(&paths.target), Some(&b"new"[..]));
        assert_eq!(fs.get(&paths.backup), Some(&b"old"[..]));
        assert_eq!(fs.get(&paths.temp), None);
    }

    #[test]
    fn commit_without_existing_save_leaves_no_backup() {
        let paths = SavePaths::from_target(b"zoo.zoo".to_vec());
        let mut fs = FakeFs::default();
        fs.insert(&paths.temp, b"new");

        assert_eq!(finalize_save(&paths, true, 0, &mut fs), FinalizeOutcome::Committed);
        assert_eq!(fs.get(&paths.target), Some(&b"new"[..]));
        assert_eq!(fs.get(&paths.backup), None);
        assert_eq!(fs.get(&paths.temp), None);
    }

    #[test]
    fn failed_write_deletes_temp_and_preserves_target() {
        let paths = SavePaths::from_target(b"zoo.zoo".to_vec());
        let mut fs = FakeFs::default();
        fs.insert(&paths.target, b"old");
        fs.insert(&paths.temp, b"partial");

        assert_eq!(finalize_save(&paths, false, 0, &mut fs), FinalizeOutcome::WriteFailed);
        assert_eq!(fs.get(&paths.target), Some(&b"old"[..]));
        assert_eq!(fs.get(&paths.backup), None);
        assert_eq!(fs.get(&paths.temp), None);
    }

    #[test]
    fn failed_fclose_deletes_temp_and_reports_intact_target() {
        let paths = SavePaths::from_target(b"zoo.zoo".to_vec());
        let mut fs = FakeFs::default();
        fs.insert(&paths.target, b"old");
        fs.insert(&paths.temp, b"unflushed");

        assert_eq!(
            finalize_save(&paths, true, u32::MAX, &mut fs),
            FinalizeOutcome::CommitFailed { intact: Some(paths.target.clone()) }
        );
        assert_eq!(fs.get(&paths.target), Some(&b"old"[..]));
        assert_eq!(fs.get(&paths.temp), None);
    }

    #[test]
    fn failed_backup_move_deletes_temp_and_reports_intact_target() {
        let paths = SavePaths::from_target(b"zoo.zoo".to_vec());
        let mut fs = FakeFs::default();
        fs.insert(&paths.target, b"old");
        fs.insert(&paths.temp, b"new");
        fs.fail_replace.push((paths.target.clone(), paths.backup.clone()));

        assert_eq!(
            finalize_save(&paths, true, 0, &mut fs),
            FinalizeOutcome::CommitFailed { intact: Some(paths.target.clone()) }
        );
        assert_eq!(fs.get(&paths.target), Some(&b"old"[..]));
        assert_eq!(fs.get(&paths.temp), None);
    }

    #[test]
    fn failed_final_rename_restores_backup_when_possible() {
        let paths = SavePaths::from_target(b"zoo.zoo".to_vec());
        let mut fs = FakeFs::default();
        fs.insert(&paths.target, b"old");
        fs.insert(&paths.temp, b"new");
        fs.fail_replace.push((paths.temp.clone(), paths.target.clone()));

        assert_eq!(
            finalize_save(&paths, true, 0, &mut fs),
            FinalizeOutcome::CommitFailed { intact: Some(paths.target.clone()) }
        );
        assert_eq!(fs.get(&paths.target), Some(&b"old"[..]));
        assert_eq!(fs.get(&paths.backup), None);
        assert_eq!(fs.get(&paths.temp), None);
    }

    #[test]
    fn failed_final_rename_and_restore_reports_backup_path() {
        let paths = SavePaths::from_target(b"zoo.zoo".to_vec());
        let mut fs = FakeFs::default();
        fs.insert(&paths.target, b"old");
        fs.insert(&paths.temp, b"new");
        fs.fail_replace.push((paths.temp.clone(), paths.target.clone()));
        fs.fail_replace.push((paths.backup.clone(), paths.target.clone()));

        assert_eq!(
            finalize_save(&paths, true, 0, &mut fs),
            FinalizeOutcome::CommitFailed { intact: Some(paths.backup.clone()) }
        );
        assert_eq!(fs.get(&paths.backup), Some(&b"old"[..]));
        assert_eq!(fs.get(&paths.temp), None);
    }
}
