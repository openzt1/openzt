use crate::ztshow::layout::info_offsets;
use crate::ztshow::script_state::script_state_offsets;
use crate::ztshow::layout::show_offsets;
use crate::util::function_at;
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use crate::bfconfigfile;
use crate::globals::get_module_base;
use crate::std_trees;
use crate::util::{get_from_memory, ref_from_memory, save_to_memory};
use crate::write_live;
use openzt_detour::generated::{msvc_crt::FREAD, standalone::{OPERATOR_DELETE, WRITE_BYTES_TO_FILE}};
use crate::vanilla_rbtree::rb_tree_destroy;
use openzt_detour::generated::ztshowscriptmgr::SAVE as ZTSHOWSCRIPTMGR_SAVE;

pub(crate) const GLOBAL_ZTAPP_RVA: u32 = 0x00638154 - 0x400000;
pub(crate) const SHOW_ID_COUNTER_RVA: u32 = 0x0063e480 - 0x400000;
pub(crate) const ZTSHOWMGR_VTABLE_RVA: u32 = 0x00635120 - 0x400000;
pub(crate) const ZTSHOWSCRIPTMGR_VTABLE_RVA: u32 = 0x00630d28 - 0x400000;
/// Node size of the manager's (empty, vanilla-layout) registered-show map.
const SHOW_MAP_NODE_SIZE: u32 = 0x18;
/// The embedded `ZTShowScriptMgr`.
const SCRIPT_MGR: u32 = 0x34;

/// Every manager the Rust `create` detour built; its destructor detour frees only these through `Box`.
pub(crate) static SHOW_MGR_ALLOCATIONS: crate::alloc_registry::AllocRegistry = crate::alloc_registry::AllocRegistry::new("ZTShowMgr");

#[repr(C)]
pub struct ZTShowScriptMgrSlot {
    pub vtable: u32,
    pub tree_header: u32,
    pub tree_size: u32,
    pub tag_byte: u8,
    _pad_0x41: [u8; 3],
}

const _: () = assert!(std::mem::size_of::<ZTShowScriptMgrSlot>() == 0x10);

#[repr(C)]
pub struct ZTShowMgr {
    pub vtable: u32,
    pub field_0x4: u8,
    _pad_0x5: [u8; 3],
    pub threshold_a: u32,
    pub threshold_b: u32,
    pub threshold_c: u32,
    pub bad_show: u32,
    pub good_show: u32,
    pub great_show: u32,
    pub min_ideal_length: u32,
    pub max_ideal_length: u32,
    pub tree_header: u32,
    pub tree_size: u32,
    pub tag_byte: u8,
    _pad_0x31: [u8; 3],
    pub show_script_mgr: ZTShowScriptMgrSlot,
    pub _live: crate::util::LiveMemory,
}

const _: () = assert!(std::mem::size_of::<ZTShowMgr>() == 0x44);

impl ZTShowMgr {
    pub fn construct(&self) -> &Self {
        let base = get_module_base("zoo.exe") as u32;
        let this_addr = self as *const ZTShowMgr as u32;

        write_live!(self, vtable, base + ZTSHOWMGR_VTABLE_RVA);
        write_live!(self, field_0x4, 0);
        write_live!(self, threshold_a, 0);
        write_live!(self, threshold_b, 3);
        write_live!(self, threshold_c, 6);
        write_live!(self, bad_show, 0x19);
        write_live!(self, good_show, 0x32);
        write_live!(self, great_show, 0x4b);
        write_live!(self, min_ideal_length, 6);
        write_live!(self, max_ideal_length, 6);
        write_live!(self, tree_header, 0);
        write_live!(self, tree_size, 0);
        write_live!(self, tag_byte, (this_addr >> 24) as u8);

        write_live!(self.show_script_mgr, vtable, base + ZTSHOWSCRIPTMGR_VTABLE_RVA);
        write_live!(self.show_script_mgr, tree_header, 0);
        write_live!(self.show_script_mgr, tree_size, 0);
        write_live!(self.show_script_mgr, tag_byte, (this_addr >> 24) as u8);

        self
    }

    /// `ZTShowMgr::ZTShowMgr` (`0x51f73a`) over the `0x44`-byte object at `this`: an empty registered-show map, the
    /// embedded script manager and `initShowParams`. Returns `this`. [`Self::construct`] is the same without the two
    /// map heads and `initShowParams`.
    pub(crate) fn construct_at(this: u32) -> u32 {
        save_to_memory(this + 0x4, 0u8);
        crate::bfmgr::destruct(this);
        std_trees::construct_tree24(this + 0x28, (this >> 24) as u8);
        crate::ztshow::script::mgr::construct_script_mgr(this + SCRIPT_MGR);
        save_to_memory(this, get_module_base("zoo.exe") as u32 + ZTSHOWMGR_VTABLE_RVA);
        unsafe { ref_from_memory::<ZTShowMgr>(this as *const u32) }.init_show_params();
        this
    }

