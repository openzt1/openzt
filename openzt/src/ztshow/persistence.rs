//! `ZTShow`'s initialisation, assignment, deletion and saved form. A `ZTShow` is `0x40` bytes: vtable, scalar fields
//! from `+0x4`, and the embedded `ZTShowState` at `+0x18`, whose script-state map sits at `+0x34`.

use openzt_detour::generated::{
    standalone::OPERATOR_DELETE,
    ztshow::{DESTRUCTOR_1, INIT, LOAD, OPERATOR_ASSIGN, SAVE},
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::globals,
    save_trailer,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_rbtree::rb_tree_clear,
};

use super::{
    info::{copy_state_value, copy_subtree, outermost},
    mgr::ZTShowMgr,
    show::{clear_show_script_states, destruct_show},
    state::{read_field, show_state_load, show_state_save, write_field},
};

/// `ZTShow::clear` (`0x00612c8c`) with its return value: `generated.rs` declares none, but it tail-jumps into `init`,
/// which leaves its result in `EAX`.
pub(crate) const CLEAR_WITH_RESULT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef::new(0x0061_2c8c);

const SHOW_SLOT_INIT: u32 = 0x4;
const SHOW_STATE_OFFSET: u32 = 0x18;
const STATE_MAP_OFFSET: u32 = 0x34;
const STATE_MAP_NODE_SIZE: u32 = 0x18;
const NODE_PARENT: u32 = 0x4;
const NODE_LEFT: u32 = 0x8;
const NODE_RIGHT: u32 = 0xc;

/// `ZTShow::init` (`0x00612c6e`): no script and no `ZTShowInfo`, and no script states.
pub fn init_show(this: u32) -> bool {
    save_to_memory(this + 0x4, 0u16);
    save_to_memory(this + 0x14, 0u32);
    save_to_memory(this + 0x10, 0u32);
    save_to_memory(this + 0x6, 0u16);
    save_to_memory(this + 0x8, 0u32);
    save_to_memory(this + 0xc, 0u32);
    clear_show_script_states(this);
    true
}

/// `ZTShow::clear` (`0x00612c8c`): the `init` of the object's own class.
pub fn clear_show(this: u32) -> u32 {
    let init = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(this, SHOW_SLOT_INIT) };
    unsafe { init(this) }
}

/// The scalar deleting destructor (`0x00604d36`): [`destruct_show`], then `operator delete` when `flags & 1`.
pub fn delete_show(this: u32, flags: u8) {
    destruct_show(this);
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
}

/// The script-state map's assignment. The nodes are copied with their shape and colours; the `ZTShowScriptState`s
/// are shared with `source`, and those `map` held are not deleted.
fn assign_state_map(map: u32, source: u32) {
    if map == source {
        return;
    }
    rb_tree_clear(map, STATE_MAP_NODE_SIZE);
    save_to_memory(map + 0x8, get_from_memory::<u8>(source + 0x8));
    let header: u32 = get_from_memory(map);
    let source_root: u32 = get_from_memory(get_from_memory::<u32>(source) + NODE_PARENT);
    if source_root == 0 {
        save_to_memory(header + NODE_PARENT, 0u32);
        save_to_memory(header + NODE_LEFT, [header; 2]);
        return;
    }
    let root = copy_subtree(source_root, header, STATE_MAP_NODE_SIZE, copy_state_value);
    save_to_memory(header + NODE_PARENT, root);
    save_to_memory(header + NODE_LEFT, outermost(root, NODE_LEFT));
    save_to_memory(header + NODE_RIGHT, outermost(root, NODE_RIGHT));
    save_to_memory(map + 0x4, get_from_memory::<u32>(source + 0x4));
}

/// `ZTShow::operator=` (`0x00485448`). Returns `this`.
pub fn assign_show(this: u32, source: u32) -> u32 {
    for offset in [0x4u32, 0x6, 0x1c] {
        save_to_memory(this + offset, get_from_memory::<u16>(source + offset));
    }
    for offset in [0x8u32, 0xc, 0x10, 0x14, 0x24, 0x28, 0x2c, 0x30] {
        save_to_memory(this + offset, get_from_memory::<u32>(source + offset));
    }
    for offset in [0x1eu32, 0x1f, 0x20] {
        save_to_memory(this + offset, get_from_memory::<u8>(source + offset));
    }
    assign_state_map(this + STATE_MAP_OFFSET, source + STATE_MAP_OFFSET);
    this
}

/// `ZTShow::save` (`0x00612c91`). Every field is written even after a failure.
pub fn save_show(this: u32, file: *const i8) -> bool {
    let mut ok = write_field(this + 0x4, 2, file);
    ok &= write_field(this + 0x6, 2, file);
    save_trailer::note(get_from_memory(this + 0x8));
    save_trailer::note(get_from_memory(this + 0xc));
    ok &= write_field(this + 0x8, 4, file);
    ok &= write_field(this + 0xc, 4, file);
    ok &= write_field(this + 0x14, 4, file);
    let state_ok = show_state_save(this + SHOW_STATE_OFFSET, file);
    ok && state_ok
}

/// `ZTShow::load` (`0x0046df38`). The `ZTShowInfo` at `+0x10` is not saved: it is looked up from the show id.
pub fn load_show(this: u32, file: *const u32, version: u32) -> bool {
    let mut ok = true;
    if version > 0x60 {
        ok = read_field(this + 0x4, 2, file);
        ok &= read_field(this + 0x6, 2, file);
        ok &= read_field(this + 0x8, 4, file);
        ok &= read_field(this + 0xc, 4, file);
        for offset in [0x8, 0xc] {
            save_to_memory(this + offset, save_trailer::remap(get_from_memory(this + offset)));
        }
        let show_id: u16 = get_from_memory(this + 0x6);
        if show_id != 0 && !globals().ztshowmgr_ptr().is_null() {
            save_to_memory(this + 0x10, ZTShowMgr::get_show_info(show_id));
        }
        ok &= read_field(this + 0x14, 4, file);
        ok &= show_state_load(this + SHOW_STATE_OFFSET, file, version);
    }
    if version == 0x65 {
        // A byte only this version wrote; it is discarded.
        let mut discarded = 0u8;
        ok &= read_field(&mut discarded as *mut u8 as u32, 1, file);
    }
    ok
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_detour(this: *const u32) -> u32 {
        init_show(this as u32).into()
    }

    #[detour(CLEAR_WITH_RESULT)]
    unsafe extern "thiscall" fn clear_detour(this: *const u32) -> u32 {
        clear_show(this as u32)
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn scalar_deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        delete_show(this as u32, flags);
        this
    }

    #[detour(OPERATOR_ASSIGN)]
    unsafe extern "thiscall" fn assign_detour(this: *const u32, source: i32) -> *const u32 {
        assign_show(this as u32, source as u32) as *const u32
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        save_show(this as u32, file as *const i8)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        load_show(this as u32, file, version)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztshow persistence detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
