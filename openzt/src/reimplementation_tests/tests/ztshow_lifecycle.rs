//! Real-vs-port comparisons for the show subsystem's constructors, destructors and small `ZTShow`/`ZTShowMgr`
//! methods. Each scenario runs vanilla's own body through `.vanilla()`, the Rust function and the hooked address
//! over the same buffer and the same freelist state.
//!
//! - `ZTSHOW_LIFECYCLE_DETOURS_ENABLED`: every show detour is installed.
//! - `ZTSHOW_CONSTRUCTORS_FIXTURE`: the `ZTShowState`, `ZTShow` and `ZTShowInfo` constructors.
//! - `ZTSHOW_DESTRUCTORS_FIXTURE`: the `ZTShowInfo`, `ZTShow`, `ZTShowScriptMgr` and `ZTShowMgr` destructors over
//!   populated maps and vectors, compared by the order blocks return to vanilla's freelists.
//! - `ZTSHOW_SCRIPT_CONSTRUCTOR_FIXTURE`: the `ZTShowScript` constructor and `ZTShowMgr::registerScript`.
//! - `ZTSHOW_STATE_MAP_FIXTURE`: the script-state map's size through insert and clear, and
//!   `resolveNextScheduledScriptId`/`gatherUnits` over fixtures.
//! - `ZTSHOW_LIFECYCLE_LIVE`: those two queries and the map sizes on the loaded zoo's shows.
//! - `ZTSHOW_INIT_CLEAR_REAL_VS_PORT`: `ZTShow::init` and `clear`.
//! - `ZTSHOW_DELETE_ASSIGN_REAL_VS_PORT`: the deleting destructor and `ZTShow::operator=`, over several map shapes.
//! - `ZTSHOW_SAVE_LOAD_REAL_VS_PORT`: `ZTShow::save` and `load` over fixtures, including failing streams.
//! - `ZTSHOW_SAVE_LOAD_LIVE`: the same round trip over the loaded zoo's shows.

use std::collections::HashMap;
use std::sync::Mutex;

use openzt_detour::generated::{
    standalone::OPERATOR_NEW,
    ztshow::{
        CLEAR_SHOW_SCRIPT_STATES, CONSTRUCTOR as SHOW_CONSTRUCTOR, DESTRUCTOR_0 as SHOW_DESTRUCTOR,
        DESTRUCTOR_1 as SHOW_DELETING_DESTRUCTOR, GATHER_UNITS, INIT as SHOW_INIT, LOAD as SHOW_LOAD,
        OPERATOR_ASSIGN as SHOW_ASSIGN, RESOLVE_NEXT_SCHEDULED_SCRIPT_ID, SAVE as SHOW_SAVE,
    },
    ztshowinfo::{
        CONSTRUCTOR_1 as INFO_CONSTRUCTOR, DESTRUCTOR_0 as INFO_DESTRUCTOR, DESTRUCTOR_1 as INFO_DELETING_DESTRUCTOR,
        LOAD as INFO_LOAD, SAVE as INFO_SAVE,
    },
    ztshowmgr::{DESTRUCTOR as MGR_DESTRUCTOR, REGISTER_SCRIPT},
    ztshowscript::CONSTRUCTOR as SCRIPT_CONSTRUCTOR,
    ztshowscriptmgr::DESTRUCTOR as SCRIPT_MGR_DESTRUCTOR,
    ztshowscriptstate::CONSTRUCTOR as CREATE_SHOW_SCRIPT_STATE,
    ztshowstate::CONSTRUCTOR as STATE_CONSTRUCTOR,
};
use tracing::info;

use super::std_containers::{base, head_address, Pole};
use super::ztshow_events::with_vanilla;
use crate::globals::globals;
use crate::reimplementation_tests::fake_object::{global, GlobalOverride};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, ref_from_memory, save_to_memory};
use crate::vanilla_list::{self, WORD_NODE_SIZE};
use crate::vanilla_pool;
use crate::ztshow::{self, add_show, construct_show_info, delete_show_info, destruct_show_info, find_or_insert_pending_script_node};
use crate::ztshowmgr::ZTShowMgr;
use crate::ztshowscriptmgr;
use crate::ztshowscriptstate;
use crate::ztshowstate::{self, collect_tree_nodes};

const SHOW_INFO_SIZE: usize = 0xa8;
const SHOW_SIZE: usize = 0x40;
const SHOW_STATE_SIZE: usize = 0x28;
const TREE_NODE_SIZE: u32 = 0x18;
const PENDING_NODE_SIZE: u32 = 0x48;
const EVENTS_SIZE: u32 = 0x38;
const UNIT_TYPES_SIZE: u32 = 0x10;

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, what: &str, mut run: impl FnMut(Pole) -> T) {
    let vanilla = with_vanilla(|| run(Pole::Vanilla));
    for pole in [Pole::Port, Pole::Hooked] {
        let result = run(pole);
        if result != vanilla {
            failures.push(format!("{what}: vanilla {vanilla:x?}, {pole:?} {result:x?}"));
        }
    }
}

fn prime(sizes: &[u32]) {
    for &size in sizes {
        let block = vanilla_pool::allocate_small(size);
        vanilla_pool::free(block, size);
    }
}

fn zeroed_block(size: u32) -> u32 {
    let block = vanilla_pool::allocate_small(size);
    unsafe { std::ptr::write_bytes(block as *mut u8, 0, size as usize) };
    block
}

fn words(address: u32, count: usize) -> Vec<u32> {
    (0..count).map(|index| get_from_memory(address + index as u32 * 4)).collect()
}

fn fill(buffer: &mut [u32], value: u32) -> u32 {
    buffer.fill(value);
    buffer.as_mut_ptr() as u32
}

/// The blocks a fixture allocated, numbered in allocation order, so that poles are compared by role rather than
/// by address.
#[derive(Default)]
struct Blocks(HashMap<u32, usize>);

