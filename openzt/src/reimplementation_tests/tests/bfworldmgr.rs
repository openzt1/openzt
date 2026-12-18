//! Compares `BFWorldMgr` & `ZTWorldMgr` Stages 1–3 ports (`types_and_lookups.rs`,
//! `membership_and_lifecycle.rs`, and `registries_and_shows.rs`) against real vanilla.
//!
//! - `BFWORLDMGR_DETOURS_ENABLED`: all 41 Stage 1–3 detours are installed.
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

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::ptr;

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfworldmgr::{
        ADD_ENTITY, ADD_TRANSIENT, ADD_TYPE, CLEAR, FIND_TYPES, GET_DEFAULT_TYPE, GET_ENTITY, GET_ENTITY_REVERSE, GET_TYPE, GET_UNIT,
        INIT_AFTER_LOAD, INIT_UNLOCKED_ENTITIES, REMOVE_ALL_ENTITIES, REMOVE_ALL_TYPES, REMOVE_ENTITY, REMOVE_TRANSIENT, SORT_TYPES,
        UNLOCK_ENTITY, VERIFY_ENTITY_0,
    },
    poolalloc::{ALLOCATE as POOLALLOC_ALLOCATE, DEALLOCATE as POOLALLOC_DEALLOCATE},
    ztapp::GET_APP,
    ztworldmgr::{
        ADD_TO_ALL_BUILDING_LISTS, ADD_TO_BUILDING_LIST, ADD_TO_GAWK_SCENERY_LIST, ADD_TO_OBJECT_LIST,
        FIND_NEAREST_UNSEEN_STARTING_SHOW, GET_ATTRACTIONS, GET_BUILDING_LIST, GET_GAWK_SCENERY, GET_GRANDSTANDS_UPKEEP,
        GET_NEED_FROM_INDEX, GET_NEED_INDEX, GET_NUM_SITES, GET_STAFF_LIST, INIT_BUILDING_MAP, PLAY_SHOW_SOUND,
        REMOVE_FROM_ALL_BUILDING_LISTS, REMOVE_FROM_BUILDING_LIST, REMOVE_FROM_GAWK_SCENERY_LIST, REMOVE_FROM_MEMBER_LISTS,
        REMOVE_FROM_OBJECT_LIST, SATISFIES, UPDATE_SHOW_ASSOCIATIONS,
    },
};
use tracing::error;
use windows::Win32::Globalization::{CompareStringA, CSTR_GREATER_THAN};

