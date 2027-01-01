//! `BFScenarioMgr`: the scenario manager's construction, tick, goal list, save and load, scenario loading and the scenario tree.
//!
//! `ZTScenarioMgr` (the global `GLOBAL_ZTScenarioMgr`) extends `BFScenarioMgr` and overrides `beginScenario`,
//! `resumeScenario`, `endScenario` and `prepareScenario`; everything else here is shared. The manager's layout is
//! vanilla's, because un-ported UI code (`_updateScenarioInfo`, `_fillScenarioList`, `_completeCurrentGoal`) walks it:
//!
//! | Offset | Field |
//! |---|---|
//! | `+0x08` | scenario tree head (`map<string, info>`), count at `+0x0c` |
//! | `+0x14` | milliseconds since the goals were last updated |
//! | `+0x18` | the scenario's `BFConfigFile` |
//! | `+0x24` | the loaded scenario's path (`{begin, end, cap}` string) |
//! | `+0x30` | state: 0 running, 1 won, 2 lost, 4 none |
//! | `+0x34` | `vector<goal*>` |
//! | `+0x40` | `vector<BFConfigFile>` of the `extragoals` files |
//!
//! The scenario tree is a `map<string, BFScenarioInfo>` keyed by the scenario's section name, filled by the constructor
//! from every scenario `.cfg`. Each `0x50`-byte node holds the name at `+0x10`, then the info: the `name` id at `+0x1c`,
//! the icon at `+0x20`, the scenario's path at `+0x2c`, its progress key (`unlocks`) at `+0x38` (all strings) and the
//! `locks` `vector<string>` at `+0x44`. `endScenario` writes the key through `sSetKey` when the scenario's result beats
//! the stored one.
//!
//! The path string at `+0x24` is a Rust-owned buffer once this port assigns it (see [`crate::owned_strings`]); the
//! destructor releases it either way, and nothing else in vanilla frees it. The scenario tree, its nodes and everything
//! the constructor builds come from vanilla's allocator.
//!
//! `beginScenario`, `prepareScenario` and `resumeScenario` here are `BFScenarioMgr`'s own and only ever flip the
//! state word (the shipped manager overrides all three). They answer `(old state & ~0xff) | 1` or 0 like vanilla,
//! and `endScenario` answers `(tree head & ~0xff) | 1`, which is garbage above the low byte by design.

use openzt_detour::generated::{poolalloc::DEALLOCATE_N_4, msvc_crt::FREAD as READ_BYTES_FROM_FILE, standalone::WRITE_BYTES_TO_FILE};

use std::ffi::c_void;

use openzt_detour::generated::{
    msvc_std_tree80::ERASE_SUBTREE_0X504FEC,
    standalone::FSEEK,
};

use super::state::{call_get_state, call_load, call_size, call_update, ftell, read_word, vector_entry, vector_len};
use crate::{
    bfentity::{APP, APP_GUARD, APP_GUARD_INIT},
    globals::get_module_base,
    owned_strings::{string_assign, string_bytes, string_release, StringSlot},
    resource_manager::vanilla_lookup,
    std_vectors,
    util::{function_at, get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_rbtree::{rb_string_map_find_or_insert_with, rb_tree_new, walk_nodes},
    vanilla_string::{self, c_string_bytes},
};

/// The vanilla layout of a `BFScenarioMgr`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct BFScenarioMgrLayout {
    vtable: u32,
    _gap_4: [u8; 0x4],
    pub tree_head: u32,
    pub tree_count: u32,
    _gap_10: [u8; 0x4],
    pub tick: u32,
    pub config: [u32; 3],
    /// Scenario file path string.
    pub path: [u32; 3],
    /// Non-zero while a scenario is running.
    pub state: u32,
    pub goals: [u32; 3],
    _gap_40: [u8; 0xc],
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<BFScenarioMgrLayout>() == 0x4c);
    assert!(std::mem::offset_of!(BFScenarioMgrLayout, tree_head) == 0x8);
    assert!(std::mem::offset_of!(BFScenarioMgrLayout, tree_count) == 0xc);
    assert!(std::mem::offset_of!(BFScenarioMgrLayout, tick) == 0x14);
    assert!(std::mem::offset_of!(BFScenarioMgrLayout, config) == 0x18);
    assert!(std::mem::offset_of!(BFScenarioMgrLayout, path) == 0x24);
    assert!(std::mem::offset_of!(BFScenarioMgrLayout, state) == 0x30);
    assert!(std::mem::offset_of!(BFScenarioMgrLayout, goals) == 0x34);
};

/// Field offsets of a `BFScenarioMgr`.
pub(crate) mod mgr_offsets {
    use super::BFScenarioMgrLayout;
    use std::mem::offset_of;

    pub const TREE_HEAD: u32 = offset_of!(BFScenarioMgrLayout, tree_head) as u32;
    pub const TREE_COUNT: u32 = offset_of!(BFScenarioMgrLayout, tree_count) as u32;
    pub const TICK: u32 = offset_of!(BFScenarioMgrLayout, tick) as u32;
    pub const CONFIG: u32 = offset_of!(BFScenarioMgrLayout, config) as u32;
    pub const PATH: u32 = offset_of!(BFScenarioMgrLayout, path) as u32;
    pub const STATE: u32 = offset_of!(BFScenarioMgrLayout, state) as u32;
    pub const GOALS: u32 = offset_of!(BFScenarioMgrLayout, goals) as u32;
}

/// Field offsets of a scenario tree node (red-black tree node: links first, then the `map` entry).
pub(crate) mod node_offsets {
    pub const PARENT: u32 = 0x04;
    pub const LEFT: u32 = 0x08;
    pub const RIGHT: u32 = 0x0c;
    pub const NAME: u32 = 0x10;
    pub const ID: u32 = 0x1c;
    pub const ICON: u32 = 0x20;
    pub const PATH: u32 = 0x2c;
    pub const KEY: u32 = 0x38;
    pub const LOCKS: u32 = 0x44;
}

