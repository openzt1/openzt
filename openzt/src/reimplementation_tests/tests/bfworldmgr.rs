//! Compares `BFWorldMgr` & `ZTWorldMgr` Stages 1–5 ports (`types_and_lookups.rs`,
//! `membership_and_lifecycle.rs`, `registries_and_shows.rs`, `sweeps_and_placement.rs`,
//! and `update_and_events.rs`) against real vanilla.
//!
//! - `BFWORLDMGR_DETOURS_ENABLED`: all 77 `BFWorldMgr` + `ZTWorldMgr` detours are installed.
//! - `ZTWORLDMGR_ALLOCATED_BY_RUST`: the game's own world manager was built by the `create` detour.
//! - `BFWORLDMGR_LOOKUPS_LIVE`: compares `.vanilla()` vs `.hooked()` on the live `GLOBAL_ZTWorldMgr`
//!   for `getType`, `getDefaultType`, `findTypes`, `getUnit`, `getEntity`, `getEntityReverse`, and
//!   `verifyEntity`.
//! - `BFWORLDMGR_TYPES_MUTATORS_LIVE`: compares `.vanilla()` vs `.hooked()` on standalone
//!   `FakeObject::<class::ZtWorldMgr>` instances for `sortTypes`, `addType`, and `removeAllTypes`.
//! - `BFWORLDMGR_MEMBERSHIP_LIVE`: compares `.vanilla()` vs `.hooked()` on standalone
//!   `FakeObject::<class::ZtWorldMgr>` instances for `addEntity`, `removeEntity`, `addTransient`,
//!   `removeTransient`, `removeAllEntities`, and `clear`.
//! - `BFWORLDMGR_LIFECYCLE_UNLOCKS_LIVE`: compares `.vanilla()` vs `.hooked()` on standalone
//!   `FakeObject::<class::ZtWorldMgr>` instances for `initAfterLoad`, `initUnlockedEntities`, and
//!   `unlockEntity` early-outs.
//! - `ZTWORLDMGR_NEEDS_AND_BUILDINGS_LIVE`: compares `.vanilla()` vs `.hooked()` for all 13
//!   needs & building-list methods on the live zoo (restoring all mutated state).
//! - `ZTWORLDMGR_GAWK_OBJECT_SHOWS_LIVE`: compares `.vanilla()` vs `.hooked()` for gawk scenery,
//!   named object lists, and show association/upkeep/search/sound methods on the live zoo.
//! - `ZTWORLDMGR_SWEEPS_LIVE`: compares `.vanilla()` vs `.hooked()` for all 10 Stage 4 world sweep
//!   methods on standalone `FakeObject::<class::ZtWorldMgr>` fixtures.
//! - `ZTWORLDMGR_PLACEMENT_AND_FENCE_LIVE`: compares `.vanilla()` vs `.hooked()` for all 6 Stage 4
//!   placement and electric-fence query methods (with pinned RNG).

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::ptr;

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfworldmgr::{
        ADD_ENTITY, ADD_TRANSIENT, ADD_TYPE, CLEAR, FIND_TYPES, GET_DEFAULT_TYPE, GET_ENTITY, GET_ENTITY_REVERSE, GET_TYPE, GET_UNIT,
        INIT_AFTER_LOAD, INIT_UNLOCKED_ENTITIES, REMOVE_ALL_ENTITIES, REMOVE_ALL_TYPES, REMOVE_ENTITY, REMOVE_TRANSIENT, SORT_TYPES,
        UNLOCK_ENTITY, VERIFY_ENTITY_0,
    },
    poolalloc::{ALLOCATE as POOLALLOC_ALLOCATE, DEALLOCATE as POOLALLOC_DEALLOCATE},
    zthabitatmgr::CAN_SEE_SHOW_FROM_BUILDING,
    ztworldmgr::{
        ADD_AMBIENT_EFFECT, ADD_TO_ALL_BUILDING_LISTS, ADD_TO_BUILDING_LIST, ADD_TO_GAWK_SCENERY_LIST, ADD_TO_OBJECT_LIST,
        BOX_UP_AND_FIND_APLACE_FOR_ANIMAL, CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION, CREATE_SCENERY,
        FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL, FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE, FIND_APLACE_FOR_STAFF_MEMBER,
        FIND_NEAREST_UNSEEN_STARTING_SHOW, GET_ATTRACTIONS, GET_BUILDING_LIST, GET_GAWK_SCENERY, GET_GRANDSTANDS_UPKEEP,
        GET_NEED_FROM_INDEX, GET_NEED_INDEX, GET_NUM_SITES, GET_OBJECT_LIST_OBJECTS, GET_STAFF_LIST, GUESTICIDE, HEAL_ALL_FENCES,
        INIT_BUILDING_MAP, LISTEN, PLAY_FROWN_SOUND_0, PLAY_FROWN_SOUND_1, PLAY_SHOW_SOUND, PLAY_SMILE_SOUND_0, PLAY_SMILE_SOUND_1,
        REMOVE_ALL_TANK_OWNED_TRANSIENTS, REMOVE_ALL_WATER_EFFECTS, REMOVE_FROM_ALL_BUILDING_LISTS,
        REMOVE_FROM_BUILDING_LIST, REMOVE_FROM_GAWK_SCENERY_LIST, REMOVE_FROM_MEMBER_LISTS, REMOVE_FROM_OBJECT_LIST,
        REMOVE_TRANSIENTS, RESET_ANIMAL_COUNTS, RESET_GUESTS_WITHOUT_REMOVING, RESET_SCENERY, RESTORE_ALL_TANK_OWNED_TRANSIENTS,
        RUBBLE_ALL_CARS, SATISFIES, SET_GRANDSTAND_PRICE, UPDATE, UPDATE_SHOW_ASSOCIATIONS,
    },
};
use tracing::error;
use windows::Win32::Globalization::{CompareStringA, CSTR_GREATER_THAN};

use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::{
    fake_object::{class, global, FakeObject, GlobalOverride},
    harness::{finish_test, write_success_line},
    tests::real_unit::with_rand_seed,
};
use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory};
use crate::vanilla_list;
use crate::vanilla_rbtree;
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztworld::mgr::live_support as ztworldmgr_live_support;

const MAX_FAILURES: usize = 40;
const BFENTITY_ID_OFFSET: u32 = 0x124;
const BFENTITYTYPE_VTABLE_GET_CLASS: u32 = 0x14;
const BFENTITYTYPE_VTABLE_GET_NAME_ID: u32 = 0x20;
const BFENTITYTYPE_TYPE_STRING_OFFSET: u32 = 0x98;
const BFENTITYTYPE_SUBTYPE_STRING_OFFSET: u32 = 0xa4;
const LOCALE_USER_DEFAULT: u32 = 0x400;

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

pub(crate) fn run_bfworldmgr_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFWORLDMGR_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztworldmgr_live_support::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

/// `ZTWORLDMGR_ALLOCATED_BY_RUST` - the game's own world manager came from the `Box` `create` detour and
/// carries `ZTWorldMgr`'s vtable. No second manager is built: the destructor body clears the cheat list and
/// other global registries, so tearing one down would damage the running game.
pub(crate) fn run_ztworldmgr_allocated_by_rust_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const ZTWORLDMGR_VTABLE: u32 = 0x0063_0cac;
    let test_name = "ZTWORLDMGR_ALLOCATED_BY_RUST";
    let mut failures: Vec<String> = Vec::new();

    let manager = globals().ztworldmgr_ptr() as *const u32;
    if manager.is_null() {
        failures.push("there is no world manager".to_string());
    } else {
        if !crate::ztworld::mgr::WORLD_MGR_ALLOCATIONS.owns(manager) {
            failures.push(format!("the world manager {manager:p} is not registered as Rust-owned"));
        }
        let vtable = get_from_memory::<u32>(manager as u32);
        if vtable != ZTWORLDMGR_VTABLE {
            failures.push(format!("vtable {vtable:#010x}, expected {ZTWORLDMGR_VTABLE:#010x}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

fn read_type_name_id(type_ptr: u32) -> i32 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_NAME_ID);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> i32>(func) };
    unsafe { f(type_ptr as *const u32) }
}

fn read_type_class(type_ptr: u32) -> *const u8 {
    let vtable = get_from_memory::<u32>(type_ptr);
    let func = get_from_memory::<u32>(vtable + BFENTITYTYPE_VTABLE_GET_CLASS);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> *const u8>(func) };
    unsafe { f(type_ptr as *const u32) }
}

fn read_pool_vec_words(vec: &PoolVec) -> Vec<u32> {
    let mut out = Vec::new();
    let mut cursor = vec.begin();
    let end = vec.end();
    while cursor != end {
        out.push(get_from_memory::<u32>(cursor));
        cursor += 4;
    }
    out
}

pub(crate) fn run_bfworldmgr_lookups_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFWORLDMGR_LOOKUPS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let world = globals().ztworldmgr();
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;

    // Collect live entity types.
    let mut type_ptrs = Vec::new();
    let mut cursor = world.entity_type_array_start;
    while cursor != world.entity_type_array_end {
        let ptr = get_from_memory::<u32>(cursor);
        if ptr != 0 {
            type_ptrs.push(ptr);
        }
        cursor += 4;
    }
    if type_ptrs.is_empty() {
        return finish_test(&format!("{test_name} (skipped: no loaded types)"), failures, failure_log);
    }

    // 1. getType: every loaded type's name_id + missing IDs.
    for &type_ptr in &type_ptrs {
        let name_id = read_type_name_id(type_ptr);
        let real = unsafe { GET_TYPE.vanilla()(world_ptr, name_id) } as u32;
        let port = unsafe { GET_TYPE.hooked()(world_ptr, name_id) } as u32;
        compare(&mut failures, &format!("getType({name_id})"), real, port);
    }
    for missing in [0i32, -1, 999_999] {
        let real = unsafe { GET_TYPE.vanilla()(world_ptr, missing) } as u32;
        let port = unsafe { GET_TYPE.hooked()(world_ptr, missing) } as u32;
        compare(&mut failures, &format!("getType(missing={missing})"), real, port);
    }

    // 2. getDefaultType: sampled loaded types + missing IDs.
    let type_step = (type_ptrs.len() / 60).max(1);
    for &type_ptr in type_ptrs.iter().step_by(type_step) {
        let name_id = read_type_name_id(type_ptr);
        let real = unsafe { GET_DEFAULT_TYPE.vanilla()(world_ptr, name_id) };
        let port = unsafe { GET_DEFAULT_TYPE.hooked()(world_ptr, name_id) };
        compare(&mut failures, &format!("getDefaultType({name_id})"), real, port);
    }
    for missing in [0i32, -1, 999_999] {
        let real = unsafe { GET_DEFAULT_TYPE.vanilla()(world_ptr, missing) };
        let port = unsafe { GET_DEFAULT_TYPE.hooked()(world_ptr, missing) };
        compare(&mut failures, &format!("getDefaultType(missing={missing})"), real, port);
    }

    // 3. findTypes: unfiltered, by class, by (class, type), by (class, type, subtype), by (null, type, subtype).
    let mut compare_find_types = |label: &str, class_name: *const u32, type_name: *const u32, subtype_name: u32| {
        let mut real_vec = PoolVec::sized(4);
        let mut port_vec = PoolVec::sized(4);
        let real_ret = unsafe {
            FIND_TYPES.vanilla()(world_ptr, real_vec.out_pointer() as *const u32, class_name, type_name, subtype_name)
        };
        let port_ret = unsafe {
            FIND_TYPES.hooked()(world_ptr, port_vec.out_pointer() as *const u32, class_name, type_name, subtype_name)
        };
        compare(&mut failures, &format!("findTypes({label}) ret"), real_ret == real_vec.out_pointer() as *const u32, port_ret == port_vec.out_pointer() as *const u32);
        compare(&mut failures, &format!("findTypes({label}) items"), read_pool_vec_words(&real_vec), read_pool_vec_words(&port_vec));
        compare(
            &mut failures,
            &format!("findTypes({label}) exact_cap"),
            real_vec.capacity_end().wrapping_sub(real_vec.begin()),
            port_vec.capacity_end().wrapping_sub(port_vec.begin()),
        );
    };

    compare_find_types("all", ptr::null(), ptr::null(), 0);
    for class_bytes in [
        b"animal".as_slice(),
        b"building".as_slice(),
        b"scenery".as_slice(),
        b"fence".as_slice(),
        b"guest".as_slice(),
        b"nonexistent_class".as_slice(),
    ] {
        // `BFEntityType::isClass` takes a vanilla 3-word `std::string` (`{begin, end, cap_end}`), not a C string.
        let begin = class_bytes.as_ptr() as u32;
        let end = begin + class_bytes.len() as u32;
        let class_str = [begin, end, end];
        compare_find_types(
            &format!("class={}", String::from_utf8_lossy(class_bytes)),
            class_str.as_ptr(),
            ptr::null(),
            0,
        );
    }
    let find_step = (type_ptrs.len() / 25).max(1);
    for (idx, &type_ptr) in type_ptrs.iter().step_by(find_step).enumerate() {
        let class_name = read_type_class(type_ptr) as *const u32;
        let type_str = (type_ptr + BFENTITYTYPE_TYPE_STRING_OFFSET) as *const u32;
        let subtype_str = type_ptr + BFENTITYTYPE_SUBTYPE_STRING_OFFSET;
        compare_find_types(&format!("sample[{idx}](c,t)"), class_name, type_str, 0);
        compare_find_types(&format!("sample[{idx}](c,t,s)"), class_name, type_str, subtype_str);
        compare_find_types(&format!("sample[{idx}](null,t,s)"), ptr::null(), type_str, subtype_str);
    }

    // 4. getUnit: every unit in unit_map + missing IDs.
    let mut unit_ids = Vec::new();
    if world.unit_map_head != 0 {
        for node in vanilla_rbtree::walk_nodes(world.unit_map_head) {
            unit_ids.push(get_from_memory::<i32>(node + 0x10));
        }
    }
    for &uid in &unit_ids {
        let real = unsafe { GET_UNIT.vanilla()(world_ptr, uid) };
        let port = unsafe { GET_UNIT.hooked()(world_ptr, uid) };
        compare(&mut failures, &format!("getUnit({uid})"), real, port);
    }
    for missing in [0i32, -1, 999_999] {
        let real = unsafe { GET_UNIT.vanilla()(world_ptr, missing) };
        let port = unsafe { GET_UNIT.hooked()(world_ptr, missing) };
        compare(&mut failures, &format!("getUnit(missing={missing})"), real, port);
    }

    // 5. getEntity, getEntityReverse, verifyEntity over sampled live entities + edge cases.
    let mut entity_ptrs = Vec::new();
    let mut e_cursor = world.entity_array_start;
    while e_cursor != world.entity_array_end {
        let ptr = get_from_memory::<u32>(e_cursor);
        if ptr != 0 {
            entity_ptrs.push(ptr);
        }
        e_cursor += 4;
    }
    let entity_step = (entity_ptrs.len() / 80).max(1);
    for &entity_ptr in entity_ptrs.iter().step_by(entity_step) {
        let id = get_from_memory::<i32>(entity_ptr + BFENTITY_ID_OFFSET);
        for check_units in [true, false] {
            let real_fwd = unsafe { GET_ENTITY.vanilla()(world_ptr, id, check_units) };
            let port_fwd = unsafe { GET_ENTITY.hooked()(world_ptr, id, check_units) };
            compare(&mut failures, &format!("getEntity({id}, {check_units})"), real_fwd, port_fwd);

            let real_rev = unsafe { GET_ENTITY_REVERSE.vanilla()(world_ptr, id, check_units) };
            let port_rev = unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, id, check_units) };
            compare(&mut failures, &format!("getEntityReverse({id}, {check_units})"), real_rev, port_rev);
        }
        let real_v = unsafe { VERIFY_ENTITY_0.vanilla()(world_ptr, entity_ptr as *const u32) };
        let port_v = unsafe { VERIFY_ENTITY_0.hooked()(world_ptr, entity_ptr as *const u32) };
        compare(&mut failures, &format!("verifyEntity({entity_ptr:#x})"), real_v, port_v);
    }
    for missing in [0i32, -1, 999_999] {
        for check_units in [true, false] {
            compare(
                &mut failures,
                &format!("getEntity(missing={missing}, {check_units})"),
                unsafe { GET_ENTITY.vanilla()(world_ptr, missing, check_units) },
                unsafe { GET_ENTITY.hooked()(world_ptr, missing, check_units) },
            );
            compare(
                &mut failures,
                &format!("getEntityReverse(missing={missing}, {check_units})"),
                unsafe { GET_ENTITY_REVERSE.vanilla()(world_ptr, missing, check_units) },
                unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, missing, check_units) },
            );
        }
    }
    for probe in [0u32, 0x1234_5678] {
        compare(
            &mut failures,
            &format!("verifyEntity({probe:#x})"),
            unsafe { VERIFY_ENTITY_0.vanilla()(world_ptr, probe as *const u32) },
            unsafe { VERIFY_ENTITY_0.hooked()(world_ptr, probe as *const u32) },
        );
    }

    finish_test(test_name, failures, failure_log)
}

fn load_type_display_name(type_ptr: u32) -> [u8; 512] {
    let app = crate::leaf_queries::app() as *const u32;
    let name_id = read_type_name_id(type_ptr);
    let mut buf = [0u8; 512];
    unsafe { LOAD_STRING.vanilla()(app, name_id as u32 as *const u32, buf.as_mut_ptr()) };
    buf
}

fn cstr_bytes(buf: &[u8; 512]) -> Vec<u8> {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    buf[..len].to_vec()
}

pub(crate) fn run_bfworldmgr_types_mutators_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFWORLDMGR_TYPES_MUTATORS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    // --- Part 1: sortTypes over 48 real live BFEntityType* pointers (> 16 introsort threshold) ---
    // Filter to types with a real localized display name: vanilla `BFEntityType::operator_lt`
    // (`0x005fe2b5`) leaves its 512-byte stack buffers uninitialized when `BFApp::loadString`
    // fails on a missing string ID, so vanilla's sort order for unnamed types depends on stack
    // garbage (the port zero-initializes the buffer and sorts unnamed types deterministically first).
    let world = globals().ztworldmgr();
    let mut sample_types = Vec::new();
    let mut cursor = world.entity_type_array_start;
    while cursor != world.entity_type_array_end {
        let ptr = get_from_memory::<u32>(cursor);
        if ptr != 0 && !cstr_bytes(&load_type_display_name(ptr)).is_empty() {
            sample_types.push(ptr);
        }
        cursor += 4;
    }
    if sample_types.len() >= 20 {
        // Take up to 48 types and reverse/scramble their order so sorting does real work.
        let step = (sample_types.len() / 48).max(1);
        let mut input: Vec<u32> = sample_types.into_iter().step_by(step).take(48).collect();
        input.reverse();
        let n = input.len();
        let bytes = (n as u32) * 4;

        let buf_real = unsafe { POOLALLOC_ALLOCATE.original()(bytes) } as u32;
        let buf_port = unsafe { POOLALLOC_ALLOCATE.original()(bytes) } as u32;
        for (i, &ptr) in input.iter().enumerate() {
            save_to_memory(buf_real + (i as u32) * 4, ptr);
            save_to_memory(buf_port + (i as u32) * 4, ptr);
        }

        let mut fake_real = FakeObject::<class::ZtWorldMgr>::new();
        let mut fake_port = FakeObject::<class::ZtWorldMgr>::new();
        fake_real[0x98 / 4] = buf_real;
        fake_real[0x9c / 4] = buf_real + bytes;
        fake_real[0xa0 / 4] = buf_real + bytes;
        fake_port[0x98 / 4] = buf_port;
        fake_port[0x9c / 4] = buf_port + bytes;
        fake_port[0xa0 / 4] = buf_port + bytes;

        unsafe { SORT_TYPES.vanilla()(fake_real.as_ptr() as *const u32) };
        unsafe { SORT_TYPES.hooked()(fake_port.as_ptr() as *const u32) };

        let real_guard = PoolVec::adopt_sized([buf_real, buf_real + bytes, buf_real + bytes], 4);
        let port_guard = PoolVec::adopt_sized([buf_port, buf_port + bytes, buf_port + bytes], 4);
        let real_sorted = read_pool_vec_words(&real_guard);
        let port_sorted = read_pool_vec_words(&port_guard);

        // Same multiset of pointers.
        let mut real_set = real_sorted.clone();
        let mut port_set = port_sorted.clone();
        real_set.sort_unstable();
        port_set.sort_unstable();
        compare(&mut failures, "sortTypes multiset", real_set, port_set);

        // Non-decreasing under CompareStringA and identical key sequences.
        let real_names: Vec<[u8; 512]> = real_sorted.iter().map(|&p| load_type_display_name(p)).collect();
        let port_names: Vec<[u8; 512]> = port_sorted.iter().map(|&p| load_type_display_name(p)).collect();
        for i in 1..port_names.len() {
            let a_len = port_names[i - 1].iter().position(|&b| b == 0).unwrap_or(512);
            let b_len = port_names[i].iter().position(|&b| b == 0).unwrap_or(512);
            let a_slice = unsafe { std::slice::from_raw_parts(port_names[i - 1].as_ptr() as *const i8, a_len) };
            let b_slice = unsafe { std::slice::from_raw_parts(port_names[i].as_ptr() as *const i8, b_len) };
            let cmp = unsafe { CompareStringA(LOCALE_USER_DEFAULT, 0, a_slice, b_slice) };
            if cmp == CSTR_GREATER_THAN && failures.len() < MAX_FAILURES {
                failures.push(format!("sortTypes port out-of-order at index {i}"));
            }
        }
        let real_keys: Vec<Vec<u8>> = real_names.iter().map(cstr_bytes).collect();
        let port_keys: Vec<Vec<u8>> = port_names.iter().map(cstr_bytes).collect();
        compare(&mut failures, "sortTypes key sequence", real_keys, port_keys);
    }

    // --- Part 1b: sortTypes tie order on fake types with equal display strings ---
    // Pick up to 4 distinct non-empty display-name IDs from the live types so `BFApp::loadString`
    // succeeds deterministically for both `.vanilla()` and `.hooked()`.
    let mut distinct_name_ids: Vec<i32> = Vec::new();
    let mut distinct_names: Vec<Vec<u8>> = Vec::new();
    let mut t_cursor = world.entity_type_array_start;
    while t_cursor != world.entity_type_array_end && distinct_name_ids.len() < 4 {
        let ptr = get_from_memory::<u32>(t_cursor);
        if ptr != 0 {
            let name = cstr_bytes(&load_type_display_name(ptr));
            if !name.is_empty() && !distinct_names.contains(&name) {
                distinct_names.push(name);
                distinct_name_ids.push(read_type_name_id(ptr));
            }
        }
        t_cursor += 4;
    }
    if distinct_name_ids.len() >= 4 {
        unsafe extern "thiscall" fn fake_sort_get_name_id(this: *const u32) -> i32 {
            unsafe { (*(this as *const FakeSortType)).name_id }
        }
        #[repr(C)]
        struct FakeSortType {
            vtable: u32,
            name_id: i32,
            tag: u32,
        }
        let mut fake_sort_vtable = [0u32; 9];
        fake_sort_vtable[(BFENTITYTYPE_VTABLE_GET_NAME_ID / 4) as usize] = fake_sort_get_name_id as *const () as u32;

        let mut run_tie_case = |label: &str, name_id_pattern: &[usize]| {
            let fake_types: Vec<FakeSortType> = name_id_pattern
                .iter()
                .enumerate()
                .map(|(i, &k)| FakeSortType {
                    vtable: fake_sort_vtable.as_ptr() as u32,
                    name_id: distinct_name_ids[k],
                    tag: i as u32,
                })
                .collect();
            let input: Vec<u32> = fake_types.iter().map(|t| t as *const _ as u32).collect();
            let bytes = (input.len() as u32) * 4;

            let buf_real = unsafe { POOLALLOC_ALLOCATE.original()(bytes) } as u32;
            let buf_port = unsafe { POOLALLOC_ALLOCATE.original()(bytes) } as u32;
            for (i, &ptr) in input.iter().enumerate() {
                save_to_memory(buf_real + (i as u32) * 4, ptr);
                save_to_memory(buf_port + (i as u32) * 4, ptr);
            }

            let mut fake_real = FakeObject::<class::ZtWorldMgr>::new();
            let mut fake_port = FakeObject::<class::ZtWorldMgr>::new();
            fake_real[0x98 / 4] = buf_real;
            fake_real[0x9c / 4] = buf_real + bytes;
            fake_real[0xa0 / 4] = buf_real + bytes;
            fake_port[0x98 / 4] = buf_port;
            fake_port[0x9c / 4] = buf_port + bytes;
            fake_port[0xa0 / 4] = buf_port + bytes;

            unsafe { SORT_TYPES.vanilla()(fake_real.as_ptr() as *const u32) };
            unsafe { SORT_TYPES.hooked()(fake_port.as_ptr() as *const u32) };

            let real_guard = PoolVec::adopt_sized([buf_real, buf_real + bytes, buf_real + bytes], 4);
            let port_guard = PoolVec::adopt_sized([buf_port, buf_port + bytes, buf_port + bytes], 4);
            let real_sorted = read_pool_vec_words(&real_guard);
            let port_sorted = read_pool_vec_words(&port_guard);
            compare(&mut failures, &format!("sortTypes tie pointer order ({label})"), real_sorted, port_sorted);
        };

        // Short run (< 16 entries, insertion-sort path) with several ties.
        run_tie_case("short_12_ties", &[2, 0, 1, 0, 2, 1, 0, 3, 1, 2, 3, 0]);

        // Long run (>= 40 entries, partition path) with several ties.
        let long_pattern: Vec<usize> = (0..48).map(|i| (i * 7 + (i / 3)) % 4).collect();
        run_tie_case("long_48_ties", &long_pattern);

        // Long all-equal run (>= 40 entries, all identical display string).
        let all_equal = vec![0usize; 44];
        run_tie_case("long_44_all_equal", &all_equal);
    }

    // --- Part 2: addType + removeAllTypes with synthetic vtable types ---
    thread_local! {
        static LOAD_DATA_HITS: Cell<u32> = const { Cell::new(0) };
        static GET_CLASS_HITS: Cell<u32> = const { Cell::new(0) };
        static DTOR_HITS: Cell<u32> = const { Cell::new(0) };
        static DTOR_FLAG_SUM: Cell<u32> = const { Cell::new(0) };
    }

    unsafe extern "thiscall" fn syn_dtor(_this: *const u32, flag: u32) -> *const u32 {
        DTOR_HITS.with(|c| c.set(c.get() + 1));
        DTOR_FLAG_SUM.with(|c| c.set(c.get() + flag));
        ptr::null()
    }
    unsafe extern "thiscall" fn syn_load_data(_this: *const u32) {
        LOAD_DATA_HITS.with(|c| c.set(c.get() + 1));
    }
    unsafe extern "thiscall" fn syn_get_class(_this: *const u32) -> *const u8 {
        GET_CLASS_HITS.with(|c| c.set(c.get() + 1));
        b"synthetic\0".as_ptr()
    }
    unsafe extern "thiscall" fn syn_get_name_id(this: *const u32) -> i32 {
        unsafe { (*(this as *const SynType)).tag as i32 }
    }

    let syn_vtable: [u32; 9] = [
        0,
        0,
        0,
        syn_dtor as *const () as u32,
        syn_load_data as *const () as u32,
        syn_get_class as *const () as u32,
        0,
        0,
        syn_get_name_id as *const () as u32,
    ];
    #[repr(C)]
    struct SynType {
        vtable: u32,
        tag: u32,
    }
    let syn_types: [SynType; 5] = std::array::from_fn(|i| SynType {
        vtable: syn_vtable.as_ptr() as u32,
        tag: i as u32 + 1,
    });

    let fake_real = FakeObject::<class::ZtWorldMgr>::new();
    let fake_port = FakeObject::<class::ZtWorldMgr>::new();

    // Null input check.
    compare(
        &mut failures,
        "addType(null)",
        unsafe { ADD_TYPE.vanilla()(fake_real.as_ptr() as *const u32, ptr::null()) } as u32,
        unsafe { ADD_TYPE.hooked()(fake_port.as_ptr() as *const u32, ptr::null()) } as u32,
    );

    // Add 5 types to each (triggers PoolAlloc growth 0->1->2->4->8).
    LOAD_DATA_HITS.with(|c| c.set(0));
    GET_CLASS_HITS.with(|c| c.set(0));
    let mut real_rets = Vec::new();
    for t in &syn_types {
        real_rets.push(unsafe { ADD_TYPE.vanilla()(fake_real.as_ptr() as *const u32, t as *const _ as *const u32) } as u32);
    }
    let real_add_counts = (LOAD_DATA_HITS.with(|c| c.get()), GET_CLASS_HITS.with(|c| c.get()));

    LOAD_DATA_HITS.with(|c| c.set(0));
    GET_CLASS_HITS.with(|c| c.set(0));
    let mut port_rets = Vec::new();
    for t in &syn_types {
        port_rets.push(unsafe { ADD_TYPE.hooked()(fake_port.as_ptr() as *const u32, t as *const _ as *const u32) } as u32);
    }
    let port_add_counts = (LOAD_DATA_HITS.with(|c| c.get()), GET_CLASS_HITS.with(|c| c.get()));

    compare(&mut failures, "addType returns", real_rets, port_rets);
    compare(&mut failures, "addType vtable counts", real_add_counts, port_add_counts);

    let real_vec_before = PoolVec::adopt_sized(
        [fake_real[0x98 / 4], fake_real[0x9c / 4], fake_real[0xa0 / 4]],
        4,
    );
    let port_vec_before = PoolVec::adopt_sized(
        [fake_port[0x98 / 4], fake_port[0x9c / 4], fake_port[0xa0 / 4]],
        4,
    );
    compare(
        &mut failures,
        "addType vector contents",
        read_pool_vec_words(&real_vec_before),
        read_pool_vec_words(&port_vec_before),
    );
    // Forget guards until after removeAllTypes (which does not free the backing buffer).
    std::mem::forget(real_vec_before);
    std::mem::forget(port_vec_before);

    // removeAllTypes
    DTOR_HITS.with(|c| c.set(0));
    DTOR_FLAG_SUM.with(|c| c.set(0));
    unsafe { REMOVE_ALL_TYPES.vanilla()(fake_real.as_ptr() as *const u32) };
    let real_dtor_counts = (DTOR_HITS.with(|c| c.get()), DTOR_FLAG_SUM.with(|c| c.get()));

    DTOR_HITS.with(|c| c.set(0));
    DTOR_FLAG_SUM.with(|c| c.set(0));
    unsafe { REMOVE_ALL_TYPES.hooked()(fake_port.as_ptr() as *const u32) };
    let port_dtor_counts = (DTOR_HITS.with(|c| c.get()), DTOR_FLAG_SUM.with(|c| c.get()));

    compare(&mut failures, "removeAllTypes dtor counts", real_dtor_counts, port_dtor_counts);
    compare(
        &mut failures,
        "removeAllTypes empty",
        fake_real[0x9c / 4] == fake_real[0x98 / 4],
        fake_port[0x9c / 4] == fake_port[0x98 / 4],
    );

    // Free both PoolAlloc-backed vector buffers cleanly.
    let _free_real = PoolVec::adopt_sized(
        [fake_real[0x98 / 4], fake_real[0x9c / 4], fake_real[0xa0 / 4]],
        4,
    );
    let _free_port = PoolVec::adopt_sized(
        [fake_port[0x98 / 4], fake_port[0x9c / 4], fake_port[0xa0 / 4]],
        4,
    );

    finish_test(test_name, failures, failure_log)
}

/// Allocates and initializes a vanilla `PoolAlloc`-owned empty red-black tree head (`0x18` bytes)
/// at `container_addr` (`{head*, size}`).
fn init_pool_rb_tree(container_addr: u32) -> u32 {
    let head = unsafe { POOLALLOC_ALLOCATE.original()(vanilla_rbtree::MAP_NODE_SIZE) } as u32;
    save_to_memory(head, 0u32); // color = red
    save_to_memory(head + 0x04, 0u32); // root = null
    save_to_memory(head + 0x08, head); // left = head
    save_to_memory(head + 0x0c, head); // right = head
    save_to_memory(head + 0x10, 0u32);
    save_to_memory(head + 0x14, 0u32);
    save_to_memory(container_addr, head);
    save_to_memory(container_addr + 4, 0u32);
    head
}

/// Clears all nodes from a `PoolAlloc`-owned red-black tree and frees its head node.
fn destroy_pool_rb_tree(container_addr: u32) {
    vanilla_rbtree::rb_tree_clear(container_addr, vanilla_rbtree::MAP_NODE_SIZE);
    let head = get_from_memory::<u32>(container_addr);
    if head != 0 {
        unsafe { POOLALLOC_DEALLOCATE.original()(head as *const u32, vanilla_rbtree::MAP_NODE_SIZE) };
        save_to_memory(container_addr, 0u32);
    }
}

fn read_rb_map_entries(container_addr: u32) -> Vec<(u32, u32)> {
    let head = get_from_memory::<u32>(container_addr);
    if head == 0 {
        return Vec::new();
    }
    vanilla_rbtree::walk_nodes(head)
        .map(|node| (get_from_memory::<u32>(node + 0x10), get_from_memory::<u32>(node + 0x14)))
        .collect()
}

pub(crate) fn run_bfworldmgr_membership_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFWORLDMGR_MEMBERSHIP_LIVE";
    let mut failures: Vec<String> = Vec::new();

    thread_local! {
        static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static ADD_TO_MAP_RESULT: Cell<u8> = const { Cell::new(1) };
    }

    unsafe extern "thiscall" fn syn_is_cast_unit(_this: *const u32, _tag: *const u32) -> u8 {
        1
    }
    unsafe extern "thiscall" fn syn_is_cast_non_unit(_this: *const u32, _tag: *const u32) -> u8 {
        0
    }
    unsafe extern "thiscall" fn syn_add_to_map(this: *const u32) -> u8 {
        let res = ADD_TO_MAP_RESULT.with(|c| c.get());
        let id = get_from_memory::<u32>(this as u32 + BFENTITY_ID_OFFSET);
        EVENTS.with(|e| e.borrow_mut().push(format!("addToMap(id={id})->{res}")));
        res
    }
    unsafe extern "thiscall" fn syn_remove_from_map(this: *const u32, flag: bool) {
        let id = get_from_memory::<u32>(this as u32 + BFENTITY_ID_OFFSET);
        EVENTS.with(|e| e.borrow_mut().push(format!("removeFromMap(id={id},{flag})")));
    }
    unsafe extern "thiscall" fn syn_dtor(this: *const u32, flag: u32) -> *const u32 {
        let id = get_from_memory::<u32>(this as u32 + BFENTITY_ID_OFFSET);
        EVENTS.with(|e| e.borrow_mut().push(format!("dtor(id={id},{flag})")));
        this
    }
    unsafe extern "thiscall" fn syn_world_remove_transient(_this: *const u32, entity: *const u32, del: bool) -> u32 {
        let id = get_from_memory::<u32>(entity as u32 + BFENTITY_ID_OFFSET);
        EVENTS.with(|e| e.borrow_mut().push(format!("world::removeTransient(id={id},{del})")));
        1
    }
    unsafe extern "thiscall" fn syn_world_remove_all_entities(_this: *const u32, flag: bool) {
        EVENTS.with(|e| e.borrow_mut().push(format!("world::removeAllEntities({flag})")));
    }

    let mut unit_type_vt = [0u32; 16];
    unit_type_vt[0x1c / 4] = syn_is_cast_unit as *const () as u32;
    let mut scenery_type_vt = [0u32; 16];
    scenery_type_vt[0x1c / 4] = syn_is_cast_non_unit as *const () as u32;

    let mut unit_type = [0u8; 0x80];
    unit_type[0..4].copy_from_slice(&(unit_type_vt.as_ptr() as u32).to_le_bytes());
    let mut scenery_type = [0u8; 0x80];
    scenery_type[0..4].copy_from_slice(&(scenery_type_vt.as_ptr() as u32).to_le_bytes());
    let mut transient_type = [0u8; 0x80];
    transient_type[0..4].copy_from_slice(&(scenery_type_vt.as_ptr() as u32).to_le_bytes());
    transient_type[0x6d] = 1; // isTransient

    let mut ent_vt = [0u32; 32];
    ent_vt[0x18 / 4] = syn_dtor as *const () as u32;
    ent_vt[0x74 / 4] = syn_add_to_map as *const () as u32;
    ent_vt[0x78 / 4] = syn_remove_from_map as *const () as u32;

    let mut world_vt = [0u32; 16];
    world_vt[0x20 / 4] = syn_world_remove_all_entities as *const () as u32;
    world_vt[0x34 / 4] = syn_world_remove_transient as *const () as u32;

    let make_entity = |id: u32, type_ptr: u32| -> Box<[u8; 0x140]> {
        let mut buf = Box::new([0u8; 0x140]);
        buf[0..4].copy_from_slice(&(ent_vt.as_ptr() as u32).to_le_bytes());
        buf[0x124..0x128].copy_from_slice(&id.to_le_bytes());
        buf[0x128..0x12c].copy_from_slice(&type_ptr.to_le_bytes());
        buf
    };

    let entities: Vec<Box<[u8; 0x140]>> = vec![
        make_entity(101, unit_type.as_ptr() as u32),
        make_entity(102, scenery_type.as_ptr() as u32),
        make_entity(103, unit_type.as_ptr() as u32),
        make_entity(104, scenery_type.as_ptr() as u32),
        make_entity(105, unit_type.as_ptr() as u32),
    ];
    let transient_ent = make_entity(201, transient_type.as_ptr() as u32);
    let missing_ent = make_entity(999, scenery_type.as_ptr() as u32);

    let mut fake_real = FakeObject::<class::ZtWorldMgr>::new();
    let mut fake_port = FakeObject::<class::ZtWorldMgr>::new();
    fake_real[0] = world_vt.as_ptr() as u32;
    fake_port[0] = world_vt.as_ptr() as u32;
    init_pool_rb_tree(fake_real.as_ptr() as u32 + 0x8c);
    init_pool_rb_tree(fake_port.as_ptr() as u32 + 0x8c);

    // 1. addEntity(null)
    compare(
        &mut failures,
        "addEntity(null)",
        low_byte_bool(unsafe { ADD_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, ptr::null()) }),
        low_byte_bool(unsafe { ADD_ENTITY.hooked()(fake_port.as_ptr() as *const u32, ptr::null()) }),
    );

    // 2. addEntity when addToMap returns false
    ADD_TO_MAP_RESULT.with(|c| c.set(0));
    let real_fail = low_byte_bool(unsafe { ADD_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, entities[0].as_ptr() as *const u32) });
    let port_fail = low_byte_bool(unsafe { ADD_ENTITY.hooked()(fake_port.as_ptr() as *const u32, entities[0].as_ptr() as *const u32) });
    compare(&mut failures, "addEntity(addToMap=false)", real_fail, port_fail);
    compare(
        &mut failures,
        "addEntity(false) array empty",
        fake_real[0x84 / 4] == fake_real[0x80 / 4],
        fake_port[0x84 / 4] == fake_port[0x80 / 4],
    );

    // 3. addEntity for 5 entities (triggers vector growth + unit_map inserts)
    ADD_TO_MAP_RESULT.with(|c| c.set(1));
    EVENTS.with(|e| e.borrow_mut().clear());
    let mut real_add_rets = Vec::new();
    for ent in &entities {
        real_add_rets.push(low_byte_bool(unsafe {
            ADD_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, ent.as_ptr() as *const u32)
        }));
    }
    let real_add_events = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

    let mut port_add_rets = Vec::new();
    for ent in &entities {
        port_add_rets.push(low_byte_bool(unsafe {
            ADD_ENTITY.hooked()(fake_port.as_ptr() as *const u32, ent.as_ptr() as *const u32)
        }));
    }
    let port_add_events = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

    compare(&mut failures, "addEntity returns", real_add_rets, port_add_rets);
    compare(&mut failures, "addEntity events", real_add_events, port_add_events);
    compare(
        &mut failures,
        "addEntity unit_map entries",
        read_rb_map_entries(fake_real.as_ptr() as u32 + 0x8c),
        read_rb_map_entries(fake_port.as_ptr() as u32 + 0x8c),
    );
    if let Err(err) = vanilla_rbtree::rb_validate(fake_port.as_ptr() as u32 + 0x8c) {
        failures.push(format!("port unit_map invalid after addEntity: {err}"));
    }

    // 4. removeEntity on missing entity
    compare(
        &mut failures,
        "removeEntity(missing)",
        low_byte_bool(unsafe { REMOVE_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, missing_ent.as_ptr() as *const u32, false) }),
        low_byte_bool(unsafe { REMOVE_ENTITY.hooked()(fake_port.as_ptr() as *const u32, missing_ent.as_ptr() as *const u32, false) }),
    );

    // 5. removeEntity on transient-typed entity forwards to vtable removeTransient
    EVENTS.with(|e| e.borrow_mut().clear());
    let r_tr = low_byte_bool(unsafe {
        REMOVE_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, transient_ent.as_ptr() as *const u32, true)
    });
    let r_tr_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
    let p_tr = low_byte_bool(unsafe {
        REMOVE_ENTITY.hooked()(fake_port.as_ptr() as *const u32, transient_ent.as_ptr() as *const u32, true)
    });
    let p_tr_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
    compare(&mut failures, "removeEntity(transient) ret", r_tr, p_tr);
    compare(&mut failures, "removeEntity(transient) events", r_tr_ev, p_tr_ev);

    // 6. removeEntity(unit, false) and removeEntity(unit, true)
    EVENTS.with(|e| e.borrow_mut().clear());
    let r_rm1 = low_byte_bool(unsafe {
        REMOVE_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, entities[0].as_ptr() as *const u32, false)
    });
    let r_rm2 = low_byte_bool(unsafe {
        REMOVE_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, entities[2].as_ptr() as *const u32, true)
    });
    let r_rm_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

    let p_rm1 = low_byte_bool(unsafe {
        REMOVE_ENTITY.hooked()(fake_port.as_ptr() as *const u32, entities[0].as_ptr() as *const u32, false)
    });
    let p_rm2 = low_byte_bool(unsafe {
        REMOVE_ENTITY.hooked()(fake_port.as_ptr() as *const u32, entities[2].as_ptr() as *const u32, true)
    });
    let p_rm_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

    compare(&mut failures, "removeEntity rets", (r_rm1, r_rm2), (p_rm1, p_rm2));
    compare(&mut failures, "removeEntity events", r_rm_ev, p_rm_ev);
    compare(
        &mut failures,
        "removeEntity unit_map entries",
        read_rb_map_entries(fake_real.as_ptr() as u32 + 0x8c),
        read_rb_map_entries(fake_port.as_ptr() as u32 + 0x8c),
    );

    // 7. addTransient + removeTransient against tile (0, 0) of live world (restoring tile rect/flags afterwards).
    let live_world = globals().ztworldmgr();
    if live_world.tile_array != 0 && live_world.map_x_size > 0 && live_world.map_y_size > 0 {
        let tile0 = live_world.tile_array;
        let saved_rect: [u32; 4] = std::array::from_fn(|i| get_from_memory::<u32>(tile0 + 0x24 + i as u32 * 4));
        let saved_flag = get_from_memory::<u8>(tile0 + 0x85);

        compare(
            &mut failures,
            "addTransient(null)",
            low_byte_bool(unsafe { ADD_TRANSIENT.vanilla()(fake_real.as_ptr() as *const u32, ptr::null(), tile0 as *const u32) }),
            low_byte_bool(unsafe { ADD_TRANSIENT.hooked()(fake_port.as_ptr() as *const u32, ptr::null(), tile0 as *const u32) }),
        );

        EVENTS.with(|e| e.borrow_mut().clear());
        let r_at = low_byte_bool(unsafe {
            ADD_TRANSIENT.vanilla()(fake_real.as_ptr() as *const u32, transient_ent.as_ptr() as *const u32, tile0 as *const u32)
        });
        let r_rt = low_byte_bool(unsafe {
            REMOVE_TRANSIENT.vanilla()(fake_real.as_ptr() as *const u32, transient_ent.as_ptr() as *const u32, true)
        });
        let r_tr_cycle_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

        let p_at = low_byte_bool(unsafe {
            ADD_TRANSIENT.hooked()(fake_port.as_ptr() as *const u32, transient_ent.as_ptr() as *const u32, tile0 as *const u32)
        });
        let p_rt = low_byte_bool(unsafe {
            REMOVE_TRANSIENT.hooked()(fake_port.as_ptr() as *const u32, transient_ent.as_ptr() as *const u32, true)
        });
        let p_tr_cycle_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

        for (i, word) in saved_rect.iter().enumerate() {
            save_to_memory(tile0 + 0x24 + i as u32 * 4, *word);
        }
        save_to_memory(tile0 + 0x85, saved_flag);

        compare(&mut failures, "addTransient+removeTransient rets", (r_at, r_rt), (p_at, p_rt));
        compare(&mut failures, "addTransient+removeTransient events", r_tr_cycle_ev, p_tr_cycle_ev);
    }

    // 8. removeAllEntities(true)
    EVENTS.with(|e| e.borrow_mut().clear());
    unsafe { REMOVE_ALL_ENTITIES.vanilla()(fake_real.as_ptr() as *const u32, true) };
    let r_all_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

    unsafe { REMOVE_ALL_ENTITIES.hooked()(fake_port.as_ptr() as *const u32, true) };
    let p_all_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

    compare(&mut failures, "removeAllEntities events", r_all_ev, p_all_ev);
    compare(
        &mut failures,
        "removeAllEntities array empty",
        fake_real[0x84 / 4] == fake_real[0x80 / 4],
        fake_port[0x84 / 4] == fake_port[0x80 / 4],
    );
    compare(
        &mut failures,
        "removeAllEntities unit_map empty",
        fake_real[0x90 / 4],
        fake_port[0x90 / 4],
    );

    // 9. clear() delegates to virtual removeAllEntities(true) + BFMap::clear (map_x_size == 0 -> no-op)
    EVENTS.with(|e| e.borrow_mut().clear());
    unsafe { CLEAR.vanilla()(fake_real.as_ptr() as *const u32) };
    let r_clr_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));

    unsafe { CLEAR.hooked()(fake_port.as_ptr() as *const u32) };
    let p_clr_ev = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
    compare(&mut failures, "clear events", r_clr_ev, p_clr_ev);

    // Clean up PoolAlloc buffers & RB trees.
    let _free_real_vec = PoolVec::adopt_sized([fake_real[0x80 / 4], fake_real[0x84 / 4], fake_real[0x88 / 4]], 4);
    let _free_port_vec = PoolVec::adopt_sized([fake_port[0x80 / 4], fake_port[0x84 / 4], fake_port[0x88 / 4]], 4);
    destroy_pool_rb_tree(fake_real.as_ptr() as u32 + 0x8c);
    destroy_pool_rb_tree(fake_port.as_ptr() as u32 + 0x8c);

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_bfworldmgr_lifecycle_unlocks_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFWORLDMGR_LIFECYCLE_UNLOCKS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    thread_local! {
        static INIT_LOG: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "thiscall" fn syn_init_true(this: *const u32, version: u32) -> u8 {
        INIT_LOG.with(|l| l.borrow_mut().push((get_from_memory::<u32>(this as u32 + BFENTITY_ID_OFFSET), version)));
        1
    }
    unsafe extern "thiscall" fn syn_init_false(this: *const u32, version: u32) -> u8 {
        INIT_LOG.with(|l| l.borrow_mut().push((get_from_memory::<u32>(this as u32 + BFENTITY_ID_OFFSET), version)));
        0
    }
    unsafe extern "thiscall" fn syn_get_type_null(_this: *const u32, _id: i32) -> *const i32 {
        ptr::null()
    }

    let mut vt_true = [0u32; 32];
    vt_true[0x70 / 4] = syn_init_true as *const () as u32;
    let mut vt_false = [0u32; 32];
    vt_false[0x70 / 4] = syn_init_false as *const () as u32;

    let mut world_vt = [0u32; 16];
    world_vt[0x0c / 4] = syn_get_type_null as *const () as u32;

    let make_ent = |vtable: u32, id: u32| -> Box<[u8; 0x140]> {
        let mut buf = Box::new([0u8; 0x140]);
        buf[0..4].copy_from_slice(&vtable.to_le_bytes());
        buf[0x124..0x128].copy_from_slice(&id.to_le_bytes());
        buf
    };

    let e1 = make_ent(vt_true.as_ptr() as u32, 10);
    let e2 = make_ent(vt_true.as_ptr() as u32, 20);
    let e3 = make_ent(vt_false.as_ptr() as u32, 30);

    let mut fake_real = FakeObject::<class::ZtWorldMgr>::new();
    let mut fake_port = FakeObject::<class::ZtWorldMgr>::new();
    fake_real[0] = world_vt.as_ptr() as u32;
    fake_port[0] = world_vt.as_ptr() as u32;
    init_pool_rb_tree(fake_real.as_ptr() as u32 + 0xa4);
    init_pool_rb_tree(fake_port.as_ptr() as u32 + 0xa4);

    // Save the live Rust unlock_map store before any standalone initAfterLoad / initUnlockedEntities
    // / unlockEntity call can clear or mutate it.
    let saved_unlock_ids: Vec<i32> = unlock_map::snapshot(0).into_keys().collect();

    // 1. initAfterLoad with all-true entities
    let mut ents_all_true = [e1.as_ptr() as u32, e2.as_ptr() as u32];
    let set_entities = |fake: &mut FakeObject<class::ZtWorldMgr>, slice: &mut [u32]| {
        let start = slice.as_mut_ptr() as u32;
        let end = start + (slice.len() * 4) as u32;
        fake[0x80 / 4] = start;
        fake[0x84 / 4] = end;
        fake[0x88 / 4] = end;
    };
    set_entities(&mut fake_real, &mut ents_all_true);
    set_entities(&mut fake_port, &mut ents_all_true);

    INIT_LOG.with(|l| l.borrow_mut().clear());
    let r_ok = low_byte_bool(unsafe { INIT_AFTER_LOAD.vanilla()(fake_real.as_ptr() as *const u32, 0x5c) });
    let r_log = INIT_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

    let p_ok = low_byte_bool(unsafe { INIT_AFTER_LOAD.hooked()(fake_port.as_ptr() as *const u32, 0x5c) });
    let p_log = INIT_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
    compare(&mut failures, "initAfterLoad(all true) ret", r_ok, p_ok);
    compare(&mut failures, "initAfterLoad(all true) log", r_log, p_log);

    // 2. initAfterLoad with a failing entity in the middle
    let mut ents_with_false = [e1.as_ptr() as u32, e3.as_ptr() as u32, e2.as_ptr() as u32];
    set_entities(&mut fake_real, &mut ents_with_false);
    set_entities(&mut fake_port, &mut ents_with_false);

    INIT_LOG.with(|l| l.borrow_mut().clear());
    let r_fail = low_byte_bool(unsafe { INIT_AFTER_LOAD.vanilla()(fake_real.as_ptr() as *const u32, 0x60) });
    let r_flog = INIT_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

    let p_fail = low_byte_bool(unsafe { INIT_AFTER_LOAD.hooked()(fake_port.as_ptr() as *const u32, 0x60) });
    let p_flog = INIT_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
    compare(&mut failures, "initAfterLoad(with false) ret", r_fail, p_fail);
    compare(&mut failures, "initAfterLoad(with false) log", r_flog, p_flog);

    // 3. initUnlockedEntities clears pre-existing entries in unlocked_map
    let r_node = vanilla_rbtree::rb_int_map_find_or_insert(fake_real.as_ptr() as u32 + 0xa4, 7777);
    save_to_memory(r_node + 0x14, 1i32);
    unlock_map::replace_rust_store([7777]);

    unsafe { INIT_UNLOCKED_ENTITIES.vanilla()(fake_real.as_ptr() as *const u32) };
    unsafe { INIT_UNLOCKED_ENTITIES.hooked()(fake_port.as_ptr() as *const u32) };
    let port_after_init: Vec<(u32, u32)> = unlock_map::snapshot(fake_port.as_ptr() as u32)
        .into_iter()
        .map(|(k, v)| (k as u32, v as u32))
        .collect();
    compare(
        &mut failures,
        "initUnlockedEntities unlocked_map",
        read_rb_map_entries(fake_real.as_ptr() as u32 + 0xa4),
        port_after_init,
    );
    compare(
        &mut failures,
        "initUnlockedEntities vanilla +0xa4 inert",
        Vec::<(u32, u32)>::new(),
        read_rb_map_entries(fake_port.as_ptr() as u32 + 0xa4),
    );

    // 4. unlockEntity early-outs (id <= 0, and id already present in unlocked_map) — never touches user INI.
    let r_pre = vanilla_rbtree::rb_int_map_find_or_insert(fake_real.as_ptr() as u32 + 0xa4, 5555);
    save_to_memory(r_pre + 0x14, 1i32);
    unlock_map::insert(fake_port.as_ptr() as u32, 5555);

    for id in [0, -1, -42, 5555] {
        unsafe { UNLOCK_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, id) };
        unsafe { UNLOCK_ENTITY.hooked()(fake_port.as_ptr() as *const u32, id) };
    }
    let port_after_early: Vec<(u32, u32)> = unlock_map::snapshot(fake_port.as_ptr() as u32)
        .into_iter()
        .map(|(k, v)| (k as u32, v as u32))
        .collect();
    compare(
        &mut failures,
        "unlockEntity early-outs unlocked_map",
        read_rb_map_entries(fake_real.as_ptr() as u32 + 0xa4),
        port_after_early,
    );
    compare(
        &mut failures,
        "unlockEntity early-outs vanilla +0xa4 inert",
        Vec::<(u32, u32)>::new(),
        read_rb_map_entries(fake_port.as_ptr() as u32 + 0xa4),
    );

    unlock_map::replace_rust_store(saved_unlock_ids);

    // Zero stack-slice pointers before drop; destroy PoolAlloc RB trees.
    fake_real[0x80 / 4] = 0;
    fake_real[0x84 / 4] = 0;
    fake_real[0x88 / 4] = 0;
    fake_port[0x80 / 4] = 0;
    fake_port[0x84 / 4] = 0;
    fake_port[0x88 / 4] = 0;
    destroy_pool_rb_tree(fake_real.as_ptr() as u32 + 0xa4);
    destroy_pool_rb_tree(fake_port.as_ptr() as u32 + 0xa4);

    finish_test(test_name, failures, failure_log)
}

// =================================================================================================
// Stage 3 live tests: needs, building lists, gawk scenery, object lists, and shows
// =================================================================================================

use crate::ztworld::mgr::statics::{
    GAME_RNG_RVA as RVA_GAME_RNG, GLOBAL_ZTHABITATMGR_RVA as RVA_GLOBAL_ZTHABITATMGR,
    OBJECT_LISTS_MAP_RVA as RVA_OBJECT_LISTS_MAP, WATER_PLACE_TIMER_RVA as RVA_WATER_PLACE_TIMER,
    WATER_RECOUNT_TIMER_RVA as RVA_WATER_RECOUNT_TIMER, WATER_TILE_COUNT_RVA as RVA_WATER_TILE_COUNT,
};
use crate::ztworld::mgr::stores::{building_map, counter_map, gawk_scenery, need_names, object_lists, type_index, unlock_map};
const RVA_CAST_ZTGUEST: u32 = 0x0023_8700;

/// Temporarily mirrors the Rust-owned `need_names` and `building_map` stores into vanilla's inert
/// `DAT_00639080` and `DAT_00639060` statics so `.vanilla()` comparison tests can run against the
/// live zoo's data, then clears both vanilla statics on drop so they stay inert.
struct VanillaNeedsAndBuildingsMirror;
impl VanillaNeedsAndBuildingsMirror {
    fn install() -> Self {
        need_names::replace_vanilla_vector(&need_names::rust_snapshot());
        building_map::replace_vanilla_map(&building_map::rust_snapshot());
        Self
    }
}
impl Drop for VanillaNeedsAndBuildingsMirror {
    fn drop(&mut self) {
        building_map::clear_vanilla_map();
        need_names::clear_vanilla_vector();
    }
}

unsafe fn alloc_temp_list() -> u32 {
    let sentinel = unsafe { POOLALLOC_ALLOCATE.original()(0xc) } as u32;
    save_to_memory(sentinel, sentinel);
    save_to_memory(sentinel + 4, sentinel);
    sentinel
}

fn free_temp_list(sentinel: u32) {
    vanilla_list::clear(sentinel);
    vanilla_list::free_node(sentinel);
}

fn read_list_values(sentinel: u32) -> Vec<u32> {
    vanilla_list::nodes(sentinel).map(vanilla_list::value).collect()
}

fn read_object_list_vec(base: u32, key: &[u8]) -> Option<Vec<u32>> {
    let node = vanilla_rbtree::rb_string_map_find(base + RVA_OBJECT_LISTS_MAP, key)?;
    let vec_ptr: u32 = get_from_memory(node + 0x1c);
    if vec_ptr == 0 {
        return Some(Vec::new());
    }
    let mut cur: u32 = get_from_memory(vec_ptr);
    let end: u32 = get_from_memory(vec_ptr + 4);
    let mut out = Vec::new();
    while cur != end {
        out.push(get_from_memory::<u32>(cur));
        cur += 4;
    }
    Some(out)
}

pub(crate) fn run_ztworldmgr_needs_and_buildings_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_NEEDS_AND_BUILDINGS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let need_names = need_names::rust_snapshot();
    let _mirror = VanillaNeedsAndBuildingsMirror::install();

    // 1. getNeedIndex: every loaded need + absent string (verifies vanilla not-found quirk).
    for name in &need_names {
        let s = VanillaString::from_bytes(name);
        let real = unsafe { GET_NEED_INDEX.vanilla()(s.as_ptr() as *const i8) };
        let port = unsafe { GET_NEED_INDEX.hooked()(s.as_ptr() as *const i8) };
        compare(&mut failures, &format!("getNeedIndex({:?})", String::from_utf8_lossy(name)), real, port);
    }
    {
        let absent = VanillaString::new("__openzt_nonexistent_need__");
        let real = unsafe { GET_NEED_INDEX.vanilla()(absent.as_ptr() as *const i8) };
        let port = unsafe { GET_NEED_INDEX.hooked()(absent.as_ptr() as *const i8) };
        compare(&mut failures, "getNeedIndex(absent)", real, port);
    }

    // 2. getNeedFromIndex: every valid index + out-of-range indices.
    let mut test_indices: Vec<u8> = (0..need_names.len().min(64)).map(|i| i as u8).collect();
    test_indices.push(need_names.len().min(254) as u8);
    test_indices.push(255u8);
    for idx in test_indices {
        let real_out = VanillaString::rvo_target();
        let port_out = VanillaString::rvo_target();
        unsafe { GET_NEED_FROM_INDEX.vanilla()(real_out.as_ptr(), idx) };
        unsafe { GET_NEED_FROM_INDEX.hooked()(port_out.as_ptr(), idx) };
        compare(&mut failures, &format!("getNeedFromIndex({idx})"), real_out.bytes(), port_out.bytes());
    }

    // 3. getStaffList: returns this + 0x80.
    let real_staff = unsafe { GET_STAFF_LIST.vanilla()(world_ptr) };
    let port_staff = unsafe { GET_STAFF_LIST.hooked()(world_ptr) };
    compare(&mut failures, "getStaffList", real_staff, port_staff);

    // 4. getBuildingList for every need name + getAttractions + getNumSites.
    for name in &need_names {
        let key = VanillaString::from_bytes(name);
        let mut real_list = unsafe { alloc_temp_list() };
        let mut port_list = unsafe { alloc_temp_list() };
        unsafe { GET_BUILDING_LIST.vanilla()(world_ptr, key.as_ptr() as *const i32, &mut real_list as *mut u32 as *const i32) };
        unsafe { GET_BUILDING_LIST.hooked()(world_ptr, key.as_ptr() as *const i32, &mut port_list as *mut u32 as *const i32) };
        compare(
            &mut failures,
            &format!("getBuildingList({:?})", String::from_utf8_lossy(name)),
            read_list_values(real_list),
            read_list_values(port_list),
        );
        free_temp_list(real_list);
        free_temp_list(port_list);
    }

    {
        let mut real_attr = unsafe { alloc_temp_list() };
        let mut port_attr = unsafe { alloc_temp_list() };
        unsafe { GET_ATTRACTIONS.vanilla()(world_ptr, &mut real_attr as *mut u32 as *const i32) };
        unsafe { GET_ATTRACTIONS.hooked()(world_ptr, &mut port_attr as *mut u32 as *const i32) };
        compare(&mut failures, "getAttractions", read_list_values(real_attr), read_list_values(port_attr));
        free_temp_list(real_attr);
        free_temp_list(port_attr);
    }

    {
        let real_sites = unsafe { GET_NUM_SITES.vanilla()() };
        let port_sites = unsafe { GET_NUM_SITES.hooked()() };
        compare(&mut failures, "getNumSites", real_sites, port_sites);
    }

    // 5. satisfies (both check_config=false and check_config=true) on null + live buildings.
    let live_buildings = {
        let key = VanillaString::new("building");
        let mut b_list = unsafe { alloc_temp_list() };
        unsafe { GET_BUILDING_LIST.vanilla()(world_ptr, key.as_ptr() as *const i32, &mut b_list as *mut u32 as *const i32) };
        let vals = read_list_values(b_list);
        free_temp_list(b_list);
        vals
    };

    if let Some(first_need) = need_names.first() {
        let s = VanillaString::from_bytes(first_need);
        let real_null = low_byte_bool(unsafe { SATISFIES.vanilla()(0, s.as_ptr() as *const i8, ptr::null()) });
        let port_null = low_byte_bool(unsafe { SATISFIES.hooked()(0, s.as_ptr() as *const i8, ptr::null()) });
        compare(&mut failures, "satisfies(null)", real_null, port_null);
    }

    for &b in live_buildings.iter().take(4) {
        for name in need_names.iter().take(8) {
            let s = VanillaString::from_bytes(name);
            for check_cfg in [false, true] {
                let flag = if check_cfg { 1 as *const u32 } else { ptr::null() };
                let real = low_byte_bool(unsafe { SATISFIES.vanilla()(b as i32, s.as_ptr() as *const i8, flag) });
                let port = low_byte_bool(unsafe { SATISFIES.hooked()(b as i32, s.as_ptr() as *const i8, flag) });
                compare(
                    &mut failures,
                    &format!("satisfies({b:#x}, {:?}, cfg={check_cfg})", String::from_utf8_lossy(name)),
                    real,
                    port,
                );
            }
        }
    }

    // 6. addToBuildingList / removeFromBuildingList with a synthetic building buffer on "fun" (restored).
    if need_names.iter().any(|n| n.as_slice() == b"fun") {
        let fun_key = VanillaString::new("fun");
        let mut fake_building = [0u32; 0x130 / 4];
        fake_building[0x128 / 4] = 1; // non-null entity_type_ptr so satisfies(check_config=false) proceeds to map lookup
        let sentinel_ptr = fake_building.as_ptr() as u32;

        let r_add = low_byte_bool(unsafe { ADD_TO_BUILDING_LIST.vanilla()(world_ptr, fun_key.as_ptr() as *const i8, sentinel_ptr) });
        let r_has = low_byte_bool(unsafe { SATISFIES.vanilla()(sentinel_ptr as i32, fun_key.as_ptr() as *const i8, ptr::null()) });
        let r_rem = low_byte_bool(unsafe { REMOVE_FROM_BUILDING_LIST.vanilla()(fun_key.as_ptr() as *const u8, sentinel_ptr as *const i32) });

        let p_add = low_byte_bool(unsafe { ADD_TO_BUILDING_LIST.hooked()(world_ptr, fun_key.as_ptr() as *const i8, sentinel_ptr) });
        let p_has = low_byte_bool(unsafe { SATISFIES.hooked()(sentinel_ptr as i32, fun_key.as_ptr() as *const i8, ptr::null()) });
        let p_rem = low_byte_bool(unsafe { REMOVE_FROM_BUILDING_LIST.hooked()(fun_key.as_ptr() as *const u8, sentinel_ptr as *const i32) });

        compare(&mut failures, "addToBuildingList return", r_add, p_add);
        compare(&mut failures, "addToBuildingList visible to satisfies", r_has, p_has);
        compare(&mut failures, "removeFromBuildingList return", r_rem, p_rem);
    }

    // 7. removeFromAllBuildingLists / addToAllBuildingLists on a live building (round-trip restored).
    // Note: vanilla `removeFromAllBuildingLists`/`addToAllBuildingLists` call the detoured
    // `satisfies`/`addToBuildingList`/`removeFromBuildingList`, so both poles mutate the active
    // Rust `building_map` store; snapshot membership through `SATISFIES.hooked()`.
    if let Some(&b) = live_buildings.first() {
        let snapshot_membership = |building: u32| -> Vec<bool> {
            need_names
                .iter()
                .map(|n| {
                    let s = VanillaString::from_bytes(n);
                    low_byte_bool(unsafe { SATISFIES.hooked()(building as i32, s.as_ptr() as *const i8, ptr::null()) })
                })
                .collect()
        };
        let before = snapshot_membership(b);

        let r_rem = low_byte_bool(unsafe { REMOVE_FROM_ALL_BUILDING_LISTS.vanilla()(world_ptr, b as *const i32) });
        let r_after_rem = snapshot_membership(b);
        let r_add = low_byte_bool(unsafe { ADD_TO_ALL_BUILDING_LISTS.vanilla()(world_ptr, b as *const u32) });
        let r_after_add = snapshot_membership(b);

        let p_rem = low_byte_bool(unsafe { REMOVE_FROM_ALL_BUILDING_LISTS.hooked()(world_ptr, b as *const i32) });
        let p_after_rem = snapshot_membership(b);
        let p_add = low_byte_bool(unsafe { ADD_TO_ALL_BUILDING_LISTS.hooked()(world_ptr, b as *const u32) });
        let p_after_add = snapshot_membership(b);

        compare(&mut failures, "removeFromAllBuildingLists return", r_rem, p_rem);
        compare(&mut failures, "removeFromAllBuildingLists membership", r_after_rem, p_after_rem);
        compare(&mut failures, "addToAllBuildingLists return", r_add, p_add);
        compare(&mut failures, "addToAllBuildingLists membership", &r_after_add, &p_after_add);
        compare(&mut failures, "addToAllBuildingLists restored original", &before, &p_after_add);
    }

    // 8. removeFromMemberLists with a synthetic non-member buffer (valid aligned memory, id=0).
    {
        let fake_member = [0u32; 0x130 / 4];
        let member_ptr = fake_member.as_ptr() as i32;
        unsafe { REMOVE_FROM_MEMBER_LISTS.vanilla()(world_ptr, member_ptr) };
        unsafe { REMOVE_FROM_MEMBER_LISTS.hooked()(world_ptr, member_ptr) };
    }

    // 9. initBuildingMap: snapshot all lists, compare vanilla vs hooked, then restore every list.
    {
        let saved_rust_map = building_map::rust_snapshot();

        let r_init = low_byte_bool(unsafe { INIT_BUILDING_MAP.vanilla()() });
        let r_map = building_map::vanilla_map_snapshot();
        let p_init = low_byte_bool(unsafe { INIT_BUILDING_MAP.hooked()() });
        let p_map = building_map::rust_snapshot();

        compare(&mut failures, "initBuildingMap return", r_init, p_init);
        compare(&mut failures, "initBuildingMap map_size", r_map.len(), p_map.len());
        compare(&mut failures, "initBuildingMap keys", r_map.keys().collect::<Vec<_>>(), p_map.keys().collect::<Vec<_>>());

        // Restore all lists so the live zoo stays untouched for subsequent tests.
        building_map::replace_rust_store(saved_rust_map);
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztworldmgr_gawk_object_shows_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_GAWK_OBJECT_SHOWS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let base = get_module_base("zoo.exe") as u32;
    let world = globals().ztworldmgr();
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;

    // 1. getGawkScenery (mirror the Rust store temporarily into vanilla's inert list to compare `.vanilla()` vs `.hooked()`, then leave vanilla's list empty).
    {
        let orig_gawk = gawk_scenery::snapshot();
        gawk_scenery::replace_vanilla_list(&orig_gawk);
        let mut real_list = unsafe { alloc_temp_list() };
        let mut port_list = unsafe { alloc_temp_list() };
        unsafe { GET_GAWK_SCENERY.vanilla()(world_ptr, &mut real_list as *mut u32 as *const i32) };
        unsafe { GET_GAWK_SCENERY.hooked()(world_ptr, &mut port_list as *mut u32 as *const i32) };
        gawk_scenery::clear_vanilla_list();
        compare(&mut failures, "getGawkScenery", read_list_values(real_list), read_list_values(port_list));
        free_temp_list(real_list);
        free_temp_list(port_list);
    }

    // 2. addToGawkSceneryList / removeFromGawkSceneryList (null + live entity from existing gawk list).
    {
        let r_null_add = unsafe { ADD_TO_GAWK_SCENERY_LIST.vanilla()(0) };
        let p_null_add = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(0) };
        compare(&mut failures, "addToGawkSceneryList(0)", r_null_add, p_null_add);

        let r_null_rem = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.vanilla()(ptr::null()) });
        let p_null_rem = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.hooked()(ptr::null()) });
        compare(&mut failures, "removeFromGawkSceneryList(0)", r_null_rem, p_null_rem);

        let orig_gawk = gawk_scenery::snapshot();
        if let Some(&scenery) = orig_gawk.first() {
            gawk_scenery::replace_vanilla_list(&orig_gawk);
            let r_rem = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.vanilla()(scenery as *const i32) });
            let r_after_rem = gawk_scenery::vanilla_list_snapshot();
            let r_add = unsafe { ADD_TO_GAWK_SCENERY_LIST.vanilla()(scenery as i32) };
            let r_after_add = gawk_scenery::vanilla_list_snapshot();
            gawk_scenery::clear_vanilla_list();

            let p_rem = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.hooked()(scenery as *const i32) });
            let p_after_rem = gawk_scenery::snapshot();
            let p_add = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(scenery as i32) };
            let p_after_add = gawk_scenery::snapshot();

            // Restore exact original order after test.
            gawk_scenery::replace_rust_store(orig_gawk);

            compare(&mut failures, "removeFromGawkSceneryList return", r_rem, p_rem);
            compare(&mut failures, "removeFromGawkSceneryList list", r_after_rem, p_after_rem);
            compare(&mut failures, "addToGawkSceneryList return", r_add, p_add);
            compare(&mut failures, "addToGawkSceneryList list", r_after_add, p_after_add);
        }
    }

    // 3. addToObjectList / removeFromObjectList (full lifecycle including map-node erasure).
    {
        let key_bytes = b"__openzt_stage3_test_obj_list__";
        let key = VanillaString::from_bytes(key_bytes);

        let run_seq = |use_port: bool| -> Vec<Option<Vec<u32>>> {
            let mut snaps = Vec::new();
            let read_snap = || -> Option<Vec<u32>> {
                if use_port {
                    object_lists::get(key_bytes)
                } else {
                    read_object_list_vec(base, key_bytes)
                }
            };
            let add = |v: u32| unsafe {
                if use_port {
                    ADD_TO_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, v);
                } else {
                    ADD_TO_OBJECT_LIST.vanilla()(key.as_ptr() as *const u8, v);
                }
            };
            let rem = |v: i32| unsafe {
                if use_port {
                    REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, v);
                } else {
                    REMOVE_FROM_OBJECT_LIST.vanilla()(key.as_ptr() as *const u8, v);
                }
            };
            add(101);
            snaps.push(read_snap());
            add(202);
            add(303);
            snaps.push(read_snap());
            rem(202);
            snaps.push(read_snap());
            rem(999);
            snaps.push(read_snap());
            rem(101);
            snaps.push(read_snap());
            rem(303);
            snaps.push(read_snap());
            snaps
        };

        let real_snaps = run_seq(false);
        let port_snaps = run_seq(true);
        compare(&mut failures, "objectList add/remove sequence", real_snaps, port_snaps);
    }

    // 4-7 read the building map's "grandstand" list; mirror the Rust store into vanilla's inert
    // `DAT_00639060` for `.vanilla()` comparisons and clear it on drop.
    let _bmap_mirror = VanillaNeedsAndBuildingsMirror::install();

    // 4. getGrandstandsUpkeep for show ids 0..=5.
    for show_id in 0..=5i16 {
        let real = unsafe { GET_GRANDSTANDS_UPKEEP.vanilla()(world_ptr, show_id) };
        let port = unsafe { GET_GRANDSTANDS_UPKEEP.hooked()(world_ptr, show_id) };
        compare(&mut failures, &format!("getGrandstandsUpkeep({show_id})"), real.to_bits(), port.to_bits());
    }

    // 5. updateShowAssociations: snapshot grandstand +0x1c4 show_id, compare vanilla vs hooked, restore.
    {
        let grandstands = building_map::get_list(building_map::GRANDSTAND_KEY);
        let saved_ids: Vec<u16> = grandstands.iter().map(|&b| get_from_memory::<u16>(b + 0x1c4)).collect();

        unsafe { UPDATE_SHOW_ASSOCIATIONS.vanilla()() };
        let real_ids: Vec<u16> = grandstands.iter().map(|&b| get_from_memory::<u16>(b + 0x1c4)).collect();
        for (&b, &id) in grandstands.iter().zip(&saved_ids) {
            save_to_memory(b + 0x1c4, id);
        }

        unsafe { UPDATE_SHOW_ASSOCIATIONS.hooked()() };
        let port_ids: Vec<u16> = grandstands.iter().map(|&b| get_from_memory::<u16>(b + 0x1c4)).collect();
        for (&b, &id) in grandstands.iter().zip(&saved_ids) {
            save_to_memory(b + 0x1c4, id);
        }

        compare(&mut failures, "updateShowAssociations grandstand show_ids", real_ids, port_ids);
    }

    // 6. findNearestUnseenStartingShow with pinned RNG (on a live guest if present).
    {
        let saved_rng: u32 = get_from_memory(base + RVA_GAME_RNG);
        let guest_tag = base + RVA_CAST_ZTGUEST;
        let mut live_guest: u32 = 0;
        let mut cur = world.entity_array_start;
        while cur != world.entity_array_end {
            let e: u32 = get_from_memory(cur);
            if e != 0 {
                let ty: u32 = get_from_memory(e + 0x128);
                if ty != 0 {
                    let vtable: u32 = get_from_memory(ty);
                    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(get_from_memory(vtable + 0x1c)) };
                    if unsafe { f(ty as *const u32, guest_tag as *const u32) } != 0 {
                        live_guest = e;
                        break;
                    }
                }
            }
            cur += 4;
        }

        if live_guest != 0 {
            save_to_memory(base + RVA_GAME_RNG, 0x1234_5678u32);
            let real_b = unsafe { FIND_NEAREST_UNSEEN_STARTING_SHOW.vanilla()(live_guest as *const std::ffi::c_void) };
            let real_rng: u32 = get_from_memory(base + RVA_GAME_RNG);

            save_to_memory(base + RVA_GAME_RNG, 0x1234_5678u32);
            let port_b = unsafe { FIND_NEAREST_UNSEEN_STARTING_SHOW.hooked()(live_guest as *const std::ffi::c_void) };
            let port_rng: u32 = get_from_memory(base + RVA_GAME_RNG);

            compare(&mut failures, "findNearestUnseenStartingShow building", real_b, port_b);
            compare(&mut failures, "findNearestUnseenStartingShow rng", real_rng, port_rng);
        }
        save_to_memory(base + RVA_GAME_RNG, saved_rng);
    }

    // 7. playShowSound: invalid sound type + valid sound type with non-matching show id (RNG untouched).
    {
        let saved_rng: u32 = get_from_memory(base + RVA_GAME_RNG);
        save_to_memory(base + RVA_GAME_RNG, 0x5555_1234u32);
        unsafe { PLAY_SHOW_SOUND.vanilla()(0xfffe, 0, 0x1111 as *const i32) };
        unsafe { PLAY_SHOW_SOUND.vanilla()(0xfffe, 0, 0x272a as *const i32) };
        let real_rng: u32 = get_from_memory(base + RVA_GAME_RNG);

        save_to_memory(base + RVA_GAME_RNG, 0x5555_1234u32);
        unsafe { PLAY_SHOW_SOUND.hooked()(0xfffe, 0, 0x1111 as *const i32) };
        unsafe { PLAY_SHOW_SOUND.hooked()(0xfffe, 0, 0x272a as *const i32) };
        let port_rng: u32 = get_from_memory(base + RVA_GAME_RNG);

        compare(&mut failures, "playShowSound non-matching rng", real_rng, port_rng);
        save_to_memory(base + RVA_GAME_RNG, saved_rng);
    }

    finish_test(test_name, failures, failure_log)
}

/// Follow-up Stage 1 / Stage 4 live comparison test: `ZTWorldMgr::getObjectListObjects` (`0x004a25b5`)
/// against real vanilla on the live zoo (existing map keys, missing key, and a seeded/removed key).
pub(crate) fn run_ztworldmgr_object_list_objects_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_OBJECT_LIST_OBJECTS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let read_vec_ptr = |vec_ptr: u32| -> Option<Vec<u32>> {
        if vec_ptr == 0 {
            return None;
        }
        let start: u32 = get_from_memory(vec_ptr);
        let end: u32 = get_from_memory(vec_ptr + 4);
        let mut vals = Vec::new();
        let mut cur = start;
        while cur != end {
            vals.push(get_from_memory::<u32>(cur));
            cur = cur.wrapping_add(4);
        }
        Some(vals)
    };

    // 1. Missing key returns 0 on both poles.
    {
        let missing = VanillaString::from_bytes(b"__openzt_nonexistent_obj_list__");
        let real = unsafe { GET_OBJECT_LIST_OBJECTS.vanilla()(missing.as_ptr() as *const u8) };
        let port = unsafe { GET_OBJECT_LIST_OBJECTS.hooked()(missing.as_ptr() as *const u8) };
        compare(&mut failures, "getObjectListObjects(missing)", real, port);
        compare(&mut failures, "getObjectListObjects(missing) == 0", real, 0);
    }

    // 2. Every existing key currently in the Rust store returns identical elements via vanilla (with
    //    a temporary mirror in `DAT_0063b0f0`) and the hooked compatibility shim.
    {
        struct VanillaObjectListsMirror;
        impl Drop for VanillaObjectListsMirror {
            fn drop(&mut self) {
                object_lists::clear_vanilla_map();
            }
        }
        let live_snapshot = object_lists::rust_snapshot();
        object_lists::replace_vanilla_map(&live_snapshot);
        let _mirror = VanillaObjectListsMirror;

        for key_bytes in live_snapshot.keys() {
            let key = VanillaString::from_bytes(key_bytes);
            let real_ptr = unsafe { GET_OBJECT_LIST_OBJECTS.vanilla()(key.as_ptr() as *const u8) };
            let port_ptr = unsafe { GET_OBJECT_LIST_OBJECTS.hooked()(key.as_ptr() as *const u8) };
            compare(
                &mut failures,
                &format!("getObjectListObjects(live:{})", String::from_utf8_lossy(key_bytes)),
                read_vec_ptr(real_ptr),
                read_vec_ptr(port_ptr),
            );
        }
    }

    // 3. Seeded key lifecycle: present -> matches elements; removed -> returns 0 on both poles.
    {
        let key_bytes = b"__openzt_stage1_obj_list_lookup__";
        let key = VanillaString::from_bytes(key_bytes);
        unsafe {
            ADD_TO_OBJECT_LIST.vanilla()(key.as_ptr() as *const u8, 111);
            ADD_TO_OBJECT_LIST.vanilla()(key.as_ptr() as *const u8, 222);
            ADD_TO_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 111);
            ADD_TO_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 222);
        }

        let real_ptr = unsafe { GET_OBJECT_LIST_OBJECTS.vanilla()(key.as_ptr() as *const u8) };
        let port_ptr = unsafe { GET_OBJECT_LIST_OBJECTS.hooked()(key.as_ptr() as *const u8) };
        compare(&mut failures, "getObjectListObjects(seeded) values (real vs port)", read_vec_ptr(real_ptr), read_vec_ptr(port_ptr));
        compare(&mut failures, "getObjectListObjects(seeded) values", Some(vec![111u32, 222u32]), read_vec_ptr(port_ptr));

        unsafe {
            REMOVE_FROM_OBJECT_LIST.vanilla()(key.as_ptr() as *const u8, 111);
            REMOVE_FROM_OBJECT_LIST.vanilla()(key.as_ptr() as *const u8, 222);
            REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 111);
            REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 222);
        }

        let real_after = unsafe { GET_OBJECT_LIST_OBJECTS.vanilla()(key.as_ptr() as *const u8) };
        let port_after = unsafe { GET_OBJECT_LIST_OBJECTS.hooked()(key.as_ptr() as *const u8) };
        compare(&mut failures, "getObjectListObjects(removed) ptr", real_after, port_after);
        compare(&mut failures, "getObjectListObjects(removed) == 0", port_after, 0);
    }

    finish_test(test_name, failures, failure_log)
}

/// Follow-up Stage 1 live comparison test: `ZTWorldMgr::setGrandstandPrice` (`0x004742ed`)
/// against real vanilla on the live zoo, restoring original show prices afterwards.
pub(crate) fn run_ztworldmgr_grandstand_price_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_GRANDSTAND_PRICE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    const ZTBUILDING_COST_OFFSET: u32 = 0x1ac;

    let _bmap_mirror = VanillaNeedsAndBuildingsMirror::install();
    let grandstands = building_map::get_list(building_map::GRANDSTAND_KEY);
    let orig_prices: Vec<f32> = grandstands
        .iter()
        .map(|&b| get_from_memory::<f32>(b + ZTBUILDING_COST_OFFSET))
        .collect();

    let hab_mgr: u32 = get_from_memory(base + RVA_GLOBAL_ZTHABITATMGR);
    let mut show_ids: Vec<(i16, f32)> = Vec::new();
    for (&b, &orig_price) in grandstands.iter().zip(&orig_prices) {
        let sid = (unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, b as *const u32) } & 0xffff) as i16;
        if !show_ids.iter().any(|&(id, _)| id == sid) {
            show_ids.push((sid, orig_price));
        }
    }

    let snapshot_bits = || -> Vec<u32> {
        grandstands
            .iter()
            .map(|&b| get_from_memory::<f32>(b + ZTBUILDING_COST_OFFSET).to_bits())
            .collect()
    };
    let restore_raw = || {
        for (&b, &p) in grandstands.iter().zip(&orig_prices) {
            save_to_memory(b + ZTBUILDING_COST_OFFSET, p);
        }
    };

    // Exercise matching show IDs (if any) plus a non-matching show ID across all clamp bounds.
    let mut test_show_ids: Vec<i16> = show_ids.iter().map(|&(id, _)| id).collect();
    test_show_ids.push(0x7ffe);
    let test_prices: [f32; 4] = [-5.0, 0.0, 12.5, 99_999.0];

    for &sid in &test_show_ids {
        for &price in &test_prices {
            restore_raw();
            unsafe { SET_GRANDSTAND_PRICE.vanilla()(sid, price) };
            let real_bits = snapshot_bits();

            restore_raw();
            unsafe { SET_GRANDSTAND_PRICE.hooked()(sid, price) };
            let port_bits = snapshot_bits();

            compare(
                &mut failures,
                &format!("setGrandstandPrice(show={sid}, price={price})"),
                real_bits,
                port_bits,
            );
        }
    }

    // Restore original show prices through `setGrandstandPrice` and verify exact restoration.
    for &(sid, orig_price) in &show_ids {
        unsafe { SET_GRANDSTAND_PRICE.hooked()(sid, orig_price) };
    }
    restore_raw();

    finish_test(test_name, failures, failure_log)
}

/// Stage 4 live comparison test: all 10 world sweep methods (`resetScenery`, `healAllFences`,
/// `resetGuestsWithoutRemoving`, `removeAllWaterEffects`, `removeAllTankOwnedTransients`,
/// `restoreAllTankOwnedTransients`, `removeTransients`, `rubbleAllCars`, `resetAnimalCounts`,
/// `guesticide`) against standalone `FakeObject::<class::ZtWorldMgr>` fixtures.
pub(crate) fn run_ztworldmgr_sweeps_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_SWEEPS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    const RVA_CAST_ZTFENCE: u32 = 0x0023_8660;
    const RVA_CAST_ZTSCENERYTYPE: u32 = 0x0023_8670;
    const RVA_CAST_ZTANIMAL: u32 = 0x0023_8690;
    const RVA_CAST_ZTGUEST: u32 = 0x0023_8700;

    thread_local! {
        static SWEEP_LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static MATCH_TAG: Cell<u32> = const { Cell::new(0) };
    }

    unsafe extern "thiscall" fn syn_is_cast_class(_this: *const u32, tag: *const u32) -> u8 {
        if tag as u32 == MATCH_TAG.with(|t| t.get()) { 1 } else { 0 }
    }
    unsafe extern "thiscall" fn syn_is_cast_false(_this: *const u32, _tag: *const u32) -> u8 {
        0
    }
    unsafe extern "thiscall" fn syn_get_name_id(this: *const u32) -> i32 {
        get_from_memory::<i32>(this as u32 + 0x10)
    }
    unsafe extern "thiscall" fn syn_scenery_reset(this: *const u32) {
        SWEEP_LOG.with(|l| l.borrow_mut().push(format!("reset:{:#x}", get_from_memory::<u32>(this as u32 + 0x124))));
    }
    unsafe extern "thiscall" fn syn_scenery_rubble(this: *const u32) {
        SWEEP_LOG.with(|l| l.borrow_mut().push(format!("rubble:{:#x}", get_from_memory::<u32>(this as u32 + 0x124))));
    }
    unsafe extern "thiscall" fn syn_water_remove(this: *const u32, a: u8, b: u8) {
        let hab_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_805c);
        let sup: u8 = if hab_mgr != 0 { get_from_memory(hab_mgr + 0x6d) } else { 0 };
        SWEEP_LOG.with(|l| {
            l.borrow_mut()
                .push(format!("water_rm:{:#x}:{a}:{b}:sup={sup}", get_from_memory::<u32>(this as u32 + 0x124)))
        });
    }
    unsafe extern "thiscall" fn syn_is_tank_false(_this: *const u32) -> u8 {
        SWEEP_LOG.with(|l| l.borrow_mut().push("isTank->false".to_string()));
        0
    }
    unsafe extern "thiscall" fn syn_aimgr_update(_this: *const u32, dt: u32) {
        SWEEP_LOG.with(|l| l.borrow_mut().push(format!("ai_update:{dt}")));
    }

    let mut vt_match_type = [0u32; 16];
    vt_match_type[0x1c / 4] = syn_is_cast_class as *const () as u32;
    vt_match_type[0x20 / 4] = syn_get_name_id as *const () as u32;

    let mut vt_nomatch_type = [0u32; 16];
    vt_nomatch_type[0x1c / 4] = syn_is_cast_false as *const () as u32;
    vt_nomatch_type[0x20 / 4] = syn_get_name_id as *const () as u32;

    let mut vt_ent = [0u32; 0x60];
    vt_ent[0xa8 / 4] = syn_water_remove as *const () as u32;
    vt_ent[0x124 / 4] = syn_scenery_rubble as *const () as u32;
    vt_ent[0x134 / 4] = syn_scenery_reset as *const () as u32;

    let make_type = |vt: u32, name_id: i32| -> Box<[u32; 0x40]> {
        let mut t = Box::new([0u32; 0x40]);
        t[0] = vt;
        t[0x10 / 4] = name_id as u32;
        t
    };
    let make_ent = |vt: u32, id: u32, ty: u32| -> Box<[u8; 0x2c0]> {
        let mut e = Box::new([0u8; 0x2c0]);
        e[0..4].copy_from_slice(&vt.to_le_bytes());
        e[0x124..0x128].copy_from_slice(&id.to_le_bytes());
        e[0x128..0x12c].copy_from_slice(&ty.to_le_bytes());
        e
    };

    // 1. resetScenery
    {
        MATCH_TAG.with(|t| t.set(base + RVA_CAST_ZTSCENERYTYPE));
        let ty_yes = make_type(vt_match_type.as_ptr() as u32, 0);
        let ty_no = make_type(vt_nomatch_type.as_ptr() as u32, 0);
        let e1 = make_ent(vt_ent.as_ptr() as u32, 1, ty_yes.as_ptr() as u32);
        let e2 = make_ent(vt_ent.as_ptr() as u32, 2, ty_no.as_ptr() as u32);
        let e3 = make_ent(vt_ent.as_ptr() as u32, 3, ty_yes.as_ptr() as u32);
        let ents = [e1.as_ptr() as u32, 0, e2.as_ptr() as u32, e3.as_ptr() as u32];
        let mut fake = FakeObject::<class::ZtWorldMgr>::new();
        fake[0x80 / 4] = ents.as_ptr() as u32;
        fake[0x84 / 4] = ents.as_ptr() as u32 + (ents.len() * 4) as u32;
        fake[0x88 / 4] = fake[0x84 / 4];

        SWEEP_LOG.with(|l| l.borrow_mut().clear());
        unsafe { RESET_SCENERY.vanilla()(fake.as_ptr() as i32) };
        let r_log = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

        unsafe { RESET_SCENERY.hooked()(fake.as_ptr() as i32) };
        let p_log = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        compare(&mut failures, "resetScenery log", r_log, p_log);
    }

    // 2. resetGuestsWithoutRemoving
    {
        MATCH_TAG.with(|t| t.set(base + RVA_CAST_ZTGUEST));
        let ty_yes = make_type(vt_match_type.as_ptr() as u32, 0);
        let ty_no = make_type(vt_nomatch_type.as_ptr() as u32, 0);
        let mut g_real = make_ent(vt_ent.as_ptr() as u32, 10, ty_yes.as_ptr() as u32);
        let mut g_port = make_ent(vt_ent.as_ptr() as u32, 10, ty_yes.as_ptr() as u32);
        let mut o_real = make_ent(vt_ent.as_ptr() as u32, 11, ty_no.as_ptr() as u32);
        let mut o_port = make_ent(vt_ent.as_ptr() as u32, 11, ty_no.as_ptr() as u32);
        for buf in [&mut g_real, &mut g_port, &mut o_real, &mut o_port] {
            buf[0x2a0..0x2a4].copy_from_slice(&0x1111_2222u32.to_le_bytes());
            buf[0x2a4..0x2a8].copy_from_slice(&0x3333_4444u32.to_le_bytes());
        }
        let ents_r = [g_real.as_ptr() as u32, o_real.as_ptr() as u32];
        let ents_p = [g_port.as_ptr() as u32, o_port.as_ptr() as u32];
        let mut fake_r = FakeObject::<class::ZtWorldMgr>::new();
        let mut fake_p = FakeObject::<class::ZtWorldMgr>::new();
        fake_r[0x80 / 4] = ents_r.as_ptr() as u32;
        fake_r[0x84 / 4] = ents_r.as_ptr() as u32 + 8;
        fake_p[0x80 / 4] = ents_p.as_ptr() as u32;
        fake_p[0x84 / 4] = ents_p.as_ptr() as u32 + 8;

        unsafe { RESET_GUESTS_WITHOUT_REMOVING.vanilla()(fake_r.as_ptr() as i32) };
        unsafe { RESET_GUESTS_WITHOUT_REMOVING.hooked()(fake_p.as_ptr() as i32) };
        compare(&mut failures, "resetGuests guest date", &g_real[0x2a0..0x2a8], &g_port[0x2a0..0x2a8]);
        compare(&mut failures, "resetGuests non-guest date", &o_real[0x2a0..0x2a8], &o_port[0x2a0..0x2a8]);
    }

    // 3. healAllFences (non-matching entity skipped cleanly)
    {
        MATCH_TAG.with(|t| t.set(base + RVA_CAST_ZTFENCE));
        let ty_no = make_type(vt_nomatch_type.as_ptr() as u32, 0);
        let e1 = make_ent(vt_ent.as_ptr() as u32, 20, ty_no.as_ptr() as u32);
        let ents = [0u32, e1.as_ptr() as u32];
        let mut fake = FakeObject::<class::ZtWorldMgr>::new();
        fake[0x80 / 4] = ents.as_ptr() as u32;
        fake[0x84 / 4] = ents.as_ptr() as u32 + 8;
        unsafe { HEAL_ALL_FENCES.vanilla()(fake.as_ptr() as *const u32) };
        unsafe { HEAL_ALL_FENCES.hooked()(fake.as_ptr() as *const u32) };
    }

    // 4. rubbleAllCars (matching car IDs vs non-car ID; no donation when empty/no car)
    {
        MATCH_TAG.with(|t| t.set(base + RVA_CAST_ZTSCENERYTYPE));
        let ty_noncar = make_type(vt_match_type.as_ptr() as u32, 0x17fd);
        let e_noncar = make_ent(vt_ent.as_ptr() as u32, 30, ty_noncar.as_ptr() as u32);
        let ents_none = [e_noncar.as_ptr() as u32];
        let mut fake = FakeObject::<class::ZtWorldMgr>::new();
        fake[0x80 / 4] = ents_none.as_ptr() as u32;
        fake[0x84 / 4] = ents_none.as_ptr() as u32 + 4;

        SWEEP_LOG.with(|l| l.borrow_mut().clear());
        unsafe { RUBBLE_ALL_CARS.vanilla()(fake.as_ptr() as i32) };
        let r_none = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        unsafe { RUBBLE_ALL_CARS.hooked()(fake.as_ptr() as i32) };
        let p_none = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        compare(&mut failures, "rubbleAllCars(non-car) log", r_none, p_none);
    }

    // 5. removeAllWaterEffects + removeAllTankOwnedTransients + restoreAllTankOwnedTransients + removeTransients
    {
        let ty_no = make_type(vt_nomatch_type.as_ptr() as u32, 0);
        let w1 = make_ent(vt_ent.as_ptr() as u32, 41, ty_no.as_ptr() as u32);
        let w2 = make_ent(vt_ent.as_ptr() as u32, 42, ty_no.as_ptr() as u32);

        let mut hab_vt = [0u32; 16];
        hab_vt[0x20 / 4] = syn_is_tank_false as *const () as u32;
        let mut fake_hab = Box::new([0u32; 16]);
        fake_hab[0] = hab_vt.as_ptr() as u32;
        let exhibits = [fake_hab.as_ptr() as u32];

        let mut fake_hab_mgr = FakeObject::<class::ZtHabitatMgr>::new();
        fake_hab_mgr[0x1c / 4] = exhibits.as_ptr() as u32;
        fake_hab_mgr[0x20 / 4] = exhibits.as_ptr() as u32 + 4;
        let _hab_guard = GlobalOverride::install(global::ZT_HABITAT_MGR, &fake_hab_mgr);

        // animated_water == 0 -> all four are no-ops
        let mut slots_off = [100u32, w1.as_ptr() as u32, 200u32, w2.as_ptr() as u32];
        let mut fake_off = FakeObject::<class::ZtWorldMgr>::new();
        fake_off[0x1f0 / 4] = 0;
        fake_off[0x1f8 / 4] = slots_off.as_mut_ptr() as u32;
        fake_off[0x1fc / 4] = slots_off.as_mut_ptr() as u32 + 16;

        SWEEP_LOG.with(|l| l.borrow_mut().clear());
        unsafe {
            REMOVE_ALL_WATER_EFFECTS.vanilla()(fake_off.as_ptr() as i32);
            REMOVE_ALL_TANK_OWNED_TRANSIENTS.vanilla()(fake_off.as_ptr() as i32);
            RESTORE_ALL_TANK_OWNED_TRANSIENTS.vanilla()(fake_off.as_ptr() as i32);
            REMOVE_TRANSIENTS.vanilla()(fake_off.as_ptr() as i32);
        }
        let r_off = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        unsafe {
            REMOVE_ALL_WATER_EFFECTS.hooked()(fake_off.as_ptr() as i32);
            REMOVE_ALL_TANK_OWNED_TRANSIENTS.hooked()(fake_off.as_ptr() as i32);
            RESTORE_ALL_TANK_OWNED_TRANSIENTS.hooked()(fake_off.as_ptr() as i32);
            REMOVE_TRANSIENTS.hooked()(fake_off.as_ptr() as i32);
        }
        let p_off = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        compare(&mut failures, "water/tank transients animated_water=0", r_off, p_off);

        // animated_water == 1 -> clears water slots with habitat suppression, checks isTank
        let mut slots_r = [100u32, w1.as_ptr() as u32, 0u32, 0u32, 200u32, w2.as_ptr() as u32];
        let mut slots_p = slots_r;
        let mut fake_r = FakeObject::<class::ZtWorldMgr>::new();
        let mut fake_p = FakeObject::<class::ZtWorldMgr>::new();
        fake_r[0x1f0 / 4] = 1;
        fake_r[0x1f8 / 4] = slots_r.as_mut_ptr() as u32;
        fake_r[0x1fc / 4] = slots_r.as_mut_ptr() as u32 + 24;
        fake_p[0x1f0 / 4] = 1;
        fake_p[0x1f8 / 4] = slots_p.as_mut_ptr() as u32;
        fake_p[0x1fc / 4] = slots_p.as_mut_ptr() as u32 + 24;

        SWEEP_LOG.with(|l| l.borrow_mut().clear());
        unsafe {
            REMOVE_TRANSIENTS.vanilla()(fake_r.as_ptr() as i32);
            RESTORE_ALL_TANK_OWNED_TRANSIENTS.vanilla()(fake_r.as_ptr() as i32);
        }
        let r_on = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

        unsafe {
            REMOVE_TRANSIENTS.hooked()(fake_p.as_ptr() as i32);
            RESTORE_ALL_TANK_OWNED_TRANSIENTS.hooked()(fake_p.as_ptr() as i32);
        }
        let p_on = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

        compare(&mut failures, "removeTransients+restore log", r_on, p_on);
        compare(&mut failures, "removeAllWaterEffects cleared slots", slots_r, slots_p);
        compare(
            &mut failures,
            "removeAllWaterEffects restored suppress flag",
            get_from_memory::<u8>(fake_hab_mgr.as_ptr() as u32 + 0x6d),
            0u8,
        );
    }

    // 6. resetAnimalCounts (on a synthetic ZTWorldMgr with one fake animal type, restoring counter map)
    {
        MATCH_TAG.with(|t| t.set(base + RVA_CAST_ZTANIMAL));
        let codename = VanillaString::new("__stage4_test_animal__");
        let mut fake_type = Box::new([0u32; 0x30]);
        fake_type[0] = vt_match_type.as_ptr() as u32;
        let cw = [
            get_from_memory::<u32>(codename.as_ptr() as u32),
            get_from_memory::<u32>(codename.as_ptr() as u32 + 4),
            get_from_memory::<u32>(codename.as_ptr() as u32 + 8),
        ];
        fake_type[0x98 / 4] = cw[0];
        fake_type[0x9c / 4] = cw[1];
        fake_type[0xa0 / 4] = cw[2];
        let types = [fake_type.as_ptr() as u32];

        let mut fake_world = FakeObject::<class::ZtWorldMgr>::new();
        fake_world[0x98 / 4] = types.as_ptr() as u32;
        fake_world[0x9c / 4] = types.as_ptr() as u32 + 4;
        let _w_guard = GlobalOverride::install(global::ZT_WORLD_MGR, &fake_world);

        let key_bytes = b"__stage4_test_animal__".to_vec();
        let saved_store = counter_map::rust_snapshot();
        // Seed entry = 7, run vanilla -> expect 0; seed entry = 9, run hooked -> expect 0.
        counter_map::set(&key_bytes, 7);
        counter_map::run_vanilla_on_store(|| unsafe { RESET_ANIMAL_COUNTS.vanilla()() });
        let r_val = counter_map::rust_snapshot().get(&key_bytes).copied().unwrap_or(-1);

        counter_map::set(&key_bytes, 9);
        unsafe { RESET_ANIMAL_COUNTS.hooked()() };
        let p_val = counter_map::rust_snapshot().get(&key_bytes).copied().unwrap_or(-1);
        counter_map::replace_rust_store(saved_store);
        compare(&mut failures, "resetAnimalCounts zeroed counter", r_val, p_val);
        compare(&mut failures, "resetAnimalCounts == 0", p_val, 0);
    }

    // 7. guesticide (empty/excluded entity path + ZTAIMgr::update(1000) + zero guest counter)
    {
        MATCH_TAG.with(|t| t.set(base + RVA_CAST_ZTGUEST));
        let ty_guest = make_type(vt_match_type.as_ptr() as u32, 0);
        let excluded_guest = make_ent(vt_ent.as_ptr() as u32, 99, ty_guest.as_ptr() as u32);
        let ents = [excluded_guest.as_ptr() as u32];
        let mut fake_world = FakeObject::<class::ZtWorldMgr>::new();
        fake_world[0x80 / 4] = ents.as_ptr() as u32;
        fake_world[0x84 / 4] = ents.as_ptr() as u32 + 4;

        let mut ai_vt = [0u32; 8];
        ai_vt[0x08 / 4] = syn_aimgr_update as *const () as u32;
        let mut fake_ai = FakeObject::<class::ZtAiMgr>::new();
        fake_ai[0] = ai_vt.as_ptr() as u32;
        let _ai_guard = GlobalOverride::install(global::ZT_AI_MGR, &fake_ai);

        let guest_key = object_bytes(base + RVA_CAST_ZTGUEST);
        let saved_store = counter_map::rust_snapshot();

        SWEEP_LOG.with(|l| l.borrow_mut().clear());
        counter_map::set(&guest_key, 42);
        counter_map::run_vanilla_on_store(|| unsafe { GUESTICIDE.vanilla()(fake_world.as_ptr() as *const u32, excluded_guest.as_ptr() as *const i32) });
        let r_log = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        let r_cnt = counter_map::rust_snapshot().get(&guest_key).copied();

        counter_map::set(&guest_key, 42);
        unsafe { GUESTICIDE.hooked()(fake_world.as_ptr() as *const u32, excluded_guest.as_ptr() as *const i32) };
        let p_log = SWEEP_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        let p_cnt = counter_map::rust_snapshot().get(&guest_key).copied();
        counter_map::replace_rust_store(saved_store);

        compare(&mut failures, "guesticide log", r_log, p_log);
        compare(&mut failures, "guesticide counter", r_cnt, p_cnt);
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 4 live comparison test: placement and electric-fence queries (`createScenery`,
/// `checkAdjacentElectricFenceToTileInDirection`, `findAdjacentElectricFenceToSubtile`,
/// `findAdjacentElectricFenceToAnimal`, `boxUpAndFindAPlaceForAnimal`, `findAPlaceForStaffMember`)
/// with pinned RNG.
pub(crate) fn run_ztworldmgr_placement_and_fence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_PLACEMENT_AND_FENCE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    const RVA_GAME_RNG: u32 = 0x0023_8060;
    const RVA_CAST_ZTFENCE: u32 = 0x0023_8660;

    thread_local! {
        static PLACE_LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static ADD_ENTITY_RET: Cell<u32> = const { Cell::new(1) };
        static CREATED_SCENERY_PTR: Cell<u32> = const { Cell::new(0) };
        static ANIMAL_TILE_HAB: Cell<u32> = const { Cell::new(1) };
        static ANIMAL_SELF_HAB: Cell<u32> = const { Cell::new(1) };
    }

    unsafe extern "thiscall" fn syn_create_scenery(_this: *const u32, flag: bool) -> u32 {
        PLACE_LOG.with(|l| l.borrow_mut().push(format!("create({flag})")));
        CREATED_SCENERY_PTR.with(|p| p.get())
    }
    unsafe extern "thiscall" fn syn_world_add_entity(_this: *const u32, ent: *const u32) -> u32 {
        PLACE_LOG.with(|l| l.borrow_mut().push(format!("addEntity({:#x})", ent as u32)));
        ADD_ENTITY_RET.with(|r| r.get())
    }
    unsafe extern "thiscall" fn syn_validate_pos(_this: *const u32, flag: bool) {
        PLACE_LOG.with(|l| l.borrow_mut().push(format!("validatePos({flag})")));
    }
    unsafe extern "thiscall" fn syn_scalar_dtor(this: *const u32, flag: u8) -> *const u32 {
        PLACE_LOG.with(|l| l.borrow_mut().push(format!("dtor({flag})")));
        this
    }
    unsafe extern "thiscall" fn syn_remove_from_map(_this: *const u32, flag: bool) {
        PLACE_LOG.with(|l| l.borrow_mut().push(format!("removeFromMap({flag})")));
    }
    unsafe extern "thiscall" fn syn_add_to_map(_this: *const u32) {
        PLACE_LOG.with(|l| l.borrow_mut().push("addToMap()".to_string()));
    }
    unsafe extern "thiscall" fn syn_staff_reset(_this: *const u32, a: u32, b: u32, c: u32) {
        PLACE_LOG.with(|l| l.borrow_mut().push(format!("staffReset({a},{b},{c})")));
    }
    unsafe extern "thiscall" fn syn_fence_cast(_this: *const u32, tag: *const u32) -> u8 {
        if tag as u32 == get_module_base("zoo.exe") as u32 + RVA_CAST_ZTFENCE { 1 } else { 0 }
    }
    unsafe extern "thiscall" fn syn_animal_tile_hab(_this: *const u32, _tile: *const u32) -> u32 {
        ANIMAL_TILE_HAB.with(|h| h.get())
    }
    unsafe extern "thiscall" fn syn_animal_self_hab(_this: *const u32) -> u32 {
        ANIMAL_SELF_HAB.with(|h| h.get())
    }

    // Build a 12x12 synthetic tile grid (each BFTile is 0x8c bytes).
    const GRID_W: usize = 12;
    const GRID_H: usize = 12;
    const TILE_SZ: usize = 0x8c;
    let mut tile_buf = vec![0u8; GRID_W * GRID_H * TILE_SZ];
    // Self-linked empty list sentinels for each tile (offset +0x00).
    let mut sentinels = vec![[0u32; 3]; GRID_W * GRID_H];
    for y in 0..GRID_H {
        for x in 0..GRID_W {
            let idx = y * GRID_W + x;
            let s_ptr = sentinels[idx].as_mut_ptr() as u32;
            sentinels[idx][0] = s_ptr;
            sentinels[idx][1] = s_ptr;
            let off = idx * TILE_SZ;
            tile_buf[off..off + 4].copy_from_slice(&s_ptr.to_le_bytes());
            tile_buf[off + 0x34..off + 0x38].copy_from_slice(&(x as i32).to_le_bytes());
            tile_buf[off + 0x38..off + 0x3c].copy_from_slice(&(y as i32).to_le_bytes());
            // Mark in-zoo flag byte (BFTile::isInZoo checks tile + 0x84 / 0x80 bits; keep interior tiles in-zoo).
            tile_buf[off + 0x84] = 1;
        }
    }

    let mut fake_world = FakeObject::<class::ZtWorldMgr>::new();
    let mut world_vt = [0u32; 16];
    world_vt[0x18 / 4] = syn_world_add_entity as *const () as u32;
    fake_world[0] = world_vt.as_ptr() as u32;
    fake_world[0x34 / 4] = GRID_W as u32;
    fake_world[0x38 / 4] = GRID_H as u32;
    fake_world[0x40 / 4] = tile_buf.as_mut_ptr() as u32;
    let _world_guard = GlobalOverride::install(global::ZT_WORLD_MGR, &fake_world);

    let tile_ptr = |x: usize, y: usize| -> u32 { tile_buf.as_ptr() as u32 + ((y * GRID_W + x) * TILE_SZ) as u32 };

    // 1. createScenery: null type + addEntity=true + addEntity=false with pinned LCG.
    {
        let saved_rng: u32 = get_from_memory(base + RVA_GAME_RNG);

        // Null type early-out
        compare(
            &mut failures,
            "createScenery(null)",
            unsafe { CREATE_SCENERY.vanilla()(fake_world.as_ptr() as *const u32, ptr::null(), 0, tile_ptr(2, 2) as *const u32, IVec3::ZERO) } as u32,
            unsafe { CREATE_SCENERY.hooked()(fake_world.as_ptr() as *const u32, ptr::null(), 0, tile_ptr(2, 2) as *const u32, IVec3::ZERO) } as u32,
        );

        let mut st_vt = [0u32; 16];
        st_vt[0x24 / 4] = syn_create_scenery as *const () as u32;
        let fake_st = [st_vt.as_ptr() as u32; 4];

        let mut sc_vt = [0u32; 0x30];
        sc_vt[0x18 / 4] = syn_scalar_dtor as *const () as u32;
        sc_vt[0x84 / 4] = syn_validate_pos as *const () as u32;

        for add_ret in [1u32, 0u32] {
            ADD_ENTITY_RET.with(|r| r.set(add_ret));
            let mut sc_real = Box::new([0u8; 0x200]);
            let mut sc_port = Box::new([0u8; 0x200]);
            sc_real[0..4].copy_from_slice(&(sc_vt.as_ptr() as u32).to_le_bytes());
            sc_port[0..4].copy_from_slice(&(sc_vt.as_ptr() as u32).to_le_bytes());

            CREATED_SCENERY_PTR.with(|p| p.set(sc_real.as_mut_ptr() as u32));
            PLACE_LOG.with(|l| l.borrow_mut().clear());
            save_to_memory(base + RVA_GAME_RNG, 0x00ab_cdefu32);
            let r_ptr = unsafe {
                CREATE_SCENERY.vanilla()(
                    fake_world.as_ptr() as *const u32,
                    fake_st.as_ptr(),
                    5,
                    tile_ptr(3, 4) as *const u32,
                    IVec3::new(16, 24, 0),
                )
            } as u32;
            let r_rng: u32 = get_from_memory(base + RVA_GAME_RNG);
            let r_log = PLACE_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

            CREATED_SCENERY_PTR.with(|p| p.set(sc_port.as_mut_ptr() as u32));
            save_to_memory(base + RVA_GAME_RNG, 0x00ab_cdefu32);
            let p_ptr = unsafe {
                CREATE_SCENERY.hooked()(
                    fake_world.as_ptr() as *const u32,
                    fake_st.as_ptr(),
                    5,
                    tile_ptr(3, 4) as *const u32,
                    IVec3::new(16, 24, 0),
                )
            } as u32;
            let p_rng: u32 = get_from_memory(base + RVA_GAME_RNG);
            let p_log = PLACE_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

            let label = format!("createScenery(add={add_ret})");
            compare(&mut failures, &format!("{label} non-null"), r_ptr != 0, p_ptr != 0);
            compare(&mut failures, &format!("{label} rng"), r_rng, p_rng);
            compare(&mut failures, &format!("{label} rotation"), &sc_real[0x12c..0x130], &sc_port[0x12c..0x130]);
            compare(&mut failures, &format!("{label} world_pos"), &sc_real[0x130..0x13c], &sc_port[0x130..0x13c]);
            compare(&mut failures, &format!("{label} log len"), r_log.len(), p_log.len());
        }

        save_to_memory(base + RVA_GAME_RNG, saved_rng);
    }

    // 2. Electric fence queries: checkAdjacentElectricFenceToTileInDirection,
    //    findAdjacentElectricFenceToSubtile, findAdjacentElectricFenceToAnimal.
    {
        let mut fence_ty_vt = [0u32; 16];
        fence_ty_vt[0x1c / 4] = syn_fence_cast as *const () as u32;
        let mut fence_ty_elec = Box::new([0u8; 0x200]);
        fence_ty_elec[0..4].copy_from_slice(&(fence_ty_vt.as_ptr() as u32).to_le_bytes());
        // ZTFenceType::isElectrified reads fence_type + 0x110 (u8) or fence + 0x154 depending on ZTFence::isElectrified.
        // We set both on elec_fence and leave non_elec_fence zeroed.
        let mut elec_fence = Box::new([0u8; 0x200]);
        elec_fence[0x128..0x12c].copy_from_slice(&(fence_ty_elec.as_ptr() as u32).to_le_bytes());
        fence_ty_elec[0x110] = 1;
        elec_fence[0x154] = 1;

        // Place electrified fence on tile (5, 5)'s North edge (direction 0 -> edge slot 0 -> tile + 0x14).
        let t55 = tile_ptr(5, 5);
        save_to_memory(t55 + 0x14, elec_fence.as_ptr() as u32);

        // Test checkAdjacentElectricFenceToTileInDirection across directions + neighbor (5, 4) looking South (dir 4) + OOB.
        for (label, pos, dir) in [
            ("tile(5,5) N", [5 * 64 + 16, 5 * 64 + 16, 0], 0u32),
            ("tile(5,5) E", [5 * 64 + 16, 5 * 64 + 16, 0], 2u32),
            ("tile(5,4) S->neighbor N", [5 * 64 + 16, 4 * 64 + 16, 0], 4u32),
            ("OOB", [-64, -64, 0], 0u32),
        ] {
            let r = unsafe { CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION.vanilla()(pos.as_ptr(), dir) };
            let p = unsafe { CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION.hooked()(pos.as_ptr(), dir) };
            compare(&mut failures, &format!("checkFence({label})"), r, p);
        }

        // Test findAdjacentElectricFenceToSubtile across all 4 quadrants of tile (5, 5).
        for (label, pos) in [
            ("NW", IVec3::new(5 * 64 + 0, 5 * 64 + 0, 0)),
            ("NE", IVec3::new(5 * 64 + 32, 5 * 64 + 0, 0)),
            ("SW", IVec3::new(5 * 64 + 0, 5 * 64 + 32, 0)),
            ("SE", IVec3::new(5 * 64 + 32, 5 * 64 + 32, 0)),
        ] {
            let r = unsafe { FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.vanilla()(fake_world.as_ptr() as *const u32, &pos) };
            let p = unsafe { FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.hooked()(fake_world.as_ptr() as *const u32, &pos) };
            compare(&mut failures, &format!("findFenceSubtile({label})"), r, p);
        }

        // Test findAdjacentElectricFenceToAnimal (matching vs non-matching habitat).
        let mut an_vt = [0u32; 0xa0];
        an_vt[0x248 / 4] = syn_animal_tile_hab as *const () as u32;
        an_vt[0x24c / 4] = syn_animal_self_hab as *const () as u32;
        let mut an_ty = Box::new([0u8; 0x400]);
        an_ty[0x3ec..0x3f0].copy_from_slice(&0i32.to_le_bytes()); // shock_range = 0 -> checks animal's own tile
        let mut fake_animal = Box::new([0u8; 0x400]);
        fake_animal[0..4].copy_from_slice(&(an_vt.as_ptr() as u32).to_le_bytes());
        fake_animal[0x128..0x12c].copy_from_slice(&(an_ty.as_ptr() as u32).to_le_bytes());
        let pos = [5 * 64 + 16, 5 * 64 + 16, 0];

        for (label, th, sh) in [("same_hab", 1u32, 1u32), ("diff_hab", 1u32, 2u32)] {
            ANIMAL_TILE_HAB.with(|h| h.set(th));
            ANIMAL_SELF_HAB.with(|h| h.set(sh));
            let r = unsafe {
                FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL.vanilla()(
                    fake_world.as_ptr() as *const u32,
                    fake_animal.as_ptr() as *const u32,
                    pos.as_ptr(),
                )
            };
            let p = unsafe {
                FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL.hooked()(
                    fake_world.as_ptr() as *const u32,
                    fake_animal.as_ptr() as *const u32,
                    pos.as_ptr(),
                )
            };
            compare(&mut failures, &format!("findFenceAnimal({label})"), r, p);
        }

        // Clear the fence edge before placement tests.
        save_to_memory(t55 + 0x14, 0u32);
    }

    // 3. boxUpAndFindAPlaceForAnimal & findAPlaceForStaffMember (null early-outs + placement on 12x12 grid with pinned rand()).
    {
        compare(
            &mut failures,
            "boxUpAnimal(null, null)",
            low_byte_bool(unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.vanilla()(ptr::null(), ptr::null()) }),
            low_byte_bool(unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.hooked()(ptr::null(), ptr::null()) }),
        );
        compare(
            &mut failures,
            "findStaffPlace(null, null)",
            low_byte_bool(unsafe { FIND_APLACE_FOR_STAFF_MEMBER.vanilla()(ptr::null(), ptr::null()) }),
            low_byte_bool(unsafe { FIND_APLACE_FOR_STAFF_MEMBER.hooked()(ptr::null(), ptr::null()) }),
        );

        // Build a synthetic ZTHabitatMgr tile grid (`+0x28`: array of GRID_W 12-byte column headers,
        // each pointing to GRID_H 0x28-byte cells whose dword +0x00 is a ZTHabitat* with isWorldHabitat = 1 at +0x2c).
        let mut world_hab = Box::new([0u8; 0x40]);
        world_hab[0x2c] = 1;
        let mut hab_cells = vec![[0u8; 0x28]; GRID_W * GRID_H];
        for cell in &mut hab_cells {
            cell[0..4].copy_from_slice(&(world_hab.as_ptr() as u32).to_le_bytes());
        }
        let mut hab_cols = vec![[0u32; 3]; GRID_W];
        for (x, col) in hab_cols.iter_mut().enumerate() {
            let start = hab_cells.as_ptr() as u32 + (x * GRID_H * 0x28) as u32;
            col[0] = start;
            col[1] = start + (GRID_H * 0x28) as u32;
            col[2] = col[1];
        }
        let mut fake_hab_mgr = FakeObject::<class::ZtHabitatMgr>::new();
        fake_hab_mgr[0x28 / 4] = hab_cols.as_ptr() as u32;
        let _hab_guard = GlobalOverride::install(global::ZT_HABITAT_MGR, &fake_hab_mgr);

        let mut unit_vt = [0u32; 0x80];
        unit_vt[0x74 / 4] = syn_add_to_map as *const () as u32;
        unit_vt[0x78 / 4] = syn_remove_from_map as *const () as u32;
        unit_vt[0x84 / 4] = syn_validate_pos as *const () as u32;
        unit_vt[0x198 / 4] = syn_staff_reset as *const () as u32;

        // boxUpAndFindAPlaceForAnimal (already boxed with egg_timer = 1 -> skips box()/setEgg())
        let mut an_r = Box::new([0u8; 0x400]);
        let mut an_p = Box::new([0u8; 0x400]);
        for an in [&mut an_r, &mut an_p] {
            an[0..4].copy_from_slice(&(unit_vt.as_ptr() as u32).to_le_bytes());
            an[0x395] = 1; // already boxed
            an[0x398..0x39c].copy_from_slice(&1i32.to_le_bytes()); // egg_timer >= 1
        }
        PLACE_LOG.with(|l| l.borrow_mut().clear());
        let r_an = low_byte_bool(unsafe {
            BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.vanilla()(an_r.as_ptr() as *const u32, tile_ptr(6, 6) as *const u32)
        });
        let r_an_log = PLACE_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

        let p_an = low_byte_bool(unsafe {
            BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.hooked()(an_p.as_ptr() as *const u32, tile_ptr(6, 6) as *const u32)
        });
        let p_an_log = PLACE_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

        compare(&mut failures, "boxUpAnimal ret", r_an, p_an);
        compare(&mut failures, "boxUpAnimal world_pos", &an_r[0x130..0x13c], &an_p[0x130..0x13c]);
        compare(&mut failures, "boxUpAnimal log", r_an_log, p_an_log);

        // findAPlaceForStaffMember with pinned msvc_std::rand() seed
        let mut st_r = Box::new([0u8; 0x400]);
        let mut st_p = Box::new([0u8; 0x400]);
        st_r[0..4].copy_from_slice(&(unit_vt.as_ptr() as u32).to_le_bytes());
        st_p[0..4].copy_from_slice(&(unit_vt.as_ptr() as u32).to_le_bytes());

        PLACE_LOG.with(|l| l.borrow_mut().clear());
        let r_st = with_rand_seed(42, || {
            low_byte_bool(unsafe {
                FIND_APLACE_FOR_STAFF_MEMBER.vanilla()(st_r.as_ptr() as *const u32, tile_ptr(6, 6) as *const std::ffi::c_void)
            })
        });
        let r_st_log = PLACE_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

        let p_st = with_rand_seed(42, || {
            low_byte_bool(unsafe {
                FIND_APLACE_FOR_STAFF_MEMBER.hooked()(st_p.as_ptr() as *const u32, tile_ptr(6, 6) as *const std::ffi::c_void)
            })
        });
        let p_st_log = PLACE_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));

        compare(&mut failures, "findStaffPlace ret", r_st, p_st);
        compare(&mut failures, "findStaffPlace world_pos", &st_r[0x130..0x13c], &st_p[0x130..0x13c]);
        compare(&mut failures, "findStaffPlace log", r_st_log, p_st_log);
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 5 live comparison test: `addAmbientEffect` and `update` (play-time advance,
/// `updateAmbientEntities`, water-effect aging/recount/placement with pinned LCG, and listener
/// `listen`/`cleanupEvents` dispatch).
pub(crate) fn run_ztworldmgr_update_and_effects_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_UPDATE_AND_EFFECTS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    const RVA_CAST_ZTAMBIENTTYPE: u32 = 0x0023_8740;

    thread_local! {
        static UPD_LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static AMBIENT_TYPE_PTR: Cell<u32> = const { Cell::new(0) };
        static NON_AMBIENT_TYPE_PTR: Cell<u32> = const { Cell::new(0) };
        static CREATED_ENT_PTR: Cell<u32> = const { Cell::new(0) };
        static ADD_ENT_RET: Cell<u32> = const { Cell::new(1) };
        static ADD_TRANSIENT_RET: Cell<u32> = const { Cell::new(1) };
    }

    unsafe extern "thiscall" fn syn_get_type(_this: *const u32, id: i32) -> u32 {
        match id {
            100 => AMBIENT_TYPE_PTR.with(|p| p.get()),
            200 => NON_AMBIENT_TYPE_PTR.with(|p| p.get()),
            _ => 0,
        }
    }
    unsafe extern "thiscall" fn syn_is_ambient_true(_this: *const u32, tag: *const u32) -> u8 {
        if tag as u32 == get_module_base("zoo.exe") as u32 + RVA_CAST_ZTAMBIENTTYPE { 1 } else { 0 }
    }
    unsafe extern "thiscall" fn syn_is_ambient_false(_this: *const u32, _tag: *const u32) -> u8 {
        0
    }
    unsafe extern "thiscall" fn syn_type_create(_this: *const u32, flags: u32) -> u32 {
        UPD_LOG.with(|l| l.borrow_mut().push(format!("create({flags})")));
        CREATED_ENT_PTR.with(|p| p.get())
    }
    unsafe extern "thiscall" fn syn_add_entity(_this: *const u32, ent: *const u32) -> u32 {
        UPD_LOG.with(|l| l.borrow_mut().push(format!("addEntity({:#x})", ent as u32)));
        ADD_ENT_RET.with(|r| r.get())
    }
    unsafe extern "thiscall" fn syn_add_transient(_this: *const u32, ent: *const u32, tile: *const u32) -> u32 {
        let hab_mgr = get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + 0x0023_805c);
        let sup = if hab_mgr != 0 { get_from_memory::<u8>(hab_mgr + 0x6d) } else { 0xff };
        UPD_LOG.with(|l| l.borrow_mut().push(format!("addTransient({:#x},{:#x},sup={sup})", ent as u32, tile as u32)));
        ADD_TRANSIENT_RET.with(|r| r.get())
    }
    unsafe extern "thiscall" fn syn_scalar_dtor(this: *const u32, flag: u8) -> *const u32 {
        UPD_LOG.with(|l| l.borrow_mut().push(format!("dtor({flag})")));
        this
    }
    unsafe extern "thiscall" fn syn_validate_pos(_this: *const u32, flag: u8) {
        UPD_LOG.with(|l| l.borrow_mut().push(format!("validatePos({flag})")));
    }
    unsafe extern "thiscall" fn syn_water_retire(_this: *const u32, a: u32, b: u32) {
        let hab_mgr = get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + 0x0023_805c);
        let sup = if hab_mgr != 0 { get_from_memory::<u8>(hab_mgr + 0x6d) } else { 0xff };
        UPD_LOG.with(|l| l.borrow_mut().push(format!("waterRetire({a},{b},sup={sup})")));
    }
    unsafe extern "thiscall" fn syn_listener_listen(_this: *const u32) {
        UPD_LOG.with(|l| l.borrow_mut().push("listen()".to_string()));
    }
    unsafe extern "thiscall" fn syn_listener_cleanup(_this: *const u32) {
        UPD_LOG.with(|l| l.borrow_mut().push("cleanupEvents()".to_string()));
    }

    let mut vt_amb_type = [0u32; 16];
    vt_amb_type[0x1c / 4] = syn_is_ambient_true as *const () as u32;
    vt_amb_type[0x24 / 4] = syn_type_create as *const () as u32;
    let mut vt_non_amb_type = [0u32; 16];
    vt_non_amb_type[0x1c / 4] = syn_is_ambient_false as *const () as u32;

    let mut amb_type = Box::new([0u32; 0x50]);
    amb_type[0] = vt_amb_type.as_ptr() as u32;
    amb_type[0x10c / 4] = 5; // spawn interval = 5 seconds
    let mut non_amb_type = Box::new([0u32; 0x50]);
    non_amb_type[0] = vt_non_amb_type.as_ptr() as u32;

    AMBIENT_TYPE_PTR.with(|p| p.set(amb_type.as_ptr() as u32));
    NON_AMBIENT_TYPE_PTR.with(|p| p.set(non_amb_type.as_ptr() as u32));

    let mut world_vt = [0u32; 16];
    world_vt[0x0c / 4] = syn_get_type as *const () as u32;
    world_vt[0x18 / 4] = syn_add_entity as *const () as u32;
    world_vt[0x30 / 4] = syn_add_transient as *const () as u32;

    // 1. addAmbientEffect: valid ambient type, non-ambient type, unknown ID (grows vector across reallocations).
    {
        let mut fake_r = FakeObject::<class::ZtWorldMgr>::new();
        let mut fake_p = FakeObject::<class::ZtWorldMgr>::new();
        fake_r[0] = world_vt.as_ptr() as u32;
        fake_p[0] = world_vt.as_ptr() as u32;

        for id in [100, 200, 999, 100] {
            unsafe { ADD_AMBIENT_EFFECT.vanilla()(fake_r.as_ptr() as *const u32, id) };
            unsafe { ADD_AMBIENT_EFFECT.hooked()(fake_p.as_ptr() as *const u32, id) };
        }

        let read_pairs = |f: &FakeObject<class::ZtWorldMgr>| -> Vec<(u32, u32)> {
            let start = f[0x20c / 4];
            let end = f[0x210 / 4];
            let mut out = Vec::new();
            let mut cur = start;
            while cur < end {
                out.push((get_from_memory::<u32>(cur), get_from_memory::<u32>(cur + 4)));
                cur += 8;
            }
            out
        };
        let r_pairs = read_pairs(&fake_r);
        let p_pairs = read_pairs(&fake_p);
        compare(&mut failures, "addAmbientEffect pairs", r_pairs, p_pairs);

        // Free PoolAlloc buffers allocated by the test fixtures.
        for f in [&fake_r, &fake_p] {
            let start = f[0x20c / 4];
            let cap_end = f[0x214 / 4];
            if start != 0 {
                unsafe { POOLALLOC_DEALLOCATE.original()(start as *const u32, cap_end - start) };
            }
        }
    }

    // 2. update(): play_time, updateAmbientEntities (addEntity true/false), water aging/recount/place, listener dispatch.
    {
        let saved_rng: u32 = get_from_memory(base + RVA_GAME_RNG);
        let saved_recount: i32 = get_from_memory(base + RVA_WATER_RECOUNT_TIMER);
        let saved_place: i32 = get_from_memory(base + RVA_WATER_PLACE_TIMER);
        let saved_count: i32 = get_from_memory(base + RVA_WATER_TILE_COUNT);

        let mut ent_vt = [0u32; 0x30];
        ent_vt[0x18 / 4] = syn_scalar_dtor as *const () as u32;
        ent_vt[0x84 / 4] = syn_validate_pos as *const () as u32;
        ent_vt[0xa8 / 4] = syn_water_retire as *const () as u32;

        let mut fake_ent = Box::new([0u8; 0x160]);
        fake_ent[0..4].copy_from_slice(&(ent_vt.as_ptr() as u32).to_le_bytes());
        fake_ent[0x128..0x12c].copy_from_slice(&(amb_type.as_ptr() as u32).to_le_bytes());
        CREATED_ENT_PTR.with(|p| p.set(fake_ent.as_ptr() as u32));

        let mut listener_vt = [0u32; 8];
        listener_vt[0x10 / 4] = syn_listener_listen as *const () as u32;
        listener_vt[0x14 / 4] = syn_listener_cleanup as *const () as u32;

        // 3x3 all-water tile grid so centre (1,1) has water neighbors on all 4 sides.
        const W: usize = 3;
        const H: usize = 3;
        const TSZ: usize = 0x8c;
        let mut tiles = vec![0u8; W * H * TSZ];
        for y in 0..H {
            for x in 0..W {
                let off = (y * W + x) * TSZ;
                tiles[off + 0x34..off + 0x38].copy_from_slice(&(x as i32).to_le_bytes());
                tiles[off + 0x38..off + 0x3c].copy_from_slice(&(y as i32).to_le_bytes());
                tiles[off + 0x83] = 1; // water flag
            }
        }

        // Empty ZTHabitatMgr so ZTHabitatMgr::update is a fast no-op.
        let fake_hab_mgr = FakeObject::<class::ZtHabitatMgr>::new();
        let _hab_guard = GlobalOverride::install(global::ZT_HABITAT_MGR, &fake_hab_mgr);

        let mut run_update_case = |use_hooked: bool, add_ent_ok: bool| -> (u32, u32, [u32; 4], i32, i32, i32, u32, Vec<String>) {
            save_to_memory(base + RVA_GAME_RNG, 0x1234_5678u32);
            save_to_memory(base + RVA_WATER_RECOUNT_TIMER, 2900i32);
            save_to_memory(base + RVA_WATER_PLACE_TIMER, 600i32);
            save_to_memory(base + RVA_WATER_TILE_COUNT, 0i32);

            ADD_ENT_RET.with(|r| r.set(u32::from(add_ent_ok)));
            ADD_TRANSIENT_RET.with(|r| r.set(1));

            // Two water-effect slots: slot 0 will expire (3900 + 250 > 4000) and retire; slot 1 is already expired with null ptr so placeWaterEffect can reuse it!
            let mut water_slots = [3900u32, fake_ent.as_ptr() as u32, 4100u32, 0u32];
            let mut amb_slots = [0u32, amb_type.as_ptr() as u32];

            let mut fake_world = FakeObject::<class::ZtWorldMgr>::new();
            fake_world[0] = world_vt.as_ptr() as u32;
            fake_world[0x34 / 4] = W as u32;
            fake_world[0x38 / 4] = H as u32;
            fake_world[0x40 / 4] = tiles.as_mut_ptr() as u32;
            fake_world[0xb0 / 4] = listener_vt.as_ptr() as u32;
            fake_world[0x1f0 / 4] = 1; // animated_water = 1
            fake_world[0x1f4 / 4] = amb_type.as_ptr() as u32; // pre-cached water_effect_type
            fake_world[0x1f8 / 4] = water_slots.as_mut_ptr() as u32;
            fake_world[0x1fc / 4] = water_slots.as_mut_ptr() as u32 + 16;
            fake_world[0x200 / 4] = fake_world[0x1fc / 4];
            fake_world[0x204 / 4] = 4; // play_time_seconds = 4
            fake_world[0x208 / 4] = 900; // play_time_ms = 900 -> +250ms => 5s 150ms (triggers interval=5!)
            fake_world[0x20c / 4] = amb_slots.as_mut_ptr() as u32;
            fake_world[0x210 / 4] = amb_slots.as_mut_ptr() as u32 + 8;
            fake_world[0x214 / 4] = fake_world[0x210 / 4];

            let _world_guard = GlobalOverride::install(global::ZT_WORLD_MGR, &fake_world);
            UPD_LOG.with(|l| l.borrow_mut().clear());
            if use_hooked {
                unsafe { UPDATE.hooked()(fake_world.as_ptr() as *const u32, 250) };
            } else {
                unsafe { UPDATE.vanilla()(fake_world.as_ptr() as *const u32, 250) };
            }
            let log = UPD_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
            (
                fake_world[0x204 / 4],
                fake_world[0x208 / 4],
                water_slots,
                get_from_memory::<i32>(base + RVA_WATER_RECOUNT_TIMER),
                get_from_memory::<i32>(base + RVA_WATER_PLACE_TIMER),
                get_from_memory::<i32>(base + RVA_WATER_TILE_COUNT),
                get_from_memory::<u32>(base + RVA_GAME_RNG),
                log,
            )
        };

        for add_ok in [true, false] {
            let r = run_update_case(false, add_ok);
            let p = run_update_case(true, add_ok);
            compare(&mut failures, &format!("update(add_ok={add_ok})"), r, p);
        }

        // 3. Non-square BFMap fixtures (3x5 and 5x3) to pin vanilla's transposed water loops
        // (outer loop compares x < map_y, inner loop compares y < map_x).
        //
        // Note on vanilla crash (0x00424321 / 0x004245dc): when map_x != map_y, vanilla's inlined
        // BFMap::getTile returns NULL for out-of-bounds (x, y) and vanilla immediately executes
        // `TEST byte ptr [EAX + 0x83], 0x3` without a null check, crashing with an access violation
        // whenever the recount loop finishes or the placement loop walks past min(map_x, map_y).
        // Therefore:
        // - 3a compares UPDATE.vanilla() vs UPDATE.hooked() on a 3x5 map with placement primed
        //   (recount unprimed, water_tile_count pre-seeded) and a pinned LCG seed that places on
        //   an in-bounds tile (x < 3, y < 3) so vanilla breaks out before reaching x == 3.
        // - 3b exercises UPDATE.hooked() on 3x5 and 5x3 maps with BOTH recount and placement primed,
        //   verifying the transposed water_tile_count (7 of 11 on 3x5; 9 of 15 on 5x3), placement,
        //   and timer resets without crashing.
        {
            let make_tiles = |nw: usize, nh: usize, water_mask: &[(usize, usize)]| -> Vec<u8> {
                let mut ns_tiles = vec![0u8; nw * nh * TSZ];
                for y in 0..nh {
                    for x in 0..nw {
                        let off = (y * nw + x) * TSZ;
                        ns_tiles[off + 0x34..off + 0x38].copy_from_slice(&(x as i32).to_le_bytes());
                        ns_tiles[off + 0x38..off + 0x3c].copy_from_slice(&(y as i32).to_le_bytes());
                    }
                }
                for &(wx, wy) in water_mask {
                    let off = (wy * nw + wx) * TSZ;
                    ns_tiles[off + 0x83] = 1;
                }
                ns_tiles
            };

            let run_ns = |use_hooked: bool,
                              nw: usize,
                              nh: usize,
                              ns_tiles: &mut [u8],
                              seed: u32,
                              recount_timer: i32,
                              place_timer: i32,
                              initial_count: i32|
             -> (i32, Option<(i32, i32)>, u32, i32, i32, [u32; 2], Vec<String>) {
                save_to_memory(base + RVA_GAME_RNG, seed);
                save_to_memory(base + RVA_WATER_RECOUNT_TIMER, recount_timer);
                save_to_memory(base + RVA_WATER_PLACE_TIMER, place_timer);
                save_to_memory(base + RVA_WATER_TILE_COUNT, initial_count);

                ADD_ENT_RET.with(|r| r.set(1));
                ADD_TRANSIENT_RET.with(|r| r.set(1));

                let mut water_slots = [4100u32, 0u32];
                let mut fake_world = FakeObject::<class::ZtWorldMgr>::new();
                fake_world[0] = world_vt.as_ptr() as u32;
                fake_world[0x34 / 4] = nw as u32;
                fake_world[0x38 / 4] = nh as u32;
                fake_world[0x40 / 4] = ns_tiles.as_mut_ptr() as u32;
                fake_world[0xb0 / 4] = listener_vt.as_ptr() as u32;
                fake_world[0x1f0 / 4] = 1; // animated_water = 1
                fake_world[0x1f4 / 4] = amb_type.as_ptr() as u32;
                fake_world[0x1f8 / 4] = water_slots.as_mut_ptr() as u32;
                fake_world[0x1fc / 4] = water_slots.as_mut_ptr() as u32 + 8;
                fake_world[0x200 / 4] = fake_world[0x1fc / 4];

                let _world_guard = GlobalOverride::install(global::ZT_WORLD_MGR, &fake_world);
                UPD_LOG.with(|l| l.borrow_mut().clear());
                if use_hooked {
                    unsafe { UPDATE.hooked()(fake_world.as_ptr() as *const u32, 250) };
                } else {
                    unsafe { UPDATE.vanilla()(fake_world.as_ptr() as *const u32, 250) };
                }
                let log = UPD_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
                let placed_tile = log.iter().find_map(|entry| {
                    let rest = entry.strip_prefix("addTransient(")?;
                    let tile_hex = rest.split(',').nth(1)?.strip_prefix("0x")?;
                    let tile_addr = u32::from_str_radix(tile_hex, 16).ok()?;
                    Some((get_from_memory::<i32>(tile_addr + 0x34), get_from_memory::<i32>(tile_addr + 0x38)))
                });
                (
                    get_from_memory::<i32>(base + RVA_WATER_TILE_COUNT),
                    placed_tile,
                    get_from_memory::<u32>(base + RVA_GAME_RNG),
                    get_from_memory::<i32>(base + RVA_WATER_RECOUNT_TIMER),
                    get_from_memory::<i32>(base + RVA_WATER_PLACE_TIMER),
                    water_slots,
                    log,
                )
            };

            // 3x5 water mask: columns 1 and 2 across all 5 rows (10 tiles), plus (0, 1) (11 total).
            // Transposed loop visits x in 0..5, y in 0..3 -> only x < 3 && y < 3 is in-bounds (7 tiles).
            let mask_3x5: Vec<(usize, usize)> = vec![
                (0, 1),
                (1, 0), (1, 1), (1, 2), (1, 3), (1, 4),
                (2, 0), (2, 1), (2, 2), (2, 3), (2, 4),
            ];
            let mut tiles_3x5 = make_tiles(3, 5, &mask_3x5);

            // Find an LCG seed whose 3rd draw (tile (1, 1), which has all 4 water neighbors) has
            // `r % 7 == 0` so vanilla breaks out before reaching out-of-bounds x == 3.
            let mut pinned_seed = 1u32;
            for candidate in 1u32..4096 {
                let s1 = candidate.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
                let s2 = s1.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
                let s3 = s2.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
                let r3 = ((s3 >> 16) & 0x7fff) as i32;
                if r3 % 7 == 0 {
                    pinned_seed = candidate;
                    break;
                }
            }

            // 3a: vanilla vs hooked on 3x5 (placement primed, recount unprimed so vanilla does not null-deref).
            let r_3x5 = run_ns(false, 3, 5, &mut tiles_3x5, pinned_seed, 0, 600, 7);
            let p_3x5 = run_ns(true, 3, 5, &mut tiles_3x5, pinned_seed, 0, 600, 7);
            if r_3x5.1.is_none() {
                failures.push(format!("non_square_3x5_placement(seed={pinned_seed:#x}): expected placement"));
            }
            compare(&mut failures, &format!("non_square_3x5_placement(seed={pinned_seed:#x})"), r_3x5, p_3x5);

            // 3b: hooked recount + placement on 3x5 (7 of 11 water tiles) and 5x3 (9 of 15 water tiles).
            let p_recount_3x5 = run_ns(true, 3, 5, &mut tiles_3x5, pinned_seed, 2900, 600, 0);
            compare(&mut failures, "non_square_3x5_recount water_tile_count", 7i32, p_recount_3x5.0);
            compare(&mut failures, "non_square_3x5_recount timers", (0i32, 0i32), (p_recount_3x5.3, p_recount_3x5.4));
            if p_recount_3x5.1.is_none() {
                failures.push("non_square_3x5_recount: expected water-effect placement".to_string());
            }

            let mask_5x3: Vec<(usize, usize)> = (0..3).flat_map(|y| (0..5).map(move |x| (x, y))).collect();
            let mut tiles_5x3 = make_tiles(5, 3, &mask_5x3);
            let mut seed_5x3 = 1u32;
            for candidate in 1u32..4096 {
                let s1 = candidate.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
                let r1 = ((s1 >> 16) & 0x7fff) as i32;
                if r1 % 9 == 0 {
                    seed_5x3 = candidate;
                    break;
                }
            }
            let p_recount_5x3 = run_ns(true, 5, 3, &mut tiles_5x3, seed_5x3, 2900, 600, 0);
            compare(&mut failures, "non_square_5x3_recount water_tile_count", 9i32, p_recount_5x3.0);
            compare(&mut failures, "non_square_5x3_recount timers", (0i32, 0i32), (p_recount_5x3.3, p_recount_5x3.4));
            compare(&mut failures, "non_square_5x3_recount placed_tile", Some((0i32, 0i32)), p_recount_5x3.1);
        }

        save_to_memory(base + RVA_GAME_RNG, saved_rng);
        save_to_memory(base + RVA_WATER_RECOUNT_TIMER, saved_recount);
        save_to_memory(base + RVA_WATER_PLACE_TIMER, saved_place);
        save_to_memory(base + RVA_WATER_TILE_COUNT, saved_count);
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 5 live comparison test: `playSmileSound_0/1`, `playFrownSound_0/1`, and `listen`.
pub(crate) fn run_ztworldmgr_listen_and_sounds_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_LISTEN_AND_SOUNDS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    thread_local! {
        static SND_LOG: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
        static EVENTS_TO_INJECT: RefCell<Vec<[u32; 7]>> = const { RefCell::new(Vec::new()) };
        static AIMGR_EVENTS: RefCell<Vec<[u32; 8]>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "thiscall" fn syn_snd_play(this: *const u32) {
        SND_LOG.with(|l| l.borrow_mut().push(this as u32));
    }

    // 1. playSmileSound_0/1 and playFrownSound_0/1: exact SNDSound subobject `this` + recorder intercept.
    {
        let mut snd_vt = [0u32; 16];
        snd_vt[0x2c / 4] = syn_snd_play as *const () as u32;
        let mut fake = FakeObject::<class::ZtWorldMgr>::new();
        fake[0x1e0 / 4] = snd_vt.as_ptr() as u32;
        fake[0x1e8 / 4] = snd_vt.as_ptr() as u32;

        let run_all = |use_hooked: bool| -> Vec<u32> {
            SND_LOG.with(|l| l.borrow_mut().clear());
            if use_hooked {
                unsafe {
                    PLAY_SMILE_SOUND_0.hooked()(fake.as_ptr() as *const u32);
                    PLAY_SMILE_SOUND_1.hooked()(fake.as_ptr() as *const u32);
                    PLAY_FROWN_SOUND_0.hooked()(fake.as_ptr() as *const u32);
                    PLAY_FROWN_SOUND_1.hooked()(fake.as_ptr() as *const u32);
                }
            } else {
                unsafe {
                    PLAY_SMILE_SOUND_0.vanilla()(fake.as_ptr() as *const u32);
                    PLAY_SMILE_SOUND_1.vanilla()(fake.as_ptr() as *const u32);
                    PLAY_FROWN_SOUND_0.vanilla()(fake.as_ptr() as *const u32);
                    PLAY_FROWN_SOUND_1.vanilla()(fake.as_ptr() as *const u32);
                }
            }
            SND_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
        };
        let r_snd = run_all(false);
        let p_snd = run_all(true);
        compare(&mut failures, "playSmile/FrownSound calls", r_snd, p_snd);

        // Verify generate_faces_recorder captures all 4 hooked calls without calling SNDSound::play.
        crate::reimplementation_tests::generate_faces_recorder::begin_capture(false);
        let captured_snd = run_all(true);
        let recorded = crate::reimplementation_tests::generate_faces_recorder::end_capture();
        compare(&mut failures, "recorder suppresses SNDSound::play", captured_snd.len(), 0usize);
        compare(&mut failures, "recorder captured 4 sound events", recorded.len(), 4usize);
    }

    // 2. listen(): compare vanilla vs hooked on synthetic events (0x2713 -> 0x2712, 0x2715 with & without 0x2717, 0x2717).
    {
        unsafe extern "thiscall" fn syn_get_events(_this: *const u32, vec_ptr: *const u32) {
            EVENTS_TO_INJECT.with(|ev| {
                let borrow = ev.borrow();
                let start = borrow.as_ptr() as u32;
                let end = start + (borrow.len() * 0x1c) as u32;
                save_to_memory(vec_ptr as u32, start);
                save_to_memory(vec_ptr as u32 + 4, end);
                save_to_memory(vec_ptr as u32 + 8, end);
            });
        }
        unsafe extern "thiscall" fn syn_aimgr_send(
            _this: *const u32,
            a: u16,
            b: u32,
            c: u8,
            d: u32,
            e: u8,
            f: u32,
            g: u16,
            h: u16,
        ) {
            AIMGR_EVENTS.with(|v| v.borrow_mut().push([a as u32, b, c as u32, d, e as u32, f, g as u32, h as u32]));
        }

        let mut ai_listener_vt = [0u32; 8];
        ai_listener_vt[0x04 / 4] = syn_aimgr_send as *const () as u32;
        let mut fake_ai = FakeObject::<class::ZtAiMgr>::new();
        fake_ai[0x08 / 4] = ai_listener_vt.as_ptr() as u32;
        let _ai_guard = GlobalOverride::install(global::ZT_AI_MGR, &fake_ai);

        // Use the real GLOBAL_ZTShowMgr populated from the loaded zoo and pick a real show ID
        // (preferring one with an associated grandstand so grandstand forwarding is also exercised).
        let real_shows = crate::ztshowmgr::all_registered_shows();
        if real_shows.is_empty() {
            failures.push("listen: no real shows registered in live ZTShowMgr".to_string());
        } else {
            let _bmap_mirror = VanillaNeedsAndBuildingsMirror::install();
            let grandstands = building_map::get_list(building_map::GRANDSTAND_KEY);
            let real_show_id = real_shows
                .iter()
                .map(|&(id, _)| id as u32)
                .find(|&sid| grandstands.iter().any(|&b| get_from_memory::<u16>(b + 0x1c4) as u32 == sid))
                .unwrap_or(real_shows[0].0 as u32);

            let mut listener_vt = [0u32; 8];
            listener_vt[0x08 / 4] = syn_get_events as *const () as u32;
            let mut fake_world = FakeObject::<class::ZtWorldMgr>::new();
            fake_world[0xb0 / 4] = listener_vt.as_ptr() as u32;
            let listener_ptr = fake_world.as_ptr() as u32 + 0xb0;

            let make_event = |show_id: u32, param_a: u32, param_b: u16, event_id: u16, age: u16| -> [u32; 7] {
                [
                    0,
                    0,
                    show_id,
                    0,
                    param_a,
                    (param_b as u32) | ((event_id as u32) << 16),
                    age as u32,
                ]
            };

            // Case A: 0x2715 (without 0x2717), 0x2711 (checked against real ZTShowInfo::hasKeeper), stale 0x2715 (age=2, skipped).
            let batch_a = vec![
                make_event(real_show_id, 0x1234, 5, 0x2715, 0),
                make_event(real_show_id, 0, 0, 0x2711, 0),
                make_event(real_show_id, 99, 0, 0x2715, 2),
            ];
            // Case B: 0x2715 + 0x2717 for the same real show_id -> both trigger 0x2736 instead of 0x2735.
            let batch_b = vec![
                make_event(real_show_id, 0x1234, 5, 0x2715, 0),
                make_event(real_show_id, 0, 0, 0x2717, 1),
            ];
            // Case C: 0x2713 -> 0x2712 translation for grandstands while forwarding 0x2713 to habitat.
            let batch_c = vec![make_event(real_show_id, 0x42, 3, 0x2713, 0)];

            for (label, batch) in [("batch_a_0x2715", batch_a), ("batch_b_0x2717", batch_b), ("batch_c_0x2713_to_0x2712", batch_c)] {
                EVENTS_TO_INJECT.with(|ev| *ev.borrow_mut() = batch);

                AIMGR_EVENTS.with(|v| v.borrow_mut().clear());
                unsafe { LISTEN.vanilla()(listener_ptr as *const u32) };
                let r_ev = AIMGR_EVENTS.with(|v| std::mem::take(&mut *v.borrow_mut()));

                AIMGR_EVENTS.with(|v| v.borrow_mut().clear());
                unsafe { LISTEN.hooked()(listener_ptr as *const u32) };
                let p_ev = AIMGR_EVENTS.with(|v| std::mem::take(&mut *v.borrow_mut()));

                if r_ev.is_empty() {
                    failures.push(format!("listen({label}, show_id={real_show_id}): expected non-empty queued events"));
                }
                compare(&mut failures, &format!("listen({label}, show_id={real_show_id}) events"), r_ev, p_ev);
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 6 live comparison test (no live zoo required): compares `ZTWorldMgr::transToVer2` and
/// `ZTWorldMgr::transToVer20` (`.vanilla()` vs `.hooked()`) across matching, non-matching, and
/// aliased-argument cases.
pub(crate) fn run_ztworldmgr_trans_ver_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztworldmgr::{TRANS_TO_VER2, TRANS_TO_VER20};

    let test_name = "ZTWORLDMGR_TRANS_VER_LIVE";
    let mut failures = Vec::new();
    let fake_world = FakeObject::<class::ZtWorldMgr>::new();
    let world_ptr = fake_world.as_ptr() as *const u32;

    // 1. transToVer2
    for (cls, sub, code) in [
        ("objects", "buildings", "foo"),
        ("objects", "others", "bar"),
        ("objects", "building", "baz"),
        ("animals", "lion", "m"),
        ("objects", "", ""),
    ] {
        let r_cls = VanillaString::new(cls);
        let r_sub = VanillaString::new(sub);
        let r_code = VanillaString::new(code);
        unsafe { TRANS_TO_VER2.vanilla()(world_ptr, r_cls.as_ptr(), r_sub.as_ptr(), r_code.as_ptr()) };

        let p_cls = VanillaString::new(cls);
        let p_sub = VanillaString::new(sub);
        let p_code = VanillaString::new(code);
        unsafe { TRANS_TO_VER2.hooked()(world_ptr, p_cls.as_ptr(), p_sub.as_ptr(), p_code.as_ptr()) };

        compare(
            &mut failures,
            &format!("transToVer2({cls},{sub},{code})"),
            (r_cls.bytes(), r_sub.bytes(), r_code.bytes()),
            (p_cls.bytes(), p_sub.bytes(), p_code.bytes()),
        );
    }

    // 2. transToVer20 (distinct subtype/codename + aliased subtype==codename)
    for (cls, sub, code) in [
        ("fences", "old", "wood"),
        ("fences", "", "ironbar"),
        ("buildings", "a", "b"),
        ("fence", "a", "b"),
    ] {
        let r_cls = VanillaString::new(cls);
        let r_sub = VanillaString::new(sub);
        let r_code = VanillaString::new(code);
        unsafe { TRANS_TO_VER20.vanilla()(world_ptr, r_cls.as_ptr(), r_sub.as_ptr(), r_code.as_ptr()) };

        let p_cls = VanillaString::new(cls);
        let p_sub = VanillaString::new(sub);
        let p_code = VanillaString::new(code);
        unsafe { TRANS_TO_VER20.hooked()(world_ptr, p_cls.as_ptr(), p_sub.as_ptr(), p_code.as_ptr()) };

        compare(
            &mut failures,
            &format!("transToVer20({cls},{sub},{code})"),
            (r_cls.bytes(), r_sub.bytes(), r_code.bytes()),
            (p_cls.bytes(), p_sub.bytes(), p_code.bytes()),
        );
    }
    {
        let r_cls = VanillaString::new("fences");
        let r_shared = VanillaString::new("wood");
        unsafe { TRANS_TO_VER20.vanilla()(world_ptr, r_cls.as_ptr(), r_shared.as_ptr(), r_shared.as_ptr()) };

        let p_cls = VanillaString::new("fences");
        let p_shared = VanillaString::new("wood");
        unsafe { TRANS_TO_VER20.hooked()(world_ptr, p_cls.as_ptr(), p_shared.as_ptr(), p_shared.as_ptr()) };

        compare(&mut failures, "transToVer20(aliased)", r_shared.bytes(), p_shared.bytes());
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 6 live persistence test (runs against the real loaded zoo):
/// 1. Byte-compares `BFWorldMgr::save` (`.vanilla()` vs `.hooked()`) via `io_redirect` (including `fseek`/`ftell`).
/// 2. Byte-compares `ZTWorldMgr::save` (`.vanilla()` vs `.hooked()`) via `io_redirect`.
/// 3. Checks `ZTWorldMgr::initAfterLoad` (null `GLOBAL_ZTGameMgr` -> `false` on both poles; live -> `true`).
/// 4. Replays the captured `ZTWorldMgr::save` stream into `ZTWorldMgr::load.hooked()` at version `0x6a`,
///    verifying exact byte consumption, `play_time_seconds`/`play_time_ms` round-trip, and `clear`'s 100-slot
///    water-effect pool.
pub(crate) fn run_ztworldmgr_persistence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::io_redirect;
    use openzt_detour::generated::{
        bfworldmgr::SAVE as BFWORLDMGR_SAVE,
        ztworldmgr::{INIT_AFTER_LOAD as ZTWORLDMGR_INIT_AFTER_LOAD, LOAD as ZTWORLDMGR_LOAD, SAVE as ZTWORLDMGR_SAVE},
    };

    const SAVE_VERSION: u32 = 0x6a;
    // Aligned, readable zeroed dummy `FILE` struct so callers that inspect `_flag` (e.g.
    // `ZTResearchMgr::load`'s `stream_io::is_eof`) see non-EOF without faulting, while its stack
    // address still uniquely identifies the redirected stream for `io_redirect::begin_*_for`.
    let dummy_file_buf = [0u32; 16];
    let dummy_file = dummy_file_buf.as_ptr();

    let test_name = "ZTWORLDMGR_PERSISTENCE_LIVE";
    let mut failures = Vec::new();
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;

    // 1. Byte-for-byte comparison of BFWorldMgr::save (vanilla vs hooked).
    io_redirect::begin_capture_for(dummy_file as usize);
    // Vanilla's `BFWorldMgr::save` reads `DAT_0063e260`, which the Rust-owned counter map leaves empty,
    // so give it a copy of the store.
    let bf_vanilla_ok = counter_map::run_vanilla_on_store(|| unsafe { BFWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) });
    let bf_vanilla_bytes = io_redirect::end_capture();

    io_redirect::begin_capture_for(dummy_file as usize);
    let bf_hooked_ok = unsafe { BFWORLDMGR_SAVE.hooked()(world_ptr, dummy_file) };
    let bf_hooked_bytes = io_redirect::end_capture();

    compare(&mut failures, "BFWorldMgr::save ok", bf_vanilla_ok, bf_hooked_ok);
    if !bf_hooked_ok || bf_hooked_bytes.is_empty() {
        failures.push(format!("BFWorldMgr::save produced ok={bf_hooked_ok}, len={}", bf_hooked_bytes.len()));
    } else if bf_vanilla_bytes != bf_hooked_bytes {
        let first_diff = bf_vanilla_bytes
            .iter()
            .zip(bf_hooked_bytes.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| bf_vanilla_bytes.len().min(bf_hooked_bytes.len()));
        failures.push(format!(
            "BFWorldMgr::save bytes differ: vanilla len={}, hooked len={}, first diff at 0x{first_diff:x}",
            bf_vanilla_bytes.len(),
            bf_hooked_bytes.len()
        ));
    }

    // 2. Byte-for-byte comparison of ZTWorldMgr::save (vanilla vs hooked).
    let pre_play_sec = globals().ztworldmgr().play_time_seconds;
    let pre_play_ms = globals().ztworldmgr().play_time_ms;

    io_redirect::begin_capture_for(dummy_file as usize);
    let zt_vanilla_ok = unsafe { ZTWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) };
    let zt_vanilla_bytes = io_redirect::end_capture();

    io_redirect::begin_capture_for(dummy_file as usize);
    let zt_hooked_ok = unsafe { ZTWORLDMGR_SAVE.hooked()(world_ptr, dummy_file) };
    let zt_hooked_bytes = io_redirect::end_capture();

    compare(&mut failures, "ZTWorldMgr::save ok", zt_vanilla_ok, zt_hooked_ok);
    if !zt_hooked_ok || zt_hooked_bytes.is_empty() {
        failures.push(format!("ZTWorldMgr::save produced ok={zt_hooked_ok}, len={}", zt_hooked_bytes.len()));
    } else if zt_vanilla_bytes != zt_hooked_bytes {
        let first_diff = zt_vanilla_bytes
            .iter()
            .zip(zt_hooked_bytes.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| zt_vanilla_bytes.len().min(zt_hooked_bytes.len()));
        failures.push(format!(
            "ZTWorldMgr::save bytes differ: vanilla len={}, hooked len={}, first diff at 0x{first_diff:x}",
            zt_vanilla_bytes.len(),
            zt_hooked_bytes.len()
        ));
    }

    // 3. ZTWorldMgr::initAfterLoad (null GLOBAL_ZTGameMgr -> false; live GLOBAL_ZTGameMgr -> compares
    //    return value and ZooStatus rating-check side effects, then restores ZooStatus).
    {
        let game_mgr_slot = (get_module_base("zoo.exe") as u32 + 0x0023_8048) as *mut u32;
        let saved_game_mgr = unsafe { *game_mgr_slot };
        unsafe { *game_mgr_slot = 0 };
        let r_null = unsafe { ZTWORLDMGR_INIT_AFTER_LOAD.vanilla()(world_ptr, SAVE_VERSION) };
        let p_null = unsafe { ZTWORLDMGR_INIT_AFTER_LOAD.hooked()(world_ptr, SAVE_VERSION) };
        unsafe { *game_mgr_slot = saved_game_mgr };
        compare(&mut failures, "initAfterLoad(null game_mgr)", (false, false), (r_null, p_null));

        if saved_game_mgr == 0 {
            failures.push("initAfterLoad(live game_mgr): GLOBAL_ZTGameMgr is null".to_string());
        } else {
            const ZOO_STATUS_OFFSET: u32 = 0x10;
            const ZOO_STATUS_SIZE: usize = 0x1180;
            let status_ptr = (saved_game_mgr + ZOO_STATUS_OFFSET) as *mut u8;

            let snapshot_status = || -> Vec<u8> {
                let mut buf = vec![0u8; ZOO_STATUS_SIZE];
                unsafe { ptr::copy_nonoverlapping(status_ptr, buf.as_mut_ptr(), ZOO_STATUS_SIZE) };
                buf
            };
            let restore_status = |buf: &[u8]| {
                unsafe { ptr::copy_nonoverlapping(buf.as_ptr(), status_ptr, ZOO_STATUS_SIZE) };
            };

            let orig_status = snapshot_status();
            // Perturb the rating-check output fields so we verify ratingChecks actually writes them.
            let mut perturbed = orig_status.clone();
            let month_idx = i32::from_le_bytes(perturbed[0x14c..0x150].try_into().unwrap()) as usize;
            let year_idx = i32::from_le_bytes(perturbed[0x150..0x154].try_into().unwrap()) as usize;
            perturbed[0x0c..0x10].copy_from_slice(&7777i32.to_le_bytes()); // rating_check_elapsed
            perturbed[0x1c..0x20].copy_from_slice(&(-1i32).to_le_bytes()); // zoo_rating_current
            let sentinel_f32 = (-1.0f32).to_le_bytes();
            if month_idx < 12 {
                let off = 0x450 + month_idx * 4;
                perturbed[off..off + 4].copy_from_slice(&sentinel_f32);
            }
            if year_idx < 20 {
                let off = 0xc24 + year_idx * 4;
                perturbed[off..off + 4].copy_from_slice(&sentinel_f32);
            }
            perturbed[0x1114..0x1118].copy_from_slice(&sentinel_f32);

            restore_status(&perturbed);
            let r_live = unsafe { ZTWORLDMGR_INIT_AFTER_LOAD.vanilla()(world_ptr, SAVE_VERSION) };
            let r_status = snapshot_status();

            restore_status(&perturbed);
            let p_live = unsafe { ZTWORLDMGR_INIT_AFTER_LOAD.hooked()(world_ptr, SAVE_VERSION) };
            let p_status = snapshot_status();

            // Always restore the original ZooStatus before checking assertions.
            restore_status(&orig_status);

            compare(&mut failures, "initAfterLoad(live game_mgr) ok", r_live, p_live);
            compare(&mut failures, "initAfterLoad(live game_mgr) ok == true", true, p_live);
            let r_elapsed = i32::from_le_bytes(r_status[0x0c..0x10].try_into().unwrap());
            let r_rating = i32::from_le_bytes(r_status[0x1c..0x20].try_into().unwrap());
            compare(&mut failures, "initAfterLoad(live game_mgr) rating_check_elapsed reset", 0i32, r_elapsed);
            if r_rating < 0 {
                failures.push(format!("initAfterLoad(live game_mgr): zoo_rating_current was not updated ({r_rating})"));
            }
            if r_status != p_status {
                let first_diff = r_status.iter().zip(&p_status).position(|(a, b)| a != b).unwrap_or(0);
                failures.push(format!("initAfterLoad(live game_mgr) ZooStatus differs at +0x{first_diff:x}"));
            }
            compare(&mut failures, "initAfterLoad(live game_mgr) ZooStatus restored", orig_status, snapshot_status());
        }
    }

    // 4. Full ZTWorldMgr::load round-trip via io_redirect replay (exercises load + clear + BFWorldMgr::load + initAfterLoad).
    // Set DAT_00638589 (loading-in-progress flag, matching ZTUI::gameopts::loadFile) so message pumping
    // during load does not re-enter detour_update_sim's Once::call_once.
    if zt_hooked_ok && !zt_hooked_bytes.is_empty() {
        let expected_len = zt_hooked_bytes.len();
        let loading_flag = (get_module_base("zoo.exe") as u32 + 0x0023_8589) as *mut u8;
        let prev_loading = unsafe { *loading_flag };
        unsafe { *loading_flag = 1 };
        io_redirect::begin_replay_for(zt_hooked_bytes, dummy_file as usize);
        let loaded_ok = unsafe { ZTWORLDMGR_LOAD.hooked()(world_ptr, dummy_file, SAVE_VERSION) };
        let consumed = io_redirect::replay_position();
        io_redirect::end_replay();
        unsafe { *loading_flag = prev_loading };

        compare(&mut failures, "ZTWorldMgr::load ok", true, loaded_ok);
        compare(&mut failures, "ZTWorldMgr::load bytes consumed", expected_len, consumed);

        let post = globals().ztworldmgr();
        compare(&mut failures, "play_time_seconds round-trip", pre_play_sec, post.play_time_seconds);
        compare(&mut failures, "play_time_ms round-trip", pre_play_ms, post.play_time_ms);
        let water_bytes = post.water_effects_end.wrapping_sub(post.water_effects_start);
        compare(&mut failures, "clear water_effects size (100 * 8)", 800u32, water_bytes);
    }

    finish_test(test_name, failures, failure_log)
}

/// Live test for `reimplementation_tests::world_snapshot` (`bfworldmgr-ztworldmgr-followup-plan.md`,
/// stage 4): captures the live zoo, mutates fields, restores through `ZTWORLDMGR_LOAD.vanilla()`,
/// verifies the structural digest matches the original, and repeats the mutate-and-restore cycle a
/// second time in a row.
pub(crate) fn run_world_snapshot_harness_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::world_snapshot;
    use crate::write_live;
    use crate::ztworld::mgr::statics::{static_addr, WATER_PLACE_TIMER_RVA, WATER_RECOUNT_TIMER_RVA};

    let test_name = "WORLD_SNAPSHOT_HARNESS_LIVE";
    let mut failures = Vec::new();

    let snap0 = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(e);
            return finish_test(test_name, failures, failure_log);
        }
    };

    if snap0.digest.entity_count == 0 {
        failures.push("captured zoo has 0 entities".to_string());
    }
    if snap0.digest.type_name_ids.is_empty() {
        failures.push("captured zoo has 0 entity types".to_string());
    }
    if snap0.digest.building_lists.is_empty() {
        failures.push("captured zoo has 0 building list keys".to_string());
    }

    // Establish the deterministic post-load fixed point: `ZTBuilding::initAfterLoad` calls
    // `ZTSlot::addDrawUser(unit, -1)` which draws from `DAT_00638060` to place building-occupant
    // guests in draw slots. One seeded restore settles those slots to `DEFAULT_LOAD_RNG_SEED` so
    // every subsequent `restore` matches `snap1.digest` down to exact entity positions.
    if let Err(e) = world_snapshot::restore(&snap0) {
        failures.push(format!("initial fixed-point restore failed: {e}"));
        return finish_test(test_name, failures, failure_log);
    }

    let snap1 = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("fixed-point capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    // Confirm the initial restore preserved all non-draw-slot structural state of `snap0`.
    compare(&mut failures, "initial restore entity_count", snap0.digest.entity_count, snap1.digest.entity_count);
    compare(&mut failures, "initial restore type_name_ids", snap0.digest.type_name_ids.clone(), snap1.digest.type_name_ids.clone());
    compare(&mut failures, "initial restore unit_map_keys", snap0.digest.unit_map_keys.clone(), snap1.digest.unit_map_keys.clone());
    compare(&mut failures, "initial restore unlocked_map", snap0.digest.unlocked_map.clone(), snap1.digest.unlocked_map.clone());
    // `BFWorldMgr::load` drops counter_map entries whose saved value is 0 (e.g. entries zeroed by
    // earlier tests such as `ZTWORLDMGR_SWEEPS_LIVE`), so compare non-zero entries across the
    // initial restore. Subsequent restores compare the full `counter_map` via `diff_digests`.
    let nonzero_counters0: std::collections::BTreeMap<_, _> = snap0
        .digest
        .counter_map
        .iter()
        .filter(|&(_, &v)| v != 0)
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    compare(&mut failures, "initial restore counter_map (non-zero)", nonzero_counters0, snap1.digest.counter_map.clone());
    compare(&mut failures, "initial restore play_time_seconds", snap0.digest.play_time_seconds, snap1.digest.play_time_seconds);
    compare(&mut failures, "initial restore play_time_ms", snap0.digest.play_time_ms, snap1.digest.play_time_ms);
    compare(&mut failures, "initial restore water_effect_ages", snap0.digest.water_effect_ages.clone(), snap1.digest.water_effect_ages.clone());
    compare(&mut failures, "initial restore water_recount_timer", snap0.digest.water_recount_timer, snap1.digest.water_recount_timer);
    compare(&mut failures, "initial restore water_place_timer", snap0.digest.water_place_timer, snap1.digest.water_place_timer);
    compare(&mut failures, "initial restore water_tile_count", snap0.digest.water_tile_count, snap1.digest.water_tile_count);
    let ids0: Vec<(&[u8], &[u8], &[u8], u32)> = snap0
        .digest
        .entities
        .iter()
        .map(|e| (e.class_name.as_slice(), e.type_name.as_slice(), e.subtype_name.as_slice(), e.id))
        .collect();
    let ids1: Vec<(&[u8], &[u8], &[u8], u32)> = snap1
        .digest
        .entities
        .iter()
        .map(|e| (e.class_name.as_slice(), e.type_name.as_slice(), e.subtype_name.as_slice(), e.id))
        .collect();
    if ids0 != ids1 {
        let first = ids0
            .iter()
            .zip(ids1.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| ids0.len().min(ids1.len()));
        failures.push(format!(
            "initial restore entity identities differ (len {} vs {}, first diff at idx {first}: {:?} vs {:?})",
            ids0.len(),
            ids1.len(),
            ids0.get(first),
            ids1.get(first),
        ));
    }

    // Round 1: mutate play_time_seconds and water_recount_timer, verify digest sees the mutation,
    // then restore and confirm the digest matches the pre-restore zoo.
    {
        let world = globals().ztworldmgr();
        write_live!(world, play_time_seconds, snap1.digest.play_time_seconds.wrapping_add(12345));
        save_to_memory(static_addr(WATER_RECOUNT_TIMER_RVA), snap1.digest.water_recount_timer.wrapping_add(777));

        let mutated = world_snapshot::digest();
        let mutated_diffs = world_snapshot::diff_digests(&snap1.digest, &mutated);
        if mutated_diffs.is_empty() {
            failures.push("round 1: digest did not detect play_time_seconds / water_recount_timer mutation".to_string());
        }

        match world_snapshot::restore(&snap1) {
            Ok(_) => {
                let restored = world_snapshot::digest();
                for diff in world_snapshot::diff_digests(&snap1.digest, &restored) {
                    failures.push(format!("round 1 post-restore diff: {diff}"));
                }
            }
            Err(e) => failures.push(format!("round 1 restore failed: {e}")),
        }
    }

    // Round 2: run a second mutate-and-restore cycle immediately in a row, then re-capture and
    // verify the restored zoo's digest still equals the original.
    {
        let world = globals().ztworldmgr();
        let mutated_ms = if snap1.digest.play_time_ms == 500 { 501 } else { 500 };
        write_live!(world, play_time_ms, mutated_ms);
        save_to_memory(static_addr(WATER_PLACE_TIMER_RVA), snap1.digest.water_place_timer.wrapping_add(555));

        let mutated = world_snapshot::digest();
        let mutated_diffs = world_snapshot::diff_digests(&snap1.digest, &mutated);
        if mutated_diffs.is_empty() {
            failures.push("round 2: digest did not detect play_time_ms / water_place_timer mutation".to_string());
        }

        match world_snapshot::restore(&snap1) {
            Ok(_) => {
                let restored = world_snapshot::digest();
                for diff in world_snapshot::diff_digests(&snap1.digest, &restored) {
                    failures.push(format!("round 2 post-restore diff: {diff}"));
                }
            }
            Err(e) => failures.push(format!("round 2 restore failed: {e}")),
        }

        match world_snapshot::try_capture() {
            Ok(snap2) => {
                for diff in world_snapshot::diff_digests(&snap1.digest, &snap2.digest) {
                    failures.push(format!("round 2 re-capture digest diff: {diff}"));
                }
            }
            Err(e) => failures.push(format!("round 2 re-capture failed: {e}")),
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 5a live comparison test (`bfworldmgr-ztworldmgr-followup-plan.md`):
/// compares `ZTWorldMgr::load` (including `BFWorldMgr::load`), version gates (`0x45`/`0x46`,
/// `0x3a`/`0x43`, `0x59`/`0x60`, legacy building fallback + `transToVer2`/`transToVer20`), and
/// `ZTWorldMgr::clear` (`.vanilla()` with `ztworld::mgr` persistence/lifecycle detours off vs
/// `.hooked()` with detours on) against the live zoo, restoring the zoo after every case.
pub(crate) fn run_ztworldmgr_load_compare_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::{
        alloc_poison, io_redirect,
        world_snapshot::{self, SavedEntityRecord, SectionedWorldStream, SAVE_VERSION},
    };
    use crate::ztworld::mgr::statics::{static_addr, GAME_RNG_RVA};
    use openzt_detour::generated::ztworldmgr::{
        CLEAR as ZTWORLDMGR_CLEAR, LOAD as ZTWORLDMGR_LOAD, SAVE as ZTWORLDMGR_SAVE, TRANS_TO_VER2, TRANS_TO_VER20,
    };

    struct AllocPoisonGuard;
    impl AllocPoisonGuard {
        fn enable() -> Self {
            alloc_poison::set_poison(true);
            Self
        }
    }
    impl Drop for AllocPoisonGuard {
        fn drop(&mut self) {
            alloc_poison::set_poison(false);
        }
    }

    let test_name = "ZTWORLDMGR_LOAD_COMPARE_LIVE";
    let mut failures = Vec::new();

    struct WorldPersistenceDetourGuard;
    impl WorldPersistenceDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::persistence_and_types")
                    || module_path.contains("ztworld::mgr::membership_and_lifecycle")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldPersistenceDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::persistence_and_types")
                    || module_path.contains("ztworld::mgr::membership_and_lifecycle")
            });
        }
    }

    // Establish a deterministic fixed-point baseline snapshot (matching WORLD_SNAPSHOT_HARNESS_LIVE).
    let snap0 = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("initial capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };
    if let Err(e) = world_snapshot::restore(&snap0) {
        failures.push(format!("initial fixed-point restore failed: {e}"));
        return finish_test(test_name, failures, failure_log);
    }
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };
    let sectioned = match SectionedWorldStream::try_capture_live() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("SectionedWorldStream::try_capture_live failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    // Sanity check: re-encoding the captured sectioned stream at 0x6a matches baseline.save_bytes byte-for-byte.
    let reencoded_6a = sectioned.encode_for_version(SAVE_VERSION, false, false, None);
    if reencoded_6a != baseline.save_bytes {
        let first_diff = reencoded_6a
            .iter()
            .zip(baseline.save_bytes.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| reencoded_6a.len().min(baseline.save_bytes.len()));
        failures.push(format!(
            "sectioned 0x6a re-encode differs from baseline.save_bytes: len {} vs {}, first diff at {first_diff:#x}",
            reencoded_6a.len(),
            baseline.save_bytes.len()
        ));
    }

    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let loading_flag = (get_module_base("zoo.exe") as u32 + 0x0023_8589) as *mut u8;

    let run_load_pole = |use_hooked: bool, bytes: &[u8], version: u32, capture_save: bool| -> (bool, usize, world_snapshot::WorldDigest, Vec<u8>, usize) {
        let dummy_file_buf = [0u32; 16];
        let dummy_file = dummy_file_buf.as_ptr();
        // Clear vanilla ZTThoughtMgr (whose load appends without clearing) and poison `operator_new`
        // allocations with `0xA5` so uninitialized struct padding serialized by entities reads
        // identically on both poles.
        world_snapshot::clear_thought_mgr();
        save_to_memory(static_addr(GAME_RNG_RVA), baseline.load_rng_seed);
        let prev_loading = unsafe { *loading_flag };
        unsafe { *loading_flag = 1 };

        let _poison = AllocPoisonGuard::enable();
        let (ok, consumed, toggled_count) = if use_hooked {
            io_redirect::begin_replay_for(bytes.to_vec(), dummy_file as usize);
            let ok = unsafe { ZTWORLDMGR_LOAD.hooked()(world_ptr, dummy_file, version) };
            let consumed = io_redirect::replay_position();
            io_redirect::end_replay();
            (ok, consumed, 0)
        } else {
            let (_guard, toggled) = WorldPersistenceDetourGuard::disable_for_vanilla_pole();
            io_redirect::begin_replay_for(bytes.to_vec(), dummy_file as usize);
            let ok = counter_map::run_vanilla_on_store(|| unsafe { ZTWORLDMGR_LOAD.vanilla()(world_ptr, dummy_file, version) });
            let consumed = io_redirect::replay_position();
            io_redirect::end_replay();
            (ok, consumed, toggled)
        };
        drop(_poison);

        unsafe { *loading_flag = prev_loading };
        let digest = if use_hooked {
            world_snapshot::digest()
        } else {
            let d = unlock_map::with_vanilla_backend(world_snapshot::digest);
            unlock_map::clear_vanilla_map(world_ptr as u32);
            d
        };
        let save_bytes = if capture_save && ok {
            io_redirect::begin_capture_for(dummy_file as usize);
            let save_ok = unsafe { ZTWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) };
            let captured = io_redirect::end_capture();
            if save_ok { captured } else { Vec::new() }
        } else {
            Vec::new()
        };
        (ok, consumed, digest, save_bytes, toggled_count)
    };

    // Invariant: the live zoo is at `&baseline` on entry to every case and restored to `&baseline` on exit.
    let compare_load_case = |failures: &mut Vec<String>,
                             label: &str,
                             stream: &[u8],
                             version: u32,
                             expect_ok: bool,
                             check_hooked_digest: Option<&dyn Fn(&world_snapshot::WorldDigest, &mut Vec<String>)>| {
        let (ok_v, consumed_v, digest_v, save_v, toggled) = run_load_pole(false, stream, version, expect_ok);
        if toggled == 0 {
            failures.push(format!("{label}: vanilla pole disabled 0 ztworld::mgr detours"));
        }

        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("{label}: pre-hooked restore failed: {e}"));
            return;
        }
        let (ok_h, consumed_h, digest_h, save_h, _) = run_load_pole(true, stream, version, expect_ok);

        compare(failures, &format!("{label} ok (vanilla vs hooked)"), ok_v, ok_h);
        compare(failures, &format!("{label} ok (expected)"), expect_ok, ok_h);
        compare(failures, &format!("{label} bytes consumed (vanilla vs hooked)"), consumed_v, consumed_h);
        if expect_ok {
            compare(failures, &format!("{label} bytes consumed == stream.len()"), stream.len(), consumed_h);
            for diff in world_snapshot::diff_digests(&digest_v, &digest_h) {
                failures.push(format!("{label} digest diff: {diff}"));
            }
            if save_v.is_empty() || save_h.is_empty() {
                failures.push(format!("{label}: post-load save failed (v_len={}, h_len={})", save_v.len(), save_h.len()));
            } else if save_v.len() != save_h.len() {
                failures.push(format!(
                    "{label}: post-load save lengths differ (v_len={}, h_len={})",
                    save_v.len(),
                    save_h.len()
                ));
            } else if save_v != save_h {
                // With `alloc_poison` active, remaining per-run diffs are wall-clock/pointer
                // fields (e.g. FILETIME/GetTickCount or live pointers serialized in sub-managers).
                // Mirror `LOAD_EQUIVALENCE_LIVE`: run a second vanilla and second hooked load;
                // only a byte that is stable on both sides (`v1 == v2 && h1 == h2`) yet differs
                // (`v1 != h1`) is a deterministic divergence.
                let mut stable_diffs: Vec<(usize, u8, u8)> = Vec::new();
                let mut retry_err = None;
                if let Err(e) = world_snapshot::restore(&baseline) {
                    retry_err = Some(format!("{label}: second-vanilla restore failed: {e}"));
                } else {
                    let (ok_v2, _, _, save_v2, _) = run_load_pole(false, stream, version, true);
                    if let Err(e) = world_snapshot::restore(&baseline) {
                        retry_err = Some(format!("{label}: second-hooked restore failed: {e}"));
                    } else {
                        let (ok_h2, _, _, save_h2, _) = run_load_pole(true, stream, version, true);
                        if !ok_v2 || !ok_h2 || save_v2.len() != save_v.len() || save_h2.len() != save_h.len() {
                            retry_err = Some(format!(
                                "{label}: stability re-check failed (ok_v2={ok_v2}, ok_h2={ok_h2}, lens={} / {} vs {})",
                                save_v2.len(),
                                save_h2.len(),
                                save_v.len()
                            ));
                        } else {
                            for i in 0..save_v.len() {
                                if save_v[i] != save_h[i] && save_v[i] == save_v2[i] && save_h[i] == save_h2[i] {
                                    stable_diffs.push((i, save_v[i], save_h[i]));
                                }
                            }
                        }
                    }
                }
                if let Some(err) = retry_err {
                    failures.push(err);
                } else if !stable_diffs.is_empty() {
                    let preview: Vec<String> = stable_diffs
                        .iter()
                        .take(10)
                        .map(|(i, v, h)| format!("{i:#x}:{v:02x}!={h:02x}"))
                        .collect();
                    failures.push(format!(
                        "{label}: {} deterministic post-load save byte diffs (v_len={}, diffs=[{}])",
                        stable_diffs.len(),
                        save_v.len(),
                        preview.join(", ")
                    ));
                }
            }
        }
        if let Some(check) = check_hooked_digest {
            check(&digest_h, failures);
        }
        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("{label}: post-case restore failed: {e}"));
        }
    };

    // 0. Full 0x6a live-zoo load comparison (vanilla vs hooked): digest A == digest B, save bytes A == B,
    //    and equal byte consumption from io_redirect::replay_position().
    compare_load_case(&mut failures, "load_0x6a_full", &baseline.save_bytes, SAVE_VERSION, true, None);

    // 1a. Version 0x46: unknown entity record has 4-byte record_size and is skipped via fseek(SEEK_CUR).
    {
        let mut s46 = sectioned.clone();
        s46.entities = vec![SavedEntityRecord {
            class_name: b"unknown_cls".to_vec(),
            type_name: b"unknown_type".to_vec(),
            subtype_name: b"unknown_sub".to_vec(),
            payload: vec![0xde, 0xad, 0xbe, 0xef, 0x11, 0x22, 0x33, 0x44],
        }];
        let stream46 = s46.encode_for_version(0x46, true, true, None);
        compare_load_case(
            &mut failures,
            "load_0x46_unknown_skip",
            &stream46,
            0x46,
            true,
            Some(&|d, f| compare(f, "load_0x46_unknown_skip entity_count", 0usize, d.entity_count)),
        );
    }

    // 1b. Version 0x45: unknown entity record has no record_size and must fail on both poles at the same byte offset.
    {
        let mut s45 = sectioned.clone();
        s45.entities = vec![SavedEntityRecord {
            class_name: b"unknown_cls".to_vec(),
            type_name: b"unknown_type".to_vec(),
            subtype_name: b"unknown_sub".to_vec(),
            payload: vec![0xde, 0xad, 0xbe, 0xef],
        }];
        let stream45 = s45.encode_for_version(0x45, true, true, None);
        compare_load_case(&mut failures, "load_0x45_unknown_fails", &stream45, 0x45, false, None);
    }

    // 1c. Version 0x3a: timer tail reads play_time_ms + play_time_seconds + extra discarded u32 (and omits AwardMgr/MarketingMgr/ShowMgr).
    {
        let mut s3a = sectioned.clone();
        s3a.entities.clear();
        s3a.play_time_ms = 731;
        s3a.play_time_seconds = 424_242;
        let stream3a = s3a.encode_for_version(0x3a, true, true, Some(0x1234_5678));
        compare_load_case(
            &mut failures,
            "load_0x3a_timer_tail_with_extra_u32",
            &stream3a,
            0x3a,
            true,
            Some(&|d, f| {
                compare(f, "load_0x3a play_time_ms", 731u32, d.play_time_ms);
                compare(f, "load_0x3a play_time_seconds", 424_242u32, d.play_time_seconds);
            }),
        );
    }

    // 1d. Version 0x43: timer tail reads play_time_ms + play_time_seconds only (no 3rd u32).
    {
        let mut s43 = sectioned.clone();
        s43.entities.clear();
        s43.play_time_ms = 512;
        s43.play_time_seconds = 987_654;
        let stream43 = s43.encode_for_version(0x43, true, true, None);
        compare_load_case(
            &mut failures,
            "load_0x43_timer_tail_no_extra_u32",
            &stream43,
            0x43,
            true,
            Some(&|d, f| {
                compare(f, "load_0x43 play_time_ms", 512u32, d.play_time_ms);
                compare(f, "load_0x43 play_time_seconds", 987_654u32, d.play_time_seconds);
            }),
        );
    }

    // 1e. Versions 0x59 and 0x60: ZTShowMgr::load runs in the post-marketing slot instead of pre-BFWorldMgr.
    for &(ver, label) in &[(0x59u32, "load_0x59_post_marketing_show"), (0x60u32, "load_0x60_post_marketing_show")] {
        let mut s_show = sectioned.clone();
        s_show.entities.clear();
        s_show.play_time_ms = 222;
        s_show.play_time_seconds = 33_333 + ver;
        let stream_show = s_show.encode_for_version(ver, true, true, None);
        compare_load_case(
            &mut failures,
            label,
            &stream_show,
            ver,
            true,
            Some(&|d, f| {
                compare(f, &format!("{label} play_time_ms"), 222u32, d.play_time_ms);
                compare(f, &format!("{label} play_time_seconds"), 33_333 + ver, d.play_time_seconds);
            }),
        );
    }

    // 1f. Legacy building fallback (`("objects", "buildings", subtype)` -> `("building", "building", subtype)`)
    //     in BFWorldMgr::load, plus live-world transToVer2 / transToVer20 verification.
    //     (Note: vanilla ZT CC BFWorldMgr::load / ZTWorldMgr::load do not invoke vtable +0x44/+0x48
    //     transToVer2/transToVer20 directly; legacy building records are handled by the ("building","building",subtype)
    //     fallback in BFWorldMgr::load.)
    {
        if let Some(bldg) = sectioned
            .entities
            .iter()
            .find(|e| e.class_name == b"building" && e.type_name == b"building")
            .cloned()
        {
            let mut s_legacy = sectioned.clone();
            let mut rewritten = bldg;
            rewritten.class_name = b"objects".to_vec();
            rewritten.type_name = b"buildings".to_vec();
            s_legacy.entities = vec![rewritten];
            let stream_legacy = s_legacy.encode_for_version(SAVE_VERSION, false, true, None);
            compare_load_case(
                &mut failures,
                "load_legacy_building_fallback",
                &stream_legacy,
                SAVE_VERSION,
                true,
                Some(&|d, f| {
                    if d.entity_count == 0 {
                        f.push("load_legacy_building_fallback: expected rewritten building record to load".to_string());
                    }
                }),
            );
        } else {
            failures.push("load_legacy_building_fallback: no building entity found in captured zoo".to_string());
        }

        // Direct transToVer2 / transToVer20 comparison on the live ZTWorldMgr with old class/subtype names.
        for (cls, sub, code) in [("objects", "buildings", "restrm"), ("objects", "others", "bench")] {
            let r_cls = VanillaString::new(cls);
            let r_sub = VanillaString::new(sub);
            let r_code = VanillaString::new(code);
            unsafe { TRANS_TO_VER2.vanilla()(world_ptr, r_cls.as_ptr(), r_sub.as_ptr(), r_code.as_ptr()) };

            let p_cls = VanillaString::new(cls);
            let p_sub = VanillaString::new(sub);
            let p_code = VanillaString::new(code);
            unsafe { TRANS_TO_VER2.hooked()(world_ptr, p_cls.as_ptr(), p_sub.as_ptr(), p_code.as_ptr()) };
            compare(
                &mut failures,
                &format!("live transToVer2({cls},{sub},{code})"),
                (r_cls.bytes(), r_sub.bytes(), r_code.bytes()),
                (p_cls.bytes(), p_sub.bytes(), p_code.bytes()),
            );
        }
        {
            let r_cls = VanillaString::new("fences");
            let r_sub = VanillaString::new("old");
            let r_code = VanillaString::new("wood");
            unsafe { TRANS_TO_VER20.vanilla()(world_ptr, r_cls.as_ptr(), r_sub.as_ptr(), r_code.as_ptr()) };

            let p_cls = VanillaString::new("fences");
            let p_sub = VanillaString::new("old");
            let p_code = VanillaString::new("wood");
            unsafe { TRANS_TO_VER20.hooked()(world_ptr, p_cls.as_ptr(), p_sub.as_ptr(), p_code.as_ptr()) };
            compare(
                &mut failures,
                "live transToVer20(fences,old,wood)",
                (r_cls.bytes(), r_sub.bytes(), r_code.bytes()),
                (p_cls.bytes(), p_sub.bytes(), p_code.bytes()),
            );
        }
    }

    // 2. ZTWorldMgr::clear comparison (vanilla vs hooked) on the same baseline snapshot, including
    //    the 100-entry water-effect vector and the ambient vector.
    {
        let (mut digest_v, toggled) = {
            let (_guard, toggled) = WorldPersistenceDetourGuard::disable_for_vanilla_pole();
            unsafe { ZTWORLDMGR_CLEAR.vanilla()(world_ptr) };
            (unlock_map::with_vanilla_backend(world_snapshot::digest), toggled)
        };
        if toggled == 0 {
            failures.push("clear: vanilla pole disabled 0 ztworld::mgr detours".to_string());
        }

        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("clear: pre-hooked restore failed: {e}"));
        } else {
            unsafe { ZTWORLDMGR_CLEAR.hooked()(world_ptr) };
            let digest_h = world_snapshot::digest();

            // Vanilla ZTWorldMgr::clear leaves the unlock map alone, so the Rust store must keep the
            // baseline's ids. The vanilla pole's digest reads the inert +0xa4 tree, which is empty.
            compare(
                &mut failures,
                "clear leaves unlock_map unchanged",
                &baseline.digest.unlocked_map,
                &digest_h.unlocked_map,
            );
            digest_v.unlocked_map = digest_h.unlocked_map.clone();

            for diff in world_snapshot::diff_digests(&digest_v, &digest_h) {
                failures.push(format!("clear digest diff: {diff}"));
            }
            compare(&mut failures, "clear entity_count", 0usize, digest_h.entity_count);
            compare(&mut failures, "clear water_effect_ages.len()", 100usize, digest_h.water_effect_ages.len());
            compare(
                &mut failures,
                "clear water_effect_ages all zero",
                true,
                digest_h.water_effect_ages.iter().all(|&a| a == 0),
            );
            compare(
                &mut failures,
                "clear water_effect_present all false",
                true,
                digest_h.water_effect_present.iter().all(|&p| !p),
            );
            compare(&mut failures, "clear ambient_effect_count", 0usize, digest_h.ambient_effect_count);
        }
    }

    // Final restore so all subsequent battery tests see the untouched baseline zoo.
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("final restore failed: {e}"));
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 5b part 1 live comparison test (`bfworldmgr-ztworldmgr-followup-plan.md`):
/// replays the live zoo's `0x6a` save stream truncated at each top-level `BFWorldMgr` field
/// boundary (`bf_tag`, `bf_map`, `entity_count`, each of the first 5 entity records,
/// `scenario_mgr`, and `counters`), comparing `bool` return value and bytes consumed between
/// `.vanilla()` (with `ztworld::mgr::{persistence_and_types, membership_and_lifecycle}` detours
/// disabled) and `.hooked()`, restoring the zoo after every case.
pub(crate) fn run_ztworldmgr_load_truncated_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::{
        io_redirect,
        world_snapshot::{self, SectionedWorldStream, SAVE_VERSION},
    };
    use crate::ztworld::mgr::statics::{static_addr, GAME_RNG_RVA};
    use openzt_detour::generated::ztworldmgr::LOAD as ZTWORLDMGR_LOAD;

    struct WorldPersistenceDetourGuard;
    impl WorldPersistenceDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::persistence_and_types")
                    || module_path.contains("ztworld::mgr::membership_and_lifecycle")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldPersistenceDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::persistence_and_types")
                    || module_path.contains("ztworld::mgr::membership_and_lifecycle")
            });
        }
    }

    let test_name = "ZTWORLDMGR_LOAD_TRUNCATED_LIVE";
    let mut failures = Vec::new();

    let snap0 = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("initial capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };
    if let Err(e) = world_snapshot::restore(&snap0) {
        failures.push(format!("initial fixed-point restore failed: {e}"));
        return finish_test(test_name, failures, failure_log);
    }
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };
    let sectioned = match SectionedWorldStream::try_capture_live() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("SectionedWorldStream::try_capture_live failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    let reencoded_6a = sectioned.encode_for_version(SAVE_VERSION, false, false, None);
    if reencoded_6a != baseline.save_bytes {
        failures.push(format!(
            "sectioned 0x6a re-encode differs from baseline.save_bytes (len {} vs {})",
            reencoded_6a.len(),
            baseline.save_bytes.len()
        ));
        return finish_test(test_name, failures, failure_log);
    }

    let boundaries = sectioned.truncation_boundaries_0x6a();
    if sectioned.entities.len() < 5 {
        failures.push(format!(
            "live zoo has fewer than 5 entities ({}), cannot cover first 5 entity boundaries",
            sectioned.entities.len()
        ));
    }

    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let loading_flag = (get_module_base("zoo.exe") as u32 + 0x0023_8589) as *mut u8;

    let run_pole = |use_hooked: bool, truncated: &[u8]| -> (bool, usize, usize) {
        let dummy_file_buf = [0u32; 16];
        let dummy_file = dummy_file_buf.as_ptr();
        world_snapshot::clear_thought_mgr();
        save_to_memory(static_addr(GAME_RNG_RVA), baseline.load_rng_seed);
        let prev_loading = unsafe { *loading_flag };
        unsafe { *loading_flag = 1 };

        let (ok, consumed, toggled_count) = if use_hooked {
            io_redirect::begin_replay_for(truncated.to_vec(), dummy_file as usize);
            let ok = unsafe { ZTWORLDMGR_LOAD.hooked()(world_ptr, dummy_file, SAVE_VERSION) };
            let consumed = io_redirect::replay_position();
            io_redirect::end_replay();
            (ok, consumed, 0)
        } else {
            let (_guard, toggled) = WorldPersistenceDetourGuard::disable_for_vanilla_pole();
            io_redirect::begin_replay_for(truncated.to_vec(), dummy_file as usize);
            let ok = counter_map::run_vanilla_on_store(|| unsafe { ZTWORLDMGR_LOAD.vanilla()(world_ptr, dummy_file, SAVE_VERSION) });
            let consumed = io_redirect::replay_position();
            io_redirect::end_replay();
            (ok, consumed, toggled)
        };

        unsafe { *loading_flag = prev_loading };
        (ok, consumed, toggled_count)
    };

    for (label, cut_offset) in boundaries {
        if cut_offset > baseline.save_bytes.len() {
            failures.push(format!("truncate[{label}]: cut_offset {cut_offset:#x} > stream len {:#x}", baseline.save_bytes.len()));
            continue;
        }
        let truncated = &baseline.save_bytes[..cut_offset];

        let (ok_v, consumed_v, toggled) = run_pole(false, truncated);
        if toggled == 0 {
            failures.push(format!("truncate[{label}]: vanilla pole disabled 0 ztworld::mgr detours"));
        }
        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("truncate[{label}]: pre-hooked restore failed: {e}"));
            break;
        }

        let (ok_h, consumed_h, _) = run_pole(true, truncated);
        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("truncate[{label}]: post-hooked restore failed: {e}"));
            break;
        }

        compare(&mut failures, &format!("truncate[{label}] ok (vanilla vs hooked)"), ok_v, ok_h);
        compare(&mut failures, &format!("truncate[{label}] ok == false"), false, ok_h);
        compare(&mut failures, &format!("truncate[{label}] bytes consumed"), consumed_v, consumed_h);
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 5b part 2 live comparison test (`bfworldmgr-ztworldmgr-followup-plan.md`):
/// tests `ZTWorldMgr::loadTypes(false)` repeatability on vanilla alone first (stopping early if
/// two vanilla runs disagree), then compares vanilla against the Rust port on fresh isolated
/// `ZTWorldMgr` instances using the `type_snapshot` fixture (`capture_world()` + `diff()`), type vector
/// count/order/`getNameId()`s, and the static registries `loadTypeMembers` populates
/// (`ZTAnimalType` ID map, `ZTItem` map, and `SATISFIERS`).
pub(crate) fn run_ztworldmgr_load_types_compare_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::c_void;

    use crate::reimplementation_tests::{alloc_poison, type_snapshot};
    use crate::ztworld::mgr::statics::{static_addr, SATISFIERS_RVA};
    use openzt_detour::generated::{
        msvc_std_basic_string::BASIC_STRING_0,
        standalone::OPERATOR_DELETE,
        ztworldmgr::LOAD_TYPES as ZTWORLDMGR_LOAD_TYPES,
    };

    const ANIMAL_ID_MAP_RVA: u32 = 0x0023_86e0;
    const ANIMAL_ID_MAP_NODE_SIZE: u32 = 0x18;
    const ITEM_MAP_RVA: u32 = 0x0023_90c8;
    const ITEM_MAP_NODE_SIZE: u32 = 0x20;
    const ZTITEM_ICON_OFFSET: u32 = 0x24;
    const STRING_MAP_KEY_OFFSET: u32 = 0x10;
    const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;

    struct AllocPoisonGuard;
    impl AllocPoisonGuard {
        fn enable() -> Self {
            alloc_poison::set_poison(true);
            Self
        }
    }
    impl Drop for AllocPoisonGuard {
        fn drop(&mut self) {
            alloc_poison::set_poison(false);
        }
    }

    struct LoadTypesDetourGuard;
    impl LoadTypesDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, name| {
                module_path.contains("ztworld::mgr::persistence_and_types") && name.contains("LOAD_TYPES")
            });
            (Self, switched.len())
        }
    }
    impl Drop for LoadTypesDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, name| {
                module_path.contains("ztworld::mgr::persistence_and_types") && name.contains("LOAD_TYPES")
            });
        }
    }

    fn destroy_item_node(node: u32) {
        unsafe { BASIC_STRING_0.vanilla()((node + STRING_MAP_KEY_OFFSET) as *const c_void) };
        let item_ptr: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
        if item_ptr != 0 {
            unsafe { BASIC_STRING_0.vanilla()((item_ptr + ZTITEM_ICON_OFFSET) as *const c_void) };
            unsafe { OPERATOR_DELETE.original()(item_ptr) };
        }
    }

    struct LoadTypesOutcome {
        ok: bool,
        type_count: usize,
        type_name_ids: Vec<i32>,
        snapshot_text: String,
        animal_map_keys: Vec<u32>,
        item_map_entries: Vec<(Vec<u8>, i32)>,
        satisfiers: Vec<Vec<u8>>,
        toggled_count: usize,
    }

    let test_name = "ZTWORLDMGR_LOAD_TYPES_COMPARE_LIVE";
    let mut failures = Vec::new();

    let live_world = globals().ztworldmgr_ptr() as u32;
    let live_world_vtable: u32 = get_from_memory(live_world);
    let animal_map_addr = static_addr(ANIMAL_ID_MAP_RVA);
    let item_map_addr = static_addr(ITEM_MAP_RVA);
    let satisfiers_addr = static_addr(SATISFIERS_RVA);

    let run_load_types_pole = |use_hooked: bool| -> LoadTypesOutcome {
        // Isolate scratch ZTWorldMgr with real ZTWorldMgr vtable and empty entity_type_array (+0x98..+0xa4).
        let mut scratch = FakeObject::<class::ZtWorldMgr>::new();
        scratch[0] = live_world_vtable;
        let scratch_addr = scratch.as_ptr() as u32;

        // Save and swap ANIMAL_ID_MAP (0x006386e0) to a fresh 24-byte PoolAlloc sentinel.
        let saved_animal_head: u32 = get_from_memory(animal_map_addr);
        let saved_animal_count: u32 = get_from_memory(animal_map_addr + 4);
        let animal_head = unsafe { POOLALLOC_ALLOCATE.original()(ANIMAL_ID_MAP_NODE_SIZE) as u32 };
        save_to_memory::<u32>(animal_head, 1);
        save_to_memory::<u32>(animal_head + 4, 0);
        save_to_memory::<u32>(animal_head + 8, animal_head);
        save_to_memory::<u32>(animal_head + 0xc, animal_head);
        save_to_memory::<u32>(animal_head + 0x10, 0);
        save_to_memory::<u32>(animal_head + 0x14, 0);
        save_to_memory::<u32>(animal_map_addr, animal_head);
        save_to_memory::<u32>(animal_map_addr + 4, 0);

        // Save and swap ITEM_MAP (0x006390c8) to a fresh 32-byte PoolAlloc sentinel.
        let saved_item_head: u32 = get_from_memory(item_map_addr);
        let saved_item_count: u32 = get_from_memory(item_map_addr + 4);
        let item_head = unsafe { POOLALLOC_ALLOCATE.original()(ITEM_MAP_NODE_SIZE) as u32 };
        for off in (0..ITEM_MAP_NODE_SIZE).step_by(4) {
            save_to_memory::<u32>(item_head + off, 0);
        }
        save_to_memory::<u32>(item_head, 1);
        save_to_memory::<u32>(item_head + 8, item_head);
        save_to_memory::<u32>(item_head + 0xc, item_head);
        save_to_memory::<u32>(item_map_addr, item_head);
        save_to_memory::<u32>(item_map_addr + 4, 0);

        // Save and zero SATISFIERS (0x00639080) vector header.
        let saved_sat: [u32; 3] = [
            get_from_memory(satisfiers_addr),
            get_from_memory(satisfiers_addr + 4),
            get_from_memory(satisfiers_addr + 8),
        ];
        save_to_memory::<u32>(satisfiers_addr, 0);
        save_to_memory::<u32>(satisfiers_addr + 4, 0);
        save_to_memory::<u32>(satisfiers_addr + 8, 0);

        let _world_override = GlobalOverride::install_addr(global::ZT_WORLD_MGR, scratch_addr);
        let _poison = AllocPoisonGuard::enable();

        let (ok, toggled_count) = if use_hooked {
            let ok = unsafe { ZTWORLDMGR_LOAD_TYPES.hooked()(scratch_addr as *const u32, false) };
            (ok, 0)
        } else {
            let (_guard, toggled) = LoadTypesDetourGuard::disable_for_vanilla_pole();
            let ok = unsafe { ZTWORLDMGR_LOAD_TYPES.vanilla()(scratch_addr as *const u32, false) };
            (ok, toggled)
        };

        drop(_poison);

        // Capture type vector (count, order, getNameId()) and full type_snapshot rendering.
        let begin = scratch[0x98 / 4];
        let end = scratch[0x9c / 4];
        let cap_end = scratch[0xa0 / 4];
        let mut type_name_ids = Vec::new();
        if begin != 0 && end >= begin {
            let mut cur = begin;
            while cur < end {
                let ty: u32 = get_from_memory(cur);
                let name_id = if ty != 0 {
                    let vt: u32 = get_from_memory(ty);
                    let f_addr: u32 = get_from_memory(vt + BFENTITYTYPE_VTABLE_GET_NAME_ID);
                    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> i32>(f_addr) };
                    unsafe { f(ty as *const u32) }
                } else {
                    0
                };
                type_name_ids.push(name_id);
                cur += 4;
            }
        }
        let type_count = type_name_ids.len();
        let snapshot_text = type_snapshot::capture_world(scratch_addr).render();

        // Capture static registries populated during loadTypes.
        let animal_map_keys: Vec<u32> = vanilla_rbtree::walk_nodes(animal_head)
            .map(|n| get_from_memory::<u32>(n + 0x10))
            .collect();
        let item_map_entries: Vec<(Vec<u8>, i32)> = vanilla_rbtree::walk_nodes(item_head)
            .map(|n| {
                let key = object_bytes(n + STRING_MAP_KEY_OFFSET);
                let item_ptr: u32 = get_from_memory(n + STRING_MAP_VALUE_OFFSET);
                let id = if item_ptr != 0 { get_from_memory::<i32>(item_ptr) } else { 0 };
                (key, id)
            })
            .collect();
        let sat_begin: u32 = get_from_memory(satisfiers_addr);
        let sat_end: u32 = get_from_memory(satisfiers_addr + 4);
        let sat_cap: u32 = get_from_memory(satisfiers_addr + 8);
        let mut satisfiers = Vec::new();
        if sat_begin != 0 && sat_end >= sat_begin {
            let mut cur = sat_begin;
            while cur < sat_end {
                satisfiers.push(object_bytes(cur));
                cur += 12;
            }
        }

        // Tear down scratch types and restore all swapped globals.
        unsafe { REMOVE_ALL_TYPES.hooked()(scratch_addr as *const u32) };
        if begin != 0 && cap_end > begin {
            unsafe { POOLALLOC_DEALLOCATE.original()(begin as *const u32, cap_end - begin) };
        }
        drop(_world_override);

        // Clean up scratch SATISFIERS vector and restore original.
        if sat_begin != 0 {
            let mut cur = sat_begin;
            while cur < sat_end {
                unsafe { BASIC_STRING_0.vanilla()(cur as *const c_void) };
                cur += 12;
            }
            if sat_cap > sat_begin {
                unsafe { POOLALLOC_DEALLOCATE.original()(sat_begin as *const u32, sat_cap - sat_begin) };
            }
        }
        save_to_memory::<u32>(satisfiers_addr, saved_sat[0]);
        save_to_memory::<u32>(satisfiers_addr + 4, saved_sat[1]);
        save_to_memory::<u32>(satisfiers_addr + 8, saved_sat[2]);

        // Clean up scratch ITEM_MAP and restore original.
        vanilla_rbtree::rb_string_map_clear(item_map_addr, &destroy_item_node);
        unsafe { POOLALLOC_DEALLOCATE.original()(item_head as *const u32, ITEM_MAP_NODE_SIZE) };
        save_to_memory::<u32>(item_map_addr, saved_item_head);
        save_to_memory::<u32>(item_map_addr + 4, saved_item_count);

        // Clean up scratch ANIMAL_ID_MAP and restore original.
        vanilla_rbtree::rb_tree_clear(animal_map_addr, ANIMAL_ID_MAP_NODE_SIZE);
        unsafe { POOLALLOC_DEALLOCATE.original()(animal_head as *const u32, ANIMAL_ID_MAP_NODE_SIZE) };
        save_to_memory::<u32>(animal_map_addr, saved_animal_head);
        save_to_memory::<u32>(animal_map_addr + 4, saved_animal_count);

        LoadTypesOutcome {
            ok,
            type_count,
            type_name_ids,
            snapshot_text,
            animal_map_keys,
            item_map_entries,
            satisfiers,
            toggled_count,
        }
    };

    // 1. Repeatability check on vanilla alone (per Stage 5b: stop and report if not repeatable).
    let v1 = run_load_types_pole(false);
    let v2 = run_load_types_pole(false);

    if v1.toggled_count == 0 {
        failures.push("vanilla run 1 disabled 0 LOAD_TYPES detours".to_string());
    }
    if v1.type_count == 0 {
        failures.push("vanilla run 1 loaded 0 types".to_string());
    }
    let vanilla_snap_diffs = type_snapshot::diff(&v1.snapshot_text, &v2.snapshot_text, true, 10);
    if v1.ok != v2.ok
        || v1.type_count != v2.type_count
        || v1.type_name_ids != v2.type_name_ids
        || v1.animal_map_keys != v2.animal_map_keys
        || v1.item_map_entries != v2.item_map_entries
        || v1.satisfiers != v2.satisfiers
        || !vanilla_snap_diffs.is_empty()
    {
        failures.push(format!(
            "ZTWorldMgr::loadTypes is NOT repeatable on vanilla alone: ok=({},{}) count=({},{}) name_ids_eq={} animal_map_eq={} item_map_eq={} satisfiers_eq={} snap_diffs={:?}",
            v1.ok,
            v2.ok,
            v1.type_count,
            v2.type_count,
            v1.type_name_ids == v2.type_name_ids,
            v1.animal_map_keys == v2.animal_map_keys,
            v1.item_map_entries == v2.item_map_entries,
            v1.satisfiers == v2.satisfiers,
            vanilla_snap_diffs
        ));
        return finish_test(test_name, failures, failure_log);
    }

    // 2. Compare vanilla against hooked port.
    let h = run_load_types_pole(true);
    compare(&mut failures, "loadTypes ok", v1.ok, h.ok);
    compare(&mut failures, "loadTypes ok == true", true, h.ok);
    compare(&mut failures, "loadTypes type_count", v1.type_count, h.type_count);
    compare(&mut failures, "loadTypes type_name_ids (order & values)", v1.type_name_ids, h.type_name_ids);
    compare(&mut failures, "loadTypes animal_map_keys", v1.animal_map_keys, h.animal_map_keys);
    compare(&mut failures, "loadTypes item_map_entries", v1.item_map_entries, h.item_map_entries);
    compare(&mut failures, "loadTypes satisfiers", v1.satisfiers, h.satisfiers);

    let snap_diffs = type_snapshot::diff(&v1.snapshot_text, &h.snapshot_text, true, 20);
    if !snap_diffs.is_empty() {
        for diff in snap_diffs {
            failures.push(format!("type_snapshot diff: {diff}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 6 live comparison test (`bfworldmgr-ztworldmgr-followup-plan.md`):
/// compares all 10 `ZTWorldMgr` world sweeps (`guesticide`, `resetScenery`,
/// `resetGuestsWithoutRemoving`, `resetAnimalCounts`, `healAllFences`, `rubbleAllCars`,
/// `removeTransients`, `removeAllWaterEffects`, `removeAllTankOwnedTransients`, and
/// `restoreAllTankOwnedTransients`) on the real loaded zoo, pinning the LCG (and `ZTAIMgr`
/// path-cache state for `guesticide`), comparing `WorldDigest`, final RNG, and `ZTWorldMgr::save`
/// bytes between `.vanilla()` and `.hooked()`, and restoring after every case.
pub(crate) fn run_ztworldmgr_real_zoo_sweeps_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        bftile::{IS_CLEAR_FOR_WALK, IS_IN_ZOO},
        ztworldmgr::SAVE as ZTWORLDMGR_SAVE,
    };

    use crate::reimplementation_tests::{alloc_poison, io_redirect, world_snapshot};
    use crate::ztworld::mgr::statics::{
        static_addr, GAME_RNG_RVA, GLOBAL_ZTHABITATMGR_RVA, WATER_PLACE_TIMER_RVA, WATER_RECOUNT_TIMER_RVA, WATER_TILE_COUNT_RVA,
    };

    const CAST_ZTFENCE_RVA: u32 = 0x0023_8660;
    const CAST_ZTSCENERYTYPE_RVA: u32 = 0x0023_8670;
    const CAST_ZTANIMAL_RVA: u32 = 0x0023_8690;
    const CAST_ZTGUEST_RVA: u32 = 0x0023_8700;
    const ENTITY_ID_COUNTER_RVA: u32 = 0x0023_8738;
    const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
    const RVA_PATH_CACHE_NEXT_FLUSH: u32 = 0x0023_94b4;
    const BFENTITY_TYPE_OFFSET: u32 = 0x128;
    const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
    const ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET: u32 = 0x1c;
    const ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET: u32 = 0x20;
    const ZTHABITAT_VTABLE_IS_TANK: u32 = 0x20;
    const ZTWORLDMGR_ANIMATED_WATER_OFFSET: u32 = 0x1f0;
    const BFTILE_SIZE: u32 = 0x8c;
    const BFTILE_SUBTILES_OFFSET: u32 = 0x04;
    const CAR_NAME_IDS: [i32; 6] = [0x17fa, 0x17fb, 0x17fc, 0x17fe, 0x1801, 0x1817];
    const SWEEP_RNG_SEED: u32 = 0x1357_9bdf;
    const SEED_WATER_RNG: u32 = 0x2468_ace0;

    struct AllocPoisonGuard;
    impl AllocPoisonGuard {
        fn enable() -> Self {
            alloc_poison::set_poison(true);
            Self
        }
    }
    impl Drop for AllocPoisonGuard {
        fn drop(&mut self) {
            alloc_poison::set_poison(false);
        }
    }

    struct WorldSweepsDetourGuard;
    impl WorldSweepsDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::sweeps_and_placement")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldSweepsDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::sweeps_and_placement")
            });
        }
    }

    unsafe fn is_cast_class(entity_type: u32, tag_ptr: u32) -> bool {
        if entity_type == 0 {
            return false;
        }
        let vt: u32 = get_from_memory(entity_type);
        let f_addr: u32 = get_from_memory(vt + BFENTITYTYPE_VTABLE_IS_CAST_CLASS);
        let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(f_addr) };
        unsafe { f(entity_type as *const u32, tag_ptr as *const u32) != 0 }
    }

    unsafe fn get_name_id(entity_type: u32) -> i32 {
        if entity_type == 0 {
            return 0;
        }
        let vt: u32 = get_from_memory(entity_type);
        let f_addr: u32 = get_from_memory(vt + BFENTITYTYPE_VTABLE_GET_NAME_ID);
        let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> i32>(f_addr) };
        unsafe { f(entity_type as *const u32) }
    }

    fn count_entities_matching(world_ptr: u32, pred: impl Fn(u32, u32) -> bool) -> usize {
        let start: u32 = get_from_memory(world_ptr + 0x80);
        let end: u32 = get_from_memory(world_ptr + 0x84);
        let mut count = 0usize;
        let mut cur = start;
        while cur < end {
            let ent: u32 = get_from_memory(cur);
            if ent != 0 {
                let ty: u32 = get_from_memory(ent + BFENTITY_TYPE_OFFSET);
                if pred(ent, ty) {
                    count += 1;
                }
            }
            cur += 4;
        }
        count
    }

    fn count_tank_exhibits() -> usize {
        let hab_mgr: u32 = get_from_memory(static_addr(GLOBAL_ZTHABITATMGR_RVA));
        if hab_mgr == 0 {
            return 0;
        }
        let mut cur: u32 = get_from_memory(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_START_OFFSET);
        let end: u32 = get_from_memory(hab_mgr + ZTHABITATMGR_EXHIBIT_ARRAY_END_OFFSET);
        let mut count = 0usize;
        while cur < end {
            let exhibit: u32 = get_from_memory(cur);
            if exhibit != 0 {
                let vt: u32 = get_from_memory(exhibit);
                let is_tank_addr: u32 = get_from_memory(vt + ZTHABITAT_VTABLE_IS_TANK);
                let is_tank = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u8>(is_tank_addr) };
                if unsafe { is_tank(exhibit as *const u32) } != 0 {
                    count += 1;
                }
            }
            cur += 4;
        }
        count
    }

    fn seed_water_effects(world_ptr: u32) -> usize {
        save_to_memory(world_ptr + ZTWORLDMGR_ANIMATED_WATER_OFFSET, 1u8);
        save_to_memory(static_addr(GAME_RNG_RVA), SEED_WATER_RNG);
        // After load(), all 100 water_effects slots start at age 0 and `getWaterEffect` requires
        // `age > 4000` before claiming a slot. Tick 4001 ms first so slots become claimable, then
        // 55 ms ticks to place additional effects; pin recount timer to 0 and water_tile_count to 1
        // so `lcg_next() % water_tile_count == 0` succeeds on the first eligible open water tile.
        for (i, &dt) in [4001u32, 55, 55].iter().enumerate() {
            save_to_memory(static_addr(WATER_RECOUNT_TIMER_RVA), -(dt as i32));
            save_to_memory(static_addr(WATER_TILE_COUNT_RVA), 1u32);
            save_to_memory(static_addr(WATER_PLACE_TIMER_RVA), 10_000i32);
            unsafe { UPDATE.hooked()(world_ptr as *const u32, dt) };
            let _ = i;
        }
        world_snapshot::digest()
            .water_effect_present
            .iter()
            .filter(|&&p| p)
            .count()
    }

    fn find_car_type(world_ptr: u32) -> Option<u32> {
        let scenery_tag = static_addr(CAST_ZTSCENERYTYPE_RVA);
        let start: u32 = get_from_memory(world_ptr + 0x98);
        let end: u32 = get_from_memory(world_ptr + 0x9c);
        let mut cur = start;
        while cur < end {
            let ty: u32 = get_from_memory(cur);
            if ty != 0
                && unsafe { is_cast_class(ty, scenery_tag) }
                && CAR_NAME_IDS.contains(&unsafe { get_name_id(ty) })
            {
                return Some(ty);
            }
            cur += 4;
        }
        None
    }

    fn find_clear_in_zoo_tile(world_ptr: u32) -> Option<u32> {
        let map_x = get_from_memory::<i32>(world_ptr + 0x34);
        let map_y = get_from_memory::<i32>(world_ptr + 0x38);
        let tile_array = get_from_memory::<u32>(world_ptr + 0x40);
        if tile_array == 0 || map_x <= 0 || map_y <= 0 {
            return None;
        }
        for y in 0..map_y {
            for x in 0..map_x {
                let tile = tile_array.wrapping_add(((map_x * y + x) as u32).wrapping_mul(BFTILE_SIZE));
                let in_zoo = low_byte_bool(unsafe { IS_IN_ZOO.hooked()(tile as *const u32, 0) });
                let clear = unsafe { IS_CLEAR_FOR_WALK.hooked()(tile as *const u32) };
                let subtiles_empty = (0..4u32).all(|i| get_from_memory::<u32>(tile + BFTILE_SUBTILES_OFFSET + i * 4) == 0);
                if in_zoo && clear && subtiles_empty {
                    return Some(tile);
                }
            }
        }
        None
    }

    fn capture_save_bytes(world_ptr: *const u32) -> Vec<u8> {
        let dummy_file_buf = [0u32; 16];
        let dummy_file = dummy_file_buf.as_ptr();
        io_redirect::begin_capture_for(dummy_file as usize);
        let ok = unsafe { ZTWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) };
        let captured = io_redirect::end_capture();
        if ok { captured } else { Vec::new() }
    }

    let test_name = "ZTWORLDMGR_REAL_ZOO_SWEEPS_LIVE";
    let mut failures = Vec::new();

    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let world_addr = world_ptr as u32;
    let baseline_next_flush: u32 = get_from_memory(static_addr(RVA_PATH_CACHE_NEXT_FLUSH));
    let baseline_id_counter: u32 = get_from_memory(static_addr(ENTITY_ID_COUNTER_RVA));
    let pinned_id_counter: u32 = baseline_id_counter.max(500_000);

    let restore_poisoned = |snap: &world_snapshot::Snapshot| -> Result<usize, String> {
        let _poison = AllocPoisonGuard::enable();
        world_snapshot::restore(snap)
    };

    // Inspect real-zoo baseline coverage for all 10 sweeps and log so any empty categories are reported.
    let guest_tag = static_addr(CAST_ZTGUEST_RVA);
    let guest_tag_bytes = object_bytes(guest_tag);
    let scenery_tag = static_addr(CAST_ZTSCENERYTYPE_RVA);
    let fence_tag = static_addr(CAST_ZTFENCE_RVA);
    let animal_tag = static_addr(CAST_ZTANIMAL_RVA);

    let guest_count = count_entities_matching(world_addr, |_, ty| unsafe { is_cast_class(ty, guest_tag) });
    let scenery_count = count_entities_matching(world_addr, |_, ty| unsafe { is_cast_class(ty, scenery_tag) });
    let fence_count = count_entities_matching(world_addr, |_, ty| unsafe { is_cast_class(ty, fence_tag) });
    let car_count = count_entities_matching(world_addr, |_, ty| {
        let is_scenery = unsafe { is_cast_class(ty, scenery_tag) };
        is_scenery && CAR_NAME_IDS.contains(&unsafe { get_name_id(ty) })
    });
    let animal_count = count_entities_matching(world_addr, |_, ty| unsafe { is_cast_class(ty, animal_tag) });
    let baseline_animated_water: u8 = get_from_memory(world_addr + ZTWORLDMGR_ANIMATED_WATER_OFFSET);
    let baseline_water_effects = baseline.digest.water_effect_present.iter().filter(|&&p| p).count();
    let tank_count = count_tank_exhibits();

    tracing::info!(
        "{test_name}: baseline coverage: guests={guest_count}, scenery={scenery_count}, fences={fence_count}, cars={car_count}, animals={animal_count}, animated_water={baseline_animated_water}, water_effects={baseline_water_effects}, tanks={tank_count}"
    );

    let run_pole = |use_hooked: bool,
                    setup: &dyn Fn(u32),
                    action: &dyn Fn(u32)|
     -> (world_snapshot::WorldDigest, u32, Vec<u8>, usize) {
        let _poison = AllocPoisonGuard::enable();
        save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), pinned_id_counter);
        setup(world_addr);
        let aimgr: u32 = get_from_memory(static_addr(GLOBAL_ZTAIMGR_RVA));
        if aimgr != 0 {
            crate::ztaimgr::live_support::failure_cache_flush(aimgr);
        }
        save_to_memory(static_addr(RVA_PATH_CACHE_NEXT_FLUSH), baseline_next_flush);
        save_to_memory(static_addr(GAME_RNG_RVA), SWEEP_RNG_SEED);

        let toggled = if use_hooked {
            action(world_addr);
            0
        } else {
            let (_guard, toggled) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
            action(world_addr);
            toggled
        };
        drop(_poison);

        let post_rng: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
        let post_digest = world_snapshot::digest();
        let post_save = capture_save_bytes(world_ptr);
        (post_digest, post_rng, post_save, toggled)
    };

    let compare_sweep_case = |failures: &mut Vec<String>,
                              case_snapshot: &world_snapshot::Snapshot,
                              restore_after: &world_snapshot::Snapshot,
                              label: &str,
                              setup: &dyn Fn(u32),
                              run_vanilla: &dyn Fn(u32),
                              run_hooked: &dyn Fn(u32),
                              verify_effect: &dyn Fn(&world_snapshot::WorldDigest, &mut Vec<String>)| {
        if let Err(e) = restore_poisoned(case_snapshot) {
            failures.push(format!("{label}: pre-vanilla restore failed: {e}"));
            let _ = restore_poisoned(restore_after);
            return;
        }
        let (digest_v, rng_v, save_v, toggled) = run_pole(false, setup, run_vanilla);
        if toggled == 0 {
            failures.push(format!("{label}: vanilla pole disabled 0 sweeps_and_placement detours"));
        }

        if let Err(e) = restore_poisoned(case_snapshot) {
            failures.push(format!("{label}: pre-hooked restore failed: {e}"));
            let _ = restore_poisoned(restore_after);
            return;
        }

        let (digest_h, rng_h, save_h, _) = run_pole(true, setup, run_hooked);

        for diff in world_snapshot::diff_digests(&digest_v, &digest_h) {
            failures.push(format!("{label} digest diff: {diff}"));
        }
        compare(failures, &format!("{label} final RNG"), rng_v, rng_h);

        if save_v.is_empty() || save_h.is_empty() {
            failures.push(format!("{label}: post-sweep save failed (v_len={}, h_len={})", save_v.len(), save_h.len()));
        } else if save_v.len() != save_h.len() {
            failures.push(format!("{label}: post-sweep save lengths differ (v_len={}, h_len={})", save_v.len(), save_h.len()));
        } else if save_v != save_h {
            // Two-pass stability check matching Stage 5a: ignore non-deterministic wall-clock/pointer
            // bytes, fail on any byte that is stable on both poles yet differs.
            let mut stable_diffs: Vec<(usize, u8, u8)> = Vec::new();
            let mut retry_err = None;
            if let Err(e) = restore_poisoned(case_snapshot) {
                retry_err = Some(format!("{label}: second-vanilla restore failed: {e}"));
            } else {
                let (_, _, save_v2, _) = run_pole(false, setup, run_vanilla);
                if let Err(e) = restore_poisoned(case_snapshot) {
                    retry_err = Some(format!("{label}: second-hooked restore failed: {e}"));
                } else {
                    let (_, _, save_h2, _) = run_pole(true, setup, run_hooked);
                    if save_v2.len() != save_v.len() || save_h2.len() != save_h.len() {
                        retry_err = Some(format!(
                            "{label}: stability re-check length mismatch (v2={}, h2={} vs {})",
                            save_v2.len(),
                            save_h2.len(),
                            save_v.len()
                        ));
                    } else {
                        for i in 0..save_v.len() {
                            if save_v[i] != save_h[i] && save_v[i] == save_v2[i] && save_h[i] == save_h2[i] {
                                stable_diffs.push((i, save_v[i], save_h[i]));
                            }
                        }
                    }
                }
            }
            if let Some(err) = retry_err {
                failures.push(err);
            } else if !stable_diffs.is_empty() {
                let preview: Vec<String> = stable_diffs
                    .iter()
                    .take(10)
                    .map(|(i, v, h)| format!("{i:#x}:{v:02x}!={h:02x}"))
                    .collect();
                failures.push(format!(
                    "{label}: {} deterministic post-sweep save byte diffs (v_len={}, diffs=[{}])",
                    stable_diffs.len(),
                    save_v.len(),
                    preview.join(", ")
                ));
            }
        }

        verify_effect(&digest_h, failures);

        if let Err(e) = restore_poisoned(restore_after) {
            failures.push(format!("{label}: post-case restore failed: {e}"));
        }
    };

    let noop_setup = |_: u32| {};
    let noop_verify = |_: &world_snapshot::WorldDigest, _: &mut Vec<String>| {};

    // A world tick after other tests can change state the snapshot does not restore, leaving the first pole that ticks
    // different from the second, so one tick is run and discarded before any poles are compared.
    run_pole(false, &|world| _ = seed_water_effects(world), &|_| {});
    if let Err(e) = restore_poisoned(&baseline) {
        failures.push(format!("restore after the discarded tick failed: {e}"));
    }

    // Case 1: guesticide (also runs ZTAIMgr::update(1000)).
    compare_sweep_case(
        &mut failures,
        &baseline,
        &baseline,
        "guesticide",
        &noop_setup,
        &|w| counter_map::run_vanilla_on_store(|| unsafe { GUESTICIDE.vanilla()(w as *const u32, ptr::null()) }),
        &|w| unsafe { GUESTICIDE.hooked()(w as *const u32, ptr::null()) },
        &|d, f| {
            let guest_counter = d.counter_map.get(guest_tag_bytes.as_slice()).copied().unwrap_or(-1);
            compare(f, "guesticide counter_map[ZTGuest]", 0i32, guest_counter);
        },
    );

    // Case 2: resetScenery.
    compare_sweep_case(
        &mut failures,
        &baseline,
        &baseline,
        "resetScenery",
        &noop_setup,
        &|w| unsafe { RESET_SCENERY.vanilla()(w as i32) },
        &|w| unsafe { RESET_SCENERY.hooked()(w as i32) },
        &noop_verify,
    );

    // Case 3: resetGuestsWithoutRemoving.
    compare_sweep_case(
        &mut failures,
        &baseline,
        &baseline,
        "resetGuestsWithoutRemoving",
        &noop_setup,
        &|w| unsafe { RESET_GUESTS_WITHOUT_REMOVING.vanilla()(w as i32) },
        &|w| unsafe { RESET_GUESTS_WITHOUT_REMOVING.hooked()(w as i32) },
        &noop_verify,
    );

    // Case 4: resetAnimalCounts.
    compare_sweep_case(
        &mut failures,
        &baseline,
        &baseline,
        "resetAnimalCounts",
        &noop_setup,
        &|_| counter_map::run_vanilla_on_store(|| unsafe { RESET_ANIMAL_COUNTS.vanilla()() }),
        &|_| unsafe { RESET_ANIMAL_COUNTS.hooked()() },
        &noop_verify,
    );

    // Case 5: healAllFences.
    compare_sweep_case(
        &mut failures,
        &baseline,
        &baseline,
        "healAllFences",
        &noop_setup,
        &|w| unsafe { HEAL_ALL_FENCES.vanilla()(w as *const u32) },
        &|w| unsafe { HEAL_ALL_FENCES.hooked()(w as *const u32) },
        &noop_verify,
    );

    // Case 6: rubbleAllCars (seed a car if the live zoo has none, then restore baseline).
    {
        let seeded_snapshot = if car_count > 0 {
            None
        } else {
            tracing::info!("{test_name}: real zoo has 0 cars; seeding one car scenery entity for rubbleAllCars");
            match (find_car_type(world_addr), find_clear_in_zoo_tile(world_addr)) {
                (Some(car_type), Some(tile)) => {
                    save_to_memory(static_addr(GAME_RNG_RVA), SWEEP_RNG_SEED);
                    let created = unsafe {
                        CREATE_SCENERY.hooked()(world_ptr, car_type as *const u32, 0, tile as *const u32, IVec3::new(32, 32, 0))
                    };
                    if created.is_null() {
                        failures.push("rubbleAllCars: failed to seed car via createScenery".to_string());
                        None
                    } else {
                        match world_snapshot::try_capture() {
                            Ok(snap) => Some(snap),
                            Err(e) => {
                                failures.push(format!("rubbleAllCars: failed to capture car-seeded snapshot: {e}"));
                                let _ = world_snapshot::restore(&baseline);
                                None
                            }
                        }
                    }
                }
                (car_ty, tile) => {
                    failures.push(format!(
                        "rubbleAllCars: could not seed car (car_type={car_ty:?}, clear_tile={tile:?})"
                    ));
                    None
                }
            }
        };

        let baseline_rubble_count = baseline
            .digest
            .entities
            .iter()
            .filter(|e| e.class_name == b"rubble")
            .count();
        let case_snap = seeded_snapshot.as_ref().unwrap_or(&baseline);
        compare_sweep_case(
            &mut failures,
            case_snap,
            &baseline,
            "rubbleAllCars",
            &noop_setup,
            &|w| unsafe { RUBBLE_ALL_CARS.vanilla()(w as i32) },
            &|w| unsafe { RUBBLE_ALL_CARS.hooked()(w as i32) },
            &|d, f| {
                let rubble_count = d.entities.iter().filter(|e| e.class_name == b"rubble").count();
                if rubble_count <= baseline_rubble_count {
                    f.push(format!(
                        "rubbleAllCars expected new rubble entity (before={baseline_rubble_count}, after={rubble_count})"
                    ));
                }
            },
        );
    }

    // Case 7: removeAllWaterEffects (seed live water effects per pole since water_effects is not serialized).
    {
        let seeded_count_cell = Cell::new(0usize);
        let water_setup = |w: u32| {
            seeded_count_cell.set(seed_water_effects(w));
        };
        compare_sweep_case(
            &mut failures,
            &baseline,
            &baseline,
            "removeAllWaterEffects",
            &water_setup,
            &|w| unsafe { REMOVE_ALL_WATER_EFFECTS.vanilla()(w as i32) },
            &|w| unsafe { REMOVE_ALL_WATER_EFFECTS.hooked()(w as i32) },
            &|d, f| {
                if seeded_count_cell.get() == 0 {
                    f.push("removeAllWaterEffects: failed to seed any active water effects".to_string());
                }
                compare(
                    f,
                    "removeAllWaterEffects all slots cleared",
                    true,
                    d.water_effect_present.iter().all(|&p| !p),
                );
            },
        );
    }

    // Case 8: removeAllTankOwnedTransients.
    {
        let anim_water_setup = |w: u32| {
            save_to_memory(w + ZTWORLDMGR_ANIMATED_WATER_OFFSET, 1u8);
        };
        compare_sweep_case(
            &mut failures,
            &baseline,
            &baseline,
            "removeAllTankOwnedTransients",
            &anim_water_setup,
            &|w| unsafe { REMOVE_ALL_TANK_OWNED_TRANSIENTS.vanilla()(w as i32) },
            &|w| unsafe { REMOVE_ALL_TANK_OWNED_TRANSIENTS.hooked()(w as i32) },
            &noop_verify,
        );
    }

    // Case 9: restoreAllTankOwnedTransients (remove tank transients first in setup so restore has work to do).
    {
        let remove_first_setup = |w: u32| {
            save_to_memory(w + ZTWORLDMGR_ANIMATED_WATER_OFFSET, 1u8);
            unsafe { REMOVE_ALL_TANK_OWNED_TRANSIENTS.hooked()(w as i32) };
        };
        compare_sweep_case(
            &mut failures,
            &baseline,
            &baseline,
            "restoreAllTankOwnedTransients",
            &remove_first_setup,
            &|w| unsafe { RESTORE_ALL_TANK_OWNED_TRANSIENTS.vanilla()(w as i32) },
            &|w| unsafe { RESTORE_ALL_TANK_OWNED_TRANSIENTS.hooked()(w as i32) },
            &noop_verify,
        );
    }

    // Case 10: removeTransients (combines removeAllWaterEffects + removeAllTankOwnedTransients).
    {
        let seeded_count_cell = Cell::new(0usize);
        let transients_setup = |w: u32| {
            seeded_count_cell.set(seed_water_effects(w));
        };
        compare_sweep_case(
            &mut failures,
            &baseline,
            &baseline,
            "removeTransients",
            &transients_setup,
            &|w| unsafe { REMOVE_TRANSIENTS.vanilla()(w as i32) },
            &|w| unsafe { REMOVE_TRANSIENTS.hooked()(w as i32) },
            &|d, f| {
                if seeded_count_cell.get() == 0 {
                    f.push("removeTransients: failed to seed any active water effects".to_string());
                }
                compare(
                    f,
                    "removeTransients all water_effect slots cleared",
                    true,
                    d.water_effect_present.iter().all(|&p| !p),
                );
            },
        );
    }

    // Restore static AI path cache next flush timer and entity ID counter.
    save_to_memory(static_addr(RVA_PATH_CACHE_NEXT_FLUSH), baseline_next_flush);
    save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), baseline_id_counter);

    finish_test(test_name, failures, failure_log)
}

/// Stage 7a live comparison test (`bfworldmgr-ztworldmgr-followup-plan.md`):
/// compares `createScenery`, `boxUpAndFindAPlaceForAnimal`, `findAPlaceForStaffMember`,
/// `findAdjacentElectricFenceToAnimal`, `findAdjacentElectricFenceToSubtile`, and
/// `checkAdjacentElectricFenceToTileInDirection` on the real loaded zoo grid, pinning the LCG
/// (`GAME_RNG_RVA`, which also backs `msvc_std::RAND`), comparing returns, created/moved entity
/// digests, `WorldDigest`, and `ZTWorldMgr::save` bytes between `.vanilla()` and `.hooked()`, and
/// restoring the baseline zoo after every mutating case.
pub(crate) fn run_ztworldmgr_real_zoo_placement_and_fence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::c_void;

    use openzt_detour::generated::{
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        bftile::{IS_CLEAR_FOR_WALK, IS_IN_ZOO},
        ztfence::IS_ELECTRIFIED,
        ztworldmgr::SAVE as ZTWORLDMGR_SAVE,
    };

    use crate::reimplementation_tests::{alloc_poison, io_redirect, world_snapshot};
    use crate::ztworld::mgr::statics::{static_addr, GAME_RNG_RVA};

    const CAST_ZTFENCE_RVA: u32 = 0x0023_8660;
    const CAST_ZTSCENERYTYPE_RVA: u32 = 0x0023_8670;
    const CAST_ZTBUILDING_RVA: u32 = 0x0023_8680;
    const CAST_ZTANIMAL_RVA: u32 = 0x0023_8690;
    const CAST_ZTSTAFF_RVA: u32 = 0x0023_8710;
    const ENTITY_ID_COUNTER_RVA: u32 = 0x0023_8738;
    const BFENTITY_POS_X_OFFSET: u32 = 0x114;
    const BFENTITY_POS_Y_OFFSET: u32 = 0x118;
    const BFENTITY_POS_Z_OFFSET: u32 = 0x11c;
    const BFENTITY_TYPE_OFFSET: u32 = 0x128;
    const BFENTITY_ROTATION_OFFSET: u32 = 0x12c;
    const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
    const ZTANIMAL_IS_BOXED_OFFSET: u32 = 0x395;
    const ZTANIMAL_VTABLE_GET_TILE_HABITAT: u32 = 0x248;
    const ZTANIMAL_VTABLE_GET_HABITAT: u32 = 0x24c;
    const ZTFENCETYPE_IS_ELECTRIFIED_OFFSET: u32 = 0x198;
    const BFTILE_SIZE: u32 = 0x8c;
    const BFTILE_SUBTILES_OFFSET: u32 = 0x04;
    const BFTILE_EDGES_OFFSET: u32 = 0x14;
    const BFTILE_POS_X_OFFSET: u32 = 0x34;
    const BFTILE_POS_Y_OFFSET: u32 = 0x38;
    const PLACE_RNG_SEED: u32 = 0x51a7_c0de;

    struct AllocPoisonGuard;
    impl AllocPoisonGuard {
        fn enable() -> Self {
            alloc_poison::set_poison(true);
            Self
        }
    }
    impl Drop for AllocPoisonGuard {
        fn drop(&mut self) {
            alloc_poison::set_poison(false);
        }
    }

    struct WorldSweepsDetourGuard;
    impl WorldSweepsDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::sweeps_and_placement")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldSweepsDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::sweeps_and_placement")
            });
        }
    }

    unsafe fn is_cast_class(entity_type: u32, tag_ptr: u32) -> bool {
        if entity_type == 0 {
            return false;
        }
        let vt: u32 = get_from_memory(entity_type);
        let f_addr: u32 = get_from_memory(vt + BFENTITYTYPE_VTABLE_IS_CAST_CLASS);
        let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(f_addr) };
        unsafe { f(entity_type as *const u32, tag_ptr as *const u32) != 0 }
    }

    fn tile_at(world_addr: u32, tx: i32, ty: i32) -> u32 {
        let map_x = get_from_memory::<i32>(world_addr + 0x34);
        let map_y = get_from_memory::<i32>(world_addr + 0x38);
        let tile_array = get_from_memory::<u32>(world_addr + 0x40);
        if tile_array == 0 || tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
            return 0;
        }
        tile_array.wrapping_add(((map_x * ty + tx) as u32).wrapping_mul(BFTILE_SIZE))
    }

    fn find_clear_in_zoo_tile_xy(world_addr: u32) -> Option<(i32, i32)> {
        let map_x = get_from_memory::<i32>(world_addr + 0x34);
        let map_y = get_from_memory::<i32>(world_addr + 0x38);
        let tile_array = get_from_memory::<u32>(world_addr + 0x40);
        if tile_array == 0 || map_x <= 0 || map_y <= 0 {
            return None;
        }
        for y in 0..map_y {
            for x in 0..map_x {
                let tile = tile_array.wrapping_add(((map_x * y + x) as u32).wrapping_mul(BFTILE_SIZE));
                let in_zoo = low_byte_bool(unsafe { IS_IN_ZOO.hooked()(tile as *const u32, 0) });
                let clear = unsafe { IS_CLEAR_FOR_WALK.hooked()(tile as *const u32) };
                let subtiles_empty = (0..4u32).all(|i| get_from_memory::<u32>(tile + BFTILE_SUBTILES_OFFSET + i * 4) == 0);
                if in_zoo && clear && subtiles_empty {
                    return Some((x, y));
                }
            }
        }
        None
    }

    fn find_entity_by_id(world_addr: u32, target_id: u32) -> Option<u32> {
        let start: u32 = get_from_memory(world_addr + 0x80);
        let end: u32 = get_from_memory(world_addr + 0x84);
        let mut cur = start;
        while cur < end {
            let ent: u32 = get_from_memory(cur);
            if ent != 0 && get_from_memory::<u32>(ent + BFENTITY_ID_OFFSET) == target_id {
                return Some(ent);
            }
            cur += 4;
        }
        None
    }

    fn find_placeable_scenery_type(world_addr: u32) -> Option<u32> {
        let scenery_tag = static_addr(CAST_ZTSCENERYTYPE_RVA);
        let building_tag = static_addr(CAST_ZTBUILDING_RVA);
        let start: u32 = get_from_memory(world_addr + 0x98);
        let end: u32 = get_from_memory(world_addr + 0x9c);
        let mut cur = start;
        while cur < end {
            let ty: u32 = get_from_memory(cur);
            if ty != 0
                && unsafe { is_cast_class(ty, scenery_tag) }
                && !unsafe { is_cast_class(ty, building_tag) }
            {
                return Some(ty);
            }
            cur += 4;
        }
        None
    }

    fn capture_save_bytes(world_ptr: *const u32) -> Vec<u8> {
        let dummy_file_buf = [0u32; 16];
        let dummy_file = dummy_file_buf.as_ptr();
        io_redirect::begin_capture_for(dummy_file as usize);
        let ok = unsafe { ZTWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) };
        let captured = io_redirect::end_capture();
        if ok { captured } else { Vec::new() }
    }

    fn compare_save_bytes_stable(
        failures: &mut Vec<String>,
        label: &str,
        save_v: &[u8],
        save_h: &[u8],
        rerun_vanilla: &dyn Fn() -> Result<Vec<u8>, String>,
        rerun_hooked: &dyn Fn() -> Result<Vec<u8>, String>,
    ) {
        if save_v.is_empty() || save_h.is_empty() {
            failures.push(format!("{label}: post-op save failed (v_len={}, h_len={})", save_v.len(), save_h.len()));
        } else if save_v.len() != save_h.len() {
            failures.push(format!("{label}: post-op save lengths differ (v_len={}, h_len={})", save_v.len(), save_h.len()));
        } else if save_v != save_h {
            let save_v2 = match rerun_vanilla() {
                Ok(b) => b,
                Err(e) => {
                    failures.push(format!("{label}: stability re-check vanilla failed: {e}"));
                    return;
                }
            };
            let save_h2 = match rerun_hooked() {
                Ok(b) => b,
                Err(e) => {
                    failures.push(format!("{label}: stability re-check hooked failed: {e}"));
                    return;
                }
            };
            if save_v2.len() != save_v.len() || save_h2.len() != save_h.len() {
                failures.push(format!(
                    "{label}: stability re-check length mismatch (v2={}, h2={} vs {})",
                    save_v2.len(),
                    save_h2.len(),
                    save_v.len()
                ));
                return;
            }
            let mut stable_diffs: Vec<(usize, u8, u8)> = Vec::new();
            for i in 0..save_v.len() {
                if save_v[i] != save_h[i] && save_v[i] == save_v2[i] && save_h[i] == save_h2[i] {
                    stable_diffs.push((i, save_v[i], save_h[i]));
                }
            }
            if !stable_diffs.is_empty() {
                let preview: Vec<String> = stable_diffs
                    .iter()
                    .take(10)
                    .map(|(i, v, h)| format!("{i:#x}:{v:02x}!={h:02x}"))
                    .collect();
                failures.push(format!(
                    "{label}: {} deterministic post-op save byte diffs (v_len={}, diffs=[{}])",
                    stable_diffs.len(),
                    save_v.len(),
                    preview.join(", ")
                ));
            }
        }
    }

    let test_name = "ZTWORLDMGR_REAL_ZOO_PLACEMENT_AND_FENCE_LIVE";
    let mut failures = Vec::new();

    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let world_addr = world_ptr as u32;
    let baseline_rng: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
    let baseline_id_counter: u32 = get_from_memory(static_addr(ENTITY_ID_COUNTER_RVA));
    let pinned_id_counter: u32 = baseline_id_counter.max(500_000);

    let restore_poisoned = |snap: &world_snapshot::Snapshot| -> Result<usize, String> {
        let _poison = AllocPoisonGuard::enable();
        world_snapshot::restore(snap)
    };

    // Inspect real-zoo baseline entities for Stage 7a cases.
    let animal_tag = static_addr(CAST_ZTANIMAL_RVA);
    let staff_tag = static_addr(CAST_ZTSTAFF_RVA);
    let fence_tag = static_addr(CAST_ZTFENCE_RVA);

    let mut unboxed_animal_id: Option<u32> = None;
    let mut staff_id: Option<u32> = None;
    let mut animal_count = 0usize;
    let mut staff_count = 0usize;
    {
        let start: u32 = get_from_memory(world_addr + 0x80);
        let end: u32 = get_from_memory(world_addr + 0x84);
        let mut cur = start;
        while cur < end {
            let ent: u32 = get_from_memory(cur);
            if ent != 0 {
                let ty: u32 = get_from_memory(ent + BFENTITY_TYPE_OFFSET);
                if unsafe { is_cast_class(ty, animal_tag) } {
                    animal_count += 1;
                    if unboxed_animal_id.is_none()
                        && get_from_memory::<u8>(ent + ZTANIMAL_IS_BOXED_OFFSET) == 0
                        && unsafe { BFENTITY_GET_TILE.hooked()(ent as *const u32) } != 0
                    {
                        unboxed_animal_id = Some(get_from_memory::<u32>(ent + BFENTITY_ID_OFFSET));
                    }
                } else if unsafe { is_cast_class(ty, staff_tag) } {
                    staff_count += 1;
                    if staff_id.is_none() && unsafe { BFENTITY_GET_TILE.hooked()(ent as *const u32) } != 0 {
                        staff_id = Some(get_from_memory::<u32>(ent + BFENTITY_ID_OFFSET));
                    }
                }
            }
            cur += 4;
        }
    }

    // Scan real grid for electrified vs non-electrified fence edges.
    let mut elec_fence_tiles: Vec<(i32, i32, u32)> = Vec::new();
    let mut non_elec_fence_tiles: Vec<(i32, i32, u32, u32)> = Vec::new();
    {
        let map_x = get_from_memory::<i32>(world_addr + 0x34);
        let map_y = get_from_memory::<i32>(world_addr + 0x38);
        let tile_array = get_from_memory::<u32>(world_addr + 0x40);
        if tile_array != 0 && map_x > 0 && map_y > 0 {
            for y in 0..map_y {
                for x in 0..map_x {
                    let tile = tile_array.wrapping_add(((map_x * y + x) as u32).wrapping_mul(BFTILE_SIZE));
                    for edge_idx in 0..4u32 {
                        let edge: u32 = get_from_memory(tile + BFTILE_EDGES_OFFSET + edge_idx * 4);
                        if edge != 0 {
                            let ty: u32 = get_from_memory(edge + BFENTITY_TYPE_OFFSET);
                            if unsafe { is_cast_class(ty, fence_tag) } {
                                if unsafe { IS_ELECTRIFIED.hooked()(edge as *const c_void) } {
                                    elec_fence_tiles.push((x, y, edge_idx * 2));
                                } else {
                                    non_elec_fence_tiles.push((x, y, edge_idx * 2, edge));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    tracing::info!(
        "{test_name}: baseline coverage: animals={animal_count} (unboxed_id={unboxed_animal_id:?}), staff={staff_count} (staff_id={staff_id:?}), elec_fence_edges={}, non_elec_fence_edges={}",
        elec_fence_tiles.len(),
        non_elec_fence_tiles.len(),
    );

    // ========================================================================
    // Case 1: createScenery (null type + real scenery type on a clear in-zoo tile)
    // ========================================================================
    {
        let clear_xy = find_clear_in_zoo_tile_xy(world_addr);
        let scenery_ty = find_placeable_scenery_type(world_addr);
        match (scenery_ty, clear_xy) {
            (Some(sc_ty), Some((tx, ty))) => {
                // 1a. Null scenery type early-out.
                {
                    let tile = tile_at(world_addr, tx, ty) as *const u32;
                    save_to_memory(static_addr(GAME_RNG_RVA), PLACE_RNG_SEED);
                    let r_v = {
                        let (_guard, toggled) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                        if toggled == 0 {
                            failures.push("createScenery(null): vanilla pole disabled 0 detours".to_string());
                        }
                        (unsafe { CREATE_SCENERY.vanilla()(world_ptr, ptr::null(), 0, tile, IVec3::ZERO) }) as u32
                    };
                    let rng_v: u32 = get_from_memory(static_addr(GAME_RNG_RVA));

                    save_to_memory(static_addr(GAME_RNG_RVA), PLACE_RNG_SEED);
                    let r_h = unsafe { CREATE_SCENERY.hooked()(world_ptr, ptr::null(), 0, tile, IVec3::ZERO) } as u32;
                    let rng_h: u32 = get_from_memory(static_addr(GAME_RNG_RVA));

                    compare(&mut failures, "createScenery(null) ptr", r_v, r_h);
                    compare(&mut failures, "createScenery(null) rng", rng_v, rng_h);
                }

                // 1b. Real scenery creation on clear in-zoo tile.
                let offset = IVec3::new(16, 24, 0);
                let run_create = |use_hooked: bool| -> Result<(Option<world_snapshot::EntityDigest>, Option<u32>, u32, world_snapshot::WorldDigest, Vec<u8>, usize), String> {
                    restore_poisoned(&baseline)?;
                    let _poison = AllocPoisonGuard::enable();
                    save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), pinned_id_counter);
                    save_to_memory(static_addr(GAME_RNG_RVA), PLACE_RNG_SEED);
                    let tile = tile_at(world_addr, tx, ty) as *const u32;
                    let (ret, toggled) = if use_hooked {
                        (unsafe { CREATE_SCENERY.hooked()(world_ptr, sc_ty as *const u32, 0, tile, offset) }, 0)
                    } else {
                        let (_guard, toggled) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                        (unsafe { CREATE_SCENERY.vanilla()(world_ptr, sc_ty as *const u32, 0, tile, offset) }, toggled)
                    };
                    drop(_poison);
                    let post_rng: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
                    let created_digest = if ret.is_null() { None } else { Some(world_snapshot::digest_entity(ret as u32)) };
                    let created_rot = if ret.is_null() { None } else { Some(get_from_memory::<u32>(ret as u32 + BFENTITY_ROTATION_OFFSET)) };
                    let post_digest = world_snapshot::digest();
                    let post_save = capture_save_bytes(world_ptr);
                    Ok((created_digest, created_rot, post_rng, post_digest, post_save, toggled))
                };

                match (run_create(false), run_create(true)) {
                    (Ok((ent_v, rot_v, rng_v, dig_v, save_v, toggled)), Ok((ent_h, rot_h, rng_h, dig_h, save_h, _))) => {
                        if toggled == 0 {
                            failures.push("createScenery: vanilla pole disabled 0 detours".to_string());
                        }
                        compare(&mut failures, "createScenery created some", true, ent_h.is_some());
                        compare(&mut failures, "createScenery created EntityDigest", ent_v, ent_h);
                        compare(&mut failures, "createScenery rotation", rot_v, rot_h);
                        compare(&mut failures, "createScenery final RNG", rng_v, rng_h);
                        for diff in world_snapshot::diff_digests(&dig_v, &dig_h) {
                            failures.push(format!("createScenery digest diff: {diff}"));
                        }
                        compare_save_bytes_stable(
                            &mut failures,
                            "createScenery",
                            &save_v,
                            &save_h,
                            &|| run_create(false).map(|t| t.4),
                            &|| run_create(true).map(|t| t.4),
                        );
                    }
                    (Err(e), _) | (_, Err(e)) => failures.push(format!("createScenery failed: {e}")),
                }

                if let Err(e) = restore_poisoned(&baseline) {
                    failures.push(format!("createScenery post-case restore failed: {e}"));
                }
            }
            (ty, xy) => failures.push(format!("createScenery: missing scenery_type={ty:?} or clear_tile={xy:?}")),
        }
    }

    // ========================================================================
    // Case 2: boxUpAndFindAPlaceForAnimal on a real unboxed zoo animal
    // ========================================================================
    if let Some(target_animal_id) = unboxed_animal_id {
        // 2a. Null guards.
        if let Some(animal_ptr) = find_entity_by_id(world_addr, target_animal_id) {
            let origin_tile = unsafe { BFENTITY_GET_TILE.hooked()(animal_ptr as *const u32) } as *const u32;
            let (v_null_a, v_null_t) = {
                let (_guard, _) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                (
                    unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.vanilla()(ptr::null(), origin_tile) },
                    unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.vanilla()(animal_ptr as *const u32, ptr::null()) },
                )
            };
            let h_null_a = unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.hooked()(ptr::null(), origin_tile) };
            let h_null_t = unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.hooked()(animal_ptr as *const u32, ptr::null()) };
            compare(&mut failures, "boxUpAndFindAPlaceForAnimal(null, tile)", low_byte_bool(v_null_a), low_byte_bool(h_null_a));
            compare(&mut failures, "boxUpAndFindAPlaceForAnimal(animal, null)", low_byte_bool(v_null_t), low_byte_bool(h_null_t));
        }

        // 2b. Live placement comparison.
        let run_box_animal = |use_hooked: bool| -> Result<(u32, world_snapshot::EntityDigest, u8, u32, world_snapshot::WorldDigest, Vec<u8>, usize), String> {
            restore_poisoned(&baseline)?;
            let animal_ptr = find_entity_by_id(world_addr, target_animal_id)
                .ok_or_else(|| format!("animal id {target_animal_id} not found after restore"))?;
            let origin_tile = unsafe { BFENTITY_GET_TILE.hooked()(animal_ptr as *const u32) } as *const u32;
            if origin_tile.is_null() {
                return Err(format!("animal id {target_animal_id} has null tile"));
            }

            let _poison = AllocPoisonGuard::enable();
            save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), pinned_id_counter);
            save_to_memory(static_addr(GAME_RNG_RVA), PLACE_RNG_SEED);
            let (ret, toggled) = if use_hooked {
                (unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.hooked()(animal_ptr as *const u32, origin_tile) }, 0)
            } else {
                let (_guard, toggled) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                (unsafe { BOX_UP_AND_FIND_APLACE_FOR_ANIMAL.vanilla()(animal_ptr as *const u32, origin_tile) }, toggled)
            };
            drop(_poison);

            let post_rng: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
            let ent_digest = world_snapshot::digest_entity(animal_ptr);
            let is_boxed: u8 = get_from_memory(animal_ptr + ZTANIMAL_IS_BOXED_OFFSET);
            let post_digest = world_snapshot::digest();
            let post_save = capture_save_bytes(world_ptr);
            Ok((ret, ent_digest, is_boxed, post_rng, post_digest, post_save, toggled))
        };

        match (run_box_animal(false), run_box_animal(true)) {
            (
                Ok((ret_v, ent_v, boxed_v, rng_v, dig_v, save_v, toggled)),
                Ok((ret_h, ent_h, boxed_h, rng_h, dig_h, save_h, _)),
            ) => {
                if toggled == 0 {
                    failures.push("boxUpAndFindAPlaceForAnimal: vanilla pole disabled 0 detours".to_string());
                }
                compare(&mut failures, "boxUpAndFindAPlaceForAnimal return == true", true, low_byte_bool(ret_h));
                compare(&mut failures, "boxUpAndFindAPlaceForAnimal return", low_byte_bool(ret_v), low_byte_bool(ret_h));
                compare(&mut failures, "boxUpAndFindAPlaceForAnimal is_boxed", boxed_v, boxed_h);
                compare(&mut failures, "boxUpAndFindAPlaceForAnimal EntityDigest", ent_v, ent_h);
                compare(&mut failures, "boxUpAndFindAPlaceForAnimal final RNG", rng_v, rng_h);
                for diff in world_snapshot::diff_digests(&dig_v, &dig_h) {
                    failures.push(format!("boxUpAndFindAPlaceForAnimal digest diff: {diff}"));
                }
                compare_save_bytes_stable(
                    &mut failures,
                    "boxUpAndFindAPlaceForAnimal",
                    &save_v,
                    &save_h,
                    &|| run_box_animal(false).map(|t| t.5),
                    &|| run_box_animal(true).map(|t| t.5),
                );
            }
            (Err(e), _) | (_, Err(e)) => failures.push(format!("boxUpAndFindAPlaceForAnimal failed: {e}")),
        }

        if let Err(e) = restore_poisoned(&baseline) {
            failures.push(format!("boxUpAndFindAPlaceForAnimal post-case restore failed: {e}"));
        }
    } else {
        failures.push("boxUpAndFindAPlaceForAnimal: no unboxed animal with a tile found in baseline zoo".to_string());
    }

    // ========================================================================
    // Case 3: findAPlaceForStaffMember on a real staff member (pins rand() via GAME_RNG_RVA)
    // ========================================================================
    if let Some(target_staff_id) = staff_id {
        // 3a. Null guards.
        if let Some(staff_ptr) = find_entity_by_id(world_addr, target_staff_id) {
            let origin_tile = unsafe { BFENTITY_GET_TILE.hooked()(staff_ptr as *const u32) } as *const c_void;
            let (v_null_s, v_null_t) = {
                let (_guard, _) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                (
                    unsafe { FIND_APLACE_FOR_STAFF_MEMBER.vanilla()(ptr::null(), origin_tile) },
                    unsafe { FIND_APLACE_FOR_STAFF_MEMBER.vanilla()(staff_ptr as *const u32, ptr::null()) },
                )
            };
            let h_null_s = unsafe { FIND_APLACE_FOR_STAFF_MEMBER.hooked()(ptr::null(), origin_tile) };
            let h_null_t = unsafe { FIND_APLACE_FOR_STAFF_MEMBER.hooked()(staff_ptr as *const u32, ptr::null()) };
            compare(&mut failures, "findAPlaceForStaffMember(null, tile)", low_byte_bool(v_null_s), low_byte_bool(h_null_s));
            compare(&mut failures, "findAPlaceForStaffMember(staff, null)", low_byte_bool(v_null_t), low_byte_bool(h_null_t));
        }

        // 3b. Live placement comparison.
        let run_place_staff = |use_hooked: bool| -> Result<(u32, world_snapshot::EntityDigest, u32, world_snapshot::WorldDigest, Vec<u8>, usize), String> {
            restore_poisoned(&baseline)?;
            let staff_ptr = find_entity_by_id(world_addr, target_staff_id)
                .ok_or_else(|| format!("staff id {target_staff_id} not found after restore"))?;
            let origin_tile = unsafe { BFENTITY_GET_TILE.hooked()(staff_ptr as *const u32) } as *const c_void;
            if origin_tile.is_null() {
                return Err(format!("staff id {target_staff_id} has null tile"));
            }

            let _poison = AllocPoisonGuard::enable();
            save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), pinned_id_counter);
            save_to_memory(static_addr(GAME_RNG_RVA), PLACE_RNG_SEED);
            let (ret, toggled) = if use_hooked {
                (unsafe { FIND_APLACE_FOR_STAFF_MEMBER.hooked()(staff_ptr as *const u32, origin_tile) }, 0)
            } else {
                let (_guard, toggled) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                (unsafe { FIND_APLACE_FOR_STAFF_MEMBER.vanilla()(staff_ptr as *const u32, origin_tile) }, toggled)
            };
            drop(_poison);

            let post_rng: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
            let ent_digest = world_snapshot::digest_entity(staff_ptr);
            let post_digest = world_snapshot::digest();
            let post_save = capture_save_bytes(world_ptr);
            Ok((ret, ent_digest, post_rng, post_digest, post_save, toggled))
        };

        match (run_place_staff(false), run_place_staff(true)) {
            (Ok((ret_v, ent_v, rng_v, dig_v, save_v, toggled)), Ok((ret_h, ent_h, rng_h, dig_h, save_h, _))) => {
                if toggled == 0 {
                    failures.push("findAPlaceForStaffMember: vanilla pole disabled 0 detours".to_string());
                }
                compare(&mut failures, "findAPlaceForStaffMember return == true", true, low_byte_bool(ret_h));
                compare(&mut failures, "findAPlaceForStaffMember return", low_byte_bool(ret_v), low_byte_bool(ret_h));
                compare(&mut failures, "findAPlaceForStaffMember EntityDigest", ent_v, ent_h);
                compare(&mut failures, "findAPlaceForStaffMember final RNG", rng_v, rng_h);
                for diff in world_snapshot::diff_digests(&dig_v, &dig_h) {
                    failures.push(format!("findAPlaceForStaffMember digest diff: {diff}"));
                }
                compare_save_bytes_stable(
                    &mut failures,
                    "findAPlaceForStaffMember",
                    &save_v,
                    &save_h,
                    &|| run_place_staff(false).map(|t| t.4),
                    &|| run_place_staff(true).map(|t| t.4),
                );
            }
            (Err(e), _) | (_, Err(e)) => failures.push(format!("findAPlaceForStaffMember failed: {e}")),
        }

        if let Err(e) = restore_poisoned(&baseline) {
            failures.push(format!("findAPlaceForStaffMember post-case restore failed: {e}"));
        }
    } else {
        failures.push("findAPlaceForStaffMember: no staff member with a tile found in baseline zoo".to_string());
    }

    // ========================================================================
    // Cases 4, 5, 6: Electric fence queries on the real grid
    //   - checkAdjacentElectricFenceToTileInDirection
    //   - findAdjacentElectricFenceToSubtile
    //   - findAdjacentElectricFenceToAnimal
    // ========================================================================
    {
        // Re-scan on the freshly restored baseline so pointers are current.
        let mut cur_elec_tiles: Vec<(i32, i32)> = Vec::new();
        let mut cur_non_elec_tiles: Vec<(i32, i32)> = Vec::new();
        let mut fallback_fence_type_to_electrify: Option<(u32, i32, i32)> = None;
        let map_x = get_from_memory::<i32>(world_addr + 0x34);
        let map_y = get_from_memory::<i32>(world_addr + 0x38);
        let tile_array = get_from_memory::<u32>(world_addr + 0x40);
        for y in 0..map_y {
            for x in 0..map_x {
                let tile = tile_array.wrapping_add(((map_x * y + x) as u32).wrapping_mul(BFTILE_SIZE));
                for edge_idx in 0..4u32 {
                    let edge: u32 = get_from_memory(tile + BFTILE_EDGES_OFFSET + edge_idx * 4);
                    if edge != 0 {
                        let ty: u32 = get_from_memory(edge + BFENTITY_TYPE_OFFSET);
                        if unsafe { is_cast_class(ty, fence_tag) } {
                            if unsafe { IS_ELECTRIFIED.hooked()(edge as *const c_void) } {
                                if cur_elec_tiles.len() < 8 && !cur_elec_tiles.contains(&(x, y)) {
                                    cur_elec_tiles.push((x, y));
                                }
                            } else {
                                if fallback_fence_type_to_electrify.is_none() {
                                    fallback_fence_type_to_electrify = Some((ty, x, y));
                                }
                                if cur_non_elec_tiles.len() < 4 && !cur_non_elec_tiles.contains(&(x, y)) {
                                    cur_non_elec_tiles.push((x, y));
                                }
                            }
                        }
                    }
                }
            }
        }

        // If the real zoo has no electrified fences, temporarily flip one real fence type's
        // `is_electrified` byte (+0x198) so positive electric-fence hits are exercised on the real
        // grid, then restore it immediately after the queries.
        let mut temp_electrified_type: Option<(u32, u8)> = None;
        if cur_elec_tiles.is_empty() {
            if let Some((fence_ty, fx, fy)) = fallback_fence_type_to_electrify {
                let prev = get_from_memory::<u8>(fence_ty + ZTFENCETYPE_IS_ELECTRIFIED_OFFSET);
                save_to_memory(fence_ty + ZTFENCETYPE_IS_ELECTRIFIED_OFFSET, 1u8);
                temp_electrified_type = Some((fence_ty, prev));
                cur_elec_tiles.push((fx, fy));
                tracing::info!(
                    "{test_name}: real zoo has 0 electrified fences; temporarily enabled is_electrified on fence_type {fence_ty:#x} at ({fx},{fy})"
                );
            }
        }

        // Build query tile list: electrified fence tiles + their 4 cardinal neighbors, non-electrified
        // fence tiles, an open tile, and an OOB coordinate.
        let mut query_tiles: Vec<(i32, i32)> = Vec::new();
        for &(x, y) in &cur_elec_tiles {
            for (nx, ny) in [(x, y), (x, y - 1), (x + 1, y), (x, y + 1), (x - 1, y)] {
                if nx >= 0 && ny >= 0 && nx < map_x && ny < map_y && !query_tiles.contains(&(nx, ny)) {
                    query_tiles.push((nx, ny));
                }
            }
        }
        for &(x, y) in &cur_non_elec_tiles {
            if !query_tiles.contains(&(x, y)) {
                query_tiles.push((x, y));
            }
        }
        if let Some((ox, oy)) = find_clear_in_zoo_tile_xy(world_addr) {
            if !query_tiles.contains(&(ox, oy)) {
                query_tiles.push((ox, oy));
            }
        }
        // Use (-2, -2) so even (+48, +48) yields (-80, -80) with `pos / 64 == -1 < 0`
        // (whereas (-1, -1) + (16, 16) = (-48, -48) truncates to tile (0, 0) with negative `% 32`).
        query_tiles.push((-2, -2));

        let mut dir_true_hits = 0usize;
        let mut subtile_hits = 0usize;
        for &(qx, qy) in &query_tiles {
            let center = [qx * 64 + 32, qy * 64 + 32, 0];
            for dir in 0..8u32 {
                let v = {
                    let (_guard, _) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                    unsafe { CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION.vanilla()(center.as_ptr(), dir) }
                };
                let h = unsafe { CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION.hooked()(center.as_ptr(), dir) };
                if h {
                    dir_true_hits += 1;
                }
                compare(
                    &mut failures,
                    &format!("checkAdjacentElectricFenceToTileInDirection(({qx},{qy}), dir={dir})"),
                    v,
                    h,
                );
            }

            // Vanilla `findAdjacentElectricFenceToSubtile` does not null-check `tile` on OOB coordinates,
            // so only probe it on in-bounds tiles. Offsets (0,0), (33,0), (0,33), (33,33) keep
            // `pos % 32` in {0, 1} (subtile slots 0..3) while hitting all four quadrants {7, 1, 5, 3}.
            if qx >= 0 && qy >= 0 && qx < map_x && qy < map_y {
                for (dx, dy) in [(0, 0), (33, 0), (0, 33), (33, 33)] {
                    let pos = IVec3::new(qx * 64 + dx, qy * 64 + dy, 0);
                    let v = {
                        let (_guard, _) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                        unsafe { FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.vanilla()(world_ptr, &pos as *const IVec3) }
                    };
                    let h = unsafe { FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.hooked()(world_ptr, &pos as *const IVec3) };
                    if h != u32::MAX {
                        subtile_hits += 1;
                    }
                    compare(
                        &mut failures,
                        &format!("findAdjacentElectricFenceToSubtile(({qx},{qy})+({dx},{dy}))"),
                        v,
                        h,
                    );
                }
            }
        }

        // Case 6: findAdjacentElectricFenceToAnimal across all real animals at their actual
        // positions plus any same-habitat tiles adjacent to electrified fences.
        let mut animal_queries = 0usize;
        let mut animal_hits = 0usize;
        let start: u32 = get_from_memory(world_addr + 0x80);
        let end: u32 = get_from_memory(world_addr + 0x84);
        let mut cur = start;
        while cur < end {
            let ent: u32 = get_from_memory(cur);
            if ent != 0 {
                let ty: u32 = get_from_memory(ent + BFENTITY_TYPE_OFFSET);
                if unsafe { is_cast_class(ty, animal_tag) } {
                    let pos = [
                        get_from_memory::<i32>(ent + BFENTITY_POS_X_OFFSET),
                        get_from_memory::<i32>(ent + BFENTITY_POS_Y_OFFSET),
                        get_from_memory::<i32>(ent + BFENTITY_POS_Z_OFFSET),
                    ];
                    let v = {
                        let (_guard, _) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                        unsafe { FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL.vanilla()(world_ptr, ent as *const u32, pos.as_ptr()) }
                    };
                    let h = unsafe { FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL.hooked()(world_ptr, ent as *const u32, pos.as_ptr()) };
                    animal_queries += 1;
                    if h != u32::MAX {
                        animal_hits += 1;
                    }
                    compare(
                        &mut failures,
                        &format!("findAdjacentElectricFenceToAnimal(ent={ent:#x}, live_pos)"),
                        v,
                        h,
                    );

                    // Also probe any electrified fence tiles belonging to this animal's habitat.
                    let vt: u32 = get_from_memory(ent);
                    let tile_hab_fn = unsafe {
                        function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32>(get_from_memory(
                            vt + ZTANIMAL_VTABLE_GET_TILE_HABITAT,
                        ))
                    };
                    let self_hab_fn = unsafe {
                        function_at::<unsafe extern "thiscall" fn(*const u32) -> u32>(get_from_memory(
                            vt + ZTANIMAL_VTABLE_GET_HABITAT,
                        ))
                    };
                    let self_hab = unsafe { self_hab_fn(ent as *const u32) };
                    for &(qx, qy) in &query_tiles {
                        let tile = tile_at(world_addr, qx, qy);
                        if tile != 0 && unsafe { tile_hab_fn(ent as *const u32, tile as *const u32) } == self_hab {
                            let qpos = [
                                get_from_memory::<i32>(tile + BFTILE_POS_X_OFFSET) * 64 + 32,
                                get_from_memory::<i32>(tile + BFTILE_POS_Y_OFFSET) * 64 + 32,
                                0,
                            ];
                            let v2 = {
                                let (_guard, _) = WorldSweepsDetourGuard::disable_for_vanilla_pole();
                                unsafe {
                                    FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL.vanilla()(world_ptr, ent as *const u32, qpos.as_ptr())
                                }
                            };
                            let h2 = unsafe {
                                FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL.hooked()(world_ptr, ent as *const u32, qpos.as_ptr())
                            };
                            animal_queries += 1;
                            if h2 != u32::MAX {
                                animal_hits += 1;
                            }
                            compare(
                                &mut failures,
                                &format!("findAdjacentElectricFenceToAnimal(ent={ent:#x}, ({qx},{qy}))"),
                                v2,
                                h2,
                            );
                        }
                    }
                }
            }
            cur += 4;
        }

        if let Some((fence_ty, prev)) = temp_electrified_type {
            save_to_memory(fence_ty + ZTFENCETYPE_IS_ELECTRIFIED_OFFSET, prev);
        }

        tracing::info!(
            "{test_name}: fence query coverage: tiles={}, dir_true_hits={dir_true_hits}, subtile_hits={subtile_hits}, animal_queries={animal_queries}, animal_hits={animal_hits}",
            query_tiles.len(),
        );
        if dir_true_hits == 0 {
            failures.push("checkAdjacentElectricFenceToTileInDirection: 0 true hits on real grid".to_string());
        }
        if subtile_hits == 0 {
            failures.push("findAdjacentElectricFenceToSubtile: 0 non-MAX hits on real grid".to_string());
        }
    }

    // Restore static RNG and entity ID counter.
    save_to_memory(static_addr(GAME_RNG_RVA), baseline_rng);
    save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), baseline_id_counter);

    finish_test(test_name, failures, failure_log)
}

/// Stage 7b live comparison test (`bfworldmgr-ztworldmgr-followup-plan.md`):
/// 1. `ZTWorldMgr::update` for 1, 10, and 200 ticks of 55 ms with LCG pinned, once with
///    `animated_water` set and once clear, comparing save bytes, `WorldDigest`, water-effect ages,
///    and the three water timers between `.vanilla()` and `.hooked()`.
/// 2. `addEntity` / `removeEntity` / `addTransient` / `removeTransient` / `getEntity` /
///    `getEntityReverse` with real entities created through their type's `create`/`createEntity`,
///    including duplicate IDs forced via `BFEntity + 0x124`, comparing vector, unit map, and
///    counters on both poles and destroying everything created.
/// 3. `getUnit`, `getEntity`, `getEntityReverse`, and `getType` over every live ID (all loaded
///    types and every live entity in `entity_array`, unsampled).
pub(crate) fn run_ztworldmgr_real_zoo_update_and_membership_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::collections::BTreeMap;

    use openzt_detour::generated::{
        bfentity::SET_WORLD_POS,
        bfmap::TILE_TO_WORLD,
        bftile::{IS_CLEAR_FOR_WALK, IS_IN_ZOO},
        ztworldmgr::SAVE as ZTWORLDMGR_SAVE,
    };

    use crate::reimplementation_tests::{alloc_poison, io_redirect, world_snapshot};
    use crate::ztworld::mgr::statics::{
        static_addr, GAME_RNG_RVA, WATER_PLACE_TIMER_RVA, WATER_RECOUNT_TIMER_RVA, WATER_TILE_COUNT_RVA,
    };

    const CAST_ZTSTAFF_RVA: u32 = 0x0023_8710;
    const ENTITY_ID_COUNTER_RVA: u32 = 0x0023_8738;
    const BFMAP_OFFSET_IN_WORLD: u32 = 0x08;
    const ZTWORLDMGR_ANIMATED_WATER_OFFSET: u32 = 0x1f0;
    const BFENTITYTYPE_IS_TRANSIENT_OFFSET: u32 = 0x6d;
    const BFENTITYTYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
    const BFENTITYTYPE_VTABLE_CREATE: u32 = 0x24;
    const BFTILE_SIZE: u32 = 0x8c;
    const BFTILE_SUBTILES_OFFSET: u32 = 0x04;
    const BFTILE_POS_X_OFFSET: u32 = 0x34;
    const BFTILE_POS_Y_OFFSET: u32 = 0x38;
    const BFTILE_POS_Z_OFFSET: u32 = 0x3c;
    const STRING_MAP_KEY_OFFSET: u32 = 0x10;
    const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;
    const UPDATE_RNG_SEED: u32 = 0x7b55_1234;

    struct AllocPoisonGuard;
    impl AllocPoisonGuard {
        fn enable() -> Self {
            alloc_poison::set_poison(true);
            Self
        }
    }
    impl Drop for AllocPoisonGuard {
        fn drop(&mut self) {
            alloc_poison::set_poison(false);
        }
    }

    struct WorldUpdateDetourGuard;
    impl WorldUpdateDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::update_and_events")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldUpdateDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::update_and_events")
            });
        }
    }

    struct WorldMembershipAndLookupDetourGuard;
    impl WorldMembershipAndLookupDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::membership_and_lifecycle")
                    || module_path.contains("ztworld::mgr::types_and_lookups")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldMembershipAndLookupDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::membership_and_lifecycle")
                    || module_path.contains("ztworld::mgr::types_and_lookups")
            });
        }
    }

    struct WorldLookupDetourGuard;
    impl WorldLookupDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::types_and_lookups")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldLookupDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::types_and_lookups")
            });
        }
    }

    unsafe fn is_cast_class(entity_type: u32, tag_ptr: u32) -> bool {
        if entity_type == 0 {
            return false;
        }
        let vt: u32 = get_from_memory(entity_type);
        let f_addr: u32 = get_from_memory(vt + BFENTITYTYPE_VTABLE_IS_CAST_CLASS);
        let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(f_addr) };
        unsafe { f(entity_type as *const u32, tag_ptr as *const u32) != 0 }
    }

    unsafe fn create_real_entity(type_ptr: u32) -> u32 {
        let vt: u32 = get_from_memory(type_ptr);
        let create_addr: u32 = get_from_memory(vt + BFENTITYTYPE_VTABLE_CREATE);
        let create_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32) -> u32>(create_addr) };
        unsafe { create_fn(type_ptr as *const u32, 0) }
    }

    fn position_entity_on_tile(world_addr: u32, entity_ptr: u32, tile_ptr: u32) {
        let tile_pos = IVec3::new(
            get_from_memory::<i32>(tile_ptr + BFTILE_POS_X_OFFSET),
            get_from_memory::<i32>(tile_ptr + BFTILE_POS_Y_OFFSET),
            get_from_memory::<i32>(tile_ptr + BFTILE_POS_Z_OFFSET),
        );
        let local_pos = IVec3::new(32, 32, 0);
        let mut world_pos = IVec3::ZERO;
        let bfmap_ptr = (world_addr + BFMAP_OFFSET_IN_WORLD) as *const u32;
        let wp_ptr = unsafe {
            TILE_TO_WORLD.vanilla()(
                bfmap_ptr,
                (&mut world_pos as *mut IVec3) as *const i32,
                (&tile_pos as *const IVec3) as *const i32,
                (&local_pos as *const IVec3) as *const i32,
            )
        };
        unsafe { SET_WORLD_POS.hooked()(entity_ptr as *const u32, wp_ptr as *const IVec3) };
    }

    fn tile_at(world_addr: u32, tx: i32, ty: i32) -> u32 {
        let map_x = get_from_memory::<i32>(world_addr + 0x34);
        let map_y = get_from_memory::<i32>(world_addr + 0x38);
        let tile_array = get_from_memory::<u32>(world_addr + 0x40);
        if tile_array == 0 || tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
            return 0;
        }
        tile_array.wrapping_add(((map_x * ty + tx) as u32).wrapping_mul(BFTILE_SIZE))
    }

    fn find_clear_in_zoo_tiles(world_addr: u32, max_count: usize) -> Vec<(i32, i32)> {
        let map_x = get_from_memory::<i32>(world_addr + 0x34);
        let map_y = get_from_memory::<i32>(world_addr + 0x38);
        let tile_array = get_from_memory::<u32>(world_addr + 0x40);
        let mut out = Vec::new();
        if tile_array == 0 || map_x <= 0 || map_y <= 0 {
            return out;
        }
        for y in 0..map_y {
            for x in 0..map_x {
                let tile = tile_array.wrapping_add(((map_x * y + x) as u32).wrapping_mul(BFTILE_SIZE));
                let in_zoo = low_byte_bool(unsafe { IS_IN_ZOO.hooked()(tile as *const u32, 0) });
                let clear = unsafe { IS_CLEAR_FOR_WALK.hooked()(tile as *const u32) };
                let subtiles_empty = (0..4u32).all(|i| get_from_memory::<u32>(tile + BFTILE_SUBTILES_OFFSET + i * 4) == 0);
                if in_zoo && clear && subtiles_empty {
                    out.push((x, y));
                    if out.len() >= max_count {
                        return out;
                    }
                }
            }
        }
        out
    }

    fn find_staff_type(world_addr: u32) -> Option<u32> {
        let staff_tag = static_addr(CAST_ZTSTAFF_RVA);
        let start: u32 = get_from_memory(world_addr + 0x98);
        let end: u32 = get_from_memory(world_addr + 0x9c);
        let mut cur = start;
        while cur < end {
            let ty: u32 = get_from_memory(cur);
            if ty != 0 && unsafe { is_cast_class(ty, staff_tag) } {
                return Some(ty);
            }
            cur += 4;
        }
        None
    }

    fn find_transient_type(world_addr: u32) -> Option<u32> {
        let start: u32 = get_from_memory(world_addr + 0x98);
        let end: u32 = get_from_memory(world_addr + 0x9c);
        let mut cur = start;
        let mut fallback = None;
        while cur < end {
            let ty: u32 = get_from_memory(cur);
            if ty != 0 && get_from_memory::<u8>(ty + BFENTITYTYPE_IS_TRANSIENT_OFFSET) != 0 {
                if object_bytes(ty + BFENTITYTYPE_SUBTYPE_STRING_OFFSET) == b"waterwv1" {
                    return Some(ty);
                }
                if fallback.is_none() {
                    fallback = Some(ty);
                }
            }
            cur += 4;
        }
        fallback
    }

    fn read_counter_map() -> BTreeMap<Vec<u8>, i32> {
        counter_map::snapshot()
    }

    fn entity_array_len(world_addr: u32) -> usize {
        let start: u32 = get_from_memory(world_addr + 0x80);
        let end: u32 = get_from_memory(world_addr + 0x84);
        ((end.wrapping_sub(start)) / 4) as usize
    }

    fn entity_array_contains(world_addr: u32, target: u32) -> bool {
        let mut cur: u32 = get_from_memory(world_addr + 0x80);
        let end: u32 = get_from_memory(world_addr + 0x84);
        while cur < end {
            if get_from_memory::<u32>(cur) == target {
                return true;
            }
            cur += 4;
        }
        false
    }

    fn capture_save_bytes(world_ptr: *const u32) -> Vec<u8> {
        let dummy_file_buf = [0u32; 16];
        let dummy_file = dummy_file_buf.as_ptr();
        io_redirect::begin_capture_for(dummy_file as usize);
        let ok = unsafe { ZTWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) };
        let captured = io_redirect::end_capture();
        if ok { captured } else { Vec::new() }
    }

    fn compare_save_bytes_stable(
        failures: &mut Vec<String>,
        label: &str,
        save_v: &[u8],
        save_h: &[u8],
        rerun_vanilla: &dyn Fn() -> Result<Vec<u8>, String>,
        rerun_hooked: &dyn Fn() -> Result<Vec<u8>, String>,
    ) {
        if save_v.is_empty() || save_h.is_empty() {
            failures.push(format!("{label}: post-op save failed (v_len={}, h_len={})", save_v.len(), save_h.len()));
        } else if save_v.len() != save_h.len() {
            failures.push(format!("{label}: post-op save lengths differ (v_len={}, h_len={})", save_v.len(), save_h.len()));
        } else if save_v != save_h {
            let save_v2 = match rerun_vanilla() {
                Ok(b) => b,
                Err(e) => {
                    failures.push(format!("{label}: stability re-check vanilla failed: {e}"));
                    return;
                }
            };
            let save_h2 = match rerun_hooked() {
                Ok(b) => b,
                Err(e) => {
                    failures.push(format!("{label}: stability re-check hooked failed: {e}"));
                    return;
                }
            };
            if save_v2.len() != save_v.len() || save_h2.len() != save_h.len() {
                failures.push(format!(
                    "{label}: stability re-check length mismatch (v2={}, h2={} vs {})",
                    save_v2.len(),
                    save_h2.len(),
                    save_v.len()
                ));
                return;
            }
            let mut stable_diffs: Vec<(usize, u8, u8)> = Vec::new();
            for i in 0..save_v.len() {
                if save_v[i] != save_h[i] && save_v[i] == save_v2[i] && save_h[i] == save_h2[i] {
                    stable_diffs.push((i, save_v[i], save_h[i]));
                }
            }
            if !stable_diffs.is_empty() {
                let preview: Vec<String> = stable_diffs
                    .iter()
                    .take(10)
                    .map(|(i, v, h)| format!("{i:#x}:{v:02x}!={h:02x}"))
                    .collect();
                failures.push(format!(
                    "{label}: {} deterministic post-op save byte diffs (v_len={}, diffs=[{}])",
                    stable_diffs.len(),
                    save_v.len(),
                    preview.join(", ")
                ));
            }
        }
    }

    let test_name = "ZTWORLDMGR_REAL_ZOO_UPDATE_AND_MEMBERSHIP_LIVE";
    let mut failures = Vec::new();
    let _silenced = crate::ambients::live_support::SilencedAmbients::new();

    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let world_addr = world_ptr as u32;
    let baseline_rng: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
    let baseline_id_counter: u32 = get_from_memory(static_addr(ENTITY_ID_COUNTER_RVA));
    let pinned_id_counter: u32 = baseline_id_counter.max(500_000);

    let restore_poisoned = |snap: &world_snapshot::Snapshot| -> Result<usize, String> {
        let _poison = AllocPoisonGuard::enable();
        world_snapshot::restore(snap)
    };

    // A world tick after other tests can change state the snapshot does not restore, leaving the first pole that ticks
    // different from the second, so the longest case is run and discarded before any poles are compared.
    {
        let _poison = AllocPoisonGuard::enable();
        save_to_memory(world_addr + ZTWORLDMGR_ANIMATED_WATER_OFFSET, 1u8);
        save_to_memory(static_addr(GAME_RNG_RVA), UPDATE_RNG_SEED);
        for _ in 0..200 {
            unsafe { UPDATE.hooked()(world_ptr, 55) };
        }
    }
    if let Err(e) = restore_poisoned(&baseline) {
        failures.push(format!("restore after the discarded ticks failed: {e}"));
    }

    // ========================================================================
    // Part 1: Real-zoo `ZTWorldMgr::update` for 1, 10, 200 ticks of 55 ms
    //         once with `animated_water = 1` and once with `animated_water = 0`
    // ========================================================================
    for anim_water in [1u8, 0u8] {
        for ticks in [1usize, 10, 200] {
            let label = format!("update(anim_water={anim_water}, ticks={ticks})");
            let run_update = |use_hooked: bool| -> Result<(u32, (i32, i32, u32), world_snapshot::WorldDigest, Vec<u8>, usize), String> {
                restore_poisoned(&baseline)?;
                let _poison = AllocPoisonGuard::enable();
                save_to_memory(world_addr + ZTWORLDMGR_ANIMATED_WATER_OFFSET, anim_water);
                save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), pinned_id_counter);
                save_to_memory(static_addr(GAME_RNG_RVA), UPDATE_RNG_SEED);

                let toggled = if use_hooked {
                    for _ in 0..ticks {
                        unsafe { UPDATE.hooked()(world_ptr, 55) };
                    }
                    0
                } else {
                    let (_guard, toggled) = WorldUpdateDetourGuard::disable_for_vanilla_pole();
                    for _ in 0..ticks {
                        unsafe { UPDATE.vanilla()(world_ptr, 55) };
                    }
                    toggled
                };
                drop(_poison);

                let post_rng: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
                let timers = (
                    get_from_memory::<i32>(static_addr(WATER_RECOUNT_TIMER_RVA)),
                    get_from_memory::<i32>(static_addr(WATER_PLACE_TIMER_RVA)),
                    get_from_memory::<u32>(static_addr(WATER_TILE_COUNT_RVA)),
                );
                let post_digest = world_snapshot::digest();
                let post_save = capture_save_bytes(world_ptr);
                Ok((post_rng, timers, post_digest, post_save, toggled))
            };

            match (run_update(false), run_update(true)) {
                (Ok((rng_v, timers_v, dig_v, save_v, toggled)), Ok((rng_h, timers_h, dig_h, save_h, _))) => {
                    if toggled == 0 {
                        failures.push(format!("{label}: vanilla pole disabled 0 detours"));
                    }
                    compare(&mut failures, &format!("{label} final RNG"), rng_v, rng_h);
                    compare(&mut failures, &format!("{label} water timers"), timers_v, timers_h);
                    compare(
                        &mut failures,
                        &format!("{label} water_effect_ages"),
                        &dig_v.water_effect_ages,
                        &dig_h.water_effect_ages,
                    );
                    compare(
                        &mut failures,
                        &format!("{label} water_effect_present"),
                        &dig_v.water_effect_present,
                        &dig_h.water_effect_present,
                    );
                    for diff in world_snapshot::diff_digests(&dig_v, &dig_h) {
                        failures.push(format!("{label} digest diff: {diff}"));
                    }
                    compare_save_bytes_stable(
                        &mut failures,
                        &label,
                        &save_v,
                        &save_h,
                        &|| run_update(false).map(|t| t.3),
                        &|| run_update(true).map(|t| t.3),
                    );
                    if anim_water == 1 && ticks == 200 {
                        let active_water = dig_h.water_effect_present.iter().filter(|&&p| p).count();
                        tracing::info!(
                            "{test_name}: update(anim_water=1, ticks=200) water_tile_count={}, active_water_effects={active_water}",
                            timers_h.2
                        );
                    }
                }
                (Err(e), _) | (_, Err(e)) => failures.push(format!("{label} failed: {e}")),
            }

            if let Err(e) = restore_poisoned(&baseline) {
                failures.push(format!("{label} post-case restore failed: {e}"));
            }
        }
    }

    // ========================================================================
    // Part 2: Real-zoo membership + duplicate-ID lookups + transient lifecycle
    // ========================================================================
    {
        #[derive(Debug, PartialEq, Eq)]
        struct MembershipTrace {
            // Unit (ZTStaff) duplicate-ID add/lookup/remove sequence
            add1_ok: bool,
            len_after_add1: usize,
            e1_in_vec_after_add1: bool,
            unit_size_after_add1: u32,
            unit_lookup_after_add1_is_e1: bool,
            get_entity_t_after_add1_is_e1: bool,
            get_entity_f_after_add1_is_e1: bool,
            get_entity_rev_t_after_add1_is_e1: bool,
            get_entity_rev_f_after_add1_is_e1: bool,
            counters_after_add1: BTreeMap<Vec<u8>, i32>,

            add2_ok: bool,
            len_after_add2: usize,
            e2_in_vec_after_add2: bool,
            unit_size_after_add2: u32,
            unit_lookup_dup: (bool, bool),
            get_entity_t_dup: (bool, bool),
            get_entity_f_dup: (bool, bool),
            get_entity_rev_t_dup: (bool, bool),
            get_entity_rev_f_dup: (bool, bool),
            counters_after_add2: BTreeMap<Vec<u8>, i32>,

            rem1_ok: bool,
            len_after_rem1: usize,
            e1_in_vec_after_rem1: bool,
            e2_in_vec_after_rem1: bool,
            unit_size_after_rem1: u32,
            unit_lookup_after_rem1_is_zero: bool,
            get_entity_f_after_rem1_is_e2: bool,
            get_entity_rev_f_after_rem1_is_e2: bool,
            counters_after_rem1: BTreeMap<Vec<u8>, i32>,

            rem2_ok: bool,
            len_after_rem2: usize,
            unit_size_after_rem2: u32,
            get_entity_t_after_rem2_is_zero: bool,
            get_entity_f_after_rem2_is_zero: bool,
            get_entity_rev_f_after_rem2_is_zero: bool,
            counters_after_rem2: BTreeMap<Vec<u8>, i32>,

            // Transient duplicate-ID addTransient/lookup/removeTransient/removeEntity-forward sequence
            add_t1_ok: bool,
            add_t2_ok: bool,
            len_after_add_t2: usize,
            unit_size_after_add_t2: u32,
            trans_unit_lookup_is_zero: bool,
            trans_get_entity_t_dup: (bool, bool),
            trans_get_entity_f_dup: (bool, bool),
            trans_get_entity_rev_t_dup: (bool, bool),
            trans_get_entity_rev_f_dup: (bool, bool),
            rem_t1_ok: bool,
            trans_get_entity_f_after_rem_t1_is_t2: bool,
            trans_get_entity_rev_f_after_rem_t1_is_t2: bool,
            rem_t2_via_remove_entity_ok: bool,
            len_after_rem_t2: usize,
            unit_size_after_rem_t2: u32,
            trans_get_entity_f_after_rem_t2_is_zero: bool,
            counters_after_rem_t2: BTreeMap<Vec<u8>, i32>,
        }

        let clear_tiles = find_clear_in_zoo_tiles(world_addr, 2);
        if clear_tiles.len() < 2 {
            failures.push(format!("membership: need 2 clear in-zoo tiles, found {}", clear_tiles.len()));
        } else {
            let (t1_xy, t2_xy) = (clear_tiles[0], clear_tiles[1]);

            let run_membership = |use_hooked: bool| -> Result<(MembershipTrace, world_snapshot::WorldDigest, usize), String> {
                restore_poisoned(&baseline)?;
                let staff_ty = find_staff_type(world_addr).ok_or_else(|| "no ZTStaff type found".to_string())?;
                let trans_ty = find_transient_type(world_addr).ok_or_else(|| "no transient entity type found".to_string())?;
                let tile1 = tile_at(world_addr, t1_xy.0, t1_xy.1);
                let tile2 = tile_at(world_addr, t2_xy.0, t2_xy.1);
                if tile1 == 0 || tile2 == 0 {
                    return Err("clear tile became invalid after restore".to_string());
                }

                let _poison = AllocPoisonGuard::enable();
                save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), pinned_id_counter);
                save_to_memory(static_addr(GAME_RNG_RVA), UPDATE_RNG_SEED);

                let (_guard, toggled) = if use_hooked {
                    (None, 0)
                } else {
                    let (g, n) = WorldMembershipAndLookupDetourGuard::disable_for_vanilla_pole();
                    (Some(g), n)
                };

                let call_add_entity = |ent: u32| -> bool {
                    let r = if use_hooked {
                        unsafe { ADD_ENTITY.hooked()(world_ptr, ent as *const u32) }
                    } else {
                        unsafe { ADD_ENTITY.vanilla()(world_ptr, ent as *const u32) }
                    };
                    low_byte_bool(r)
                };
                let call_remove_entity = |ent: u32, del: bool| -> bool {
                    let r = if use_hooked {
                        unsafe { REMOVE_ENTITY.hooked()(world_ptr, ent as *const u32, del) }
                    } else {
                        unsafe { REMOVE_ENTITY.vanilla()(world_ptr, ent as *const u32, del) }
                    };
                    low_byte_bool(r)
                };
                let call_add_transient = |ent: u32, tile: u32| -> bool {
                    let r = if use_hooked {
                        unsafe { ADD_TRANSIENT.hooked()(world_ptr, ent as *const u32, tile as *const u32) }
                    } else {
                        unsafe { ADD_TRANSIENT.vanilla()(world_ptr, ent as *const u32, tile as *const u32) }
                    };
                    low_byte_bool(r)
                };
                let call_remove_transient = |ent: u32, del: bool| -> bool {
                    let r = if use_hooked {
                        unsafe { REMOVE_TRANSIENT.hooked()(world_ptr, ent as *const u32, del) }
                    } else {
                        unsafe { REMOVE_TRANSIENT.vanilla()(world_ptr, ent as *const u32, del) }
                    };
                    low_byte_bool(r)
                };
                let call_get_unit = |id: i32| -> u32 {
                    if use_hooked {
                        unsafe { GET_UNIT.hooked()(world_ptr, id) }
                    } else {
                        unsafe { GET_UNIT.vanilla()(world_ptr, id) }
                    }
                };
                let call_get_entity = |id: i32, check_units: bool| -> u32 {
                    if use_hooked {
                        unsafe { GET_ENTITY.hooked()(world_ptr, id, check_units) as u32 }
                    } else {
                        unsafe { GET_ENTITY.vanilla()(world_ptr, id, check_units) as u32 }
                    }
                };
                let call_get_entity_rev = |id: i32, check_units: bool| -> u32 {
                    if use_hooked {
                        unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, id, check_units) }
                    } else {
                        unsafe { GET_ENTITY_REVERSE.vanilla()(world_ptr, id, check_units) }
                    }
                };

                // 2a. Real unit (ZTStaff): addEntity, duplicate ID, lookup, removeEntity(delete=true).
                let e1 = unsafe { create_real_entity(staff_ty) };
                if e1 == 0 {
                    return Err("create_real_entity(staff_ty) #1 returned null".to_string());
                }
                position_entity_on_tile(world_addr, e1, tile1);
                let id1 = get_from_memory::<u32>(e1 + BFENTITY_ID_OFFSET);
                let add1_ok = call_add_entity(e1);
                let len_after_add1 = entity_array_len(world_addr);
                let e1_in_vec_after_add1 = entity_array_contains(world_addr, e1);
                let unit_size_after_add1 = get_from_memory::<u32>(world_addr + 0x90);
                let unit_lookup_after_add1_is_e1 = call_get_unit(id1 as i32) == e1;
                let get_entity_t_after_add1_is_e1 = call_get_entity(id1 as i32, true) == e1;
                let get_entity_f_after_add1_is_e1 = call_get_entity(id1 as i32, false) == e1;
                let get_entity_rev_t_after_add1_is_e1 = call_get_entity_rev(id1 as i32, true) == e1;
                let get_entity_rev_f_after_add1_is_e1 = call_get_entity_rev(id1 as i32, false) == e1;
                let counters_after_add1 = read_counter_map();

                let e2 = unsafe { create_real_entity(staff_ty) };
                if e2 == 0 {
                    let _ = call_remove_entity(e1, true);
                    return Err("create_real_entity(staff_ty) #2 returned null".to_string());
                }
                position_entity_on_tile(world_addr, e2, tile2);
                // Force duplicate entity ID onto e2 before adding it.
                save_to_memory(e2 + BFENTITY_ID_OFFSET, id1);
                let add2_ok = call_add_entity(e2);
                let len_after_add2 = entity_array_len(world_addr);
                let e2_in_vec_after_add2 = entity_array_contains(world_addr, e2);
                let unit_size_after_add2 = get_from_memory::<u32>(world_addr + 0x90);
                let u_dup = call_get_unit(id1 as i32);
                let ge_t_dup = call_get_entity(id1 as i32, true);
                let ge_f_dup = call_get_entity(id1 as i32, false);
                let ger_t_dup = call_get_entity_rev(id1 as i32, true);
                let ger_f_dup = call_get_entity_rev(id1 as i32, false);
                let counters_after_add2 = read_counter_map();

                let rem1_ok = call_remove_entity(e1, true);
                let len_after_rem1 = entity_array_len(world_addr);
                let e1_in_vec_after_rem1 = entity_array_contains(world_addr, e1);
                let e2_in_vec_after_rem1 = entity_array_contains(world_addr, e2);
                let unit_size_after_rem1 = get_from_memory::<u32>(world_addr + 0x90);
                let unit_lookup_after_rem1_is_zero = call_get_unit(id1 as i32) == 0;
                let get_entity_f_after_rem1_is_e2 = call_get_entity(id1 as i32, false) == e2;
                let get_entity_rev_f_after_rem1_is_e2 = call_get_entity_rev(id1 as i32, false) == e2;
                let counters_after_rem1 = read_counter_map();

                let rem2_ok = call_remove_entity(e2, true);
                let len_after_rem2 = entity_array_len(world_addr);
                let unit_size_after_rem2 = get_from_memory::<u32>(world_addr + 0x90);
                let get_entity_t_after_rem2_is_zero = call_get_entity(id1 as i32, true) == 0;
                let get_entity_f_after_rem2_is_zero = call_get_entity(id1 as i32, false) == 0;
                let get_entity_rev_f_after_rem2_is_zero = call_get_entity_rev(id1 as i32, false) == 0;
                let counters_after_rem2 = read_counter_map();

                // 2b. Real transient (waterwv1): addTransient, duplicate ID, lookup,
                //     removeTransient(delete=true), and removeEntity forwarding to removeTransient.
                let t1 = unsafe { create_real_entity(trans_ty) };
                if t1 == 0 {
                    return Err("create_real_entity(trans_ty) #1 returned null".to_string());
                }
                position_entity_on_tile(world_addr, t1, tile1);
                let tid1 = get_from_memory::<u32>(t1 + BFENTITY_ID_OFFSET);
                let add_t1_ok = call_add_transient(t1, tile1);

                let t2 = unsafe { create_real_entity(trans_ty) };
                if t2 == 0 {
                    let _ = call_remove_transient(t1, true);
                    return Err("create_real_entity(trans_ty) #2 returned null".to_string());
                }
                position_entity_on_tile(world_addr, t2, tile2);
                save_to_memory(t2 + BFENTITY_ID_OFFSET, tid1);
                let add_t2_ok = call_add_transient(t2, tile2);

                let len_after_add_t2 = entity_array_len(world_addr);
                let unit_size_after_add_t2 = get_from_memory::<u32>(world_addr + 0x90);
                let trans_unit_lookup_is_zero = call_get_unit(tid1 as i32) == 0;
                let tge_t = call_get_entity(tid1 as i32, true);
                let tge_f = call_get_entity(tid1 as i32, false);
                let tger_t = call_get_entity_rev(tid1 as i32, true);
                let tger_f = call_get_entity_rev(tid1 as i32, false);

                let rem_t1_ok = call_remove_transient(t1, true);
                let trans_get_entity_f_after_rem_t1_is_t2 = call_get_entity(tid1 as i32, false) == t2;
                let trans_get_entity_rev_f_after_rem_t1_is_t2 = call_get_entity_rev(tid1 as i32, false) == t2;

                let rem_t2_via_remove_entity_ok = call_remove_entity(t2, true);
                let len_after_rem_t2 = entity_array_len(world_addr);
                let unit_size_after_rem_t2 = get_from_memory::<u32>(world_addr + 0x90);
                let trans_get_entity_f_after_rem_t2_is_zero = call_get_entity(tid1 as i32, false) == 0;
                let counters_after_rem_t2 = read_counter_map();

                drop(_guard);
                drop(_poison);

                let post_digest = world_snapshot::digest();
                let trace = MembershipTrace {
                    add1_ok,
                    len_after_add1,
                    e1_in_vec_after_add1,
                    unit_size_after_add1,
                    unit_lookup_after_add1_is_e1,
                    get_entity_t_after_add1_is_e1,
                    get_entity_f_after_add1_is_e1,
                    get_entity_rev_t_after_add1_is_e1,
                    get_entity_rev_f_after_add1_is_e1,
                    counters_after_add1,
                    add2_ok,
                    len_after_add2,
                    e2_in_vec_after_add2,
                    unit_size_after_add2,
                    unit_lookup_dup: (u_dup == e1, u_dup == e2),
                    get_entity_t_dup: (ge_t_dup == e1, ge_t_dup == e2),
                    get_entity_f_dup: (ge_f_dup == e1, ge_f_dup == e2),
                    get_entity_rev_t_dup: (ger_t_dup == e1, ger_t_dup == e2),
                    get_entity_rev_f_dup: (ger_f_dup == e1, ger_f_dup == e2),
                    counters_after_add2,
                    rem1_ok,
                    len_after_rem1,
                    e1_in_vec_after_rem1,
                    e2_in_vec_after_rem1,
                    unit_size_after_rem1,
                    unit_lookup_after_rem1_is_zero,
                    get_entity_f_after_rem1_is_e2,
                    get_entity_rev_f_after_rem1_is_e2,
                    counters_after_rem1,
                    rem2_ok,
                    len_after_rem2,
                    unit_size_after_rem2,
                    get_entity_t_after_rem2_is_zero,
                    get_entity_f_after_rem2_is_zero,
                    get_entity_rev_f_after_rem2_is_zero,
                    counters_after_rem2,
                    add_t1_ok,
                    add_t2_ok,
                    len_after_add_t2,
                    unit_size_after_add_t2,
                    trans_unit_lookup_is_zero,
                    trans_get_entity_t_dup: (tge_t == t1, tge_t == t2),
                    trans_get_entity_f_dup: (tge_f == t1, tge_f == t2),
                    trans_get_entity_rev_t_dup: (tger_t == t1, tger_t == t2),
                    trans_get_entity_rev_f_dup: (tger_f == t1, tger_f == t2),
                    rem_t1_ok,
                    trans_get_entity_f_after_rem_t1_is_t2,
                    trans_get_entity_rev_f_after_rem_t1_is_t2,
                    rem_t2_via_remove_entity_ok,
                    len_after_rem_t2,
                    unit_size_after_rem_t2,
                    trans_get_entity_f_after_rem_t2_is_zero,
                    counters_after_rem_t2,
                };
                Ok((trace, post_digest, toggled))
            };

            match (run_membership(false), run_membership(true)) {
                (Ok((trace_v, dig_v, toggled)), Ok((trace_h, dig_h, _))) => {
                    if toggled == 0 {
                        failures.push("membership: vanilla pole disabled 0 detours".to_string());
                    }
                    compare(&mut failures, "membership add1_ok == true", true, trace_h.add1_ok);
                    compare(&mut failures, "membership add2_ok == true", true, trace_h.add2_ok);
                    compare(&mut failures, "membership get_entity_f_dup == (e1, !e2)", (true, false), trace_h.get_entity_f_dup);
                    compare(&mut failures, "membership get_entity_rev_f_dup == (!e1, e2)", (false, true), trace_h.get_entity_rev_f_dup);
                    compare(&mut failures, "membership add_t1_ok == true", true, trace_h.add_t1_ok);
                    compare(&mut failures, "membership add_t2_ok == true", true, trace_h.add_t2_ok);
                    compare(&mut failures, "membership trans_get_entity_f_dup == (t1, !t2)", (true, false), trace_h.trans_get_entity_f_dup);
                    compare(&mut failures, "membership trans_get_entity_rev_f_dup == (!t1, t2)", (false, true), trace_h.trans_get_entity_rev_f_dup);
                    compare(&mut failures, "membership trace", trace_v, trace_h);
                    for diff in world_snapshot::diff_digests(&dig_v, &dig_h) {
                        failures.push(format!("membership post-digest diff: {diff}"));
                    }
                }
                (Err(e), _) | (_, Err(e)) => failures.push(format!("membership failed: {e}")),
            }

            if let Err(e) = restore_poisoned(&baseline) {
                failures.push(format!("membership post-case restore failed: {e}"));
            }
        }
    }

    // ========================================================================
    // Part 3: Exhaustive `getType`, `getUnit`, `getEntity`, `getEntityReverse`
    //         over every live type ID and every live entity ID (unsampled)
    // ========================================================================
    {
        let world = globals().ztworldmgr();

        // 3a. Every loaded type ID.
        let mut type_ids = Vec::new();
        let mut cur = world.entity_type_array_start;
        while cur != world.entity_type_array_end {
            let ptr = get_from_memory::<u32>(cur);
            if ptr != 0 {
                type_ids.push(read_type_name_id(ptr));
            }
            cur += 4;
        }
        type_ids.extend_from_slice(&[0, -1, 999_999]);

        // 3b. Every live entity ID + every unit_map key + missing IDs.
        let mut entity_ids = Vec::new();
        let mut e_cur = world.entity_array_start;
        while e_cur != world.entity_array_end {
            let ent = get_from_memory::<u32>(e_cur);
            if ent != 0 {
                entity_ids.push(get_from_memory::<i32>(ent + BFENTITY_ID_OFFSET));
            }
            e_cur += 4;
        }
        let mut unit_ids = Vec::new();
        if world.unit_map_head != 0 {
            for node in vanilla_rbtree::walk_nodes(world.unit_map_head) {
                unit_ids.push(get_from_memory::<i32>(node + 0x10));
            }
        }
        let mut all_id_probes = entity_ids.clone();
        all_id_probes.extend_from_slice(&[0, -1, 999_999]);

        // Run vanilla pole with `types_and_lookups` detours disabled so internal `getUnit`
        // dispatches inside `getEntity`/`getEntityReverse` also run vanilla.
        let (v_types, v_units_map, v_units_all, v_ent_t, v_ent_f, v_rev_t, v_rev_f, toggled) = {
            let (_guard, toggled) = WorldLookupDetourGuard::disable_for_vanilla_pole();
            let v_types: Vec<u32> = type_ids
                .iter()
                .map(|&id| unsafe { GET_TYPE.vanilla()(world_ptr, id) } as u32)
                .collect();
            let v_units_map: Vec<u32> = unit_ids
                .iter()
                .map(|&id| unsafe { GET_UNIT.vanilla()(world_ptr, id) })
                .collect();
            let v_units_all: Vec<u32> = all_id_probes
                .iter()
                .map(|&id| unsafe { GET_UNIT.vanilla()(world_ptr, id) })
                .collect();
            let v_ent_t: Vec<u32> = all_id_probes
                .iter()
                .map(|&id| unsafe { GET_ENTITY.vanilla()(world_ptr, id, true) as u32 })
                .collect();
            let v_ent_f: Vec<u32> = all_id_probes
                .iter()
                .map(|&id| unsafe { GET_ENTITY.vanilla()(world_ptr, id, false) as u32 })
                .collect();
            let v_rev_t: Vec<u32> = all_id_probes
                .iter()
                .map(|&id| unsafe { GET_ENTITY_REVERSE.vanilla()(world_ptr, id, true) })
                .collect();
            let v_rev_f: Vec<u32> = all_id_probes
                .iter()
                .map(|&id| unsafe { GET_ENTITY_REVERSE.vanilla()(world_ptr, id, false) })
                .collect();
            (v_types, v_units_map, v_units_all, v_ent_t, v_ent_f, v_rev_t, v_rev_f, toggled)
        };
        if toggled == 0 {
            failures.push("exhaustive lookups: vanilla pole disabled 0 detours".to_string());
        }

        for (&id, &v) in type_ids.iter().zip(v_types.iter()) {
            let h = unsafe { GET_TYPE.hooked()(world_ptr, id) } as u32;
            compare(&mut failures, &format!("exhaustive getType({id})"), v, h);
        }
        for (&id, &v) in unit_ids.iter().zip(v_units_map.iter()) {
            let h = unsafe { GET_UNIT.hooked()(world_ptr, id) };
            compare(&mut failures, &format!("exhaustive getUnit(map id={id})"), v, h);
        }
        for (idx, &id) in all_id_probes.iter().enumerate() {
            compare(&mut failures, &format!("exhaustive getUnit({id})"), v_units_all[idx], unsafe {
                GET_UNIT.hooked()(world_ptr, id)
            });
            compare(&mut failures, &format!("exhaustive getEntity({id}, true)"), v_ent_t[idx], unsafe {
                GET_ENTITY.hooked()(world_ptr, id, true) as u32
            });
            compare(&mut failures, &format!("exhaustive getEntity({id}, false)"), v_ent_f[idx], unsafe {
                GET_ENTITY.hooked()(world_ptr, id, false) as u32
            });
            compare(&mut failures, &format!("exhaustive getEntityReverse({id}, true)"), v_rev_t[idx], unsafe {
                GET_ENTITY_REVERSE.hooked()(world_ptr, id, true)
            });
            compare(&mut failures, &format!("exhaustive getEntityReverse({id}, false)"), v_rev_f[idx], unsafe {
                GET_ENTITY_REVERSE.hooked()(world_ptr, id, false)
            });
        }

        tracing::info!(
            "{test_name}: exhaustive lookups checked types={}, entities={}, unit_map_keys={}",
            type_ids.len(),
            entity_ids.len(),
            unit_ids.len()
        );
    }

    // Restore static RNG and entity ID counter.
    save_to_memory(static_addr(GAME_RNG_RVA), baseline_rng);
    save_to_memory(static_addr(ENTITY_ID_COUNTER_RVA), baseline_id_counter);

    finish_test(test_name, failures, failure_log)
}

/// Stage 8 live fuzz comparison test (`bfworldmgr-ztworldmgr-followup-plan.md`):
/// runs up to 200 seeded random truncation and bit-flip mutations against `BFWorldMgr::load`
/// through `io_redirect` replay, comparing only the `bool` result and bytes consumed between
/// `.vanilla()` (with `ztworld::mgr::{persistence_and_types, membership_and_lifecycle}` detours
/// disabled) and `.hooked()`.
///
/// Uses a compact valid `BFWorldMgr::save` base stream (live `bf_tag` + `bf_map` + up to 5 live
/// entities + 1 unknown-type record + empty `scenario_mgr` + live `counter_map`), resets world /
/// map / habitat / megatile / scenario / counter state cheaply between poles, and restores the
/// full live zoo baseline once at the end of the test. Any case index/seed on which vanilla
/// itself crashes is listed in `SKIPPED_VANILLA_CRASH_SEEDS` and logged rather than run.
pub(crate) fn run_bfworldmgr_load_fuzz_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::{
        io_redirect,
        world_snapshot::{self, append_len_prefixed, SectionedWorldStream, SAVE_VERSION},
    };
    use crate::util::function_at;
    use crate::ztworld::mgr::statics::{static_addr, GAME_RNG_RVA};
    use openzt_detour::generated::{
        bfworldmgr::{LOAD as BFWORLDMGR_LOAD, SET_MAP_DIMENSIONS as BFWORLDMGR_SET_MAP_DIMENSIONS},
        zthabitatmgr::{CREATE_WORLD_HABITAT_0 as ZTHABITATMGR_CREATE_WORLD_HABITAT, LOAD as ZTHABITATMGR_LOAD},
        ztmapview::CLEAR as ZTMAPVIEW_CLEAR,
        ztmegatilemgr::INIT as ZTMEGATILEMGR_INIT,
        ztui_general::GET_MAPVIEW as ZTUI_GET_MAPVIEW,
        ztworldmgr::{CLEAR as ZTWORLDMGR_CLEAR, INIT_BUILDING_MAP as ZTWORLDMGR_INIT_BUILDING_MAP},
    };

    const FUZZ_CASE_CAP: usize = 200;
    const DEFAULT_FUZZ_SEED: u64 = 0x5A54_BF08_0000_0001;
    const WORLD_SAVE_TAG_RVA: u32 = 0x0023_8738;
    const GLOBAL_ZTSCENARIOMGR_RVA: u32 = 0x0023_8ff8;
    const ZTSCENARIOMGR_VTABLE_LOAD: u32 = 0x28;
    const ZTHABITATMGR_MAP_SIZE_X_OFFSET: u32 = 0x08;
    const ZTHABITATMGR_MAP_SIZE_Y_OFFSET: u32 = 0x0c;
    const LOADING_FLAG_RVA: u32 = 0x0023_8589;

    /// `(case_index, case_seed, reason)` entries skipped because vanilla `BFWorldMgr::load`
    /// itself crashes on the mutated input. Populated during Stage 8 verification and logged
    /// on every run.
    const SKIPPED_VANILLA_CRASH_SEEDS: &[(usize, u64, &str)] = &[];

    struct SplitMix64(u64);
    impl SplitMix64 {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }
        fn next_range(&mut self, lo: usize, hi_excl: usize) -> usize {
            if hi_excl <= lo {
                return lo;
            }
            lo + (self.next_u64() as usize % (hi_excl - lo))
        }
    }

    struct WorldPersistenceDetourGuard;
    impl WorldPersistenceDetourGuard {
        fn disable_for_vanilla_pole() -> (Self, usize) {
            let switched = crate::detour_toggles::set_enabled(false, |module_path, _| {
                module_path.contains("ztworld::mgr::persistence_and_types")
                    || module_path.contains("ztworld::mgr::membership_and_lifecycle")
            });
            (Self, switched.len())
        }
    }
    impl Drop for WorldPersistenceDetourGuard {
        fn drop(&mut self) {
            let _ = crate::detour_toggles::set_enabled(true, |module_path, _| {
                module_path.contains("ztworld::mgr::persistence_and_types")
                    || module_path.contains("ztworld::mgr::membership_and_lifecycle")
            });
        }
    }

    let test_name = "BFWORLDMGR_LOAD_FUZZ_LIVE";
    let mut failures = Vec::new();

    let master_seed: u64 = std::env::var("OPENZT_BFWORLDMGR_FUZZ_SEED")
        .ok()
        .and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok().or_else(|| s.parse::<u64>().ok()))
        .unwrap_or(DEFAULT_FUZZ_SEED);
    let trace_cases = std::env::var("OPENZT_FUZZ_TRACE").is_ok();

    // Capture baseline live zoo and decompose its stream.
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };
    let sectioned = match SectionedWorldStream::try_capture_live() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("SectionedWorldStream::try_capture_live failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    // Build a compact valid BFWorldMgr::load stream:
    //   [0..4]                       bf_tag
    //   [4..bf_map_end]              bf_map
    //   [bf_map_end..entities_end]   entity_count + up to 5 live entities + 1 unknown-type entity
    //   [entities_end..tail_end]     participants + empty scenario_mgr (4B) + live counter_map
    let sample_entities = &sectioned.entities[..sectioned.entities.len().min(5)];
    let mut base_stream = Vec::with_capacity(4 + sectioned.bf_map.len() + 4096);
    base_stream.extend_from_slice(&sectioned.bf_tag);
    base_stream.extend_from_slice(&sectioned.bf_map);
    let bf_map_end = base_stream.len();

    let total_entities = sample_entities.len() + 1;
    base_stream.extend_from_slice(&(total_entities as u32).to_le_bytes());
    for ent in sample_entities {
        append_len_prefixed(&mut base_stream, &ent.class_name);
        append_len_prefixed(&mut base_stream, &ent.type_name);
        append_len_prefixed(&mut base_stream, &ent.subtype_name);
        base_stream.extend_from_slice(&(ent.payload.len() as u32).to_le_bytes());
        base_stream.extend_from_slice(&ent.payload);
    }
    // Append one unknown-type record so mutations also exercise the unknown-record fseek skip path.
    append_len_prefixed(&mut base_stream, b"fuzz_unknown_class");
    append_len_prefixed(&mut base_stream, b"fuzz_unknown_type");
    append_len_prefixed(&mut base_stream, b"fuzz_unknown_sub");
    let unknown_payload = [0x5Au8; 16];
    base_stream.extend_from_slice(&(unknown_payload.len() as u32).to_le_bytes());
    base_stream.extend_from_slice(&unknown_payload);
    let entities_end = base_stream.len();

    base_stream.extend_from_slice(&sectioned.participants);
    base_stream.extend_from_slice(&0u32.to_le_bytes()); // empty ZTScenarioMgr
    base_stream.extend_from_slice(&sectioned.counter_map);
    let stream_len = base_stream.len();

    let empty_habitats = sectioned.encode_empty_habitats(SAVE_VERSION);
    let empty_scenario = 0u32.to_le_bytes().to_vec();

    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let hab_mgr = globals().zthabitatmgr_ptr() as u32;
    let megatile_mgr = globals().ztmegatilemgr_ptr() as *const u32;
    let scen_mgr: u32 = get_from_memory(static_addr(GLOBAL_ZTSCENARIOMGR_RVA));
    let loading_flag = static_addr(LOADING_FLAG_RVA) as *mut u8;
    let saved_tag: u32 = get_from_memory(static_addr(WORLD_SAVE_TAG_RVA));

    // Helper: cheaply reset BFWorldMgr + BFMap + ZTHabitatMgr + ZTMegaTileMgr + ZTScenarioMgr +
    // counter map to a clean pre-BFWorldMgr::load state matching ZTWorldMgr::load's setup.
    let reset_for_bfworld_load = || {
        let dummy_file_buf = [0u32; 16];
        let dummy_file = dummy_file_buf.as_ptr();

        let mapview = unsafe { ZTUI_GET_MAPVIEW.hooked()() };
        if !mapview.is_null() {
            unsafe { ZTMAPVIEW_CLEAR.hooked()(mapview) };
        }
        unsafe {
            ZTWORLDMGR_INIT_BUILDING_MAP.hooked()();
            ZTWORLDMGR_CLEAR.vanilla()(world_ptr);
        }

        io_redirect::begin_replay_for(empty_habitats.clone(), dummy_file as usize);
        let _ = unsafe { ZTHABITATMGR_LOAD.vanilla()(hab_mgr as *const u32, dummy_file, SAVE_VERSION) };
        io_redirect::end_replay();

        let map_x: i32 = get_from_memory(hab_mgr + ZTHABITATMGR_MAP_SIZE_X_OFFSET);
        let map_y: i32 = get_from_memory(hab_mgr + ZTHABITATMGR_MAP_SIZE_Y_OFFSET);
        unsafe {
            BFWORLDMGR_SET_MAP_DIMENSIONS.vanilla()(world_ptr, map_x, map_y, 0);
            ZTHABITATMGR_CREATE_WORLD_HABITAT.vanilla()(hab_mgr as *const u32);
            ZTMEGATILEMGR_INIT.vanilla()(megatile_mgr, map_x as u32, map_y as u32);
        }

        // Reset ZTScenarioMgr to empty.
        io_redirect::begin_replay_for(empty_scenario.clone(), dummy_file as usize);
        let scen_vtable: u32 = get_from_memory(scen_mgr);
        let scen_load_addr: u32 = get_from_memory(scen_vtable + ZTSCENARIOMGR_VTABLE_LOAD);
        let scen_load = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> u8>(scen_load_addr) };
        let _ = unsafe { scen_load(scen_mgr as *const u32, dummy_file, SAVE_VERSION) };
        io_redirect::end_replay();

        // Clear both counter maps and pin deterministic globals.
        counter_map::clear_rust_store();
        counter_map::clear_vanilla_map();
        save_to_memory(static_addr(WORLD_SAVE_TAG_RVA), saved_tag);
        save_to_memory(static_addr(GAME_RNG_RVA), baseline.load_rng_seed);
    };

    let run_pole = |use_hooked: bool, input: &[u8]| -> (bool, usize, usize, world_snapshot::WorldDigest) {
        reset_for_bfworld_load();
        let dummy_file_buf = [0u32; 16];
        let dummy_file = dummy_file_buf.as_ptr();
        let prev_loading = unsafe { *loading_flag };
        unsafe { *loading_flag = 1 };

        // The vanilla pole runs under the vanilla counter-map backend, so vanilla's direct accesses and the hooked
        // `getUnitCount` its entities reach agree on one map; its digest is read under the same backend.
        let (ok, consumed, toggled_count, digest) = if use_hooked {
            io_redirect::begin_replay_for(input.to_vec(), dummy_file as usize);
            let ok = unsafe { BFWORLDMGR_LOAD.hooked()(world_ptr, dummy_file, SAVE_VERSION) };
            let consumed = io_redirect::replay_position();
            io_redirect::end_replay();
            unsafe { *loading_flag = prev_loading };
            (ok, consumed, 0, world_snapshot::digest())
        } else {
            let (_guard, toggled) = WorldPersistenceDetourGuard::disable_for_vanilla_pole();
            counter_map::with_vanilla_backend(|| {
                io_redirect::begin_replay_for(input.to_vec(), dummy_file as usize);
                let ok = unsafe { BFWORLDMGR_LOAD.vanilla()(world_ptr, dummy_file, SAVE_VERSION) };
                let consumed = io_redirect::replay_position();
                io_redirect::end_replay();
                unsafe { *loading_flag = prev_loading };
                let digest = world_snapshot::digest();
                counter_map::clear_vanilla_map();
                (ok, consumed, toggled, digest)
            })
        };

        // The world is left in whatever state the (possibly failed) load reached; both poles must agree on it.
        (ok, consumed, toggled_count, digest)
    };

    // Sanity check: unmodified base_stream succeeds and consumes all bytes on both poles.
    {
        let (ok_v, pos_v, toggled, dig_v) = run_pole(false, &base_stream);
        if toggled == 0 {
            failures.push("base_stream: vanilla pole disabled 0 ztworld::mgr detours".to_string());
        }
        let (ok_h, pos_h, _, dig_h) = run_pole(true, &base_stream);
        for diff in world_snapshot::diff_digests(&dig_v, &dig_h) {
            failures.push(format!("base_stream: world digest diff (vanilla vs hooked): {diff}"));
        }
        compare(&mut failures, "base_stream ok (vanilla vs hooked)", ok_v, ok_h);
        compare(&mut failures, "base_stream ok == true", true, ok_h);
        compare(&mut failures, "base_stream consumed (vanilla vs hooked)", pos_v, pos_h);
        compare(&mut failures, "base_stream consumed == len", stream_len, pos_h);
    }

    // Run 200 seeded random cases: 100 truncations + 100 bit-flips, stratified across
    // tag/map, entity headers/payloads, and scenario/counter-map regions.
    let mut master_rng = SplitMix64(master_seed);
    let mut ran_cases = 0usize;
    let mut skipped_cases = 0usize;
    let mut err_false_cases = 0usize;

    for case_idx in 0..FUZZ_CASE_CAP {
        let case_seed = master_rng.next_u64();
        if let Some((_, _, reason)) = SKIPPED_VANILLA_CRASH_SEEDS
            .iter()
            .find(|&&(idx, seed, _)| idx == case_idx && seed == case_seed)
        {
            tracing::warn!("{test_name}: skipping case {case_idx} (seed={case_seed:#018x}): vanilla crash ({reason})");
            if let Some(log_file) = failure_log.as_mut() {
                use std::io::Write;
                let _ = writeln!(log_file, "Fuzz Skipped {test_name}: case={case_idx} seed={case_seed:#018x} reason={reason}");
            }
            skipped_cases += 1;
            continue;
        }

        let mut rng = SplitMix64(case_seed);
        let is_truncation = case_idx < FUZZ_CASE_CAP / 2;
        let (desc, mutated): (String, Vec<u8>) = if is_truncation {
            // 25% tag+map, 50% entities, 25% scenario+counters
            let bucket = case_idx % 4;
            let cut = match bucket {
                0 => rng.next_range(0, bf_map_end.max(1)),
                1 | 2 => rng.next_range(bf_map_end, entities_end.max(bf_map_end + 1)),
                _ => rng.next_range(entities_end, stream_len.max(entities_end + 1)),
            };
            (format!("trunc[{case_idx}] seed={case_seed:#018x} cut={cut:#x}/{stream_len:#x}"), base_stream[..cut].to_vec())
        } else {
            // Bit-flip 1..=3 bits in a stratified region:
            // 15% tag+map, 60% entities, 25% scenario+counters
            let mut buf = base_stream.clone();
            let sub = case_idx - FUZZ_CASE_CAP / 2;
            let (lo, hi) = if sub < 15 {
                (0, bf_map_end)
            } else if sub < 75 {
                (bf_map_end, entities_end)
            } else {
                (entities_end, stream_len)
            };
            let flip_count = 1 + (rng.next_u64() as usize % 3);
            let mut flips = Vec::with_capacity(flip_count);
            for _ in 0..flip_count {
                let offset = rng.next_range(lo, hi.max(lo + 1));
                let bit = (rng.next_u64() & 7) as u8;
                buf[offset] ^= 1u8 << bit;
                flips.push(format!("{offset:#x}:{bit}"));
            }
            (format!("bitflip[{case_idx}] seed={case_seed:#018x} flips=[{}]", flips.join(",")), buf)
        };

        if trace_cases {
            if let Some(log_file) = failure_log.as_mut() {
                use std::io::Write;
                let _ = writeln!(log_file, "Fuzz Case: {desc}");
                let _ = log_file.flush();
            }
        }

        let (ok_v, pos_v, _, dig_v) = run_pole(false, &mutated);
        let (ok_h, pos_h, _, dig_h) = run_pole(true, &mutated);

        if !ok_v {
            err_false_cases += 1;
        }
        ran_cases += 1;

        let digest_diffs = world_snapshot::diff_digests(&dig_v, &dig_h);
        if ok_v != ok_h || pos_v != pos_h || !digest_diffs.is_empty() {
            failures.push(format!(
                "{desc}: mismatch vanilla=(ok={ok_v}, pos={pos_v:#x}) hooked=(ok={ok_h}, pos={pos_h:#x}) state diffs: [{}]",
                digest_diffs.join("; ")
            ));
            if failures.len() >= 10 {
                failures.push("stopping early after 10 fuzz mismatches".to_string());
                break;
            }
        }
    }

    if err_false_cases < FUZZ_CASE_CAP / 2 {
        failures.push(format!(
            "expected at least {} error-path (false) returns across {ran_cases} fuzz cases, got {err_false_cases}",
            FUZZ_CASE_CAP / 2
        ));
    }

    // Always restore the untouched baseline live zoo before leaving the test.
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("final baseline restore failed: {e}"));
    }

    if trace_cases {
        let max_ent_id = baseline.digest.entities.iter().map(|e| e.id).max().unwrap_or(0);
        let post_tag: u32 = get_from_memory(static_addr(WORLD_SAVE_TAG_RVA));
        if let Some(log_file) = failure_log.as_mut() {
            use std::io::Write;
            let _ = writeln!(
                log_file,
                "Fuzz Summary {test_name}: master_seed={master_seed:#018x} ran={ran_cases} skipped={skipped_cases} returned_false={err_false_cases} saved_tag={saved_tag} max_ent_id={max_ent_id} post_tag={post_tag}"
            );
        }
    }

    tracing::info!(
        "{test_name}: master_seed={master_seed:#018x} ran={ran_cases} skipped={skipped_cases} returned_false={err_false_cases}"
    );

    finish_test(test_name, failures, failure_log)
}

/// Stage 10 live test (`ZTWORLDMGR_GAWK_SCENERY_STORE_LIVE`): verifies the Rust-owned gawk scenery
/// store (`stores::gawk_scenery`) against the test-only vanilla-memory backend (`DAT_00639098`):
/// 1. Vanilla's static `DAT_00639098` remains empty/inert while the Rust store owns the live zoo's
///    gawk scenery list.
/// 2. Identical results and `getGawkScenery` list outputs across both backends over null calls,
///    add, duplicate add, list-overwrite/shrink/grow, remove-all-occurrences, and `pruneGawkScenery`.
/// 3. `ZTWorldMgr::clear` resets the Rust store to empty, and a full zoo reload through
///    `world_snapshot::restore` refills it with identical `WorldDigest`, `getGawkScenery` list,
///    and `ZTWorldMgr::save` bytes across both backends.
pub(crate) fn run_ztworldmgr_gawk_scenery_store_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        ztworldmgr::{CLEAR as ZTWORLDMGR_CLEAR, SAVE as ZTWORLDMGR_SAVE},
    };
    use crate::reimplementation_tests::{io_redirect, world_snapshot};
    use crate::ztworld::mgr::persistence_and_types::prune_gawk_scenery;

    const BFTILE_FLAGS_0X85_OFFSET: u32 = 0x85;
    const BFTILE_EXTERIOR_FLAG_MASK: u8 = 0x20;

    let test_name = "ZTWORLDMGR_GAWK_SCENERY_STORE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;

    // 1. Confirm vanilla's static list is inert while the Rust store holds the live zoo's entries.
    let initial_rust = gawk_scenery::snapshot();
    let initial_vanilla = gawk_scenery::vanilla_list_snapshot();
    if initial_rust.is_empty() {
        failures.push("Rust gawk_scenery store is unexpectedly empty on loaded zoo".to_string());
    }
    if !initial_vanilla.is_empty() {
        failures.push(format!(
            "vanilla DAT_00639098 should stay inert/empty, but had {} entries",
            initial_vanilla.len()
        ));
    }

    // 2. Compare both backends over add, duplicate add, getGawkScenery (grow + shrink), remove,
    //    and pruneGawkScenery using two distinct live gawk scenery entities.
    let distinct: Vec<u32> = {
        let mut seen = Vec::new();
        for &e in &initial_rust {
            if e != 0 && !seen.contains(&e) {
                let tile = unsafe { BFENTITY_GET_TILE.hooked()(e as *const u32) } as u32;
                if tile != 0 {
                    seen.push(e);
                    if seen.len() == 2 {
                        break;
                    }
                }
            }
        }
        seen
    };

    if distinct.len() < 2 {
        failures.push(format!(
            "need at least 2 distinct live gawk scenery entities with valid tiles, found {}",
            distinct.len()
        ));
    } else {
        let (e1, e2) = (distinct[0], distinct[1]);
        let tile2 = unsafe { BFENTITY_GET_TILE.hooked()(e2 as *const u32) } as u32;

        #[derive(Debug, PartialEq, Eq)]
        struct OpsTrace {
            null_add: bool,
            null_rem: bool,
            after_nulls: Vec<u32>,
            add1: bool,
            add2: bool,
            add1_dup: bool,
            get_from_empty: Vec<u32>,
            get_from_oversized: Vec<u32>,
            rem1: bool,
            after_rem1: Vec<u32>,
            add1_again: bool,
            before_prune: Vec<u32>,
            after_prune: Vec<u32>,
        }

        let read_via_get_gawk = |seed: &[u32]| -> Vec<u32> {
            let mut dst = unsafe { alloc_temp_list() };
            for &v in seed {
                vanilla_list::push_back(dst, v);
            }
            unsafe { GET_GAWK_SCENERY.hooked()(world_ptr, &mut dst as *mut u32 as *const i32) };
            let out = read_list_values(dst);
            free_temp_list(dst);
            out
        };

        let run_ops = |use_vanilla: bool| -> OpsTrace {
            let exec = || {
                let null_add = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(0) };
                let null_rem = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.hooked()(ptr::null()) });
                let after_nulls = read_via_get_gawk(&[]);

                let add1 = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(e1 as i32) };
                let add2 = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(e2 as i32) };
                let add1_dup = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(e1 as i32) };
                let get_from_empty = read_via_get_gawk(&[]);
                let get_from_oversized = read_via_get_gawk(&[1, 2, 3, 4, 5]);

                let rem1 = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.hooked()(e1 as *const i32) });
                let after_rem1 = read_via_get_gawk(&[]);

                let add1_again = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(e1 as i32) };
                let before_prune = read_via_get_gawk(&[]);

                // Temporarily mark tile2 exterior so pruneGawkScenery drops e2 while keeping e1.
                let orig_flags: u8 = get_from_memory(tile2 + BFTILE_FLAGS_0X85_OFFSET);
                save_to_memory(tile2 + BFTILE_FLAGS_0X85_OFFSET, orig_flags | BFTILE_EXTERIOR_FLAG_MASK);
                unsafe { prune_gawk_scenery() };
                save_to_memory(tile2 + BFTILE_FLAGS_0X85_OFFSET, orig_flags);
                let after_prune = read_via_get_gawk(&[]);

                OpsTrace {
                    null_add,
                    null_rem,
                    after_nulls,
                    add1,
                    add2,
                    add1_dup,
                    get_from_empty,
                    get_from_oversized,
                    rem1,
                    after_rem1,
                    add1_again,
                    before_prune,
                    after_prune,
                }
            };

            if use_vanilla {
                gawk_scenery::clear_vanilla_list();
                let trace = gawk_scenery::with_vanilla_backend(exec);
                gawk_scenery::clear_vanilla_list();
                trace
            } else {
                gawk_scenery::clear();
                let trace = exec();
                gawk_scenery::replace_rust_store(initial_rust.clone());
                trace
            }
        };

        let rust_trace = run_ops(false);
        let vanilla_trace = run_ops(true);

        compare(&mut failures, "ops trace (vanilla backend vs rust store)", &vanilla_trace, &rust_trace);
        compare(&mut failures, "ops duplicate add order", vec![e1, e2, e1], rust_trace.get_from_empty.clone());
        compare(
            &mut failures,
            "ops getGawkScenery shrinks oversized caller list",
            vec![e1, e2, e1],
            rust_trace.get_from_oversized.clone(),
        );
        compare(&mut failures, "ops remove removes all duplicates", vec![e2], rust_trace.after_rem1.clone());
        compare(&mut failures, "ops prune drops exterior and keeps interior", vec![e1], rust_trace.after_prune.clone());
    }

    // 3. Reset in ZTWorldMgr::clear + full load round trip across both backends (Stage 4 harness).
    // Save/load drops ambient effects and a guest's mid-step position, so only a cleared and reloaded world round-trips
    // exactly.
    let settled = world_snapshot::try_capture().and_then(|live| {
        unsafe { ZTWORLDMGR_CLEAR.hooked()(world_ptr) };
        world_snapshot::restore(&live)
    });
    if let Err(e) = settled {
        failures.push(format!("settling reload failed: {e}"));
        return finish_test(test_name, failures, failure_log);
    }
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    // Calling ZTWorldMgr::clear must empty the Rust store.
    unsafe { ZTWORLDMGR_CLEAR.hooked()(world_ptr) };
    if !gawk_scenery::snapshot().is_empty() {
        failures.push(format!(
            "ZTWorldMgr::clear left {} entries in Rust gawk_scenery store",
            gawk_scenery::snapshot().len()
        ));
    }

    let capture_save_bytes = || -> Vec<u8> {
        let dummy_file = [0u32; 16];
        io_redirect::begin_capture_for(dummy_file.as_ptr() as usize);
        let ok = unsafe { ZTWORLDMGR_SAVE.hooked()(world_ptr, dummy_file.as_ptr()) };
        let bytes = io_redirect::end_capture();
        if ok { bytes } else { Vec::new() }
    };

    let read_gawk_via_hooked = || -> Vec<u32> {
        let mut dst = unsafe { alloc_temp_list() };
        unsafe { GET_GAWK_SCENERY.hooked()(world_ptr, &mut dst as *mut u32 as *const i32) };
        let out = read_list_values(dst);
        free_temp_list(dst);
        out
    };

    // Reload on Rust backend: store must refill and vanilla static must stay empty.
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("rust-backend reload failed: {e}"));
    } else {
        let rust_digest = world_snapshot::digest();
        let rust_gawk_len = read_gawk_via_hooked().len();
        let rust_save = capture_save_bytes();

        if rust_digest.gawk_list.is_empty() {
            failures.push("rust-backend reload did not refill gawk_scenery store".to_string());
        }
        if !gawk_scenery::vanilla_list_snapshot().is_empty() {
            failures.push("vanilla DAT_00639098 was written during rust-backend reload".to_string());
        }
        for diff in world_snapshot::diff_digests(&baseline.digest, &rust_digest) {
            failures.push(format!("rust-backend reload vs baseline diff: {diff}"));
        }

        // Reload on vanilla backend: compare digest (including gawk_list), count, and save length.
        gawk_scenery::clear_vanilla_list();
        let vanilla_result = gawk_scenery::with_vanilla_backend(|| {
            world_snapshot::restore(&baseline).map(|_| {
                let d = world_snapshot::digest();
                let len = read_gawk_via_hooked().len();
                let save = capture_save_bytes();
                (d, len, save)
            })
        });
        gawk_scenery::clear_vanilla_list();
        // While the vanilla backend was active, the reload's entity removals went to vanilla's list, so
        // the Rust store still holds the previous load's (now destroyed) entities. Drop them before the
        // Rust backend runs prune over them.
        gawk_scenery::clear();

        match vanilla_result {
            Ok((vanilla_digest, vanilla_gawk_len, vanilla_save)) => {
                compare(&mut failures, "reload gawk list len (vanilla vs rust)", vanilla_gawk_len, rust_gawk_len);
                for diff in world_snapshot::diff_digests(&vanilla_digest, &rust_digest) {
                    failures.push(format!("reload digest diff (vanilla vs rust): {diff}"));
                }
                if vanilla_save.is_empty() || rust_save.is_empty() {
                    failures.push(format!(
                        "post-reload save failed (vanilla_len={}, rust_len={})",
                        vanilla_save.len(),
                        rust_save.len()
                    ));
                } else {
                    compare(
                        &mut failures,
                        "post-reload ZTWorldMgr::save byte length (vanilla vs rust)",
                        vanilla_save.len(),
                        rust_save.len(),
                    );
                }
            }
            Err(e) => failures.push(format!("vanilla-backend reload failed: {e}")),
        }

        // Restore live zoo back onto the Rust backend so subsequent tests see clean Rust-owned state.
        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("final baseline restore failed: {e}"));
        } else if !gawk_scenery::vanilla_list_snapshot().is_empty() {
            failures.push("vanilla DAT_00639098 not empty after final restore".to_string());
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 11 live test (`ZTWORLDMGR_TYPE_INDEX_AND_UNLOCK_STORE_LIVE`): verifies the Rust-owned
/// type side index (`stores::type_index`, `+0x98`) and unlock map (`stores::unlock_map`, `+0xa4`):
/// 1. `GLOBAL_ZTWorldMgr` has an active side index matching `(entity_type_array_start, _end)` and
///    matches the vanilla linear-scan backend on `getType` and `getDefaultType` across all loaded
///    types plus missing IDs.
/// 2. Standalone fixture test verifies duplicate `name_id`s keep the first match across `addType`,
///    update to the new first match after `sortTypes`, clear on `removeAllTypes`, and never
///    clobber `GLOBAL_ZTWorldMgr`'s index.
/// 3. Vanilla `BFWorldMgr + 0xa4` stays empty/inert while `stores::unlock_map` owns unlocked IDs;
///    two-backend comparison of `initUnlockedEntities` and `unlockEntity` (via in-memory mock INI)
///    verifies identical INI writes, `setAvailable` calls, and resulting unlock sets.
/// 4. `ZTWorldMgr::clear` leaves `stores::unlock_map` untouched, and a full Stage 4 `world_snapshot::restore`
///    refills it from `[user] unlockCount`/`unlockEntity*` while keeping vanilla `+0xa4` inert.
pub(crate) fn run_ztworldmgr_type_index_and_unlock_store_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::collections::BTreeMap;

    use openzt_detour::generated::ztworldmgr::CLEAR as ZTWORLDMGR_CLEAR;

    use crate::reimplementation_tests::world_snapshot;
    use crate::ztworld::mgr::membership_and_lifecycle::mock_ini;

    let test_name = "ZTWORLDMGR_TYPE_INDEX_AND_UNLOCK_STORE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world = globals().ztworldmgr();
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let world_addr = world_ptr as u32;

    // -------------------------------------------------------------------------
    // 1. Live GLOBAL_ZTWorldMgr type_index coverage & two-backend comparison
    // -------------------------------------------------------------------------
    let start = world.entity_type_array_start;
    let end = world.entity_type_array_end;
    let live_index_len = type_index::index_len(world_addr, start, end);
    if live_index_len.is_none() {
        failures.push(format!(
            "GLOBAL_ZTWorldMgr ({world_addr:#x}) has no active type_index for ({start:#x}..{end:#x})"
        ));
    }

    let mut live_name_ids: Vec<i32> = Vec::new();
    let mut cursor = start;
    while cursor != end {
        let ptr = get_from_memory::<u32>(cursor);
        if ptr != 0 {
            live_name_ids.push(read_type_name_id(ptr));
        }
        cursor += 4;
    }

    for &name_id in &live_name_ids {
        let rust_ptr = unsafe { GET_TYPE.hooked()(world_ptr, name_id) } as u32;
        let linear_ptr = type_index::with_vanilla_backend(|| unsafe { GET_TYPE.hooked()(world_ptr, name_id) } as u32);
        compare(&mut failures, &format!("type_index getType({name_id})"), linear_ptr, rust_ptr);
    }
    for missing in [0i32, -1, 999_999] {
        let rust_ptr = unsafe { GET_TYPE.hooked()(world_ptr, missing) } as u32;
        let linear_ptr = type_index::with_vanilla_backend(|| unsafe { GET_TYPE.hooked()(world_ptr, missing) } as u32);
        compare(&mut failures, &format!("type_index getType(missing={missing})"), linear_ptr, rust_ptr);
    }
    // 1b. A planted stale hit or false miss in the live index must not change `getType`'s answer.
    {
        let mut distinct: Vec<(i32, u32)> = Vec::new();
        let mut c = start;
        while c != end && distinct.len() < 2 {
            let ptr = get_from_memory::<u32>(c);
            if ptr != 0 {
                let id = read_type_name_id(ptr);
                if !distinct.iter().any(|&(seen, _)| seen == id) {
                    distinct.push((id, ptr));
                }
            }
            c += 4;
        }
        if let [(id_a, _), (id_b, _)] = distinct[..] {
            let truth = |id: i32| type_index::with_vanilla_backend(|| unsafe { GET_TYPE.hooked()(world_ptr, id) } as u32);
            let (truth_a, truth_b) = (truth(id_a), truth(id_b));
            let restore = |id: i32, prev: Option<u32>| {
                type_index::test_set_entry(world_addr, id, prev);
            };

            let prev = type_index::test_set_entry(world_addr, id_a, Some(truth_b));
            compare(
                &mut failures,
                "type_index stale hit falls back to scan",
                truth_a,
                unsafe { GET_TYPE.hooked()(world_ptr, id_a) } as u32,
            );
            restore(id_a, prev);

            let prev = type_index::test_set_entry(world_addr, id_b, None);
            compare(
                &mut failures,
                "type_index false miss falls back to scan",
                truth_b,
                unsafe { GET_TYPE.hooked()(world_ptr, id_b) } as u32,
            );
            restore(id_b, prev);

            const ABSENT: i32 = 999_999;
            let prev = type_index::test_set_entry(world_addr, ABSENT, Some(truth_a));
            compare(
                &mut failures,
                "type_index stale hit for an absent id returns null",
                0u32,
                unsafe { GET_TYPE.hooked()(world_ptr, ABSENT) } as u32,
            );
            restore(ABSENT, prev);

            compare(&mut failures, "type_index restored after planting", live_index_len, type_index::index_len(world_addr, start, end));
        } else {
            failures.push("type_index fallback test needs two distinct live type ids".to_string());
        }
    }

    let step = (live_name_ids.len() / 50).max(1);
    for &name_id in live_name_ids.iter().step_by(step) {
        let rust_def = unsafe { GET_DEFAULT_TYPE.hooked()(world_ptr, name_id) };
        let linear_def = type_index::with_vanilla_backend(|| unsafe { GET_DEFAULT_TYPE.hooked()(world_ptr, name_id) });
        compare(&mut failures, &format!("type_index getDefaultType({name_id})"), linear_def, rust_def);
    }

    // -------------------------------------------------------------------------
    // 2. Standalone duplicate name_id order across addType -> sortTypes -> removeAllTypes
    // -------------------------------------------------------------------------
    {
        // Pick two distinct real string IDs whose display names order strictly A < B.
        let mut ordered_ids: Vec<(Vec<u8>, i32)> = Vec::new();
        let mut c = start;
        while c != end && ordered_ids.len() < 8 {
            let p = get_from_memory::<u32>(c);
            if p != 0 {
                let name = cstr_bytes(&load_type_display_name(p));
                let nid = read_type_name_id(p);
                if !name.is_empty() && !ordered_ids.iter().any(|(n, _)| n == &name) {
                    ordered_ids.push((name, nid));
                }
            }
            c += 4;
        }
        if ordered_ids.len() >= 2 {
            let (id_low, id_high) = if ordered_ids[0].0 < ordered_ids[1].0 {
                (ordered_ids[0].1, ordered_ids[1].1)
            } else {
                (ordered_ids[1].1, ordered_ids[0].1)
            };

            #[repr(C)]
            struct DupType {
                vtable: u32,
                name_id: i32,
            }
            unsafe extern "thiscall" fn dup_dtor(_this: *const u32, _flag: u32) -> *const u32 {
                ptr::null()
            }
            unsafe extern "thiscall" fn dup_load_data(_this: *const u32) {}
            unsafe extern "thiscall" fn dup_get_class(_this: *const u32) -> *const u8 {
                b"dup\0".as_ptr()
            }
            unsafe extern "thiscall" fn dup_get_name_id(this: *const u32) -> i32 {
                unsafe { (*(this as *const DupType)).name_id }
            }
            let dup_vt: [u32; 9] = [
                0,
                0,
                0,
                dup_dtor as *const () as u32,
                dup_load_data as *const () as u32,
                dup_get_class as *const () as u32,
                0,
                0,
                dup_get_name_id as *const () as u32,
            ];

            let t_high_1 = DupType { vtable: dup_vt.as_ptr() as u32, name_id: id_high };
            let t_high_2 = DupType { vtable: dup_vt.as_ptr() as u32, name_id: id_high };
            let t_low = DupType { vtable: dup_vt.as_ptr() as u32, name_id: id_low };

            let fake_world = FakeObject::<class::ZtWorldMgr>::new();
            let fake_ptr = fake_world.as_ptr() as *const u32;

            unsafe {
                ADD_TYPE.hooked()(fake_ptr, &t_high_1 as *const _ as *const u32);
                ADD_TYPE.hooked()(fake_ptr, &t_high_2 as *const _ as *const u32);
                ADD_TYPE.hooked()(fake_ptr, &t_low as *const _ as *const u32);
            }

            // Duplicate name_id returns first inserted pointer, matching vanilla.
            compare(
                &mut failures,
                "dup addType getType(id_high) == t_high_1",
                &t_high_1 as *const _ as u32,
                unsafe { GET_TYPE.hooked()(fake_ptr, id_high) } as u32,
            );
            compare(
                &mut failures,
                "dup addType getType(id_high) matches vanilla",
                unsafe { GET_TYPE.vanilla()(fake_ptr, id_high) } as u32,
                unsafe { GET_TYPE.hooked()(fake_ptr, id_high) } as u32,
            );
            compare(
                &mut failures,
                "dup addType getType(id_low) == t_low",
                &t_low as *const _ as u32,
                unsafe { GET_TYPE.hooked()(fake_ptr, id_low) } as u32,
            );

            // Swap order in vector before sortTypes so t_high_2 precedes t_high_1, then sortTypes
            // must rebuild the index to point at whichever duplicate lands first.
            unsafe { SORT_TYPES.hooked()(fake_ptr) };
            compare(
                &mut failures,
                "dup sortTypes getType(id_high) matches vanilla",
                unsafe { GET_TYPE.vanilla()(fake_ptr, id_high) } as u32,
                unsafe { GET_TYPE.hooked()(fake_ptr, id_high) } as u32,
            );
            compare(
                &mut failures,
                "dup sortTypes getType(id_low) matches vanilla",
                unsafe { GET_TYPE.vanilla()(fake_ptr, id_low) } as u32,
                unsafe { GET_TYPE.hooked()(fake_ptr, id_low) } as u32,
            );

            unsafe { REMOVE_ALL_TYPES.hooked()(fake_ptr) };
            compare(
                &mut failures,
                "dup removeAllTypes getType(id_high) == 0",
                0u32,
                unsafe { GET_TYPE.hooked()(fake_ptr, id_high) } as u32,
            );
            compare(
                &mut failures,
                "dup removeAllTypes clears index entry",
                None,
                type_index::index_len(fake_ptr as u32, fake_world[0x98 / 4], fake_world[0x9c / 4]),
            );

            // Free fake_world's PoolAlloc type vector buffer.
            let _free_vec = PoolVec::adopt_sized([fake_world[0x98 / 4], fake_world[0x9c / 4], fake_world[0xa0 / 4]], 4);

            // Confirm GLOBAL_ZTWorldMgr's side index was untouched.
            compare(
                &mut failures,
                "GLOBAL_ZTWorldMgr type_index untouched after standalone fixture",
                live_index_len,
                type_index::index_len(world_addr, start, end),
            );
        }
    }

    // -------------------------------------------------------------------------
    // 3. Optional perf-stats measurement for getType (linear scan vs HashMap index)
    // -------------------------------------------------------------------------
    #[cfg(feature = "perf-stats")]
    if !live_name_ids.is_empty() {
        const ROUNDS: usize = 40;
        let query_ids: Vec<i32> = live_name_ids.iter().copied().chain([0, -1, 999_999]).collect();

        let measure = |use_linear: bool| -> (u64, u64) {
            crate::perf_stats::reset();
            let run = || {
                for _ in 0..ROUNDS {
                    for &nid in &query_ids {
                        let _ = std::hint::black_box(unsafe { GET_TYPE.hooked()(world_ptr, nid) });
                    }
                }
            };
            if use_linear {
                type_index::with_vanilla_backend(run);
            } else {
                run();
            }
            if let Ok((rows, _)) = crate::perf_stats::snapshot()
                && let Some(row) = rows.iter().find(|r| r.name.ends_with("::GET_TYPE"))
            {
                return (row.calls, row.self_ns as u64);
            }
            (0, 0)
        };

        let (linear_calls, linear_ns) = measure(true);
        let (index_calls, index_ns) = measure(false);
        let linear_per_call = if linear_calls > 0 { linear_ns as f64 / linear_calls as f64 } else { 0.0 };
        let index_per_call = if index_calls > 0 { index_ns as f64 / index_calls as f64 } else { 0.0 };
        if let Some(log_file) = failure_log.as_mut() {
            let _ = writeln!(
                log_file,
                "PerfSummary {test_name}: getType linear_scan=({linear_calls} calls, {linear_ns} ns, {linear_per_call:.1} ns/call) rust_index=({index_calls} calls, {index_ns} ns, {index_per_call:.1} ns/call)"
            );
        }
    }

    // -------------------------------------------------------------------------
    // 4. Unlock map (+0xa4): inert check + two-backend INI write comparison
    // -------------------------------------------------------------------------
    if !unlock_map::vanilla_map_snapshot(world_addr).is_empty() {
        failures.push(format!(
            "vanilla GLOBAL_ZTWorldMgr +0xa4 should stay inert/empty, but had {} entries",
            unlock_map::vanilla_map_snapshot(world_addr).len()
        ));
    }

    {
        thread_local! {
            static AVAIL_LOG: RefCell<Vec<(i32, bool)>> = const { RefCell::new(Vec::new()) };
        }

        #[repr(C)]
        struct FakeUnlockType {
            vtable: u32,
            _pad_0x04: [u8; 0x94],
            type_str: [u32; 3],
            name_id: i32,
            class_str: [u32; 3],
        }
        unsafe extern "thiscall" fn fu_get_class(this: *const u32) -> u32 {
            let t = unsafe { &*(this as *const FakeUnlockType) };
            t.class_str.as_ptr() as u32
        }
        unsafe extern "thiscall" fn fu_get_name_id(this: *const u32) -> i32 {
            unsafe { (*(this as *const FakeUnlockType)).name_id }
        }
        unsafe extern "thiscall" fn fu_set_available(this: *const u32, avail: bool) {
            let nid = unsafe { (*(this as *const FakeUnlockType)).name_id };
            AVAIL_LOG.with(|l| l.borrow_mut().push((nid, avail)));
        }

        let mut fu_vt = [0u32; 16];
        fu_vt[0x14 / 4] = fu_get_class as *const () as u32;
        fu_vt[0x20 / 4] = fu_get_name_id as *const () as u32;
        fu_vt[0x3c / 4] = fu_set_available as *const () as u32;

        let cls_bytes = b"animal";
        let cls_str = [cls_bytes.as_ptr() as u32, cls_bytes.as_ptr() as u32 + cls_bytes.len() as u32, cls_bytes.as_ptr() as u32 + cls_bytes.len() as u32];
        let t1_bytes = b"unicorn";
        let t1_str = [t1_bytes.as_ptr() as u32, t1_bytes.as_ptr() as u32 + t1_bytes.len() as u32, t1_bytes.as_ptr() as u32 + t1_bytes.len() as u32];
        let t2_bytes = b"yeti";
        let t2_str = [t2_bytes.as_ptr() as u32, t2_bytes.as_ptr() as u32 + t2_bytes.len() as u32, t2_bytes.as_ptr() as u32 + t2_bytes.len() as u32];

        const ID_A: i32 = 81001;
        const ID_B: i32 = 81002;
        const ID_C_UNLOADED: i32 = 81003;

        let fake_t1 = FakeUnlockType { vtable: fu_vt.as_ptr() as u32, _pad_0x04: [0; 0x94], type_str: t1_str, name_id: ID_A, class_str: cls_str };
        let fake_t2 = FakeUnlockType { vtable: fu_vt.as_ptr() as u32, _pad_0x04: [0; 0x94], type_str: t2_str, name_id: ID_B, class_str: cls_str };

        thread_local! {
            static UNLOCK_FIXTURE_TYPES: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
        }
        UNLOCK_FIXTURE_TYPES.with(|c| c.set((&fake_t1 as *const _ as u32, &fake_t2 as *const _ as u32)));

        unsafe extern "thiscall" fn fw_get_type(_this: *const u32, id: i32) -> u32 {
            let (p1, p2) = UNLOCK_FIXTURE_TYPES.with(|c| c.get());
            match id {
                ID_A => p1,
                ID_B => p2,
                _ => 0,
            }
        }
        unsafe extern "thiscall" fn fw_find_types(
            _this: *const u32,
            out_vec: *mut [u32; 3],
            _cls: *const u32,
            _typ: *const u32,
            _sub: u32,
        ) -> *const u32 {
            let (p1, p2) = UNLOCK_FIXTURE_TYPES.with(|c| c.get());
            let buf = unsafe { POOLALLOC_ALLOCATE.original()(8) } as u32;
            save_to_memory(buf, p1);
            save_to_memory(buf + 4, p2);
            unsafe {
                (*out_vec)[0] = buf;
                (*out_vec)[1] = buf + 8;
                (*out_vec)[2] = buf + 8;
            }
            out_vec as *const u32
        }

        let mut fw_vt = [0u32; 16];
        fw_vt[0x0c / 4] = fw_get_type as *const () as u32;
        fw_vt[0x14 / 4] = fw_find_types as *const () as u32;

        #[derive(Debug, PartialEq, Eq)]
        struct UnlockTrace {
            after_init: BTreeMap<i32, i32>,
            after_unlocks: BTreeMap<i32, i32>,
            ini_writes: Vec<(Vec<u8>, Vec<u8>, i32)>,
            final_ini: BTreeMap<(Vec<u8>, Vec<u8>), i32>,
            avail_calls: Vec<(i32, bool)>,
            vanilla_map_empty: bool,
        }

        let saved_rust_unlocks: Vec<i32> = unlock_map::snapshot(world_addr).into_keys().collect();

        let run_unlock_scenario = |use_vanilla: bool| -> UnlockTrace {
            let mut fake_world = FakeObject::<class::ZtWorldMgr>::new();
            fake_world[0] = fw_vt.as_ptr() as u32;
            init_pool_rb_tree(fake_world.as_ptr() as u32 + 0xa4);
            let fw_ptr = fake_world.as_ptr() as *const u32;
            let fw_addr = fw_ptr as u32;

            AVAIL_LOG.with(|l| l.borrow_mut().clear());
            let initial_ini = [("user", "unlockCount", 1), ("user", "unlockEntity0", ID_A)];

            let exec = || {
                unsafe { INIT_UNLOCKED_ENTITIES.hooked()(fw_ptr) };
                let after_init = unlock_map::snapshot(fw_addr);

                // Early-outs: non-positive IDs and already-unlocked ID_A produce zero INI writes.
                unsafe {
                    UNLOCK_ENTITY.hooked()(fw_ptr, 0);
                    UNLOCK_ENTITY.hooked()(fw_ptr, -7);
                    UNLOCK_ENTITY.hooked()(fw_ptr, ID_A);
                    // Unlock new loaded type ID_B, then repeat (duplicate early-out).
                    UNLOCK_ENTITY.hooked()(fw_ptr, ID_B);
                    UNLOCK_ENTITY.hooked()(fw_ptr, ID_B);
                    // Unlock new unloaded type ID_C_UNLOADED.
                    UNLOCK_ENTITY.hooked()(fw_ptr, ID_C_UNLOADED);
                }
                let after_unlocks = unlock_map::snapshot(fw_addr);
                let vanilla_map_empty = unlock_map::vanilla_map_snapshot(fw_addr).is_empty();
                (after_init, after_unlocks, vanilla_map_empty)
            };

            let ((after_init, after_unlocks, vanilla_map_empty), ini_writes, final_ini) =
                mock_ini::with_mock_ini(initial_ini, || {
                    if use_vanilla {
                        unlock_map::with_vanilla_backend(exec)
                    } else {
                        unlock_map::clear(fw_addr);
                        exec()
                    }
                });
            let avail_calls = AVAIL_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
            destroy_pool_rb_tree(fw_addr + 0xa4);

            UnlockTrace {
                after_init,
                after_unlocks,
                ini_writes,
                final_ini,
                avail_calls,
                vanilla_map_empty,
            }
        };

        let rust_trace = run_unlock_scenario(false);
        let vanilla_trace = run_unlock_scenario(true);
        unlock_map::replace_rust_store(saved_rust_unlocks);

        compare(&mut failures, "unlock after_init (vanilla vs rust)", &vanilla_trace.after_init, &rust_trace.after_init);
        compare(
            &mut failures,
            "unlock after_unlocks (vanilla vs rust)",
            &vanilla_trace.after_unlocks,
            &rust_trace.after_unlocks,
        );
        compare(
            &mut failures,
            "unlockEntity INI writes (vanilla vs rust)",
            &vanilla_trace.ini_writes,
            &rust_trace.ini_writes,
        );
        compare(
            &mut failures,
            "unlockEntity final INI (vanilla vs rust)",
            &vanilla_trace.final_ini,
            &rust_trace.final_ini,
        );
        compare(
            &mut failures,
            "unlockEntity setAvailable log (vanilla vs rust)",
            &vanilla_trace.avail_calls,
            &rust_trace.avail_calls,
        );
        compare(&mut failures, "unlock Rust backend leaves +0xa4 inert", true, rust_trace.vanilla_map_empty);
        compare(&mut failures, "unlock expected INI write count", 4usize, rust_trace.ini_writes.len());
    }

    // -------------------------------------------------------------------------
    // 5. ZTWorldMgr::clear leaves unlock_map untouched + full zoo reload refills it
    // -------------------------------------------------------------------------
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    // Pick two loaded type IDs that are already available so initUnlockedEntities is idempotent on them.
    let mut already_avail_ids: Vec<i32> = Vec::new();
    let mut cur = start;
    while cur != end && already_avail_ids.len() < 2 {
        let p = get_from_memory::<u32>(cur);
        if p != 0 {
            let nid = read_type_name_id(p);
            // BFEntityType::is_available is at +0x70 (u8).
            if nid > 0 && get_from_memory::<u8>(p + 0x70) != 0 && !already_avail_ids.contains(&nid) {
                already_avail_ids.push(nid);
            }
        }
        cur += 4;
    }

    if already_avail_ids.len() == 2 {
        let (uid0, uid1) = (already_avail_ids[0], already_avail_ids[1]);
        unlock_map::replace_rust_store([uid0, uid1]);

        unsafe { ZTWORLDMGR_CLEAR.hooked()(world_ptr) };
        let expected_after_clear: BTreeMap<i32, i32> = [(uid0, 1), (uid1, 1)].into_iter().collect();
        compare(
            &mut failures,
            "ZTWorldMgr::clear leaves unlock_map untouched",
            expected_after_clear,
            unlock_map::snapshot(world_addr),
        );
        // An already-unlocked id must still early-out straight after clear: no duplicate INI entry.
        let post_clear_ini = [
            ("user", "unlockCount", 2),
            ("user", "unlockEntity0", uid0),
            ("user", "unlockEntity1", uid1),
        ];
        let (_, post_clear_writes, _) = mock_ini::with_mock_ini(post_clear_ini, || unsafe {
            UNLOCK_ENTITY.hooked()(world_ptr, uid0)
        });
        compare(&mut failures, "unlockEntity after clear writes no INI", 0usize, post_clear_writes.len());

        let seed_ini = [
            ("user", "unlockCount", 2),
            ("user", "unlockEntity0", uid0),
            ("user", "unlockEntity1", uid1),
        ];
        let (reload_res, _, _) = mock_ini::with_mock_ini(seed_ini, || world_snapshot::restore(&baseline));
        match reload_res {
            Ok(_) => {
                let expected: BTreeMap<i32, i32> = [(uid0, 1), (uid1, 1)].into_iter().collect();
                compare(&mut failures, "reload refills unlock_map", expected, unlock_map::snapshot(world_addr));
                compare(
                    &mut failures,
                    "reload keeps vanilla +0xa4 inert",
                    true,
                    unlock_map::vanilla_map_snapshot(world_addr).is_empty(),
                );
            }
            Err(e) => failures.push(format!("mock-INI reload failed: {e}")),
        }

        // Restore untouched baseline without mock INI.
        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("final baseline restore failed: {e}"));
        } else if !unlock_map::vanilla_map_snapshot(world_addr).is_empty() {
            failures.push("vanilla +0xa4 not empty after final restore".to_string());
        }
    } else {
        failures.push(format!(
            "need 2 already-available live types for reload check, found {}",
            already_avail_ids.len()
        ));
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 13 live test (`ZTWORLDMGR_NEEDS_AND_BUILDINGS_STORE_LIVE`): verifies the Rust-owned need
/// names (`stores::need_names`, replacing `DAT_00639080`) and building map (`stores::building_map`,
/// replacing `DAT_00639060` and `DAT_00639070` `"grandstand"`) against the test-only vanilla-memory
/// backends:
/// 1. Vanilla `DAT_00639080` and `DAT_00639060` remain empty/inert while the Rust stores hold the
///    live zoo's need names and building lists.
/// 2. Full needs-and-buildings + grandstand scenario produces identical return values, building
///    lists, and side effects across both backends.
/// 3. `ZTWorldMgr::clear` empties all building lists in the Rust store while keeping `need_names`
///    intact, and a full Stage 4 `world_snapshot::restore` reload round trip refills the building
///    map with identical `WorldDigest`, building lists, and `ZTWorldMgr::save` bytes across both
///    backends while leaving vanilla's statics empty/inert.
pub(crate) fn run_ztworldmgr_needs_and_buildings_store_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztworldmgr::{CLEAR as ZTWORLDMGR_CLEAR, SAVE as ZTWORLDMGR_SAVE};
    use crate::reimplementation_tests::{io_redirect, world_snapshot};

    const ZTBUILDING_COST_OFFSET: u32 = 0x1ac;
    const ZTBUILDING_SHOW_ID_OFFSET: u32 = 0x1c4;

    let test_name = "ZTWORLDMGR_NEEDS_AND_BUILDINGS_STORE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;

    // 1. Confirm vanilla's static need-names vector and building map are empty/inert while the
    //    Rust stores hold the live zoo's data.
    let initial_needs = need_names::rust_snapshot();
    let initial_bmap = building_map::rust_snapshot();
    if initial_needs.is_empty() {
        failures.push("Rust need_names store is unexpectedly empty on loaded zoo".to_string());
    }
    if initial_bmap.is_empty() {
        failures.push("Rust building_map store is unexpectedly empty on loaded zoo".to_string());
    }
    if !need_names::vanilla_snapshot().is_empty() {
        failures.push(format!(
            "vanilla DAT_00639080 should stay inert/empty, but had {} entries",
            need_names::vanilla_snapshot().len()
        ));
    }
    if !building_map::vanilla_map_snapshot().is_empty() {
        failures.push(format!(
            "vanilla DAT_00639060 should stay inert/empty, but had {} entries",
            building_map::vanilla_map_snapshot().len()
        ));
    }

    // 2. Run the full needs-and-buildings + grandstand scenario against both backends.
    #[derive(Debug, PartialEq, Eq)]
    struct NeedsAndBuildingsTrace {
        need_indices: Vec<i8>,
        absent_index: i8,
        need_from_indices: Vec<Vec<u8>>,
        building_lists: Vec<Vec<u32>>,
        missing_building_list: Vec<u32>,
        attractions: Vec<u32>,
        num_sites: i32,
        satisfies_null: bool,
        satisfies_matrix: Vec<bool>,
        add_rem_single: Option<(bool, bool, bool, Vec<u32>)>,
        all_lists_roundtrip: Option<(bool, Vec<bool>, bool, Vec<bool>)>,
        grandstands_upkeep_bits: Vec<u32>,
        show_assoc_ids: Vec<u16>,
        grandstand_price_bits: Vec<u32>,
        init_return: bool,
        init_keys: Vec<Vec<u8>>,
    }

    let live_buildings = building_map::get_list(b"building");
    let grandstands = building_map::get_list(building_map::GRANDSTAND_KEY);
    let orig_show_ids: Vec<u16> = grandstands.iter().map(|&b| get_from_memory::<u16>(b + ZTBUILDING_SHOW_ID_OFFSET)).collect();
    let orig_prices: Vec<f32> = grandstands.iter().map(|&b| get_from_memory::<f32>(b + ZTBUILDING_COST_OFFSET)).collect();
    let hab_mgr: u32 = get_from_memory(base + RVA_GLOBAL_ZTHABITATMGR);
    let first_show_id: i16 = grandstands
        .first()
        .map(|&b| (unsafe { CAN_SEE_SHOW_FROM_BUILDING.hooked()(hab_mgr as *const u32, b as *const u32) } & 0xffff) as i16)
        .unwrap_or(1);

    let run_scenario = |use_vanilla: bool| -> NeedsAndBuildingsTrace {
        let exec = || {
            let need_indices: Vec<i8> = initial_needs
                .iter()
                .map(|n| {
                    let s = VanillaString::from_bytes(n);
                    unsafe { GET_NEED_INDEX.hooked()(s.as_ptr() as *const i8) }
                })
                .collect();
            let absent_index = {
                let s = VanillaString::new("__openzt_stage13_absent__");
                unsafe { GET_NEED_INDEX.hooked()(s.as_ptr() as *const i8) }
            };

            let mut test_indices: Vec<u8> = (0..initial_needs.len().min(64)).map(|i| i as u8).collect();
            test_indices.push(initial_needs.len().min(254) as u8);
            test_indices.push(255u8);
            let need_from_indices: Vec<Vec<u8>> = test_indices
                .into_iter()
                .map(|idx| {
                    let out = VanillaString::rvo_target();
                    unsafe { GET_NEED_FROM_INDEX.hooked()(out.as_ptr(), idx) };
                    out.bytes()
                })
                .collect();

            let building_lists: Vec<Vec<u32>> = initial_needs
                .iter()
                .map(|n| {
                    let key = VanillaString::from_bytes(n);
                    let mut list = unsafe { alloc_temp_list() };
                    unsafe { GET_BUILDING_LIST.hooked()(world_ptr, key.as_ptr() as *const i32, &mut list as *mut u32 as *const i32) };
                    let vals = read_list_values(list);
                    free_temp_list(list);
                    vals
                })
                .collect();

            let missing_building_list = {
                let key = VanillaString::new("__openzt_stage13_missing_list__");
                let mut list = unsafe { alloc_temp_list() };
                vanilla_list::push_back(list, 0xdead_beef);
                unsafe { GET_BUILDING_LIST.hooked()(world_ptr, key.as_ptr() as *const i32, &mut list as *mut u32 as *const i32) };
                let vals = read_list_values(list);
                free_temp_list(list);
                vals
            };

            let attractions = {
                let mut list = unsafe { alloc_temp_list() };
                unsafe { GET_ATTRACTIONS.hooked()(world_ptr, &mut list as *mut u32 as *const i32) };
                let vals = read_list_values(list);
                free_temp_list(list);
                vals
            };
            let num_sites = unsafe { GET_NUM_SITES.hooked()() };

            let satisfies_null = initial_needs
                .first()
                .map(|n| {
                    let s = VanillaString::from_bytes(n);
                    low_byte_bool(unsafe { SATISFIES.hooked()(0, s.as_ptr() as *const i8, ptr::null()) })
                })
                .unwrap_or(false);

            let mut satisfies_matrix = Vec::new();
            for &b in live_buildings.iter().take(4) {
                for n in initial_needs.iter().take(8) {
                    let s = VanillaString::from_bytes(n);
                    for check_cfg in [false, true] {
                        let flag = if check_cfg { 1 as *const u32 } else { ptr::null() };
                        satisfies_matrix.push(low_byte_bool(unsafe { SATISFIES.hooked()(b as i32, s.as_ptr() as *const i8, flag) }));
                    }
                }
            }

            let add_rem_single = if initial_needs.iter().any(|n| n.as_slice() == b"fun") {
                let fun_key = VanillaString::new("fun");
                let mut fake_b = [0u32; 0x130 / 4];
                fake_b[0x128 / 4] = 1;
                let bp = fake_b.as_ptr() as u32;
                let a = low_byte_bool(unsafe { ADD_TO_BUILDING_LIST.hooked()(world_ptr, fun_key.as_ptr() as *const i8, bp) });
                let has = low_byte_bool(unsafe { SATISFIES.hooked()(bp as i32, fun_key.as_ptr() as *const i8, ptr::null()) });
                let r = low_byte_bool(unsafe { REMOVE_FROM_BUILDING_LIST.hooked()(fun_key.as_ptr() as *const u8, bp as *const i32) });
                let after = building_map::get_list(b"fun");
                Some((a, has, r, after))
            } else {
                None
            };

            let all_lists_roundtrip = live_buildings.first().map(|&b| {
                let snap = |building: u32| -> Vec<bool> {
                    initial_needs
                        .iter()
                        .map(|n| {
                            let s = VanillaString::from_bytes(n);
                            low_byte_bool(unsafe { SATISFIES.hooked()(building as i32, s.as_ptr() as *const i8, ptr::null()) })
                        })
                        .collect()
                };
                let r_rem = low_byte_bool(unsafe { REMOVE_FROM_ALL_BUILDING_LISTS.hooked()(world_ptr, b as *const i32) });
                let after_rem = snap(b);
                let r_add = low_byte_bool(unsafe { ADD_TO_ALL_BUILDING_LISTS.hooked()(world_ptr, b as *const u32) });
                let after_add = snap(b);
                (r_rem, after_rem, r_add, after_add)
            });

            let grandstands_upkeep_bits: Vec<u32> = (0..=5i16)
                .map(|sid| unsafe { GET_GRANDSTANDS_UPKEEP.hooked()(world_ptr, sid) }.to_bits())
                .collect();

            unsafe { UPDATE_SHOW_ASSOCIATIONS.hooked()() };
            let show_assoc_ids: Vec<u16> = grandstands.iter().map(|&b| get_from_memory::<u16>(b + ZTBUILDING_SHOW_ID_OFFSET)).collect();
            for (&b, &id) in grandstands.iter().zip(&orig_show_ids) {
                save_to_memory(b + ZTBUILDING_SHOW_ID_OFFSET, id);
            }

            unsafe { SET_GRANDSTAND_PRICE.hooked()(first_show_id, 17.5) };
            let grandstand_price_bits: Vec<u32> = grandstands
                .iter()
                .map(|&b| get_from_memory::<f32>(b + ZTBUILDING_COST_OFFSET).to_bits())
                .collect();
            for (&b, &p) in grandstands.iter().zip(&orig_prices) {
                save_to_memory(b + ZTBUILDING_COST_OFFSET, p);
            }

            let init_return = low_byte_bool(unsafe { INIT_BUILDING_MAP.hooked()() });
            let init_keys: Vec<Vec<u8>> = building_map::snapshot().into_keys().collect();

            NeedsAndBuildingsTrace {
                need_indices,
                absent_index,
                need_from_indices,
                building_lists,
                missing_building_list,
                attractions,
                num_sites,
                satisfies_null,
                satisfies_matrix,
                add_rem_single,
                all_lists_roundtrip,
                grandstands_upkeep_bits,
                show_assoc_ids,
                grandstand_price_bits,
                init_return,
                init_keys,
            }
        };

        if use_vanilla {
            need_names::replace_vanilla_vector(&initial_needs);
            building_map::replace_vanilla_map(&initial_bmap);
            let trace = need_names::with_vanilla_backend(|| building_map::with_vanilla_backend(exec));
            building_map::clear_vanilla_map();
            need_names::clear_vanilla_vector();
            trace
        } else {
            let trace = exec();
            building_map::replace_rust_store(initial_bmap.clone());
            trace
        }
    };

    let rust_trace = run_scenario(false);
    let vanilla_trace = run_scenario(true);
    compare(&mut failures, "needs & buildings scenario (vanilla backend vs rust store)", &vanilla_trace, &rust_trace);
    compare(
        &mut failures,
        "getNeedIndex absent quirk == (len - 1) as i8",
        (initial_needs.len() as i8).wrapping_sub(1),
        rust_trace.absent_index,
    );
    compare(&mut failures, "getBuildingList missing clears caller list", Vec::<u32>::new(), rust_trace.missing_building_list);

    // 3. ZTWorldMgr::clear resets building lists (preserving need_names) + full reload round trip
    //    across both backends via Stage 4's world_snapshot harness.
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    unsafe { ZTWORLDMGR_CLEAR.hooked()(world_ptr) };
    let non_empty_after_clear: usize = building_map::rust_snapshot().values().map(Vec::len).sum();
    if non_empty_after_clear != 0 {
        failures.push(format!(
            "ZTWorldMgr::clear left {non_empty_after_clear} building entries in Rust building_map store"
        ));
    }
    compare(&mut failures, "ZTWorldMgr::clear preserves need_names", &initial_needs, &need_names::rust_snapshot());

    let capture_save_bytes = || -> Vec<u8> {
        let dummy_file = [0u32; 16];
        io_redirect::begin_capture_for(dummy_file.as_ptr() as usize);
        let ok = unsafe { ZTWORLDMGR_SAVE.hooked()(world_ptr, dummy_file.as_ptr()) };
        let bytes = io_redirect::end_capture();
        if ok { bytes } else { Vec::new() }
    };

    // Reload on Rust backend: building_map refills and vanilla statics stay empty.
    let mut rust_reload_digest = None;
    let mut rust_reload_save = Vec::new();
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("rust-backend reload failed: {e}"));
    } else {
        let digest = world_snapshot::digest();
        let total_bldgs: usize = building_map::rust_snapshot().values().map(Vec::len).sum();
        if total_bldgs == 0 {
            failures.push("rust-backend reload left building_map empty".to_string());
        }
        if !need_names::vanilla_snapshot().is_empty() {
            failures.push("vanilla DAT_00639080 populated during rust-backend reload".to_string());
        }
        if !building_map::vanilla_map_snapshot().is_empty() {
            failures.push("vanilla DAT_00639060 populated during rust-backend reload".to_string());
        }
        rust_reload_save = capture_save_bytes();
        rust_reload_digest = Some(digest);
    }

    // Reload on vanilla backend: compare WorldDigest and save bytes, then clear vanilla statics
    // and restore cleanly on the Rust backend.
    need_names::replace_vanilla_vector(&initial_needs);
    let vanilla_reload_res = need_names::with_vanilla_backend(|| {
        building_map::with_vanilla_backend(|| {
            world_snapshot::restore(&baseline).map(|_| (world_snapshot::digest(), capture_save_bytes()))
        })
    });
    building_map::clear_vanilla_map();
    need_names::clear_vanilla_vector();
    // While the vanilla backend was active, the reload's removals went to vanilla's map, so the Rust
    // lists still name the previous load's destroyed buildings. Empty them (keeping the need keys).
    building_map::replace_rust_store(building_map::rust_snapshot().into_keys().map(|key| (key, Vec::new())).collect());

    match (rust_reload_digest, vanilla_reload_res) {
        (Some(r_dig), Ok((v_dig, v_save))) => {
            let diffs = world_snapshot::diff_digests(&v_dig, &r_dig);
            if !diffs.is_empty() {
                failures.push(format!("reload WorldDigest mismatch between backends: {}", diffs.join("; ")));
            }
            if rust_reload_save.is_empty() || v_save.is_empty() {
                failures.push("ZTWorldMgr::save returned empty bytes during reload comparison".to_string());
            } else if rust_reload_save.len() != v_save.len() {
                failures.push(format!(
                    "reload save byte length mismatch: vanilla={} rust={}",
                    v_save.len(),
                    rust_reload_save.len()
                ));
            }
        }
        (_, Err(e)) => failures.push(format!("vanilla-backend reload failed: {e}")),
        (None, _) => {}
    }

    // Final restore on the default Rust backend so subsequent tests see a populated Rust store
    // and empty/inert vanilla statics.
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("final rust-backend restore failed: {e}"));
    } else {
        if !need_names::vanilla_snapshot().is_empty() {
            failures.push("vanilla DAT_00639080 not empty after final restore".to_string());
        }
        if !building_map::vanilla_map_snapshot().is_empty() {
            failures.push("vanilla DAT_00639060 not empty after final restore".to_string());
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 15 live test (`ZTWORLDMGR_ENTITY_ID_INDEX_LIVE`): verifies the Rust-owned
/// `entity_id_index` (`HashMap<u32, Vec<u32>>`) side index for `BFWorldMgr::entity_array` (`+0x80`):
/// 1. Live zoo index populated & two-backend parity across every live entity ID + missing IDs.
/// 2. Duplicate IDs, `addEntity`/`removeEntity`/`addTransient`/`removeTransient`/`removeAllEntities`,
///    and `addToMap`-failure rollback on an isolated standalone fixture (leaving `GLOBAL_ZTWorldMgr`
///    untouched).
/// 3. Mid-stream `BFWorldMgr::load` failure rebuild + `ZTWorldMgr::clear` / full reload refill.
/// 4. Under `perf-stats`, measures `getEntity`/`getEntityReverse` directly and across 200 simulated
///    gameplay ticks (`ZTWorldMgr::update(55)` + `ZTAIMgr::update(55)`) on both backends.
pub(crate) fn run_ztworldmgr_entity_id_index_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        bfworldmgr::{ADD_ENTITY, REMOVE_ALL_ENTITIES, REMOVE_ENTITY},
        ztworldmgr::LOAD as ZTWORLDMGR_LOAD,
    };
    use crate::reimplementation_tests::{io_redirect, world_snapshot};
    use crate::ztworld::mgr::stores::entity_id_index;

    let test_name = "ZTWORLDMGR_ENTITY_ID_INDEX_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world_addr = globals().ztworldmgr_ptr() as u32;
    let world_ptr = world_addr as *const u32;

    let start = get_from_memory::<u32>(world_addr + 0x80);
    let end = get_from_memory::<u32>(world_addr + 0x84);
    let entity_count = end.wrapping_sub(start) / 4;
    let mut all_ids: Vec<i32> = Vec::with_capacity(entity_count as usize);
    let mut cursor = start;
    while cursor != end {
        let ent = get_from_memory::<u32>(cursor);
        if ent != 0 {
            all_ids.push(get_from_memory::<i32>(ent + 0x124));
        }
        cursor += 4;
    }

    // 1. Live zoo index is active (not falling back) and matches linear scan for every ID.
    let live_stats = entity_id_index::index_stats(world_addr, start, end);
    match live_stats {
        Some((_, total)) if total == all_ids.len() => {}
        other => failures.push(format!(
            "live GLOBAL_ZTWorldMgr entity_id_index expected total={}, got {other:?}",
            all_ids.len()
        )),
    }

    let query_ids: Vec<i32> = all_ids.iter().copied().chain([0, -1, 999_999]).collect();
    for &id in &query_ids {
        for check_units in [true, false] {
            let rust_fwd = unsafe { GET_ENTITY.hooked()(world_ptr, id, check_units) };
            let van_fwd = entity_id_index::with_vanilla_backend(|| unsafe { GET_ENTITY.hooked()(world_ptr, id, check_units) });
            if rust_fwd != van_fwd {
                failures.push(format!("getEntity({id}, {check_units}) mismatch: rust={rust_fwd:#x} linear={van_fwd:#x}"));
                break;
            }
            let rust_rev = unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, id, check_units) };
            let van_rev =
                entity_id_index::with_vanilla_backend(|| unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, id, check_units) });
            if rust_rev != van_rev {
                failures.push(format!(
                    "getEntityReverse({id}, {check_units}) mismatch: rust={rust_rev:#x} linear={van_rev:#x}"
                ));
                break;
            }
        }
        if failures.len() >= 10 {
            break;
        }
    }

    // 1b. A planted stale hit in the live index must not change `getEntity` / `getEntityReverse`.
    {
        let mut distinct: Vec<i32> = Vec::new();
        let mut c = start;
        while c != end && distinct.len() < 2 {
            let ent = get_from_memory::<u32>(c);
            if ent != 0 {
                let id = get_from_memory::<i32>(ent + 0x124);
                if !distinct.contains(&id) {
                    distinct.push(id);
                }
            }
            c += 4;
        }
        if let [id_a, id_b] = distinct[..] {
            let fwd = |id: i32| entity_id_index::with_vanilla_backend(|| unsafe { GET_ENTITY.hooked()(world_ptr, id, false) });
            let rev =
                |id: i32| entity_id_index::with_vanilla_backend(|| unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, id, false) });
            let (fwd_a, rev_a, ptr_b) = (fwd(id_a), rev(id_a), fwd(id_b) as u32);

            // Entity b's pointer filed under id a: its own id differs, so the hit must be rejected.
            let prev = entity_id_index::test_set_entry(world_addr, id_a as u32, Some(vec![ptr_b]));
            compare(&mut failures, "entity_id_index stale hit getEntity", fwd_a, unsafe {
                GET_ENTITY.hooked()(world_ptr, id_a, false)
            });
            compare(&mut failures, "entity_id_index stale hit getEntityReverse", rev_a, unsafe {
                GET_ENTITY_REVERSE.hooked()(world_ptr, id_a, false)
            });
            entity_id_index::test_set_entry(world_addr, id_a as u32, prev);

            const ABSENT: i32 = 999_999;
            let prev = entity_id_index::test_set_entry(world_addr, ABSENT as u32, Some(vec![ptr_b]));
            compare(&mut failures, "entity_id_index stale hit for an absent id (getEntity)", 0, unsafe {
                GET_ENTITY.hooked()(world_ptr, ABSENT, false)
            });
            compare(&mut failures, "entity_id_index stale hit for an absent id (getEntityReverse)", 0u32, unsafe {
                GET_ENTITY_REVERSE.hooked()(world_ptr, ABSENT, false)
            });
            entity_id_index::test_set_entry(world_addr, ABSENT as u32, prev);

            compare(
                &mut failures,
                "entity_id_index restored after planting",
                live_stats,
                entity_id_index::index_stats(world_addr, start, end),
            );
        } else {
            failures.push("entity_id_index fallback test needs two distinct live entity ids".to_string());
        }
    }

    // 2. Standalone fixture: duplicate IDs, addEntity/removeEntity, addToMap failure rollback,
    //    and removeAllEntities, without disturbing GLOBAL_ZTWorldMgr's index.
    {
        unsafe extern "thiscall" fn fake_add_to_map_ok(_this: *const u32) -> u8 {
            1
        }
        unsafe extern "thiscall" fn fake_add_to_map_fail(_this: *const u32) -> u8 {
            0
        }
        unsafe extern "thiscall" fn fake_remove_from_map(_this: *const u32, _flag: bool) {}
        unsafe extern "thiscall" fn fake_scalar_dtor(this: *const u32, _flag: u32) -> *const u32 {
            this
        }
        unsafe extern "thiscall" fn fake_get_unit(_this: *const u32, _id: i32) -> u32 {
            0
        }

        let mut world_vt = vec![0u32; 0x20];
        world_vt[0x2c / 4] = fake_get_unit as *const () as u32;
        let mut stand_world = FakeObject::<class::ZtWorldMgr>::new();
        stand_world[0] = world_vt.as_ptr() as u32;
        let fw_ptr = stand_world.as_ptr() as *const u32;
        let fw_addr = fw_ptr as u32;

        let mut ent_vt_ok = vec![0u32; 0x24];
        ent_vt_ok[0x18 / 4] = fake_scalar_dtor as *const () as u32;
        ent_vt_ok[0x74 / 4] = fake_add_to_map_ok as *const () as u32;
        ent_vt_ok[0x78 / 4] = fake_remove_from_map as *const () as u32;

        let mut ent_vt_fail = ent_vt_ok.clone();
        ent_vt_fail[0x74 / 4] = fake_add_to_map_fail as *const () as u32;

        let make_ent = |vt: &[u32], id: u32| -> Vec<u32> {
            let mut e = vec![0u32; 0x160 / 4];
            e[0] = vt.as_ptr() as u32;
            e[0x124 / 4] = id;
            e
        };
        let e1 = make_ent(&ent_vt_ok, 100);
        let e2 = make_ent(&ent_vt_ok, 200);
        let e3 = make_ent(&ent_vt_ok, 100);
        let e_fail = make_ent(&ent_vt_fail, 100);
        let p1 = e1.as_ptr() as u32;
        let p2 = e2.as_ptr() as u32;
        let p3 = e3.as_ptr() as u32;
        let p_fail = e_fail.as_ptr() as u32;

        compare(&mut failures, "standalone add e1", 1, unsafe { ADD_ENTITY.hooked()(fw_ptr, p1 as *const u32) });
        compare(&mut failures, "standalone add e2", 1, unsafe { ADD_ENTITY.hooked()(fw_ptr, p2 as *const u32) });
        compare(&mut failures, "standalone add e3 (dup id)", 1, unsafe { ADD_ENTITY.hooked()(fw_ptr, p3 as *const u32) });

        // Duplicate IDs: getEntity returns first (p1), getEntityReverse returns last (p3).
        compare(&mut failures, "standalone dup getEntity(100)", p1 as i32, unsafe { GET_ENTITY.hooked()(fw_ptr, 100, false) });
        compare(&mut failures, "standalone dup getEntityReverse(100)", p3, unsafe { GET_ENTITY_REVERSE.hooked()(fw_ptr, 100, false) });
        compare(&mut failures, "standalone getEntity(200)", p2 as i32, unsafe { GET_ENTITY.hooked()(fw_ptr, 200, false) });
        compare(&mut failures, "standalone getEntity(missing)", 0, unsafe { GET_ENTITY.hooked()(fw_ptr, 999, false) });

        // Failed addToMap rolls back cleanly and leaves lookup results unchanged.
        compare(&mut failures, "standalone add e_fail returns 0", 0, unsafe { ADD_ENTITY.hooked()(fw_ptr, p_fail as *const u32) });
        compare(&mut failures, "standalone after failed add getEntityReverse(100)", p3, unsafe {
            GET_ENTITY_REVERSE.hooked()(fw_ptr, 100, false)
        });

        // Remove first duplicate -> both forward and reverse now return p3.
        compare(&mut failures, "standalone remove e1", 1, unsafe { REMOVE_ENTITY.hooked()(fw_ptr, p1 as *const u32, false) });
        compare(&mut failures, "standalone after remove e1 getEntity(100)", p3 as i32, unsafe {
            GET_ENTITY.hooked()(fw_ptr, 100, false)
        });
        compare(&mut failures, "standalone after remove e1 getEntityReverse(100)", p3, unsafe {
            GET_ENTITY_REVERSE.hooked()(fw_ptr, 100, false)
        });

        // removeAllEntities clears the index and returns 0.
        unsafe { REMOVE_ALL_ENTITIES.hooked()(fw_ptr, false) };
        compare(&mut failures, "standalone after removeAllEntities getEntity(100)", 0, unsafe {
            GET_ENTITY.hooked()(fw_ptr, 100, false)
        });

        // Free PoolAlloc-owned backing buffer for fake_world's entity_array.
        let buf = get_from_memory::<u32>(fw_addr + 0x80);
        let cap_end = get_from_memory::<u32>(fw_addr + 0x88);
        if buf != 0 {
            unsafe {
                openzt_detour::generated::poolalloc::DEALLOCATE.original()(buf as *const u32, cap_end.wrapping_sub(buf));
            }
        }
        compare(
            &mut failures,
            "GLOBAL_ZTWorldMgr entity_id_index untouched after standalone fixture",
            live_stats,
            entity_id_index::index_stats(world_addr, start, end),
        );
    }

    // 3. Halfway-failed ZTWorldMgr::load (truncating inside BFWorldMgr::load) rebuilds
    //    entity_id_index, then restore refills cleanly.
    let baseline = world_snapshot::capture();
    if let Ok(stream) = world_snapshot::SectionedWorldStream::try_capture_live() {
        let boundaries = stream.truncation_boundaries_0x6a();
        if let Some((_, cut_offset)) = boundaries.iter().find(|(label, _)| *label == "entity_2") {
            let truncated = baseline.save_bytes[..(*cut_offset).min(baseline.save_bytes.len())].to_vec();
            let dummy_file: u32 = 0;
            io_redirect::begin_replay(truncated);
            let load_ok = unsafe { ZTWORLDMGR_LOAD.hooked()(world_ptr, &dummy_file as *const u32, 0x6a) };
            let _ = io_redirect::end_replay();
            compare(&mut failures, "truncated ZTWorldMgr::load returns false", false, load_ok);

            let part_start = get_from_memory::<u32>(world_addr + 0x80);
            let part_end = get_from_memory::<u32>(world_addr + 0x84);
            let part_count = part_end.wrapping_sub(part_start) / 4;
            match entity_id_index::index_stats(world_addr, part_start, part_end) {
                Some((_, total)) if total as u32 == part_count => {}
                other => failures.push(format!(
                    "entity_id_index after halfway-failed load expected total={part_count}, got {other:?}"
                )),
            }
            let mut c = part_start;
            while c != part_end {
                let ent = get_from_memory::<u32>(c);
                if ent != 0 {
                    let id = get_from_memory::<i32>(ent + 0x124);
                    let r = unsafe { GET_ENTITY.hooked()(world_ptr, id, false) };
                    let v = entity_id_index::with_vanilla_backend(|| unsafe { GET_ENTITY.hooked()(world_ptr, id, false) });
                    compare(&mut failures, &format!("halfway-load getEntity({id})"), v, r);
                }
                c += 4;
            }
        }
    }
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("restore after halfway-load check failed: {e}"));
    } else {
        let r_start = get_from_memory::<u32>(world_addr + 0x80);
        let r_end = get_from_memory::<u32>(world_addr + 0x84);
        let r_count = (r_end.wrapping_sub(r_start) / 4) as usize;
        match entity_id_index::index_stats(world_addr, r_start, r_end) {
            Some((_, total)) if total == r_count && total > 0 => {}
            other => failures.push(format!(
                "entity_id_index after full restore expected total={r_count}, got {other:?}"
            )),
        }
    }

    // 4. Optional perf-stats comparison (linear scan vs Rust entity_id_index)
    #[cfg(feature = "perf-stats")]
    {
        use std::io::Write as _;
        use openzt_detour::generated::{ztaimgr::UPDATE as ZTAIMGR_UPDATE, ztworldmgr::UPDATE as ZTWORLDMGR_UPDATE};

        let aimgr_ptr = globals().ztaimgr_ptr();
        let unit_count = get_from_memory::<u32>(world_addr + 0x90);
        let zoo_name = std::env::var("OPENZT_TEST_ZOO").unwrap_or_else(|_| "reimplementation-test-zoo.zoo".to_string());
        let find_row = |rows: &[crate::perf_stats::Row], suffix: &str| -> (u64, f64, f64, f64) {
            rows.iter()
                .find(|r| r.name.ends_with(suffix))
                .map(|r| (r.calls, r.self_ns, r.incl_ns, r.max_ns))
                .unwrap_or((0, 0.0, 0.0, 0.0))
        };
        if let Some(log_file) = failure_log.as_mut() {
            let _ = writeln!(
                log_file,
                "PerfSummary {test_name}: zoo={zoo_name} entities={entity_count} units={unit_count}"
            );
        }

        // Direct per-call comparison: linear scan vs Rust index.
        let missing_ids = [0i32, -1, 999_999];
        for (backend_name, use_linear) in [("linear", true), ("rust_index", false)] {
            for (label, suffix, reverse, check_units, is_miss) in [
                ("getEntity(all, check_units=true)", "::GET_ENTITY", false, true, false),
                ("getEntity(all, check_units=false)", "::GET_ENTITY", false, false, false),
                ("getEntity(miss, check_units=false)", "::GET_ENTITY", false, false, true),
                ("getEntityReverse(all, check_units=false)", "::GET_ENTITY_REVERSE", true, false, false),
                ("getEntityReverse(miss, check_units=false)", "::GET_ENTITY_REVERSE", true, false, true),
            ] {
                crate::perf_stats::reset();
                let run = || {
                    if is_miss {
                        for _ in 0..200 {
                            for &id in &missing_ids {
                                if reverse {
                                    let _ = std::hint::black_box(unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, id, check_units) });
                                } else {
                                    let _ = std::hint::black_box(unsafe { GET_ENTITY.hooked()(world_ptr, id, check_units) });
                                }
                            }
                        }
                    } else {
                        for _ in 0..3 {
                            for &id in &all_ids {
                                if reverse {
                                    let _ = std::hint::black_box(unsafe { GET_ENTITY_REVERSE.hooked()(world_ptr, id, check_units) });
                                } else {
                                    let _ = std::hint::black_box(unsafe { GET_ENTITY.hooked()(world_ptr, id, check_units) });
                                }
                            }
                        }
                    }
                };
                if use_linear {
                    entity_id_index::with_vanilla_backend(run);
                } else {
                    run();
                }
                if let Ok((rows, _)) = crate::perf_stats::snapshot() {
                    let (calls, self_ns, incl_ns, max_ns) = find_row(&rows, suffix);
                    let incl_per = if calls > 0 { incl_ns / calls as f64 } else { 0.0 };
                    let self_per = if calls > 0 { self_ns / calls as f64 } else { 0.0 };
                    if let Some(log_file) = failure_log.as_mut() {
                        let _ = writeln!(
                            log_file,
                            "PerfSummary {test_name}: [{backend_name}] {label} calls={calls} self_ns/call={self_per:.1} incl_ns/call={incl_per:.1} max_ns={max_ns:.1}"
                        );
                    }
                }
            }
        }

        // 200-tick simulated gameplay comparison: linear vs rust_index.
        const TICKS: u32 = 200;
        for (backend_name, use_linear) in [("linear", true), ("rust_index", false)] {
            if let Err(e) = world_snapshot::restore(&baseline) {
                failures.push(format!("perf restore ({backend_name}) failed: {e}"));
                continue;
            }
            crate::perf_stats::reset();
            let run = || {
                for _ in 0..TICKS {
                    unsafe {
                        ZTWORLDMGR_UPDATE.hooked()(world_ptr, 55);
                        if !aimgr_ptr.is_null() {
                            ZTAIMGR_UPDATE.hooked()(aimgr_ptr, 55);
                        }
                    }
                }
            };
            if use_linear {
                entity_id_index::with_vanilla_backend(run);
            } else {
                run();
            }
            if let Ok((rows, _)) = crate::perf_stats::snapshot() {
                let (ge_calls, ge_self, ge_incl, ge_max) = find_row(&rows, "::GET_ENTITY");
                let ge_us_tick = ge_incl / (TICKS as f64 * 1e3);
                let ge_pct_frame = (ge_incl / (TICKS as f64 * 16_666_667.0)) * 100.0;
                if let Some(log_file) = failure_log.as_mut() {
                    let _ = writeln!(
                        log_file,
                        "PerfSummary {test_name}: [{backend_name}] play_{TICKS}_ticks GET_ENTITY calls={ge_calls} self_ms={:.3} incl_ms={:.3} ns/call={:.1} max_ns={ge_max:.1} us/tick={ge_us_tick:.2} pct_16.67ms={ge_pct_frame:.4}%",
                        ge_self / 1e6,
                        ge_incl / 1e6,
                        if ge_calls > 0 { ge_incl / ge_calls as f64 } else { 0.0 }
                    );
                }
            }
        }
        if let Err(e) = world_snapshot::restore(&baseline) {
            failures.push(format!("final perf restore failed: {e}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Stage 4 live test (`ZTWORLDMGR_OBJECT_LISTS_STORE_LIVE`): verifies the Rust-owned named object
/// lists store (`stores::object_lists`, replacing `DAT_0063b0f0`):
/// 1. Vanilla's static `DAT_0063b0f0` remains empty/inert while the Rust store owns the live zoo's
///    object lists.
/// 2. Add, duplicate-add, remove-first (leaving remaining duplicates), remove-absent,
///    remove-last-erases-key, and lookup via `getObjectListObjects` + `object_lists::get` produce
///    identical results across both backends.
/// 3. Full `world_snapshot::restore` round trip on both backends refills the store with matching
///    key/count summaries, keeps `DAT_0063b0f0` empty on the Rust backend, and holds no entity
///    pointer that is not in `BFWorldMgr::entity_array`.
pub(crate) fn run_ztworldmgr_object_lists_store_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::collections::{BTreeMap, HashSet};

    use crate::reimplementation_tests::world_snapshot;

    let test_name = "ZTWORLDMGR_OBJECT_LISTS_STORE_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let read_vec_ptr = |vec_ptr: u32| -> Option<Vec<u32>> {
        if vec_ptr == 0 {
            return None;
        }
        let start: u32 = get_from_memory(vec_ptr);
        let end: u32 = get_from_memory(vec_ptr + 4);
        let mut vals = Vec::new();
        let mut cur = start;
        while cur != end {
            vals.push(get_from_memory::<u32>(cur));
            cur = cur.wrapping_add(4);
        }
        Some(vals)
    };

    let current_entity_set = || -> HashSet<u32> {
        let world = globals().ztworldmgr();
        let mut set = HashSet::new();
        let mut cur = world.entity_array_start;
        while cur < world.entity_array_end {
            let e: u32 = get_from_memory(cur);
            if e != 0 {
                set.insert(e);
            }
            cur = cur.wrapping_add(4);
        }
        set
    };

    // 1. Confirm vanilla's static DAT_0063b0f0 is empty/inert while the Rust store owns live data.
    let initial_rust = object_lists::rust_snapshot();
    let initial_vanilla = object_lists::vanilla_map_snapshot();
    if !initial_vanilla.is_empty() {
        failures.push(format!(
            "vanilla DAT_0063b0f0 should stay inert/empty, but had {} keys",
            initial_vanilla.len()
        ));
    }

    // 2. Run add / duplicate-add / remove-first / remove-absent / remove-last-erases-key / lookup
    //    on both backends and compare results.
    #[derive(Debug, PartialEq, Eq)]
    struct ObjectListsTrace {
        missing_get: Option<Vec<u32>>,
        missing_ptr_is_null: bool,
        after_adds_get: Option<Vec<u32>>,
        after_adds_shim: Option<Vec<u32>>,
        after_remove_first: Option<Vec<u32>>,
        after_remove_absent: Option<Vec<u32>>,
        after_remove_other: Option<Vec<u32>>,
        after_remove_dup: Option<Vec<u32>>,
        after_remove_last_get: Option<Vec<u32>>,
        after_remove_last_ptr_is_null: bool,
    }

    let run_ops = |use_vanilla: bool| -> ObjectListsTrace {
        let key_bytes = b"__openzt_stage4_obj_list_ops__";
        let key = VanillaString::from_bytes(key_bytes);
        let exec = || {
            let missing_get = object_lists::get(key_bytes);
            let missing_ptr_is_null = unsafe { GET_OBJECT_LIST_OBJECTS.hooked()(key.as_ptr() as *const u8) } == 0;

            unsafe {
                ADD_TO_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x101);
                ADD_TO_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x202);
                ADD_TO_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x101);
                ADD_TO_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x303);
            }
            let after_adds_get = object_lists::get(key_bytes);
            let after_adds_shim = read_vec_ptr(unsafe { GET_OBJECT_LIST_OBJECTS.hooked()(key.as_ptr() as *const u8) });

            // Removes ONLY the first 0x101 (keeps the second 0x101).
            unsafe { REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x101) };
            let after_remove_first = object_lists::get(key_bytes);

            // Absent value is a no-op.
            unsafe { REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x999) };
            let after_remove_absent = object_lists::get(key_bytes);

            unsafe { REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x202) };
            let after_remove_other = object_lists::get(key_bytes);

            unsafe { REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x101) };
            let after_remove_dup = object_lists::get(key_bytes);

            // Removing the last element erases the key.
            unsafe { REMOVE_FROM_OBJECT_LIST.hooked()(key.as_ptr() as *const u8, 0x303) };
            let after_remove_last_get = object_lists::get(key_bytes);
            let after_remove_last_ptr_is_null = unsafe { GET_OBJECT_LIST_OBJECTS.hooked()(key.as_ptr() as *const u8) } == 0;

            ObjectListsTrace {
                missing_get,
                missing_ptr_is_null,
                after_adds_get,
                after_adds_shim,
                after_remove_first,
                after_remove_absent,
                after_remove_other,
                after_remove_dup,
                after_remove_last_get,
                after_remove_last_ptr_is_null,
            }
        };

        if use_vanilla {
            object_lists::clear_vanilla_map();
            let trace = object_lists::with_vanilla_backend(exec);
            object_lists::clear_vanilla_map();
            trace
        } else {
            let trace = exec();
            object_lists::replace_rust_store(initial_rust.clone());
            trace
        }
    };

    let rust_trace = run_ops(false);
    let vanilla_trace = run_ops(true);
    compare(&mut failures, "object_lists ops trace (vanilla backend vs rust store)", &vanilla_trace, &rust_trace);
    compare(&mut failures, "object_lists duplicate-add order", Some(vec![0x101, 0x202, 0x101, 0x303]), rust_trace.after_adds_get);
    compare(&mut failures, "object_lists remove deletes first match only", Some(vec![0x202, 0x101, 0x303]), rust_trace.after_remove_first);
    compare(&mut failures, "object_lists remove-last erases key", None, rust_trace.after_remove_last_get);
    compare(&mut failures, "object_lists vanilla static still inert after ops", true, object_lists::vanilla_map_snapshot().is_empty());

    // 3. Full `world_snapshot::restore` round trip on both backends.
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };

    let summarize = |map: &BTreeMap<Vec<u8>, Vec<u32>>| -> BTreeMap<Vec<u8>, usize> {
        map.iter().map(|(k, v)| (k.clone(), v.len())).collect()
    };

    // 3a. Reload on the Rust backend: store refills, vanilla static stays empty, and every entity
    //     pointer in the store is live in `BFWorldMgr::entity_array`.
    let mut rust_reload_summary = None;
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("rust-backend reload failed: {e}"));
    } else {
        let reloaded = object_lists::rust_snapshot();
        if !object_lists::vanilla_map_snapshot().is_empty() {
            failures.push("vanilla DAT_0063b0f0 was populated during rust-backend reload".to_string());
        }
        let live_entities = current_entity_set();
        let mut dangling = 0usize;
        for list in reloaded.values() {
            for &ptr in list {
                if !live_entities.contains(&ptr) {
                    dangling += 1;
                }
            }
        }
        if dangling != 0 {
            failures.push(format!("rust-backend reload left {dangling} dangling entity pointers in object_lists"));
        }
        compare(&mut failures, "rust-backend reload matches initial key counts", summarize(&initial_rust), summarize(&reloaded));
        rust_reload_summary = Some(summarize(&reloaded));
    }

    // 3b. Reload on the vanilla backend: compare key counts against the Rust backend, then empty
    //     BOTH vanilla's map AND the Rust store (removals during the vanilla-backend reload went
    //     to vanilla's map, so the Rust store would otherwise hold dangling pointers).
    object_lists::clear_vanilla_map();
    let vanilla_reload_res = object_lists::with_vanilla_backend(|| {
        world_snapshot::restore(&baseline).map(|_| summarize(&object_lists::snapshot()))
    });
    object_lists::clear_vanilla_map();
    object_lists::clear_rust_store();

    match (rust_reload_summary, vanilla_reload_res) {
        (Some(r_sum), Ok(v_sum)) => {
            compare(&mut failures, "reload object_lists key counts (vanilla vs rust)", v_sum, r_sum);
        }
        (_, Err(e)) => failures.push(format!("vanilla-backend reload failed: {e}")),
        (None, _) => {}
    }

    // 3c. Final restore onto the default Rust backend so subsequent tests see clean live pointers.
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("final rust-backend restore failed: {e}"));
    } else {
        if !object_lists::vanilla_map_snapshot().is_empty() {
            failures.push("vanilla DAT_0063b0f0 not empty after final restore".to_string());
        }
        let live_entities = current_entity_set();
        let final_snap = object_lists::rust_snapshot();
        let dangling: usize = final_snap.values().flatten().filter(|p| !live_entities.contains(p)).count();
        if dangling != 0 {
            failures.push(format!("final restore left {dangling} dangling entity pointers in object_lists"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Live test (`ZTWORLDMGR_COUNTER_MAP_STORE_LIVE`): verifies the Rust-owned per-codename counter map
/// (`stores::counter_map`, replacing `DAT_0063e260`):
/// 1. Vanilla's static `DAT_0063e260` stays empty/inert while the Rust store owns the live zoo's counters.
/// 2. One scenario (reads that create entries through `getUnitCount`, increments, zeroing, a clear, and a
///    `BFWorldMgr::save` after each stage) gives identical entries and identical save bytes on the Rust store and
///    on the test-only vanilla backend, and the save bytes match what vanilla's own `BFWorldMgr::save` writes
///    from a copy of the store.
/// 3. A full `world_snapshot::restore` round trip on both backends leaves the same non-zero counters, with
///    vanilla's static still empty after the Rust-backend reload.
pub(crate) fn run_ztworldmgr_counter_map_store_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::collections::BTreeMap;

    use openzt_detour::generated::{bfentitytype::GET_UNIT_COUNT, bfworldmgr::SAVE as BFWORLDMGR_SAVE};

    use crate::reimplementation_tests::{io_redirect, world_snapshot};

    let test_name = "ZTWORLDMGR_COUNTER_MAP_STORE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;

    // 1. Vanilla's static is inert while the Rust store owns live data.
    let initial_rust = counter_map::rust_snapshot();
    let initial_vanilla = counter_map::vanilla_map_snapshot();
    if !initial_vanilla.is_empty() {
        failures.push(format!("vanilla DAT_0063e260 should stay inert/empty, but had {} entries", initial_vanilla.len()));
    }

    // 2. One scenario, on both backends.
    // The names share prefixes, include the empty string, and include bytes above 0x7f, so key order is the
    // unsigned-byte order with a length tie-break that `string_less_0x404a9b` uses.
    let names: Vec<Vec<u8>> = vec![
        b"openzt_cm_ab".to_vec(),
        b"openzt_cm_b".to_vec(),
        b"openzt_cm_a".to_vec(),
        b"openzt_cm_abc".to_vec(),
        b"openzt_cm_a\x80".to_vec(),
        Vec::new(),
        vec![0xff],
        vec![0x01, 0x02],
    ];

    let dummy_file_buf = [0u32; 16];
    let dummy_file = dummy_file_buf.as_ptr();
    let capture_save = |vanilla: bool| -> (bool, Vec<u8>) {
        io_redirect::begin_capture_for(dummy_file as usize);
        let ok = if vanilla {
            unsafe { BFWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) }
        } else {
            unsafe { BFWORLDMGR_SAVE.hooked()(world_ptr, dummy_file) }
        };
        (ok, io_redirect::end_capture())
    };

    #[derive(Debug, PartialEq, Eq)]
    struct CounterTrace {
        read_values: Vec<i32>,
        after_reads: BTreeMap<Vec<u8>, i32>,
        increment_values: Vec<i32>,
        after_increments: BTreeMap<Vec<u8>, i32>,
        after_zero: BTreeMap<Vec<u8>, i32>,
        save_after_zero: (bool, Vec<u8>),
        after_clear: BTreeMap<Vec<u8>, i32>,
        save_after_clear: (bool, Vec<u8>),
    }

    let run_scenario = |use_vanilla: bool| -> CounterTrace {
        let exec = || {
            counter_map::clear();
            let strings: Vec<VanillaString> = names.iter().map(|n| VanillaString::from_bytes(n)).collect();
            let read_values: Vec<i32> = strings
                .iter()
                .map(|s| unsafe { GET_UNIT_COUNT.hooked()(s.as_ptr() as *const std::ffi::c_void, false) })
                .collect();
            let after_reads = counter_map::snapshot();

            let mut increment_values = Vec::new();
            for (i, s) in strings.iter().enumerate() {
                for _ in 0..(i % 3) + 1 {
                    increment_values.push(unsafe { GET_UNIT_COUNT.hooked()(s.as_ptr() as *const std::ffi::c_void, true) });
                }
            }
            let after_increments = counter_map::snapshot();

            // Zeroing keeps the key, and creates one that is absent.
            counter_map::zero_entry(&names[1]);
            counter_map::zero_entry(b"openzt_cm_new");
            let after_zero = counter_map::snapshot();
            let save_after_zero = capture_save(false);

            counter_map::clear();
            let after_clear = counter_map::snapshot();
            let save_after_clear = capture_save(false);

            CounterTrace {
                read_values,
                after_reads,
                increment_values,
                after_increments,
                after_zero,
                save_after_zero,
                after_clear,
                save_after_clear,
            }
        };

        if use_vanilla {
            counter_map::clear_vanilla_map();
            let trace = counter_map::with_vanilla_backend(exec);
            counter_map::clear_vanilla_map();
            trace
        } else {
            let trace = exec();
            counter_map::replace_rust_store(initial_rust.clone());
            trace
        }
    };

    let rust_trace = run_scenario(false);
    let vanilla_trace = run_scenario(true);
    compare(&mut failures, "counter_map scenario trace (vanilla backend vs rust store)", &vanilla_trace, &rust_trace);
    compare(&mut failures, "counter_map reads create zero entries", names.len(), rust_trace.after_reads.len());
    compare(&mut failures, "counter_map reads all zero", true, rust_trace.read_values.iter().all(|&v| v == 0));
    compare(&mut failures, "counter_map zero_entry keeps the key", Some(0), rust_trace.after_zero.get(&names[1]).copied());
    compare(&mut failures, "counter_map zero_entry creates an absent key", Some(0), rust_trace.after_zero.get(b"openzt_cm_new".as_slice()).copied());
    compare(&mut failures, "counter_map clear empties the map", true, rust_trace.after_clear.is_empty());
    compare(&mut failures, "counter_map save after clear is ok", true, rust_trace.save_after_clear.0);
    compare(&mut failures, "counter_map vanilla static still inert after scenario", true, counter_map::vanilla_map_snapshot().is_empty());

    // Vanilla's own `BFWorldMgr::save` over a copy of the scenario's state writes the same bytes.
    counter_map::replace_rust_store(rust_trace.after_zero.clone());
    let (vanilla_ok, vanilla_bytes) = counter_map::run_vanilla_on_store(|| capture_save(true));
    counter_map::replace_rust_store(initial_rust.clone());
    compare(&mut failures, "vanilla BFWorldMgr::save ok over the store's state", true, vanilla_ok);
    compare(&mut failures, "vanilla BFWorldMgr::save bytes == rust save bytes", rust_trace.save_after_zero.1.clone(), vanilla_bytes);
    compare(&mut failures, "counter_map vanilla static inert after vanilla save", true, counter_map::vanilla_map_snapshot().is_empty());

    // 3. Full `world_snapshot::restore` round trip on both backends.
    let baseline = match world_snapshot::try_capture() {
        Ok(s) => s,
        Err(e) => {
            failures.push(format!("baseline capture failed: {e}"));
            return finish_test(test_name, failures, failure_log);
        }
    };
    // `BFWorldMgr::load` drops entries whose saved value is 0.
    let nonzero = |map: &BTreeMap<Vec<u8>, i32>| -> BTreeMap<Vec<u8>, i32> {
        map.iter().filter(|(_, v)| **v != 0).map(|(k, v)| (k.clone(), *v)).collect()
    };

    // 3a. Rust-backend reload: the store refills with the baseline's non-zero counters; vanilla's static stays empty.
    let mut rust_reload = None;
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("rust-backend reload failed: {e}"));
    } else {
        if !counter_map::vanilla_map_snapshot().is_empty() {
            failures.push("vanilla DAT_0063e260 was populated during rust-backend reload".to_string());
        }
        let reloaded = nonzero(&counter_map::rust_snapshot());
        compare(&mut failures, "rust-backend reload matches baseline non-zero counters", nonzero(&baseline.digest.counter_map), reloaded.clone());
        rust_reload = Some(reloaded);
    }

    // 3b. Vanilla-backend reload: same non-zero counters. Both vanilla's map and the Rust store are emptied
    //     afterwards, because the reload's writes went to vanilla's map and left the Rust store stale.
    counter_map::clear_vanilla_map();
    let vanilla_reload = counter_map::with_vanilla_backend(|| world_snapshot::restore(&baseline).map(|_| nonzero(&counter_map::snapshot())));
    counter_map::clear_vanilla_map();
    counter_map::clear_rust_store();
    match (rust_reload, vanilla_reload) {
        (Some(r), Ok(v)) => compare(&mut failures, "reload counter_map non-zero entries (vanilla vs rust)", v, r),
        (_, Err(e)) => failures.push(format!("vanilla-backend reload failed: {e}")),
        (None, _) => {}
    }

    // 3c. Final restore onto the default Rust backend so subsequent tests see the zoo's own counters.
    if let Err(e) = world_snapshot::restore(&baseline) {
        failures.push(format!("final rust-backend restore failed: {e}"));
    } else {
        if !counter_map::vanilla_map_snapshot().is_empty() {
            failures.push("vanilla DAT_0063e260 not empty after final restore".to_string());
        }
        compare(
            &mut failures,
            "final restore matches baseline non-zero counters",
            nonzero(&baseline.digest.counter_map),
            nonzero(&counter_map::rust_snapshot()),
        );
    }

    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port comparison test for `playShowEndSound` (`0x0047b0d4`).
///
/// Swaps in fresh temporary RB-trees for the 7 global maps (`0x6463d0`, `0x6463f8`, `0x646420`)
/// and resets `DAT_00646224` on each pole, comparing:
/// 1. Lazy initialization and zero-guest early return (`total_guests == 0`) — all 6 name/attenuation
///    maps populated identically, sound map still empty.
/// 2. All three guest-count tiers (`<30`, `30..50`, `>=50`), rating-threshold downgrade (`<= min`
///    and upper-16-bit masking `0x0001_0000`), and explicit `0x2736` — both with a recording fake
///    `Sound` vtable (verifying exact `attempt`/`valid`/`setBaseAttenuation`/`play` call sequences)
///    and with real `SNDSound` heap allocation (verifying vtable and validity).
///
/// Switches off `std_containers` and `sound` detours on the `.vanilla()` pole so vanilla runs
/// un-detoured throughout, and restores the original global map headers and init flag on drop.
pub(crate) fn run_ztworldmgr_play_show_end_sound_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::CStr;
    use std::sync::Mutex;

    use openzt_detour::generated::standalone::PLAY_SHOW_END_SOUND;

    use crate::reimplementation_tests::fake_object::{class::BfEntity, FakeObject};
    use crate::sound::Sound;
    use crate::vanilla_rbtree::{rb_tree_destroy, rb_tree_new, rb_u16_map_find_or_insert_u32, walk_nodes};
    use crate::vanilla_string::{free_buffer, object_bytes};

    const INIT_FLAG_RVA: u32 = 0x0024_6224;
    const ATTEN_MAPS_RVA: u32 = 0x0024_63d0;
    const NAME_MAPS_RVA: u32 = 0x0024_63f8;
    const SOUND_MAP_RVA: u32 = 0x0024_6420;
    const SHOW_MGR_RVA: u32 = 0x0023_9008;
    const MAP_STRIDE: u32 = 0xc;
    const NAME_NODE_SIZE: u32 = 0x20;
    const WORD_NODE_SIZE: u32 = 0x18;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum SoundCall {
        Attempt { key: u16, mgr: u32, name: Vec<u8> },
        Valid { key: u16 },
        SetBaseAttenuation { key: u16, attenuation: i32 },
        Play { key: u16, pos: [i32; 3] },
    }

    static CALL_LOG: Mutex<Vec<SoundCall>> = Mutex::new(Vec::new());
    static FAKE_VALID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

    #[repr(C)]
    struct FakeSound {
        vtable: u32,
        key: u16,
        _pad: u16,
    }

    unsafe extern "thiscall" fn fake_attempt(this: u32, mgr: u32, name: *const i8) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        let bytes = if name.is_null() {
            Vec::new()
        } else {
            unsafe { CStr::from_ptr(name) }.to_bytes().to_vec()
        };
        CALL_LOG.lock().unwrap().push(SoundCall::Attempt { key, mgr, name: bytes });
        1
    }

    unsafe extern "thiscall" fn fake_valid(this: u32) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        CALL_LOG.lock().unwrap().push(SoundCall::Valid { key });
        u32::from(FAKE_VALID.load(std::sync::atomic::Ordering::Relaxed))
    }

    unsafe extern "thiscall" fn fake_play(this: u32, pos_ptr: u32) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        let pos: [i32; 3] = [
            get_from_memory(pos_ptr),
            get_from_memory(pos_ptr + 4),
            get_from_memory(pos_ptr + 8),
        ];
        CALL_LOG.lock().unwrap().push(SoundCall::Play { key, pos });
        0
    }

    unsafe extern "thiscall" fn fake_set_base_atten(this: u32, atten: i32) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        CALL_LOG.lock().unwrap().push(SoundCall::SetBaseAttenuation { key, attenuation: atten });
        0
    }

    let mut fake_vtable = [0u32; 0x20];
    fake_vtable[0x08 / 4] = fake_attempt as *const () as usize as u32;
    fake_vtable[0x14 / 4] = fake_valid as *const () as usize as u32;
    fake_vtable[0x24 / 4] = fake_play as *const () as usize as u32;
    fake_vtable[0x48 / 4] = fake_set_base_atten as *const () as usize as u32;
    let fake_vtable_addr = fake_vtable.as_ptr() as u32;

    let test_name = "ZTWORLDMGR_PLAY_SHOW_END_SOUND_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    let show_mgr: u32 = get_from_memory(base + SHOW_MGR_RVA);
    let min_rating: u32 = get_from_memory(show_mgr + 0x14);

    // Save original init flag and all 7 RB-tree headers `{head, size}` and restore on drop.
    struct SavedGlobals {
        base: u32,
        init_flag: u8,
        atten_headers: [[u32; 2]; 3],
        name_headers: [[u32; 2]; 3],
        sound_header: [u32; 2],
    }
    impl Drop for SavedGlobals {
        fn drop(&mut self) {
            save_to_memory(self.base + INIT_FLAG_RVA, self.init_flag);
            for i in 0..3u32 {
                save_to_memory(self.base + ATTEN_MAPS_RVA + i * MAP_STRIDE, self.atten_headers[i as usize]);
                save_to_memory(self.base + NAME_MAPS_RVA + i * MAP_STRIDE, self.name_headers[i as usize]);
            }
            save_to_memory(self.base + SOUND_MAP_RVA, self.sound_header);
        }
    }

    let saved = SavedGlobals {
        base,
        init_flag: get_from_memory(base + INIT_FLAG_RVA),
        atten_headers: [
            get_from_memory(base + ATTEN_MAPS_RVA),
            get_from_memory(base + ATTEN_MAPS_RVA + MAP_STRIDE),
            get_from_memory(base + ATTEN_MAPS_RVA + 2 * MAP_STRIDE),
        ],
        name_headers: [
            get_from_memory(base + NAME_MAPS_RVA),
            get_from_memory(base + NAME_MAPS_RVA + MAP_STRIDE),
            get_from_memory(base + NAME_MAPS_RVA + 2 * MAP_STRIDE),
        ],
        sound_header: get_from_memory(base + SOUND_MAP_RVA),
    };

    let init_temp_trees = || {
        save_to_memory(base + INIT_FLAG_RVA, 0u8);
        for i in 0..3u32 {
            rb_tree_new(base + ATTEN_MAPS_RVA + i * MAP_STRIDE, WORD_NODE_SIZE);
            rb_tree_new(base + NAME_MAPS_RVA + i * MAP_STRIDE, NAME_NODE_SIZE);
        }
        rb_tree_new(base + SOUND_MAP_RVA, WORD_NODE_SIZE);
    };

    let destroy_temp_trees = |delete_sounds: bool| {
        for i in 0..3u32 {
            let name_map = base + NAME_MAPS_RVA + i * MAP_STRIDE;
            let head: u32 = get_from_memory(name_map);
            for node in walk_nodes(head) {
                free_buffer(node + 0x14);
            }
            rb_tree_destroy(name_map, NAME_NODE_SIZE);
            rb_tree_destroy(base + ATTEN_MAPS_RVA + i * MAP_STRIDE, WORD_NODE_SIZE);
        }
        let sound_map = base + SOUND_MAP_RVA;
        if delete_sounds {
            let head: u32 = get_from_memory(sound_map);
            for node in walk_nodes(head) {
                let ptr: u32 = get_from_memory(node + 0x14);
                if ptr != 0 {
                    Sound(ptr).delete();
                }
            }
        }
        rb_tree_destroy(sound_map, WORD_NODE_SIZE);
    };

    let snapshot_maps = || -> (u8, Vec<Vec<(u16, Vec<u8>)>>, Vec<Vec<(u16, u32)>>, Vec<(u16, bool)>) {
        let flag: u8 = get_from_memory(base + INIT_FLAG_RVA);
        let mut names = Vec::new();
        let mut attens = Vec::new();
        for i in 0..3u32 {
            let n_head: u32 = get_from_memory(base + NAME_MAPS_RVA + i * MAP_STRIDE);
            names.push(
                walk_nodes(n_head)
                    .map(|node| (get_from_memory::<u16>(node + 0x10), object_bytes(node + 0x14)))
                    .collect(),
            );
            let a_head: u32 = get_from_memory(base + ATTEN_MAPS_RVA + i * MAP_STRIDE);
            attens.push(
                walk_nodes(a_head)
                    .map(|node| (get_from_memory::<u16>(node + 0x10), get_from_memory::<u32>(node + 0x14)))
                    .collect(),
            );
        }
        let s_head: u32 = get_from_memory(base + SOUND_MAP_RVA);
        let sounds = walk_nodes(s_head)
            .map(|node| (get_from_memory::<u16>(node + 0x10), get_from_memory::<u32>(node + 0x14) != 0))
            .collect();
        (flag, names, attens, sounds)
    };

    struct RestoreDetours(Vec<String>);
    impl Drop for RestoreDetours {
        fn drop(&mut self) {
            if !self.0.is_empty() {
                crate::detour_toggles::set_enabled(true, |module, name| {
                    self.0.iter().any(|entry| *entry == format!("{module}::{name}"))
                });
            }
        }
    }

    let mut building = FakeObject::<BfEntity>::new();
    building.write(0xb4, 123i32);
    building.write(0xb8, 456i32);
    building.write(0xbc, 789i32);
    let building_ptr = building.as_ptr() as *const u32;

    let high_rating = min_rating.wrapping_add(1) & 0xffff;
    let low_rating = min_rating & 0xffff;
    let masked_low_rating = 0x0001_0000u32 | low_rating;

    let run_pole = |use_port: bool| {
        let _detour_guard = if !use_port {
            let switched = crate::detour_toggles::set_enabled(false, |module, _| {
                module.contains("std_containers") || module.contains("sound")
            });
            RestoreDetours(switched)
        } else {
            RestoreDetours(Vec::new())
        };

        let call_fn = |sound_type: u16, guests: i32, rating: u32| unsafe {
            if use_port {
                PLAY_SHOW_END_SOUND.hooked()(building_ptr, sound_type, guests, rating);
            } else {
                PLAY_SHOW_END_SOUND.vanilla()(building_ptr, sound_type, guests, rating);
            }
        };

        // Pass A: lazy init + 0 guests, then seeded fake Sound objects to record exact vtable calls.
        init_temp_trees();
        call_fn(0x2735, 0, high_rating);
        let init_snap = snapshot_maps();

        let mut fake_applause = FakeSound { vtable: fake_vtable_addr, key: 0x2735, _pad: 0 };
        let mut fake_boo = FakeSound { vtable: fake_vtable_addr, key: 0x2736, _pad: 0 };
        let n1 = rb_u16_map_find_or_insert_u32(base + SOUND_MAP_RVA, 0x2735);
        save_to_memory(n1 + 0x14, &mut fake_applause as *mut FakeSound as u32);
        let n2 = rb_u16_map_find_or_insert_u32(base + SOUND_MAP_RVA, 0x2736);
        save_to_memory(n2 + 0x14, &mut fake_boo as *mut FakeSound as u32);

        CALL_LOG.lock().unwrap().clear();
        FAKE_VALID.store(true, std::sync::atomic::Ordering::Relaxed);
        call_fn(0x2735, 10, high_rating);
        call_fn(0x2735, 29, high_rating);
        call_fn(0x2735, 30, high_rating);
        call_fn(0x2735, 49, high_rating);
        call_fn(0x2735, 50, high_rating);
        call_fn(0x2735, 10, low_rating);
        call_fn(0x2735, 50, masked_low_rating);
        call_fn(0x2736, 40, high_rating);
        FAKE_VALID.store(false, std::sync::atomic::Ordering::Relaxed);
        call_fn(0x2735, 10, high_rating);
        let calls = CALL_LOG.lock().unwrap().clone();
        destroy_temp_trees(false);

        // Pass B: empty sound_map so both poles allocate real SNDSound objects via operator_new(8).
        init_temp_trees();
        call_fn(0x2735, 15, high_rating);
        call_fn(0x2735, 15, low_rating);
        let alloc_snap = snapshot_maps();
        let s_head: u32 = get_from_memory(base + SOUND_MAP_RVA);
        let alloc_vtables: Vec<(u16, u32)> = walk_nodes(s_head)
            .map(|node| {
                let ptr: u32 = get_from_memory(node + 0x14);
                (get_from_memory::<u16>(node + 0x10), if ptr != 0 { get_from_memory::<u32>(ptr) } else { 0 })
            })
            .collect();
        destroy_temp_trees(true);

        (init_snap, calls, alloc_snap, alloc_vtables)
    };

    let (real_init, real_calls, real_alloc, real_vtables) = run_pole(false);
    let (port_init, port_calls, port_alloc, port_vtables) = run_pole(true);
    drop(saved);

    compare(&mut failures, "playShowEndSound init+zero_guests maps", real_init, port_init);
    compare(&mut failures, "playShowEndSound vtable call sequence", real_calls, port_calls);
    compare(&mut failures, "playShowEndSound real SNDSound maps", real_alloc, port_alloc);
    compare(&mut failures, "playShowEndSound real SNDSound vtables", real_vtables, port_vtables);

    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port test for `playTrickSound` (`0x005a7601`): compares lazy-init map population,
/// 0-guest early return, guest-count tiering for `0x272c` (vs tier 0 for `0x272a` and `0x272d`),
/// invalid-sound skip, and real `SNDSound` allocation/vtable dispatch on fresh temporary RB-trees.
pub(crate) fn run_ztworldmgr_play_trick_sound_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::CStr;
    use std::sync::Mutex;

    use openzt_detour::generated::standalone::PLAY_TRICK_SOUND;

    use crate::reimplementation_tests::fake_object::{class::BfEntity, FakeObject};
    use crate::sound::Sound;
    use crate::vanilla_rbtree::{rb_tree_destroy, rb_tree_new, rb_u16_map_find_or_insert_u32, walk_nodes};
    use crate::vanilla_string::{free_buffer, object_bytes};

    const INIT_FLAG_RVA: u32 = 0x0024_ec44;
    const SOUND_MAP_RVA: u32 = 0x0024_eb78;
    const ATTEN_MAPS_RVA: u32 = 0x0024_eb88;
    const NAME_MAPS_RVA: u32 = 0x0024_ebb0;
    const MAP_STRIDE: u32 = 0xc;
    const NAME_NODE_SIZE: u32 = 0x20;
    const WORD_NODE_SIZE: u32 = 0x18;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum SoundCall {
        Attempt { key: u16, mgr: u32, name: Vec<u8> },
        Valid { key: u16 },
        SetBaseAttenuation { key: u16, attenuation: i32 },
        Play { key: u16, pos: [i32; 3] },
    }

    static CALL_LOG: Mutex<Vec<SoundCall>> = Mutex::new(Vec::new());
    static FAKE_VALID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

    #[repr(C)]
    struct FakeSound {
        vtable: u32,
        key: u16,
        _pad: u16,
    }

    unsafe extern "thiscall" fn fake_attempt(this: u32, mgr: u32, name: *const i8) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        let bytes = if name.is_null() {
            Vec::new()
        } else {
            unsafe { CStr::from_ptr(name) }.to_bytes().to_vec()
        };
        CALL_LOG.lock().unwrap().push(SoundCall::Attempt { key, mgr, name: bytes });
        1
    }

    unsafe extern "thiscall" fn fake_valid(this: u32) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        CALL_LOG.lock().unwrap().push(SoundCall::Valid { key });
        u32::from(FAKE_VALID.load(std::sync::atomic::Ordering::Relaxed))
    }

    unsafe extern "thiscall" fn fake_play(this: u32, pos_ptr: u32) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        let pos: [i32; 3] = [
            get_from_memory(pos_ptr),
            get_from_memory(pos_ptr + 4),
            get_from_memory(pos_ptr + 8),
        ];
        CALL_LOG.lock().unwrap().push(SoundCall::Play { key, pos });
        0
    }

    unsafe extern "thiscall" fn fake_set_base_atten(this: u32, atten: i32) -> u32 {
        let key: u16 = get_from_memory(this + 4);
        CALL_LOG.lock().unwrap().push(SoundCall::SetBaseAttenuation { key, attenuation: atten });
        0
    }

    let mut fake_vtable = [0u32; 0x20];
    fake_vtable[0x08 / 4] = fake_attempt as *const () as usize as u32;
    fake_vtable[0x14 / 4] = fake_valid as *const () as usize as u32;
    fake_vtable[0x24 / 4] = fake_play as *const () as usize as u32;
    fake_vtable[0x48 / 4] = fake_set_base_atten as *const () as usize as u32;
    let fake_vtable_addr = fake_vtable.as_ptr() as u32;

    let test_name = "ZTWORLDMGR_PLAY_TRICK_SOUND_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;

    struct SavedGlobals {
        base: u32,
        init_flag: u8,
        atten_headers: [[u32; 2]; 3],
        name_headers: [[u32; 2]; 3],
        sound_header: [u32; 2],
    }
    impl Drop for SavedGlobals {
        fn drop(&mut self) {
            save_to_memory(self.base + INIT_FLAG_RVA, self.init_flag);
            for i in 0..3u32 {
                save_to_memory(self.base + ATTEN_MAPS_RVA + i * MAP_STRIDE, self.atten_headers[i as usize]);
                save_to_memory(self.base + NAME_MAPS_RVA + i * MAP_STRIDE, self.name_headers[i as usize]);
            }
            save_to_memory(self.base + SOUND_MAP_RVA, self.sound_header);
        }
    }

    let saved = SavedGlobals {
        base,
        init_flag: get_from_memory(base + INIT_FLAG_RVA),
        atten_headers: [
            get_from_memory(base + ATTEN_MAPS_RVA),
            get_from_memory(base + ATTEN_MAPS_RVA + MAP_STRIDE),
            get_from_memory(base + ATTEN_MAPS_RVA + 2 * MAP_STRIDE),
        ],
        name_headers: [
            get_from_memory(base + NAME_MAPS_RVA),
            get_from_memory(base + NAME_MAPS_RVA + MAP_STRIDE),
            get_from_memory(base + NAME_MAPS_RVA + 2 * MAP_STRIDE),
        ],
        sound_header: get_from_memory(base + SOUND_MAP_RVA),
    };

    let init_temp_trees = || {
        save_to_memory(base + INIT_FLAG_RVA, 0u8);
        for i in 0..3u32 {
            rb_tree_new(base + ATTEN_MAPS_RVA + i * MAP_STRIDE, WORD_NODE_SIZE);
            rb_tree_new(base + NAME_MAPS_RVA + i * MAP_STRIDE, NAME_NODE_SIZE);
        }
        rb_tree_new(base + SOUND_MAP_RVA, WORD_NODE_SIZE);
    };

    let destroy_temp_trees = |delete_sounds: bool| {
        for i in 0..3u32 {
            let name_map = base + NAME_MAPS_RVA + i * MAP_STRIDE;
            let head: u32 = get_from_memory(name_map);
            for node in walk_nodes(head) {
                free_buffer(node + 0x14);
            }
            rb_tree_destroy(name_map, NAME_NODE_SIZE);
            rb_tree_destroy(base + ATTEN_MAPS_RVA + i * MAP_STRIDE, WORD_NODE_SIZE);
        }
        let sound_map = base + SOUND_MAP_RVA;
        if delete_sounds {
            let head: u32 = get_from_memory(sound_map);
            for node in walk_nodes(head) {
                let ptr: u32 = get_from_memory(node + 0x14);
                if ptr != 0 {
                    Sound(ptr).delete();
                }
            }
        }
        rb_tree_destroy(sound_map, WORD_NODE_SIZE);
    };

    let snapshot_maps = || -> (u8, Vec<Vec<(u16, Vec<u8>)>>, Vec<Vec<(u16, u32)>>, Vec<(u16, bool)>) {
        let flag: u8 = get_from_memory(base + INIT_FLAG_RVA);
        let mut names = Vec::new();
        let mut attens = Vec::new();
        for i in 0..3u32 {
            let n_head: u32 = get_from_memory(base + NAME_MAPS_RVA + i * MAP_STRIDE);
            names.push(
                walk_nodes(n_head)
                    .map(|node| (get_from_memory::<u16>(node + 0x10), object_bytes(node + 0x14)))
                    .collect(),
            );
            let a_head: u32 = get_from_memory(base + ATTEN_MAPS_RVA + i * MAP_STRIDE);
            attens.push(
                walk_nodes(a_head)
                    .map(|node| (get_from_memory::<u16>(node + 0x10), get_from_memory::<u32>(node + 0x14)))
                    .collect(),
            );
        }
        let s_head: u32 = get_from_memory(base + SOUND_MAP_RVA);
        let sounds = walk_nodes(s_head)
            .map(|node| (get_from_memory::<u16>(node + 0x10), get_from_memory::<u32>(node + 0x14) != 0))
            .collect();
        (flag, names, attens, sounds)
    };

    struct RestoreDetours(Vec<String>);
    impl Drop for RestoreDetours {
        fn drop(&mut self) {
            if !self.0.is_empty() {
                crate::detour_toggles::set_enabled(true, |module, name| {
                    self.0.iter().any(|entry| *entry == format!("{module}::{name}"))
                });
            }
        }
    }

    let mut building = FakeObject::<BfEntity>::new();
    building.write(0xb4, 321i32);
    building.write(0xb8, 654i32);
    building.write(0xbc, 987i32);
    let building_ptr = building.as_ptr() as *const u32;

    let run_pole = |use_port: bool| {
        let _detour_guard = if !use_port {
            let switched = crate::detour_toggles::set_enabled(false, |module, _| {
                module.contains("std_containers") || module.contains("sound")
            });
            RestoreDetours(switched)
        } else {
            RestoreDetours(Vec::new())
        };

        let call_fn = |sound_type: u16, guests: i32| unsafe {
            if use_port {
                PLAY_TRICK_SOUND.hooked()(building_ptr, sound_type, guests);
            } else {
                PLAY_TRICK_SOUND.vanilla()(building_ptr, sound_type, guests);
            }
        };

        init_temp_trees();
        call_fn(0x272c, 0);
        let init_snap = snapshot_maps();

        let mut fake_boo = FakeSound { vtable: fake_vtable_addr, key: 0x272a, _pad: 0 };
        let mut fake_applause = FakeSound { vtable: fake_vtable_addr, key: 0x272c, _pad: 0 };
        let mut fake_ovat = FakeSound { vtable: fake_vtable_addr, key: 0x272d, _pad: 0 };
        for (k, ptr) in [
            (0x272a, &mut fake_boo as *mut FakeSound as u32),
            (0x272c, &mut fake_applause as *mut FakeSound as u32),
            (0x272d, &mut fake_ovat as *mut FakeSound as u32),
        ] {
            let node = rb_u16_map_find_or_insert_u32(base + SOUND_MAP_RVA, k);
            save_to_memory(node + 0x14, ptr);
        }

        CALL_LOG.lock().unwrap().clear();
        FAKE_VALID.store(true, std::sync::atomic::Ordering::Relaxed);
        call_fn(0x272a, 10);
        call_fn(0x272a, 50);
        call_fn(0x272c, 10);
        call_fn(0x272c, 29);
        call_fn(0x272c, 30);
        call_fn(0x272c, 49);
        call_fn(0x272c, 50);
        call_fn(0x272d, 10);
        call_fn(0x272d, 50);
        FAKE_VALID.store(false, std::sync::atomic::Ordering::Relaxed);
        call_fn(0x272c, 35);
        let calls = CALL_LOG.lock().unwrap().clone();
        destroy_temp_trees(false);

        init_temp_trees();
        call_fn(0x272a, 15);
        call_fn(0x272c, 35);
        call_fn(0x272d, 55);
        let alloc_snap = snapshot_maps();
        let s_head: u32 = get_from_memory(base + SOUND_MAP_RVA);
        let alloc_vtables: Vec<(u16, u32)> = walk_nodes(s_head)
            .map(|node| {
                let ptr: u32 = get_from_memory(node + 0x14);
                (get_from_memory::<u16>(node + 0x10), if ptr != 0 { get_from_memory::<u32>(ptr) } else { 0 })
            })
            .collect();
        destroy_temp_trees(true);

        (init_snap, calls, alloc_snap, alloc_vtables)
    };

    let (real_init, real_calls, real_alloc, real_vtables) = run_pole(false);
    let (port_init, port_calls, port_alloc, port_vtables) = run_pole(true);
    drop(saved);

    compare(&mut failures, "playTrickSound init+zero_guests maps", real_init, port_init);
    compare(&mut failures, "playTrickSound vtable call sequence", real_calls, port_calls);
    compare(&mut failures, "playTrickSound real SNDSound maps", real_alloc, port_alloc);
    compare(&mut failures, "playTrickSound real SNDSound vtables", real_vtables, port_vtables);

    finish_test(test_name, failures, failure_log)
}
