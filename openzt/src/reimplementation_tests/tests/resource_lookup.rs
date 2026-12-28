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