/// The size of a scenario tree node, the head included.
pub(crate) const SCENARIO_NODE_SIZE: u32 = 0x50;
/// The capacity the constructor gives the path string and each string of a scenario block being read.
const STRING_CAPACITY: u32 = 8;
/// A `std::string`, the element of the `locks` vector.
const STRING_SIZE: u32 = 12;
/// Scenario files with a longer name are skipped.
const MAX_FILE_NAME_LENGTH: usize = 12;

/// `BFScenarioMgr`'s vtable slots, as byte offsets.
pub(crate) mod slot {
    pub const LOAD_PATH: u32 = 0x04;
    pub const RESUME: u32 = 0x10;
    pub const END: u32 = 0x18;
    pub const ABORT: u32 = 0x1c;
    pub const PREPARE: u32 = 0x2c;
}

/// `BFScenarioGoal`'s slots used here.
mod goal_slot {
    pub const DESTRUCTOR: u32 = 0x00;
    pub const LOAD_STATE: u32 = 0x10;
    pub const SAVE: u32 = 0x20;
}

/// The goals update once this many milliseconds have passed.
const TICK_THRESHOLD_MS: u32 = 0x5dc;

/// Saves from before this version used the older layout (the path, then the goal states, with no sizes).
const SAVE_VERSION_WITH_SIZES: u32 = 0x33;

const BFSCENARIOMGR_VTABLE_RVA: u32 = 0x0063_0dac - 0x40_0000;
const BFMGR_VTABLE_RVA: u32 = 0x0063_55c0 - 0x40_0000;
/// Head of vanilla's size-class freelist that holds a released scenario tree head.
const TREE_HEAD_FREELIST_RVA: u32 = 0x0063_8024 - 0x40_0000;
/// Set to 1 when `BFConfigFile::attempt` fails to open a scenario file (read by `gameopts::loadFile`).
const LOAD_FAILED_FLAG_RVA: u32 = 0x0063_bbe0 - 0x40_0000;

/// The pointer globals the four config-name getters read: the `[start]` section name, and each getter's key and default.
const START_SECTION_RVA: u32 = 0x0064_18c4 - 0x40_0000;
const CROWD_AMBIENTS_KEY_RVA: u32 = 0x0064_1890 - 0x40_0000;
const CROWD_AMBIENTS_DEFAULT_RVA: u32 = 0x0064_18e8 - 0x40_0000;
const WORLD_AMBIENTS_KEY_RVA: u32 = 0x0064_187c - 0x40_0000;
const WORLD_AMBIENTS_DEFAULT_RVA: u32 = 0x0064_18fc - 0x40_0000;
const CROWD_CONFIG_KEY_RVA: u32 = 0x0064_18a4 - 0x40_0000;
const CROWD_CONFIG_DEFAULT_RVA: u32 = 0x0064_18c8 - 0x40_0000;
const WORLD_CONFIG_KEY_RVA: u32 = 0x0064_18b4 - 0x40_0000;
const WORLD_CONFIG_DEFAULT_RVA: u32 = 0x0064_18d8 - 0x40_0000;
/// `getExpansionID` reads `[desc] expansion`.
const DESC_SECTION_RVA: u32 = 0x0063_e3ac - 0x40_0000;
const EXPANSION_KEY_RVA: u32 = 0x0063_e3e4 - 0x40_0000;

/// The pointer globals the constructor reads: the scenario files' name prefix and suffix, then the keys of a block.
const FILE_PREFIX_RVA: u32 = 0x0064_4278 - 0x40_0000;
const FILE_SUFFIX_RVA: u32 = 0x0064_4284 - 0x40_0000;
const NAME_KEY_RVA: u32 = 0x0064_4040 - 0x40_0000;
const ICON_KEY_RVA: u32 = 0x0064_4044 - 0x40_0000;
const SCENARIO_KEY_RVA: u32 = 0x0064_1530 - 0x40_0000;
const UNLOCKS_KEY_RVA: u32 = 0x0064_4054 - 0x40_0000;
const LOCKS_KEY_RVA: u32 = 0x0064_4048 - 0x40_0000;
/// The function the constructor calls after each scenario it lists, to keep the startup screen alive.
const STARTUP_CALLBACK_RVA: u32 = 0x0063_8140 - 0x40_0000;
/// The app object's installed expansion bits (`u16`).
const APP_EXPANSIONS: u32 = 0x444;

const SEEK_CUR: i32 = 1;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn pointer_global(rva: u32) -> u32 {
    get_from_memory::<u32>(module_address(rva))
}

unsafe fn fseek(file: u32, offset: i32, origin: i32) -> i32 {
    unsafe { FSEEK.hooked()(file as *const c_void, offset, origin) }
}

unsafe fn call_manager_slot(this: u32, offset: u32) -> u32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(this, offset)(this) }
}

/// The tree node after `node` in key order, as vanilla's `_Tree::iterator::operator++` finds it. The head node's right
/// link is its last node, which ends the walk.
pub(crate) fn tree_next(node: u32) -> u32 {
    use node_offsets::*;
    let right = get_from_memory::<u32>(node + RIGHT);
    if right != 0 {
        let mut next = right;
        loop {
            let left = get_from_memory::<u32>(next + LEFT);
            if left == 0 {
                return next;
            }
            next = left;
        }
    }
    let mut node = node;
    let mut parent = get_from_memory::<u32>(node + PARENT);
    if node == get_from_memory::<u32>(parent + RIGHT) {
        loop {
            node = parent;
            parent = get_from_memory::<u32>(node + PARENT);
            if node != get_from_memory::<u32>(parent + RIGHT) {
                break;
            }
        }
    }
    if get_from_memory::<u32>(node + RIGHT) != parent {
        node = parent;
    }
    node
}

fn tree_head(this: u32) -> u32 {
    get_from_memory::<u32>(this + mgr_offsets::TREE_HEAD)
}