impl Blocks {
    fn take(&mut self, size: u32) -> u32 {
        let block = zeroed_block(size);
        self.note(block);
        block
    }

    fn note(&mut self, block: u32) {
        let label = self.0.len();
        self.0.insert(block, label);
    }

    /// The labelled blocks at the top of each size class's freelist, newest first.
    fn freed(&self) -> Vec<Vec<usize>> {
        [WORD_NODE_SIZE, TREE_NODE_SIZE, EVENTS_SIZE, PENDING_NODE_SIZE]
            .iter()
            .map(|&size| {
                let mut out = Vec::new();
                let mut block: u32 = get_from_memory(head_address(size));
                while out.len() < 32
                    && let Some(&label) = self.0.get(&block)
                {
                    out.push(label);
                    block = get_from_memory(block);
                }
                out
            })
            .collect()
    }

    fn relabel(&self, mut values: Vec<u32>) -> Vec<u32> {
        for value in &mut values {
            if let Some(&label) = self.0.get(value) {
                *value = 0xb10c_0000 | label as u32;
            }
        }
        values
    }
}

/// Links three fresh `node_size` nodes (keys 10, 5, 15) under `header` and returns them.
fn link_three(blocks: &mut Blocks, header: u32, node_size: u32) -> [u32; 3] {
    let nodes = [blocks.take(node_size), blocks.take(node_size), blocks.take(node_size)];
    let [root, left, right] = nodes;
    for (node, key) in [(root, 10u32), (left, 5), (right, 15)] {
        save_to_memory(node + 0x10, key);
    }
    save_to_memory(root + 0x4, header);
    save_to_memory(root + 0x8, left);
    save_to_memory(root + 0xc, right);
    save_to_memory(left + 0x4, root);
    save_to_memory(right + 0x4, root);
    save_to_memory(header + 0x4, root);
    save_to_memory(header + 0x8, left);
    save_to_memory(header + 0xc, right);
    nodes
}

fn link_state_nodes(blocks: &mut Blocks, show: u32) {
    let header: u32 = get_from_memory(show + 0x34);
    blocks.note(header);
    link_three(blocks, header, TREE_NODE_SIZE);
    save_to_memory(show + 0x38, 3u32);
}

/// A constructed `ZTShowInfo` at `this` with events, unit types, three show-script entries (each with two units)
/// and three script states.
fn populate_show_info(this: u32) -> Blocks {
    let mut blocks = Blocks::default();
    construct_show_info(this);

    let events = blocks.take(EVENTS_SIZE);
    save_to_memory(this + 0x5c, events);
    save_to_memory(this + 0x60, events + EVENTS_SIZE);
    save_to_memory(this + 0x64, events + EVENTS_SIZE);
    let unit_types = blocks.take(UNIT_TYPES_SIZE);
    save_to_memory(this + 0x50, unit_types);
    save_to_memory(this + 0x54, unit_types + 4);
    save_to_memory(this + 0x58, unit_types + UNIT_TYPES_SIZE);

    let header: u32 = get_from_memory(this + 0x44);
    blocks.note(header);
    for node in link_three(&mut blocks, header, PENDING_NODE_SIZE) {
        let sentinel = blocks.take(WORD_NODE_SIZE);
        save_to_memory(sentinel, sentinel);
        save_to_memory(sentinel + 4, sentinel);
        save_to_memory(node + 0x18, sentinel);
        for value in [1, 2] {
            vanilla_list::push_back(sentinel, value);
            blocks.note(get_from_memory(sentinel + 4));
        }
    }
    save_to_memory(this + 0x48, 3u32);

    link_state_nodes(&mut blocks, this + 0x4);
    blocks
}

fn info_destructor(pole: Pole, this: u32) {
    match pole {
        Pole::Vanilla => unsafe {
            INFO_DESTRUCTOR.vanilla()(this as *const u32);
        },
        Pole::Port => destruct_show_info(this),
        Pole::Hooked => unsafe {
            INFO_DESTRUCTOR.hooked()(this as *const u32);
        },
    }
}

fn info_deleting_destructor(pole: Pole, this: u32, flags: u8) {
    match pole {
        Pole::Vanilla => unsafe {
            INFO_DELETING_DESTRUCTOR.vanilla()(this as *const u32, flags);
        },
        Pole::Port => delete_show_info(this, flags),
        Pole::Hooked => unsafe {
            INFO_DELETING_DESTRUCTOR.hooked()(this as *const u32, flags);
        },
    }
}

pub(crate) fn run_ztshow_lifecycle_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let switched_by_vanilla_pole = || {
        [
            ztshow::show::live_support::detour_status(),
            ztshow::events::live_support::detour_status(),
            ztshow::persistence::live_support::detour_status(),
            ztshow::tick::live_support::detour_status(),
            ztshowscriptstate::live_support::detour_status(),
        ]
        .concat()
    };
    let others = [
        crate::ztshowinfo::live_support::detour_status(),
        crate::ztshowmgr::live_support::detour_status(),
        ztshowscriptmgr::live_support::detour_status(),
        ztshowstate::live_support::detour_status(),
    ]
    .concat();
    let all_off = with_vanilla(|| switched_by_vanilla_pole().iter().all(|(_, enabled)| !enabled));
    let mut failures: Vec<String> = switched_by_vanilla_pole()
        .into_iter()
        .chain(others)
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| format!("{name} not enabled"))
        .collect();
    if !all_off {
        failures.push("the vanilla pole did not switch the detours off".to_string());
    }
    finish_test("ZTSHOW_LIFECYCLE_DETOURS_ENABLED", failures, failure_log)
}

