//! `ZTShowInfo`'s construction, copy construction and destruction. The object is `0xa8` bytes: vtable, the embedded `ZTShow` at
//! `+0x4`, the map of per-unit-type show scripts at `+0x44`, three vanilla vectors (`+0x50` unit types, `+0x5c`
//! events) and scalar counters. Every block comes from and returns to vanilla's allocator.

use crate::ztshow::layout::info_offsets;
use crate::ztshow::layout::show_offsets;
use crate::ztshow::layout::species_offsets;
use crate::ztshow::layout::state_offsets;
use openzt_detour::generated::standalone::OPERATOR_DELETE;

use crate::{
    globals::get_module_base,
    std_containers::word_insert_range,
    std_vectors,
    util::{get_from_memory, save_to_memory},
    vanilla_list::{self, WORD_NODE_SIZE},
    vanilla_pool,
};

use super::{
    super::show::{construct_show, destruct_show},
    species_records::{clear_species_tree, SPECIES_NODE_SIZE},
    schedule::{ai_time, set_show_frequency},
};

const RVA_SHOW_INFO_VTABLE: u32 = 0x0023_53cc;
const RVA_SHOW_VTABLE: u32 = 0x0023_55a0;
const RVA_SHOW_STATE_VTABLE: u32 = 0x0023_55b8;
/// The size of a node of the show state's script-state map, whose value is two words.
const STATE_NODE_SIZE: u32 = 0x18;
const NODE_PARENT: u32 = 0x4;
const NODE_LEFT: u32 = 0x8;
const NODE_RIGHT: u32 = 0xc;
const DEFAULT_SHOW_FREQUENCY: i32 = 0x5a;
/// Size of one `BFEvent` in the event vector.
const EVENT_SIZE: i32 = 0x1c;

/// The map constructor (`0x004cc976`) for the per-unit-type show scripts at `tree` (`{header, size, byte}`).
pub(crate) fn construct_species_tree(tree: u32, tag: u8) {
    save_to_memory(tree, 0u32);
    let header = vanilla_pool::allocate_small(SPECIES_NODE_SIZE);
    save_to_memory(tree, header);
    save_to_memory(tree + 0x4, 0u32);
    save_to_memory(tree + 0x8, tag);
    save_to_memory(header, 0u8);
    save_to_memory(header + 0x4, 0u32);
    save_to_memory(header + 0x8, header);
    save_to_memory(header + 0xc, header);
}

/// Ports the constructor (`0x004cc890`).
pub fn construct_show_info(this: u32) -> u32 {
    construct_show(this + info_offsets::SHOW);
    construct_species_tree(this + info_offsets::SPECIES_MAP, (this >> 24) as u8);
    for offset in (0x50..=0x64u32).step_by(4) {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this + info_offsets::FREQUENCY, 1i32);
    save_to_memory(this + info_offsets::NEXT_SHOW_TIME, 0u32);
    save_to_memory(this + info_offsets::ID, 0u16);
    for offset in (0x74..=0xa4u32).step_by(4) {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_INFO_VTABLE);
    // Also stores the next show time at `+0x6c`.
    set_show_frequency(this, DEFAULT_SHOW_FREQUENCY);
    this
}

/// `ZTShowInfo::init` (`0x00610052`, vtable `+0x1c`): clears the id and the scheduled slot, then sets the next show
/// time to now and the frequency to the default, which reschedules when the frequency changes.
pub fn init_show_info(this: u32) -> bool {
    save_to_memory(this + info_offsets::ID, 0u16);
    save_to_memory(this + info_offsets::SCHEDULE_INDEX, 0u32);
    save_to_memory(this + info_offsets::NEXT_SHOW_TIME, ai_time());
    set_show_frequency(this, DEFAULT_SHOW_FREQUENCY);
    true
}

/// A `_Tree` node of `size` bytes under `parent`: the colour and value of `source`, no children.
fn copy_node(source: u32, parent: u32, size: u32, copy_value: fn(u32, u32)) -> u32 {
    let node = vanilla_pool::allocate_small(size);
    copy_value(node, source);
    save_to_memory(node, get_from_memory::<u8>(source));
    save_to_memory(node + NODE_PARENT, parent);
    save_to_memory(node + NODE_LEFT, [0u32; 2]);
    node
}

