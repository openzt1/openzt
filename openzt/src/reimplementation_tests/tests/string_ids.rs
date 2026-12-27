//! Live check of the free string ID count (`string_ids::measure`) against the game's own `BFApp::loadString`.

use std::io::Write;

use openzt_detour::generated::bfapp::LOAD_STRING;
use tracing::error;

use crate::{reimplementation_tests::harness::write_success_line, string_ids, string_registry::GLOBAL_BFAPP};

/// The plan's lower bound for allocating IDs at all.
const MINIMUM_FREE_IDS: usize = 2000;

fn vanilla_has_string(id: u32) -> bool {
    let mut buffer = [0u8; 2048];
    unsafe { LOAD_STRING.vanilla()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) != 0 }
}

pub(crate) fn run_free_string_ids_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STRING_IDS_FREE_COUNT_LIVE";
    let mut failures = Vec::new();
    match string_ids::measure() {
        Ok(report) => {
            if let Some(log_file) = failure_log {
                let _ = log_file.write_all(format!("{report}\n").as_bytes());
            }
            if report.free.len() < MINIMUM_FREE_IDS {
                failures.push(format!("only {} free ids", report.free.len()));
            }
            if report.dll_strings == 0 || report.configs == 0 || report.unreadable_configs != 0 {
                failures.push(format!("incomplete sources: {report}"));
            }
            // 6002 is "Zoo Entrance", so this fails if `vanilla_has_string` can't see the language DLLs at all.
            if !vanilla_has_string(6002) || report.free.contains(&6002) {
                failures.push("string 6002 is missing from vanilla or counted as free".to_string());
            }
            let taken: Vec<u32> = report.free.iter().copied().filter(|&id| vanilla_has_string(id) || vanilla_has_string(id + 30000)).take(10).collect();
            if !taken.is_empty() {
                failures.push(format!("vanilla has strings for free ids {taken:?}"));
            }
        }
        Err(e) => failures.push(format!("{e:#}")),
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        return false;
    }
    for message in &failures {
        error!("{}: {}", test_name, message);
    }
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, failures.join("; ")).as_bytes());
    }
    true
}
