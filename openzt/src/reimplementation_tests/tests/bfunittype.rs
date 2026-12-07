//! `BFUnitType` live tests.

use std::io::Write;

use tracing::error;

use crate::bfunittype::live_support as bfunittype_live_support;
use crate::reimplementation_tests::harness::write_success_line;

/// `BFUNITTYPE_DETOURS_ENABLED` - wiring check. `BFUnitType` has no detours yet, so this also checks that its
/// `init()` ran from `reimplementation_tests::init()`.
pub(crate) fn run_bfunittype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNITTYPE_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = bfunittype_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let mut failures: Vec<String> = Vec::new();
    if !bfunittype_live_support::initialised() {
        failures.push("bfunittype::init() was not called".to_string());
    }
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = failures.join("; ");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}
