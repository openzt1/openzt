//! Live real-vs-port comparisons for the constructors and destructors of the habitat, show and record objects.
//!
//! - `RECORD_LIFECYCLE_DETOURS_ENABLED`: the research constructor detours are installed.
//! - `ZTITEM_CONSTRUCTOR`: `ZTItem::ZTItem` with a loadable config, a partial one and a missing file.
//! - `ZTOBSERVABLEAREA_LIFECYCLE`: the constructor over a poisoned block, and the destructor over empty, pooled and
//!   oversized vectors.
//! - `ZTRESEARCH_CONSTRUCTORS`: the category and program constructors over poisoned blocks.
//! - `ZTSHOWSCRIPT_DESTRUCTOR`: the script destructor over item lists, with and without a show manager.
//! - `ZTHABITAT_DELETING_DESTRUCTORS`: the habitat and tank exhibit scalar-deleting wrappers, both flag values. Both
//!   poles run the ported destructor body, which its own detour provides; only the wrapper differs.

use std::sync::atomic::Ordering;

use openzt_detour::generated::{
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    zthabitat::DESTRUCTOR_1 as HABITAT_DELETING,
    zthabitatmgr::GET_ZOO_ENTRANCE_TILE,
    ztitem::CONSTRUCTOR as ITEM_CONSTRUCTOR,
    ztobservablearea::{CONSTRUCTOR as AREA_CONSTRUCTOR, DESTRUCTOR as AREA_DESTRUCTOR},
    ztresearchcategory::CONSTRUCTOR as CATEGORY_CONSTRUCTOR,
    ztresearchprogram::CONSTRUCTOR as PROGRAM_CONSTRUCTOR,
    ztshowscript::DESTRUCTOR as SCRIPT_DESTRUCTOR,
    zttankexhibit::DESTRUCTOR_1 as TANK_DELETING,
};

use super::{
    bfscenariomgr::{freelist_growth, freelist_lengths},
    zthabitatmgr::HabitatGridSnapshot,
};
use crate::{
    globals::globals,
    reimplementation_tests::{delete_recorder, fake_object::GlobalOverride, harness::finish_test, synthetic_config::SyntheticConfig},
    util::{get_from_memory, save_to_memory},
    vanilla_list,
    vanilla_pool, vanilla_string,
    zthabitat::{habitat::ZTHabitat, viewing_area::live_support::test_real::with_vanilla_observable_area},
    ztshowscriptmgr,
};

const ITEM_SIZE: u32 = 0x30;
const OBSERVABLE_AREA_SIZE: u32 = 0x3c;
const CATEGORY_SIZE: u32 = 0x44;
const PROGRAM_SIZE: u32 = 0x58;
const SHOW_SCRIPT_SIZE: u32 = 0x14;
const SHOW_SCRIPT_ITEM_SIZE: u32 = 0x7c;
const HABITAT_SIZE: u32 = 0x178;
const TANK_SIZE: u32 = 0x1e8;
const TREE_HEAD_SIZE: u32 = 0x20;
const SHOW_MGR_RVA: u32 = 0x0023_9008;

fn new_block(size: u32, fill: u8) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(size) } as u32;
    unsafe { std::ptr::write_bytes(memory as *mut u8, fill, size as usize) };
    memory
}

fn delete_block(block: u32) {
    unsafe { OPERATOR_DELETE.original()(block) };
}

fn bytes(address: u32, length: u32) -> Vec<u8> {
    (0..length).map(|offset| get_from_memory::<u8>(address + offset)).collect()
}

fn words(address: u32, length: u32) -> Vec<u32> {
    (0..length / 4).map(|index| get_from_memory::<u32>(address + index * 4)).collect()
}

/// Each deleted pointer as its index in `owned`.
fn by_index(deleted: &[u32], owned: &[u32]) -> Vec<Option<usize>> {
    deleted.iter().map(|pointer| owned.iter().position(|block| block == pointer)).collect()
}

pub(crate) fn run_record_lifecycle_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let failures = crate::ztresearch::lifecycle::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| format!("{name} detour is not enabled"))
        .collect();
    finish_test("RECORD_LIFECYCLE_DETOURS_ENABLED", failures, failure_log)
}

