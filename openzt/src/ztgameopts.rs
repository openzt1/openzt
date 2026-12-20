//! `ZTUI::gameopts` reimplementation.
//!
//! Currently ports `ZTUI::gameopts::startNewGame(const char *scenarioPath, int startCash)` (`0x004ca15d`),
//! which was mislabeled `clickGo` (`CLICK_GO_0`, 1-arg `fn(i32)`) in `generated.rs` before the Ghidra
//! rename/retype in Stage 3 of `vanilla-callers-unblock-plan.md` (the real `clickGo(void)` is at `0x004ca34e`,
//! and `0x004ca30e` — previously labeled `ZTUI::gameopts::startNewGame` — is actually the post-`startMenuMusicFade`
//! tail and epilogue of `0x004ca15d`, jumped to over the embedded 5-instruction `startMenuMusicFade` thunk at
//! `0x004ca2fb`).
//!
//! Porting `0x004ca15d` removes the last vanilla caller that clears the per-codename counter map (`DAT_0063e260`)
//! inline, routing it through [`crate::ztworld::mgr::persistence_and_types::clear_counter_map`] so the counter-map
//! store can replace vanilla's map cleanly.

use openzt_detour::{
    FunctionDef,
    generated::{
        bfuimgr::{HIDE_BUSY_CURSOR, SHOW_BUSY_CURSOR},
        standalone::SAVE_INI_VALUE_STRING,
        ztgamemgr::{START as ZTGAMEMGR_START, START_MENU_MUSIC_FADE_2},
        ztui_general::GET_MAPVIEW,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{function_at, get_from_memory, low_byte_bool},
    vanilla_string::VanillaString,
    ztworld::mgr::persistence_and_types::clear_counter_map,
};

/// `GLOBAL_ZTScenarioMgr` (`0x00638ff8`): pointer-typed global (`ZTScenarioMgr*`).
const GLOBAL_ZTSCENARIOMGR_RVA: u32 = 0x0023_8ff8;
/// `GLOBAL_BFUIMgr` (`0x00638de0`): in-place `BFUIMgr` singleton.
const GLOBAL_BFUIMGR_RVA: u32 = 0x0023_8de0;
/// `GLOBAL_ZTGameMgr` (`0x00638048`): pointer-typed global (`ZTGameMgr*`).
const GLOBAL_ZTGAMEMGR_RVA: u32 = 0x0023_8048;
/// `"scenario/freeform.scn"` (`0x00651ecc`): fallback scenario path when `scenario_path` is null.
const FREEFORM_SCENARIO_PATH_RVA: u32 = 0x0025_1ecc;

/// `ZTScenarioMgr` vtable byte offsets used by `startNewGame`.
const SCENARIOMGR_VTABLE_LOAD_SCENARIO: u32 = 0x4;
const SCENARIOMGR_VTABLE_BEGIN_SCENARIO: u32 = 0xc;
const SCENARIOMGR_VTABLE_ABORT_SCENARIO: u32 = 0x1c;
/// `ZTMapView` vtable byte offset called with `0` after `ZTGameMgr::start`.
const MAPVIEW_VTABLE_RESET: u32 = 0xac;
/// `ZTGameMgr::update(u32)` vtable byte offset, called with `INITIAL_UPDATE_DELTA_MS` (`2000`).
const GAMEMGR_VTABLE_UPDATE: u32 = 0x10;
const INITIAL_UPDATE_DELTA_MS: u32 = 2000;

/// INI arguments passed to `SaveIniValueString(section, key, value)` to clear `lastfile` on new game.
/// Verified against `0x004ca15d` and `SaveIniValueString` (`0x004b294a`) `.asm`:
/// - `0x00638d74` = `"user"` (`lpAppName` / section)
/// - `0x00638db8` = `"lastfile"` (`lpKeyName` / key)
/// - `0x00638084` = `""` (`lpString` / value)
const INI_SECTION_USER: &str = "user";
const INI_KEY_LASTFILE: &str = "lastfile";
const INI_VALUE_EMPTY: &str = "";

/// `ZTUI::gameopts::startNewGame(const char *scenarioPath, int startCash)` (`0x004ca15d`).
///
/// `generated.rs` currently exposes this address as `standalone::CLICK_GO_0` with a 1-arg `fn(i32)` signature;
/// renamed and retyped in Ghidra to `void __cdecl ZTUI::gameopts::startNewGame(char *, int)` for the next
/// regeneration.
const START_NEW_GAME_FIXED: FunctionDef<unsafe extern "cdecl" fn(*const i8, i32)> = FunctionDef::new(0x004c_a15d);

#[inline]
fn zoo_base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// Returns the `(section, key, value)` tuple passed to `SaveIniValueString` when starting a new game.
pub(crate) const fn clear_lastfile_ini_args() -> (&'static str, &'static str, &'static str) {
    (INI_SECTION_USER, INI_KEY_LASTFILE, INI_VALUE_EMPTY)
}

/// Picks `default_path` (`"scenario/freeform.scn"`) when `scenario_path` is null, otherwise `scenario_path`.
pub(crate) const fn resolve_scenario_path(scenario_path: *const i8, default_path: *const i8) -> *const i8 {
    if scenario_path.is_null() { default_path } else { scenario_path }
}

/// Ports `ZTUI::gameopts::startNewGame(const char *scenarioPath, int startCash)` (`0x004ca15d`..`0x004ca34d`).
///
/// Includes the post-`startMenuMusicFade` tail at `0x004ca30e` inline (never calls `0x004ca30e` directly,
/// because `0x004ca348` is `0x004ca15d`'s own `POP EDI; POP ESI; ADD ESP, 0x30; RET` epilogue).
pub(crate) unsafe fn start_new_game(scenario_path: *const i8, start_cash: i32) {
    // 1. Clear the global per-codename counter map (`DAT_0063e260`).
    clear_counter_map();

    let base = zoo_base();

    // 2. Abort any active scenario, load the requested (or freeform) scenario, and begin it.
    let scen_mgr: u32 = get_from_memory(base + GLOBAL_ZTSCENARIOMGR_RVA);
    let abort_fn = {
        let vtable: u32 = get_from_memory(scen_mgr);
        let addr: u32 = get_from_memory(vtable + SCENARIOMGR_VTABLE_ABORT_SCENARIO);
        unsafe { function_at::<unsafe extern "thiscall" fn(*const u32)>(addr) }
    };
    unsafe { abort_fn(scen_mgr as *const u32) };

    let resolved_path = resolve_scenario_path(scenario_path, (base + FREEFORM_SCENARIO_PATH_RVA) as *const i8);
    let load_fn = {
        let vtable: u32 = get_from_memory(scen_mgr);
        let addr: u32 = get_from_memory(vtable + SCENARIOMGR_VTABLE_LOAD_SCENARIO);
        unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool>(addr) }
    };
    let _ = unsafe { load_fn(scen_mgr as *const u32, resolved_path) };

    let begin_fn = {
        let vtable: u32 = get_from_memory(scen_mgr);
        let addr: u32 = get_from_memory(vtable + SCENARIOMGR_VTABLE_BEGIN_SCENARIO);
        unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, i32) -> u32>(addr) }
    };
    if !low_byte_bool(unsafe { begin_fn(scen_mgr as *const u32, start_cash) }) {
        return;
    }

    // 3. Show busy cursor while resetting INI and starting the game.
    let ui_mgr = (base + GLOBAL_BFUIMGR_RVA) as *const u32;
    unsafe { SHOW_BUSY_CURSOR.original()(ui_mgr) };

    // 4. Clear `[user] lastfile=""` in zoo.ini (exact vanilla construction/destruction order).
    let (section_str, key_str, value_str) = clear_lastfile_ini_args();
    let value = VanillaString::new(value_str);
    let key = VanillaString::new(key_str);
    let section = VanillaString::new(section_str);
    unsafe { SAVE_INI_VALUE_STRING.original()(section.as_ptr(), key.as_ptr(), value.as_ptr()) };
    drop(section);
    drop(key);
    drop(value);

    // 5. Fade out menu music.
    let game_mgr: u32 = get_from_memory(base + GLOBAL_ZTGAMEMGR_RVA);
    unsafe { START_MENU_MUSIC_FADE_2.original()(game_mgr as *const u32) };

    // 6. Tail (`0x004ca30e`..`0x004ca347`): start game manager, reset mapview, tick 2000ms, hide busy cursor.
    let game_mgr: u32 = get_from_memory(base + GLOBAL_ZTGAMEMGR_RVA);
    unsafe { ZTGAMEMGR_START.hooked()(game_mgr as i32) };

    let mapview = unsafe { GET_MAPVIEW.hooked()() };
    if !mapview.is_null() {
        let vtable: u32 = get_from_memory(mapview as u32);
        let addr: u32 = get_from_memory(vtable + MAPVIEW_VTABLE_RESET);
        let reset_fn = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, i32)>(addr) };
        unsafe { reset_fn(mapview, 0) };
    }

    let game_mgr: u32 = get_from_memory(base + GLOBAL_ZTGAMEMGR_RVA);
    let update_fn = {
        let vtable: u32 = get_from_memory(game_mgr);
        let addr: u32 = get_from_memory(vtable + GAMEMGR_VTABLE_UPDATE);
        unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, u32)>(addr) }
    };
    unsafe { update_fn(game_mgr as *const u32, INITIAL_UPDATE_DELTA_MS) };

    unsafe { HIDE_BUSY_CURSOR.original()(ui_mgr) };
}

#[detour_mod]
mod gameopts_detours {
    use super::*;

    #[detour(START_NEW_GAME_FIXED)]
    unsafe extern "cdecl" fn start_new_game_detour(scenario_path: *const i8, start_cash: i32) {
        unsafe { start_new_game(scenario_path, start_cash) };
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        vec![("ZTUI::gameopts::startNewGame", START_NEW_GAME_FIXED_DETOUR.is_enabled())]
    }
}

pub fn init() {
    if let Err(e) = unsafe { gameopts_detours::init_detours() } {
        error!("Failed to initialise ztgameopts detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::gameopts_detours;

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        gameopts_detours::detour_status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_lastfile_ini_args_match_vanilla_order() {
        let (section, key, value) = clear_lastfile_ini_args();
        assert_eq!(section, "user");
        assert_eq!(key, "lastfile");
        assert_eq!(value, "");
    }

    #[test]
    fn resolve_scenario_path_uses_default_when_null() {
        let default = c"scenario/freeform.scn".as_ptr();
        let custom = c"scenario/aa01.scn".as_ptr();
        assert_eq!(resolve_scenario_path(std::ptr::null(), default), default);
        assert_eq!(resolve_scenario_path(custom, default), custom);
    }
}
