//! `BFMgr`, the abstract base of every manager: its vtable and a `bool`, with a destructor that only stores the
//! vtable back.

use openzt_detour::generated::{
    bfmgr::{DESTRUCTOR_0, DESTRUCTOR_1},
    standalone::OPERATOR_DELETE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{globals::get_module_base, util::save_to_memory};

const VTABLE_RVA: u32 = 0x0063_55c0 - 0x40_0000;

/// Stores `BFMgr`'s vtable, the last step of every manager's destructor.
pub(crate) fn destruct(this: u32) {
    save_to_memory(this, get_module_base("zoo.exe") as u32 + VTABLE_RVA);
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
