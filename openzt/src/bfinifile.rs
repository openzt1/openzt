//! `BFIniFile`: the settings of the game's `zoo.ini`, read and written through the Windows profile functions.
//!
//! `read` (`0x0041b55d`) and `write` (`0x004b298d`) handle one integer setting, over the string load (`0x0041b4bc`) and
//! save (`0x004b294a`). Their string arguments are `std::string` objects, or anything else whose first word is a
//! `char*`. The path of the file is a lazily built global string (`getFileName`, `0x0041b3f7`), which stays vanilla's
//! own. The imports are called through the game's import table.

use std::ffi::CString;

use openzt_detour::generated::{
    bfinifile::{READ, WRITE},
    standalone::{LOAD_INI_DEBUG_SETTINGS, LOAD_INI_VALUE_FLOAT, LOAD_INI_VALUE_STRING, SAVE_INI_VALUE_STRING},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfconfigfile::ini_compat::{c_sscanf_float, c_sscanf_int},
    globals::get_module_base,
    util::{game_import, get_from_memory, save_to_memory},
    vanilla_string::{self, c_string_bytes, VanillaString},
    zthelicopter::ATEXIT,
};

/// `getFileName`, which has no `generated.rs` entry: the path of `zoo.ini`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) const GET_FILE_NAME: openzt_detour::FunctionDef<unsafe extern "cdecl" fn() -> u32> = openzt_detour::FunctionDef::new(0x0041_b3f7);

/// The scratch buffer every profile call reads into.
pub(crate) const BUFFER_RVA: u32 = 0x0063_e500 - 0x40_0000;
const BUFFER_SIZE: u32 = 0x400;
/// When set, every string load writes what it read back to the file.
pub(crate) const WRITE_BACK_RVA: u32 = 0x0063_e900 - 0x40_0000;
/// The `std::string` holding the path, and the bit that says it is constructed.
pub(crate) const PATH_STRING_RVA: u32 = 0x0063_e4e0 - 0x40_0000;
const PATH_FLAGS_RVA: u32 = 0x0063_e4f0 - 0x40_0000;
const PATH_DESTRUCTOR_RVA: u32 = 0x0058_7609 - 0x40_0000;
/// The pointer to the extension that replaces the executable's.
const EXTENSION_RVA: u32 = 0x0064_bd28 - 0x40_0000;

/// `[debug]` globals read and updated by [`load_ini_debug_settings`] (`0x00579f4c`).
pub(crate) const LOG_CUTOFF_RVA: u32 = 0x0063_804c - 0x40_0000;
pub(crate) const SEND_LOGFILE_RVA: u32 = 0x0064_3e48 - 0x40_0000;
pub(crate) const SEND_DEBUGGER_RVA: u32 = 0x0064_3e44 - 0x40_0000;
pub(crate) const SEND_MESSAGE_BOX_RVA: u32 = 0x0064_3e4a - 0x40_0000;
pub(crate) const DELTA_LOG0_RVA: u32 = 0x0063_8054 - 0x40_0000;
pub(crate) const DELTA_LOG1_RVA: u32 = 0x0064_bd7c - 0x40_0000;

const GET_PRIVATE_PROFILE_STRING_IAT_RVA: u32 = 0x0062_d094 - 0x40_0000;
const WRITE_PRIVATE_PROFILE_STRING_IAT_RVA: u32 = 0x0062_d098 - 0x40_0000;
const GET_MODULE_FILE_NAME_IAT_RVA: u32 = 0x0062_d198 - 0x40_0000;

type GetPrivateProfileString = unsafe extern "system" fn(u32, u32, u32, u32, u32, u32) -> u32;
type WritePrivateProfileString = unsafe extern "system" fn(u32, u32, u32, u32) -> i32;
type GetModuleFileName = unsafe extern "system" fn(u32, u32, u32) -> u32;

fn address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// `BFIniFile::getFileName` (`0x0041b3f7`): the executable's path with its extension replaced, built on first use.
/// Building it goes through the scratch buffer.
pub(crate) fn file_name() -> u32 {
    let flags_address = address(PATH_FLAGS_RVA);
    let flags: u8 = get_from_memory(flags_address);
    let path = address(PATH_STRING_RVA);
    if flags & 1 == 0 {
        save_to_memory(flags_address, flags | 1);
        vanilla_string::construct_buffer(path, 8);
        save_to_memory(get_from_memory::<u32>(path + 4), 0u8);
        unsafe { ATEXIT.original()(address(PATH_DESTRUCTOR_RVA)) };
    }
    if get_from_memory::<u32>(path) == get_from_memory::<u32>(path + 4) {
        let buffer = address(BUFFER_RVA);
        unsafe { game_import::<GetModuleFileName>(GET_MODULE_FILE_NAME_IAT_RVA)(0, buffer, BUFFER_SIZE) };
        let module = c_string_bytes(buffer);
        let length = module.iter().rposition(|&byte| byte == b'.').unwrap_or(module.len()) as u32;
        vanilla_string::assign_range(path, buffer, buffer + length);
        let extension: u32 = get_from_memory(address(EXTENSION_RVA));
        vanilla_string::append_range(path, extension, extension + c_string_bytes(extension).len() as u32);
    }
    get_from_memory(path)
}