#[derive(Debug, PartialEq)]
struct Item {
    returned_this: bool,
    scalars: Vec<u8>,
    icon: Vec<u8>,
    /// `None` when a config was loaded: vanilla's inlined append may grow the buffer differently from `assign`.
    icon_capacity: Option<u32>,
    terminated: bool,
}

fn build_item(port: bool, path: *const u8, loads: bool) -> Item {
    let item = new_block(ITEM_SIZE, 0x5a);
    let returned = if port {
        unsafe { ITEM_CONSTRUCTOR.hooked()(item as *const _, path) as u32 }
    } else {
        let switched = crate::detour_toggles::set_enabled(false, |module, _| module.contains("ztitem::"));
        let returned = unsafe { ITEM_CONSTRUCTOR.vanilla()(item as *const _, path) as u32 };
        crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
        returned
    };
    let (begin, end, capacity): (u32, u32, u32) = (get_from_memory(item + 0x24), get_from_memory(item + 0x28), get_from_memory(item + 0x2c));
    let snapshot = Item {
        returned_this: returned == item,
        scalars: bytes(item, 0x24),
        icon: vanilla_string::range_bytes(begin, end),
        icon_capacity: (!loads).then(|| capacity - begin),
        terminated: get_from_memory::<u8>(end) == 0,
    };
    vanilla_string::free_buffer(item + 0x24);
    delete_block(item);
    snapshot
}

pub(crate) fn run_ztitem_constructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let full = SyntheticConfig::new(
        "[characteristics]\nnameID = 7801\nadulthappydelta = 4\nchildhappydelta = -4\nhungerdelta = -9\nthirstdelta = 3\n\
         bathroomdelta = 2\nenergydelta = 1\nconsumenow = 1\ntrashwhenconsumed = 1\nremovewhenconsumed = 0\nconsumedThoughtID = 12\n\
         icon = items/synth_constructed/a_long_icon_path/icon\n",
    );
    let partial = SyntheticConfig::new("[characteristics]\nnameID = 7802\nenergydelta = 5\n");
    let cases: [(&str, *const u8, bool); 4] = [
        ("full", full.path_cstr().as_ptr() as *const u8, true),
        ("partial", partial.path_cstr().as_ptr() as *const u8, true),
        ("missing file", c"openzt_synth/no_such_item.ai".as_ptr() as *const u8, false),
        ("empty path", c"".as_ptr() as *const u8, false),
    ];
    let mut failures = Vec::new();
    for (label, path, loads) in cases {
        let (real, port) = (build_item(false, path, loads), build_item(true, path, loads));
        if real != port {
            failures.push(format!("{label}: real={real:?} port={port:?}"));
        }
        if loads && real.scalars[0..4] == [0x5a; 4] {
            failures.push(format!("{label}: vanilla did not load the config, so the case is vacuous"));
        }
    }
    finish_test("ZTITEM_CONSTRUCTOR", failures, failure_log)
}

/// `(begin, capacity end)` offsets of the observable area's three vectors.
const AREA_VECTORS: [(u32, u32); 3] = [(0x0, 0x8), (0x24, 0x2c), (0x30, 0x38)];

fn destroy_area(port: bool, sizes: [u32; 3]) -> Option<(Vec<i64>, Vec<Option<usize>>, Vec<u32>)> {
    let area = new_block(OBSERVABLE_AREA_SIZE, 0);
    let mut owned = vec![area];
    for ((begin, capacity), size) in AREA_VECTORS.into_iter().zip(sizes) {
        if size == 0 {
            continue;
        }
        let buffer = unsafe { POOLALLOC_ALLOCATE.original()(size) } as u32;
        save_to_memory(area + begin, buffer);
        save_to_memory(area + begin + 4, buffer);
        save_to_memory(area + capacity, buffer + size);
        owned.push(buffer);
    }
    let before = words(area, OBSERVABLE_AREA_SIZE);
    let lists = freelist_lengths();
    let (_, deleted) = delete_recorder::capture(|| {
        if port {
            unsafe { AREA_DESTRUCTOR.hooked()(area as *const u32) }
        } else {
            with_vanilla_observable_area(|| unsafe { AREA_DESTRUCTOR.vanilla()(area as *const u32) })
        }
    })?;
    let growth = freelist_growth(lists, freelist_lengths());
    let changed = before.iter().zip(words(area, OBSERVABLE_AREA_SIZE)).filter(|(old, new)| **old != *new).map(|(_, new)| new).collect();
    delete_block(area);
    Some((growth, by_index(&deleted, &owned), changed))
}