/// The scenario tree's nodes in order.
pub(crate) fn tree_nodes(this: u32) -> Vec<u32> {
    let head = tree_head(this);
    let mut nodes = Vec::new();
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    while node != head && nodes.len() < 4096 {
        nodes.push(node);
        node = tree_next(node);
    }
    nodes
}

fn strings_equal(a_begin: u32, a_end: u32, b_begin: u32, b_end: u32) -> bool {
    let length = a_end.wrapping_sub(a_begin);
    length == b_end.wrapping_sub(b_begin) && (0..length).all(|i| get_from_memory::<u8>(a_begin + i) == get_from_memory::<u8>(b_begin + i))
}

/// `BFScenarioMgr::BFScenarioMgr` (`0x52428d`): an empty manager in state "none", its scenario tree filled from every
/// scenario file. Returns `this`.
///
/// The tree's comparator byte at `+0x10` is uninitialised stack in vanilla; it is zeroed here.
pub(crate) unsafe fn construct(this: u32) -> u32 {
    use mgr_offsets::*;
    save_to_memory(this + 4, 0u8);
    save_to_memory(this, module_address(BFMGR_VTABLE_RVA));
    rb_tree_new(this + TREE_HEAD, SCENARIO_NODE_SIZE);
    save_to_memory(this + TREE_HEAD + 8, 0u8);
    save_to_memory(this + TICK, 0u32);
    crate::bfconfigfile::construct(this + CONFIG);
    construct_empty_string(this + PATH);
    save_to_memory(this + STATE, 4u32);
    save_to_memory(this + GOALS, [0u32; 3]);
    save_to_memory(this, module_address(BFSCENARIOMGR_VTABLE_RVA));
    unsafe { read_scenario_files(this) };
    this
}

fn construct_empty_string(string: u32) {
    vanilla_string::construct_reserved(string, STRING_CAPACITY);
    save_to_memory(get_from_memory::<u32>(string + 4), 0u8);
}

unsafe fn read_scenario_files(this: u32) {
    let mut names = [0u32; 3];
    let names_address = names.as_mut_ptr() as u32;
    vanilla_lookup::find(names_address, Some(pointer_global(FILE_PREFIX_RVA)), pointer_global(FILE_SUFFIX_RVA));
    // A block with no `name` key keeps the id of the block before it. Vanilla's first value is uninitialised.
    let mut id = 0u32;
    for node in walk_nodes(get_from_memory(names_address)) {
        let file: u32 = get_from_memory(node + 0x10);
        if c_string_bytes(file).len() > MAX_FILE_NAME_LENGTH {
            continue;
        }
        let mut config = [0u32; 3];
        let config_address = config.as_mut_ptr() as u32;
        crate::bfconfigfile::construct(config_address);
        if crate::bfconfigfile::attempt(config_address, file) {
            let mut blocks = [0u32; 3];
            let blocks_address = blocks.as_mut_ptr() as u32;
            crate::bfconfigfile::get_blocks(config_address, blocks_address);
            let (begin, end): (u32, u32) = (get_from_memory(blocks_address), get_from_memory(blocks_address + 4));
            for block in (begin..end).step_by(4) {
                unsafe { read_scenario_block(this, config_address, get_from_memory(block), &mut id) };
            }
            std_vectors::free_buffer(blocks_address, 4);
        }
        crate::bfconfigfile::destroy(config_address);
    }
    crate::vanilla_rbtree::rb_tree_destroy(names_address, crate::vanilla_rbtree::SET_NODE_SIZE);
}

/// One `[block]` of a scenario file: its entry in the scenario tree, unless it names an expansion that is not installed.
unsafe fn read_scenario_block(this: u32, config: u32, block: u32, id: &mut u32) {
    let mut value = 0u32;
    let value_address = &raw mut value as u32;
    let mut strings = [[0u32; 3]; 3];
    let [icon, path, key] = strings.each_mut().map(|string| string.as_mut_ptr() as u32);
    for string in [icon, path, key] {
        construct_empty_string(string);
    }
    let mut locks = [0u32; 3];
    let locks_address = locks.as_mut_ptr() as u32;

    crate::bfconfigfile::get_int(config, block, pointer_global(NAME_KEY_RVA), id as *mut u32 as u32);
    for (string, key_rva) in [(icon, ICON_KEY_RVA), (path, SCENARIO_KEY_RVA), (key, UNLOCKS_KEY_RVA)] {
        let found = crate::bfconfigfile::get_string(config, block, pointer_global(key_rva), value_address);
        let text: u32 = get_from_memory(value_address);
        if found && text != 0 {
            vanilla_string::assign_range(string, text, text + c_string_bytes(text).len() as u32);
        }
    }

    let mut lock_names = [0u32; 3];
    let lock_names_address = lock_names.as_mut_ptr() as u32;
    crate::bfconfigfile::get_string_list(config, lock_names_address, block, pointer_global(LOCKS_KEY_RVA));
    let (begin, end): (u32, u32) = (get_from_memory(lock_names_address), get_from_memory(lock_names_address + 4));
    for lock in (begin..end).step_by(4) {
        push_string(locks_address, get_from_memory(lock));
    }

    let mut expansion = 0u32;
    let expansion_address = &raw mut expansion as u32;
    let listed = !crate::bfconfigfile::get_int(config, block, pointer_global(EXPANSION_KEY_RVA), expansion_address)
        || expansion_installed(get_from_memory(expansion_address));
    if listed {
        let node = scenario_node(this, block);
        save_to_memory(node + node_offsets::ID, *id);
        vanilla_string::assign(node + node_offsets::ICON, icon);
        vanilla_string::assign(node + node_offsets::PATH, path);
        vanilla_string::assign(node + node_offsets::KEY, key);
        assign_strings(node + node_offsets::LOCKS, locks_address);
        let callback: u32 = get_from_memory(module_address(STARTUP_CALLBACK_RVA));
        if callback != 0 {
            unsafe { function_at::<unsafe extern "C" fn()>(callback)() };
        }
    }

    std_vectors::free_buffer(lock_names_address, 4);
    destroy_strings(locks_address);
    for string in [key, path, icon] {
        vanilla_string::free_buffer(string);
    }
}