pub(crate) fn run_ztshow_constructors_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_CONSTRUCTORS_FIXTURE";
    let mut failures = Vec::new();
    prime(&[TREE_NODE_SIZE, PENDING_NODE_SIZE]);

    let mut state = Box::new([0u32; SHOW_STATE_SIZE / 4]);
    compare(&mut failures, "ZTShowState constructor", |pole| {
        let this = fill(&mut state[..], 0xcccc_cccc);
        let returned = match pole {
            Pole::Vanilla => unsafe { STATE_CONSTRUCTOR.vanilla()(this as *const u32) as u32 },
            Pole::Port => ztshowstate::construct_show_state(this),
            Pole::Hooked => unsafe { STATE_CONSTRUCTOR.hooked()(this as *const u32) as u32 },
        };
        let header: u32 = get_from_memory(this + 0x1c);
        let out = (returned == this, words(this, SHOW_STATE_SIZE / 4), words(header, 4));
        vanilla_pool::free(header, TREE_NODE_SIZE);
        out
    });

    let mut show = Box::new([0u32; SHOW_SIZE / 4]);
    compare(&mut failures, "ZTShow constructor", |pole| {
        let this = fill(&mut show[..], 0xcccc_cccc);
        let returned = match pole {
            Pole::Vanilla => unsafe { SHOW_CONSTRUCTOR.vanilla()(this as *const u32) as u32 },
            Pole::Port => ztshow::construct_show(this),
            Pole::Hooked => unsafe { SHOW_CONSTRUCTOR.hooked()(this as *const u32) as u32 },
        };
        let header: u32 = get_from_memory(this + 0x34);
        let out = (returned == this, words(this, SHOW_SIZE / 4), words(header, 4));
        vanilla_pool::free(header, TREE_NODE_SIZE);
        out
    });

    let mut show_info = Box::new([0u32; SHOW_INFO_SIZE / 4]);
    compare(&mut failures, "ZTShowInfo constructor", |pole| {
        let this = fill(&mut show_info[..], 0xcccc_cccc);
        let returned = match pole {
            Pole::Vanilla => unsafe { INFO_CONSTRUCTOR.vanilla()(this as *const u32) as u32 },
            Pole::Port => construct_show_info(this),
            Pole::Hooked => unsafe { INFO_CONSTRUCTOR.hooked()(this as *const u32) as u32 },
        };
        let state_header: u32 = get_from_memory(this + 0x38);
        let map_header: u32 = get_from_memory(this + 0x44);
        let out = (returned == this, words(this, SHOW_INFO_SIZE / 4), words(state_header, 4), words(map_header, 4));
        vanilla_pool::free(state_header, TREE_NODE_SIZE);
        vanilla_pool::free(map_header, PENDING_NODE_SIZE);
        out
    });

    info!("{test_name}: ZTShowState, ZTShow and ZTShowInfo constructors compared");
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_destructors_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_DESTRUCTORS_FIXTURE";
    let mut failures = Vec::new();
    prime(&[WORD_NODE_SIZE, TREE_NODE_SIZE, EVENTS_SIZE, PENDING_NODE_SIZE]);

    let mut show_info = Box::new([0u32; SHOW_INFO_SIZE / 4]);
    let mut all_freed = true;
    compare(&mut failures, "ZTShowInfo destructor", |pole| {
        let this = fill(&mut show_info[..], 0);
        let blocks = populate_show_info(this);
        info_destructor(pole, this);
        let freed = blocks.freed();
        all_freed &= freed.iter().map(Vec::len).sum::<usize>() == blocks.0.len();
        // The vector end and capacity words point into their blocks, so they are compared as offsets.
        let mut object = words(this, SHOW_INFO_SIZE / 4);
        for (begin, ends) in [(0x50 / 4, [0x54 / 4, 0x58 / 4]), (0x5c / 4, [0x60 / 4, 0x64 / 4])] {
            for end in ends {
                object[end] = object[end].wrapping_sub(object[begin]);
            }
        }
        (freed, blocks.relabel(object))
    });

    if !all_freed {
        failures.push("ZTShowInfo destructor left blocks allocated".to_string());
    }

    for flags in [0u8, 1] {
        compare(&mut failures, &format!("ZTShowInfo deleting destructor flags {flags}"), |pole| {
            let this = unsafe { OPERATOR_NEW.original()(SHOW_INFO_SIZE as u32) } as u32;
            unsafe { std::ptr::write_bytes(this as *mut u8, 0, SHOW_INFO_SIZE) };
            let blocks = populate_show_info(this);
            info_deleting_destructor(pole, this, flags);
            let freed = blocks.freed();
            if flags == 0 {
                unsafe { openzt_detour::generated::standalone::OPERATOR_DELETE.original()(this) };
            }
            freed
        });
    }

    // The port's insert takes the node and its unit list's sentinel from the freelists the destructor returns them to.
    let mut pooled = true;
    let mut zeroed = true;
    compare(&mut failures, "ZTShowInfo destructor after inserts", |pole| {
        let this = fill(&mut show_info[..], 0);
        construct_show_info(this);
        let mut blocks = Blocks::default();
        blocks.note(get_from_memory(this + 0x38));
        let header: u32 = get_from_memory(this + 0x44);
        blocks.note(header);
        for key in [10u32, 5, 15] {
            for size in [PENDING_NODE_SIZE, WORD_NODE_SIZE] {
                let block = vanilla_pool::allocate_small(size);
                unsafe { std::ptr::write_bytes(block as *mut u8, 0xcc, size as usize) };
                vanilla_pool::free(block, size);
            }
            let free_node: u32 = get_from_memory(head_address(PENDING_NODE_SIZE));
            let free_sentinel: u32 = get_from_memory(head_address(WORD_NODE_SIZE));
            let (node, inserted) = find_or_insert_pending_script_node(this, key);
            let sentinel: u32 = get_from_memory(node + 0x18);
            pooled &= inserted && node == free_node && sentinel == free_sentinel;
            // Colour/parent/children/key (0..=4), unit list sentinel (6), default script IDs 0xffff/0xffff (7),
            // active flag 1 (8), and creation FILETIME (16..=17) match ZTShowUnitTypeInfo::ZTShowUnitTypeInfo
            // (0x005abd76); all remaining payload words (5, 9..=15) must be zeroed.
            let node_words = words(node, PENDING_NODE_SIZE as usize / 4);
            zeroed &= node_words[7] == 0xffff_ffff
                && node_words[8] == 1
                && node_words
                    .iter()
                    .enumerate()
                    .all(|(index, &word)| matches!(index, 0..=4 | 6 | 7 | 8 | 16 | 17) || word == 0);
            blocks.note(node);
            blocks.note(sentinel);
            vanilla_list::push_back(sentinel, key);
            blocks.note(get_from_memory(sentinel + 4));
        }
        info_destructor(pole, this);
        let freed = blocks.freed();
        all_freed &= freed.iter().map(Vec::len).sum::<usize>() == blocks.0.len();
        freed
    });
    if !pooled {
        failures.push("an inserted show-script node or its list sentinel did not come from vanilla's freelist".to_string());
    }
    if !zeroed {
        failures.push("an inserted show-script node was not zeroed".to_string());
    }
    if !all_freed {
        failures.push("ZTShowInfo destructor left inserted blocks allocated".to_string());
    }

    let mut show = Box::new([0u32; SHOW_SIZE / 4]);
    compare(&mut failures, "ZTShow destructor", |pole| {
        let this = fill(&mut show[..], 0);
        let mut blocks = Blocks::default();
        ztshow::construct_show(this);
        link_state_nodes(&mut blocks, this);
        match pole {
            Pole::Vanilla => unsafe {
                SHOW_DESTRUCTOR.vanilla()(this as *const u32);
            },
            Pole::Port => ztshow::destruct_show(this),
            Pole::Hooked => unsafe {
                SHOW_DESTRUCTOR.hooked()(this as *const u32);
            },
        }
        (blocks.freed(), blocks.relabel(words(this, SHOW_SIZE / 4)))
    });

    // Both manager destructors empty the Rust script store.
    let saved_scripts = std::mem::take(&mut *ztshowscriptmgr::STATE.lock().unwrap());

    let mut script_mgr = Box::new([0u32; 4]);
    compare(&mut failures, "ZTShowScriptMgr destructor", |pole| {
        let this = fill(&mut script_mgr[..], 0);
        let mut blocks = Blocks::default();
        let header = blocks.take(TREE_NODE_SIZE);
        link_three(&mut blocks, header, TREE_NODE_SIZE);
        save_to_memory(this + 0x4, header);
        save_to_memory(this + 0x8, 3u32);
        ztshowscriptmgr::register_script(this, 1);
        match pole {
            Pole::Vanilla => unsafe {
                SCRIPT_MGR_DESTRUCTOR.vanilla()(this as *const u32);
            },
            Pole::Port => ztshowscriptmgr::destruct_script_mgr(this),
            Pole::Hooked => unsafe {
                SCRIPT_MGR_DESTRUCTOR.hooked()(this as *const u32);
            },
        }
        let remaining = ztshowscriptmgr::live_support::registered_script_count();
        (blocks.freed(), blocks.relabel(words(this, 4)), remaining)
    });

    let mut mgr = Box::new([0u32; 0x44 / 4]);
    for flags in [0u32, 1] {
        compare(&mut failures, &format!("ZTShowMgr destructor flags {flags}"), |pole| {
            let this = if flags == 0 {
                fill(&mut mgr[..], 0)
            } else {
                let block = unsafe { OPERATOR_NEW.original()(0x44) } as u32;
                unsafe { std::ptr::write_bytes(block as *mut u8, 0, 0x44) };
                block
            };
            let mut blocks = Blocks::default();
            for offset in [0x28u32, 0x38] {
                let header = blocks.take(TREE_NODE_SIZE);
                link_three(&mut blocks, header, TREE_NODE_SIZE);
                save_to_memory(this + offset, header);
                save_to_memory(this + offset + 4, 3u32);
            }
            match pole {
                Pole::Vanilla => unsafe {
                    MGR_DESTRUCTOR.vanilla()(this as *const u32, flags);
                },
                Pole::Port => ZTShowMgr::destruct_vanilla_layout(this, flags),
                Pole::Hooked => unsafe {
                    MGR_DESTRUCTOR.hooked()(this as *const u32, flags);
                },
            }
            let object = if flags == 0 { blocks.relabel(words(this, 0x44 / 4)) } else { Vec::new() };
            (blocks.freed(), object)
        });
    }

    *ztshowscriptmgr::STATE.lock().unwrap() = saved_scripts;
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_script_constructor_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_SCRIPT_CONSTRUCTOR_FIXTURE";
    let mut failures = Vec::new();
    prime(&[WORD_NODE_SIZE]);
    let saved_scripts = std::mem::take(&mut *ztshowscriptmgr::STATE.lock().unwrap());

    const SCRIPT_TYPE: u32 = 0x51d;
    let mut script = Box::new([0u32; 5]);
    let has_show_mgr = !globals().ztshowmgr_ptr().is_null();
    for register in [false, true] {
        compare(&mut failures, &format!("ZTShowScript constructor register={register}"), |pole| {
            ztshowscriptmgr::live_support::reset_state();
            let this = fill(&mut script[..], 0xcccc_cccc);
            let returned = match pole {
                Pole::Vanilla => unsafe { SCRIPT_CONSTRUCTOR.vanilla()(this as *const u32, SCRIPT_TYPE, register) as u32 },
                Pole::Port => ztshowscriptmgr::construct_script(this, SCRIPT_TYPE, register),
                Pole::Hooked => unsafe { SCRIPT_CONSTRUCTOR.hooked()(this as *const u32, SCRIPT_TYPE, register) as u32 },
            };
            let sentinel: u32 = get_from_memory(this + 0x10);
            let out = (
                returned == this,
                words(this, 5),
                words(sentinel, 2),
                ztshowscriptmgr::live_support::all_script_ids(),
            );
            ztshowscriptmgr::unregister_script(this);
            vanilla_pool::free(sentinel, WORD_NODE_SIZE);
            out
        });
    }

    let mgr = [0u32; 0x44 / 4];
    let mgr_ptr = mgr.as_ptr();
    compare(&mut failures, "ZTShowMgr::registerScript", |pole| {
        ztshowscriptmgr::live_support::reset_state();
        let this = fill(&mut script[..], 0);
        save_to_memory(this + 0xc, SCRIPT_TYPE);
        let register = |object: u32| match pole {
            Pole::Vanilla => unsafe { REGISTER_SCRIPT.vanilla()(mgr_ptr, object as *const u32) },
            Pole::Port => ZTShowMgr::register_script(object),
            Pole::Hooked => unsafe { REGISTER_SCRIPT.hooked()(mgr_ptr, object as *const u32) },
        };
        let results = (register(0), register(this));
        let out = (results, words(this, 5), ztshowscriptmgr::live_support::all_script_ids());
        ztshowscriptmgr::unregister_script(this);
        out
    });

    *ztshowscriptmgr::STATE.lock().unwrap() = saved_scripts;
    info!("{test_name}: compared (show manager present: {has_show_mgr})");
    finish_test(test_name, failures, failure_log)
}