pub(crate) fn run_ztobservablearea_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTOBSERVABLEAREA_LIFECYCLE";
    let mut failures = Vec::new();

    let construct = |port: bool| {
        let area = new_block(OBSERVABLE_AREA_SIZE, 0xa5);
        let returned = if port {
            unsafe { AREA_CONSTRUCTOR.hooked()(area as *const u32) as u32 }
        } else {
            with_vanilla_observable_area(|| unsafe { AREA_CONSTRUCTOR.vanilla()(area as *const u32) as u32 })
        };
        let out = (returned == area, bytes(area, OBSERVABLE_AREA_SIZE));
        delete_block(area);
        out
    };
    let (real, port) = (construct(false), construct(true));
    if real != port {
        failures.push(format!("constructor: real={real:x?} port={port:x?}"));
    }

    for sizes in [[0, 0, 0], [0x10, 0x20, 0x40], [0x80, 0, 0x8], [0x100, 0x200, 0x84], [0, 0x90, 0]] {
        let (Some(real), Some(port)) = (destroy_area(false, sizes), destroy_area(true, sizes)) else {
            failures.push("the operator_delete recorder could not be installed".to_string());
            break;
        };
        if real != port {
            failures.push(format!("destructor {sizes:x?}: real={real:?} port={port:?}"));
        }
        let freed = real.0.iter().sum::<i64>() + real.1.len() as i64;
        if freed != sizes.iter().filter(|&&size| size != 0).count() as i64 {
            failures.push(format!("destructor {sizes:x?}: vanilla freed {freed} blocks"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// Everything a research constructor leaves, with its own allocations described by content.
#[derive(Debug, PartialEq)]
struct Record {
    returned_this: bool,
    bytes: Vec<u8>,
    comparator_is_top_byte: bool,
    /// Colour, parent, and whether both children link back to the head.
    head: (u8, u32, bool, bool),
    /// Length, capacity and terminator of each string.
    strings: Vec<(u32, u32, u8)>,
}

fn build_record(port: bool, size: u32, strings: [u32; 2]) -> Record {
    let block = new_block(size, 0xa5);
    let construct = |hooked: bool| unsafe {
        let definition = if size == CATEGORY_SIZE { CATEGORY_CONSTRUCTOR } else { PROGRAM_CONSTRUCTOR };
        let function = if hooked { definition.hooked() } else { definition.vanilla() };
        function(block as *const u32) as u32
    };
    let returned = if port {
        construct(true)
    } else {
        let switched = crate::detour_toggles::set_enabled(false, |module, _| {
            module.contains("ztresearch::lifecycle") || module.contains("research_config_reimplementation")
        });
        let returned = construct(false);
        crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
        returned
    };

    let head: u32 = get_from_memory(block);
    let mut plain = bytes(block, size);
    for offset in [0, strings[0], strings[0] + 4, strings[0] + 8, strings[1], strings[1] + 4, strings[1] + 8] {
        plain[offset as usize..offset as usize + 4].fill(0);
    }
    plain[8] = 0;
    let record = Record {
        returned_this: returned == block,
        bytes: plain,
        comparator_is_top_byte: get_from_memory::<u8>(block + 8) == (block >> 24) as u8,
        head: (get_from_memory(head), get_from_memory(head + 4), get_from_memory::<u32>(head + 8) == head, get_from_memory::<u32>(head + 0xc) == head),
        strings: strings
            .map(|offset| {
                let (begin, end, capacity): (u32, u32, u32) = (get_from_memory(block + offset), get_from_memory(block + offset + 4), get_from_memory(block + offset + 8));
                (end - begin, capacity - begin, get_from_memory::<u8>(end))
            })
            .to_vec(),
    };
    for offset in strings {
        vanilla_string::free_buffer(block + offset);
    }
    vanilla_pool::free(head, TREE_HEAD_SIZE);
    delete_block(block);
    record
}

pub(crate) fn run_ztresearch_constructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    for (label, size, strings) in [("category", CATEGORY_SIZE, [0x10, 0x1c]), ("program", PROGRAM_SIZE, [0xc, 0x18])] {
        let (real, port) = (build_record(false, size, strings), build_record(true, size, strings));
        if real != port {
            failures.push(format!("{label}: real={real:?} port={port:?}"));
        }
    }
    finish_test("ZTRESEARCH_CONSTRUCTORS", failures, failure_log)
}

#[derive(Debug, PartialEq)]
struct ScriptOutcome {
    growth: Vec<i64>,
    deleted: Vec<Option<usize>>,
    /// The object's words that the destructor changed.
    changed: Vec<(u32, u32)>,
    registered: Vec<u16>,
}

#[derive(Clone, Copy, Debug)]
struct ScriptCase {
    items: u32,
    null_node: bool,
    big_string: bool,
    show_mgr: bool,
}

fn destroy_script(port: bool, case: ScriptCase) -> Option<ScriptOutcome> {
    const SCRIPT_TYPE: u32 = 0x51d;
    ztshowscriptmgr::live_support::reset_state();
    let script = new_block(SHOW_SCRIPT_SIZE, 0);
    ztshowscriptmgr::construct_script(script, SCRIPT_TYPE, true);
    let sentinel: u32 = get_from_memory(script + 0x10);
    let mut owned = vec![script];
    for _ in 0..case.items {
        let item = new_block(SHOW_SCRIPT_ITEM_SIZE, 0);
        ztshowscriptmgr::item::construct_item(item, SCRIPT_TYPE);
        vanilla_list::push_back(sentinel, item);
        owned.push(item);
        if case.big_string {
            let text = [b'x'; 0x100];
            let first = text.as_ptr() as u32;
            vanilla_string::assign_range(item + 0x10, first, first + text.len() as u32);
            owned.push(get_from_memory(item + 0x10));
        }
    }
    if case.null_node {
        vanilla_list::push_back(sentinel, 0);
    }
    let _without_mgr = (!case.show_mgr).then(|| GlobalOverride::install_addr(SHOW_MGR_RVA, 0));

    let before = words(script, SHOW_SCRIPT_SIZE);
    let lists = freelist_lengths();
    let (_, deleted) = delete_recorder::capture(|| unsafe {
        let function = if port { SCRIPT_DESTRUCTOR.hooked() } else { SCRIPT_DESTRUCTOR.vanilla() };
        function(script as *const u32);
    })?;
    let outcome = ScriptOutcome {
        growth: freelist_growth(lists, freelist_lengths()),
        deleted: by_index(&deleted, &owned),
        changed: before.iter().zip(words(script, SHOW_SCRIPT_SIZE)).enumerate().filter(|(_, (old, new))| **old != *new).map(|(i, (_, new))| (i as u32 * 4, new)).collect(),
        registered: ztshowscriptmgr::live_support::all_script_ids(),
    };
    delete_block(script);
    Some(outcome)
}

pub(crate) fn run_ztshowscript_destructor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOWSCRIPT_DESTRUCTOR";
    let mut failures = Vec::new();
    if globals().ztshowmgr_ptr().is_null() {
        failures.push("no show manager, so the unregister path is not covered".to_string());
    }
    let saved_scripts = std::mem::take(&mut *ztshowscriptmgr::STATE.lock().unwrap());
    let case = |items, null_node, big_string, show_mgr| ScriptCase { items, null_node, big_string, show_mgr };
    for case in [
        case(0, false, false, true),
        case(1, false, false, true),
        case(3, true, false, true),
        case(2, false, true, true),
        case(2, false, false, false),
    ] {
        let (Some(real), Some(port)) = (destroy_script(false, case), destroy_script(true, case)) else {
            failures.push("the operator_delete recorder could not be installed".to_string());
            break;
        };
        if real != port {
            failures.push(format!("{case:?}: real={real:?} port={port:?}"));
        }
        if real.registered.is_empty() != case.show_mgr || real.deleted.len() < case.items as usize {
            failures.push(format!("{case:?}: vanilla did not exercise the case: {real:?}"));
        }
    }
    *ztshowscriptmgr::STATE.lock().unwrap() = saved_scripts;
    finish_test(test_name, failures, failure_log)
}

#[derive(Debug, PartialEq)]
struct Deleted {
    returned_this: bool,
    /// Whether each `operator_delete` argument was the object itself.
    deleted: Vec<bool>,
    growth: Vec<i64>,
    vtable: Option<u32>,
    tile: Vec<u8>,
}

/// Builds a habitat (or a tank exhibit with no walls or water) on `seed_tile` and runs its deleting wrapper.
fn delete_habitat(port: bool, tank: bool, flags: u8, seed_tile: u32, failures: &mut Vec<String>) -> Option<Deleted> {
    let mgr = globals().zthabitatmgr_ptr() as u32;
    let counter = mgr + std::mem::offset_of!(crate::zthabitatmgr::ZTHabitatMgr, habitat_num) as u32;
    let saved_counter: u32 = get_from_memory(counter);
    let grid = HabitatGridSnapshot::capture();
    let tile_size = std::mem::size_of::<crate::ztmapview::BFTile>() as u32;
    let tile = bytes(seed_tile, tile_size);

    let habitat = new_block(if tank { TANK_SIZE } else { HABITAT_SIZE }, 0);
    ZTHabitat::construct(habitat, seed_tile, false);
    // With the show-edit byte set, the tank destructor leaves the ground terrain alone.
    let show_edit = tank.then(|| crate::bfuimgr::map_view()).filter(|&view| view != 0).map(|view| (view + 0x378, get_from_memory::<u8>(view + 0x378)));
    if let Some((address, _)) = show_edit {
        save_to_memory(address, 1u8);
    }
    if tank {
        save_to_memory(habitat + 0x1b0, -1i32);
    }

    let lists = freelist_lengths();
    let captured = delete_recorder::capture(|| unsafe {
        let definition = if tank { TANK_DELETING } else { HABITAT_DELETING };
        let function = if port { definition.hooked() } else { definition.vanilla() };
        function(habitat as *const u32, flags) as u32
    });
    let growth = freelist_growth(lists, freelist_lengths());
    if let Some((address, value)) = show_edit {
        save_to_memory(address, value);
    }
    let out = captured.map(|(returned, deleted)| {
        let vtable = (flags & 1 == 0).then(|| get_from_memory::<u32>(habitat));
        if flags & 1 == 0 {
            delete_block(habitat);
        }
        Deleted {
            returned_this: returned == habitat,
            deleted: deleted.iter().map(|&pointer| pointer == habitat).collect(),
            growth,
            vtable,
            tile: bytes(seed_tile, tile_size),
        }
    });
    for (offset, &byte) in tile.iter().enumerate() {
        save_to_memory(seed_tile + offset as u32, byte);
    }
    grid.restore(failures);
    save_to_memory(counter, saved_counter);
    out
}

pub(crate) fn run_zthabitat_deleting_destructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHABITAT_DELETING_DESTRUCTORS";
    let mgr = globals().zthabitatmgr_ptr() as *const u32;
    let seed_tile = unsafe { GET_ZOO_ENTRANCE_TILE.vanilla()(mgr) } as u32;
    if seed_tile == 0 {
        return finish_test(test_name, vec!["no zoo entrance tile".to_string()], failure_log);
    }
    // The fixtures must not satisfy the `*_DESTRUCTOR_REACHED` tests, which guard vanilla's own teardown paths.
    let habitat_calls = crate::zthabitat::habitat::DESTRUCT_CALLS.load(Ordering::Relaxed);
    let tank_calls = crate::zthabitat::tank_exhibit::DESTRUCT_CALLS.load(Ordering::Relaxed);

    let mut failures = Vec::new();
    for tank in [false, true] {
        // The first teardown of each kind also releases whatever earlier tests left cached in the game's globals.
        delete_habitat(false, tank, 1, seed_tile, &mut failures);
        for flags in [0u8, 1] {
            let real = delete_habitat(false, tank, flags, seed_tile, &mut failures);
            let port = delete_habitat(true, tank, flags, seed_tile, &mut failures);
            let (Some(real), Some(port)) = (real, port) else {
                failures.push("the operator_delete recorder could not be installed".to_string());
                break;
            };
            let label = format!("{} flags={flags}", if tank { "tank" } else { "habitat" });
            if real != port {
                failures.push(format!("{label}: real={real:x?} port={port:x?}"));
            }
            if real.deleted.iter().filter(|&&own| own).count() != usize::from(flags & 1) {
                failures.push(format!("{label}: vanilla deleted the object {:?}", real.deleted));
            }
        }
    }
    crate::zthabitat::habitat::DESTRUCT_CALLS.store(habitat_calls, Ordering::Relaxed);
    crate::zthabitat::tank_exhibit::DESTRUCT_CALLS.store(tank_calls, Ordering::Relaxed);
    finish_test(test_name, failures, failure_log)
}
