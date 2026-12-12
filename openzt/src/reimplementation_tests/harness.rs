//! Generic, battery-agnostic plumbing for running a named list of comparison tests and logging
//! their pass/fail/skip outcome. `battery.rs` owns *what* runs and in what order (the
//! `RegisteredTest` lists and the detours that drive them); this module only knows how to run a
//! list and how to write the log lines every test shares the same format for.

use std::io::Write;

use tracing::{error, info};

/// A single named entry in a reimplementation-comparison battery's ordered test list. See
/// `battery.rs`'s `early_tests`/`always_late_tests`/`live_zoo_tests` for how these lists are
/// built and why their order matters.
pub(crate) struct RegisteredTest {
    /// Matches the `test_name` the function itself logs under - reused to write an explicit skip
    /// line for a `live_zoo_tests` entry when `run_load_live_zoo` fails, so a gap between the
    /// battery's start/finish markers is always explained by a line in the log, not silence.
    pub(crate) name: &'static str,
    pub(crate) run: fn(&mut Option<std::fs::File>) -> bool,
}

/// Writes a `===`-delimited marker line to the battery's log file - used both for the
/// "N tests expected" line `detour_target` writes when it (re)creates the log, and the
/// "battery finished" line `run_on_completion_reset_test_and_exit` writes at the very end. If the
/// process crashes or hangs mid-battery, the log simply ends without a finish marker, and comparing
/// the number of `Test Passed`/`Test Failed` lines actually present against the expected count named
/// in the start marker shows exactly how far it got.
pub(crate) fn write_battery_marker(failure_log: &mut Option<std::fs::File>, message: &str) {
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("=== {} ===\n", message).as_bytes());
    }
}

/// Runs every entry in `tests` in order, logging an `info!` trace before each call so a crash mid-test
/// names the last test attempted in `openzt.log`, even though the per-test pass/fail/skip line only
/// lands in `failure_log` on that test's own return.
pub(crate) fn run_registered_tests(tests: &[RegisteredTest], failure_log: &mut Option<std::fs::File>) -> bool {
    let mut fail_flag = false;
    for test in tests {
        if let Ok(only) = std::env::var("OPENZT_TEST_ONLY")
            && !only.split(',').any(|part| test.name.contains(part))
        {
            continue;
        }
        if let Ok(skip) = std::env::var("OPENZT_TEST_SKIP")
            && skip.split(',').any(|part| !part.is_empty() && test.name.contains(part))
        {
            continue;
        }
        if std::env::var_os("OPENZT_TEST_TRACE").is_some()
            && let Some(log_file) = failure_log
        {
            let _ = log_file.write_all(format!("Test Started {}
", test.name).as_bytes());
        }
        info!("Running {}", test.name);
        fail_flag |= (test.run)(failure_log);
    }
    fail_flag
}

/// `(test name, reason)` for every test that logged a `(skipped: reason)` pass line.
static SKIPS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Skips whose reason is expected in any run: the test cannot run in this build profile.
const ALLOWED_SKIP_REASONS: &[&str] = &["debug build"];

/// Skips that the current test zoo causes because it lacks the state the test needs (an animal with a food target, a
/// habitat with ambients, ...). Each entry is a gap in the fixture, not an acceptable outcome: remove it once the zoo
/// has what the test needs.
const KNOWN_ZOO_GAPS: &[(&str, &str)] = &[
    // The zoo has no animal with an active food target (the gap that hid the ZTScenery::load food bug).
    ("ZTHABITAT_REMOVE_FOOD_TARGET_SMOKE_LIVE", "no live animal with an active food target"),
    ("ZTHABITAT_REMOVE_SPECIES_SMOKE_LIVE", "no live habitat with a populated ambients vector"),
    ("ZTHABITAT_RECREATE_OAS_SMOKE_LIVE", "no live habitat with a populated viewing-areas vector"),
    ("ZTHABITATMGR_HABITAT_TILE_CHANGED_SMOKE_LIVE", "no non-null neighbor slots found"),
    // Not zoo content: both need state the battery's boot point has not set up yet.
    ("ZTSCENARIOSIMPLEGOAL_EVAL_AWARD_COUNT", "ZTGameMgr not initialized"),
    ("ZTMARKETINGMGR_LOAD_CONFIGURATIONS", "no path captured"),
];

fn skip_parts(test_name: &str) -> Option<(&str, &str)> {
    let (name, rest) = test_name.split_once(" (skipped: ")?;
    // A detail string like "nearest checks: 14 (skipped: 2)" is not a skip; the marker follows the bare test name.
    if name.contains(' ') {
        return None;
    }
    Some((name, rest.strip_suffix(')').unwrap_or(rest)))
}

/// The skips the battery recorded, split into `(unexpected, known zoo gaps)`. Unexpected ones fail the battery.
pub(crate) fn classify_skips() -> (Vec<String>, Vec<String>) {
    let skips = SKIPS.lock().unwrap();
    let (mut unexpected, mut gaps) = (Vec::new(), Vec::new());
    for (name, reason) in skips.iter() {
        let line = format!("{name} ({reason})");
        if ALLOWED_SKIP_REASONS.iter().any(|allowed| reason.starts_with(allowed)) {
            continue;
        }
        if KNOWN_ZOO_GAPS.iter().any(|(gap_name, gap_reason)| name.starts_with(gap_name) && reason.starts_with(gap_reason)) {
            gaps.push(line);
        } else {
            unexpected.push(line);
        }
    }
    (unexpected, gaps)
}

pub(crate) fn write_success_line(failure_log: &mut Option<std::fs::File>, test_name: &str) {
    if let Some((name, reason)) = skip_parts(test_name) {
        SKIPS.lock().unwrap().push((name.to_string(), reason.to_string()));
    }
    let success_line = format!("Test Passed {}\n", test_name);
    if let Some(log_file) = failure_log
        && let Err(write_err) = log_file.write_all(success_line.as_bytes())
    {
        tracing::error!("Failed to write to failure log: {}", write_err);
    }
}

/// Common tail for a `run_..._test` function that accumulates mismatch messages into a
/// `Vec<String>` as it goes: logs and writes a pass line if `failures` is empty, otherwise logs
/// each message via `error!` and writes one joined `Test Failed` line, matching every hand-written
/// copy of this tail across `tests/*.rs`. Returns the same "did it fail" bool those copies do.
pub(crate) fn finish_test(test_name: &str, failures: Vec<String>, failure_log: &mut Option<std::fs::File>) -> bool {
    crate::ztguide::live_support::teardown_standalone_guides();
    crate::ztguest::live_support::teardown_standalone_guests();
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        for msg in &failures {
            error!("{}: {}", test_name, msg);
        }
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, failures.join("; ")).as_bytes());
        }
        true
    }
}
