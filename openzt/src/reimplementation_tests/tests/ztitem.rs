//! Live tests for `ztitem` (`orchestrator/plans/type-loaders-followup-plan.md` stage 5):
//! - `ZTITEM_DETOURS_ENABLED`: all four `ZTItem` detours (`loadCharacteristics`,
//!   `loadTypeMembers`, `getItem`, `getItemByID`) are installed and enabled.
//! - `ZTITEM_LOAD_CHARACTERISTICS_SYNTHETIC`: real vs port on standalone poisoned `ZTItem`
//!   instances across full, non-1 boolean, partial/missing-key, icon shrink/grow, and empty
//!   synthetic configs.
//! - `ZTITEM_LOAD_TYPE_MEMBERS_AND_LOOKUP`: verifies `getItem` / `getItemByID` real vs port on
//!   the live boot-populated `DAT_006390c8` item map, then runs real vs port `loadTypeMembers`
//!   (fresh + duplicate-key reload pass) on separate scratch item maps with synthetic `items/*.cfg`
//!   manifests and item configs, comparing returns, RB-tree validity, all entries, and lookups.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;

use openzt_detour::generated::{
    poolalloc::ALLOCATE as POOL_ALLOCATE,
    standalone::OPERATOR_NEW,
    ztitem::{CONSTRUCTOR as ZTITEM_CTOR, GET_ITEM, GET_ITEM_BY_ID, LOAD_CHARACTERISTICS, LOAD_TYPE_MEMBERS},
};
use tracing::{error, info};

use super::super::harness::{write_battery_marker, write_success_line};
use super::super::synthetic_config::SyntheticConfig;
use crate::bfunittype::ScratchConfig;
use crate::globals::get_module_base;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_rbtree::{rb_validate, walk_nodes, STRING_MAP_NODE_SIZE, STRING_MAP_VALUE};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztitem::live_support::{self, test_real};

const ITEM_MAP_RVA: u32 = 0x0023_90c8;
const ZTITEM_SIZE: u32 = 0x30;

fn item_map_addr() -> u32 {
    get_module_base("zoo.exe") as u32 + ITEM_MAP_RVA
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ItemSnapshot {
    /// Raw bytes `+0x00..+0x24` (`name_id`..`consumed_thought_id`, including flags and `_pad_1f`).
    prefix_bytes: [u8; 0x24],
    /// Decoded `icon` string bytes (`+0x24..+0x30`).
    icon: Vec<u8>,
}

impl ItemSnapshot {
    fn read(addr: u32) -> Self {
        let mut prefix_bytes = [0u8; 0x24];
        for (i, slot) in prefix_bytes.iter_mut().enumerate() {
            *slot = get_from_memory::<u8>(addr + i as u32);
        }
        let icon = object_bytes(addr + 0x24);
        Self { prefix_bytes, icon }
    }

    /// Snapshot with `_pad_1f` (`+0x1f`) zeroed for freshly `operator_new`-allocated items where
    /// the unwritten padding byte may differ between separate allocations.
    fn normalized_for_fresh_alloc(&self) -> Self {
        let mut copy = self.clone();
        copy.prefix_bytes[0x1f] = 0;
        copy
    }
}

/// Allocates a standalone `ZTItem` via vanilla's `operator_new`, constructs it with an empty path
/// (initializing `icon` only), and fills `+0x00..+0x24` with a deterministic poison pattern.
/// Intentionally leaked on teardown (hazard 4: vanilla-allocated `ZTItem` + `PoolAlloc` string).
fn make_poisoned_item(poison_seed: u8) -> u32 {
    let raw = unsafe { OPERATOR_NEW.hooked()(ZTITEM_SIZE) as u32 };
    assert!(raw != 0, "operator_new(0x30) returned null");
    let empty = b"\0";
    let constructed = unsafe { ZTITEM_CTOR.original()(raw as *const c_void, empty.as_ptr()) as u32 };
    for offset in 0..0x24u32 {
        save_to_memory::<u8>(constructed + offset, poison_seed.wrapping_add(offset as u8));
    }
    constructed
}

/// Runs `body` with `DAT_006390c8` temporarily swapped to a fresh empty `std::map<std::string, ZTItem*>`
/// sentinel allocated from `PoolAlloc`. Leak-only teardown (hazard 4): restores the live map pointers
/// without freeing the scratch tree's nodes or `ZTItem`s.
fn with_scratch_item_map<R>(body: impl FnOnce(u32) -> R) -> R {
    let map_addr = item_map_addr();
    let saved_head = get_from_memory::<u32>(map_addr);
    let saved_count = get_from_memory::<u32>(map_addr + 4);

    let head = unsafe { POOL_ALLOCATE.original()(STRING_MAP_NODE_SIZE) as u32 };
    for offset in (0..STRING_MAP_NODE_SIZE).step_by(4) {
        save_to_memory::<u32>(head + offset, 0);
    }
    save_to_memory::<u32>(head + 8, head);
    save_to_memory::<u32>(head + 0xc, head);

    save_to_memory::<u32>(map_addr, head);
    save_to_memory::<u32>(map_addr + 4, 0);

    let result = body(map_addr);

    save_to_memory::<u32>(map_addr, saved_head);
    save_to_memory::<u32>(map_addr + 4, saved_count);
    result
}

fn snapshot_item_map(map_addr: u32) -> Vec<(Vec<u8>, u32, ItemSnapshot)> {
    let head = get_from_memory::<u32>(map_addr);
    if head == 0 {
        return Vec::new();
    }
    walk_nodes(head)
        .map(|node| {
            let key = object_bytes(node + 0x10);
            let ptr = get_from_memory::<u32>(node + STRING_MAP_VALUE);
            let snap = if ptr != 0 {
                ItemSnapshot::read(ptr)
            } else {
                ItemSnapshot { prefix_bytes: [0; 0x24], icon: Vec::new() }
            };
            (key, ptr, snap)
        })
        .collect()
}

pub(crate) fn run_ztitem_detours_enabled_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "ZTITEM_DETOURS_ENABLED";
    let mut failures = Vec::new();
    for (name, enabled) in live_support::detour_status() {
        if !enabled {
            failures.push(format!("{name} detour is not enabled"));
        }
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        for msg in &failures {
            error!("{test_name}: {msg}");
        }
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {test_name}: {}\n", failures.join("; ")).as_bytes());
        }
        true
    }
}

