//! Scenario progress INI key helpers: `sGetKey` (`0x004cab6a`) and `sSetKey` (`0x0048a80a`).

use std::ffi::c_void;

use openzt_detour::generated::standalone::{S_GET_KEY, S_SET_KEY};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfinifile;
use crate::globals::get_module_base;
use crate::util::get_from_memory;

/// `PTR_s_scenario_00641530`: pointer to the `"scenario"` INI section C-string (`zoo.exe` RVA).
const SCENARIO_SECTION_PTR_RVA: u32 = 0x0024_1530;

/// `sGetKey` (`0x004cab6a`): reads the scenario progress integer for `key` (a vanilla `std::string`) from the
/// `[scenario]` section of `zoo.ini`, defaulting to `3` when `key` is empty or the setting is missing/non-numeric.
pub(crate) fn s_get_key(key: u32) -> i32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(value) = crate::reimplementation_tests::scenario_key_recorder::intercept_get_key(key) {
        return value;
    }

    let begin: u32 = get_from_memory(key);
    let end: u32 = get_from_memory(key + 4);
    if begin == end {
        return 3;
    }

    let base = get_module_base("zoo.exe") as u32;
    let section_cstr: u32 = get_from_memory(base + SCENARIO_SECTION_PTR_RVA);
    bfinifile::read(&section_cstr as *const u32 as u32, key, 3)
}

/// `sSetKey` (`0x0048a80a`): writes the scenario progress integer `value` for `key` (a vanilla `std::string`) to the
/// `[scenario]` section of `zoo.ini`.
pub(crate) fn s_set_key(key: u32, value: i32) {
    #[cfg(feature = "reimplementation-tests")]
    if crate::reimplementation_tests::scenario_key_recorder::intercept_set_key(key, value) {
        return;
    }

    let base = get_module_base("zoo.exe") as u32;
    let section_cstr: u32 = get_from_memory(base + SCENARIO_SECTION_PTR_RVA);
    bfinifile::write(&section_cstr as *const u32 as u32, key, value);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(S_GET_KEY)]
    unsafe extern "cdecl" fn s_get_key_detour(key: *const c_void) -> i32 {
        s_get_key(key as u32)
    }

    #[detour(S_SET_KEY)]
    unsafe extern "cdecl" fn s_set_key_detour(key: *const c_void, value: i32) {
        s_set_key(key as u32, value);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztscenario keys detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
