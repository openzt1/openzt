//! Live tests for the loaded-type snapshot fixture (`reimplementation_tests/type_snapshot.rs`), the shared harness of
//! `type-config-loaders-plan.md`.
//!
//! - `TYPE_SNAPSHOT_CAPTURE`: captures every loaded type, twice, and requires the two renderings to match (heap addresses
//!   are masked). Writes the rendering to `OPENZT_TYPE_SNAPSHOT` (default `openzt_type_snapshot.txt` in the game
//!   directory) and, when `OPENZT_TYPE_SNAPSHOT_BASELINE` names an earlier rendering, fails on any difference from it:
//!   run once with `OPENZT_DETOURS_OFF=*` for vanilla's loaders, then again with the port installed. Reports how many types
//!   each class has and fails when the install has no building with slots or no user type, because the loader stages need
//!   those cases covered. Upgrades are not loader output (the list is empty after boot and filled by `addUpgrade` at runtime), so
//!   they are covered by `TYPE_SNAPSHOT_LIVE_ZOO`, and by seeding a scratch clone in the loader stages. Runs before every other test, while the types are as boot left them.
//! - `TYPE_SNAPSHOT_LIVE_ZOO` (live zoo): the capture after the test zoo loads, twice, and the buildings with upgrades the zoo adds.
//! - `TYPE_SNAPSHOT_DECODER`: vanilla's own constructor over a standalone animal type, decoded: every string the
//!   constructor builds reads as an empty string, the three category trees as empty trees, and the type name round-trips.
//! - `TYPE_SNAPSHOT_DIFF`: the diff over synthetic renderings (identical, a capacity-only change, a changed line, a type
//!   present on one side only).

use std::io::Write;

use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::reimplementation_tests::type_snapshot::{capture, decode_struct, diff, strip_capacity, CLASSES};
use crate::ztunittype::live_support::{build_standalone_unit_type, destroy_standalone_unit_type, UnitTypeKind};

const MAX_FAILURES: usize = 40;
const DEFAULT_OUTPUT: &str = r"C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\openzt_type_snapshot.txt";

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

/// Classes with no instance of their own: abstract bases, plus `BFOverlayType`, which no install type uses.
const OPTIONAL_CLASSES: &[&str] = &["BFEntityType", "BFOverlayType", "BFUnitType", "ZTUnitType", "ZTStaffType"];

