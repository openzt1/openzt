//! Temporary placement-preview entities owned by `ZTMapView`: `ZTMVTempEntity::~ZTMVTempEntity` (`0x004df59d`),
//! `ZTMVTempEntityList::clear` (`0x00443e12`), `ZTMVTempEntityList::~ZTMVTempEntityList` (`0x0060a912`),
//! `ZTMVTempEntityList::addEntity` (`0x004df44e`), and `ZTMapView::getTempEntity` (`0x00443c33`).

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        standalone::{OPERATOR_DELETE, OPERATOR_NEW},
        ztmvtempentity::DESTRUCTOR as TEMP_ENTITY_DESTRUCTOR,
        ztmvtempentitylist::{
            ADD_ENTITY as TEMP_ENTITY_LIST_ADD_ENTITY, CLEAR as TEMP_ENTITY_LIST_CLEAR, DESTRUCTOR as TEMP_ENTITY_LIST_DESTRUCTOR,
        },
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_pool,
};

/// `ZTMapView::getTempEntity` (`0x00443c33`).
pub(crate) use openzt_detour::generated::ztmapview::GET_TEMP_ENTITY;

const TEMP_ENTITY_VTABLE_RVA: u32 = 0x0023_51a0;
const TEMP_ENTITY_LIST_VTABLE_RVA: u32 = 0x0023_58a8;
const TEMP_ENTITY_BYTES: u32 = 0x18;
const MAPVIEW_TEMP_ENTITY_HEAD: u32 = 0x36c;
const ENTITY_VT_DELETING_DTOR: u32 = 0x18;
const LIST_NODE_BYTES: u32 = 12;

/// `ZTMVTempEntityList::addEntity` (`0x004df44e`): allocates a `0x18`-byte `ZTMVTempEntity`, initialises its
/// vtable, `entity` (`+0x10`), and `tile` (`+0x4`), zeroes `+0x8..+0xe`, and appends it to the list at `+0x4`.
pub(crate) unsafe fn add_temp_entity(this: u32, entity: u32, param_2: u32) -> u32 {
    let item = unsafe { OPERATOR_NEW.original()(TEMP_ENTITY_BYTES) } as u32;
    if item == 0 {
        return 0;
    }
    save_to_memory::<[u8; 6]>(item + 0x8, [0; 6]);
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory::<u32>(item, base + TEMP_ENTITY_VTABLE_RVA);
    save_to_memory::<u32>(item + 0x10, entity);
    save_to_memory::<u32>(item + 0x4, param_2);
    let head: u32 = get_from_memory(this + 4);
    let mut out = 0u32;
    let value = item;
    crate::std_containers::word_insert(&mut out as *mut u32 as u32, head, &value as *const u32 as u32);
    item
}

/// `ZTMapView::getTempEntity` (`0x00443c33`): returns the entity pointer of the first temporary entity in the map
/// view's preview list, or `0` if the list is empty.
pub(crate) fn get_temp_entity(map_view: u32) -> u32 {
    let head: u32 = get_from_memory(map_view + MAPVIEW_TEMP_ENTITY_HEAD);
    let first: u32 = get_from_memory(head);
    if first == head {
        return 0;
    }
    let temp: u32 = get_from_memory(first + 8);
    get_from_memory::<u32>(temp + 0x10)
}

/// `ZTMVTempEntity::~ZTMVTempEntity` (`0x004df59d`): deletes the owned entity (`+0x10`) via vtable `+0x18(1)`,
/// zeroes `+0x10`, `+0x4`, and `+0x8..=+0xd`, and frees `this` via `operator_delete` when `flags & 1 != 0`.
pub(crate) unsafe fn destroy_temp_entity(this: u32, flags: u32) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory::<u32>(this, base + TEMP_ENTITY_VTABLE_RVA);
    let entity: u32 = get_from_memory(this + 0x10);
    if entity != 0 {
        let delete_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity, ENTITY_VT_DELETING_DTOR) };
        unsafe { delete_entity(entity, 1) };
    }
    save_to_memory::<u32>(this + 0x10, 0);
    save_to_memory::<u32>(this + 0x4, 0);
    save_to_memory::<[u8; 6]>(this + 0x8, [0; 6]);
    if (flags & 1) != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
    this
}

/// `ZTMVTempEntityList::clear` (`0x00443e12`): invokes the virtual deleting destructor (slot `0`, arg `1`) on
/// every non-null `ZTMVTempEntity*` in the `std::list` at `+0x4`, returns all list nodes to the 12-byte pool
/// (`DAT_00638004`), and resets the sentinel links.
pub(crate) unsafe fn clear_temp_entity_list(this: u32) {
    let head: u32 = get_from_memory(this + 4);
    let mut node: u32 = get_from_memory(head);
    while node != get_from_memory::<u32>(this + 4) {
        let next: u32 = get_from_memory(node);
        let item: u32 = get_from_memory(node + 8);
        if item != 0 {
            let delete_item: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(item, 0) };
            unsafe { delete_item(item, 1) };
        }
        node = next;
    }
    let head: u32 = get_from_memory(this + 4);
    let mut node: u32 = get_from_memory(head);
    while node != get_from_memory::<u32>(this + 4) {
        let next: u32 = get_from_memory(node);
        if node != 0 {
            vanilla_pool::free(node, LIST_NODE_BYTES);
        }
        node = next;
    }
    let head: u32 = get_from_memory(this + 4);
    save_to_memory::<u32>(head, head);
    save_to_memory::<u32>(head + 4, head);
}

/// `ZTMVTempEntityList::~ZTMVTempEntityList` (`0x0060a912`): clears the list, returns the sentinel node to the
/// 12-byte pool (`DAT_00638004`), and frees `this` via `operator_delete` when `flags & 1 != 0`.
pub(crate) unsafe fn destroy_temp_entity_list(this: u32, flags: u8) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory::<u32>(this, base + TEMP_ENTITY_LIST_VTABLE_RVA);
    unsafe { clear_temp_entity_list(this) };
    let head: u32 = get_from_memory(this + 4);
    if head != 0 {
        vanilla_pool::free(head, LIST_NODE_BYTES);
    }
    if (flags & 1) != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
    this
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(TEMP_ENTITY_DESTRUCTOR)]
    unsafe extern "thiscall" fn temp_entity_destructor_detour(this: *const u32, flags: u32) -> *const c_void {
        unsafe { destroy_temp_entity(this as u32, flags) as *const c_void }
    }

    #[detour(TEMP_ENTITY_LIST_CLEAR)]
    unsafe extern "thiscall" fn temp_entity_list_clear_detour(this: *const u32) {
        unsafe { clear_temp_entity_list(this as u32) };
    }

    #[detour(TEMP_ENTITY_LIST_DESTRUCTOR)]
    unsafe extern "thiscall" fn temp_entity_list_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy_temp_entity_list(this as u32, flags) as *const u32 }
    }

    #[detour(TEMP_ENTITY_LIST_ADD_ENTITY)]
    unsafe extern "thiscall" fn temp_entity_list_add_entity_detour(this: *const u32, entity: u32, param_2: *const i32) -> *const u32 {
        unsafe { add_temp_entity(this as u32, entity, param_2 as u32) as *const u32 }
    }

    #[detour(GET_TEMP_ENTITY)]
    unsafe extern "thiscall" fn get_temp_entity_detour(this: *const u32) -> u32 {
        get_temp_entity(this as u32)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview temp_entities detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