fn resolve(pole: Pole, show: u32) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { RESOLVE_NEXT_SCHEDULED_SCRIPT_ID.vanilla()(show as *const u32) },
        Pole::Port => ztshow::resolve_next_scheduled_script_id(show),
        Pole::Hooked => unsafe { RESOLVE_NEXT_SCHEDULED_SCRIPT_ID.hooked()(show as *const u32) },
    }
}

fn gather(pole: Pole, show: u32) -> bool {
    match pole {
        Pole::Vanilla => unsafe { GATHER_UNITS.vanilla()(show as *const u32) },
        Pole::Port => ztshow::no_units_gathered(show),
        Pole::Hooked => unsafe { GATHER_UNITS.hooked()(show as *const u32) },
    }
}

pub(crate) fn run_ztshow_state_map_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_STATE_MAP_FIXTURE";
    let mut failures = Vec::new();

    let mut show = Box::new([0u32; SHOW_SIZE / 4]);
    compare(&mut failures, "script-state insert and clear", |pole| {
        let this = fill(&mut show[..], 0);
        ztshow::construct_show(this);
        save_to_memory(this + 0x4, 7u16);
        let inserted: Vec<u32> = [50u32, 30, 70, 30, 60, 10]
            .iter()
            .map(|&key| match pole {
                Pole::Vanilla => unsafe { CREATE_SHOW_SCRIPT_STATE.vanilla()(this as *const u32, key) },
                Pole::Port => ztshowscriptstate::create_show_script_state(this, key),
                Pole::Hooked => unsafe { CREATE_SHOW_SCRIPT_STATE.hooked()(this as *const u32, key) },
            })
            .collect();
        let size: u32 = get_from_memory(this + 0x38);
        let header: u32 = get_from_memory(this + 0x34);
        let mut nodes = Vec::new();
        collect_tree_nodes(get_from_memory(header + 4), &mut nodes);
        let keys: Vec<u32> = nodes.iter().map(|&node| get_from_memory(node + 0x10)).collect();

        match pole {
            Pole::Vanilla => unsafe { CLEAR_SHOW_SCRIPT_STATES.vanilla()(this as *const u32) },
            Pole::Port => ztshow::clear_show_script_states(this),
            Pole::Hooked => unsafe { CLEAR_SHOW_SCRIPT_STATES.hooked()(this as *const u32) },
        }
        let cleared_size: u32 = get_from_memory(this + 0x38);
        let empty = get_from_memory::<u32>(header + 4) == 0 && get_from_memory::<u32>(header + 8) == header && get_from_memory::<u32>(header + 0xc) == header;
        ztshow::destruct_show(this);
        (inserted, size, keys, cleared_size, empty)
    });

    const UNIT_TYPE: u32 = 0x77;
    const SCRIPT_ID: u16 = 0x1234;
    let show_info = unsafe { OPERATOR_NEW.original()(SHOW_INFO_SIZE as u32) } as u32;
    construct_show_info(show_info);
    let embedded = show_info + 0x4;

    compare(&mut failures, "resolve without a ZTShowInfo", |pole| resolve(pole, embedded));
    save_to_memory(embedded + 0x10, show_info);
    save_to_memory(embedded + 0x8, UNIT_TYPE);
    compare(&mut failures, "resolve with nothing scheduled", |pole| resolve(pole, embedded));
    compare(&mut failures, "gather without an entry", |pole| gather(pole, embedded));

    add_show(show_info, UNIT_TYPE);
    let (node, _) = find_or_insert_pending_script_node(show_info, UNIT_TYPE);
    save_to_memory(node + 0x1c, SCRIPT_ID);
    compare(&mut failures, "resolve with a scheduled script", |pole| resolve(pole, embedded));
    compare(&mut failures, "gather with no units", |pole| gather(pole, embedded));
    if !globals().ztshowmgr_ptr().is_null() && resolve(Pole::Port, embedded) != SCRIPT_ID as u32 {
        failures.push(format!("resolve should return the scheduled id, got {:#x}", resolve(Pole::Port, embedded)));
    }
    delete_show_info(show_info, 1);

    info!("{test_name}: state map and queries compared at base {:#x}", base());
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_LIFECYCLE_LIVE";
    let shows = crate::ztshowmgr::all_registered_shows();
    if shows.is_empty() {
        write_success_line(failure_log, &format!("{test_name} (skipped: no real shows)"));
        return false;
    }
    let mut failures = Vec::new();
    for &(id, show_info) in &shows {
        let show = show_info + 0x4;
        compare(&mut failures, &format!("show {id:#x} resolve"), |pole| resolve(pole, show));
        compare(&mut failures, &format!("show {id:#x} gather"), |pole| gather(pole, show));

        let header: u32 = get_from_memory(show + 0x34);
        let mut nodes = Vec::new();
        collect_tree_nodes(get_from_memory(header + 4), &mut nodes);
        let size: u32 = get_from_memory(show + 0x38);
        if size as usize != nodes.len() {
            failures.push(format!("show {id:#x}: script-state map size {size} but {} nodes", nodes.len()));
        }
    }
    info!("{test_name}: {} real shows", shows.len());
    finish_test(test_name, failures, failure_log)
}

