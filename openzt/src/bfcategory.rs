//! `BFCategory`: a vanilla `std::map<int, int>` (`0x18`-byte nodes) from a category id to its value, embedded in entity
//! types and habitats.
//!
//! - `BFCategory::getValue` (`0x00410ec0`)
//! - `BFCategory::setFromIntList` (`0x004b40f1`)
//! - `BFCategory::setFromStringList` (`0x005977c4`)

use openzt_detour::generated::bfcategory::{GET_VALUE, SET_FROM_INT_LIST, SET_FROM_STRING_LIST};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentitytype::convert_string_to_id,
    std_containers::c_atol,
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{rb_int_map_find, rb_int_map_find_or_insert},
};

/// A node's value word.
const NODE_VALUE: u32 = 0x14;

/// `BFCategory::getValue`: the value of category `id`, or `0` when the map has none.
pub(crate) fn get_value(category: u32, id: i32) -> i32 {
    rb_int_map_find(category, id).map_or(0, |node| get_from_memory(node + NODE_VALUE))
}

/// `BFCategory::setFromIntList`: stores each `(id, value)` pair of the `vector<int>` `{begin, end, cap_end}`, a later pair
/// winning over an earlier one with the same id, and ignoring an unpaired last element. The vector is passed by value:
/// its buffer is released here, so it must come from vanilla's allocator.
pub(crate) fn set_from_int_list(category: u32, begin: u32, end: u32, cap_end: u32) {
    let pairs = (end.wrapping_sub(begin) as i32 >> 2) as u32 >> 1;
    for pair in 0..pairs {
        let id: i32 = get_from_memory(begin + pair * 8);
        let value: u32 = get_from_memory(begin + pair * 8 + 4);
        let node = rb_int_map_find_or_insert(category, id);
        save_to_memory(node + NODE_VALUE, value);
    }
    if begin != 0 {
        vanilla_pool::free(begin, cap_end.wrapping_sub(begin) & !3);
    }
}

/// `BFCategory::setFromStringList` (`0x005977c4`): reads `(name, value)` C-string pairs from the `vector<const char*>`
/// at `list`, converts each name with `BFEntityType::convertStringToID` and each value with `atoi`, and stores
/// `(id, value)` in the map (later pairs win; an unpaired trailing string is ignored; `list` is not freed).
pub(crate) fn set_from_string_list(category: u32, list: u32) {
    let begin: u32 = get_from_memory(list);
    let end: u32 = get_from_memory(list + 4);
    let pairs = (end.wrapping_sub(begin) as i32 >> 2) as u32 >> 1;
    for pair in 0..pairs {
        let base: u32 = get_from_memory(list);
        let id = convert_string_to_id(get_from_memory::<u32>(base + pair * 8));
        let value = c_atol(get_from_memory::<u32>(base + pair * 8 + 4) as *const i8);
        let node = rb_int_map_find_or_insert(category, id);
        save_to_memory(node + NODE_VALUE, value);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_VALUE)]
    unsafe extern "thiscall" fn get_value_detour(this: *const u32, id: i32) -> i32 {
        get_value(this as u32, id)
    }

    #[detour(SET_FROM_INT_LIST)]
    unsafe extern "thiscall" fn set_from_int_list_detour(this: *const u32, begin: *const i32, end: i32, cap_end: i32) {
        set_from_int_list(this as u32, begin as u32, end as u32, cap_end as u32);
    }

    #[detour(SET_FROM_STRING_LIST)]
    unsafe extern "thiscall" fn set_from_string_list_detour(this: *const u32, list: *const i32) {
        set_from_string_list(this as u32, list as u32);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise BFCategory detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
