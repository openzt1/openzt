//! Runtime on/off switches for every `#[detour_mod]` detour, registered by the macro-generated
//! `init_detours()` (live-test builds only). Lets a test run vanilla's own body for a whole set of
//! ported functions at once, e.g. every `LOAD`/`INIT_AFTER_LOAD` port, to compare what vanilla
//! produces with what the ports produce.

use std::sync::Mutex;

struct Toggle {
    module_path: &'static str,
    name: &'static str,
    set_enabled: fn(bool),
}

static TOGGLES: Mutex<Vec<Toggle>> = Mutex::new(Vec::new());

pub(crate) fn register(module_path: &'static str, name: &'static str, set_enabled: fn(bool)) {
    TOGGLES.lock().unwrap().push(Toggle { module_path, name, set_enabled });
}

/// Enables or disables every registered detour for which `select(module_path, name)` holds. Returns the
/// `module::NAME` of each one switched. The toggles are idempotent, so switching a detour that is
/// already in the requested state is harmless.
pub(crate) fn set_enabled(enabled: bool, select: impl Fn(&str, &str) -> bool) -> Vec<String> {
    let toggles = TOGGLES.lock().unwrap();
    let mut switched = Vec::new();
    for toggle in toggles.iter().filter(|toggle| select(toggle.module_path, toggle.name)) {
        (toggle.set_enabled)(enabled);
        switched.push(format!("{}::{}", toggle.module_path, toggle.name));
    }
    switched
}
