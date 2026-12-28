//! `BFMgr`, the abstract base of every manager: its vtable and a `bool`, with a destructor that only stores the
//! vtable back, plus the registry-backed manager factory lookup and instantiation helpers (`BFMgr::lookup` and
//! `BFMgr::createManager`).

use openzt_detour::{
    generated::{
        bfmgr::{CREATE_MANAGER, DESTRUCTOR_0, DESTRUCTOR_1},
        bfregistry::{GET as REGISTRY_GET, PTR_GET as REGISTRY_PTR_GET},
        standalone::OPERATOR_DELETE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
};

const VTABLE_RVA: u32 = 0x0063_55c0 - 0x40_0000;

/// `BFMgr::lookup(name, flag)` (`0x004bdd7a`). `generated.rs` omits the second parameter (`bool`), which the
/// disassembly forwards from `[ESP + 0x8]` to `BFRegistry::ptrGet`.
pub(crate) const LOOKUP_FULL: FunctionDef<unsafe extern "cdecl" fn(*const i8, u32) -> u32> = FunctionDef::new(0x004b_dd7a);

/// Stores `BFMgr`'s vtable, the last step of every manager's destructor.
pub(crate) fn destruct(this: u32) {
    save_to_memory(this, get_module_base("zoo.exe") as u32 + VTABLE_RVA);
}

/// `BFMgr::lookup` (`0x004bdd7a`): looks up a registered manager factory by `std::string` name in `BFRegistry`.
pub(crate) fn lookup(name: u32, flag: bool) -> u32 {
    unsafe {
        let registry = REGISTRY_GET.original()();
        REGISTRY_PTR_GET.hooked()(registry, name as *const i8, flag)
    }
}

/// `BFMgr::createManager` (`0x004bdd91`): creates a manager by calling the factory registered under the `std::string`
/// at `name`, or returns `0` if `name` is empty or unregistered.
pub(crate) fn create_manager(name: u32) -> u32 {
    let begin: u32 = get_from_memory(name);
    let end: u32 = get_from_memory(name + 4);
    if begin == end {
        return 0;
    }
    let factory = lookup(name, true);
    if factory == 0 {
        return 0;
    }
    let create: unsafe extern "cdecl" fn() -> u32 = unsafe { std::mem::transmute(factory) };
    unsafe { create() }
}

#[detour_mod]
mod detours {
    use super::*;

    /// The scalar deleting wrapper (`0x57d7f5`), slot 0 of `BFMgr`'s and two managers' vtables.
    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn scalar_deleting_destructor(this: *const u32, delete_flag: u8) -> *const u32 {
        destruct(this as u32);
        if delete_flag & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
        destruct(this as u32);
        this
    }

    #[detour(LOOKUP_FULL)]
    unsafe extern "cdecl" fn lookup_detour(name: *const i8, flag: u32) -> u32 {
        lookup(name as u32, (flag & 0xff) != 0)
    }

    #[detour(CREATE_MANAGER)]
    unsafe extern "cdecl" fn create_manager_detour(name: *const i8) -> u32 {
        create_manager(name as u32)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfmgr detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