/// The subtree copy shared by the two tree copies (`0x005aa3f3`, `0x0046e006`): the top node, its right subtree, then
/// the left spine with each node's right subtree.
pub(in crate::ztshow) fn copy_subtree(source: u32, parent: u32, size: u32, copy_value: fn(u32, u32)) -> u32 {
    let top = copy_node(source, parent, size, copy_value);
    let right: u32 = get_from_memory(source + NODE_RIGHT);
    if right != 0 {
        save_to_memory(top + NODE_RIGHT, copy_subtree(right, top, size, copy_value));
    }
    let mut previous = top;
    let mut source: u32 = get_from_memory(source + NODE_LEFT);
    while source != 0 {
        let node = copy_node(source, previous, size, copy_value);
        save_to_memory(previous + NODE_LEFT, node);
        let right: u32 = get_from_memory(source + NODE_RIGHT);
        if right != 0 {
            save_to_memory(node + NODE_RIGHT, copy_subtree(right, node, size, copy_value));
        }
        previous = node;
        source = get_from_memory(source + NODE_LEFT);
    }
    top
}

/// The last node reached from `node` by following the child at `side`.
pub(in crate::ztshow) fn outermost(mut node: u32, side: u32) -> u32 {
    loop {
        let child: u32 = get_from_memory(node + side);
        if child == 0 {
            return node;
        }
        node = child;
    }
}

/// The copy constructor of a `{header*, size, byte}` tree with `size`-byte nodes (`0x004c973f`, `0x004c9428`).
fn copy_tree(tree: u32, source: u32, size: u32, copy_value: fn(u32, u32)) {
    save_to_memory(tree, 0u32);
    let header = vanilla_pool::allocate_small(size);
    save_to_memory(tree, header);
    save_to_memory(tree + 0x4, 0u32);
    save_to_memory(tree + 0x8, get_from_memory::<u8>(source + info_offsets::SHOW + show_offsets::SCRIPT_ID));
    save_to_memory(header, 0u8);
    let source_root: u32 = get_from_memory(get_from_memory::<u32>(source) + NODE_PARENT);
    if source_root == 0 {
        save_to_memory(header + NODE_PARENT, 0u32);
        save_to_memory(header + NODE_LEFT, [header; 2]);
    } else {
        let root = copy_subtree(source_root, header, size, copy_value);
        save_to_memory(header + NODE_PARENT, root);
        save_to_memory(header + NODE_LEFT, outermost(root, NODE_LEFT));
        save_to_memory(header + NODE_RIGHT, outermost(root, NODE_RIGHT));
    }
    save_to_memory(tree + 0x4, get_from_memory::<u32>(source + info_offsets::SHOW));
}

/// The value of a script-state map node: the unit type and its state pointer, which the copy shares.
pub(in crate::ztshow) fn copy_state_value(node: u32, source: u32) {
    save_to_memory(node + 0x10, get_from_memory::<[u32; 2]>(source + info_offsets::SHOW + show_offsets::KEEPER_TYPE_ID));
}

/// The value of a pending-script node (`0x005ac00c`, `0x0046e067`): the unit type, then its `ZTShowUnitTypeInfo`, whose
/// list of scripts is copied.
fn copy_species_value(node: u32, source: u32) {
    save_to_memory(node + species_offsets::UNIT_TYPE_ID, get_from_memory::<u32>(source + species_offsets::UNIT_TYPE_ID));
    vanilla_list::construct(node + species_offsets::UNIT_LIST, WORD_NODE_SIZE);
    let list: u32 = get_from_memory(node + species_offsets::UNIT_LIST);
    let source_list: u32 = get_from_memory(source + species_offsets::UNIT_LIST);
    word_insert_range(list, get_from_memory(source_list), source_list);
    save_to_memory(node + species_offsets::CURRENT_SCRIPT_ID, get_from_memory::<u16>(source + species_offsets::CURRENT_SCRIPT_ID));
    save_to_memory(node + species_offsets::PENDING_SCRIPT_ID, get_from_memory::<u16>(source + species_offsets::PENDING_SCRIPT_ID));
    save_to_memory(node + species_offsets::NEEDS_DEFAULT_SCRIPT, get_from_memory::<u8>(source + species_offsets::NEEDS_DEFAULT_SCRIPT));
    save_to_memory(node + species_offsets::TICKET_PRICE, get_from_memory::<[u32; 9]>(source + species_offsets::TICKET_PRICE));
}