/// Reads the setting `key` of `section` into the scratch buffer, `default` when the file lacks it.
fn read_into_buffer(section: u32, key: u32, default: u32) {
    let file = file_name();
    let buffer = address(BUFFER_RVA);
    unsafe { game_import::<GetPrivateProfileString>(GET_PRIVATE_PROFILE_STRING_IAT_RVA)(section, key, default, buffer, BUFFER_SIZE, file) };
}

fn write_setting(section: u32, key: u32, value: u32) {
    let file = file_name();
    unsafe { game_import::<WritePrivateProfileString>(WRITE_PRIVATE_PROFILE_STRING_IAT_RVA)(section, key, value, file) };
}

fn write_back(section: u32, key: u32) {
    if get_from_memory::<u8>(address(WRITE_BACK_RVA)) != 0 {
        let value = VanillaString::from_bytes(&c_string_bytes(address(BUFFER_RVA)));
        write_setting(section, key, value.words()[0]);
    }
}

/// `LoadIniValueString` (`0x0041b4bc`): constructs at `out` the string value of the setting, from the `std::string`s
/// `section`, `key` and `default`. Returns `out`.
pub(crate) fn load_value_string(out: u32, section: u32, key: u32, default: u32) -> u32 {
    let (section, key): (u32, u32) = (get_from_memory(section), get_from_memory(key));
    read_into_buffer(section, key, get_from_memory(default));
    write_back(section, key);
    let buffer = address(BUFFER_RVA);
    let length = c_string_bytes(buffer).len() as u32;
    save_to_memory(out, [0u32; 3]);
    vanilla_string::construct_range(out, buffer, buffer + length);
    out
}

/// `SaveIniValueString` (`0x004b294a`): writes the `std::string` `value` as the setting.
pub(crate) fn save_value_string(section: u32, key: u32, value: u32) {
    write_setting(get_from_memory(section), get_from_memory(key), get_from_memory(value));
}

/// `BFIniFile::read` (`0x0041b55d`): the setting as an integer. `default` stands for a missing setting and for one
/// that does not start with a number.
pub(crate) fn read(section: u32, key: u32, default: i32) -> i32 {
    let (section, key): (u32, u32) = (get_from_memory(section), get_from_memory(key));
    let text = CString::new(default.to_string()).unwrap_or_default();
    read_into_buffer(section, key, text.as_ptr() as u32);
    write_back(section, key);
    c_sscanf_int(&c_string_bytes(address(BUFFER_RVA))).unwrap_or(default)
}

/// Convenience wrapper over [`read`] for Rust byte-slice section and key names.
pub(crate) fn read_int(section: &[u8], key: &[u8], default: i32) -> i32 {
    let section = VanillaString::from_bytes(section);
    let key = VanillaString::from_bytes(key);
    let s = section.words();
    let k = key.words();
    read(s.as_ptr() as u32, k.as_ptr() as u32, default)
}

/// `BFIniFile::write` (`0x004b298d`): writes the integer as the setting.
pub(crate) fn write(section: u32, key: u32, value: i32) {
    let text = CString::new(value.to_string()).unwrap_or_default();
    write_setting(get_from_memory(section), get_from_memory(key), text.as_ptr() as u32);
}

