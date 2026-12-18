//! Compares `BFWorldMgr`'s Stage 1 type-registry and entity/unit lookup ports
//! (`openzt/src/ztworld/mgr/types_and_lookups.rs`) against real vanilla.
//!
//! - `BFWORLDMGR_DETOURS_ENABLED`: all 10 Stage 1 detours are installed.
//! - `BFWORLDMGR_LOOKUPS_LIVE`: compares `.vanilla()` vs `.hooked()` on the live `GLOBAL_ZTWorldMgr`
//!   for `getType`, `getDefaultType`, `findTypes`, `getUnit`, `getEntity`, `getEntityReverse`, and
//!   `verifyEntity`.
//! - `BFWORLDMGR_TYPES_MUTATORS_LIVE`: compares `.vanilla()` vs `.hooked()` on standalone
//!   `FakeObject::<class::ZtWorldMgr>` instances for `sortTypes` (over real live `BFEntityType*`
//!   entries), `addType` (including multiple `PoolAlloc` vector reallocations), and `removeAllTypes`.

use std::cell::Cell;
use std::io::Write;
use std::ptr;

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfworldmgr::{
        ADD_TYPE, FIND_TYPES, GET_DEFAULT_TYPE, GET_ENTITY, GET_ENTITY_REVERSE, GET_TYPE, GET_UNIT, REMOVE_ALL_TYPES, SORT_TYPES,
        VERIFY_ENTITY_0,
    },
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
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
use crate::util::{function_at, get_from_memory, save_to_memory};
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