/// Ports the copy constructor (`0x004c978e`). The `ZTShowScriptState`s are shared with `source`. Returns `this`.
pub fn copy_construct_show_info(this: u32, source: u32) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    for offset in [0x8u32, 0xa, 0x20] {
        save_to_memory(this + offset, get_from_memory::<u16>(source + offset));
    }
    for offset in [0x22u32, 0x23, 0x24] {
        save_to_memory(this + offset, get_from_memory::<u8>(source + offset));
    }
    save_to_memory(this + info_offsets::SHOW + show_offsets::SPECIES_TYPE_ID, get_from_memory::<[u32; 4]>(source + info_offsets::SHOW + show_offsets::SPECIES_TYPE_ID));
    save_to_memory(this + info_offsets::SHOW + show_offsets::STATE + state_offsets::START_TIME, get_from_memory::<[u32; 4]>(source + info_offsets::SHOW + show_offsets::STATE + state_offsets::START_TIME));
    copy_tree(this + info_offsets::SHOW + show_offsets::STATE + state_offsets::SCRIPT_STATES, source + info_offsets::SHOW + show_offsets::STATE + state_offsets::SCRIPT_STATES, STATE_NODE_SIZE, copy_state_value);
    save_to_memory(this + info_offsets::SHOW + show_offsets::STATE, base + RVA_SHOW_STATE_VTABLE);
    save_to_memory(this + info_offsets::SHOW, base + RVA_SHOW_VTABLE);
    copy_tree(this + info_offsets::SPECIES_MAP, source + info_offsets::SPECIES_MAP, SPECIES_NODE_SIZE, copy_species_value);

    let (begin, end): (u32, u32) = (get_from_memory(source + info_offsets::SPECIES_IDS), get_from_memory(source + 0x54));
    let bytes = (end.wrapping_sub(begin) as i32 >> 2) as u32 * 4;
    let buffer = std_vectors::allocate(bytes);
    save_to_memory(this + info_offsets::SPECIES_IDS, [buffer, buffer, buffer.wrapping_add(bytes)]);
    if bytes != 0 {
        unsafe { std::ptr::copy(begin as *const u8, buffer as *mut u8, bytes as usize) };
        save_to_memory(this + 0x54, buffer + bytes);
    }

    let (begin, end): (u32, u32) = (get_from_memory(source + info_offsets::EVENTS), get_from_memory(source + 0x60));
    let count = (end.wrapping_sub(begin) as i32 / EVENT_SIZE) as u32;
    let bytes = count * EVENT_SIZE as u32;
    let buffer = std_vectors::events_allocate_and_copy(count, begin, end);
    save_to_memory(this + info_offsets::EVENTS, [buffer, buffer.wrapping_add(bytes), buffer.wrapping_add(bytes)]);

    save_to_memory(this + info_offsets::FREQUENCY, get_from_memory::<[u32; 2]>(source + info_offsets::FREQUENCY));
    save_to_memory(this + info_offsets::ID, get_from_memory::<u16>(source + info_offsets::ID));
    save_to_memory(this + info_offsets::UNKNOWN_74, get_from_memory::<[u32; 13]>(source + info_offsets::UNKNOWN_74));
    save_to_memory(this, base + RVA_SHOW_INFO_VTABLE);
    this
}

/// Ports the destructor (`0x004f28f6`).
pub fn destruct_show_info(this: u32) {
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_INFO_VTABLE);

    let events = get_from_memory::<u32>(this + info_offsets::EVENTS);
    if events != 0 {
        let capacity = get_from_memory::<u32>(this + 0x64).wrapping_sub(events) as i32;
        vanilla_pool::free(events, (capacity / EVENT_SIZE * EVENT_SIZE) as u32);
    }
    let unit_types = get_from_memory::<u32>(this + info_offsets::SPECIES_IDS);
    if unit_types != 0 {
        let capacity = get_from_memory::<u32>(this + 0x58).wrapping_sub(unit_types) as i32;
        vanilla_pool::free(unit_types, (capacity >> 2 << 2) as u32);
    }
    if get_from_memory::<u32>(this + info_offsets::SPECIES_COUNT) != 0 {
        clear_species_tree(this);
    }
    let header = get_from_memory::<u32>(this + info_offsets::SPECIES_MAP);
    if header != 0 {
        vanilla_pool::free(header, SPECIES_NODE_SIZE);
    }
    destruct_show(this + info_offsets::SHOW);
}

/// The scalar deleting destructor (`0x005aad53`): [`destruct_show_info`], then `operator delete` when
/// `flags & 1`.
pub fn delete_show_info(this: u32, flags: u8) {
    destruct_show_info(this);
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
}
