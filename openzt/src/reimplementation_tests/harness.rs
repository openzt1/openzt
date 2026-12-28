//! Generic, battery-agnostic plumbing for running a named list of comparison tests and logging
//! their pass/fail/skip outcome. `battery.rs` owns *what* runs and in what order (the
//! `RegisteredTest` lists and the detours that drive them); this module only knows how to run a
//! list and how to write the log lines every test shares the same format for.

use std::io::Write;

use tracing::{error, info};

use crate::{
    util::{get_from_memory, ref_from_memory, save_to_memory},
    zthabitat::habitat::ZTHabitat,
};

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

/// Live zoo loads and the time they took, since the last timings line.
pub(crate) static LOAD_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static LOAD_NANOS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Appends `unix seconds, duration in ms, label, detours toggled, toggle ms, zoo loads, load ms` to the timings file (`OPENZT_TEST_TIMINGS`, default
/// `openzt_test_timings.tsv` in the game directory), truncating it on the first call of the process. Written
/// unbuffered so a crash keeps everything already timed.
pub(crate) fn record_timing(label: &str, duration: std::time::Duration) {
    static FILE: std::sync::OnceLock<std::sync::Mutex<Option<std::fs::File>>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let path = std::env::var("OPENZT_TEST_TIMINGS")
            .unwrap_or_else(|_| "C:\\Program Files (x86)\\Microsoft Games\\Zoo Tycoon\\openzt_test_timings.tsv".to_string());
        std::sync::Mutex::new(std::fs::File::create(path).ok())
    });
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    if let Ok(mut guard) = file.lock()
        && let Some(file) = guard.as_mut()
    {
        use std::sync::atomic::Ordering::Relaxed;
        let _ = writeln!(
            file,
            "{:.3}\t{:.3}\t{label}\t{}\t{:.3}\t{}\t{:.3}",
            now.as_secs_f64(),
            duration.as_secs_f64() * 1000.0,
            crate::detour_toggles::TOGGLE_COUNT.swap(0, Relaxed),
            crate::detour_toggles::TOGGLE_NANOS.swap(0, Relaxed) as f64 / 1e6,
            LOAD_COUNT.swap(0, Relaxed),
            LOAD_NANOS.swap(0, Relaxed) as f64 / 1e6,
        );
    }
}

/// The comma-separated list `variable` holds, empty when unset. `@<path>` reads the list from a file (a shard's list can
/// exceed the 32,767 characters Windows allows an environment variable), where newlines also separate names.
fn filter_list(variable: &str) -> Result<String, String> {
    let Ok(value) = std::env::var(variable) else {
        return Ok(String::new());
    };
    let Some(path) = value.strip_prefix('@') else {
        return Ok(value);
    };
    let text = std::fs::read_to_string(path).map_err(|e| format!("{variable}: cannot read {path:?}: {e}"))?;
    let names: Vec<&str> = text.split([',', '\r', '\n']).map(str::trim).filter(|part| !part.is_empty()).collect();
    if names.is_empty() {
        return Err(format!("{variable}: {path:?} holds no names"));
    }
    Ok(names.join(","))
}

/// `(OPENZT_TEST_ONLY, OPENZT_TEST_SKIP)`, read once. A list that cannot be read ends the run as a failure, since running
/// with it ignored would select every test or none.
fn filters(failure_log: &mut Option<std::fs::File>) -> &'static (String, String) {
    static FILTERS: std::sync::OnceLock<Result<(String, String), String>> = std::sync::OnceLock::new();
    match FILTERS.get_or_init(|| Ok((filter_list("OPENZT_TEST_ONLY")?, filter_list("OPENZT_TEST_SKIP")?))) {
        Ok(filters) => filters,
        Err(reason) => {
            error!("{reason}");
            if let Some(log_file) = failure_log {
                let _ = log_file.write_all(format!("Test Failed test filter: {reason}\n").as_bytes());
            }
            std::process::exit(1);
        }
    }
}

/// Whether `name` is selected by a comma-separated `OPENZT_TEST_ONLY`/`OPENZT_TEST_SKIP` list: a part is a substring of the
/// test name, or the whole name when it starts with `=` (what `run_test_shards.py` passes, so one name never selects another).
fn filter_matches(list: &str, name: &str) -> bool {
    list.split(',').filter(|part| !part.is_empty()).any(|part| match part.strip_prefix('=') {
        Some(exact) => name == exact,
        None => name.contains(part),
    })
}

/// A zoo load, and tests that add or move things, leave habitats dirty. The first read of a dirty habitat recalculates it,
/// which draws from the game's generator, so only the first pole of a comparison would draw. Recalculating them before
/// each test, with the generator put back, keeps a test's result independent of which tests ran before it.
fn recalculate_dirty_habitats() {
    if !super::state_diff::LIVE_ZOO_LOADED.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let seed_address = crate::globals::get_module_base("zoo.exe") as u32 + GAME_RAND_SEED_RVA;
    let seed: u32 = get_from_memory(seed_address);
    let manager = crate::globals::globals().zthabitatmgr();
    let exhibits = (0..manager.exhibit_array.len()).map(|index| manager.exhibit_array.get_ptr(index));
    for habitat in exhibits.chain([manager.pending_habitat_ptr]).filter(|&habitat| habitat != 0) {
        let habitat = unsafe { ref_from_memory::<ZTHabitat>(habitat) };
        if habitat.characteristics_dirty != 0 {
            habitat.recalculate_characteristics();
        }
    }
    save_to_memory(seed_address, seed);
}

