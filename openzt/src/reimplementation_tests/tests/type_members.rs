//! Live tests for `type_members` (`type-config-loaders-plan.md` stage 8):
//! - `TYPE_MEMBERS_DETOURS_ENABLED`: all twelve `loadTypeMembers` detours installed and enabled.
//! - `TYPE_MEMBERS_NULL_WORLD`: all twelve classes return vanilla's exact bool when `GLOBAL_ZTWorldMgr` is null.
//! - `TYPE_MEMBERS_SCRATCH_WORLD_LIVE`: runs real vanilla and the Rust port against separate scratch
//!   `BFWorldMgr` instances for all twelve classes (both a fresh pass and a second duplicate-`checkType`/`setType`
//!   pass), diffing return values, registered type lists (vtable, `zt_type`, `zt_sub_type`, `default_subtype`,
//!   config-file presence), and `ZTAnimalType`'s global `0x6386e0` animal-ID map.
//! - `TYPE_PROVENANCE_LIVE`: every loaded type has a recorded source (`provenance.rs`).

use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};

use openzt_detour::generated::{
    poolalloc::ALLOCATE as POOL_ALLOCATE,
    ztambienttype::LOAD_TYPE_MEMBERS as AMBIENT_LOAD_TYPE_MEMBERS,
    ztanimaltype::LOAD_TYPE_MEMBERS as ANIMAL_LOAD_TYPE_MEMBERS,
    ztbuildingtype::LOAD_TYPE_MEMBERS as BUILDING_LOAD_TYPE_MEMBERS,
    ztfencetype::LOAD_TYPE_MEMBERS as FENCE_LOAD_TYPE_MEMBERS,
    ztfoodtype::LOAD_TYPE_MEMBERS as FOOD_LOAD_TYPE_MEMBERS,
    ztguesttype::LOAD_TYPE_MEMBERS as GUEST_LOAD_TYPE_MEMBERS,
    ztpathtype::LOAD_TYPE_MEMBERS as PATH_LOAD_TYPE_MEMBERS,
    ztrubbletype::LOAD_TYPE_MEMBERS as RUBBLE_LOAD_TYPE_MEMBERS,
    ztscenerytype::LOAD_TYPE_MEMBERS as SCENERY_LOAD_TYPE_MEMBERS,
    ztstafftype::LOAD_TYPE_MEMBERS as STAFF_LOAD_TYPE_MEMBERS,
    zttankfiltertype::LOAD_TYPE_MEMBERS as TANKFILTER_LOAD_TYPE_MEMBERS,
    zttankwalltype::LOAD_TYPE_MEMBERS as TANKWALL_LOAD_TYPE_MEMBERS,
};
use tracing::{error, info};

use super::super::harness::{finish_test, write_success_line};
use super::super::synthetic_config::SyntheticConfig;
use crate::globals::get_module_base;
use crate::provenance::{self, Source};
use crate::type_members::live_support::{self, test_real};
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_rbtree::{rb_tree_clear, rb_validate, walk_nodes};
use crate::vanilla_string::object_bytes;

const GLOBAL_WORLD_MGR_RVA: u32 = 0x0023_8040;
const ANIMAL_ID_MAP_RVA: u32 = 0x0023_86e0;
const CAST_SCENERY_RVA: u32 = 0x0023_8670;
const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
const POOL_FREELIST_24_RVA: u32 = 0x0023_8008;

const VTABLE_SLOTS: usize = 32;
const SCRATCH_TYPE_CAP: usize = 2048;

fn rva(offset: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + offset
}

struct LoaderCase {
    name: &'static str,
    run_real: fn() -> bool,
    run_port: fn() -> bool,
    is_animal: bool,
}

