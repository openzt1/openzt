//! Real-vs-port tests for `resource_manager::vanilla_lookup`: the name hash, the `BFResource::find` listings and the
//! `attempt`/`prepare` lookups against the game's own `BFResourceMgr`.

use std::{ffi::CString, io::Write};

use openzt_detour::generated::{
    bfresource::{ATTEMPT, FIND_0, FIND_1, PREPARE},
    bfresourcemgr::MAKE_NAME,
    msvc_std_tree20::DESTROY as TREE20_DESTROY,
};
use tracing::error;

use crate::{
    globals::get_module_base,
    reimplementation_tests::harness::write_success_line,
    resource_manager::vanilla_lookup,
    util::{get_from_memory, low_byte_bool, save_to_memory},
    vanilla_rbtree::{rb_validate, set_members},
    vanilla_string::c_string_bytes,
};

const NAME_BUFFER_RVA: u32 = 0x0023_8a98;
const NAME_HASH_RVA: u32 = 0x0023_8a94;

fn finish_test(failure_log: &mut Option<std::fs::File>, test_name: &str, failures: &[String]) -> bool {
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        return false;
    }
    for message in failures {
        error!("{}: {}", test_name, message);
    }
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, failures.join("; ")).as_bytes());
    }
    true
}

fn text(address: u32) -> String {
    String::from_utf8_lossy(&c_string_bytes(address)).into_owned()
}

pub(crate) fn run_make_name_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFRESOURCEMGR_MAKE_NAME";
    let mut failures = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let (buffer, hash) = (base + NAME_BUFFER_RVA, base + NAME_HASH_RVA);

    let names: [Vec<u8>; 7] = [
        b"Animals\\LION/Lion.AI".to_vec(),
        b"a".to_vec(),
        b"Mixed Case [1]_^`{|}~.CFG".to_vec(),
        b"caf\xe9\\\x80\xff.cfg".to_vec(),
        Vec::new(),
        vec![b'Q'; 0x103],
        vec![b'Q'; 0x104],
    ];
    for name in &names {
        let name_c = CString::new(name.clone()).unwrap();
        let run = |port: bool| {
            for offset in 0..0x104 {
                save_to_memory(buffer + offset, 0xa5u8);
            }
            save_to_memory(hash, 0xdead_beefu32);
            let accepted = if port {
                vanilla_lookup::make_name(name_c.as_ptr() as u32)
            } else {
                low_byte_bool(unsafe { MAKE_NAME.vanilla()(name_c.as_ptr()) })
            };
            let bytes: Vec<u8> = (0..0x104).map(|offset| get_from_memory::<u8>(buffer + offset)).collect();
            (accepted, bytes, get_from_memory::<u32>(hash))
        };
        let (real, port) = (run(false), run(true));
        if real != port {
            failures.push(format!("{name:?}: vanilla accepted {} hash {:#x}, port accepted {} hash {:#x}", real.0, real.2, port.0, port.2));
        }
    }
    finish_test(failure_log, test_name, &failures)
}


/// The name pointers and size word of a listing built in place, freeing it.
fn take_listing(build: impl FnOnce(*mut u32), failures: &mut Vec<String>, what: &str) -> (Vec<u32>, u32) {
    let mut set = Box::new([0u32; 3]);
    build(set.as_mut_ptr());
    let head = set[0];
    let names: Vec<u32> = set_members(head).collect();
    if let Err(reason) = rb_validate(set.as_ptr() as u32) {
        failures.push(format!("{what}: invalid tree: {reason}"));
    }
    let size = set[1];
    unsafe { TREE20_DESTROY.vanilla()(set.as_ptr()) };
    (names, size)
}

pub(crate) fn run_find_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFRESOURCE_FIND";
    let mut failures = Vec::new();
    let mut counts = Vec::new();

    let queries: [(Option<&str>, &str); 7] = [
        (Some("items"), ".cfg"),
        (Some("animals"), ".ai"),
        (Some("scenery"), ".ani"),
        (Some("openzt_no_such_folder"), ".cfg"),
        (None, ".cfg"),
        (None, ".scn"),
        (None, ".openzt_no_such_suffix"),
    ];
    for (prefix, suffix) in queries {
        let what = format!("find({prefix:?}, {suffix:?})");
        let prefix_c = prefix.map(|prefix| CString::new(prefix).unwrap());
        let suffix_c = CString::new(suffix).unwrap();
        let prefix_address = prefix_c.as_ref().map(|prefix| prefix.as_ptr() as u32);
        let suffix_address = suffix_c.as_ptr() as u32;

        let real = take_listing(
            |set| unsafe {
                match prefix_address {
                    Some(prefix) => FIND_0.vanilla()(set as *const _, prefix, suffix_address),
                    None => FIND_1.vanilla()(set as *const _, suffix_address),
                };
            },
            &mut failures,
            &what,
        );
        let port = take_listing(|set| vanilla_lookup::find(set as u32, prefix_address, suffix_address), &mut failures, &what);
        counts.push(real.0.len());
        if real != port {
            failures.push(format!("{what}: vanilla listed {} (size {}), port listed {} (size {})", real.0.len(), real.1, port.0.len(), port.1));
        }
    }
    // The listings of shipped files (`items/*.cfg`, `*.cfg`, `*.scn`) have to list something for the comparison to mean
    // anything.
    if [counts[0], counts[4], counts[5]].contains(&0) {
        failures.push(format!("a listing of shipped files is empty: {counts:?}"));
    }
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("=== {test_name} coverage: listed={counts:?} ===\n").as_bytes());
    }
    finish_test(failure_log, test_name, &failures)
}


