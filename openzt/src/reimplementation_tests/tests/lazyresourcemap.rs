//! Live tests for the reference counting `resource_manager/hooks.rs` does on top of `LazyResourceMap`.
//!
//! Vanilla's addref is inline in every `BFResource::setHandle` clone, and the clone at `0x402ded` is the one
//! the `vector<GXLLEAnim>` copy/assign/insert/erase code calls, so it is replaced by a detour that keeps our
//! count in step. The vanilla addref cannot be run for comparison (the detours replace it), so these tests
//! check against the documented count instead:
//!
//! - the `ATTEMPT`/`PREPARE` lookup takes one reference;
//! - `setHandle` with a new, different pointer takes one more and releases the old one;
//! - every `DELREF_*` releases one, never below zero.
//!
//! The handles are plain `u32` slots owned by the test, standing in for the handle field of a `BFResource`.

use std::{ffi::CString, io::Write, sync::Arc, sync::Mutex};

use openzt_detour::generated::{
    bfresource::{PREPARE, SET_HANDLE_0},
    bfresourceptr::DELREF_0,
};
use tracing::error;

use crate::{
    reimplementation_tests::{harness::write_success_line, synthetic_config::SyntheticConfig},
    resource_manager::{
        bfresourcemgr::BFResourcePtr,
        hooks,
        lazyresourcemap::{add_lazy, check_file, get_ref_count, remove_resource, retired_len, unload_resource_by_name},
        ztd::ZtdArchive,
    },
    util::{get_from_memory, ZTString},
};

fn finish(failure_log: &mut Option<std::fs::File>, test_name: &str, failures: Vec<String>) -> bool {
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

/// Takes the game's lookup path for `name` into `slot`, as `BFResource::prepare` does.
fn prepare(slot: &mut u32, name: &str) -> bool {
    let name = CString::new(name).unwrap();
    unsafe { PREPARE.hooked()(slot as *mut u32 as *const u32, name.as_ptr() as *const u8) }
}

fn set_handle(slot: &mut u32, resource: u32) {
    unsafe { SET_HANDLE_0.hooked()(slot as *mut u32 as *const u32, resource as *const i32) }
}

fn release(resource: u32) {
    unsafe { DELREF_0.hooked()(resource as *const u32) }
}

fn expect_count(failures: &mut Vec<String>, name: &str, expected: u32, step: &str) {
    let actual = get_ref_count(name);
    if actual != Some(expected) {
        failures.push(format!("{step}: ref_count is {actual:?}, expected {expected}"));
    }
}

/// `LAZYRESOURCEMAP_DETOURS_ENABLED` - every detour in `resource_manager/hooks.rs` is installed and enabled.
pub(crate) fn run_lazyresourcemap_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LAZYRESOURCEMAP_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = hooks::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let failures = if disabled.is_empty() { Vec::new() } else { vec![format!("detours not enabled: {disabled:?}")] };
    finish(failure_log, test_name, failures)
}

/// `LAZYRESOURCEMAP_HOOK_REF_LIFECYCLE` - lookup is `+1`, each release `-1`, a spare release stays at 0, and
/// dropping the fixture removes the entry.
pub(crate) fn run_hook_ref_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LAZYRESOURCEMAP_HOOK_REF_LIFECYCLE";
    let mut failures = Vec::new();
    let path = {
        let fixture = SyntheticConfig::new("[a]\nk=1\n");
        let path = fixture.path().to_string();
        let mut slot = 0u32;
        if !prepare(&mut slot, &path) || slot == 0 {
            failures.push(format!("prepare did not serve {path}"));
        } else {
            expect_count(&mut failures, &path, 1, "after prepare");
            release(slot);
            expect_count(&mut failures, &path, 0, "after release");
            release(slot);
            expect_count(&mut failures, &path, 0, "after a second release");
        }
        path
    };
    if check_file(&path) {
        failures.push("entry still present after the fixture dropped".to_string());
    }
    finish(failure_log, test_name, failures)
}