const CLEAR_VTABLE_WORDS: usize = 3;
const FIXTURE_SHOW_ID: u16 = 0xfe51;
const CURRENT_SAVE_VERSION: u32 = 0x100;

/// Inserts a node per key (the order gives the tree its shape), each with a colour and a value derived from the key.
/// The values are not pointers to anything, so the map must be destroyed without `clear`.
fn build_state_map(show: u32, keys: &[u32]) {
    for &key in keys {
        let node = ztshowstate::find_or_insert_state_node(show + 0x34, key);
        save_to_memory(node, u8::from(key % 20 == 0));
        save_to_memory(node + 0x14, key * 0x1000);
    }
}

/// The map's size, the keys at the header's root, leftmost and rightmost, and `(key, value, colour, parent key)` of every
/// node in preorder, a missing child as `None`, so shapes compare exactly.
type StateMapDump = (u32, [u32; 3], Vec<Option<(u32, u32, u8, u32)>>);

fn dump_state_map(show: u32) -> StateMapDump {
    fn walk(node: u32, parent_key: u32, out: &mut Vec<Option<(u32, u32, u8, u32)>>) {
        if node == 0 {
            out.push(None);
            return;
        }
        let key: u32 = get_from_memory(node + 0x10);
        out.push(Some((key, get_from_memory(node + 0x14), get_from_memory(node), parent_key)));
        walk(get_from_memory(node + 0x8), key, out);
        walk(get_from_memory(node + 0xc), key, out);
    }
    let header: u32 = get_from_memory(show + 0x34);
    let ends = [0x4u32, 0x8, 0xc].map(|offset| {
        let node: u32 = get_from_memory(header + offset);
        if node == 0 || node == header { u32::MAX } else { get_from_memory(node + 0x10) }
    });
    let mut nodes = Vec::new();
    walk(get_from_memory(header + 0x4), u32::MAX, &mut nodes);
    (get_from_memory(show + 0x38), ends, nodes)
}