/// Formats `value` as `%f` (six fractional digits) with MSVC CRT's round-half-away-from-zero rule.
///
/// Rust's `{:.6}` rounds exact ties (odd multiples of `1/128`, e.g. `0.0078125`) to even, whereas the game's CRT
/// rounds them away from zero (`"0.007813"`). For every `f32` below `2^23` (above which every `f32` is already an
/// exact integer), `f64::from(value).abs() * 1_000_000.0` is exact in `f64` (24 + 14 = 38 <= 53 significand bits), so
/// `f64::round` performs exact round-half-away-from-zero.
fn format_crt_float(value: f32) -> String {
    let wide = f64::from(value);
    if !wide.is_finite() || wide.abs() >= 8_388_608.0 {
        return format!("{wide:.6}");
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let scaled = (wide.abs() * 1_000_000.0).round() as u64;
    let whole = scaled / 1_000_000;
    let frac = scaled % 1_000_000;
    format!("{sign}{whole}.{frac:06}")
}

/// `LoadIniValueFloat` (`0x0052211d`): the setting as a float, formatting `default` with `%f` for the profile default
/// and parsing the read string with `%f` (`default` stands for a missing or non-numeric setting).
pub(crate) fn load_value_float(section: u32, key: u32, default: f32) -> f32 {
    let (section, key): (u32, u32) = (get_from_memory(section), get_from_memory(key));
    let text = CString::new(format_crt_float(default)).unwrap_or_default();
    read_into_buffer(section, key, text.as_ptr() as u32);
    write_back(section, key);
    c_sscanf_float(&c_string_bytes(address(BUFFER_RVA))).unwrap_or(default)
}

/// `LoadIniDebugSettings` (`0x00579f4c`): reloads the six `[debug]` globals from `zoo.ini`, using each global's
/// current value as its fallback default. Always returns `1`.
pub(crate) fn load_ini_debug_settings() -> u32 {
    let section = c"debug".as_ptr() as u32;
    let section_ptr = &section as *const u32 as u32;
    let read_key = |key: &std::ffi::CStr, default: i32| -> i32 {
        let key_word = key.as_ptr() as u32;
        read(section_ptr, &key_word as *const u32 as u32, default)
    };

    let log_cutoff = read_key(c"logCutoff", get_from_memory::<i32>(address(LOG_CUTOFF_RVA)));
    save_to_memory(address(LOG_CUTOFF_RVA), log_cutoff);

    let send_logfile = read_key(c"sendLogfile", i32::from(get_from_memory::<u8>(address(SEND_LOGFILE_RVA))));
    save_to_memory(address(SEND_LOGFILE_RVA), u8::from(send_logfile != 0));

    let send_debugger = read_key(c"sendDebugger", i32::from(get_from_memory::<u8>(address(SEND_DEBUGGER_RVA))));
    save_to_memory(address(SEND_DEBUGGER_RVA), u8::from(send_debugger != 0));

    let send_message_box = read_key(c"sendMessageBox", i32::from(get_from_memory::<u8>(address(SEND_MESSAGE_BOX_RVA))));
    save_to_memory(address(SEND_MESSAGE_BOX_RVA), u8::from(send_message_box != 0));

    let delta_log0 = read_key(c"deltaLog0", get_from_memory::<i32>(address(DELTA_LOG0_RVA)));
    save_to_memory(address(DELTA_LOG0_RVA), delta_log0);

    let delta_log1 = read_key(c"deltaLog1", get_from_memory::<i32>(address(DELTA_LOG1_RVA)));
    save_to_memory(address(DELTA_LOG1_RVA), delta_log1);

    1
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(READ)]
    unsafe extern "cdecl" fn read_detour(section: *const u32, key: *const u32, default: u32) -> u32 {
        read(section as u32, key as u32, default as i32) as u32
    }

    #[detour(WRITE)]
    unsafe extern "cdecl" fn write_detour(section: *const u32, key: *const u32, value: i32) {
        write(section as u32, key as u32, value);
    }

    #[detour(LOAD_INI_VALUE_STRING)]
    unsafe extern "cdecl" fn load_value_string_detour(out: *const u32, section: *const u32, key: *const u32, default: *const u32) -> *const u32 {
        load_value_string(out as u32, section as u32, key as u32, default as u32) as *const u32
    }

    #[detour(SAVE_INI_VALUE_STRING)]
    unsafe extern "cdecl" fn save_value_string_detour(section: *const u32, key: *const u32, value: *const u32) {
        save_value_string(section as u32, key as u32, value as u32);
    }

    #[detour(LOAD_INI_VALUE_FLOAT)]
    unsafe extern "cdecl" fn load_value_float_detour(section: *const u32, key: *const u32, default: f32) -> f32 {
        load_value_float(section as u32, key as u32, default)
    }

    #[detour(LOAD_INI_DEBUG_SETTINGS)]
    unsafe extern "stdcall" fn load_ini_debug_settings_detour() -> u32 {
        load_ini_debug_settings()
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise BFIniFile detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::format_crt_float;

    #[test]
    fn format_crt_float_rounds_ties_away_from_zero() {
        assert_eq!(format_crt_float(0.0), "0.000000");
        assert_eq!(format_crt_float(-0.0), "-0.000000");
        assert_eq!(format_crt_float(0.0078125), "0.007813");
        assert_eq!(format_crt_float(-0.0078125), "-0.007813");
        assert_eq!(format_crt_float(0.0234375), "0.023438");
        assert_eq!(format_crt_float(-2.5), "-2.500000");
        assert_eq!(format_crt_float(16_777_216.0), "16777216.000000");
    }
}
