//! `ZTApp` methods.

use crate::{
    globals::get_module_base,
    util::{get_from_memory, virtual_method},
};

/// The byte that holds the simulation still.
const APP_SIM_HELD: u32 = 0x440;
/// The byte of the game manager that says a game is running.
const GAME_MGR_RUNNING: u32 = 0x4;
const GAME_MGR_RVA: u32 = 0x0023_8048;
/// Each manager `updateSim` ticks, as the RVA of its global pointer and the vtable offset of its `update(dt)`.
pub(crate) const SIM_MANAGERS: [(u32, u32); 6] = [
    (GAME_MGR_RVA, 0x14),
    // ZTAIMgr, ZTWorldMgr, ZTScenarioMgr, ZTResearchMgr, ZTMarketingMgr
    (0x0023_8098, 0x8),
    (0x0023_8040, 0x50),
    (0x0023_8ff8, 0x20),
    (0x0023_9010, 0x4),
    (0x0023_9000, 0x4),
];

/// `ZTApp::updateSim` (`0x0041a6d1`): ticks the game, AI, world, scenario, research and marketing managers by `dt`,
/// unless the app holds the simulation or no game is running.
///
/// # Safety
/// `app` must be the game's `ZTApp`, and the manager globals must hold their managers.
pub unsafe fn update_sim(app: u32, dt: u32) {
    let manager = |rva: u32| get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + rva);
    if get_from_memory::<u8>(app + APP_SIM_HELD) != 0 || get_from_memory::<u8>(manager(GAME_MGR_RVA) + GAME_MGR_RUNNING) == 0 {
        return;
    }
    for (rva, slot) in SIM_MANAGERS {
        let object = manager(rva);
        let update: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(object, slot) };
        unsafe { update(object, dt) };
    }
}