/// The `ZTShow`'s words without its script-state header pointer.
fn show_words(show: u32) -> Vec<u32> {
    let mut out = words(show, SHOW_SIZE / 4);
    out[0x34 / 4] = 0;
    out
}

static INIT_CALLS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

extern "thiscall" fn record_init(this: u32) -> u32 {
    INIT_CALLS.lock().unwrap().push(this);
    0x1234_5601
}

pub(crate) fn run_ztshow_init_clear_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_INIT_CLEAR_REAL_VS_PORT";
    let mut failures = Vec::new();
    let mut show = Box::new([0u32; SHOW_SIZE / 4]);

    for (label, use_clear) in [("init", false), ("clear", true)] {
        compare(&mut failures, label, |pole| {
            let this = fill(&mut show[..], 0);
            ztshow::construct_show(this);
            for offset in (0x4..0x18u32).chain(0x1c..0x34) {
                save_to_memory(this + offset, 0x5au8);
            }
            for key in [20u32, 10, 30] {
                ztshowscriptstate::create_show_script_state(this, key);
            }
            let result = match (pole, use_clear) {
                (Pole::Vanilla, false) => unsafe { SHOW_INIT.vanilla()(this as *const u32) },
                (Pole::Port, false) => ztshow::init_show(this).into(),
                (Pole::Hooked, false) => unsafe { SHOW_INIT.hooked()(this as *const u32) },
                (Pole::Vanilla, true) => unsafe { ztshow::CLEAR_WITH_RESULT.vanilla()(this as *const u32) },
                (Pole::Port, true) => ztshow::clear_show(this),
                (Pole::Hooked, true) => unsafe { ztshow::CLEAR_WITH_RESULT.hooked()(this as *const u32) },
            };
            let out = (result & 0xff, show_words(this), dump_state_map(this));
            ztshow::destruct_show(this);
            out
        });
    }

    let mut vtable = Box::new([0u32; CLEAR_VTABLE_WORDS]);
    vtable[1] = record_init as *const () as u32;
    compare(&mut failures, "clear dispatches through the vtable", |pole| {
        let this = fill(&mut show[..], 0);
        save_to_memory(this, vtable.as_ptr() as u32);
        INIT_CALLS.lock().unwrap().clear();
        let result = match pole {
            Pole::Vanilla => unsafe { ztshow::CLEAR_WITH_RESULT.vanilla()(this as *const u32) },
            Pole::Port => ztshow::clear_show(this),
            Pole::Hooked => unsafe { ztshow::CLEAR_WITH_RESULT.hooked()(this as *const u32) },
        };
        (result, INIT_CALLS.lock().unwrap().iter().map(|&called| called == this).collect::<Vec<_>>())
    });

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztshow_delete_assign_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_DELETE_ASSIGN_REAL_VS_PORT";
    let mut failures = Vec::new();
    prime(&[TREE_NODE_SIZE]);

    for flags in [0u8, 1] {
        compare(&mut failures, &format!("ZTShow deleting destructor flags {flags}"), |pole| {
            let this = unsafe { OPERATOR_NEW.original()(SHOW_SIZE as u32) } as u32;
            unsafe { std::ptr::write_bytes(this as *mut u8, 0, SHOW_SIZE) };
            let mut blocks = Blocks::default();
            ztshow::construct_show(this);
            link_state_nodes(&mut blocks, this);
            let returned = match pole {
                Pole::Vanilla => unsafe { SHOW_DELETING_DESTRUCTOR.vanilla()(this as *const u32, flags) as u32 },
                Pole::Port => {
                    ztshow::delete_show(this, flags);
                    this
                }
                Pole::Hooked => unsafe { SHOW_DELETING_DESTRUCTOR.hooked()(this as *const u32, flags) as u32 },
            };
            let freed = blocks.freed();
            if flags == 0 {
                unsafe { openzt_detour::generated::standalone::OPERATOR_DELETE.original()(this) };
            }
            (returned == this, freed)
        });
    }

    const DEEP: &[u32] = &[40, 20, 60, 10, 30, 50, 70, 25, 35, 5];
    let shapes: [(&str, &[u32], &[u32]); 7] = [
        ("empty to empty", &[], &[]),
        ("empty to full", &[], &[20, 10, 30]),
        ("full to empty", &[20, 10, 30], &[]),
        ("replace", &[1, 2, 3], &[20, 10, 30]),
        ("root only", &[1], &[9]),
        ("deep", DEEP, DEEP),
        ("right spine", &[8, 4], &[1, 2, 3, 4, 5]),
    ];
    let mut dest = Box::new([0u32; SHOW_SIZE / 4]);
    let mut source = Box::new([0u32; SHOW_SIZE / 4]);
    for (label, dest_keys, source_keys) in shapes {
        let from = fill(&mut source[..], 0);
        ztshow::construct_show(from);
        for offset in (0x4..0x18u32).chain(0x1c..0x34).chain([0x3c]) {
            save_to_memory(from + offset, offset as u8 + 1);
        }
        build_state_map(from, source_keys);
        compare(&mut failures, &format!("operator= {label}"), |pole| {
            let this = fill(&mut dest[..], 0);
            ztshow::construct_show(this);
            build_state_map(this, dest_keys);
            let returned = match pole {
                Pole::Vanilla => unsafe { SHOW_ASSIGN.vanilla()(this as *const u32, from as i32) as u32 },
                Pole::Port => ztshow::assign_show(this, from),
                Pole::Hooked => unsafe { SHOW_ASSIGN.hooked()(this as *const u32, from as i32) as u32 },
            };
            let out = (returned == this, show_words(this), dump_state_map(this), dump_state_map(from));
            ztshow::destruct_show(this);
            out
        });
        ztshow::destruct_show(from);
    }

    compare(&mut failures, "operator= self", |pole| {
        let this = fill(&mut dest[..], 0);
        ztshow::construct_show(this);
        build_state_map(this, DEEP);
        match pole {
            Pole::Vanilla => unsafe {
                SHOW_ASSIGN.vanilla()(this as *const u32, this as i32);
            },
            Pole::Port => {
                ztshow::assign_show(this, this);
            }
            Pole::Hooked => unsafe {
                SHOW_ASSIGN.hooked()(this as *const u32, this as i32);
            },
        }
        let out = (show_words(this), dump_state_map(this));
        ztshow::destruct_show(this);
        out
    });

    finish_test(test_name, failures, failure_log)
}