fn expansion_installed(required: u32) -> bool {
    let guard = module_address(APP_GUARD - 0x40_0000);
    if get_from_memory::<u32>(guard) == 0 {
        save_to_memory(guard, APP_GUARD_INIT);
    }
    let installed = u32::from(get_from_memory::<u16>(module_address(APP - 0x40_0000) + APP_EXPANSIONS));
    installed & required == required
}

/// `map<string, BFScenarioInfo>::operator[]`: the node of the scenario called the C string at `name`, inserting one with
/// empty fields when absent.
fn scenario_node(this: u32, name: u32) -> u32 {
    use node_offsets::*;
    let text = c_string_bytes(name);
    let (node, _) = rb_string_map_find_or_insert_with(this + mgr_offsets::TREE_HEAD, &text, SCENARIO_NODE_SIZE, |node| {
        vanilla_string::construct_range(node + NAME, name, name + text.len() as u32);
        for field in [ICON, PATH, KEY] {
            vanilla_string::construct_range(node + field, 0, 0);
        }
        save_to_memory(node + LOCKS, [0u32; 3]);
    });
    node
}

/// `push_back` of a copy of the C string at `text` onto the `vector<string>` at `vector`.
fn push_string(vector: u32, text: u32) {
    let mut string = [0u32; 3];
    let string_address = string.as_mut_ptr() as u32;
    vanilla_string::construct_range(string_address, text, text + c_string_bytes(text).len() as u32);
    let (end, capacity_end): (u32, u32) = (get_from_memory(vector + 4), get_from_memory(vector + 8));
    if end == capacity_end {
        std_vectors::strings_insert_n(vector, end, string_address, 1);
    } else {
        vanilla_string::construct_copy(end, string_address);
        save_to_memory(vector + 4, end + STRING_SIZE);
    }
    vanilla_string::free_buffer(string_address);
}

/// `vector<string>::operator=` (`0x00524bc7`).
fn assign_strings(vector: u32, source: u32) {
    if vector == source {
        return;
    }
    let (source_begin, source_end): (u32, u32) = (get_from_memory(source), get_from_memory(source + 4));
    let count = (source_end - source_begin) / STRING_SIZE;
    let [mut begin, end, capacity_end]: [u32; 3] = get_from_memory(vector);
    if (capacity_end - begin) / STRING_SIZE < count {
        let buffer = std_vectors::allocate(count * STRING_SIZE);
        for index in 0..count {
            vanilla_string::construct_copy(buffer + index * STRING_SIZE, source_begin + index * STRING_SIZE);
        }
        destroy_strings(vector);
        begin = buffer;
        save_to_memory(vector, begin);
        save_to_memory(vector + 8, begin + count * STRING_SIZE);
    } else {
        let size = (end - begin) / STRING_SIZE;
        for index in 0..count.min(size) {
            vanilla_string::assign(begin + index * STRING_SIZE, source_begin + index * STRING_SIZE);
        }
        for index in size..count {
            vanilla_string::construct_copy(begin + index * STRING_SIZE, source_begin + index * STRING_SIZE);
        }
        for index in count..size {
            vanilla_string::free_buffer(begin + index * STRING_SIZE);
        }
    }
    save_to_memory(vector + 4, begin + count * STRING_SIZE);
}

/// `~vector<string>` (`0x00402466`).
fn destroy_strings(vector: u32) {
    let (begin, end): (u32, u32) = (get_from_memory(vector), get_from_memory(vector + 4));
    for string in (begin..end).step_by(STRING_SIZE as usize) {
        vanilla_string::free_buffer(string);
    }
    std_vectors::free_buffer(vector, STRING_SIZE);
}

/// `BFScenarioMgr::update` (`0x435a48`):while running, adds `delta` to the tick and, once it reaches 1500 ms, updates every
/// goal with the elapsed time, then ends the scenario (slot `+0x18`) when any goal has failed, timed out or all are complete.
pub(crate) unsafe fn update(this: u32, delta: u32) {
    use mgr_offsets::*;
    if get_from_memory::<u32>(this + STATE) != 0 {
        return;
    }
    let elapsed = get_from_memory::<u32>(this + TICK).wrapping_add(delta);
    save_to_memory(this + TICK, elapsed);
    if elapsed < TICK_THRESHOLD_MS {
        return;
    }
    let count = vector_len(this + GOALS);
    let mut outcome = 1u32;
    for index in 0..count {
        let goal = vector_entry(this + GOALS, index);
        unsafe { call_update(goal, get_from_memory::<u32>(this + TICK)) };
        match unsafe { call_get_state(goal) } {
            0 => outcome = 0,
            2 => {
                outcome = 2;
                break;
            }
            3 => {
                outcome = 3;
                break;
            }
            _ => {}
        }
    }
    save_to_memory(this + TICK, 0u32);
    if outcome != 0 {
        unsafe { call_manager_slot(this, slot::END) };
    }
}

/// `BFScenarioMgr::endScenario` (`0x48a726`): on a running manager, every goal is updated once with no time, the state becomes
/// won (1), or lost (2) when a goal is neither complete nor timed out, and the scenario's tree entry keeps the best result
/// in its progress key.
pub(crate) unsafe fn end_scenario(this: u32) -> u32 {
    use mgr_offsets::*;
    let state = get_from_memory::<u32>(this + STATE);
    if state != 0 {
        return state & 0xffff_ff00;
    }
    save_to_memory(this + STATE, 1u32);
    for index in 0..vector_len(this + GOALS) {
        let goal = vector_entry(this + GOALS, index);
        unsafe { call_update(goal, 0) };
        if !matches!(unsafe { call_get_state(goal) }, 1 | 3) {
            save_to_memory(this + STATE, 2u32);
        }
    }
    let head = tree_head(this);
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    while node != head {
        let path = (get_from_memory::<u32>(this + PATH), get_from_memory::<u32>(this + PATH + 4));
        let node_path = (get_from_memory::<u32>(node + node_offsets::PATH), get_from_memory::<u32>(node + node_offsets::PATH + 4));
        if strings_equal(path.0, path.1, node_path.0, node_path.1) {
            let key = node + node_offsets::KEY;
            if get_from_memory::<u32>(key) != get_from_memory::<u32>(key + 4) {
                let state = get_from_memory::<i32>(this + STATE);
                if state < crate::ztscenario::keys::s_get_key(key) {
                    crate::ztscenario::keys::s_set_key(key, state);
                }
            }
        }
        node = tree_next(node);
    }
    (head & 0xffff_ff00) | 1
}

