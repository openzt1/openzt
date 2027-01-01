#![allow(dead_code)]

//! Live reimplementation-comparison test battery: builds standalone instances of a reimplemented
//! class, calls the real vanilla function via `.original()`/`.hooked()` on one and the Rust
//! reimplementation on the other, and compares results/state. See CLAUDE.md's "Live
//! Reimplementation-Comparison Tests" section for the full pattern and gotchas.
//!
//! Module layout:
//! - `harness` - generic, battery-agnostic helpers (`RegisteredTest`, `run_registered_tests`,
//!   log-line writers). No knowledge of which tests exist.
//! - `battery` - the actual detours that drive the battery (hooked onto real vanilla boot/tick
//!   functions) and the three ordered `RegisteredTest` lists (`early_tests`/`always_late_tests`/
//!   `live_zoo_tests`) that determine what runs and in what order. Order in these lists is often
//!   load-bearing (see the comments on individual entries) - never reorder without reading why a
//!   test is where it is.
//! - `tests::<class>` - one file per tested class (mirroring `openzt/src/<class>.rs`), holding
//!   that class's `run_..._test(failure_log: &mut Option<std::fs::File>) -> bool` functions and
//!   any private proptest strategies/case structs they need. `battery.rs` references these
//!   functions by path; the test files themselves don't know about list order.
//!
//! **To add a new test**: write `run_..._test` in the right `tests/<class>.rs` (create the file,
//! following an existing one as a template, if this is the class's first live test), then add a
//! `RegisteredTest { name: "...", run: tests::<class>::run_..._test }` entry to the correct list
//! in `battery.rs` - `early_tests`/`always_late_tests` if no live zoo is needed (see each list's
//! own doc comment for the distinction), `live_zoo_tests` if it needs `run_load_live_zoo` to have
//! already succeeded. Check nearby comments in that list for ordering constraints before picking
//! a position.

use std::{any::Any, fmt};

use proptest::test_runner::{FailurePersistence, PersistedSeed};
use tracing::error;

mod harness;
pub(crate) mod fake_object;
pub(crate) mod vanilla_sizes;

#[cfg(target_os = "windows")]
mod battery;

#[cfg(target_os = "windows")]
mod tests;

/// Capture/diff fixture for the entity types vanilla loads at boot (see `type-config-loaders-plan.md`).
#[cfg(target_os = "windows")]
pub(crate) mod type_snapshot;

/// Redirects the `fwrite`/`fread`-shaped primitives `ZTResearchMgr::save`/`load` (and every other
/// vanilla `*::save`/`*::load`) go through, to in-memory buffers - lets `battery`'s live
/// research save/load comparison call the real `.original()` functions without a real save file.
#[cfg(target_os = "windows")]
pub(crate) mod io_redirect;

/// Fixed-step determinism runner that takes the battery's place when `OPENZT_SIM_TRACE` is set.
#[cfg(target_os = "windows")]
mod sim_trace;

/// Scripted player-action driver for the determinism runner (`OPENZT_SIM_SCRIPT`).
#[cfg(target_os = "windows")]
mod sim_script;

#[cfg(target_os = "windows")]
mod draw_trace;

/// What a save named on the command line loaded as.
#[cfg(target_os = "windows")]
mod command_line_report;

/// The determinism runner's `tolerance` actions (`openzt/scripts/vanilla_tolerance.py`).
#[cfg(target_os = "windows")]
mod tolerance;

/// Records which vanilla functions a determinism run enters.
#[cfg(target_os = "windows")]
mod run_recorder;

/// Fills fresh `operator_new` blocks with a known byte while a live test asks for it.
#[cfg(target_os = "windows")]
pub(crate) mod alloc_poison;
mod deterministic_heap;

/// Records what a live test hands to vanilla's `operator_delete`.
#[cfg(target_os = "windows")]
pub(crate) mod delete_recorder;

