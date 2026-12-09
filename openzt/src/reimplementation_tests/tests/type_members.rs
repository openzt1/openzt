//! Live tests for `type_members` (`type-config-loaders-plan.md` stage 8):
//! - `TYPE_MEMBERS_DETOURS_ENABLED`: all twelve `loadTypeMembers` detours installed and enabled.
//! - `TYPE_MEMBERS_NULL_WORLD`: all twelve classes return vanilla's exact bool when `GLOBAL_ZTWorldMgr` is null.
//! - `TYPE_MEMBERS_SCRATCH_WORLD_LIVE`: runs real vanilla and the Rust port against separate scratch
//!   `BFWorldMgr` instances for all twelve classes (both a fresh pass and a second duplicate-`checkType`/`setType`
//!   pass), diffing return values, registered type lists (vtable, `zt_type`, `zt_sub_type`, `default_subtype`,
//!   config-file presence), and `ZTAnimalType`'s global `0x6386e0` animal-ID map.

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

use super::super::harness::write_success_line;
use crate::globals::get_module_base;
use crate::type_members::live_support::{self, test_real};
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_rbtree::{rb_tree_clear, rb_validate, walk_nodes};
use crate::vanilla_string::object_bytes;

const GLOBAL_WORLD_MGR_RVA: u32 = 0x0023_8040;
const ANIMAL_ID_MAP_RVA: u32 = 0x0023_86e0;
const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
const POOL_FREELIST_24_RVA: u32 = 0x0023_8008;

const VTABLE_SLOTS: usize = 32;
const SCRATCH_WORLD_DWORDS: usize = 0x30;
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
    let cell = rva(GLOBAL_WORLD_MGR_RVA);
    let saved = get_from_memory::<u32>(cell);
    save_to_memory::<u32>(cell, world);
    let result = body();
    save_to_memory::<u32>(cell, saved);
    result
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
    words: Box<[u32; SCRATCH_WORLD_DWORDS]>,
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

        let mut words = Box::new([0u32; SCRATCH_WORLD_DWORDS]);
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
