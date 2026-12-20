//! Shared static data RVAs and accessors for `BFWorldMgr` and `ZTWorldMgr`.
//!
//! Every constant here is a `zoo.exe` RVA (Ghidra virtual address minus `0x0040_0000`) from the
//! `BFWorldMgr`/`ZTWorldMgr` statics table. Resolve to a runtime address with [`static_addr`].

use crate::globals::get_module_base;
use crate::util::{get_from_memory, save_to_memory};

/// `GLOBAL_ZTWorldMgr` (`0x00638040`): pointer-typed global (`ZTWorldMgr*`).
pub(crate) const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
/// `GLOBAL_ZTGameMgr` (`0x00638048`): pointer-typed global (`ZTGameMgr*`).
pub(crate) const GLOBAL_ZTGAMEMGR_RVA: u32 = 0x0023_8048;
/// `GLOBAL_ZTHabitatMgr` (`0x0063805c`): pointer-typed global (`ZTHabitatMgr*`).
pub(crate) const GLOBAL_ZTHABITATMGR_RVA: u32 = 0x0023_805c;
/// `DAT_00638060`: vanilla's shared MSVC LCG state (`u32`).
pub(crate) const GAME_RNG_RVA: u32 = 0x0023_8060;
/// `DAT_00638e10`: `BFUIMgr` save/load participant list head pointer (`std::list<T*>`).
pub(crate) const PARTICIPANT_LIST_HEAD_RVA: u32 = 0x0023_8e10;
/// `DAT_00639060`: building lists by need or category (`std::map<std::string, std::list<ZTBuilding*>>`).
/// Replaced in production by [`crate::ztworld::mgr::stores::building_map`]; kept for the
/// test-only vanilla backend and live comparison tests.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const BUILDING_MAP_RVA: u32 = 0x0023_9060;
/// `DAT_00639070`: category key of show buildings (`std::string`, `"grandstand"`).
/// Replaced in production by [`crate::ztworld::mgr::stores::building_map::GRANDSTAND_KEY`]; kept
/// for live comparison tests.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const GRANDSTAND_KEY_RVA: u32 = 0x0023_9070;
/// `DAT_00639080`: need names (`std::vector<std::string>`, filled by `ZTBuildingType::pushSatisfier`).
/// Replaced in production by [`crate::ztworld::mgr::stores::need_names`]; kept for the
/// test-only vanilla backend and live comparison tests.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const SATISFIERS_RVA: u32 = 0x0023_9080;
/// `DAT_00639098`: global gawk scenery list (`std::list<BFEntity*>`).
/// Replaced in production by [`crate::ztworld::mgr::stores::gawk_scenery`]; kept for the
/// test-only vanilla backend and live comparison tests.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const GAWK_SCENERY_LIST_RVA: u32 = 0x0023_9098;
/// `DAT_006394d0`: water effect tile-recount accumulator (`i32`, milliseconds).
pub(crate) const WATER_RECOUNT_TIMER_RVA: u32 = 0x0023_94d0;
/// `DAT_006394d4`: water effect placement accumulator (`i32`, milliseconds).
pub(crate) const WATER_PLACE_TIMER_RVA: u32 = 0x0023_94d4;
/// `DAT_006394d8`: cached water tile count (`u32`).
pub(crate) const WATER_TILE_COUNT_RVA: u32 = 0x0023_94d8;
/// `DAT_0063b0f0`: named object lists (`std::map<std::string, std::vector<u32>*>`).
/// Replaced in production by [`crate::ztworld::mgr::stores::object_lists`]; kept for the
/// test-only vanilla backend and live comparison tests.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const OBJECT_LISTS_MAP_RVA: u32 = 0x0023_b0f0;
/// `DAT_0063e260`: global per-codename counters (`std::map<std::string, i32>`).
/// Replaced in production by [`crate::ztworld::mgr::stores::counter_map`]; kept for the
/// test-only vanilla backend and live comparison tests.
#[cfg_attr(not(feature = "reimplementation-tests"), allow(dead_code))]
pub(crate) const COUNTER_MAP_RVA: u32 = 0x0023_e260;

/// Returns the runtime base address of `zoo.exe`.
#[inline]
pub(crate) fn zoo_base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// Resolves a static data RVA in `zoo.exe` to its runtime virtual address.
#[inline]
pub(crate) fn static_addr(rva: u32) -> u32 {
    zoo_base() + rva
}

/// Advances vanilla's shared MSVC LCG (`DAT_00638060`) by one step and returns `(state >> 16) & 0x7fff`.
#[inline]
pub(crate) fn lcg_next() -> u32 {
    let addr = static_addr(GAME_RNG_RVA);
    let next = get_from_memory::<u32>(addr).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    save_to_memory(addr, next);
    (next >> 16) & 0x7fff
}
