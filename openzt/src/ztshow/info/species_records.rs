use crate::ztshow::layout::info_offsets;
use crate::ztshow::layout::species_offsets;
use openzt_detour::generated::ztshowinfo::{ADD_SHOW, IS_STARTED, REMOVE_SHOW};
use windows::Win32::Foundation::FILETIME;

use crate::{
    bfconfigfile::ini_compat,
    globals::{get_module_base, globals},
    util::{get_from_memory, save_to_memory},
    vanilla_list::{self, WORD_NODE_SIZE},
    vanilla_pool, vanilla_rbtree,
};

use super::super::mgr::ztshowmgr::GLOBAL_ZTAPP_RVA;

pub const SPECIES_NODE_SIZE: u32 = 0x48;

pub fn check_unit_type(this: u32, unit_type: u32) -> u32 {
    let script_id = get_from_memory::<u16>(this + crate::ztshow::layout::info_offsets::SHOW + crate::ztshow::layout::show_offsets::SCRIPT_ID);
    match super::super::script::script_type_by_id(script_id) {
        Some(script_type) if script_type != unit_type => unit_type & 0xffff_ff00,
        Some(_) => (unit_type & 0xffff_ff00) | 1,
        None => 1,
    }
}

pub(crate) fn collect_species_nodes(node: u32, out: &mut Vec<u32>) {
    if node == 0 {
        return;
    }
    collect_species_nodes(get_from_memory::<u32>(node + 0x8), out);
    out.push(node);
    collect_species_nodes(get_from_memory::<u32>(node + 0xc), out);
}

pub(crate) fn species_node_count(show_info: u32) -> usize {
    let header = get_from_memory::<u32>(show_info + info_offsets::SPECIES_MAP);
    let root = get_from_memory::<u32>(header + 4);
    let mut nodes = Vec::new();
    collect_species_nodes(root, &mut nodes);
    nodes.len()
}

pub fn check_pending_scripts(show_info: u32) {
    let header = get_from_memory::<u32>(show_info + info_offsets::SPECIES_MAP);
    let root = get_from_memory::<u32>(header + 4);
    let mut nodes = Vec::new();
    collect_species_nodes(root, &mut nodes);

    for node in nodes {
        let pending_id = get_from_memory::<u16>(node + species_offsets::PENDING_SCRIPT_ID);
        if pending_id == 0xffff {
            continue;
        }
        let unit_type_id = get_from_memory::<u32>(node + species_offsets::UNIT_TYPE_ID);
        let current_id = get_from_memory::<u16>(node + species_offsets::CURRENT_SCRIPT_ID);
        if current_id != pending_id {
            save_to_memory(node + species_offsets::CURRENT_SCRIPT_ID, pending_id);
            if super::super::script::script_exists_by_id(current_id) {
                super::super::script::unregister_script_by_id(current_id);
            }
            let has_items = super::super::script::script_exists_by_id(pending_id)
                && super::super::script::script_item_count_by_id(pending_id) > 0;
            unsafe {
                if has_items {
                    ADD_SHOW.hooked()(show_info as *const u32, unit_type_id);
                } else {
                    REMOVE_SHOW.hooked()(show_info as *const u32, unit_type_id);
                }
            }
        }
        save_to_memory(node + species_offsets::PENDING_SCRIPT_ID, 0xffffu16);
    }
}

/// The payload of a new map node, matching `ZTShowUnitTypeInfo::ZTShowUnitTypeInfo` (`0x005abd76`):
/// empty script list, `0xffff` current/pending script IDs, `field_0x20 = 1`, zeroed stats, and
/// `date` (`+0x40..+0x48`) seeded from `ZTGameMgr::getDate` when the game manager is live.
fn init_species_node(node: u32) {
    unsafe { std::ptr::write_bytes((node + species_offsets::UNIT_TYPE_ID) as *mut u8, 0, (SPECIES_NODE_SIZE - 0x10) as usize) };

    let sentinel = vanilla_pool::allocate_small(WORD_NODE_SIZE);
    save_to_memory(sentinel, sentinel);
    save_to_memory(sentinel + 4, sentinel);
    save_to_memory(sentinel + 8, 0u32);
    save_to_memory(node + species_offsets::UNIT_LIST, sentinel);
    save_to_memory(node + species_offsets::CURRENT_SCRIPT_ID, 0xffffu16);
    save_to_memory(node + species_offsets::PENDING_SCRIPT_ID, 0xffffu16);
    save_to_memory(node + species_offsets::NEEDS_DEFAULT_SCRIPT, 1u8);
    if !globals().ztgamemgr_ptr().is_null() {
        let ticks = globals().ztgamemgr().get_date();
        save_to_memory(node + species_offsets::FIRST_SCRIPT_DATE, ticks as i64);
    }
}

/// `map<uint, ZTShowUnitTypeInfo>::operator[]` (`0x005a997f`) over the map at `+0x44`: the node for `unit_type_id`,
/// inserted if absent. Returns the node and whether it was inserted.
pub fn find_or_insert_species_node(show_info: u32, unit_type_id: u32) -> (u32, bool) {
    vanilla_rbtree::rb_map_find_or_insert_with(show_info + info_offsets::SPECIES_MAP, unit_type_id, SPECIES_NODE_SIZE, init_species_node)
}