/// What `beginScenario`, `prepareScenario` and `resumeScenario` of the base class share: a running manager (state 0)
/// answers 0 and stays; any other becomes `new_state` and answers `(old state & ~0xff) | 1`.
fn switch_state(this: u32, new_state: u32) -> i32 {
    let old = get_from_memory::<u32>(this + mgr_offsets::STATE);
    if old == 0 {
        return 0;
    }
    save_to_memory(this + mgr_offsets::STATE, new_state);
    ((old & 0xffff_ff00) | 1) as i32
}

/// `BFScenarioMgr::beginScenario` (`0x4c9bb2`): not running becomes running.
pub(crate) fn begin_scenario(this: u32) -> i32 {
    switch_state(this, 0)
}

/// `BFScenarioMgr::resumeScenario` (`0x4b27e8`): not running becomes running.
pub(crate) fn resume_scenario(this: u32) -> i32 {
    switch_state(this, 0)
}

/// `BFScenarioMgr::prepareScenario` (`0x58e33e`): not running becomes "none" (4).
pub(crate) fn prepare_scenario(this: u32) -> i32 {
    switch_state(this, 4)
}

/// `BFScenarioMgr::clearGoals` (`0x4b2a48`): deletes every goal through its deleting destructor and empties the vector.
pub(crate) unsafe fn clear_goals(this: u32) {
    use mgr_offsets::*;
    for index in 0..vector_len(this + GOALS) {
        let goal = vector_entry(this + GOALS, index);
        if goal != 0 {
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(goal, goal_slot::DESTRUCTOR)(goal, 1) };
        }
    }
    save_to_memory(this + GOALS + 4, get_from_memory::<u32>(this + GOALS));
}

/// `BFScenarioMgr::addGoal` (`0x58e030`): appends a goal; a null goal is ignored. The vector grows the way vanilla's does.
pub(crate) unsafe fn add_goal(this: u32, goal: u32) {
    if goal == 0 {
        return;
    }
    crate::vanilla_vector::push_word(this + mgr_offsets::GOALS, goal, |old_begin, bytes| {
        if old_begin != 0 {
            unsafe { DEALLOCATE_N_4.original()(old_begin as *const u32, (bytes >> 2) as i32) };
        }
    });
}

/// `BFScenarioMgr::abortScenario` (`0x4b2a7f`): deletes the goals, releases the config, empties the path and sets the state to
/// "none" (4).
pub(crate) unsafe fn abort_scenario(this: u32) {
    use mgr_offsets::*;
    unsafe {
        clear_goals(this);
        crate::bfconfigfile::release(this + CONFIG);
    }
    let path_begin = get_from_memory::<u32>(this + PATH);
    if path_begin != get_from_memory::<u32>(this + PATH + 4) {
        save_to_memory(path_begin, 0u8);
        save_to_memory(this + PATH + 4, path_begin);
    }
    save_to_memory(this + STATE, 4u32);
}

/// `BFScenarioMgr::loadScenario(path)` (`0x58de19`): opens the scenario file in the manager's config, prepares through slot
/// `+0x2c` (which releases the config again on failure) and remembers the path.
pub(crate) unsafe fn load_scenario_path(this: u32, path: u32) -> bool {
    use mgr_offsets::*;
    if !crate::bfconfigfile::attempt(this + CONFIG, path) {
        save_to_memory(module_address(LOAD_FAILED_FLAG_RVA), 1u32);
        return false;
    }
    if !low_byte_bool(unsafe { call_manager_slot(this, slot::PREPARE) }) {
        crate::bfconfigfile::release(this + CONFIG);
        return false;
    }
    let text = c_string_bytes(path);
    unsafe { string_assign((this + PATH) as StringSlot, &text) };
    true
}

/// `BFScenarioMgr::loadScenario(index)` (`0x58eb71`): loads the scenario path of the `index`th entry of the scenario tree.
pub(crate) unsafe fn load_scenario_index(this: u32, index: u32) -> bool {
    if index >= get_from_memory::<u32>(this + mgr_offsets::TREE_COUNT) {
        return false;
    }
    let head = tree_head(this);
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    for _ in 0..index {
        node = tree_next(node);
    }
    let path = get_from_memory::<u32>(node + node_offsets::PATH);
    low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(this, slot::LOAD_PATH)(this, path) })
}

/// `BFScenarioMgr::unlockAllScenarios` (`0x6000d3`): writes progress key 0 for every scenario in the tree.
pub(crate) unsafe fn unlock_all_scenarios(this: u32) {
    let head = tree_head(this);
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    while node != head {
        crate::ztscenario::keys::s_set_key(node + node_offsets::KEY, 0);
        node = tree_next(node);
    }
}

/// `BFScenarioMgr::getName(int)` (`0x004cae17`): returns the name string ID (`node + 0x1c`) of the `index`th entry
/// in the scenario tree.
pub(crate) unsafe fn get_name_by_index(this: u32, index: i32) -> u32 {
    let head = tree_head(this);
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    for _ in 0..(index as u32) {
        node = tree_next(node);
    }
    get_from_memory::<u32>(node + node_offsets::ID)
}

/// `BFScenarioMgr::hasCompleted(uint)` (`0x004cae6a`): returns `false` if `index` is out of range, else
/// `sIsCompleted` on the `index`th scenario tree entry's key string (`node + 0x38`).
pub(crate) unsafe fn has_completed(this: u32, index: u32) -> bool {
    if index >= get_from_memory::<u32>(this + mgr_offsets::TREE_COUNT) {
        return false;
    }
    let head = tree_head(this);
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    for _ in 0..index {
        node = tree_next(node);
    }
    crate::ztscenario::keys::s_is_completed(node + node_offsets::KEY)
}