fn save(pole: Pole, show: u32) -> (bool, Vec<u8>) {
    let dummy_file = 0u32;
    let file = &dummy_file as *const u32;
    io_redirect::begin_capture();
    let ok = match pole {
        Pole::Vanilla => unsafe { SHOW_SAVE.vanilla()(show as *const u32, file) },
        Pole::Port => ztshow::save_show(show, file as *const i8),
        Pole::Hooked => unsafe { SHOW_SAVE.hooked()(show as *const u32, file) },
    };
    (ok, io_redirect::end_capture())
}

struct Loaded {
    ok: bool,
    consumed: usize,
    words: Vec<u32>,
    /// Each script state's words, then the key it is filed under.
    states: Vec<Vec<u32>>,
}

/// Loads `bytes` into a newly constructed `ZTShow` in `buffer`.
fn load(pole: Pole, buffer: &mut [u32], bytes: Vec<u8>, version: u32) -> Loaded {
    let this = fill(buffer, 0);
    ztshow::construct_show(this);
    let dummy_file = 0u32;
    let file = &dummy_file as *const u32;
    io_redirect::begin_replay(bytes);
    let ok = match pole {
        Pole::Vanilla => unsafe { SHOW_LOAD.vanilla()(this as *const u32, file, version) },
        Pole::Port => ztshow::load_show(this, file, version),
        Pole::Hooked => unsafe { SHOW_LOAD.hooked()(this as *const u32, file, version) },
    };
    let consumed = io_redirect::replay_position();
    io_redirect::end_replay();

    let header: u32 = get_from_memory(this + 0x34);
    let mut nodes = Vec::new();
    collect_tree_nodes(get_from_memory(header + 4), &mut nodes);
    let states = nodes
        .iter()
        .map(|&node| {
            let mut state = words(get_from_memory(node + 0x14), 5);
            // The two bytes after the script id are padding the loader never writes.
            state[1] &= 0xffff;
            state.push(get_from_memory(node + 0x10));
            state
        })
        .collect();
    let words = show_words(this);
    ztshow::clear_show_script_states(this);
    ztshow::destruct_show(this);
    Loaded { ok, consumed, words, states }
}

fn compare_load(failures: &mut Vec<String>, what: &str, buffer: &mut [u32], bytes: &[u8], version: u32) {
    compare(failures, what, |pole| {
        let loaded = load(pole, buffer, bytes.to_vec(), version);
        (loaded.ok, loaded.consumed, loaded.words, loaded.states)
    });
}