fn all_cases() -> [LoaderCase; 12] {
    [
        LoaderCase { name: "ZTAmbientType", run_real: test_real::ambient, run_port: || unsafe { AMBIENT_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTFoodType", run_real: test_real::food, run_port: || unsafe { FOOD_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTPathType", run_real: test_real::path, run_port: || unsafe { PATH_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTGuestType", run_real: test_real::guest, run_port: || unsafe { GUEST_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTRubbleType", run_real: test_real::rubble, run_port: || unsafe { RUBBLE_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTTankFilterType", run_real: test_real::tank_filter, run_port: || unsafe { TANKFILTER_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTFenceType", run_real: test_real::fence, run_port: || unsafe { FENCE_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTTankWallType", run_real: test_real::tank_wall, run_port: || unsafe { TANKWALL_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTSceneryType", run_real: test_real::scenery, run_port: || unsafe { SCENERY_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTBuildingType", run_real: test_real::building, run_port: || unsafe { BUILDING_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
        LoaderCase { name: "ZTAnimalType", run_real: test_real::animal, run_port: || unsafe { ANIMAL_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: true },
        LoaderCase { name: "ZTStaffType", run_real: test_real::staff, run_port: || unsafe { STAFF_LOAD_TYPE_MEMBERS.hooked()() }, is_animal: false },
    ]
}

/// Runs `body` with `GLOBAL_ZTWorldMgr` temporarily set to `world`.
fn with_world_mgr<R>(world: u32, body: impl FnOnce() -> R) -> R {
    let _installed = GlobalOverride::install_addr(global::ZT_WORLD_MGR, world);
    body()
}

/// Runs `body` with the global `ZTAnimalType` ID map (`0x6386e0`) temporarily swapped to a fresh
/// scratch RB-tree, returning `(result, entries_as_(key, ptr), validation_result)`.
fn with_scratch_animal_map<R>(body: impl FnOnce() -> R) -> (R, Vec<(u32, u32)>, Result<u32, String>) {
    let map_addr = rva(ANIMAL_ID_MAP_RVA);
    let saved_head = get_from_memory::<u32>(map_addr);
    let saved_count = get_from_memory::<u32>(map_addr + 4);

    // Allocate a fresh 24-byte sentinel node from vanilla's PoolAlloc (matching vanilla's map head).
    let head = unsafe { POOL_ALLOCATE.original()(0x18) as u32 };
    save_to_memory::<u32>(head, 0);
    save_to_memory::<u32>(head + 4, 0);
    save_to_memory::<u32>(head + 8, head);
    save_to_memory::<u32>(head + 0xc, head);
    save_to_memory::<u32>(head + 0x10, 0);
    save_to_memory::<u32>(head + 0x14, 0);
    save_to_memory::<u32>(map_addr, head);
    save_to_memory::<u32>(map_addr + 4, 0);

    let result = body();
    let validation = rb_validate(map_addr);
    let entries: Vec<(u32, u32)> = walk_nodes(head)
        .map(|node| (get_from_memory::<u32>(node + 0x10), get_from_memory::<u32>(node + 0x14)))
        .collect();

    // Clear all inserted nodes and return the scratch sentinel to the 24-byte freelist.
    rb_tree_clear(map_addr, 0x18);
    let freelist = rva(POOL_FREELIST_24_RVA);
    save_to_memory::<u32>(head, get_from_memory::<u32>(freelist));
    save_to_memory::<u32>(freelist, head);

    save_to_memory::<u32>(map_addr, saved_head);
    save_to_memory::<u32>(map_addr + 4, saved_count);
    (result, entries, validation)
}

static NEXT_ANIMAL_ID: AtomicU32 = AtomicU32::new(1);

/// Replacement `BFWorldMgr::addType` (vtable `+0x8`) for the scratch world manager: appends `ty`
/// to the pre-allocated array at `world + 0x98..+0xa4` without running `loadData`, assigns a
/// deterministic `cNameID` at `+0x1ec` for animals so `0x6386e0` map insertion is exercised with
/// unique keys, calls `getClass`, and returns `ty`.
unsafe extern "thiscall" fn scratch_add_type(world: u32, ty: u32) -> u32 {
    if ty == 0 {
        return 0;
    }
    let end = get_from_memory::<u32>(world + 0x9c);
    let cap = get_from_memory::<u32>(world + 0xa0);
    if end + 4 <= cap {
        save_to_memory::<u32>(end, ty);
        save_to_memory::<u32>(world + 0x9c, end + 4);
    }
    let is_cast: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(ty, 0x18) };
    if low_byte_bool(unsafe { is_cast(ty, rva(CAST_ANIMAL_RVA)) }) {
        let id = NEXT_ANIMAL_ID.fetch_add(1, Ordering::Relaxed);
        save_to_memory::<u32>(ty + 0x1ec, id);
    }
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(ty, 0x14) };
    unsafe { get_class(ty) };
    ty
}

struct ScratchWorld {
    _vtable: Box<[u32; VTABLE_SLOTS]>,
    words: FakeObject<class::ZtWorldMgr>,
    _storage: Box<[u32; SCRATCH_TYPE_CAP]>,
}

impl ScratchWorld {
    fn new(live_world_vtable: u32) -> Self {
        let mut vtable = Box::new([0u32; VTABLE_SLOTS]);
        for (i, slot) in vtable.iter_mut().enumerate() {
            *slot = get_from_memory::<u32>(live_world_vtable + (i as u32) * 4);
        }
        vtable[2] = scratch_add_type as *const () as u32;

        let storage = Box::new([0u32; SCRATCH_TYPE_CAP]);
        let buf_addr = storage.as_ptr() as u32;

        let mut words = FakeObject::<class::ZtWorldMgr>::new();
        words[0] = vtable.as_ptr() as u32;
        words[0x98 / 4] = buf_addr;
        words[0x9c / 4] = buf_addr;
        words[0xa0 / 4] = buf_addr + (SCRATCH_TYPE_CAP as u32) * 4;

        Self { _vtable: vtable, words, _storage: storage }
    }

    fn addr(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    fn types(&self) -> Vec<u32> {
        let begin = self.words[0x98 / 4];
        let end = self.words[0x9c / 4];
        if begin == 0 || end <= begin {
            return Vec::new();
        }
        (begin..end).step_by(4).map(get_from_memory::<u32>).collect()
    }
}

impl Drop for ScratchWorld {
    fn drop(&mut self) {
        // Destroy every type allocated by `operator_new` via its own scalar-deleting destructor (vtable +0x0c, flags = 1).
        for ty in self.types() {
            if ty != 0 {
                let dtor: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(ty, 0x0c) };
                unsafe { dtor(ty, 1) };
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct TypeSummary {
    vtable: u32,
    default_subtype: Vec<u8>,
    zt_type: Vec<u8>,
    zt_sub_type: Vec<u8>,
    has_config: bool,
}

fn summarize_type(ty: u32) -> TypeSummary {
    TypeSummary {
        vtable: get_from_memory::<u32>(ty),
        default_subtype: object_bytes(ty + 0x10),
        zt_type: object_bytes(ty + 0x98),
        zt_sub_type: object_bytes(ty + 0xa4),
        has_config: get_from_memory::<u32>(ty + 0x84) != 0,
    }
}

pub(crate) fn run_type_members_detours_enabled_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "TYPE_MEMBERS_DETOURS_ENABLED";
    let mut failures: Vec<String> = Vec::new();

    if !live_support::init_ran() {
        failures.push("type_members::init() did not run".to_string());
    }
    let statuses = live_support::detour_status();
    if statuses.len() != 12 {
        failures.push(format!("expected 12 detours, got {}", statuses.len()));
    }
    for (name, enabled) in &statuses {
        if !enabled {
            failures.push(format!("detour {name} is not enabled"));
        }
    }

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

pub(crate) fn run_type_members_null_world_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "TYPE_MEMBERS_NULL_WORLD";
    let mut failures: Vec<String> = Vec::new();

    for case in all_cases() {
        let (real_ret, port_ret) = if case.is_animal {
            let (r, _, v1) = with_scratch_animal_map(|| with_world_mgr(0, case.run_real));
            let (p, _, v2) = with_scratch_animal_map(|| with_world_mgr(0, case.run_port));
            if let Err(e) = v1 {
                failures.push(format!("{}: real animal map invalid: {e}", case.name));
            }
            if let Err(e) = v2 {
                failures.push(format!("{}: port animal map invalid: {e}", case.name));
            }
            (r, p)
        } else {
            let r = with_world_mgr(0, case.run_real);
            let p = with_world_mgr(0, case.run_port);
            (r, p)
        };
        if real_ret != port_ret {
            failures.push(format!("{}: null-world return mismatch real={real_ret} port={port_ret}", case.name));
        }
    }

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

pub(crate) fn run_type_members_scratch_world_live_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "TYPE_MEMBERS_SCRATCH_WORLD_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let live_world = get_from_memory::<u32>(rva(GLOBAL_WORLD_MGR_RVA));
    if live_world == 0 {
        failures.push("GLOBAL_ZTWorldMgr is null".to_string());
    } else {
        let live_vtable = get_from_memory::<u32>(live_world);
        let mut total_types = 0usize;

        for case in all_cases() {
            let real_world = ScratchWorld::new(live_vtable);
            let port_world = ScratchWorld::new(live_vtable);

            let mut run_two_passes = |world: &ScratchWorld, f: fn() -> bool| -> (bool, bool, Vec<TypeSummary>, Vec<(u32, TypeSummary)>) {
                if case.is_animal {
                    NEXT_ANIMAL_ID.store(1, Ordering::Relaxed);
                    let ((r1, r2), map_entries, valid) = with_scratch_animal_map(|| {
                        with_world_mgr(world.addr(), || {
                            let first = f();
                            let second = f();
                            (first, second)
                        })
                    });
                    if let Err(e) = valid {
                        failures.push(format!("{}: scratch animal map invalid: {e}", case.name));
                    }
                    let types: Vec<TypeSummary> = world.types().into_iter().map(summarize_type).collect();
                    let map_summaries: Vec<(u32, TypeSummary)> = map_entries.into_iter().map(|(k, p)| (k, summarize_type(p))).collect();
                    (r1, r2, types, map_summaries)
                } else {
                    let (r1, r2) = with_world_mgr(world.addr(), || {
                        let first = f();
                        let second = f();
                        (first, second)
                    });
                    let types: Vec<TypeSummary> = world.types().into_iter().map(summarize_type).collect();
                    (r1, r2, types, Vec::new())
                }
            };

            let (r1, r2, real_types, real_map) = run_two_passes(&real_world, case.run_real);
            let (p1, p2, port_types, port_map) = run_two_passes(&port_world, case.run_port);

            if r1 != p1 {
                failures.push(format!("{}: pass-1 return mismatch real={r1} port={p1}", case.name));
            }
            if r2 != p2 {
                failures.push(format!("{}: pass-2 return mismatch real={r2} port={p2}", case.name));
            }
            if real_types.is_empty() {
                failures.push(format!("{}: loaded 0 types", case.name));
            }
            if real_types.len() != port_types.len() {
                failures.push(format!("{}: type count mismatch real={} port={}", case.name, real_types.len(), port_types.len()));
            } else {
                for (idx, (rt, pt)) in real_types.iter().zip(port_types.iter()).enumerate() {
                    if rt != pt {
                        failures.push(format!("{}: type[{idx}] mismatch real={rt:?} port={pt:?}", case.name));
                        break;
                    }
                }
            }
            if case.is_animal && real_map != port_map {
                failures.push(format!(
                    "{}: animal ID map mismatch real_len={} port_len={}",
                    case.name,
                    real_map.len(),
                    port_map.len()
                ));
            }
            total_types += real_types.len();
        }
        info!("{}: compared all 12 classes ({} types x 2 passes)", test_name, total_types);
    }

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

/// Synthetic user-content test (`type-loaders-followup-plan.md` stage 4): exercises `.ucs`, `.ucb`,
/// and `.uca` user-content passes via `SyntheticConfig`, including duplicate-stem files and stems
/// shorter than four bytes (0, 1, and 2 bytes).
///
/// Real vs port is compared on `.ucs` (fresh + duplicate + short stems), `.ucb` (fresh + duplicate
/// + short stems), and `.uca` (fresh + short stems). The duplicate-`.uca` case runs port-only
/// because vanilla's `"f"`/`"y"` `setType` branch passes a dangling pointer from the freed `.cfg`
/// `ScratchConfig`, which would crash under page-heap; the port passes `""` safely and preserves
/// the existing config.
pub(crate) fn run_type_members_user_content_synthetic_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "TYPE_MEMBERS_USER_CONTENT_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();

    let live_world = get_from_memory::<u32>(rva(GLOBAL_WORLD_MGR_RVA));
    if live_world == 0 {
        failures.push("GLOBAL_ZTWorldMgr is null".to_string());
    } else {
        let live_vtable = get_from_memory::<u32>(live_world);
        let minimal_uc = "[Member]\n[Characteristics/Integers]\n";

        // 1. `.ucs` (ZTSceneryType): normal stem, duplicate stem in a second directory, 2-byte stem, 0-byte stem.
        {
            let _ucs_1 = SyntheticConfig::at_path("openzt_uc_test/synth_scenery.ucs", minimal_uc);
            let _ucs_dup = SyntheticConfig::at_path("openzt_uc_test_dup/synth_scenery.ucs", minimal_uc);
            let _ucs_short = SyntheticConfig::at_path("openzt_uc_test/ab.ucs", minimal_uc);
            let _ucs_empty_stem = SyntheticConfig::at_path(".ucs", minimal_uc);

            let real_world = ScratchWorld::new(live_vtable);
            let port_world = ScratchWorld::new(live_vtable);

            let (r1, p1) = (
                with_world_mgr(real_world.addr(), test_real::scenery),
                with_world_mgr(port_world.addr(), || unsafe { SCENERY_LOAD_TYPE_MEMBERS.hooked()() }),
            );
            let real_p1: Vec<TypeSummary> = real_world.types().into_iter().map(summarize_type).collect();
            let port_p1: Vec<TypeSummary> = port_world.types().into_iter().map(summarize_type).collect();
            if r1 != p1 {
                failures.push(format!(".ucs pass-1 return mismatch real={r1} port={p1}"));
            }
            if real_p1 != port_p1 {
                failures.push(format!(".ucs pass-1 type list mismatch real_len={} port_len={}", real_p1.len(), port_p1.len()));
            }
            // After pass 1: `"ab"` and `""` were only created (`zt_type == "other"`), while
            // `"synth_scenery"` hit the duplicate-file `setType(existing, &class_str, ...)` branch
            // which updates `zt_type` to `CAST_SCENERY`.
            let scenery_class = object_bytes(rva(CAST_SCENERY_RVA));
            for (expected_stem, expected_type) in [
                (b"synth_scenery".as_slice(), scenery_class.as_slice()),
                (b"ab".as_slice(), b"other".as_slice()),
                (b"".as_slice(), b"other".as_slice()),
            ] {
                let matches: Vec<&TypeSummary> = port_p1
                    .iter()
                    .filter(|t| t.zt_type == expected_type && t.zt_sub_type == expected_stem)
                    .collect();
                if matches.len() != 1 {
                    failures.push(format!(
                        ".ucs pass-1 stem {:?}: expected 1 entry with zt_type={:?}, found {}",
                        String::from_utf8_lossy(expected_stem),
                        String::from_utf8_lossy(expected_type),
                        matches.len()
                    ));
                } else if !matches[0].has_config {
                    failures.push(format!(".ucs pass-1 stem {:?}: expected has_config=true", String::from_utf8_lossy(expected_stem)));
                }
            }

            let (r2, p2) = (
                with_world_mgr(real_world.addr(), test_real::scenery),
                with_world_mgr(port_world.addr(), || unsafe { SCENERY_LOAD_TYPE_MEMBERS.hooked()() }),
            );
            let real_p2: Vec<TypeSummary> = real_world.types().into_iter().map(summarize_type).collect();
            let port_p2: Vec<TypeSummary> = port_world.types().into_iter().map(summarize_type).collect();

            if r2 != p2 {
                failures.push(format!(".ucs pass-2 return mismatch real={r2} port={p2}"));
            }
            if real_p2 != port_p2 {
                failures.push(format!(".ucs pass-2 type list mismatch real_len={} port_len={}", real_p2.len(), port_p2.len()));
            }
            // On pass 2: `"ab"` and `""` were still `zt_type == "other"` after pass 1, so pass 2 finds
            // them and updates `zt_type` to `CAST_SCENERY` (1 entry each). `"synth_scenery"` already
            // had its `zt_type` overwritten to `CAST_SCENERY` by its pass-1 duplicate, so pass 2's
            // `checkType(..., "other", "synth_scenery")` misses it, creates a second entry, and the
            // pass-2 duplicate updates that one to `CAST_SCENERY` too (2 entries; matches vanilla).
            for (expected_stem, expected_count) in [
                (b"synth_scenery".as_slice(), 2usize),
                (b"ab".as_slice(), 1usize),
                (b"".as_slice(), 1usize),
            ] {
                let matches: Vec<&TypeSummary> = port_p2
                    .iter()
                    .filter(|t| t.zt_type == scenery_class && t.zt_sub_type == expected_stem)
                    .collect();
                if matches.len() != expected_count {
                    failures.push(format!(
                        ".ucs pass-2 stem {:?}: expected {expected_count} entries, found {}",
                        String::from_utf8_lossy(expected_stem),
                        matches.len()
                    ));
                } else if matches.iter().any(|m| !m.has_config) {
                    failures.push(format!(".ucs pass-2 stem {:?}: expected has_config=true", String::from_utf8_lossy(expected_stem)));
                }
            }
        }

        // 2. `.ucb` (ZTBuildingType): normal stem, duplicate stem, 1-byte stem, 0-byte stem.
        {
            let _ucb_1 = SyntheticConfig::at_path("openzt_uc_test/synth_bldg.ucb", minimal_uc);
            let _ucb_dup = SyntheticConfig::at_path("openzt_uc_test_dup/synth_bldg.ucb", minimal_uc);
            let _ucb_short = SyntheticConfig::at_path("openzt_uc_test/x.ucb", minimal_uc);
            let _ucb_empty_stem = SyntheticConfig::at_path(".ucb", minimal_uc);

            let real_world = ScratchWorld::new(live_vtable);
            let port_world = ScratchWorld::new(live_vtable);

            let (r1, r2) = with_world_mgr(real_world.addr(), || (test_real::building(), test_real::building()));
            let (p1, p2) = with_world_mgr(port_world.addr(), || unsafe {
                (BUILDING_LOAD_TYPE_MEMBERS.hooked()(), BUILDING_LOAD_TYPE_MEMBERS.hooked()())
            });
            let real_types: Vec<TypeSummary> = real_world.types().into_iter().map(summarize_type).collect();
            let port_types: Vec<TypeSummary> = port_world.types().into_iter().map(summarize_type).collect();

            if r1 != p1 || r2 != p2 {
                failures.push(format!(".ucb return mismatch real=({r1},{r2}) port=({p1},{p2})"));
            }
            if real_types != port_types {
                failures.push(format!(".ucb type list mismatch real_len={} port_len={}", real_types.len(), port_types.len()));
            }
            for expected_stem in [b"synth_bldg".as_slice(), b"x".as_slice(), b"".as_slice()] {
                let matches: Vec<&TypeSummary> = port_types
                    .iter()
                    .filter(|t| t.zt_type == b"building" && t.zt_sub_type == expected_stem)
                    .collect();
                if matches.len() != 1 {
                    failures.push(format!(
                        ".ucb stem {:?}: expected 1 deduplicated entry, found {}",
                        String::from_utf8_lossy(expected_stem),
                        matches.len()
                    ));
                } else if !matches[0].has_config {
                    failures.push(format!(".ucb stem {:?}: expected has_config=true", String::from_utf8_lossy(expected_stem)));
                }
            }
        }

        // 3. `.uca` (ZTAnimalType) fresh + short stems: real vs port (single pass, no duplicate `.uca` UAF).
        {
            let _uca_1 = SyntheticConfig::at_path("openzt_uc_test/synth_anim.uca", minimal_uc);
            let _uca_short = SyntheticConfig::at_path("openzt_uc_test/xy.uca", minimal_uc);
            let _uca_empty_stem = SyntheticConfig::at_path(".uca", minimal_uc);

            let real_world = ScratchWorld::new(live_vtable);
            let port_world = ScratchWorld::new(live_vtable);

            NEXT_ANIMAL_ID.store(1, Ordering::Relaxed);
            let (r1, real_map_raw, real_valid) = with_scratch_animal_map(|| with_world_mgr(real_world.addr(), test_real::animal));
            NEXT_ANIMAL_ID.store(1, Ordering::Relaxed);
            let (p1, port_map_raw, port_valid) =
                with_scratch_animal_map(|| with_world_mgr(port_world.addr(), || unsafe { ANIMAL_LOAD_TYPE_MEMBERS.hooked()() }));

            if let Err(e) = real_valid {
                failures.push(format!(".uca fresh: real animal map invalid: {e}"));
            }
            if let Err(e) = port_valid {
                failures.push(format!(".uca fresh: port animal map invalid: {e}"));
            }
            let real_types: Vec<TypeSummary> = real_world.types().into_iter().map(summarize_type).collect();
            let port_types: Vec<TypeSummary> = port_world.types().into_iter().map(summarize_type).collect();
            let real_map: Vec<(u32, TypeSummary)> = real_map_raw.into_iter().map(|(k, p)| (k, summarize_type(p))).collect();
            let port_map: Vec<(u32, TypeSummary)> = port_map_raw.into_iter().map(|(k, p)| (k, summarize_type(p))).collect();

            if r1 != p1 {
                failures.push(format!(".uca fresh return mismatch real={r1} port={p1}"));
            }
            if real_types != port_types {
                failures.push(format!(".uca fresh type list mismatch real_len={} port_len={}", real_types.len(), port_types.len()));
            }
            if real_map != port_map {
                failures.push(format!(".uca fresh animal map mismatch real_len={} port_len={}", real_map.len(), port_map.len()));
            }
            for (expected_stem, expect_config) in [
                (b"synth_anim".as_slice(), true),
                (b"xy".as_slice(), true),
                // Empty `zt_type` (`".uca"`): `BFEntityType` skips config loading when `zt_type` is empty (matches real).
                (b"".as_slice(), false),
            ] {
                for expected_sub in [b"m".as_slice(), b"f".as_slice(), b"y".as_slice()] {
                    let matches: Vec<&TypeSummary> = port_types
                        .iter()
                        .filter(|t| t.zt_type == expected_stem && t.zt_sub_type == expected_sub)
                        .collect();
                    if matches.len() != 1 {
                        failures.push(format!(
                            ".uca stem {:?} sub {:?}: expected 1 entry, found {}",
                            String::from_utf8_lossy(expected_stem),
                            String::from_utf8_lossy(expected_sub),
                            matches.len()
                        ));
                    } else if matches[0].has_config != expect_config {
                        failures.push(format!(
                            ".uca stem {:?} sub {:?}: expected has_config={expect_config}, got {}",
                            String::from_utf8_lossy(expected_stem),
                            String::from_utf8_lossy(expected_sub),
                            matches[0].has_config,
                        ));
                    }
                }
            }
        }

        // 4. `.uca` (ZTAnimalType) duplicate-file port safety check: verifies both same-pass duplicates
        //    and a second pass preserve existing configs on `"m"`, `"f"`, `"y"` without UAF.
        {
            let _uca_1 = SyntheticConfig::at_path("openzt_uc_test/synth_anim_dup.uca", minimal_uc);
            let _uca_dup = SyntheticConfig::at_path("openzt_uc_test_dup/synth_anim_dup.uca", minimal_uc);

            let port_world = ScratchWorld::new(live_vtable);
            NEXT_ANIMAL_ID.store(1, Ordering::Relaxed);
            let ((p1, p2), _, valid) = with_scratch_animal_map(|| {
                with_world_mgr(port_world.addr(), || unsafe {
                    (ANIMAL_LOAD_TYPE_MEMBERS.hooked()(), ANIMAL_LOAD_TYPE_MEMBERS.hooked()())
                })
            });
            if let Err(e) = valid {
                failures.push(format!(".uca dup port: animal map invalid: {e}"));
            }
            if !p1 || !p2 {
                failures.push(format!(".uca dup port: expected (true, true), got ({p1}, {p2})"));
            }
            let port_types: Vec<TypeSummary> = port_world.types().into_iter().map(summarize_type).collect();
            for expected_sub in [b"m".as_slice(), b"f".as_slice(), b"y".as_slice()] {
                let matches: Vec<&TypeSummary> = port_types
                    .iter()
                    .filter(|t| t.zt_type == b"synth_anim_dup" && t.zt_sub_type == expected_sub)
                    .collect();
                if matches.len() != 1 {
                    failures.push(format!(
                        ".uca dup sub {:?}: expected 1 deduplicated entry, found {}",
                        String::from_utf8_lossy(expected_sub),
                        matches.len()
                    ));
                } else if !matches[0].has_config {
                    failures.push(format!(
                        ".uca dup sub {:?}: expected has_config=true after duplicate setType",
                        String::from_utf8_lossy(expected_sub),
                    ));
                }
            }
        }

        info!("{}: verified .ucs, .ucb, .uca (fresh, duplicate, and short-stem cases)", test_name);
    }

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

/// Every loaded type has a recorded source, the loader never needed a declaration the ledger did not find in the file, and
/// base game types resolve to the base game's archive although later archives redeclare their manifests.
pub(crate) fn run_type_provenance_live_test(failure_log: &mut Option<File>) -> bool {
    let test_name = "TYPE_PROVENANCE_LIVE";
    let mut failures = Vec::new();

    let sources: BTreeMap<Vec<u8>, Source> = provenance::type_sources().into_iter().collect();
    let world = crate::globals::globals().ztworldmgr();
    let types: Vec<u32> =
        (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(get_from_memory::<u32>).filter(|&ty| ty != 0).collect();
    let unrecorded: Vec<String> = types
        .iter()
        .map(|&ty| provenance::type_key(ty))
        .filter(|key| !sources.contains_key(key))
        .map(|key| String::from_utf8_lossy(&key).into_owned())
        .collect();
    if types.len() < 100 || !unrecorded.is_empty() {
        failures.push(format!("{} of {} types have no source, first {:?}", unrecorded.len(), types.len(), &unrecorded[..unrecorded.len().min(10)]));
    }

    let unmatched = provenance::unmatched();
    if !unmatched.is_empty() {
        failures.push(format!("{} declarations not found, first {:?}", unmatched.len(), &unmatched[..unmatched.len().min(10)]));
    }

    let base = Source::Ztd("config.ztd".to_string());
    for key in ["animals/lion/m", "objects/foliage/acacia"] {
        if sources.get(key.as_bytes()) != Some(&base) {
            failures.push(format!("{key} is from {:?}", sources.get(key.as_bytes())));
        }
    }

    let mut counts = BTreeMap::new();
    for source in sources.values() {
        *counts.entry(source.to_string()).or_insert(0) += 1;
    }
    if let Some(log_file) = failure_log {
        let _ = writeln!(log_file, "Types by source: {counts:?}");
        // For `openzt/scripts/type_provenance.py`.
        if std::env::var_os("OPENZT_TYPE_SOURCES").is_some() {
            for (key, source) in &sources {
                let _ = writeln!(log_file, "TYPE_SOURCE\t{}\t{source}", String::from_utf8_lossy(key));
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}