pub(crate) fn run_ztitem_load_characteristics_synthetic_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "ZTITEM_LOAD_CHARACTERISTICS_SYNTHETIC";
    let mut failures = Vec::new();

    let cases: &[(&str, &str)] = &[
        (
            "full_config",
            "[characteristics]\n\
             nameID = 7701\n\
             adulthappydelta = 15\n\
             childhappydelta = -5\n\
             hungerdelta = -40\n\
             thirstdelta = 10\n\
             bathroomdelta = 25\n\
             energydelta = -3\n\
             consumenow = 1\n\
             trashwhenconsumed = 0\n\
             removewhenconsumed = 1\n\
             consumedThoughtID = 8801\n\
             icon = items/synth_burger/icon\n",
        ),
        (
            "non_one_bools",
            "[characteristics]\n\
             nameID = 7702\n\
             adulthappydelta = 0\n\
             childhappydelta = 0\n\
             hungerdelta = 0\n\
             thirstdelta = 0\n\
             bathroomdelta = 0\n\
             energydelta = 0\n\
             consumenow = 2\n\
             trashwhenconsumed = -1\n\
             removewhenconsumed = 1\n\
             consumedThoughtID = 0\n\
             icon = x\n",
        ),
        (
            "partial_missing_keys",
            "[characteristics]\n\
             nameID = 7703\n\
             hungerdelta = -12\n\
             trashwhenconsumed = 1\n",
        ),
        (
            "empty_config",
            "[unrelated]\n\
             foo = 1\n",
        ),
    ];

    for (idx, (label, text)) in cases.iter().enumerate() {
        let synth = SyntheticConfig::new(text);
        let cfg = unsafe { ScratchConfig::new_empty() };
        unsafe { cfg.release() };
        if !unsafe { cfg.attempt(synth.path_cstr().to_bytes_with_nul()) } {
            unsafe {
                cfg.release();
                cfg.tear_down();
            }
            failures.push(format!("{label}: ScratchConfig::attempt failed"));
            continue;
        }
        let seed = 0x40u8.wrapping_add((idx as u8).wrapping_mul(17));
        let real_item = make_poisoned_item(seed);
        let port_item = make_poisoned_item(seed);

        let real_ok = unsafe { test_real::load_characteristics(real_item as *const c_void, cfg.address() as *const c_void) };
        let port_ok = unsafe { LOAD_CHARACTERISTICS.hooked()(port_item as *const c_void, cfg.address() as *const c_void) };

        unsafe {
            cfg.release();
            cfg.tear_down();
        }

        if real_ok != port_ok {
            failures.push(format!("{label}: return mismatch real={real_ok} port={port_ok}"));
        }
        let real_snap = ItemSnapshot::read(real_item);
        let port_snap = ItemSnapshot::read(port_item);
        if real_snap != port_snap {
            failures.push(format!("{label}: state mismatch real={real_snap:?} port={port_snap:?}"));
        }
    }

    // Sequential reload over the same item pair: long icon -> short icon -> longer icon -> empty icon.
    let reload_sequence: &[(&str, &str)] = &[
        (
            "reload_long",
            "[characteristics]\n\
             nameID = 7710\n\
             adulthappydelta = 1\n\
             childhappydelta = 2\n\
             hungerdelta = 3\n\
             thirstdelta = 4\n\
             bathroomdelta = 5\n\
             energydelta = 6\n\
             consumenow = 1\n\
             trashwhenconsumed = 1\n\
             removewhenconsumed = 1\n\
             consumedThoughtID = 7\n\
             icon = items/very_long_synthetic_icon_name_exceeding_initial_capacity/icon\n",
        ),
        (
            "reload_short",
            "[characteristics]\n\
             icon = ab\n",
        ),
        (
            "reload_grow",
            "[characteristics]\n\
             icon = items/even_longer_synthetic_icon_name_that_forces_reallocation_past_previous_cap/icon\n",
        ),
        ("reload_empty", ""),
    ];
    let real_reload = make_poisoned_item(0xA1);
    let port_reload = make_poisoned_item(0xA1);
    for (label, text) in reload_sequence {
        let synth = SyntheticConfig::new(text);
        let cfg = unsafe { ScratchConfig::new_empty() };
        unsafe {
            cfg.release();
            let _ = cfg.attempt(synth.path_cstr().to_bytes_with_nul());
        }
        let real_ok = unsafe { test_real::load_characteristics(real_reload as *const c_void, cfg.address() as *const c_void) };
        let port_ok = unsafe { LOAD_CHARACTERISTICS.hooked()(port_reload as *const c_void, cfg.address() as *const c_void) };
        unsafe {
            cfg.release();
            cfg.tear_down();
        }
        if real_ok != port_ok {
            failures.push(format!("{label}: return mismatch real={real_ok} port={port_ok}"));
        }
        let real_snap = ItemSnapshot::read(real_reload);
        let port_snap = ItemSnapshot::read(port_reload);
        if real_snap != port_snap {
            failures.push(format!("{label}: state mismatch real={real_snap:?} port={port_snap:?}"));
        }
    }

    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        for msg in &failures {
            error!("{test_name}: {msg}");
        }
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {test_name}: {}\n", failures.join("; ")).as_bytes());
        }
        true
    }
}

