//! Stage 0 tests for the synthetic config harness (`orchestrator/plans/type-loaders-followup-plan.md`):
//!
//! - `SYNTHETIC_CONFIG_DETOURS_ENABLED`: verifies `synthetic_config::init()` ran and both test-only
//!   `BFResourceMgr::find` detours are enabled.
//! - `SYNTHETIC_CONFIG_VISIBILITY`: registers `.cfg`, `.ucs`, `.ucb`, and `.uca` files via [`SyntheticConfig`],
//!   confirms vanilla `BFResource::find` (prefix+suffix and suffix-only) and `BFConfigFile::attempt` see them
//!   with exact parsed contents, and confirms both stop seeing them after drop.
//! - `SYNTHETIC_CONFIG_SMOKE`: compares one live `ZTAnimalType` and one live `ZTBuildingType` over their
//!   own live `.ai` file text loaded through [`with_synthetic_type_pair`], verifying real vs port match
//!   and that the synthetic-config result reproduces the live-config result identically.

use std::{ffi::CString, io::Write};

use openzt_detour::generated::{
    bfconfigfile::{GET_INT as CONFIG_GET_INT, GET_STRING as CONFIG_GET_STRING},
    bfresource::{FIND_0 as RESOURCE_FIND_PREFIX_SUFFIX, FIND_1 as RESOURCE_FIND_SUFFIX},
    ztanimaltype::LOAD_CHARACTERISTICS_NOARGS as ANIMAL_LOAD_NOARGS,
    ztbuildingtype::LOAD_CHARACTERISTICS_NOARGS as BUILDING_LOAD_NOARGS,
};
use tracing::error;

use crate::{
    bfunittype::ScratchConfig,
    reimplementation_tests::{
        harness::{write_battery_marker, write_success_line},
        synthetic_config::{
            detour_status, initialised, with_synthetic_type, with_synthetic_type_pair, SyntheticConfig, SyntheticSeeds, SyntheticTypeClass,
        },
        tests::{
            bfentitytype_config::{take_get_class_calls, Seeds},
            ztanimaltype_config::{clone_animal, compare_snapshots, compare_snapshots_across_configs, live_animals, snapshot_animal},
            ztbuildingtype_config::{
                clone_building, compare_buildings, compare_buildings_across_configs, decode_building, live_buildings, Start as BuildingStart,
            },
        },
    },
    resource_manager::lazyresourcemap::get_file,
    util::{function_at, get_from_memory},
    vanilla_rbtree::walk_nodes,
    vanilla_string::{c_string_bytes, object_bytes},
    ztanimaltype_config::live_support::real as animal_real,
    ztbuildingtype_config::live_support::real as building_real,
};

const MAX_FAILURES: usize = 40;
/// `msvc_std::tree20::destroy` (`0x004f21c8`), matching `type_members.rs`.
const TREE20_DESTROY_ADDRESS: u32 = 0x004f_21c8;

fn fail(failures: &mut Vec<String>, msg: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(msg);
    }
}

fn find_prefix_suffix_paths(prefix: &str, suffix: &str) -> Vec<String> {
    let prefix_c = CString::new(prefix).unwrap();
    let suffix_c = CString::new(suffix).unwrap();
    let set = Box::new([0u32; 3]);
    unsafe {
        RESOURCE_FIND_PREFIX_SUFFIX.original()(
            set.as_ptr() as *const std::ffi::c_void,
            prefix_c.as_ptr() as u32,
            suffix_c.as_ptr() as u32,
        );
    }
    let head = set[0];
    let paths: Vec<String> = if head == 0 {
        Vec::new()
    } else {
        walk_nodes(head)
            .map(|node| String::from_utf8_lossy(&c_string_bytes(get_from_memory::<u32>(node + 0x10))).into_owned())
            .collect()
    };
    let destroy: unsafe extern "thiscall" fn(u32) = unsafe { function_at(TREE20_DESTROY_ADDRESS) };
    unsafe { destroy(set.as_ptr() as u32) };
    paths
}

fn find_suffix_paths(suffix: &str) -> Vec<String> {
    let suffix_c = CString::new(suffix).unwrap();
    let set = Box::new([0u32; 3]);
    unsafe {
        RESOURCE_FIND_SUFFIX.original()(set.as_ptr() as *const std::ffi::c_void, suffix_c.as_ptr() as u32);
    }
    let head = set[0];
    let paths: Vec<String> = if head == 0 {
        Vec::new()
    } else {
        walk_nodes(head)
            .map(|node| String::from_utf8_lossy(&c_string_bytes(get_from_memory::<u32>(node + 0x10))).into_owned())
            .collect()
    };
    let destroy: unsafe extern "thiscall" fn(u32) = unsafe { function_at(TREE20_DESTROY_ADDRESS) };
    unsafe { destroy(set.as_ptr() as u32) };
    paths
}