pub(crate) fn find_species_node(header: u32, unit_type_id: u32) -> Option<u32> {
    let mut candidate = header;
    let mut cursor = get_from_memory::<u32>(header + 4);
    while cursor != 0 {
        if get_from_memory::<u32>(cursor + species_offsets::UNIT_TYPE_ID) < unit_type_id {
            cursor = get_from_memory::<u32>(cursor + 0xc);
        } else {
            candidate = cursor;
            cursor = get_from_memory::<u32>(cursor + 0x8);
        }
    }
    if candidate == header || unit_type_id < get_from_memory::<u32>(candidate + species_offsets::UNIT_TYPE_ID) {
        None
    } else {
        Some(candidate)
    }
}

/// The ticket price a unit type's first show script starts with: `[cost] defaultShowAdmission` from
/// `shows.cfg`, read only when Marine Mania is installed. `None` leaves the new entry's price at zero.
fn default_show_admission() -> Option<f32> {
    let ztapp_ptr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + GLOBAL_ZTAPP_RVA);
    if ztapp_ptr == 0 || !crate::leaf_queries::installed_expansion(ztapp_ptr, 2) {
        return None;
    }
    let ini = ini_compat::read_cfg("shows.cfg")?;
    Some(ini_compat::float_or(&ini, "cost", "defaultShowAdmission", 0.0))
}

pub fn add_script(show_info: u32, unit_type_id: u32, new_script_id: u16) -> bool {
    if new_script_id == 0 || new_script_id == 0xffff || unit_type_id == 0 {
        return false;
    }

    let (node, was_inserted) = find_or_insert_species_node(show_info, unit_type_id);
    if was_inserted {
        if let Some(price) = default_show_admission() {
            save_to_memory(node + species_offsets::TICKET_PRICE, price);
        }
        let mut date = FILETIME::default();
        let ticks = globals().ztgamemgr().get_date();
        date.dwLowDateTime = ticks as u32;
        date.dwHighDateTime = (ticks >> 32) as u32;
        let date_ticks = ((date.dwHighDateTime as u64) << 32) | date.dwLowDateTime as u64;
        save_to_memory(node + species_offsets::FIRST_SCRIPT_DATE, date_ticks as i64);
    }

    // A script still waiting in the pending slot is superseded, and nothing else refers to it.
    let old_pending = get_from_memory::<u16>(node + species_offsets::PENDING_SCRIPT_ID);
    if old_pending != new_script_id && old_pending != 0 && old_pending != 0xffff {
        super::super::script::unregister_script_by_id(old_pending);
    }
    save_to_memory(node + species_offsets::PENDING_SCRIPT_ID, new_script_id);

    let started = unsafe { IS_STARTED.hooked()(show_info as *const u32) } != 0;
    if !started {
        let old_current = get_from_memory::<u16>(node + species_offsets::CURRENT_SCRIPT_ID);
        save_to_memory(node + species_offsets::CURRENT_SCRIPT_ID, new_script_id);
        save_to_memory(node + species_offsets::PENDING_SCRIPT_ID, 0xffffu16);
        if super::super::script::script_exists_by_id(old_current) {
            super::super::script::unregister_script_by_id(old_current);
        }
    }

    let current_id = get_from_memory::<u16>(node + species_offsets::CURRENT_SCRIPT_ID);
    let has_items = super::super::script::script_exists_by_id(current_id)
        && super::super::script::script_item_count_by_id(current_id) > 0;
    unsafe {
        if has_items {
            ADD_SHOW.hooked()(show_info as *const u32, unit_type_id);
        } else {
            REMOVE_SHOW.hooked()(show_info as *const u32, unit_type_id);
        }
    }
    true
}

/// The per-unit-type map's subtree erase (`0x005aae1f`) with its node release (`0x005aad9a`): the right subtree,
/// then the node's unit list and the node, then the left spine.
fn erase_pending_subtree(mut node: u32) {
    while node != 0 {
        erase_pending_subtree(get_from_memory(node + 0xc));
        let left = get_from_memory(node + 0x8);
        vanilla_list::destroy(node + species_offsets::UNIT_LIST, WORD_NODE_SIZE);
        vanilla_pool::free(node, SPECIES_NODE_SIZE);
        node = left;
    }
}

pub(crate) fn clear_species_tree(this: u32) {
    let header = get_from_memory::<u32>(this + info_offsets::SPECIES_MAP);
    erase_pending_subtree(get_from_memory(header + 4));
    save_to_memory(header + 8, header);
    save_to_memory(header + 4, 0u32);
    save_to_memory(header + 0xc, header);
    save_to_memory(this + info_offsets::SPECIES_COUNT, 0u32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_unit_type_returns_true_with_low_byte_set_when_script_not_found() {
        let mut fake_show_info = [0u8; 0x10];
        fake_show_info[8..10].copy_from_slice(&0xfffeu16.to_le_bytes());
        let this = fake_show_info.as_ptr() as u32;
        assert_eq!(check_unit_type(this, 42) & 1, 1);
    }
}