/// `BFScenarioMgr::isUnlocked(uint)` (`0x0058eb28`): returns `false` if `index` is out of range, else
/// `sIsUnlocked` on the `index`th scenario tree entry's locks vector (`node + 0x44`).
pub(crate) unsafe fn is_unlocked(this: u32, index: u32) -> bool {
    if index >= get_from_memory::<u32>(this + mgr_offsets::TREE_COUNT) {
        return false;
    }
    let head = tree_head(this);
    let mut node = get_from_memory::<u32>(head + node_offsets::LEFT);
    for _ in 0..index {
        node = tree_next(node);
    }
    crate::ztscenario::keys::s_is_unlocked(node + node_offsets::LOCKS)
}

/// `getString` of a `[start]` key into a default; the pointer is into the config, or the default.
unsafe fn start_string(this: u32, key_rva: u32, default_rva: u32) -> u32 {
    let mut value = pointer_global(default_rva);
    let section = pointer_global(START_SECTION_RVA);
    let key = pointer_global(key_rva);
    crate::bfconfigfile::get_string(this + mgr_offsets::CONFIG, section, key, &raw mut value as u32);
    value
}

/// `BFScenarioMgr::getCrowdAmbientsName` (`0x592632`): `[start] crowdAmbients`.
pub(crate) unsafe fn crowd_ambients_name(this: u32) -> u32 {
    unsafe { start_string(this, CROWD_AMBIENTS_KEY_RVA, CROWD_AMBIENTS_DEFAULT_RVA) }
}

/// `BFScenarioMgr::getWorldAmbientsName` (`0x592659`): `[start] worldAmbients`.
pub(crate) unsafe fn world_ambients_name(this: u32) -> u32 {
    unsafe { start_string(this, WORLD_AMBIENTS_KEY_RVA, WORLD_AMBIENTS_DEFAULT_RVA) }
}

/// `BFScenarioMgr::getCrowdConfigName` (`0x592680`): `[start] crowdConfig`.
pub(crate) unsafe fn crowd_config_name(this: u32) -> u32 {
    unsafe { start_string(this, CROWD_CONFIG_KEY_RVA, CROWD_CONFIG_DEFAULT_RVA) }
}

/// `BFScenarioMgr::getWorldConfigName` (`0x5926a7`): `[start] worldConfig`.
pub(crate) unsafe fn world_config_name(this: u32) -> u32 {
    unsafe { start_string(this, WORLD_CONFIG_KEY_RVA, WORLD_CONFIG_DEFAULT_RVA) }
}

/// `BFScenarioMgr::getExpansionID` (`0x453530`): `[desc] expansion`, 0 when the key is missing.
pub(crate) unsafe fn expansion_id(this: u32) -> u32 {
    let mut value = 0u32;
    let section = pointer_global(DESC_SECTION_RVA);
    let key = pointer_global(EXPANSION_KEY_RVA);
    crate::bfconfigfile::get_int(this + mgr_offsets::CONFIG, section, key, &raw mut value as u32);
    value
}

unsafe fn write_bytes(address: u32, size: u32, file: u32) -> bool {
    unsafe { WRITE_BYTES_TO_FILE.hooked()(address as *const u32, size, 1, file as *const i8) == 1 }
}

/// `BFScenarioMgr::save` (`0x47a6e2`): an empty path is a lone zero word. Otherwise: the byte count of what follows, the path
/// length and bytes, the byte count of the goal states, then every goal's own save.
pub(crate) unsafe fn save(this: u32, file: u32) -> bool {
    use mgr_offsets::*;
    let path_begin = get_from_memory::<u32>(this + PATH);
    let path_end = get_from_memory::<u32>(this + PATH + 4);
    if path_begin == path_end {
        let zero = 0u32;
        return unsafe { write_bytes(&raw const zero as u32, 4, file) };
    }
    let goal_count = vector_len(this + GOALS);
    let mut words = 0i32;
    for index in 0..goal_count {
        words = words.wrapping_add(unsafe { call_size(vector_entry(this + GOALS, index)) });
    }
    let path_length = path_end.wrapping_sub(path_begin);
    let goal_bytes = (words as u32).wrapping_mul(4);
    let total = goal_bytes.wrapping_add(8).wrapping_add(path_length);
    let ok = unsafe {
        let first = write_bytes(&raw const total as u32, 4, file);
        let second = write_bytes(&raw const path_length as u32, 4, file);
        let third = write_bytes(get_from_memory::<u32>(this + PATH), path_length, file);
        let fourth = write_bytes(&raw const goal_bytes as u32, 4, file);
        first && second && third && fourth
    };
    for index in 0..goal_count {
        let goal = vector_entry(this + GOALS, index);
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(goal, goal_slot::SAVE)(goal, file) };
    }
    ok
}

/// Makes the path string exactly `length` bytes: the old text cut short, or padded with zero bytes.
unsafe fn resize_path(this: u32, length: u32) {
    let slot = (this + mgr_offsets::PATH) as StringSlot;
    let mut bytes = unsafe { string_bytes(slot) }.to_vec();
    bytes.resize(length as usize, 0);
    unsafe { string_assign(slot, &bytes) };
}

unsafe fn call_load_path(this: u32) -> bool {
    let path = get_from_memory::<u32>(this + mgr_offsets::PATH);
    low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(this, slot::LOAD_PATH)(this, path) })
}

unsafe fn call_goal_load_state(goal: u32, state: u32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(goal, goal_slot::LOAD_STATE)(goal, state) }
}

/// Reads `length` bytes into the path string's buffer.
unsafe fn read_path(this: u32, length: u32, file: u32) -> bool {
    let buffer = get_from_memory::<u32>(this + mgr_offsets::PATH);
    unsafe { READ_BYTES_FROM_FILE.hooked()(buffer as *const u32, length, 1, file as *const u8) == 1 }
}