fn finish_test(failure_log: &mut Option<std::fs::File>, test_name: &str, failures: &[String]) -> bool {
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        for msg in failures {
            error!("{}: {}", test_name, msg);
        }
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, failures.join("; ")).as_bytes());
        }
        true
    }
}

/// `SYNTHETIC_CONFIG_DETOURS_ENABLED` - wiring check for the test-only `BFResourceMgr::find` detours.
pub(crate) fn run_synthetic_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SYNTHETIC_CONFIG_DETOURS_ENABLED";
    let mut failures = Vec::new();
    if !initialised() {
        fail(&mut failures, "synthetic_config::init() was not called".to_string());
    }
    let disabled: Vec<&'static str> = detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        fail(&mut failures, format!("detours not enabled: {disabled:?}"));
    }
    finish_test(failure_log, test_name, &failures)
}

/// `SYNTHETIC_CONFIG_VISIBILITY` - confirms `.cfg`/`.ucs`/`.ucb`/`.uca` registered via `SyntheticConfig`
/// are visible to vanilla `BFResource::find` and `BFConfigFile::attempt`, and invisible after drop.
pub(crate) fn run_synthetic_config_visibility_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SYNTHETIC_CONFIG_VISIBILITY";
    let mut failures = Vec::new();

    for (ext, prefix, marker_val) in [
        ("cfg", "openzt_synth_vis", 101i32),
        ("ucs", "openzt_synth_vis", 202i32),
        ("ucb", "openzt_synth_vis", 303i32),
        ("uca", "openzt_synth_vis", 404i32),
    ] {
        let path = format!("{prefix}/probe_{ext}.{ext}");
        let text = format!("[ProbeSection]\ncMarker = {marker_val}\ncLabel = hello_{ext}\n");
        let suffix = format!(".{ext}");
        let registered_path;
        {
            let synth = SyntheticConfig::at_path(&path, &text);
            registered_path = synth.path().to_string();

            // 1. Visible to `BFResource::find(prefix, suffix)` and `BFResource::find(suffix)`.
            let by_prefix_suffix = find_prefix_suffix_paths(prefix, &suffix);
            if !by_prefix_suffix.iter().any(|p| p == &registered_path) {
                fail(&mut failures, format!("{ext}: BFResource::find({prefix:?}, {suffix:?}) did not return {registered_path:?}"));
            }
            let by_wrong_prefix = find_prefix_suffix_paths("openzt_synth_wrong_prefix", &suffix);
            if by_wrong_prefix.iter().any(|p| p == &registered_path) {
                fail(&mut failures, format!("{ext}: BFResource::find with non-matching prefix unexpectedly returned {registered_path:?}"));
            }
            let by_suffix = find_suffix_paths(&suffix);
            if !by_suffix.iter().any(|p| p == &registered_path) {
                fail(&mut failures, format!("{ext}: BFResource::find({suffix:?}) did not return {registered_path:?}"));
            }

            // 2. Visible to `BFConfigFile::attempt` and parses the exact section/key/value.
            let cfg = unsafe { ScratchConfig::new_empty() };
            unsafe { cfg.release() };
            let loaded = unsafe { synth.attempt_into(cfg.address()) };
            if !loaded {
                fail(&mut failures, format!("{ext}: BFConfigFile::attempt({registered_path:?}) returned false"));
            } else {
                let sec = CString::new("ProbeSection").unwrap();
                let key_int = CString::new("cMarker").unwrap();
                let key_str = CString::new("cLabel").unwrap();
                let mut got_int: i32 = -1;
                let got_int_ok = unsafe {
                    CONFIG_GET_INT.original()(
                        cfg.address() as *const u32,
                        sec.as_ptr() as u32,
                        key_int.as_ptr() as u32,
                        (&mut got_int as *mut i32) as *const u32,
                    )
                };
                if !got_int_ok || got_int != marker_val {
                    fail(&mut failures, format!("{ext}: getInt(ProbeSection, cMarker) ok={got_int_ok} val={got_int} expected={marker_val}"));
                }

                let mut buf = [0u8; 64];
                let mut out_ptr = buf.as_mut_ptr() as u32;
                let got_str_ok = unsafe {
                    CONFIG_GET_STRING.original()(
                        cfg.address() as *const u32,
                        sec.as_ptr() as *const u32,
                        key_str.as_ptr() as *const u32,
                        (&mut out_ptr as *mut u32) as *const u32,
                    )
                };
                let got_str = String::from_utf8_lossy(&c_string_bytes(out_ptr)).into_owned();
                let expected_str = format!("hello_{ext}");
                if !got_str_ok || got_str != expected_str {
                    fail(&mut failures, format!("{ext}: getString(ProbeSection, cLabel) ok={got_str_ok} val={got_str:?} expected={expected_str:?}"));
                }
            }
            unsafe {
                cfg.release();
                cfg.tear_down();
            }
        }

        // 3. After drop: invisible to `BFResource::find` and `BFConfigFile::attempt`.
        if find_suffix_paths(&suffix).iter().any(|p| p == &registered_path) {
            fail(&mut failures, format!("{ext}: BFResource::find still returned {registered_path:?} after drop"));
        }
        let cfg = unsafe { ScratchConfig::new_empty() };
        unsafe { cfg.release() };
        let path_c = CString::new(registered_path.as_str()).unwrap();
        let loaded_after_drop = unsafe {
            openzt_detour::generated::bfconfigfile::ATTEMPT_0.original()(cfg.address() as *const u32, path_c.as_ptr())
        };
        if loaded_after_drop {
            fail(&mut failures, format!("{ext}: BFConfigFile::attempt still succeeded for {registered_path:?} after drop"));
        }
        unsafe {
            cfg.release();
            cfg.tear_down();
        }
    }

    finish_test(failure_log, test_name, &failures)
}