use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::{
    fake_object::{class, FakeObject},
    harness::{finish_test, write_success_line},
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
    let app = unsafe { GET_APP.original()() };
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

    let syn_vtable: [u32; 6] = [
        0,
        0,
        0,
        syn_dtor as *const () as u32,
        syn_load_data as *const () as u32,
        syn_get_class as *const () as u32,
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
    let p_node = vanilla_rbtree::rb_int_map_find_or_insert(fake_port.as_ptr() as u32 + 0xa4, 7777);
    save_to_memory(p_node + 0x14, 1i32);

    unsafe { INIT_UNLOCKED_ENTITIES.vanilla()(fake_real.as_ptr() as *const u32) };
    unsafe { INIT_UNLOCKED_ENTITIES.hooked()(fake_port.as_ptr() as *const u32) };
    compare(
        &mut failures,
        "initUnlockedEntities unlocked_map",
        read_rb_map_entries(fake_real.as_ptr() as u32 + 0xa4),
        read_rb_map_entries(fake_port.as_ptr() as u32 + 0xa4),
    );

    // 4. unlockEntity early-outs (id <= 0, and id already present in unlocked_map) — never touches user INI.
    let r_pre = vanilla_rbtree::rb_int_map_find_or_insert(fake_real.as_ptr() as u32 + 0xa4, 5555);
    save_to_memory(r_pre + 0x14, 1i32);
    let p_pre = vanilla_rbtree::rb_int_map_find_or_insert(fake_port.as_ptr() as u32 + 0xa4, 5555);
    save_to_memory(p_pre + 0x14, 1i32);

    for id in [0, -1, -42, 5555] {
        unsafe { UNLOCK_ENTITY.vanilla()(fake_real.as_ptr() as *const u32, id) };
        unsafe { UNLOCK_ENTITY.hooked()(fake_port.as_ptr() as *const u32, id) };
    }
    compare(
        &mut failures,
        "unlockEntity early-outs unlocked_map",
        read_rb_map_entries(fake_real.as_ptr() as u32 + 0xa4),
        read_rb_map_entries(fake_port.as_ptr() as u32 + 0xa4),
    );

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

const RVA_GAME_RNG: u32 = 0x0023_8060;
const RVA_BUILDING_MAP: u32 = 0x0023_9060;
const RVA_GRANDSTAND_KEY: u32 = 0x0023_9070;
const RVA_SATISFIERS: u32 = 0x0023_9080;
const RVA_GAWK_SCENERY_LIST: u32 = 0x0023_9098;
const RVA_OBJECT_LISTS_MAP: u32 = 0x0023_b0f0;
const RVA_CAST_ZTGUEST: u32 = 0x0023_8700;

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

fn read_all_satisfier_names(base: u32) -> Vec<Vec<u8>> {
    let addr = base + RVA_SATISFIERS;
    let mut cur: u32 = get_from_memory(addr);
    let end: u32 = get_from_memory(addr + 4);
    let mut out = Vec::new();
    while cur != end {
        out.push(object_bytes(cur));
        cur += 0xc;
    }
    out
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

    let base = get_module_base("zoo.exe") as u32;
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let need_names = read_all_satisfier_names(base);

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
    if let Some(&b) = live_buildings.first() {
        let snapshot_membership = |building: u32| -> Vec<bool> {
            need_names
                .iter()
                .map(|n| {
                    let s = VanillaString::from_bytes(n);
                    low_byte_bool(unsafe { SATISFIES.vanilla()(building as i32, s.as_ptr() as *const i8, ptr::null()) })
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
        let saved_lists: Vec<(Vec<u8>, Vec<u32>)> = need_names
            .iter()
            .map(|n| {
                let key = VanillaString::from_bytes(n);
                let mut l = unsafe { alloc_temp_list() };
                unsafe { GET_BUILDING_LIST.vanilla()(world_ptr, key.as_ptr() as *const i32, &mut l as *mut u32 as *const i32) };
                let vals = read_list_values(l);
                free_temp_list(l);
                (n.clone(), vals)
            })
            .collect();

        let r_init = low_byte_bool(unsafe { INIT_BUILDING_MAP.vanilla()() });
        let r_map_size: u32 = get_from_memory(base + RVA_BUILDING_MAP + 4);
        let p_init = low_byte_bool(unsafe { INIT_BUILDING_MAP.hooked()() });
        let p_map_size: u32 = get_from_memory(base + RVA_BUILDING_MAP + 4);

        compare(&mut failures, "initBuildingMap return", r_init, p_init);
        compare(&mut failures, "initBuildingMap map_size", r_map_size, p_map_size);

        // Restore all lists so the live zoo stays untouched for subsequent tests.
        for (name, vals) in &saved_lists {
            if let Some(node) = vanilla_rbtree::rb_string_map_find(base + RVA_BUILDING_MAP, name) {
                let sentinel: u32 = get_from_memory(node + 0x1c);
                for &v in vals {
                    vanilla_list::push_back(sentinel, v);
                }
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztworldmgr_gawk_object_shows_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTWORLDMGR_GAWK_OBJECT_SHOWS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let base = get_module_base("zoo.exe") as u32;
    let world = globals().ztworldmgr();
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;

    // 1. getGawkScenery
    {
        let mut real_list = unsafe { alloc_temp_list() };
        let mut port_list = unsafe { alloc_temp_list() };
        unsafe { GET_GAWK_SCENERY.vanilla()(world_ptr, &mut real_list as *mut u32 as *const i32) };
        unsafe { GET_GAWK_SCENERY.hooked()(world_ptr, &mut port_list as *mut u32 as *const i32) };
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

        let gawk_sentinel: u32 = get_from_memory(base + RVA_GAWK_SCENERY_LIST);
        let orig_gawk = read_list_values(gawk_sentinel);
        if let Some(&scenery) = orig_gawk.first() {
            let r_rem = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.vanilla()(scenery as *const i32) });
            let r_after_rem = read_list_values(gawk_sentinel);
            let r_add = unsafe { ADD_TO_GAWK_SCENERY_LIST.vanilla()(scenery as i32) };
            let r_after_add = read_list_values(gawk_sentinel);

            // Restore exact original order before port pass.
            vanilla_list::clear(gawk_sentinel);
            for &v in &orig_gawk {
                vanilla_list::push_back(gawk_sentinel, v);
            }

            let p_rem = low_byte_bool(unsafe { REMOVE_FROM_GAWK_SCENERY_LIST.hooked()(scenery as *const i32) });
            let p_after_rem = read_list_values(gawk_sentinel);
            let p_add = unsafe { ADD_TO_GAWK_SCENERY_LIST.hooked()(scenery as i32) };
            let p_after_add = read_list_values(gawk_sentinel);

            // Restore exact original order after test.
            vanilla_list::clear(gawk_sentinel);
            for &v in &orig_gawk {
                vanilla_list::push_back(gawk_sentinel, v);
            }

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
            snaps.push(read_object_list_vec(base, key_bytes));
            add(202);
            add(303);
            snaps.push(read_object_list_vec(base, key_bytes));
            rem(202);
            snaps.push(read_object_list_vec(base, key_bytes));
            rem(999);
            snaps.push(read_object_list_vec(base, key_bytes));
            rem(101);
            snaps.push(read_object_list_vec(base, key_bytes));
            rem(303);
            snaps.push(read_object_list_vec(base, key_bytes));
            snaps
        };

        let real_snaps = run_seq(false);
        let port_snaps = run_seq(true);
        compare(&mut failures, "objectList add/remove sequence", real_snaps, port_snaps);
    }

    // 4. getGrandstandsUpkeep for show ids 0..=5.
    for show_id in 0..=5i16 {
        let real = unsafe { GET_GRANDSTANDS_UPKEEP.vanilla()(world_ptr, show_id) };
        let port = unsafe { GET_GRANDSTANDS_UPKEEP.hooked()(world_ptr, show_id) };
        compare(&mut failures, &format!("getGrandstandsUpkeep({show_id})"), real.to_bits(), port.to_bits());
    }

    // 5. updateShowAssociations: snapshot grandstand +0x1c4 show_id, compare vanilla vs hooked, restore.
    {
        let gs_key_bytes = object_bytes(base + RVA_GRANDSTAND_KEY);
        let grandstands: Vec<u32> = vanilla_rbtree::rb_string_map_find(base + RVA_BUILDING_MAP, &gs_key_bytes)
            .map(|node| read_list_values(get_from_memory::<u32>(node + 0x1c)))
            .unwrap_or_default();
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