/// `TYPE_SNAPSHOT_CAPTURE`
pub(crate) fn run_type_snapshot_capture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "TYPE_SNAPSHOT_CAPTURE";
    let mut failures: Vec<String> = Vec::new();

    let first = capture();
    let second = capture();
    let (first_text, second_text) = (first.render(), second.render());
    // The types are read; later tests expect ordinary heap contents.
    crate::reimplementation_tests::alloc_poison::set_poison(false);
    if first_text != second_text {
        let differences = diff(&first_text, &second_text, false, 6);
        fail(&mut failures, format!("two captures of the same boot differ: {differences:?}"));
    }
    if first.types.is_empty() {
        fail(&mut failures, "no types were captured".to_string());
    }

    let coverage = first.coverage();
    let summary: Vec<String> = coverage.classes.iter().map(|(class, count)| format!("{class}={}", count.types)).collect();
    write_battery_marker(
        failure_log,
        &format!(
            "type snapshot: {} types ({}); {} buildings with slots, {} with upgrades, {} user types",
            first.types.len(),
            summary.join(" "),
            coverage.building_types_with_slots,
            coverage.building_types_with_upgrades,
            coverage.user_types
        ),
    );
    let unmapped: Vec<String> = coverage.classes.iter().filter(|(_, count)| count.unmapped_heap_words > 0).map(|(class, count)| format!("{class}={}", count.unmapped_heap_words)).collect();
    write_battery_marker(failure_log, &format!("type snapshot: heap words outside any recognised member: {}", if unmapped.is_empty() { "none".to_string() } else { unmapped.join(" ") }));

    for &(class, _, _) in CLASSES {
        if !coverage.classes.contains_key(class) && !OPTIONAL_CLASSES.contains(&class) {
            fail(&mut failures, format!("the install has no {class}"));
        }
    }
    if coverage.unknown_vtable_types != 0 {
        fail(&mut failures, format!("{} types have a vtable that is not in type_snapshot::CLASSES", coverage.unknown_vtable_types));
    }
    if coverage.building_types_with_slots == 0 {
        fail(&mut failures, "no building type with slots: the building loader stage has nothing to compare".to_string());
    }
    if coverage.user_types == 0 {
        fail(&mut failures, "no user type (.ucs/.ucb): the user-type branches have nothing to compare".to_string());
    }

    let output = std::env::var("OPENZT_TYPE_SNAPSHOT").unwrap_or_else(|_| DEFAULT_OUTPUT.to_string());
    match std::fs::File::create(&output).and_then(|mut file| file.write_all(first_text.as_bytes())) {
        Ok(()) => {}
        Err(e) => fail(&mut failures, format!("could not write {output}: {e}")),
    }

    if let Ok(baseline_path) = std::env::var("OPENZT_TYPE_SNAPSHOT_BASELINE") {
        match std::fs::read_to_string(&baseline_path) {
            Ok(baseline) => {
                let differences = diff(&baseline, &first_text, true, MAX_FAILURES);
                write_battery_marker(failure_log, &format!("type snapshot: {} differences from baseline {baseline_path}", differences.len()));
                for difference in differences {
                    fail(&mut failures, format!("differs from baseline: {difference}"));
                }
            }
            Err(e) => fail(&mut failures, format!("could not read baseline {baseline_path}: {e}")),
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `TYPE_SNAPSHOT_DECODER`
pub(crate) fn run_type_snapshot_decoder_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "TYPE_SNAPSHOT_DECODER";
    let mut failures: Vec<String> = Vec::new();

    let fixture = build_standalone_unit_type(UnitTypeKind::Animal, 0, "openzt_snapshot_type", "x");
    let lines = decode_struct(fixture.address(), 0x49c, "ZTAnimalType");
    let line_at = |offset: u32| lines.iter().find(|line| line.starts_with(&format!("+{offset:#05x} "))).cloned();

    for (what, offset) in [("family name", 0x1b4), ("genus name", 0x1c0), ("string +0x1cc", 0x1cc), ("ambients name", 0x3bc), ("plaque image name", 0x450), ("general info text name", 0x45c), ("pref icon", 0x468), ("anim root", 0x478)] {
        match line_at(offset) {
            Some(line) if line.contains("buf") && line.ends_with("s\"\"") => {}
            other => fail(&mut failures, format!("{what} (+{offset:#x}) should decode as an empty string, got {other:?}")),
        }
    }
    for (what, offset) in [("compatible animals", 0x2c0), ("suitable objects", 0x2cc), ("compatible terrain", 0x2d8)] {
        match line_at(offset) {
            Some(line) if line.ends_with("tree n=0") => {}
            other => fail(&mut failures, format!("{what} (+{offset:#x}) should decode as an empty tree, got {other:?}")),
        }
    }
    match line_at(0x98) {
        Some(line) if line.contains("s\"openzt_snapshot_type\"") => {}
        other => fail(&mut failures, format!("the type name (+0x98) should decode as its text, got {other:?}")),
    }
    match line_at(0) {
        Some(line) if line.ends_with("vtbl:ZTAnimalType") => {}
        other => fail(&mut failures, format!("the vtable should decode as the class, got {other:?}")),
    }
    let first = decode_struct(fixture.address(), 0x49c, "ZTAnimalType");
    if first != lines {
        fail(&mut failures, "decoding the same fixture twice gave different lines".to_string());
    }
    if !destroy_standalone_unit_type(fixture) {
        fail(&mut failures, "the standalone type's guard words were overwritten".to_string());
    }

    finish_test(test_name, failures, failure_log)
}

fn snapshot_text(lines: &[(&str, &[&str])]) -> String {
    let mut text = String::from("# openzt type snapshot v1\n");
    for (key, body) in lines {
        text.push_str(&format!("type {key} size=0x10 digest=0000000000000000\n"));
        for line in *body {
            text.push_str(&format!("  {line}\n"));
        }
    }
    text
}

/// `TYPE_SNAPSHOT_DIFF`
pub(crate) fn run_type_snapshot_diff_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "TYPE_SNAPSHOT_DIFF";
    let mut failures: Vec<String> = Vec::new();

    let base = snapshot_text(&[("ZTAnimalType lion/m", &["+0x098 buf cap=16 s\"lion\"", "+0x1b4 0x5"]), ("ZTFenceType wall/x", &["+0x100 0x1"])]);
    if !diff(&base, &base, true, 10).is_empty() {
        fail(&mut failures, "identical renderings differ".to_string());
    }

    let recapacitated = snapshot_text(&[("ZTAnimalType lion/m", &["+0x098 buf cap=32 s\"lion\"", "+0x1b4 0x5"]), ("ZTFenceType wall/x", &["+0x100 0x1"])]);
    if !diff(&base, &recapacitated, true, 10).is_empty() {
        fail(&mut failures, "a capacity-only change is reported when capacity is ignored".to_string());
    }
    if diff(&base, &recapacitated, false, 10).is_empty() {
        fail(&mut failures, "a capacity-only change is missed when capacity is compared".to_string());
    }

    let changed = snapshot_text(&[("ZTAnimalType lion/m", &["+0x098 buf cap=16 s\"lion\"", "+0x1b4 0x6"]), ("ZTFenceType wall/x", &["+0x100 0x1"])]);
    let differences = diff(&base, &changed, true, 10);
    if differences.len() != 2 || !differences[0].contains("+0x1b4 0x5") || !differences[1].contains("+0x1b4 0x6") {
        fail(&mut failures, format!("a changed word should be reported once from each side, got {differences:?}"));
    }

    let missing = snapshot_text(&[("ZTAnimalType lion/m", &["+0x098 buf cap=16 s\"lion\"", "+0x1b4 0x5"])]);
    let differences = diff(&base, &missing, true, 10);
    if differences != vec!["ZTFenceType wall/x: only in the baseline".to_string()] {
        fail(&mut failures, format!("a type missing from the capture should be reported, got {differences:?}"));
    }
    let differences = diff(&missing, &base, true, 10);
    if differences != vec!["ZTFenceType wall/x: only in the capture".to_string()] {
        fail(&mut failures, format!("a type missing from the baseline should be reported, got {differences:?}"));
    }

    if diff(&base, &changed, true, 1).len() != 1 {
        fail(&mut failures, "the limit is not applied".to_string());
    }
    if strip_capacity("a cap=12 b cap=7") != "a b" || strip_capacity("cap=3") != "cap=3" || strip_capacity("x cap=") != "x" {
        fail(&mut failures, "strip_capacity mishandles its tokens".to_string());
    }

    finish_test(test_name, failures, failure_log)
}

/// `TYPE_SNAPSHOT_LIVE_ZOO` (live zoo): the capture after the test zoo is loaded still renders the same twice, and the
/// loaded zoo supplies what boot does not: buildings with upgrades.
pub(crate) fn run_type_snapshot_live_zoo_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "TYPE_SNAPSHOT_LIVE_ZOO";
    let mut failures: Vec<String> = Vec::new();

    let first = capture();
    let second = capture();
    if first.render() != second.render() {
        fail(&mut failures, format!("two captures of the loaded zoo differ: {:?}", diff(&first.render(), &second.render(), false, 6)));
    }
    let coverage = first.coverage();
    write_battery_marker(failure_log, &format!("type snapshot (zoo loaded): {} buildings with upgrades, {} with slots", coverage.building_types_with_upgrades, coverage.building_types_with_slots));
    if coverage.building_types_with_upgrades == 0 {
        fail(&mut failures, "no building type has upgrades once the zoo is loaded".to_string());
    }

    finish_test(test_name, failures, failure_log)
}
