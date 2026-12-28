//! Gives a process its own `zoo.ini` (`OPENZT_SIM_INI=<path>`), so several determinism runs can go at once. A zoo load
//! writes to the settings (vanilla appends a scenario's unlocks every time), so runs sharing the file would see each
//! other's writes. The game reaches its settings only through the two profile functions redirected here.

use std::{ffi::CStr, ffi::CString, sync::OnceLock};

use retour::GenericDetour;
use tracing::{error, info};
use windows::{
    core::s,
    Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress},
};

type GetProfileString = unsafe extern "system" fn(*const u8, *const u8, *const u8, *mut u8, u32, *const u8) -> u32;
type WriteProfileString = unsafe extern "system" fn(*const u8, *const u8, *const u8, *const u8) -> i32;

static PATH: OnceLock<CString> = OnceLock::new();
static GET: OnceLock<GenericDetour<GetProfileString>> = OnceLock::new();
static WRITE: OnceLock<GenericDetour<WriteProfileString>> = OnceLock::new();

/// The private copy in place of any `zoo.ini`, and every other file name unchanged.
unsafe fn redirected(file: *const u8) -> *const u8 {
    let Some(path) = PATH.get() else { return file };
    if file.is_null() {
        return file;
    }
    let name = unsafe { CStr::from_ptr(file.cast()) }.to_bytes();
    let base = name.rsplit(|&c| c == b'\\' || c == b'/').next().unwrap_or(name);
    if base.eq_ignore_ascii_case(b"zoo.ini") {
        path.as_ptr().cast()
    } else {
        file
    }
}

unsafe extern "system" fn get_profile_string(section: *const u8, key: *const u8, default: *const u8, out: *mut u8, size: u32, file: *const u8) -> u32 {
    match GET.get() {
        Some(detour) => unsafe { detour.call(section, key, default, out, size, redirected(file)) },
        None => 0,
    }
}

unsafe extern "system" fn write_profile_string(section: *const u8, key: *const u8, value: *const u8, file: *const u8) -> i32 {
    match WRITE.get() {
        Some(detour) => unsafe { detour.call(section, key, value, redirected(file)) },
        None => 0,
    }
}

pub(super) fn init() {
    let Some(path) = std::env::var_os("OPENZT_SIM_INI") else { return };
    let Ok(path) = CString::new(path.to_string_lossy().as_bytes()) else {
        error!("ini redirect: OPENZT_SIM_INI contains NUL");
        return;
    };
    let _ = PATH.set(path);
    unsafe {
        let kernel32 = GetModuleHandleA(s!("kernel32.dll")).expect("kernel32 is loaded");
        let (Some(get), Some(write)) = (GetProcAddress(kernel32, s!("GetPrivateProfileStringA")), GetProcAddress(kernel32, s!("WritePrivateProfileStringA"))) else {
            error!("ini redirect: could not find the profile functions");
            return;
        };
        let get: GetProfileString = std::mem::transmute(get);
        let write: WriteProfileString = std::mem::transmute(write);
        let result = GenericDetour::new(get, get_profile_string).and_then(|detour| {
            let _ = GET.set(detour);
            GET.get().expect("just set").enable()?;
            let detour = GenericDetour::new(write, write_profile_string)?;
            let _ = WRITE.set(detour);
            WRITE.get().expect("just set").enable()
        });
        match result {
            Ok(()) => info!("ini redirect installed"),
            Err(e) => error!("ini redirect failed: {e:?}"),
        }
    }
}
