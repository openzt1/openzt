//! `DX8Sound`'s constructor (`0x407010`). The object is `0x24` bytes from `operator new`: the vtable, six words
//! (`+0x4..+0x1c`), a byte at `+0x1c` and a word at `+0x20`, all cleared. Everything else about a sound is reached
//! through its vtable and stays in vanilla.

use openzt_detour::generated::dx8sound::CONSTRUCTOR;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{globals::get_module_base, util::save_to_memory};

const VTABLE_RVA: u32 = 0x0063_506c - 0x40_0000;

/// `DX8Sound::DX8Sound`. Returns `sound`.
pub(crate) fn construct(sound: u32) -> u32 {
    for offset in (0x04..0x1c).step_by(4) {
        save_to_memory(sound + offset, 0u32);
    }
    save_to_memory(sound + 0x1c, 0u8);
    save_to_memory(sound + 0x20, 0u32);
    save_to_memory(sound, get_module_base("zoo.exe") as u32 + VTABLE_RVA);
    sound
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32) -> *const u32 {
        construct(this as u32) as *const u32
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise dx8sound detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