pub(crate) fn run_ztitem_load_type_members_and_lookup_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "ZTITEM_LOAD_TYPE_MEMBERS_AND_LOOKUP";
    let mut failures = Vec::new();

    // 1. Check the live boot-populated DAT_006390c8 item map and compare getItem / getItemByID.
    let live_entries = snapshot_item_map(item_map_addr());
    write_battery_marker(failure_log, &format!("ztitem: live boot DAT_006390c8 has {} items", live_entries.len()));
    info!("{test_name}: live boot DAT_006390c8 contains {} items", live_entries.len());
    for (key_bytes, expected_ptr, snap) in &live_entries {
        let key_str = VanillaString::from_bytes(key_bytes);
        let real_ptr = unsafe { test_real::get_item(key_str.as_ptr() as *const u8) };
        let port_ptr = unsafe { GET_ITEM.hooked()(key_str.as_ptr() as *const u8) };
        if real_ptr != port_ptr || port_ptr != *expected_ptr {
            failures.push(format!(
                "live getItem({:?}) mismatch: real=0x{real_ptr:x} port=0x{port_ptr:x} expected=0x{expected_ptr:x}",
                String::from_utf8_lossy(key_bytes)
            ));
        }
        let id = i32::from_le_bytes(snap.prefix_bytes[0..4].try_into().unwrap());
        let real_by_id = unsafe { test_real::get_item_by_id(id) as u32 };
        let port_by_id = unsafe { GET_ITEM_BY_ID.hooked()(id) as u32 };
        if real_by_id != port_by_id {
            failures.push(format!("live getItemByID({id}) mismatch: real=0x{real_by_id:x} port=0x{port_by_id:x}"));
        }
    }
    // Missing lookups on live map.
    let missing_name = VanillaString::new("openzt_nonexistent_item_key");
    let real_miss = unsafe { test_real::get_item(missing_name.as_ptr() as *const u8) };
    let port_miss = unsafe { GET_ITEM.hooked()(missing_name.as_ptr() as *const u8) };
    if real_miss != 0 || port_miss != 0 {
        failures.push(format!("live missing getItem mismatch: real=0x{real_miss:x} port=0x{port_miss:x}"));
    }
    let real_id_miss = unsafe { test_real::get_item_by_id(-999_999) as u32 };
    let port_id_miss = unsafe { GET_ITEM_BY_ID.hooked()(-999_999) as u32 };
    if real_id_miss != 0 || port_id_miss != 0 {
        failures.push(format!("live missing getItemByID mismatch: real=0x{real_id_miss:x} port=0x{port_id_miss:x}"));
    }

    // 2. Synthetic item manifests + configs, run real vs port on separate scratch item maps.
    let _item_a = SyntheticConfig::at_path(
        "openzt_synth/ztitem_a.ai",
        "[characteristics]\n\
         nameID = 900101\n\
         adulthappydelta = 10\n\
         childhappydelta = 20\n\
         hungerdelta = -30\n\
         thirstdelta = -5\n\
         bathroomdelta = 8\n\
         energydelta = 4\n\
         consumenow = 1\n\
         trashwhenconsumed = 1\n\
         removewhenconsumed = 0\n\
         consumedThoughtID = 9010\n\
         icon = items/synth_a/icon\n",
    );
    let _item_a_override = SyntheticConfig::at_path(
        "openzt_synth/ztitem_a_override.ai",
        "[characteristics]\n\
         nameID = 900101\n\
         adulthappydelta = 42\n\
         childhappydelta = 43\n\
         hungerdelta = -50\n\
         thirstdelta = -15\n\
         bathroomdelta = 12\n\
         energydelta = 9\n\
         consumenow = 0\n\
         trashwhenconsumed = 0\n\
         removewhenconsumed = 1\n\
         consumedThoughtID = 9011\n\
         icon = items/synth_a_override/icon\n",
    );
    let _item_b = SyntheticConfig::at_path(
        "openzt_synth/ztitem_b.ai",
        "[characteristics]\n\
         nameID = 900102\n\
         adulthappydelta = -2\n\
         childhappydelta = 7\n\
         hungerdelta = 0\n\
         thirstdelta = -25\n\
         bathroomdelta = 15\n\
         energydelta = 1\n\
         consumenow = 1\n\
         trashwhenconsumed = 0\n\
         removewhenconsumed = 1\n\
         consumedThoughtID = 9020\n\
         icon = items/synth_b/icon\n",
    );
    let _manifest_1 = SyntheticConfig::at_path(
        "items/zzz_openzt_synth_1.cfg",
        "[items]\n\
         zzz_synth_alpha = openzt_synth/ztitem_a.ai\n\
         zzz_synth_beta = openzt_synth/ztitem_b.ai\n",
    );
    let _manifest_2 = SyntheticConfig::at_path(
        "items/zzz_openzt_synth_2.cfg",
        "[items]\n\
         zzz_synth_alpha = openzt_synth/ztitem_a_override.ai\n\
         zzz_synth_missing = openzt_synth/does_not_exist.ai\n",
    );
    let _manifest_empty = SyntheticConfig::at_path("items/zzz_openzt_synth_empty.cfg", "[other]\nfoo = bar\n");

    let run_side = |run_loader: fn() -> bool| {
        with_scratch_item_map(|map_addr| {
            let pass1 = run_loader();
            let valid1 = rb_validate(map_addr);
            let pass2 = run_loader();
            let valid2 = rb_validate(map_addr);
            let entries = snapshot_item_map(map_addr);

            let check_name = |name: &str| {
                let s = VanillaString::new(name);
                let r = unsafe { test_real::get_item(s.as_ptr() as *const u8) };
                let p = unsafe { GET_ITEM.hooked()(s.as_ptr() as *const u8) };
                (r, p)
            };
            let check_id = |id: i32| {
                let r = unsafe { test_real::get_item_by_id(id) as u32 };
                let p = unsafe { GET_ITEM_BY_ID.hooked()(id) as u32 };
                (r, p)
            };

            let name_checks = [
                ("zzz_synth_alpha", check_name("zzz_synth_alpha")),
                ("zzz_synth_beta", check_name("zzz_synth_beta")),
                ("zzz_synth_missing", check_name("zzz_synth_missing")),
                ("zzz_synth_absent", check_name("zzz_synth_absent")),
            ];
            let id_checks = [
                (900_101, check_id(900_101)),
                (900_102, check_id(900_102)),
                (999_999, check_id(999_999)),
            ];
            (pass1, valid1, pass2, valid2, entries, name_checks, id_checks)
        })
    };

    let (real_p1, real_v1, real_p2, real_v2, real_entries, real_names, real_ids) =
        run_side(|| unsafe { test_real::load_type_members() });
    let (port_p1, port_v1, port_p2, port_v2, port_entries, port_names, port_ids) =
        run_side(|| unsafe { LOAD_TYPE_MEMBERS.hooked()() });

    if real_p1 != port_p1 || real_p2 != port_p2 || !port_p1 || !port_p2 {
        failures.push(format!(
            "loadTypeMembers return mismatch: real=({real_p1}, {real_p2}) port=({port_p1}, {port_p2})"
        ));
    }
    if let Err(e) = &real_v1 {
        failures.push(format!("real pass1 rb_validate failed: {e}"));
    }
    if let Err(e) = &port_v1 {
        failures.push(format!("port pass1 rb_validate failed: {e}"));
    }
    if let Err(e) = &real_v2 {
        failures.push(format!("real pass2 rb_validate failed: {e}"));
    }
    if let Err(e) = &port_v2 {
        failures.push(format!("port pass2 rb_validate failed: {e}"));
    }

    if real_entries.len() != port_entries.len() {
        failures.push(format!("entry count mismatch: real={} port={}", real_entries.len(), port_entries.len()));
    } else {
        for ((rk, rptr, rsnap), (pk, pptr, psnap)) in real_entries.iter().zip(port_entries.iter()) {
            if rk != pk {
                failures.push(format!(
                    "key order mismatch: real={:?} port={:?}",
                    String::from_utf8_lossy(rk),
                    String::from_utf8_lossy(pk)
                ));
                continue;
            }
            if (*rptr == 0) != (*pptr == 0) {
                failures.push(format!("nullness mismatch for {:?}", String::from_utf8_lossy(rk)));
                continue;
            }
            if rk.as_slice() == b"zzz_synth_missing" {
                // Missing-config item only has deterministic bool flags (0 after pass 2 reload) and empty icon.
                if rsnap.prefix_bytes[0x1c..0x1f] != psnap.prefix_bytes[0x1c..0x1f] || rsnap.icon != psnap.icon {
                    failures.push(format!(
                        "zzz_synth_missing flags/icon mismatch: real={:?}/{:?} port={:?}/{:?}",
                        &rsnap.prefix_bytes[0x1c..0x1f],
                        rsnap.icon,
                        &psnap.prefix_bytes[0x1c..0x1f],
                        psnap.icon
                    ));
                }
            } else if rsnap.normalized_for_fresh_alloc() != psnap.normalized_for_fresh_alloc() {
                failures.push(format!(
                    "entry {:?} mismatch:\n  real={:?}\n  port={:?}",
                    String::from_utf8_lossy(rk),
                    rsnap.normalized_for_fresh_alloc(),
                    psnap.normalized_for_fresh_alloc()
                ));
            }
        }
    }

    for (side, name_checks, id_checks) in [("real_map", real_names, real_ids), ("port_map", port_names, port_ids)] {
        for (name, (r, p)) in name_checks {
            if r != p {
                failures.push(format!("{side} getItem({name}) mismatch: real=0x{r:x} port=0x{p:x}"));
            }
            let expect_found = name != "zzz_synth_absent";
            if (p != 0) != expect_found {
                failures.push(format!("{side} getItem({name}) presence unexpected: ptr=0x{p:x}"));
            }
        }
        for (id, (r, p)) in id_checks {
            if r != p {
                failures.push(format!("{side} getItemByID({id}) mismatch: real=0x{r:x} port=0x{p:x}"));
            }
            let expect_found = id != 999_999;
            if (p != 0) != expect_found {
                failures.push(format!("{side} getItemByID({id}) presence unexpected: ptr=0x{p:x}"));
            }
        }
    }

    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        for msg in &failures {
            error!("{test_name}: {msg}");
        }
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {test_name}: {}\n", failures.join("; ")).as_bytes());
        }
        true
    }
}