/// `BFScenarioMgr::load` (`0x58f97d`). The first word is the saved byte count: 0 means no scenario (the manager is aborted),
/// and a manager that is not running skips the data. The path is read (the older layout, below version `0x33`, has the path
/// bytes straight after the count and no goal sizes), the scenario is loaded and resumed, and then each goal reads its own state
/// within the saved goal bytes; goals the save does not cover are reset, and saved words with no goal are skipped.
pub(crate) unsafe fn load(this: u32, file: u32, version: u32) -> bool {
    use mgr_offsets::*;
    let mut size = 0u32;
    if !unsafe { read_word(&raw mut size as u32, file) } {
        return false;
    }
    if get_from_memory::<u32>(this + STATE) == 0 {
        return unsafe { fseek(file, size as i32, SEEK_CUR) } == 0;
    }
    if size == 0 {
        unsafe { call_manager_slot(this, slot::ABORT) };
        return true;
    }
    if version < SAVE_VERSION_WITH_SIZES {
        return unsafe { load_old_layout(this, file, size) };
    }

    unsafe { call_manager_slot(this, slot::ABORT) };
    let mut path_length = 0u32;
    if !unsafe { read_word(&raw mut path_length as u32, file) } {
        return false;
    }
    unsafe { resize_path(this, path_length) };
    if !unsafe { read_path(this, path_length, file) } || !unsafe { call_load_path(this) } {
        return false;
    }
    let resumed = low_byte_bool(unsafe { call_manager_slot(this, slot::RESUME) });
    let mut goal_bytes = 0u32;
    if !unsafe { read_word(&raw mut goal_bytes as u32, file) } {
        return false;
    }
    let end = unsafe { ftell(file) }.wrapping_add(goal_bytes as i32);
    let goal_count = vector_len(this + GOALS);
    let saved_words = goal_bytes >> 2;
    let mut index = 0u32;
    if saved_words != 0 {
        loop {
            if unsafe { ftell(file) } >= end {
                break;
            }
            if index < goal_count {
                unsafe { call_load(vector_entry(this + GOALS, index), file, version, end) };
            } else {
                unsafe { fseek(file, 4, SEEK_CUR) };
            }
            index += 1;
            if index >= saved_words {
                break;
            }
        }
    }
    for goal_index in index..goal_count {
        unsafe { call_goal_load_state(vector_entry(this + GOALS, goal_index), 0) };
    }
    resumed && unsafe { ftell(file) } == end
}

/// The part of [`load`] for saves from before version `0x33`: `size` is the path length, the goals have no state in the save.
unsafe fn load_old_layout(this: u32, file: u32, size: u32) -> bool {
    use mgr_offsets::*;
    unsafe { resize_path(this, size) };
    if !unsafe { read_path(this, size, file) } || !unsafe { call_load_path(this) } {
        return false;
    }
    let resumed = low_byte_bool(unsafe { call_manager_slot(this, slot::RESUME) });
    for index in 0..vector_len(this + GOALS) {
        unsafe { call_goal_load_state(vector_entry(this + GOALS, index), 0) };
    }
    resumed
}

/// Empties a red-black tree whose head is the pointer at `tree`, such as the manager's `+0x08`: the nodes go back to
/// vanilla's pool through `erase_subtree`, and the head is reset to an empty tree.
pub(crate) unsafe fn clear_tree(tree: u32, count_offset: u32, erase_subtree: u32) {
    if get_from_memory::<u32>(tree + count_offset) == 0 {
        return;
    }
    let head = get_from_memory::<u32>(tree);
    unsafe { function_at::<unsafe extern "thiscall" fn(u32, u32)>(erase_subtree)(tree, get_from_memory::<u32>(head + node_offsets::PARENT)) };
    save_to_memory(head + node_offsets::LEFT, head);
    save_to_memory(head + node_offsets::PARENT, 0u32);
    save_to_memory(head + node_offsets::RIGHT, head);
    save_to_memory(tree + count_offset, 0u32);
}

/// Hands a tree's head node back to the size-class freelist at `freelist`.
pub(super) fn release_head(tree: u32, freelist: u32) {
    let head = get_from_memory::<u32>(tree);
    if head != 0 {
        save_to_memory(head, get_from_memory::<u32>(freelist));
        save_to_memory(freelist, head);
    }
}

/// `BFScenarioMgr::~BFScenarioMgr` without the delete (`0x504e6a`): aborts, empties the scenario tree, releases the goal vector,
/// the path and the config, hands both tree heads back to their freelists and restores `BFMgr`'s vtable. Returns the
/// scenario tree's head, which is what vanilla leaves in `EAX`.
pub(crate) unsafe fn destruct(this: u32) -> u32 {
    use mgr_offsets::*;
    save_to_memory(this, module_address(BFSCENARIOMGR_VTABLE_RVA));
    unsafe {
        abort_scenario(this);
        clear_tree(this + TREE_HEAD, 4, ERASE_SUBTREE_0X504FEC.address);
        let goals_begin = get_from_memory::<u32>(this + GOALS);
        let goals_capacity = get_from_memory::<u32>(this + GOALS + 8);
        DEALLOCATE_N_4.original()(goals_begin as *const u32, (goals_capacity.wrapping_sub(goals_begin) as i32) >> 2);
        string_release((this + PATH) as StringSlot);
        crate::bfconfigfile::release(this + CONFIG);
        crate::bfconfigfile::destroy_sections(this + CONFIG);
    }
    unsafe { clear_tree(this + TREE_HEAD, 4, ERASE_SUBTREE_0X504FEC.address) };
    release_head(this + TREE_HEAD, module_address(TREE_HEAD_FREELIST_RVA));
    save_to_memory(this, module_address(BFMGR_VTABLE_RVA));
    get_from_memory::<u32>(this + TREE_HEAD)
}

