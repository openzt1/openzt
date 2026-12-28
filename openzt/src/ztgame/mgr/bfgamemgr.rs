//! `BFGameMgr`, `ZTGameMgr`'s base class: its own state is the elapsed simulation ticks at `+0x8`. `ZTGameMgr` overrides
//! its virtuals (vtable `0x006350d0`) and calls these from its own.

use openzt_detour::generated::{
    bfgamemgr::{LOAD, SAVE, SET_NEW_GAME_DEFAULTS, UPDATE_SIM},
    standalone::{DEALLOCATE as READ_BYTES_FROM_FILE, WRITE_BYTES_TO_FILE},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::util::{get_from_memory, save_to_memory};

const ELAPSED_SIM_TICKS: u32 = 0x8;
/// The first save-file version that carries the elapsed ticks.
const FIRST_VERSION_WITH_TICKS: u32 = 0x49;

/// `setNewGameDefaults` (`0x00591a50`).
pub(crate) fn set_new_game_defaults(this: u32) {
    save_to_memory(this + ELAPSED_SIM_TICKS, 0u32);
}

/// `updateSim` (`0x0043529d`).
pub(crate) fn update_sim(this: u32, delta: u32) {
    let ticks = get_from_memory::<u32>(this + ELAPSED_SIM_TICKS);
    save_to_memory(this + ELAPSED_SIM_TICKS, ticks.wrapping_add(delta));
}

/// `save` (`0x0047aca5`).
pub(crate) fn save(this: u32, file: *const u32) -> bool {
    unsafe { WRITE_BYTES_TO_FILE.hooked()((this + ELAPSED_SIM_TICKS) as *const u32, 4, 1, file as *const i8) == 1 }
}

/// `load` (`0x00594cba`): a save older than the ticks leaves them zero.
pub(crate) fn load(this: u32, file: *const u32, version: u32) -> bool {
    if version < FIRST_VERSION_WITH_TICKS {
        save_to_memory(this + ELAPSED_SIM_TICKS, 0u32);
        return true;
    }
    unsafe { READ_BYTES_FROM_FILE.hooked()((this + ELAPSED_SIM_TICKS) as *const u32, 4, 1, file as *const u8) == 1 }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_NEW_GAME_DEFAULTS)]
    unsafe extern "thiscall" fn set_new_game_defaults_detour(this: *const u32, _config: *const u32, _is_new_game: bool) {
        set_new_game_defaults(this as u32);
    }

    #[detour(UPDATE_SIM)]
    unsafe extern "thiscall" fn update_sim_detour(this: *const u32, delta: u32) {
        update_sim(this as u32, delta);
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        save(this as u32, file)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        load(this as u32, file, version)
    }
}

/// Installs this module's detours. Separate from `ZTGameMgr`'s because the battery installs only this set.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise BFGameMgr detours: {e:?}");
    }
}
