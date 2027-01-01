//! The map view's undo buffer: `ZTMapView::checkUndoBuffer` (`0x004fa68c`), `ZTUndoBuffer::removeAction`
//! (`0x004fa670`), `ZTUndoBuffer::clear` (`0x004f15c8`), `ZTMapView::clearUndoActions` (`0x004f16f0`),
//! `UBEntry::UBEntry` (`0x004f8b35`), `ZTUndoBuffer::addAction` (`0x004f8a1f`), and `ZTMapView::addUndoAction`
//! (`0x005b32de`).

use openzt_detour::{
    generated::{
        uielement::SET_TOOLTIP_ID,
        ztmapview::{ADD_UNDO_ACTION, CHECK_UNDO_BUFFER, CLEAR_UNDO_ACTIONS},
        ztundobuffer::{ADD_ACTION, CLEAR, REMOVE_ACTION},
    },
};
use openzt_detour_macro::detour_mod;

use crate::{
    bfuimgr::get_element,
    globals::get_module_base,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_pool, vanilla_string,
};

/// `UBEntry::UBEntry` (`0x004f8b35`).
pub(crate) use openzt_detour::generated::ubentry::CONSTRUCTOR as UB_ENTRY_CTOR;

/// The undo buffer in the map view, and the list of actions in the buffer.
const MAPVIEW_UNDO_BUFFER: u32 = 0x374;
const BUFFER_LOCKED: u32 = 0x4;
const BUFFER_ACTIONS: u32 = 0x8;
const BUFFER_PENDING_CLEAR: u32 = 0xc;
/// An action's list node: its links, kind, entity and vector, and the node's size.
const ACTION_PREVIOUS: u32 = 0x4;
const ACTION_KIND: u32 = 0x8;
const ACTION_ENTITY: u32 = 0xc;
const ACTION_VECTOR: u32 = 0x38;
const ACTION_VECTOR_CAPACITY: u32 = 0x40;
const ACTION_NODE_BYTES: u32 = 0x48;
/// The kind of action `checkUndoBuffer` drops for a removed entity.
const PLACEMENT_ACTION: u32 = 1;
const REMOVAL_ACTION: u32 = 2;
const ENTITY_VT_DELETING_DTOR: u32 = 0x18;
const UNDO_BUTTON_ELEMENT: i32 = 0x433;
/// The undo button's description string and the word cleared with it.
const BUTTON_TEXT: u32 = 0xc;
const BUTTON_WORD: u32 = 0x54;
const EMPTY_TEXT_RVA: u32 = 0x0023_8084;
const ELEMENT_VT_ENABLE: u32 = 0x68;
const ELEMENT_VT_DISABLE: u32 = 0x6c;
const APP_UNDO_DISABLED: u32 = 0x441;

/// `ZTUndoBuffer::lock` (`0x004de9c4`): locks or unlocks the undo buffer.
pub(crate) fn lock(buffer: u32, locked: bool) {
    save_to_memory::<u8>(buffer + BUFFER_LOCKED, u8::from(locked));
}

/// Unlinks the action at `node` and frees its vector and itself.
fn erase_action(node: u32) {
    let next: u32 = get_from_memory(node);
    let previous: u32 = get_from_memory(node + ACTION_PREVIOUS);
    save_to_memory(previous, next);
    save_to_memory(next + ACTION_PREVIOUS, previous);
    let vector: u32 = get_from_memory(node + ACTION_VECTOR);
    vanilla_pool::free(vector, get_from_memory::<u32>(node + ACTION_VECTOR_CAPACITY).wrapping_sub(vector));
    vanilla_pool::free(node, ACTION_NODE_BYTES);
}

/// Allocates a pool-backed copy of the byte range `[begin..end]` with a trailing NUL byte.
pub(crate) fn copy_pool_string(begin: u32, end: u32) -> (u32, u32, u32) {
    let len = end.wrapping_sub(begin);
    let alloc_bytes = len.wrapping_add(1);
    let dst = crate::std_vectors::allocate(alloc_bytes);
    if (len as i32) > 0 {
        for i in 0..len {
            let byte: u8 = get_from_memory(begin + i);
            save_to_memory(dst + i, byte);
        }
    }
    let dst_end = if (len as i32) > 0 { dst.wrapping_add(len) } else { dst };
    save_to_memory::<u8>(dst_end, 0);
    (dst, dst_end, dst.wrapping_add(alloc_bytes))
}