/// Looks up `key` inside `[section]` across all manifests matching `BFResource::find(manifest_prefix, ".cfg")`,
/// then reads the raw bytes of the referenced `.ai` file via `get_file`.
fn read_live_ai_bytes(manifest_prefix: &str, section: &str, key: &str) -> Option<(String, Box<[u8]>)> {
    let manifests = find_prefix_suffix_paths(manifest_prefix, ".cfg");
    let sec_c = CString::new(section).ok()?;
    let key_c = CString::new(key).ok()?;
    for manifest in manifests {
        let cfg = unsafe { ScratchConfig::new_empty() };
        unsafe { cfg.release() };
        let manifest_c = CString::new(manifest.as_str()).ok()?;
        let ok = unsafe {
            openzt_detour::generated::bfconfigfile::ATTEMPT_0.original()(cfg.address() as *const u32, manifest_c.as_ptr())
        };
        let mut found_path: Option<String> = None;
        if ok {
            let mut buf = [0u8; 512];
            let mut out_ptr = buf.as_mut_ptr() as u32;
            let got = unsafe {
                CONFIG_GET_STRING.original()(
                    cfg.address() as *const u32,
                    sec_c.as_ptr() as *const u32,
                    key_c.as_ptr() as *const u32,
                    (&mut out_ptr as *mut u32) as *const u32,
                )
            };
            if got {
                let s = String::from_utf8_lossy(&c_string_bytes(out_ptr)).into_owned();
                if !s.is_empty() {
                    found_path = Some(s);
                }
            }
        }
        unsafe {
            cfg.release();
            cfg.tear_down();
        }
        if let Some(ai_path) = found_path
            && let Some((_, bytes)) = get_file(&ai_path)
        {
            return Some((ai_path, bytes));
        }
    }
    None
}