#[derive(Clone, Copy)]
enum Lookup {
    Attempt,
    Prepare,
}

/// The handle one side leaves in an empty slot, and what it returns.
fn look_up(lookup: Lookup, port: bool, name: u32) -> (bool, u32) {
    let mut slot = 0u32;
    let slot_address = &mut slot as *mut u32;
    let returned = unsafe {
        match (lookup, port) {
            (Lookup::Attempt, true) => vanilla_lookup::attempt(slot_address as u32, name),
            (Lookup::Attempt, false) => ATTEMPT.vanilla()(slot_address as *const u32, name as *const i8),
            (Lookup::Prepare, true) => vanilla_lookup::prepare(slot_address as u32, name),
            (Lookup::Prepare, false) => PREPARE.vanilla()(slot_address as *const u32, name as *const u8),
        }
    };
    (returned, unsafe { slot_address.read_volatile() })
}

/// `count` names listed under the suffix `.cfg`, after the first `skip`.
fn sample_names(skip: usize, count: usize) -> Vec<CString> {
    let suffix_c = CString::new(".cfg").unwrap();
    let mut set = Box::new([0u32; 3]);
    vanilla_lookup::find(set.as_mut_ptr() as u32, None, suffix_c.as_ptr() as u32);
    let names = set_members(set[0]).skip(skip).take(count).map(|name| CString::new(c_string_bytes(name)).unwrap()).collect();
    unsafe { TREE20_DESTROY.vanilla()(set.as_ptr()) };
    names
}

pub(crate) fn run_attempt_prepare_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFRESOURCE_ATTEMPT_PREPARE";
    let mut failures = Vec::new();
    let map = vanilla_lookup::instance() + 0xc;

    // Real files, with each side in turn being the one that fills the entry.
    for (lookup, skip) in [(Lookup::Attempt, 0), (Lookup::Prepare, 200)] {
        let names = sample_names(skip, 8);
        if names.len() < 8 {
            failures.push(format!("only {} files to look up after {skip}", names.len()));
        }
        for (index, name) in names.iter().enumerate() {
            let address = name.as_ptr() as u32;
            let port_first = index % 2 == 0;
            let first = look_up(lookup, port_first, address);
            let refs_after_first = if first.1 != 0 { get_from_memory::<u32>(first.1) } else { 0 };
            let second = look_up(lookup, !port_first, address);
            let what = format!("{:?} (port first: {port_first})", name);
            if first != second || !first.0 {
                failures.push(format!("{what}: first {first:x?}, second {second:x?}"));
                continue;
            }
            let entry = first.1;
            let refs = get_from_memory::<u32>(entry);
            if refs != refs_after_first + 1 {
                failures.push(format!("{what}: holder count {refs_after_first} became {refs}"));
            }
            let stored = text(get_from_memory(entry + 8));
            if !stored.eq_ignore_ascii_case(&name.to_string_lossy()) {
                failures.push(format!("{what}: entry is named {stored:?}"));
            }
            let filled = match lookup {
                Lookup::Attempt => get_from_memory::<u32>(entry + 0xc) != 0 && get_from_memory::<u32>(entry + 0x10) != 0,
                Lookup::Prepare => get_from_memory::<u32>(entry + 4) != 0,
            };
            if !filled {
                failures.push(format!("{what}: the entry was not filled"));
            }
        }
    }

    // Missing files: the port adds the entries, and vanilla finds them again without adding any.
    let before = get_from_memory::<u32>(map + 4);
    let missing: Vec<CString> = (0..40).map(|index| CString::new(format!("openzt_lookup/missing_{index}.cfg")).unwrap()).collect();
    for name in &missing {
        let address = name.as_ptr() as u32;
        let port = look_up(Lookup::Attempt, true, address);
        let size = get_from_memory::<u32>(map + 4);
        let real = look_up(Lookup::Attempt, false, address);
        let real_size = get_from_memory::<u32>(map + 4);
        if port != (false, 0) || real != (false, 0) || size != real_size {
            failures.push(format!("{name:?}: port {port:?} map {size}, vanilla {real:?} map {real_size}"));
        }
        for side in [true, false] {
            let result = look_up(Lookup::Prepare, side, address);
            if result != (false, 0) {
                failures.push(format!("{name:?}: prepare (port: {side}) returned {result:?}"));
            }
        }
    }
    let grown = get_from_memory::<u32>(map + 4) - before;
    if grown > missing.len() as u32 || grown == 0 {
        failures.push(format!("the entry map grew by {grown} over {} missing names", missing.len()));
    }
    if let Err(reason) = rb_validate(map) {
        failures.push(format!("entry map: {reason}"));
    }

    for name in [CString::new("").unwrap(), CString::new(vec![b'x'; 0x104]).unwrap()] {
        for lookup in [Lookup::Attempt, Lookup::Prepare] {
            for port in [true, false] {
                let result = look_up(lookup, port, name.as_ptr() as u32);
                if result != (false, 0) {
                    failures.push(format!("refused name of length {}: {result:?}", name.as_bytes().len()));
                }
            }
        }
    }
    finish_test(failure_log, test_name, &failures)
}