/// `UBEntry::UBEntry` (`0x004f8b35`): constructs an undo buffer entry in place at `this` and frees the
/// passed-by-value `std::string` (`str_begin..str_cap`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn construct_ub_entry(
    this: u32,
    action: u32,
    entity: u32,
    p3: u32,
    pos_ptr: u32,
    p5: u32,
    p6: u32,
    p7: u32,
    p8: u32,
    p9: u32,
    p10: u32,
    str_begin: u32,
    str_end: u32,
    str_cap: u32,
) -> u32 {
    save_to_memory::<u32>(this, action);
    save_to_memory::<u32>(this + 0x04, entity);
    save_to_memory::<u32>(this + 0x08, p3);
    save_to_memory::<u32>(this + 0x0c, 0);
    save_to_memory::<u32>(this + 0x10, 0);
    save_to_memory::<u32>(this + 0x14, 0);
    save_to_memory::<u32>(this + 0x18, p5);
    save_to_memory::<u32>(this + 0x1c, p6);
    save_to_memory::<u32>(this + 0x20, p7);
    save_to_memory::<u32>(this + 0x24, p8);
    save_to_memory::<u32>(this + 0x28, p9);
    save_to_memory::<u32>(this + 0x2c, p10);
    let (dst, dst_end, dst_cap) = copy_pool_string(str_begin, str_end);
    save_to_memory::<u32>(this + 0x30, dst);
    save_to_memory::<u32>(this + 0x34, dst_end);
    save_to_memory::<u32>(this + 0x38, dst_cap);
    if pos_ptr != 0 {
        save_to_memory::<u32>(this + 0x0c, get_from_memory::<u32>(pos_ptr));
        save_to_memory::<u32>(this + 0x10, get_from_memory::<u32>(pos_ptr + 4));
        save_to_memory::<u32>(this + 0x14, get_from_memory::<u32>(pos_ptr + 8));
    }
    if str_begin != 0 {
        vanilla_pool::free(str_begin, str_cap.wrapping_sub(str_begin));
    }
    this
}

/// `ZTUndoBuffer::clear` (`0x004f15c8`): optionally deletes held removal entities (action kind 2), clears the
/// pending-clear flag, and returns every list node and its label buffer to the vanilla pool.
pub(crate) fn clear(buffer: u32, delete_entities: i8) {
    if delete_entities != 0 {
        let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
        let mut node: u32 = get_from_memory(head);
        while node != get_from_memory::<u32>(buffer + BUFFER_ACTIONS) {
            if get_from_memory::<u32>(node + ACTION_KIND) == REMOVAL_ACTION {
                let entity: u32 = get_from_memory(node + ACTION_ENTITY);
                if entity != 0 {
                    let delete_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 =
                        unsafe { virtual_method(entity, ENTITY_VT_DELETING_DTOR) };
                    unsafe { delete_entity(entity, 1) };
                }
            }
            node = get_from_memory(node);
        }
    }
    save_to_memory::<u8>(buffer + BUFFER_PENDING_CLEAR, 0);
    let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
    let mut node: u32 = get_from_memory(head);
    while node != get_from_memory::<u32>(buffer + BUFFER_ACTIONS) {
        let next: u32 = get_from_memory(node);
        let vector: u32 = get_from_memory(node + ACTION_VECTOR);
        let cap: u32 = get_from_memory(node + ACTION_VECTOR_CAPACITY);
        if vector != 0 {
            vanilla_pool::free(vector, cap.wrapping_sub(vector));
        }
        if node != 0 {
            vanilla_pool::free(node, ACTION_NODE_BYTES);
        }
        node = next;
    }
    let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
    save_to_memory::<u32>(head, head);
    save_to_memory::<u32>(head + ACTION_PREVIOUS, head);
}