pub(crate) fn run_ztshow_save_load_real_vs_port_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_SAVE_LOAD_REAL_VS_PORT";
    let mut failures = Vec::new();

    let show_mgr = [0u32; 0x44 / 4];
    let show_info = unsafe { OPERATOR_NEW.original()(SHOW_INFO_SIZE as u32) } as u32;
    construct_show_info(show_info);
    save_to_memory(show_info + 0x70, FIXTURE_SHOW_ID);
    let mgr = unsafe { ref_from_memory::<ZTShowMgr>(show_mgr.as_ptr() as u32) };
    if mgr.register_show(show_info as *const u32, false) != 1 {
        failures.push("could not register the fixture show".to_string());
    }

    let mut show = Box::new([0u32; SHOW_SIZE / 4]);
    let mut target = Box::new([0u32; SHOW_SIZE / 4]);
    for (label, show_id, state_keys) in [
        ("no show id", 0u16, &[] as &[u32]),
        ("unknown show id", FIXTURE_SHOW_ID + 1, &[7]),
        ("registered show id", FIXTURE_SHOW_ID, &[20, 10, 30, 5]),
    ] {
        let this = fill(&mut show[..], 0);
        ztshow::construct_show(this);
        save_to_memory(this + 0x4, 0x1234u16);
        save_to_memory(this + 0x6, show_id);
        save_to_memory(this + 0x8, 0x2345_6789u32);
        save_to_memory(this + 0xc, 0x2550u32);
        save_to_memory(this + 0x10, 0xdead_beefu32);
        save_to_memory(this + 0x14, 0x0bad_f00du32);
        for offset in 0x1c..0x34u32 {
            save_to_memory(this + offset, offset as u8);
        }
        for &key in state_keys {
            ztshowscriptstate::create_show_script_state(this, key);
        }
        compare(&mut failures, &format!("save, {label}"), |pole| save(pole, this));
        let (_, mut bytes) = with_vanilla(|| save(Pole::Vanilla, this));
        ztshow::clear_show_script_states(this);
        ztshow::destruct_show(this);

        for (manager, mgr_ptr) in [("with a manager", show_mgr.as_ptr() as u32), ("without a manager", 0)] {
            let _show_mgr_global = GlobalOverride::install_addr(global::ZT_SHOW_MGR, mgr_ptr);
            for version in [0x60, CURRENT_SAVE_VERSION] {
                compare_load(&mut failures, &format!("load version {version:#x}, {label}, {manager}"), &mut target[..], &bytes, version);
            }
            let loaded = load(Pole::Port, &mut target[..], bytes.clone(), CURRENT_SAVE_VERSION);
            let expected_info = if mgr_ptr != 0 && show_id == FIXTURE_SHOW_ID { show_info } else { 0 };
            let info = loaded.words[0x10 / 4];
            if !loaded.ok || loaded.consumed != bytes.len() || info != expected_info || loaded.states.len() != state_keys.len() {
                failures.push(format!(
                    "load, {label}, {manager}: ok={} consumed {}/{} info={info:#x} states={}",
                    loaded.ok,
                    loaded.consumed,
                    bytes.len(),
                    loaded.states.len()
                ));
            }
        }

        // Version 0x65 reads one more byte; a short stream fails.
        bytes.push(1);
        compare_load(&mut failures, &format!("load version 0x65, {label}"), &mut target[..], &bytes, 0x65);
        for length in [0, 3, 9, bytes.len() - 2] {
            compare(&mut failures, &format!("load of {length} bytes, {label}"), |pole| {
                let loaded = load(pole, &mut target[..], bytes[..length].to_vec(), 0x65);
                (loaded.ok, loaded.consumed)
            });
        }
    }

    mgr.unregister_show(FIXTURE_SHOW_ID, show_info as *const u32, false);
    delete_show_info(show_info, 1);
    finish_test(test_name, failures, failure_log)
}

/// Every real show saved and loaded back, alone and as part of its whole `ZTShowInfo`.
pub(crate) fn run_ztshow_save_load_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSHOW_SAVE_LOAD_LIVE";
    let shows = crate::ztshowmgr::all_registered_shows();
    if shows.is_empty() {
        write_success_line(failure_log, &format!("{test_name} (skipped: no real shows)"));
        return false;
    }
    let mut failures = Vec::new();
    let mut target = Box::new([0u32; SHOW_SIZE / 4]);
    for &(id, show_info) in &shows {
        let show = show_info + 0x4;
        compare(&mut failures, &format!("show {id:#x} save"), |pole| save(pole, show));
        let (ok, bytes) = with_vanilla(|| save(Pole::Vanilla, show));
        compare_load(&mut failures, &format!("show {id:#x} load"), &mut target[..], &bytes, CURRENT_SAVE_VERSION);
        let loaded = load(Pole::Hooked, &mut target[..], bytes.clone(), CURRENT_SAVE_VERSION);
        let saved_words = show_words(show);
        let restored = [0x4, 0x8, 0xc, 0x10, 0x14].iter().all(|&offset| loaded.words[offset / 4] == saved_words[offset / 4]);
        if !ok || !loaded.ok || loaded.consumed != bytes.len() || !restored {
            failures.push(format!(
                "show {id:#x}: saved {saved_words:x?}, loaded {:x?}, {}/{} bytes",
                loaded.words,
                loaded.consumed,
                bytes.len()
            ));
        }

        let dummy_file = 0u32;
        let save_info = |info: u32| {
            io_redirect::begin_capture();
            let ok = unsafe { INFO_SAVE.hooked()(info as *const u32, &dummy_file as *const u32 as *const i8) };
            (ok, io_redirect::end_capture())
        };
        let (ok_before, before) = save_info(show_info);
        let copy = unsafe { OPERATOR_NEW.original()(SHOW_INFO_SIZE as u32) } as u32;
        construct_show_info(copy);
        io_redirect::begin_replay(before.clone());
        let ok_load = unsafe { INFO_LOAD.hooked()(copy as *const u32, &dummy_file as *const u32, CURRENT_SAVE_VERSION) };
        io_redirect::end_replay();
        let (ok_after, after) = save_info(copy);
        if !ok_before || !ok_load || !ok_after || before != after {
            failures.push(format!(
                "show {id:#x}: ZTShowInfo round trip differs ({ok_before}, {ok_load}, {ok_after}, {} and {} bytes)",
                before.len(),
                after.len()
            ));
        }
        ztshow::clear_show_script_states(copy + 0x4);
        delete_show_info(copy, 1);
        info!("{test_name}: show {id:#x} saves as {} bytes, its ZTShow as {}", before.len(), bytes.len());
    }
    finish_test(test_name, failures, failure_log)
}