/// Redirects `zttankwall::SET_IS_OPEN_PORTAL` into an in-memory call record instead of letting it run
/// for real - lets `battery`'s live `ZTHabitat::updatePortals` comparison call the real `.original()`
/// path without flipping a real fence's open/close state or firing its sound.
#[cfg(target_os = "windows")]
pub(crate) mod portal_dispatch_recorder;

/// Redirects `zttankexhibit::SET_BASE_TERRAIN_TYPE` into an in-memory call record - lets the live `doShowCheck`
/// dispatch test observe the tank overrides' terrain swap without repainting a live tank.
#[cfg(target_os = "windows")]
pub(crate) mod base_terrain_recorder;

/// Redirects `BFUIMgr::displayMessage` into an in-memory record - lets the live tank tests compare the toasts
/// real vanilla and the port would show.
#[cfg(target_os = "windows")]
pub(crate) mod display_message_recorder;

/// Redirects `showEscapedAnimalAlert`'s UI calls (element lookups, icon animation, caption, confirm dialog) into an in-memory record.
#[cfg(target_os = "windows")]
pub(crate) mod alert_recorder;

/// Redirects `BFUIMgr::configureAndShowDialog` into an in-memory record - lets the live scenario dump tick goals whose
/// triggers open a popup.
#[cfg(target_os = "windows")]
pub(crate) mod scenario_dialog_recorder;

/// Redirects `UIListBox::addString` (the scenario objectives panel's row call) into an in-memory record - lets the live
/// scenario display comparison see which rows real vanilla and the port add without a real listbox.
#[cfg(target_os = "windows")]
pub(crate) mod listbox_recorder;

/// Redirects `sGetKey`/`sSetKey` (the player's scenario progress keys) into an in-memory record - lets the live
/// `BFScenarioMgr::endScenario` and `unlockAllScenarios` comparisons run without writing the player's settings.
#[cfg(target_os = "windows")]
pub(crate) mod scenario_key_recorder;

/// Redirects `BFWorldMgr::unlockEntity` (writes the player's ini) into an in-memory record - lets live scenario
/// completion and trigger04 kind 10 comparisons run with real entity ids.
#[cfg(target_os = "windows")]
pub(crate) mod unlock_entity_recorder;
pub(crate) mod display_lists_recorder;

/// Redirects `gameopts::stopGame` (ends the active game) into an in-memory call counter - lets live `endScenario`
/// comparisons run the "yes" confirmation branch without stopping the test zoo.
#[cfg(target_os = "windows")]
pub(crate) mod stop_game_recorder;

/// Redirects `UIElement::click` (a real button press) into an in-memory record - lets live `trigger02` kinds 1 and 2
/// comparisons target real UI elements without activating live buttons.
#[cfg(target_os = "windows")]
pub(crate) mod ui_click_recorder;

/// Redirects a self-removing tank filter's map view calls (`getMapview`, `prepareToDeleteEntity`, `addUndoAction`) into an
/// in-memory record - lets the live `ZTTankFilter::update` comparison reach the undo path without a real undo action
/// that would delete a standalone entity.
#[cfg(target_os = "windows")]
pub(crate) mod map_view_recorder;

/// Redirects `ZTHabitat::sendEvent` into an in-memory call record - lets the live
/// `sendMaintWorkerCleanupEvents` comparison observe real vanilla's sends without delivering them.
#[cfg(target_os = "windows")]
pub(crate) mod send_event_recorder;

/// Redirects `zthabitat::GENERATE_FACES` into an in-memory call record with a scripted return - lets the
/// live `afterEntityChange` comparison observe which faces real vanilla and the port each request.
#[cfg(target_os = "windows")]
pub(crate) mod generate_faces_recorder;

/// Redirects `BF3DSorter::setMap` into an in-memory call record - lets the live map sizing comparisons run on stand-in
/// maps without the global sorter keeping them.
#[cfg(target_os = "windows")]
pub(crate) mod sorter_recorder;