/// `SYNTHETIC_CONFIG_SMOKE` - one animal and one building clone, real against port, over a synthetic config
/// equal to the live type's own `.ai`/`.cfg` text, verifying it reproduces the live-config result exactly.
pub(crate) fn run_synthetic_config_smoke_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SYNTHETIC_CONFIG_SMOKE";
    let mut failures = Vec::new();

    // --- 1. Animal smoke test ---
    let mut animal_tested: Option<(String, String)> = None;
    for live in live_animals() {
        let type_name = String::from_utf8_lossy(&object_bytes(live + 0x98)).into_owned();
        if let Some((ai_path, raw_bytes)) = read_live_ai_bytes("animal", "animals", &type_name) {
            let seed = 0x3c3c_0000u32;

            // Live-config baseline (real vanilla on a clone with the live type's own config).
            let live_clone = clone_animal(live, false, seed);
            let live_this = live_clone.ptr();
            std::mem::forget(live_clone);
            take_get_class_calls();
            let live_ret = animal_real::load_noargs(live_this);
            let live_calls = take_get_class_calls();
            let live_snap = snapshot_animal(live_this);

            // Synthetic-config comparison (real vs port via `with_synthetic_type_pair`).
            with_synthetic_type_pair(
                SyntheticTypeClass::Animal,
                Some(live),
                &raw_bytes,
                SyntheticSeeds::live().with_word_seed(seed),
                |real_this, port_this| {
                    take_get_class_calls();
                    let real_ret = animal_real::load_noargs(real_this);
                    let real_calls = take_get_class_calls();

                    let port_ret = unsafe { ANIMAL_LOAD_NOARGS.hooked()(port_this as *const u32) != 0 };
                    let port_calls = take_get_class_calls();

                    if real_ret != port_ret {
                        fail(&mut failures, format!("animal {type_name} synth return: real={real_ret} port={port_ret}"));
                    }
                    if real_calls != port_calls {
                        fail(&mut failures, format!("animal {type_name} synth getClass calls: real={real_calls} port={port_calls}"));
                    }
                    if real_ret != live_ret {
                        fail(&mut failures, format!("animal {type_name} live vs synth return: live={live_ret} synth={real_ret}"));
                    }
                    if real_calls != live_calls {
                        fail(&mut failures, format!("animal {type_name} live vs synth getClass calls: live={live_calls} synth={real_calls}"));
                    }

                    let real_snap = snapshot_animal(real_this);
                    let port_snap = snapshot_animal(port_this);
                    compare_snapshots(&mut failures, &format!("animal {type_name} synth real vs port"), &real_snap, &port_snap);
                    compare_snapshots_across_configs(&mut failures, &format!("animal {type_name} live vs synth"), &live_snap, &real_snap);
                },
            );

            animal_tested = Some((type_name, ai_path));
            break;
        }
    }
    if animal_tested.is_none() {
        fail(&mut failures, "could not find any live animal type with a readable .ai config".to_string());
    }

    // --- 2. Building smoke test ---
    let mut building_tested: Option<(String, String)> = None;
    for live in live_buildings() {
        let sub_name = String::from_utf8_lossy(&object_bytes(live.address + 0xa4)).into_owned();
        if let Some((ai_path, raw_bytes)) = read_live_ai_bytes("bldg", "building", &sub_name) {
            // Live-config baseline (real vanilla on a clone with the live type's own config).
            let live_this = clone_building(&live, Seeds::Live, BuildingStart::Fresh);
            take_get_class_calls();
            let live_ret = building_real::with_vanilla_load_color_rep_info(|| building_real::load_noargs(live_this));
            let live_calls = take_get_class_calls();
            let live_state = decode_building(live_this);

            // Synthetic-config comparison (real vs port via `with_synthetic_type_pair`).
            with_synthetic_type_pair(
                SyntheticTypeClass::Building,
                Some(live.address),
                &raw_bytes,
                SyntheticSeeds::live(),
                |real_this, port_this| {
                    take_get_class_calls();
                    let real_ret = building_real::with_vanilla_load_color_rep_info(|| building_real::load_noargs(real_this));
                    let real_calls = take_get_class_calls();

                    let port_ret = unsafe { BUILDING_LOAD_NOARGS.hooked()(port_this as *const u32) };
                    let port_calls = take_get_class_calls();

                    if real_ret != port_ret {
                        fail(&mut failures, format!("building {sub_name} synth return: real={real_ret} port={port_ret}"));
                    }
                    if real_calls != port_calls {
                        fail(&mut failures, format!("building {sub_name} synth getClass calls: real={real_calls} port={port_calls}"));
                    }
                    if real_ret != live_ret {
                        fail(&mut failures, format!("building {sub_name} live vs synth return: live={live_ret} synth={real_ret}"));
                    }
                    if real_calls != live_calls {
                        fail(&mut failures, format!("building {sub_name} live vs synth getClass calls: live={live_calls} synth={real_calls}"));
                    }

                    let real_state = decode_building(real_this);
                    let port_state = decode_building(port_this);
                    compare_buildings(&mut failures, &format!("building {sub_name} synth real vs port"), &real_state, &port_state);
                    compare_buildings_across_configs(&mut failures, &format!("building {sub_name} live vs synth"), &live_state, &real_state);
                },
            );

            building_tested = Some((sub_name, ai_path));
            break;
        }
    }
    if building_tested.is_none() {
        fail(&mut failures, "could not find any live building type with a readable .ai config".to_string());
    }

    // --- 3. Exercise single-clone `with_synthetic_type` helper ---
    let single_ok = with_synthetic_type(
        SyntheticTypeClass::Entity,
        "[Characteristics/Integers]\ncNameID = 12345\n",
        SyntheticSeeds::flipped(),
        |this| get_from_memory::<u32>(this + 0x84) != 0,
    );
    if !single_ok {
        fail(&mut failures, "with_synthetic_type did not populate +0x84 on Entity clone".to_string());
    }

    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: animal={animal_tested:?} building={building_tested:?} single_clone_ok={single_ok}"
        ),
    );
    finish_test(failure_log, test_name, &failures)
}