    /// Ports `CreateZTShowMgr` (`0x51f79e`) onto `Box`. The two map heads come from vanilla's pool, as the
    /// constructor's always do.
    pub(crate) fn construct_boxed() -> *mut ZTShowMgr {
        let ptr = Box::into_raw(Box::new(unsafe { std::mem::zeroed::<ZTShowMgr>() }));
        Self::construct_at(ptr as u32);
        ptr
    }

    /// [`Self::destruct_vanilla_layout`] for a manager that stays allocated, with the freed map heads zeroed so that a
    /// second call does nothing.
    pub(crate) fn destruct(&self) {
        Self::destruct_vanilla_layout(self as *const ZTShowMgr as u32, 0);
        write_live!(self.show_script_mgr, tree_header, 0);
        write_live!(self.show_script_mgr, tree_size, 0);
        write_live!(self, tree_header, 0);
        write_live!(self, tree_size, 0);
    }

    /// `~ZTShowMgr` (`0x57dd9d`): the embedded `ZTShowScriptMgr`, this manager's map, `BFMgr`'s vtable, and
    /// `operator delete` when `delete_flag & 1`.
    pub(crate) fn destruct_vanilla_layout(this: u32, delete_flag: u32) {
        save_to_memory(this, get_module_base("zoo.exe") as u32 + ZTSHOWMGR_VTABLE_RVA);
        crate::ztshow::script::mgr::destruct_script_mgr(this + SCRIPT_MGR);
        rb_tree_destroy(this + 0x28, SHOW_MAP_NODE_SIZE);
        crate::bfmgr::destruct(this);
        if delete_flag & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this) };
        }
    }

    /// `ZTShowMgr::registerScript` (`0x46e89c`), which forwards to the embedded `ZTShowScriptMgr`.
    pub fn register_script(script: u32) -> u32 {
        crate::ztshow::script::mgr::register_script_object(script)
    }

    /// `ZTShowMgr::unregisterScript` (`0x473120`), which forwards to the embedded `ZTShowScriptMgr`.
    pub fn unregister_script(script: u32) -> u32 {
        crate::ztshow::script::mgr::unregister_script(script) as u32
    }

    pub fn init_show_params(&self) -> u32 {
        write_live!(self, threshold_a, 0);
        write_live!(self, threshold_b, 3);
        write_live!(self, threshold_c, 6);
        write_live!(self, bad_show, 0x19);
        write_live!(self, good_show, 0x32);
        write_live!(self, great_show, 0x4b);
        write_live!(self, min_ideal_length, 6);
        write_live!(self, max_ideal_length, 6);

        let base = get_module_base("zoo.exe") as u32;
        let ztapp_ptr: u32 = get_from_memory(base + GLOBAL_ZTAPP_RVA);
        let expansion_2_installed = ztapp_ptr != 0 && crate::leaf_queries::installed_expansion(ztapp_ptr, 2);

        if expansion_2_installed
            && let Some(ini) = bfconfigfile::ini_compat::read_cfg("shows.cfg")
        {
            use bfconfigfile::ini_compat::int_or;
            write_live!(self, threshold_a, int_or(&ini, "trickSatisfactionThresholds", "badTrick", self.threshold_a as i32) as u32);
            write_live!(self, threshold_b, int_or(&ini, "trickSatisfactionThresholds", "goodTrick", self.threshold_b as i32) as u32);
            write_live!(self, threshold_c, int_or(&ini, "trickSatisfactionThresholds", "greatTrick", self.threshold_c as i32) as u32);
            write_live!(self, min_ideal_length, int_or(&ini, "show", "minIdealLength", self.min_ideal_length as i32) as u32);
            write_live!(self, max_ideal_length, int_or(&ini, "show", "maxIdealLength", self.max_ideal_length as i32) as u32);
            write_live!(self, bad_show, int_or(&ini, "showSatisfactionThresholds", "badShow", self.bad_show as i32) as u32);
            write_live!(self, good_show, int_or(&ini, "showSatisfactionThresholds", "goodShow", self.good_show as i32) as u32);
            write_live!(self, great_show, int_or(&ini, "showSatisfactionThresholds", "greatShow", self.great_show as i32) as u32);
        }

        1
    }

    pub fn register_show(&self, show: *const u32, force: bool) -> u32 {
        if show.is_null() {
            return 0;
        }
        let show_addr = show as u32;
        let current_id = get_from_memory::<u16>(show_addr + info_offsets::ID);
        let fresh_id = {
            let mut store = lock_show_store();
            if store.registered_shows.contains_key(&current_id) {
                return 0;
            }
            if force || current_id == 0 {
                store.show_id_counter = store.show_id_counter.wrapping_add(1);
                Some(store.show_id_counter % 0xffff)
            } else {
                None
            }
        };
        let id = match fresh_id {
            Some(id) => {
                crate::ztshowinfo::set_show_info_id(show_addr, id);
                id
            }
            None => current_id,
        };
        lock_show_store().registered_shows.insert(id, show_addr);
        1
    }

    pub fn unregister_show(&self, id: u16, show: *const u32, clear: bool) -> u32 {
        if show.is_null() && id == 0 {
            return 0;
        }
        let effective_id = if id != 0 {
            id
        } else {
            get_from_memory::<u16>(show as u32 + 0x70)
        };
        if clear {
            let target = if id != 0 { Self::get_show_info(id) } else { show as u32 };
            if target != 0 {
                crate::ztshow::clear_show_script_states(target + 0x4);
            }
        }
        lock_show_store().registered_shows.remove(&effective_id);
        1
    }

    pub fn get_show_info(id: u16) -> u32 {
        lock_show_store().registered_shows.get(&id).copied().unwrap_or(0)
    }

    pub fn get_script_id(id: u16) -> u32 {
        let show_info = Self::get_show_info(id);
        if show_info != 0 {
            get_from_memory::<u16>(show_info + info_offsets::SHOW + show_offsets::SCRIPT_ID) as u32
        } else {
            0
        }
    }

    pub fn enter_new_month() {
        for show in Self::registered_show_values() {
            if show != 0 {
                crate::ztshowinfo::enter_new_month(show);
            }
        }
    }

    pub fn update() {
        let shows = Self::registered_show_values();
        if shows.is_empty() {
            return;
        }
        for show in shows {
            if show != 0 {
                let vtable: u32 = get_from_memory(show);
                let slot: u32 = get_from_memory(vtable + 0x20);
                let update_fn: unsafe extern "thiscall" fn(*const u32) = unsafe { function_at(slot) };
                unsafe { update_fn(show as *const u32) };
            }
        }
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn save(&self, file: *const i8) -> u32 {
        let script_ok = unsafe { ZTSHOWSCRIPTMGR_SAVE.hooked()(&raw const self.show_script_mgr as *const u32, file) };
        let counter: u16 = lock_show_store().show_id_counter;
        let write_ok = unsafe { WRITE_BYTES_TO_FILE.hooked()(&raw const counter as *const u32, 2, 1, file) } == 1;
        (script_ok & write_ok) as u32
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn load(&self, file: *const u32, version: u32) -> u32 {
        let mut ok = crate::ztshow::script::load_mgr(file, version);
        if version > 0x60 {
            let mut counter: u16 = 0;
            let read_ok =
                unsafe { FREAD.hooked()(&raw mut counter as *const u32, 2, 1, file as *const u8) } == 1;
            if read_ok {
                lock_show_store().show_id_counter = counter;
            }
            ok &= read_ok;
        }
        ok as u32
    }

    pub fn is_doing_show(unit_id: u32, show_id: u16) -> u32 {
        let show_info = Self::get_show_info(show_id);
        if show_info != 0 {
            let state = crate::ztshow::get_show_script_state(show_info + info_offsets::SHOW, unit_id);
            (state != 0) as u32
        } else {
            0
        }
    }

    pub fn is_show_script_done(script_id: u32, show_id: u16) -> u32 {
        let show_info = Self::get_show_info(show_id);
        if show_info != 0 {
            let state = crate::ztshow::get_show_script_state(show_info + info_offsets::SHOW, script_id);
            if state != 0 {
                get_from_memory::<u8>(state + script_state_offsets::SCRIPT_DONE) as u32
            } else {
                0
            }
        } else {
            0
        }
    }

    pub(crate) fn registered_show_values() -> Vec<u32> {
        lock_show_store().registered_shows.values().copied().collect()
    }
}

#[derive(Debug, Default)]
pub(crate) struct ZTShowMgrState {
    pub(crate) registered_shows: BTreeMap<u16, u32>,
    pub(crate) show_id_counter: u16,
}

pub(crate) static SHOW_STORE: LazyLock<Mutex<ZTShowMgrState>> = LazyLock::new(|| Mutex::new(ZTShowMgrState::default()));

/// A prior panic anywhere while holding `SHOW_STORE`'s lock poisons it for good, taking down every
/// future detour call that touches it - recover the guard rather than propagating the poison, matching
/// `zthabitat::support::lock_species_rating_cache`'s precedent.
pub(crate) fn lock_show_store() -> MutexGuard<'static, ZTShowMgrState> {
    SHOW_STORE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn registered_show_count() -> usize {
    lock_show_store().registered_shows.len()
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn registered_show_for_id(id: u16) -> Option<u32> {
    lock_show_store().registered_shows.get(&id).copied()
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn all_registered_shows() -> Vec<(u16, u32)> {
    lock_show_store().registered_shows.iter().map(|(&id, &addr)| (id, addr)).collect()
}