/// `LAZYRESOURCEMAP_HANDLE_COPY_KEEPS_REFERENCE` - a handle copied through `setHandle` is a holder of its own.
pub(crate) fn run_handle_copy_keeps_reference_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LAZYRESOURCEMAP_HANDLE_COPY_KEEPS_REFERENCE";
    let mut failures = Vec::new();
    {
        let fixture = SyntheticConfig::new("[a]\nk=1\n");
        let path = fixture.path().to_string();
        let (mut first, mut copy) = (0u32, 0u32);
        if !prepare(&mut first, &path) || first == 0 {
            failures.push(format!("prepare did not serve {path}"));
        } else {
            let num_refs_before = get_from_memory::<BFResourcePtr>(first).num_refs;
            set_handle(&mut copy, first);
            if copy != first {
                failures.push(format!("copy slot holds {copy:#x}, expected {first:#x}"));
            }
            expect_count(&mut failures, &path, 2, "after copy");
            let num_refs_after = get_from_memory::<BFResourcePtr>(first).num_refs;
            if num_refs_after != num_refs_before + 1 {
                failures.push(format!("num_refs went {num_refs_before} -> {num_refs_after} on copy, expected +1"));
            }

            set_handle(&mut copy, first);
            expect_count(&mut failures, &path, 2, "after assigning the same pointer again");

            release(first);
            expect_count(&mut failures, &path, 1, "after releasing the original");

            set_handle(&mut copy, 0);
            if copy != 0 {
                failures.push(format!("copy slot holds {copy:#x} after clearing"));
            }
            expect_count(&mut failures, &path, 0, "after clearing the copy");
        }
    }
    finish(failure_log, test_name, failures)
}

/// `LAZYRESOURCEMAP_UNLOAD_WHILE_HELD` - a copied handle keeps a lazily loaded resource from being unloaded after the
/// original was released, and the unload goes through once the last holder lets go.
pub(crate) fn run_unload_while_held_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LAZYRESOURCEMAP_UNLOAD_WHILE_HELD";
    let mut failures = Vec::new();
    let name = "openzt_live_held.lle";
    let content: [u8; 6] = [1, 2, 3, 4, 5, 6];

    let archive_path = std::env::temp_dir().join(format!("openzt_live_held_{}.ztd", std::process::id()));
    let built = (|| -> anyhow::Result<Arc<Mutex<ZtdArchive>>> {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive_path)?);
        writer.start_file(name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored))?;
        writer.write_all(&content)?;
        writer.finish()?;
        Ok(Arc::new(Mutex::new(ZtdArchive::new(&archive_path)?)))
    })();
    let archive = match built {
        Ok(archive) => archive,
        Err(e) => return finish(failure_log, test_name, vec![format!("could not build the test archive: {e}")]),
    };

    add_lazy(name.to_string(), archive);
    let (mut first, mut copy) = (0u32, 0u32);
    if !prepare(&mut first, name) || first == 0 {
        failures.push("prepare did not serve the lazy resource".to_string());
    } else {
        let bytes_intact = |failures: &mut Vec<String>, step: &str| {
            let resource = get_from_memory::<BFResourcePtr>(first);
            let data = unsafe { std::slice::from_raw_parts(resource.data_ptr as *const u8, resource.content_size as usize) };
            if data != content {
                failures.push(format!("{step}: data changed to {data:?}"));
            }
        };
        bytes_intact(&mut failures, "after load");
        set_handle(&mut copy, first);
        release(first);
        expect_count(&mut failures, name, 1, "copy alive, original released");
        if unload_resource_by_name(name).is_some() {
            failures.push("unload went through while a copy was alive".to_string());
        }
        bytes_intact(&mut failures, "after the refused unload");

        set_handle(&mut copy, 0);
        expect_count(&mut failures, name, 0, "last holder released");
        if unload_resource_by_name(name) != Some(content.len() as u64) {
            failures.push("unload did not go through after the last release".to_string());
        }
    }
    remove_resource(name);
    let _ = std::fs::remove_file(&archive_path);
    finish(failure_log, test_name, failures)
}

/// `LAZYRESOURCEMAP_REMOVE_WHILE_HELD` - removing a resource the game still holds (what `SyntheticConfig::drop` does
/// to a path vanilla has just read) retires it instead of freeing it: it stays readable through the handle, is gone by
/// name, and is released for good by the last `DELREF`.
pub(crate) fn run_remove_while_held_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "LAZYRESOURCEMAP_REMOVE_WHILE_HELD";
    let mut failures = Vec::new();
    let text = "[a]\nk=1\n";
    let fixture = SyntheticConfig::new(text);
    let path = fixture.path().to_string();
    let mut slot = 0u32;
    if !prepare(&mut slot, &path) || slot == 0 {
        failures.push(format!("prepare did not serve {path}"));
    } else {
        let retired_before = retired_len();
        drop(fixture);

        if check_file(&path) {
            failures.push("entry still findable by name after the removal".to_string());
        }
        if retired_len() != retired_before + 1 {
            failures.push(format!("retired list went {retired_before} -> {}, expected +1", retired_len()));
        }
        let resource = get_from_memory::<BFResourcePtr>(slot);
        if resource.content_size as usize != text.len() || !resource.bf_resource_name.copy_to_string().eq_ignore_ascii_case(&path) {
            failures.push("the held resource changed after the removal".to_string());
        }

        release(slot);
        if retired_len() != retired_before {
            failures.push(format!("retired list is {} after the last release, expected {retired_before}", retired_len()));
        }
    }
    finish(failure_log, test_name, failures)
}
