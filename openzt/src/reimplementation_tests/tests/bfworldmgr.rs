//! Compares `BFWorldMgr`'s Stage 1 & Stage 2 ports (`types_and_lookups.rs` and
//! `membership_and_lifecycle.rs`) against real vanilla.
//!
//! - `BFWORLDMGR_DETOURS_ENABLED`: all 19 Stage 1 + Stage 2 detours are installed.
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
};
use tracing::error;
use windows::Win32::Globalization::{CompareStringA, CSTR_GREATER_THAN};

use crate::globals::globals;
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::{
    fake_object::{class, FakeObject},
    harness::{finish_test, write_success_line},
};
use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory};
use crate::vanilla_rbtree;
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
