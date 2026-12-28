//! Live checks for `ztgameopts.rs`.
//!
//! `ZTUI::gameopts::startNewGame` (`0x004ca15d`) replaces the active zoo and starts loading a new one,
//! so it cannot be called during the live battery; this module only checks detour wiring.

use crate::{
    reimplementation_tests::harness::{finish_test, write_success_line},
    ztgameopts::live_support,
};

pub(crate) fn run_ztgameopts_click_go_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGAMEOPTS_CLICK_GO_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, vec![format!("detours not enabled: {disabled:?}")], failure_log)
    }
}