/// Live real-vs-port comparison test for Stage 12 (`openzt/src/bfresource.rs`):
/// `BFResourceHashKey`, `BFResourcePtr`/`BFResource` helpers, `BFResourceDir`, `BFResourceZip`,
/// and `ZLibBuffer`/`ZLibControl`.
pub(crate) fn run_stage12_resource_io_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::c_void;

    use openzt_detour::generated::{
        bfresource::{RELEASE_1, SET_HANDLE_0X40C495, SET_HANDLE_4, SET_HANDLE_5},
        bfresourcedir::{FIND_0 as DIR_FIND_0, FIND_1 as DIR_FIND_1, FIND_FILE, LOAD as DIR_LOAD, VALID as DIR_VALID},
        bfresourceptr::{
            ALLOCATE, ASSIGN_0X406B5D, ASSIGN_0X41E604, ASSIGN_0X4AB9EC, ASSIGN_0X4ABAC5, ASSIGN_0X4ABC65, ASSIGN_0X4ABFEC, ASSIGN_0X4AC036,
            ASSIGN_0X4B3199, ASSIGN_0X4C672B, ASSIGN_0X4C679F, COPY_CTOR_0X406B44, DEALLOCATE, RELEASE_0X4AB9D9, RESET_0X41E5FB, RESET_0X4AB9E3,
            RESET_0X4ABABC, RESET_0X4ABC5C, RESET_0X4ABFE3, RESET_0X4AC02D, RESET_0X4B3190, RESET_0X4C6722, RESET_0X4C6796,
        },
        bfresourcezip::{FIND_0 as ZIP_FIND_0, FIND_1 as ZIP_FIND_1, FIND_OFFSET, LOAD as ZIP_LOAD, VALID as ZIP_VALID},
        standalone::OPERATOR_DELETE,
        zlibbuffer::ALLOCATE as ZLIB_BUF_ALLOCATE,
    };

    use crate::bfresource::{
        self, bf_resource_dir_valid, bf_resource_hash_key, bf_resource_ptr_deallocate, BFRESOURCE_HASH_KEY_LOCAL, ZLIB_GET_BUFFER_LOCAL,
        ZLIB_Z_BUFFER_ALLOC_LOCAL,
    };

    let test_name = "BFRESOURCE_STAGE12_LIVE";
    let mut failures = Vec::new();

    // 1. Verify all 41 Stage 12 detours are enabled.
    let status = bfresource::detour_status();
    if status.len() != 41 {
        failures.push(format!("expected 41 bfresource detours, got {}", status.len()));
    }
    for (name, enabled) in &status {
        if !enabled {
            failures.push(format!("bfresource detour {name} is not enabled"));
        }
    }

    // 2. BFResourceHashKey (0x00403802).
    let samples: &[&[u8]] = &[b"", b"a", b"animals/lion/lion.ai", b"items/food.cfg", b"\x00\xff\x80\x7f123456789"];
    for &sample in samples {
        let ptr = sample.as_ptr();
        let len = sample.len() as u32;
        let van = unsafe { BFRESOURCE_HASH_KEY_LOCAL.vanilla()(ptr, len) };
        let port = bf_resource_hash_key(ptr as u32, len);
        let hooked = unsafe { BFRESOURCE_HASH_KEY_LOCAL.hooked()(ptr, len) };
        if van != port || van != hooked {
            failures.push(format!("BFResourceHashKey({sample:?}): van={van:#x} port={port:#x} hooked={hooked:#x}"));
        }
    }
    let null_van = unsafe { BFRESOURCE_HASH_KEY_LOCAL.vanilla()(std::ptr::null(), 5) };
    let null_hooked = unsafe { BFRESOURCE_HASH_KEY_LOCAL.hooked()(std::ptr::null(), 5) };
    if null_van != 0 || null_hooked != 0 {
        failures.push(format!("BFResourceHashKey(null): van={null_van:#x} hooked={null_hooked:#x}"));
    }

    // 3. BFResourcePtr::allocate / deallocate.
    {
        let mut a = [0u32; 5];
        let mut b = [0u32; 5];
        unsafe {
            ALLOCATE.vanilla()(a.as_mut_ptr(), 37);
            ALLOCATE.hooked()(b.as_mut_ptr(), 37);
        }
        if a[4] != b[4] || a[4] != 37 || a[3] == 0 || b[3] == 0 {
            failures.push(format!("BFResourcePtr::allocate mismatch: van={a:?} hooked={b:?}"));
        } else {
            let van_nul = get_from_memory::<u8>(a[3] + 37);
            let hooked_nul = get_from_memory::<u8>(b[3] + 37);
            if van_nul != 0 || hooked_nul != 0 {
                failures.push(format!("BFResourcePtr::allocate NUL mismatch: van={van_nul} hooked={hooked_nul}"));
            }
        }
        unsafe {
            DEALLOCATE.vanilla()(a.as_mut_ptr());
            DEALLOCATE.hooked()(b.as_mut_ptr());
        }
        if a[3] != 0 || a[4] != 0 || b[3] != 0 || b[4] != 0 {
            failures.push(format!("BFResourcePtr::deallocate mismatch: van={a:?} hooked={b:?}"));
        }
    }

    // 4. BFResourcePtr / BFResource handle helpers (copy_ctor, release_0x4ab9d9, release_1, setHandle, reset/assign clones).
    {
        let dummy_zip = CString::new("zip:__stage12_dummy__").unwrap();
        let dummy_name = CString::new("__stage12_dummy__").unwrap();
        let mut dummy_res = [10u32, dummy_zip.as_ptr() as u32, dummy_name.as_ptr() as u32, 0, 0];
        let res_ptr = dummy_res.as_mut_ptr() as u32;

        // copy_ctor_0x406b44
        let src = [res_ptr];
        let mut dst_v = [0xdead_beefu32];
        let mut dst_h = [0xdead_beefu32];
        dummy_res[0] = 10;
        let rv = unsafe { COPY_CTOR_0X406B44.vanilla()(dst_v.as_mut_ptr(), src.as_ptr() as *const i32) as u32 };
        let refs_v = dummy_res[0];
        dummy_res[0] = 10;
        let rh = unsafe { COPY_CTOR_0X406B44.hooked()(dst_h.as_mut_ptr(), src.as_ptr() as *const i32) as u32 };
        let refs_h = dummy_res[0];
        if rv != dst_v.as_ptr() as u32 || rh != dst_h.as_ptr() as u32 || dst_v[0] != res_ptr || dst_h[0] != res_ptr || refs_v != refs_h {
            failures.push(format!("copy_ctor_0x406b44 mismatch: refs {refs_v} vs {refs_h}"));
        }

        // release_0x4ab9d9
        let mut r_v = [res_ptr, 0x11, 0x22];
        let mut r_h = [res_ptr, 0x11, 0x22];
        dummy_res[0] = 10;
        unsafe { RELEASE_0X4AB9D9.vanilla()(r_v.as_mut_ptr()) };
        let refs_v = dummy_res[0];
        dummy_res[0] = 10;
        unsafe { RELEASE_0X4AB9D9.hooked()(r_h.as_mut_ptr()) };
        let refs_h = dummy_res[0];
        if r_v != [0, 0, 0] || r_h != [0, 0, 0] || refs_v != refs_h {
            failures.push(format!("release_0x4ab9d9 mismatch: van={r_v:?}({refs_v}) hooked={r_h:?}({refs_h})"));
        }

        // All assign_* / setHandle_* functions
        let assign_fns: [(&str, unsafe extern "thiscall" fn(*const u32, *const i32), unsafe extern "thiscall" fn(*const u32, *const i32)); 11] = unsafe {
            [
                ("ASSIGN_0X406B5D", ASSIGN_0X406B5D.vanilla(), ASSIGN_0X406B5D.hooked()),
                ("SET_HANDLE_0X40C495", SET_HANDLE_0X40C495.vanilla(), SET_HANDLE_0X40C495.hooked()),
                ("ASSIGN_0X41E604", ASSIGN_0X41E604.vanilla(), ASSIGN_0X41E604.hooked()),
                ("ASSIGN_0X4AB9EC", ASSIGN_0X4AB9EC.vanilla(), ASSIGN_0X4AB9EC.hooked()),
                ("ASSIGN_0X4ABAC5", ASSIGN_0X4ABAC5.vanilla(), ASSIGN_0X4ABAC5.hooked()),
                ("ASSIGN_0X4ABC65", ASSIGN_0X4ABC65.vanilla(), ASSIGN_0X4ABC65.hooked()),
                ("ASSIGN_0X4ABFEC", ASSIGN_0X4ABFEC.vanilla(), ASSIGN_0X4ABFEC.hooked()),
                ("ASSIGN_0X4AC036", ASSIGN_0X4AC036.vanilla(), ASSIGN_0X4AC036.hooked()),
                ("ASSIGN_0X4B3199", ASSIGN_0X4B3199.vanilla(), ASSIGN_0X4B3199.hooked()),
                ("ASSIGN_0X4C672B", ASSIGN_0X4C672B.vanilla(), ASSIGN_0X4C672B.hooked()),
                ("ASSIGN_0X4C679F", ASSIGN_0X4C679F.vanilla(), ASSIGN_0X4C679F.hooked()),
            ]
        };
        for (name, van_fn, hook_fn) in assign_fns {
            let mut sv = [0u32];
            let mut sh = [0u32];
            dummy_res[0] = 10;
            unsafe { van_fn(sv.as_mut_ptr(), res_ptr as *const i32) };
            let rv = dummy_res[0];
            dummy_res[0] = 10;
            unsafe { hook_fn(sh.as_mut_ptr(), res_ptr as *const i32) };
            let rh = dummy_res[0];
            if sv[0] != res_ptr || sh[0] != res_ptr || rv != rh {
                failures.push(format!("{name}: van=({:#x},{rv}) hooked=({:#x},{rh})", sv[0], sh[0]));
            }
        }
        let set_handle_u32_fns = unsafe {
            [
                ("SET_HANDLE_4", SET_HANDLE_4.vanilla(), SET_HANDLE_4.hooked()),
                ("SET_HANDLE_5", SET_HANDLE_5.vanilla(), SET_HANDLE_5.hooked()),
            ]
        };
        for (name, van_fn, hook_fn) in set_handle_u32_fns {
            let mut sv = [0u32];
            let mut sh = [0u32];
            dummy_res[0] = 10;
            unsafe { van_fn(sv.as_mut_ptr(), res_ptr as *const u32) };
            let rv = dummy_res[0];
            dummy_res[0] = 10;
            unsafe { hook_fn(sh.as_mut_ptr(), res_ptr as *const u32) };
            let rh = dummy_res[0];
            if sv[0] != res_ptr || sh[0] != res_ptr || rv != rh {
                failures.push(format!("{name}: van=({:#x},{rv}) hooked=({:#x},{rh})", sv[0], sh[0]));
            }
        }

        // All reset_* / RELEASE_1 functions
        let reset_fns: [(&str, unsafe extern "fastcall" fn(*const c_void), unsafe extern "fastcall" fn(*const c_void)); 10] = unsafe {
            [
                ("RELEASE_1", RELEASE_1.vanilla(), RELEASE_1.hooked()),
                ("RESET_0X41E5FB", RESET_0X41E5FB.vanilla(), RESET_0X41E5FB.hooked()),
                ("RESET_0X4AB9E3", RESET_0X4AB9E3.vanilla(), RESET_0X4AB9E3.hooked()),
                ("RESET_0X4ABABC", RESET_0X4ABABC.vanilla(), RESET_0X4ABABC.hooked()),
                ("RESET_0X4ABC5C", RESET_0X4ABC5C.vanilla(), RESET_0X4ABC5C.hooked()),
                ("RESET_0X4ABFE3", RESET_0X4ABFE3.vanilla(), RESET_0X4ABFE3.hooked()),
                ("RESET_0X4AC02D", RESET_0X4AC02D.vanilla(), RESET_0X4AC02D.hooked()),
                ("RESET_0X4B3190", RESET_0X4B3190.vanilla(), RESET_0X4B3190.hooked()),
                ("RESET_0X4C6722", RESET_0X4C6722.vanilla(), RESET_0X4C6722.hooked()),
                ("RESET_0X4C6796", RESET_0X4C6796.vanilla(), RESET_0X4C6796.hooked()),
            ]
        };
        for (name, van_fn, hook_fn) in reset_fns {
            let mut sv = [res_ptr];
            let mut sh = [res_ptr];
            dummy_res[0] = 10;
            unsafe { van_fn(sv.as_mut_ptr() as *const c_void) };
            let rv = dummy_res[0];
            dummy_res[0] = 10;
            unsafe { hook_fn(sh.as_mut_ptr() as *const c_void) };
            let rh = dummy_res[0];
            if sv[0] != 0 || sh[0] != 0 || rv != rh {
                failures.push(format!("{name}: van=({:#x},{rv}) hooked=({:#x},{rh})", sv[0], sh[0]));
            }
        }
    }

    // 5. BFResourceDir and BFResourceZip live lookups and byte-for-byte loads.
    let manager = vanilla_lookup::instance();
    let arr_start = get_from_memory::<u32>(manager);
    let arr_end = get_from_memory::<u32>(manager + 4);
    let count = (arr_end.wrapping_sub(arr_start) as i32) >> 2;

    let mut tested_dir = false;
    let mut tested_zip_load = 0usize;
    let cfg_c = CString::new(".cfg").unwrap();
    let items_c = CString::new("items").unwrap();
    let empty_c = CString::new("").unwrap();

    for idx in 0..count.max(0) as u32 {
        let obj = get_from_memory::<u32>(arr_start + idx * 4);
        let vtable = get_from_memory::<u32>(obj);

        if vtable == 0x0063_0aec && !tested_dir {
            tested_dir = true;
            let van_valid = unsafe { DIR_VALID.vanilla()(obj as *const u32) } != 0;
            let port_valid = bf_resource_dir_valid(obj);
            if van_valid != port_valid {
                failures.push(format!("BFResourceDir::valid: van={van_valid} port={port_valid}"));
            }

            let van_list1 = take_listing(|set| unsafe { DIR_FIND_1.vanilla()(obj as *const u32, set as *const i8, cfg_c.as_ptr()); }, &mut failures, "dir::find_1(.cfg)");
            let hook_list1 = take_listing(|set| unsafe { DIR_FIND_1.hooked()(obj as *const u32, set as *const i8, cfg_c.as_ptr()); }, &mut failures, "dir::find_1(.cfg)");
            if van_list1 != hook_list1 {
                failures.push(format!("BFResourceDir::find_1(.cfg) mismatch: {} vs {}", van_list1.0.len(), hook_list1.0.len()));
            }

            let van_list0 = take_listing(
                |set| unsafe { DIR_FIND_0.vanilla()(obj as *const u32, set as *const i32, items_c.as_ptr() as *const u8, cfg_c.as_ptr() as *const u8); },
                &mut failures,
                "dir::find_0(items,.cfg)",
            );
            let hook_list0 = take_listing(
                |set| unsafe { DIR_FIND_0.hooked()(obj as *const u32, set as *const i32, items_c.as_ptr() as *const u8, cfg_c.as_ptr() as *const u8); },
                &mut failures,
                "dir::find_0(items,.cfg)",
            );
            if van_list0 != hook_list0 {
                failures.push(format!("BFResourceDir::find_0(items,.cfg) mismatch: {} vs {}", van_list0.0.len(), hook_list0.0.len()));
            }

            // Pick a file from this dir if any exists and compare findFile + load.
            let dir_files = take_listing(|set| unsafe { DIR_FIND_1.vanilla()(obj as *const u32, set as *const i8, empty_c.as_ptr()); }, &mut failures, "dir::index");
            if let Some(&first_name_ptr) = dir_files.0.first() {
                let name_bytes = c_string_bytes(first_name_ptr);
                let hash = bf_resource_hash_key(first_name_ptr, name_bytes.len() as u32);
                let mut rp_v = [0u32, 0, first_name_ptr, 0, 0];
                let mut rp_h = [0u32, 0, first_name_ptr, 0, 0];

                let ff_v = unsafe { FIND_FILE.vanilla()(obj as *const u32, rp_v.as_ptr() as i32, hash) as u32 };
                let ff_h = unsafe { FIND_FILE.hooked()(obj as *const u32, rp_h.as_ptr() as i32, hash) as u32 };
                if ff_v != ff_h {
                    failures.push(format!("BFResourceDir::findFile mismatch: van={ff_v:#x} hooked={ff_h:#x}"));
                }

                let ok_v = unsafe { DIR_LOAD.vanilla()(obj as *const u32, rp_v.as_ptr(), hash) };
                let ok_h = unsafe { DIR_LOAD.hooked()(obj as *const u32, rp_h.as_ptr(), hash) };
                let bytes_v = if ok_v && rp_v[3] != 0 {
                    unsafe { std::slice::from_raw_parts(rp_v[3] as *const u8, rp_v[4] as usize).to_vec() }
                } else {
                    Vec::new()
                };
                let bytes_h = if ok_h && rp_h[3] != 0 {
                    unsafe { std::slice::from_raw_parts(rp_h[3] as *const u8, rp_h[4] as usize).to_vec() }
                } else {
                    Vec::new()
                };
                if ok_v != ok_h || rp_v[1] != rp_h[1] || rp_v[2] != rp_h[2] || rp_v[4] != rp_h[4] || bytes_v != bytes_h {
                    failures.push(format!("BFResourceDir::load mismatch: ok=({ok_v},{ok_h}) len=({},{})", bytes_v.len(), bytes_h.len()));
                }
                bf_resource_ptr_deallocate(rp_v.as_mut_ptr() as u32);
                bf_resource_ptr_deallocate(rp_h.as_mut_ptr() as u32);
            }
        } else if vtable == 0x0063_0b0c && tested_zip_load < 3 {
            let van_valid = unsafe { ZIP_VALID.vanilla()(obj as *const u32) };
            let hook_valid = unsafe { ZIP_VALID.hooked()(obj as *const u32) };
            if van_valid != hook_valid {
                failures.push(format!("BFResourceZip::valid: van={van_valid} hooked={hook_valid}"));
            }

            let van_list1 = take_listing(|set| unsafe { ZIP_FIND_1.vanilla()(obj as *const u32, set as *const i8, cfg_c.as_ptr()); }, &mut failures, "zip::find_1(.cfg)");
            let hook_list1 = take_listing(|set| unsafe { ZIP_FIND_1.hooked()(obj as *const u32, set as *const i8, cfg_c.as_ptr()); }, &mut failures, "zip::find_1(.cfg)");
            if van_list1 != hook_list1 {
                failures.push(format!("BFResourceZip::find_1(.cfg) mismatch: {} vs {}", van_list1.0.len(), hook_list1.0.len()));
            }

            let van_list0 = take_listing(
                |set| unsafe { ZIP_FIND_0.vanilla()(obj as *const u32, set as *const i32, items_c.as_ptr(), cfg_c.as_ptr()); },
                &mut failures,
                "zip::find_0(items,.cfg)",
            );
            let hook_list0 = take_listing(
                |set| unsafe { ZIP_FIND_0.hooked()(obj as *const u32, set as *const i32, items_c.as_ptr(), cfg_c.as_ptr()); },
                &mut failures,
                "zip::find_0(items,.cfg)",
            );
            if van_list0 != hook_list0 {
                failures.push(format!("BFResourceZip::find_0(items,.cfg) mismatch: {} vs {}", van_list0.0.len(), hook_list0.0.len()));
            }

            let van_empty_prefix = take_listing(
                |set| unsafe { ZIP_FIND_0.vanilla()(obj as *const u32, set as *const i32, empty_c.as_ptr(), cfg_c.as_ptr()); },
                &mut failures,
                "zip::find_0('',.cfg)",
            );
            let hook_empty_prefix = take_listing(
                |set| unsafe { ZIP_FIND_0.hooked()(obj as *const u32, set as *const i32, empty_c.as_ptr(), cfg_c.as_ptr()); },
                &mut failures,
                "zip::find_0('',.cfg)",
            );
            if van_empty_prefix != hook_empty_prefix {
                failures.push(format!(
                    "BFResourceZip::find_0('',.cfg) mismatch: {} vs {}",
                    van_empty_prefix.0.len(),
                    hook_empty_prefix.0.len()
                ));
            }

            if let Some(&first_name_ptr) = van_list1.0.first() {
                tested_zip_load += 1;
                let name_bytes = c_string_bytes(first_name_ptr);
                let hash = bf_resource_hash_key(first_name_ptr, name_bytes.len() as u32);
                let mut rp_v = [0u32, 0, first_name_ptr, 0, 0];
                let mut rp_h = [0u32, 0, first_name_ptr, 0, 0];

                let off_v = unsafe { FIND_OFFSET.vanilla()(obj as *const u32, rp_v.as_ptr() as i32, hash) };
                let off_h = unsafe { FIND_OFFSET.hooked()(obj as *const u32, rp_h.as_ptr() as i32, hash) };
                if off_v != off_h || off_v == 0 {
                    failures.push(format!("BFResourceZip::findOffset mismatch: van={off_v:#x} hooked={off_h:#x}"));
                }

                let ok_v = unsafe { ZIP_LOAD.vanilla()(obj as *const u32, rp_v.as_ptr(), hash) };
                let ok_h = unsafe { ZIP_LOAD.hooked()(obj as *const u32, rp_h.as_ptr(), hash) };
                let bytes_v = if ok_v && rp_v[3] != 0 {
                    unsafe { std::slice::from_raw_parts(rp_v[3] as *const u8, rp_v[4] as usize).to_vec() }
                } else {
                    Vec::new()
                };
                let bytes_h = if ok_h && rp_h[3] != 0 {
                    unsafe { std::slice::from_raw_parts(rp_h[3] as *const u8, rp_h[4] as usize).to_vec() }
                } else {
                    Vec::new()
                };
                if !ok_v || !ok_h || rp_v[1] != rp_h[1] || rp_v[2] != rp_h[2] || rp_v[4] != rp_h[4] || bytes_v != bytes_h {
                    failures.push(format!("BFResourceZip::load mismatch: ok=({ok_v},{ok_h}) len=({},{})", bytes_v.len(), bytes_h.len()));
                }
                bf_resource_ptr_deallocate(rp_v.as_mut_ptr() as u32);
                bf_resource_ptr_deallocate(rp_h.as_mut_ptr() as u32);
            }
        }
    }

    if tested_zip_load == 0 {
        failures.push("did not find any BFResourceZip with .cfg entries to test".to_string());
    }

    // 6. ZLibBuffer::allocate, ZLibControl::zBufferAlloc, ZLibControl::getBuffer on standalone structs.
    {
        let mut ctrl_v = [0u32; 24];
        let mut ctrl_h = [0u32; 24];

        let bv1 = unsafe { ZLIB_GET_BUFFER_LOCAL.vanilla()(ctrl_v.as_mut_ptr() as *const c_void, 300) };
        let bh1 = unsafe { ZLIB_GET_BUFFER_LOCAL.hooked()(ctrl_h.as_mut_ptr() as *const c_void, 300) };
        if bv1 == 0 || bh1 == 0 || ctrl_v[2] != ctrl_h[2] || ctrl_v[2] != 512 || ctrl_v[1] != bv1 || ctrl_h[1] != bh1 {
            failures.push(format!("ZLibControl::getBuffer(300) mismatch: cap=({},{})", ctrl_v[2], ctrl_h[2]));
        }
        let bv2 = unsafe { ZLIB_GET_BUFFER_LOCAL.vanilla()(ctrl_v.as_ptr() as *const c_void, 200) };
        let bh2 = unsafe { ZLIB_GET_BUFFER_LOCAL.hooked()(ctrl_h.as_ptr() as *const c_void, 200) };
        if bv2 != bv1 || bh2 != bh1 {
            failures.push("ZLibControl::getBuffer(200) reallocated unexpectedly".to_string());
        }
        if ctrl_v[1] != 0 {
            unsafe { OPERATOR_DELETE.original()(ctrl_v[1]) };
        }
        if ctrl_h[1] != 0 {
            unsafe { OPERATOR_DELETE.original()(ctrl_h[1]) };
        }

        // ZLibBuffer::allocate + ZLibControl::zBufferAlloc (node at +0x44 = word 17)
        let zbv1 = unsafe { ZLIB_Z_BUFFER_ALLOC_LOCAL.vanilla()(ctrl_v.as_ptr() as *const c_void, 100) };
        let zbh1 = unsafe { ZLIB_Z_BUFFER_ALLOC_LOCAL.hooked()(ctrl_h.as_ptr() as *const c_void, 100) };
        let zbv2 = unsafe { ZLIB_BUF_ALLOCATE.vanilla()((ctrl_v.as_ptr() as u32 + 0x44) as *const c_void, 500 as *const u32) };
        let zbh2 = unsafe { ZLIB_BUF_ALLOCATE.hooked()((ctrl_h.as_ptr() as u32 + 0x44) as *const c_void, 500 as *const u32) };
        let next_v = ctrl_v[20];
        let next_h = ctrl_h[20];
        if zbv1 == 0 || zbh1 == 0 || zbv2 == 0 || zbh2 == 0 || ctrl_v[18] != 128 || ctrl_h[18] != 128 || next_v == 0 || next_h == 0 {
            failures.push(format!("ZLibBuffer::allocate mismatch: cap1=({},{}) next=({next_v:#x},{next_h:#x})", ctrl_v[18], ctrl_h[18]));
        } else if get_from_memory::<u32>(next_v + 4) != 512 || get_from_memory::<u32>(next_h + 4) != 512 {
            failures.push("ZLibBuffer::allocate chained node cap mismatch".to_string());
        }
        // Clean up standalone ZLibBuffer allocations.
        for ctrl in [&ctrl_v, &ctrl_h] {
            if ctrl[17] != 0 {
                unsafe { OPERATOR_DELETE.original()(ctrl[17]) };
            }
            if ctrl[20] != 0 {
                let b2 = get_from_memory::<u32>(ctrl[20]);
                if b2 != 0 {
                    unsafe { OPERATOR_DELETE.original()(b2) };
                }
                unsafe { OPERATOR_DELETE.original()(ctrl[20]) };
            }
        }
    }

    finish_test(failure_log, test_name, &failures)
}