/// `ZTUndoBuffer::addAction` (`0x004f8a1f`): appends an action to the undo buffer when unlocked, clearing any
/// previous pending-clear batch first, and frees the passed-by-value label string.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_action(
    buffer: u32,
    action: i32,
    entity: u32,
    p3: u32,
    pos_ptr: u32,
    p5: u32,
    p6: u32,
    p7: u32,
    p8: u32,
    p9: u32,
    p10: u32,
    str_begin: u32,
    str_end: u32,
    str_cap: u32,
) {
    if get_from_memory::<u8>(buffer + BUFFER_LOCKED) == 0 {
        if get_from_memory::<u8>(buffer + BUFFER_PENDING_CLEAR) != 0 {
            clear(buffer, 1);
        }
        if action != 0 {
            let node = crate::std_vectors::allocate(ACTION_NODE_BYTES);
            let (copy_begin, copy_end, copy_cap) = copy_pool_string(str_begin, str_end);
            construct_ub_entry(
                node + 8,
                action as u32,
                entity,
                p3,
                pos_ptr,
                p5,
                p6,
                p7,
                p8,
                p9,
                p10,
                copy_begin,
                copy_end,
                copy_cap,
            );
            let head: u32 = get_from_memory(buffer + BUFFER_ACTIONS);
            let prev: u32 = get_from_memory(head + ACTION_PREVIOUS);
            save_to_memory::<u32>(node, head);
            save_to_memory::<u32>(node + ACTION_PREVIOUS, prev);
            save_to_memory::<u32>(prev, node);
            save_to_memory::<u32>(head + ACTION_PREVIOUS, node);
        }
    }
    if str_begin != 0 {
        vanilla_pool::free(str_begin, str_cap.wrapping_sub(str_begin));
    }
}

fn reset_undo_button() {
    let button = get_element(UNDO_BUTTON_ELEMENT);
    if button == 0 {
        return;
    }
    save_to_memory(button + BUTTON_WORD, 0u32);
    let empty = get_module_base("zoo.exe") as u32 + EMPTY_TEXT_RVA;
    let length = vanilla_string::c_string_bytes(empty).len() as u32;
    vanilla_string::assign_range(button + BUTTON_TEXT, empty, empty + length);
    let disable: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(button, ELEMENT_VT_DISABLE) };
    unsafe { disable(button) };
}

/// `ZTMapView::clearUndoActions` (`0x004f16f0`): clears the undo buffer and empties and disables the undo button.
pub(crate) fn clear_undo_actions(map_view: u32, delete_entities: i8) {
    clear(map_view + MAPVIEW_UNDO_BUFFER, delete_entities);
    reset_undo_button();
}

/// `ZTMapView::addUndoAction` (`0x005b32de`): enables the undo button and pushes an undo entry unless undo is
/// disabled or a duplicate removal action for the same entity already exists. Always frees the passed-by-value
/// label string.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_undo_action(
    map_view: u32,
    action: i32,
    entity: i32,
    p3: u32,
    pos_ptr: u32,
    p5: u32,
    p6: u32,
    p7: u32,
    p8: u32,
    p9: u32,
    p10: u32,
    str_begin: u32,
    str_end: u32,
    str_cap: u32,
) {
    #[cfg(feature = "reimplementation-tests")]
    if crate::reimplementation_tests::map_view_recorder::intercept_add_undo_action(
        action, entity, p3, pos_ptr, p5, p6, p7, p8, p9, p10, str_begin, str_end, str_cap,
    ) {
        return;
    }
    let app = crate::leaf_queries::app();
    if get_from_memory::<u8>(app + APP_UNDO_DISABLED) == 0 {
        if action != 0 {
            let button = get_element(UNDO_BUTTON_ELEMENT);
            if button != 0 {
                unsafe { SET_TOOLTIP_ID.original()(button as *const u32, UNDO_BUTTON_ELEMENT as u32 as *const u32) };
                let enable: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(button, ELEMENT_VT_ENABLE) };
                unsafe { enable(button) };
            }
        }
        if action != REMOVAL_ACTION as i32 || !crate::leaf_queries::has_undo_action(map_view, REMOVAL_ACTION as i32, entity) {
            let (copy_begin, copy_end, copy_cap) = copy_pool_string(str_begin, str_end);
            add_action(
                map_view + MAPVIEW_UNDO_BUFFER,
                action,
                entity as u32,
                p3,
                pos_ptr,
                p5,
                p6,
                p7,
                p8,
                p9,
                p10,
                copy_begin,
                copy_end,
                copy_cap,
            );
        }
    }
    if str_begin != 0 {
        vanilla_pool::free(str_begin, str_cap.wrapping_sub(str_begin));
    }
}

/// `ZTUndoBuffer::removeAction`: erases every action of `kind` on `entity`, answering whether there was one.
pub(crate) fn remove_action(buffer: u32, kind: u32, entity: u32) -> bool {
    let actions = buffer + BUFFER_ACTIONS;
    let mut node: u32 = get_from_memory(get_from_memory::<u32>(actions));
    let mut removed = false;
    while node != get_from_memory::<u32>(actions) {
        let next: u32 = get_from_memory(node);
        if get_from_memory::<u32>(node + ACTION_KIND) == kind && get_from_memory::<u32>(node + ACTION_ENTITY) == entity {
            erase_action(node);
            removed = true;
        }
        node = next;
    }
    removed
}