const GAME_RAND_SEED_RVA: u32 = 0x0023_8060;

/// Entries that clean up after other tests rather than test anything, so they run in every process whatever
/// `OPENZT_TEST_ONLY`/`OPENZT_TEST_SKIP` select. `run_test_shards.py` leaves them out of its test count (`FIXTURES`).
const EVERY_PROCESS: &[&str] = &["RELOAD_TEST_ZOO_AFTER_TANK_TESTS"];

/// Runs every entry in `tests` in order, logging an `info!` trace before each call so a crash mid-test
/// names the last test attempted in `openzt.log`, even though the per-test pass/fail/skip line only
/// lands in `failure_log` on that test's own return.
pub(crate) fn run_registered_tests(tests: &[RegisteredTest], failure_log: &mut Option<std::fs::File>) -> bool {
    let mut fail_flag = false;
    let (only, skip) = filters(failure_log);
    for test in tests {
        let filtered = (!only.is_empty() && !filter_matches(only, test.name)) || filter_matches(skip, test.name);
        if filtered && !EVERY_PROCESS.contains(&test.name) {
            continue;
        }
        if std::env::var_os("OPENZT_TEST_TRACE").is_some()
            && let Some(log_file) = failure_log
        {
            let _ = log_file.write_all(format!("Test Started {}
", test.name).as_bytes());
        }
        info!("Running {}", test.name);
        recalculate_dirty_habitats();
        #[cfg(feature = "perf-stats")]
        crate::perf_stats::reset();
        let state_before = super::state_diff::enabled().then(super::state_diff::take);
        let started = std::time::Instant::now();
        fail_flag |= (test.run)(failure_log);
        let elapsed = started.elapsed();
        record_timing(test.name, elapsed);
        if let Some(before) = state_before
            && let Some(change) = super::state_diff::describe(&before, &super::state_diff::take())
        {
            record_timing(&format!("STATE {}: {change}", test.name), std::time::Duration::ZERO);
        }
        // A slow test's busiest detours (self time, which includes the vanilla code each one calls), as `PERF` lines.
        #[cfg(feature = "perf-stats")]
        if elapsed >= std::time::Duration::from_secs(1)
            && let Ok((rows, _)) = crate::perf_stats::snapshot()
        {
            for row in rows.iter().take(6) {
                record_timing(&format!("PERF {} | {} calls | {}", test.name, row.calls, row.name), std::time::Duration::from_nanos(row.self_ns as u64));
            }
        }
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
    // Not zoo content: needs state the battery's boot point has not set up yet.
    ("ZTSCENARIOSIMPLEGOAL_EVAL_AWARD_COUNT", "ZTGameMgr not initialized"),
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

fn assert_modules_registered(modules: &[&str]) {
    for module in modules {
        assert!(crate::detour_toggles::has_module(module), "no detour matched {module:?}");
    }
}

/// Runs `body` with the detours of every module whose path contains one of `modules` switched off, so a vanilla pole
/// reaches vanilla in the callees too.
pub(crate) fn with_ports_off<R>(modules: &[&str], body: impl FnOnce() -> R) -> R {
    assert_modules_registered(modules);
    crate::detour_toggles::with_disabled(|path, _| modules.iter().any(|module| path.contains(module)), body)
}

/// Runs `body` with every registered detour named in `detours` (each `(module_substring, exact_detour_name)`) switched
/// off, restoring only those that were enabled. Panics if any `(module, name)` pair matches no registered detour, so a
/// typo or wrong naming convention (e.g. function name instead of constant name) cannot fail silently.
pub(crate) fn with_detours_off<R>(detours: &[(&str, &str)], body: impl FnOnce() -> R) -> R {
    for &(module, name) in detours {
        assert!(crate::detour_toggles::has_detour(module, name), "no detour matched ({module:?}, {name:?})");
    }
    crate::detour_toggles::with_disabled(
        |path, detour_name| detours.iter().any(|&(module, name)| path.contains(module) && detour_name == name),
        body,
    )
}

/// Runs `body` with every port switched off except those of modules whose path contains one of `keep`, so a vanilla pole
/// reaches vanilla in every callee, vtable calls included. The harness's own recorders stay on, and `ztscenario::keys`
/// stays on while `scenario_key_recorder` has a capture window open so vanilla cannot write the real `zoo.ini`.
pub(crate) fn with_all_ports_off<R>(keep: &[&str], body: impl FnOnce() -> R) -> R {
    assert_modules_registered(keep);
    let keep_scenario_keys = super::scenario_key_recorder::is_capturing();
    crate::detour_toggles::with_disabled(
        |path, _| {
            !path.contains("reimplementation_tests")
                && !(keep_scenario_keys && path.contains("ztscenario::keys"))
                && !keep.iter().any(|module| path.contains(module))
        },
        body,
    )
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