/// `BFScenarioMgr`'s scalar deleting destructor (`0x600019`): [`destruct`], then `operator delete` when the low bit of `flags` is set.
pub(crate) unsafe fn deleting_destruct(this: u32, flags: u8) -> u32 {
    unsafe { destruct(this) };
    if flags & 1 != 0 {
        unsafe { super::ztscenariomgr::free_manager(this) };
    }
    this
}

mod manager_detours {
    use openzt_detour::generated::bfscenariomgr::{
        ABORT_SCENARIO, ADD_GOAL, BEGIN_SCENARIO, CLEAR_GOALS, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, END_SCENARIO, GET_CROWD_AMBIENTS_NAME,
        GET_CROWD_CONFIG_NAME, GET_EXPANSION_ID, GET_NAME_0, GET_WORLD_AMBIENTS_NAME, GET_WORLD_CONFIG_NAME, HAS_COMPLETED, IS_UNLOCKED, LOAD,
        LOAD_SCENARIO_0, LOAD_SCENARIO_1, PREPARE_SCENARIO, RESUME_SCENARIO, SAVE, UNLOCK_ALL_SCENARIOS, UPDATE,
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(CONSTRUCTOR)]
        unsafe extern "thiscall" fn constructor_detour(this: *const u32) -> *const u32 {
            unsafe { construct(this as u32) as *const u32 }
        }

        #[detour(UPDATE)]
        unsafe extern "thiscall" fn update_detour(this: *const u32, delta: u32) {
            unsafe { update(this as u32, delta) }
        }

        #[detour(GET_EXPANSION_ID)]
        unsafe extern "thiscall" fn get_expansion_id_detour(this: *const u32) -> u32 {
            unsafe { expansion_id(this as u32) }
        }

        #[detour(SAVE)]
        unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
            unsafe { save(this as u32, file as u32) }
        }

        #[detour(END_SCENARIO)]
        unsafe extern "thiscall" fn end_scenario_detour(this: *const u32) -> bool {
            low_byte_bool(unsafe { end_scenario(this as u32) })
        }

        #[detour(RESUME_SCENARIO)]
        unsafe extern "thiscall" fn resume_scenario_detour(this: *const u32) -> i32 {
            resume_scenario(this as u32)
        }

        #[detour(ABORT_SCENARIO)]
        unsafe extern "thiscall" fn abort_scenario_detour(this: *const u32) {
            unsafe { abort_scenario(this as u32) }
        }

        #[detour(BEGIN_SCENARIO)]
        unsafe extern "thiscall" fn begin_scenario_detour(this: *const u32, _flag: i32) -> bool {
            low_byte_bool(begin_scenario(this as u32) as u32)
        }

        #[detour(PREPARE_SCENARIO)]
        unsafe extern "thiscall" fn prepare_scenario_detour(this: *const u32) -> i32 {
            prepare_scenario(this as u32)
        }

        #[detour(LOAD_SCENARIO_0)]
        unsafe extern "thiscall" fn load_scenario_path_detour(this: *const u32, path: *const i8) -> bool {
            unsafe { load_scenario_path(this as u32, path as u32) }
        }

        #[detour(LOAD_SCENARIO_1)]
        unsafe extern "thiscall" fn load_scenario_index_detour(this: *const u32, index: u32) -> bool {
            unsafe { load_scenario_index(this as u32, index) }
        }

        #[detour(LOAD)]
        unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
            unsafe { load(this as u32, file as u32, version) }
        }

        #[detour(GET_CROWD_AMBIENTS_NAME)]
        unsafe extern "fastcall" fn get_crowd_ambients_name_detour(this: i32) -> *const u8 {
            unsafe { crowd_ambients_name(this as u32) as *const u8 }
        }

        #[detour(GET_WORLD_AMBIENTS_NAME)]
        unsafe extern "fastcall" fn get_world_ambients_name_detour(this: i32) -> *const u8 {
            unsafe { world_ambients_name(this as u32) as *const u8 }
        }

        #[detour(GET_CROWD_CONFIG_NAME)]
        unsafe extern "fastcall" fn get_crowd_config_name_detour(this: i32) -> *const u8 {
            unsafe { crowd_config_name(this as u32) as *const u8 }
        }

        #[detour(GET_WORLD_CONFIG_NAME)]
        unsafe extern "fastcall" fn get_world_config_name_detour(this: i32) -> *const u8 {
            unsafe { world_config_name(this as u32) as *const u8 }
        }

        #[detour(UNLOCK_ALL_SCENARIOS)]
        unsafe extern "fastcall" fn unlock_all_scenarios_detour(this: i32) {
            unsafe { unlock_all_scenarios(this as u32) }
        }

        #[detour(GET_NAME_0)]
        unsafe extern "thiscall" fn get_name_by_index_detour(this: *const u32, index: i32) -> u32 {
            unsafe { get_name_by_index(this as u32, index) }
        }

        #[detour(HAS_COMPLETED)]
        unsafe extern "thiscall" fn has_completed_detour(this: *const u32, index: u32) -> u32 {
            u32::from(unsafe { has_completed(this as u32, index) })
        }

        #[detour(IS_UNLOCKED)]
        unsafe extern "thiscall" fn is_unlocked_detour(this: *const u32, index: u32) -> u32 {
            u32::from(unsafe { is_unlocked(this as u32, index) })
        }

        #[detour(CLEAR_GOALS)]
        unsafe extern "thiscall" fn clear_goals_detour(this: *const u32) {
            unsafe { clear_goals(this as u32) }
        }

        #[detour(ADD_GOAL)]
        unsafe extern "thiscall" fn add_goal_detour(this: *const u32, goal: *const c_void) {
            unsafe { add_goal(this as u32, goal as u32) }
        }

        #[detour(DESTRUCTOR_0)]
        unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
            unsafe { destruct(this as u32) as *const u32 }
        }

        #[detour(DESTRUCTOR_1)]
        unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
            unsafe { deleting_destruct(this as u32, flags) as *const u32 }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise scenario manager detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    manager_detours::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::manager_detours::detour_status()
    }
}