/// `ZTMapView::checkUndoBuffer`: forgets the placement of `entity`, and empties and disables the undo button when
/// nothing is left to undo.
pub(crate) fn check_undo_buffer(map_view: u32, entity: u32) {
    #[cfg(feature = "reimplementation-tests")]
    {
        let intercept = *live_support::CHECK_UNDO_BUFFER.lock().unwrap();
        if intercept.is_some_and(|intercept| intercept(entity)) {
            return;
        }
    }
    remove_action(map_view + MAPVIEW_UNDO_BUFFER, PLACEMENT_ACTION, entity);
    let sentinel: u32 = get_from_memory(map_view + MAPVIEW_UNDO_BUFFER + BUFFER_ACTIONS);
    if get_from_memory::<u32>(sentinel) != sentinel {
        return;
    }
    reset_undo_button();
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CHECK_UNDO_BUFFER)]
    unsafe extern "thiscall" fn check_undo_buffer_detour(this: *const u32, entity: *const i32) {
        check_undo_buffer(this as u32, entity as u32);
    }

    #[detour(REMOVE_ACTION)]
    unsafe extern "thiscall" fn remove_action_detour(this: *const u32, kind: *const i32, entity: *const i32) -> u32 {
        u32::from(remove_action(this as u32, kind as u32, entity as u32))
    }

    #[detour(CLEAR)]
    unsafe extern "thiscall" fn clear_detour(this: *const u32, delete_entities: i8) {
        clear(this as u32, delete_entities);
    }

    #[detour(CLEAR_UNDO_ACTIONS)]
    unsafe extern "thiscall" fn clear_undo_actions_detour(this: *const u32, delete_entities: i8) {
        clear_undo_actions(this as u32, delete_entities);
    }

    #[detour(UB_ENTRY_CTOR)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "thiscall" fn ub_entry_ctor_detour(
        this: *const std::ffi::c_void,
        action: u32,
        entity: u32,
        p3: u32,
        pos_ptr: *const u32,
        p5: u32,
        p6: u32,
        p7: u32,
        p8: u32,
        p9: u32,
        p10: u32,
        str_begin: *const u32,
        str_end: i32,
        str_cap: i32,
    ) -> *const u32 {
        construct_ub_entry(
            this as u32,
            action,
            entity,
            p3,
            pos_ptr as u32,
            p5,
            p6,
            p7,
            p8,
            p9,
            p10,
            str_begin as u32,
            str_end as u32,
            str_cap as u32,
        ) as *const u32
    }

    #[detour(ADD_ACTION)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "thiscall" fn add_action_detour(
        this: *const u32,
        action: i32,
        entity: u32,
        p3: u32,
        pos_ptr: *const u32,
        p5: u32,
        p6: u32,
        p7: u32,
        p8: u32,
        p9: u32,
        p10: *const i32,
        str_begin: *const u32,
        str_end: i32,
        str_cap: i32,
    ) {
        add_action(
            this as u32,
            action,
            entity,
            p3,
            pos_ptr as u32,
            p5,
            p6,
            p7,
            p8,
            p9,
            p10 as u32,
            str_begin as u32,
            str_end as u32,
            str_cap as u32,
        );
    }

    #[detour(ADD_UNDO_ACTION)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "thiscall" fn add_undo_action_detour(
        this: *const u32,
        action: i32,
        entity: i32,
        p3: u32,
        pos_ptr: *const u32,
        p5: u32,
        p6: u32,
        p7: u32,
        p8: u32,
        p9: u32,
        p10: *const i32,
        str_begin: *const u32,
        str_end: i32,
        str_cap: i32,
    ) {
        add_undo_action(
            this as u32,
            action,
            entity,
            p3,
            pos_ptr as u32,
            p5,
            p6,
            p7,
            p8,
            p9,
            p10 as u32,
            str_begin as u32,
            str_end as u32,
            str_cap as u32,
        );
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise undo buffer detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    /// Answers `true` to stand in for `checkUndoBuffer`, given the entity.
    pub(crate) static CHECK_UNDO_BUFFER: std::sync::Mutex<Option<fn(u32) -> bool>> = std::sync::Mutex::new(None);

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