/// Opt-in finder for tests that leave the live zoo changed (`OPENZT_TEST_STATE_DIFF`).
#[cfg(target_os = "windows")]
pub(crate) mod state_diff;

/// Live-zoo snapshot/restore harness and pointer-free structural world digest.
#[cfg(target_os = "windows")]
pub(crate) mod world_snapshot;

/// Lets several game processes run at once (`OPENZT_TEST_SHARDED`), for sharded battery runs.
#[cfg(target_os = "windows")]
mod ini_redirect;
mod instance_bypass;
mod no_draw;

/// Synthetic config fixture (`SyntheticConfig`, `with_synthetic_type`, and test-only `BFResourceMgr::find` hooks).
#[cfg(target_os = "windows")]
pub(crate) mod synthetic_config;

pub fn init() {
    #[cfg(target_os = "windows")]
    {
        #[cfg(feature = "tui")]
        let tui_config: Option<&crate::tui_console::TuiConfig> = None;
        #[cfg(not(feature = "tui"))]
        let tui_config = None;

        if let Err(e) = crate::logging::init_with_console(
            &crate::logging::LoggingConfig::default(),
            tui_config,
        ) {
            eprintln!("Failed to initialize logging: {}", e);
        }

        // Before any detour is installed or toggled: with the code pages already writable, switching a detour is a plain copy.
        crate::detour_toggles::make_game_code_writable();

        instance_bypass::init();
        ini_redirect::init();
        no_draw::init();
        io_redirect::init();
        display_message_recorder::init();
        alert_recorder::init();
        scenario_dialog_recorder::init();
        unlock_entity_recorder::init();
        display_lists_recorder::init();
        stop_game_recorder::init();
        ui_click_recorder::init();
        listbox_recorder::init();
        map_view_recorder::init();
        generate_faces_recorder::init();
        sorter_recorder::init();

        // Installs `resource_manager::init()`'s hooks so `LAZY_RESOURCE_MAP` is populated before
        // `detour_zoo_main`'s battery runs, letting `ZTMARKETINGMGR_LOAD_CONFIGURATIONS`'s
        // `load_configurations()` call resolve real game resources via `get_file`.
        crate::resource_manager::init();
        // Before `string_registry::init()`, which caches the strings of the DLLs this finds.
        crate::dll_dependencies::init();
        crate::string_registry::init();
        crate::save_trailer::init();
        crate::missing_content::init();
        crate::atomic_save::init();
        // Registers the console's own commands (`ping`, `help`, ...), which SCRIPTING_LUAU_LIVE calls.
        crate::scripting::init();
        crate::scripting::sources::init();
        tests::scripting::queue_startup_mod();

        // Installs the research `SAVE`/`LOAD` detours so the corresponding comparison tests'
        // `mgr.save()`/`mgr.load()` calls exercise the actual promoted live path.
        crate::ztresearch::research_save_reimplementation::init();
        crate::ztresearch::mgr::research_funding_detours::init();
        // Before boot, so the marketing and thought managers are built by their ported `Create` functions.
        crate::ztmarketing::init();
        crate::ztthoughtmgr::init();

        // ZTShowScriptMgr reimplementation plan, open item 1: installed here (unconditionally, before
        // `run_load_live_zoo`) rather than only after the real zoo has loaded, specifically to exercise
        // `ZTShowScriptMgr::load`/`ZTShowScript::load` against real save data. A prior session tried this
        // and hit a process crash during `run_load_live_zoo` itself - see this function's own diagnostics
        // for what was found.
        crate::bfevent::init();
        crate::bfeventlistener::init();
        crate::bfeventmgr::init_detours();
        crate::bfscriptmgr::init();
        crate::bfbehaviorset::init();
        crate::bfentity::init();
        crate::bfentitytype::init_detours();
        crate::ztscenery::init();
        crate::ztfence::init();
        crate::zttankwall::init();
        crate::bfoverlay::init();
        crate::ztambient::init();
        crate::ztfood::init();
        crate::ztrubble::init();
        crate::ztpath::init();
        crate::zttankfilter::init();
        crate::bfmap::init();
        crate::bftile::init();
        crate::bfterrainimage::init();
        crate::ztadvterrainmgr::init();
        crate::leaf_queries::init();
        crate::ui_leaves::init();
        crate::bfuimgr::init();
        crate::ztui_panels::init();
        crate::ztui_panels::init_experimental();
        crate::bfcategory::init();
        crate::bfconfigfile::init();
        crate::bfinifile::init();
        crate::bfinternat::init();
        crate::bfresource::init();
        crate::std_containers::init();
        crate::std_vectors::init();
        crate::std_sort::init();
        crate::std_trees::init();
        crate::msvc_deque::init();
        crate::game_rand::init();
        crate::ztresearch::research_branch_detours::init();
        crate::ztresearch::research_cheat_reimplementation::init();
        crate::ztworld::mgr::init_detours();
        crate::bfpathfinder::init();
        crate::bfgoal::init();
        crate::bfunit::init();
        crate::bfunittype::init();
        crate::gxmixer::init();
        crate::gxlleanim::init();
        crate::dx8sound::init();
        crate::sound::init();
        crate::type_setters::init();
        crate::ztcheat::init();
        crate::ztvisibility::init();
        crate::ztshowscriptmgr::init();
        crate::ztshow::init();
        crate::ztshowstate::init();
        crate::ztshowscriptstate::init();
        crate::ztshowinfo::init();
        // ZTShowMgr's detours (stages 2-6: `initShowParams`, the `registerShow`/`unregisterShow`
        // shadow/mirror pair, the `getShowInfo`/`getScriptID` read cutover, the
        // `enterNewMonth`/`update` walk ports, and the `save`/`load` pair) - same reason as the
        // installs above:
        // `openzt-test-dll` never runs `openztlib::init()`, so nothing else installs them, and the
        // ZTSHOWMGR_* tests drive the hooked addresses directly via `.hooked()`.
        crate::ztshowmgr::init();
        crate::ztshowui::init();

        // ZTAIMgr leaf-method detours (getRandomX/Y, the move-speed classifiers, convertConstantParam,
        // removeEntity), installed here for the same reason as the blocks above.
        crate::ztaimgr::init();
        crate::ztmapview::tank_placement::init();
        crate::ztmapview::undo_buffer::init();
        crate::ztmapview::temp_entities::init();
        crate::ztmapview::selection::init();
        crate::ztmapview::removal::init();
        crate::ztmapview::placement_checks::init();
        crate::ztmapview::placement_preview::init();
        crate::ztmapview::fences_and_habitats::init();
        crate::ztmapview::place_entity::init();
        crate::ztmapview::undo_last_action::init();
        crate::ztmapview::map_clicks::init();
        crate::ztmapview::terraform_mode::init();
        crate::ztmapview::bulldozer_mode::init();
        crate::ztmapview::assign_habitat_mode::init();
        crate::ztmapview::tank_height_mode::init();
        crate::ztmapview::tank_modify::init();

        // ztawardmgr's own-method detours (ADD_AWARD/GET_AWARD/SAVE/LOAD/START) are deliberately NOT
        // installed here - ZTAWARDMGR_ADD_AWARD_SAVE_LOAD/START/GET_AWARD rely on `.original()` reaching
        // real, un-hooked vanilla code for comparison against the Rust reimplementation, and in release
        // builds `.original()` is still a raw address cast with no trampoline (debug builds route it
        // through openzt-detour's hook registry) - installing that submodule's detours would make
        // `.original()` loop back into our own code on both sides of those diffs in release. Only the two
        // override-style detours needed for a live diff of their own routing/dispatch logic are installed,
        // each exposing a `call_real` trampoline wrapper so the corresponding test can still reach
        // genuine vanilla behavior once hooked.
        crate::ztscenario::init();
        crate::ztawardmgr::show_awards_detour::init();

        // MenuMusicHandler: installs the class's five detours so the MENUMUSICHANDLER_* tests exercise
        // the actual hooked path and MENUMUSICHANDLER_DETOURS_ENABLED can assert the wiring itself
        // (nothing else in the battery distinguishes "detour installed" from "silently still vanilla").
        // The corresponding tests' "real vanilla" pole therefore goes through live_support's real_*
        // trampolines - `.original()` on these five addresses re-enters the Rust detours once hooked in
        // release (raw address cast; debug builds route through the hook registry - see
        // ztgamemgr_menumusichandler's menu_music_handler_detours::test_real doc comment).
        crate::ztgamemgr_menumusichandler::init();
        crate::ztgame::mgr::init_music_detours();
        crate::ztgame::mgr::init_zoo_doo_detours();
        crate::ztgame::mgr::bfgamemgr::init();

        // Ambients/AmbientsGroup: installs the two classes' five detours (same rationale as the
        // MenuMusicHandler/ZTSoundscape blocks above) so AMBIENTS_DETOURS_ENABLED can assert the wiring
        // itself. Installed before ZTSoundscape::init() below since that class's own init/update now
        // call these Rust methods directly rather than through the detoured addresses.
        crate::ambients::init();

        // ZTSoundscape: installs the class's three detours so the ZTSOUNDSCAPE_* tests exercise the
        // actual hooked path and ZTSOUNDSCAPE_DETOURS_ENABLED can assert the wiring itself (same
        // rationale as the MenuMusicHandler block above). Those tests' "real vanilla" poles therefore
        // go through soundscape_live_support's real_* trampolines for the same per-profile reason.
        crate::ztsoundscape::init();

        crate::bfmgr::init();
        // Only the constructor: the rest of the module stays off in the test build.
        crate::ztmegatilemgr::init_lifecycle();

        // ZTKeeper: no detours yet; the call stays here so each method group's detours are installed under the
        // battery as soon as they exist.
        crate::ztunit::init();
        crate::ztunittype::init();
        crate::ztunittypes::init();
        crate::ztstaff::init();
        crate::ztbuilding::init();
        crate::ztkeeper::init();
        crate::ztmaint::init();
        crate::ztgameopts::init();
        crate::zthelicopter::init();
        crate::ztgoalheli::init();
        crate::ztgoalbuilding::init();
        crate::ztgoalbuildingtravel::init();
        crate::ztgoalladder::init();
        crate::ztgoaltank::init();
        crate::ztgoalscenery::init();
        crate::ztgoalwater::init();
        crate::ztgoaleat::init();
        crate::ztgoalchase::init();
        crate::ztgoalpreattack::init();
        crate::ztgoalsick::init();
        crate::ztgoalgawk::init();
        crate::ztgoalguest::init();
        crate::ztgoalguide::init();
        crate::ztgoalshow::init();
        crate::ztgoalotherfood::init();
        crate::ztgoalsite::init();
        crate::ztgoallitter::init();
        crate::ztgoalhabitat::init();
        crate::ztgoalkeeperfood::init();
        crate::ztgoalkeepercare::init();
        crate::ztgoalrescue::init();
        crate::ztgoalmaint::init();
        crate::ztgoalfence::init();
        crate::ztgoaltankupkeep::init();
        crate::ztguest::init();
        crate::ztguide::init();
        crate::ztanimal::init();
        crate::ztanimaltype::init();
        crate::ztscenerytype::init();
        crate::ztscenerytype_config::init();
        crate::ztbuildingtype_config::init();
        crate::ztanimaltype_config::init();
        crate::ztstafftype_config::init();
        crate::ztguesttype_config::init();
        crate::ztunittype_config::init();
        crate::type_members::init();
        crate::ztitem::init();
        crate::bfoverlaytype::init();
        crate::ztscenerysubtypes::init();

        // ZooStatus: installs the class's 31 detours (zoostatus-implementation-plan.md Stage 8) so
        // ZOOSTATUS_DETOURS_ENABLED can assert the wiring itself (same rationale as the MenuMusicHandler/
        // ZTSoundscape blocks above). The existing ZOOSTATUS_* comparison tests are unaffected: they call
        // `ZOOSTATUS_*.original()` directly, which keeps reaching real vanilla in debug builds regardless
        // of hook state (routed through the hook registry's trampoline - see `openzt-detour`'s
        // `FunctionDef::original` doc comment).
        crate::zoostatus::init();

        // ZTHabitatMgr/ZTHabitat: installs the class's 17 detours so ZTHABITATMGR_DETOURS_ENABLED can
        // assert the wiring itself (same rationale as the MenuMusicHandler/ZTSoundscape/ZooStatus
        // blocks above). The ZTHABITATMGR_* comparison tests are unaffected: they call
        // `<FN>.original()` directly, which keeps reaching real vanilla in debug builds regardless of
        // hook state.
        crate::zthabitatmgr::init();

        if sim_trace::requested() || command_line_report::requested() {
            sim_trace::install_remaining_ports();
        }
        // Before the ports are switched off, so the boot of either side allocates from the same arena.
        if sim_trace::requested() {
            if let Err(error) = deterministic_heap::install() {
                error!("{error}");
            }
        }
        // Custom expansions, which the battery leaves out.
        if std::env::var_os("OPENZT_TEST_EXPANSIONS").is_some() {
            crate::expansions::init();
        }
        if command_line_report::requested() {
            command_line_report::begin();
        }

        // Switches ports off for the whole process (`OPENZT_DETOURS_OFF`) and restricts split loaders to some sections
        // (`OPENZT_SECTIONS`) before vanilla boot loads the types - how a vanilla baseline snapshot is taken from a build
        // that has the ports installed. Must stay after every module `init()` above so those detours are registered.
        let switched_off = crate::detour_toggles::apply_env_detour_toggles();
        if !switched_off.is_empty() {
            tracing::info!("OPENZT_DETOURS_OFF switched off {} detours: {:?}", switched_off.len(), switched_off);
        }
        let restricted = crate::detour_toggles::apply_env_section_toggles();
        if !restricted.is_empty() {
            tracing::info!("OPENZT_SECTIONS restricted loaders: {:?}", restricted);
        }

        // Fills every `operator_new` result with a known byte until `TYPE_SNAPSHOT_CAPTURE` has read the boot-loaded types, so the
        // bytes a constructor or loader never writes (padding, unused fields) read the same in every boot and the snapshots of two
        // boots can be diffed. Off by default: vanilla boot then sees fresh heap bytes, as in a normal run.
        if std::env::var_os("OPENZT_TYPE_SNAPSHOT_POISON").is_some() {
            alloc_poison::set_poison(true);
        }

        unsafe { battery::detour_zoo_main::init_detours() }.is_err().then(|| {
            error!("Error initialising zoo_main detours");
        });

        // Last, so that no detour is installed over an armed function.
        if sim_trace::requested() {
            sim_trace::arm_recorder();
        }
    }
}

#[derive(Debug, Default, PartialEq)]
struct NoopFailurePersistence;

impl FailurePersistence for NoopFailurePersistence {
    fn load_persisted_failures2(&self, _source_file: Option<&'static str>) -> Vec<PersistedSeed> {
        Vec::new()
    }

    fn save_persisted_failure2(&mut self, _source_file: Option<&'static str>, _seed: PersistedSeed, _shrunken_value: &dyn fmt::Debug) {}

    fn box_clone(&self) -> Box<dyn FailurePersistence> {
        Box::new(NoopFailurePersistence)
    }

    fn eq(&self, other: &dyn FailurePersistence) -> bool {
        other.as_any().downcast_ref::<Self>() == Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
