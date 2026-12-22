//! `ZTShowInfo`'s construction and destruction. The object is `0xa8` bytes: vtable, the embedded `ZTShow` at
//! `+0x4`, the map of per-unit-type show scripts at `+0x44`, three vanilla vectors (`+0x50` unit types, `+0x5c`
//! events) and scalar counters. Every block comes from and returns to vanilla's allocator.

use openzt_detour::generated::standalone::OPERATOR_DELETE;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
};

use super::{
    super::show::{construct_show, destruct_show},
    pending_scripts::{clear_pending_script_tree, PENDING_SCRIPT_NODE_SIZE},
    schedule::set_show_frequency,
};

const RVA_SHOW_INFO_VTABLE: u32 = 0x0023_53cc;
const DEFAULT_SHOW_FREQUENCY: i32 = 0x5a;
/// Size of one `BFEvent` in the event vector.
const EVENT_SIZE: i32 = 0x1c;

/// The map constructor (`0x004cc976`) for the per-unit-type show scripts at `tree` (`{header, size, byte}`).
fn construct_pending_script_tree(tree: u32, tag: u8) {
    save_to_memory(tree, 0u32);
    let header = vanilla_pool::allocate_small(PENDING_SCRIPT_NODE_SIZE);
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
    construct_show(this + 0x4);
    construct_pending_script_tree(this + 0x44, (this >> 24) as u8);
    for offset in (0x50..=0x64u32).step_by(4) {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this + 0x68, 1i32);
    save_to_memory(this + 0x6c, 0u32);
    save_to_memory(this + 0x70, 0u16);
    for offset in (0x74..=0xa4u32).step_by(4) {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_INFO_VTABLE);
    // Also stores the next show time at `+0x6c`.
    set_show_frequency(this, DEFAULT_SHOW_FREQUENCY);
    this
}

/// Ports the destructor (`0x004f28f6`).
pub fn destruct_show_info(this: u32) {
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_INFO_VTABLE);

    let events = get_from_memory::<u32>(this + 0x5c);
    if events != 0 {
        let capacity = get_from_memory::<u32>(this + 0x64).wrapping_sub(events) as i32;
        vanilla_pool::free(events, (capacity / EVENT_SIZE * EVENT_SIZE) as u32);
    }
    let unit_types = get_from_memory::<u32>(this + 0x50);
    if unit_types != 0 {
        let capacity = get_from_memory::<u32>(this + 0x58).wrapping_sub(unit_types) as i32;
        vanilla_pool::free(unit_types, (capacity >> 2 << 2) as u32);
    }
    if get_from_memory::<u32>(this + 0x48) != 0 {
        clear_pending_script_tree(this);
    }
    let header = get_from_memory::<u32>(this + 0x44);
    if header != 0 {
        vanilla_pool::free(header, PENDING_SCRIPT_NODE_SIZE);
    }
    destruct_show(this + 0x4);
}

/// The scalar deleting destructor (`0x005aad53`): [`destruct_show_info`], then `operator delete` when
/// `flags & 1`.
pub fn delete_show_info(this: u32, flags: u8) {
    destruct_show_info(this);
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
}
